//! Colors, fonts and widget style.
//!
//! The look follows familiar desktop git clients: a dark toolbar, light
//! panels with thin gray borders, one blue accent for selection and primary
//! actions, and green, yellow and red only where they carry meaning.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Vec2,
};

pub const TOOLBAR_BG: Color32 = Color32::from_rgb(0x24, 0x29, 0x2e);
pub const TOOLBAR_HOVER: Color32 = Color32::from_rgb(0x2f, 0x36, 0x3d);
pub const TOOLBAR_BORDER: Color32 = Color32::from_rgb(0x14, 0x14, 0x14);
pub const TOOLBAR_TEXT: Color32 = Color32::WHITE;
pub const TOOLBAR_CAPTION: Color32 = Color32::from_rgb(0x95, 0x9d, 0xa5);

pub const BG: Color32 = Color32::WHITE;
pub const BG_SUBTLE: Color32 = Color32::from_rgb(0xf6, 0xf8, 0xfa);
pub const BG_HOVER: Color32 = Color32::from_rgb(0xf6, 0xf8, 0xfa);
pub const BORDER: Color32 = Color32::from_rgb(0xe1, 0xe4, 0xe8);
pub const TEXT: Color32 = Color32::from_rgb(0x24, 0x29, 0x2e);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x58, 0x60, 0x69);

pub const BLUE: Color32 = Color32::from_rgb(0x03, 0x66, 0xd6);
pub const BLUE_HOVER: Color32 = Color32::from_rgb(0x00, 0x5c, 0xc5);
pub const BLUE_LIGHT: Color32 = Color32::from_rgb(0xf1, 0xf8, 0xff);
pub const TAB_MARK: Color32 = Color32::from_rgb(0xf9, 0x82, 0x6c);

pub const GREEN: Color32 = Color32::from_rgb(0x28, 0xa7, 0x45);
pub const YELLOW: Color32 = Color32::from_rgb(0xd0, 0xb4, 0x4c);
pub const RED: Color32 = Color32::from_rgb(0xd7, 0x3a, 0x49);
pub const PURPLE: Color32 = Color32::from_rgb(0x6f, 0x42, 0xc1);
pub const ORANGE: Color32 = Color32::from_rgb(0xe3, 0x62, 0x09);

pub const ADDED_BG: Color32 = Color32::from_rgb(0xe6, 0xff, 0xed);
pub const ADDED_GUTTER: Color32 = Color32::from_rgb(0xcd, 0xff, 0xd8);
pub const REMOVED_BG: Color32 = Color32::from_rgb(0xff, 0xee, 0xf0);
pub const REMOVED_GUTTER: Color32 = Color32::from_rgb(0xff, 0xdc, 0xe0);
pub const MODIFIED_BG: Color32 = Color32::from_rgb(0xff, 0xfb, 0xdd);
pub const MODIFIED_GUTTER: Color32 = Color32::from_rgb(0xff, 0xf5, 0xb1);
pub const WARNING_BG: Color32 = Color32::from_rgb(0xff, 0xf8, 0xc5);
pub const WARNING_BORDER: Color32 = Color32::from_rgb(0xf9, 0xc5, 0x13);
pub const ERROR_BG: Color32 = Color32::from_rgb(0xff, 0xee, 0xf0);

/// Font family of the bold weight.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn strong(size: f32) -> FontId {
    FontId::new(size, bold())
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Uses the system UI font when it is there (Segoe UI on Windows), so the
/// application reads like the rest of the desktop. The fonts are read from
/// the system at start; none are bundled.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let candidates: &[(&str, &[&str])] = &[
        (
            "ui",
            &[
                "C:/Windows/Fonts/segoeui.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ],
        ),
        (
            "ui-bold",
            &[
                "C:/Windows/Fonts/segoeuib.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ],
        ),
        (
            "mono",
            &[
                "C:/Windows/Fonts/consola.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            ],
        ),
    ];
    for (name, paths) in candidates {
        if let Some(bytes) = paths.iter().find_map(|path| std::fs::read(path).ok()) {
            fonts
                .font_data
                .insert((*name).to_owned(), Arc::new(FontData::from_owned(bytes)));
        }
    }
    let defaults = |family: FontFamily| fonts.families.get(&family).cloned().unwrap_or_default();
    let proportional = defaults(FontFamily::Proportional);
    let monospace = defaults(FontFamily::Monospace);
    let with = |first: &str, rest: &[String]| -> Vec<String> {
        let mut list: Vec<String> = Vec::new();
        if fonts.font_data.contains_key(first) {
            list.push(first.to_owned());
        }
        list.extend(rest.iter().cloned());
        list
    };
    let ui = with("ui", &proportional);
    let mut bold_list = with("ui-bold", &proportional);
    if bold_list.len() == proportional.len() {
        bold_list = ui.clone();
    }
    let mono_list = with("mono", &monospace);
    fonts.families.insert(FontFamily::Proportional, ui);
    fonts.families.insert(bold(), bold_list);
    fonts.families.insert(FontFamily::Monospace, mono_list);
    fonts
}

/// Applies fonts and style.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, body(11.0)),
            (TextStyle::Body, body(13.0)),
            (TextStyle::Button, body(13.0)),
            (TextStyle::Heading, strong(18.0)),
            (TextStyle::Monospace, mono(12.5)),
        ]
        .into();
        let spacing = &mut style.spacing;
        spacing.item_spacing = Vec2::new(8.0, 6.0);
        spacing.button_padding = Vec2::new(10.0, 4.0);
        spacing.interact_size = Vec2::new(40.0, 26.0);
        spacing.window_margin = Margin::same(16);
        spacing.menu_margin = Margin::same(4);

        let visuals = &mut style.visuals;
        *visuals = egui::Visuals::light();
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BG;
        visuals.window_fill = BG;
        visuals.window_stroke = Stroke::new(1.0, BORDER);
        visuals.window_corner_radius = CornerRadius::same(6);
        visuals.menu_corner_radius = CornerRadius::same(4);
        visuals.extreme_bg_color = BG;
        visuals.faint_bg_color = BG_SUBTLE;
        visuals.hyperlink_color = BLUE;
        visuals.selection.bg_fill = BLUE;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.error_fg_color = RED;
        visuals.warn_fg_color = ORANGE;
        visuals.text_edit_bg_color = Some(BG);

        let radius = CornerRadius::same(4);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        for (state, fill, border) in [
            (
                &mut widgets.inactive,
                BG_SUBTLE,
                Color32::from_rgb(0xd1, 0xd5, 0xda),
            ),
            (
                &mut widgets.hovered,
                Color32::from_rgb(0xf3, 0xf4, 0xf6),
                Color32::from_rgb(0xc6, 0xcb, 0xd1),
            ),
            (
                &mut widgets.active,
                Color32::from_rgb(0xed, 0xef, 0xf2),
                Color32::from_rgb(0xc6, 0xcb, 0xd1),
            ),
            (
                &mut widgets.open,
                Color32::from_rgb(0xed, 0xef, 0xf2),
                Color32::from_rgb(0xc6, 0xcb, 0xd1),
            ),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke = Stroke::new(1.0, TEXT);
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
    });
}

/// The frame of the light panels.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new().fill(BG)
}

/// A primary (blue) button.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text.into())
            .color(Color32::WHITE)
            .font(strong(13.0)),
    )
    .fill(BLUE)
    .stroke(Stroke::new(1.0, BLUE_HOVER))
    .corner_radius(CornerRadius::same(4))
}
