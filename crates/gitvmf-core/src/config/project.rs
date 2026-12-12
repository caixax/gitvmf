//! The project configuration, `gitvmf.toml` at the project root.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{ConfigError, ConfigIssue, is_game_id, read_file, toml_message};

/// File name of the project configuration.
pub const PROJECT_FILE: &str = "gitvmf.toml";

/// The content of `gitvmf.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    /// The `[project]` section.
    pub project: ProjectSettings,
    /// The `[assets]` section.
    #[serde(default)]
    pub assets: AssetSettings,
    /// The `[normalize]` section.
    #[serde(default)]
    pub normalize: NormalizeSettings,
    /// Compile profiles by name, from `[compile.<name>]` sections.
    #[serde(default)]
    pub compile: BTreeMap<String, CompileProfile>,
}

/// The `[project]` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectSettings {
    /// Project name, used in release file names.
    pub title: String,
    /// Game folder name the maps are made for, such as `hl2mp`.
    pub game: String,
    /// Maps to compile, relative to the project root.
    #[serde(default)]
    pub maps: Vec<String>,
}

/// The `[assets]` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetSettings {
    /// Where custom assets are stored.
    #[serde(default)]
    pub mode: AssetMode,
    /// Never track content that ships with the game.
    #[serde(default = "default_true")]
    pub ignore_stock: bool,
    /// Git LFS server, when it differs from the main remote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lfs_url: Option<String>,
}

impl Default for AssetSettings {
    fn default() -> Self {
        Self {
            mode: AssetMode::default(),
            ignore_stock: true,
            lfs_url: None,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Where custom assets are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssetMode {
    /// Assets stay on each computer; only their list is versioned.
    #[default]
    Local,
    /// Assets are versioned with Git LFS.
    Lfs,
    /// Assets go to an external content store (not available yet).
    Store,
}

/// The `[normalize]` section: what counts as editor state rather than map
/// content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalizeSettings {
    /// How cordons are handled.
    #[serde(default)]
    pub cordons: CordonHandling,
}

/// How cordons are handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CordonHandling {
    /// Cordons are editor state: each computer keeps its own and they are
    /// not part of saved versions.
    #[default]
    Local,
    /// Cordons are saved with the map and shared.
    Saved,
}

/// Options for one compile profile.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompileProfile {
    /// Extra vbsp options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vbsp: Option<String>,
    /// Extra vvis options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vvis: Option<String>,
    /// Extra vrad options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vrad: Option<String>,
    /// Pack custom assets into the compiled map.
    #[serde(default)]
    pub pack: bool,
    /// Build cubemaps after compiling (experimental).
    #[serde(default)]
    pub cubemaps: bool,
}

impl ProjectConfig {
    /// Parses the file content. Syntax errors, wrong types and unknown
    /// settings are rejected; use [`ProjectConfig::validate`] for the rest.
    pub fn from_toml(text: &str) -> Result<ProjectConfig, String> {
        toml::from_str(text).map_err(|error| toml_message(&error))
    }

    /// Reads and parses a `gitvmf.toml` file.
    pub fn load(path: &Path) -> Result<ProjectConfig, ConfigError> {
        let text = read_file(path)?;
        ProjectConfig::from_toml(&text).map_err(|message| ConfigError::Invalid {
            path: path.to_path_buf(),
            message,
        })
    }

    /// The map paths with `/` separators.
    pub fn map_paths(&self) -> Vec<String> {
        self.project
            .maps
            .iter()
            .map(|map| map.replace('\\', "/"))
            .collect()
    }

    /// Checks the values. Errors must be fixed before gitvmf can work with
    /// the project; warnings point at likely mistakes.
    pub fn validate(&self) -> Vec<ConfigIssue> {
        let mut issues = Vec::new();
        let project = &self.project;

        if let Some(reason) = file_name_problem(&project.title) {
            issues.push(ConfigIssue::error(
                "project.title",
                format!("{reason}; the title is used in file names"),
            ));
        }

        if project.game.trim().is_empty() {
            issues.push(ConfigIssue::error(
                "project.game",
                "is empty; set the game folder name, such as hl2mp, cstrike or tf",
            ));
        } else if !is_game_id(&project.game) {
            issues.push(ConfigIssue::error(
                "project.game",
                format!(
                    "\"{}\" is not a game folder name; use the folder that holds gameinfo.txt, such as hl2mp",
                    project.game
                ),
            ));
        }

        let mut seen = HashSet::new();
        for (index, map) in project.maps.iter().enumerate() {
            let key = format!("project.maps[{index}]");
            if let Some(message) = map_path_problem(map) {
                issues.push(ConfigIssue::error(&key, message));
                continue;
            }
            if map.contains('\\') {
                issues.push(ConfigIssue::warning(
                    &key,
                    format!("use / instead of \\ in \"{map}\""),
                ));
            }
            if !seen.insert(map.replace('\\', "/").to_lowercase()) {
                issues.push(ConfigIssue::error(
                    &key,
                    format!("\"{map}\" is listed twice"),
                ));
            }
        }

        let assets = &self.assets;
        if assets.mode == AssetMode::Store {
            issues.push(ConfigIssue::error(
                "assets.mode",
                "\"store\" is not available yet; use \"local\" or \"lfs\"",
            ));
        }
        if let Some(url) = &assets.lfs_url {
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                issues.push(ConfigIssue::error(
                    "assets.lfs_url",
                    format!("\"{url}\" is not a web address; it must start with https://"),
                ));
            }
            if assets.mode != AssetMode::Lfs {
                issues.push(ConfigIssue::warning(
                    "assets.lfs_url",
                    "is only used when assets.mode is \"lfs\"",
                ));
            }
        }

