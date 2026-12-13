//! Project creation and status against the real `git` program, isolated
//! from the settings of the machine running the tests.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use gitvmf_core::config::{Severity, UserConfig};
use gitvmf_core::project::{ChangeKind, FileCategory, InitOptions};
use gitvmf_core::{Project, ProjectError, Session};
use gitvmf_vcs::Git;
use tempfile::TempDir;

const IDENTITY: &str = "name = \"Test Mapper\"\nemail = \"mapper@example.com\"\n";

struct Sandbox {
    dir: TempDir,
    session: Session,
}

impl Sandbox {
    fn new(user_toml: &str) -> Sandbox {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.gitconfig");
        fs::write(&global, "").unwrap();
        let git = Git::detect_with_env(vec![
            (OsString::from("GIT_CONFIG_GLOBAL"), global.into_os_string()),
            (OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")),
        ])
        .unwrap();
        // Point Steam at an empty folder so the games of this computer do
        // not change the results.
        let no_steam = dir.path().join("no-steam");
        let user = UserConfig::from_toml(&format!(
            "{user_toml}[steam]\npath = '{}'\n",
            no_steam.display()
        ))
        .unwrap();
        let session = Session::new(user, None).with_git(git);
        Sandbox { dir, session }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn init(
        &self,
        folder: &str,
        game: Option<&str>,
    ) -> Result<gitvmf_core::project::InitReport, ProjectError> {
        Project::init(
            &self.session,
            InitOptions {
                dir: self.path(folder),
                game: game.map(str::to_owned),
                ..InitOptions::default()
            },
        )
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn init_on_an_empty_folder_creates_a_saved_project() {
    let sandbox = Sandbox::new(IDENTITY);
    let report = sandbox.init("kz_cave", Some("hl2mp")).unwrap();
    assert_eq!(report.title, "kz_cave");
    assert_eq!(report.game, "hl2mp");
    assert!(report.maps.is_empty());
    assert_eq!(
        report.saved,
        ["gitvmf.toml", ".gitignore", ".gitattributes"]
    );
    assert_eq!(report.revision.len(), 7);
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    assert!(report.warnings[0].contains("was not found on this computer"));

    let root = sandbox.path("kz_cave");
    let attributes = fs::read_to_string(root.join(".gitattributes")).unwrap();
    assert!(attributes.contains("*.vmf -text"));
    let ignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(ignore.contains("*.bsp"));

    let project = Project::open(&sandbox.session, &root).unwrap();
    project.ensure_valid().unwrap();
    let status = project.status(&sandbox.session).unwrap();
    assert!(status.is_clean(), "{:?}", status.changes);
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(
        status.saved_version.as_deref(),
        Some(report.revision.as_str())
    );
    assert_eq!(status.title, "kz_cave");
}

#[test]
fn init_saves_existing_map_sources_and_lists_them() {
    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("arena");
    write(&root.join("mapsrc/arena.vmf"), "world\r\n{\r\n}\r\n");
    write(
        &root.join("mapsrc/instances/door.vmf"),
        "world\r\n{\r\n}\r\n",
    );
    write(&root.join("materials/arena/floor.vtf"), "VTF");
    write(&root.join(".gitignore"), "my_notes/\n");

    let report = sandbox.init("arena", Some("tf")).unwrap();
    assert_eq!(
        report.maps,
        ["mapsrc/arena.vmf", "mapsrc/instances/door.vmf"]
    );
    assert!(
        report
            .saved
            .contains(&"mapsrc/instances/door.vmf".to_owned())
    );
    let ignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(ignore.starts_with("my_notes/\n"));

    // In local mode assets stay on this computer: git ignores them.
    let project = Project::open(&sandbox.session, &root).unwrap();
    let status = project.status(&sandbox.session).unwrap();
    assert!(status.changes.is_empty(), "{:?}", status.changes);
    let ignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(ignore.contains("\n/materials/\n"), "{ignore}");
}

#[test]
fn status_reports_changes_and_problems() {
    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    write(&root.join("mapsrc/cave.vmf"), "world\r\n{\r\n}\r\n");
    write(&root.join("old.vmf"), "world\r\n{\r\n}\r\n");
    sandbox.init("cave", Some("hl2mp")).unwrap();

    write(
        &root.join("mapsrc/cave.vmf"),
        "world\r\n{\r\n\t\"id\" \"1\"\r\n}\r\n",
    );
    write(&root.join("mapsrc/cave_b.vmf"), "world\r\n{\r\n}\r\n");
    fs::remove_file(root.join("old.vmf")).unwrap();
    write(&root.join("cave.bsp"), "compiled");
    write(&root.join("mapsrc/cave.log"), "log");

    let project = Project::open(&sandbox.session, &root.join("mapsrc")).unwrap();
    let status = project.status(&sandbox.session).unwrap();
    let changes: Vec<_> = status
        .changes
        .iter()
        .map(|change| (change.path.as_str(), change.kind, change.category))
        .collect();
    assert_eq!(
        changes,
        [
            ("mapsrc/cave.vmf", ChangeKind::Modified, FileCategory::Map),
            ("mapsrc/cave_b.vmf", ChangeKind::Added, FileCategory::Map),
            ("old.vmf", ChangeKind::Deleted, FileCategory::Map),
        ]
    );
    let messages: Vec<_> = status
        .issues
        .iter()
        .map(|issue| (issue.severity, issue.message.as_str()))
        .collect();
    assert!(
        messages
            .iter()
            .any(|(severity, message)| *severity == Severity::Warning
                && message.starts_with("old.vmf is listed in gitvmf.toml but does not exist"))
    );
}

#[test]
fn init_refuses_an_existing_project() {
    let sandbox = Sandbox::new(IDENTITY);
    sandbox.init("cave", Some("hl2mp")).unwrap();
    assert!(matches!(
        sandbox.init("cave", Some("hl2mp")),
        Err(ProjectError::AlreadyExists { .. })
    ));
}

#[test]
fn init_needs_a_name_and_email() {
    let sandbox = Sandbox::new("name = \"Only Name\"\n");
    let error = sandbox.init("cave", Some("hl2mp")).unwrap_err();
    assert!(matches!(error, ProjectError::NoIdentity));
    assert!(error.to_string().contains("gitvmf config user set email"));
    assert!(!sandbox.path("cave/gitvmf.toml").exists());
}

#[test]
fn init_needs_a_game_when_none_is_installed() {
    let sandbox = Sandbox::new(IDENTITY);
    let error = sandbox.init("cave", None).unwrap_err();
    assert!(matches!(&error, ProjectError::GameNotChosen { detected } if detected.is_empty()));
    assert!(error.to_string().contains("--game"));
}

#[test]
fn init_rejects_an_invalid_title_without_writing_anything() {
    let sandbox = Sandbox::new(IDENTITY);
    let error = Project::init(
        &sandbox.session,
        InitOptions {
            dir: sandbox.path("cave"),
            title: Some("what?".into()),
            game: Some("hl2mp".into()),
            ..InitOptions::default()
        },
    )
    .unwrap_err();
    assert!(matches!(error, ProjectError::InvalidConfig { .. }));
    assert!(error.to_string().contains("project.title"));
    assert!(!sandbox.path("cave/gitvmf.toml").exists());
    assert!(!sandbox.path("cave/.git").exists());
}

#[test]
fn init_refuses_a_folder_inside_another_history() {
    let sandbox = Sandbox::new(IDENTITY);
    sandbox.init("outer", Some("hl2mp")).unwrap();
    let error = sandbox.init("outer/inner", Some("hl2mp")).unwrap_err();
    // The outer folder is a project, but the inner one is part of its history.
    assert!(
        matches!(error, ProjectError::NestedHistory { .. }),
        "unexpected error: {error}"
    );
}

#[test]
fn opening_reports_missing_projects_and_missing_history() {
    let sandbox = Sandbox::new(IDENTITY);
    fs::create_dir_all(sandbox.path("empty")).unwrap();
    assert!(matches!(
        Project::open(&sandbox.session, &sandbox.path("empty")),
        Err(ProjectError::NotFound { .. })
    ));
    write(
        &sandbox.path("copied/gitvmf.toml"),
        "[project]\ntitle = \"copied\"\ngame = \"tf\"\n",
    );
    assert!(matches!(
        Project::open(&sandbox.session, &sandbox.path("copied")),
        Err(ProjectError::MissingHistory { .. })
    ));
}

#[test]
fn drivers_are_registered_and_repaired() {
    let sandbox = Sandbox::new(IDENTITY);
    let session = Session::new(sandbox.session.user().clone(), None)
        .with_git(Git::detect_with_env(isolated_git_env(&sandbox)).unwrap())
        .with_driver_program("'/old/gitvmf'".into());
    Project::init(
        &session,
        InitOptions {
            dir: sandbox.path("cave"),
            game: Some("hl2mp".into()),
            ..InitOptions::default()
        },
    )
    .unwrap();
    let config = fs::read_to_string(sandbox.path("cave/.git/config")).unwrap();
    assert!(
        config.contains("clean = '/old/gitvmf' filter clean -- %f"),
        "{config}"
    );
    assert!(
        config.contains("command = '/old/gitvmf' filter diff"),
        "{config}"
    );
    let attributes = fs::read_to_string(sandbox.path("cave/.gitattributes")).unwrap();
    assert!(attributes.contains("*.vmf -text filter=gitvmf diff=gitvmf"));

    // A moved gitvmf program is picked up by the next command.
    let moved = Session::new(sandbox.session.user().clone(), None)
        .with_git(Git::detect_with_env(isolated_git_env(&sandbox)).unwrap())
        .with_driver_program("'/new/gitvmf'".into());
    let project = Project::open(&moved, &sandbox.path("cave")).unwrap();
    assert!(project.notices().is_empty());
    let config = fs::read_to_string(sandbox.path("cave/.git/config")).unwrap();
    assert!(
        config.contains("smudge = '/new/gitvmf' filter smudge -- %f"),
        "{config}"
    );
    assert!(!config.contains("/old/gitvmf"), "{config}");

    // An outdated managed block in .gitattributes is refreshed, keeping
    // the user's own lines.
    fs::write(
        sandbox.path("cave/.gitattributes"),
        "*.psd binary\n# >>> gitvmf: managed block, changes here are overwritten\n*.vmf -text\n# <<< gitvmf\n",
    )
    .unwrap();
    let project = Project::open(&moved, &sandbox.path("cave")).unwrap();
    assert_eq!(project.notices().len(), 1);
    let attributes = fs::read_to_string(sandbox.path("cave/.gitattributes")).unwrap();
    assert!(attributes.starts_with("*.psd binary\n"));
    assert!(attributes.contains("filter=gitvmf"));
}

fn isolated_git_env(sandbox: &Sandbox) -> Vec<(OsString, OsString)> {
    let global = sandbox.path("global.gitconfig");
    vec![
        (OsString::from("GIT_CONFIG_GLOBAL"), global.into_os_string()),
        (OsString::from("GIT_CONFIG_NOSYSTEM"), OsString::from("1")),
    ]
}

fn fixture_text(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/vmf")
        .join(name);
    String::from_utf8(fs::read(path).unwrap()).unwrap()
}

#[test]
fn save_log_show_and_compare() {
    use gitvmf_core::diff::{Detail, render};

    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    let original = fixture_text("entities.vmf");
    write(&root.join("mapsrc/cave.vmf"), &original);
    let first = sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();

    // Nothing to save right after init; assets stay local.
    write(&root.join("materials/cave/rock.vtf"), "VTF");
    let error = project.save(&sandbox.session, None).unwrap_err();
    assert!(
        matches!(error, ProjectError::NothingToSave { assets: 0 }),
        "{error}"
    );

    // Change the door speed and save with an automatic message.
    write(
        &root.join("mapsrc/cave.vmf"),
        &original.replace("\"speed\" \"100\"", "\"speed\" \"150\""),
    );
    let compared = project.compare(None, None).unwrap();
    let map_file = compared
        .files
        .iter()
        .find(|file| file.path == "mapsrc/cave.vmf")
        .unwrap();
    let lines: Vec<String> = render(map_file.map.as_ref().unwrap())
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        lines,
        ["~ entity 6 func_door 'door_main' at (0 256 64): speed 100 -> 150"]
    );

    let saved = project.save(&sandbox.session, None).unwrap();
    assert_eq!(saved.message, "cave.vmf: 1 entity changed");
    assert_eq!(saved.files, ["mapsrc/cave.vmf"]);
    assert_eq!(saved.assets_left_out, 0);

    let log = project.log(None, None).unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].summary, "cave.vmf: 1 entity changed");
    assert_eq!(log[1].revision.short(), first.revision);
    assert_eq!(project.log(None, Some("mapsrc/cave.vmf")).unwrap().len(), 2);

    let (commit, shown) = project.show("HEAD").unwrap();
    assert_eq!(commit.summary, "cave.vmf: 1 entity changed");
    assert_eq!(shown.from.as_deref(), Some(first.revision.as_str()));
    assert_eq!(shown.files.len(), 1);
    let map = shown.files[0].map.as_ref().unwrap();
    assert!(matches!(
        map.objects[0].details.as_slice(),
        [Detail::KeyValue { key, .. }] if key == "speed"
    ));

    // The first version: everything is new.
    let (_, initial) = project.show(&first.revision).unwrap();
    assert_eq!(initial.from, None);
    let added_map = initial
        .files
        .iter()
        .find(|file| file.path == "mapsrc/cave.vmf")
        .unwrap();
    assert_eq!(added_map.counts.unwrap().entities, 8);

    // Between two versions, and an explicit version against the disk.
    let between = project
        .compare(Some(&first.revision), Some("HEAD"))
        .unwrap();
    assert_eq!(between.files.len(), 1);
    let disk = project.compare(Some("HEAD~1"), None).unwrap();
    assert!(disk.files.iter().any(|file| file.path == "mapsrc/cave.vmf"));
    assert!(project.compare(Some("nope"), None).is_err());

    // A visual diff of the saved change.
    let (path, visual) = project
        .visual_diff(Some("HEAD~1"), Some("HEAD"), None)
        .unwrap();
    assert_eq!(path, "mapsrc/cave.vmf");
    assert!(
        visual
            .all_visgroups()
            .iter()
            .any(|group| group.name() == Ok("gitvmf_modified"))
    );
    assert!(matches!(
        project.visual_diff(None, None, None),
        Err(ProjectError::NoMapChanged)
    ));
}

#[test]
fn several_changed_maps_need_a_choice_for_the_visual_diff() {
    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("pack");
    let brushes = fixture_text("brushes.vmf");
    write(&root.join("a.vmf"), &brushes);
    write(&root.join("b.vmf"), &brushes);
    sandbox.init("pack", Some("tf")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();
    let changed = brushes.replace("sky_gitvmf_test", "sky_gitvmf_night");
    write(&root.join("a.vmf"), &changed);
    write(&root.join("b.vmf"), &changed);
    assert!(matches!(
        project.visual_diff(None, None, None),
        Err(ProjectError::ChooseMap { maps }) if maps == ["a.vmf", "b.vmf"]
    ));
    let (path, _) = project.visual_diff(None, None, Some("B.vmf")).unwrap();
    assert_eq!(path, "b.vmf");
    let saved = project
        .save(&sandbox.session, Some("  Night sky  "))
        .unwrap();
    assert_eq!(saved.message, "Night sky");
}

#[test]
fn branches_and_tags() {
    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    let original = fixture_text("entities.vmf");
    write(&root.join("mapsrc/cave.vmf"), &original);

    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();

    let branches = project.branches().unwrap();
    assert_eq!(branches.len(), 1);
    assert!(branches[0].current);
    assert_eq!(branches[0].summary, "Start project cave");

    let created = project.create_branch("lights", None).unwrap();
    assert!(!created.current);
    assert!(matches!(
        project.create_branch("lights", None),
        Err(ProjectError::Vcs(gitvmf_vcs::VcsError::BranchExists { .. }))
    ));

    // Unsaved changes block a switch; new files do not.
    write(
        &root.join("mapsrc/cave.vmf"),
        &original.replace("\"speed\" \"100\"", "\"speed\" \"150\""),
    );
    write(&root.join("notes.txt"), "new file");
    let error = project.switch_branch("lights").unwrap_err();
    assert!(
        matches!(&error, ProjectError::UnsavedChanges { files } if files == &["mapsrc/cave.vmf"])
    );
    assert!(error.to_string().contains("gitvmf save"));
    project.save(&sandbox.session, Some("Faster door")).unwrap();

    let report = project.switch_branch("lights").unwrap();
    assert_eq!(report.branch, "lights");
    assert_eq!(report.summary, "Start project cave");
    assert!(!report.unchanged);
    let on_disk = fs::read_to_string(root.join("mapsrc/cave.vmf")).unwrap();
    assert!(on_disk.contains("\"speed\" \"100\""));
    assert!(project.switch_branch("lights").unwrap().unchanged);

    assert!(matches!(
        project.delete_branch("lights", false),
        Err(ProjectError::DeleteCurrentBranch { .. })
    ));
    project.switch_branch("main").unwrap();
    project.delete_branch("lights", false).unwrap();
    assert_eq!(project.branches().unwrap().len(), 1);

    // Tags.
    let tag = project
        .create_tag(&sandbox.session, "v1.0", None, Some("First release"))
        .unwrap();
    assert_eq!(tag.message, "First release");
    assert_eq!(tag.tagger, "Test Mapper");
    let first = project
        .create_tag(&sandbox.session, "start", Some("HEAD~1"), None)
        .unwrap();
    assert_eq!(first.message, "start");
    let labels = project.labels().unwrap();
    let head = project.log(Some(1), None).unwrap()[0]
        .revision
        .as_str()
        .to_owned();
    assert_eq!(labels[&head], ["main", "v1.0"]);
    project.delete_tag("start").unwrap();
    assert_eq!(project.tags().unwrap().len(), 1);
}

#[test]
fn blame_traces_an_entity_through_versions() {
    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    let map = root.join("mapsrc/cave.vmf");
    let original = fixture_text("entities.vmf");
    // The door does not exist in the first version.
    let without_door = {
        let start = original.find("entity\r\n{\r\n\t\"id\" \"6\"").unwrap();
        let end = start + original[start..].find("\r\n}\r\nentity").unwrap() + "\r\n}\r\n".len();
        format!("{}{}", &original[..start], &original[end..])
    };
    write(&map, &without_door);
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();

    write(&map, &original);
    project
        .save(&sandbox.session, Some("Add the door"))
        .unwrap();
    write(
        &map,
        &original.replace("\"speed\" \"100\"", "\"speed\" \"150\""),
    );
    project.save(&sandbox.session, Some("Faster door")).unwrap();
    write(
        &map,
        &original
            .replace("\"speed\" \"100\"", "\"speed\" \"150\"")
            .replace("\"wait\" \"3\"", "\"wait\" \"4\""),
    );
    project
        .save(&sandbox.session, Some("Button waits longer"))
        .unwrap();

    let blame = project.blame("DOOR_MAIN", None).unwrap();
    assert_eq!(blame.target.map, "mapsrc/cave.vmf");
    assert_eq!(blame.target.id, 6);
    assert_eq!(blame.target.classname.as_deref(), Some("func_door"));
    let events: Vec<(&str, gitvmf_core::diff::ChangeType)> = blame
        .events
        .iter()
        .map(|event| (event.message.as_str(), event.change))
        .collect();
    assert_eq!(
        events,
        [
            ("Add the door", gitvmf_core::diff::ChangeType::Added),
            ("Faster door", gitvmf_core::diff::ChangeType::Modified),
        ]
    );
    let speed = blame
        .key_values
        .iter()
        .find(|key| key.key == "speed")
        .unwrap();
    assert_eq!(speed.value, "150");
    assert_eq!(speed.version, blame.events[1].version);
    let classname = blame
        .key_values
        .iter()
        .find(|key| key.key == "classname")
        .unwrap();
    assert_eq!(classname.version, blame.events[0].version);

    // By id, and for a solid.
    assert_eq!(
        project
            .blame("6", None)
            .unwrap()
            .target
            .targetname
            .as_deref(),
        Some("door_main")
    );
    let solid = project.blame("7", None).unwrap();
    assert_eq!(solid.target.kind, gitvmf_core::diff::ObjectKind::Solid);
    assert_eq!(solid.events.len(), 1);
    assert!(solid.key_values.is_empty());
    assert!(matches!(
        project.blame("nobody", None),
        Err(ProjectError::TargetNotFound { .. })
    ));
}

#[test]
fn assets_are_scanned_locked_and_checked() {
    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    write(&root.join("mapsrc/cave.vmf"), &fixture_text("entities.vmf"));
    write(
        &root.join("materials/gitvmf_test/metal_door.vmt"),
        "LightmappedGeneric { $basetexture gitvmf_test/metal_door }",
    );
    write(
        &root.join("materials/gitvmf_test/metal_door.vtf"),
        "VTF one",
    );
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();

    let scan = project.scan_assets(&sandbox.session).unwrap();
    assert!(!scan.game_found);
    let custom: Vec<&str> = scan
        .assets
        .iter()
        .filter(|asset| asset.status == gitvmf_core::assets::AssetStatus::Custom)
        .map(|asset| asset.path.as_str())
        .collect();
    assert_eq!(
        custom,
        [
            "materials/gitvmf_test/metal_door.vmt",
            "materials/gitvmf_test/metal_door.vtf"
        ]
    );

    let check = project.check_assets(&sandbox.session).unwrap();
    assert!(!check.lock_found);
    assert_eq!(check.unlisted.len(), 2);
    assert!(!check.is_ok());

    assert!(project.write_lock(&scan).unwrap());
    assert!(!project.write_lock(&scan).unwrap());
    let check = project.check_assets(&sandbox.session).unwrap();
    assert!(check.is_ok(), "{check:?}");

    write(
        &root.join("materials/gitvmf_test/metal_door.vtf"),
        "VTF two",
    );
    let check = project.check_assets(&sandbox.session).unwrap();
    assert_eq!(check.changed, ["materials/gitvmf_test/metal_door.vtf"]);

    // The lock is saved; the assets themselves stay on this computer.
    let status = project.status(&sandbox.session).unwrap();
    let paths: Vec<&str> = status
        .changes
        .iter()
        .map(|change| change.path.as_str())
        .collect();
    assert_eq!(paths, ["gitvmf.lock"]);
}

#[test]
fn lfs_mode_sets_up_git_lfs() {
    let sandbox = Sandbox::new(IDENTITY);
    let session = Session::new(sandbox.session.user().clone(), None)
        .with_git(Git::detect_with_env(isolated_git_env(&sandbox)).unwrap())
        .with_driver_program("'gitvmf-test'".into());
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let root = sandbox.path("cave");
    let config = fs::read_to_string(root.join("gitvmf.toml"))
        .unwrap()
        .replace(
            "mode = \"local\"",
            "mode = \"lfs\"\nlfs_url = \"https://lfs.example.com/cave.git/info/lfs\"",
        );
    fs::write(root.join("gitvmf.toml"), config).unwrap();

    let project = Project::open(&session, &root).unwrap();
    assert_eq!(project.notices().len(), 3, "{:?}", project.notices());
    let attributes = fs::read_to_string(root.join(".gitattributes")).unwrap();
    assert!(attributes.contains("*.vtf filter=lfs diff=lfs merge=lfs -text"));
    let ignore = fs::read_to_string(root.join(".gitignore")).unwrap();
    assert!(!ignore.contains("/materials/"));
    assert_eq!(
        fs::read_to_string(root.join(".lfsconfig")).unwrap(),
        "[lfs]\n\turl = https://lfs.example.com/cave.git/info/lfs\n"
    );
    let git_config = fs::read_to_string(root.join(".git/config")).unwrap();
    assert!(git_config.contains("[filter \"lfs\"]"), "{git_config}");
    // A second open has nothing left to do.
    assert!(Project::open(&session, &root).unwrap().notices().is_empty());
}

/// A stand-in for a compiler: prints the lines and exits with the code.
fn fake_tool(dir: &Path, name: &str, lines: &[&str], code: i32) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    if cfg!(windows) {
        let path = dir.join(format!("{name}.bat"));
        let mut script = String::from("@echo off\r\n");
        for line in lines {
            script.push_str(&format!("echo {line}\r\n"));
        }
        script.push_str(&format!("exit /b {code}\r\n"));
        fs::write(&path, script).unwrap();
        path
    } else {
        let path = dir.join(name);
        let mut script = String::from("#!/bin/sh\n");
        for line in lines {
            script.push_str(&format!("echo '{line}'\n"));
        }
        script.push_str(&format!("exit {code}\n"));
        fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }
}

fn compiler_setup(tools: &Path, vbsp_lines: &[&str]) -> String {
    let game = tools.join("game/hl2mp");
    write(&game.join("gameinfo.txt"), "GameInfo { }");
    let vbsp = fake_tool(tools, "vbsp", vbsp_lines, 0);
    let vvis = fake_tool(tools, "vvis", &["fake vvis"], 0);
    let vrad = fake_tool(tools, "vrad", &["Warning: fake light warning"], 0);
    format!(
        "{IDENTITY}[games.hl2mp]\ngame_dir = '{}'\nvbsp = '{}'\nvvis = '{}'\nvrad = '{}'\n",
        game.display(),
        vbsp.display(),
        vvis.display(),
        vrad.display()
    )
}

#[test]
fn maps_compile_with_the_game_tools() {
    use gitvmf_core::compile::{CompileEvent, Step};
    use gitvmf_core::project::CompileOptions;

    let tools = tempfile::tempdir().unwrap();
    let sandbox = Sandbox::new(&compiler_setup(
        tools.path(),
        &["fake vbsp", "Processing areas...done"],
    ));
    write(
        &sandbox.path("cave/mapsrc/cave.vmf"),
        &fixture_text("brushes.vmf"),
    );
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &sandbox.path("cave")).unwrap();

