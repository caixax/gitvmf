//! Running the map compilers and reading what they print.
//!
//! A map is compiled in steps: vbsp builds the BSP, vvis computes
//! visibility, vrad computes lighting, then optionally bspzip packs custom
//! assets into the BSP and the game builds cubemaps. Each step runs the
//! program, streams its output to the caller line by line and looks for
//! known problems: a leak, missing materials or models, errors.

use std::fmt;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Instant;

use serde::Serialize;

/// One compile step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    /// Build the BSP from the map source.
    Vbsp,
    /// Compute visibility.
    Vvis,
    /// Compute lighting.
    Vrad,
    /// Pack custom assets into the BSP.
    Pack,
    /// Build cubemaps in the game (experimental).
    Cubemaps,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Step::Vbsp => "vbsp",
            Step::Vvis => "vvis",
            Step::Vrad => "vrad",
            Step::Pack => "pack",
            Step::Cubemaps => "cubemaps",
        })
    }
}

/// A problem found in compiler output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    /// The map is not sealed.
    Leak,
    /// A material could not be found.
    MissingMaterial,
    /// A model could not be found or loaded.
    MissingModel,
    /// The compiler reported an error.
    Error,
    /// The compiler reported a warning.
    Warning,
}

/// One problem, with the line that reported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CompileIssue {
    /// The step that printed it.
    pub step: Step,
    /// What kind of problem.
    pub kind: IssueKind,
    /// The line as printed.
    pub message: String,
}

impl CompileIssue {
    /// Whether the problem must stop a release.
    pub fn is_fatal(&self) -> bool {
        self.kind != IssueKind::Warning
    }
}

/// Recognizes a problem in one line of compiler output.
pub fn analyze_line(line: &str) -> Option<IssueKind> {
    let lower = line.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.contains("**** leaked ****") {
        return Some(IssueKind::Leak);
    }
    // The material system prints a count of what it missed when it closes;
    // the misses themselves were reported already.
    if lower.contains("m_missinglist") {
        return None;
    }
    let not_found = [
        "not found",
        "missing",
        "couldn't find",
        "could not find",
        "unable to load",
        "error loading",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase));
    if not_found && lower.contains("material") {
        return Some(IssueKind::MissingMaterial);
    }
    if not_found && lower.contains("model") {
        return Some(IssueKind::MissingModel);
    }
    if lower.starts_with("error") || lower.contains("**** error") || lower.starts_with("fatal") {
        return Some(IssueKind::Error);
    }
    if lower.starts_with("warning") {
        return Some(IssueKind::Warning);
    }
    None
}

/// A program to run for a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepCommand {
    /// The step.
    pub step: Step,
    /// The program.
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<String>,
}

impl StepCommand {
    /// The command as it would be typed, for display.
    pub fn display(&self) -> String {
        let mut text = quote(&self.program.to_string_lossy());
        for arg in &self.args {
            text.push(' ');
            text.push_str(&quote(arg));
        }
        text
    }
}

fn quote(text: &str) -> String {
    if text.contains(' ') {
        format!("\"{text}\"")
    } else {
        text.to_owned()
    }
}

/// Something that happened while compiling, for live display.
#[derive(Debug, Clone, Copy)]
pub enum CompileEvent<'a> {
    /// A step starts.
    Started {
        /// The map being compiled.
        map: &'a str,
        /// The step.
        step: Step,
        /// The command line.
        command: &'a str,
    },
    /// The step printed a line.
    Output {
        /// The step.
        step: Step,
        /// The line.
        line: &'a str,
    },
}

/// How a step went.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepReport {
    /// The step.
    pub step: Step,
    /// Whether it ran and ended without error.
    pub success: bool,
    /// The exit code, when the program ran.
    pub exit_code: Option<i32>,
    /// How long it took, in seconds.
    pub seconds: f64,
    /// Problems found in its output.
    pub issues: Vec<CompileIssue>,
    /// Why it could not run, when it could not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The last lines it printed, which usually explain a failure.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub last_lines: Vec<String>,
}

/// How many of the last output lines a report keeps.
const LAST_LINES: usize = 5;

