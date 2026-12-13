//! Pictures of materials, loaded in the background the first time they are
//! shown and kept for the open project.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, ColorImage, CornerRadius, Sense, TextureHandle, Ui, Vec2};
use gitvmf_core::Project;
use gitvmf_core::assets::preview::TextureFinder;
use gitvmf_core::assets::vtf::Image;

use crate::app::App;
use crate::theme;
use crate::worker::Worker;

/// The task that reads pictures.
const TASK: &str = "Loading texture previews";
/// Largest side of a loaded picture, in pixels.
const LOAD_SIZE: u32 = 256;

enum Slot {
    /// Asked for, not read yet.
    Loading,
    /// Read, waiting to be uploaded to the graphics card.
    Decoded(Image),
    /// Ready to draw.
    Ready(TextureHandle),
    /// Not found or not readable.
    Missing,
}

#[derive(Default)]
struct State {
    root: Option<PathBuf>,
    finder: Option<Arc<TextureFinder>>,
    slots: HashMap<String, Slot>,
    wanted: Vec<String>,
}

/// The material pictures of the open project.
#[derive(Default)]
pub struct Previews {
    state: RefCell<State>,
}

impl Previews {
    /// Forgets every picture when another project is opened.
    fn follow(&self, root: Option<&Path>) {
        let mut state = self.state.borrow_mut();
        if state.root.as_deref() != root {
            *state = State {
                root: root.map(Path::to_path_buf),
                ..State::default()
            };
        }
    }

    /// Draws the picture of `material` in a square of `size` points, or a
    /// plain square while it loads or when there is none. Hovering shows a
    /// larger picture with the name.
    pub fn thumbnail(&self, ui: &mut Ui, material: &str, size: f32) -> egui::Response {
        let key = material.to_ascii_lowercase();
        let texture = {
            let mut state = self.state.borrow_mut();
            let slot = state.slots.entry(key.clone()).or_insert(Slot::Loading);
            if let Slot::Decoded(image) = slot {
                let color = ColorImage::from_rgba_unmultiplied(
                    [image.width as usize, image.height as usize],
                    &image.rgba,
                );
                *slot = Slot::Ready(ui.ctx().load_texture(
                    format!("material:{key}"),
                    color,
                    egui::TextureOptions::LINEAR,
                ));
            }
            match slot {
                Slot::Ready(texture) => Some(texture.clone()),
                Slot::Loading => {
                    if !state.wanted.contains(&key) {
                        state.wanted.push(key);
                    }
                    None
                }
                _ => None,
            }
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let painter = ui.painter_at(rect);
        match &texture {
            Some(texture) => {
                let fitted = fit(texture.resolution_vec2(), rect.size());
                let image_rect = egui::Rect::from_center_size(rect.center(), fitted);
                painter.rect_filled(rect, CornerRadius::same(2), theme::p().bg_subtle);
                painter.image(
                    texture.id(),
                    image_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            None => {
                painter.rect_filled(rect, CornerRadius::same(2), theme::p().bg_subtle);
            }
        }
        painter.rect_stroke(
            rect,
            CornerRadius::same(2),
            egui::Stroke::new(1.0, theme::p().border),
            egui::StrokeKind::Inside,
        );
        response.on_hover_ui(|ui| {
            if let Some(texture) = &texture {
                let size = fit(texture.resolution_vec2(), Vec2::splat(256.0));
                ui.image((texture.id(), size));
                ui.label(egui::RichText::new(material).color(theme::p().text_muted));
            } else {
                ui.label(material);
            }
        })
    }
}

/// `size` scaled to fit in `bounds`, keeping its shape.
fn fit(size: Vec2, bounds: Vec2) -> Vec2 {
    let scale = (bounds.x / size.x.max(1.0)).min(bounds.y / size.y.max(1.0));
    size * scale
}

/// Starts reading the pictures asked for in the last frame, if any.
pub fn load(app: &mut App) {
    let root = app.project.as_ref().map(|project| project.root.clone());
    app.previews.follow(root.as_deref());
    let Some(root) = root else { return };
    if app.worker.is_running(TASK) {
        return;
    }
    let (wanted, finder) = {
        let mut state = app.previews.state.borrow_mut();
        (std::mem::take(&mut state.wanted), state.finder.clone())
    };
    if wanted.is_empty() {
        return;
    }
    spawn(&mut app.worker, root, finder, wanted);
}

fn spawn(
    worker: &mut Worker,
    root: PathBuf,
    finder: Option<Arc<TextureFinder>>,
    wanted: Vec<String>,
) {
    worker.spawn(TASK, move |session, _| {
        let finder = finder.unwrap_or_else(|| {
            Arc::new(match Project::open(session, &root) {
                Ok(project) => project.texture_finder(session),
                Err(_) => TextureFinder::new(&root, None),
            })
        });
        let images: Vec<(String, Option<Image>)> = wanted
            .into_iter()
            .map(|material| {
                let image = finder.material(&material, LOAD_SIZE).map(Image::opaque);
                (material, image)
            })
            .collect();
        Box::new(move |app: &mut App| {
            let mut state = app.previews.state.borrow_mut();
            if state.root.as_deref() != Some(root.as_path()) {
                return;
            }
            state.finder = Some(finder);
            for (material, image) in images {
                let slot = image.map_or(Slot::Missing, Slot::Decoded);
                state.slots.insert(material, slot);
            }
        })
    });
}
