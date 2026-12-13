//! End-to-end tests of the `gitvmf` binary.
//!
//! Each test gets its own folder, user settings, fake Steam install and an
//! empty global git config, so nothing on the machine running the tests
//! is read or changed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

struct TestEnv {
    dir: TempDir,
}

impl TestEnv {
    /// A test environment whose user settings contain `user_toml` and
    /// point Steam at an empty fake install.
    fn new(user_toml: &str) -> TestEnv {
        let env = TestEnv {
            dir: tempfile::tempdir().unwrap(),
        };
        fs::create_dir_all(env.path("steam/steamapps")).unwrap();
        fs::write(env.path("global.gitconfig"), "").unwrap();
        env.write_user_toml(user_toml);
        env
    }

    fn with_identity() -> TestEnv {
        TestEnv::new("name = \"Test Mapper\"\nemail = \"mapper@example.com\"\n")
    }

    fn write_user_toml(&self, user_toml: &str) {
        let steam = self.path("steam");
        write(
            &self.path("config/user.toml"),
            &format!("{user_toml}\n[steam]\npath = '{}'\n", steam.display()),
        );
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env("GITVMF_CONFIG_DIR", self.path("config"))
            .env("GIT_CONFIG_GLOBAL", self.path("global.gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GITVMF_LOG")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .current_dir(self.dir.path());
        command
    }

    fn gitvmf(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_gitvmf"))
            .args(args)
            .output()
            .unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = self.command("git").args(args).output().unwrap();
        assert!(output.status.success(), "git {args:?} failed");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Adds an installed game with tools to the fake Steam install.
    fn install_fake_hl2dm(&self) {
        let install = self.path("steam/steamapps/common/Half-Life 2 Deathmatch");
        write(&install.join("hl2mp/gameinfo.txt"), "\"GameInfo\" {}");
        for tool in [
            "hammer.exe",
            "vbsp.exe",
            "vvis.exe",
            "vrad.exe",
            "bspzip.exe",
        ] {
            write(&install.join("bin").join(tool), "");
        }
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[track_caller]
fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "command failed\nstdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
}

#[test]
fn help_lists_the_commands() {
    let env = TestEnv::with_identity();
    let output = env.gitvmf(&["--help"]);
    assert_success(&output);
    let help = stdout(&output);
    for command in ["init", "status", "save", "log", "show", "diff", "config"] {
        assert!(help.contains(command), "{help}");
    }
    assert!(!help.contains("filter"), "{help}");
}

#[test]
fn init_on_an_empty_folder_gives_a_clean_project() {
    let env = TestEnv::with_identity();
    let output = env.gitvmf(&["-C", "kz_cave", "init", "--game", "hl2mp"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(
        text.contains("Created project \"kz_cave\" for hl2mp"),
        "{text}"
    );
    assert!(text.contains("Saved the first version"), "{text}");
    assert!(stderr(&output).contains("warning: the game \"hl2mp\" was not found"));
    assert!(env.path("kz_cave/.git").is_dir());
    assert!(env.path("kz_cave/gitvmf.toml").is_file());

    let output = env.gitvmf(&["-C", "kz_cave", "status"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("branch main"), "{text}");
    assert!(text.contains("Everything is saved."), "{text}");

    let log = env.git(&["-C", "kz_cave", "log", "--format=%an <%ae>|%s"]);
    assert_eq!(
        log.trim(),
        "Test Mapper <mapper@example.com>|Start project kz_cave"
    );
}

#[test]
fn status_shows_unsaved_files_by_kind() {
    let env = TestEnv::with_identity();
    write(&env.path("cave/mapsrc/cave.vmf"), "world\r\n{\r\n}\r\n");
    assert_success(&env.gitvmf(&["-C", "cave", "init", "--game", "tf"]));

    write(
        &env.path("cave/mapsrc/cave.vmf"),
        "world\r\n{\r\n\t\"id\" \"1\"\r\n}\r\n",
    );
    write(&env.path("cave/mapsrc/cave_b.vmf"), "world\r\n{\r\n}\r\n");
    write(&env.path("cave/materials/cave/rock.vtf"), "VTF");
    write(&env.path("cave/notes.txt"), "todo");
    write(
        &env.path("cave/mapsrc/cave.bsp"),
        "compiled maps are ignored",
    );

    let output = env.gitvmf(&["-C", "cave/mapsrc", "status"]);
    assert_success(&output);
    let text = stdout(&output);
    let expected = "\
Not saved yet:
  Maps:
    modified  mapsrc/cave.vmf
    new       mapsrc/cave_b.vmf
  Other files:
    new       notes.txt
";
    assert!(text.contains(expected), "{text}");
    assert!(!text.contains("cave.bsp"), "{text}");
    // Assets stay on this computer while assets.mode is local.
    assert!(!text.contains("rock.vtf"), "{text}");

    let output = env.gitvmf(&["-C", "cave", "status", "--json"]);
    assert_success(&output);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["title"], "cave");
    assert_eq!(json["branch"], "main");
    assert_eq!(json["changes"].as_array().unwrap().len(), 3);
    assert_eq!(json["changes"][0]["path"], "mapsrc/cave.vmf");
    assert_eq!(json["changes"][0]["kind"], "modified");
    assert_eq!(json["changes"][0]["category"], "map");
}

#[test]
fn errors_are_reported_with_exit_code_one() {
    let env = TestEnv::with_identity();
    fs::create_dir_all(env.path("nothing")).unwrap();
    let output = env.gitvmf(&["-C", "nothing", "status"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).starts_with("error: no gitvmf project in"));

    assert_success(&env.gitvmf(&["-C", "cave", "init", "--game", "hl2mp"]));
    let output = env.gitvmf(&["-C", "cave", "init", "--game", "hl2mp"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("is already a gitvmf project"));

    let output = env.gitvmf(&["status", "--bogus"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn init_explains_how_to_set_a_missing_identity() {
    let env = TestEnv::new("");
    let output = env.gitvmf(&["-C", "cave", "init", "--game", "hl2mp"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stderr(&output);
    assert!(text.contains("gitvmf config user set name"), "{text}");
    assert!(!env.path("cave/gitvmf.toml").exists());

    assert_success(&env.gitvmf(&["config", "user", "set", "name", "Set Later"]));
    assert_success(&env.gitvmf(&["config", "user", "set", "email", "later@example.com"]));
    assert_success(&env.gitvmf(&["-C", "cave", "init", "--game", "hl2mp"]));
    let log = env.git(&["-C", "cave", "log", "--format=%an <%ae>"]);
    assert_eq!(log.trim(), "Set Later <later@example.com>");
}

#[test]
fn detected_games_are_shown_and_used_by_init() {
    let env = TestEnv::with_identity();
    env.install_fake_hl2dm();

    let output = env.gitvmf(&["config", "user"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("hl2mp (Half-Life 2: Deathmatch)"), "{text}");
    assert!(text.contains("vbsp.exe"), "{text}");
    assert!(text.contains("Test Mapper (from user.toml)"), "{text}");

    let output = env.gitvmf(&["config", "user", "--json"]);
    assert_success(&output);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["environment"]["games"][0]["id"], "hl2mp");
    assert_eq!(json["environment"]["games"][0]["origin"], "detected");
    assert!(
        json["environment"]["games"][0]["tools"]["vrad"]["exists"]
            .as_bool()
            .unwrap()
    );

    // With a single installed game, init does not need --game.
    let output = env.gitvmf(&["-C", "dm_arena", "init"]);
    assert_success(&output);
    assert!(stdout(&output).contains("for hl2mp"));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
}

#[test]
fn project_settings_can_be_read_and_changed() {
    let env = TestEnv::with_identity();
    assert_success(&env.gitvmf(&["-C", "cave", "init", "--game", "hl2mp"]));

    let output = env.gitvmf(&["-C", "cave", "config", "project"]);
    assert_success(&output);
    assert!(stdout(&output).contains("title   cave"));

    assert_success(&env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "set",
        "compile.fast.vbsp",
        "-low",
    ]));
    let output = env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "get",
        "compile.fast.vbsp",
    ]);
    assert_success(&output);
    assert_eq!(stdout(&output).trim(), "-low");

    let output = env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "set",
        "assets.mode",
        "cloud",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("unknown variant `cloud`"));

    let output = env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "set",
        "project.title",
        "bad/title",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("file names"));

    assert_success(&env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "unset",
        "compile.fast.vbsp",
    ]));
    let output = env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "get",
        "compile.fast.vbsp",
    ]);
    assert_eq!(output.status.code(), Some(1));

    // The edited settings file shows up as an unsaved change.
    let output = env.gitvmf(&["-C", "cave", "status", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["changes"].as_array().unwrap().len(), 0);
    assert_success(&env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "set",
        "project.title",
        "deep cave",
    ]));
    let output = env.gitvmf(&["-C", "cave", "status", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["changes"][0]["path"], "gitvmf.toml");
    assert_eq!(json["changes"][0]["category"], "project");
    assert_eq!(json["title"], "deep cave");
}

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/vmf")
        .join(name);
    String::from_utf8(fs::read(path).unwrap()).unwrap()
}

