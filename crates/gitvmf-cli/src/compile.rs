//! `gitvmf compile` and `gitvmf release`.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::Args;
use gitvmf_core::Session;
use gitvmf_core::compile::{CompileEvent, IssueKind, Step, analyze_line};
use gitvmf_core::project::{CompileOptions, CompileReport, Project, ReleaseOptions};

use crate::output::{ADDED, BOLD, DIM, MODIFIED, REMOVED, paint, print_notices};

#[derive(Debug, Args)]
pub struct CompileArgs {
    /// The compile profile (default: fast, else final).
    #[arg(long)]
    profile: Option<String>,

    /// A map to compile (default: every map in project.maps). Repeat for
    /// more maps.
    #[arg(long = "map", value_name = "PATH")]
    maps: Vec<String>,

    /// Build cubemaps in the game afterwards (experimental).
    #[arg(long, conflicts_with = "no_cubemaps")]
    cubemaps: bool,

    /// Do not build cubemaps, even if the profile asks for them.
    #[arg(long)]
    no_cubemaps: bool,

    /// Only print step headers and problems, not every compiler line.
    #[arg(short, long)]
    quiet: bool,

    /// Print the result as JSON (compiler output is not shown).
    #[arg(long)]
    json: bool,
}

fn cubemaps(enable: bool, disable: bool) -> Option<bool> {
    match (enable, disable) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

/// Prints compiler progress as it happens.
fn printer(quiet: bool, json: bool) -> impl FnMut(CompileEvent<'_>) {
    move |event| {
        if json {
            return;
        }
        match event {
            CompileEvent::Started { map, step, command } => {
                let note = if step == Step::Cubemaps {
                    " (experimental)"
                } else {
                    ""
                };
                anstream::println!("{}", paint(BOLD, &format!("== {step} {map}{note}")));
                anstream::println!("{}", paint(DIM, command));
            }
            CompileEvent::Output { line, .. } => match analyze_line(line) {
                Some(IssueKind::Warning) => anstream::println!("{}", paint(MODIFIED, line)),
                Some(_) => anstream::println!("{}", paint(REMOVED, line)),
                None if !quiet => anstream::println!("{}", paint(DIM, line)),
                None => {}
            },
        }
    }
}

/// Prints the outcome of each map; returns whether all compiled cleanly.
fn print_summary(report: &CompileReport) -> bool {
    anstream::println!();
    let mut clean = true;
    for map in &report.maps {
        let seconds: f64 = map.steps.iter().map(|step| step.seconds).sum();
        if let Some(pointfile) = &map.leak_file {
            clean = false;
            anstream::println!(
                "{} {}: the map is not sealed. In Hammer, use Map > Load Pointfile with {} to find the hole.",
                paint(REMOVED, "LEAK"),
                map.map,
                pointfile.display()
            );
        } else if !map.success {
            clean = false;
            let failed = map.steps.iter().find(|step| !step.success);
            match failed {
                Some(step) => anstream::println!(
                    "{} {}: {} failed{}",
                    paint(REMOVED, "FAILED"),
                    map.map,
                    step.step,
                    match (&step.error, step.exit_code) {
                        (Some(error), _) => format!(": {error}"),
                        (None, Some(code)) => format!(" (exit code {code})"),
                        (None, None) => String::new(),
                    }
                ),
                None => anstream::println!("{} {}", paint(REMOVED, "FAILED"), map.map),
            }
            if let Some(step) = failed {
                for line in &step.last_lines {
                    anstream::println!("  {}", paint(DIM, line));
                }
            }
        } else {
            anstream::println!(
                "{} {} -> {} in {:.1} s",
                paint(ADDED, "OK"),
                map.map,
                map.bsp.display(),
                seconds
            );
        }
        for issue in map
            .steps
            .iter()
            .flat_map(|step| &step.issues)
            .filter(|issue| issue.is_fatal() && issue.kind != IssueKind::Leak)
        {
            clean = false;
            anstream::println!(
                "  {}",
                paint(REMOVED, &format!("{}: {}", issue.step, issue.message))
            );
        }
        for warning in &map.warnings {
            anstream::println!("  {}", paint(MODIFIED, &format!("note: {warning}")));
        }
    }
    clean
}

fn open(session: &Session, dir: &Path) -> Result<Project> {
    let project = Project::open(session, dir)?;
    print_notices(project.notices());
    Ok(project)
}

pub fn compile(session: &Session, dir: &Path, args: CompileArgs) -> Result<()> {
    let project = open(session, dir)?;
    let options = CompileOptions {
        profile: args.profile,
        maps: args.maps,
        cubemaps: cubemaps(args.cubemaps, args.no_cubemaps),
    };
    let report = project.compile(session, &options, &mut printer(args.quiet, args.json))?;
    if args.json {
        crate::print_json(&report)?;
    } else {
        print_summary(&report);
    }
    if !report.success() {
        bail!("the compile did not finish");
    }
    Ok(())
}

#[derive(Debug, Args)]
pub struct ReleaseArgs {
    /// The version, such as 1.0.0 or 1.1.0-beta.1.
    version: String,

    /// The compile profile (default: final).
    #[arg(long)]
    profile: Option<String>,

    /// A readme to include in the archive as README.txt.
    #[arg(long, value_name = "FILE")]
    readme: Option<PathBuf>,

    /// Build cubemaps in the game (experimental).
    #[arg(long, conflicts_with = "no_cubemaps")]
    cubemaps: bool,

    /// Do not build cubemaps, even if the profile asks for them.
    #[arg(long)]
    no_cubemaps: bool,

    /// Only print step headers and problems, not every compiler line.
    #[arg(short, long)]
    quiet: bool,

    /// Print the result as JSON (compiler output is not shown).
    #[arg(long)]
    json: bool,
}

pub fn release(session: &Session, dir: &Path, args: ReleaseArgs) -> Result<()> {
    let project = open(session, dir)?;
    let options = ReleaseOptions {
        version: args.version,
        profile: args.profile,
        readme: args.readme.map(|readme| dir.join(readme)),
        cubemaps: cubemaps(args.cubemaps, args.no_cubemaps),
    };
    let report = project.release(session, &options, &mut printer(args.quiet, args.json))?;
    if args.json {
        return crate::print_json(&report);
    }
    print_summary(&report.compile);
    anstream::println!();
    anstream::println!(
        "{} {} (version {}): {}",
        paint(ADDED, "Released"),
        report.tag,
        report.revision,
        report.archive.display()
    );
    anstream::println!();
    anstream::print!("{}", report.changelog);
    Ok(())
}
