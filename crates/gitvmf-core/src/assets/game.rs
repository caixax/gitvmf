//! The files a game ships: its search paths (from `gameinfo.txt`) and the
//! contents of its VPK archives.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gitvmf_vmf::{Block, Document};

/// Turns a path into the form used everywhere for assets: lower case, `/`
/// separators, no leading `./` or `/`.
pub fn asset_path(path: &str) -> String {
    let path = path.trim().replace('\\', "/").to_ascii_lowercase();
    let mut path = path.as_str();
    loop {
        if let Some(rest) = path.strip_prefix("./") {
            path = rest;
        } else if let Some(rest) = path.strip_prefix('/') {
            path = rest;
        } else {
            break;
        }
    }
    path.replace("//", "/")
}

/// Everything a game can load: loose files in its search folders and the
/// files inside its VPK archives.
#[derive(Debug, Clone, Default)]
pub struct GameFiles {
    folders: Vec<PathBuf>,
    /// VPK directory files, in search path order.
    vpks: Vec<PathBuf>,
    /// Packed files by path, with the index of their VPK in `vpks`. The
    /// first VPK in search path order wins.
    packed: HashMap<String, (usize, VpkEntry)>,
}

impl GameFiles {
    /// Reads the search paths of the game in `game_dir` (the folder with
    /// `gameinfo.txt`) and lists its VPK archives. Best effort: unreadable
    /// parts are skipped.
    pub fn load(game_dir: &Path) -> GameFiles {
        GameFiles::load_on(game_dir, game_dir.parent().unwrap_or(game_dir))
    }

    /// Like [`GameFiles::load`] for a game whose engine is in another
    /// folder, such as a mod running on Source SDK Base 2013.
    pub fn load_on(game_dir: &Path, install: &Path) -> GameFiles {
        let mut files = GameFiles::default();
        let text = std::fs::read(game_dir.join("gameinfo.txt")).unwrap_or_default();
        let mut entries = search_paths(&text, game_dir, install);
        if entries.is_empty() {
            entries.push(game_dir.to_path_buf());
        }
        for entry in entries {
            let name = entry.to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".vpk") {
                let directory = PathBuf::from(format!(
                    "{}_dir.vpk",
                    &entry.to_string_lossy()[..name.len() - 4]
                ));
                let archive = if directory.is_file() {
                    directory
                } else {
                    entry
                };
                if let Ok(bytes) = std::fs::read(&archive) {
                    files.add_vpk(archive, &bytes);
                }
            } else if name.ends_with("/*") || name.ends_with("\\*") {
                let parent = entry.parent().map(Path::to_path_buf).unwrap_or_default();
                for child in std::fs::read_dir(parent).into_iter().flatten().flatten() {
                    let path = child.path();
                    if path.is_dir() {
                        files.folders.push(path);
                    } else if path
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .ends_with("_dir.vpk")
                        && let Ok(bytes) = std::fs::read(&path)
                    {
                        files.add_vpk(path, &bytes);
                    }
                }
            } else if entry.is_dir() {
                files.folders.push(entry);
            }
        }
        files
    }

    fn add_vpk(&mut self, directory: PathBuf, bytes: &[u8]) {
        let index = self.vpks.len();
        self.vpks.push(directory);
        for mut entry in vpk_directory(bytes) {
            let path = std::mem::take(&mut entry.path);
            self.packed.entry(path).or_insert((index, entry));
        }
    }

    /// Reads a file of the game, loose files first, then packed ones.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = asset_path(path);
        for folder in &self.folders {
            if let Ok(bytes) = std::fs::read(folder.join(&path)) {
                return Some(bytes);
            }
        }
        let (vpk, entry) = self.packed.get(&path)?;
        let directory = &self.vpks[*vpk];
        let (preload_at, preload_len) = entry.preload;
        let mut data = read_range(directory, preload_at, usize::from(preload_len))?;
        if entry.length > 0 {
            let source = match entry.archive {
                None => directory.clone(),
                Some(number) => archive_path(directory, number),
            };
            data.extend(read_range(&source, entry.offset, entry.length as usize)?);
        }
        Some(data)
    }

    /// Whether the game has this file, loose or packed.
    pub fn contains(&self, path: &str) -> bool {
        let path = asset_path(path);
        self.packed.contains_key(&path)
            || self
                .folders
                .iter()
                .any(|folder| folder.join(&path).is_file())
    }

    /// Number of packed files known, for diagnostics.
    pub fn packed_count(&self) -> usize {
        self.packed.len()
    }
}

