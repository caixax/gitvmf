//! The Assets tab: what the maps need, and whether it is all there.

use eframe::egui::{self, Align2, Color32, Frame, Margin, Ui, pos2};
use egui_extras::{Column, TableBuilder};
use gitvmf_core::assets::{AssetEntry, AssetStatus};
use gitvmf_core::config::AssetMode;

use crate::app::{Action, App};
use crate::{theme, widgets};

const GROUPS: [&str; 5] = [
    "All assets",
    "Missing",
    "Changed since gitvmf.lock",
    "Not in gitvmf.lock yet",
    "No longer needed",
];

pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else { return };
    let mut actions = Vec::new();
    let busy = [
        "Checking assets",
        "Updating gitvmf.lock",
        "Downloading assets",
    ]
    .into_iter()
    .any(|task| app.worker.is_running(task));
    Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        let mode = match project.asset_mode {
            AssetMode::Local => {
                "Custom assets stay on each computer (local mode); gitvmf.lock lists them."
            }
            AssetMode::Lfs => {
                "Custom assets are stored with Git LFS and travel with push and pull."
            }
            AssetMode::Store => "Custom assets go to an external store.",
        };
        widgets::muted(ui, mode);
        ui.add_space(6.0);
        let width = ui.available_width();
        if ui
            .add_enabled(
                !busy,
                egui::Button::new("Check again").min_size(egui::vec2(width, 28.0)),
            )
            .clicked()
        {
            actions.push(Action::CheckAssets);
        }
        if ui
            .add_enabled(
                !busy,
                egui::Button::new("Update gitvmf.lock").min_size(egui::vec2(width, 28.0)),
            )
            .on_hover_text(
                "Find every asset the maps need and record the custom ones with their SHA-256",
            )
            .clicked()
        {
            actions.push(Action::ScanAssets);
        }
        if project.asset_mode == AssetMode::Lfs
            && ui
                .add_enabled(
                    !busy,
                    egui::Button::new("Download from Git LFS").min_size(egui::vec2(width, 28.0)),
                )
                .clicked()
        {
            actions.push(Action::PullAssets);
        }
    });
    widgets::rule(ui);
    let counts = match (&app.view.scan, &app.view.assets) {
        (Some(scan), Some(check)) => [
            scan.assets.len(),
            check.missing.len(),
            check.changed.len(),
            check.unlisted.len(),
            check.unused.len(),
        ],
        _ => [0; 5],
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    for (index, title) in GROUPS.iter().enumerate() {
        let selected = app.view.asset_group == index;
        let alert = index > 0 && index < 4 && counts[index] > 0;
        let row = widgets::list_row(ui, 32.0, selected, false, |painter, rect, text| {
            painter.text(
                pos2(rect.left() + 12.0, rect.center().y),
                Align2::LEFT_CENTER,
                *title,
                theme::body(13.0),
                text,
            );
            let color = match (selected, alert) {
                (true, _) => Color32::WHITE,
                (false, true) => theme::p().red,
                (false, false) => theme::p().text_muted,
            };
            painter.text(
                pos2(rect.right() - 14.0, rect.center().y),
                Align2::RIGHT_CENTER,
                counts[index].to_string(),
                theme::strong(12.0),
                color,
            );
        });
        if row.clicked() {
            app.view.asset_group = index;
        }
    }
    app.actions.extend(actions);
}

pub fn main(app: &mut App, ui: &mut Ui) {
    let previews = &app.previews;
    let (Some(scan), Some(check)) = (&app.view.scan, &app.view.assets) else {
        let text = if app.worker.is_running("Checking assets") {
            "Checking the assets..."
        } else {
            "Not checked yet"
        };
        widgets::empty_state(
            ui,
            text,
            "gitvmf reads the maps, follows materials and models to their files, and tells custom content from what the game already has.",
        );
        return;
    };
    if !scan.game_found {
        widgets::banner(
            ui,
            widgets::Tone::Warning,
            "The game is not installed on this computer, so stock content cannot be told apart from custom content.",
            |_| {},
        );
    }
    let group = app.view.asset_group;
    let paths: Option<&Vec<String>> = match group {
        1 => Some(&check.missing),
        2 => Some(&check.changed),
        3 => Some(&check.unlisted),
        4 => Some(&check.unused),
        _ => None,
    };
    let entries: Vec<(String, Option<&AssetEntry>)> = match paths {
        None => scan
            .assets
            .iter()
            .map(|entry| (entry.path.clone(), Some(entry)))
            .collect(),
        Some(paths) => paths
            .iter()
            .map(|path| {
                (
                    path.clone(),
                    scan.assets.iter().find(|entry| &entry.path == path),
                )
            })
            .collect(),
    };
    widgets::header_bar(ui, |ui| {
        widgets::strong(ui, GROUPS[group]);
        widgets::muted(ui, format!("{} assets", entries.len()));
    });
    if entries.is_empty() {
        let (title, text) = if check.is_ok() {
            (
                "All assets are in place",
                "Every asset the maps need is there, and gitvmf.lock is up to date.",
            )
        } else {
            ("Nothing here", "")
        };
        widgets::empty_state(ui, title, text);
        return;
    }
    Frame::new()
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .column(Column::initial(360.0).at_least(160.0).clip(true))
                .column(Column::initial(90.0))
                .column(Column::initial(80.0))
                .column(Column::remainder().clip(true))
                .header(24.0, |mut header| {
                    for title in ["Path", "Kind", "Status", "Needed by"] {
                        header.col(|ui| {
                            ui.label(
                                egui::RichText::new(title)
                                    .font(theme::strong(12.0))
                                    .color(theme::p().text_muted),
                            );
                        });
                    }
                })
                .body(|body| {
                    body.rows(24.0, entries.len(), |mut row| {
                        let (path, entry) = &entries[row.index()];
                        row.col(|ui| {
                            let picture = path.ends_with(".vmt") || path.ends_with(".vtf");
                            let missing =
                                entry.is_some_and(|entry| entry.status == AssetStatus::Missing);
                            ui.horizontal(|ui| {
                                if picture && !missing {
                                    previews.thumbnail(ui, path, 20.0);
                                } else {
                                    ui.add_space(20.0);
                                }
                                ui.label(path);
                            });
                        });
                        row.col(|ui| {
                            if let Some(entry) = entry {
                                ui.label(
                                    egui::RichText::new(format!("{:?}", entry.kind).to_lowercase())
                                        .color(theme::p().text_muted),
                                );
                            }
                        });
                        row.col(|ui| {
                            let status = entry.map_or(AssetStatus::Unknown, |entry| entry.status);
                            let (text, color) = match status {
                                AssetStatus::Custom => ("custom", theme::p().blue),
                                AssetStatus::Stock => ("stock", theme::p().text_muted),
                                AssetStatus::Missing => ("missing", theme::p().red),
                                AssetStatus::Unknown => ("unknown", theme::p().text_muted),
                            };
                            ui.label(egui::RichText::new(text).color(color));
                        });
                        row.col(|ui| {
                            if let Some(entry) = entry {
                                ui.label(
                                    egui::RichText::new(entry.used_by.join(", "))
                                        .color(theme::p().text_muted),
                                );
                            }
                        });
                    });
                });
        });
}
