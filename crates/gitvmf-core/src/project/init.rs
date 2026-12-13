//! Creating a project (`gitvmf init`).

use std::fs;
use std::path::{Path, PathBuf};

use gitvmf_vcs::{Vcs, VcsError};
use serde::Serialize;

use super::files::{gitattributes_block, gitignore_block, write_managed_block};
use super::{Project, ProjectError, io_error, same_folder};
use crate::config::{PROJECT_FILE, ProjectConfig, Severity, new_project_file};
use crate::detect::known_game;
use crate::session::Session;

/// What `gitvmf init` should create.
#[derive(Debug, Clone, Default)]
pub struct InitOptions {
    /// The project folder. Created if missing.
    pub dir: PathBuf,
    /// Project title. Defaults to the folder name.
    pub title: Option<String>,
    /// Game id. Defaults to the only installed game, if there is just one.
    pub game: Option<String>,
    /// Maps to compile. Defaults to every `.vmf` file in the folder.
    pub maps: Vec<String>,
}

/// What a folder holds, before turning it into a project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FolderInfo {
    /// Map sources found in it, relative, with `/`.
    pub maps: Vec<String>,
    /// The project it already belongs to, if any.
    pub project: Option<PathBuf>,
    /// Whether it already has a git history, which a new project keeps.
    pub history: bool,
}

/// Looks at a folder that may become a project: the maps in it, whether
/// it is already part of a project, and whether it has a git history.
pub fn inspect_folder(dir: &Path) -> FolderInfo {
    FolderInfo {
        maps: find_map_sources(dir).unwrap_or_default(),
        project: Project::find_root(dir),
        history: dir.join(".git").exists(),
    }
}

/// What `gitvmf init` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InitReport {
    /// The project folder.
    pub root: PathBuf,
    /// Project title.
    pub title: String,
    /// Game id.
    pub game: String,
    /// Maps to compile.
    pub maps: Vec<String>,
    /// Files stored in the first version.
    pub saved: Vec<String>,
    /// Short id of the first version.
    pub revision: String,
    /// Things the user should know about.
    pub warnings: Vec<String>,
}

const MANAGED_FILES: [&str; 3] = [PROJECT_FILE, ".gitignore", ".gitattributes"];

impl Project {
    /// Creates a project: writes `gitvmf.toml`, `.gitignore` and
    /// `.gitattributes`, starts the history (or reuses the one already in
    /// the folder) and saves the first version with those files and every
    /// map source in the folder.
    pub fn init(session: &Session, options: InitOptions) -> Result<InitReport, ProjectError> {
        let dir = std::path::absolute(&options.dir).map_err(io_error(format!(
            "use the folder {}",
            options.dir.display()
        )))?;
        fs::create_dir_all(&dir).map_err(io_error(format!("create {}", dir.display())))?;
        if dir.join(PROJECT_FILE).exists() {
            return Err(ProjectError::AlreadyExists { root: dir });
        }

        let git = session.git()?;
        let identity = session.identity(&dir)?;
        let title = options.title.unwrap_or_else(|| {
            dir.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "project".to_owned())
        });
        let game = match options.game {
            Some(game) => game,
            None => only_installed_game(session)?,
        };
        let sources = find_map_sources(&dir)?;
        let maps = if options.maps.is_empty() {
            sources.clone()
        } else {
            options
                .maps
                .iter()
                .map(|map| map.replace('\\', "/"))
                .collect()
        };

        let text = new_project_file(&title, &game, &maps);
        let config = ProjectConfig::from_toml(&text).map_err(|message| ProjectError::Io {
            action: "prepare gitvmf.toml".into(),
            source: std::io::Error::other(message),
        })?;
        let issues = config.validate();
        if issues.iter().any(|issue| issue.severity == Severity::Error) {
            return Err(ProjectError::InvalidConfig { issues });
        }
        let mut warnings: Vec<String> = issues.iter().map(ToString::to_string).collect();
        warnings.extend(game_problem(session, &game));
        for map in &maps {
            if !dir.join(map).is_file() {
                warnings.push(format!(
                    "{map} does not exist yet; save it from Hammer at that path"
                ));
            }
        }

