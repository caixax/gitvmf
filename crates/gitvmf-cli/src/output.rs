//! Shared text output: colors and the rendering of version differences.
//!
//! Colors go through `anstream`, which drops them when the output is not a
//! terminal or `NO_COLOR` is set, and makes them work in older Windows
//! consoles.

use anstyle::{AnsiColor, Style};
use gitvmf_core::diff::{LineKind, render};
use gitvmf_core::project::{ChangeKind, FileCategory, FileDiff, VersionDiff};

pub const ADDED: Style = AnsiColor::Green.on_default();
pub const REMOVED: Style = AnsiColor::Red.on_default();
pub const MODIFIED: Style = AnsiColor::Yellow.on_default();
pub const BOLD: Style = Style::new().bold();
pub const DIM: Style = Style::new().dimmed();

/// Text wrapped in a style.
pub fn paint(style: Style, text: &str) -> String {
    format!("{style}{text}{style:#}")
}

pub fn line_style(kind: LineKind) -> Style {
    match kind {
        LineKind::Added => ADDED,
        LineKind::Removed => REMOVED,
        LineKind::Modified => MODIFIED,
    }
}

/// What happened to a file, in words.
fn file_heading(file: &FileDiff) -> String {
    let what = match file.kind {
        ChangeKind::Added => "new",
        ChangeKind::Modified => "changed",
        ChangeKind::Deleted => "deleted",
        ChangeKind::Renamed => "renamed",
        ChangeKind::Conflicted => "conflict",
    };
    let mut heading = format!("{} ({what}", file.path);
    if let Some(from) = &file.from {
        heading.push_str(&format!(" from {from}"));
    }
    if let Some(counts) = file.counts {
        heading.push_str(&format!(
            ", {} solids, {} entities",
            counts.solids, counts.entities
        ));
    }
    if file.category == FileCategory::Asset {
        heading.push_str(", asset");
    }
    heading.push(')');
    heading
}

/// Prints every changed file, with the object by object changes of maps.
pub fn print_version_diff(diff: &VersionDiff) {
    if diff.is_empty() {
        anstream::println!("No differences.");
        return;
    }
    for (index, file) in diff.files.iter().enumerate() {
        if index > 0 && file.map.as_ref().is_some_and(|map| !map.is_empty()) {
            anstream::println!();
        }
        anstream::println!("{}", paint(BOLD, &file_heading(file)));
        if let Some(error) = &file.error {
            anstream::println!("  {}", paint(REMOVED, &format!("cannot compare: {error}")));
        }
        if let Some(map) = &file.map {
            if map.is_empty() {
                anstream::println!("  {}", paint(DIM, "only editor data or formatting changed"));
            }
            for line in render(map) {
                anstream::println!("  {}", paint(line_style(line.kind), &line.to_string()));
            }
        }
    }
}

/// Prints notices about what opening the project did.
pub fn print_notices(notices: &[String]) {
    for notice in notices {
        anstream::eprintln!("note: {notice}");
    }
}
