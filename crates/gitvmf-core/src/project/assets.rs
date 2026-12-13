//! Asset scan and check of a project (`gitvmf assets`).

use std::collections::HashMap;

use serde::Serialize;

use super::init::find_map_sources;
use super::{Project, ProjectError, io_error};
use crate::assets::game::GameFiles;
use crate::assets::preview::TextureFinder;
use crate::assets::{AssetScan, AssetStatus, LOCK_FILE, lock_text, parse_lock, scan};
use crate::session::Session;

/// What `gitvmf assets check` found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AssetCheck {
    /// Assets the maps need that are nowhere to be found.
    pub missing: Vec<String>,
    /// Custom assets whose content differs from `gitvmf.lock`.
    pub changed: Vec<String>,
    /// Custom assets the maps need that `gitvmf.lock` does not list yet.
    pub unlisted: Vec<String>,
    /// Assets `gitvmf.lock` lists that the maps no longer need.
    pub unused: Vec<String>,
    /// Whether there is a `gitvmf.lock`.
    pub lock_found: bool,
    /// Whether the game was found, so stock assets could be told apart.
    pub game_found: bool,
}

impl AssetCheck {
    /// Whether everything the maps need is there and recorded.
    pub fn is_ok(&self) -> bool {
        self.missing.is_empty() && self.changed.is_empty() && self.unlisted.is_empty()
    }
}

impl Project {
    /// Finds every asset the maps of the project need, without writing
    /// anything.
    pub fn scan_assets(&self, session: &Session) -> Result<AssetScan, ProjectError> {
        self.scan_assets_of(session, &find_map_sources(&self.root)?)
    }

    /// Finds the assets some maps need (paths relative to the project).
    pub fn scan_assets_of(
        &self,
        session: &Session,
        paths: &[String],
    ) -> Result<AssetScan, ProjectError> {
        let mut maps = Vec::new();
        for path in paths.iter().cloned() {
            let bytes =
                std::fs::read(self.root.join(&path)).map_err(io_error(format!("read {path}")))?;
            maps.push((path, bytes));
        }
        let game = self.game_files(session);
        Ok(scan(&self.root, &maps, game.as_ref()))
    }

    /// The files of the project's game, when it is installed.
    fn game_files(&self, session: &Session) -> Option<GameFiles> {
        let game = session
            .environment()
            .game(&self.config.project.game)
            .filter(|game| game.is_installed())?;
        let game_dir = game.game_dir.as_deref()?;
        Some(match game.engine_dir.as_deref() {
            Some(engine) => GameFiles::load_on(game_dir, engine),
            None => GameFiles::load(game_dir),
        })
    }

    /// Reads material pictures from the project folder and the game. Loading
    /// the game's archive lists takes a moment, so keep the finder.
    pub fn texture_finder(&self, session: &Session) -> TextureFinder {
        TextureFinder::new(&self.root, self.game_files(session))
    }

    /// Writes `gitvmf.lock` for a scan. Returns whether it changed.
    pub fn write_lock(&self, scan: &AssetScan) -> Result<bool, ProjectError> {
        let text = lock_text(scan, !self.config.assets.ignore_stock);
        let path = self.root.join(LOCK_FILE);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
            return Ok(false);
        }
        std::fs::write(&path, text).map_err(io_error(format!("write {LOCK_FILE}")))?;
        Ok(true)
    }

    /// Compares what the maps need now with the files on disk and
    /// `gitvmf.lock`.
    pub fn check_assets(&self, session: &Session) -> Result<AssetCheck, ProjectError> {
        let current = self.scan_assets(session)?;
        let lock = match std::fs::read_to_string(self.root.join(LOCK_FILE)) {
            Ok(text) => Some(parse_lock(&text).map_err(|message| ProjectError::Io {
                action: format!("read {LOCK_FILE}"),
                source: std::io::Error::other(message),
            })?),
            Err(_) => None,
        };
        let locked: HashMap<&str, &crate::assets::LockEntry> = lock
            .iter()
            .flatten()
            .map(|entry| (entry.path.as_str(), entry))
            .collect();
        let mut check = AssetCheck {
            lock_found: lock.is_some(),
            game_found: current.game_found,
            ..AssetCheck::default()
        };
        for asset in &current.assets {
            match asset.status {
                AssetStatus::Missing => check.missing.push(asset.path.clone()),
                AssetStatus::Custom => match locked.get(asset.path.as_str()) {
                    Some(entry) if entry.sha256 != asset.sha256 => {
                        check.changed.push(asset.path.clone());
                    }
                    Some(_) => {}
                    None => check.unlisted.push(asset.path.clone()),
                },
                AssetStatus::Stock | AssetStatus::Unknown => {}
            }
        }
        for entry in lock.iter().flatten() {
            if !current.assets.iter().any(|asset| asset.path == entry.path) {
                check.unused.push(entry.path.clone());
            }
        }
        Ok(check)
    }
}
