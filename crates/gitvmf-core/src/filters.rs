//! The work behind the git filters and the diff driver gitvmf registers.
//!
//! Git runs these for every map it stores or writes to disk, from the root
//! of the project. They must never lose data: when anything goes wrong the
//! content passes through unchanged and a warning is printed.

use std::path::Path;

use crate::config::{PROJECT_FILE, ProjectConfig};
use gitvmf_vmf::Document;

use crate::merge::{MergeReport, merge_maps};
use crate::normalize::{
    EditorStateCache, NormalizeOptions, normalize, restore, strip_editor_state,
};
use crate::project::{MapComparison, compare_map_bytes};
use crate::session::Session;

/// The normalize settings of the project in `dir`, or the defaults when it
/// has no readable `gitvmf.toml`.
pub fn options_for(dir: &Path) -> NormalizeOptions {
    ProjectConfig::load(&dir.join(PROJECT_FILE))
        .map(|config| NormalizeOptions {
            cordons: config.normalize.cordons,
        })
        .unwrap_or_default()
}

fn cache_for(session: &Session, dir: &Path) -> Option<EditorStateCache> {
    let git = session.git().ok()?;
    let data_dir = git.open(dir).ok()?.data_dir().ok()?;
    Some(EditorStateCache::new(&data_dir))
}

/// The clean filter: turns a map on disk into its stored form and
/// remembers its editor state.
pub fn clean(session: &Session, dir: &Path, path: &str, input: &[u8]) -> Vec<u8> {
    match normalize(input, options_for(dir)) {
        Ok((stored, state)) => {
            if let Some(cache) = cache_for(session, dir)
                && let Err(error) = cache.store(path, &state)
            {
                tracing::warn!(%path, %error, "cannot remember the editor state of the map");
            }
            stored
        }
        Err(error) => {
            tracing::warn!(%path, %error, "storing the map unchanged");
            input.to_vec()
        }
    }
}

/// The smudge filter: puts the remembered editor state back into a stored
/// map written to disk.
pub fn smudge(session: &Session, dir: &Path, path: &str, input: &[u8]) -> Vec<u8> {
    let Some(state) = cache_for(session, dir).and_then(|cache| cache.load(path)) else {
        return input.to_vec();
    };
    restore(input, &state).unwrap_or_else(|error| {
        tracing::warn!(%path, %error, "writing the map without its editor state");
        input.to_vec()
    })
}

/// The diff driver: compares two versions of a map (`None` where the file
/// does not exist).
pub fn diff_driver(dir: &Path, old: Option<&[u8]>, new: Option<&[u8]>) -> MapComparison {
    compare_map_bytes(old, new, options_for(dir))
}

/// Where merge reports wait for `gitvmf merge` to show them.
fn reports_dir(session: &Session, dir: &Path) -> Option<std::path::PathBuf> {
    let git = session.git().ok()?;
    Some(
        git.open(dir)
            .ok()?
            .data_dir()
            .ok()?
            .join("gitvmf")
            .join("merge"),
    )
}

/// A map merge waiting to be reported.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct StoredReport {
    /// The map path.
    pub path: String,
    /// What the merge did.
    pub report: MergeReport,
}

/// The merge driver: merges three stored versions of a map, object by
/// object, and remembers the report for `gitvmf merge`.
pub fn merge_driver(
    session: &Session,
    dir: &Path,
    path: &str,
    base: &[u8],
    ours: &[u8],
    theirs: &[u8],
) -> Result<(Vec<u8>, MergeReport), String> {
    let options = options_for(dir);
    let parse = |bytes: &[u8]| -> Result<Document, String> {
        let mut document = Document::parse(bytes).map_err(|error| error.to_string())?;
        strip_editor_state(&mut document, options);
        Ok(document)
    };
    let (base, ours, theirs) = (parse(base)?, parse(ours)?, parse(theirs)?);
    let (merged, report) = merge_maps(&base, &ours, &theirs);
    let bytes = merged.to_bytes().map_err(|error| error.to_string())?;
    if let Some(folder) = reports_dir(session, dir) {
        let name: String = path
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let stored = StoredReport {
            path: path.to_owned(),
            report: report.clone(),
        };
        let written = std::fs::create_dir_all(&folder).and_then(|()| {
            std::fs::write(
                folder.join(format!("{name}.json")),
                serde_json::to_string(&stored).unwrap_or_default(),
            )
        });
        if let Err(error) = written {
            tracing::warn!(%path, %error, "cannot keep the merge report");
        }
    }
    Ok((bytes, report))
}

/// Takes the merge reports the driver left, removing them.
pub fn take_merge_reports(session: &Session, dir: &Path) -> Vec<StoredReport> {
    let Some(folder) = reports_dir(session, dir) else {
        return Vec::new();
    };
    let mut reports: Vec<StoredReport> = std::fs::read_dir(&folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let text = std::fs::read_to_string(entry.path()).ok()?;
            let _ = std::fs::remove_file(entry.path());
            serde_json::from_str(&text).ok()
        })
        .collect();
    reports.sort_by(|a, b| a.path.cmp(&b.path));
    reports
}
