//! Detection of Steam, installed Source games, Hammer and the compilers,
//! combined with the manual overrides from `user.toml`.
//!
//! Detection is best effort and cheap (a few small files are read), so it
//! runs whenever it is needed instead of being stored.

mod games;
mod steam;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config::{GameSettings, UserConfig};

pub use games::{KNOWN_GAMES, KnownGame, Provider, TOOL_DIRS, Tool, known_game};
pub use steam::{app_install_dir, find_steam_root, library_folders, parse_library_folders};

/// Where a value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Found automatically.
    Detected,
    /// Set in `user.toml`.
    Configured,
}

/// Where a tool is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolLocation {
    /// The executable.
    pub path: PathBuf,
    /// Whether it was found or configured.
    pub origin: Origin,
    /// Whether the file exists. Configured paths are kept even when they
    /// do not, so the problem can be reported.
    pub exists: bool,
}

/// An installed game with the tools found for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameInstall {
    /// Game id, the game folder name.
    pub id: String,
    /// Display name.
    pub name: String,
    /// The folder holding gameinfo.txt, when known.
    pub game_dir: Option<PathBuf>,
    /// The folder of the engine the game runs on, which the search paths
    /// in gameinfo.txt are relative to: the game's install folder, or for
    /// a mod the base it runs on (such as Source SDK Base 2013).
    pub engine_dir: Option<PathBuf>,
    /// Whether the game was found or only configured.
    pub origin: Origin,
    /// The tools that were found or configured.
    pub tools: BTreeMap<Tool, ToolLocation>,
    /// The game program, used to build cubemaps.
    pub executable: Option<PathBuf>,
}

impl GameInstall {
    /// The editor to open maps with: a configured `hammer`, else Hammer++
    /// when installed, else Hammer.
    pub fn editor(&self) -> Option<&ToolLocation> {
        let hammer = self.tools.get(&Tool::Hammer);
        if let Some(configured) = hammer.filter(|tool| tool.origin == Origin::Configured) {
            return Some(configured);
        }
        self.tools.get(&Tool::HammerPlusPlus).or(hammer)
    }

    /// Whether the game folder exists on disk.
    pub fn is_installed(&self) -> bool {
        self.game_dir
            .as_deref()
            .is_some_and(|dir| dir.join("gameinfo.txt").is_file())
    }
}

/// Everything detected on this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Environment {
    /// The Steam folder, if found or configured.
    pub steam_root: Option<PathBuf>,
    /// Steam library folders.
    pub libraries: Vec<PathBuf>,
    /// Installed or configured games: known games first, in a fixed
    /// order, then configured ones by id.
    pub games: Vec<GameInstall>,
}

impl Environment {
    /// Detects Steam and games, applying the overrides of `user`.
    pub fn detect(user: &UserConfig) -> Environment {
        let root = find_steam_root(user.steam.path.as_deref());
        Environment::detect_from(root, user)
    }

    /// Like [`Environment::detect`] with a given Steam folder (or none).
    pub fn detect_from(steam_root: Option<PathBuf>, user: &UserConfig) -> Environment {
        let mut libraries = steam_root
            .as_deref()
            .map(library_folders)
            .unwrap_or_default();
        // The first library is the Steam folder itself, spelled as Steam does.
        let steam_root = steam_root.and(libraries.first().cloned());
        libraries.extend(user.steam.libraries.iter().cloned());
        let libraries = steam::dedup_paths(libraries);

        let mut games = Vec::new();
        for known in KNOWN_GAMES {
            let detected = detect_known_game(known, &libraries);
            let settings = user.games.get(known.id);
            if detected.is_none() && settings.is_none() {
                continue;
            }
            let mut game = detected.unwrap_or_else(|| GameInstall {
                id: known.id.to_owned(),
                name: known.name.to_owned(),
                game_dir: None,
                engine_dir: None,
                origin: Origin::Configured,
                tools: BTreeMap::new(),
                executable: None,
            });
            if let Some(settings) = settings {
                apply_settings(&mut game, settings, &libraries);
            }
            games.push(game);
        }
        for (id, settings) in &user.games {
            if known_game(id).is_some() {
                continue;
            }
            let mut game = GameInstall {
                id: id.clone(),
                name: id.clone(),
                game_dir: None,
                engine_dir: None,
                origin: Origin::Configured,
                tools: BTreeMap::new(),
                executable: None,
            };
            apply_settings(&mut game, settings, &libraries);
            games.push(game);
        }
        let mut found = discover_games(&libraries, &games);
        found.sort_by_key(|game| game.name.to_lowercase());
        games.extend(found);
        Environment {
            steam_root,
            libraries,
            games,
        }
    }

