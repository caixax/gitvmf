//! Finding Steam, its library folders and where apps are installed.

use std::path::{Path, PathBuf};

use gitvmf_vmf::{Block, Document, Item};

/// Finds the Steam folder: the configured one if given, otherwise the one
/// registered in Windows or a usual install location. Only folders with a
/// `steamapps` folder count.
pub fn find_steam_root(configured: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = configured {
        return Some(path.to_path_buf());
    }
    candidate_roots()
        .into_iter()
        .find(|root| root.join("steamapps").is_dir())
}

#[cfg(windows)]
fn candidate_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let registered = [
        (
            windows_registry::CURRENT_USER,
            "Software\\Valve\\Steam",
            "SteamPath",
        ),
        (
            windows_registry::LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Valve\\Steam",
            "InstallPath",
        ),
        (
            windows_registry::LOCAL_MACHINE,
            "SOFTWARE\\Valve\\Steam",
            "InstallPath",
        ),
    ];
    for (hive, key, value) in registered {
        if let Ok(path) = hive.open(key).and_then(|key| key.get_string(value)) {
            roots.push(PathBuf::from(path.replace('/', "\\")));
        }
    }
    roots.push(PathBuf::from("C:\\Program Files (x86)\\Steam"));
    roots.push(PathBuf::from("C:\\Program Files\\Steam"));
    roots
}

#[cfg(not(windows))]
fn candidate_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    vec![
        home.join(".local/share/Steam"),
        home.join(".steam/steam"),
        home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
    ]
}

/// The library folders of a Steam install: the Steam folder itself plus
/// those listed in `libraryfolders.vdf`, without duplicates.
pub fn library_folders(root: &Path) -> Vec<PathBuf> {
    let mut listed = Vec::new();
    for file in [
        root.join("steamapps").join("libraryfolders.vdf"),
        root.join("config").join("libraryfolders.vdf"),
    ] {
        if let Ok(text) = std::fs::read(&file) {
            listed = parse_library_folders(&text);
            break;
        }
    }
    // The registry may spell the Steam folder in lower case; prefer the
    // spelling Steam writes in libraryfolders.vdf.
    let root_key = path_key(root);
    let root = listed
        .iter()
        .find(|library| path_key(library) == root_key)
        .cloned()
        .unwrap_or_else(|| root.to_path_buf());
    let mut libraries = vec![root];
    libraries.extend(listed);
    dedup_paths(libraries)
}

/// Reads the library paths from `libraryfolders.vdf`, in the current format
/// (`"0" { "path" "..." }`) or the old one (`"1" "D:\\SteamLibrary"`).
pub fn parse_library_folders(bytes: &[u8]) -> Vec<PathBuf> {
    let Ok(document) = Document::parse(bytes) else {
        return Vec::new();
    };
    let Some(root) = document.blocks().next() else {
        return Vec::new();
    };
    root.items
        .iter()
        .filter_map(|item| match item {
            Item::Block(block) if is_index(&block.name) => block.get("path").map(unescape),
            Item::KeyValue(pair) if is_index(&pair.key) => Some(unescape(&pair.value)),
            _ => None,
        })
        .map(PathBuf::from)
        .collect()
}

/// The `installdir` of an app from its `appmanifest_<id>.acf`, if the app
/// is installed in that library.
pub fn app_install_dir(library: &Path, app_id: u32) -> Option<String> {
    let manifest = library
        .join("steamapps")
        .join(format!("appmanifest_{app_id}.acf"));
    let bytes = std::fs::read(manifest).ok()?;
    let document = Document::parse(&bytes).ok()?;
    let state: &Block = document.blocks().next()?;
    state
        .get("installdir")
        .map(unescape)
        .filter(|dir| !dir.is_empty())
}

fn is_index(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Steam files escape backslashes and quotes inside quoted strings.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Removes repeated folders, comparing them the way the platform does.
pub(crate) fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = std::collections::HashSet::new();
    paths
        .into_iter()
        .filter(|path| seen.insert(path_key(path)))
        .collect()
}

fn path_key(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text.trim_end_matches(['/', '\\']);
    if cfg!(windows) {
        text.replace('/', "\\").to_lowercase()
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_current_library_folders() {
        let vdf = br#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"220"		"5000"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}
"#;
        assert_eq!(
            parse_library_folders(vdf),
            [
                PathBuf::from("C:\\Program Files (x86)\\Steam"),
                PathBuf::from("D:\\SteamLibrary")
            ]
        );
    }

    #[test]
    fn parses_old_library_folders() {
        let vdf = br#""LibraryFolders"
{
	"TimeNextStatsReport"		"1600000000"
	"ContentStatsID"		"-123"
	"1"		"E:\\Games\\Steam"
}
"#;
        assert_eq!(
            parse_library_folders(vdf),
            [PathBuf::from("E:\\Games\\Steam")]
        );
        assert!(parse_library_folders(b"not { valid").is_empty());
    }

    #[test]
    fn reads_install_dir_from_app_manifest() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("steamapps")).unwrap();
        std::fs::write(
            dir.path().join("steamapps/appmanifest_320.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"320\"\n\t\"installdir\"\t\t\"Half-Life 2 Deathmatch\"\n}\n",
        )
        .unwrap();
        assert_eq!(
            app_install_dir(dir.path(), 320).as_deref(),
            Some("Half-Life 2 Deathmatch")
        );
        assert_eq!(app_install_dir(dir.path(), 440), None);
    }

    #[test]
    fn duplicate_folders_are_removed() {
        let paths = dedup_paths(vec![
            PathBuf::from("/steam"),
            PathBuf::from("/steam/"),
            PathBuf::from("/other"),
        ]);
        assert_eq!(paths, [PathBuf::from("/steam"), PathBuf::from("/other")]);
    }

    #[test]
    fn configured_root_wins() {
        assert_eq!(
            find_steam_root(Some(Path::new("/custom/steam"))),
            Some(PathBuf::from("/custom/steam"))
        );
    }
}
