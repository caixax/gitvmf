//! Text encodings of VMF files.
//!
//! Hammer writes VMF files in the ANSI code page of the system, which is
//! Windows-1252 on most western installs, while newer editors write UTF-8.
//! [`decode`] reads a file that is valid UTF-8 as UTF-8 and anything else as
//! Windows-1252. The Windows-1252 mapping used here covers all 256 byte
//! values, so encoding the decoded text again gives back the original bytes.

use std::borrow::Cow;

/// The encoding a document was read with, and is written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Encoding {
    /// UTF-8. Plain ASCII files are read as UTF-8 too.
    #[default]
    Utf8,
    /// Windows-1252, used for files that are not valid UTF-8.
    Windows1252,
}

/// Characters for the bytes 0x80 to 0x9F. The five bytes that Windows-1252
/// leaves undefined map to the C1 control character with the same value.
const HIGH_CHARS: [char; 32] = [
    '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
];

/// Decodes file contents, returning the text and the encoding that was used.
///
/// Valid UTF-8 is borrowed as is. Anything else is decoded as Windows-1252,
/// which never fails.
pub fn decode(bytes: &[u8]) -> (Cow<'_, str>, Encoding) {
    match std::str::from_utf8(bytes) {
        Ok(text) => (Cow::Borrowed(text), Encoding::Utf8),
        Err(_) => {
            let text = bytes.iter().map(|&byte| decode_byte(byte)).collect();
            (Cow::Owned(text), Encoding::Windows1252)
        }
    }
}

/// Encodes text with the given encoding.
///
/// Returns the first character that the encoding cannot represent as the
/// error. UTF-8 can represent every character.
pub fn encode(text: &str, encoding: Encoding) -> Result<Cow<'_, [u8]>, char> {
    if encoding == Encoding::Utf8 || text.is_ascii() {
        return Ok(Cow::Borrowed(text.as_bytes()));
    }
    let mut bytes = Vec::with_capacity(text.len());
    for c in text.chars() {
        bytes.push(encode_char(c).ok_or(c)?);
    }
    Ok(Cow::Owned(bytes))
}

fn decode_byte(byte: u8) -> char {
    match byte {
        0x80..=0x9F => HIGH_CHARS[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

fn encode_char(c: char) -> Option<u8> {
    match u32::from(c) {
        code @ (0x00..=0x7F | 0xA0..=0xFF) => u8::try_from(code).ok(),
        _ => HIGH_CHARS
            .iter()
            .position(|&high| high == c)
            .and_then(|index| u8::try_from(0x80 + index).ok()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_input_is_borrowed() {
        let (text, encoding) = decode("caf\u{e9}".as_bytes());
        assert_eq!(encoding, Encoding::Utf8);
        assert!(matches!(text, Cow::Borrowed("caf\u{e9}")));
    }

    #[test]
    fn invalid_utf8_falls_back_to_windows_1252() {
        let (text, encoding) = decode(b"Se\xf1al \x80 \x93ok\x94");
        assert_eq!(encoding, Encoding::Windows1252);
        assert_eq!(text, "Se\u{f1}al \u{20ac} \u{201c}ok\u{201d}");
    }

    #[test]
    fn every_byte_survives_a_windows_1252_round_trip() {
        let bytes: Vec<u8> = (0..=255).collect();
        let (text, encoding) = decode(&bytes);
        assert_eq!(encoding, Encoding::Windows1252);
        assert_eq!(encode(&text, encoding).unwrap(), bytes.as_slice());
    }

    #[test]
    fn unrepresentable_character_is_reported() {
        assert_eq!(
            encode("ok \u{65e5}", Encoding::Windows1252),
            Err('\u{65e5}')
        );
        assert_eq!(encode("\u{80}", Encoding::Windows1252), Err('\u{80}'));
        assert!(encode("\u{65e5}", Encoding::Utf8).is_ok());
    }
}
