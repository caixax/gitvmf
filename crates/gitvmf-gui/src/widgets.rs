//! Building blocks shared by the views.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Rect, Response, Sense, Stroke, StrokeKind,
    Ui, Vec2, pos2,
};

use crate::theme;

/// A full width clickable row of a list. `paint` draws its content and gets
/// the text color to use (white on the blue selection).
pub fn list_row(
    ui: &mut Ui,
    height: f32,
    selected: bool,
    separator: bool,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        let fill = if selected {
            theme::BLUE
        } else if response.hovered() {
            theme::BG_HOVER
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, CornerRadius::ZERO, fill);
        if separator {
            painter.line_segment(
                [
                    pos2(rect.left(), rect.bottom() - 0.5),
                    pos2(rect.right(), rect.bottom() - 0.5),
                ],
                Stroke::new(1.0, theme::BORDER),
            );
        }
        let text = if selected {
            Color32::WHITE
        } else {
            theme::TEXT
        };
        paint(&painter, rect, text);
    }
    response
}

/// Text cut with an ellipsis to fit `width`.
pub fn fit(ui: &Ui, text: &str, font: &egui::FontId, width: f32) -> String {
    fit_painter(ui.painter(), text, font, width)
}

/// Like [`fit`], measuring with a painter.
pub fn fit_painter(painter: &egui::Painter, text: &str, font: &egui::FontId, width: f32) -> String {
    let measure = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if measure(text) <= width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut low, mut high) = (0, chars.len());
    while low < high {
        let middle = (low + high).div_ceil(2);
        let candidate: String = chars[..middle].iter().collect::<String>() + "...";
        if measure(&candidate) <= width {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    chars[..low].iter().collect::<String>() + "..."
}

/// Equal width tabs with an underline under the selected one.
pub fn tabs(ui: &mut Ui, labels: &[(&str, Option<usize>)], selected: &mut usize) {
    let height = 36.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    // Each tab gets the width of its text, then the rest is shared.
    let natural: Vec<f32> = labels
        .iter()
        .map(|(label, count)| {
            let text = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), theme::strong(13.0), Color32::WHITE)
                .size()
                .x;
            let pill = count
                .filter(|count| *count > 0)
                .map_or(0.0, |count| count.to_string().len() as f32 * 7.0 + 18.0);
            text + pill + 20.0
        })
        .collect();
    let extra = (rect.width() - natural.iter().sum::<f32>()) / labels.len() as f32;
    let mut left = rect.left();
    for (index, (label, count)) in labels.iter().enumerate() {
        let width = natural[index] + extra;
        let tab = Rect::from_min_size(pos2(left, rect.top()), Vec2::new(width, height));
        left += width;
        let response = ui.interact(tab, ui.scope_id().with(("tab", index)), Sense::click());
        let active = index == *selected;
        let painter = ui.painter_at(tab);
        if response.hovered() && !active {
            painter.rect_filled(tab, CornerRadius::ZERO, theme::BG_HOVER);
        }
        let font = if active {
            theme::strong(13.0)
        } else {
            theme::body(13.0)
        };
        let color = if active {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        let text_width = ui.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap((*label).to_owned(), font.clone(), color)
                .size()
                .x
        });
        let count_text = count
            .filter(|count| *count > 0)
            .map(|count| count.to_string());
        let count_width = count_text
            .as_ref()
            .map_or(0.0, |text| text.len() as f32 * 7.0 + 12.0);
        let start = tab.center().x
            - (text_width + count_width + if count_width > 0.0 { 6.0 } else { 0.0 }) / 2.0;
        painter.text(
            pos2(start, tab.center().y),
            Align2::LEFT_CENTER,
            *label,
            font,
            color,
        );
        if let Some(text) = count_text {
            let pill = Rect::from_min_size(
                pos2(start + text_width + 6.0, tab.center().y - 8.0),
                Vec2::new(count_width, 16.0),
            );
            painter.rect_filled(
                pill,
                CornerRadius::same(8),
                Color32::from_rgb(0xea, 0xec, 0xef),
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                text,
                theme::strong(11.0),
                theme::TEXT_MUTED,
            );
        }
        if active {
            painter.rect_filled(
                Rect::from_min_max(pos2(tab.left(), tab.bottom() - 3.0), tab.right_bottom()),
                CornerRadius::ZERO,
                theme::TAB_MARK,
            );
        }
        if response.clicked() {
            *selected = index;
        }
    }
    ui.painter().line_segment(
        [
            pos2(rect.left(), rect.bottom() - 0.5),
            pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, theme::BORDER),
    );
}

/// A gray bar with a bottom border, above lists and diffs.
pub fn header_bar(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::BG_SUBTLE)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(add);
        });
    rule(ui);
}

/// A one pixel horizontal line across the available width.
pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, theme::BORDER);
}

/// Muted small text.
pub fn muted(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.label(
        egui::RichText::new(text.into())
            .color(theme::TEXT_MUTED)
            .size(12.0),
    )
}

/// Bold text.
pub fn strong(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.label(egui::RichText::new(text.into()).font(theme::strong(13.0)))
}

/// A centered message for an empty view.
pub fn empty_state(ui: &mut Ui, title: &str, text: &str) {
    ui.add_space((ui.available_height() * 0.25).min(140.0));
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(title).font(theme::strong(20.0)));
        ui.add_space(6.0);
        ui.set_max_width(460.0);
        ui.label(egui::RichText::new(text).color(theme::TEXT_MUTED));
    });
}

/// A boxed suggestion with a description and one button, as in an empty
/// view. Returns whether the button was clicked.
pub fn suggestion(ui: &mut Ui, title: &str, text: &str, button: &str) -> bool {
    let mut clicked = false;
    Frame::new()
        .stroke(Stroke::new(1.0, theme::BORDER))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    strong(ui, title);
                    muted(ui, text);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = ui.button(button).clicked();
                });
            });
        });
    clicked
}

/// Kinds of banners.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
    Error,
}

/// A full width message strip with optional buttons on the right.
pub fn banner(ui: &mut Ui, tone: Tone, text: &str, buttons: impl FnOnce(&mut Ui)) {
    let (fill, border) = match tone {
        Tone::Info => (theme::BLUE_LIGHT, Color32::from_rgb(0xc8, 0xe1, 0xff)),
        Tone::Warning => (theme::WARNING_BG, theme::WARNING_BORDER),
        Tone::Error => (theme::ERROR_BG, Color32::from_rgb(0xfd, 0xae, 0xb7)),
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    buttons(ui);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(text).wrap());
                    });
                });
            });
        });
}

/// A small outlined label, for branch and tag names.
pub fn pill(painter: &egui::Painter, left: f32, center_y: f32, text: &str, color: Color32) -> f32 {
    let font = theme::body(11.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let rect = Rect::from_min_size(
        pos2(left, center_y - 8.0),
        Vec2::new(galley.size().x + 10.0, 16.0),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, color),
        StrokeKind::Inside,
    );
    painter.galley(
        pos2(rect.left() + 5.0, center_y - galley.size().y / 2.0),
        galley,
        color,
    );
    rect.width()
}
