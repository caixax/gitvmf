//! The per-user configuration, `user.toml` in the platform config folder.
//!
//! It holds who the user is and manual overrides for what gitvmf detects
//! on its own (Steam, games, Hammer and compilers). Detected values are not
//! stored, so the file never goes stale when games move.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{ConfigError, ConfigIssue, read_file, toml_message};

/// File name of the user configuration.
pub const USER_FILE: &str = "user.toml";

/// Environment variable that replaces the user config folder (useful for
/// portable setups and tests).
pub const CONFIG_DIR_ENV: &str = "GITVMF_CONFIG_DIR";

/// The content of `user.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserConfig {
    /// Name recorded in saved versions. Falls back to the git settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Email recorded in saved versions. Falls back to the git settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// The `[steam]` section.
    #[serde(default)]
    pub steam: SteamSettings,
    /// Per game overrides from `[games.<id>]` sections.
    #[serde(default)]
    pub games: BTreeMap<String, GameSettings>,
    /// The `[updates]` section.
    #[serde(default, skip_serializing_if = "UpdateSettings::is_default")]
    pub updates: UpdateSettings,
}

/// The `[updates]` section: checking for new versions of gitvmf.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateSettings {
    /// Whether commands check for a new version (at most every few hours)
    /// and offer to install it. `gitvmf update` works either way.
    #[serde(default = "enabled")]
    pub check: bool,
    /// Where the release manifest is read, when not the official one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

fn enabled() -> bool {
    true
}

impl Default for UpdateSettings {
    fn default() -> Self {
        UpdateSettings {
            check: true,
            url: None,
        }
    }
}

impl UpdateSettings {
    fn is_default(&self) -> bool {
        *self == UpdateSettings::default()
    }
}

/// The `[steam]` section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteamSettings {
    /// Steam folder, when it is not found automatically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// Extra Steam library folders to search.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub libraries: Vec<PathBuf>,
}

/// Overrides for one game, from a `[games.<id>]` section. Every field is
/// optional; a game gitvmf does not know needs at least `game_dir`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameSettings {
    /// Display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The game folder, the one holding gameinfo.txt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_dir: Option<PathBuf>,
    /// The folder with Hammer and the compilers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bin_dir: Option<PathBuf>,
    /// The Hammer (or Hammer++) executable to use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hammer: Option<PathBuf>,
    /// The vbsp executable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vbsp: Option<PathBuf>,
    /// The vvis executable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vvis: Option<PathBuf>,
    /// The vrad executable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vrad: Option<PathBuf>,
    /// The bspzip executable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bspzip: Option<PathBuf>,
    /// The game program, used to build cubemaps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_exe: Option<PathBuf>,
}