/// The search path entries of a `gameinfo.txt`, resolved to full paths.
/// Entries are folders, VPK files or folders ending in `/*`.
pub fn search_paths(gameinfo: &[u8], game_dir: &Path, install: &Path) -> Vec<PathBuf> {
    let Ok(document) = Document::parse(gameinfo) else {
        return Vec::new();
    };
    let Some(paths) = document
        .blocks()
        .next()
        .and_then(|info| info.block("FileSystem"))
        .and_then(|system| system.block("SearchPaths"))
    else {
        return Vec::new();
    };
    collect(paths, game_dir, install)
}

fn collect(paths: &Block, game_dir: &Path, install: &Path) -> Vec<PathBuf> {
    let game = game_dir.to_string_lossy().replace('\\', "/");
    let base = install.to_string_lossy().replace('\\', "/");
    paths
        .key_values()
        .filter(|pair| !pair.key.to_ascii_lowercase().contains("gamebin"))
        .map(|pair| {
            let value = pair.value.replace('\\', "/");
            let resolved = if let Some(rest) = strip_token(&value, "|gameinfo_path|") {
                format!("{game}/{rest}")
            } else if let Some(rest) = strip_token(&value, "|all_source_engine_paths|") {
                format!("{base}/{rest}")
            } else {
                format!("{base}/{value}")
            };
            let resolved = resolved
                .trim_end_matches("/.")
                .trim_end_matches('/')
                .to_owned();
            PathBuf::from(resolved)
        })
        .collect()
}

fn strip_token<'a>(value: &'a str, token: &str) -> Option<&'a str> {
    value
        .get(..token.len())
        .filter(|start| start.eq_ignore_ascii_case(token))
        .map(|_| value[token.len()..].trim_start_matches('/'))
}

/// `pak01_dir.vpk` and 3 give `pak01_003.vpk`.
fn archive_path(directory: &Path, number: u16) -> PathBuf {
    let name = directory
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = name.get(..name.len().saturating_sub(8)).unwrap_or_default();
    directory.with_file_name(format!("{stem}_{number:03}.vpk"))
}

fn read_range(path: &Path, offset: u64, length: usize) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut data = vec![0; length];
    if length > 0 {
        let mut file = std::fs::File::open(path).ok()?;
        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(&mut data).ok()?;
    }
    Some(data)
}

/// A file stored in a VPK.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpkEntry {
    /// Path inside the game, lower case with `/`.
    pub path: String,
    /// The archive (`pak01_003.vpk` is 3) holding the data, `None` when it
    /// follows the directory tree in the directory file itself.
    pub archive: Option<u16>,
    /// Where the data starts in its file.
    pub offset: u64,
    /// Length of the data, without the preload bytes.
    pub length: u32,
    /// Where the preload bytes are in the directory file, and how many.
    pub preload: (u64, u16),
}

/// The file paths listed in a VPK directory file (`*_dir.vpk`, versions 1
/// and 2), lower case. Damaged data ends the list early.
pub fn vpk_entries(bytes: &[u8]) -> Vec<String> {
    vpk_directory(bytes)
        .into_iter()
        .map(|entry| entry.path)
        .collect()
}

