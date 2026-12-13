//! The application: state, actions and the main window layout.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Frame, Margin, Stroke};
use gitvmf_core::Session;
use gitvmf_core::assets::AssetScan;
use gitvmf_core::project::{
    AssetCheck, CompileOptions, CompileReport, InitOptions, Project, ProjectError, ReleaseOptions,
    VersionDiff,
};
use gitvmf_core::snapshot::{AssetChoice, create_snapshot};
use gitvmf_core::update::{ReleaseManifest, Updater, install_bundle};
use gitvmf_vcs::Commit;

use crate::data::{self, ProjectData};
use crate::dialogs::{self, Dialog};
use crate::state::{Appearance, GuiState};
use crate::worker::{Apply, Progress, Worker};
use crate::{theme, toolbar, views};

/// The version of this program.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Something the user asked for. Views queue actions while drawing; they
/// run after the frame, most of them in the background.
pub enum Action {
    OpenProject(PathBuf),
    /// A folder picked or dropped: opened when it is a project, offered
    /// to be added otherwise.
    OpenFolder(PathBuf),
    ForgetProject(PathBuf),
    ClearRecent,
    Refresh,
    Fetch,
    Push,
    Pull,
    Publish(String),
    Save {
        summary: String,
        description: String,
    },
    SwitchBranch(String),
    NewBranch(String),
    DeleteBranch(String),
    Merge(String),
    AbortMerge,
    ShowCommit(String),
    CheckAssets,
    ScanAssets,
    PullAssets,
    Compile(CompileOptions),
    Release(ReleaseOptions),
    Export,
    Snapshot(String),
    ChooseImport,
    Import(PathBuf, AssetChoice),
    InitProject(InitOptions),
    CloneProject {
        url: String,
        dir: PathBuf,
    },
    OpenInHammer(String),
    Reveal(PathBuf),
    Open(Dialog),
    CheckUpdates {
        manual: bool,
    },
    InstallUpdate,
    /// Asks for a game folder and adds it to the settings.
    AddGame,
    /// Builds the 3D view of a map change.
    LoadScene(crate::viewer::SceneKey),
    SaveSettings {
        name: String,
        email: String,
        check_updates: bool,
        appearance: Appearance,
    },
}

/// The sidebar tabs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Changes,
    History,
    Assets,
    Build,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Changes, Tab::History, Tab::Assets, Tab::Build];

    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }
}

/// A saved version and what it changed.
pub struct CommitView {
    pub commit: Commit,
    pub diff: VersionDiff,
}

/// One line of compiler output.
pub struct LogLine {
    pub text: String,
    pub issue: Option<gitvmf_core::compile::IssueKind>,
    pub heading: bool,
}

/// State of the views that is not project data.
#[derive(Default)]
pub struct ViewState {
    pub selected_change: Option<String>,
    pub summary: String,
    pub description: String,
    pub selected_commit: Option<String>,
    pub selected_commit_file: Option<String>,
    pub commits: HashMap<String, CommitView>,
    pub assets: Option<AssetCheck>,
    pub scan: Option<AssetScan>,
    pub asset_group: usize,
    pub profile: Option<String>,
    pub cubemaps: bool,
    pub excluded_maps: Vec<String>,
    pub log: Vec<LogLine>,
    pub compile_report: Option<CompileReport>,
    pub release_version: String,
    pub readme: String,
    pub branch_filter: String,
    pub project_filter: String,
    pub last_fetch: Option<std::time::Instant>,
    /// Whether map changes are shown in 3D instead of as a list.
    pub diff_3d: bool,
}

