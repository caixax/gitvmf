//! Asset tracking: which materials, models and sounds the maps need, where
//! each one comes from, and the `gitvmf.lock` that records the custom ones.
//!
//! References are collected from every map source, then followed: a
//! material leads to its textures, a model to its data files and materials.
//! Each asset is **custom** when it is in the project folder (which is laid
//! out like a game folder: `materials/`, `models/`, `sound/`), **stock**
//! when the game ships it, and **missing** otherwise. Only custom and
//! missing assets go to the lock file; stock ones too when the project sets
//! `ignore_stock = false`.

pub mod deps;
pub mod game;
pub mod preview;
pub mod refs;
pub mod vtf;

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use deps::{material_dependencies, model_companions, model_materials};
use game::GameFiles;
use refs::{AssetKind, AssetRef};

/// File name of the lock file.
pub const LOCK_FILE: &str = "gitvmf.lock";

/// How many users of an asset are remembered by name.
const USED_BY_LIMIT: usize = 10;

/// Where an asset comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetStatus {
    /// In the project folder.
    Custom,
    /// Shipped with the game.
    Stock,
    /// Nowhere to be found.
    Missing,
    /// Not in the project folder, and the game was not found to tell.
    Unknown,
}

/// One asset found by a scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetEntry {
    /// Path inside the game, lower case with `/`.
    pub path: String,
    /// What kind of file it is.
    pub kind: AssetKind,
    /// Where it comes from.
    pub status: AssetStatus,
    /// File size of a custom asset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// SHA-256 of a custom asset, in hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The first things that need it, such as `mapsrc/cave.vmf: solid 12`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_by: Vec<String>,
    /// How many things need it in total.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub uses: usize,
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

/// The assets of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AssetScan {
    /// Every asset found, sorted by path.
    pub assets: Vec<AssetEntry>,
    /// Whether the game was found, so stock assets could be told apart.
    pub game_found: bool,
}

impl AssetScan {
    /// How many assets have a status.
    pub fn count(&self, status: AssetStatus) -> usize {
        self.assets
            .iter()
            .filter(|asset| asset.status == status)
            .count()
    }
}

/// Finds every asset the given maps need. `root` is the project folder;
/// `game` lists what the game ships, when the game was found.
pub fn scan(root: &Path, maps: &[(String, Vec<u8>)], game: Option<&GameFiles>) -> AssetScan {
    let mut queue: VecDeque<AssetRef> = VecDeque::new();
    for (path, bytes) in maps {
        if let Ok(document) = gitvmf_vmf::Document::parse(bytes) {
            queue.extend(refs::map_references(&document, path));
        }
    }
    let mut found: BTreeMap<String, AssetEntry> = BTreeMap::new();
    while let Some(reference) = queue.pop_front() {
        if let Some(entry) = found.get_mut(&reference.path) {
            entry.uses += 1;
            if entry.used_by.len() < USED_BY_LIMIT && !entry.used_by.contains(&reference.used_by) {
                entry.used_by.push(reference.used_by);
            }
            continue;
        }
        let local = root.join(&reference.path);
        let status = if local.is_file() {
            AssetStatus::Custom
        } else {
            match game {
                Some(game) if game.contains(&reference.path) => AssetStatus::Stock,
                Some(_) => AssetStatus::Missing,
                None => AssetStatus::Unknown,
            }
        };
        let mut entry = AssetEntry {
            path: reference.path.clone(),
            kind: reference.kind,
            status,
            size: None,
            sha256: None,
            used_by: vec![reference.used_by],
            uses: 1,
        };
        if status == AssetStatus::Custom
            && let Ok(bytes) = std::fs::read(&local)
        {
            entry.size = Some(bytes.len() as u64);
            entry.sha256 = Some(sha256_hex(&bytes));
            let exists = |path: &str| {
                root.join(path).is_file() || game.is_some_and(|game| game.contains(path))
            };
            let mut need = |path: String, kind| {
                queue.push_back(AssetRef {
                    path,
                    kind,
                    used_by: reference.path.clone(),
                });
            };
            match reference.kind {
                AssetKind::Material => {
                    for (path, kind) in material_dependencies(&String::from_utf8_lossy(&bytes)) {
                        need(path, kind);
                    }
                }
                AssetKind::Model => {
                    for (path, required) in model_companions(&reference.path) {
                        if required || root.join(&path).is_file() {
                            need(path, AssetKind::ModelData);
                        }
                    }
                    for candidates in model_materials(&bytes) {
                        let chosen = candidates
                            .iter()
                            .find(|candidate| exists(candidate))
                            .or(candidates.first());
                        if let Some(path) = chosen {
                            need(path.clone(), AssetKind::Material);
                        }
                    }
                }
                _ => {}
            }
        }
        found.insert(reference.path, entry);
    }
    AssetScan {
        assets: found.into_values().collect(),
        game_found: game.is_some(),
    }
}

/// SHA-256 of some bytes, in lower case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug, Serialize, Deserialize)]
struct LockFile {
    version: u32,
    #[serde(default, rename = "asset")]
    assets: Vec<LockEntry>,
}

/// One asset in `gitvmf.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockEntry {
    /// Path inside the game.
    pub path: String,
    /// What kind of file it is.
    pub kind: AssetKind,
    /// Where it came from when scanned.
    pub status: AssetStatus,
    /// File size of a custom asset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// SHA-256 of a custom asset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

const LOCK_VERSION: u32 = 1;

