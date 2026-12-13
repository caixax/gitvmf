//! What the interface shows of a project, read in the background.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gitvmf_core::Session;
use gitvmf_core::config::{AssetMode, Severity};
use gitvmf_core::project::{BranchInfo, FileDiff, Project, ProjectStatus, SyncStatus, TagInfo};
use gitvmf_vcs::Commit;

/// How many versions the history list loads.
pub const HISTORY_LIMIT: usize = 500;

/// A project as last read.
#[derive(Debug, Clone)]
pub struct ProjectData {
    pub root: PathBuf,
    pub title: String,
    pub game: String,
    pub maps: Vec<String>,
    pub profiles: Vec<String>,
    pub asset_mode: AssetMode,
    pub status: ProjectStatus,
    /// The unsaved changes, maps object by object.
    pub changes: Vec<FileDiff>,
    pub log: Vec<Commit>,
    /// Branch and tag names by full version id.
    pub labels: HashMap<String, Vec<String>>,
    pub branches: Vec<BranchInfo>,
    pub tags: Vec<TagInfo>,
    pub sync: SyncStatus,
    /// The message of an open merge.
    pub merge: Option<String>,
    /// Hammer (or Hammer++) for the project's game, when found.
    pub editor: Option<PathBuf>,
    /// Setup problems and notices worth showing.
    pub warnings: Vec<String>,
}

impl ProjectData {
    pub fn branch(&self) -> &str {
        self.status.branch.as_deref().unwrap_or("(no branch)")
    }

    pub fn has_changes(&self) -> bool {
        !self.status.changes.is_empty()
    }
}

/// Reads everything the interface shows of the project containing `dir`.
pub fn load(session: &Session, dir: &Path) -> Result<ProjectData, String> {
    let project = Project::open(session, dir).map_err(|error| error.to_string())?;
    read(session, &project).map_err(|error| error.to_string())
}

fn read(session: &Session, project: &Project) -> Result<ProjectData, gitvmf_core::ProjectError> {
    let status = project.status(session)?;
    let changes = if status.saved_version.is_some() && !status.changes.is_empty() {
        project.compare(None, None)?.files
    } else {
        Vec::new()
    };
    let log = if status.saved_version.is_some() {
        project.log(Some(HISTORY_LIMIT), None)?
    } else {
        Vec::new()
    };
    let config = project.config();
    let editor = session
        .environment()
        .games
        .iter()
        .find(|game| game.id == config.project.game)
        .and_then(|game| game.editor())
        .map(|tool| tool.path.clone());
    let mut warnings: Vec<String> = project.notices().to_vec();
    warnings.extend(
        status
            .issues
            .iter()
            .filter(|issue| {
                issue.severity == Severity::Error || !issue.message.starts_with("a merge is open")
            })
            .map(|issue| issue.message.clone()),
    );
    if session.driver_program().is_none() {
        warnings.push(
            "gitvmf.exe was not found next to this program, so git cannot use the gitvmf filters: reinstall gitvmf".to_owned(),
        );
    }
    Ok(ProjectData {
        root: project.root().to_path_buf(),
        title: config.project.title.clone(),
        game: config.project.game.clone(),
        maps: config.project.maps.clone(),
        profiles: config.compile.keys().cloned().collect(),
        asset_mode: config.assets.mode,
        changes,
        log,
        labels: project.labels()?,
        branches: project.branches()?,
        tags: project.tags()?,
        sync: project.sync_status(false)?,
        merge: project.history().open_merge()?,
        editor,
        warnings,
        status,
    })
}

/// "just now", "5 minutes ago", "yesterday", "3 days ago", or the date.
pub fn relative_time(timestamp: i64, now: i64, date: &str) -> String {
    let seconds = (now - timestamp).max(0);
    let plural = |count: i64, unit: &str| {
        if count == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{count} {unit}s ago")
        }
    };
    match seconds {
        0..60 => "just now".to_owned(),
        60..3600 => plural(seconds / 60, "minute"),
        3600..86_400 => plural(seconds / 3600, "hour"),
        86_400..172_800 => "yesterday".to_owned(),
        172_800..2_592_000 => plural(seconds / 86_400, "day"),
        _ => date.split(' ').next().unwrap_or(date).to_owned(),
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// The version after the last release tag, for the release field.
pub fn next_version(tags: &[TagInfo]) -> String {
    let parse = |name: &str| -> Option<[u64; 3]> {
        let mut parts = name
            .trim_start_matches('v')
            .split('.')
            .map(|part| part.parse().ok());
        Some([parts.next()??, parts.next()??, parts.next()??])
    };
    tags.iter()
        .filter_map(|tag| parse(&tag.name))
        .max()
        .map_or_else(
            || "1.0.0".to_owned(),
            |[major, minor, patch]| format!("{major}.{minor}.{}", patch + 1),
        )
}

/// The file to show first of a version: its first map, or its first file.
pub fn first_file(files: &[FileDiff]) -> Option<String> {
    files
        .iter()
        .find(|file| file.category == gitvmf_core::project::FileCategory::Map)
        .or_else(|| files.first())
        .map(|file| file.path.clone())
}

/// Splits a path into folder (with the trailing slash) and file name.
pub fn split_path(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(at) => (&path[..=at], &path[at + 1..]),
        None => ("", path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_like_people_say_them() {
        let now = 1_000_000;
        let date = "2026-12-01 10:00";
        assert_eq!(relative_time(now - 5, now, date), "just now");
        assert_eq!(relative_time(now - 60, now, date), "1 minute ago");
        assert_eq!(relative_time(now - 7200, now, date), "2 hours ago");
        assert_eq!(relative_time(now - 90_000, now, date), "yesterday");
        assert_eq!(relative_time(now - 3 * 86_400, now, date), "3 days ago");
        assert_eq!(relative_time(now - 90 * 86_400, now, date), "2026-12-01");
    }

    #[test]
    fn the_next_version_follows_the_last_tag() {
        let tag = |name: &str| TagInfo {
            name: name.to_owned(),
            version: String::new(),
            message: String::new(),
            date: String::new(),
            tagger: String::new(),
        };
        assert_eq!(next_version(&[]), "1.0.0");
        assert_eq!(
            next_version(&[tag("v1.2.0"), tag("v1.10.3"), tag("beta")]),
            "1.10.4"
        );
    }

    #[test]
    fn paths_split_into_folder_and_name() {
        assert_eq!(split_path("mapsrc/kz_cave.vmf"), ("mapsrc/", "kz_cave.vmf"));
        assert_eq!(split_path("gitvmf.toml"), ("", "gitvmf.toml"));
    }
}