pub struct App {
    pub worker: Worker,
    pub gui: GuiState,
    pub project: Option<ProjectData>,
    pub view: ViewState,
    pub tab: Tab,
    pub actions: Vec<Action>,
    pub dialog: Option<Dialog>,
    pub error: Option<(String, String)>,
    pub notice: Option<(String, String, Option<PathBuf>)>,
    pub update: Option<ReleaseManifest>,
    pub loading: bool,
    pub project_menu: bool,
    pub branch_menu: bool,
    focused: bool,
    title: String,
    /// Whether the dark palette is applied, once applied.
    dark: Option<bool>,
    /// The logo picture, made when first shown.
    pub logo: Option<egui::TextureHandle>,
    /// Material pictures of the open project.
    pub previews: crate::previews::Previews,
    /// The 3D view of map changes.
    pub viewer: crate::viewer::Viewer,
}

impl App {
    /// The application, opening `start` (a folder given on the command
    /// line) or else the last project.
    pub fn new(cc: &eframe::CreationContext<'_>, start: Option<PathBuf>) -> App {
        theme::install_fonts(&cc.egui_ctx);
        let gui = GuiState::load();
        let mut app = App {
            worker: Worker::new(cc.egui_ctx.clone()),
            gui,
            project: None,
            view: ViewState::default(),
            tab: Tab::Changes,
            actions: Vec::new(),
            dialog: None,
            error: None,
            notice: None,
            update: None,
            loading: false,
            project_menu: false,
            branch_menu: false,
            focused: true,
            title: String::new(),
            dark: None,
            logo: None,
            previews: Default::default(),
            viewer: crate::viewer::Viewer::new(cc.wgpu_render_state.as_ref().is_some_and(
                |render_state| {
                    crate::viewer::render::install(render_state);
                    true
                },
            )),
        };
        if let Some(cli) = crate::worker::cli_program() {
            gitvmf_core::update::remove_leftovers(&cli);
        }
        if let Ok(exe) = std::env::current_exe() {
            gitvmf_core::update::remove_leftovers(&exe);
        }
        let start = start.or_else(|| app.gui.recent.first().cloned());
        if let Some(root) = start {
            app.actions.push(Action::OpenFolder(root));
        }
        app.actions.push(Action::CheckUpdates { manual: false });
        app
    }

    pub fn show_error(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.error = Some((title.into(), message.into()));
    }

    fn root(&self) -> Option<PathBuf> {
        self.project.as_ref().map(|project| project.root.clone())
    }