/// A project with the entities fixture saved as its first version.
fn project_with_map(env: &TestEnv) -> PathBuf {
    write(&env.path("cave/mapsrc/cave.vmf"), &fixture("entities.vmf"));
    assert_success(&env.gitvmf(&["-C", "cave", "init", "--game", "hl2mp"]));
    env.path("cave/mapsrc/cave.vmf")
}

/// What Hammer changes when a map is opened and saved without edits.
fn resave(map: &Path) {
    let text = fs::read_to_string(map)
        .unwrap()
        .replace("\"mapversion\" \"12\"", "\"mapversion\" \"13\"")
        .replace("\"editorbuild\" \"9540\"", "\"editorbuild\" \"9600\"")
        .replace("[-512 -384 256]", "[96 -2048 512.5]")
        .replace("\"nGridSpacing\" \"16\"", "\"nGridSpacing\" \"128\"");
    fs::write(map, text).unwrap();
}

#[test]
fn saving_an_unchanged_map_again_is_not_a_change() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    let stored = env.git(&["-C", "cave", "show", "HEAD:mapsrc/cave.vmf"]);
    assert!(!stored.contains("cameras") && !stored.contains("viewsettings"));
    assert!(!stored.contains("mapversion"));

    resave(&map);
    let output = env.gitvmf(&["-C", "cave", "status"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Everything is saved."),
        "{}",
        stdout(&output)
    );
    let output = env.gitvmf(&["-C", "cave", "diff"]);
    assert_eq!(stdout(&output).trim(), "No differences.");
    let output = env.gitvmf(&["-C", "cave", "save"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("there are no changes to save"));
    // Plain git agrees.
    assert_eq!(env.git(&["-C", "cave", "status", "--porcelain"]), "");
}

#[test]
fn writing_a_map_to_disk_brings_back_its_editor_state() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    resave(&map);
    assert_success(&env.gitvmf(&["-C", "cave", "status"]));
    let before = fs::read(&map).unwrap();
    fs::remove_file(&map).unwrap();
    env.git(&["-C", "cave", "checkout", "--", "mapsrc/cave.vmf"]);
    assert!(
        fs::read(&map).unwrap() == before,
        "the map changed on checkout"
    );
}

