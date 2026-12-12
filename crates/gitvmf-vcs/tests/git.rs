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

#[test]
fn history_can_be_read() {
    let sandbox = Sandbox::new();
    let project = sandbox.project();
    let repo = sandbox.git.init(&project).unwrap();
    assert!(repo.log(None, None).unwrap().is_empty());

    fs::write(project.join("a.vmf"), "one").unwrap();
    fs::write(project.join("notes.txt"), "keep").unwrap();
    repo.stage(&["a.vmf".into(), "notes.txt".into()]).unwrap();
    let first = repo.commit("First version", &author()).unwrap();

    fs::write(project.join("a.vmf"), "two").unwrap();
    fs::write(project.join("b.vmf"), "new").unwrap();
    repo.stage(&["a.vmf".into(), "b.vmf".into()]).unwrap();
    let second = repo
        .commit("Second version\n\nWith a longer explanation.", &author())
        .unwrap();

    let log = repo.log(None, None).unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].revision, second);
    assert_eq!(log[0].summary, "Second version");
    assert_eq!(log[0].body, "With a longer explanation.");
    assert_eq!(log[0].parents, std::slice::from_ref(&first));
    assert_eq!(log[0].author, author());
    assert_eq!(log[0].date.len(), "2026-01-01 00:00".len());
    assert!(log[1].parents.is_empty());
    assert_eq!(repo.log(Some(1), None).unwrap().len(), 1);
    assert_eq!(repo.log(None, Some("b.vmf")).unwrap().len(), 1);
    assert_eq!(repo.commit_info(&first).unwrap().summary, "First version");

    assert_eq!(repo.resolve("HEAD~1").unwrap(), first);
    assert_eq!(repo.resolve(first.short()).unwrap(), first);
    assert_eq!(repo.resolve("main").unwrap(), second);
    assert!(matches!(
        repo.resolve("nope"),
        Err(VcsError::UnknownRevision { .. })
    ));

    assert_eq!(repo.read_file(&first, "a.vmf").unwrap().unwrap(), b"one");
    assert_eq!(repo.read_file(&second, "a.vmf").unwrap().unwrap(), b"two");
    assert_eq!(repo.read_file(&first, "b.vmf").unwrap(), None);

    let kinds = |changes: Vec<gitvmf_vcs::FileChange>| -> Vec<(String, ChangeKind)> {
        changes
            .into_iter()
            .map(|change| (change.path, change.kind))
            .collect()
    };
    assert_eq!(
        kinds(repo.changes_in(&first).unwrap()),
        [
            ("a.vmf".to_owned(), ChangeKind::Added),
            ("notes.txt".to_owned(), ChangeKind::Added)
        ]
    );
    assert_eq!(
        kinds(repo.changes_in(&second).unwrap()),
        [
            ("a.vmf".to_owned(), ChangeKind::Modified),
            ("b.vmf".to_owned(), ChangeKind::Added)
        ]
    );
    assert_eq!(
        kinds(repo.changes_between(&first, Some(&second)).unwrap()),
        kinds(repo.changes_in(&second).unwrap())
    );

    fs::remove_file(project.join("notes.txt")).unwrap();
    fs::write(project.join("c.vmf"), "untracked").unwrap();
    assert_eq!(
        kinds(repo.changes_between(&second, None).unwrap()),
        [
            ("c.vmf".to_owned(), ChangeKind::Added),
            ("notes.txt".to_owned(), ChangeKind::Deleted)
        ]
    );
}

