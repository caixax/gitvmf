//! What changed since the last saved version (`gitvmf status`).

use std::path::PathBuf;

use gitvmf_vcs::Vcs;
use serde::Serialize;

use super::init::game_problem;
use super::{Project, ProjectError};
use crate::config::Severity;
use crate::session::Session;

/// How a file differs from the last saved version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    /// New file.
    Added,
    /// Changed file.
    Modified,
    /// Removed file.
    Deleted,
    /// Moved or renamed file.
    Renamed,
    /// File with an unresolved merge conflict.
    Conflicted,
}

impl From<gitvmf_vcs::ChangeKind> for ChangeKind {
    fn from(kind: gitvmf_vcs::ChangeKind) -> Self {
        match kind {
            gitvmf_vcs::ChangeKind::Added => ChangeKind::Added,
            gitvmf_vcs::ChangeKind::Modified => ChangeKind::Modified,
            gitvmf_vcs::ChangeKind::Deleted => ChangeKind::Deleted,
            gitvmf_vcs::ChangeKind::Renamed => ChangeKind::Renamed,
            gitvmf_vcs::ChangeKind::Conflicted => ChangeKind::Conflicted,
        }
    }
}

/// What kind of file changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileCategory {
    /// A map source (`.vmf`).
    Map,
    /// A material, model, sound or other game content.
    Asset,
    /// A gitvmf or git settings file.
    Project,
    /// Anything else.
    Other,
}

/// Puts a project file into a category by its path.
pub fn categorize(path: &str) -> FileCategory {
    const PROJECT_FILES: [&str; 5] = [
        "gitvmf.toml",
        "gitvmf.lock",
        ".gitignore",
        ".gitattributes",
        ".lfsconfig",
    ];
    const ASSET_FOLDERS: [&str; 6] = [
        "materials",
        "models",
        "sound",
        "particles",
        "resource",
        "scripts",
    ];
    const ASSET_EXTENSIONS: [&str; 11] = [
        "vmt", "vtf", "mdl", "vvd", "vtx", "phy", "ani", "wav", "mp3", "ogg", "pcf",
    ];
    let lower = path.to_ascii_lowercase();
    if PROJECT_FILES.contains(&lower.as_str()) {
        return FileCategory::Project;
    }
    let extension = lower.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    if extension == "vmf" {
        return FileCategory::Map;
    }
    let top = lower.split('/').next().unwrap_or("");
    if ASSET_FOLDERS.contains(&top) || ASSET_EXTENSIONS.contains(&extension) {
        return FileCategory::Asset;
    }
    FileCategory::Other
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// Path relative to the project folder, with `/` separators.
    pub path: String,
    /// What happened.
    pub kind: ChangeKind,
    /// What kind of file it is.
    pub category: FileCategory,
    /// Previous path of a renamed file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// Something the user should know about the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusIssue {
    /// How serious it is.
    pub severity: Severity,
    /// What is wrong and how to fix it.
    pub message: String,
}

/// The state of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectStatus {
    /// The project folder.
    pub root: PathBuf,
    /// Project title.
    pub title: String,
    /// Game id.
    pub game: String,
    /// Current branch, if any.
    pub branch: Option<String>,
    /// Short id of the last saved version, `None` before the first save.
    pub saved_version: Option<String>,
    /// Files that differ from the last saved version, sorted by path.
    pub changes: Vec<Change>,
    /// Problems with the configuration or the setup.
    pub issues: Vec<StatusIssue>,
}

impl ProjectStatus {
    /// Whether everything on disk is saved.
    pub fn is_clean(&self) -> bool {
        self.changes.is_empty()
    }
}

impl Project {
    /// Compares the files on disk with the last saved version and checks
    /// the configuration and setup.
    pub fn status(&self, session: &Session) -> Result<ProjectStatus, ProjectError> {
        let repo_status = self.repo.status()?;
        let changes = repo_status
            .changes
            .into_iter()
            .map(|change| Change {
                category: categorize(&change.path),
                path: change.path,
                kind: change.kind.into(),
                from: change.from,
            })
            .collect();

        let mut issues: Vec<StatusIssue> = self
            .config
            .validate()
            .into_iter()
            .map(|issue| StatusIssue {
                severity: issue.severity,
                message: format!("gitvmf.toml: {issue}"),
            })
            .collect();
        for map in self.config.map_paths() {
            if !self.root.join(&map).is_file() {
                issues.push(StatusIssue {
                    severity: Severity::Warning,
                    message: format!("{map} is listed in gitvmf.toml but does not exist"),
                });
            }
        }
        if let Some(merge) = self.repo.open_merge()? {
            issues.push(StatusIssue {
                severity: Severity::Warning,
                message: format!(
                    "a merge is open ({merge}): fix the conflicts in Hammer (visgroups gitvmf_conflict_ours and gitvmf_conflict_theirs) and run gitvmf save, or run gitvmf merge --abort"
                ),
            });
        }
        if let Some(message) = game_problem(session, &self.config.project.game) {
            issues.push(StatusIssue {
                severity: Severity::Warning,
                message,
            });
        }

        Ok(ProjectStatus {
            root: self.repo.root().to_path_buf(),
            title: self.config.project.title.clone(),
            game: self.config.project.game.clone(),
            branch: repo_status.branch,
            saved_version: repo_status.head.map(|head| head.short().to_owned()),
            changes,
            issues,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories() {
        assert_eq!(categorize("mapsrc/cave.vmf"), FileCategory::Map);
        assert_eq!(categorize("mapsrc/instances/door.VMF"), FileCategory::Map);
        assert_eq!(categorize("gitvmf.toml"), FileCategory::Project);
        assert_eq!(categorize("materials/cave/rock.vtf"), FileCategory::Asset);
        assert_eq!(categorize("custom/rock.vmt"), FileCategory::Asset);
        assert_eq!(categorize("sound/ambient/drip.wav"), FileCategory::Asset);
        assert_eq!(categorize("readme.txt"), FileCategory::Other);
        assert_eq!(categorize("mapsrc/gitvmf.toml"), FileCategory::Other);
    }
}
