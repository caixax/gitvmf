//! The `gitvmf-gui` desktop application: a window over the same library as
//! the `gitvmf` command line tool, which it ships with and which git runs
//! for the map filters.

// Release builds start without a console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod data;
mod dialogs;
mod icons;
mod logo;
mod previews;
#[cfg(test)]
mod screenshots;
mod state;
mod theme;
mod toolbar;
mod viewer;
mod views;
mod widgets;
mod worker;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("gitvmf")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([860.0, 560.0])
            .with_icon(std::sync::Arc::new(logo::icon(64))),
        ..Default::default()
    };
    eframe::run_native(
        "gitvmf",
        options,
        Box::new(|cc| {
            let start = std::env::args_os().nth(1).map(std::path::PathBuf::from);
            Ok(Box::new(app::App::new(cc, start)))
        }),
    )
}
