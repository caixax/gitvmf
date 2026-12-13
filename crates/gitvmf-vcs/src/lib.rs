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

/// One saved version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// Its id.
    pub revision: Revision,
    /// The versions it was made from: none for the first version, two
    /// for a merge.
    pub parents: Vec<Revision>,
    /// Who saved it.
    pub author: Identity,
    /// When it was saved, in seconds since 1970 (UTC).
    pub timestamp: i64,
    /// When it was saved, as `YYYY-MM-DD HH:MM` in the author's time zone.
    pub date: String,
    /// The first line of the message.
    pub summary: String,
    /// The rest of the message.
    pub body: String,
}

/// A branch: a line of versions that can be worked on separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// Its name, such as `main`.
    pub name: String,
    /// Its last version, `None` for a branch without versions yet.
    pub revision: Option<Revision>,
    /// Whether it is the branch being worked on.
    pub current: bool,
    /// Message of its last version.
    pub summary: String,
    /// Date of its last version, `YYYY-MM-DD HH:MM`.
    pub date: String,
    /// Author of its last version.
    pub author: String,
}

/// A tag: a lasting name for one version, such as `v1.0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    /// Its name.
    pub name: String,
    /// The version it names.
    pub revision: Revision,
    /// Its message.
    pub message: String,
    /// When it was made, `YYYY-MM-DD HH:MM`.
    pub date: String,
    /// Who made it, when known.
    pub tagger: String,
}

/// How a merge of a branch went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeOutcome {
    /// The new version, when the merge finished.
    pub revision: Option<Revision>,
    /// Files left with conflicts; the merge waits for them to be resolved
    /// and saved.
    pub conflicts: Vec<String>,
    /// Whether there was nothing to merge.
    pub up_to_date: bool,
}

/// Another copy of the history, usually on a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    /// Its name in this project, such as `origin`.
    pub name: String,
    /// Its address.
    pub url: String,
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

    /// Saves the staged files as a new version written by `author` and
    /// recorded by `committer` (for example an imported snapshot).
    fn commit_as(
        &self,
        message: &str,
        author: &Identity,
        committer: &Identity,
    ) -> Result<Revision, VcsError>;

    /// Finds a version by id, abbreviated id, branch, tag or relative name
    /// such as `HEAD~1`.
    fn resolve(&self, spec: &str) -> Result<Revision, VcsError>;

    /// Saved versions, newest first, optionally only those touching `path`.
    fn log(&self, limit: Option<usize>, path: Option<&str>) -> Result<Vec<Commit>, VcsError>;

    /// Details of one version.
    fn commit_info(&self, revision: &Revision) -> Result<Commit, VcsError>;

    /// A file as stored in a version, `None` if it is not part of it.
    fn read_file(&self, revision: &Revision, path: &str) -> Result<Option<Vec<u8>>, VcsError>;

    /// Files changed by a version compared with the one before it (or with
    /// nothing, for the first version).
    fn changes_in(&self, revision: &Revision) -> Result<Vec<FileChange>, VcsError>;

    /// Files that differ between two versions, or between a version and the
    /// files on disk when `to` is `None`.
    fn changes_between(
        &self,
        from: &Revision,
        to: Option<&Revision>,
    ) -> Result<Vec<FileChange>, VcsError>;

    /// The files of a version, sorted.
    fn list_files(&self, revision: &Revision) -> Result<Vec<String>, VcsError>;

    /// All branches, sorted by name.
    fn branches(&self) -> Result<Vec<Branch>, VcsError>;

    /// Starts a branch at a version, without switching to it.
    fn create_branch(&self, name: &str, start: &Revision) -> Result<(), VcsError>;

    /// Switches to a branch, writing its files to disk. Files with unsaved
    /// changes are carried over when git can do so safely.
    fn switch_branch(&self, name: &str) -> Result<(), VcsError>;

    /// Deletes a branch. Without `force`, refuses when that would lose
    /// versions.
    fn delete_branch(&self, name: &str, force: bool) -> Result<(), VcsError>;

    /// All tags, newest first.
    fn tags(&self) -> Result<Vec<Tag>, VcsError>;

    /// Names a version with a tag that records who made it and why.
    fn create_tag(
        &self,
        name: &str,
        revision: &Revision,
        message: &str,
        tagger: &Identity,
    ) -> Result<(), VcsError>;

    /// Deletes a tag. The version itself is kept.
    fn delete_tag(&self, name: &str) -> Result<(), VcsError>;

    /// Merges a branch into the current one. When files conflict, the merge
    /// stays open until they are resolved and saved, or it is aborted.
    fn merge_branch(&self, name: &str, author: &Identity) -> Result<MergeOutcome, VcsError>;

    /// Abandons an open merge, putting the files back as they were.
    fn abort_merge(&self) -> Result<(), VcsError>;

    /// The message of an open merge, `None` when no merge is open.
    fn open_merge(&self) -> Result<Option<String>, VcsError>;

    /// The remotes of this project.
    fn remotes(&self) -> Result<Vec<Remote>, VcsError>;

    /// Adds a remote.
    fn add_remote(&self, name: &str, url: &str) -> Result<(), VcsError>;

    /// Removes a remote.
    fn remove_remote(&self, name: &str) -> Result<(), VcsError>;

    /// The remote a branch was last sent to or taken from, if any.
    fn upstream(&self, branch: &str) -> Result<Option<String>, VcsError>;

    /// Sends a branch (and the tags of its versions) to a remote and
    /// remembers the remote for the branch. Returns `false` when the remote
    /// already had everything.
    fn push(&self, remote: &str, branch: &str) -> Result<bool, VcsError>;

    /// Downloads the versions and tags of a remote without changing files.
    fn fetch(&self, remote: &str) -> Result<(), VcsError>;

    /// How many versions the current branch has that the copy of `branch`
    /// last fetched from `remote` lacks, and the other way round. `None`
    /// when the remote has no such branch yet.
    fn ahead_behind(&self, remote: &str, branch: &str) -> Result<Option<(usize, usize)>, VcsError>;

    /// Merges the copy of `branch` last fetched from `remote` into the
    /// current branch, like [`Vcs::merge_branch`]. Nothing happens when the
    /// remote does not have the branch.
    fn merge_remote(
        &self,
        remote: &str,
        branch: &str,
        author: &Identity,
    ) -> Result<MergeOutcome, VcsError>;
}
