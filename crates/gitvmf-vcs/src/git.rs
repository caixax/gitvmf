//! A backend that drives the system `git` executable.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::error::VcsError;
use crate::status::{ChangeKind, FileChange, RepoStatus, parse_porcelain_v2};
use crate::{Branch, Commit, Identity, MergeOutcome, Remote, Revision, Tag, Vcs};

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
    prompts: bool,
    sign_in_windows: bool,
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
            prompts: false,
            sign_in_windows: false,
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

    /// Lets git and its credential helpers ask for a sign-in when talking
    /// to servers. Only for programs run from an interactive terminal.
    pub fn with_prompts(mut self, allow: bool) -> Git {
        self.prompts = allow;
        self
    }

    /// Lets credential helpers (such as Git Credential Manager) open their
    /// sign-in windows when talking to servers, for programs without a
    /// terminal. Git itself still never waits for terminal input.
    pub fn with_sign_in_windows(mut self, allow: bool) -> Git {
        self.sign_in_windows = allow;
        self
    }

    /// Clones `url` into `dir`, which must not exist or be empty.
    pub fn clone_repository(&self, url: &str, dir: &Path) -> Result<GitRepository, VcsError> {
        let output = self
            .network_command(None)
            .args(["clone", "-q", "--", url])
            .arg(dir)
            .output()?;
        if !output.status.success() {
            return Err(remote_failure("clone", url, dir, &output));
        }
        self.open(dir)
    }

    fn base_command(&self) -> Command {
        self.prepared(false)
    }

    /// A command that talks to servers: when prompts are allowed, it may
    /// ask for a sign-in in the terminal.
    fn network_command(&self, dir: Option<&Path>) -> Command {
        let mut command = self.prepared(true);
        if let Some(dir) = dir {
            command.arg("-C").arg(dir);
        }
        command
    }

    fn prepared(&self, network: bool) -> Command {
        let prompts = network && self.prompts;
        let mut command = Command::new(&self.program);
        command.env("LC_ALL", "C").env("LANG", "C");
        if prompts {
            command.stdin(Stdio::inherit());
        } else {
            command.stdin(Stdio::null());
        }
        if !prompts && !(network && self.sign_in_windows) {
            command.env("GIT_TERMINAL_PROMPT", "0");
        }
        for (key, value) in &self.env {
            command.env(key, value);
        }
        #[cfg(windows)]
        if !prompts {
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

/// `git log` format: fields separated by the unit separator, commits by NUL.
const LOG_FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%ad%x1f%s%x1f%b";
const LOG_DATE: &str = "--date=format:%Y-%m-%d %H:%M";

impl GitRepository {
    /// Settings of this repository whose names start with `prefix`, such
    /// as `filter.gitvmf.`, from the repository's own config only.
    pub fn local_config(&self, prefix: &str) -> Result<Vec<(String, String)>, VcsError> {
        let pattern = format!("^{}", prefix.replace('.', "\\."));
        let output = self
            .git
            .command(&self.root)
            .args(["config", "--local", "-z", "--get-regexp", &pattern])
            .output()?;
        match output.status.code() {
            Some(0) => Ok(String::from_utf8_lossy(&output.stdout)
                .split('\0')
                .filter(|entry| !entry.is_empty())
                .map(|entry| match entry.split_once('\n') {
                    Some((key, value)) => (key.to_owned(), value.to_owned()),
                    None => (entry.to_owned(), String::new()),
                })
                .collect()),
            Some(1) => Ok(Vec::new()),
            _ => Err(failure("config", &self.root, &output)),
        }
    }

    /// Sets a setting in the repository's own config.
    pub fn set_local_config(&self, key: &str, value: &str) -> Result<(), VcsError> {
        self.run("config", &["config", "--local", key, value])
            .map(drop)
    }

    /// Downloads the Git LFS files of the current version and puts them in
    /// place of their pointers (`git lfs pull`).
    pub fn lfs_pull(&self) -> Result<(), VcsError> {
        let output = self
            .git
            .network_command(Some(&self.root))
            .args(["lfs", "pull"])
            .output()?;
        if output.status.success() {
            Ok(())
        } else {
            Err(remote_failure(
                "lfs",
                "the Git LFS server",
                &self.root,
                &output,
            ))
        }
    }

    fn merge_target(
        &self,
        target: &str,
        author: &Identity,
        remote: Option<&str>,
    ) -> Result<MergeOutcome, VcsError> {
        let before = self.head()?;
        let output = self
            .git
            .command(&self.root)
            .env("GIT_AUTHOR_NAME", &author.name)
            .env("GIT_AUTHOR_EMAIL", &author.email)
            .env("GIT_COMMITTER_NAME", &author.name)
            .env("GIT_COMMITTER_EMAIL", &author.email)
            .args(["merge", "--no-edit", target])
            .output()?;
        let after = self.head()?;
        if output.status.success() {
            return Ok(MergeOutcome {
                up_to_date: before == after,
                revision: after,
                conflicts: Vec::new(),
            });
        }
        let conflicts = self.run("diff", &["diff", "--name-only", "-z", "--diff-filter=U"])?;
        let conflicts: Vec<String> = String::from_utf8_lossy(&conflicts.stdout)
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect();
        if !conflicts.is_empty() {
            return Ok(MergeOutcome {
                revision: None,
                conflicts,
                up_to_date: false,
            });
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("would be overwritten") {
            let files = stderr
                .lines()
                .filter_map(|line| line.strip_prefix('\t'))
                .map(|path| path.trim().to_owned())
                .collect();
            return Err(VcsError::WouldOverwrite { files });
        }
        if let Some(remote) = remote
            && stderr.contains("unrelated histories")
        {
            return Err(VcsError::UnrelatedHistories {
                remote: remote.to_owned(),
            });
        }
        Err(failure("merge", &self.root, &output))
    }

    /// Enables Git LFS for this repository (`git lfs install --local`).
    pub fn install_lfs(&self) -> Result<(), VcsError> {
        self.run("lfs", &["lfs", "install", "--local"]).map(drop)
    }

    /// The folder holding the repository data (`.git` for a normal
    /// checkout), shared by all worktrees.
    pub fn data_dir(&self) -> Result<PathBuf, VcsError> {
        let output = self.run(
            "rev-parse",
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )?;
        Ok(native_path(String::from_utf8_lossy(&output.stdout).trim()))
    }

    /// Of the given files, those whose content, as git would store it
    /// (through the filters), is the same as what is staged.
    fn unchanged_files(&self, paths: &[String]) -> Result<Vec<String>, VcsError> {
        let paths: Vec<&String> = paths.iter().filter(|path| !path.contains('\n')).collect();
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let mut child = self
            .git
            .command(&self.root)
            .args(["hash-object", "--stdin-paths"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write as _;
            let list: String = paths.iter().map(|path| format!("{path}\n")).collect();
            stdin.write_all(list.as_bytes())?;
        }
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(failure("hash-object", &self.root, &output));
        }
        let on_disk = String::from_utf8_lossy(&output.stdout).into_owned();
        let on_disk: Vec<&str> = on_disk.lines().collect();

        let mut args = vec!["ls-files", "-s", "-z", "--"];
        args.extend(paths.iter().map(|path| path.as_str()));
        let listed = self.run("ls-files", &args)?;
        let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
        let staged: HashMap<&str, &str> = listed
            .split('\0')
            .filter_map(|entry| {
                let (meta, path) = entry.split_once('\t')?;
                Some((path, meta.split(' ').nth(1)?))
            })
            .collect();

        Ok(paths
            .iter()
            .zip(on_disk)
            .filter(|(path, hash)| staged.get(path.as_str()) == Some(hash))
            .map(|(path, _)| (*path).clone())
            .collect())
    }

    /// Fails with [`VcsError::InvalidName`] unless git accepts the name
    /// (checked with the given `check-ref-format` arguments).
    fn check_name(&self, kind: &'static str, args: &[&str], name: &str) -> Result<(), VcsError> {
        let accepted = !name.starts_with('-')
            && self
                .git
                .base_command()
                .args(args)
                .output()?
                .status
                .success();
        if accepted {
            Ok(())
        } else {
            Err(VcsError::InvalidName {
                kind,
                name: name.to_owned(),
            })
        }
    }

    fn branch_exists(&self, name: &str) -> Result<bool, VcsError> {
        Ok(self
            .git
            .command(&self.root)
            .args(["show-ref", "--verify", "--quiet"])
            .arg(format!("refs/heads/{name}"))
            .output()?
            .status
            .success())
    }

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
        let (mut status, modified_on_disk) = parse_porcelain_v2(&output.stdout);
        let unchanged = self.unchanged_files(&modified_on_disk)?;
        if !unchanged.is_empty() {
            status
                .changes
                .retain(|change| !unchanged.contains(&change.path));
            // Store the current size and dates so git agrees from now on
            // (and does not block switching branches). The stored content
            // is the same, so nothing changes in the history.
            if let Err(error) = self.stage(&unchanged) {
                tracing::debug!(%error, "cannot refresh what git knows about unchanged files");
            }
        }
        Ok(status)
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
        self.commit_as(message, author, author)
    }

    fn commit_as(
        &self,
        message: &str,
        author: &Identity,
        committer: &Identity,
    ) -> Result<Revision, VcsError> {
        let staged = self
            .git
            .command(&self.root)
            .args(["diff", "--cached", "--quiet"])
            .output()?;
        // An open merge needs its version even when nothing else changed.
        if staged.status.success() && self.open_merge()?.is_none() {
            return Err(VcsError::NothingToCommit);
        }
        let output = self
            .git
            .command(&self.root)
            .env("GIT_AUTHOR_NAME", &author.name)
            .env("GIT_AUTHOR_EMAIL", &author.email)
            .env("GIT_COMMITTER_NAME", &committer.name)
            .env("GIT_COMMITTER_EMAIL", &committer.email)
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

    fn resolve(&self, spec: &str) -> Result<Revision, VcsError> {
        let output = self
            .git
            .command(&self.root)
            .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
            .arg(format!("{spec}^{{commit}}"))
            .output()?;
        if !output.status.success() {
            return Err(VcsError::UnknownRevision {
                spec: spec.to_owned(),
            });
        }
        let id = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        Ok(Revision::new(id))
    }

    fn log(&self, limit: Option<usize>, path: Option<&str>) -> Result<Vec<Commit>, VcsError> {
        if self.head()?.is_none() {
            return Ok(Vec::new());
        }
        let mut args = vec![
            "log".to_owned(),
            "-z".to_owned(),
            LOG_FORMAT.to_owned(),
            LOG_DATE.to_owned(),
        ];
        if let Some(limit) = limit {
            args.push(format!("--max-count={limit}"));
        }
        args.push("HEAD".to_owned());
        if let Some(path) = path {
            args.push("--".to_owned());
            args.push(path.to_owned());
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = self.run("log", &args)?;
        Ok(parse_log(&output.stdout))
    }

    fn commit_info(&self, revision: &Revision) -> Result<Commit, VcsError> {
        let output = self.run(
            "log",
            &[
                "log",
                "-z",
                "--max-count=1",
                LOG_FORMAT,
                LOG_DATE,
                revision.as_str(),
            ],
        )?;
        parse_log(&output.stdout)
            .into_iter()
            .next()
            .ok_or_else(|| VcsError::UnknownRevision {
                spec: revision.to_string(),
            })
    }

    fn read_file(&self, revision: &Revision, path: &str) -> Result<Option<Vec<u8>>, VcsError> {
        let listed = self.run(
            "ls-tree",
            &[
                "ls-tree",
                "-z",
                "--name-only",
                revision.as_str(),
                "--",
                path,
            ],
        )?;
        if listed.stdout.is_empty() {
            return Ok(None);
        }
        let spec = format!("{}:{path}", revision.as_str());
        let output = self.run("cat-file", &["cat-file", "blob", &spec])?;
        Ok(Some(output.stdout))
    }

    fn changes_in(&self, revision: &Revision) -> Result<Vec<FileChange>, VcsError> {
        let output = self.run(
            "diff-tree",
            &[
                "diff-tree",
                "--root",
                "--no-commit-id",
                "-r",
                "-M",
                "-z",
                "--name-status",
                "--no-ext-diff",
                "--no-textconv",
                revision.as_str(),
            ],
        )?;
        Ok(parse_name_status(&output.stdout))
    }

    fn changes_between(
        &self,
        from: &Revision,
        to: Option<&Revision>,
    ) -> Result<Vec<FileChange>, VcsError> {
        let mut args = vec![
            "diff",
            "-M",
            "-z",
            "--name-status",
            "--no-ext-diff",
            "--no-textconv",
            from.as_str(),
        ];
        if let Some(to) = to {
            args.push(to.as_str());
        }
        let output = self.run("diff", &args)?;
        let mut changes = parse_name_status(&output.stdout);
        if to.is_none() {
            let untracked = self
                .status()?
                .changes
                .into_iter()
                .filter(|change| change.kind == ChangeKind::Added)
                .filter(|change| !changes.iter().any(|known| known.path == change.path));
            changes.extend(untracked.collect::<Vec<_>>());
            changes.sort_by(|a, b| a.path.cmp(&b.path));
        }
        Ok(changes)
    }

    fn list_files(&self, revision: &Revision) -> Result<Vec<String>, VcsError> {
        let output = self.run(
            "ls-tree",
            &["ls-tree", "-r", "-z", "--name-only", revision.as_str()],
        )?;
        let mut files: Vec<String> = String::from_utf8_lossy(&output.stdout)
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect();
        files.sort();
        Ok(files)
    }

    fn branches(&self) -> Result<Vec<Branch>, VcsError> {
        let output = self.run(
            "for-each-ref",
            &[
                "for-each-ref",
                "refs/heads",
                "--format=%(refname:short)%1f%(objectname)%1f%(HEAD)%1f%(subject)%1f%(authordate:format:%Y-%m-%d %H:%M)%1f%(authorname)",
            ],
        )?;
        let mut branches: Vec<Branch> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let fields: Vec<&str> = line.split('\x1f').collect();
                let [name, id, head, summary, date, author] = fields[..] else {
                    return None;
                };
                Some(Branch {
                    name: name.to_owned(),
                    revision: Some(Revision::new(id)),
                    current: head == "*",
                    summary: summary.to_owned(),
                    date: date.to_owned(),
                    author: author.to_owned(),
                })
            })
            .collect();
        // A new branch without versions is not listed by git.
        let current = self
            .git
            .command(&self.root)
            .args(["symbolic-ref", "--quiet", "--short", "HEAD"])
            .output()?;
        let current = String::from_utf8_lossy(&current.stdout).trim().to_owned();
        if !current.is_empty() && !branches.iter().any(|branch| branch.name == current) {
            branches.push(Branch {
                name: current,
                revision: None,
                current: true,
                summary: String::new(),
                date: String::new(),
                author: String::new(),
            });
        }
        branches.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(branches)
    }

    fn create_branch(&self, name: &str, start: &Revision) -> Result<(), VcsError> {
        self.check_name("branch", &["check-ref-format", "--branch", name], name)?;
        let output = self
            .git
            .command(&self.root)
            .args(["branch", name, start.as_str()])
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        match failure("branch", &self.root, &output) {
            VcsError::CommandFailed { message, .. } if message.contains("already exists") => {
                Err(VcsError::BranchExists {
                    name: name.to_owned(),
                })
            }
            error => Err(error),
        }
    }

    fn switch_branch(&self, name: &str) -> Result<(), VcsError> {
        if !self.branch_exists(name)? {
            return Err(VcsError::UnknownBranch {
                name: name.to_owned(),
            });
        }
        let output = self
            .git
            .command(&self.root)
            .args(["switch", "--no-guess", name])
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("would be overwritten") {
            let files = stderr
                .lines()
                .filter_map(|line| line.strip_prefix('\t'))
                .map(|path| path.trim().to_owned())
                .collect();
            return Err(VcsError::WouldOverwrite { files });
        }
        Err(failure("switch", &self.root, &output))
    }

    fn delete_branch(&self, name: &str, force: bool) -> Result<(), VcsError> {
        if !self.branch_exists(name)? {
            return Err(VcsError::UnknownBranch {
                name: name.to_owned(),
            });
        }
        let flag = if force { "-D" } else { "-d" };
        let output = self
            .git
            .command(&self.root)
            .args(["branch", flag, name])
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        match failure("branch", &self.root, &output) {
            VcsError::CommandFailed { message, .. } if message.contains("not fully merged") => {
                Err(VcsError::BranchNotMerged {
                    name: name.to_owned(),
                })
            }
            error => Err(error),
        }
    }

    fn tags(&self) -> Result<Vec<Tag>, VcsError> {
        let output = self.run(
            "for-each-ref",
            &[
                "for-each-ref",
                "refs/tags",
                "--sort=-creatordate",
                "--format=%(refname:short)%1f%(objectname)%1f%(*objectname)%1f%(contents:subject)%1f%(creatordate:format:%Y-%m-%d %H:%M)%1f%(taggername)",
            ],
        )?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                let fields: Vec<&str> = line.split('\x1f').collect();
                let [name, id, peeled, message, date, tagger] = fields[..] else {
                    return None;
                };
                // Annotated tags point to a tag object; the version is the
                // object it peels to.
                let id = if peeled.is_empty() { id } else { peeled };
                Some(Tag {
                    name: name.to_owned(),
                    revision: Revision::new(id),
                    message: message.to_owned(),
                    date: date.to_owned(),
                    tagger: tagger.to_owned(),
                })
            })
            .collect())
    }

    fn create_tag(
        &self,
        name: &str,
        revision: &Revision,
        message: &str,
        tagger: &Identity,
    ) -> Result<(), VcsError> {
        let full = format!("refs/tags/{name}");
        self.check_name("tag", &["check-ref-format", &full], name)?;
        let output = self
            .git
            .command(&self.root)
            .env("GIT_COMMITTER_NAME", &tagger.name)
            .env("GIT_COMMITTER_EMAIL", &tagger.email)
            .args(["tag", "-a", "-m", message, name, revision.as_str()])
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        match failure("tag", &self.root, &output) {
            VcsError::CommandFailed { message, .. } if message.contains("already exists") => {
                Err(VcsError::TagExists {
                    name: name.to_owned(),
                })
            }
            error => Err(error),
        }
    }

    fn delete_tag(&self, name: &str) -> Result<(), VcsError> {
        let output = self
            .git
            .command(&self.root)
            .args(["tag", "-d", name])
            .output()?;
        if output.status.success() {
            return Ok(());
        }
        match failure("tag", &self.root, &output) {
            VcsError::CommandFailed { message, .. } if message.contains("not found") => {
                Err(VcsError::UnknownTag {
                    name: name.to_owned(),
                })
            }
            error => Err(error),
        }
    }

    fn merge_branch(&self, name: &str, author: &Identity) -> Result<MergeOutcome, VcsError> {
        if !self.branch_exists(name)? {
            return Err(VcsError::UnknownBranch {
                name: name.to_owned(),
            });
        }
        self.merge_target(name, author, None)
    }

    fn abort_merge(&self) -> Result<(), VcsError> {
        self.run("merge", &["merge", "--abort"]).map(drop)
    }

    fn open_merge(&self) -> Result<Option<String>, VcsError> {
        let data = self.data_dir()?;
        if !data.join("MERGE_HEAD").is_file() {
            return Ok(None);
        }
        let message = std::fs::read_to_string(data.join("MERGE_MSG")).unwrap_or_default();
        let summary = message
            .lines()
            .find(|line| !line.trim().is_empty() && !line.starts_with('#'))
            .unwrap_or("Merge")
            .to_owned();
        Ok(Some(summary))
    }

    fn remotes(&self) -> Result<Vec<Remote>, VcsError> {
        let output = self.run("remote", &["remote", "-v"])?;
        let mut remotes: Vec<Remote> = Vec::new();
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let mut parts = line.split_whitespace();
            if let (Some(name), Some(url)) = (parts.next(), parts.next())
                && !remotes.iter().any(|remote| remote.name == name)
            {
                remotes.push(Remote {
                    name: name.to_owned(),
                    url: url.to_owned(),
                });
            }
        }
        Ok(remotes)
    }

    fn add_remote(&self, name: &str, url: &str) -> Result<(), VcsError> {
        let full = format!("refs/remotes/{name}/x");
        self.check_name("remote", &["check-ref-format", &full], name)?;
        if self.remotes()?.iter().any(|remote| remote.name == name) {
            return Err(VcsError::RemoteExists {
                name: name.to_owned(),
            });
        }
        self.run("remote", &["remote", "add", "--", name, url])
            .map(drop)
    }

    fn remove_remote(&self, name: &str) -> Result<(), VcsError> {
        if !self.remotes()?.iter().any(|remote| remote.name == name) {
            return Err(VcsError::UnknownRemote {
                name: name.to_owned(),
            });
        }
        self.run("remote", &["remote", "remove", name]).map(drop)
    }

    fn upstream(&self, branch: &str) -> Result<Option<String>, VcsError> {
        let key = format!("branch.{branch}.remote");
        Ok(self
            .local_config(&key)?
            .into_iter()
            .find(|(name, _)| *name == key)
            .map(|(_, remote)| remote))
    }

    fn push(&self, remote: &str, branch: &str) -> Result<bool, VcsError> {
        self.known_remote(remote)?;
        let output = self
            .git
            .network_command(Some(&self.root))
            .args(["push", "--follow-tags", "-u", remote])
            .arg(format!("refs/heads/{branch}:refs/heads/{branch}"))
            .output()?;
        if !output.status.success() {
            return Err(remote_failure("push", remote, &self.root, &output));
        }
        Ok(!String::from_utf8_lossy(&output.stderr).contains("Everything up-to-date"))
    }

    fn fetch(&self, remote: &str) -> Result<(), VcsError> {
        self.known_remote(remote)?;
        let output = self
            .git
            .network_command(Some(&self.root))
            .args(["fetch", "-q", "--tags", remote])
            .output()?;
        if output.status.success() {
            Ok(())
        } else {
            Err(remote_failure("fetch", remote, &self.root, &output))
        }
    }

    fn ahead_behind(&self, remote: &str, branch: &str) -> Result<Option<(usize, usize)>, VcsError> {
        let tracking = format!("refs/remotes/{remote}/{branch}");
        let known = self
            .git
            .command(&self.root)
            .args(["show-ref", "--verify", "--quiet", &tracking])
            .output()?
            .status
            .success();
        if !known {
            return Ok(None);
        }
        if self.head()?.is_none() {
            let output = self.run("rev-list", &["rev-list", "--count", &tracking])?;
            let behind = String::from_utf8_lossy(&output.stdout)
                .trim()
                .parse()
                .unwrap_or(0);
            return Ok(Some((0, behind)));
        }
        let range = format!("HEAD...{tracking}");
        let output = self.run("rev-list", &["rev-list", "--left-right", "--count", &range])?;
        let text = String::from_utf8_lossy(&output.stdout);
        let mut counts = text
            .split_whitespace()
            .map(|count| count.parse().unwrap_or(0));
        Ok(Some((
            counts.next().unwrap_or(0),
            counts.next().unwrap_or(0),
        )))
    }

    fn merge_remote(
        &self,
        remote: &str,
        branch: &str,
        author: &Identity,
    ) -> Result<MergeOutcome, VcsError> {
        let tracking = format!("refs/remotes/{remote}/{branch}");
        let known = self
            .git
            .command(&self.root)
            .args(["show-ref", "--verify", "--quiet", &tracking])
            .output()?
            .status
            .success();
        if !known {
            return Ok(MergeOutcome {
                revision: self.head()?,
                conflicts: Vec::new(),
                up_to_date: true,
            });
        }
        self.merge_target(&tracking, author, Some(remote))
    }
}

