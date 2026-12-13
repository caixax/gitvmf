//! Compiling the maps of a project (`gitvmf compile`).

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{Project, ProjectError, io_error};
use crate::assets::AssetStatus;
use crate::compile::{CompileEvent, IssueKind, Step, StepCommand, StepReport, pack_list, run_step};
use crate::config::CompileProfile;
use crate::detect::{GameInstall, Tool};
use crate::session::Session;

/// What to compile.
#[derive(Debug, Clone, Default)]
pub struct CompileOptions {
    /// The profile; see [`Project::choose_profile`] for the default.
    pub profile: Option<String>,
    /// The maps; empty for every map listed in `gitvmf.toml`.
    pub maps: Vec<String>,
    /// Build cubemaps, overriding the profile.
    pub cubemaps: Option<bool>,
}

/// How one map compiled.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapReport {
    /// The map source, relative to the project.
    pub map: String,
    /// The compiled map.
    pub bsp: PathBuf,
    /// Whether every step succeeded.
    pub success: bool,
    /// The pointfile to load in Hammer when the map leaks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leak_file: Option<PathBuf>,
    /// The steps that ran, in order.
    pub steps: Vec<StepReport>,
    /// Things that were skipped or look wrong.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl MapReport {
    /// Whether the map compiled without anything that must stop a release:
    /// a failed step, a leak, a missing material or model, an error.
    pub fn is_clean(&self) -> bool {
        self.success
            && self
                .steps
                .iter()
                .all(|step| step.issues.iter().all(|issue| !issue.is_fatal()))
    }
}

/// How a compile went.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CompileReport {
    /// The profile used.
    pub profile: String,
    /// The game folder the maps were compiled for.
    pub game_dir: PathBuf,
    /// One report per map.
    pub maps: Vec<MapReport>,
}

impl CompileReport {
    /// Whether every map compiled.
    pub fn success(&self) -> bool {
        self.maps.iter().all(|map| map.success)
    }
}

/// `path` without its extension, as the compilers expect map names.
fn without_extension(path: &Path) -> String {
    path.with_extension("").to_string_lossy().into_owned()
}

