//! Exports and snapshots: sharing work without a server.
//!
//! An export is a zip of the project at one version, with
//! `gitvmf-base.json` recording that version and the SHA-256 of every file.
//! Someone without the project history can work in the unzipped folder and
//! make a snapshot: a `.gvsnap` zip with `manifest.json` and every file that
//! changed since the base version. Importing a snapshot merges its maps
//! object by object into the project and saves the result as a version
//! written by the snapshot author. The formats are described in
//! `docs/gvsnap.md`.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write as _};
use std::path::{Path, PathBuf};

use gitvmf_vcs::{Identity, Revision, Vcs, VcsError};
use gitvmf_vmf::{Block, Document, Item};
use serde::{Deserialize, Serialize};

use crate::assets::refs::kind_of;
use crate::assets::{LOCK_FILE, parse_lock, sha256_hex};
use crate::config::{AssetMode, PROJECT_FILE, ProjectConfig};
use crate::merge::merge_maps;
use crate::normalize::{EditorStateCache, NormalizeOptions, restore, strip_editor_state};
use crate::project::FileCategory;
use crate::project::files::ASSET_FOLDERS;
use crate::project::{MapMerge, Project, ProjectError, categorize, io_error};
use crate::session::Session;

/// Version of the export and snapshot formats.
pub const FORMAT: u32 = 1;
/// Name of the base description inside exports and exported folders.
pub const BASE_FILE: &str = "gitvmf-base.json";
/// Name of the manifest inside snapshots.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Folder (at the project root) where exports and snapshots are written.
pub const OUTPUT_FOLDER: &str = "exports";

/// A file with its hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Path relative to the project, with `/`.
    pub path: String,
    /// SHA-256 of the content.
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
}

/// `gitvmf-base.json`: the version an export was made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseInfo {
    /// Format version.
    pub format: u32,
    /// Full id of the exported version.
    pub revision: String,
    /// Project title.
    pub title: String,
    /// When the export was made, in seconds since 1970.
    pub created: u64,
    /// The exported files.
    pub files: Vec<FileEntry>,
}

/// The author recorded in a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    /// Name.
    pub name: String,
    /// Email.
    pub email: String,
}

/// `manifest.json` of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Format version.
    pub format: u32,
    /// Full id of the version the work started from.
    pub base: String,
    /// Project title.
    pub title: String,
    /// Who made the changes.
    pub author: Author,
    /// What the changes are.
    pub message: String,
    /// When the snapshot was made, in seconds since 1970.
    pub created: u64,
    /// Changed and new files, stored under `files/` in the snapshot.
    pub files: Vec<FileEntry>,
    /// Files deleted since the base version.
    #[serde(default)]
    pub deleted: Vec<String>,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn entry(path: &str, bytes: &[u8]) -> FileEntry {
    FileEntry {
        path: path.to_owned(),
        sha256: sha256_hex(bytes),
        size: bytes.len() as u64,
    }
}

fn slug(text: &str) -> String {
    let slug: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let slug = slug.trim_matches('_').to_owned();
    if slug.is_empty() {
        "someone".to_owned()
    } else {
        slug
    }
}

fn zip_error(action: &str) -> impl FnOnce(zip::result::ZipError) -> ProjectError + '_ {
    move |error| ProjectError::Io {
        action: action.to_owned(),
        source: std::io::Error::other(error),
    }
}

/// Writes a zip with the given entries.
fn write_zip(path: &Path, entries: &[(String, Vec<u8>)]) -> Result<(), ProjectError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(io_error(format!("create {}", parent.display())))?;
    }
    let file =
        std::fs::File::create(path).map_err(io_error(format!("create {}", path.display())))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        zip.start_file(name.as_str(), options)
            .map_err(zip_error("write the archive"))?;
        zip.write_all(bytes)
            .map_err(io_error("write the archive"))?;
    }
    zip.finish().map_err(zip_error("finish the archive"))?;
    Ok(())
}