/// Runs one step, streaming its output, and reports how it went. A step
/// fails when the program cannot start, ends with an error code or reports
/// a leak.
pub fn run_step(
    command: &StepCommand,
    dir: &Path,
    map: &str,
    on_event: &mut dyn FnMut(CompileEvent<'_>),
) -> StepReport {
    let shown = command.display();
    on_event(CompileEvent::Started {
        map,
        step: command.step,
        command: &shown,
    });
    let started = Instant::now();
    let mut report = StepReport {
        step: command.step,
        success: false,
        exit_code: None,
        seconds: 0.0,
        issues: Vec::new(),
        error: None,
        last_lines: Vec::new(),
    };
    let mut process = Command::new(&command.program);
    process
        .args(&command.args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x0800_0000);
    }
    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(error) => {
            report.error = Some(format!("cannot run {}: {error}", command.program.display()));
            return report;
        }
    };
    let (sender, receiver) = mpsc::channel::<String>();
    let mut readers = Vec::new();
    let streams: [Option<Box<dyn Read + Send>>; 2] = [
        child
            .stdout
            .take()
            .map(|out| Box::new(out) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|err| Box::new(err) as Box<dyn Read + Send>),
    ];
    for stream in streams.into_iter().flatten() {
        let sender = sender.clone();
        readers.push(std::thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut buffer = Vec::new();
            while reader.read_until(b'\n', &mut buffer).unwrap_or(0) > 0 {
                let line = String::from_utf8_lossy(&buffer).trim_end().to_owned();
                if sender.send(line).is_err() {
                    break;
                }
                buffer.clear();
            }
        }));
    }
    drop(sender);
    for line in receiver {
        on_event(CompileEvent::Output {
            step: command.step,
            line: &line,
        });
        if !line.trim().is_empty() {
            if report.last_lines.len() == LAST_LINES {
                report.last_lines.remove(0);
            }
            report.last_lines.push(line.trim().to_owned());
        }
        if let Some(kind) = analyze_line(&line) {
            report.issues.push(CompileIssue {
                step: command.step,
                kind,
                message: line.trim().to_owned(),
            });
        }
    }
    for reader in readers {
        let _ = reader.join();
    }
    match child.wait() {
        Ok(status) => {
            report.exit_code = status.code();
            let leaked = report
                .issues
                .iter()
                .any(|issue| issue.kind == IssueKind::Leak);
            report.success = status.success() && !leaked;
        }
        Err(error) => report.error = Some(error.to_string()),
    }
    report.seconds = started.elapsed().as_secs_f64();
    report
}

/// The `bspzip -addlist` list for assets: alternating lines with the path
/// inside the BSP and the file on disk.
pub fn pack_list(root: &Path, assets: &[String]) -> String {
    let mut list = String::new();
    for asset in assets {
        list.push_str(asset);
        list.push('\n');
        list.push_str(&root.join(asset).to_string_lossy());
        list.push('\n');
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_problems() {
        assert_eq!(analyze_line("**** leaked ****"), Some(IssueKind::Leak));
        assert_eq!(
            analyze_line("Material not found!: GITVMF_TEST/ROCK"),
            Some(IssueKind::MissingMaterial)
        );
        assert_eq!(
            analyze_line("Error loading studio model \"models/x.mdl\"!"),
            Some(IssueKind::MissingModel)
        );
        assert_eq!(
            analyze_line("Error! Too many brushes"),
            Some(IssueKind::Error)
        );
        assert_eq!(analyze_line("Warning: odd brush"), Some(IssueKind::Warning));
        assert_eq!(analyze_line("Processing areas...done (0)"), None);
        assert_eq!(
            analyze_line("CMaterialDict::Shutdown m_MissingList count: 4"),
            None
        );
        assert!(
            !CompileIssue {
                step: Step::Vrad,
                kind: IssueKind::Warning,
                message: String::new()
            }
            .is_fatal()
        );
    }

    #[test]
    fn pack_lists_alternate_inside_and_outside_paths() {
        let list = pack_list(Path::new("/project"), &["materials/a.vmt".into()]);
        let lines: Vec<&str> = list.lines().collect();
        assert_eq!(lines[0], "materials/a.vmt");
        assert!(
            lines[1]
                .replace('\\', "/")
                .ends_with("/project/materials/a.vmt")
        );
    }

    #[test]
    fn commands_display_with_quotes() {
        let command = StepCommand {
            step: Step::Vbsp,
            program: PathBuf::from("C:/Steam/bin/vbsp.exe"),
            args: vec!["-game".into(), "C:/My Game/hl2mp".into()],
        };
        assert_eq!(
            command.display(),
            "C:/Steam/bin/vbsp.exe -game \"C:/My Game/hl2mp\""
        );
    }
}