#[test]
fn edits_are_described_saved_and_shown() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    resave(&map);
    let edited = fs::read_to_string(&map)
        .unwrap()
        .replace("\"speed\" \"100\"", "\"speed\" \"150\"")
        .replace("\"origin\" \"0 0 192\"", "\"origin\" \"-32 0 192\"");
    fs::write(&map, edited).unwrap();

    let output = env.gitvmf(&["-C", "cave", "status"]);
    assert!(stdout(&output).contains("modified  mapsrc/cave.vmf"));

    let output = env.gitvmf(&["-C", "cave", "diff"]);
    assert_success(&output);
    let expected = "\
mapsrc/cave.vmf (changed)
  ~ entity 3 light: moved -32 X from (0 0 192) to (-32 0 192)
  ~ entity 6 func_door 'door_main' at (0 256 64): speed 100 -> 150
";
    assert_eq!(stdout(&output), expected);

    let output = env.gitvmf(&["-C", "cave", "diff", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["format"], 1);
    assert_eq!(json["to"], serde_json::Value::Null);
    let objects = &json["files"][0]["map"]["objects"];
    assert_eq!(objects[1]["classname"], "func_door");
    assert_eq!(objects[1]["details"][0]["type"], "key_value");
    assert_eq!(objects[1]["details"][0]["new"], "150");

    let output = env.gitvmf(&["-C", "cave", "save"]);
    assert_success(&output);
    assert!(
        stdout(&output).starts_with("Saved version ")
            && stdout(&output).contains(": cave.vmf: 2 entities changed"),
        "{}",
        stdout(&output)
    );

    let output = env.gitvmf(&["-C", "cave", "log"]);
    let log = stdout(&output);
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(
        lines[0].ends_with("Test Mapper  [main] cave.vmf: 2 entities changed"),
        "{log}"
    );
    assert!(
        lines[1].ends_with("Test Mapper  Start project cave"),
        "{log}"
    );

    let output = env.gitvmf(&["-C", "cave", "show"]);
    let shown = stdout(&output);
    assert!(
        shown.contains("Author: Test Mapper <mapper@example.com>"),
        "{shown}"
    );
    assert!(
        shown.contains("  ~ entity 6 func_door 'door_main' at (0 256 64): speed 100 -> 150"),
        "{shown}"
    );

    let output = env.gitvmf(&["-C", "cave", "diff", "HEAD~1", "HEAD"]);
    assert!(stdout(&output).contains("speed 100 -> 150"));
    let output = env.gitvmf(&["-C", "cave", "log", "--json", "-n", "1"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 1);
    assert_eq!(json[0]["author"], "Test Mapper");

    // Plain git diff uses the gitvmf driver.
    let edited = fs::read_to_string(&map)
        .unwrap()
        .replace("\"wait\" \"3\"", "\"wait\" \"5\"");
    fs::write(&map, edited).unwrap();
    let diff = env.git(&["-C", "cave", "diff"]);
    assert!(diff.contains("gitvmf: mapsrc/cave.vmf"), "{diff}");
    assert!(
        diff.contains("~ entity 4 func_button 'button_alarm' at (200 -8 64): wait 3 -> 5"),
        "{diff}"
    );
}

#[test]
fn visual_diff_map_is_written() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    let edited = fs::read_to_string(&map)
        .unwrap()
        .replace("\"speed\" \"100\"", "\"speed\" \"150\"");
    fs::write(&map, edited).unwrap();
    let output = env.gitvmf(&["-C", "cave", "diff", "--vmf", "review.vmf"]);
    assert_success(&output);
    assert!(stdout(&output).contains("Wrote the visual diff of mapsrc/cave.vmf"));
    let visual = fs::read_to_string(env.path("cave/review.vmf")).unwrap();
    for name in ["gitvmf_added", "gitvmf_modified", "gitvmf_removed"] {
        assert!(visual.contains(name), "{name}");
    }

    let output = env.gitvmf(&["-C", "cave", "diff", "HEAD", "HEAD", "--vmf", "x.vmf"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no map changed"));
}

#[test]
fn branches_tags_and_blame() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    let edit = |from: &str, to: &str| {
        let text = fs::read_to_string(&map).unwrap().replace(from, to);
        fs::write(&map, text).unwrap();
    };
    edit("\"speed\" \"100\"", "\"speed\" \"150\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Faster door"]));
    let output = env.gitvmf(&["-C", "cave", "tag", "new", "v0.1", "-m", "First playtest"]);
    assert_success(&output);
    assert!(stdout(&output).contains("as v0.1"));

    let output = env.gitvmf(&["-C", "cave", "branch", "new", "lights", "--switch"]);
    assert_success(&output);
    assert!(stdout(&output).contains("Switched to branch lights."));
    edit(
        "\"_light\" \"255 230 200 300\"",
        "\"_light\" \"255 0 0 500\"",
    );
    assert_success(&env.gitvmf(&["-C", "cave", "save"]));

    let output = env.gitvmf(&["-C", "cave", "branch"]);
    let text = stdout(&output);
    assert!(text.starts_with("* lights  "), "{text}");
    assert!(text.contains("\n  main    "), "{text}");

    let output = env.gitvmf(&["-C", "cave", "log", "--changes"]);
    let text = stdout(&output);
    assert!(
        text.contains("[lights] cave.vmf: 1 entity changed"),
        "{text}"
    );
    assert!(text.contains("[main, v0.1] Faster door"), "{text}");
    assert!(text.contains("    mapsrc/cave.vmf: new map"), "{text}");
    let output = env.gitvmf(&["-C", "cave", "log", "--json", "--changes", "-n", "1"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json[0]["labels"][0], "lights");
    assert_eq!(json[0]["changes"][0]["description"], "1 entity changed");

    // Unsaved work blocks switching; the other branch's map comes back.
    edit("\"wait\" \"3\"", "\"wait\" \"9\"");
    let output = env.gitvmf(&["-C", "cave", "branch", "switch", "main"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("unsaved changes: mapsrc/cave.vmf"));
    edit("\"wait\" \"9\"", "\"wait\" \"3\"");
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "switch", "main"]));
    assert!(
        fs::read_to_string(&map)
            .unwrap()
            .contains("\"_light\" \"255 230 200 300\"")
    );

    let output = env.gitvmf(&["-C", "cave", "blame", "door_main"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(
        text.starts_with("entity 6 func_door 'door_main' in mapsrc/cave.vmf"),
        "{text}"
    );
    assert!(text.contains("Start project cave"), "{text}");
    assert!(
        text.contains("      ~ entity 6 func_door 'door_main' at (0 256 64): speed 100 -> 150"),
        "{text}"
    );
    let speed = text
        .lines()
        .find(|line| line.trim_start().starts_with("speed"))
        .unwrap();
    assert!(
        speed.contains("150") && speed.contains("Test Mapper"),
        "{speed}"
    );
    let output = env.gitvmf(&["-C", "cave", "blame", "6", "--json"]);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["events"].as_array().unwrap().len(), 2);
    assert_eq!(json["events"][1]["change"], "modified");

    let output = env.gitvmf(&["-C", "cave", "branch", "delete", "lights"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("--force"));
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "delete", "lights", "--force"]));
    let output = env.gitvmf(&["-C", "cave", "tag"]);
    assert!(stdout(&output).starts_with("v0.1  "), "{}", stdout(&output));
    assert_success(&env.gitvmf(&["-C", "cave", "tag", "delete", "v0.1"]));
}

