//! What the application remembers between runs: the projects opened
//! recently. Kept in `gui.json` next to `user.toml`.

use std::path::{Path, PathBuf};

use gitvmf_core::config::UserConfig;
use serde::{Deserialize, Serialize};

const FILE: &str = "gui.json";
const MAX_RECENT: usize = 20;

/// Light or dark colors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follow the system setting.
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiState {
    /// Project folders, most recent first.
    #[serde(default)]
    pub recent: Vec<PathBuf>,
    /// Light, dark, or as the system.
    #[serde(default)]
    pub appearance: Appearance,
}

impl GuiState {
    fn path() -> Option<PathBuf> {
        UserConfig::default_dir().map(|dir| dir.join(FILE))
    }

    pub fn load() -> GuiState {
        Self::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self)
            && let Err(error) = std::fs::write(&path, text)
        {
            tracing::warn!(%error, "cannot save the list of recent projects");
        }
    }

    /// Puts a project first in the recent list.
    pub fn opened(&mut self, root: &Path) {
        self.recent.retain(|known| known != root);
        self.recent.insert(0, root.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn forget(&mut self, root: &Path) {
        self.recent.retain(|known| known != root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_projects_move_to_the_top() {
        let mut state = GuiState::default();
        state.opened(Path::new("a"));
        state.opened(Path::new("b"));
        state.opened(Path::new("a"));
        assert_eq!(state.recent, [PathBuf::from("a"), PathBuf::from("b")]);
        state.forget(Path::new("a"));
        assert_eq!(state.recent, [PathBuf::from("b")]);
        for index in 0..30 {
            state.opened(Path::new(&format!("p{index}")));
        }
        assert_eq!(state.recent.len(), MAX_RECENT);
    }
}
