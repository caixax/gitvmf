//! Turns a [`Document`] back into text.
//!
//! Nodes with stored formatting are written exactly as they were read.
//! Nodes without it are written the way Hammer writes them: block names
//! unquoted on their own line, braces on their own line, keys and values
//! quoted and separated by one space, one tab of indentation per level and
//! the document line ending.

use crate::encoding::{self, Encoding};
use crate::error::WriteError;
use crate::lexer::needs_quotes;
use crate::tree::{Block, Document, Item, KeyValue, Newline};

impl Document {
    /// Writes the document as text.
    pub fn to_text(&self) -> Result<String, WriteError> {
        let mut writer = Writer {
            out: String::new(),
            newline: self.newline,
            last_unquoted: false,
        };
        writer.items(&self.items, 0)?;
        match &self.trailing {
            Some(trailing) => writer.out.push_str(trailing),
            None if !self.items.is_empty() => writer.out.push_str(self.newline.as_str()),
            None => {}
        }
        Ok(writer.out)
    }

    /// Writes the document as bytes in its encoding.
    pub fn to_bytes(&self) -> Result<Vec<u8>, WriteError> {
        let text = self.to_text()?;
        if self.encoding == Encoding::Utf8 {
            return Ok(text.into_bytes());
        }
        encoding::encode(&text, self.encoding)
            .map(|bytes| bytes.into_owned())
            .map_err(|character| WriteError::Unencodable { character })
    }
}

struct Writer {
    out: String,
    newline: Newline,
    /// Whether the last token written was an unquoted string, which must be
    /// separated from a following unquoted string or comment.
    last_unquoted: bool,
}

impl Writer {
    fn items(&mut self, items: &[Item], depth: usize) -> Result<(), WriteError> {
        for (index, item) in items.iter().enumerate() {
            let first_in_document = depth == 0 && index == 0;
            match item {
                Item::KeyValue(key_value) => self.key_value(key_value, depth, first_in_document)?,
                Item::Block(block) => self.block(block, depth, first_in_document)?,
            }
        }
        Ok(())
    }

    fn key_value(
        &mut self,
        key_value: &KeyValue,
        depth: usize,
        first_in_document: bool,
    ) -> Result<(), WriteError> {
        match &key_value.format {
            Some(format) => {
                self.trivia(
                    &format.leading,
                    quoted_or_needed(format.key_quoted, &key_value.key),
                );
                self.text(&key_value.key, format.key_quoted)?;
                self.trivia(
                    &format.between,
                    quoted_or_needed(format.value_quoted, &key_value.value),
                );
                self.text(&key_value.value, format.value_quoted)
            }
            None => {
                self.canonical_leading(depth, first_in_document);
                self.text(&key_value.key, true)?;
                self.out.push(' ');
                self.text(&key_value.value, true)
            }
        }
    }

    fn block(
        &mut self,
        block: &Block,
        depth: usize,
        first_in_document: bool,
    ) -> Result<(), WriteError> {
        match &block.format {
            Some(format) => {
                self.trivia(
                    &format.leading,
                    quoted_or_needed(format.name_quoted, &block.name),
                );
                self.text(&block.name, format.name_quoted)?;
                self.trivia(&format.before_open, true);
                self.brace('{');
                self.items(&block.items, depth + 1)?;
                self.trivia(&format.before_close, true);
                self.brace('}');
            }
            None => {
                self.canonical_leading(depth, first_in_document);
                self.text(&block.name, false)?;
                self.indent(depth);
                self.brace('{');
                self.items(&block.items, depth + 1)?;
                self.indent(depth);
                self.brace('}');
            }
        }
        Ok(())
    }

    /// Writes stored trivia. `next_quoted` tells whether the token after it
    /// starts with something other than an unquoted string.
    fn trivia(&mut self, trivia: &str, next_quoted: bool) {
        // Never true for unmodified parsed input: the lexer would have read
        // such neighbours as a single token. It only matters after edits,
        // where it keeps two unquoted strings, or an unquoted string and a
        // comment, from merging.
        let glued =
            self.last_unquoted && ((trivia.is_empty() && !next_quoted) || trivia.starts_with('/'));
        if glued {
            self.out.push(' ');
        }
        self.out.push_str(trivia);
    }

    fn canonical_leading(&mut self, depth: usize, first_in_document: bool) {
        if !first_in_document {
            self.indent(depth);
        }
    }

    fn indent(&mut self, depth: usize) {
        self.out.push_str(self.newline.as_str());
        self.out.extend(std::iter::repeat_n('\t', depth));
        self.last_unquoted = false;
    }

    fn brace(&mut self, brace: char) {
        self.out.push(brace);
        self.last_unquoted = false;
    }

    fn text(&mut self, text: &str, quoted: bool) -> Result<(), WriteError> {
        if text.contains('"') {
            return Err(WriteError::QuoteInText {
                text: text.to_owned(),
            });
        }
        if quoted_or_needed(quoted, text) {
            self.out.push('"');
            self.out.push_str(text);
            self.out.push('"');
            self.last_unquoted = false;
        } else {
            self.out.push_str(text);
            self.last_unquoted = true;
        }
        Ok(())
    }
}

fn quoted_or_needed(quoted: bool, text: &str) -> bool {
    quoted || needs_quotes(text)
}

#[cfg(test)]
mod tests {
    use crate::{Block, Document, Encoding, Item, KeyValue, Newline, WriteError};

    fn round_trip(src: &str) {
        let document = Document::parse_str(src).unwrap();
        assert_eq!(document.to_text().unwrap(), src);
    }