#[test]
fn assets_scan_and_check() {
    let env = TestEnv::with_identity();
    write(
        &env.path("cave/materials/gitvmf_test/metal_door.vmt"),
        "LightmappedGeneric { $basetexture gitvmf_test/metal_door }",
    );
    write(
        &env.path("cave/materials/gitvmf_test/metal_door.vtf"),
        "VTF",
    );
    project_with_map(&env);

    let output = env.gitvmf(&["-C", "cave", "assets", "check"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains("Not in gitvmf.lock yet (2)"),
        "{}",
        stdout(&output)
    );
    assert!(stderr(&output).contains("cannot be told apart"));

    let output = env.gitvmf(&["-C", "cave", "assets", "scan"]);
    assert_success(&output);
    assert!(stdout(&output).contains("2 custom"), "{}", stdout(&output));
    assert!(stdout(&output).contains("Wrote gitvmf.lock"));
    let output = env.gitvmf(&["-C", "cave", "assets"]);
    assert_success(&output);
    assert!(stdout(&output).contains("All assets are in place"));

    let output = env.gitvmf(&["-C", "cave", "status"]);
    assert!(
        stdout(&output).contains("new       gitvmf.lock"),
        "{}",
        stdout(&output)
    );
    assert!(!stdout(&output).contains("metal_door"));
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Lock assets"]));

    write(
        &env.path("cave/materials/gitvmf_test/metal_door.vtf"),
        "VTF changed",
    );
    let output = env.gitvmf(&["-C", "cave", "assets", "check", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["changed"][0], "materials/gitvmf_test/metal_door.vtf");
}

/// A stand-in compiler that prints `lines` and, when `writes_bsp`, creates
/// `<last argument>.bsp` like vbsp does.
fn fake_compiler(dir: &Path, name: &str, lines: &[&str], writes_bsp: bool) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    if cfg!(windows) {
        let path = dir.join(format!("{name}.bat"));
        let mut script = String::from("@echo off\r\n");
        for line in lines {
            script.push_str(&format!("echo {line}\r\n"));
        }
        if writes_bsp {
            script.push_str(":next\r\nif \"%~1\"==\"\" goto done\r\nset last=%~1\r\nshift\r\ngoto next\r\n:done\r\necho bsp>\"%last%.bsp\"\r\n");
        }
        script.push_str("exit /b 0\r\n");
        fs::write(&path, script).unwrap();
        path
    } else {
        let path = dir.join(name);
        let mut script = String::from("#!/bin/sh\n");
        for line in lines {
            script.push_str(&format!("echo '{line}'\n"));
        }
        if writes_bsp {
            script.push_str("for last; do :; done\necho bsp > \"$last.bsp\"\n");
        }
        fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }
}

fn env_with_compilers(vbsp_lines: &[&str]) -> TestEnv {
    let env = TestEnv::with_identity();
    let tools = env.path("tools");
    let game = env.path("game/hl2mp");
    write(&game.join("gameinfo.txt"), "GameInfo { }");
    let vbsp = fake_compiler(&tools, "vbsp", vbsp_lines, true);
    let vvis = fake_compiler(&tools, "vvis", &["fake vvis"], false);
    let vrad = fake_compiler(&tools, "vrad", &["fake vrad"], false);
    env.write_user_toml(&format!(
        "name = \"Test Mapper\"\nemail = \"mapper@example.com\"\n[games.hl2mp]\ngame_dir = '{}'\nvbsp = '{}'\nvvis = '{}'\nvrad = '{}'\n",
        game.display(),
        vbsp.display(),
        vvis.display(),
        vrad.display()
    ));
    env
}

#[test]
fn compile_and_release() {
    let env = env_with_compilers(&["fake vbsp"]);
    project_with_map(&env);
    let output = env.gitvmf(&["-C", "cave", "compile"]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("== vbsp mapsrc/cave.vmf"), "{text}");
    assert!(text.contains("fake vvis"), "{text}");
    assert!(text.contains("OK mapsrc/cave.vmf -> "), "{text}");
    let output = env.gitvmf(&["-C", "cave", "compile", "--quiet"]);
    assert!(!stdout(&output).contains("fake vvis"));

    write(&env.path("cave/notes.txt"), "Play on hard.");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Notes"]));
    let output = env.gitvmf(&[
        "-C",
        "cave",
        "release",
        "1.0.0",
        "--readme",
        "notes.txt",
        "--quiet",
    ]);
    assert_success(&output);
    let text = stdout(&output);
    assert!(text.contains("Released v1.0.0"), "{text}");
    assert!(text.contains("## v1.0.0 ("), "{text}");
    assert!(text.contains("- Notes ("), "{text}");
    assert!(env.path("cave/releases/cave_v1.0.0.zip").is_file());
    let tags = env.gitvmf(&["-C", "cave", "tag"]);
    assert!(stdout(&tags).starts_with("v1.0.0"));
}

#[test]
fn a_leak_is_explained() {
    let env = env_with_compilers(&["**** leaked ****"]);
    project_with_map(&env);
    let output = env.gitvmf(&["-C", "cave", "compile", "--quiet"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("LEAK mapsrc/cave.vmf: the map is not sealed"),
        "{text}"
    );
    assert!(text.contains("Load Pointfile"), "{text}");
    let output = env.gitvmf(&["-C", "cave", "release", "1.0.0", "--quiet"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("Nothing was saved or tagged"));
}

#[test]
fn branches_merge_object_by_object() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    let edit = |from: &str, to: &str| {
        let text = fs::read_to_string(&map).unwrap().replacen(from, to, 1);
        fs::write(&map, text).unwrap();
    };
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "new", "lights", "--switch"]));
    edit("\"wait\" \"-1\"", "\"wait\" \"8\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Door waits"]));
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "switch", "main"]));
    edit("\"speed\" \"100\"", "\"speed\" \"150\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Faster door"]));

    // Different keys of the same door: merged without conflicts.
    let output = env.gitvmf(&["-C", "cave", "merge", "lights"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Merged lights"),
        "{}",
        stdout(&output)
    );
    let text = fs::read_to_string(&map).unwrap();
    assert!(text.contains("\"speed\" \"150\"") && text.contains("\"wait\" \"8\""));
    let log = stdout(&env.gitvmf(&["-C", "cave", "log", "-n", "1"]));
    assert!(log.contains("Merge branch 'lights'"), "{log}");

    // The same key on both sides: a conflict kept in visgroups.
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "switch", "lights"]));
    edit("\"lip\" \"4\"", "\"lip\" \"16\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Lip 16"]));
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "switch", "main"]));
    edit("\"lip\" \"4\"", "\"lip\" \"2\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Lip 2"]));
    let output = env.gitvmf(&["-C", "cave", "merge", "lights"]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let text = stdout(&output);
    assert!(
        text.contains("conflict: entity 6 func_door 'door_main'"),
        "{text}"
    );
    let merged = fs::read_to_string(&map).unwrap();
    assert!(merged.contains("gitvmf_conflict_ours") && merged.contains("gitvmf_conflict_theirs"));
    assert!(merged.contains("\"lip\" \"2\"") && merged.contains("\"lip\" \"16\""));
    assert!(!merged.contains("<<<<<<<"));
    let status = stdout(&env.gitvmf(&["-C", "cave", "status"]));
    assert!(status.contains("conflict  mapsrc/cave.vmf"), "{status}");
    assert!(status.contains("a merge is open"), "{status}");
    // Saving finishes the merge with the merge message.
    let output = env.gitvmf(&["-C", "cave", "save"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Merge branch 'lights'"),
        "{}",
        stdout(&output)
    );

    // An open merge can be abandoned.
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "switch", "lights"]));
    edit("\"lip\" \"16\"", "\"lip\" \"32\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Lip 32"]));
    assert_success(&env.gitvmf(&["-C", "cave", "branch", "switch", "main"]));
    let before = fs::read(&map).unwrap();
    edit("\"speed\" \"150\"", "\"speed\" \"175\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Speed 175"]));
    let saved = fs::read(&map).unwrap();
    let _ = env.gitvmf(&["-C", "cave", "merge", "lights"]);
    assert_success(&env.gitvmf(&["-C", "cave", "merge", "--abort"]));
    assert_eq!(fs::read(&map).unwrap(), saved);
    assert_ne!(before, saved);
}