    /// Runs `work` in the background on the open project; `done` applies its
    /// result. Failures are shown with `failure` as title.
    fn on_project<T: Send + 'static>(
        &mut self,
        label: &str,
        failure: &'static str,
        work: impl FnOnce(&Session, &Project, &Progress) -> Result<T, ProjectError> + Send + 'static,
        done: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        let Some(root) = self.root() else { return };
        self.worker.spawn(label, move |session, progress| {
            let result =
                Project::open(session, &root).and_then(|project| work(session, &project, progress));
            finish(failure, result.map_err(|error| error.to_string()), done)
        });
    }

    /// Reads the project again, keeping what is selected.
    pub fn refresh(&mut self) {
        let Some(root) = self.root() else { return };
        self.load(root, false);
    }

    fn load(&mut self, root: PathBuf, opening: bool) {
        self.loading = true;
        self.worker.spawn("Loading", move |session, _| {
            let result = data::load(session, &root);
            Box::new(move |app: &mut App| {
                app.loading = false;
                match result {
                    Ok(project) => {
                        if opening {
                            app.view = ViewState::default();
                            app.tab = Tab::Changes;
                            app.gui.opened(&project.root);
                            app.gui.save();
                        }
                        app.project = Some(project);
                        app.viewer.invalidate();
                        app.after_load(opening);
                    }
                    Err(message) => {
                        if opening {
                            app.gui.forget(&root);
                            app.gui.save();
                        }
                        app.show_error("Cannot open the project", message);
                    }
                }
            })
        });
    }

    fn after_load(&mut self, opened: bool) {
        let Some(project) = &self.project else { return };
        let paths: Vec<&str> = project
            .status
            .changes
            .iter()
            .map(|change| change.path.as_str())
            .collect();
        if self
            .view
            .selected_change
            .as_deref()
            .is_none_or(|path| !paths.contains(&path))
        {
            self.view.selected_change = paths.first().map(|path| (*path).to_owned());
        }
        if self.view.selected_commit.is_none()
            && let Some(first) = project.log.first()
        {
            self.view.selected_commit = Some(first.revision.as_str().to_owned());
        }
        if let Some(id) = self.view.selected_commit.clone()
            && !self.view.commits.contains_key(&id)
        {
            self.actions.push(Action::ShowCommit(id));
        }
        if self.view.release_version.is_empty() {
            self.view.release_version = data::next_version(&project.tags);
        }
        if opened && project.sync.remote.is_some() {
            self.actions.push(Action::Fetch);
        }
    }

    fn run(&mut self, action: Action) {
        match action {
            Action::OpenProject(root) => {
                self.project_menu = false;
                self.load(root, true);
            }
            Action::OpenFolder(folder) => match Project::find_root(&folder) {
                Some(root) => self.actions.push(Action::OpenProject(root)),
                None => {
                    self.project_menu = false;
                    self.dialog = Some(Dialog::add_folder(
                        folder.display().to_string(),
                        Some("This folder is not a gitvmf project yet. Add it to start keeping versions of its maps.".to_owned()),
                    ));
                }
            },
            Action::ForgetProject(root) => {
                self.gui.forget(&root);
                self.gui.save();
            }
            Action::ClearRecent => {
                self.gui.recent.clear();
                self.gui.save();
            }
            Action::Refresh => self.refresh(),
            Action::Fetch => {
                if self.worker.is_running("Fetching") {
                    return;
                }
                self.on_project(
                    "Fetching",
                    "Cannot fetch",
                    |_, project, _| project.sync_status(true),
                    |app, sync| {
                        app.view.last_fetch = Some(std::time::Instant::now());
                        if let Some(project) = &mut app.project {
                            project.sync = sync;
                        }
                    },
                );
            }
            Action::Push => self.on_project(
                "Pushing",
                "Cannot push",
                |_, project, _| project.push(None),
                |app, _| {
                    app.view.last_fetch = Some(std::time::Instant::now());
                    app.refresh();
                },
            ),
            Action::Pull => self.on_project(
                "Pulling",
                "Cannot pull",
                |session, project, _| project.pull(session, None),
                |app, summary| {
                    app.view.last_fetch = Some(std::time::Instant::now());
                    if summary.version.is_none() && !summary.up_to_date {
                        app.notice = Some((
                            "The merge needs your decisions".to_owned(),
                            conflict_text(&summary.conflicts),
                            None,
                        ));
                        app.tab = Tab::Changes;
                    }
                    app.view.commits.clear();
                    app.refresh();
                },
            ),
            Action::Publish(url) => self.on_project(
                "Pushing",
                "Cannot publish the project",
                move |_, project, _| {
                    project.add_remote("origin", &url)?;
                    // A failed first push must not leave a remote behind, or
                    // the next attempt would find "origin" taken.
                    project.push(Some("origin")).inspect_err(|_| {
                        let _ = project.remove_remote("origin");
                    })
                },
                |app, _| {
                    app.dialog = None;
                    app.view.last_fetch = Some(std::time::Instant::now());
                    app.refresh();
                },
            ),
            Action::Save { summary, description } => {
                let message = match (summary.trim(), description.trim()) {
                    ("", "") => None,
                    ("", body) => Some(body.to_owned()),
                    (summary, "") => Some(summary.to_owned()),
                    (summary, body) => Some(format!("{summary}\n\n{body}")),
                };
                self.on_project(
                    "Saving",
                    "Cannot save",
                    move |session, project, _| project.save(session, message.as_deref()),
                    |app, _| {
                        app.view.summary.clear();
                        app.view.description.clear();
                        app.view.selected_commit = None;
                        app.refresh();
                    },
                );
            }
            Action::SwitchBranch(name) => {
                self.branch_menu = false;
                self.on_project(
                    "Switching branch",
                    "Cannot switch branch",
                    move |_, project, _| project.switch_branch(&name),
                    |app, _| {
                        app.view.selected_commit = None;
                        app.view.commits.clear();
                        app.refresh();
                    },
                );
            }
            Action::NewBranch(name) => self.on_project(
                "Creating branch",
                "Cannot create the branch",
                move |_, project, _| {
                    project.create_branch(&name, None)?;
                    project.switch_branch(&name)
                },
                |app, _| {
                    app.dialog = None;
                    app.refresh();
                },
            ),
            Action::DeleteBranch(name) => self.on_project(
                "Deleting branch",
                "Cannot delete the branch",
                move |_, project, _| project.delete_branch(&name, true),
                |app, ()| {
                    app.dialog = None;
                    app.refresh();
                },
            ),
            Action::Merge(branch) => self.on_project(
                "Merging",
                "Cannot merge",
                move |session, project, _| project.merge(session, &branch),
                |app, summary| {
                    app.dialog = None;
                    if summary.up_to_date {
                        app.notice = Some((
                            "Nothing to merge".to_owned(),
                            format!("{} has no versions this branch lacks.", summary.branch),
                            None,
                        ));
                    } else if summary.version.is_none() {
                        app.notice = Some((
                            "The merge needs your decisions".to_owned(),
                            conflict_text(&summary.conflicts),
                            None,
                        ));
                        app.tab = Tab::Changes;
                    }
                    app.view.selected_commit = None;
                    app.refresh();
                },
            ),
            Action::AbortMerge => self.on_project(
                "Abandoning merge",
                "Cannot abandon the merge",
                |_, project, _| project.abort_merge(),
                |app, ()| app.refresh(),
            ),
            Action::ShowCommit(id) => {
                let label = format!("Reading version {}", &id[..id.len().min(7)]);
                if self.worker.is_running(&label) {
                    return;
                }
                self.on_project(
                    &label,
                    "Cannot read the version",
                    move |_, project, _| project.show(&id),
                    |app, (commit, diff)| {
                        let id = commit.revision.as_str().to_owned();
                        if app.view.selected_commit.as_deref() == Some(id.as_str()) {
                            app.view.selected_commit_file = crate::data::first_file(&diff.files);
                        }
                        app.view.commits.insert(id, CommitView { commit, diff });
                    },
                );
            }
            Action::CheckAssets => self.on_project(
                "Checking assets",
                "Cannot check the assets",
                |session, project, _| Ok((project.scan_assets(session)?, project.check_assets(session)?)),
                |app, (scan, check)| {
                    app.view.scan = Some(scan);
                    app.view.assets = Some(check);
                },
            ),
            Action::ScanAssets => self.on_project(
                "Updating gitvmf.lock",
                "Cannot update gitvmf.lock",
                |session, project, _| {
                    let scan = project.scan_assets(session)?;
                    project.write_lock(&scan)?;
                    Ok((scan, project.check_assets(session)?))
                },
                |app, (scan, check)| {
                    app.view.scan = Some(scan);
                    app.view.assets = Some(check);
                    app.refresh();
                },
            ),
            Action::PullAssets => self.on_project(
                "Downloading assets",
                "Cannot download the assets",
                |session, project, _| Ok((project.pull_assets(session)?, project.scan_assets(session)?)),
                |app, (check, scan)| {
                    app.view.scan = Some(scan);
                    app.view.assets = Some(check);
                },
            ),
            Action::Compile(options) => {
                self.view.log.clear();
                self.view.compile_report = None;
                self.on_project(
                    "Compiling",
                    "Cannot compile",
                    move |session, project, progress| {
                        project.compile(session, &options, &mut |event| log_event(progress, event))
                    },
                    |app, report| app.view.compile_report = Some(report),
                );
            }
            Action::Release(options) => {
                self.view.log.clear();
                self.view.compile_report = None;
                self.on_project(
                    "Releasing",
                    "Cannot release",
                    move |session, project, progress| {
                        project.release(session, &options, &mut |event| log_event(progress, event))
                    },
                    |app, report| {
                        app.notice = Some((
                            format!("Released version {}", report.version),
                            format!("The archive is ready and the version is tagged {}.", report.tag),
                            Some(report.archive.clone()),
                        ));
                        app.view.compile_report = Some(report.compile);
                        app.view.release_version.clear();
                        app.refresh();
                    },
                );
            }
            Action::Export => self.on_project(
                "Exporting",
                "Cannot export",
                |_, project, _| project.export(None),
                |app, report| {
                    app.notice = Some((
                        "Export ready".to_owned(),
                        format!(
                            "Version {} with {} files. Send the zip to whoever helps: they unzip it, work in Hammer and make a snapshot.",
                            report.revision, report.files
                        ),
                        Some(report.path),
                    ));
                },
            ),
            Action::Snapshot(message) => {
                let Some(root) = self.root() else { return };
                self.worker.spawn("Making snapshot", move |session, _| {
                    let result = create_snapshot(session, &root, &message, None).map_err(|error| error.to_string());
                    finish("Cannot make the snapshot", result, |app, report| {
                        app.dialog = None;
                        app.notice = Some((
                            "Snapshot ready".to_owned(),
                            format!("{} changed files since version {}.", report.files.len(), report.base),
                            Some(report.path),
                        ));
                    })
                });
            }
            Action::ChooseImport => {
                if let Some(path) = pick_file("Import a snapshot", &[("gitvmf snapshot", &["gvsnap"])]) {
                    self.actions.push(Action::Import(path, AssetChoice::Ask));
                }
            }
            Action::Import(path, choice) => {
                let Some(root) = self.root() else { return };
                self.worker.spawn("Importing snapshot", move |session, _| {
                    let result = Project::open(session, &root).and_then(|project| project.import(session, &path, choice));
                    match result {
                        Err(ProjectError::AssetConflicts { files }) => Box::new(move |app: &mut App| {
                            app.dialog = Some(Dialog::AssetConflicts {
                                path,
                                files,
                                choice: AssetChoice::Mine,
                            });
                        }),
                        result => finish("Cannot import the snapshot", result.map_err(|e| e.to_string()), |app, report| {
                            app.dialog = None;
                            let text = match &report.version {
                                Some(version) => format!("Saved as version {version}, written by {}.", report.author),
                                None => "Some objects changed on both sides. Both versions are in the maps, in the visgroups gitvmf_conflict_ours and gitvmf_conflict_theirs: keep one of each in Hammer, then save.".to_owned(),
                            };
                            app.notice = Some((format!("Imported: {}", report.message), text, None));
                            app.refresh();
                        }),
                    }
                });
            }
            Action::InitProject(options) => {
                self.worker.spawn("Creating project", move |session, _| {
                    let result = Project::init(session, options).map_err(|error| error.to_string());
                    finish("Cannot create the project", result, |app, report| {
                        app.dialog = None;
                        app.actions.push(Action::OpenProject(report.root));
                    })
                });
            }
            Action::CloneProject { url, dir } => {
                self.worker.spawn("Cloning", move |session, _| {
                    let result = Project::clone_from(session, &url, &dir)
                        .map(|project| project.root().to_path_buf())
                        .map_err(|error| error.to_string());
                    finish("Cannot clone the project", result, |app, root| {
                        app.dialog = None;
                        app.actions.push(Action::OpenProject(root));
                    })
                });
            }
            Action::OpenInHammer(map) => self.open_in_hammer(&map),
            Action::Reveal(path) => reveal(&path),
            Action::Open(dialog) => {
                self.project_menu = false;
                self.branch_menu = false;
                self.dialog = Some(dialog);
            }
            Action::CheckUpdates { manual } => self.check_updates(manual),
            Action::InstallUpdate => self.install_update(),
            Action::LoadScene(key) => {
                let Some(root) = self.root() else { return };
                self.worker.spawn("Building the 3D view", move |session, _| {
                    let result = Project::open(session, &root)
                        .and_then(|project| match &key.commit {
                            Some(commit) => project.version_scene(commit, &key.path),
                            None => project.scene(None, None, &key.path),
                        })
                        .map(crate::viewer::Loaded::new)
                        .map_err(|error| error.to_string());
                    Box::new(move |app: &mut App| app.viewer.finish(key, result))
                });
            }
            Action::AddGame => {
                let Some(dir) =
                    pick_folder("Choose the game folder, the one with gameinfo.txt")
                else {
                    return;
                };
                self.worker.spawn("Adding a game", move |session, _| {
                    let result = dialogs::add_game(session, &dir);
                    finish("Cannot add this game", result, |app, (id, name)| {
                        if let Some(Dialog::NewProject {
                            games,
                            game,
                            game_chosen,
                            ..
                        }) = &mut app.dialog
                        {
                            *games = None;
                            *game = id;
                            *game_chosen = true;
                        } else {
                            app.notice = Some((
                                "Game added".to_owned(),
                                format!("{name} can now be chosen for your projects."),
                                None,
                            ));
                        }
                    })
                });
            }
            Action::SaveSettings { name, email, check_updates, appearance } => {
                self.set_appearance(appearance);
                self.worker.spawn("Saving settings", move |session, _| {
                    let result = dialogs::write_settings(session, &name, &email, check_updates);
                    finish("Cannot save the settings", result, |app, ()| {
                        app.dialog = None;
                        app.refresh();
                    })
                });
            }
        }
    }

    fn open_in_hammer(&mut self, map: &str) {
        let Some(project) = &self.project else { return };
        let Some(editor) = project.editor.clone() else {
            self.show_error(
                "Hammer was not found",
                format!(
                    "gitvmf did not find Hammer for {}. Set it in File > Options, or with: gitvmf config user set games.{}.hammer <path>",
                    project.game, project.game
                ),
            );
            return;
        };
        let path = project.root.join(map);
        let mut command = std::process::Command::new(&editor);
        command.arg(&path);
        if let Some(dir) = editor.parent() {
            command.current_dir(dir);
        }
        if let Err(error) = command.spawn() {
            self.show_error(
                "Cannot start Hammer",
                format!("{}: {error}", editor.display()),
            );
        }
    }

    fn check_updates(&mut self, manual: bool) {
        self.worker
            .spawn("Checking for updates", move |session, _| {
                let updater = Updater::new(&session.user().updates, session.user_config_path());
                if !manual && !updater.automatic {
                    return Box::new(|_: &mut App| {});
                }
                let result = updater.latest(if manual { 20 } else { 5 });
                Box::new(move |app: &mut App| match result {
                    Ok(manifest) => match manifest.into_new(VERSION) {
                        Some(manifest) => app.update = Some(manifest),
                        None if manual => {
                            app.notice = Some((
                                "gitvmf is up to date".to_owned(),
                                format!("You have the latest version ({VERSION})."),
                                None,
                            ));
                        }
                        None => {}
                    },
                    Err(error) if manual => {
                        app.show_error("Cannot check for updates", error.to_string())
                    }
                    Err(error) => tracing::debug!(%error, "update check failed"),
                })
            });
    }

    fn install_update(&mut self) {
        let Some(manifest) = self.update.clone() else {
            return;
        };
        self.worker.spawn("Updating gitvmf", move |_, _| {
            let result = (|| -> Result<PathBuf, String> {
                let exe = std::env::current_exe().map_err(|error| error.to_string())?;
                let dir = exe
                    .parent()
                    .ok_or("cannot find this program")?
                    .to_path_buf();
                let gui = exe
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("gitvmf-gui.exe")
                    .to_owned();
                let cli = if cfg!(windows) {
                    "gitvmf.exe"
                } else {
                    "gitvmf"
                };
                install_bundle(&manifest, "gui-portable", &dir, &[gui.as_str(), cli])
                    .map_err(|error| error.to_string())?;
                Ok(exe)
            })();
            finish("Cannot update gitvmf", result, |_, exe| {
                let _ = std::process::Command::new(exe).spawn();
                std::process::exit(0);
            })
        });
    }

    /// Reloads when the window gets the focus back, as files may have
    /// changed in Hammer meanwhile.
    fn watch_focus(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|input| input.viewport().focused.unwrap_or(true));
        if focused && !self.focused && !self.loading {
            self.actions.push(Action::Refresh);
        }
        self.focused = focused;
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let pressed = |modifiers, key| {
            ctx.input_mut(|input| input.consume_shortcut(&KeyboardShortcut::new(modifiers, key)))
        };
        if pressed(Modifiers::NONE, Key::F5) {
            self.actions.push(Action::Refresh);
        }
        if pressed(Modifiers::COMMAND, Key::O) {
            self.actions.push(Action::Open(Dialog::open_project()));
        }
        if self.project.is_none() {
            return;
        }
        for (key, tab) in [
            (Key::Num1, Tab::Changes),
            (Key::Num2, Tab::History),
            (Key::Num3, Tab::Assets),
            (Key::Num4, Tab::Build),
        ] {
            if pressed(Modifiers::COMMAND, key) {
                self.tab = tab;
            }
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::N) {
            self.actions.push(Action::Open(Dialog::NewBranch {
                name: String::new(),
            }));
        }
        if pressed(Modifiers::COMMAND, Key::P) {
            self.actions.push(Action::Push);
        }
        if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::P) {
            self.actions.push(Action::Pull);
        }
    }

    /// Applies the light or dark palette when the choice, or the system
    /// setting it follows, changes.
    fn sync_appearance(&mut self, ctx: &egui::Context) {
        let dark = match self.gui.appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => ctx.system_theme() == Some(egui::Theme::Dark),
        };
        if self.dark != Some(dark) {
            theme::apply(ctx, dark);
            self.dark = Some(dark);
        }
    }

    /// A folder (or a file in it) dropped on the window is opened or
    /// offered to be added.
    fn take_dropped_folder(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|input| {
            input.raw.dropped_files.iter().find_map(|file| {
                (!file.path().as_os_str().is_empty()).then(|| file.path().to_path_buf())
            })
        });
        if let Some(path) = dropped {
            let folder = if path.is_dir() {
                path
            } else {
                path.parent().map(Path::to_path_buf).unwrap_or(path)
            };
            self.actions.push(Action::OpenFolder(folder));
        }
    }

    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.gui.appearance = appearance;
        self.gui.save();
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.project {
            Some(project) => format!("{} - gitvmf", project.title),
            None => "gitvmf".to_owned(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        for apply in self.worker.drain() {
            apply(self);
        }
        self.sync_appearance(&ctx);
        ui.painter().rect_filled(ui.max_rect(), 0.0, theme::p().bg);
        let window = ui.max_rect();
        self.take_dropped_folder(&ctx);
        self.watch_focus(&ctx);
        self.shortcuts(&ctx);
        self.update_title(&ctx);

        egui::Panel::top("menu")
            .frame(
                Frame::new()
                    .fill(theme::p().bg)
                    .inner_margin(Margin::symmetric(6, 2)),
            )
            .show(ui, |ui| views::menu_bar(self, ui));
        egui::Panel::top("toolbar")
            .exact_size(toolbar::HEIGHT)
            .frame(Frame::new().fill(theme::p().toolbar_bg))
            .show(ui, |ui| toolbar::show(self, ui));
        if self.update.is_some() {
            egui::Panel::top("update")
                .frame(Frame::new())
                .show(ui, |ui| views::update_banner(self, ui));
        }
        if self.project.is_some() {
            egui::Panel::left("sidebar")
                .resizable(true)
                .default_size(300.0)
                .size_range(240.0..=520.0)
                .frame(
                    Frame::new()
                        .fill(theme::p().bg)
                        .stroke(Stroke::new(1.0, theme::p().border)),
                )
                .show(ui, |ui| views::sidebar(self, ui));
            egui::CentralPanel::default()
                .frame(theme::panel_frame())
                .show(ui, |ui| views::main_area(self, ui));
        } else {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(theme::p().bg_subtle))
                .show(ui, |ui| views::welcome(self, ui));
        }
        dialogs::show(self, &ctx);
        if ctx.input(|input| !input.raw.hovered_files.is_empty()) {
            drop_overlay(&ctx, window);
        }

        for action in std::mem::take(&mut self.actions) {
            self.run(action);
        }
        crate::previews::load(self);
        if !self.actions.is_empty() || !self.worker.running().is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
    }
}

