//! `gitvmf filter`: the commands git runs, not meant for people.
//!
//! They are registered in each project's git settings: `clean` when git
//! stores a map, `smudge` when it writes one to disk, `diff` when it shows
//! the changes of a map.

use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use gitvmf_core::diff::render;
use gitvmf_core::{Session, filters};

#[derive(Debug, Args)]
pub struct FilterArgs {
    #[command(subcommand)]
    command: FilterCommand,
}

#[derive(Debug, Subcommand)]
enum FilterCommand {
    /// Store a map: read it on stdin, write the stored form on stdout.
    Clean {
        /// The map path, relative to the project.
        path: String,
    },
    /// Write a stored map to disk: read it on stdin, write it on stdout.
    Smudge {
        /// The map path, relative to the project.
        path: String,
    },
    /// Show the changes of a map (git external diff arguments).
    Diff {
        /// path old-file old-hex old-mode new-file new-hex new-mode
        #[arg(allow_hyphen_values = true, num_args = 1..)]
        args: Vec<String>,
    },
}

pub fn run(session: &Session, dir: &Path, args: FilterArgs) -> Result<()> {
    match args.command {
        FilterCommand::Clean { path } => {
            let input = read_stdin()?;
            write_stdout(&filters::clean(session, dir, &path, &input))
        }
        FilterCommand::Smudge { path } => {
            let input = read_stdin()?;
            write_stdout(&filters::smudge(session, dir, &path, &input))
        }
        FilterCommand::Diff { args } => external_diff(dir, &args),
    }
}

fn read_stdin() -> Result<Vec<u8>> {
    let mut input = Vec::new();
    std::io::stdin()
        .lock()
        .read_to_end(&mut input)
        .context("cannot read the map from git")?;
    Ok(input)
}

fn write_stdout(bytes: &[u8]) -> Result<()> {
    let mut stdout = std::io::stdout().lock();
    stdout
        .write_all(bytes)
        .and_then(|()| stdout.flush())
        .context("cannot send the map to git")
}

/// Reads one side of an external diff; git passes `/dev/null` for a side
/// that does not exist.
fn read_side(dir: &Path, file: &str) -> Option<Vec<u8>> {
    if file == "/dev/null" || file.eq_ignore_ascii_case("nul") {
        return None;
    }
    std::fs::read(dir.join(file)).ok()
}

fn external_diff(dir: &Path, args: &[String]) -> Result<()> {
    let path = args.first().map(String::as_str).unwrap_or("?");
    // An unmerged file is announced with its path only.
    let [_, old_file, _, _, new_file, ..] = args else {
        println!("gitvmf: {path} (not merged yet)");
        return Ok(());
    };
    let old = read_side(dir, old_file);
    let new = read_side(dir, new_file);
    let comparison = filters::diff_driver(dir, old.as_deref(), new.as_deref());
    println!("gitvmf: {path}");
    if let Some(error) = comparison.error {
        println!("  cannot compare: {error}");
    }
    if let Some(counts) = comparison.counts {
        let what = if old.is_none() {
            "new map"
        } else {
            "deleted map"
        };
        println!(
            "  {what}: {} solids, {} entities",
            counts.solids, counts.entities
        );
    }
    if let Some(map) = comparison.map {
        if map.is_empty() {
            println!("  only editor data or formatting changed");
        }
        for line in render(&map) {
            println!("  {line}");
        }
    }
    Ok(())
}
