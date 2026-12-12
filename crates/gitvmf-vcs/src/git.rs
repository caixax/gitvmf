//! A backend that drives the system `git` executable.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::error::VcsError;
use crate::status::{RepoStatus, parse_porcelain_v2};
use crate::{Identity, Revision, Vcs};

/// A git version such as 2.45.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct GitVersion {
    /// Major version.
    pub major: u32,
    /// Minor version.
    pub minor: u32,
    /// Patch version.
    pub patch: u32,
}

impl GitVersion {
    /// The oldest git gitvmf works with (`init --initial-branch` and
    /// `status --porcelain=v2` are needed).
    pub const MINIMUM: GitVersion = GitVersion::new(2, 28, 0);

    /// A version from its parts.
    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Parses `git --version` output such as `git version 2.45.1.windows.1`.
    pub fn parse(text: &str) -> Option<GitVersion> {
        let version = text.trim().strip_prefix("git version ")?;
        let mut parts = version
            .split(|c: char| !c.is_ascii_digit())
            .map(str::parse::<u32>);
        let major = parts.next()?.ok()?;
        let minor = parts.next()?.ok()?;
        let patch = parts.next().and_then(Result::ok).unwrap_or(0);
        Some(GitVersion::new(major, minor, patch))
    }
}

impl fmt::Display for GitVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// The installed `git` program.
#[derive(Debug, Clone)]
pub struct Git {
    program: OsString,
    env: Vec<(OsString, OsString)>,
    version: GitVersion,
}

/// Keeps git from opening a console window when called from the desktop
/// application.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl Git {
    /// Finds `git` on the PATH and checks its version.
    pub fn detect() -> Result<Git, VcsError> {
        Git::detect_with_env(Vec::new())
    }

    /// Like [`Git::detect`], with extra environment variables passed to
    /// every git process. Tests use it to ignore the user's git settings.
    pub fn detect_with_env(env: Vec<(OsString, OsString)>) -> Result<Git, VcsError> {
        let mut git = Git {
            program: OsString::from("git"),
            env,
            version: GitVersion::MINIMUM,
        };
        let output = git
            .base_command()
            .arg("--version")
            .output()
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => VcsError::GitMissing,
                _ => VcsError::Io(error),
            })?;
        let text = String::from_utf8_lossy(&output.stdout);
        let version = GitVersion::parse(&text).ok_or_else(|| VcsError::CommandFailed {
            command: "--version".into(),
            message: format!("unexpected output {:?}", text.trim()),
        })?;
        if version < GitVersion::MINIMUM {
            return Err(VcsError::GitTooOld {
                found: version,
                required: GitVersion::MINIMUM,
            });
        }
        git.version = version;
        tracing::debug!(%version, "found git");
        Ok(git)
    }

    /// The installed git version.
    pub fn version(&self) -> GitVersion {
        self.version
    }

    /// The installed Git LFS version, if Git LFS is installed.
    pub fn lfs_version(&self) -> Option<String> {
        let output = self.base_command().args(["lfs", "version"]).output().ok()?;
        if !output.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let version = text.trim().strip_prefix("git-lfs/")?;
        Some(version.split_whitespace().next()?.to_owned())
    }

    /// The name and email git would use for commits made in `dir`, from the
    /// git settings. `None` if either is not set.
    pub fn identity(&self, dir: &Path) -> Result<Option<Identity>, VcsError> {
        let name = self.config_value(dir, "user.name")?;
        let email = self.config_value(dir, "user.email")?;
        Ok(name
            .zip(email)
            .map(|(name, email)| Identity { name, email }))
    }

    /// Creates a repository in `dir` with `main` as the first branch.
    pub fn init(&self, dir: &Path) -> Result<GitRepository, VcsError> {
        let output = self
            .command(dir)
            .args(["init", "-q", "--initial-branch=main"])
            .output()?;
        if !output.status.success() {
            return Err(failure("init", dir, &output));
        }
        self.open(dir)
    }

    /// Opens the repository that contains `dir`.
    pub fn open(&self, dir: &Path) -> Result<GitRepository, VcsError> {
        let output = self
            .command(dir)
            .args(["rev-parse", "--show-toplevel"])
            .output()?;
        if !output.status.success() {
            return Err(failure("rev-parse", dir, &output));
        }
        let root = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        Ok(GitRepository {
            git: self.clone(),
            root: native_path(&root),
        })
    }

    fn config_value(&self, dir: &Path, key: &str) -> Result<Option<String>, VcsError> {
        let output = self.command(dir).args(["config", "--get", key]).output()?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim().to_owned(),
            )),
            Some(1) => Ok(None),
            _ => Err(failure("config", dir, &output)),
        }
    }

    fn base_command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null());
        for (key, value) in &self.env {
            command.env(key, value);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
    }

    fn command(&self, dir: &Path) -> Command {
        let mut command = self.base_command();
        command.arg("-C").arg(dir);
        command
    }
}

