//! Configuration files: the per-project `gitvmf.toml` and the per-user
//! `user.toml`.

mod edit;
mod project;
mod user;

use std::fmt;
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;

pub use edit::{EditError, get_value, set_value, unset_value};
pub use project::{
    AssetMode, AssetSettings, CompileProfile, CordonHandling, NormalizeSettings, PROJECT_FILE,
    ProjectConfig, ProjectSettings, new_project_file,
};
pub use user::{
    CONFIG_DIR_ENV, GameSettings, SteamSettings, USER_FILE, UpdateSettings, UserConfig, is_game_id,
};

/// How serious a configuration problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Something looks wrong but gitvmf can work.
    Warning,
    /// gitvmf cannot work until it is fixed.
    Error,
}

/// A problem found while checking a configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConfigIssue {
    /// How serious it is.
    pub severity: Severity,
    /// The setting, such as `project.maps[0]`.
    pub key: String,
    /// What is wrong and how to fix it.
    pub message: String,
}

impl ConfigIssue {
    pub(crate) fn error(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            key: key.into(),
            message: message.into(),
        }
    }

    pub(crate) fn warning(key: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            key: key.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.key, self.message)
    }
}

/// A configuration file cannot be used.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The file cannot be read.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// The file cannot be written.
    #[error("cannot write {}: {source}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// The underlying error.
        source: std::io::Error,
    },
    /// The file content is not valid.
    #[error("{} has a problem: {message}", path.display())]
    Invalid {
        /// The file.
        path: PathBuf,
        /// What is wrong, with line and column when known.
        message: String,
    },
}

pub(crate) fn read_file(path: &Path) -> Result<String, ConfigError> {
    std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
        path: path.to_path_buf(),
        source,
    })
}

/// Flattens a TOML error into one readable message.
pub(crate) fn toml_message(error: &toml::de::Error) -> String {
    error.to_string().trim().to_owned()
}