        for (name, profile) in &self.compile {
            let key = format!("compile.{name}");
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
            {
                issues.push(ConfigIssue::error(
                    &key,
                    "profile names may only use letters, digits, - and _",
                ));
            }
            for (tool, options) in [
                ("vbsp", &profile.vbsp),
                ("vvis", &profile.vvis),
                ("vrad", &profile.vrad),
            ] {
                let mentions_game = options.as_deref().is_some_and(|options| {
                    options
                        .split_whitespace()
                        .any(|option| option.eq_ignore_ascii_case("-game"))
                });
                if mentions_game {
                    issues.push(ConfigIssue::warning(
                        format!("{key}.{tool}"),
                        "remove -game: gitvmf adds it for the configured game",
                    ));
                }
            }
        }
        issues
    }
}

/// Why a title cannot be used as part of a file name, if it cannot.
fn file_name_problem(title: &str) -> Option<String> {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if title.trim().is_empty() {
        return Some("is empty".into());
    }
    if let Some(c) = title.chars().find(|c| {
        c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Some(format!(
            "contains the character {c:?}, which Windows does not allow in file names"
        ));
    }
    if title.ends_with('.') || title.ends_with(' ') || title.starts_with(' ') {
        return Some("starts or ends with a space or ends with a dot".into());
    }
    if RESERVED
        .iter()
        .any(|reserved| title.eq_ignore_ascii_case(reserved))
    {
        return Some(format!("\"{title}\" is a name Windows reserves"));
    }
    None
}

/// Why a map path is not usable, if it is not.
fn map_path_problem(map: &str) -> Option<String> {
    let normalized = map.replace('\\', "/");
    if normalized.trim().is_empty() {
        return Some("is empty".into());
    }
    if normalized.starts_with('/') || Path::new(map).is_absolute() || normalized.contains(':') {
        return Some(format!(
            "\"{map}\" must be relative to the project folder, such as mapsrc/my_map.vmf"
        ));
    }
    if normalized.split('/').any(|part| part == "..") {
        return Some(format!("\"{map}\" points outside the project folder"));
    }
    if !normalized.to_ascii_lowercase().ends_with(".vmf") {
        return Some(format!("\"{map}\" is not a .vmf file"));
    }
    None
}

/// The text of a new `gitvmf.toml`, with comments explaining each setting.
pub fn new_project_file(title: &str, game: &str, maps: &[String]) -> String {
    let quote = |text: &str| toml::Value::String(text.to_owned()).to_string();
    let maps = toml::Value::Array(
        maps.iter()
            .map(|map| toml::Value::String(map.clone()))
            .collect(),
    );
    format!(
        r#"# gitvmf project settings. Every setting is explained in the gitvmf
# documentation (docs/config.md).

[project]
# Name used for release files, such as <title>_v1.0.zip.
title = {title}
# Game folder the maps are made for, such as hl2mp, cstrike or tf.
game = {game}
# Maps to compile, relative to this file. Other .vmf files, such as
# instances, are saved too but not compiled on their own.
maps = {maps}

[assets]
# local: custom assets stay on each computer; only their list
# (gitvmf.lock) is saved.
mode = "local"
# Never track content that ships with the game.
ignore_stock = true

[normalize]
# Cordons are editor state kept on each computer ("local"), or part of
# the map and saved with it ("saved").
cordons = "local"

# Compile profiles: extra options per compiler. gitvmf adds -game.
[compile.final]
vbsp = "-low"
vvis = "-final"
vrad = "-final -hdr -StaticPropLighting"
pack = true
cubemaps = false

[compile.fast]
vvis = "-fast"
vrad = "-fast"
"#,
        title = quote(title),
        game = quote(game),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Severity;

    const EXAMPLE: &str = r#"
[project]
title = "kz_cave"
game = "hl2mp"
maps = ["mapsrc/kz_cave.vmf"]

[assets]
mode = "local"          # local | lfs | store
ignore_stock = true
# lfs_url = "https://forgejo.example.com/user/kz_cave.git/info/lfs"

[compile.final]
vbsp = "-low"
vvis = "-final"
vrad = "-final -hdr -StaticPropLighting"
pack = true
cubemaps = false

[compile.fast]
vvis = "-fast"
vrad = "-fast"
"#;

    fn config(text: &str) -> ProjectConfig {
        ProjectConfig::from_toml(text).unwrap()
    }

    fn minimal(extra: &str) -> String {
        format!("[project]\ntitle = \"t\"\ngame = \"hl2mp\"\n{extra}")
    }

    fn keys(issues: &[ConfigIssue]) -> Vec<(&str, Severity)> {
        issues
            .iter()
            .map(|issue| (issue.key.as_str(), issue.severity))
            .collect()
    }

    #[test]
    fn documented_example_is_valid() {
        let config = config(EXAMPLE);
        assert_eq!(config.project.title, "kz_cave");
        assert_eq!(config.project.maps, ["mapsrc/kz_cave.vmf"]);
        assert_eq!(config.assets.mode, AssetMode::Local);
        assert!(config.assets.ignore_stock);
        let fast = &config.compile["fast"];
        assert_eq!(fast.vbsp, None);
        assert_eq!(fast.vvis.as_deref(), Some("-fast"));
        assert!(!fast.pack);
        assert!(config.compile["final"].pack);
        assert_eq!(config.validate(), []);
    }

    #[test]
    fn defaults_fill_missing_sections() {
        let config = config(&minimal(""));
        assert_eq!(config.assets, AssetSettings::default());
        assert!(config.compile.is_empty());
        assert!(config.project.maps.is_empty());
        assert_eq!(config.validate(), []);
    }

    #[test]
    fn unknown_settings_and_wrong_types_are_rejected() {
        let error =
            ProjectConfig::from_toml(&minimal("[compile.final]\nvbps = \"-low\"\n")).unwrap_err();
        assert!(error.contains("unknown field `vbps`"), "{error}");
        assert!(error.contains("line 5"), "{error}");
        let error = ProjectConfig::from_toml(&minimal("[assets]\nmode = \"cloud\"\n")).unwrap_err();
        assert!(error.contains("unknown variant `cloud`"), "{error}");
        let error = ProjectConfig::from_toml("[project]\ngame = \"tf\"\n").unwrap_err();
        assert!(error.contains("missing field `title`"), "{error}");
    }

    #[test]
    fn titles_must_work_as_file_names() {
        for (title, valid) in [
            ("kz_cave", true),
            ("my map", true),
            ("", false),
            ("a/b", false),
            ("what?", false),
            ("trailing.", false),
            ("con", false),
        ] {
            let mut config = config(&minimal(""));
            config.project.title = title.into();
            assert_eq!(config.validate().is_empty(), valid, "{title:?}");
        }
    }

    #[test]
    fn map_paths_are_checked() {
        let config = config(&minimal(
            r#"maps = ["mapsrc/a.vmf", 'mapsrc\b.VMF', "C:/maps/c.vmf", "../d.vmf", "e.bsp", "MAPSRC/A.vmf"]"#,
        ));
        assert_eq!(
            keys(&config.validate()),
            [
                ("project.maps[1]", Severity::Warning),
                ("project.maps[2]", Severity::Error),
                ("project.maps[3]", Severity::Error),
                ("project.maps[4]", Severity::Error),
                ("project.maps[5]", Severity::Error),
            ]
        );
        assert_eq!(config.map_paths()[1], "mapsrc/b.VMF");
    }

    #[test]
    fn asset_and_compile_settings_are_checked() {
        let config = config(&minimal(
            "[assets]\nmode = \"store\"\nlfs_url = \"ftp://x\"\n[compile.\"bad name\"]\nvrad = \"-game tf -final\"\n",
        ));
        assert_eq!(
            keys(&config.validate()),
            [
                ("assets.mode", Severity::Error),
                ("assets.lfs_url", Severity::Error),
                ("assets.lfs_url", Severity::Warning),
                ("compile.bad name", Severity::Error),
                ("compile.bad name.vrad", Severity::Warning),
            ]
        );
    }

    #[test]
    fn game_names_are_checked() {
        let mut config = config(&minimal(""));
        config.project.game = "Half-Life 2".into();
        assert_eq!(
            keys(&config.validate()),
            [("project.game", Severity::Error)]
        );
    }

    #[test]
    fn new_project_file_is_valid_and_escapes_values() {
        let text = new_project_file("Cave \"two\"", "hl2mp", &["mapsrc/a.vmf".into()]);
        let config = config(&text);
        assert_eq!(config.project.title, "Cave \"two\"");
        assert_eq!(config.project.maps, ["mapsrc/a.vmf"]);
        assert_eq!(config.compile.len(), 2);
        // The quote makes the title invalid as a file name, nothing else is wrong.
        assert_eq!(
            keys(&config.validate()),
            [("project.title", Severity::Error)]
        );
        let empty = config_from_new(&[]);
        assert!(empty.project.maps.is_empty());
    }

    fn config_from_new(maps: &[String]) -> ProjectConfig {
        config(&new_project_file("t", "tf", maps))
    }
}
