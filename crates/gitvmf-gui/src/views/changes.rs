//! The Changes tab: unsaved files, their changes, and saving.

use eframe::egui::{self, Align2, Color32, Frame, Margin, Ui, Vec2, pos2};
use gitvmf_core::project::FileCategory;

use super::diff;
use crate::app::{Action, App};
use crate::{icons, theme, widgets};

pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else { return };
    let mut actions = Vec::new();
    egui::Panel::bottom("save")
        .frame(
            Frame::new()
                .fill(theme::p().bg_subtle)
                .inner_margin(Margin::same(10)),
        )
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let branch = project.branch().to_owned();
            let merging = project.merge.is_some();
            ui.add(
                egui::TextEdit::singleline(&mut app.view.summary)
                    .hint_text(if merging {
                        "Summary (default: the merge message)"
                    } else {
                        "Summary (optional)"
                    })
                    .desired_width(f32::INFINITY),
            );
            ui.add(
                egui::TextEdit::multiline(&mut app.view.description)
                    .hint_text("Description")
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(2.0);
            let label = if merging {
                format!("Finish the merge on {branch}")
            } else {
                format!("Save to {branch}")
            };
            let saving = app.worker.is_running("Saving");
            let enabled = (project.has_changes() || merging) && !saving;
            let button = theme::primary_button(if saving {
                "Saving...".to_owned()
            } else {
                label
            });
            if ui
                .add_enabled(
                    enabled,
                    button.min_size(Vec2::new(ui.available_width(), 30.0)),
                )
                .clicked()
            {
                actions.push(Action::Save {
                    summary: app.view.summary.clone(),
                    description: app.view.description.clone(),
                });
            }
            if project.asset_mode == gitvmf_core::config::AssetMode::Local
                && project
                    .status
                    .changes
                    .iter()
                    .any(|change| change.category == FileCategory::Asset)
            {
                widgets::muted(
                    ui,
                    "Custom assets stay on this computer (local asset mode).",
                );
            }
        });

    let count = project.status.changes.len();
    widgets::header_bar(ui, |ui| {
        let text = match count {
            0 => "No changed files".to_owned(),
            1 => "1 changed file".to_owned(),
            _ => format!("{count} changed files"),
        };
        widgets::muted(ui, text);
    });
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for change in &project.status.changes {
                let selected = app.view.selected_change.as_deref() == Some(change.path.as_str());
                let row = widgets::list_row(ui, 30.0, selected, false, |painter, rect, text| {
                    let (folder, name) = crate::data::split_path(&change.path);
                    let width = rect.width() - 52.0;
                    let folder_font = theme::body(13.0);
                    let folder_width = ui_text_width(painter, folder, &folder_font);
                    let muted = if selected {
                        Color32::from_white_alpha(190)
                    } else {
                        theme::p().text_muted
                    };
                    if folder_width < width * 0.6 {
                        painter.text(
                            pos2(rect.left() + 12.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            folder,
                            folder_font.clone(),
                            muted,
                        );
                        painter.text(
                            pos2(rect.left() + 12.0 + folder_width, rect.center().y),
                            Align2::LEFT_CENTER,
                            name,
                            theme::body(13.0),
                            text,
                        );
                    } else {
                        painter.text(
                            pos2(rect.left() + 12.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            name,
                            theme::body(13.0),
                            text,
                        );
                    }
                    let badge = icons::slot(rect, rect.width() - 28.0, 16.0);
                    icons::change_badge(
                        painter,
                        badge,
                        change.kind,
                        selected.then_some(Color32::WHITE),
                    );
                });
                if row.clicked() {
                    app.view.selected_change = Some(change.path.clone());
                }
                let is_map = change.category == FileCategory::Map;
                let path = project.root.join(&change.path);
                let map = change.path.clone();
                row.context_menu(|ui| {
                    if is_map && ui.button("Open in Hammer").clicked() {
                        actions.push(Action::OpenInHammer(map.clone()));
                    }
                    if ui.button("Show in Explorer").clicked() {
                        actions.push(Action::Reveal(path.clone()));
                    }
                    if ui.button("Copy path").clicked() {
                        ui.ctx().copy_text(map.clone());
                    }
                });
            }
        });
    app.actions.extend(actions);
}

fn ui_text_width(painter: &egui::Painter, text: &str, font: &egui::FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
}

pub fn main(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else { return };
    let mut actions = Vec::new();
    let selected = app.view.selected_change.as_ref().and_then(|path| {
        project
            .status
            .changes
            .iter()
            .find(|change| &change.path == path)
    });
    match selected {
        Some(change) => {
            let is_map = change.category == FileCategory::Map;
            let path = change.path.clone();
            diff::header(ui, &change.path, change.kind, |ui| {
                if is_map && ui.button("Open in Hammer").clicked() {
                    actions.push(Action::OpenInHammer(path.clone()));
                }
                if is_map {
                    diff::mode_switch(ui, &mut app.view.diff_3d);
                }
            });
            match project.changes.iter().find(|file| file.path == change.path) {
                Some(file) if is_map && app.view.diff_3d => {
                    let key = crate::viewer::SceneKey {
                        commit: None,
                        path: file.path.clone(),
                    };
                    app.viewer.show(ui, file, key, &mut actions);
                }
                Some(file) => diff::body(ui, file, &app.previews),
                None if app.loading => widgets::empty_state(ui, "Reading the changes...", ""),
                None => widgets::empty_state(ui, "This file changed", ""),
            }
        }
        None => no_changes(app, ui, &mut actions),
    }
    app.actions.extend(actions);
}

fn no_changes(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    let Some(project) = &app.project else { return };
    ui.add_space((ui.available_height() * 0.12).min(90.0));
    ui.vertical_centered(|ui| {
        ui.set_max_width(620.0);
        ui.label(egui::RichText::new("No unsaved changes").font(theme::strong(22.0)));
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Everything in this project is saved. Here are some things you may want to do next.")
                .color(theme::p().text_muted),
        );
        ui.add_space(18.0);
        if let Some(map) = project.maps.first()
            && widgets::suggestion(ui, "Open the map in Hammer", &format!("Edit {map}; changes show up here when you save it."), "Open in Hammer")
        {
            actions.push(Action::OpenInHammer(map.clone()));
        }
        ui.add_space(8.0);
        if widgets::suggestion(ui, "View the project files", "Open the project folder in Explorer.", "Show in Explorer") {
            actions.push(Action::Reveal(project.root.clone()));
        }
        ui.add_space(8.0);
        let sync = &project.sync;
        if sync.remote.is_some() && sync.ahead > 0 {
            let remote = sync.remote.clone().unwrap_or_default();
            let text = format!("You have {} saved versions that are not on {remote} yet.", sync.ahead);
            if widgets::suggestion(ui, &format!("Push to {remote}"), &text, "Push") {
                actions.push(Action::Push);
            }
        } else if sync.remote.is_none() {
            let text = "Send the project to GitHub, Forgejo or Gitea to back it up and work with others.";
            if widgets::suggestion(ui, "Publish the project", text, "Publish") {
                actions.push(Action::Open(crate::dialogs::Dialog::Publish { url: String::new() }));
            }
        }
    });
}