impl GitRepository {
    fn known_remote(&self, name: &str) -> Result<(), VcsError> {
        if self.remotes()?.iter().any(|remote| remote.name == name) {
            Ok(())
        } else {
            Err(VcsError::UnknownRemote {
                name: name.to_owned(),
            })
        }
    }
}

/// Turns a failed git process that talked to a server into an error,
/// explaining sign-in, network and rejection problems in plain words.
fn remote_failure(command: &str, remote: &str, dir: &Path, output: &Output) -> VcsError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    classify_remote_error(remote, &stderr).unwrap_or_else(|| failure(command, dir, output))
}

fn classify_remote_error(remote: &str, message: &str) -> Option<VcsError> {
    const REJECTED: [&str; 3] = ["[rejected]", "non-fast-forward", "fetch first"];
    const AUTHENTICATION: [&str; 11] = [
        "Authentication failed",
        "could not read Username",
        "could not read Password",
        "terminal prompts disabled",
        "Permission denied (publickey",
        "HTTP Basic: Access denied",
        "Invalid username or password",
        "returned error: 401",
        "returned error: 403",
        "Authorization error",
        "Host key verification failed",
    ];
    const NOT_FOUND: [&str; 4] = [
        "Repository not found",
        "does not appear to be a git repository",
        "' does not exist",
        "returned error: 404",
    ];
    const NETWORK: [&str; 9] = [
        "Could not resolve host",
        "Failed to connect",
        "Connection timed out",
        "Connection refused",
        "Could not connect",
        "Network is unreachable",
        "Operation timed out",
        "unable to access",
        "Could not read from remote repository",
    ];
    let has = |patterns: &[&str]| patterns.iter().any(|pattern| message.contains(pattern));
    let remote = remote.to_owned();
    if has(&REJECTED) {
        return Some(VcsError::PushRejected { remote });
    }
    if has(&AUTHENTICATION) {
        return Some(VcsError::AuthenticationFailed { remote });
    }
    if has(&NOT_FOUND) {
        return Some(VcsError::RemoteNotFound { remote });
    }
    if has(&NETWORK) {
        let detail = message
            .lines()
            .map(str::trim)
            .find(|line| NETWORK.iter().any(|pattern| line.contains(pattern)))
            .unwrap_or_default();
        let detail = detail.trim_start_matches("fatal: ").to_owned();
        return Some(VcsError::NetworkUnavailable { remote, detail });
    }
    None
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

/// Parses `git log -z` output in [`LOG_FORMAT`].
fn parse_log(output: &[u8]) -> Vec<Commit> {
    String::from_utf8_lossy(output)
        .split('\0')
        .filter(|record| !record.trim().is_empty())
        .filter_map(|record| {
            let fields: Vec<&str> = record.trim_start_matches('\n').splitn(8, '\x1f').collect();
            let [id, parents, name, email, time, date, summary, body] = fields[..] else {
                return None;
            };
            Some(Commit {
                revision: Revision::new(id),
                parents: parents.split_whitespace().map(Revision::new).collect(),
                author: Identity {
                    name: name.to_owned(),
                    email: email.to_owned(),
                },
                timestamp: time.parse().unwrap_or(0),
                date: date.to_owned(),
                summary: summary.to_owned(),
                body: body.trim_end().to_owned(),
            })
        })
        .collect()
}

/// Parses `--name-status -z` output.
fn parse_name_status(output: &[u8]) -> Vec<FileChange> {
    let text = String::from_utf8_lossy(output);
    let mut fields = text.split('\0').filter(|field| !field.is_empty());
    let mut changes = Vec::new();
    while let Some(status) = fields.next() {
        let Some(first) = fields.next() else { break };
        let (kind, path, from) = match status.as_bytes().first() {
            Some(b'A') => (ChangeKind::Added, first, None),
            Some(b'D') => (ChangeKind::Deleted, first, None),
            Some(b'U') => (ChangeKind::Conflicted, first, None),
            Some(b'R') => match fields.next() {
                Some(new) => (ChangeKind::Renamed, new, Some(first.to_owned())),
                None => break,
            },
            Some(b'C') => match fields.next() {
                Some(new) => (ChangeKind::Added, new, None),
                None => break,
            },
            _ => (ChangeKind::Modified, first, None),
        };
        changes.push(FileChange {
            path: path.to_owned(),
            kind,
            from,
        });
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes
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
    fn remote_errors_are_explained() {
        let explain = |message: &str| classify_remote_error("origin", message);
        assert!(matches!(
            explain(
                " ! [rejected]        main -> main (fetch first)\nerror: failed to push some refs"
            ),
            Some(VcsError::PushRejected { .. })
        ));
        assert!(matches!(
            explain(
                "fatal: could not read Username for 'https://github.com': terminal prompts disabled"
            ),
            Some(VcsError::AuthenticationFailed { .. })
        ));
        assert!(matches!(
            explain(
                "git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository."
            ),
            Some(VcsError::AuthenticationFailed { .. })
        ));
        assert!(matches!(
            explain(
                "remote: Repository not found.\nfatal: repository 'https://github.com/a/b.git/' not found"
            ),
            Some(VcsError::RemoteNotFound { .. })
        ));
        let Some(VcsError::NetworkUnavailable { detail, .. }) = explain(
            "fatal: unable to access 'https://example.invalid/a.git/': Could not resolve host: example.invalid",
        ) else {
            panic!("not a network error");
        };
        assert!(detail.starts_with("unable to access"), "{detail}");
        assert!(matches!(
            explain("fatal: repository '/tmp/nowhere.git' does not exist"),
            Some(VcsError::RemoteNotFound { .. })
        ));
        assert!(explain("fatal: something else").is_none());
    }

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
