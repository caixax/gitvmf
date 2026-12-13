//! Saving versions and looking at them: save, log, show and compare.

use std::path::Path;

use gitvmf_vcs::{Commit, FileChange, Revision, Vcs, VcsError};
use gitvmf_vmf::Document;
use serde::Serialize;

use super::status::{ChangeKind, FileCategory, categorize};
use super::{Project, ProjectError};
use crate::config::AssetMode;
use crate::diff::visual::visual_diff;
use crate::diff::{MapDiff, diff_maps};
use crate::normalize::{NormalizeOptions, strip_editor_state};
use crate::scene::Scene;
use crate::session::Session;

/// The contents of a file in two versions, `None` where it does not exist.
type FileVersions = (Option<Vec<u8>>, Option<Vec<u8>>);

/// Version of the JSON format of [`VersionDiff`].
pub const DIFF_FORMAT: u32 = 1;

/// Object counts of a map that was added or deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MapCounts {
    /// Number of solids, world and brush entity ones.
    pub solids: usize,
    /// Number of entities.
    pub entities: usize,
}

/// How one file differs between two versions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileDiff {
    /// Path relative to the project folder, with `/` separators.
    pub path: String,
    /// What happened to the file.
    pub kind: ChangeKind,
    /// What kind of file it is.
    pub category: FileCategory,
    /// Previous path of a renamed file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Object by object differences of a changed or renamed map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<MapDiff>,
    /// Size of an added or deleted map.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts: Option<MapCounts>,
    /// Why a map could not be compared, when it could not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The differences between two versions, or a version and the files on
/// disk.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VersionDiff {
    /// Version of this JSON format.
    pub format: u32,
    /// Short id of the older version, `null` for nothing (before the first
    /// save).
    pub from: Option<String>,
    /// Short id of the newer version, `null` for the files on disk.
    pub to: Option<String>,
    /// Changed files, sorted by path.
    pub files: Vec<FileDiff>,
}

impl FileDiff {
    /// A short description of the change, such as `2 solids changed`,
    /// `new map` or `deleted`.
    pub fn describe(&self) -> String {
        let map = self.category == FileCategory::Map;
        match (&self.kind, &self.map) {
            (ChangeKind::Added, _) if map => "new map".to_owned(),
            (ChangeKind::Added, _) => "new".to_owned(),
            (ChangeKind::Deleted, _) => "deleted".to_owned(),
            (_, Some(diff)) if !diff.is_empty() => diff.summary().to_string(),
            (ChangeKind::Renamed, _) => "renamed".to_owned(),
            (ChangeKind::Conflicted, _) => "conflict".to_owned(),
            _ => "changed".to_owned(),
        }
    }
}

impl VersionDiff {
    /// Whether nothing differs.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// What `save` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SaveReport {
    /// Short id of the new version.
    pub revision: String,
    /// Its message.
    pub message: String,
    /// The files saved.
    pub files: Vec<String>,
    /// Asset files left out because assets stay on this computer.
    pub assets_left_out: usize,
}

/// The result of comparing two versions of a map file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapComparison {
    /// Object by object differences, when both versions exist and parse.
    pub map: Option<MapDiff>,
    /// Object counts, when only one version exists.
    pub counts: Option<MapCounts>,
    /// Why the versions could not be compared.
    pub error: Option<String>,
}

/// Compares two versions of a map file. `None` means the file does not exist
/// on that side.
pub fn compare_map_bytes(
    old: Option<&[u8]>,
    new: Option<&[u8]>,
    options: NormalizeOptions,
) -> MapComparison {
    let parse = |bytes: &[u8]| -> Result<Document, String> {
        let mut document = Document::parse(bytes).map_err(|error| error.to_string())?;
        strip_editor_state(&mut document, options);
        Ok(document)
    };
    let counts = |document: &Document| MapCounts {
        solids: document.solids().count(),
        entities: document.entities().count(),
    };
    match (old.map(parse), new.map(parse)) {
        (Some(Ok(old)), Some(Ok(new))) => MapComparison {
            map: Some(diff_maps(&old, &new)),
            ..MapComparison::default()
        },
        (None, Some(Ok(document))) | (Some(Ok(document)), None) => MapComparison {
            counts: Some(counts(&document)),
            ..MapComparison::default()
        },
        (Some(Err(error)), _) | (_, Some(Err(error))) => MapComparison {
            error: Some(error),
            ..MapComparison::default()
        },
        (None, None) => MapComparison::default(),
    }
}

impl Project {
    /// What counts as editor state in this project.
    pub fn normalize_options(&self) -> NormalizeOptions {
        NormalizeOptions {
            cordons: self.config.normalize.cordons,
        }
    }

    /// Saved versions, newest first, optionally only those touching a file.
    pub fn log(
        &self,
        limit: Option<usize>,
        path: Option<&str>,
    ) -> Result<Vec<Commit>, ProjectError> {
        Ok(self.repo.log(limit, path)?)
    }

