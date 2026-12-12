//! Brush geometry computed from side planes.
//!
//! A brush is the intersection of the half-spaces behind its side planes.
//! Each face polygon is found the way the map compilers do it: start with a
//! huge square on the side plane and clip it by every other plane. The
//! polygons give the brush vertices and bounding box.

use thiserror::Error;

use crate::math::{Aabb, Plane, Vec3};
use crate::values::FieldError;
use crate::world::Solid;

/// Distance under which a point counts as lying on a plane, and under
/// which two vertices count as the same point.
pub const ON_EPSILON: f64 = 0.01;

/// Half size of the starting square of every face. Far beyond any map
/// coordinate, so a vertex this far out means the brush is not closed.
const HUGE: f64 = 1_048_576.0;

/// Polygons, vertices and bounds of a brush.
#[derive(Debug, Clone, PartialEq)]
pub struct BrushGeometry {
    /// One polygon per input plane, in the same order. Points are
    /// counter-clockwise as seen from outside the brush. A plane that does
    /// not touch the brush (a redundant side) has an empty polygon.
    pub faces: Vec<Vec<Vec3>>,
    /// The distinct corners of the brush.
    pub vertices: Vec<Vec3>,
    /// The bounding box of the vertices.
    pub aabb: Aabb,
}

/// The geometry of a brush cannot be computed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GeometryError {
    /// A side cannot be read.
    #[error("side {} of the brush: {source}", .side_index + 1)]
    InvalidSide {
        /// Position of the side in the brush, starting at 0.
        side_index: usize,
        /// What is wrong with it.
        source: FieldError,
    },
    /// Fewer than four planes cannot enclose a volume.
    #[error("the brush has fewer than four sides")]
    TooFewSides,
    /// The planes do not enclose any volume.
    #[error("the brush sides do not enclose any volume")]
    NoVolume,
    /// The planes leave the brush open on some side.
    #[error("the brush is open: its sides do not close it on every side")]
    Unbounded,
}

/// Computes the geometry of the brush bounded by the given planes, whose
/// normals point out of the brush.
pub fn brush_from_planes(planes: &[Plane]) -> Result<BrushGeometry, GeometryError> {
    if planes.len() < 4 {
        return Err(GeometryError::TooFewSides);
    }
    let mut faces = Vec::with_capacity(planes.len());
    for (index, plane) in planes.iter().enumerate() {
        let mut polygon = base_polygon(plane);
        for (other_index, other) in planes.iter().enumerate() {
            if other_index != index && !polygon.is_empty() {
                polygon = clip_behind(&polygon, other);
            }
        }
        if polygon.len() < 3 {
            polygon.clear();
        }
        for point in &mut polygon {
            snap_to_planes(point, planes);
        }
        faces.push(polygon);
    }

    let mut vertices: Vec<Vec3> = Vec::new();
    for &point in faces.iter().flatten() {
        if !vertices
            .iter()
            .any(|vertex| vertex.distance(point) < ON_EPSILON)
        {
            vertices.push(point);
        }
    }
    if vertices.iter().any(|vertex| vertex.max_abs() > HUGE * 0.5) {
        return Err(GeometryError::Unbounded);
    }
    let aabb = Aabb::from_points(vertices.iter().copied()).ok_or(GeometryError::NoVolume)?;
    let size = aabb.size();
    if vertices.len() < 4 || size.x < ON_EPSILON || size.y < ON_EPSILON || size.z < ON_EPSILON {
        return Err(GeometryError::NoVolume);
    }
    Ok(BrushGeometry {
        faces,
        vertices,
        aabb,
    })
}

impl Solid<'_> {
    /// Computes the brush polygons, vertices and bounding box from the side
    /// planes. Displacements are not taken into account.
    pub fn geometry(&self) -> Result<BrushGeometry, GeometryError> {
        let planes = self
            .sides()
            .enumerate()
            .map(|(side_index, side)| {
                side.plane()
                    .map_err(|source| GeometryError::InvalidSide { side_index, source })
            })
            .collect::<Result<Vec<_>, _>>()?;
        brush_from_planes(&planes)
    }
}