#[test]
fn export_snapshot_and_import_round_trip() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    let output = env.gitvmf(&["-C", "cave", "export"]);
    assert_success(&output);
    let exports: Vec<PathBuf> = fs::read_dir(env.path("cave/exports"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(exports.len(), 1, "{}", stdout(&output));
    zip::ZipArchive::new(fs::File::open(&exports[0]).unwrap())
        .unwrap()
        .extract(env.path("helper"))
        .unwrap();

    // The helper works in the unzipped export, without history.
    let helper_map = env.path("helper/mapsrc/cave.vmf");
    let text = fs::read_to_string(&helper_map).unwrap().replacen(
        "\"speed\" \"100\"",
        "\"speed\" \"150\"",
        1,
    );
    fs::write(&helper_map, text).unwrap();
    let output = env.gitvmf(&["-C", "helper", "snapshot", "-m", "Faster door"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("changed mapsrc/cave.vmf"),
        "{}",
        stdout(&output)
    );
    let snapshot = fs::read_dir(env.path("helper/exports"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|ext| ext == "gvsnap"))
        .unwrap();

    // Meanwhile the project changes another key of the same door.
    let text = fs::read_to_string(&map)
        .unwrap()
        .replacen("\"wait\" \"-1\"", "\"wait\" \"8\"", 1);
    fs::write(&map, text).unwrap();
    let output = env.gitvmf(&["-C", "cave", "import", snapshot.to_str().unwrap()]);
    assert_eq!(
        output.status.code(),
        Some(1),
        "unsaved changes must stop the import"
    );
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Door waits"]));
    let output = env.gitvmf(&["-C", "cave", "import", snapshot.to_str().unwrap()]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Imported as version"),
        "{}",
        stdout(&output)
    );
    let merged = fs::read_to_string(&map).unwrap();
    assert!(merged.contains("\"speed\" \"150\"") && merged.contains("\"wait\" \"8\""));
    let log = stdout(&env.gitvmf(&["-C", "cave", "log", "-n", "1"]));
    assert!(log.contains("Faster door"), "{log}");
}

#[test]
fn push_clone_and_pull_through_a_server() {
    let env = TestEnv::with_identity();
    let map = project_with_map(&env);
    env.git(&[
        "init",
        "-q",
        "--bare",
        "--initial-branch=main",
        "server.git",
    ]);
    let server = env.path("server.git");
    let server = server.to_str().unwrap();
    let edit = |map: &Path, from: &str, to: &str| {
        let text = fs::read_to_string(map).unwrap().replacen(from, to, 1);
        fs::write(map, text).unwrap();
    };

    let output = env.gitvmf(&["-C", "cave", "push"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("gitvmf remote add"),
        "{}",
        stderr(&output)
    );
    assert_success(&env.gitvmf(&["-C", "cave", "remote", "add", server]));
    assert!(stdout(&env.gitvmf(&["-C", "cave", "remote"])).contains("origin"));
    let output = env.gitvmf(&["-C", "cave", "push"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Sent main to origin"),
        "{}",
        stdout(&output)
    );
    assert!(
        stdout(&output).contains("local asset mode"),
        "{}",
        stdout(&output)
    );
    assert!(stdout(&env.gitvmf(&["-C", "cave", "push"])).contains("already has every version"));

    // A second mapper copies the project and sends a change.
    let output = env.gitvmf(&["clone", server, "copy"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Copied cave"),
        "{}",
        stdout(&output)
    );
    let copy_map = env.path("copy/mapsrc/cave.vmf");
    // Same map, without the other mapper's editor state; nothing to save.
    assert!(fs::read_to_string(&copy_map).unwrap().contains("door_main"));
    let status = stdout(&env.gitvmf(&["-C", "copy", "status"]));
    assert!(status.contains("Everything is saved."), "{status}");
    let attributes = env.git(&["-C", "copy", "config", "--local", "merge.gitvmf.driver"]);
    assert!(attributes.contains("filter merge"), "{attributes}");
    edit(&copy_map, "\"speed\" \"100\"", "\"speed\" \"150\"");
    assert_success(&env.gitvmf(&["-C", "copy", "save", "-m", "Faster door"]));
    assert_success(&env.gitvmf(&["-C", "copy", "push"]));

    // The first mapper changed another key: push is refused until pull.
    edit(&map, "\"wait\" \"-1\"", "\"wait\" \"8\"");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Door waits"]));
    let output = env.gitvmf(&["-C", "cave", "push"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("run gitvmf pull"),
        "{}",
        stderr(&output)
    );
    let output = env.gitvmf(&["-C", "cave", "pull"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Merged origin/main"),
        "{}",
        stdout(&output)
    );
    let merged = fs::read_to_string(&map).unwrap();
    assert!(merged.contains("\"speed\" \"150\"") && merged.contains("\"wait\" \"8\""));
    assert_success(&env.gitvmf(&["-C", "cave", "push"]));
    let output = env.gitvmf(&["-C", "copy", "pull"]);
    assert_success(&output);
    assert!(
        fs::read_to_string(&copy_map)
            .unwrap()
            .contains("\"wait\" \"8\"")
    );
    assert!(stdout(&env.gitvmf(&["-C", "copy", "pull"])).contains("Already up to date"));

    // Errors in plain words.
    let output = env.gitvmf(&["clone", env.path("nowhere.git").to_str().unwrap(), "lost"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("has no project at that address"),
        "{}",
        stderr(&output)
    );
    let output = env.gitvmf(&["clone", server, "copy"]);
    assert!(
        stderr(&output).contains("is not empty"),
        "{}",
        stderr(&output)
    );
    let output = env.gitvmf(&["-C", "cave", "assets", "pull"]);
    assert!(
        stderr(&output).contains("local asset mode"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn lfs_assets_travel_with_push_and_clone() {
    let env = TestEnv::with_identity();
    if !env
        .command("git")
        .args(["lfs", "version"])
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("git-lfs is not installed, skipping");
        return;
    }
    project_with_map(&env);
    assert_success(&env.gitvmf(&[
        "-C",
        "cave",
        "config",
        "project",
        "set",
        "assets.mode",
        "lfs",
    ]));
    let texture = "materials/gitvmf_test/metal_door.vtf";
    write(&env.path("cave").join(texture), "VTF texture bytes");
    assert_success(&env.gitvmf(&["-C", "cave", "save", "-m", "Use LFS"]));
    env.git(&[
        "init",
        "-q",
        "--bare",
        "--initial-branch=main",
        "server.git",
    ]);
    let server = env.path("server.git");
    assert_success(&env.gitvmf(&["-C", "cave", "remote", "add", server.to_str().unwrap()]));
    let output = env.gitvmf(&["-C", "cave", "push"]);
    assert_success(&output);
    assert!(
        !stdout(&output).contains("local asset mode"),
        "{}",
        stdout(&output)
    );

    assert_success(&env.gitvmf(&["clone", server.to_str().unwrap(), "copy"]));
    assert_eq!(
        fs::read_to_string(env.path("copy").join(texture)).unwrap(),
        "VTF texture bytes"
    );
    assert!(
        env.git(&["-C", "copy", "lfs", "ls-files"])
            .contains("metal_door.vtf")
    );
    let output = env.gitvmf(&["-C", "copy", "assets", "pull"]);
    assert!(
        stdout(&output).contains("Downloaded the assets"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn update_installs_a_signed_release() {
    use ed25519_dalek::{Signer, SigningKey};

    let Some(platform) = gitvmf_core::update::platform() else {
        return;
    };
    let env = TestEnv::with_identity();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let key = SigningKey::from_bytes(&[42; 32]);
    let exe_name = if cfg!(windows) {
        "gitvmf.exe"
    } else {
        "gitvmf"
    };
    let installed = env.path("install").join(exe_name);
    fs::create_dir_all(env.path("install")).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_gitvmf"), &installed).unwrap();
    // The "new version": the same program with extra bytes at the end.
    let mut new = fs::read(env!("CARGO_BIN_EXE_gitvmf")).unwrap();
    new.extend_from_slice(b"\0gitvmf update test");
    write_bytes(&env.path("server").join(exe_name), &new);
    let url = |name: &str| {
        let path = env.path("server").join(name);
        format!(
            "file:///{}",
            path.to_str()
                .unwrap()
                .replace('\\', "/")
                .trim_start_matches('/')
        )
    };
    let publish = |version: &str, sign: bool| {
        let manifest = format!(
            r#"{{"format":1,"version":"{version}","published":"2026-12-13T00:00:00Z","files":[{{"name":"{exe_name}","kind":"cli","platform":"{platform}","url":"{}","sha256":"{}","size":{}}}]}}"#,
            url(exe_name),
            gitvmf_core::assets::sha256_hex(&new),
            new.len()
        );
        let signed = if sign {
            manifest.clone()
        } else {
            manifest.replace("\"format\":1", "\"format\":1 ")
        };
        write_bytes(&env.path("server/manifest.json"), manifest.as_bytes());
        write_bytes(
            &env.path("server/manifest.json.sig"),
            hex(&key.sign(signed.as_bytes()).to_bytes()).as_bytes(),
        );
    };
    let run = |args: &[&str]| {
        env.command(installed.to_str().unwrap())
            .args(args)
            .env("GITVMF_UPDATE_URL", url("manifest.json"))
            .env(
                "GITVMF_UPDATE_PUBLIC_KEY",
                hex(&key.verifying_key().to_bytes()),
            )
            .output()
            .unwrap()
    };

    publish("0.0.1", true);
    assert!(stdout(&run(&["update"])).contains("You have the latest version"));
    publish("99.0.0", false);
    let output = run(&["update", "--check"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("could not be verified"),
        "{}",
        stderr(&output)
    );
    publish("99.0.0", true);
    let output = run(&["update", "--check"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("gitvmf 99.0.0 is available"),
        "{}",
        stdout(&output)
    );
    assert_ne!(fs::read(&installed).unwrap(), new);
    let output = run(&["update"]);
    assert_success(&output);
    assert!(
        stdout(&output).contains("Updated gitvmf to 99.0.0"),
        "{}",
        stdout(&output)
    );
    assert_eq!(fs::read(&installed).unwrap(), new);
    // The new program runs, and cleans up what the update left behind.
    assert_success(&run(&["--version"]));
    assert_success(&run(&["config", "user"]));
    assert!(!env.path("install").join(format!("{exe_name}.old")).exists());
}

fn write_bytes(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

#[test]
fn clones_with_crlf_checkouts_have_nothing_to_save() {
    // Git for Windows turns core.autocrlf on by default.
    let env = TestEnv::with_identity();
    project_with_map(&env);
    env.git(&["config", "--global", "core.autocrlf", "true"]);
    env.git(&[
        "init",
        "-q",
        "--bare",
        "--initial-branch=main",
        "server.git",
    ]);
    let server = env.path("server.git");
    assert_success(&env.gitvmf(&["-C", "cave", "remote", "add", server.to_str().unwrap()]));
    assert_success(&env.gitvmf(&["-C", "cave", "push"]));
    assert_success(&env.gitvmf(&["clone", server.to_str().unwrap(), "copy"]));
    let status = env.gitvmf(&["-C", "copy", "status"]);
    assert!(
        stdout(&status).contains("Everything is saved."),
        "{}",
        stdout(&status)
    );
    assert!(!stderr(&status).contains("updated"), "{}", stderr(&status));
    assert_eq!(env.git(&["-C", "copy", "status", "--porcelain"]), "");
}
