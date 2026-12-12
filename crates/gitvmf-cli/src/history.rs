//! `gitvmf save`, `log`, `show` and `diff`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Args;
use gitvmf_core::project::{ChangeKind, FileCategory, Project, VersionDiff};
use gitvmf_core::{Commit, Session};

use serde::Serialize;

use crate::output::{ADDED, BOLD, DIM, MODIFIED, paint, print_notices, print_version_diff};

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

    /// Also show what each version changed, file by file.
    #[arg(long)]
    changes: bool,

    /// Print the versions as JSON.
    #[arg(long)]
    json: bool,
}

/// A changed file of a version, in JSON form.
#[derive(Debug, Serialize)]
struct FileView {
    path: String,
    kind: ChangeKind,
    category: FileCategory,
    description: String,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    labels: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changes: Option<Vec<FileView>>,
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
            labels: Vec::new(),
            changes: None,
        }
    }
}

/// A date as people say it: "5 minutes ago", "yesterday", or the date
/// itself when it is more than a week old.
pub fn when(timestamp: i64, date: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
        });
    let seconds = now - timestamp;
    let plural = |count: i64, unit: &str| {
        if count == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{count} {unit}s ago")
        }
    };
    match seconds {
        ..60 => "just now".to_owned(),
        60..3_600 => plural(seconds / 60, "minute"),
        3_600..86_400 => plural(seconds / 3_600, "hour"),
        86_400..172_800 => "yesterday".to_owned(),
        172_800..604_800 => plural(seconds / 86_400, "day"),
        _ => date.split(' ').next().unwrap_or(date).to_owned(),
    }
}

pub fn log(session: &Session, dir: &Path, args: LogArgs) -> Result<()> {
    let project = open(session, dir)?;
    let file = args.file.map(|file| file.replace('\\', "/"));
    let commits = project.log(args.limit, file.as_deref())?;
    let labels = project.labels()?;
    let mut views: Vec<VersionView<'_>> = Vec::new();
    for commit in &commits {
        let mut view = VersionView::from(commit);
        view.labels = labels
            .get(commit.revision.as_str())
            .cloned()
            .unwrap_or_default();
        if args.changes {
            let (_, diff) = project.show(commit.revision.as_str())?;
            view.changes = Some(
                diff.files
                    .iter()
                    .map(|file| FileView {
                        path: file.path.clone(),
                        kind: file.kind,
                        category: file.category,
                        description: file.describe(),
                    })
                    .collect(),
            );
        }
        views.push(view);
    }
    if args.json {
        return crate::print_json(&views);
    }
    if views.is_empty() {
        anstream::println!("No saved versions yet.");
    }
    let times: Vec<String> = views
        .iter()
        .map(|view| when(view.timestamp, view.date))
        .collect();
    let time_width = times.iter().map(String::len).max().unwrap_or(0);
    let author_width = views
        .iter()
        .map(|view| view.author.len())
        .max()
        .unwrap_or(0);
    for (view, time) in views.iter().zip(&times) {
        let labels = if view.labels.is_empty() {
            String::new()
        } else {
            format!(
                "{} ",
                paint(ADDED, &format!("[{}]", view.labels.join(", ")))
            )
        };
        anstream::println!(
            "{}  {}  {:<author_width$}  {labels}{}",
            paint(MODIFIED, view.short),
            paint(DIM, &format!("{time:<time_width$}")),
            view.author,
            view.summary
        );
        for file in view.changes.iter().flatten() {
            anstream::println!("    {}: {}", file.path, file.description);
        }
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

#[cfg(test)]
mod tests {
    use super::when;

    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_secs() as i64)
            .unwrap()
    }

    #[test]
    fn dates_read_like_people_say_them() {
        let date = "2026-01-02 03:04";
        assert_eq!(when(now() - 5, date), "just now");
        assert_eq!(when(now() - 60, date), "1 minute ago");
        assert_eq!(when(now() - 7_200, date), "2 hours ago");
        assert_eq!(when(now() - 90_000, date), "yesterday");
        assert_eq!(when(now() - 3 * 86_400, date), "3 days ago");
        assert_eq!(when(now() - 30 * 86_400, date), "2026-01-02");
    }
}