/// Files of a project folder that a snapshot may carry: everything but
/// history, compiler output, autosaves, exports and releases.
fn project_files(root: &Path) -> Vec<String> {
    const SKIPPED_FOLDERS: [&str; 3] = [OUTPUT_FOLDER, "releases", "autosave"];
    const SKIPPED_EXTENSIONS: [&str; 6] = ["bsp", "lin", "prt", "log", "vmx", "ain"];
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !name.starts_with('.')
                    && !SKIPPED_FOLDERS
                        .iter()
                        .any(|skip| name.eq_ignore_ascii_case(skip))
                {
                    pending.push(path);
                }
                continue;
            }
            let extension = name
                .rsplit_once('.')
                .map(|(_, ext)| ext.to_ascii_lowercase())
                .unwrap_or_default();
            if name == BASE_FILE || SKIPPED_EXTENSIONS.contains(&extension.as_str()) {
                continue;
            }
            if let Ok(relative) = path.strip_prefix(root) {
                let parts: Vec<String> = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                found.push(parts.join("/"));
            }
        }
    }
    found.sort();
    found
}

fn is_asset_path(path: &str) -> bool {
    let top = path
        .split('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ASSET_FOLDERS.contains(&top.as_str())
}

/// What an export wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportReport {
    /// The archive.
    pub path: PathBuf,
    /// Short id of the exported version.
    pub revision: String,
    /// How many files it holds.
    pub files: usize,
}

/// What a snapshot holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SnapshotReport {
    /// The `.gvsnap` file.
    pub path: PathBuf,
    /// Short id of the base version.
    pub base: String,
    /// Changed and new files.
    pub files: Vec<String>,
    /// Deleted files.
    pub deleted: Vec<String>,
}

/// How to settle an asset changed both in the project and in a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetChoice {
    /// Stop and list the conflicts.
    #[default]
    Ask,
    /// Keep the project's version.
    Mine,
    /// Take the snapshot's version.
    Theirs,
    /// Keep both: the snapshot's material or sound gets a suffix and the
    /// objects the snapshot changed use it. Other kinds keep the project's.
    Both,
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    /// Who made the snapshot.
    pub author: String,
    /// Its message.
    pub message: String,
    /// The new version, when the import was saved (no map conflicts).
    pub version: Option<String>,
    /// Maps merged object by object.
    pub maps: Vec<MapMerge>,
    /// Files written or deleted.
    pub files: Vec<String>,
    /// Snapshot assets kept under another name, as (original, new) paths.
    pub kept_both: Vec<(String, String)>,
    /// Files changed both here and in the snapshot where ours was kept.
    pub kept_ours: Vec<String>,
}

impl Project {
    /// Writes `exports/<title>_base_<id>.zip`: the project at a version
    /// (default: the last saved one), the custom assets on this computer
    /// that match `gitvmf.lock`, and `gitvmf-base.json`.
    pub fn export(&self, version: Option<&str>) -> Result<ExportReport, ProjectError> {
        let revision = match version {
            Some(spec) => self.repo.resolve(spec)?,
            None => self.repo.head()?.ok_or(ProjectError::NothingSavedYet)?,
        };
        let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
        for path in self.repo.list_files(&revision)? {
            if let Some(bytes) = self.repo.read_file(&revision, &path)? {
                entries.push((path, bytes));
            }
        }
        // Local assets are not in history; bring the ones matching the lock.
        if self.config.assets.mode == AssetMode::Local
            && let Some(lock) = self.repo.read_file(&revision, LOCK_FILE)?
            && let Ok(lock) = parse_lock(&String::from_utf8_lossy(&lock))
        {
            for asset in lock.into_iter().filter(|asset| asset.sha256.is_some()) {
                if let Ok(bytes) = std::fs::read(self.root.join(&asset.path))
                    && Some(sha256_hex(&bytes)) == asset.sha256
                {
                    entries.push((asset.path, bytes));
                }
            }
        }
        let base = BaseInfo {
            format: FORMAT,
            revision: revision.as_str().to_owned(),
            title: self.config.project.title.clone(),
            created: now(),
            files: entries
                .iter()
                .map(|(path, bytes)| entry(path, bytes))
                .collect(),
        };
        let files = entries.len();
        entries.push((
            BASE_FILE.to_owned(),
            serde_json::to_vec_pretty(&base).unwrap_or_default(),
        ));
        let path = self.root.join(OUTPUT_FOLDER).join(format!(
            "{}_base_{}.zip",
            self.config.project.title,
            revision.short()
        ));
        write_zip(&path, &entries)?;
        Ok(ExportReport {
            path,
            revision: revision.short().to_owned(),
            files,
        })
    }
}

