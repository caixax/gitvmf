//! The hammer logo, drawn from the same shapes as `docs/images/logo-*.svg`
//! so the program needs no image files: the window icon and the picture on
//! the start screen.

use std::f32::consts::FRAC_1_SQRT_2;

use eframe::egui::{self, ColorImage, IconData};

fn in_rounded_rect(
    x: f32,
    y: f32,
    (left, top, right, bottom): (f32, f32, f32, f32),
    radius: f32,
) -> bool {
    if x < left || x > right || y < top || y > bottom {
        return false;
    }
    let cx = x.clamp(left + radius, right - radius);
    let cy = y.clamp(top + radius, bottom - radius);
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

/// Whether a point of the 100 by 100 logo square is on the hammer. The SVG
/// draws the shapes upright, then translates them by (1, -2) and turns
/// them 45 degrees around the center; this undoes that for the point.
pub fn inside(x: f32, y: f32) -> bool {
    let (dx, dy) = (x - 50.0, y - 50.0);
    let qx = FRAC_1_SQRT_2 * (dx + dy) + 50.0 - 1.0;
    let qy = FRAC_1_SQRT_2 * (dy - dx) + 50.0 + 2.0;
    let taper = (30.0 - qx).max(0.0) * 3.5 / 13.0;
    let head = (17.0..=70.0).contains(&qx) && qy >= 17.0 + taper && qy <= 33.0 - taper;
    let face = in_rounded_rect(qx, qy, (68.0, 12.0, 82.0, 38.0), 3.5);
    let collar = in_rounded_rect(qx, qy, (43.0, 31.0, 57.0, 39.0), 1.5);
    let half = 4.5 + (qy - 37.0) * 1.5 / 47.0;
    let shaft = (37.0..=84.0).contains(&qy) && (qx - 50.0).abs() <= half;
    let end = (qx - 50.0).powi(2) + (qy - 84.0).powi(2) <= 36.0;
    head || face || collar || shaft || end
}

/// How much of a pixel the hammer covers, sampling it 4 by 4. `scale` maps
/// pixels to logo units and `offset` is the logo position of pixel 0.
fn coverage(px: usize, py: usize, scale: f32, offset: f32) -> f32 {
    let mut hits = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            let x = (px as f32 + (sx as f32 + 0.5) / 4.0) * scale + offset;
            let y = (py as f32 + (sy as f32 + 0.5) / 4.0) * scale + offset;
            if inside(x, y) {
                hits += 1;
            }
        }
    }
    hits as f32 / 16.0
}

/// A white hammer on a transparent square, to tint when shown.
pub fn image(size: usize) -> ColorImage {
    let scale = 100.0 / size as f32;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for py in 0..size {
        for px in 0..size {
            let alpha = (coverage(px, py, scale, 0.0) * 255.0).round() as u8;
            rgba.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    ColorImage::from_rgba_unmultiplied([size, size], &rgba)
}

/// The application icon: a white hammer on a dark rounded square.
pub fn icon(size: usize) -> IconData {
    let background = [0x24, 0x29, 0x2e];
    let radius = size as f32 * 0.22;
    let edge = size as f32;
    // The hammer fills the square with some room around it.
    let scale = 100.0 / (edge * 0.78);
    let offset = -edge * 0.11 * scale;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for py in 0..size {
        for px in 0..size {
            let (x, y) = (px as f32 + 0.5, py as f32 + 0.5);
            let square = in_rounded_rect(x, y, (0.0, 0.0, edge, edge), radius);
            if !square {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let hammer = coverage(px, py, scale, offset);
            let mix =
                |channel: u8| (f32::from(channel) * (1.0 - hammer) + 255.0 * hammer).round() as u8;
            rgba.extend_from_slice(&[
                mix(background[0]),
                mix(background[1]),
                mix(background[2]),
                255,
            ]);
        }
    }
    IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

/// The logo texture for the start screen, made once.
pub fn texture(ctx: &egui::Context) -> egui::TextureHandle {
    ctx.load_texture("gitvmf logo", image(192), egui::TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hammer_is_where_the_svg_draws_it() {
        // The handle end is at the bottom left, the striking face at the
        // top right, and the corners are empty.
        assert!(inside(28.0, 73.0));
        assert!(inside(87.0, 49.0));
        assert!(inside(50.0, 50.0));
        assert!(!inside(5.0, 5.0));
        assert!(!inside(95.0, 95.0));
        assert!(!inside(90.0, 10.0));
    }

    #[test]
    fn the_icon_is_opaque_inside_and_clear_at_the_corners() {
        let icon = icon(32);
        assert_eq!(icon.rgba.len(), 32 * 32 * 4);
        assert_eq!(icon.rgba[3], 0, "corner pixel must be transparent");
        let center = (16 * 32 + 16) * 4;
        assert_eq!(icon.rgba[center + 3], 255);
    }
}