/// Turns a background result into a change of the state, showing failures.
pub fn finish<T: Send + 'static>(
    failure: &'static str,
    result: Result<T, String>,
    done: impl FnOnce(&mut App, T) + Send + 'static,
) -> Apply {
    match result {
        Ok(value) => Box::new(move |app: &mut App| done(app, value)),
        Err(message) => Box::new(move |app: &mut App| app.show_error(failure, message)),
    }
}

fn log_event(progress: &Progress, event: gitvmf_core::compile::CompileEvent<'_>) {
    use gitvmf_core::compile::{CompileEvent, analyze_line};
    let line = match event {
        CompileEvent::Started { map, step, .. } => LogLine {
            text: format!("{step}: {map}"),
            issue: None,
            heading: true,
        },
        CompileEvent::Output { line, .. } => LogLine {
            text: line.to_owned(),
            issue: analyze_line(line),
            heading: false,
        },
    };
    progress.send(move |app| app.view.log.push(line));
}

fn conflict_text(files: &[String]) -> String {
    format!(
        "These files have conflicts: {}. Both versions of each conflicting object are in the map, in the visgroups gitvmf_conflict_ours and gitvmf_conflict_theirs. Open the map in Hammer, keep one of each (and take it out of those visgroups), then save.",
        files.join(", ")
    )
}

