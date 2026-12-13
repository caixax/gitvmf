//! `gitvmf assets`

use std::path::Path;

use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use gitvmf_core::Session;
use gitvmf_core::assets::{AssetEntry, AssetStatus};
use gitvmf_core::project::{AssetCheck, Project};

use crate::output::{ADDED, BOLD, DIM, REMOVED, paint, print_notices};

#[derive(Debug, Args)]
pub struct AssetsArgs {
    #[command(subcommand)]
    action: Option<AssetsAction>,
}

#[derive(Debug, Subcommand)]
enum AssetsAction {
    /// Find every asset the maps need and write gitvmf.lock.
    Scan {
        /// Print every asset as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Check that every asset is there and gitvmf.lock is current (the
    /// default). Fails when something is missing or out of date.
    Check {
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Download the custom assets stored on the server (lfs mode), then
    /// check them.
    Pull {
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
}

pub fn run(session: &Session, dir: &Path, args: AssetsArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    match args.action.unwrap_or(AssetsAction::Check { json: false }) {
        AssetsAction::Scan { json } => scan(session, &project, json),
        AssetsAction::Check { json } => check(session, &project, json),
        AssetsAction::Pull { json } => {
            let result = project.pull_assets(session)?;
            if !json {
                anstream::println!("Downloaded the assets stored with Git LFS.");
            }
            report(&project, &result, json)
        }
    }
}

fn game_warning(project: &Project) {
    anstream::eprintln!(
        "warning: the game \"{}\" was not found on this computer, so assets that are not in the project cannot be told apart as stock or missing",
        project.config().project.game
    );
}

fn scan(session: &Session, project: &Project, json: bool) -> Result<()> {
    let scan = project.scan_assets(session)?;
    let written = project.write_lock(&scan)?;
    if json {
        return crate::print_json(&scan);
    }
    anstream::println!(
        "{} assets: {} custom, {} stock, {} missing{}.",
        scan.assets.len(),
        scan.count(AssetStatus::Custom),
        scan.count(AssetStatus::Stock),
        scan.count(AssetStatus::Missing),
        match scan.count(AssetStatus::Unknown) {
            0 => String::new(),
            unknown => format!(", {unknown} unknown"),
        }
    );
    if written {
        anstream::println!("Wrote gitvmf.lock; it is part of the next save.");
    } else {
        anstream::println!("gitvmf.lock is up to date.");
    }
    let missing: Vec<&AssetEntry> = scan
        .assets
        .iter()
        .filter(|asset| asset.status == AssetStatus::Missing)
        .collect();
    if !missing.is_empty() {
        anstream::println!();
        anstream::println!("{}", paint(BOLD, "Missing"));
        for asset in missing {
            anstream::println!(
                "  {}  {}",
                paint(REMOVED, &asset.path),
                paint(DIM, &format!("needed by {}", asset.used_by.join(", ")))
            );
        }
    }
    if !scan.game_found {
        game_warning(project);
    }
    Ok(())
}

fn check(session: &Session, project: &Project, json: bool) -> Result<()> {
    let check = project.check_assets(session)?;
    report(project, &check, json)
}

fn report(project: &Project, check: &AssetCheck, json: bool) -> Result<()> {
    if json {
        crate::print_json(&check)?;
    } else {
        let groups = [
            ("Missing", &check.missing, REMOVED),
            (
                "Changed since gitvmf.lock was written",
                &check.changed,
                REMOVED,
            ),
            ("Not in gitvmf.lock yet", &check.unlisted, REMOVED),
            ("In gitvmf.lock but no longer needed", &check.unused, DIM),
        ];
        for (title, paths, style) in groups {
            if paths.is_empty() {
                continue;
            }
            anstream::println!("{} ({})", paint(BOLD, title), paths.len());
            for path in paths.iter() {
                anstream::println!("  {}", paint(style, path));
            }
        }
        if check.is_ok() {
            anstream::println!(
                "{}",
                paint(
                    ADDED,
                    "All assets are in place and gitvmf.lock is up to date."
                )
            );
        } else if !check.changed.is_empty() || !check.unlisted.is_empty() {
            anstream::println!("Update gitvmf.lock with: gitvmf assets scan");
        }
        if !check.game_found {
            game_warning(project);
        }
    }
    if !check.is_ok() {
        bail!("some assets are missing or gitvmf.lock is out of date");
    }
    Ok(())
}
