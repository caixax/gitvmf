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
    for command in ["init", "status", "config"] {
        assert!(help.contains(command), "{help}");
    }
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
  Assets:
    new       materials/cave/rock.vtf
  Other files:
    new       notes.txt
";
    assert!(text.contains(expected), "{text}");
    assert!(!text.contains("cave.bsp"), "{text}");

    let output = env.gitvmf(&["-C", "cave", "status", "--json"]);
    assert_success(&output);
    let json: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(json["title"], "cave");
    assert_eq!(json["branch"], "main");
    assert_eq!(json["changes"].as_array().unwrap().len(), 4);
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
