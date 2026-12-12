//! The stored form of map sources.
//!
//! Hammer rewrites some data on every save that says nothing about the map:
//! the save counter, the editor build, the grid settings and the camera
//! positions (and, unless the project says otherwise, the cordons). Before a
//! map is stored, that editor state is removed, so opening and saving a map
//! without changing it produces no difference. Nothing else is touched:
//! objects are never reordered and every other byte stays as it was.
//!
//! The removed editor state is kept per computer (see [`EditorStateCache`])
//! and put back when a map is written to disk again, so each mapper keeps
//! their own cameras and grid settings across saves and branch switches.

use std::path::{Path, PathBuf};

use gitvmf_vmf::{Document, Item, ParseError, WriteError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::CordonHandling;

/// Top level blocks that only hold editor state.
pub const EDITOR_BLOCKS: [&str; 2] = ["viewsettings", "cameras"];

/// Top level cordon blocks (old and new style).
pub const CORDON_BLOCKS: [&str; 2] = ["cordon", "cordons"];

/// Keys that Hammer changes on every save, by the block they are in.
pub const EDITOR_KEYS: [(&str, &str); 3] = [
    ("versioninfo", "editorbuild"),
    ("versioninfo", "mapversion"),
    ("world", "mapversion"),
];

/// What counts as editor state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NormalizeOptions {
    /// Whether cordons are editor state.
    pub cordons: CordonHandling,
}

/// Editor state removed from a map.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorState {
    /// The removed items, top level ones first, each in file order.
    pub items: Vec<RemovedItem>,
}

/// One removed key or block and where it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemovedItem {
    /// The block it was in (`versioninfo`, `world`), `None` at the top
    /// level.
    pub parent: Option<String>,
    /// Its position among the items of its parent in the original map.
    pub index: usize,
    /// The item as KeyValues text, with its original formatting.
    pub text: String,
}

