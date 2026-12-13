//! The `gitvmf` command line tool.

mod assets;
mod blame;
mod compile;
mod config;
mod filter;
mod history;
mod init;
mod output;
mod refs;
mod remote;
mod snapshot;
mod status;
mod update;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use gitvmf_core::Session;
use gitvmf_core::project::setup::driver_program;
use tracing_subscriber::EnvFilter;

/// Version control for Source engine map projects made with Hammer.
#[derive(Debug, Parser)]
#[command(name = "gitvmf", bin_name = "gitvmf", version)]
struct Cli {
    /// Run as if gitvmf was started in this folder.
    #[arg(short = 'C', value_name = "FOLDER", global = true)]
    directory: Option<PathBuf>,

    /// Print detailed diagnostic output.
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a project in a folder, or turn a folder with maps into one.
    Init(init::InitArgs),
    /// Show what changed since the last saved version.
    Status(status::StatusArgs),
    /// Save the changed files as a new version.
    #[command(visible_alias = "commit")]
    Save(history::SaveArgs),
    /// List the saved versions.
    Log(history::LogArgs),
    /// Show a saved version and what it changed.
    Show(history::ShowArgs),
    /// Show what changed, object by object, between versions or since the
    /// last save.
    Diff(history::DiffArgs),
    /// Find the materials, models and sounds the maps need, and check them.
    Assets(assets::AssetsArgs),
    /// Compile the maps with vbsp, vvis and vrad.
    Compile(compile::CompileArgs),
    /// Compile, record the changes and tag a version, then write a release archive.
    Release(compile::ReleaseArgs),
    /// Show who created and changed a solid or entity, and when.
    Blame(blame::BlameArgs),
    /// List, create, switch and delete branches.
    Branch(refs::BranchArgs),
    /// List, create and delete tags (names for versions).
    Tag(refs::TagArgs),
    /// Merge another branch into the current one, object by object.
    Merge(refs::MergeArgs),
    /// Install the latest version of gitvmf.
    Update(update::UpdateArgs),
    /// List, add and remove remotes (servers that keep a copy of the project).
    Remote(remote::RemoteArgs),
    /// Send the saved versions of the current branch to a remote.
    Push(remote::PushArgs),
    /// Take the new versions from a remote and merge them, object by object.
    Pull(remote::PullArgs),
    /// Copy a project from a server and prepare it.
    Clone(remote::CloneArgs),
    /// Zip the project at a version for someone who works without history.
    Export(snapshot::ExportArgs),
    /// Pack the changes made since the base version into a .gvsnap file.
    Snapshot(snapshot::SnapshotArgs),
    /// Merge a .gvsnap snapshot into the project.
    Import(snapshot::ImportArgs),
    /// Show or change user and project settings.
    Config(config::ConfigArgs),
    /// Commands git runs for gitvmf projects.
    #[command(hide = true)]
    Filter(filter::FilterArgs),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_tracing(cli.verbose);
    tracing::debug!(version = env!("CARGO_PKG_VERSION"), "starting gitvmf");
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let cwd = std::env::current_dir().context("cannot read the current folder")?;
    let dir = match cli.directory {
        Some(dir) => std::path::absolute(cwd.join(&dir))
            .with_context(|| format!("cannot use the folder {}", dir.display()))?,
        None => cwd,
    };
    let mut session = Session::load()?;
    // Sign-in prompts only for a person at a terminal, never for the commands
    // git runs itself.
    let interactive = !matches!(cli.command, Command::Filter(_))
        && std::io::IsTerminal::is_terminal(&std::io::stdin());
    session = session.with_prompts(interactive);
    if !matches!(cli.command, Command::Filter(_) | Command::Update(_)) {
        update::offer(&session);
    }
    if let Ok(executable) = std::env::current_exe() {
        session = session.with_driver_program(driver_program(&executable));
    }
    match cli.command {
        Command::Init(args) => init::run(&session, &dir, args),
        Command::Status(args) => status::run(&session, &dir, args),
        Command::Save(args) => history::save(&session, &dir, args),
        Command::Log(args) => history::log(&session, &dir, args),
        Command::Show(args) => history::show(&session, &dir, args),
        Command::Diff(args) => history::diff(&session, &dir, args),
        Command::Assets(args) => assets::run(&session, &dir, args),
        Command::Compile(args) => compile::compile(&session, &dir, args),
        Command::Release(args) => compile::release(&session, &dir, args),
        Command::Blame(args) => blame::run(&session, &dir, args),
        Command::Branch(args) => refs::branch(&session, &dir, args),
        Command::Tag(args) => refs::tag(&session, &dir, args),
        Command::Merge(args) => refs::merge(&session, &dir, args),
        Command::Update(args) => update::run(&session, args),
        Command::Remote(args) => remote::remote(&session, &dir, args),
        Command::Push(args) => remote::push(&session, &dir, args),
        Command::Pull(args) => remote::pull(&session, &dir, args),
        Command::Clone(args) => remote::clone(&session, &dir, args),
        Command::Export(args) => snapshot::export(&session, &dir, args),
        Command::Snapshot(args) => snapshot::snapshot(&session, &dir, args),
        Command::Import(args) => snapshot::import(&session, &dir, args),
        Command::Filter(args) => filter::run(&session, &dir, args),
        Command::Config(args) => config::run(&session, &dir, args),
    }
}

/// Prints a value as pretty JSON.
fn print_json(value: &impl serde::Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

/// Sends diagnostics to stderr so they never mix with command output.
///
/// Only warnings are shown by default and `--verbose` enables debug output.
/// The `GITVMF_LOG` environment variable, using `tracing` filter syntax,
/// overrides both.
fn init_tracing(verbose: bool) {
    let default_level = if verbose { "debug" } else { "warn" };
    let filter =
        EnvFilter::try_from_env("GITVMF_LOG").unwrap_or_else(|_| EnvFilter::new(default_level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .init();
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