    #[test]
    fn hammer_style_round_trips() {
        round_trip(
            "versioninfo\r\n{\r\n\t\"editorversion\" \"400\"\r\n}\r\nvisgroups\r\n{\r\n}\r\nworld\r\n{\r\n\t\"id\" \"1\"\r\n\tsolid\r\n\t{\r\n\t\t\"id\" \"2\"\r\n\t}\r\n}\r\n",
        );
    }

    #[test]
    fn unusual_formatting_round_trips() {
        round_trip("");
        round_trip("\n\n");
        round_trip("// only a comment");
        round_trip("\u{FEFF}a b");
        round_trip("a{b c}");
        round_trip("\"a\"\"b\"x\"y\"");
        round_trip(
            "  block // comment\n  {\n    key value // more\n\n    \"q\" \"\"\n  }  \n// end",
        );
        round_trip("a b\r\nc d\ne f\r");
        round_trip("\"multi\nline\" \"{ value } // not a comment\"\n");
    }

    #[test]
    fn new_nodes_are_written_in_hammer_style() {
        let mut document = Document::new();
        let mut world = Block::new("world");
        world.push_key_value("id", "1");
        let mut solid = Block::new("solid");
        solid.push_key_value("id", "2");
        world.push_block(solid);
        document.push_block(Block::new("versioninfo"));
        document.push_block(world);
        assert_eq!(
            document.to_text().unwrap(),
            "versioninfo\r\n{\r\n}\r\nworld\r\n{\r\n\t\"id\" \"1\"\r\n\tsolid\r\n\t{\r\n\t\t\"id\" \"2\"\r\n\t}\r\n}\r\n"
        );
    }

    #[test]
    fn generated_text_is_recognized_as_hammer_style() {
        fn assert_no_format(items: &[Item]) {
            for item in items {
                match item {
                    Item::KeyValue(key_value) => assert!(key_value.format.is_none()),
                    Item::Block(block) => {
                        assert!(block.format.is_none());
                        assert_no_format(&block.items);
                    }
                }
            }
        }
        for newline in [Newline::CrLf, Newline::Lf] {
            let mut document = Document::new();
            document.set_newline(newline);
            let mut outer = Block::new("outer");
            let mut inner = Block::new("inner");
            inner.push_key_value("k", "v");
            inner.push_block(Block::new("empty"));
            outer.push_block(inner);
            outer.push_key_value("k", "");
            document.items.push(KeyValue::new("top", "level").into());
            document.push_block(outer);
            let parsed = Document::parse_str(&document.to_text().unwrap()).unwrap();
            assert!(parsed.trailing.is_none());
            assert_no_format(&parsed.items);
            assert!(parsed.content_eq(&document));
        }
    }

    #[test]
    fn new_nodes_follow_the_document_line_ending() {
        let mut document = Document::parse_str("a\n{\n\t\"k\" \"v\"\n}\n").unwrap();
        assert_eq!(document.newline(), Newline::Lf);
        document.block_mut("a").unwrap().push_key_value("k2", "v2");
        assert_eq!(
            document.to_text().unwrap(),
            "a\n{\n\t\"k\" \"v\"\n\t\"k2\" \"v2\"\n}\n"
        );
    }

    #[test]
    fn edited_values_keep_their_formatting() {
        let mut document = Document::parse_str("a {  key   old // c\n}").unwrap();
        document.block_mut("a").unwrap().set("key", "new");
        assert_eq!(document.to_text().unwrap(), "a {  key   new // c\n}");
        document.block_mut("a").unwrap().set("key", "needs quotes");
        assert_eq!(
            document.to_text().unwrap(),
            "a {  key   \"needs quotes\" // c\n}"
        );
    }

    #[test]
    fn moved_nodes_do_not_merge_with_neighbours() {
        let mut document = Document::parse_str("a b").unwrap();
        let Item::KeyValue(moved) = document.items[0].clone() else {
            panic!("expected a key-value pair");
        };
        document.items.push(Item::KeyValue(moved));
        document.items.push(Item::KeyValue(KeyValue::new("c", "d")));
        let text = document.to_text().unwrap();
        assert_eq!(text, "a b a b\r\n\"c\" \"d\"");
        let reparsed = Document::parse_str(&text).unwrap();
        assert!(reparsed.content_eq(&document));
    }

    #[test]
    fn quotes_cannot_be_written() {
        let mut document = Document::new();
        document
            .items
            .push(KeyValue::new("message", "say \"hi\"").into());
        assert!(matches!(
            document.to_text(),
            Err(WriteError::QuoteInText { .. })
        ));
    }

    #[test]
    fn windows_1252_documents_are_written_back_as_windows_1252() {
        let bytes = b"\"message\" \"Se\xf1al \x80\"\r\n";
        let mut document = Document::parse(bytes).unwrap();
        assert_eq!(document.to_bytes().unwrap(), bytes);
        document.items[0].as_key_value_mut().unwrap().value = "\u{65e5}".into();
        assert_eq!(
            document.to_bytes(),
            Err(WriteError::Unencodable {
                character: '\u{65e5}'
            })
        );
        document.set_encoding(Encoding::Utf8);
        assert!(document.to_bytes().is_ok());
    }

    #[test]
    fn reset_format_rewrites_in_hammer_style() {
        let mut document = Document::parse_str("a { b c }").unwrap();
        document.reset_format();
        assert_eq!(
            document.to_text().unwrap(),
            "a\r\n{\r\n\t\"b\" \"c\"\r\n}\r\n"
        );
    }
}
