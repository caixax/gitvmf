//! The views of the main window.

mod assets;
mod build;
mod changes;
mod diff;
mod history;

use eframe::egui::{self, Frame, Margin, Ui};

use crate::app::{Action, App, Tab};
use crate::dialogs::Dialog;
use crate::state::Appearance;
use crate::widgets::{self, Tone};
use crate::{icons, theme};

pub fn menu_bar(app: &mut App, ui: &mut Ui) {
    let has_project = app.project.is_some();
    let mut actions = Vec::new();
    let mut appearance = None;
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("File", |ui| {
            item(ui, "Add a map folder...", None, true, || {
                actions.push(Action::Open(Dialog::new_project()))
            });
            item(ui, "Open project...", Some("Ctrl+O"), true, || {
                actions.push(Action::Open(Dialog::open_project()))
            });
            item(ui, "Clone project...", None, true, || {
                actions.push(Action::Open(Dialog::clone_project()))
            });
            let recent: Vec<_> = app.gui.recent.iter().take(10).cloned().collect();
            ui.add_enabled_ui(!recent.is_empty(), |ui| {
                ui.menu_button("Open recent", |ui| {
                    for root in &recent {
                        let name = root.file_name().map_or_else(
                            || root.display().to_string(),
                            |name| name.to_string_lossy().into_owned(),
                        );
                        let button =
                            egui::Button::new(name).shortcut_text(root.display().to_string());
                        if ui.add(button).clicked() {
                            actions.push(Action::OpenProject(root.clone()));
                        }
                    }
                    ui.separator();
                    if ui.button("Clear the list").clicked() {
                        actions.push(Action::ClearRecent);
                    }
                });
            });
            ui.separator();
            item(ui, "Export for a helper...", None, has_project, || {
                actions.push(Action::Export)
            });
            item(ui, "Make a snapshot...", None, has_project, || {
                actions.push(Action::Open(Dialog::Snapshot {
                    message: String::new(),
                }))
            });
            item(ui, "Import a snapshot...", None, has_project, || {
                actions.push(Action::ChooseImport)
            });
            ui.separator();
            item(ui, "Options...", None, true, || {
                actions.push(Action::Open(Dialog::settings(app.gui.appearance)))
            });
            ui.separator();
            if ui.button("Exit").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.menu_button("View", |ui| {
            for (tab, label, key) in [
                (Tab::Changes, "Changes", "Ctrl+1"),
                (Tab::History, "History", "Ctrl+2"),
                (Tab::Assets, "Assets", "Ctrl+3"),
                (Tab::Build, "Build", "Ctrl+4"),
            ] {
                if ui
                    .add_enabled(has_project, egui::Button::new(label).shortcut_text(key))
                    .clicked()
                {
                    app.tab = tab;
                }
            }
            ui.separator();
            ui.menu_button("Appearance", |ui| {
                for (choice, label) in [
                    (Appearance::System, "Follow the system"),
                    (Appearance::Light, "Light"),
                    (Appearance::Dark, "Dark"),
                ] {
                    if ui.radio(app.gui.appearance == choice, label).clicked() {
                        appearance = Some(choice);
                    }
                }
            });
            ui.separator();
            item(ui, "Refresh", Some("F5"), has_project, || {
                actions.push(Action::Refresh)
            });
        });
        ui.menu_button("Project", |ui| {
            item(ui, "Push", Some("Ctrl+P"), has_project, || {
                actions.push(Action::Push)
            });
            item(ui, "Pull", Some("Ctrl+Shift+P"), has_project, || {
                actions.push(Action::Pull)
            });
            item(ui, "Fetch", None, has_project, || {
                actions.push(Action::Fetch)
            });
            ui.separator();
            let root = app.project.as_ref().map(|project| project.root.clone());
            item(ui, "Show in Explorer", None, has_project, || {
                if let Some(root) = root {
                    actions.push(Action::Reveal(root));
                }
            });
            let first_map = app
                .project
                .as_ref()
                .and_then(|project| project.maps.first().cloned());
            item(
                ui,
                "Open the map in Hammer",
                None,
                first_map.is_some(),
                || {
                    if let Some(map) = first_map {
                        actions.push(Action::OpenInHammer(map));
                    }
                },
            );
            ui.separator();
            item(ui, "Check assets", None, has_project, || {
                app.tab = Tab::Assets;
                actions.push(Action::CheckAssets);
            });
            item(ui, "Compile and release", None, has_project, || {
                app.tab = Tab::Build
            });
        });
        ui.menu_button("Branch", |ui| {
            item(
                ui,
                "New branch...",
                Some("Ctrl+Shift+N"),
                has_project,
                || {
                    actions.push(Action::Open(Dialog::NewBranch {
                        name: String::new(),
                    }));
                },
            );
            item(
                ui,
                "Merge into current branch...",
                None,
                has_project,
                || {
                    actions.push(Action::Open(Dialog::Merge { branch: None }));
                },
            );
            let merging = app
                .project
                .as_ref()
                .is_some_and(|project| project.merge.is_some());
            item(ui, "Abandon the merge", None, merging, || {
                actions.push(Action::AbortMerge)
            });
        });
        ui.menu_button("Help", |ui| {
            let ctx = ui.ctx().clone();
            item(ui, "Documentation", None, true, || {
                ctx.open_url(egui::OpenUrl::new_tab(
                    "https://github.com/caixax/gitvmf/tree/main/docs",
                ));
            });
            item(ui, "Check for updates", None, true, || {
                actions.push(Action::CheckUpdates { manual: true })
            });
            ui.separator();
            item(ui, "About gitvmf", None, true, || {
                actions.push(Action::Open(Dialog::About))
            });
        });
    });
    if let Some(choice) = appearance {
        app.set_appearance(choice);
    }
    app.actions.extend(actions);
}