/// Shows a file or folder in the system file manager.
pub fn reveal(path: &Path) {
    let result = if cfg!(windows) {
        if path.is_file() {
            std::process::Command::new("explorer")
                .arg(format!("/select,{}", path.display()))
                .spawn()
        } else {
            std::process::Command::new("explorer").arg(path).spawn()
        }
    } else {
        let target = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        std::process::Command::new("xdg-open").arg(target).spawn()
    };
    if let Err(error) = result {
        tracing::warn!(%error, "cannot show the folder");
    }
}

/// Asks for a folder with the system dialog (Windows only; elsewhere the
/// folder is typed).
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        rfd::FileDialog::new().set_title(title).pick_folder()
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        None
    }
}

/// Asks for a file with the system dialog (Windows only).
pub fn pick_file(title: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        for (name, extensions) in filters {
            dialog = dialog.add_filter(*name, extensions);
        }
        dialog.pick_file()
    }
    #[cfg(not(windows))]
    {
        let _ = (title, filters);
        None
    }
}

/// Dims the window and says what dropping does while files are dragged
/// over it.
fn drop_overlay(ctx: &egui::Context, window: egui::Rect) {
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("drop"),
    ));
    painter.rect_filled(window, 0.0, egui::Color32::from_black_alpha(140));
    let card = egui::Rect::from_center_size(window.center(), egui::vec2(420.0, 96.0));
    painter.rect_filled(card, 8.0, theme::p().bg);
    painter.rect_stroke(
        card,
        8.0,
        egui::Stroke::new(2.0, theme::p().blue),
        egui::StrokeKind::Inside,
    );
    painter.text(
        card.center() - egui::vec2(0.0, 12.0),
        egui::Align2::CENTER_CENTER,
        "Drop a folder here",
        theme::strong(18.0),
        theme::p().text,
    );
    painter.text(
        card.center() + egui::vec2(0.0, 16.0),
        egui::Align2::CENTER_CENTER,
        "A project opens; any other folder can be added as one.",
        theme::body(12.5),
        theme::p().text_muted,
    );
}
