//! Colors, fonts and widget style.
//!
//! The look follows familiar desktop git clients: a dark toolbar, panels
//! with thin borders, one blue accent for selection and primary actions,
//! and green, yellow and red only where they carry meaning. There is a
//! light and a dark palette; [`p`] gives the one in use.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Vec2,
};

/// The colors of one appearance.
pub struct Palette {
    pub toolbar_bg: Color32,
    pub toolbar_hover: Color32,
    pub toolbar_border: Color32,
    pub toolbar_text: Color32,
    pub toolbar_caption: Color32,
    pub toolbar_badge: Color32,
    pub bg: Color32,
    pub bg_subtle: Color32,
    pub bg_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub blue: Color32,
    pub blue_hover: Color32,
    pub blue_light: Color32,
    pub info_border: Color32,
    pub tab_mark: Color32,
    pub green: Color32,
    pub yellow: Color32,
    pub red: Color32,
    pub purple: Color32,
    pub orange: Color32,
    pub added_bg: Color32,
    pub added_gutter: Color32,
    pub removed_bg: Color32,
    pub removed_gutter: Color32,
    pub modified_bg: Color32,
    pub modified_gutter: Color32,
    pub modified_marker: Color32,
    pub warning_bg: Color32,
    pub warning_border: Color32,
    pub warning_text: Color32,
    pub error_bg: Color32,
    pub error_border: Color32,
    pub pill: Color32,
    pub widget: Color32,
    pub widget_border: Color32,
    pub widget_hover: Color32,
    pub widget_hover_border: Color32,
    pub widget_active: Color32,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

pub static LIGHT: Palette = Palette {
    toolbar_bg: rgb(0x24292e),
    toolbar_hover: rgb(0x2f363d),
    toolbar_border: rgb(0x141414),
    toolbar_text: rgb(0xffffff),
    toolbar_caption: rgb(0x959da5),
    toolbar_badge: rgb(0x444d56),
    bg: rgb(0xffffff),
    bg_subtle: rgb(0xf6f8fa),
    bg_hover: rgb(0xf6f8fa),
    border: rgb(0xe1e4e8),
    text: rgb(0x24292e),
    text_muted: rgb(0x586069),
    blue: rgb(0x0366d6),
    blue_hover: rgb(0x005cc5),
    blue_light: rgb(0xf1f8ff),
    info_border: rgb(0xc8e1ff),
    tab_mark: rgb(0xf9826c),
    green: rgb(0x28a745),
    yellow: rgb(0xd0b44c),
    red: rgb(0xd73a49),
    purple: rgb(0x6f42c1),
    orange: rgb(0xe36209),
    added_bg: rgb(0xe6ffed),
    added_gutter: rgb(0xcdffd8),
    removed_bg: rgb(0xffeef0),
    removed_gutter: rgb(0xffdce0),
    modified_bg: rgb(0xfffbdd),
    modified_gutter: rgb(0xfff5b1),
    modified_marker: rgb(0xb08800),
    warning_bg: rgb(0xfff8c5),
    warning_border: rgb(0xf9c513),
    warning_text: rgb(0x9a6e00),
    error_bg: rgb(0xffeef0),
    error_border: rgb(0xfdaeb7),
    pill: rgb(0xeaecef),
    widget: rgb(0xf6f8fa),
    widget_border: rgb(0xd1d5da),
    widget_hover: rgb(0xf3f4f6),
    widget_hover_border: rgb(0xc6cbd1),
    widget_active: rgb(0xedeff2),
};

pub static DARK: Palette = Palette {
    toolbar_bg: rgb(0x0d1117),
    toolbar_hover: rgb(0x161b22),
    toolbar_border: rgb(0x010409),
    toolbar_text: rgb(0xf0f6fc),
    toolbar_caption: rgb(0x8b949e),
    toolbar_badge: rgb(0x30363d),
    bg: rgb(0x1c2128),
    bg_subtle: rgb(0x22272e),
    bg_hover: rgb(0x262c33),
    border: rgb(0x373e47),
    text: rgb(0xe6edf3),
    text_muted: rgb(0x8b949e),
    blue: rgb(0x1f6feb),
    blue_hover: rgb(0x388bfd),
    blue_light: rgb(0x0c2d6b),
    info_border: rgb(0x1f6feb),
    tab_mark: rgb(0xf78166),
    green: rgb(0x3fb950),
    yellow: rgb(0xd29922),
    red: rgb(0xf85149),
    purple: rgb(0xa371f7),
    orange: rgb(0xdb6d28),
    added_bg: rgb(0x12261e),
    added_gutter: rgb(0x1b4721),
    removed_bg: rgb(0x2d1519),
    removed_gutter: rgb(0x5d1a22),
    modified_bg: rgb(0x2a2412),
    modified_gutter: rgb(0x4d3d0b),
    modified_marker: rgb(0xd29922),
    warning_bg: rgb(0x2a2412),
    warning_border: rgb(0x9e6a03),
    warning_text: rgb(0xd29922),
    error_bg: rgb(0x2d1519),
    error_border: rgb(0x8e1519),
    pill: rgb(0x373e47),
    widget: rgb(0x22272e),
    widget_border: rgb(0x444c56),
    widget_hover: rgb(0x2d333b),
    widget_hover_border: rgb(0x545d68),
    widget_active: rgb(0x373e47),
};

static DARK_MODE: AtomicBool = AtomicBool::new(false);

/// The palette in use.
pub fn p() -> &'static Palette {
    if DARK_MODE.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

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

/// Loads the fonts. Done once.
pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
}

/// Switches to the light or the dark palette and styles the widgets with it.
pub fn apply(ctx: &egui::Context, dark: bool) {
    DARK_MODE.store(dark, Ordering::Relaxed);
    let palette = p();
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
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
        *visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.override_text_color = Some(palette.text);
        visuals.panel_fill = palette.bg;
        visuals.window_fill = palette.bg;
        visuals.window_stroke = Stroke::new(1.0, palette.border);
        visuals.window_corner_radius = CornerRadius::same(6);
        visuals.menu_corner_radius = CornerRadius::same(4);
        visuals.extreme_bg_color = palette.bg;
        visuals.faint_bg_color = palette.bg_subtle;
        visuals.hyperlink_color = palette.blue_hover;
        visuals.selection.bg_fill = palette.blue;
        visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        visuals.error_fg_color = palette.red;
        visuals.warn_fg_color = palette.orange;
        visuals.text_edit_bg_color = Some(palette.bg);

        let radius = CornerRadius::same(4);
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = palette.bg;
        widgets.noninteractive.weak_bg_fill = palette.bg;
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
        for (state, fill, border) in [
            (&mut widgets.inactive, palette.widget, palette.widget_border),
            (
                &mut widgets.hovered,
                palette.widget_hover,
                palette.widget_hover_border,
            ),
            (
                &mut widgets.active,
                palette.widget_active,
                palette.widget_hover_border,
            ),
            (
                &mut widgets.open,
                palette.widget_active,
                palette.widget_hover_border,
            ),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, border);
            state.fg_stroke = Stroke::new(1.0, palette.text);
            state.corner_radius = radius;
            state.expansion = 0.0;
        }
    });
}

/// The frame of the panels.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new().fill(p().bg)
}

/// A primary (blue) button.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text.into())
            .color(Color32::WHITE)
            .font(strong(13.0)),
    )
    .fill(p().blue)
    .stroke(Stroke::new(1.0, p().blue_hover))
    .corner_radius(CornerRadius::same(4))
}
