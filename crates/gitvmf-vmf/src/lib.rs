//! Lossless parser and writer for Valve Map Format (VMF) files.
//!
//! VMF is the KeyValues based text format that Hammer uses for Source engine
//! map sources. Parsing keeps everything needed to write an unmodified file
//! back byte for byte: whitespace, comments, quoting, key order, duplicate
//! keys, unknown blocks, line endings and encoding.
//!
//! The generic tree ([`Document`], [`Block`], [`KeyValue`]) is the single
//! source of truth. Typed views such as [`World`], [`Solid`], [`Side`] and
//! [`Entity`] borrow parts of it and read fields on demand.

mod editor;
pub mod encoding;
mod entity;
mod error;
mod geometry;
mod ids;
mod lexer;
mod map;
pub mod math;
mod parser;
mod settings;
mod tree;
pub mod values;
mod world;
mod writer;

pub use editor::Editor;
pub use encoding::Encoding;
pub use entity::{Connection, Entity, Separator};
pub use error::{ParseError, ParseErrorKind, WriteError};
pub use geometry::{BrushGeometry, GeometryError, ON_EPSILON, brush_from_planes};
pub use ids::{IdKind, IdProblem, IdSpace, IdSummary};
pub use math::{Aabb, Plane, Vec3};
pub use parser::MAX_DEPTH;
pub use settings::{Camera, Cameras, Cordon, CordonSet, VersionInfo, ViewSettings, Visgroup};
pub use tree::{Block, Document, Item, KeyValue, Newline};
pub use values::{FieldError, TextureAxis};
pub use world::{DispInfo, Group, Side, Solid, World};
