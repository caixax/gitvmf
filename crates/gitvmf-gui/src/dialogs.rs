//! Dialogs, errors and notices.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Frame, Id, Margin, Modal, Ui};
use gitvmf_core::Session;
use gitvmf_core::config::{UserConfig, set_value, unset_value};
use gitvmf_core::project::{InitOptions, folder_for};
use gitvmf_core::snapshot::AssetChoice;

use crate::app::{Action, App, reveal};
use crate::{theme, widgets};

/// An open dialog and what was typed in it.
pub enum Dialog {
    NewProject {
        folder: String,
        title: String,
        game: String,
        /// Detected games as (id, name), once known.
        games: Option<Vec<(String, String)>>,
    },
    OpenProject {
        folder: String,
    },
    CloneProject {
        url: String,
        folder: String,
    },
    NewBranch {
        name: String,
    },
    DeleteBranch {
        name: String,
    },
    Merge {
        branch: Option<String>,
    },
    Publish {
        url: String,
    },
    Snapshot {
        message: String,
    },
    AssetConflicts {
        path: PathBuf,
        files: Vec<String>,
        choice: AssetChoice,
    },
    Settings {
        name: String,
        email: String,
        check_updates: bool,
    },
    About,
}

impl Dialog {
    pub fn new_project() -> Dialog {
        Dialog::NewProject {
            folder: String::new(),
            title: String::new(),
            game: String::new(),
            games: None,
        }
    }

    pub fn open_project() -> Dialog {
        Dialog::OpenProject {
            folder: String::new(),
        }
    }

    pub fn clone_project() -> Dialog {
        Dialog::CloneProject {
            url: String::new(),
            folder: default_projects_folder().display().to_string(),
        }
    }

    pub fn settings() -> Dialog {
        let user = Session::load()
            .map(|session| session.user().clone())
            .unwrap_or_default();
        Dialog::Settings {
            name: user.name.unwrap_or_default(),
            email: user.email.unwrap_or_default(),
            check_updates: user.updates.check,
        }
    }
}

/// Where new projects go unless the user picks another folder.
fn default_projects_folder() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|dirs| dirs.document_dir().map(|dir| dir.join("gitvmf")))
        .unwrap_or_else(|| PathBuf::from("."))
}

enum Outcome {
    Keep,
    Close,
    Run(Action),
}

/// Shows the error, the notice, or the open dialog.
pub fn show(app: &mut App, ctx: &egui::Context) {
    if let Some((title, message)) = &app.error {
        let mut close = false;
        let response = Modal::new(Id::unique("error"))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(egui::RichText::new(title).font(theme::strong(16.0)));
                ui.add_space(8.0);
                ui.add(egui::Label::new(message).wrap());
                footer(ui, |ui| {
                    close = ui.add(theme::primary_button("Close")).clicked()
                });
            });
        if close || response.should_close() {
            app.error = None;
        }
        return;
    }
    if let Some((title, message, path)) = &app.notice {
        let mut close = false;
        let mut open = None;
        let response = Modal::new(Id::unique("notice"))
            .frame(modal_frame())
            .show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(egui::RichText::new(title).font(theme::strong(16.0)));
                ui.add_space(8.0);
                ui.add(egui::Label::new(message).wrap());
                footer(ui, |ui| {
                    close = ui.add(theme::primary_button("OK")).clicked();
                    if let Some(path) = path
                        && ui.button("Show in Explorer").clicked()
                    {
                        open = Some(path.clone());
                    }
                });
            });
        if let Some(path) = open {
            reveal(&path);
        }
        if close || response.should_close() {
            app.notice = None;
        }
        return;
    }
    let Some(mut dialog) = app.dialog.take() else {
        return;
    };
    if let Dialog::OpenProject { .. } = dialog
        && cfg!(windows)
    {
        if let Some(folder) = crate::app::pick_folder("Open a project folder") {
            app.actions.push(Action::OpenProject(folder));
        }
        return;
    }
    if let Dialog::NewProject { games: None, .. } = dialog
        && !app.worker.is_running("Finding games")
    {
        app.worker.spawn("Finding games", |session, _| {
            let games: Vec<(String, String)> = session
                .environment()
                .games
                .iter()
                .map(|game| (game.id.clone(), game.name.clone()))
                .collect();
            Box::new(move |app: &mut App| {
                if let Some(Dialog::NewProject {
                    games: slot @ None,
                    game,
                    ..
                }) = &mut app.dialog
                {
                    if game.is_empty()
                        && let Some((id, _)) = games.first()
                    {
                        *game = id.clone();
                    }
                    *slot = Some(games);
                }
            })
        });
    }
    let busy = !app
        .worker
        .running()
        .iter()
        .all(|task| task == "Checking for updates" || task == "Fetching");
    let mut outcome = Outcome::Keep;
    let response = Modal::new(Id::unique("dialog"))
        .frame(modal_frame())
        .show(ctx, |ui| {
            ui.set_width(480.0);
            outcome = body(app, &mut dialog, ui, busy);
        });
    if response.should_close() && !busy {
        outcome = Outcome::Close;
    }
    match outcome {
        Outcome::Keep => app.dialog = Some(dialog),
        Outcome::Close => {}
        Outcome::Run(action) => {
            let keep_open = matches!(
                action,
                Action::NewBranch(_)
                    | Action::Publish(_)
                    | Action::InitProject(_)
                    | Action::CloneProject { .. }
                    | Action::Snapshot(_)
                    | Action::SaveSettings { .. }
                    | Action::DeleteBranch(_)
                    | Action::Merge(_)
            );
            if keep_open {
                app.dialog = Some(dialog);
            }
            app.actions.push(action);
        }
    }
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::strong(16.0)));
    ui.add_space(10.0);
}

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> egui::Response {
    ui.label(egui::RichText::new(label).font(theme::strong(12.0)));
    let response = ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
    ui.add_space(6.0);
    response
}

