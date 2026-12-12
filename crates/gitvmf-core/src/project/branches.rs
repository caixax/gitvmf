//! Branches and tags of a project.

use std::collections::HashMap;

use gitvmf_vcs::{Branch, Tag, Vcs};
use serde::Serialize;

use super::status::ChangeKind;
use super::{Project, ProjectError};
use crate::session::Session;

/// A branch, in a form ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BranchInfo {
    /// Its name.
    pub name: String,
    /// Whether it is the branch being worked on.
    pub current: bool,
    /// Short id of its last version, `None` before the first save.
    pub version: Option<String>,
    /// Message of its last version.
    pub summary: String,
    /// Date of its last version.
    pub date: String,
    /// Author of its last version.
    pub author: String,
}

impl From<Branch> for BranchInfo {
    fn from(branch: Branch) -> Self {
        BranchInfo {
            name: branch.name,
            current: branch.current,
            version: branch.revision.map(|revision| revision.short().to_owned()),
            summary: branch.summary,
            date: branch.date,
            author: branch.author,
        }
    }
}

/// A tag, in a form ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TagInfo {
    /// Its name.
    pub name: String,
    /// Short id of the version it names.
    pub version: String,
    /// Its message.
    pub message: String,
    /// When it was made.
    pub date: String,
    /// Who made it.
    pub tagger: String,
}

impl From<Tag> for TagInfo {
    fn from(tag: Tag) -> Self {
        TagInfo {
            name: tag.name,
            version: tag.revision.short().to_owned(),
            message: tag.message,
            date: tag.date,
            tagger: tag.tagger,
        }
    }
}

/// What switching branches did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SwitchReport {
    /// The branch now worked on.
    pub branch: String,
    /// Its last version, if it has one.
    pub version: Option<String>,
    /// Message of its last version.
    pub summary: String,
    /// Whether it was already the current branch.
    pub unchanged: bool,
}

impl Project {
    /// All branches, sorted by name.
    pub fn branches(&self) -> Result<Vec<BranchInfo>, ProjectError> {
        Ok(self
            .repo
            .branches()?
            .into_iter()
            .map(BranchInfo::from)
            .collect())
    }

    /// Starts a branch at a version (default: the last saved one), without
    /// switching to it.
    pub fn create_branch(
        &self,
        name: &str,
        from: Option<&str>,
    ) -> Result<BranchInfo, ProjectError> {
        let start = match from {
            Some(spec) => self.repo.resolve(spec)?,
            None => self.repo.head()?.ok_or(ProjectError::NothingSavedYet)?,
        };
        self.repo.create_branch(name, &start)?;
        self.branches()?
            .into_iter()
            .find(|branch| branch.name == name)
            .ok_or_else(|| {
                ProjectError::Vcs(gitvmf_vcs::VcsError::UnknownBranch {
                    name: name.to_owned(),
                })
            })
    }

    /// Switches to another branch. Refuses while files have unsaved changes,
    /// so no work is carried to the wrong branch or lost. Maps written to
    /// disk get back the editor state remembered for them.
    pub fn switch_branch(&self, name: &str) -> Result<SwitchReport, ProjectError> {
        let status = self.repo.status()?;
        if status.branch.as_deref() != Some(name) {
            let unsaved: Vec<String> = status
                .changes
                .into_iter()
                .filter(|change| ChangeKind::from(change.kind) != ChangeKind::Added)
                .map(|change| change.path)
                .collect();
            if !unsaved.is_empty() {
                return Err(ProjectError::UnsavedChanges { files: unsaved });
            }
            self.repo.switch_branch(name)?;
        }
        let branch = self
            .branches()?
            .into_iter()
            .find(|branch| branch.name == name)
            .ok_or_else(|| {
                ProjectError::Vcs(gitvmf_vcs::VcsError::UnknownBranch {
                    name: name.to_owned(),
                })
            })?;
        Ok(SwitchReport {
            unchanged: status.branch.as_deref() == Some(name),
            branch: branch.name,
            version: branch.version,
            summary: branch.summary,
        })
    }

    /// Deletes a branch other than the current one. Without `force`, refuses
    /// when versions would be lost.
    pub fn delete_branch(&self, name: &str, force: bool) -> Result<(), ProjectError> {
        if self.repo.status()?.branch.as_deref() == Some(name) {
            return Err(ProjectError::DeleteCurrentBranch {
                name: name.to_owned(),
            });
        }
        Ok(self.repo.delete_branch(name, force)?)
    }

    /// All tags, newest first.
    pub fn tags(&self) -> Result<Vec<TagInfo>, ProjectError> {
        Ok(self.repo.tags()?.into_iter().map(TagInfo::from).collect())
    }

    /// Names a version (default: the last saved one) with a tag.
    pub fn create_tag(
        &self,
        session: &Session,
        name: &str,
        version: Option<&str>,
        message: Option<&str>,
    ) -> Result<TagInfo, ProjectError> {
        let revision = match version {
            Some(spec) => self.repo.resolve(spec)?,
            None => self.repo.head()?.ok_or(ProjectError::NothingSavedYet)?,
        };
        let identity = session.identity(&self.root)?;
        let message = message
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map_or_else(|| name.to_owned(), str::to_owned);
        self.repo.create_tag(name, &revision, &message, &identity)?;
        self.tags()?
            .into_iter()
            .find(|tag| tag.name == name)
            .ok_or_else(|| {
                ProjectError::Vcs(gitvmf_vcs::VcsError::UnknownTag {
                    name: name.to_owned(),
                })
            })
    }

    /// Deletes a tag. The version stays.
    pub fn delete_tag(&self, name: &str) -> Result<(), ProjectError> {
        Ok(self.repo.delete_tag(name)?)
    }

    /// Branch and tag names by full version id, branches first.
    pub fn labels(&self) -> Result<HashMap<String, Vec<String>>, ProjectError> {
        let mut labels: HashMap<String, Vec<String>> = HashMap::new();
        for branch in self.repo.branches()? {
            if let Some(revision) = branch.revision {
                labels
                    .entry(revision.as_str().to_owned())
                    .or_default()
                    .push(branch.name);
            }
        }
        for tag in self.repo.tags()? {
            labels
                .entry(tag.revision.as_str().to_owned())
                .or_default()
                .push(tag.name);
        }
        Ok(labels)
    }
}