    /// A version and what it changed compared with the version before it.
    pub fn show(&self, spec: &str) -> Result<(Commit, VersionDiff), ProjectError> {
        let revision = self.repo.resolve(spec)?;
        let commit = self.repo.commit_info(&revision)?;
        let parent = commit.parents.first().cloned();
        let changes = self.repo.changes_in(&revision)?;
        let files = self.file_diffs(changes, parent.as_ref(), Some(&revision))?;
        let diff = VersionDiff {
            format: DIFF_FORMAT,
            from: parent.as_ref().map(|parent| parent.short().to_owned()),
            to: Some(revision.short().to_owned()),
            files,
        };
        Ok((commit, diff))
    }

    /// The differences from version `from` (default: the last saved one) to
    /// version `to` (default: the files on disk).
    pub fn compare(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<VersionDiff, ProjectError> {
        let (from, to) = self.resolve_range(from, to)?;
        let changes = match &from {
            Some(from) => self.repo.changes_between(from, to.as_ref())?,
            None => self.repo.status()?.changes,
        };
        let files = self.file_diffs(changes, from.as_ref(), to.as_ref())?;
        Ok(VersionDiff {
            format: DIFF_FORMAT,
            from: from.as_ref().map(|from| from.short().to_owned()),
            to: to.as_ref().map(|to| to.short().to_owned()),
            files,
        })
    }

    /// A visual diff map for one changed map between two versions (see
    /// [`Project::compare`] for the defaults). `map` picks the map when
    /// several changed. Returns the map path and the visual map.
    pub fn visual_diff(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        map: Option<&str>,
    ) -> Result<(String, Document), ProjectError> {
        let comparison = self.compare(from, to)?;
        let changed: Vec<&FileDiff> = comparison
            .files
            .iter()
            .filter(|file| file.category == FileCategory::Map && file.kind != ChangeKind::Deleted)
            .collect();
        let chosen = match map {
            Some(map) => {
                let wanted = map.replace('\\', "/");
                changed
                    .iter()
                    .find(|file| file.path.eq_ignore_ascii_case(&wanted))
                    .copied()
                    .ok_or(ProjectError::MapUnchanged { map: wanted })?
            }
            None => match changed.as_slice() {
                [] => return Err(ProjectError::NoMapChanged),
                [only] => *only,
                several => {
                    return Err(ProjectError::ChooseMap {
                        maps: several.iter().map(|file| file.path.clone()).collect(),
                    });
                }
            },
        };
        let (from, to) = self.resolve_range(from, to)?;
        let change = FileChange {
            path: chosen.path.clone(),
            kind: gitvmf_vcs::ChangeKind::Modified,
            from: chosen.from.clone(),
        };
        let (old, new) = self.map_versions(&change, from.as_ref(), to.as_ref())?;
        let options = self.normalize_options();
        let parse = |bytes: Option<Vec<u8>>| -> Result<Document, ProjectError> {
            let mut document = match bytes {
                Some(bytes) => Document::parse(&bytes).map_err(|error| ProjectError::Io {
                    action: format!("read {}", chosen.path),
                    source: std::io::Error::other(error.to_string()),
                })?,
                None => Document::new(),
            };
            strip_editor_state(&mut document, options);
            Ok(document)
        };
        let (old, new) = (parse(old)?, parse(new)?);
        let diff = diff_maps(&old, &new);
        Ok((chosen.path.clone(), visual_diff(&old, &new, &diff)))
    }

    /// The 3D scene of one map between two versions (see
    /// [`Project::compare`] for the defaults).
    pub fn scene(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        path: &str,
    ) -> Result<Scene, ProjectError> {
        let (from, to) = self.resolve_range(from, to)?;
        self.scene_between(from.as_ref(), to.as_ref(), path)
    }

    /// The 3D scene of one map in a version, compared with the version
    /// before it.
    pub fn version_scene(&self, spec: &str, path: &str) -> Result<Scene, ProjectError> {
        let revision = self.repo.resolve(spec)?;
        let commit = self.repo.commit_info(&revision)?;
        let parent = commit.parents.first().cloned();
        self.scene_between(parent.as_ref(), Some(&revision), path)
    }

    fn scene_between(
        &self,
        from: Option<&Revision>,
        to: Option<&Revision>,
        path: &str,
    ) -> Result<Scene, ProjectError> {
        let change = FileChange {
            path: path.to_owned(),
            kind: gitvmf_vcs::ChangeKind::Modified,
            from: None,
        };
        let (old, new) = self.map_versions(&change, from, to)?;
        let options = self.normalize_options();
        let parse = |bytes: Vec<u8>| -> Result<Document, ProjectError> {
            let mut document = Document::parse(&bytes).map_err(|error| ProjectError::Io {
                action: format!("read {path}"),
                source: std::io::Error::other(error.to_string()),
            })?;
            strip_editor_state(&mut document, options);
            Ok(document)
        };
        let old = old.map(parse).transpose()?;
        let new = new.map(parse).transpose()?.unwrap_or_default();
        let diff = diff_maps(old.as_ref().unwrap_or(&Document::new()), &new);
        Ok(Scene::build(old.as_ref(), &new, &diff))
    }

    /// Saves every changed file except assets as a new version. Without a
    /// message, one is written from the changes.
    pub fn save(
        &self,
        session: &Session,
        message: Option<&str>,
    ) -> Result<SaveReport, ProjectError> {
        self.ensure_valid()?;
        let status = self.repo.status()?;
        let keep_assets_local = self.config.assets.mode == AssetMode::Local;
        let (assets, files): (Vec<_>, Vec<_>) = status.changes.into_iter().partition(|change| {
            keep_assets_local && categorize(&change.path) == FileCategory::Asset
        });
        if files.is_empty() {
            return Err(ProjectError::NothingToSave {
                assets: assets.len(),
            });
        }
        let message = match message.map(str::trim).filter(|message| !message.is_empty()) {
            Some(message) => message.to_owned(),
            None => self.automatic_message(&files)?,
        };
        let mut paths: Vec<String> = Vec::new();
        for change in &files {
            paths.push(change.path.clone());
            if let Some(from) = &change.from {
                paths.push(from.clone());
            }
        }
        self.repo.stage(&paths)?;
        let identity = session.identity(&self.root)?;
        let revision = match self.repo.commit(&message, &identity) {
            Ok(revision) => revision,
            Err(VcsError::NothingToCommit) => {
                return Err(ProjectError::NothingToSave {
                    assets: assets.len(),
                });
            }
            Err(error) => return Err(error.into()),
        };
        Ok(SaveReport {
            revision: revision.short().to_owned(),
            message,
            files: files.into_iter().map(|change| change.path).collect(),
            assets_left_out: assets.len(),
        })
    }

    /// A message describing the changes to the given files, such as
    /// `cave.vmf: 2 solids changed`.
    fn automatic_message(&self, files: &[FileChange]) -> Result<String, ProjectError> {
        if let Some(message) = self.repo.open_merge()? {
            return Ok(message);
        }
        let head = self.repo.head()?;
        let diffs = self.file_diffs(files.to_vec(), head.as_ref(), None)?;
        let maps: Vec<&FileDiff> = diffs
            .iter()
            .filter(|file| file.category == FileCategory::Map)
            .collect();
        let name = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
        let describe = FileDiff::describe;
        let mut lines = Vec::new();
        match maps.as_slice() {
            [] => match diffs.as_slice() {
                [only] => lines.push(format!("Update {}", name(&only.path))),
                _ => lines.push(format!("Update {} files", diffs.len())),
            },
            [only] => {
                let line = format!("{}: {}", name(&only.path), describe(only));
                if line.chars().count() <= 72 {
                    lines.push(line);
                } else {
                    lines.push(format!("Update {}", name(&only.path)));
                    lines.push(String::new());
                    lines.push(describe(only));
                }
            }
            several => {
                lines.push(format!("Update {} maps", several.len()));
                lines.push(String::new());
                for file in several {
                    lines.push(format!("{}: {}", file.path, describe(file)));
                }
            }
        }
        Ok(lines.join("\n"))
    }

    fn resolve_range(
        &self,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<(Option<Revision>, Option<Revision>), ProjectError> {
        let from = match from {
            Some(spec) => Some(self.repo.resolve(spec)?),
            None => self.repo.head()?,
        };
        let to = to.map(|spec| self.repo.resolve(spec)).transpose()?;
        Ok((from, to))
    }

    /// The old and new contents of a changed file: from a version, or from
    /// disk when `to` is `None`.
    fn map_versions(
        &self,
        change: &FileChange,
        from: Option<&Revision>,
        to: Option<&Revision>,
    ) -> Result<FileVersions, ProjectError> {
        let old_path = change.from.as_deref().unwrap_or(&change.path);
        let old = match (from, change.kind) {
            (_, gitvmf_vcs::ChangeKind::Added) | (None, _) => None,
            (Some(from), _) => self.repo.read_file(from, old_path)?,
        };
        let new = match (to, change.kind) {
            (_, gitvmf_vcs::ChangeKind::Deleted) => None,
            (Some(to), _) => self.repo.read_file(to, &change.path)?,
            (None, _) => read_disk(&self.root, &change.path),
        };
        Ok((old, new))
    }

    fn file_diffs(
        &self,
        changes: Vec<FileChange>,
        from: Option<&Revision>,
        to: Option<&Revision>,
    ) -> Result<Vec<FileDiff>, ProjectError> {
        let options = self.normalize_options();
        let mut files = Vec::new();
        for change in changes {
            let category = categorize(&change.path);
            let mut comparison = MapComparison::default();
            if category == FileCategory::Map {
                let (old, new) = self.map_versions(&change, from, to)?;
                comparison = compare_map_bytes(old.as_deref(), new.as_deref(), options);
            }
            files.push(FileDiff {
                path: change.path,
                kind: change.kind.into(),
                category,
                from: change.from,
                map: comparison.map,
                counts: comparison.counts,
                error: comparison.error,
            });
        }
        Ok(files)
    }
}

fn read_disk(root: &Path, path: &str) -> Option<Vec<u8>> {
    std::fs::read(root.join(path)).ok()
}
