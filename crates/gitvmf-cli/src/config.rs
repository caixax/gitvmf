//! `gitvmf config`

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use gitvmf_core::config::{
    ConfigIssue, PROJECT_FILE, ProjectConfig, Severity, UserConfig, get_value, set_value,
    unset_value,
};
use gitvmf_core::detect::{Environment, Origin, Tool};
use gitvmf_core::{Project, ProjectError, Session};
use serde::Serialize;

#[derive(Debug, Args)]
pub struct ConfigArgs {
    #[command(subcommand)]
    scope: Scope,
}

#[derive(Debug, Subcommand)]
enum Scope {
    /// Your settings on this computer (user.toml) and the games and tools
    /// gitvmf found.
    User(ScopeArgs),
    /// The settings of the current project (gitvmf.toml).
    Project(ScopeArgs),
}

#[derive(Debug, Args)]
struct ScopeArgs {
    #[command(subcommand)]
    action: Option<Action>,

    /// Print the settings as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Print one setting, such as compile.final.vrad.
    Get {
        /// Dotted setting name.
        key: String,
    },
    /// Change one setting. Paths and plain words need no quotes.
    Set {
        /// Dotted setting name, such as games.hl2mp.hammer.
        key: String,
        /// The new value.
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    /// Remove one setting so the default or detected value is used.
    Unset {
        /// Dotted setting name.
        key: String,
    },
}

pub fn run(session: &Session, dir: &Path, args: ConfigArgs) -> Result<()> {
    match args.scope {
        Scope::User(scope) => {
            let path = session.user_config_path().map(Path::to_path_buf).context(
                "this system has no folder for user settings; set GITVMF_CONFIG_DIR to choose one",
            )?;
            match scope.action {
                None => show_user(session, dir, &path, scope.json),
                Some(action) => edit(&path, action, check_user, false),
            }
        }
        Scope::Project(scope) => {
            let root = Project::find_root(dir).ok_or_else(|| ProjectError::NotFound {
                start: dir.to_path_buf(),
            })?;
            let path = root.join(PROJECT_FILE);
            match scope.action {
                None => show_project(&path, scope.json),
                Some(action) => edit(&path, action, check_project, true),
            }
        }
    }
}

fn errors_only(issues: Vec<ConfigIssue>) -> Result<(), String> {
    let errors: Vec<String> = issues
        .iter()
        .filter(|issue| issue.severity == Severity::Error)
        .map(ToString::to_string)
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

fn check_user(text: &str) -> Result<(), String> {
    errors_only(UserConfig::from_toml(text)?.validate())
}

fn check_project(text: &str) -> Result<(), String> {
    errors_only(ProjectConfig::from_toml(text)?.validate())
}

fn edit(
    path: &Path,
    action: Action,
    check: fn(&str) -> Result<(), String>,
    must_exist: bool,
) -> Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !must_exist => String::new(),
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    };
    let file = path.display();
    match action {
        Action::Get { key } => match get_value(&text, &key)? {
            Some(value) => println!("{value}"),
            None => bail!("{key} is not set in {file}"),
        },
        Action::Set { key, value } => {
            let updated = set_value(&text, &key, &value, check)
                .with_context(|| format!("cannot set {key}"))?;
            write(path, &updated)?;
            println!("Set {key} in {file}");
        }
        Action::Unset { key } => {
            let (updated, removed) = unset_value(&text, &key)?;
            if removed {
                check(&updated)
                    .map_err(anyhow::Error::msg)
                    .with_context(|| format!("cannot remove {key}"))?;
                write(path, &updated)?;
                println!("Removed {key} from {file}");
            } else {
                println!("{key} was not set in {file}");
            }
        }
    }
    Ok(())
}

fn write(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    std::fs::write(path, text).with_context(|| format!("cannot write {}", path.display()))
}

/// A value and where it comes from.
#[derive(Debug, Serialize)]
struct Sourced {
    value: String,
    from: &'static str,
}

#[derive(Debug, Serialize)]
struct UserView<'a> {
    config_file: &'a Path,
    name: Option<Sourced>,
    email: Option<Sourced>,
    git: Option<String>,
    git_lfs: Option<String>,
    environment: &'a Environment,
    issues: Vec<ConfigIssue>,
}

