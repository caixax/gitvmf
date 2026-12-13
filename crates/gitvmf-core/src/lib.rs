//! Core logic of gitvmf.
//!
//! This crate holds everything the frontends need: the project model and
//! configuration, VMF normalization, semantic diff, three-way merge, asset
//! tracking, compiling and snapshots. The command line and desktop
//! frontends stay thin layers over this crate.

pub mod assets;
pub mod compile;
pub mod config;
pub mod detect;
pub mod diff;
pub mod filters;
pub mod merge;
pub mod normalize;
pub mod project;
pub mod scene;
mod session;
pub mod snapshot;
pub mod update;

pub use gitvmf_vcs::{Commit, Identity, Revision, VcsError};
pub use project::{Project, ProjectError};
pub use session::Session;
