//! A gitvmf project: a folder with `gitvmf.toml` and its history.

mod assets;
mod blame;
mod branches;
mod compile;
pub mod files;
mod history;
mod init;
mod release;
mod remotes;
pub mod setup;
mod status;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use gitvmf_vcs::{Git, GitRepository, Vcs, VcsError};
use thiserror::Error;

use crate::config::{AssetMode, ConfigError, ConfigIssue, PROJECT_FILE, ProjectConfig, Severity};
use crate::session::Session;

pub use assets::AssetCheck;
pub use blame::{Blame, BlameEvent, BlameTarget, KeyBlame};
pub use branches::{BranchInfo, MapMerge, MergeSummary, SwitchReport, TagInfo};
pub use compile::{CompileOptions, CompileReport, MapReport};
pub use history::{
    DIFF_FORMAT, FileDiff, MapComparison, MapCounts, SaveReport, VersionDiff, compare_map_bytes,
};
pub use init::{FolderInfo, InitOptions, InitReport, inspect_folder};
pub use release::{CHANGELOG_FILE, ReleaseOptions, ReleaseReport, is_version};
pub use remotes::{PushReport, RemoteInfo, SyncStatus, folder_for};
pub use status::{Change, ChangeKind, FileCategory, ProjectStatus, StatusIssue, categorize};