fn folder_field(ui: &mut Ui, label: &str, value: &mut String) {
    ui.label(egui::RichText::new(label).font(theme::strong(12.0)));
    ui.horizontal(|ui| {
        let browse = cfg!(windows);
        let width = ui.available_width() - if browse { 80.0 } else { 0.0 };
        ui.add(egui::TextEdit::singleline(value).desired_width(width));
        if browse
            && ui.button("Choose...").clicked()
            && let Some(folder) = crate::app::pick_folder(label)
        {
            *value = folder.display().to_string();
        }
    });
    ui.add_space(6.0);
}

/// The buttons row: right aligned, the first added is rightmost.
fn footer(ui: &mut Ui, buttons: impl FnOnce(&mut Ui)) {
    ui.add_space(14.0);
    widgets::rule(ui);
    ui.add_space(10.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), buttons);
}

/// A primary and a cancel button; returns (primary clicked, cancel clicked).
fn actions(ui: &mut Ui, label: &str, enabled: bool) -> (bool, bool) {
    let mut result = (false, false);
    footer(ui, |ui| {
        result.0 = ui
            .add_enabled(enabled, theme::primary_button(label))
            .clicked();
        result.1 = ui.button("Cancel").clicked();
    });
    result
}

fn body(app: &App, dialog: &mut Dialog, ui: &mut Ui, busy: bool) -> Outcome {
    match dialog {
        Dialog::NewProject {
            folder,
            title: name,
            game,
            games,
        } => {
            title(ui, "Create a new project");
            widgets::muted(
                ui,
                "Choose the folder with your map sources (VMF files). gitvmf finds the maps in it and saves a first version.",
            );
            ui.add_space(8.0);
            folder_field(ui, "Folder", folder);
            let placeholder = Path::new(folder.trim())
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            field(ui, "Title", name, &placeholder);
            ui.label(egui::RichText::new("Game").font(theme::strong(12.0)));
            match games {
                None => {
                    widgets::muted(ui, "Looking for installed games...");
                }
                Some(list) => {
                    let shown = list
                        .iter()
                        .find(|(id, _)| id == game)
                        .map_or_else(|| game.clone(), |(_, name)| name.clone());
                    egui::ComboBox::from_id_salt("game")
                        .selected_text(shown)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for (id, name) in list.iter() {
                                ui.selectable_value(game, id.clone(), format!("{name} ({id})"));
                            }
                        });
                    if list.is_empty() {
                        widgets::muted(
                            ui,
                            "No games found. Type the game folder name, for example hl2mp.",
                        );
                        ui.add(egui::TextEdit::singleline(game).hint_text("hl2mp"));
                    }
                }
            }
            let ready = !folder.trim().is_empty() && !game.trim().is_empty() && !busy;
            match actions(
                ui,
                if busy {
                    "Creating..."
                } else {
                    "Create project"
                },
                ready,
            ) {
                (true, _) => Outcome::Run(Action::InitProject(InitOptions {
                    dir: PathBuf::from(folder.trim()),
                    title: (!name.trim().is_empty()).then(|| name.trim().to_owned()),
                    game: Some(game.trim().to_owned()),
                    maps: Vec::new(),
                })),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::OpenProject { folder } => {
            title(ui, "Open a project");
            field(ui, "Project folder", folder, "the folder with gitvmf.toml");
            match actions(ui, "Open", !folder.trim().is_empty()) {
                (true, _) => Outcome::Run(Action::OpenProject(PathBuf::from(folder.trim()))),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::CloneProject { url, folder } => {
            title(ui, "Clone a project");
            widgets::muted(
                ui,
                "Copy a project from GitHub, Forgejo, Gitea or any git server. You may be asked to sign in.",
            );
            ui.add_space(8.0);
            field(ui, "Address", url, "https://github.com/you/kz_cave.git");
            folder_field(ui, "Into the folder", folder);
            let target = Path::new(folder.trim()).join(folder_for(url.trim()));
            if !url.trim().is_empty() {
                widgets::muted(ui, format!("The project goes to {}", target.display()));
            }
            let ready = !url.trim().is_empty() && !folder.trim().is_empty() && !busy;
            match actions(ui, if busy { "Cloning..." } else { "Clone" }, ready) {
                (true, _) => Outcome::Run(Action::CloneProject {
                    url: url.trim().to_owned(),
                    dir: target,
                }),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::NewBranch { name } => {
            let current = app
                .project
                .as_ref()
                .map_or("", |project| project.branch())
                .to_owned();
            title(ui, "Create a branch");
            let response = field(ui, "Name", name, "lights");
            response.request_focus();
            widgets::muted(
                ui,
                format!(
                    "The branch starts from {current} and becomes the current branch. Unsaved changes stay with you."
                ),
            );
            let ready = !name.trim().is_empty() && !busy;
            let enter = ready && ui.input(|input| input.key_pressed(egui::Key::Enter));
            match actions(ui, "Create branch", ready) {
                (true, _) => Outcome::Run(Action::NewBranch(name.trim().to_owned())),
                _ if enter => Outcome::Run(Action::NewBranch(name.trim().to_owned())),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::DeleteBranch { name } => {
            title(ui, "Delete the branch?");
            ui.add(egui::Label::new(format!("{name} and its versions that are not on another branch will be gone. This cannot be undone.")).wrap());
            match actions(ui, "Delete", !busy) {
                (true, _) => Outcome::Run(Action::DeleteBranch(name.clone())),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::Merge { branch } => {
            let current = app
                .project
                .as_ref()
                .map_or("", |project| project.branch())
                .to_owned();
            title(ui, &format!("Merge into {current}"));
            widgets::muted(
                ui,
                "Maps are merged object by object. Objects changed differently on both branches are kept twice, in conflict visgroups, for you to choose in Hammer.",
            );
            ui.add_space(8.0);
            Frame::new()
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(4)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let branches = app
                                .project
                                .as_ref()
                                .map(|project| project.branches.clone())
                                .unwrap_or_default();
                            for info in branches.iter().filter(|info| !info.current) {
                                let selected = branch.as_deref() == Some(info.name.as_str());
                                let row = widgets::list_row(
                                    ui,
                                    30.0,
                                    selected,
                                    false,
                                    |painter, rect, text| {
                                        painter.text(
                                            egui::pos2(rect.left() + 12.0, rect.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            &info.name,
                                            theme::body(13.0),
                                            text,
                                        );
                                    },
                                );
                                if row.clicked() {
                                    *branch = Some(info.name.clone());
                                }
                            }
                        });
                });
            let label = match branch {
                Some(name) => format!("Merge {name} into {current}"),
                None => "Merge".to_owned(),
            };
            match actions(ui, &label, branch.is_some() && !busy) {
                (true, _) => Outcome::Run(Action::Merge(branch.clone().unwrap_or_default())),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::Publish { url } => {
            title(ui, "Publish the project");
            widgets::muted(
                ui,
                "Create an empty repository on GitHub, Forgejo or Gitea (no README, license or .gitignore), then paste its address here.",
            );
            ui.add_space(8.0);
            field(ui, "Address", url, "https://github.com/you/kz_cave.git");
            let ready = !url.trim().is_empty() && !busy;
            match actions(ui, if busy { "Publishing..." } else { "Publish" }, ready) {
                (true, _) => Outcome::Run(Action::Publish(url.trim().to_owned())),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::Snapshot { message } => {
            title(ui, "Make a snapshot");
            widgets::muted(
                ui,
                "Packs every file changed since the last saved version (or since the export you work in) into a .gvsnap file to send back.",
            );
            ui.add_space(8.0);
            field(
                ui,
                "What did you change?",
                message,
                "New room behind the door",
            );
            match actions(ui, "Make snapshot", !message.trim().is_empty() && !busy) {
                (true, _) => Outcome::Run(Action::Snapshot(message.trim().to_owned())),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::AssetConflicts {
            path,
            files,
            choice,
        } => {
            title(ui, "Assets changed on both sides");
            widgets::muted(
                ui,
                "These files changed both in your project and in the snapshot:",
            );
            ui.add_space(4.0);
            Frame::new()
                .fill(theme::BG_SUBTLE)
                .inner_margin(Margin::same(8))
                .corner_radius(4)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .max_height(140.0)
                        .show(ui, |ui| {
                            for file in files.iter() {
                                ui.label(egui::RichText::new(file).font(theme::mono(12.0)));
                            }
                        });
                });
            ui.add_space(8.0);
            ui.radio_value(choice, AssetChoice::Mine, "Keep mine");
            ui.radio_value(choice, AssetChoice::Theirs, "Take theirs");
            ui.radio_value(
                choice,
                AssetChoice::Both,
                "Keep both: their materials and sounds get a new name, used by what they changed",
            );
            match actions(ui, "Import", !busy) {
                (true, _) => Outcome::Run(Action::Import(path.clone(), *choice)),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::Settings {
            name,
            email,
            check_updates,
        } => {
            title(ui, "Options");
            field(ui, "Name", name, "shown with every version you save");
            field(ui, "Email", email, "you@example.com");
            ui.checkbox(
                check_updates,
                "Check for new versions of gitvmf when it starts",
            );
            match actions(ui, "Save", !busy) {
                (true, _) => Outcome::Run(Action::SaveSettings {
                    name: name.clone(),
                    email: email.clone(),
                    check_updates: *check_updates,
                }),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::About => {
            title(ui, "gitvmf");
            ui.label(format!("Version {}", crate::app::VERSION));
            ui.add_space(4.0);
            widgets::muted(
                ui,
                "Version control for Source engine map projects made with Hammer.",
            );
            let mut close = false;
            footer(ui, |ui| {
                close = ui.add(theme::primary_button("Close")).clicked()
            });
            if close { Outcome::Close } else { Outcome::Keep }
        }
    }
}

/// Writes the options to `user.toml`.
pub fn write_settings(
    session: &Session,
    name: &str,
    email: &str,
    check_updates: bool,
) -> Result<(), String> {
    let path = session
        .user_config_path()
        .map(Path::to_path_buf)
        .or_else(UserConfig::default_path)
        .ok_or("cannot find where the settings are kept")?;
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    let check = |text: &str| UserConfig::from_toml(text).map(drop);
    for (key, value) in [("name", name.trim()), ("email", email.trim())] {
        text = if value.is_empty() {
            unset_value(&text, key).map(|(text, _)| text)
        } else {
            set_value(&text, key, value, check)
        }
        .map_err(|error| error.to_string())?;
    }
    if check_updates != session.user().updates.check {
        text = set_value(
            &text,
            "updates.check",
            if check_updates { "true" } else { "false" },
            check,
        )
        .map_err(|error| error.to_string())?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    }
    std::fs::write(&path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn modal_frame() -> Frame {
    Frame::new()
        .fill(theme::BG)
        .stroke(egui::Stroke::new(1.0, theme::BORDER))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(22, 18))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: egui::Color32::from_black_alpha(50),
        })
}
