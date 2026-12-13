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
    /// A branch or tag name git does not accept.
    #[error(
        "\"{name}\" cannot be used as a {kind} name: use letters, digits, -, _ and /, without spaces"
    )]
    InvalidName {
        /// `branch` or `tag`.
        kind: &'static str,
        /// The name as given.
        name: String,
    },
    /// A branch with that name exists.
    #[error("there is already a branch called \"{name}\"")]
    BranchExists {
        /// The name.
        name: String,
    },
    /// No branch has that name.
    #[error("there is no branch called \"{name}\"")]
    UnknownBranch {
        /// The name.
        name: String,
    },
    /// Deleting the branch would lose versions.
    #[error(
        "the branch \"{name}\" has versions that are on no other branch, so deleting it would lose them. Use --force to delete it anyway"
    )]
    BranchNotMerged {
        /// The name.
        name: String,
    },
    /// A tag with that name exists.
    #[error("there is already a tag called \"{name}\"")]
    TagExists {
        /// The name.
        name: String,
    },
    /// No tag has that name.
    #[error("there is no tag called \"{name}\"")]
    UnknownTag {
        /// The name.
        name: String,
    },
    /// Switching versions would overwrite files that are not saved.
    #[error(
        "switching would overwrite files that are not saved: {}. Save them, or move them out of the project folder, first",
        files.join(", ")
    )]
    WouldOverwrite {
        /// The files, relative to the project folder.
        files: Vec<String>,
    },
    /// A remote name that is already used.
    #[error("there is already a remote called \"{name}\"")]
    RemoteExists {
        /// The name.
        name: String,
    },
    /// A remote name that does not exist.
    #[error("there is no remote called \"{name}\"")]
    UnknownRemote {
        /// The name.
        name: String,
    },
    /// The server refused the credentials, or none could be asked for.
    #[error(
        "{remote} refused the sign-in. Check that your account can use this project: over HTTPS sign in when asked (on GitHub use an access token as password), over SSH check that your SSH key is added to your account"
    )]
    AuthenticationFailed {
        /// The remote, by name or address.
        remote: String,
    },
    /// The server could not be reached.
    #[error("cannot reach {remote} ({detail}): check the internet connection and the address")]
    NetworkUnavailable {
        /// The remote, by name or address.
        remote: String,
        /// What git reported.
        detail: String,
    },
    /// There is no repository at the address, or it is hidden from the user.
    #[error(
        "{remote} has no project at that address, or your account cannot see it: check the address and that you have access"
    )]
    RemoteNotFound {
        /// The remote, by name or address.
        remote: String,
    },
    /// The remote has versions this project does not have.
    #[error("{remote} has versions you do not have yet: run gitvmf pull, then push again")]
    PushRejected {
        /// The remote.
        remote: String,
    },
    /// The histories have nothing in common.
    #[error(
        "{remote} holds a different project history, with nothing in common with this one. If you just created it on the server with a README, license or .gitignore, create it again empty; to work on an existing project, use gitvmf clone in an empty folder"
    )]
    UnrelatedHistories {
        /// The remote.
        remote: String,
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
