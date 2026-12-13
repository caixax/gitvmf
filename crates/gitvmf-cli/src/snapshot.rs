//! `gitvmf export`, `gitvmf snapshot` and `gitvmf import`.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Args, ValueEnum};
use gitvmf_core::Session;
use gitvmf_core::project::Project;
use gitvmf_core::snapshot::{AssetChoice, create_snapshot};

use crate::output::{ADDED, DIM, REMOVED, paint, print_notices};

#[derive(Debug, Args)]
pub struct ExportArgs {
    /// The version to export (default: the last saved version).
    version: Option<String>,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn export(session: &Session, dir: &Path, args: ExportArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    let report = project.export(args.version.as_deref())?;
    if args.json {
        return crate::print_json(&report);
    }
    anstream::println!(
        "Exported version {} ({} files) to {}",
        report.revision,
        report.files,
        report.path.display()
    );
    anstream::println!(
        "Send it to whoever helps: they unzip it, work in Hammer, and run gitvmf snapshot -m \"what they did\" in that folder."
    );
    Ok(())
}

#[derive(Debug, Args)]
pub struct SnapshotArgs {
    /// What the changes are.
    #[arg(short, long)]
    message: String,

    /// Compare with this version instead of the last saved one (projects
    /// with history only).
    #[arg(long, value_name = "VERSION")]
    from: Option<String>,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn snapshot(session: &Session, dir: &Path, args: SnapshotArgs) -> Result<()> {
    let report = create_snapshot(session, dir, &args.message, args.from.as_deref())?;
    if args.json {
        return crate::print_json(&report);
    }
    anstream::println!("Snapshot written to {}", report.path.display());
    anstream::println!("Based on version {}:", report.base);
    for file in &report.files {
        anstream::println!("  {} {file}", paint(ADDED, "changed"));
    }
    for file in &report.deleted {
        anstream::println!("  {} {file}", paint(REMOVED, "deleted"));
    }
    Ok(())
}

/// How to settle assets changed on both sides.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum Assets {
    /// Keep the project's version.
    Mine,
    /// Take the snapshot's version.
    Theirs,
    /// Keep both (materials and sounds only; others keep the project's).
    Both,
}

#[derive(Debug, Args)]
pub struct ImportArgs {
    /// The .gvsnap file.
    file: PathBuf,

    /// What to do with assets changed both here and in the snapshot.
    #[arg(long, value_enum)]
    assets: Option<Assets>,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn import(session: &Session, dir: &Path, args: ImportArgs) -> Result<()> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    let choice = match args.assets {
        None => AssetChoice::Ask,
        Some(Assets::Mine) => AssetChoice::Mine,
        Some(Assets::Theirs) => AssetChoice::Theirs,
        Some(Assets::Both) => AssetChoice::Both,
    };
    let report = project.import(session, &dir.join(&args.file), choice)?;
    if args.json {
        crate::print_json(&report)?;
    } else {
        anstream::println!("Snapshot by {}: {}", report.author, report.message);
        for map in &report.maps {
            let merge = &map.report;
            anstream::println!(
                "{}: {} changes taken, {} renumbered, {} conflicts",
                map.path,
                merge.taken,
                merge.renumbered.len(),
                merge.conflicts.len()
            );
            for conflict in &merge.conflicts {
                anstream::println!(
                    "  {}",
                    paint(REMOVED, &format!("conflict: {}", conflict.object))
                );
            }
        }
        for (original, renamed) in &report.kept_both {
            anstream::println!(
                "  {}",
                paint(DIM, &format!("their {original} kept as {renamed}"))
            );
        }
        for file in &report.kept_ours {
            anstream::println!(
                "  {}",
                paint(
                    DIM,
                    &format!("{file} changed on both sides; yours was kept")
                )
            );
        }
        match &report.version {
            Some(version) => {
                anstream::println!("{} as version {version}.", paint(ADDED, "Imported"))
            }
            None => anstream::println!(
                "The maps have conflicts: resolve them in Hammer (visgroups gitvmf_conflict_ours and gitvmf_conflict_theirs), then run gitvmf save."
            ),
        }
    }
    if report.version.is_none() && report.maps.iter().any(|map| !map.report.is_clean()) {
        bail!("the import needs your decisions before it can be saved");
    }
    Ok(())
}
