//! `gitvmf status`

use std::path::Path;

use anyhow::Result;
use clap::Args;
use gitvmf_core::Session;
use gitvmf_core::config::Severity;
use gitvmf_core::project::{ChangeKind, FileCategory, Project, ProjectStatus};

#[derive(Debug, Args)]
pub struct StatusArgs {
    /// Print the status as JSON.
    #[arg(long)]
    json: bool,
}

pub fn run(session: &Session, dir: &Path, args: StatusArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    crate::output::print_notices(project.notices());
    let status = project.status(session)?;
    if args.json {
        return crate::print_json(&status);
    }
    print_status(&status);
    Ok(())
}

fn print_status(status: &ProjectStatus) {
    let branch = status.branch.as_deref().map_or_else(
        || "no branch".to_owned(),
        |branch| format!("branch {branch}"),
    );
    match &status.saved_version {
        Some(version) => println!(
            "Project \"{}\" for {}, {branch}, last saved version {version}",
            status.title, status.game
        ),
        None => println!(
            "Project \"{}\" for {}, {branch}, nothing saved yet",
            status.title, status.game
        ),
    }

    if status.is_clean() {
        println!("\nEverything is saved.");
    } else {
        println!("\nNot saved yet:");
        for (category, heading) in [
            (FileCategory::Map, "Maps"),
            (FileCategory::Asset, "Assets"),
            (FileCategory::Project, "Project files"),
            (FileCategory::Other, "Other files"),
        ] {
            let changes: Vec<_> = status
                .changes
                .iter()
                .filter(|change| change.category == category)
                .collect();
            if changes.is_empty() {
                continue;
            }
            println!("  {heading}:");
            for change in changes {
                let kind = match change.kind {
                    ChangeKind::Added => "new",
                    ChangeKind::Modified => "modified",
                    ChangeKind::Deleted => "deleted",
                    ChangeKind::Renamed => "renamed",
                    ChangeKind::Conflicted => "conflict",
                };
                match &change.from {
                    Some(from) => println!("    {kind:<9} {} (was {from})", change.path),
                    None => println!("    {kind:<9} {}", change.path),
                }
            }
        }
    }

    if !status.issues.is_empty() {
        println!();
        for issue in &status.issues {
            let label = match issue.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            println!("{label}: {}", issue.message);
        }
    }
}