/// A square on the plane, far larger than any map, counter-clockwise as
/// seen from the side the normal points to.
fn base_polygon(plane: &Plane) -> Vec<Vec3> {
    let normal = plane.normal;
    let up_hint = if normal.z.abs() >= normal.x.abs() && normal.z.abs() >= normal.y.abs() {
        Vec3::new(1.0, 0.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let up = (up_hint - normal * up_hint.dot(normal))
        .normalized()
        .unwrap_or(up_hint);
    let right = up.cross(normal);
    let center = normal * plane.dist;
    let (up, right) = (up * HUGE, right * HUGE);
    vec![
        center - right - up,
        center + right - up,
        center + right + up,
        center - right + up,
    ]
}

/// Keeps the part of a convex polygon behind (inside) the plane.
fn clip_behind(polygon: &[Vec3], plane: &Plane) -> Vec<Vec3> {
    let distances: Vec<f64> = polygon
        .iter()
        .map(|&point| plane.distance_to(point))
        .collect();
    if distances.iter().all(|&d| d <= ON_EPSILON) {
        return polygon.to_vec();
    }
    if distances.iter().all(|&d| d >= -ON_EPSILON) {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for index in 0..polygon.len() {
        let next = (index + 1) % polygon.len();
        let (point, distance) = (polygon[index], distances[index]);
        let next_distance = distances[next];
        if distance <= ON_EPSILON {
            out.push(point);
        }
        let crosses = (distance > ON_EPSILON && next_distance < -ON_EPSILON)
            || (distance < -ON_EPSILON && next_distance > ON_EPSILON);
        if crosses {
            let t = distance / (distance - next_distance);
            out.push(point + (polygon[next] - point) * t);
        }
    }
    out
}

/// Removes rounding noise: a point on an axis-aligned plane gets the exact
/// coordinate of that plane along its axis.
fn snap_to_planes(point: &mut Vec3, planes: &[Plane]) {
    for plane in planes {
        if plane.distance_to(*point).abs() >= ON_EPSILON {
            continue;
        }
        let Vec3 { x, y, z } = plane.normal;
        let unit = |value: f64| (value.abs() - 1.0).abs() < 1e-12;
        if unit(x) {
            point.x = plane.dist * x.signum();
        } else if unit(y) {
            point.y = plane.dist * y.signum();
        } else if unit(z) {
            point.z = plane.dist * z.signum();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Side planes of a box, using the point order Hammer writes.
    fn box_planes(min: Vec3, max: Vec3) -> Vec<Plane> {
        let (x0, y0, z0, x1, y1, z1) = (min.x, min.y, min.z, max.x, max.y, max.z);
        let v = Vec3::new;
        [
            [v(x0, y1, z1), v(x1, y1, z1), v(x1, y0, z1)],
            [v(x0, y0, z0), v(x1, y0, z0), v(x1, y1, z0)],
            [v(x0, y1, z1), v(x0, y0, z1), v(x0, y0, z0)],
            [v(x1, y1, z0), v(x1, y0, z0), v(x1, y0, z1)],
            [v(x1, y1, z1), v(x0, y1, z1), v(x0, y1, z0)],
            [v(x1, y0, z0), v(x0, y0, z0), v(x0, y0, z1)],
        ]
        .into_iter()
        .map(|points| Plane::from_points(points).unwrap())
        .collect()
    }

    #[test]
    fn box_has_eight_vertices_and_square_faces() {
        let min = Vec3::new(-64.0, -32.0, 0.0);
        let max = Vec3::new(64.0, 32.0, 16.0);
        let planes = box_planes(min, max);
        let geometry = brush_from_planes(&planes).unwrap();
        assert_eq!(geometry.vertices.len(), 8);
        assert_eq!(geometry.aabb, Aabb { min, max });
        for (face, plane) in geometry.faces.iter().zip(&planes) {
            assert_eq!(face.len(), 4);
            // Counter-clockwise from outside: the polygon normal matches
            // the outward plane normal.
            let normal = (face[1] - face[0]).cross(face[2] - face[0]);
            assert!(normal.dot(plane.normal) > 0.0);
            for &point in face {
                assert!(plane.distance_to(point).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn axis_aligned_vertices_are_exact() {
        // Found by property testing: 125 x 11 x 1 used to give z = 0.9999999999999998.
        let max = Vec3::new(125.0, 11.0, 1.0);
        let geometry = brush_from_planes(&box_planes(Vec3::ZERO, max)).unwrap();
        assert_eq!(geometry.aabb.min, Vec3::ZERO);
        assert_eq!(geometry.aabb.max, max);
    }

    #[test]
    fn redundant_plane_gets_an_empty_face() {
        let mut planes = box_planes(Vec3::ZERO, Vec3::new(64.0, 64.0, 64.0));
        planes.push(Plane {
            normal: Vec3::new(0.0, 0.0, 1.0),
            dist: 128.0,
        });
        let geometry = brush_from_planes(&planes).unwrap();
        assert!(geometry.faces[6].is_empty());
        assert_eq!(geometry.vertices.len(), 8);
    }

    #[test]
    fn open_and_empty_brushes_are_rejected() {
        let mut open = box_planes(Vec3::ZERO, Vec3::new(64.0, 64.0, 64.0));
        open.remove(0);
        open.remove(0);
        assert_eq!(brush_from_planes(&open[..4]), Err(GeometryError::Unbounded));
        let mut empty = box_planes(Vec3::ZERO, Vec3::new(64.0, 64.0, 64.0));
        // A top plane below the bottom plane leaves nothing.
        empty[0] = Plane {
            normal: Vec3::new(0.0, 0.0, 1.0),
            dist: -16.0,
        };
        assert_eq!(brush_from_planes(&empty), Err(GeometryError::NoVolume));
        assert_eq!(
            brush_from_planes(&empty[..3]),
            Err(GeometryError::TooFewSides)
        );
    }
}
