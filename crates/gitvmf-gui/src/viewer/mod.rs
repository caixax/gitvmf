//! The 3D view of a map change: brushes and entities colored by what
//! happened to them (added green, removed red, changed yellow), with an
//! orbit and fly camera and click to see what changed in an object.

pub mod render;

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use eframe::egui::{self, Color32, CornerRadius, Key as KeyCode, Sense, Ui, Vec2};
use gitvmf_core::diff::{MapDiff, ObjectKind, format_point, render as render_lines};
use gitvmf_core::project::FileDiff;
use gitvmf_core::scene::{Scene, SceneObject, Status};

use crate::app::Action;
use crate::{theme, widgets};

/// Vertical field of view, in radians.
const FOV: f32 = 1.0;
/// Height of the panel under the viewport that describes the selection.
const INFO_HEIGHT: f32 = 58.0;

static GENERATION: AtomicU64 = AtomicU64::new(1);

/// Which map change a scene shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneKey {
    /// The version, `None` for the unsaved changes.
    pub commit: Option<String>,
    /// The map path in the project.
    pub path: String,
}

/// A scene with its vertices, built in the background.
pub struct Loaded {
    scene: Arc<Scene>,
    mesh: Arc<render::Mesh>,
}

impl Loaded {
    pub fn new(scene: Scene) -> Loaded {
        let mesh = Arc::new(render::Mesh::new(
            &scene,
            GENERATION.fetch_add(1, Ordering::Relaxed),
        ));
        Loaded {
            scene: Arc::new(scene),
            mesh,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Camera {
    target: [f32; 3],
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera {
            target: [0.0; 3],
            yaw: -2.3,
            pitch: 0.65,
            distance: 1024.0,
        }
    }
}

type Mat = [[f32; 4]; 4];

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add_scaled(a: [f32; 3], b: [f32; 3], scale: f32) -> [f32; 3] {
    [
        a[0] + b[0] * scale,
        a[1] + b[1] * scale,
        a[2] + b[2] * scale,
    ]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(a: [f32; 3]) -> [f32; 3] {
    let length = dot(a, a).sqrt().max(1e-6);
    [a[0] / length, a[1] / length, a[2] / length]
}

impl Camera {
    fn eye(&self) -> [f32; 3] {
        let direction = [
            self.pitch.cos() * self.yaw.cos(),
            self.pitch.cos() * self.yaw.sin(),
            self.pitch.sin(),
        ];
        add_scaled(self.target, direction, self.distance)
    }

    /// Forward, right and up directions.
    fn basis(&self) -> ([f32; 3], [f32; 3], [f32; 3]) {
        let forward = normalize(sub(self.target, self.eye()));
        let right = normalize(cross(forward, [0.0, 0.0, 1.0]));
        let up = cross(right, forward);
        (forward, right, up)
    }

    fn view_proj(&self, aspect: f32, extent: f32) -> Mat {
        let eye = self.eye();
        let (f, s, u) = self.basis();
        let view: Mat = [
            [s[0], u[0], -f[0], 0.0],
            [s[1], u[1], -f[1], 0.0],
            [s[2], u[2], -f[2], 0.0],
            [-dot(s, eye), -dot(u, eye), dot(f, eye), 1.0],
        ];
        let near = (self.distance * 0.002).max(0.5);
        let far = (self.distance + extent) * 4.0;
        let h = 1.0 / (FOV / 2.0).tan();
        let r = far / (near - far);
        let proj: Mat = [
            [h / aspect, 0.0, 0.0, 0.0],
            [0.0, h, 0.0, 0.0],
            [0.0, 0.0, r, -1.0],
            [0.0, 0.0, r * near, 0.0],
        ];
        let mut out = [[0.0; 4]; 4];
        for (column, out_column) in out.iter_mut().enumerate() {
            for (row, value) in out_column.iter_mut().enumerate() {
                *value = (0..4).map(|k| proj[k][row] * view[column][k]).sum();
            }
        }
        out
    }

    /// The ray through a point of the viewport, `ndc` from -1 to 1.
    fn ray(&self, ndc: [f32; 2], aspect: f32) -> ([f32; 3], [f32; 3]) {
        let (f, s, u) = self.basis();
        let tan = (FOV / 2.0).tan();
        let direction = add_scaled(add_scaled(f, s, ndc[0] * tan * aspect), u, ndc[1] * tan);
        (self.eye(), normalize(direction))
    }

    fn focus(&mut self, min: [f32; 3], max: [f32; 3]) {
        self.target = [0, 1, 2].map(|axis| (min[axis] + max[axis]) / 2.0);
        let size = sub(max, min);
        self.distance = (dot(size, size).sqrt() * 1.1).max(160.0);
    }
}

/// The 3D view and what it shows.
pub struct Viewer {
    available: bool,
    loaded: Option<(SceneKey, Loaded)>,
    pending: Option<SceneKey>,
    error: Option<(SceneKey, String)>,
    stale: bool,
    camera: Camera,
    selected: Option<usize>,
    show_unchanged: bool,
}

impl Viewer {
    /// A viewer; `available` is whether wgpu is there to draw it.
    pub fn new(available: bool) -> Viewer {
        Viewer {
            available,
            loaded: None,
            pending: None,
            error: None,
            stale: false,
            camera: Camera::default(),
            selected: None,
            show_unchanged: true,
        }
    }

    /// Builds the scene again the next time it is shown, after the project
    /// was read again.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Takes a scene built in the background.
    pub fn finish(&mut self, key: SceneKey, result: Result<Loaded, String>) {
        if self.pending.as_ref() != Some(&key) {
            return;
        }
        self.pending = None;
        match result {
            Ok(loaded) => {
                let same = self.loaded.as_ref().is_some_and(|(old, _)| *old == key);
                if !same {
                    self.selected = None;
                    if let Some((min, max)) = loaded.scene.focus_bounds() {
                        self.camera.focus(min, max);
                    }
                } else if self
                    .selected
                    .is_some_and(|index| index >= loaded.scene.objects.len())
                {
                    self.selected = None;
                }
                self.loaded = Some((key, loaded));
                self.error = None;
            }
            Err(message) => self.error = Some((key, message)),
        }
    }

    /// Shows the change of `file` in 3D, asking for the scene when needed.
    pub fn show(&mut self, ui: &mut Ui, file: &FileDiff, key: SceneKey, actions: &mut Vec<Action>) {
        if !self.available {
            widgets::empty_state(
                ui,
                "The 3D view is not available",
                "It needs a graphics card driver with Vulkan, DirectX 12 or Metal.",
            );
            return;
        }
        let current = self
            .loaded
            .as_ref()
            .is_some_and(|(loaded, _)| *loaded == key);
        if (!current || self.stale) && self.pending.as_ref() != Some(&key) {
            self.stale = false;
            self.pending = Some(key.clone());
            actions.push(Action::LoadScene(key.clone()));
        }
        if let Some((failed, message)) = &self.error
            && *failed == key
        {
            widgets::empty_state(ui, "The 3D view cannot be built", message);
            return;
        }
        if !current {
            widgets::empty_state(ui, "Building the 3D view...", "");
            return;
        }
        let Some((_, loaded)) = &self.loaded else {
            return;
        };
        let scene = loaded.scene.clone();
        let scene = scene.as_ref();
        let mesh = loaded.mesh.clone();
        let changed: Vec<usize> = scene.changed().map(|(index, _)| index).collect();

        self.toolbar(ui, scene, &changed);
        let size = ui.available_size() - Vec2::new(0.0, INFO_HEIGHT);
        let (rect, response) =
            ui.allocate_exact_size(size.max(Vec2::splat(64.0)), Sense::click_and_drag());
        let aspect = rect.width() / rect.height().max(1.0);
        let extent = scene.focus_bounds().map_or(1024.0, |(min, max)| {
            dot(sub(max, min), sub(max, min)).sqrt()
        });
        self.handle_input(ui, &response, rect, scene, aspect);

        render::paint(
            ui,
            render::Frame {
                mesh,
                view_proj: self.camera.view_proj(aspect, extent),
                light: [0.35, 0.55, 0.75],
                selected: self.selected,
                show_unchanged: self.show_unchanged,
                background: Color32::from_rgb(30, 33, 39),
                rect,
            },
        );
        ui.painter().text(
            rect.left_bottom() + Vec2::new(10.0, -8.0),
            egui::Align2::LEFT_BOTTOM,
            "Drag to turn, right drag to move, scroll to zoom, WASD and QE to fly, click to select, F to frame",
            theme::body(11.5),
            Color32::from_gray(150),
        );
        if changed.is_empty() {
            ui.painter().text(
                rect.center_top() + Vec2::new(0.0, 16.0),
                egui::Align2::CENTER_TOP,
                "No brushes or entities changed in this map",
                theme::body(13.0),
                Color32::from_gray(200),
            );
        }
        self.info(ui, scene, file.map.as_ref());
    }

    fn toolbar(&mut self, ui: &mut Ui, scene: &Scene, changed: &[usize]) {
        widgets::header_bar(ui, |ui| {
            for (status, label) in [
                (Status::Added, "Added"),
                (Status::Modified, "Changed"),
                (Status::Removed, "Removed"),
            ] {
                let count = changed
                    .iter()
                    .filter(|index| scene.objects[**index].status == status)
                    .count();
                let [r, g, b, _] = render::color(status);
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().rect_filled(
                    dot_rect,
                    CornerRadius::same(2),
                    Color32::from_rgb(r, g, b),
                );
                ui.label(format!("{label} {count}"));
                ui.add_space(6.0);
            }
            if scene
                .objects
                .iter()
                .any(|object| object.status == Status::Before)
            {
                let [r, g, b, _] = render::color(Status::Before);
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().rect_stroke(
                    dot_rect,
                    CornerRadius::same(2),
                    egui::Stroke::new(1.5, Color32::from_rgb(r, g, b)),
                    egui::StrokeKind::Inside,
                );
                ui.label("Where it was");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.checkbox(&mut self.show_unchanged, "Whole map")
                    .on_hover_text("Show the brushes that did not change, see-through");
                let enabled = !changed.is_empty();
                let position = self
                    .selected
                    .and_then(|selected| changed.iter().position(|index| *index == selected));
                if ui
                    .add_enabled(enabled, egui::Button::new("Next"))
                    .on_hover_text("Select the next change and go to it")
                    .clicked()
                {
                    let next = position.map_or(0, |at| (at + 1) % changed.len());
                    self.select(scene, changed[next], true);
                }
                if ui
                    .add_enabled(enabled, egui::Button::new("Previous"))
                    .on_hover_text("Select the previous change and go to it")
                    .clicked()
                {
                    let previous = position.map_or(changed.len() - 1, |at| {
                        (at + changed.len() - 1) % changed.len()
                    });
                    self.select(scene, changed[previous], true);
                }
                if ui
                    .button("Frame")
                    .on_hover_text("Show all the changes (F)")
                    .clicked()
                {
                    self.selected = None;
                    if let Some((min, max)) = scene.focus_bounds() {
                        self.camera.focus(min, max);
                    }
                }
            });
        });
    }

    fn select(&mut self, scene: &Scene, index: usize, focus: bool) {
        self.selected = Some(index);
        if focus {
            let object = &scene.objects[index];
            self.camera.focus(object.min, object.max);
            self.camera.distance = self.camera.distance.max(320.0);
        }
    }

    fn handle_input(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        rect: egui::Rect,
        scene: &Scene,
        aspect: f32,
    ) {
        let camera = &mut self.camera;
        if response.dragged_by(egui::PointerButton::Primary) {
            let delta = response.drag_delta();
            camera.yaw -= delta.x * 0.008;
            camera.pitch = (camera.pitch + delta.y * 0.008).clamp(-1.5, 1.5);
        }
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let delta = response.drag_delta();
            let (_, right, up) = camera.basis();
            let scale = camera.distance * 2.0 * (FOV / 2.0).tan() / rect.height().max(1.0);
            camera.target = add_scaled(camera.target, right, -delta.x * scale);
            camera.target = add_scaled(camera.target, up, delta.y * scale);
        }
        if response.hovered() {
            let scroll = ui.input(|input| input.smooth_scroll_delta.y);
            if scroll != 0.0 {
                camera.distance =
                    (camera.distance * (-scroll * 0.002).exp()).clamp(16.0, 200_000.0);
            }
            let typing = ui.ctx().memory(|memory| memory.focused().is_some());
            if !typing {
                let (forward, right, _) = camera.basis();
                let step = camera.distance * 0.9 * ui.input(|input| input.stable_dt).min(0.1);
                let mut moved = false;
                for (key, direction, sign) in [
                    (KeyCode::W, forward, 1.0),
                    (KeyCode::S, forward, -1.0),
                    (KeyCode::D, right, 1.0),
                    (KeyCode::A, right, -1.0),
                    (KeyCode::E, [0.0, 0.0, 1.0], 1.0),
                    (KeyCode::Q, [0.0, 0.0, 1.0], -1.0),
                ] {
                    if ui.input(|input| input.key_down(key)) {
                        camera.target = add_scaled(camera.target, direction, step * sign);
                        moved = true;
                    }
                }
                if moved {
                    ui.ctx().request_repaint();
                }
                if ui.input(|input| input.key_pressed(KeyCode::F)) {
                    match self.selected.map(|index| &scene.objects[index]) {
                        Some(object) => {
                            let (min, max) = (object.min, object.max);
                            self.camera.focus(min, max);
                        }
                        None => {
                            if let Some((min, max)) = scene.focus_bounds() {
                                self.camera.focus(min, max);
                            }
                        }
                    }
                }
            }
        }
        if response.clicked()
            && let Some(pointer) = response.interact_pointer_pos()
        {
            let ndc = [
                (pointer.x - rect.left()) / rect.width() * 2.0 - 1.0,
                1.0 - (pointer.y - rect.top()) / rect.height() * 2.0,
            ];
            let (origin, direction) = self.camera.ray(ndc, aspect);
            self.selected = scene
                .pick(origin, direction)
                .filter(|(index, _)| {
                    self.show_unchanged || scene.objects[*index].status != Status::Unchanged
                })
                .map(|(index, _)| index);
        }
        if response.double_clicked()
            && let Some(index) = self.selected
        {
            self.select(scene, index, true);
        }
    }

    fn info(&self, ui: &mut Ui, scene: &Scene, map: Option<&MapDiff>) {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), INFO_HEIGHT), Sense::hover());
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(Vec2::new(14.0, 8.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let Some(object) = self.selected.map(|index| &scene.objects[index]) else {
            widgets::muted(
                &mut child,
                "Click a brush or an entity to see what changed in it.",
            );
            return;
        };
        let text = describe(object, map);
        let [r, g, b, _] = render::color(object.status);
        let (dot_rect, _) = child.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        child
            .painter()
            .rect_filled(dot_rect, CornerRadius::same(2), Color32::from_rgb(r, g, b));
        let center = object.center().map(f64::from);
        let coordinates = format_point(center);
        child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("Copy position")
                .on_hover_text(format!("Copy {coordinates} to the clipboard"))
                .clicked()
            {
                ui.ctx().copy_text(coordinates.clone());
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).font(theme::body(13.0))).wrap());
            });
        });
    }
}

/// The diff line of an object, or its name when it did not change.
fn describe(object: &SceneObject, map: Option<&MapDiff>) -> String {
    let find = |kind: ObjectKind, id: u64| {
        map.and_then(|map| {
            map.objects
                .iter()
                .find(|change| change.kind == kind && change.id == id)
        })
    };
    let change = find(object.kind, object.id).or_else(|| {
        object
            .entity
            .and_then(|entity| find(ObjectKind::Entity, entity))
    });
    if let Some(change) = change {
        let single = MapDiff {
            objects: vec![change.clone()],
            ..MapDiff::default()
        };
        if let Some(line) = render_lines(&single).into_iter().next() {
            return line.text;
        }
    }
    let name = match (object.kind, &object.classname, object.entity) {
        (ObjectKind::Solid, Some(class), Some(entity)) => {
            format!("solid {} of entity {entity} {class}", object.id)
        }
        (ObjectKind::Solid, _, _) => format!("solid {}", object.id),
        (_, class, _) => format!(
            "entity {} {}",
            object.id,
            class.as_deref().unwrap_or("(no class)")
        ),
    };
    format!(
        "{name} at ({}), unchanged",
        format_point(object.center().map(f64::from))
    )
}
