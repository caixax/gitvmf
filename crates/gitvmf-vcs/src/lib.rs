//! Version control abstraction for gitvmf.
//!
//! The rest of gitvmf talks to history through the [`Vcs`] trait. The first
//! backend, [`GitRepository`], drives the system `git` program; keeping it
//! behind the trait allows replacing it later without touching the
//! frontends. Errors are worded for mappers, who never need to know that git
//! is involved.

mod error;
mod git;
mod status;

use std::fmt;
use std::path::Path;

pub use error::VcsError;
pub use git::{Git, GitRepository, GitVersion};
pub use status::{ChangeKind, FileChange, RepoStatus};

/// Who made a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// Display name.
    pub name: String,
    /// Email address.
    pub email: String,
}

/// The id of a saved version (a commit hash for git).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Revision(String);

impl Revision {
    /// Wraps a revision id.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// The full id.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The first seven characters, enough to recognize a version.
    pub fn short(&self) -> &str {
        self.0.get(..7).unwrap_or(&self.0)
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Operations on the history of one project.
///
/// Paths are relative to [`Vcs::root`] and use `/` as separator.
pub trait Vcs {
    /// The project folder the history belongs to.
    fn root(&self) -> &Path;

    /// How the files on disk differ from the last saved version.
    fn status(&self) -> Result<RepoStatus, VcsError>;

    /// The last saved version, `None` before the first save.
    fn head(&self) -> Result<Option<Revision>, VcsError>;

    /// Marks files, including deleted ones, to be part of the next save.
    fn stage(&self, paths: &[String]) -> Result<(), VcsError>;

    /// Saves the staged files as a new version.
    fn commit(&self, message: &str, author: &Identity) -> Result<Revision, VcsError>;
}