/// Makes a snapshot of the work in the project folder containing `dir`:
/// a project with history (changes since `from`, default the last saved
/// version) or an exported folder without history (changes since the
/// export).
pub fn create_snapshot(
    session: &Session,
    dir: &Path,
    message: &str,
    from: Option<&str>,
) -> Result<SnapshotReport, ProjectError> {
    let root = Project::find_root(dir).ok_or_else(|| ProjectError::NotFound {
        start: dir.to_path_buf(),
    })?;
    let config = ProjectConfig::load(&root.join(PROJECT_FILE))?;
    let identity = session.identity(&root)?;

    let (base, base_files): (String, HashMap<String, String>) = if root.join(".git").exists() {
        let project = Project::open(session, &root)?;
        let repo = project.history();
        let revision = match from {
            Some(spec) => repo.resolve(spec)?,
            None => repo.head()?.ok_or(ProjectError::NothingSavedYet)?,
        };
        let mut files = HashMap::new();
        for path in repo.list_files(&revision)? {
            if let Some(bytes) = repo.read_file(&revision, &path)? {
                files.insert(path, sha256_hex(&bytes));
            }
        }
        if let Some(lock) = repo.read_file(&revision, LOCK_FILE)?
            && let Ok(lock) = parse_lock(&String::from_utf8_lossy(&lock))
        {
            for asset in lock {
                if let Some(sha) = asset.sha256 {
                    files.insert(asset.path, sha);
                }
            }
        }
        (revision.as_str().to_owned(), files)
    } else {
        let text = std::fs::read_to_string(root.join(BASE_FILE))
            .map_err(|_| ProjectError::NoSnapshotBase)?;
        let info: BaseInfo =
            serde_json::from_str(&text).map_err(|_| ProjectError::NoSnapshotBase)?;
        let files = info
            .files
            .into_iter()
            .map(|file| (file.path, file.sha256))
            .collect();
        (info.revision, files)
    };

    let options = NormalizeOptions {
        cordons: config.normalize.cordons,
    };
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut listed = Vec::new();
    let on_disk = project_files(&root);
    for path in &on_disk {
        let Ok(mut bytes) = std::fs::read(root.join(path)) else {
            continue;
        };
        if categorize(path) == FileCategory::Map
            && let Ok((stored, _)) = crate::normalize::normalize(&bytes, options)
        {
            bytes = stored;
        }
        let sha = sha256_hex(&bytes);
        if base_files.get(path) == Some(&sha) {
            continue;
        }
        if !base_files.contains_key(path) && is_asset_path(path) && kind_of(path).is_none() {
            continue;
        }
        listed.push(entry(path, &bytes));
        entries.push((format!("files/{path}"), bytes));
    }
    let mut deleted: Vec<String> = base_files
        .keys()
        .filter(|path| {
            !on_disk.contains(path)
                && !(is_asset_path(path) && config.assets.mode == AssetMode::Local)
        })
        .cloned()
        .collect();
    deleted.sort();
    if listed.is_empty() && deleted.is_empty() {
        return Err(ProjectError::NothingToSave { assets: 0 });
    }
    let manifest = Manifest {
        format: FORMAT,
        base: base.clone(),
        title: config.project.title.clone(),
        author: Author {
            name: identity.name.clone(),
            email: identity.email.clone(),
        },
        message: message.trim().to_owned(),
        created: now(),
        files: listed.clone(),
        deleted: deleted.clone(),
    };
    entries.insert(
        0,
        (
            MANIFEST_FILE.to_owned(),
            serde_json::to_vec_pretty(&manifest).unwrap_or_default(),
        ),
    );
    let short: String = base.chars().take(7).collect();
    let path = root.join(OUTPUT_FOLDER).join(format!(
        "{}_{}_{short}.gvsnap",
        config.project.title,
        slug(&identity.name)
    ));
    write_zip(&path, &entries)?;
    Ok(SnapshotReport {
        path,
        base: short,
        files: listed.into_iter().map(|file| file.path).collect(),
        deleted,
    })
}