fn item(ui: &mut Ui, label: &str, shortcut: Option<&str>, enabled: bool, on_click: impl FnOnce()) {
    let mut button = egui::Button::new(label);
    if let Some(shortcut) = shortcut {
        button = button.shortcut_text(shortcut);
    }
    if ui.add_enabled(enabled, button).clicked() {
        on_click();
    }
}

pub fn update_banner(app: &mut App, ui: &mut Ui) {
    let Some(update) = &app.update else { return };
    let text = format!(
        "gitvmf {} is available. You have {}.",
        update.version,
        crate::app::VERSION
    );
    let notes = update.notes.clone();
    let mut actions = Vec::new();
    let mut dismiss = false;
    let installing = app.worker.is_running("Updating gitvmf");
    widgets::banner(ui, Tone::Info, &text, |ui| {
        if ui.button("Later").clicked() {
            dismiss = true;
        }
        if let Some(notes) = &notes
            && ui.button("What is new").clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(notes));
        }
        let label = if installing {
            "Updating..."
        } else {
            "Update and restart"
        };
        if ui
            .add_enabled(!installing, theme::primary_button(label))
            .clicked()
        {
            actions.push(Action::InstallUpdate);
        }
    });
    if dismiss {
        app.update = None;
    }
    app.actions.extend(actions);
}

pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let changes = app
        .project
        .as_ref()
        .map_or(0, |project| project.status.changes.len());
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut selected = app.tab.index();
    widgets::tabs(
        ui,
        &[
            ("Changes", Some(changes)),
            ("History", None),
            ("Assets", None),
            ("Build", None),
        ],
        &mut selected,
    );
    ui.spacing_mut().item_spacing.y = 0.0;
    let tab = Tab::ALL[selected];
    if tab != app.tab {
        app.tab = tab;
        if tab == Tab::Assets && app.view.assets.is_none() {
            app.actions.push(Action::CheckAssets);
        }
    }
    match app.tab {
        Tab::Changes => changes::sidebar(app, ui),
        Tab::History => history::sidebar(app, ui),
        Tab::Assets => assets::sidebar(app, ui),
        Tab::Build => build::sidebar(app, ui),
    }
}