    /// The game with this id, if found or configured.
    pub fn game(&self, id: &str) -> Option<&GameInstall> {
        self.games.iter().find(|game| game.id == id)
    }
}

fn detect_known_game(known: &KnownGame, libraries: &[PathBuf]) -> Option<GameInstall> {
    let install = libraries.iter().find_map(|library| {
        let install = app_folder(library, known.app_id, known.install_dir);
        install
            .join(known.id)
            .join("gameinfo.txt")
            .is_file()
            .then_some(install)
    })?;
    let mut tools = find_tools(&install);
    for provider in known.tool_providers {
        if tools.len() >= Tool::ALL.len() - 1 {
            break;
        }
        for library in libraries {
            let provider_install = app_folder(library, provider.app_id, provider.install_dir);
            for (tool, location) in find_tools(&provider_install) {
                tools.entry(tool).or_insert(location);
            }
        }
    }
    Some(GameInstall {
        id: known.id.to_owned(),
        name: known.name.to_owned(),
        game_dir: Some(install.join(known.id)),
        engine_dir: Some(install.clone()),
        origin: Origin::Detected,
        tools,
        executable: find_executable(&install, known.id),
    })
}

/// The install folder of an app in a library, from its manifest when there
/// is one, else from the default folder name.
fn app_folder(library: &Path, app_id: u32, default_dir: &str) -> PathBuf {
    let dir = app_install_dir(library, app_id).unwrap_or_else(|| default_dir.to_owned());
    library.join("steamapps").join("common").join(dir)
}

/// The game program in an install folder, 64-bit builds first.
fn find_executable(install: &Path, id: &str) -> Option<PathBuf> {
    [
        format!("{id}_win64.exe"),
        "hl2_win64.exe".to_owned(),
        format!("{id}.exe"),
        "hl2.exe".to_owned(),
        "bin/win64/gmod.exe".to_owned(),
        "gmod.exe".to_owned(),
    ]
    .iter()
    .map(|name| install.join(name))
    .find(|path| path.is_file())
}

/// Tools found in the usual folders of an install.
fn find_tools(install: &Path) -> BTreeMap<Tool, ToolLocation> {
    let mut tools = BTreeMap::new();
    for dir in TOOL_DIRS {
        let dir = dir
            .split('/')
            .fold(install.to_path_buf(), |path, part| path.join(part));
        if !dir.is_dir() {
            continue;
        }
        for tool in Tool::ALL {
            let path = dir.join(tool.file_name());
            if !tools.contains_key(&tool) && path.is_file() {
                tools.insert(
                    tool,
                    ToolLocation {
                        path,
                        origin: Origin::Detected,
                        exists: true,
                    },
                );
            }
        }
    }
    tools
}