/// Reads a snapshot and checks every file against its manifest.
pub fn read_snapshot(path: &Path) -> Result<(Manifest, BTreeMap<String, Vec<u8>>), ProjectError> {
    let corrupt = |reason: String| ProjectError::BadSnapshot {
        path: path.to_path_buf(),
        reason,
    };
    let file = std::fs::File::open(path).map_err(io_error(format!("open {}", path.display())))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|error| corrupt(error.to_string()))?;
    let mut read = |name: &str| -> Result<Vec<u8>, ProjectError> {
        let mut entry = zip
            .by_name(name)
            .map_err(|_| corrupt(format!("{name} is missing")))?;
        let mut bytes = Vec::new();
        entry
            .read_to_end(&mut bytes)
            .map_err(|error| corrupt(error.to_string()))?;
        Ok(bytes)
    };
    let manifest: Manifest = serde_json::from_slice(&read(MANIFEST_FILE)?)
        .map_err(|error| corrupt(format!("manifest.json: {error}")))?;
    if manifest.format > FORMAT {
        return Err(corrupt(format!(
            "it uses format {}, newer than this gitvmf understands ({FORMAT}); update gitvmf",
            manifest.format
        )));
    }
    let mut files = BTreeMap::new();
    for file in &manifest.files {
        if file.path.contains("..") || file.path.starts_with('/') || file.path.contains(':') {
            return Err(corrupt(format!("{} is outside the project", file.path)));
        }
        let bytes = read(&format!("files/{}", file.path))?;
        if sha256_hex(&bytes) != file.sha256 {
            return Err(corrupt(format!("{} does not match its SHA-256", file.path)));
        }
        files.insert(file.path.clone(), bytes);
    }
    Ok((manifest, files))
}

/// Material and sound names an object refers to, for renaming.
fn rename_in_object(block: &mut Block, renames: &HashMap<String, String>) {
    for item in &mut block.items {
        match item {
            Item::KeyValue(pair) => {
                let lower = pair.value.to_ascii_lowercase();
                if let Some(new) = renames.get(&lower) {
                    pair.value = new.clone();
                }
            }
            Item::Block(child) => rename_in_object(child, renames),
        }
    }
}

/// The name an asset path has in maps: a material name without folder and
/// extension, or a sound path without `sound/`.
fn map_name(path: &str) -> Option<String> {
    if let Some(material) = path
        .strip_prefix("materials/")
        .and_then(|p| p.strip_suffix(".vmt"))
    {
        return Some(material.to_owned());
    }
    path.strip_prefix("sound/").map(str::to_owned)
}

