//! Errors of the version control layer, worded for mappers.

use std::path::PathBuf;

use thiserror::Error;

use crate::git::GitVersion;

/// A version control operation failed.
#[derive(Debug, Error)]
pub enum VcsError {
    /// The `git` program cannot be started.
    #[error(
        "git is not installed or cannot be found. gitvmf uses git to store history: install it from https://git-scm.com/downloads and try again"
    )]
    GitMissing,
    /// The installed git is too old.
    #[error(
        "git {found} is too old, gitvmf needs git {required} or newer. Update it from https://git-scm.com/downloads"
    )]
    GitTooOld {
        /// The installed version.
        found: GitVersion,
        /// The oldest supported version.
        required: GitVersion,
    },
    /// The folder has no history.
    #[error("{} has no gitvmf history", path.display())]
    NotARepository {
        /// The folder that was checked.
        path: PathBuf,
    },
    /// Git refuses to work in a folder owned by another user.
    #[error(
        "git refuses to use {} because the folder belongs to another Windows user or comes from another computer. Take ownership of the folder, or mark it as safe with: git config --global --add safe.directory \"{}\"",
        path.display(),
        path.display()
    )]
    UnsafeRepository {
        /// The folder git refused.
        path: PathBuf,
    },
    /// A version name or id that does not exist.
    #[error("there is no version called \"{spec}\"")]
    UnknownRevision {
        /// The name or id as given.
        spec: String,
    },
    /// A save was requested but nothing changed.
    #[error("there are no changes to save")]
    NothingToCommit,
    /// Git reported an error that has no specific explanation.
    #[error("git {command} failed: {message}")]
    CommandFailed {
        /// The git subcommand, such as `commit`.
        command: String,
        /// What git printed.
        message: String,
    },
    /// Git could not be run or its output could not be read.
    #[error("cannot run git: {0}")]
    Io(#[from] std::io::Error),
}
