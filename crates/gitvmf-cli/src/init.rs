//! `gitvmf init`

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Args;
use gitvmf_core::Session;
use gitvmf_core::project::{InitOptions, Project};

#[derive(Debug, Args)]
pub struct InitArgs {
    /// The project folder (default: the current folder). Created if needed.
    folder: Option<PathBuf>,

    /// Project title, used in release file names (default: folder name).
    #[arg(long)]
    title: Option<String>,

    /// Game folder name, such as hl2mp, cstrike or tf (default: the only
    /// game found on this computer).
    #[arg(long)]
    game: Option<String>,

    /// A map to compile, relative to the project folder. Repeat for more
    /// maps (default: every .vmf file in the folder).
    #[arg(long = "map", value_name = "PATH")]
    maps: Vec<String>,

    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

pub fn run(session: &Session, dir: &Path, args: InitArgs) -> Result<()> {
    let options = InitOptions {
        dir: args
            .folder
            .map_or_else(|| dir.to_path_buf(), |folder| dir.join(folder)),
        title: args.title,
        game: args.game,
        maps: args.maps,
    };
    let report = Project::init(session, options)?;
    if args.json {
        return crate::print_json(&report);
    }

    println!(
        "Created project \"{}\" for {} in {}",
        report.title,
        report.game,
        report.root.display()
    );
    if report.maps.is_empty() {
        println!(
            "Maps to compile: none yet. Save your map in this folder, then list it in project.maps in gitvmf.toml."
        );
    } else {
        println!("Maps to compile: {}", report.maps.join(", "));
    }
    println!(
        "Saved the first version ({}) with {} files.",
        report.revision,
        report.saved.len()
    );
    for warning in &report.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}