impl Project {
    /// Imports a snapshot: checks it, merges its maps into the project,
    /// writes its other files and assets, and saves the result as a version
    /// written by the snapshot author. With map conflicts nothing is saved;
    /// the conflicts are left in the maps to resolve in Hammer.
    pub fn import(
        &self,
        session: &Session,
        path: &Path,
        choice: AssetChoice,
    ) -> Result<ImportReport, ProjectError> {
        let (manifest, files) = read_snapshot(path)?;
        let base = self
            .repo
            .resolve(&manifest.base)
            .map_err(|error| match error {
                VcsError::UnknownRevision { .. } => ProjectError::UnknownSnapshotBase {
                    revision: manifest.base.chars().take(7).collect(),
                },
                error => error.into(),
            })?;
        let unsaved: Vec<String> = self
            .repo
            .status()?
            .changes
            .into_iter()
            .map(|c| c.path)
            .collect();
        if !unsaved.is_empty() {
            return Err(ProjectError::UnsavedChanges { files: unsaved });
        }
        let head = self.repo.head()?.ok_or(ProjectError::NothingSavedYet)?;
        let committer = session.identity(&self.root)?;
        let base_lock: HashMap<String, String> = self
            .repo
            .read_file(&base, LOCK_FILE)?
            .and_then(|bytes| parse_lock(&String::from_utf8_lossy(&bytes)).ok())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|asset| Some((asset.path, asset.sha256?)))
            .collect();
        let read_at = |revision: &Revision, file: &str| self.repo.read_file(revision, file);

        // Asset conflicts are settled first, before anything is written.
        let mut renames: HashMap<String, String> = HashMap::new();
        let mut asset_writes: Vec<(String, Vec<u8>)> = Vec::new();
        let mut kept_both = Vec::new();
        let mut kept_ours = Vec::new();
        let mut conflicts = Vec::new();
        for (file, theirs) in files
            .iter()
            .filter(|(file, _)| categorize(file) == FileCategory::Asset)
        {
            let mine = std::fs::read(self.root.join(file)).ok();
            let base_sha = match base_lock.get(file) {
                Some(sha) => Some(sha.clone()),
                None => read_at(&base, file)?.map(|bytes| sha256_hex(&bytes)),
            };
            let mine_sha = mine.as_deref().map(sha256_hex);
            let theirs_sha = sha256_hex(theirs);
            let conflict = mine_sha.is_some()
                && mine_sha != base_sha
                && mine_sha.as_deref() != Some(theirs_sha.as_str());
            if !conflict {
                asset_writes.push((file.clone(), theirs.clone()));
                continue;
            }
            match choice {
                AssetChoice::Ask => conflicts.push(file.clone()),
                AssetChoice::Mine => kept_ours.push(file.clone()),
                AssetChoice::Theirs => asset_writes.push((file.clone(), theirs.clone())),
                AssetChoice::Both => match (map_name(file), file.rsplit_once('.')) {
                    (Some(name), Some((stem, extension))) => {
                        let suffix = slug(&manifest.author.name);
                        let renamed = format!("{stem}_{suffix}.{extension}");
                        renames.insert(name.to_ascii_lowercase(), format!("{name}_{suffix}"));
                        asset_writes.push((renamed.clone(), theirs.clone()));
                        kept_both.push((file.clone(), renamed));
                    }
                    _ => kept_ours.push(file.clone()),
                },
            }
        }
        if !conflicts.is_empty() {
            return Err(ProjectError::AssetConflicts { files: conflicts });
        }

