//! Lossless parser and writer for Valve Map Format (VMF) files.
//!
//! VMF is the KeyValues based text format that Hammer uses for Source engine
//! map sources. Parsing keeps everything needed to write an unmodified file
//! back byte for byte: whitespace, comments, quoting, key order, duplicate
//! keys, unknown blocks, line endings and encoding.

pub mod encoding;
mod error;
mod lexer;
pub mod math;
mod parser;
mod tree;
mod writer;

pub use encoding::Encoding;
pub use error::{ParseError, ParseErrorKind, WriteError};
pub use math::{Aabb, Plane, Vec3};
pub use parser::MAX_DEPTH;
pub use tree::{Block, Document, Item, KeyValue, Newline};
