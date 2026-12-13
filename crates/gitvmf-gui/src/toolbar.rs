//! The dark toolbar: current project, current branch and sync, each a
//! wide button with a caption and a value, two of them opening a list.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Painter, PopupCloseBehavior, Rect,
    Response, Sense, Stroke, Ui, Vec2, pos2,
};

use crate::app::{Action, App};
use crate::dialogs::Dialog;
use crate::{icons, theme, widgets};

pub const HEIGHT: f32 = 52.0;
const BUTTON_WIDTH: f32 = 250.0;

struct Look {
    fill: Color32,
    text: Color32,
    caption: Color32,
}

type Icon<'a> = &'a dyn Fn(&Painter, Rect, Color32);

/// What a toolbar button shows. `badge` is a count shown on the right.
struct Spec<'a> {
    enabled: bool,
    open: bool,
    icon: Icon<'a>,
    caption: &'a str,
    title: &'a str,
    dropdown: bool,
    badge: Option<String>,
}

/// One toolbar button.
fn button(ui: &mut Ui, spec: Spec<'_>) -> Response {
    let Spec {
        enabled,
        open,
        icon,
        caption,
        title,
        dropdown,
        badge,
    } = spec;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(BUTTON_WIDTH, HEIGHT), sense);
    let look = if open {
        Look {
            fill: theme::p().bg,
            text: theme::p().text,
            caption: theme::p().text_muted,
        }
    } else if response.hovered() && enabled {
        Look {
            fill: theme::p().toolbar_hover,
            text: theme::p().toolbar_text,
            caption: theme::p().toolbar_caption,
        }
    } else {
        Look {
            fill: theme::p().toolbar_bg,
            text: theme::p().toolbar_text,
            caption: theme::p().toolbar_caption,
        }
    };
    let (text, caption_color) = if enabled {
        (look.text, look.caption)
    } else {
        (
            look.text.gamma_multiply(0.45),
            look.caption.gamma_multiply(0.45),
        )
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, look.fill);
    painter.line_segment(
        [rect.right_top(), rect.right_bottom()],
        Stroke::new(1.0, theme::p().toolbar_border),
    );
    icon(&painter, icons::slot(rect, 14.0, 16.0), text);
    let left = rect.left() + 42.0;
    let mut right = rect.right() - 12.0;
    if dropdown {
        icons::caret_down(&painter, icons::slot(rect, rect.width() - 30.0, 14.0), text);
        right -= 22.0;
    }
    if let Some(badge) = badge {
        let width = badge.len() as f32 * 7.0 + 14.0;
        let pill = Rect::from_min_size(
            pos2(right - width, rect.center().y - 9.0),
            Vec2::new(width, 18.0),
        );
        let pill_fill = if open {
            theme::p().bg_subtle
        } else {
            theme::p().toolbar_badge
        };
        painter.rect_filled(pill, CornerRadius::same(9), pill_fill);
        painter.text(
            pill.center(),
            Align2::CENTER_CENTER,
            badge,
            theme::strong(11.0),
            text,
        );
        right = pill.left() - 8.0;
    }
    let width = right - left;
    painter.text(
        pos2(left, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        caption,
        theme::body(11.0),
        caption_color,
    );
    let title = widgets::fit(ui, title, &theme::strong(13.0), width);
    painter.text(
        pos2(left, rect.center().y + 8.0),
        Align2::LEFT_CENTER,
        title,
        theme::strong(13.0),
        text,
    );
    response.on_hover_cursor(if enabled {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::Default
    })
}

fn popover_frame() -> Frame {
    Frame::new()
        .fill(theme::p().bg)
        .stroke(Stroke::new(1.0, theme::p().border))
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: 6,
            se: 6,
        })
        .shadow(egui::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(40),
        })
        .inner_margin(Margin::ZERO)
}

pub fn show(app: &mut App, ui: &mut Ui) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ui.horizontal(|ui| {
        project_button(app, ui);
        branch_button(app, ui);
        sync_button(app, ui);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let running = app.worker.running();
            if let Some(task) = running
                .iter()
                .find(|task| task.as_str() != "Checking for updates")
            {
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new(task.as_str())
                        .color(theme::p().toolbar_caption)
                        .size(12.0),
                );
                ui.add_space(8.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                icons::spinner(
                    ui.painter(),
                    rect,
                    theme::p().toolbar_caption,
                    ui.input(|input| input.time),
                );
            }
        });
    });
}