/// A map cannot be normalized.
#[derive(Debug, Error)]
pub enum NormalizeError {
    /// The map does not parse.
    #[error("the map cannot be read: {0}")]
    Parse(#[from] ParseError),
    /// The map cannot be written back.
    #[error("the map cannot be written: {0}")]
    Write(#[from] WriteError),
}

fn is_editor_block(item: &Item, options: NormalizeOptions) -> bool {
    let Some(block) = item.as_block() else {
        return false;
    };
    EDITOR_BLOCKS.iter().any(|name| block.is_named(name))
        || (options.cordons == CordonHandling::Local
            && CORDON_BLOCKS.iter().any(|name| block.is_named(name)))
}

/// Removes the editor state from a parsed map and returns it.
pub fn strip_editor_state(document: &mut Document, options: NormalizeOptions) -> EditorState {
    let newline = document.newline();
    let mut state = EditorState::default();

    let items = std::mem::take(&mut document.items);
    for (index, item) in items.into_iter().enumerate() {
        if is_editor_block(&item, options) {
            state.items.push(RemovedItem {
                parent: None,
                index,
                text: item_text(&item, newline),
            });
        } else {
            document.items.push(item);
        }
    }

    for parent in ["versioninfo", "world"] {
        let Some(block) = document.block_mut(parent) else {
            continue;
        };
        let items = std::mem::take(&mut block.items);
        for (index, item) in items.into_iter().enumerate() {
            let volatile = item.as_key_value().is_some_and(|pair| {
                EDITOR_KEYS
                    .iter()
                    .any(|(block, key)| *block == parent && pair.is_key(key))
            });
            if volatile {
                state.items.push(RemovedItem {
                    parent: Some(parent.to_owned()),
                    index,
                    text: item_text(&item, newline),
                });
            } else {
                block.items.push(item);
            }
        }
    }
    state
}

/// Puts editor state back into a map. When the map is the one the state was
/// removed from, the result is identical to the original. Otherwise items go
/// back to the same positions as far as possible.
pub fn restore_editor_state(document: &mut Document, state: &EditorState) {
    for item in state.items.iter().filter(|item| item.parent.is_some()) {
        let parent = item.parent.as_deref().unwrap_or_default();
        let Some(block) = document.block_mut(parent) else {
            continue;
        };
        if let Some(restored) = parse_item(&item.text) {
            let index = item.index.min(block.items.len());
            block.items.insert(index, restored);
        }
    }
    for item in state.items.iter().filter(|item| item.parent.is_none()) {
        if let Some(restored) = parse_item(&item.text) {
            let index = item.index.min(document.items.len());
            document.items.insert(index, restored);
        }
    }
}

/// Normalizes map file contents. Returns the stored form and the removed
/// editor state.
pub fn normalize(
    bytes: &[u8],
    options: NormalizeOptions,
) -> Result<(Vec<u8>, EditorState), NormalizeError> {
    let mut document = Document::parse(bytes)?;
    let state = strip_editor_state(&mut document, options);
    Ok((document.to_bytes()?, state))
}

/// Puts editor state back into stored map contents.
pub fn restore(bytes: &[u8], state: &EditorState) -> Result<Vec<u8>, NormalizeError> {
    if state.items.is_empty() {
        return Ok(bytes.to_vec());
    }
    let mut document = Document::parse(bytes)?;
    restore_editor_state(&mut document, state);
    Ok(document.to_bytes()?)
}

/// Writes one item on its own, keeping its formatting.
fn item_text(item: &Item, newline: gitvmf_vmf::Newline) -> String {
    let mut document = Document::new();
    document.set_newline(newline);
    document.items.push(item.clone());
    // Parsed items never contain quotes, the only thing writing can reject.
    document.to_text().unwrap_or_default()
}

fn parse_item(text: &str) -> Option<Item> {
    Document::parse_str(text).ok()?.items.into_iter().next()
}

/// The editor state of each map on this computer, kept inside the
/// repository data folder (`.git/gitvmf/editor-state`), never saved.
#[derive(Debug, Clone)]
pub struct EditorStateCache {
    dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    path: String,
    state: EditorState,
}

const CACHE_VERSION: u32 = 1;

impl EditorStateCache {
    /// The cache of a repository, given its data folder.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("gitvmf").join("editor-state"),
        }
    }

