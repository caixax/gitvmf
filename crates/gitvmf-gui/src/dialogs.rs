//! Dialogs, errors and notices.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Frame, Id, Margin, Modal, Ui};
use gitvmf_core::Session;
use gitvmf_core::config::{UserConfig, set_value, unset_value};
use gitvmf_core::project::{FolderInfo, InitOptions, folder_for, inspect_folder};
use gitvmf_core::snapshot::AssetChoice;

use crate::app::{Action, App, reveal};
use crate::state::Appearance;
use crate::{theme, widgets};

/// An open dialog and what was typed in it.
pub enum Dialog {
    NewProject {
        folder: String,
        title: String,
        game: String,
        /// Whether the user picked the game (otherwise it is guessed).
        game_chosen: bool,
        /// Detected games as (id, name, game folder), once known.
        games: Option<Vec<Game>>,
        /// What the folder holds, and which folder that was.
        info: Option<(String, FolderInfo)>,
        /// Why the dialog opened, when it was not asked for.
        note: Option<String>,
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
        appearance: Appearance,
    },
    About,
}

impl Dialog {
    pub fn new_project() -> Dialog {
        Dialog::add_folder(String::new(), None)
    }

    /// The dialog that turns a folder into a project, for `folder`.
    pub fn add_folder(folder: String, note: Option<String>) -> Dialog {
        Dialog::NewProject {
            folder,
            title: String::new(),
            game: String::new(),
            game_chosen: false,
            games: None,
            info: None,
            note,
        }
    }