fn project_button(app: &mut App, ui: &mut Ui) {
    let title = app
        .project
        .as_ref()
        .map_or("Choose a project", |project| project.title.as_str())
        .to_owned();
    let response = button(
        ui,
        Spec {
            enabled: true,
            open: app.project_menu,
            icon: &icons::folder,
            caption: "Current project",
            title: &title,
            dropdown: true,
            badge: None,
        },
    );
    if response.clicked() {
        app.project_menu = !app.project_menu;
        app.branch_menu = false;
    }
    let current = app.project.as_ref().map(|project| project.root.clone());
    let mut open = app.project_menu;
    let mut actions = Vec::new();
    egui::Popup::from_response(&response)
        .open_bool(&mut open)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(popover_frame())
        .width(BUTTON_WIDTH + 110.0)
        .gap(0.0)
        .show(|ui| {
            ui.set_width(BUTTON_WIDTH + 110.0);
            Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let filter = egui::TextEdit::singleline(&mut app.view.project_filter)
                        .hint_text("Filter")
                        .desired_width(ui.available_width() - 70.0);
                    ui.add(filter);
                    ui.menu_button("Add", |ui| {
                        if ui.button("Add a map folder...").clicked() {
                            actions.push(Action::Open(Dialog::new_project()));
                        }
                        if ui.button("Open project...").clicked() {
                            actions.push(Action::Open(Dialog::open_project()));
                        }
                        if ui.button("Clone project...").clicked() {
                            actions.push(Action::Open(Dialog::clone_project()));
                        }
                    });
                });
            });
            widgets::rule(ui);
            section_label(ui, "Recent projects");
            let filter = app.view.project_filter.to_lowercase();
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                let recent: Vec<_> = app
                    .gui
                    .recent
                    .iter()
                    .filter(|root| root.to_string_lossy().to_lowercase().contains(&filter))
                    .cloned()
                    .collect();
                if recent.is_empty() {
                    Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                        widgets::muted(ui, "No projects yet. Create one, open a folder or clone one from a server.");
                    });
                }
                for root in recent {
                    let name = root.file_name().map_or_else(|| root.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned());
                    let path = root.to_string_lossy().into_owned();
                    let selected = current.as_ref() == Some(&root);
                    let row = widgets::list_row(ui, 44.0, selected, false, |painter, rect, text| {
                        icons::folder(painter, icons::slot(rect, 12.0, 16.0), if selected { text } else { theme::p().text_muted });
                        painter.text(pos2(rect.left() + 38.0, rect.center().y - 8.0), Align2::LEFT_CENTER, &name, theme::strong(13.0), text);
                        let muted = if selected { Color32::from_white_alpha(200) } else { theme::p().text_muted };
                        painter.text(pos2(rect.left() + 38.0, rect.center().y + 9.0), Align2::LEFT_CENTER, &path, theme::body(11.0), muted);
                    });
                    if row.clicked() && !selected {
                        actions.push(Action::OpenProject(root.clone()));
                    }
                    row.context_menu(|ui| {
                        if ui.button("Show in Explorer").clicked() {
                            actions.push(Action::Reveal(root.clone()));
                        }
                        if ui.button("Remove from this list").clicked() {
                            actions.push(Action::ForgetProject(root.clone()));
                        }
                    });
                }
            });
        });
    app.project_menu = open && actions.is_empty();
    app.actions.extend(actions);
}

fn branch_button(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else {
        button(
            ui,
            Spec {
                enabled: false,
                open: false,
                icon: &icons::branch,
                caption: "Current branch",
                title: "",
                dropdown: true,
                badge: None,
            },
        );
        return;
    };
    let current = project.branch().to_owned();
    let response = button(
        ui,
        Spec {
            enabled: true,
            open: app.branch_menu,
            icon: &icons::branch,
            caption: "Current branch",
            title: &current,
            dropdown: true,
            badge: None,
        },
    );
    if response.clicked() {
        app.branch_menu = !app.branch_menu;
        app.project_menu = false;
    }
    let mut open = app.branch_menu;
    let mut actions = Vec::new();
    egui::Popup::from_response(&response)
        .open_bool(&mut open)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .frame(popover_frame())
        .width(BUTTON_WIDTH + 110.0)
        .gap(0.0)
        .show(|ui| {
            ui.set_width(BUTTON_WIDTH + 110.0);
            Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let filter = egui::TextEdit::singleline(&mut app.view.branch_filter)
                        .hint_text("Filter")
                        .desired_width(ui.available_width() - 100.0);
                    ui.add(filter);
                    if ui.button("New branch").clicked() {
                        actions.push(Action::Open(Dialog::NewBranch {
                            name: app.view.branch_filter.clone(),
                        }));
                    }
                });
            });
            widgets::rule(ui);
            let filter = app.view.branch_filter.to_lowercase();
            let branches: Vec<_> = project
                .branches
                .iter()
                .filter(|branch| branch.name.to_lowercase().contains(&filter))
                .collect();
            let is_default = |name: &str| name == "main" || name == "master";
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    for (title, default) in [("Default branch", true), ("Other branches", false)] {
                        let group: Vec<_> = branches
                            .iter()
                            .filter(|branch| is_default(&branch.name) == default)
                            .collect();
                        if group.is_empty() {
                            continue;
                        }
                        section_label(ui, title);
                        for branch in group {
                            let selected = branch.current;
                            let row =
                                widgets::list_row(ui, 30.0, false, false, |painter, rect, text| {
                                    let slot = icons::slot(rect, 12.0, 14.0);
                                    if selected {
                                        icons::check(painter, slot, text);
                                    } else {
                                        icons::branch(painter, slot, theme::p().text_muted);
                                    }
                                    let font = if selected {
                                        theme::strong(13.0)
                                    } else {
                                        theme::body(13.0)
                                    };
                                    painter.text(
                                        pos2(rect.left() + 36.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &branch.name,
                                        font,
                                        text,
                                    );
                                    let date = branch.date.split(' ').next().unwrap_or_default();
                                    painter.text(
                                        pos2(rect.right() - 12.0, rect.center().y),
                                        Align2::RIGHT_CENTER,
                                        date,
                                        theme::body(11.0),
                                        theme::p().text_muted,
                                    );
                                });
                            if row.clicked() && !selected {
                                actions.push(Action::SwitchBranch(branch.name.clone()));
                            }
                            if !selected {
                                row.context_menu(|ui| {
                                    if ui.button(format!("Merge into {current}")).clicked() {
                                        actions.push(Action::Merge(branch.name.clone()));
                                    }
                                    if ui.button("Delete...").clicked() {
                                        actions.push(Action::Open(Dialog::DeleteBranch {
                                            name: branch.name.clone(),
                                        }));
                                    }
                                });
                            }
                        }
                    }
                });
            widgets::rule(ui);
            Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                let text = format!("Choose a branch to merge into {current}");
                if ui
                    .add_sized(
                        Vec2::new(ui.available_width(), 28.0),
                        egui::Button::new(text),
                    )
                    .clicked()
                {
                    actions.push(Action::Open(Dialog::Merge { branch: None }));
                }
            });
        });
    app.branch_menu = open && actions.is_empty();
    app.actions.extend(actions);
}

