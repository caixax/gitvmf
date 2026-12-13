//! The screenshots of the README, rendered offscreen: no window opens and
//! nothing on the desktop is touched. They need a demo project, so they
//! only run when asked:
//!
//! ```text
//! GITVMF_CONFIG_DIR=<settings> GITVMF_SCREENSHOT_PROJECT=<project> \
//! GITVMF_SCREENSHOTS=<output folder> \
//! cargo test -p gitvmf-gui screenshots -- --ignored
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::Harness;

use crate::app::{App, Tab};
use crate::state::Appearance;

/// Steps the app until its background work is done.
fn settle(harness: &mut Harness<'_, App>) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        harness.step();
        let app = harness.state();
        let busy = app.loading || !app.worker.running().is_empty() || !app.actions.is_empty();
        if !busy || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    harness.run_steps(4);
}

#[test]
#[ignore = "writes the README screenshots from a demo project"]
fn screenshots() {
    let (Ok(output), Ok(project)) = (
        std::env::var("GITVMF_SCREENSHOTS"),
        std::env::var("GITVMF_SCREENSHOT_PROJECT"),
    ) else {
        eprintln!("set GITVMF_SCREENSHOTS and GITVMF_SCREENSHOT_PROJECT");
        return;
    };
    let output = PathBuf::from(output);
    std::fs::create_dir_all(&output).unwrap();
    let shots = [
        ("changes-light", Appearance::Light, Tab::Changes, false),
        ("history-dark", Appearance::Dark, Tab::History, false),
        ("assets-light", Appearance::Light, Tab::Assets, false),
        ("changes-dark", Appearance::Dark, Tab::Changes, false),
        ("viewer-dark", Appearance::Dark, Tab::Changes, true),
    ];
    for (name, appearance, tab, three_d) in shots {
        let start = PathBuf::from(&project);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1180.0, 740.0))
            .wgpu()
            .build_eframe(move |cc| App::new(cc, Some(start)));
        harness.state_mut().gui.appearance = appearance;
        settle(&mut harness);
        {
            let app = harness.state_mut();
            app.tab = tab;
            app.view.diff_3d = three_d;
            if tab == Tab::History
                && let Some(project) = &app.project
                && let Some(commit) = project.log.get(1)
            {
                let id = commit.revision.as_str().to_owned();
                app.view.selected_commit = Some(id.clone());
                app.actions.push(crate::app::Action::ShowCommit(id));
            }
            if tab == Tab::Assets {
                app.actions.push(crate::app::Action::CheckAssets);
            }
        }
        settle(&mut harness);
        if let Some(project) = &mut harness.state_mut().project {
            // Tests run outside the install folder, where gitvmf.exe is missing.
            project
                .warnings
                .retain(|warning| !warning.starts_with("gitvmf.exe was not found"));
        }
        if three_d {
            // Select the added brush, as a click would.
            let at = egui::pos2(720.0, 470.0);
            harness.hover_at(at);
            harness.run_steps(1);
            for pressed in [true, false] {
                harness.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.run_steps(1);
            }
            harness.hover_at(egui::pos2(-50.0, -50.0));
        }
        harness.run_steps(2);
        let image = harness.render().expect("render the window");
        image
            .save(output.join(format!("{name}.png")))
            .expect("write the screenshot");
    }
}
