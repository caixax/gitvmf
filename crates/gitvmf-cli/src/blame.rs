//! `gitvmf blame`

use std::path::Path;

use anyhow::Result;
use clap::Args;
use gitvmf_core::Session;
use gitvmf_core::diff::{ChangeType, MapDiff, ObjectKind, render};
use gitvmf_core::project::{Blame, Project};

use crate::output::{ADDED, BOLD, DIM, MODIFIED, REMOVED, line_style, paint, print_notices};

#[derive(Debug, Args)]
pub struct BlameArgs {
    /// An entity name (targetname) or a solid or entity id.
    target: String,

    /// Only look in this map.
    #[arg(long, value_name = "PATH")]
    map: Option<String>,

    /// Print the history as JSON.
    #[arg(long)]
    json: bool,
}

pub fn run(session: &Session, dir: &Path, args: BlameArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    let blame = project.blame(&args.target, args.map.as_deref())?;
    if args.json {
        return crate::print_json(&blame);
    }
    print_blame(&blame);
    Ok(())
}

fn print_blame(blame: &Blame) {
    let target = &blame.target;
    let mut title = match target.kind {
        ObjectKind::Solid => format!("solid {}", target.id),
        _ => format!(
            "entity {} {}",
            target.id,
            target.classname.as_deref().unwrap_or("(no class)")
        ),
    };
    if let Some(name) = &target.targetname {
        title.push_str(&format!(" '{name}'"));
    }
    anstream::println!("{} in {}", paint(BOLD, &title), target.map);

    anstream::println!();
    anstream::println!("{}", paint(BOLD, "History"));
    let author_width = blame
        .events
        .iter()
        .map(|event| event.author.len())
        .max()
        .unwrap_or(0);
    for event in &blame.events {
        let (marker, style) = match event.change {
            ChangeType::Added => ("+", ADDED),
            ChangeType::Removed => ("-", REMOVED),
            ChangeType::Modified => ("~", MODIFIED),
        };
        anstream::println!(
            "  {} {}  {}  {:<author_width$}  {}",
            paint(style, marker),
            paint(MODIFIED, &event.version),
            paint(DIM, &event.date),
            event.author,
            event.message
        );
        let diff = MapDiff {
            objects: event.changes.clone(),
            ..MapDiff::default()
        };
        for line in render(&diff) {
            anstream::println!("      {}", paint(line_style(line.kind), &line.to_string()));
        }
    }

    if !blame.key_values.is_empty() {
        anstream::println!();
        anstream::println!("{}", paint(BOLD, "Keyvalues"));
        let key_width = blame
            .key_values
            .iter()
            .map(|key| key.key.len())
            .max()
            .unwrap_or(0);
        let value_width = blame
            .key_values
            .iter()
            .map(|key| key.value.chars().count().min(40))
            .max()
            .unwrap_or(0);
        for key in &blame.key_values {
            let value: String = if key.value.chars().count() > 40 {
                format!("{}...", key.value.chars().take(37).collect::<String>())
            } else {
                key.value.clone()
            };
            anstream::println!(
                "  {:<key_width$}  {:<value_width$}  {}  {}  {}",
                key.key,
                value,
                paint(MODIFIED, &key.version),
                paint(DIM, &key.date),
                key.author
            );
        }
    }
}