fn flags(options: &Option<String>) -> Vec<String> {
    options
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

impl Project {
    /// The profile to use: the one asked for, else `fast` for everyday
    /// compiles and `final` for releases, else the first one defined.
    pub fn choose_profile(
        &self,
        wanted: Option<&str>,
        release: bool,
    ) -> Result<(String, CompileProfile), ProjectError> {
        let profiles = &self.config.compile;
        let preferred = if release {
            ["final", "fast"]
        } else {
            ["fast", "final"]
        };
        let name = match wanted {
            Some(name) => name.to_owned(),
            None => preferred
                .iter()
                .find(|name| profiles.contains_key(**name))
                .map(|name| (*name).to_owned())
                .or_else(|| profiles.keys().next().cloned())
                .unwrap_or_else(|| "default".to_owned()),
        };
        match profiles.get(&name) {
            Some(profile) => Ok((name, profile.clone())),
            None if wanted.is_none() && profiles.is_empty() => {
                Ok((name, CompileProfile::default()))
            }
            None => Err(ProjectError::UnknownProfile {
                name,
                available: profiles.keys().cloned().collect(),
            }),
        }
    }

    fn game_install(&self, session: &Session) -> Result<GameInstall, ProjectError> {
        let game = &self.config.project.game;
        session
            .environment()
            .game(game)
            .filter(|install| install.is_installed())
            .cloned()
            .ok_or_else(|| ProjectError::GameNotInstalled { game: game.clone() })
    }

    fn tool(&self, game: &GameInstall, tool: Tool) -> Result<PathBuf, ProjectError> {
        game.tools
            .get(&tool)
            .filter(|location| location.exists)
            .map(|location| location.path.clone())
            .ok_or_else(|| ProjectError::ToolMissing {
                tool: tool.name().to_owned(),
                game: game.id.clone(),
            })
    }

    /// Compiles maps, calling `on_event` with live progress and output.
    pub fn compile(
        &self,
        session: &Session,
        options: &CompileOptions,
        on_event: &mut dyn FnMut(CompileEvent<'_>),
    ) -> Result<CompileReport, ProjectError> {
        self.ensure_valid()?;
        let (profile_name, profile) = self.choose_profile(options.profile.as_deref(), false)?;
        let maps = if options.maps.is_empty() {
            self.config.map_paths()
        } else {
            options
                .maps
                .iter()
                .map(|map| map.replace('\\', "/"))
                .collect()
        };
        if maps.is_empty() {
            return Err(ProjectError::NoMaps);
        }
        for map in &maps {
            if !self.root.join(map).is_file() {
                return Err(ProjectError::Io {
                    action: format!("compile {map}"),
                    source: std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "the file does not exist",
                    ),
                });
            }
        }
        let game = self.game_install(session)?;
        let game_dir = game.game_dir.clone().unwrap_or_default();
        let game_arg = game_dir.to_string_lossy().into_owned();
        let compilers = [
            (Step::Vbsp, self.tool(&game, Tool::Vbsp)?, &profile.vbsp),
            (Step::Vvis, self.tool(&game, Tool::Vvis)?, &profile.vvis),
            (Step::Vrad, self.tool(&game, Tool::Vrad)?, &profile.vrad),
        ];
        let cubemaps = options.cubemaps.unwrap_or(profile.cubemaps);

        let mut reports = Vec::new();
        for map in maps {
            let source = map
                .split('/')
                .fold(self.root.clone(), |path, part| path.join(part));
            let base = without_extension(&source);
            let dir = source
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.root.clone());
            let mut report = MapReport {
                bsp: PathBuf::from(format!("{base}.bsp")),
                map: map.clone(),
                success: true,
                leak_file: None,
                steps: Vec::new(),
                warnings: Vec::new(),
            };
            for (step, program, options) in &compilers {
                let mut args = flags(options);
                args.extend(["-game".to_owned(), game_arg.clone(), base.clone()]);
                let command = StepCommand {
                    step: *step,
                    program: program.clone(),
                    args,
                };
                let result = run_step(&command, &dir, &map, on_event);
                let succeeded = result.success;
                if result
                    .issues
                    .iter()
                    .any(|issue| issue.kind == IssueKind::Leak)
                {
                    let pointfile = PathBuf::from(format!("{base}.lin"));
                    report.leak_file = Some(pointfile);
                }
                report.steps.push(result);
                if !succeeded {
                    report.success = false;
                    break;
                }
            }
            if report.success && profile.pack {
                self.pack(session, &game, &game_arg, &mut report, on_event)?;
            }
            if report.success && cubemaps {
                self.build_cubemaps(&game, &game_dir, &mut report, on_event)?;
            }
            reports.push(report);
        }
        Ok(CompileReport {
            profile: profile_name,
            game_dir,
            maps: reports,
        })
    }

    fn pack(
        &self,
        session: &Session,
        game: &GameInstall,
        game_arg: &str,
        report: &mut MapReport,
        on_event: &mut dyn FnMut(CompileEvent<'_>),
    ) -> Result<(), ProjectError> {
        let scan = self.scan_assets_of(session, std::slice::from_ref(&report.map))?;
        let custom: Vec<String> = scan
            .assets
            .iter()
            .filter(|asset| asset.status == AssetStatus::Custom)
            .map(|asset| asset.path.clone())
            .collect();
        for asset in scan
            .assets
            .iter()
            .filter(|asset| asset.status == AssetStatus::Missing)
        {
            report
                .warnings
                .push(format!("{} is missing and cannot be packed", asset.path));
        }
        if custom.is_empty() {
            report.warnings.push("no custom assets to pack".to_owned());
            return Ok(());
        }
        let bspzip = self.tool(game, Tool::Bspzip)?;
        let bsp = report.bsp.to_string_lossy().into_owned();
        let list = PathBuf::from(format!(
            "{}.gitvmf-pack.txt",
            without_extension(&report.bsp)
        ));
        std::fs::write(&list, pack_list(&self.root, &custom))
            .map_err(io_error("write the list of assets to pack"))?;
        let command = StepCommand {
            step: Step::Pack,
            program: bspzip,
            args: vec![
                "-addlist".to_owned(),
                bsp.clone(),
                list.to_string_lossy().into_owned(),
                bsp,
                "-game".to_owned(),
                game_arg.to_owned(),
            ],
        };
        let dir = list.parent().map(Path::to_path_buf).unwrap_or_default();
        let result = run_step(&command, &dir, &report.map, on_event);
        let _ = std::fs::remove_file(&list);
        report.success = result.success;
        report.steps.push(result);
        Ok(())
    }

    /// Builds cubemaps by running the game on the map (experimental).
    fn build_cubemaps(
        &self,
        game: &GameInstall,
        game_dir: &Path,
        report: &mut MapReport,
        on_event: &mut dyn FnMut(CompileEvent<'_>),
    ) -> Result<(), ProjectError> {
        let Some(executable) = game.executable.clone() else {
            report.warnings.push(format!(
                "cubemaps skipped: the program of {} was not found; set it with gitvmf config user set games.{}.game_exe <path>",
                game.id, game.id
            ));
            return Ok(());
        };
        let name = report
            .bsp
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let in_game = game_dir.join("maps").join(format!("{name}.bsp"));
        std::fs::create_dir_all(game_dir.join("maps"))
            .map_err(io_error("create the game maps folder"))?;
        std::fs::copy(&report.bsp, &in_game).map_err(io_error("copy the map to the game"))?;
        let command = StepCommand {
            step: Step::Cubemaps,
            program: executable,
            args: [
                "-game",
                &game_dir.to_string_lossy(),
                "-novid",
                "-windowed",
                "-w",
                "1280",
                "-h",
                "720",
                "+map",
                &name,
                "-buildcubemaps",
            ]
            .iter()
            .map(|arg| (*arg).to_owned())
            .collect(),
        };
        let dir = game_dir.parent().unwrap_or(game_dir).to_path_buf();
        let result = run_step(&command, &dir, &report.map, on_event);
        if result.success {
            std::fs::copy(&in_game, &report.bsp)
                .map_err(io_error("copy the map back from the game"))?;
        }
        report.success = result.success;
        report.steps.push(result);
        Ok(())
    }
}
