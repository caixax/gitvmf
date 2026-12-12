//! `gitvmf save`, `log`, `show` and `diff`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Args;
use gitvmf_core::project::{Project, VersionDiff};
use gitvmf_core::{Commit, Session};

use serde::Serialize;

use crate::output::{BOLD, DIM, MODIFIED, paint, print_notices, print_version_diff};

fn open(session: &Session, dir: &Path) -> Result<Project> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    Ok(project)
}

#[derive(Debug, Args)]
pub struct SaveArgs {
    /// Describe the changes. Without it, gitvmf writes a description from
    /// the changes, such as "cave.vmf: 2 solids changed".
    #[arg(short, long)]
    message: Option<String>,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn save(session: &Session, dir: &Path, args: SaveArgs) -> Result<()> {
    let project = open(session, dir)?;
    let report = project.save(session, args.message.as_deref())?;
    if args.json {
        return crate::print_json(&report);
    }
    let summary = report.message.lines().next().unwrap_or_default();
    anstream::println!(
        "Saved version {}: {summary}",
        paint(MODIFIED, &report.revision)
    );
    for file in &report.files {
        anstream::println!("  {file}");
    }
    match report.assets_left_out {
        0 => {}
        1 => anstream::println!(
            "{}",
            paint(
                DIM,
                "1 changed asset file stays on this computer (assets.mode is local)."
            )
        ),
        count => anstream::println!(
            "{}",
            paint(
                DIM,
                &format!(
                    "{count} changed asset files stay on this computer (assets.mode is local)."
                )
            )
        ),
    }
    Ok(())
}

#[derive(Debug, Args)]
pub struct LogArgs {
    /// Only versions that changed this file.
    file: Option<String>,

    /// Show at most this many versions.
    #[arg(short = 'n', long = "limit", value_name = "COUNT")]
    limit: Option<usize>,

    /// Print the versions as JSON.
    #[arg(long)]
    json: bool,
}

/// A version in JSON form.
#[derive(Debug, Serialize)]
struct VersionView<'a> {
    id: &'a str,
    short: &'a str,
    parents: Vec<&'a str>,
    author: &'a str,
    email: &'a str,
    date: &'a str,
    timestamp: i64,
    summary: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    body: &'a str,
}

impl<'a> From<&'a Commit> for VersionView<'a> {
    fn from(commit: &'a Commit) -> Self {
        VersionView {
            id: commit.revision.as_str(),
            short: commit.revision.short(),
            parents: commit
                .parents
                .iter()
                .map(|parent| parent.as_str())
                .collect(),
            author: &commit.author.name,
            email: &commit.author.email,
            date: &commit.date,
            timestamp: commit.timestamp,
            summary: &commit.summary,
            body: &commit.body,
        }
    }
}

pub fn log(session: &Session, dir: &Path, args: LogArgs) -> Result<()> {
    let project = open(session, dir)?;
    let file = args.file.map(|file| file.replace('\\', "/"));
    let commits = project.log(args.limit, file.as_deref())?;
    if args.json {
        let views: Vec<VersionView<'_>> = commits.iter().map(VersionView::from).collect();
        return crate::print_json(&views);
    }
    if commits.is_empty() {
        anstream::println!("No saved versions yet.");
    }
    for commit in &commits {
        anstream::println!(
            "{}  {}  {}  {}",
            paint(MODIFIED, commit.revision.short()),
            paint(DIM, &commit.date),
            commit.author.name,
            commit.summary
        );
    }
    Ok(())
}

#[derive(Debug, Args)]
pub struct ShowArgs {
    /// The version: an id from `gitvmf log`, a branch or tag, or a name
    /// such as HEAD~1 (default: the last saved version).
    #[arg(default_value = "HEAD")]
    version: String,

    /// Print the version and its changes as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Serialize)]
struct ShowView<'a> {
    version: VersionView<'a>,
    changes: &'a VersionDiff,
}

pub fn show(session: &Session, dir: &Path, args: ShowArgs) -> Result<()> {
    let project = open(session, dir)?;
    let (commit, diff) = project.show(&args.version)?;
    if args.json {
        return crate::print_json(&ShowView {
            version: VersionView::from(&commit),
            changes: &diff,
        });
    }
    anstream::println!(
        "{} {}",
        paint(BOLD, "Version"),
        paint(MODIFIED, commit.revision.as_str())
    );
    anstream::println!("Author: {} <{}>", commit.author.name, commit.author.email);
    anstream::println!("Date:   {}", commit.date);
    anstream::println!();
    anstream::println!("    {}", commit.summary);
    for line in commit.body.lines() {
        anstream::println!("    {line}");
    }
    anstream::println!();
    print_version_diff(&diff);
    Ok(())
}

#[derive(Debug, Args)]
pub struct DiffArgs {
    /// Compare from this version (default: the last saved version).
    from: Option<String>,

    /// Compare to this version (default: the files on disk).
    to: Option<String>,

    /// Print the differences as JSON.
    #[arg(long)]
    json: bool,

    /// Write a map that opens in Hammer with the changes in visgroups.
    #[arg(long, value_name = "FILE")]
    vmf: Option<PathBuf>,

    /// The map to write with --vmf when several changed.
    #[arg(long, value_name = "PATH", requires = "vmf")]
    map: Option<String>,
}

pub fn diff(session: &Session, dir: &Path, args: DiffArgs) -> Result<()> {
    let project = open(session, dir)?;
    if let Some(output) = args.vmf {
        let (map, visual) = project.visual_diff(
            args.from.as_deref(),
            args.to.as_deref(),
            args.map.as_deref(),
        )?;
        let output = std::path::absolute(dir.join(&output)).unwrap_or(output);
        let bytes = visual
            .to_bytes()
            .with_context(|| format!("cannot write the visual diff of {map}"))?;
        std::fs::write(&output, bytes)
            .with_context(|| format!("cannot write {}", output.display()))?;
        anstream::println!("Wrote the visual diff of {map} to {}.", output.display());
        anstream::println!(
            "Open it in Hammer: added, changed and removed objects are in the visgroups gitvmf_added, gitvmf_modified and gitvmf_removed."
        );
        return Ok(());
    }
    let diff = project.compare(args.from.as_deref(), args.to.as_deref())?;
    if args.json {
        return crate::print_json(&diff);
    }
    print_version_diff(&diff);
    Ok(())
}
