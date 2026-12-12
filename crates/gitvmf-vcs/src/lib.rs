//! Version control abstraction for gitvmf.
//!
//! This crate will define the `Vcs` trait used by the rest of gitvmf and a
//! first backend that drives the system `git` and `git-lfs` executables.
//! Keeping git behind a trait allows replacing the backend later without
//! touching the frontends.