        let repo = match git.open(&dir) {
            Ok(repo) if same_folder(repo.root(), &dir) => repo,
            Ok(repo) => {
                return Err(ProjectError::NestedHistory {
                    dir,
                    repo_root: repo.root().to_path_buf(),
                });
            }
            Err(VcsError::NotARepository { .. }) => git.init(&dir)?,
            Err(error) => return Err(error.into()),
        };
        if let Some(program) = session.driver_program() {
            super::setup::register_drivers(&repo, program)?;
        }

        fs::write(dir.join(PROJECT_FILE), &text)
            .map_err(io_error(format!("write {PROJECT_FILE}")))?;
        write_managed_block(
            &dir.join(".gitignore"),
            &gitignore_block(config.assets.mode),
        )
        .map_err(io_error("write .gitignore"))?;
        write_managed_block(
            &dir.join(".gitattributes"),
            &gitattributes_block(config.assets.mode),
        )
        .map_err(io_error("write .gitattributes"))?;

        let mut saved: Vec<String> = MANAGED_FILES
            .iter()
            .map(|file| (*file).to_owned())
            .collect();
        saved.extend(sources);
        repo.stage(&saved)?;
        let revision = repo.commit(&format!("Start project {title}"), &identity)?;

        Ok(InitReport {
            root: dir,
            title,
            game,
            maps,
            saved,
            revision: revision.short().to_owned(),
            warnings,
        })
    }
}

/// The id of the only installed game, or an error listing the choices.
fn only_installed_game(session: &Session) -> Result<String, ProjectError> {
    let installed: Vec<String> = session
        .environment()
        .games
        .iter()
        .filter(|game| game.is_installed())
        .map(|game| game.id.clone())
        .collect();
    match installed.as_slice() {
        [only] => Ok(only.clone()),
        _ => Err(ProjectError::GameNotChosen {
            detected: installed,
        }),
    }
}

/// A warning when the game cannot be found on this computer.
pub(crate) fn game_problem(session: &Session, game: &str) -> Option<String> {
    let found = session.environment().game(game);
    if found.is_some_and(|install| install.is_installed()) {
        return None;
    }
    let fix = format!(
        "if it is installed, set its game folder with: gitvmf config user set games.{game}.game_dir <folder>"
    );
    Some(match (known_game(game), found) {
        (None, None) => format!("gitvmf does not know the game \"{game}\"; {fix}"),
        _ => format!(
            "the game \"{game}\" was not found on this computer, so maps cannot be compiled here; {fix}"
        ),
    })
}

/// Every `.vmf` file in the folder, as sorted paths relative to it with
/// `/` separators. Hidden folders and Hammer autosave folders are skipped.
pub(crate) fn find_map_sources(root: &Path) -> Result<Vec<String>, ProjectError> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries =
            fs::read_dir(&dir).map_err(io_error(format!("list the files in {}", dir.display())))?;
        for entry in entries {
            let entry = entry.map_err(io_error(format!("list the files in {}", dir.display())))?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            if is_dir {
                if !name.starts_with('.') && !name.eq_ignore_ascii_case("autosave") {
                    pending.push(path);
                }
            } else if name.to_ascii_lowercase().ends_with(".vmf")
                && let Ok(relative) = path.strip_prefix(root)
            {
                let parts: Vec<_> = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                found.push(parts.join("/"));
            }
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_map_sources_but_not_autosaves_or_hidden_folders() {
        let dir = tempfile::tempdir().unwrap();
        for file in [
            "mapsrc/b.vmf",
            "mapsrc/instances/door.VMF",
            "a.vmf",
            "mapsrc/autosave/b_1.vmf",
            ".git/x.vmf",
            "mapsrc/readme.txt",
        ] {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        assert_eq!(
            find_map_sources(dir.path()).unwrap(),
            ["a.vmf", "mapsrc/b.vmf", "mapsrc/instances/door.VMF"]
        );
    }
}