/// Other Source games and mods in the Steam libraries: every folder with
/// a gameinfo.txt one level inside an installed app, and every mod in
/// `steamapps/sourcemods`. Games already in `known` are left out, and so
/// are extra content folders of a game (DLC and update folders, which have
/// a gameinfo.txt with the same game name).
fn discover_games(libraries: &[PathBuf], known: &[GameInstall]) -> Vec<GameInstall> {
    // Folders that hold a gameinfo.txt but are not games to map for.
    const SKIPPED: [&str; 5] = ["bin", "platform", "sourcetest", "sdktools", "update"];
    let mut games: Vec<GameInstall> = Vec::new();
    let mut add = |game_dir: PathBuf| {
        let Some(id) = game_dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
        else {
            return;
        };
        let lower = id.to_ascii_lowercase();
        if SKIPPED.contains(&lower.as_str())
            || lower.contains("_dlc")
            || known.iter().chain(&games).any(|game| game.id == id)
        {
            return;
        }
        let info = read_game_info(&game_dir);
        let install = game_dir.parent();
        let same_install_and_name = |game: &GameInstall| {
            game.game_dir.as_deref().and_then(Path::parent) == install
                && info
                    .name
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case(&game.name))
        };
        if known.iter().chain(&games).any(same_install_and_name) {
            return;
        }
        let mut game = GameInstall {
            name: info.name.clone().unwrap_or_else(|| id.clone()),
            id,
            game_dir: None,
            engine_dir: None,
            origin: Origin::Detected,
            tools: BTreeMap::new(),
            executable: None,
        };
        locate(&mut game, &game_dir, libraries);
        games.push(game);
    };
    for library in libraries {
        let steamapps = library.join("steamapps");
        for install in subfolders(&steamapps.join("common")) {
            for game_dir in subfolders(&install) {
                if game_dir.join("gameinfo.txt").is_file() {
                    add(game_dir);
                }
            }
        }
        for game_dir in subfolders(&steamapps.join("sourcemods")) {
            if game_dir.join("gameinfo.txt").is_file() {
                add(game_dir);
            }
        }
    }
    games
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// What a game folder's gameinfo.txt says about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameInfo {
    /// The game's name (`game`).
    pub name: Option<String>,
    /// The Steam app the game runs on (`FileSystem/SteamAppId`).
    pub app_id: Option<u32>,
}

/// Reads the gameinfo.txt of a game folder. Missing or unreadable values
/// are left out.
pub fn read_game_info(game_dir: &Path) -> GameInfo {
    let text = std::fs::read(game_dir.join("gameinfo.txt")).unwrap_or_default();
    let Ok(document) = gitvmf_vmf::Document::parse(&text) else {
        return GameInfo::default();
    };
    let Some(info) = document.blocks().next() else {
        return GameInfo::default();
    };
    GameInfo {
        name: info
            .get("game")
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
        app_id: info
            .block("FileSystem")
            .and_then(|system| system.get("SteamAppId"))
            .and_then(|id| id.trim().parse().ok()),
    }
}

/// Sets the game folder of a game and what follows from it: the engine
/// folder, the tools and the game program. A mod whose folder has no
/// engine next to it (a sourcemod) runs on the Steam app named in its
/// gameinfo.txt, which then provides the engine and the tools.
fn locate(game: &mut GameInstall, game_dir: &Path, libraries: &[PathBuf]) {
    game.game_dir = Some(game_dir.to_path_buf());
    let Some(parent) = game_dir.parent() else {
        return;
    };
    let has_engine = |dir: &Path| dir.join("bin").is_dir();
    let mut engine = parent.to_path_buf();
    if !has_engine(parent)
        && let Some(app_id) = read_game_info(game_dir).app_id
        && let Some(base) = libraries
            .iter()
            .map(|library| app_folder(library, app_id, ""))
            .find(|dir| has_engine(dir))
    {
        engine = base;
    }
    for (tool, location) in find_tools(parent) {
        game.tools.entry(tool).or_insert(location);
    }
    for (tool, location) in find_tools(&engine) {
        game.tools.entry(tool).or_insert(location);
    }
    if game.executable.is_none() {
        game.executable = find_executable(&engine, &game.id);
    }
    game.engine_dir = Some(engine);
}