    let mut started = Vec::new();
    let mut lines = Vec::new();
    let report = project
        .compile(
            &sandbox.session,
            &CompileOptions::default(),
            &mut |event| match event {
                CompileEvent::Started { step, command, .. } => {
                    started.push((step, command.to_owned()))
                }
                CompileEvent::Output { line, .. } => lines.push(line.to_owned()),
            },
        )
        .unwrap();
    assert_eq!(report.profile, "fast");
    assert!(report.success(), "{report:?}");
    let map = &report.maps[0];
    assert!(map.is_clean());
    assert_eq!(map.steps.len(), 3);
    assert_eq!(map.steps[2].issues.len(), 1);
    assert!(map.bsp.ends_with("mapsrc/cave.bsp"));
    let steps: Vec<Step> = started.iter().map(|(step, _)| *step).collect();
    assert_eq!(steps, [Step::Vbsp, Step::Vvis, Step::Vrad]);
    assert!(started[1].1.contains("-fast -game"), "{}", started[1].1);
    assert!(lines.contains(&"fake vvis".to_owned()), "{lines:?}");

    assert!(matches!(
        project.compile(
            &sandbox.session,
            &CompileOptions {
                profile: Some("nope".into()),
                ..CompileOptions::default()
            },
            &mut |_| {}
        ),
        Err(ProjectError::UnknownProfile { .. })
    ));
}

