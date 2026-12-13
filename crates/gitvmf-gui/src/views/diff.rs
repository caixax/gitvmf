//! A file's changes: for maps, object by object.

use eframe::egui::{self, Align2, CornerRadius, Frame, Margin, Sense, Ui, Vec2, pos2};
use gitvmf_core::diff::{DiffLine, LineKind, format_point, render};
use gitvmf_core::project::{ChangeKind, FileCategory, FileDiff};

use crate::previews::Previews;
use crate::{icons, theme, widgets};

/// The header above a diff: badge and path.
pub fn header(ui: &mut Ui, path: &str, kind: ChangeKind, extra: impl FnOnce(&mut Ui)) {
    widgets::header_bar(ui, |ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        icons::change_badge(ui.painter(), rect, kind, None);
        let (folder, name) = crate::data::split_path(path);
        ui.label(egui::RichText::new(folder).color(theme::p().text_muted));
        ui.add_space(-8.0);
        ui.label(egui::RichText::new(name).font(theme::strong(13.0)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), extra);
    });
}

/// The List and 3D switch of a map diff.
pub fn mode_switch(ui: &mut Ui, three_d: &mut bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        // In a right to left row the first button ends up on the right.
        let mut buttons = [
            (false, "List", "What changed, object by object"),
            (true, "3D", "The changed brushes and entities in 3D"),
        ];
        if ui.layout().prefer_right_to_left() {
            buttons.reverse();
        }
        for (value, label, hint) in buttons {
            ui.selectable_value(three_d, value, label)
                .on_hover_text(hint);
        }
    });
}

/// The body of a diff.
pub fn body(ui: &mut Ui, file: &FileDiff, previews: &Previews) {
    if let Some(error) = &file.error {
        message(ui, "This map cannot be compared", error);
        return;
    }
    match (&file.kind, &file.map) {
        (ChangeKind::Deleted, _) => message(ui, "This file was deleted", ""),
        (_, Some(map)) if !map.is_empty() => {
            let lines = render(map);
            let summary = map.summary().to_string();
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(0, 6))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            Frame::new()
                                .inner_margin(Margin::symmetric(14, 6))
                                .show(ui, |ui| {
                                    widgets::muted(ui, summary);
                                });
                            for line in &lines {
                                diff_line(ui, line, previews);
                            }
                        });
                });
        }
        (ChangeKind::Added, _) if file.category == FileCategory::Map => {
            let text = file.counts.as_ref().map_or_else(String::new, |counts| {
                format!(
                    "{} brushes and {} entities.",
                    counts.solids, counts.entities
                )
            });
            message(ui, "New map", &text);
        }
        (ChangeKind::Added, _) => message(ui, "New file", ""),
        (_, Some(_)) => message(
            ui,
            "Only editor data or formatting changed",
            "Hammer saved the camera, view or formatting differently; the map itself is the same.",
        ),
        _ if file.category == FileCategory::Map => message(ui, "This map changed", ""),
        _ => message(
            ui,
            "This file changed",
            "gitvmf shows changes object by object for maps; other files are only listed.",
        ),
    }
}

fn message(ui: &mut Ui, title: &str, text: &str) {
    widgets::empty_state(ui, title, text);
}

fn diff_line(ui: &mut Ui, line: &DiffLine, previews: &Previews) {
    let (kind, indent, text) = (line.kind, line.indent, line.text.as_str());
    let (background, gutter_fill, marker_color) = match kind {
        LineKind::Added => (
            theme::p().added_bg,
            theme::p().added_gutter,
            theme::p().green,
        ),
        LineKind::Removed => (
            theme::p().removed_bg,
            theme::p().removed_gutter,
            theme::p().red,
        ),
        LineKind::Modified => (
            theme::p().modified_bg,
            theme::p().modified_gutter,
            theme::p().modified_marker,
        ),
    };
    let gutter_width = 32.0;
    let copy_width = if line.position.is_some() { 100.0 } else { 0.0 };
    let wrap_width =
        (ui.available_width() - gutter_width - 24.0 - copy_width - indent as f32 * 18.0).max(120.0);
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout(
            text.to_owned(),
            theme::body(13.0),
            theme::p().text,
            wrap_width,
        )
    });
    let text_height = galley.size().y + 8.0;
    let pictures_height = if line.materials.is_empty() { 0.0 } else { 46.0 };
    let height = text_height + pictures_height;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, background);
    let gutter = egui::Rect::from_min_size(rect.min, Vec2::new(gutter_width, height));
    painter.rect_filled(gutter, CornerRadius::ZERO, gutter_fill);
    painter.text(
        pos2(gutter.center().x, rect.top() + 4.0 + 8.0),
        Align2::CENTER_CENTER,
        kind.marker().to_string(),
        theme::mono(13.0),
        marker_color,
    );
    let left = gutter.right() + 12.0 + indent as f32 * 18.0;
    painter.galley(pos2(left, rect.top() + 4.0), galley, theme::p().text);
    if !line.materials.is_empty() {
        let row = egui::Rect::from_min_max(
            pos2(left, rect.top() + text_height),
            pos2(rect.right() - 8.0, rect.bottom() - 6.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        for (old, new) in &line.materials {
            previews.thumbnail(&mut child, old, 38.0);
            child.label(egui::RichText::new("→").color(theme::p().text_muted));
            previews.thumbnail(&mut child, new, 38.0);
            child.add_space(14.0);
        }
    }
    if let Some(position) = line.position {
        copy_button(ui, rect, &format_point(position));
    }
}

/// A small button at the right of a line that copies `x y z`, ready for
/// the Go to coordinates box of Hammer or `setpos` in the game console.
fn copy_button(ui: &mut Ui, line: egui::Rect, coordinates: &str) {
    let size = Vec2::new(88.0, 20.0);
    let rect =
        egui::Rect::from_min_size(pos2(line.right() - size.x - 10.0, line.top() + 2.0), size);
    let button = egui::Button::new(
        egui::RichText::new("Copy position")
            .size(11.5)
            .color(theme::p().text_muted),
    )
    .frame(ui.rect_contains_pointer(line));
    let response = ui
        .put(rect, button)
        .on_hover_text(format!("Copy {coordinates} to the clipboard"));
    if response.clicked() {
        ui.ctx().copy_text(coordinates.to_owned());
    }
}
