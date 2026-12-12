//! Builds a lossless [`Document`] from KeyValues text.

use crate::encoding::{self, Encoding};
use crate::error::{ParseError, ParseErrorKind};
use crate::lexer::{Lexer, Token, needs_quotes};
use crate::tree::{Block, BlockFormat, Document, Item, KeyValue, KeyValueFormat, Newline};

/// Deepest block nesting accepted. Map files need about seven levels; the
/// limit keeps damaged or hostile input from exhausting the stack later.
pub const MAX_DEPTH: usize = 64;

impl Document {
    /// Parses file contents.
    ///
    /// Input that is not valid UTF-8 is read as Windows-1252 (see
    /// [`crate::encoding`]) and written back the same way.
    pub fn parse(bytes: &[u8]) -> Result<Document, ParseError> {
        let (text, encoding) = encoding::decode(bytes);
        let mut document = parse_text(&text)?;
        document.encoding = encoding;
        Ok(document)
    }

    /// Parses text. The document will be written as UTF-8.
    pub fn parse_str(text: &str) -> Result<Document, ParseError> {
        parse_text(text)
    }
}

/// A block whose closing brace has not been read yet.
struct OpenBlock<'a> {
    name: &'a str,
    name_quoted: bool,
    leading: &'a str,
    before_open: &'a str,
    first_in_document: bool,
    start: usize,
    items: Vec<Item>,
}

fn parse_text(src: &str) -> Result<Document, ParseError> {
    let newline = detect_newline(src);
    let mut lexer = Lexer::new(src);
    let mut stack: Vec<OpenBlock<'_>> = Vec::new();
    let mut root: Vec<Item> = Vec::new();

    loop {
        let leading = lexer.trivia();
        let start = lexer.pos();
        let token = lexer.token().map_err(|kind| error_at(src, start, kind))?;
        match token {
            Token::End => {
                if let Some(open) = stack.last() {
                    let kind = ParseErrorKind::UnclosedBlock {
                        name: open.name.to_owned(),
                    };
                    return Err(error_at(src, open.start, kind));
                }
                let canonical_end = if root.is_empty() {
                    ""
                } else {
                    newline.as_str()
                };
                let trailing = (leading != canonical_end).then(|| leading.to_owned());
                return Ok(Document {
                    items: root,
                    trailing,
                    newline,
                    encoding: Encoding::Utf8,
                });
            }
            Token::Close => {
                let Some(open) = stack.pop() else {
                    return Err(error_at(src, start, ParseErrorKind::UnexpectedClose));
                };
                let depth = stack.len();
                let block = finish_block(open, leading, newline, depth);
                current_items(&mut stack, &mut root).push(Item::Block(block));
            }
            Token::Open => {
                return Err(error_at(src, start, ParseErrorKind::UnexpectedOpen));
            }
            Token::Text {
                text: key,
                quoted: key_quoted,
            } => {
                let between = lexer.trivia();
                let value_start = lexer.pos();
                let next = lexer
                    .token()
                    .map_err(|kind| error_at(src, value_start, kind))?;
                let depth = stack.len();
                let first_in_document = depth == 0 && root.is_empty();
                match next {
                    Token::Text {
                        text: value,
                        quoted: value_quoted,
                    } => {
                        let canonical = key_quoted
                            && value_quoted
                            && between == " "
                            && is_canonical_leading(leading, newline, depth, first_in_document);
                        let format = (!canonical).then(|| {
                            Box::new(KeyValueFormat {
                                leading: leading.to_owned(),
                                key_quoted,
                                between: between.to_owned(),
                                value_quoted,
                            })
                        });
                        let key_value = KeyValue {
                            key: key.to_owned(),
                            value: value.to_owned(),
                            format,
                        };
                        current_items(&mut stack, &mut root).push(Item::KeyValue(key_value));
                    }
                    Token::Open => {
                        if depth >= MAX_DEPTH {
                            let kind = ParseErrorKind::TooDeep { max: MAX_DEPTH };
                            return Err(error_at(src, start, kind));
                        }
                        stack.push(OpenBlock {
                            name: key,
                            name_quoted: key_quoted,
                            leading,
                            before_open: between,
                            first_in_document,
                            start,
                            items: Vec::new(),
                        });
                    }
                    Token::Close | Token::End => {
                        let kind = ParseErrorKind::MissingValue {
                            key: key.to_owned(),
                        };
                        return Err(error_at(src, start, kind));
                    }
                }
            }
        }
    }
}

fn current_items<'s>(stack: &'s mut [OpenBlock<'_>], root: &'s mut Vec<Item>) -> &'s mut Vec<Item> {
    match stack.last_mut() {
        Some(open) => &mut open.items,
        None => root,
    }
}

fn finish_block(open: OpenBlock<'_>, before_close: &str, newline: Newline, depth: usize) -> Block {
    let canonical = open.name_quoted == needs_quotes(open.name)
        && is_canonical_leading(open.leading, newline, depth, open.first_in_document)
        && is_indent(open.before_open, newline, depth)
        && is_indent(before_close, newline, depth);
    let format = (!canonical).then(|| {
        Box::new(BlockFormat {
            leading: open.leading.to_owned(),
            name_quoted: open.name_quoted,
            before_open: open.before_open.to_owned(),
            before_close: before_close.to_owned(),
        })
    });
    Block {
        name: open.name.to_owned(),
        items: open.items,
        format,
    }
}