#[test]
fn renames_are_detected_between_versions() {
    let sandbox = Sandbox::new();
    let project = sandbox.project();
    let repo = sandbox.git.init(&project).unwrap();
    fs::write(
        project.join("old.vmf"),
        "world\n{\n\t\"id\" \"1\"\n}\n".repeat(20),
    )
    .unwrap();
    repo.stage(&["old.vmf".into()]).unwrap();
    repo.commit("First", &author()).unwrap();
    fs::rename(project.join("old.vmf"), project.join("new.vmf")).unwrap();
    repo.stage(&["old.vmf".into(), "new.vmf".into()]).unwrap();
    let second = repo.commit("Renamed", &author()).unwrap();
    let changes = repo.changes_in(&second).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Renamed);
    assert_eq!(changes[0].path, "new.vmf");
    assert_eq!(changes[0].from.as_deref(), Some("old.vmf"));
}

#[test]
fn local_settings_can_be_read_and_written() {
    let sandbox = Sandbox::new();
    let repo = sandbox.git.init(&sandbox.project()).unwrap();
    assert!(repo.local_config("filter.gitvmf.").unwrap().is_empty());
    repo.set_local_config(
        "filter.gitvmf.clean",
        "'C:/tools/gitvmf.exe' filter clean -- %f",
    )
    .unwrap();
    repo.set_local_config("diff.gitvmf.command", "x").unwrap();
    assert_eq!(
        repo.local_config("filter.gitvmf.").unwrap(),
        [(
            "filter.gitvmf.clean".to_owned(),
            "'C:/tools/gitvmf.exe' filter clean -- %f".to_owned()
        )]
    );
    let data = repo.data_dir().unwrap();
    assert!(data.ends_with(".git"), "{}", data.display());
    assert!(data.is_dir());
}

#[test]
fn files_whose_stored_form_did_not_change_are_not_reported() {
    // A clean filter that drops every X: adding X changes the file size
    // but not what git stores, like Hammer saving editor state.
    let sandbox = Sandbox::with_global_config("[filter \"dropx\"]\n\tclean = tr -d X\n");
    let project = sandbox.project();
    let repo = sandbox.git.init(&project).unwrap();
    fs::write(project.join(".gitattributes"), "*.txt filter=dropx\n").unwrap();
    fs::write(project.join("map.txt"), "abc\n").unwrap();
    repo.stage(&[".gitattributes".into(), "map.txt".into()])
        .unwrap();
    repo.commit("First", &author()).unwrap();

    fs::write(project.join("map.txt"), "aXbXXc\n").unwrap();
    assert!(repo.status().unwrap().changes.is_empty());
    // Git itself agrees afterwards.
    let output = std::process::Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(&project)
        .env(
            "GIT_CONFIG_GLOBAL",
            sandbox.dir.path().join("global.gitconfig"),
        )
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");

    fs::write(project.join("map.txt"), "aXbd\n").unwrap();
    let changes = repo.status().unwrap().changes;
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].kind, ChangeKind::Modified);
}

/// A repository with one saved version containing `map.vmf`.
fn saved_repo(sandbox: &Sandbox) -> (gitvmf_vcs::GitRepository, gitvmf_vcs::Revision) {
    let project = sandbox.project();
    let repo = sandbox.git.init(&project).unwrap();
    fs::write(project.join("map.vmf"), "one").unwrap();
    repo.stage(&["map.vmf".into()]).unwrap();
    let first = repo.commit("First version", &author()).unwrap();
    (repo, first)
}

