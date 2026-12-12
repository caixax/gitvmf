//! Errors returned when reading and writing documents.

use thiserror::Error;

/// A document could not be parsed.
///
/// Lines and columns start at 1. Columns count characters, not bytes.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("line {line}, column {column}: {kind}")]
pub struct ParseError {
    /// Line of the problem.
    pub line: usize,
    /// Column of the problem.
    pub column: usize,
    /// What went wrong.
    pub kind: ParseErrorKind,
}

/// The reason a document could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseErrorKind {
    /// A quoted text has no closing quote.
    #[error("a quoted text is never closed")]
    UnterminatedString,
    /// A `}` appears where no block is open.
    #[error("found '}}' without a matching '{{'")]
    UnexpectedClose,
    /// A `{` appears without a block name before it.
    #[error("found '{{' without a block name before it")]
    UnexpectedOpen,
    /// A key is followed by `}` or by the end of the file.
    #[error("\"{key}\" has no value")]
    MissingValue {
        /// The key without a value.
        key: String,
    },
    /// A block is still open at the end of the file. The position is the
    /// start of the block.
    #[error("block \"{name}\" is never closed")]
    UnclosedBlock {
        /// Name of the open block.
        name: String,
    },
    /// Blocks are nested deeper than any map file needs.
    #[error("blocks are nested more than {max} levels deep")]
    TooDeep {
        /// The maximum supported depth.
        max: usize,
    },
}

/// A document could not be written.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WriteError {
    /// KeyValues text cannot contain a double quote.
    #[error("the text \"{text}\" contains a double quote, which map files cannot store")]
    QuoteInText {
        /// The offending key, value or block name.
        text: String,
    },
    /// A character cannot be represented in the document encoding.
    #[error("the character '{character}' cannot be stored in a Windows-1252 map file")]
    Unencodable {
        /// The offending character.
        character: char,
    },
}
