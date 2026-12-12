//! Source games gitvmf knows, and where their tools live.

use std::fmt;

use serde::Serialize;

/// A program used to edit or compile maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    /// Valve's Hammer editor.
    Hammer,
    /// The community Hammer++ editor.
    #[serde(rename = "hammer++")]
    HammerPlusPlus,
    /// Builds the BSP from the VMF.
    Vbsp,
    /// Computes visibility.
    Vvis,
    /// Computes lighting.
    Vrad,
    /// Packs files into a BSP.
    Bspzip,
}

impl Tool {
    /// Every tool, in display order.
    pub const ALL: [Tool; 6] = [
        Tool::Hammer,
        Tool::HammerPlusPlus,
        Tool::Vbsp,
        Tool::Vvis,
        Tool::Vrad,
        Tool::Bspzip,
    ];

    /// The executable file name.
    pub fn file_name(self) -> &'static str {
        match self {
            Tool::Hammer => "hammer.exe",
            Tool::HammerPlusPlus => "hammerplusplus.exe",
            Tool::Vbsp => "vbsp.exe",
            Tool::Vvis => "vvis.exe",
            Tool::Vrad => "vrad.exe",
            Tool::Bspzip => "bspzip.exe",
        }
    }

    /// The short name used in settings and messages.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Hammer => "hammer",
            Tool::HammerPlusPlus => "hammer++",
            Tool::Vbsp => "vbsp",
            Tool::Vvis => "vvis",
            Tool::Vrad => "vrad",
            Tool::Bspzip => "bspzip",
        }
    }
}

impl fmt::Display for Tool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A Source game that gitvmf detects on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownGame {
    /// The game folder name, used as the game id (`hl2mp`).
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Steam app id.
    pub app_id: u32,
    /// Default folder under `steamapps/common`.
    pub install_dir: &'static str,
    /// Steam apps (SDK bases) that also provide tools for this game, tried
    /// when the game itself ships none.
    pub tool_providers: &'static [Provider],
}

/// A Steam app that ships Hammer and the compilers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    /// Steam app id.
    pub app_id: u32,
    /// Default folder under `steamapps/common`.
    pub install_dir: &'static str,
}

const SDK_2013_MP: Provider = Provider {
    app_id: 243_750,
    install_dir: "Source SDK Base 2013 Multiplayer",
};

const SDK_2013_SP: Provider = Provider {
    app_id: 243_730,
    install_dir: "Source SDK Base 2013 Singleplayer",
};

/// Folders, relative to a game install, searched for tools in order. 64-bit
/// builds come first.
pub const TOOL_DIRS: [&str; 3] = ["bin/x64", "bin/win64", "bin"];

/// The games gitvmf finds without configuration. Others can be added in
/// `user.toml`.
pub const KNOWN_GAMES: &[KnownGame] = &[
    KnownGame {
        id: "hl2",
        name: "Half-Life 2",
        app_id: 220,
        install_dir: "Half-Life 2",
        tool_providers: &[SDK_2013_SP],
    },
    KnownGame {
        id: "hl2mp",
        name: "Half-Life 2: Deathmatch",
        app_id: 320,
        install_dir: "Half-Life 2 Deathmatch",
        tool_providers: &[SDK_2013_MP],
    },
    KnownGame {
        id: "cstrike",
        name: "Counter-Strike: Source",
        app_id: 240,
        install_dir: "Counter-Strike Source",
        tool_providers: &[SDK_2013_MP],
    },
    KnownGame {
        id: "dod",
        name: "Day of Defeat: Source",
        app_id: 300,
        install_dir: "Day of Defeat Source",
        tool_providers: &[SDK_2013_MP],
    },
    KnownGame {
        id: "tf",
        name: "Team Fortress 2",
        app_id: 440,
        install_dir: "Team Fortress 2",
        tool_providers: &[SDK_2013_MP],
    },
    KnownGame {
        id: "portal",
        name: "Portal",
        app_id: 400,
        install_dir: "Portal",
        tool_providers: &[SDK_2013_SP],
    },
    KnownGame {
        id: "portal2",
        name: "Portal 2",
        app_id: 620,
        install_dir: "Portal 2",
        tool_providers: &[],
    },
    KnownGame {
        id: "left4dead2",
        name: "Left 4 Dead 2",
        app_id: 550,
        install_dir: "Left 4 Dead 2",
        tool_providers: &[],
    },
    KnownGame {
        id: "garrysmod",
        name: "Garry's Mod",
        app_id: 4000,
        install_dir: "GarrysMod",
        tool_providers: &[SDK_2013_MP],
    },
];

/// The known game with this id, if any.
pub fn known_game(id: &str) -> Option<&'static KnownGame> {
    KNOWN_GAMES.iter().find(|game| game.id == id)
}