        let options = self.normalize_options();
        let cache = self
            .repo
            .data_dir()
            .ok()
            .map(|dir| EditorStateCache::new(&dir));
        let parse = |bytes: &[u8]| -> Result<Document, ProjectError> {
            let mut document =
                Document::parse(bytes).map_err(|error| ProjectError::BadSnapshot {
                    path: path.to_path_buf(),
                    reason: error.to_string(),
                })?;
            strip_editor_state(&mut document, options);
            Ok(document)
        };
        let mut written = Vec::new();
        let mut maps = Vec::new();
        for (file, theirs) in &files {
            let category = categorize(file);
            let target = self.root.join(file);
            if category == FileCategory::Asset {
                continue;
            }
            let base_bytes = read_at(&base, file)?;
            let ours_bytes = read_at(&head, file)?;
            if category == FileCategory::Map {
                let base_doc = base_bytes
                    .as_deref()
                    .map(parse)
                    .transpose()?
                    .unwrap_or_default();
                let ours_doc = ours_bytes
                    .as_deref()
                    .map(parse)
                    .transpose()?
                    .unwrap_or_default();
                let mut theirs_doc = parse(theirs)?;
                if !renames.is_empty() {
                    let changed: Vec<u64> = crate::diff::diff_maps(&base_doc, &theirs_doc)
                        .objects
                        .iter()
                        .map(|object| object.id)
                        .collect();
                    rename_changed_objects(&mut theirs_doc, &changed, &renames);
                }
                let (merged, report) = merge_maps(&base_doc, &ours_doc, &theirs_doc);
                let mut bytes = merged.to_bytes().map_err(|error| ProjectError::Io {
                    action: format!("write {file}"),
                    source: std::io::Error::other(error),
                })?;
                if let Some(state) = cache.as_ref().and_then(|cache| cache.load(file)) {
                    bytes = restore(&bytes, &state).unwrap_or(bytes);
                }
                write_file(&target, &bytes)?;
                maps.push(MapMerge {
                    path: file.clone(),
                    report,
                });
                written.push(file.clone());
            } else if ours_bytes == base_bytes || ours_bytes.as_deref() == Some(theirs.as_slice()) {
                write_file(&target, theirs)?;
                written.push(file.clone());
            } else {
                kept_ours.push(file.clone());
            }
        }
        for file in &manifest.deleted {
            let unchanged = read_at(&head, file)? == read_at(&base, file)?;
            if unchanged && self.root.join(file).is_file() {
                std::fs::remove_file(self.root.join(file))
                    .map_err(io_error(format!("delete {file}")))?;
                written.push(file.clone());
            } else if !unchanged {
                kept_ours.push(file.clone());
            }
        }
        for (file, bytes) in &asset_writes {
            write_file(&self.root.join(file), bytes)?;
            if self.config.assets.mode != AssetMode::Local {
                written.push(file.clone());
            }
        }

        let clean = maps.iter().all(|map| map.report.is_clean());
        let mut version = None;
        if clean && !written.is_empty() {
            self.repo.stage(&written)?;
            let author = Identity {
                name: manifest.author.name.clone(),
                email: manifest.author.email.clone(),
            };
            let message = if manifest.message.is_empty() {
                format!("Snapshot from {}", manifest.author.name)
            } else {
                manifest.message.clone()
            };
            match self.repo.commit_as(&message, &author, &committer) {
                Ok(revision) => version = Some(revision.short().to_owned()),
                Err(VcsError::NothingToCommit) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(ImportReport {
            author: format!("{} <{}>", manifest.author.name, manifest.author.email),
            message: manifest.message,
            version,
            maps,
            files: written,
            kept_both,
            kept_ours,
        })
    }
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), ProjectError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(io_error(format!("create {}", parent.display())))?;
    }
    std::fs::write(path, bytes).map_err(io_error(format!("write {}", path.display())))
}

/// Points the objects a snapshot changed at the renamed assets.
fn rename_changed_objects(
    document: &mut Document,
    changed: &[u64],
    renames: &HashMap<String, String>,
) {
    fn walk(items: &mut [Item], changed: &[u64], renames: &HashMap<String, String>) {
        for item in items {
            let Item::Block(block) = item else { continue };
            let is_object = block.is_named("solid") || block.is_named("entity");
            let id = block.get("id").and_then(|id| id.trim().parse::<u64>().ok());
            if is_object && id.is_some_and(|id| changed.contains(&id)) {
                rename_in_object(block, renames);
            } else {
                walk(&mut block.items, changed, renames);
            }
        }
    }
    walk(&mut document.items, changed, renames);
}