    fn file(&self, map_path: &str) -> PathBuf {
        let name: String = map_path
            .bytes()
            .map(|byte| match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => {
                    char::from(byte).to_string()
                }
                _ => format!("%{byte:02X}"),
            })
            .collect();
        self.dir.join(format!("{name}.json"))
    }

    /// The editor state last seen for a map, if any.
    pub fn load(&self, map_path: &str) -> Option<EditorState> {
        let text = std::fs::read_to_string(self.file(map_path)).ok()?;
        let file: CacheFile = serde_json::from_str(&text).ok()?;
        (file.version == CACHE_VERSION && file.path == map_path).then_some(file.state)
    }

    /// Remembers the editor state of a map. An empty state is not stored,
    /// so a map without editor state never wipes what was remembered.
    pub fn store(&self, map_path: &str, state: &EditorState) -> std::io::Result<()> {
        if state.items.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir)?;
        let file = CacheFile {
            version: CACHE_VERSION,
            path: map_path.to_owned(),
            state: state.clone(),
        };
        let text = serde_json::to_string(&file).map_err(std::io::Error::other)?;
        std::fs::write(self.file(map_path), text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/vmf")
            .join(name);
        std::fs::read(path).unwrap()
    }

    const FIXTURES: [&str; 8] = [
        "minimal.vmf",
        "brushes.vmf",
        "displacement.vmf",
        "entities.vmf",
        "visgroups.vmf",
        "hammerplusplus.vmf",
        "windows1252.vmf",
        "formatting.vmf",
    ];

    fn options(cordons: CordonHandling) -> NormalizeOptions {
        NormalizeOptions { cordons }
    }

    #[test]
    fn strip_then_restore_gives_back_every_fixture_exactly() {
        for cordons in [CordonHandling::Local, CordonHandling::Saved] {
            for name in FIXTURES {
                let original = fixture(name);
                let (stored, state) = normalize(&original, options(cordons)).unwrap();
                assert_eq!(restore(&stored, &state).unwrap(), original, "{name}");
                // Normalizing twice changes nothing more.
                let (again, empty) = normalize(&stored, options(cordons)).unwrap();
                assert_eq!(again, stored, "{name}");
                assert!(empty.items.is_empty(), "{name}");
            }
        }
    }

    #[test]
    fn removes_only_editor_state() {
        let (stored, state) =
            normalize(&fixture("brushes.vmf"), options(CordonHandling::Local)).unwrap();
        let document = Document::parse(&stored).unwrap();
        for name in ["viewsettings", "cameras", "cordon"] {
            assert!(document.block(name).is_none(), "{name}");
        }
        let version = document.block("versioninfo").unwrap();
        assert_eq!(version.get("mapversion"), None);
        assert_eq!(version.get("editorbuild"), None);
        assert_eq!(version.get("editorversion"), Some("400"));
        let world = document.world().unwrap();
        assert_eq!(world.get("mapversion"), None);
        assert_eq!(world.skyname(), Some("sky_gitvmf_test"));
        assert_eq!(world.solids().count(), 4);
        assert_eq!(state.items.len(), 6);

        let (kept, _) = normalize(
            &fixture("hammerplusplus.vmf"),
            options(CordonHandling::Saved),
        )
        .unwrap();
        assert!(Document::parse(&kept).unwrap().block("cordons").is_some());
    }

    #[test]
    fn resaving_without_changes_gives_the_same_stored_form() {
        let original = fixture("entities.vmf");
        let text = String::from_utf8(original.clone()).unwrap();
        // What Hammer changes when a map is opened and saved again.
        let resaved = text
            .replace("\"mapversion\" \"12\"", "\"mapversion\" \"13\"")
            .replace("\"editorbuild\" \"9540\"", "\"editorbuild\" \"9600\"")
            .replace("\"nGridSpacing\" \"16\"", "\"nGridSpacing\" \"64\"")
            .replace("[-512 -384 256]", "[100 200 300]");
        assert_ne!(resaved.as_bytes(), original.as_slice());
        let options = options(CordonHandling::Local);
        assert_eq!(
            normalize(resaved.as_bytes(), options).unwrap().0,
            normalize(&original, options).unwrap().0
        );
    }

    #[test]
    fn state_moves_to_a_changed_map() {
        let original = fixture("brushes.vmf");
        let (stored, state) = normalize(&original, options(CordonHandling::Local)).unwrap();
        let mut document = Document::parse(&stored).unwrap();
        document.items.remove(document.items.len() - 1);
        let changed = document.to_bytes().unwrap();
        let restored = Document::parse(&restore(&changed, &state).unwrap()).unwrap();
        assert!(restored.block("cameras").is_some());
        assert!(restored.block("viewsettings").is_some());
        assert_eq!(
            restored.block("versioninfo").unwrap().get("mapversion"),
            Some("12")
        );
    }

    #[test]
    fn cache_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let cache = EditorStateCache::new(dir.path());
        let (_, state) =
            normalize(&fixture("brushes.vmf"), options(CordonHandling::Local)).unwrap();
        assert_eq!(cache.load("mapsrc/a b.vmf"), None);
        cache.store("mapsrc/a b.vmf", &state).unwrap();
        assert_eq!(cache.load("mapsrc/a b.vmf"), Some(state));
        assert_eq!(cache.load("mapsrc/other.vmf"), None);
        cache
            .store("mapsrc/a b.vmf", &EditorState::default())
            .unwrap();
        assert!(cache.load("mapsrc/a b.vmf").is_some());
        assert!(
            dir.path()
                .join("gitvmf/editor-state/mapsrc%2Fa%20b.vmf.json")
                .is_file()
        );
    }
}