impl UserConfig {
    /// The folder holding `user.toml`: `GITVMF_CONFIG_DIR` if set, else
    /// the platform config folder (for example `%APPDATA%\gitvmf\config`
    /// on Windows, `~/.config/gitvmf` on Linux).
    pub fn default_dir() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os(CONFIG_DIR_ENV).filter(|dir| !dir.is_empty()) {
            let dir = PathBuf::from(dir);
            return Some(std::path::absolute(&dir).unwrap_or(dir));
        }
        directories::ProjectDirs::from("", "", "gitvmf").map(|dirs| dirs.config_dir().to_owned())
    }

    /// Where `user.toml` is, see [`UserConfig::default_dir`].
    pub fn default_path() -> Option<PathBuf> {
        UserConfig::default_dir().map(|dir| dir.join(USER_FILE))
    }

    /// Parses the file content.
    pub fn from_toml(text: &str) -> Result<UserConfig, String> {
        toml::from_str(text).map_err(|error| toml_message(&error))
    }

    /// Reads a `user.toml` file. A missing file is an empty configuration.
    pub fn load(path: &Path) -> Result<UserConfig, ConfigError> {
        if !path.exists() {
            return Ok(UserConfig::default());
        }
        let text = read_file(path)?;
        UserConfig::from_toml(&text).map_err(|message| ConfigError::Invalid {
            path: path.to_path_buf(),
            message,
        })
    }

    /// Checks the values.
    pub fn validate(&self) -> Vec<ConfigIssue> {
        let mut issues = Vec::new();
        if self
            .name
            .as_deref()
            .is_some_and(|name| name.trim().is_empty())
        {
            issues.push(ConfigIssue::error("name", "is empty"));
        }
        if let Some(email) = &self.email
            && !email.contains('@')
        {
            issues.push(ConfigIssue::warning(
                "email",
                format!("\"{email}\" does not look like an email address"),
            ));
        }
        let mut paths = vec![("steam.path".to_owned(), self.steam.path.as_ref())];
        for (index, library) in self.steam.libraries.iter().enumerate() {
            paths.push((format!("steam.libraries[{index}]"), Some(library)));
        }
        for (id, game) in &self.games {
            if !is_game_id(id) {
                issues.push(ConfigIssue::error(
                    format!("games.{id}"),
                    "game ids are folder names and may only use letters, digits, - and _",
                ));
            }
            for (field, path) in [
                ("game_dir", &game.game_dir),
                ("bin_dir", &game.bin_dir),
                ("hammer", &game.hammer),
                ("vbsp", &game.vbsp),
                ("vvis", &game.vvis),
                ("vrad", &game.vrad),
                ("bspzip", &game.bspzip),
                ("game_exe", &game.game_exe),
            ] {
                paths.push((format!("games.{id}.{field}"), path.as_ref()));
            }
        }
        for (key, path) in paths {
            if let Some(path) = path
                && !path.is_absolute()
            {
                issues.push(ConfigIssue::error(
                    key,
                    format!("\"{}\" must be a full path", path.display()),
                ));
            }
        }
        issues
    }
}

/// Whether a text can be a game id: a folder name made of letters, digits,
/// `-` and `_`.
pub fn is_game_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Severity;

    #[test]
    fn missing_file_is_an_empty_config() {
        let dir = tempfile::tempdir().unwrap();
        let config = UserConfig::load(&dir.path().join(USER_FILE)).unwrap();
        assert_eq!(config, UserConfig::default());
    }

    #[test]
    fn parses_identity_steam_and_game_overrides() {
        let config = UserConfig::from_toml(
            r#"
name = "Mapper"
email = "mapper@example.com"

[steam]
path = 'D:\Steam'
libraries = ['E:\SteamLibrary']

[games.hl2mp]
hammer = 'D:\Steam\steamapps\common\Half-Life 2 Deathmatch\bin\x64\hammerplusplus.exe'

[games.mymod]
name = "My Mod"
game_dir = 'D:\mods\mymod'
bin_dir = 'D:\Steam\steamapps\common\Source SDK Base 2013 Multiplayer\bin'
"#,
        )
        .unwrap();
        assert_eq!(config.name.as_deref(), Some("Mapper"));
        assert_eq!(config.steam.libraries.len(), 1);
        assert!(config.games["hl2mp"].hammer.is_some());
        assert_eq!(config.games["mymod"].name.as_deref(), Some("My Mod"));
    }

    #[test]
    fn rejects_unknown_settings() {
        let error = UserConfig::from_toml("[games.tf]\nhamer = 'x'\n").unwrap_err();
        assert!(error.contains("unknown field `hamer`"), "{error}");
    }

    #[test]
    fn validation_flags_relative_paths_and_bad_values() {
        let config = UserConfig::from_toml(
            "name = ' '\nemail = 'nobody'\n[steam]\npath = 'Steam'\n[games.\"bad id\"]\nvbsp = 'vbsp.exe'\n",
        )
        .unwrap();
        let issues: Vec<_> = config
            .validate()
            .into_iter()
            .map(|issue| (issue.key, issue.severity))
            .collect();
        assert_eq!(
            issues,
            [
                ("name".to_owned(), Severity::Error),
                ("email".to_owned(), Severity::Warning),
                ("games.bad id".to_owned(), Severity::Error),
                ("steam.path".to_owned(), Severity::Error),
                ("games.bad id.vbsp".to_owned(), Severity::Error),
            ]
        );
    }

    #[test]
    fn game_ids() {
        assert!(is_game_id("hl2mp"));
        assert!(is_game_id("my_mod-2"));
        assert!(!is_game_id(""));
        assert!(!is_game_id("a.b"));
        assert!(!is_game_id("Half-Life 2"));
    }
}