#[test]
fn a_leak_stops_the_compile_and_names_the_pointfile() {
    use gitvmf_core::project::CompileOptions;

    let tools = tempfile::tempdir().unwrap();
    let sandbox = Sandbox::new(&compiler_setup(tools.path(), &["**** leaked ****"]));
    write(
        &sandbox.path("cave/mapsrc/cave.vmf"),
        &fixture_text("brushes.vmf"),
    );
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &sandbox.path("cave")).unwrap();
    let report = project
        .compile(&sandbox.session, &CompileOptions::default(), &mut |_| {})
        .unwrap();
    let map = &report.maps[0];
    assert!(!map.success);
    assert_eq!(map.steps.len(), 1);
    assert!(map.leak_file.as_ref().unwrap().ends_with("mapsrc/cave.lin"));
}

/// A fake vbsp that writes `<last argument>.bsp`, like the real one.
fn fake_vbsp_writing_bsp(dir: &Path) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    if cfg!(windows) {
        let path = dir.join("vbsp.bat");
        fs::write(
            &path,
            "@echo off\r\n:next\r\nif \"%~1\"==\"\" goto done\r\nset last=%~1\r\nshift\r\ngoto next\r\n:done\r\necho bsp>\"%last%.bsp\"\r\nexit /b 0\r\n",
        )
        .unwrap();
        path
    } else {
        let path = dir.join("vbsp");
        fs::write(
            &path,
            "#!/bin/sh\nfor last; do :; done\necho bsp > \"$last.bsp\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }
}

#[test]
fn release_compiles_writes_the_changelog_tags_and_archives() {
    use gitvmf_core::project::ReleaseOptions;
    use std::io::Read;

    let tools = tempfile::tempdir().unwrap();
    let mut user = compiler_setup(tools.path(), &["unused"]);
    let vbsp = fake_vbsp_writing_bsp(&tools.path().join("real"));
    user = user.replace(
        &format!(
            "vbsp = '{}'",
            tools
                .path()
                .join(if cfg!(windows) { "vbsp.bat" } else { "vbsp" })
                .display()
        ),
        &format!("vbsp = '{}'", vbsp.display()),
    );
    let sandbox = Sandbox::new(&user);
    let root = sandbox.path("cave");
    write(&root.join("mapsrc/cave.vmf"), &fixture_text("brushes.vmf"));
    write(&root.join("readme.txt"), "Have fun");
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();
    project
        .save(&sandbox.session, Some("Add a readme"))
        .unwrap();

    let options = |version: &str| ReleaseOptions {
        version: version.into(),
        readme: Some(root.join("readme.txt")),
        ..ReleaseOptions::default()
    };
    assert!(matches!(
        project.release(&sandbox.session, &options("1.0"), &mut |_| {}),
        Err(ProjectError::InvalidVersion { .. })
    ));
    let report = project
        .release(&sandbox.session, &options("v1.0.0"), &mut |_| {})
        .unwrap();
    assert_eq!(report.tag, "v1.0.0");
    assert_eq!(report.compile.profile, "final");
    assert!(
        report.changelog.contains("- Add a readme ("),
        "{}",
        report.changelog
    );
    assert!(
        report.changelog.contains("- Start project cave ("),
        "{}",
        report.changelog
    );
    let changelog = fs::read_to_string(root.join("CHANGELOG.md")).unwrap();
    assert!(
        changelog.starts_with("# Changelog\n\n## v1.0.0 ("),
        "{changelog}"
    );
    assert_eq!(
        project.log(Some(1), None).unwrap()[0].summary,
        "Release v1.0.0"
    );
    assert_eq!(project.tags().unwrap()[0].name, "v1.0.0");
    assert!(report.archive.ends_with("releases/cave_v1.0.0.zip"));
    let mut archive = zip::ZipArchive::new(fs::File::open(&report.archive).unwrap()).unwrap();
    let mut readme = String::new();
    archive
        .by_name("README.txt")
        .unwrap()
        .read_to_string(&mut readme)
        .unwrap();
    assert_eq!(readme, "Have fun");
    assert!(archive.by_name("maps/cave.bsp").is_ok());
    // The archive and the compiled map are not saved.
    assert!(project.status(&sandbox.session).unwrap().changes.is_empty());

    // The next release lists only what came after.
    write(&root.join("readme.txt"), "Have more fun");
    project
        .save(&sandbox.session, Some("Better readme"))
        .unwrap();
    let second = project
        .release(&sandbox.session, &options("1.1.0"), &mut |_| {})
        .unwrap();
    assert_eq!(
        second
            .changelog
            .lines()
            .filter(|line| line.starts_with("- "))
            .count(),
        1
    );
    assert!(matches!(
        project.release(&sandbox.session, &options("1.1.0"), &mut |_| {}),
        Err(ProjectError::Vcs(gitvmf_vcs::VcsError::TagExists { .. }))
    ));
}

#[test]
fn export_snapshot_and_import() {
    use gitvmf_core::snapshot::{AssetChoice, create_snapshot};

    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    let map = root.join("mapsrc/cave.vmf");
    write(&map, &fixture_text("entities.vmf"));
    let vmt = "materials/gitvmf_test/metal_door.vmt";
    write(
        &root.join(vmt),
        "LightmappedGeneric { $basetexture gitvmf_test/metal_door }",
    );
    write(
        &root.join("materials/gitvmf_test/metal_door.vtf"),
        "VTF base",
    );
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();
    let scan = project.scan_assets(&sandbox.session).unwrap();
    project.write_lock(&scan).unwrap();
    project.save(&sandbox.session, Some("Lock assets")).unwrap();

    // The export holds the project and the local assets.
    let export = project.export(None).unwrap();
    assert!(
        project.status(&sandbox.session).unwrap().changes.is_empty(),
        "the export must not be saved"
    );
    let collab = sandbox.path("collab");
    zip::ZipArchive::new(fs::File::open(&export.path).unwrap())
        .unwrap()
        .extract(&collab)
        .unwrap();
    assert!(collab.join("gitvmf-base.json").is_file());
    assert!(
        collab
            .join("materials/gitvmf_test/metal_door.vtf")
            .is_file()
    );

    // A collaborator works in the export, without history.
    let collab_map = collab.join("mapsrc/cave.vmf");
    let text = fs::read_to_string(&collab_map)
        .unwrap()
        .replace("\"speed\" \"100\"", "\"speed\" \"150\"");
    fs::write(&collab_map, text).unwrap();
    write(
        &collab.join(vmt),
        "LightmappedGeneric { $basetexture gitvmf_test/metal_door_new }",
    );
    write(
        &collab.join("materials/gitvmf_test/metal_door_new.vtf"),
        "VTF new",
    );
    let collaborator = Session::new(
        UserConfig::from_toml("name = \"Collab Orator\"\nemail = \"collab@example.com\"\n")
            .unwrap(),
        None,
    )
    .with_git(Git::detect_with_env(isolated_git_env(&sandbox)).unwrap());
    let snapshot =
        create_snapshot(&collaborator, &collab, "Faster door, new texture", None).unwrap();
    let expected = format!("cave_collab_orator_{}.gvsnap", export.revision);
    assert!(
        snapshot.path.ends_with(&expected),
        "{}",
        snapshot.path.display()
    );
    assert_eq!(
        snapshot.files,
        [
            "mapsrc/cave.vmf",
            vmt,
            "materials/gitvmf_test/metal_door_new.vtf"
        ]
    );

    // Meanwhile the project changes the light and the same material.
    let text = fs::read_to_string(&map).unwrap().replace(
        "\"_light\" \"255 230 200 300\"",
        "\"_light\" \"10 20 30 40\"",
    );
    fs::write(&map, text).unwrap();
    project.save(&sandbox.session, Some("Dim light")).unwrap();
    write(
        &root.join(vmt),
        "LightmappedGeneric { $basetexture gitvmf_test/metal_door_mine }",
    );

    let error = project
        .import(&sandbox.session, &snapshot.path, AssetChoice::Ask)
        .unwrap_err();
    assert!(
        matches!(&error, ProjectError::AssetConflicts { files } if files == &[vmt]),
        "{error}"
    );

    let report = project
        .import(&sandbox.session, &snapshot.path, AssetChoice::Both)
        .unwrap();
    assert!(report.version.is_some(), "{report:?}");
    assert_eq!(
        report.kept_both,
        [(
            vmt.to_owned(),
            "materials/gitvmf_test/metal_door_collab_orator.vmt".to_owned()
        )]
    );
    let merged = fs::read_to_string(&map).unwrap();
    assert!(merged.contains("\"speed\" \"150\"") && merged.contains("\"_light\" \"10 20 30 40\""));
    // The door the snapshot changed uses their material; ours is kept.
    assert!(
        merged.contains("gitvmf_test/metal_door_collab_orator"),
        "material not renamed"
    );
    assert!(
        fs::read_to_string(root.join(vmt))
            .unwrap()
            .contains("metal_door_mine")
    );
    assert!(
        root.join("materials/gitvmf_test/metal_door_new.vtf")
            .is_file()
    );
    let last = &project.log(Some(1), None).unwrap()[0];
    assert_eq!(last.author.name, "Collab Orator");
    assert_eq!(last.summary, "Faster door, new texture");

    // A snapshot from a version the project lacks is refused.
    let unknown = sandbox.path("unknown.gvsnap");
    {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(fs::File::create(&unknown).unwrap());
        zip.start_file("manifest.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"format":1,"base":"0123456789abcdef0123456789abcdef01234567","title":"cave","author":{"name":"A","email":"a@example.com"},"message":"x","created":0,"files":[]}"#)
            .unwrap();
        zip.finish().unwrap();
    }
    let error = project
        .import(&sandbox.session, &unknown, AssetChoice::Mine)
        .unwrap_err();
    assert!(
        matches!(error, ProjectError::UnknownSnapshotBase { .. }),
        "{error}"
    );
}

#[test]
fn sync_status_counts_versions_on_both_sides() {
    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    write(&root.join("mapsrc/cave.vmf"), &fixture_text("entities.vmf"));
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();
    assert_eq!(project.sync_status(false).unwrap().remote, None);

    let server = sandbox.path("server.git");
    let status = std::process::Command::new("git")
        .envs(isolated_git_env(&sandbox))
        .args(["init", "-q", "--bare", "--initial-branch=main"])
        .arg(&server)
        .status()
        .unwrap();
    assert!(status.success());
    project
        .add_remote("origin", server.to_str().unwrap())
        .unwrap();
    let sync = project.sync_status(true).unwrap();
    assert_eq!((sync.published, sync.ahead, sync.behind), (false, 1, 0));
    project.push(None).unwrap();
    let sync = project.sync_status(false).unwrap();
    assert_eq!((sync.published, sync.ahead, sync.behind), (true, 0, 0));

    let copy = sandbox.path("copy");
    let other = Project::clone_from(&sandbox.session, server.to_str().unwrap(), &copy).unwrap();
    let text = fs::read_to_string(copy.join("mapsrc/cave.vmf")).unwrap();
    fs::write(
        copy.join("mapsrc/cave.vmf"),
        text.replace("\"speed\" \"100\"", "\"speed\" \"150\""),
    )
    .unwrap();
    other.save(&sandbox.session, Some("Faster door")).unwrap();
    other.push(None).unwrap();
    assert_eq!(
        project.sync_status(false).unwrap().behind,
        0,
        "not fetched yet"
    );
    let sync = project.sync_status(true).unwrap();
    assert_eq!((sync.ahead, sync.behind), (0, 1));
}

#[test]
fn folders_are_inspected_before_they_become_projects() {
    use gitvmf_core::project::inspect_folder;

    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("old_maps");
    write(
        &root.join("mapsrc/kz_cave.vmf"),
        &fixture_text("minimal.vmf"),
    );
    write(
        &root.join("mapsrc/kz_cave_old.vmf"),
        &fixture_text("minimal.vmf"),
    );
    let info = inspect_folder(&root);
    assert_eq!(info.maps, ["mapsrc/kz_cave.vmf", "mapsrc/kz_cave_old.vmf"]);
    assert!(info.project.is_none() && !info.history);

    sandbox.init("old_maps", Some("hl2mp")).unwrap();
    let info = inspect_folder(&root.join("mapsrc"));
    assert_eq!(info.project.as_deref(), Some(root.as_path()));
    assert!(inspect_folder(&root).history);
}

#[test]
fn scenes_of_unsaved_changes_and_versions() {
    use gitvmf_core::diff::ObjectKind;
    use gitvmf_core::scene::Status;

    let sandbox = Sandbox::new(IDENTITY);
    let root = sandbox.path("cave");
    let original = fixture_text("entities.vmf");
    write(&root.join("mapsrc/cave.vmf"), &original);
    sandbox.init("cave", Some("hl2mp")).unwrap();
    let project = Project::open(&sandbox.session, &root).unwrap();
    let light = |scene: &gitvmf_core::scene::Scene| {
        scene
            .objects
            .iter()
            .filter(|object| object.kind == ObjectKind::Entity && object.id == 3)
            .map(|object| object.status)
            .collect::<Vec<_>>()
    };

    // The first version added everything.
    let first = project.version_scene("HEAD", "mapsrc/cave.vmf").unwrap();
    assert!(!first.objects.is_empty());
    assert!(
        first
            .objects
            .iter()
            .all(|object| object.status == Status::Added)
    );

    // Move the light without saving: it is changed, and drawn where it was.
    write(
        &root.join("mapsrc/cave.vmf"),
        &original.replace("\"origin\" \"0 0 192\"", "\"origin\" \"-32 0 192\""),
    );
    let unsaved = project.scene(None, None, "mapsrc/cave.vmf").unwrap();
    assert_eq!(light(&unsaved), [Status::Modified, Status::Before]);

    // Saved, the version shows the same change.
    project
        .save(&sandbox.session, Some("Move the light"))
        .unwrap();
    let saved = project.version_scene("HEAD", "mapsrc/cave.vmf").unwrap();
    assert_eq!(light(&saved), [Status::Modified, Status::Before]);
}