/// Whether trivia before an item is what the writer generates: nothing for
/// the first item of the document, otherwise a newline and one tab per
/// depth level.
pub(crate) fn is_canonical_leading(
    trivia: &str,
    newline: Newline,
    depth: usize,
    first_in_document: bool,
) -> bool {
    if first_in_document {
        trivia.is_empty()
    } else {
        is_indent(trivia, newline, depth)
    }
}

fn is_indent(trivia: &str, newline: Newline, depth: usize) -> bool {
    trivia
        .strip_prefix(newline.as_str())
        .is_some_and(|tabs| tabs.len() == depth && tabs.bytes().all(|b| b == b'\t'))
}

/// The line ending used by most lines, CRLF when there are no lines.
fn detect_newline(src: &str) -> Newline {
    let mut lf = 0usize;
    let mut crlf = 0usize;
    let mut previous = 0u8;
    for &byte in src.as_bytes() {
        if byte == b'\n' {
            if previous == b'\r' {
                crlf += 1;
            } else {
                lf += 1;
            }
        }
        previous = byte;
    }
    if lf > crlf {
        Newline::Lf
    } else {
        Newline::CrLf
    }
}

fn error_at(src: &str, offset: usize, kind: ParseErrorKind) -> ParseError {
    let before = &src[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    let column = src[line_start..offset].chars().count() + 1;
    ParseError { line, column, kind }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAMMER: &str = "versioninfo\r\n{\r\n\t\"editorversion\" \"400\"\r\n}\r\nworld\r\n{\r\n\t\"id\" \"1\"\r\n\tsolid\r\n\t{\r\n\t\t\"id\" \"2\"\r\n\t}\r\n}\r\n";

    fn error_kind(src: &str) -> (usize, usize, ParseErrorKind) {
        let error = Document::parse_str(src).unwrap_err();
        (error.line, error.column, error.kind)
    }

    #[test]
    fn parses_nested_blocks_in_order() {
        let document = Document::parse_str(HAMMER).unwrap();
        assert_eq!(document.items.len(), 2);
        let world = document.block("world").unwrap();
        assert_eq!(world.get("id"), Some("1"));
        assert_eq!(world.block("solid").unwrap().get("id"), Some("2"));
        assert_eq!(document.newline(), Newline::CrLf);
        assert_eq!(document.encoding(), Encoding::Utf8);
    }

    #[test]
    fn hammer_formatting_is_not_stored() {
        let document = Document::parse_str(HAMMER).unwrap();
        assert!(document.trailing.is_none());
        fn check(items: &[Item]) {
            for item in items {
                match item {
                    Item::KeyValue(key_value) => assert!(key_value.format.is_none()),
                    Item::Block(block) => {
                        assert!(block.format.is_none(), "{}", block.name);
                        check(&block.items);
                    }
                }
            }
        }
        check(&document.items);
    }

    #[test]
    fn unusual_formatting_is_stored() {
        let document = Document::parse_str("a  b\n").unwrap();
        let Item::KeyValue(key_value) = &document.items[0] else {
            panic!("expected a key-value pair");
        };
        let format = key_value.format.as_deref().unwrap();
        assert!(!format.key_quoted && !format.value_quoted);
        assert_eq!(format.between, "  ");
    }

    #[test]
    fn detects_the_dominant_line_ending() {
        assert_eq!(detect_newline("a\nb\nc\r\n"), Newline::Lf);
        assert_eq!(detect_newline("a\r\nb\n"), Newline::CrLf);
        assert_eq!(detect_newline(""), Newline::CrLf);
    }

    #[test]
    fn reports_errors_with_line_and_column() {
        assert_eq!(
            error_kind("a\n  \"b"),
            (2, 3, ParseErrorKind::UnterminatedString)
        );
        assert_eq!(
            error_kind("a b\n}"),
            (2, 1, ParseErrorKind::UnexpectedClose)
        );
        assert_eq!(error_kind("{"), (1, 1, ParseErrorKind::UnexpectedOpen));
        assert_eq!(
            error_kind("x\n{\n\tkey }"),
            (3, 2, ParseErrorKind::MissingValue { key: "key".into() })
        );
        assert_eq!(
            error_kind("\u{e9}x {\n a b\n"),
            (
                1,
                1,
                ParseErrorKind::UnclosedBlock {
                    name: "\u{e9}x".into()
                }
            )
        );
    }

    #[test]
    fn rejects_excessive_nesting() {
        let src = "a {".repeat(MAX_DEPTH + 1);
        let (_, _, kind) = error_kind(&src);
        assert_eq!(kind, ParseErrorKind::TooDeep { max: MAX_DEPTH });
        let fine = format!("{}{}", "a {".repeat(MAX_DEPTH), "}".repeat(MAX_DEPTH));
        assert!(Document::parse_str(&fine).is_ok());
    }

    #[test]
    fn non_utf8_input_is_read_as_windows_1252() {
        let document = Document::parse(b"\"message\" \"Se\xf1al\"").unwrap();
        assert_eq!(document.encoding(), Encoding::Windows1252);
        let Item::KeyValue(key_value) = &document.items[0] else {
            panic!("expected a key-value pair");
        };
        assert_eq!(key_value.value, "Se\u{f1}al");
    }

    #[test]
    fn empty_input_is_an_empty_document() {
        let document = Document::parse_str("").unwrap();
        assert!(document.items.is_empty());
        assert!(document.trailing.is_none());
    }
}
