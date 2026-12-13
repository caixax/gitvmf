//! Remotes: sending versions to a server and taking them from it.

use std::path::Path;

use gitvmf_vcs::Vcs;
use serde::Serialize;

use super::{AssetCheck, MergeSummary, Project, ProjectError, io_error};
use crate::config::{AssetMode, PROJECT_FILE};
use crate::session::Session;

/// A remote of the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemoteInfo {
    /// Its name, such as `origin`.
    pub name: String,
    /// Its address.
    pub url: String,
}

/// What a push did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PushReport {
    /// The remote.
    pub remote: String,
    /// The branch sent.
    pub branch: String,
    /// Whether anything was sent (false: the remote already had it all).
    pub sent: bool,
    /// Files with unsaved changes, which were not sent.
    pub unsaved: Vec<String>,
    /// Whether custom assets stay on this computer (local asset mode).
    pub assets_stay_local: bool,
}

/// How the current branch stands against its remote.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SyncStatus {
    /// The remote used, `None` when the project has no remote.
    pub remote: Option<String>,
    /// The current branch.
    pub branch: Option<String>,
    /// Whether the remote has this branch (it was pushed before).
    pub published: bool,
    /// Saved versions here that the remote lacks.
    pub ahead: usize,
    /// Versions on the remote that are not here yet (as of the last fetch).
    pub behind: usize,
}

/// The name a clone gets from its address: the last part, without `.git`.
pub fn folder_for(url: &str) -> String {
    let trimmed = url.trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\', ':']).next().unwrap_or(trimmed);
    let name = last.strip_suffix(".git").unwrap_or(last);
    if name.is_empty() {
        "project".to_owned()
    } else {
        name.to_owned()
    }
}

impl Project {
    /// The remotes of the project.
    pub fn remotes(&self) -> Result<Vec<RemoteInfo>, ProjectError> {
        Ok(self
            .repo
            .remotes()?
            .into_iter()
            .map(|remote| RemoteInfo {
                name: remote.name,
                url: remote.url,
            })
            .collect())
    }

    /// Adds a remote.
    pub fn add_remote(&self, name: &str, url: &str) -> Result<(), ProjectError> {
        Ok(self.repo.add_remote(name, url.trim())?)
    }

    /// Removes a remote. The server keeps its copy.
    pub fn remove_remote(&self, name: &str) -> Result<(), ProjectError> {
        Ok(self.repo.remove_remote(name)?)
    }

    /// The remote to use: the one asked for, the one the branch used last,
    /// `origin`, or the only one.
    fn choose_remote(&self, wanted: Option<&str>, branch: &str) -> Result<String, ProjectError> {
        if let Some(wanted) = wanted {
            return Ok(wanted.to_owned());
        }
        if let Some(upstream) = self.repo.upstream(branch)? {
            return Ok(upstream);
        }
        let names: Vec<String> = self
            .repo
            .remotes()?
            .into_iter()
            .map(|remote| remote.name)
            .collect();
        match names.as_slice() {
            [] => Err(ProjectError::NoRemote),
            [only] => Ok(only.clone()),
            _ if names.iter().any(|name| name == "origin") => Ok("origin".to_owned()),
            _ => Err(ProjectError::ChooseRemote { names }),
        }
    }

    fn current_branch(&self) -> Result<String, ProjectError> {
        self.repo.status()?.branch.ok_or(ProjectError::NoBranch)
    }

    /// How the current branch stands against its remote, after downloading
    /// what is new there when `fetch` is set.
    pub fn sync_status(&self, fetch: bool) -> Result<SyncStatus, ProjectError> {
        let branch = self.repo.status()?.branch;
        let Some(name) = branch.clone() else {
            return Ok(SyncStatus::default());
        };
        let remote = match self.choose_remote(None, &name) {
            Ok(remote) => remote,
            Err(ProjectError::NoRemote) => {
                return Ok(SyncStatus {
                    branch,
                    ..SyncStatus::default()
                });
            }
            Err(ProjectError::ChooseRemote { names }) => names[0].clone(),
            Err(error) => return Err(error),
        };
        if fetch {
            self.repo.fetch(&remote)?;
        }
        let counts = self.repo.ahead_behind(&remote, &name)?;
        let saved = self.repo.head()?.is_some();
        let (ahead, behind) = match counts {
            Some(counts) => counts,
            None if saved => (self.repo.log(None, None)?.len(), 0),
            None => (0, 0),
        };
        Ok(SyncStatus {
            remote: Some(remote),
            branch,
            published: counts.is_some(),
            ahead,
            behind,
        })
    }