fn show_user(session: &Session, dir: &Path, path: &Path, json: bool) -> Result<()> {
    let user = session.user();
    let git = session.git();
    let git_identity = git
        .as_ref()
        .ok()
        .and_then(|git| git.identity(dir).ok().flatten());
    let sourced = |own: &Option<String>, from_git: Option<String>| {
        own.clone()
            .map(|value| Sourced {
                value,
                from: "user.toml",
            })
            .or(from_git.map(|value| Sourced {
                value,
                from: "git settings",
            }))
    };
    let view = UserView {
        config_file: path,
        name: sourced(
            &user.name,
            git_identity.as_ref().map(|identity| identity.name.clone()),
        ),
        email: sourced(&user.email, git_identity.map(|identity| identity.email)),
        git: git.as_ref().ok().map(|git| git.version().to_string()),
        git_lfs: git.as_ref().ok().and_then(|git| git.lfs_version()),
        environment: session.environment(),
        issues: user.validate(),
    };
    if json {
        return crate::print_json(&view);
    }

    println!("User settings: {}", path.display());
    for (label, value) in [("name", &view.name), ("email", &view.email)] {
        match value {
            Some(value) => println!("  {label:<6} {} (from {})", value.value, value.from),
            None => println!("  {label:<6} not set: gitvmf config user set {label} <value>"),
        }
    }

    println!();
    match &git {
        Ok(_) => println!(
            "git {}, Git LFS {}",
            view.git.as_deref().unwrap_or("?"),
            view.git_lfs.as_deref().unwrap_or("not installed")
        ),
        Err(error) => println!("git: {error}"),
    }

    let environment = view.environment;
    println!();
    match &environment.steam_root {
        Some(root) => println!("Steam: {}", root.display()),
        None => {
            println!("Steam: not found. Set it with: gitvmf config user set steam.path <folder>")
        }
    }
    for library in &environment.libraries {
        println!("  library {}", library.display());
    }

    println!();
    if environment.games.is_empty() {
        println!(
            "Games: none found. If a game is installed, set its folder with:\n  gitvmf config user set games.<id>.game_dir <folder>"
        );
    }
    for game in &environment.games {
        println!("{} ({})", game.id, game.name);
        match &game.game_dir {
            Some(dir) if game.is_installed() => println!("  {:<9} {}", "folder", dir.display()),
            Some(dir) => println!(
                "  {:<9} {} (no gameinfo.txt there)",
                "folder",
                dir.display()
            ),
            None => println!("  {:<9} not found", "folder"),
        }
        for tool in Tool::ALL {
            let Some(location) = game.tools.get(&tool) else {
                if tool != Tool::HammerPlusPlus {
                    println!("  {:<9} not found", tool.name());
                }
                continue;
            };
            let mut notes = Vec::new();
            if location.origin == Origin::Configured {
                notes.push("set in user.toml");
            }
            if !location.exists {
                notes.push("file not found");
            }
            if game
                .editor()
                .is_some_and(|editor| editor.path == location.path)
                && matches!(tool, Tool::Hammer | Tool::HammerPlusPlus)
            {
                notes.push("editor");
            }
            let notes = if notes.is_empty() {
                String::new()
            } else {
                format!(" ({})", notes.join(", "))
            };
            println!("  {:<9} {}{notes}", tool.name(), location.path.display());
        }
    }
    print_issues(&view.issues);
    Ok(())
}

#[derive(Debug, Serialize)]
struct ProjectView<'a> {
    config_file: &'a PathBuf,
    settings: &'a ProjectConfig,
    issues: Vec<ConfigIssue>,
}

fn show_project(path: &Path, json: bool) -> Result<()> {
    let config = ProjectConfig::load(path)?;
    let view = ProjectView {
        config_file: &path.to_path_buf(),
        settings: &config,
        issues: config.validate(),
    };
    if json {
        return crate::print_json(&view);
    }
    let project = &config.project;
    println!("Project settings: {}", path.display());
    println!("  title   {}", project.title);
    println!("  game    {}", project.game);
    if project.maps.is_empty() {
        println!("  maps    none");
    } else {
        println!("  maps    {}", project.maps.join(", "));
    }
    let assets = &config.assets;
    let mode = serde_json::to_value(assets.mode)?;
    println!(
        "  assets  {}, stock content {}",
        mode.as_str().unwrap_or("?"),
        if assets.ignore_stock {
            "ignored"
        } else {
            "tracked"
        }
    );
    if let Some(url) = &assets.lfs_url {
        println!("  lfs_url {url}");
    }
    if !config.compile.is_empty() {
        println!("  compile profiles:");
        for (name, profile) in &config.compile {
            let mut parts = Vec::new();
            for (tool, options) in [
                ("vbsp", &profile.vbsp),
                ("vvis", &profile.vvis),
                ("vrad", &profile.vrad),
            ] {
                if let Some(options) = options {
                    parts.push(format!("{tool} {options}"));
                }
            }
            if profile.pack {
                parts.push("pack".into());
            }
            if profile.cubemaps {
                parts.push("cubemaps".into());
            }
            println!("    {name:<8} {}", parts.join(" | "));
        }
    }
    print_issues(&view.issues);
    Ok(())
}

fn print_issues(issues: &[ConfigIssue]) {
    if issues.is_empty() {
        return;
    }
    println!();
    for issue in issues {
        let label = match issue.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        println!("{label}: {issue}");
    }
}
