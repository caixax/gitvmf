//! `gitvmf update` and the offer to update before other commands.

use std::io::{BufRead, IsTerminal, Write};

use anyhow::{Context, Result};
use clap::Args;
use gitvmf_core::Session;
use gitvmf_core::update::{ReleaseManifest, Updater, install, remove_leftovers};

use crate::output::{ADDED, DIM, paint};

/// The version of this program.
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Set for a command started again by the new version after an update.
const UPDATED_ENV: &str = "GITVMF_UPDATED";

#[derive(Debug, Args)]
pub struct UpdateArgs {
    /// Only say whether a new version exists.
    #[arg(long)]
    check: bool,
}

fn updater(session: &Session) -> Updater {
    Updater::new(&session.user().updates, session.user_config_path())
}

pub fn run(session: &Session, args: UpdateArgs) -> Result<()> {
    let updater = updater(session);
    let latest = updater.latest(20)?;
    let Some(manifest) = latest.into_new(CURRENT) else {
        anstream::println!("You have the latest version of gitvmf ({CURRENT}).");
        return Ok(());
    };
    if args.check {
        anstream::println!(
            "gitvmf {} is available (you have {CURRENT}). Install it with: gitvmf update",
            manifest.version
        );
        return Ok(());
    }
    let exe = std::env::current_exe().context("cannot find this program")?;
    anstream::println!("Downloading gitvmf {}...", manifest.version);
    install(&manifest, "cli", &exe)?;
    anstream::println!(
        "{} gitvmf to {}.",
        paint(ADDED, "Updated"),
        manifest.version
    );
    if let Some(notes) = &manifest.notes {
        anstream::println!("{}", paint(DIM, &format!("What is new: {notes}")));
    }
    Ok(())
}

/// Before a command run by a person at a terminal: removes what an earlier
/// update left behind and, when a check finds a new version, asks whether
/// to install it. After an update the command runs again with the new
/// version and this process ends with its exit code.
pub fn offer(session: &Session) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    remove_leftovers(&exe);
    let interactive = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    if !interactive || std::env::var_os(UPDATED_ENV).is_some() {
        return;
    }
    let manifest = match updater(session).automatic_check(CURRENT) {
        Ok(Some(manifest)) => manifest,
        Ok(None) => return,
        Err(error) => {
            tracing::debug!(%error, "update check failed");
            return;
        }
    };
    if !ask(&manifest) {
        anstream::eprintln!(
            "{}",
            paint(DIM, "Not now. Update any time with: gitvmf update")
        );
        return;
    }
    anstream::eprintln!("Downloading gitvmf {}...", manifest.version);
    if let Err(error) = install(&manifest, "cli", &exe) {
        anstream::eprintln!("The update failed: {error}. Going on with version {CURRENT}.");
        return;
    }
    anstream::eprintln!(
        "{} gitvmf to {}. Running your command again with it...",
        paint(ADDED, "Updated"),
        manifest.version
    );
    let status = std::process::Command::new(&exe)
        .args(std::env::args_os().skip(1))
        .env(UPDATED_ENV, "1")
        .status();
    match status {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => {
            anstream::eprintln!("Cannot start the new version ({error}): run your command again.");
            std::process::exit(1);
        }
    }
}

fn ask(manifest: &ReleaseManifest) -> bool {
    anstream::eprint!(
        "A new version of gitvmf is available: {} (you have {CURRENT}). Update now? [Y/n] ",
        manifest.version
    );
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    if std::io::stdin().lock().read_line(&mut answer).is_err() {
        return false;
    }
    matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "" | "y" | "yes"
    )
}