    /// Sends the saved versions of the current branch, and their tags, to a
    /// remote. Unsaved changes are not sent.
    pub fn push(&self, remote: Option<&str>) -> Result<PushReport, ProjectError> {
        if self.repo.head()?.is_none() {
            return Err(ProjectError::NothingSavedYet);
        }
        let branch = self.current_branch()?;
        let remote = self.choose_remote(remote, &branch)?;
        let sent = self.repo.push(&remote, &branch)?;
        let unsaved = self
            .repo
            .status()?
            .changes
            .into_iter()
            .map(|change| change.path)
            .collect();
        Ok(PushReport {
            remote,
            branch,
            sent,
            unsaved,
            assets_stay_local: self.config.assets.mode == AssetMode::Local,
        })
    }

    /// Takes the new versions of the current branch from a remote and
    /// merges them, maps object by object, like [`Project::merge`].
    pub fn pull(
        &self,
        session: &Session,
        remote: Option<&str>,
    ) -> Result<MergeSummary, ProjectError> {
        let branch = self.current_branch()?;
        let remote = self.choose_remote(remote, &branch)?;
        let label = format!("{remote}/{branch}");
        let summary = self.run_merge(session, &label, |repo, identity| {
            repo.fetch(&remote)?;
            repo.merge_remote(&remote, &branch, identity)
        })?;
        if self.config.assets.mode == AssetMode::Lfs
            && summary.version.is_some()
            && !summary.up_to_date
        {
            self.repo.lfs_pull()?;
        }
        Ok(summary)
    }

    /// Downloads the custom assets of the current version that are stored
    /// with Git LFS, then checks the assets.
    pub fn pull_assets(&self, session: &Session) -> Result<AssetCheck, ProjectError> {
        match self.config.assets.mode {
            AssetMode::Lfs => self.repo.lfs_pull()?,
            AssetMode::Local => return Err(ProjectError::AssetsNotShared { mode: "local" }),
            AssetMode::Store => return Err(ProjectError::AssetsNotShared { mode: "store" }),
        }
        self.check_assets(session)
    }

    /// Copies the project at `url` into `target` (which must not exist or be
    /// empty) and prepares it: drivers registered and, in lfs mode, the
    /// assets downloaded.
    pub fn clone_from(
        session: &Session,
        url: &str,
        target: &Path,
    ) -> Result<Project, ProjectError> {
        let occupied = std::fs::read_dir(target).is_ok_and(|mut entries| entries.next().is_some());
        if occupied {
            return Err(ProjectError::FolderNotEmpty {
                path: target.to_path_buf(),
            });
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(io_error(format!("create {}", parent.display())))?;
        }
        session.git()?.clone_repository(url.trim(), target)?;
        if !target.join(PROJECT_FILE).is_file() {
            return Err(ProjectError::NotAProject {
                url: url.to_owned(),
                path: target.to_path_buf(),
            });
        }
        let project = Project::open(session, target)?;
        if project.config.assets.mode == AssetMode::Lfs {
            project.repo.lfs_pull()?;
        }
        Ok(project)
    }
}

#[cfg(test)]
mod tests {
    use super::folder_for;

    #[test]
    fn clone_folders_come_from_the_address() {
        assert_eq!(folder_for("https://github.com/me/kz_cave.git"), "kz_cave");
        assert_eq!(
            folder_for("https://forgejo.example.com/me/kz_cave/"),
            "kz_cave"
        );
        assert_eq!(folder_for("git@github.com:me/kz_cave.git"), "kz_cave");
        assert_eq!(folder_for("C:\\maps\\shared\\kz_cave.git"), "kz_cave");
        assert_eq!(folder_for("kz_cave"), "kz_cave");
    }
}
