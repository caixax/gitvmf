//! `gitvmf branch` and `gitvmf tag`.

use std::path::Path;

use anyhow::Result;
use clap::{Args, Subcommand};
use gitvmf_core::Session;
use gitvmf_core::project::{MergeSummary, Project};

use crate::output::{ADDED, DIM, MODIFIED, paint, print_notices};

fn open(session: &Session, dir: &Path) -> Result<Project> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    Ok(project)
}

#[derive(Debug, Args)]
pub struct BranchArgs {
    #[command(subcommand)]
    action: Option<BranchAction>,

    /// Print the branches as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Subcommand)]
enum BranchAction {
    /// List the branches (the default).
    List,
    /// Start a branch, a separate line of versions to work on.
    New {
        /// Branch name, such as lights or feature/new-spawn.
        name: String,
        /// Start from this version (default: the last saved version).
        #[arg(long, value_name = "VERSION")]
        from: Option<String>,
        /// Switch to the new branch right away.
        #[arg(long)]
        switch: bool,
    },
    /// Switch to a branch: its versions of the files are written to disk.
    Switch {
        /// Branch name.
        name: String,
    },
    /// Delete a branch.
    Delete {
        /// Branch name.
        name: String,
        /// Delete it even if its versions are on no other branch.
        #[arg(long)]
        force: bool,
    },
}

pub fn branch(session: &Session, dir: &Path, args: BranchArgs) -> Result<()> {
    let project = open(session, dir)?;
    match args.action.unwrap_or(BranchAction::List) {
        BranchAction::List => {
            let branches = project.branches()?;
            if args.json {
                return crate::print_json(&branches);
            }
            let width = branches
                .iter()
                .map(|branch| branch.name.len())
                .max()
                .unwrap_or(0);
            for branch in &branches {
                let marker = if branch.current {
                    paint(ADDED, "*")
                } else {
                    " ".to_owned()
                };
                let name = format!("{:<width$}", branch.name);
                let name = if branch.current {
                    paint(ADDED, &name)
                } else {
                    name
                };
                match &branch.version {
                    Some(version) => anstream::println!(
                        "{marker} {name}  {}  {}  {}",
                        paint(MODIFIED, version),
                        paint(DIM, &branch.date),
                        branch.summary
                    ),
                    None => {
                        anstream::println!("{marker} {name}  {}", paint(DIM, "nothing saved yet"))
                    }
                }
            }
        }
        BranchAction::New { name, from, switch } => {
            let branch = project.create_branch(&name, from.as_deref())?;
            anstream::println!(
                "Created branch {} at version {}.",
                branch.name,
                branch.version.as_deref().unwrap_or("?")
            );
            if switch {
                let report = project.switch_branch(&name)?;
                anstream::println!("Switched to branch {}.", report.branch);
            }
        }
        BranchAction::Switch { name } => {
            let report = project.switch_branch(&name)?;
            if report.unchanged {
                anstream::println!("Already on branch {}.", report.branch);
            } else {
                anstream::println!(
                    "Switched to branch {}, last saved version {}: {}",
                    report.branch,
                    report.version.as_deref().unwrap_or("none"),
                    report.summary
                );
            }
        }
        BranchAction::Delete { name, force } => {
            project.delete_branch(&name, force)?;
            anstream::println!("Deleted branch {name}.");
        }
    }
    Ok(())
}

#[derive(Debug, Args)]
pub struct TagArgs {
    #[command(subcommand)]
    action: Option<TagAction>,