/// The text of `gitvmf.lock` for a scan. Stock assets are left out unless
/// `include_stock`.
pub fn lock_text(scan: &AssetScan, include_stock: bool) -> String {
    let lock = LockFile {
        version: LOCK_VERSION,
        assets: scan
            .assets
            .iter()
            .filter(|asset| include_stock || asset.status != AssetStatus::Stock)
            .map(|asset| LockEntry {
                path: asset.path.clone(),
                kind: asset.kind,
                status: asset.status,
                size: asset.size,
                sha256: asset.sha256.clone(),
            })
            .collect(),
    };
    let body = toml::to_string(&lock).unwrap_or_default();
    format!(
        "# Assets the maps of this project need, written by gitvmf assets scan.\n# Do not edit by hand.\n\n{body}"
    )
}

/// Reads the entries of a `gitvmf.lock` text.
pub fn parse_lock(text: &str) -> Result<Vec<LockEntry>, String> {
    let lock: LockFile = toml::from_str(text).map_err(|error| error.to_string())?;
    Ok(lock.assets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, path: &str, bytes: &[u8]) {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn scan_follows_materials_and_models_and_classifies() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let game_dir = dir.path().join("game/mygame");
        // Custom content in the project.
        write(&root, "materials/gitvmf_test/metal_door.vmt", b"LightmappedGeneric { $basetexture gitvmf_test/metal_door $bumpmap gitvmf_test/missing_normal }");
        write(&root, "materials/gitvmf_test/metal_door.vtf", b"VTF");
        write(
            &root,
            "models/gitvmf_test/crate01.mdl",
            &deps::tests::model(&["models/gitvmf_test/"], &["crate01"]),
        );
        write(&root, "models/gitvmf_test/crate01.vvd", b"vvd");
        write(&root, "models/gitvmf_test/crate01.phy", b"phy");
        // Stock content in the game.
        write(
            &game_dir,
            "gameinfo.txt",
            b"GameInfo { FileSystem { SearchPaths { game |gameinfo_path|. } } }",
        );
        write(&game_dir, "materials/gitvmf_test/button_panel.vmt", b"x");
        let game = GameFiles::load(&game_dir);

        let map = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vmf/entities.vmf"),
        )
        .unwrap();
        let result = scan(&root, &[("mapsrc/cave.vmf".into(), map)], Some(&game));
        let status = |path: &str| {
            result
                .assets
                .iter()
                .find(|asset| asset.path == path)
                .map(|asset| asset.status)
        };
        assert_eq!(
            status("materials/gitvmf_test/metal_door.vmt"),
            Some(AssetStatus::Custom)
        );
        assert_eq!(
            status("materials/gitvmf_test/metal_door.vtf"),
            Some(AssetStatus::Custom)
        );
        assert_eq!(
            status("materials/gitvmf_test/missing_normal.vtf"),
            Some(AssetStatus::Missing)
        );
        assert_eq!(
            status("materials/gitvmf_test/button_panel.vmt"),
            Some(AssetStatus::Stock)
        );
        assert_eq!(
            status("models/gitvmf_test/crate01.mdl"),
            Some(AssetStatus::Custom)
        );
        assert_eq!(
            status("models/gitvmf_test/crate01.vvd"),
            Some(AssetStatus::Custom)
        );
        assert_eq!(
            status("models/gitvmf_test/crate01.phy"),
            Some(AssetStatus::Custom)
        );
        assert_eq!(
            status("models/gitvmf_test/crate01.dx90.vtx"),
            Some(AssetStatus::Missing)
        );
        assert_eq!(status("models/gitvmf_test/crate01.ani"), None);
        assert_eq!(
            status("materials/models/gitvmf_test/crate01.vmt"),
            Some(AssetStatus::Missing)
        );
        assert_eq!(
            status("sound/gitvmf_test/alarm_loop.wav"),
            Some(AssetStatus::Missing)
        );
        let texture = result
            .assets
            .iter()
            .find(|a| a.path.ends_with("metal_door.vtf"))
            .unwrap();
        assert_eq!(texture.used_by, ["materials/gitvmf_test/metal_door.vmt"]);
        assert_eq!(texture.sha256.as_deref(), Some(sha256_hex(b"VTF").as_str()));
        let door = result
            .assets
            .iter()
            .find(|a| a.path.ends_with("metal_door.vmt"))
            .unwrap();
        assert_eq!(door.uses, 6);
        assert_eq!(door.used_by, ["mapsrc/cave.vmf: solid 7"]);

        let lock = lock_text(&result, false);
        let entries = parse_lock(&lock).unwrap();
        assert!(
            entries
                .iter()
                .all(|entry| entry.status != AssetStatus::Stock)
        );
        assert!(
            entries
                .iter()
                .any(|entry| entry.path.ends_with("metal_door.vtf") && entry.size == Some(3))
        );
        assert!(parse_lock(&lock_text(&result, true)).unwrap().len() > entries.len());

        // Without the game, what is not in the project is unknown.
        let unknown = scan(
            &root,
            &[(
                "cave.vmf".into(),
                std::fs::read(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../tests/fixtures/vmf/entities.vmf"),
                )
                .unwrap(),
            )],
            None,
        );
        assert!(!unknown.game_found);
        assert!(
            unknown
                .assets
                .iter()
                .all(|asset| asset.status != AssetStatus::Missing)
        );
    }

    #[test]
    fn sha256_is_hex() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
