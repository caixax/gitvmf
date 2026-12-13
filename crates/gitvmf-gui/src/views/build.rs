//! The Build tab: compiling with a profile, releasing, and the live log.

use std::path::PathBuf;

use eframe::egui::{self, Color32, Frame, Margin, Ui};
use gitvmf_core::compile::IssueKind;
use gitvmf_core::project::{CompileOptions, ReleaseOptions};

use crate::app::{Action, App};
use crate::{theme, widgets};

pub fn sidebar(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else { return };
    let mut actions = Vec::new();
    let busy = app.worker.is_running("Compiling") || app.worker.is_running("Releasing");
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(egui::RichText::new("Compile").font(theme::strong(15.0)));
            ui.add_space(2.0);
            widgets::muted(ui, "Runs vbsp, vvis and vrad with the options of a profile from gitvmf.toml.");
            ui.add_space(6.0);
            let selected = app.view.profile.clone().unwrap_or_else(|| "default".to_owned());
            ui.label(egui::RichText::new("Profile").font(theme::strong(12.0)));
            egui::ComboBox::from_id_salt("profile")
                .selected_text(selected)
                .width(ui.available_width() - 8.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.view.profile, None, "default")
                        .on_hover_text("fast when it exists, otherwise the only profile");
                    for profile in &project.profiles {
                        ui.selectable_value(&mut app.view.profile, Some(profile.clone()), profile);
                    }
                });
            if project.maps.len() > 1 {
                ui.add_space(4.0);
                widgets::muted(ui, "Maps");
                for map in &project.maps {
                    let mut included = !app.view.excluded_maps.contains(map);
                    if ui.checkbox(&mut included, map).changed() {
                        if included {
                            app.view.excluded_maps.retain(|excluded| excluded != map);
                        } else {
                            app.view.excluded_maps.push(map.clone());
                        }
                    }
                }
            }
            ui.checkbox(&mut app.view.cubemaps, "Build cubemaps (experimental)")
                .on_hover_text("Starts the game with the map and runs buildcubemaps");
            ui.add_space(6.0);
            let maps: Vec<String> = project
                .maps
                .iter()
                .filter(|map| !app.view.excluded_maps.contains(map))
                .cloned()
                .collect();
            let label = if app.worker.is_running("Compiling") { "Compiling..." } else { "Compile" };
            let enabled = !busy && !maps.is_empty();
            if ui.add_enabled(enabled, theme::primary_button(label).min_size(egui::vec2(ui.available_width(), 30.0))).clicked() {
                actions.push(Action::Compile(CompileOptions {
                    profile: app.view.profile.clone(),
                    maps: if maps.len() == project.maps.len() { Vec::new() } else { maps },
                    cubemaps: app.view.cubemaps.then_some(true),
                }));
            }
            ui.add_space(14.0);
            widgets::rule(ui);
            ui.add_space(10.0);
            ui.label(egui::RichText::new("Release").font(theme::strong(15.0)));
            ui.add_space(2.0);
            widgets::muted(ui, "Compiles with the profile above, tags the version and writes an archive with a changelog.");
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Version").font(theme::strong(12.0)));
            let width = ui.available_width();
            ui.add(egui::TextEdit::singleline(&mut app.view.release_version).hint_text("1.0.0").desired_width(width));
            ui.label(egui::RichText::new("Readme (optional)").font(theme::strong(12.0)));
            ui.horizontal(|ui| {
                let browse = cfg!(windows);
                let button = 76.0;
                let width = ui.available_width() - if browse { button + ui.spacing().item_spacing.x } else { 0.0 };
                ui.add(egui::TextEdit::singleline(&mut app.view.readme).hint_text("README.txt").desired_width(width));
                if browse
                    && ui.add_sized([button, 24.0], egui::Button::new("Browse...")).clicked()
                    && let Some(path) = crate::app::pick_file("Choose the readme", &[("Text", &["txt", "md"])])
                {
                    app.view.readme = path.display().to_string();
                }
            });
            ui.add_space(4.0);
            let version_ok = gitvmf_core::project::is_version(app.view.release_version.trim());
            let label = if app.worker.is_running("Releasing") {
                "Releasing...".to_owned()
            } else {
                format!("Release version {}", app.view.release_version.trim())
            };
            let enabled = !busy && version_ok && !project.has_changes();
            let response = ui.add_enabled(enabled, egui::Button::new(label).min_size(egui::vec2(ui.available_width(), 30.0)));
            if project.has_changes() {
                widgets::muted(ui, "Save your changes before releasing.");
            } else if !version_ok && !app.view.release_version.trim().is_empty() {
                widgets::muted(ui, "Use a version like 1.2.0.");
            }
            if response.clicked() {
                let readme = app.view.readme.trim();
                actions.push(Action::Release(ReleaseOptions {
                    version: app.view.release_version.trim().to_owned(),
                    profile: app.view.profile.clone(),
                    readme: (!readme.is_empty()).then(|| PathBuf::from(readme)),
                    cubemaps: app.view.cubemaps.then_some(true),
                }));
            }
        });
    });
    app.actions.extend(actions);
}

pub fn main(app: &mut App, ui: &mut Ui) {
    let mut actions = Vec::new();
    let running = app.worker.is_running("Compiling") || app.worker.is_running("Releasing");
    if let Some(report) = &app.view.compile_report
        && !running
    {
        for map in &report.maps {
            let (tone, text) = if map.success {
                (
                    widgets::Tone::Info,
                    format!(
                        "{}: compiled with profile {} into {}",
                        map.map,
                        report.profile,
                        map.bsp.display()
                    ),
                )
            } else if map.leak_file.is_some() {
                (
                    widgets::Tone::Error,
                    format!(
                        "{}: the map leaks. Load the pointfile in Hammer (Map > Load Pointfile) to see where.",
                        map.map
                    ),
                )
            } else {
                (
                    widgets::Tone::Error,
                    format!("{}: the compile failed; see the log below.", map.map),
                )
            };
            let target = match &map.leak_file {
                Some(leak) => leak.clone(),
                None if map.bsp.exists() => map.bsp.clone(),
                None => map.bsp.parent().map(PathBuf::from).unwrap_or_default(),
            };
            widgets::banner(ui, tone, &text, |ui| {
                if ui.button("Show in Explorer").clicked() {
                    actions.push(Action::Reveal(target.clone()));
                }
            });
        }
    }
    widgets::header_bar(ui, |ui| {
        widgets::strong(ui, "Compile log");
        if running {
            widgets::muted(ui, "running");
        }
    });
    if app.view.log.is_empty() {
        widgets::empty_state(
            ui,
            "Nothing compiled yet",
            "Choose a profile and press Compile; the output of each tool shows up here as it runs.",
        );
        app.actions.extend(actions);
        return;
    }
    Frame::new()
        .fill(theme::BG_SUBTLE)
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show_rows(ui, 17.0, app.view.log.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for line in &app.view.log[range] {
                        let color = match line.issue {
                            Some(IssueKind::Leak | IssueKind::Error) => theme::RED,
                            Some(IssueKind::MissingMaterial | IssueKind::MissingModel) => {
                                theme::ORANGE
                            }
                            Some(IssueKind::Warning) => Color32::from_rgb(0x9a, 0x6e, 0x00),
                            None if line.heading => theme::BLUE,
                            None => theme::TEXT,
                        };
                        let font = if line.heading {
                            theme::strong(12.5)
                        } else {
                            theme::mono(12.5)
                        };
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&line.text).font(font).color(color),
                            )
                            .extend(),
                        );
                    }
                });
        });
    app.actions.extend(actions);
}