    /// Picks the game of a folder about to become a project, unless the
    /// user already did: the game whose install holds the folder, or the
    /// first game found.
    fn choose_game(&mut self) {
        let Dialog::NewProject {
            folder,
            game,
            game_chosen: false,
            games: Some(games),
            ..
        } = self
        else {
            return;
        };
        if let Some(id) = guess_game(Path::new(folder.trim()), games) {
            *game = id;
        } else if game.is_empty()
            && let Some((id, _, _)) = games.first()
        {
            *game = id.clone();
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

    pub fn settings(appearance: Appearance) -> Dialog {
        let user = Session::load()
            .map(|session| session.user().clone())
            .unwrap_or_default();
        Dialog::Settings {
            name: user.name.unwrap_or_default(),
            email: user.email.unwrap_or_default(),
            check_updates: user.updates.check,
            appearance,
        }
    }
}

/// Where new projects go unless the user picks another folder.
fn default_projects_folder() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|dirs| dirs.document_dir().map(|dir| dir.join("gitvmf")))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn run(action: Action) -> Outcome {
    Outcome::Run(Box::new(action))
}

enum Outcome {
    Keep,
    Close,
    Run(Box<Action>),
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
            app.actions.push(Action::OpenFolder(folder));
        }
        return;
    }
    if let Dialog::NewProject { games: None, .. } = dialog
        && !app.worker.is_running("Finding games")
    {
        app.worker.spawn("Finding games", |session, _| {
            let games: Vec<Game> = session
                .environment()
                .games
                .iter()
                .map(|game| (game.id.clone(), game.name.clone(), game.game_dir.clone()))
                .collect();
            Box::new(move |app: &mut App| {
                if let Some(Dialog::NewProject {
                    games: slot @ None, ..
                }) = &mut app.dialog
                {
                    *slot = Some(games);
                }
                if let Some(dialog) = &mut app.dialog {
                    dialog.choose_game();
                }
            })
        });
    }
    if let Dialog::NewProject { folder, info, .. } = &dialog {
        let wanted = folder.trim().to_owned();
        let known = info.as_ref().map(|(folder, _)| folder.as_str());
        if !wanted.is_empty()
            && known != Some(wanted.as_str())
            && !app.worker.is_running("Reading folder")
        {
            app.worker.spawn("Reading folder", move |_, _| {
                let found = inspect_folder(Path::new(&wanted));
                Box::new(move |app: &mut App| {
                    if let Some(Dialog::NewProject { info, .. }) = &mut app.dialog {
                        *info = Some((wanted, found));
                    }
                    if let Some(dialog) = &mut app.dialog {
                        dialog.choose_game();
                    }
                })
            });
        }
    }
    let quiet = [
        "Checking for updates",
        "Fetching",
        "Finding games",
        "Reading folder",
    ];
    let busy = !app
        .worker
        .running()
        .iter()
        .all(|task| quiet.contains(&task.as_str()));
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
            let action = *action;
            let keep_open = matches!(
                action,
                Action::NewBranch(_)
                    | Action::Publish(_)
                    | Action::InitProject(_)
                    | Action::CloneProject { .. }
                    | Action::Snapshot(_)
                    | Action::SaveSettings { .. }
                    | Action::AddGame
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
            game_chosen,
            games,
            info,
            note,
        } => {
            title(ui, "Add a map folder");
            if let Some(note) = note {
                widgets::banner(ui, widgets::Tone::Info, note, |_| {});
                ui.add_space(8.0);
            }
            widgets::muted(
                ui,
                "Choose the folder with your map sources (VMF files), new or one you have worked on for years. Nothing is moved: your maps, files and any git history stay where they are, and gitvmf saves a first version of them.",
            );
            ui.add_space(8.0);
            folder_field(ui, "Folder", folder);
            let inspected = info
                .as_ref()
                .filter(|(seen, _)| seen == folder.trim())
                .map(|(_, info)| info);
            let mut open_instead = None;
            if let Some(info) = inspected {
                if let Some(root) = &info.project {
                    widgets::banner(
                        ui,
                        widgets::Tone::Warning,
                        &format!(
                            "This folder is already part of the project in {}.",
                            root.display()
                        ),
                        |ui| {
                            if ui.button("Open it instead").clicked() {
                                open_instead = Some(root.clone());
                            }
                        },
                    );
                } else {
                    let maps = match info.maps.len() {
                        0 => "No VMF files here yet. You can still add the folder and save maps into it from Hammer.".to_owned(),
                        count => {
                            let shown: Vec<&str> = info.maps.iter().take(5).map(String::as_str).collect();
                            let more = if count > 5 { format!(" and {} more", count - 5) } else { String::new() };
                            let noun = if count == 1 { "map" } else { "maps" };
                            format!("Found {count} {noun}: {}{more}.", shown.join(", "))
                        }
                    };
                    widgets::muted(ui, maps);
                    if info.history {
                        widgets::muted(
                            ui,
                            "It already has a git history, which is kept; gitvmf adds its versions on top.",
                        );
                    }
                }
                ui.add_space(6.0);
            }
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
                        .find(|(id, _, _)| id == game)
                        .map_or_else(|| game.clone(), |(_, name, _)| name.clone());
                    egui::ComboBox::from_id_salt("game")
                        .selected_text(shown)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for (id, name, _) in list.iter() {
                                if ui
                                    .selectable_value(game, id.clone(), format!("{name} ({id})"))
                                    .clicked()
                                {
                                    *game_chosen = true;
                                }
                            }
                        });
                    if ui
                        .link("Game not listed? Choose its folder")
                        .on_hover_text("Any Source game or mod: the folder with gameinfo.txt")
                        .clicked()
                    {
                        return run(Action::AddGame);
                    }
                    if list.is_empty() {
                        widgets::muted(
                            ui,
                            "No games found. Type the game folder name, for example hl2mp.",
                        );
                        if ui
                            .add(egui::TextEdit::singleline(game).hint_text("hl2mp"))
                            .changed()
                        {
                            *game_chosen = true;
                        }
                    }
                }
            }
            if let Some(root) = open_instead {
                return run(Action::OpenProject(root));
            }
            let in_project = inspected.is_some_and(|info| info.project.is_some());
            let ready =
                !folder.trim().is_empty() && !game.trim().is_empty() && !busy && !in_project;
            match actions(ui, if busy { "Adding..." } else { "Add folder" }, ready) {
                (true, _) => run(Action::InitProject(InitOptions {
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
                (true, _) => run(Action::OpenFolder(PathBuf::from(folder.trim()))),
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
                (true, _) => run(Action::CloneProject {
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
                (true, _) => run(Action::NewBranch(name.trim().to_owned())),
                _ if enter => run(Action::NewBranch(name.trim().to_owned())),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::DeleteBranch { name } => {
            title(ui, "Delete the branch?");
            ui.add(egui::Label::new(format!("{name} and its versions that are not on another branch will be gone. This cannot be undone.")).wrap());
            match actions(ui, "Delete", !busy) {
                (true, _) => run(Action::DeleteBranch(name.clone())),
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
                .stroke(egui::Stroke::new(1.0, theme::p().border))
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
                (true, _) => run(Action::Merge(branch.clone().unwrap_or_default())),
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
                (true, _) => run(Action::Publish(url.trim().to_owned())),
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
                (true, _) => run(Action::Snapshot(message.trim().to_owned())),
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
                .fill(theme::p().bg_subtle)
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
                (true, _) => run(Action::Import(path.clone(), *choice)),
                (_, true) => Outcome::Close,
                _ => Outcome::Keep,
            }
        }
        Dialog::Settings {
            name,
            email,
            check_updates,
            appearance,
        } => {
            title(ui, "Options");
            field(ui, "Name", name, "shown with every version you save");
            field(ui, "Email", email, "you@example.com");
            ui.label(egui::RichText::new("Appearance").font(theme::strong(12.0)));
            ui.horizontal(|ui| {
                ui.radio_value(appearance, Appearance::System, "Follow the system");
                ui.radio_value(appearance, Appearance::Light, "Light");
                ui.radio_value(appearance, Appearance::Dark, "Dark");
            });
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Games").font(theme::strong(12.0)));
            widgets::muted(
                ui,
                "Steam games and mods are found on their own. Add any other Source game or mod by its folder.",
            );
            if ui.button("Add a game...").clicked() {
                return run(Action::AddGame);
            }
            ui.add_space(6.0);
            ui.checkbox(
                check_updates,
                "Check for new versions of gitvmf when it starts",
            );
            match actions(ui, "Save", !busy) {
                (true, _) => run(Action::SaveSettings {
                    name: name.clone(),
                    email: email.clone(),
                    check_updates: *check_updates,
                    appearance: *appearance,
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

/// Adds the game in `dir` (the folder with gameinfo.txt) to `user.toml`,
/// named after its folder. Returns its id and name.
pub fn add_game(session: &Session, dir: &Path) -> Result<(String, String), String> {
    if !dir.join("gameinfo.txt").is_file() {
        return Err(format!(
            "{} has no gameinfo.txt. Choose the folder of the game itself, for example the hl2mp folder inside Half-Life 2 Deathmatch.",
            dir.display()
        ));
    }
    let id = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(format!(
            "The folder name '{id}' cannot be used as a game id: use letters, digits, '_', '-' or '.'."
        ));
    }
    let name = gitvmf_core::detect::read_game_info(dir)
        .name
        .unwrap_or_else(|| id.clone());
    let path = session
        .user_config_path()
        .map(Path::to_path_buf)
        .or_else(UserConfig::default_path)
        .ok_or("cannot find where the settings are kept")?;
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    let check = |text: &str| UserConfig::from_toml(text).map(drop);
    for (field, value) in [
        ("game_dir", dir.to_string_lossy().into_owned()),
        ("name", name.clone()),
    ] {
        text = set_value(&text, &format!("games.{id}.{field}"), &value, check)
            .map_err(|error| error.to_string())?;
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&path, text)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok((id, name))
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
        .fill(theme::p().bg)
        .stroke(egui::Stroke::new(1.0, theme::p().border))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(22, 18))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: egui::Color32::from_black_alpha(50),
        })
}

/// A detected game: id, name and game folder.
pub type Game = (String, String, Option<PathBuf>);

/// The game whose install folder holds `folder`, such as the HL2DM install
/// for its `hl2mp/mapsrc`.
fn guess_game(folder: &Path, games: &[Game]) -> Option<String> {
    let key = |path: &Path| path.to_string_lossy().replace('\\', "/").to_lowercase();
    let folder = key(folder);
    if folder.is_empty() {
        return None;
    }
    games
        .iter()
        .filter_map(|(id, _, dir)| {
            let install = dir.as_deref()?.parent()?;
            let install = key(install);
            (folder == install || folder.starts_with(&format!("{install}/")))
                .then(|| (install.len(), id.clone()))
        })
        .max()
        .map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_guessed_from_where_the_folder_is() {
        let games: Vec<Game> = vec![
            (
                "hl2mp".into(),
                "HL2DM".into(),
                Some(PathBuf::from(
                    "D:/Steam/steamapps/common/Half-Life 2 Deathmatch/hl2mp",
                )),
            ),
            (
                "cstrike".into(),
                "CS:S".into(),
                Some(PathBuf::from(
                    "D:/Steam/steamapps/common/Counter-Strike Source/cstrike",
                )),
            ),
        ];
        let guess = |folder: &str| guess_game(Path::new(folder), &games);
        assert_eq!(
            guess("D:\\Steam\\steamapps\\common\\Counter-Strike Source\\cstrike\\mapsrc")
                .as_deref(),
            Some("cstrike")
        );
        assert_eq!(
            guess("d:/steam/steamapps/common/half-life 2 deathmatch/sdk_content/mapsrc").as_deref(),
            Some("hl2mp")
        );
        assert_eq!(guess("C:/maps/kz_cave"), None);
        assert_eq!(guess(""), None);
    }
}