/// A project operation failed.
#[derive(Debug, Error)]
pub enum ProjectError {
    /// No `gitvmf.toml` in the folder or its parents.
    #[error(
        "no gitvmf project in {} or any folder above it. Create one with: gitvmf init",
        start.display()
    )]
    NotFound {
        /// Where the search started.
        start: PathBuf,
    },
    /// `gitvmf init` on a folder that already is a project.
    #[error("{} is already a gitvmf project", root.display())]
    AlreadyExists {
        /// The project folder.
        root: PathBuf,
    },
    /// The folder is part of a larger history.
    #[error(
        "{} is inside the history of {}. Create the project in {} instead, or move the folder somewhere else",
        dir.display(),
        repo_root.display(),
        repo_root.display()
    )]
    NestedHistory {
        /// The requested folder.
        dir: PathBuf,
        /// The root of the history it belongs to.
        repo_root: PathBuf,
    },
    /// The project has a config but its history is gone.
    #[error(
        "the project in {} has no history: its hidden .git folder is missing. Restore it from a backup, or remove gitvmf.toml and run gitvmf init again",
        root.display()
    )]
    MissingHistory {
        /// The project folder.
        root: PathBuf,
    },
    /// The project config has errors.
    #[error("{}", describe_issues(issues))]
    InvalidConfig {
        /// The problems found.
        issues: Vec<ConfigIssue>,
    },
    /// No game was given and it cannot be guessed.
    #[error("{}", describe_missing_game(detected))]
    GameNotChosen {
        /// Ids of the games found on this computer.
        detected: Vec<String>,
    },
    /// Nothing differs from the last saved version.
    #[error("{}", describe_nothing_to_save(*assets))]
    NothingToSave {
        /// Asset files that changed but stay on this computer.
        assets: usize,
    },
    /// A visual diff was asked for but no map changed.
    #[error("no map changed, so there is nothing to show in a visual diff")]
    NoMapChanged,
    /// A visual diff was asked for and several maps changed.
    #[error("several maps changed: {}. Choose one with --map", maps.join(", "))]
    ChooseMap {
        /// The changed maps.
        maps: Vec<String>,
    },
    /// A visual diff was asked for a map that did not change.
    #[error("{map} did not change")]
    MapUnchanged {
        /// The map.
        map: String,
    },
    /// The command needs a saved version and there is none.
    #[error("nothing has been saved yet; save a first version with: gitvmf save")]
    NothingSavedYet,
    /// Switching branches with unsaved changes.
    #[error(
        "these files have unsaved changes: {}. Save them with gitvmf save before switching branches",
        files.join(", ")
    )]
    UnsavedChanges {
        /// The changed files.
        files: Vec<String>,
    },
    /// Deleting the branch being worked on.
    #[error("\"{name}\" is the branch you are working on; switch to another branch first")]
    DeleteCurrentBranch {
        /// The branch.
        name: String,
    },
    /// No object matches what blame was asked for.
    #[error(
        "no solid or entity called \"{what}\" in the last saved version; use an entity name or a solid or entity id"
    )]
    TargetNotFound {
        /// The name or id as given.
        what: String,
    },
    /// Several objects match what blame was asked for.
    #[error(
        "\"{what}\" matches several objects: {}. Use an id, or choose the map with --map",
        matches.join("; ")
    )]
    AmbiguousTarget {
        /// The name or id as given.
        what: String,
        /// The matching objects.
        matches: Vec<String>,
    },
    /// The project stores assets with Git LFS, which is not installed.
    #[error(
        "this project stores assets with Git LFS (assets.mode is lfs), which is not installed. Install it from https://git-lfs.com and try again"
    )]
    LfsMissing,
    /// A compile profile that does not exist.
    #[error("there is no compile profile called \"{name}\"; the profiles are: {}", available.join(", "))]
    UnknownProfile {
        /// The name asked for.
        name: String,
        /// The profiles in gitvmf.toml.
        available: Vec<String>,
    },
    /// Nothing to compile.
    #[error("no maps to compile: list them in project.maps in gitvmf.toml")]
    NoMaps,
    /// The game is needed and not installed.
    #[error(
        "the game \"{game}\" was not found on this computer, so maps cannot be compiled. If it is installed, set its folder with: gitvmf config user set games.{game}.game_dir <folder>"
    )]
    GameNotInstalled {
        /// The game id.
        game: String,
    },
    /// A compiler is needed and not found.
    #[error(
        "{tool} was not found for {game}. Set it with: gitvmf config user set games.{game}.{tool} <path>"
    )]
    ToolMissing {
        /// The tool name.
        tool: String,
        /// The game id.
        game: String,
    },
    /// A release version that is not like 1.2.3.
    #[error(
        "\"{version}\" is not a version number; use three numbers such as 1.0.0, optionally followed by -beta.1"
    )]
    InvalidVersion {
        /// The version as given.
        version: String,
    },
    /// A release stopped because maps did not compile cleanly.
    #[error(
        "the release was stopped because these maps did not compile cleanly: {}. Nothing was saved or tagged",
        maps.join(", ")
    )]
    ReleaseFailed {
        /// The maps with problems.
        maps: Vec<String>,
    },
    /// A merge is already open.
    #[error(
        "a merge is already open: resolve the conflicts in Hammer and run gitvmf save, or run gitvmf merge --abort"
    )]
    MergeInProgress,
    /// No merge is open.
    #[error("no merge is open")]
    NoMergeInProgress,
    /// Merging the current branch into itself.
    #[error(
        "\"{name}\" is the branch you are working on; switch to the branch to merge into first"
    )]
    MergeSameBranch {
        /// The branch.
        name: String,
    },
    /// The project has no remote.
    #[error("this project has no remote yet: add one with gitvmf remote add <address>")]
    NoRemote,
    /// Several remotes and none chosen.
    #[error("this project has several remotes ({}): choose one with --remote", names.join(", "))]
    ChooseRemote {
        /// Their names.
        names: Vec<String>,
    },
    /// No branch is checked out.
    #[error("no branch is checked out: switch to one with gitvmf branch switch <name>")]
    NoBranch,
    /// A clone target that already holds files.
    #[error("{} is not empty: choose a new or empty folder", path.display())]
    FolderNotEmpty {
        /// The folder.
        path: PathBuf,
    },
    /// A cloned repository that is not a gitvmf project.
    #[error("{url} was copied to {}, but it is not a gitvmf project (it has no gitvmf.toml)", path.display())]
    NotAProject {
        /// The address.
        url: String,
        /// Where it was copied.
        path: PathBuf,
    },
    /// Asset pull in a mode where assets are not on the server.
    #[error(
        "in {mode} asset mode the custom assets are not stored on the server, so there is nothing to pull. Ask whoever has them, or switch the project to lfs mode (see docs/assets.md)"
    )]
    AssetsNotShared {
        /// The mode.
        mode: &'static str,
    },
    /// A snapshot was asked for in a folder with neither history nor an export base.
    #[error(
        "this folder has no history and no gitvmf-base.json, so gitvmf cannot tell what changed. Make snapshots in a project or in a folder unzipped from gitvmf export"
    )]
    NoSnapshotBase,
    /// A snapshot file cannot be used.
    #[error("{} is not a usable snapshot: {reason}", path.display())]
    BadSnapshot {
        /// The file.
        path: PathBuf,
        /// What is wrong.
        reason: String,
    },
    /// The snapshot was made from a version this project does not have.
    #[error(
        "this snapshot was made from version {revision}, which this project does not have. Get that version first (for example with gitvmf pull), then import again"
    )]
    UnknownSnapshotBase {
        /// Short id of the base version.
        revision: String,
    },
    /// Assets changed both here and in a snapshot.
    #[error(
        "these assets changed both here and in the snapshot: {}. Choose with --assets mine, --assets theirs or --assets both (both keeps their materials and sounds under a new name)",
        files.join(", ")
    )]
    AssetConflicts {
        /// The assets.
        files: Vec<String>,
    },
    /// Saving needs a name and email.
    #[error(
        "gitvmf needs your name and email to record who saved each version. Set them with:\n  gitvmf config user set name \"Your Name\"\n  gitvmf config user set email you@example.com"
    )]
    NoIdentity,
    /// A configuration file cannot be read or written.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The history cannot be read or changed.
    #[error(transparent)]
    Vcs(#[from] VcsError),
    /// A file or folder cannot be read or written.
    #[error("cannot {action}: {source}")]
    Io {
        /// What was being done.
        action: String,
        /// The underlying error.
        source: std::io::Error,
    },
}

