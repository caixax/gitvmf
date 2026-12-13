//! Small line icons, drawn with the painter so they stay crisp at any
//! scale and need no icon font or image files.

use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2,
};
use gitvmf_core::project::ChangeKind;

use crate::theme;

/// Maps a point of a 16 by 16 design grid into `rect`.
fn at(rect: Rect, x: f32, y: f32) -> Pos2 {
    let scale = rect.width().min(rect.height()) / 16.0;
    let origin = rect.center() - Vec2::splat(8.0 * scale);
    origin + Vec2::new(x, y) * scale
}

fn stroke(rect: Rect, color: Color32) -> Stroke {
    Stroke::new((rect.width() / 16.0 * 1.4).max(1.0), color)
}

fn polyline(painter: &Painter, rect: Rect, points: &[(f32, f32)], color: Color32) {
    let points = points.iter().map(|(x, y)| at(rect, *x, *y)).collect();
    painter.add(Shape::line(points, stroke(rect, color)));
}

/// A downward caret, for drop-down buttons.
pub fn caret_down(painter: &Painter, rect: Rect, color: Color32) {
    let points = vec![at(rect, 4.0, 6.0), at(rect, 12.0, 6.0), at(rect, 8.0, 10.5)];
    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

/// A folder, for projects.
pub fn folder(painter: &Painter, rect: Rect, color: Color32) {
    polyline(
        painter,
        rect,
        &[
            (1.5, 3.0),
            (6.0, 3.0),
            (7.5, 4.8),
            (14.5, 4.8),
            (14.5, 13.0),
            (1.5, 13.0),
            (1.5, 3.0),
        ],
        color,
    );
}

/// A branch: two commits on a line and one on a side line.
pub fn branch(painter: &Painter, rect: Rect, color: Color32) {
    let width = stroke(rect, color);
    let radius = rect.width() / 16.0 * 1.8;
    for (x, y) in [(4.5, 3.0), (4.5, 13.0), (11.5, 4.5)] {
        painter.circle_stroke(at(rect, x, y), radius, width);
    }
    polyline(painter, rect, &[(4.5, 4.8), (4.5, 11.2)], color);
    polyline(
        painter,
        rect,
        &[
            (11.5, 6.3),
            (11.5, 7.5),
            (10.0, 9.0),
            (6.0, 9.5),
            (4.6, 11.0),
        ],
        color,
    );
}

/// An arrow, up or down, for push and pull.
pub fn arrow(painter: &Painter, rect: Rect, color: Color32, up: bool) {
    let (tip, tail) = if up { (2.5, 13.5) } else { (13.5, 2.5) };
    polyline(painter, rect, &[(8.0, tail), (8.0, tip)], color);
    let back = if up { tip + 4.0 } else { tip - 4.0 };
    polyline(
        painter,
        rect,
        &[(4.0, back), (8.0, tip), (12.0, back)],
        color,
    );
}

/// Two arrows in a circle, for fetching.
pub fn sync(painter: &Painter, rect: Rect, color: Color32) {
    let arc = |from: f32, to: f32| -> Vec<(f32, f32)> {
        (0..=8)
            .map(|step| {
                let angle = from + (to - from) * step as f32 / 8.0;
                (8.0 + 5.5 * angle.cos(), 8.0 + 5.5 * angle.sin())
            })
            .collect()
    };
    use std::f32::consts::PI;
    polyline(painter, rect, &arc(PI * 1.15, PI * 1.95), color);
    polyline(painter, rect, &arc(PI * 0.15, PI * 0.95), color);
    polyline(
        painter,
        rect,
        &[(11.2, 1.6), (13.3, 4.0), (10.4, 4.9)],
        color,
    );
    polyline(
        painter,
        rect,
        &[(4.8, 14.4), (2.7, 12.0), (5.6, 11.1)],
        color,
    );
}

/// A check mark.
pub fn check(painter: &Painter, rect: Rect, color: Color32) {
    polyline(
        painter,
        rect,
        &[(3.0, 8.5), (6.5, 12.0), (13.0, 4.5)],
        color,
    );
}

/// The color that stands for a kind of change.
pub fn change_color(kind: ChangeKind) -> Color32 {
    match kind {
        ChangeKind::Added => theme::p().green,
        ChangeKind::Modified => theme::p().yellow,
        ChangeKind::Deleted => theme::p().red,
        ChangeKind::Renamed => theme::p().purple,
        ChangeKind::Conflicted => theme::p().orange,
    }
}

/// The square badge of a changed file: a dot for modified, plus for added,
/// minus for deleted, an arrow for renamed and a bang for conflicts.
pub fn change_badge(painter: &Painter, rect: Rect, kind: ChangeKind, color: Option<Color32>) {
    let color = color.unwrap_or_else(|| change_color(kind));
    let square = Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.78));
    painter.rect_stroke(
        square,
        CornerRadius::same(2),
        stroke(rect, color),
        StrokeKind::Inside,
    );
    match kind {
        ChangeKind::Modified => {
            painter.circle_filled(rect.center(), rect.width() / 16.0 * 2.0, color);
        }
        ChangeKind::Added => {
            polyline(painter, rect, &[(8.0, 5.0), (8.0, 11.0)], color);
            polyline(painter, rect, &[(5.0, 8.0), (11.0, 8.0)], color);
        }
        ChangeKind::Deleted => polyline(painter, rect, &[(5.0, 8.0), (11.0, 8.0)], color),
        ChangeKind::Renamed => {
            polyline(painter, rect, &[(5.0, 8.0), (11.0, 8.0)], color);
            polyline(
                painter,
                rect,
                &[(8.5, 5.5), (11.0, 8.0), (8.5, 10.5)],
                color,
            );
        }
        ChangeKind::Conflicted => {
            polyline(painter, rect, &[(8.0, 4.8), (8.0, 9.0)], color);
            painter.circle_filled(at(rect, 8.0, 11.3), rect.width() / 16.0, color);
        }
    }
}

/// A spinning arc, for work in progress. Needs repainting while shown.
pub fn spinner(painter: &Painter, rect: Rect, color: Color32, time: f64) {
    let start = (time * 6.0) as f32;
    let points: Vec<Pos2> = (0..=12)
        .map(|step| {
            let angle = start + step as f32 / 12.0 * 4.5;
            at(rect, 8.0 + 5.5 * angle.cos(), 8.0 + 5.5 * angle.sin())
        })
        .collect();
    painter.add(Shape::line(points, stroke(rect, color)));
}

/// A square icon area of `size` at the start of `rect`, vertically centered.
pub fn slot(rect: Rect, x: f32, size: f32) -> Rect {
    Rect::from_min_size(
        pos2(rect.left() + x, rect.center().y - size / 2.0),
        Vec2::splat(size),
    )
}