/// The files listed in a VPK directory file, with where their data is.
/// Damaged data ends the list early.
pub fn vpk_directory(bytes: &[u8]) -> Vec<VpkEntry> {
    let read_u32 = |at: usize| -> Option<u32> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let mut entries = Vec::new();
    if read_u32(0) != Some(0x55AA_1234) {
        return entries;
    }
    let mut at = match read_u32(4) {
        Some(1) => 12,
        Some(2) => 28,
        _ => return entries,
    };
    let data_start = at as u64 + u64::from(read_u32(8).unwrap_or(0));
    let string = |at: &mut usize| -> Option<String> {
        let end = bytes.get(*at..)?.iter().position(|&b| b == 0)?;
        let text = String::from_utf8_lossy(&bytes[*at..*at + end]).into_owned();
        *at += end + 1;
        Some(text)
    };
    'extensions: while let Some(extension) = string(&mut at) {
        if extension.is_empty() {
            break;
        }
        loop {
            let Some(folder) = string(&mut at) else {
                break 'extensions;
            };
            if folder.is_empty() {
                break;
            }
            loop {
                let Some(name) = string(&mut at) else {
                    break 'extensions;
                };
                if name.is_empty() {
                    break;
                }
                // CRC (4), preload size (2), archive (2), offset (4),
                // length (4), terminator (2), then the preload data.
                let u16_at = |at: usize| {
                    bytes
                        .get(at..at + 2)
                        .map(|b| u16::from_le_bytes([b[0], b[1]]))
                };
                let (Some(preload), Some(archive), Some(offset), Some(length)) = (
                    u16_at(at + 4),
                    u16_at(at + 6),
                    read_u32(at + 8),
                    read_u32(at + 12),
                ) else {
                    break 'extensions;
                };
                let preload_at = (at + 18) as u64;
                at += 18 + usize::from(preload);
                let file = if extension.trim().is_empty() {
                    name.clone()
                } else {
                    format!("{name}.{extension}")
                };
                let full = if folder.trim().is_empty() {
                    file
                } else {
                    format!("{folder}/{file}")
                };
                let (archive, offset) = if archive == 0x7FFF {
                    (None, data_start + u64::from(offset))
                } else {
                    (Some(archive), u64::from(offset))
                };
                entries.push(VpkEntry {
                    path: asset_path(&full),
                    archive,
                    offset,
                    length,
                    preload: (preload_at, preload),
                });
            }
        }
    }
    entries
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small VPK directory file, version 1, built by hand.
    pub(crate) fn vpk(files: &[(&str, &str, &str)]) -> Vec<u8> {
        let mut tree = Vec::new();
        let mut extensions: Vec<&str> = files.iter().map(|(ext, ..)| *ext).collect();
        extensions.dedup();
        for extension in extensions {
            tree.extend(extension.as_bytes());
            tree.push(0);
            for (_, folder, name) in files.iter().filter(|(ext, ..)| *ext == extension) {
                tree.extend(folder.as_bytes());
                tree.push(0);
                tree.extend(name.as_bytes());
                tree.push(0);
                tree.extend([0u8; 4]); // CRC
                tree.extend(2u16.to_le_bytes()); // preload size
                tree.extend([0u8; 10]); // archive, offset, length
                tree.extend([0xFF, 0xFF]); // terminator
                tree.extend(*b"xy"); // preload data
                tree.push(0); // end of names in this folder
            }
            tree.push(0); // end of folders
        }
        tree.push(0); // end of extensions
        let mut bytes = Vec::new();
        bytes.extend(0x55AA_1234u32.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(u32::try_from(tree.len()).unwrap().to_le_bytes());
        bytes.extend(tree);
        bytes
    }

    #[test]
    fn reads_vpk_directories() {
        let bytes = vpk(&[
            ("vmt", "materials/brick", "brickwall001a"),
            ("vtf", "materials/brick", "brickwall001a"),
            ("mdl", "models/props", "Crate01"),
            ("txt", " ", "readme"),
        ]);
        assert_eq!(
            vpk_entries(&bytes),
            [
                "materials/brick/brickwall001a.vmt",
                "materials/brick/brickwall001a.vtf",
                "models/props/crate01.mdl",
                "readme.txt",
            ]
        );
        assert!(vpk_entries(b"not a vpk").is_empty());
    }

    #[test]
    fn resolves_search_paths() {
        let gameinfo = br#""GameInfo"
{
	game "Test"
	FileSystem
	{
		SearchPaths
		{
			game+mod			|gameinfo_path|custom/*
			game+mod			hl2mp/hl2mp_pak.vpk
			game				|all_source_engine_paths|hl2
			gamebin				|gameinfo_path|bin
			mod+mod_write		|gameinfo_path|.
		}
	}
}
"#;
        let paths = search_paths(
            gameinfo,
            Path::new("/steam/hl2dm/hl2mp"),
            Path::new("/steam/hl2dm"),
        );
        let paths: Vec<String> = paths
            .iter()
            .map(|path| path.to_string_lossy().replace('\\', "/"))
            .collect();
        assert_eq!(
            paths,
            [
                "/steam/hl2dm/hl2mp/custom/*",
                "/steam/hl2dm/hl2mp/hl2mp_pak.vpk",
                "/steam/hl2dm/hl2",
                "/steam/hl2dm/hl2mp",
            ]
        );
    }

    #[test]
    fn finds_loose_and_packed_files() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("mygame");
        std::fs::create_dir_all(game.join("materials/loose")).unwrap();
        std::fs::write(game.join("materials/loose/a.vmt"), "x").unwrap();
        std::fs::write(
            game.join("pak01_dir.vpk"),
            vpk(&[("mdl", "models/props", "crate01")]),
        )
        .unwrap();
        std::fs::write(
            game.join("gameinfo.txt"),
            "GameInfo { FileSystem { SearchPaths { game |gameinfo_path|pak01.vpk game |gameinfo_path|. } } }",
        )
        .unwrap();
        let files = GameFiles::load(&game);
        assert!(files.contains("Materials\\Loose\\A.vmt"));
        assert!(files.contains("models/props/crate01.mdl"));
        assert!(!files.contains("models/props/other.mdl"));
        assert_eq!(files.packed_count(), 1);
        assert_eq!(files.read("materials/loose/a.vmt").unwrap(), b"x");
        assert_eq!(files.read("models/props/crate01.mdl").unwrap(), b"xy");
        assert!(files.read("models/props/other.mdl").is_none());
    }

    #[test]
    fn reads_packed_data_from_archives_and_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        // Two files: one in archive 0, one after the tree.
        let mut tree = Vec::new();
        tree.extend(b"txt\0folder\0");
        for (name, archive, offset) in [("outside", 0u16, 2u32), ("inside", 0x7FFF, 0)] {
            tree.extend(name.as_bytes());
            tree.push(0);
            tree.extend([0u8; 4]);
            tree.extend(1u16.to_le_bytes());
            tree.extend(archive.to_le_bytes());
            tree.extend(offset.to_le_bytes());
            tree.extend(3u32.to_le_bytes());
            tree.extend([0xFF, 0xFF]);
            tree.push(b'>');
        }
        tree.extend([0, 0, 0]);
        let mut bytes = Vec::new();
        bytes.extend(0x55AA_1234u32.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(u32::try_from(tree.len()).unwrap().to_le_bytes());
        bytes.extend(tree);
        bytes.extend(b"abc");
        std::fs::write(dir.path().join("pak01_dir.vpk"), &bytes).unwrap();
        std::fs::write(dir.path().join("pak01_000.vpk"), b"..def").unwrap();
        let mut files = GameFiles::default();
        files.add_vpk(dir.path().join("pak01_dir.vpk"), &bytes);
        assert_eq!(files.read("folder/outside.txt").unwrap(), b">def");
        assert_eq!(files.read("folder/inside.txt").unwrap(), b">abc");
    }

    #[test]
    fn asset_paths_are_normalized() {
        assert_eq!(
            asset_path(" .\\Materials//Brick/A.VMT"),
            "materials/brick/a.vmt"
        );
        assert_eq!(asset_path("/sound/x.wav"), "sound/x.wav");
    }
}