fn apply_settings(game: &mut GameInstall, settings: &GameSettings, libraries: &[PathBuf]) {
    if let Some(name) = &settings.name {
        game.name = name.clone();
    }
    if let Some(executable) = &settings.game_exe {
        game.executable = Some(executable.clone());
    }
    if let Some(game_dir) = &settings.game_dir {
        if game.origin == Origin::Configured {
            locate(game, game_dir, libraries);
        } else {
            game.game_dir = Some(game_dir.clone());
            game.engine_dir = game_dir.parent().map(Path::to_path_buf);
        }
    }
    if let Some(bin_dir) = &settings.bin_dir {
        for tool in Tool::ALL {
            let path = bin_dir.join(tool.file_name());
            if path.is_file() {
                game.tools.insert(
                    tool,
                    ToolLocation {
                        path,
                        origin: Origin::Configured,
                        exists: true,
                    },
                );
            }
        }
    }
    for (tool, path) in [
        (Tool::Hammer, &settings.hammer),
        (Tool::Vbsp, &settings.vbsp),
        (Tool::Vvis, &settings.vvis),
        (Tool::Vrad, &settings.vrad),
        (Tool::Bspzip, &settings.bspzip),
    ] {
        if let Some(path) = path {
            game.tools.insert(
                tool,
                ToolLocation {
                    path: path.clone(),
                    origin: Origin::Configured,
                    exists: path.is_file(),
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A fake Steam install with two libraries.
    struct FakeSteam {
        _dir: tempfile::TempDir,
        root: PathBuf,
        library: PathBuf,
    }

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    fn fake_steam() -> FakeSteam {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Steam");
        let library = dir.path().join("Library Two");
        let escaped = |path: &Path| path.display().to_string().replace('\\', "\\\\");
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n",
            escaped(&root),
            escaped(&library)
        );
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::write(root.join("steamapps/libraryfolders.vdf"), vdf).unwrap();

        // HL2DM in the second library, in a renamed folder, with 64-bit
        // tools and Hammer++.
        fs::create_dir_all(library.join("steamapps")).unwrap();
        fs::write(
            library.join("steamapps/appmanifest_320.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"320\"\n\t\"installdir\"\t\t\"HL2DM Custom\"\n}\n",
        )
        .unwrap();
        let hl2dm = library.join("steamapps/common/HL2DM Custom");
        touch(&hl2dm.join("hl2mp/gameinfo.txt"));
        for tool in [
            "hammer.exe",
            "vbsp.exe",
            "vvis.exe",
            "vrad.exe",
            "bspzip.exe",
        ] {
            touch(&hl2dm.join("bin/x64").join(tool));
            touch(&hl2dm.join("bin").join(tool));
        }
        touch(&hl2dm.join("bin/win64/hammerplusplus.exe"));

        // Counter-Strike: Source without tools, and the SDK base with them.
        touch(&root.join("steamapps/common/Counter-Strike Source/cstrike/gameinfo.txt"));
        let sdk = root.join("steamapps/common/Source SDK Base 2013 Multiplayer/bin");
        for tool in [
            "hammer.exe",
            "vbsp.exe",
            "vvis.exe",
            "vrad.exe",
            "bspzip.exe",
        ] {
            touch(&sdk.join(tool));
        }

        // A folder without gameinfo.txt is not an installed game.
        fs::create_dir_all(root.join("steamapps/common/Team Fortress 2/tf")).unwrap();

        FakeSteam {
            _dir: dir,
            root,
            library,
        }
    }

    #[test]
    fn finds_libraries_games_and_tools() {
        let steam = fake_steam();
        let environment =
            Environment::detect_from(Some(steam.root.clone()), &UserConfig::default());
        assert_eq!(
            environment.libraries,
            [steam.root.clone(), steam.library.clone()]
        );
        let ids: Vec<_> = environment
            .games
            .iter()
            .map(|game| game.id.as_str())
            .collect();
        assert_eq!(ids, ["hl2mp", "cstrike"]);

        let hl2mp = environment.game("hl2mp").unwrap();
        assert!(hl2mp.is_installed());
        assert_eq!(hl2mp.origin, Origin::Detected);
        assert!(
            hl2mp
                .game_dir
                .as_ref()
                .unwrap()
                .ends_with("HL2DM Custom/hl2mp")
        );
        assert!(
            hl2mp.tools[&Tool::Vbsp]
                .path
                .parent()
                .unwrap()
                .ends_with("bin/x64")
        );
        assert!(
            hl2mp.tools[&Tool::HammerPlusPlus]
                .path
                .ends_with("bin/win64/hammerplusplus.exe")
        );
        assert_eq!(
            hl2mp.editor().unwrap().path,
            hl2mp.tools[&Tool::HammerPlusPlus].path
        );

        let cstrike = environment.game("cstrike").unwrap();
        assert_eq!(cstrike.tools.len(), 5);
        assert!(
            cstrike.tools[&Tool::Vrad]
                .path
                .to_string_lossy()
                .contains("Source SDK Base 2013 Multiplayer")
        );
        assert_eq!(
            cstrike.editor().unwrap().path,
            cstrike.tools[&Tool::Hammer].path
        );
    }

    #[test]
    fn other_games_and_sourcemods_are_found() {
        let steam = fake_steam();
        let other = steam.library.join("steamapps/common/Some Game");
        fs::create_dir_all(other.join("somegame")).unwrap();
        fs::write(
            other.join("somegame/gameinfo.txt"),
            "\"GameInfo\"\n{\n\tgame \"Some Game\"\n}\n",
        )
        .unwrap();
        touch(&other.join("bin/vbsp.exe"));
        touch(&other.join("platform/gameinfo.txt"));
        let sourcemod = steam.root.join("steamapps/sourcemods/coolmod");
        fs::create_dir_all(&sourcemod).unwrap();
        fs::write(
            sourcemod.join("gameinfo.txt"),
            "GameInfo\n{\n\tgame \"Cool Mod\"\n\tFileSystem\n\t{\n\t\tSteamAppId 243750\n\t}\n}\n",
        )
        .unwrap();
        fs::write(
            steam.root.join("steamapps/appmanifest_243750.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"243750\"\n\t\"installdir\"\t\t\"Source SDK Base 2013 Multiplayer\"\n}\n",
        )
        .unwrap();

        let environment =
            Environment::detect_from(Some(steam.root.clone()), &UserConfig::default());
        let ids: Vec<_> = environment
            .games
            .iter()
            .map(|game| game.id.as_str())
            .collect();
        assert_eq!(ids, ["hl2mp", "cstrike", "coolmod", "somegame"]);

        let cool = environment.game("coolmod").unwrap();
        assert_eq!(cool.name, "Cool Mod");
        assert!(cool.is_installed());
        assert!(
            cool.engine_dir
                .as_ref()
                .unwrap()
                .ends_with("Source SDK Base 2013 Multiplayer")
        );
        assert!(
            cool.tools[&Tool::Vbsp]
                .path
                .to_string_lossy()
                .contains("Source SDK Base 2013 Multiplayer")
        );

        let some = environment.game("somegame").unwrap();
        assert_eq!(some.name, "Some Game");
        assert_eq!(some.engine_dir.as_deref(), Some(other.as_path()));
        assert_eq!(some.tools[&Tool::Vbsp].path, other.join("bin/vbsp.exe"));
    }

    #[test]
    fn overrides_and_custom_games_are_applied() {
        let steam = fake_steam();
        let custom = steam.root.join("custom");
        touch(&custom.join("mymod/gameinfo.txt"));
        touch(&custom.join("bin/vbsp.exe"));
        let user = UserConfig::from_toml(&format!(
            "[games.hl2mp]\nhammer = '{hammer}'\n[games.mymod]\nname = 'My Mod'\ngame_dir = '{game_dir}'\n[games.tf]\nvrad = '{missing}'\n",
            hammer = steam.root.join("hammer.exe").display(),
            game_dir = custom.join("mymod").display(),
            missing = steam.root.join("missing/vrad.exe").display(),
        ))
        .unwrap();
        touch(&steam.root.join("hammer.exe"));
        let environment = Environment::detect_from(Some(steam.root.clone()), &user);
        let ids: Vec<_> = environment
            .games
            .iter()
            .map(|game| game.id.as_str())
            .collect();
        assert_eq!(ids, ["hl2mp", "cstrike", "tf", "mymod"]);

        let hl2mp = environment.game("hl2mp").unwrap();
        let editor = hl2mp.editor().unwrap();
        assert_eq!(editor.origin, Origin::Configured);
        assert_eq!(editor.path, steam.root.join("hammer.exe"));

        let tf = environment.game("tf").unwrap();
        assert!(!tf.is_installed());
        assert_eq!(tf.origin, Origin::Configured);
        assert!(!tf.tools[&Tool::Vrad].exists);

        let mymod = environment.game("mymod").unwrap();
        assert_eq!(mymod.name, "My Mod");
        assert!(mymod.is_installed());
        assert!(mymod.tools[&Tool::Vbsp].exists);
    }

    #[test]
    fn extra_libraries_are_searched_without_steam() {
        let steam = fake_steam();
        let user = UserConfig::from_toml(&format!(
            "[steam]\nlibraries = ['{}']\n",
            steam.library.display()
        ))
        .unwrap();
        let environment = Environment::detect_from(None, &user);
        assert_eq!(environment.steam_root, None);
        assert_eq!(environment.games.len(), 1);
        assert_eq!(environment.games[0].id, "hl2mp");
    }
}