pub fn main_area(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else { return };
    let mut actions = Vec::new();
    for warning in &project.warnings {
        widgets::banner(ui, Tone::Warning, warning, |_| {});
    }
    if let Some(merge) = &project.merge {
        let text = format!(
            "{merge} is open. Fix the conflicting objects in Hammer (visgroups gitvmf_conflict_ours and gitvmf_conflict_theirs), then save to finish."
        );
        widgets::banner(ui, Tone::Warning, &text, |ui| {
            if ui.button("Abandon the merge").clicked() {
                actions.push(Action::AbortMerge);
            }
        });
    }
    app.actions.extend(actions);
    match app.tab {
        Tab::Changes => changes::main(app, ui),
        Tab::History => history::main(app, ui),
        Tab::Assets => assets::main(app, ui),
        Tab::Build => build::main(app, ui),
    }
}

pub fn welcome(app: &mut App, ui: &mut Ui) {
    if app.loading {
        ui.centered_and_justified(|ui| {
            widgets::muted(ui, "Opening the project...");
        });
        return;
    }
    let mut actions = Vec::new();
    ui.add_space((ui.available_height() * 0.16).min(120.0));
    ui.vertical_centered(|ui| {
        ui.set_max_width(560.0);
        let logo = app.logo.get_or_insert_with(|| crate::logo::texture(ui.ctx())).clone();
        ui.add(egui::Image::new(&logo).fit_to_exact_size(egui::vec2(72.0, 72.0)).tint(theme::p().text));
        ui.add_space(6.0);
        ui.label(egui::RichText::new("Let's get started!").font(theme::strong(24.0)));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Add a map project to gitvmf to save versions, compare them object by object and work together.")
                .color(theme::p().text_muted),
        );
        ui.add_space(20.0);
        Frame::new().fill(theme::p().bg).stroke(egui::Stroke::new(1.0, theme::p().border)).corner_radius(6).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for (title, text, action) in [
                ("Add a map folder", "Turn a folder with your VMF files into a project. Nothing is moved.", Action::Open(Dialog::new_project())),
                ("Open a project", "Open a folder that already has a gitvmf.toml.", Action::Open(Dialog::open_project())),
                ("Clone a project", "Copy a project from GitHub, Forgejo, Gitea or another server.", Action::Open(Dialog::clone_project())),
            ] {
                let row = widgets::list_row(ui, 56.0, false, true, |painter, rect, color| {
                    icons::folder(painter, icons::slot(rect, 18.0, 18.0), theme::p().text_muted);
                    painter.text(egui::pos2(rect.left() + 52.0, rect.center().y - 9.0), egui::Align2::LEFT_CENTER, title, theme::strong(14.0), color);
                    painter.text(egui::pos2(rect.left() + 52.0, rect.center().y + 10.0), egui::Align2::LEFT_CENTER, text, theme::body(12.0), theme::p().text_muted);
                });
                if row.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    actions.push(action);
                }
            }
        });
        ui.add_space(8.0);
        widgets::muted(ui, "You can also drop a folder on this window.");
        if !app.gui.recent.is_empty() {
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Recent projects").font(theme::strong(13.0)));
            });
            ui.add_space(4.0);
            Frame::new()
                .fill(theme::p().bg)
                .stroke(egui::Stroke::new(1.0, theme::p().border))
                .corner_radius(6)
                .inner_margin(Margin::ZERO)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for root in app.gui.recent.iter().take(6) {
                        let name = root.file_name().map_or_else(|| root.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned());
                        let path = root.to_string_lossy().into_owned();
                        let row = widgets::list_row(ui, 40.0, false, true, |painter, rect, color| {
                            painter.text(egui::pos2(rect.left() + 14.0, rect.center().y), egui::Align2::LEFT_CENTER, &name, theme::strong(13.0), color);
                            painter.text(egui::pos2(rect.right() - 14.0, rect.center().y), egui::Align2::RIGHT_CENTER, &path, theme::body(11.0), theme::p().text_muted);
                        });
                        if row.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            actions.push(Action::OpenProject(root.clone()));
                        }
                    }
                });
        }
    });
    app.actions.extend(actions);
}