    /// Print the tags as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Subcommand)]
enum TagAction {
    /// List the tags, newest first (the default).
    List,
    /// Name a version, such as v1.0 for a release.
    New {
        /// Tag name.
        name: String,
        /// The version to name (default: the last saved version).
        version: Option<String>,
        /// Why this version is named (default: the tag name).
        #[arg(short, long)]
        message: Option<String>,
    },
    /// Delete a tag. The version itself is kept.
    Delete {
        /// Tag name.
        name: String,
    },
}

pub fn tag(session: &Session, dir: &Path, args: TagArgs) -> Result<()> {
    let project = open(session, dir)?;
    match args.action.unwrap_or(TagAction::List) {
        TagAction::List => {
            let tags = project.tags()?;
            if args.json {
                return crate::print_json(&tags);
            }
            if tags.is_empty() {
                anstream::println!("No tags yet. Name a version with: gitvmf tag new <name>");
            }
            let width = tags.iter().map(|tag| tag.name.len()).max().unwrap_or(0);
            for tag in &tags {
                anstream::println!(
                    "{:<width$}  {}  {}  {}",
                    tag.name,
                    paint(MODIFIED, &tag.version),
                    paint(DIM, &tag.date),
                    tag.message
                );
            }
        }
        TagAction::New {
            name,
            version,
            message,
        } => {
            let tag = project.create_tag(session, &name, version.as_deref(), message.as_deref())?;
            anstream::println!("Tagged version {} as {}.", tag.version, tag.name);
        }
        TagAction::Delete { name } => {
            project.delete_tag(&name)?;
            anstream::println!("Deleted tag {name}.");
        }
    }
    Ok(())
}

#[derive(Debug, Args)]
pub struct MergeArgs {
    /// The branch to merge into the current one.
    #[arg(required_unless_present = "abort")]
    branch: Option<String>,

    /// Abandon an open merge and put the files back as they were.
    #[arg(long, conflicts_with = "branch")]
    abort: bool,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn merge(session: &Session, dir: &Path, args: MergeArgs) -> Result<()> {
    let project = open(session, dir)?;
    if args.abort {
        project.abort_merge()?;
        anstream::println!("The merge was abandoned; the files are back as they were.");
        return Ok(());
    }
    let branch = args.branch.unwrap_or_default();
    let summary = project.merge(session, &branch)?;
    if args.json {
        crate::print_json(&summary)?;
    } else if summary.up_to_date {
        anstream::println!("Nothing to merge: {branch} has no versions this branch lacks.");
    } else {
        print_merge(&summary);
    }
    finish_merge(&summary)
}

/// Prints what a merge did to each map, and how it ended.
pub fn print_merge(summary: &MergeSummary) {
    let branch = &summary.branch;
    {
        for map in &summary.maps {
            let report = &map.report;
            anstream::println!(
                "{}: {} changes taken, {} renumbered, {} conflicts",
                map.path,
                report.taken,
                report.renumbered.len(),
                report.conflicts.len()
            );
            for renumbered in &report.renumbered {
                anstream::println!(
                    "  {}",
                    paint(
                        DIM,
                        &format!(
                            "{} got id {} (it was {})",
                            renumbered.object, renumbered.to, renumbered.from
                        )
                    )
                );
            }
            for conflict in &report.conflicts {
                anstream::println!(
                    "  {}",
                    paint(
                        crate::output::REMOVED,
                        &format!("conflict: {}", conflict.object)
                    )
                );
            }
        }
        match &summary.version {
            Some(version) => {
                anstream::println!("{} {branch} as version {version}.", paint(ADDED, "Merged"))
            }
            None => {
                anstream::println!();
                anstream::println!(
                    "These files have conflicts: {}",
                    summary.conflicts.join(", ")
                );
                anstream::println!(
                    "Open the maps in Hammer: both versions of each conflicting object are there, in the visgroups gitvmf_conflict_ours and gitvmf_conflict_theirs. Keep one of each (and take them out of those visgroups), then run gitvmf save. To give up, run gitvmf merge --abort."
                );
            }
        }
    }
}

/// Fails when the merge waits for decisions, so the exit code says so.
pub fn finish_merge(summary: &MergeSummary) -> Result<()> {
    if summary.version.is_none() && !summary.up_to_date {
        anyhow::bail!("the merge needs your decisions before it can be saved");
    }
    Ok(())
}
