//! Tokenizer for KeyValues text.
//!
//! The lexer splits text into strings, braces and trivia. Trivia is the
//! whitespace and `//` comments between tokens; it is returned verbatim so
//! the parser can keep it for lossless writing.

use crate::error::ParseErrorKind;

/// A significant token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token<'a> {
    /// A key, value or block name. `text` excludes the quotes.
    Text { text: &'a str, quoted: bool },
    /// `{`
    Open,
    /// `}`
    Close,
    /// End of input.
    End,
}

pub(crate) struct Lexer<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    /// Byte offset of the next unread character.
    pub(crate) fn pos(&self) -> usize {
        self.pos
    }

    /// Consumes whitespace and comments and returns them verbatim.
    ///
    /// A byte order mark at the very start of the input counts as trivia.
    pub(crate) fn trivia(&mut self) -> &'a str {
        let start = self.pos;
        if start == 0 && self.src.starts_with('\u{FEFF}') {
            self.pos = '\u{FEFF}'.len_utf8();
        }
        let bytes = self.src.as_bytes();
        while let Some(&byte) = bytes.get(self.pos) {
            if is_space(byte) {
                self.pos += 1;
            } else if byte == b'/' && bytes.get(self.pos + 1) == Some(&b'/') {
                // A comment runs up to, not including, the end of the line.
                self.pos = self.src[self.pos..]
                    .find('\n')
                    .map_or(self.src.len(), |offset| self.pos + offset);
            } else {
                break;
            }
        }
        &self.src[start..self.pos]
    }

    /// Reads the next token. Call [`Lexer::trivia`] first: the token starts
    /// at the current position.
    pub(crate) fn token(&mut self) -> Result<Token<'a>, ParseErrorKind> {
        let bytes = self.src.as_bytes();
        let Some(&byte) = bytes.get(self.pos) else {
            return Ok(Token::End);
        };
        match byte {
            b'{' => {
                self.pos += 1;
                Ok(Token::Open)
            }
            b'}' => {
                self.pos += 1;
                Ok(Token::Close)
            }
            b'"' => {
                let content_start = self.pos + 1;
                let length = self.src[content_start..]
                    .find('"')
                    .ok_or(ParseErrorKind::UnterminatedString)?;
                self.pos = content_start + length + 1;
                Ok(Token::Text {
                    text: &self.src[content_start..content_start + length],
                    quoted: true,
                })
            }
            _ => {
                let start = self.pos;
                let length = bytes[start..]
                    .iter()
                    .position(|&b| ends_unquoted(b))
                    .unwrap_or(bytes.len() - start);
                self.pos = start + length;
                Ok(Token::Text {
                    text: &self.src[start..self.pos],
                    quoted: false,
                })
            }
        }
    }
}

/// Whitespace as understood by KeyValues (C `isspace`).
pub(crate) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0B | 0x0C)
}

/// Bytes that end an unquoted string.
fn ends_unquoted(byte: u8) -> bool {
    is_space(byte) || matches!(byte, b'"' | b'{' | b'}')
}

/// Whether a string has to be quoted to be read back as a single token.
pub(crate) fn needs_quotes(text: &str) -> bool {
    text.is_empty()
        || text.starts_with("//")
        || text.starts_with('\u{FEFF}')
        || text.bytes().any(ends_unquoted)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(src: &str) -> Vec<(String, Token<'_>)> {
        let mut lexer = Lexer::new(src);
        let mut out = Vec::new();
        loop {
            let trivia = lexer.trivia().to_owned();
            let token = lexer.token().unwrap();
            out.push((trivia, token));
            if token == Token::End {
                return out;
            }
        }
    }

    fn text(text: &str, quoted: bool) -> Token<'_> {
        Token::Text { text, quoted }
    }

    #[test]
    fn splits_quoted_and_unquoted_strings_and_braces() {
        let src = "solid\r\n{\r\n\t\"id\" \"2\"\r\n}";
        assert_eq!(
            tokens(src),
            vec![
                (String::new(), text("solid", false)),
                ("\r\n".into(), Token::Open),
                ("\r\n\t".into(), text("id", true)),
                (" ".into(), text("2", true)),
                ("\r\n".into(), Token::Close),
                (String::new(), Token::End),
            ]
        );
    }

    #[test]
    fn comments_are_trivia_up_to_the_newline() {
        let src = "// head\na // tail\r\n\"b\"";
        assert_eq!(
            tokens(src),
            vec![
                ("// head\n".into(), text("a", false)),
                (" // tail\r\n".into(), text("b", true)),
                (String::new(), Token::End),
            ]
        );
    }

    #[test]
    fn unquoted_strings_stop_at_quotes_and_braces() {
        assert_eq!(
            tokens("a\"b\"c{d}"),
            vec![
                (String::new(), text("a", false)),
                (String::new(), text("b", true)),
                (String::new(), text("c", false)),
                (String::new(), Token::Open),
                (String::new(), text("d", false)),
                (String::new(), Token::Close),
                (String::new(), Token::End),
            ]
        );
    }

    #[test]
    fn quoted_strings_keep_everything_but_quotes() {
        let src = "\"a { } // b\nc\"";
        assert_eq!(tokens(src)[0].1, text("a { } // b\nc", true));
    }

    #[test]
    fn byte_order_mark_is_trivia() {
        assert_eq!(
            tokens("\u{FEFF}a")[0],
            ("\u{FEFF}".into(), text("a", false))
        );
    }

    #[test]
    fn unterminated_quote_is_an_error() {
        let mut lexer = Lexer::new("\"abc");
        assert_eq!(lexer.token(), Err(ParseErrorKind::UnterminatedString));
    }

    #[test]
    fn quoting_rules() {
        assert!(needs_quotes(""));
        assert!(needs_quotes("a b"));
        assert!(needs_quotes("{"));
        assert!(needs_quotes("//x"));
        assert!(!needs_quotes("solid"));
        assert!(!needs_quotes("a/b"));
    }
}