#[test]
fn branches_can_be_created_switched_and_deleted() {
    let sandbox = Sandbox::new();
    let project = sandbox.project();
    let repo = sandbox.git.init(&project).unwrap();
    // A brand new repository already has its first branch.
    let branches = repo.branches().unwrap();
    assert_eq!(branches.len(), 1);
    assert_eq!(branches[0].name, "main");
    assert!(branches[0].current && branches[0].revision.is_none());

    let saved = Sandbox::new();
    let (repo, first) = saved_repo(&saved);
    repo.create_branch("feature/lights", &first).unwrap();
    let names: Vec<_> = repo
        .branches()
        .unwrap()
        .into_iter()
        .map(|branch| (branch.name, branch.current, branch.summary))
        .collect();
    assert_eq!(
        names,
        [
            (
                "feature/lights".to_owned(),
                false,
                "First version".to_owned()
            ),
            ("main".to_owned(), true, "First version".to_owned())
        ]
    );
    assert!(matches!(
        repo.create_branch("main", &first),
        Err(VcsError::BranchExists { .. })
    ));
    for bad in ["two words", "-x", "a..b", ""] {
        assert!(
            matches!(
                repo.create_branch(bad, &first),
                Err(VcsError::InvalidName { kind: "branch", .. })
            ),
            "{bad:?}"
        );
    }

    repo.switch_branch("feature/lights").unwrap();
    assert_eq!(
        repo.status().unwrap().branch.as_deref(),
        Some("feature/lights")
    );
    let root = repo.root().to_path_buf();
    fs::write(root.join("map.vmf"), "two").unwrap();
    repo.stage(&["map.vmf".into()]).unwrap();
    repo.commit("Lights", &author()).unwrap();
    repo.switch_branch("main").unwrap();
    assert_eq!(fs::read_to_string(root.join("map.vmf")).unwrap(), "one");

    assert!(matches!(
        repo.switch_branch("nope"),
        Err(VcsError::UnknownBranch { .. })
    ));
    assert!(matches!(
        repo.delete_branch("feature/lights", false),
        Err(VcsError::BranchNotMerged { .. })
    ));
    repo.delete_branch("feature/lights", true).unwrap();
    assert_eq!(repo.branches().unwrap().len(), 1);
    assert!(matches!(
        repo.delete_branch("feature/lights", true),
        Err(VcsError::UnknownBranch { .. })
    ));
}

#[test]
fn switching_does_not_overwrite_unsaved_files() {
    let sandbox = Sandbox::new();
    let (repo, first) = saved_repo(&sandbox);
    let root = repo.root().to_path_buf();
    repo.create_branch("other", &first).unwrap();
    repo.switch_branch("other").unwrap();
    fs::write(root.join("new.vmf"), "saved on other").unwrap();
    repo.stage(&["new.vmf".into()]).unwrap();
    repo.commit("New map", &author()).unwrap();
    repo.switch_branch("main").unwrap();
    // An unsaved file with the same name on main.
    fs::write(root.join("new.vmf"), "unsaved").unwrap();
    match repo.switch_branch("other") {
        Err(VcsError::WouldOverwrite { files }) => assert_eq!(files, ["new.vmf"]),
        other => panic!("unexpected result {other:?}"),
    }
    assert_eq!(fs::read_to_string(root.join("new.vmf")).unwrap(), "unsaved");
}

#[test]
fn tags_name_versions() {
    let sandbox = Sandbox::new();
    let (repo, first) = saved_repo(&sandbox);
    let tagger = Identity {
        name: "Release Manager".into(),
        email: "release@example.com".into(),
    };
    repo.create_tag("v1.0", &first, "First public version", &tagger)
        .unwrap();
    let tags = repo.tags().unwrap();
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].name, "v1.0");
    assert_eq!(tags[0].revision, first);
    assert_eq!(tags[0].message, "First public version");
    assert_eq!(tags[0].tagger, "Release Manager");
    assert_eq!(repo.resolve("v1.0").unwrap(), first);
    assert!(matches!(
        repo.create_tag("v1.0", &first, "again", &tagger),
        Err(VcsError::TagExists { .. })
    ));
    assert!(matches!(
        repo.create_tag("bad name", &first, "x", &tagger),
        Err(VcsError::InvalidName { kind: "tag", .. })
    ));
    repo.delete_tag("v1.0").unwrap();
    assert!(repo.tags().unwrap().is_empty());
    assert!(matches!(
        repo.delete_tag("v1.0"),
        Err(VcsError::UnknownTag { .. })
    ));
    assert_eq!(repo.list_files(&first).unwrap(), ["map.vmf"]);
}
