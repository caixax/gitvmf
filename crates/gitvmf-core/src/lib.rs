//! Core logic of gitvmf.
//!
//! This crate holds everything the frontends need: the project model and
//! configuration, VMF normalization, semantic diff, three-way merge, asset
//! tracking, compiling and snapshots. The command line and desktop
//! frontends stay thin layers over this crate.

pub mod config;
pub mod detect;
