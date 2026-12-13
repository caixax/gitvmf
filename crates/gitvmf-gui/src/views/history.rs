//! The History tab: saved versions and what each changed.

use eframe::egui::{self, Align2, Color32, Frame, Margin, Stroke, Ui, pos2};

use gitvmf_core::project::FileCategory;

use super::diff;
use crate::app::{Action, App};
use crate::data::{now, relative_time};
use crate::{icons, theme, widgets};

pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else { return };
    let mut actions = Vec::new();
    if project.log.is_empty() {
        Frame::new().inner_margin(Margin::same(14)).show(ui, |ui| {
            widgets::muted(ui, "No saved versions yet.");
        });
        return;
    }
    let now = now();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, 52.0, project.log.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for commit in &project.log[range] {
                let id = commit.revision.as_str();
                let selected = app.view.selected_commit.as_deref() == Some(id);
                let labels = project.labels.get(id).cloned().unwrap_or_default();
                let row = widgets::list_row(ui, 52.0, selected, true, |painter, rect, text| {
                    let font = theme::strong(13.0);
                    let summary = crate::widgets::fit_painter(
                        painter,
                        &commit.summary,
                        &font,
                        rect.width() - 24.0,
                    );
                    painter.text(
                        pos2(rect.left() + 12.0, rect.top() + 17.0),
                        Align2::LEFT_CENTER,
                        summary,
                        font,
                        text,
                    );
                    let muted = if selected {
                        Color32::from_white_alpha(200)
                    } else {
                        theme::p().text_muted
                    };
                    let when = relative_time(commit.timestamp, now, &commit.date);
                    let meta = format!("{} - {when}", commit.author.name);
                    let meta_rect = painter.text(
                        pos2(rect.left() + 12.0, rect.top() + 36.0),
                        Align2::LEFT_CENTER,
                        meta,
                        theme::body(12.0),
                        muted,
                    );
                    let mut left = meta_rect.right() + 8.0;
                    for label in &labels {
                        let color = if selected {
                            Color32::WHITE
                        } else {
                            theme::p().text_muted
                        };
                        left += widgets::pill(painter, left, rect.top() + 36.0, label, color) + 4.0;
                    }
                });
                if row.clicked() && !selected {
                    app.view.selected_commit = Some(id.to_owned());
                    app.view.selected_commit_file = app
                        .view
                        .commits
                        .get(id)
                        .and_then(|view| crate::data::first_file(&view.diff.files));
                    if !app.view.commits.contains_key(id) {
                        actions.push(Action::ShowCommit(id.to_owned()));
                    }
                }
                let short = commit.revision.short().to_owned();
                row.context_menu(|ui| {
                    if ui.button("Copy version id").clicked() {
                        ui.ctx().copy_text(short.clone());
                    }
                });
            }
        });
    app.actions.extend(actions);
}

pub fn main(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else { return };
    let Some(id) = app.view.selected_commit.clone() else {
        widgets::empty_state(
            ui,
            "No version selected",
            "Choose a version in the list to see what it changed.",
        );
        return;
    };
    let Some(view) = app.view.commits.get(&id) else {
        widgets::empty_state(ui, "Reading the version...", "");
        return;
    };
    let commit = &view.commit;
    Frame::new()
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(&commit.summary).font(theme::strong(17.0)));
            if !commit.body.trim().is_empty() {
                ui.add_space(2.0);
                ui.label(egui::RichText::new(commit.body.trim()).color(theme::p().text_muted));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                widgets::strong(ui, &commit.author.name);
                widgets::muted(ui, relative_time(commit.timestamp, now(), &commit.date));
                widgets::muted(ui, &commit.date);
                ui.label(
                    egui::RichText::new(commit.revision.short())
                        .font(theme::mono(12.0))
                        .color(theme::p().text_muted),
                );
                if let Some(labels) = project.labels.get(&id) {
                    for label in labels {
                        ui.label(egui::RichText::new(label).size(11.0).color(theme::p().blue));
                    }
                }
            });
        });
    widgets::rule(ui);
    if view.diff.files.is_empty() {
        widgets::empty_state(
            ui,
            "No files changed",
            "This version only records a merge or a tag.",
        );
        return;
    }
    let files = &view.diff.files;
    egui::Panel::left("version files")
        .resizable(true)
        .default_size(240.0)
        .size_range(160.0..=420.0)
        .frame(Frame::new().stroke(Stroke::new(1.0, theme::p().border)))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            widgets::header_bar(ui, |ui| {
                let text = match files.len() {
                    1 => "1 changed file".to_owned(),
                    count => format!("{count} changed files"),
                };
                widgets::muted(ui, text);
            });
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for file in files {
                        let selected =
                            app.view.selected_commit_file.as_deref() == Some(file.path.as_str());
                        let row =
                            widgets::list_row(ui, 30.0, selected, false, |painter, rect, text| {
                                let (_, name) = crate::data::split_path(&file.path);
                                painter.text(
                                    pos2(rect.left() + 12.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    name,
                                    theme::body(13.0),
                                    text,
                                );
                                icons::change_badge(
                                    painter,
                                    icons::slot(rect, rect.width() - 28.0, 16.0),
                                    file.kind,
                                    selected.then_some(Color32::WHITE),
                                );
                            });
                        if row.on_hover_text(&file.path).clicked() {
                            app.view.selected_commit_file = Some(file.path.clone());
                        }
                    }
                });
        });
    let selected = app
        .view
        .selected_commit_file
        .as_ref()
        .and_then(|path| files.iter().find(|file| &file.path == path))
        .or_else(|| files.first());
    if let Some(file) = selected {
        let is_map = file.category == FileCategory::Map;
        diff::header(ui, &file.path, file.kind, |ui| {
            if is_map {
                diff::mode_switch(ui, &mut app.view.diff_3d);
            }
        });
        if is_map && app.view.diff_3d {
            let key = crate::viewer::SceneKey {
                commit: Some(id.clone()),
                path: file.path.clone(),
            };
            let mut actions = Vec::new();
            app.viewer.show(ui, file, key, &mut actions);
            app.actions.extend(actions);
        } else {
            diff::body(ui, file, &app.previews);
        }
    }
}