fn sync_button(app: &mut App, ui: &mut Ui) {
    let Some(project) = &app.project else {
        button(
            ui,
            Spec {
                enabled: false,
                open: false,
                icon: &icons::sync,
                caption: "Fetch",
                title: "No remote",
                dropdown: false,
                badge: None,
            },
        );
        return;
    };
    let sync = &project.sync;
    let busy = ["Fetching", "Pushing", "Pulling"]
        .into_iter()
        .find(|task| app.worker.is_running(task));
    let remote = sync.remote.clone().unwrap_or_else(|| "origin".to_owned());
    let last = match app.view.last_fetch {
        Some(when) => match when.elapsed().as_secs() {
            0..60 => "Last fetched just now".to_owned(),
            60..120 => "Last fetched a minute ago".to_owned(),
            seconds @ 120..3600 => format!("Last fetched {} minutes ago", seconds / 60),
            _ => "Last fetched over an hour ago".to_owned(),
        },
        None => "Never fetched".to_owned(),
    };
    let time = ui.input(|input| input.time);
    let spinner = move |painter: &Painter, rect: Rect, color: Color32| {
        icons::spinner(painter, rect, color, time)
    };
    let up =
        |painter: &Painter, rect: Rect, color: Color32| icons::arrow(painter, rect, color, true);
    let down =
        |painter: &Painter, rect: Rect, color: Color32| icons::arrow(painter, rect, color, false);
    let (icon, caption, title, badge, action): (
        Icon<'_>,
        String,
        String,
        Option<String>,
        Option<Action>,
    ) = if let Some(task) = busy {
        (
            &spinner,
            "Working...".to_owned(),
            format!("{task} {remote}"),
            None,
            None,
        )
    } else if sync.remote.is_none() {
        (
            &up,
            "Send it to GitHub, Forgejo or Gitea".to_owned(),
            "Publish project".to_owned(),
            None,
            Some(Action::Open(Dialog::Publish { url: String::new() })),
        )
    } else if !sync.published {
        (
            &up,
            format!("Send {} to {remote}", project.branch()),
            "Publish branch".to_owned(),
            None,
            Some(Action::Push),
        )
    } else if sync.behind > 0 {
        (
            &down,
            last,
            format!("Pull {remote}"),
            Some(sync.behind.to_string()),
            Some(Action::Pull),
        )
    } else if sync.ahead > 0 {
        (
            &up,
            last,
            format!("Push {remote}"),
            Some(sync.ahead.to_string()),
            Some(Action::Push),
        )
    } else {
        (
            &icons::sync,
            last,
            format!("Fetch {remote}"),
            None,
            Some(Action::Fetch),
        )
    };
    let response = button(
        ui,
        Spec {
            enabled: action.is_some(),
            open: false,
            icon,
            caption: &caption,
            title: &title,
            dropdown: false,
            badge,
        },
    );
    if response.clicked()
        && let Some(action) = action
    {
        app.actions.push(action);
    }
}

fn section_label(ui: &mut Ui, text: &str) {
    Frame::new()
        .inner_margin(Margin {
            left: 12,
            right: 12,
            top: 8,
            bottom: 4,
        })
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .font(theme::strong(11.0))
                    .color(theme::p().text_muted),
            );
        });
}
