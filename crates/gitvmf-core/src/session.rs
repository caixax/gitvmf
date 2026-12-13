//! Per-run context shared by all commands: the user configuration, the git
//! program and what was detected on this computer.

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use gitvmf_vcs::{Git, Identity, VcsError};

use crate::config::{ConfigError, UserConfig};
use crate::detect::Environment;
use crate::project::ProjectError;

/// Context for one run of a frontend.
///
/// Git and the game detection are looked up the first time they are
/// needed, so commands that do not use them do not pay for them and do not
/// fail when git is missing.
#[derive(Debug)]
pub struct Session {
    user: UserConfig,
    user_config_path: Option<PathBuf>,
    git: OnceCell<Git>,
    environment: OnceCell<Environment>,
    driver_program: Option<String>,
    prompts: bool,
    sign_in_windows: bool,
}

impl Session {
    /// Loads `user.toml` from its usual place.
    pub fn load() -> Result<Session, ConfigError> {
        let path = UserConfig::default_path();
        let user = match &path {
            Some(path) => UserConfig::load(path)?,
            None => UserConfig::default(),
        };
        Ok(Session::new(user, path))
    }

    /// A session with a given user configuration.
    pub fn new(user: UserConfig, user_config_path: Option<PathBuf>) -> Session {
        Session {
            user,
            user_config_path,
            git: OnceCell::new(),
            environment: OnceCell::new(),
            driver_program: None,
            prompts: false,
            sign_in_windows: false,
        }
    }

    /// Lets git ask for sign-ins in the terminal when talking to servers.
    /// Only for commands run by a person in an interactive terminal.
    pub fn with_prompts(self, allow: bool) -> Session {
        let cell = OnceCell::new();
        if let Some(git) = self.git.into_inner() {
            let _ = cell.set(git.with_prompts(allow));
        }
        Session {
            git: cell,
            prompts: allow,
            ..self
        }
    }

    /// Lets credential helpers open sign-in windows when talking to servers,
    /// for programs without a terminal such as the desktop application.
    pub fn with_sign_in_windows(self, allow: bool) -> Session {
        let cell = OnceCell::new();
        if let Some(git) = self.git.into_inner() {
            let _ = cell.set(git.with_sign_in_windows(allow));
        }
        Session {
            git: cell,
            sign_in_windows: allow,
            ..self
        }
    }

    /// Uses a given git instead of detecting it (tests use this to isolate
    /// git from the machine settings).
    pub fn with_git(self, git: Git) -> Session {
        let cell = OnceCell::new();
        let _ = cell.set(
            git.with_prompts(self.prompts)
                .with_sign_in_windows(self.sign_in_windows),
        );
        Session { git: cell, ..self }
    }

    /// Sets the program git runs for the gitvmf filters and diff driver,
    /// see [`crate::project::setup::driver_program`]. Without it projects
    /// are used without registering the drivers.
    pub fn with_driver_program(self, program: String) -> Session {
        Session {
            driver_program: Some(program),
            ..self
        }
    }

    /// The program git runs for the gitvmf drivers, if set.
    pub fn driver_program(&self) -> Option<&str> {
        self.driver_program.as_deref()
    }

    /// The user configuration.
    pub fn user(&self) -> &UserConfig {
        &self.user
    }

    /// Where `user.toml` is, if the platform has a config folder.
    pub fn user_config_path(&self) -> Option<&Path> {
        self.user_config_path.as_deref()
    }

    /// The git program, detected on first use.
    pub fn git(&self) -> Result<&Git, VcsError> {
        if let Some(git) = self.git.get() {
            return Ok(git);
        }
        let git = Git::detect()?
            .with_prompts(self.prompts)
            .with_sign_in_windows(self.sign_in_windows);
        Ok(self.git.get_or_init(|| git))
    }

    /// Steam, games and tools on this computer, detected on first use.
    pub fn environment(&self) -> &Environment {
        self.environment
            .get_or_init(|| Environment::detect(&self.user))
    }

    /// The name and email for saved versions: from `user.toml`, falling
    /// back to the git settings seen from `dir`.
    pub fn identity(&self, dir: &Path) -> Result<Identity, ProjectError> {
        let from_git = self.git()?.identity(dir)?;
        let name = self
            .user
            .name
            .clone()
            .or_else(|| from_git.as_ref().map(|identity| identity.name.clone()));
        let email = self
            .user
            .email
            .clone()
            .or_else(|| from_git.map(|identity| identity.email));
        match (name, email) {
            (Some(name), Some(email)) => Ok(Identity { name, email }),
            _ => Err(ProjectError::NoIdentity),
        }
    }
}