fn describe_issues(issues: &[ConfigIssue]) -> String {
    let mut text = String::from("gitvmf.toml has problems that must be fixed first:");
    for issue in issues
        .iter()
        .filter(|issue| issue.severity == Severity::Error)
    {
        let _ = write!(text, "\n  {issue}");
    }
    text
}

fn describe_nothing_to_save(assets: usize) -> String {
    match assets {
        0 => "there are no changes to save".to_owned(),
        1 => "there are no changes to save; 1 changed asset file stays on this computer (assets.mode is local)".to_owned(),
        _ => format!("there are no changes to save; {assets} changed asset files stay on this computer (assets.mode is local)"),
    }
}

fn describe_missing_game(detected: &[String]) -> String {
    if detected.is_empty() {
        "no Source game was found on this computer, so choose the game with --game, for example --game hl2mp".to_owned()
    } else {
        format!(
            "choose the game the map is for with --game. Games found on this computer: {}",
            detected.join(", ")
        )
    }
}

pub(crate) fn io_error(action: impl Into<String>) -> impl FnOnce(std::io::Error) -> ProjectError {
    let action = action.into();
    move |source| ProjectError::Io { action, source }
}

/// An open project.
#[derive(Debug)]
pub struct Project {
    pub(crate) root: PathBuf,
    pub(crate) config: ProjectConfig,
    pub(crate) repo: GitRepository,
    notices: Vec<String>,
}

impl Project {
    /// The project folder containing `start`: the nearest folder, going up,
    /// that holds a `gitvmf.toml`.
    pub fn find_root(start: &Path) -> Option<PathBuf> {
        start
            .ancestors()
            .find(|dir| dir.join(PROJECT_FILE).is_file())
            .map(Path::to_path_buf)
    }

    /// Opens the project containing `start`.
    ///
    /// The configuration must parse, but may have validation problems so
    /// that `status` can still report them.
    pub fn open(session: &Session, start: &Path) -> Result<Project, ProjectError> {
        let root = Project::find_root(start).ok_or_else(|| ProjectError::NotFound {
            start: start.to_path_buf(),
        })?;
        let config = ProjectConfig::load(&root.join(PROJECT_FILE))?;
        let repo = open_history(session.git()?, &root)?;
        let mut notices = Vec::new();
        if let Some(program) = session.driver_program() {
            setup::register_drivers(&repo, program)?;
            let mode = config.assets.mode;
            for (file, body) in [
                (".gitattributes", files::gitattributes_block(mode)),
                (".gitignore", files::gitignore_block(mode)),
            ] {
                if setup::refresh_managed_block(&root, file, &body)? {
                    notices.push(format!(
                        "updated {file} for this version of gitvmf and assets.mode; the change is part of the next save"
                    ));
                }
            }
            if mode == AssetMode::Lfs {
                notices.extend(setup::prepare_lfs(
                    session.git()?,
                    &repo,
                    &root,
                    config.assets.lfs_url.as_deref(),
                )?);
            }
        }
        Ok(Project {
            root,
            config,
            repo,
            notices,
        })
    }

    /// Things the user should know about what opening the project did.
    pub fn notices(&self) -> &[String] {
        &self.notices
    }

    /// The project folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The project configuration.
    pub fn config(&self) -> &ProjectConfig {
        &self.config
    }

    /// The project history.
    pub fn history(&self) -> &dyn Vcs {
        &self.repo
    }

    /// Fails if the configuration has errors.
    pub fn ensure_valid(&self) -> Result<(), ProjectError> {
        let issues = self.config.validate();
        if issues.iter().any(|issue| issue.severity == Severity::Error) {
            return Err(ProjectError::InvalidConfig { issues });
        }
        Ok(())
    }
}

/// Opens the history of a project folder, which must be the root of its
/// own history.
fn open_history(git: &Git, root: &Path) -> Result<GitRepository, ProjectError> {
    let repo = match git.open(root) {
        Ok(repo) => repo,
        Err(VcsError::NotARepository { .. }) => {
            return Err(ProjectError::MissingHistory {
                root: root.to_path_buf(),
            });
        }
        Err(error) => return Err(error.into()),
    };
    if !same_folder(repo.root(), root) {
        return Err(ProjectError::NestedHistory {
            dir: root.to_path_buf(),
            repo_root: repo.root().to_path_buf(),
        });
    }
    Ok(repo)
}

/// Whether two paths name the same folder.
pub(crate) fn same_folder(a: &Path, b: &Path) -> bool {
    match (canonical(a), canonical(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

fn canonical(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path).ok()
}
