//! `gitvmf remote`, `gitvmf push`, `gitvmf pull` and `gitvmf clone`.

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{Args, Subcommand};
use gitvmf_core::Session;
use gitvmf_core::project::{Project, folder_for};

use crate::output::{ADDED, DIM, paint, print_notices};
use crate::refs::{finish_merge, print_merge};

#[derive(Debug, Args)]
pub struct RemoteArgs {
    #[command(subcommand)]
    action: Option<RemoteAction>,
}

#[derive(Debug, Subcommand)]
enum RemoteAction {
    /// List the remotes (the default).
    List {
        /// Print the remotes as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Add a remote: the address of an empty project on GitHub, Forgejo,
    /// Gitea or any git server.
    Add {
        /// The address, as the server shows it (HTTPS or SSH).
        url: String,
        /// The name of the remote.
        #[arg(long, default_value = "origin")]
        name: String,
    },
    /// Remove a remote. The server keeps its copy.
    Remove {
        /// The name of the remote.
        name: String,
    },
}

pub fn remote(session: &Session, dir: &Path, args: RemoteArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    match args.action.unwrap_or(RemoteAction::List { json: false }) {
        RemoteAction::List { json } => {
            let remotes = project.remotes()?;
            if json {
                return crate::print_json(&remotes);
            }
            if remotes.is_empty() {
                anstream::println!("No remotes yet. Add one with: gitvmf remote add <address>");
            }
            for remote in remotes {
                anstream::println!("{}  {}", remote.name, paint(DIM, &remote.url));
            }
        }
        RemoteAction::Add { url, name } => {
            project.add_remote(&name, &url)?;
            anstream::println!("Added the remote {name}. Send your versions with: gitvmf push");
        }
        RemoteAction::Remove { name } => {
            project.remove_remote(&name)?;
            anstream::println!("Removed the remote {name}.");
        }
    }
    Ok(())
}

#[derive(Debug, Args)]
pub struct PushArgs {
    /// The remote to send to (default: the one used last, or origin).
    #[arg(long)]
    remote: Option<String>,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn push(session: &Session, dir: &Path, args: PushArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    let report = project.push(args.remote.as_deref())?;
    if args.json {
        return crate::print_json(&report);
    }
    if report.sent {
        anstream::println!(
            "{} {} to {}.",
            paint(ADDED, "Sent"),
            report.branch,
            report.remote
        );
    } else {
        anstream::println!(
            "{} already has every version of {}.",
            report.remote,
            report.branch
        );
    }
    if !report.unsaved.is_empty() {
        anstream::println!(
            "{}",
            paint(
                DIM,
                &format!(
                    "Not sent, because they are not saved: {}",
                    report.unsaved.join(", ")
                )
            )
        );
    }
    if report.assets_stay_local {
        anstream::println!(
            "{}",
            paint(
                DIM,
                "Custom assets stay on this computer in local asset mode; others get them from you (gitvmf export includes them)."
            )
        );
    }
    Ok(())
}

#[derive(Debug, Args)]
pub struct PullArgs {
    /// The remote to take versions from (default: the one used last, or
    /// origin).
    #[arg(long)]
    remote: Option<String>,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn pull(session: &Session, dir: &Path, args: PullArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    let summary = project.pull(session, args.remote.as_deref())?;
    if args.json {
        crate::print_json(&summary)?;
    } else if summary.up_to_date {
        anstream::println!("Already up to date with {}.", summary.branch);
    } else {
        print_merge(&summary);
    }
    finish_merge(&summary)
}

#[derive(Debug, Args)]
pub struct CloneArgs {
    /// The address of the project (HTTPS or SSH, or a folder).
    url: String,

    /// The folder to create (default: the last part of the address).
    folder: Option<PathBuf>,
}

pub fn clone(session: &Session, dir: &Path, args: CloneArgs) -> Result<()> {
    let folder = args
        .folder
        .unwrap_or_else(|| PathBuf::from(folder_for(&args.url)));
    let target = dir.join(folder);
    let project = Project::clone_from(session, &args.url, &target)?;
    print_notices(project.notices());
    anstream::println!(
        "{} {} into {}.",
        paint(ADDED, "Copied"),
        project.config().project.title,
        target.display()
    );
    if let Ok(check) = project.check_assets(session)
        && !check.missing.is_empty()
    {
        anstream::println!(
            "{} custom assets the maps need are not on this computer; see them with: gitvmf assets check",
            check.missing.len()
        );
    }
    Ok(())
}
