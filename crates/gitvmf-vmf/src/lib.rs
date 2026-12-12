//! Lossless parser and writer for Valve Map Format (VMF) files.
//!
//! VMF is the KeyValues based text format that Hammer uses for Source engine
//! map sources. This crate will provide a lexer, a parser, a writer that
//! reproduces unmodified input byte for byte, and a typed view over the
//! parsed tree.

pub mod encoding;

pub use encoding::Encoding;
