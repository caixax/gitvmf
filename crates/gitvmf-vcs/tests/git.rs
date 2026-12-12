//! Tests of the git backend against the real `git` program.
//!
//! Every test uses its own temporary folder and an empty global git config,
//! so the settings of the machine running the tests do not matter.

use std::ffi::OsString;
use std::fs;
use std::path::Path;

use gitvmf_vcs::{ChangeKind, Git, Identity, Vcs, VcsError};
use tempfile::TempDir;

struct Sandbox {
    dir: TempDir,
    git: Git,
}

impl Sandbox {
    fn new() -> Sandbox {
        Sandbox::with_global_config("")
    }

    fn with_global_config(config: &str) -> Sandbox {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.gitconfig");
        fs::write(&global, config).unwrap();
        fs::create_dir(dir.path().join("project")).unwrap();
        let git = Git::detect_with_env(vec![
            (OsString::from("GIT_CONFIG_GLOBAL"), global.into_os_string()),
            (OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")),
        ])
        .expect("git is installed");
        Sandbox { dir, git }
    }

    fn project(&self) -> std::path::PathBuf {
        self.dir.path().join("project")
    }
}

fn author() -> Identity {
    Identity {
        name: "Test Mapper".into(),
        email: "mapper@example.com".into(),
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    fs::canonicalize(a).unwrap() == fs::canonicalize(b).unwrap()
}

#[test]
fn new_repository_is_empty_on_main() {
    let sandbox = Sandbox::new();
    let repo = sandbox.git.init(&sandbox.project()).unwrap();
    assert!(same_dir(repo.root(), &sandbox.project()));
    let status = repo.status().unwrap();
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(status.head, None);
    assert!(status.changes.is_empty());
    assert_eq!(repo.head().unwrap(), None);
}

#[test]
fn tracks_new_modified_and_deleted_files() {
    let sandbox = Sandbox::new();
    let project = sandbox.project();
    let repo = sandbox.git.init(&project).unwrap();
    fs::create_dir(project.join("mapsrc")).unwrap();
    fs::write(project.join("mapsrc/arena one.vmf"), "world\r\n{\r\n}\r\n").unwrap();
    fs::write(project.join("notes.txt"), "a").unwrap();

    let status = repo.status().unwrap();
    let paths: Vec<_> = status
        .changes
        .iter()
        .map(|change| (change.path.as_str(), change.kind))
        .collect();
    assert_eq!(
        paths,
        [
            ("mapsrc/arena one.vmf", ChangeKind::Added),
            ("notes.txt", ChangeKind::Added)
        ]
    );

    repo.stage(&["mapsrc/arena one.vmf".into(), "notes.txt".into()])
        .unwrap();
    let first = repo.commit("First version", &author()).unwrap();
    assert_eq!(repo.head().unwrap(), Some(first.clone()));
    assert_eq!(first.short().len(), 7);
    let status = repo.status().unwrap();
    assert!(status.changes.is_empty());
    assert_eq!(status.head, Some(first));

    fs::write(
        project.join("mapsrc/arena one.vmf"),
        "world\r\n{\r\n\t\"id\" \"1\"\r\n}\r\n",
    )
    .unwrap();
    fs::remove_file(project.join("notes.txt")).unwrap();
    let kinds: Vec<_> = repo
        .status()
        .unwrap()
        .changes
        .into_iter()
        .map(|change| change.kind)
        .collect();
    assert_eq!(kinds, [ChangeKind::Modified, ChangeKind::Deleted]);

    repo.stage(&["mapsrc/arena one.vmf".into(), "notes.txt".into()])
        .unwrap();
    repo.commit("Second version", &author()).unwrap();
    assert!(repo.status().unwrap().changes.is_empty());
}

#[test]
fn saving_without_changes_is_refused() {
    let sandbox = Sandbox::new();
    let repo = sandbox.git.init(&sandbox.project()).unwrap();
    assert!(matches!(
        repo.commit("Nothing", &author()),
        Err(VcsError::NothingToCommit)
    ));
    assert!(repo.stage(&[]).is_ok());
}

#[test]
fn opening_finds_the_root_from_a_subfolder() {
    let sandbox = Sandbox::new();
    let project = sandbox.project();
    sandbox.git.init(&project).unwrap();
    fs::create_dir_all(project.join("mapsrc/instances")).unwrap();
    let repo = sandbox.git.open(&project.join("mapsrc/instances")).unwrap();
    assert!(same_dir(repo.root(), &project));
}

#[test]
fn folder_without_history_is_reported() {
    let sandbox = Sandbox::new();
    let error = sandbox.git.open(&sandbox.project()).unwrap_err();
    assert!(
        matches!(error, VcsError::NotARepository { .. }),
        "unexpected error: {error:?}"
    );
    assert!(error.to_string().ends_with("has no gitvmf history"));
}

#[test]
fn identity_comes_from_git_settings() {
    let sandbox = Sandbox::new();
    assert_eq!(sandbox.git.identity(&sandbox.project()).unwrap(), None);

    let configured = Sandbox::with_global_config(
        "[user]\n\tname = Global Mapper\n\temail = global@example.com\n",
    );
    assert_eq!(
        configured.git.identity(&configured.project()).unwrap(),
        Some(Identity {
            name: "Global Mapper".into(),
            email: "global@example.com".into(),
        })
    );
}

#[test]
fn git_version_is_known() {
    let sandbox = Sandbox::new();
    assert!(sandbox.git.version() >= gitvmf_vcs::GitVersion::MINIMUM);
}