/// A git repository, the history of one project.
#[derive(Debug, Clone)]
pub struct GitRepository {
    git: Git,
    root: PathBuf,
}

impl GitRepository {
    fn run(&self, command: &str, args: &[&str]) -> Result<Output, VcsError> {
        let output = self.git.command(&self.root).args(args).output()?;
        if output.status.success() {
            Ok(output)
        } else {
            Err(failure(command, &self.root, &output))
        }
    }
}

impl Vcs for GitRepository {
    fn root(&self) -> &Path {
        &self.root
    }

    fn status(&self) -> Result<RepoStatus, VcsError> {
        let output = self
            .git
            .command(&self.root)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .args([
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                "--untracked-files=all",
            ])
            .output()?;
        if !output.status.success() {
            return Err(failure("status", &self.root, &output));
        }
        Ok(parse_porcelain_v2(&output.stdout))
    }

    fn head(&self) -> Result<Option<Revision>, VcsError> {
        let output = self
            .git
            .command(&self.root)
            .args(["rev-parse", "--verify", "--quiet", "HEAD"])
            .output()?;
        if !output.status.success() {
            return Ok(None);
        }
        let id = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        Ok(Some(Revision::new(id)))
    }

    fn stage(&self, paths: &[String]) -> Result<(), VcsError> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args = vec!["add", "-A", "--"];
        args.extend(paths.iter().map(String::as_str));
        self.run("add", &args).map(drop)
    }

    fn commit(&self, message: &str, author: &Identity) -> Result<Revision, VcsError> {
        let staged = self
            .git
            .command(&self.root)
            .args(["diff", "--cached", "--quiet"])
            .output()?;
        if staged.status.success() {
            return Err(VcsError::NothingToCommit);
        }
        let output = self
            .git
            .command(&self.root)
            .env("GIT_AUTHOR_NAME", &author.name)
            .env("GIT_AUTHOR_EMAIL", &author.email)
            .env("GIT_COMMITTER_NAME", &author.name)
            .env("GIT_COMMITTER_EMAIL", &author.email)
            .args(["commit", "-q", "-m", message])
            .output()?;
        if !output.status.success() {
            return Err(failure("commit", &self.root, &output));
        }
        self.head()?.ok_or_else(|| VcsError::CommandFailed {
            command: "commit".into(),
            message: "the new version cannot be found".into(),
        })
    }
}

/// Turns a failed git process into an error, recognizing the failures that
/// have a specific explanation.
fn failure(command: &str, dir: &Path, output: &Output) -> VcsError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let message = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    if message.contains("not a git repository") {
        return VcsError::NotARepository {
            path: dir.to_path_buf(),
        };
    }
    if message.contains("dubious ownership") {
        return VcsError::UnsafeRepository {
            path: dir.to_path_buf(),
        };
    }
    VcsError::CommandFailed {
        command: command.to_owned(),
        message: message.to_owned(),
    }
}

/// Git prints paths with `/`; use the platform separator.
fn native_path(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.replace('/', "\\"))
    } else {
        PathBuf::from(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_git_versions() {
        assert_eq!(
            GitVersion::parse("git version 2.55.0.windows.2\n"),
            Some(GitVersion::new(2, 55, 0))
        );
        assert_eq!(
            GitVersion::parse("git version 2.39.5 (Apple Git-154)"),
            Some(GitVersion::new(2, 39, 5))
        );
        assert_eq!(
            GitVersion::parse("git version 2.30"),
            Some(GitVersion::new(2, 30, 0))
        );
        assert_eq!(GitVersion::parse("hello"), None);
        assert!(GitVersion::new(2, 27, 9) < GitVersion::MINIMUM);
        assert_eq!(GitVersion::new(2, 28, 0).to_string(), "2.28.0");
    }
}
