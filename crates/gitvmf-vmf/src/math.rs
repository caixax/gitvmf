//! Small 3D math types used by the typed view and the geometry helpers.

use std::ops::{Add, AddAssign, Mul, Neg, Sub};

/// A point or direction in Hammer units.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    /// X coordinate.
    pub x: f64,
    /// Y coordinate.
    pub y: f64,
    /// Z coordinate.
    pub z: f64,
}

impl Vec3 {
    /// The origin.
    pub const ZERO: Vec3 = Vec3::new(0.0, 0.0, 0.0);

    /// A vector from its coordinates.
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Dot product.
    pub fn dot(self, other: Vec3) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    /// Cross product.
    pub fn cross(self, other: Vec3) -> Vec3 {
        Vec3::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    /// Euclidean length.
    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// Distance to another point.
    pub fn distance(self, other: Vec3) -> f64 {
        (self - other).length()
    }

    /// The vector scaled to length 1, or `None` for a (nearly) zero vector.
    pub fn normalized(self) -> Option<Vec3> {
        let length = self.length();
        // Dividing, not multiplying by the reciprocal, keeps axis-aligned
        // directions exact: k / k is exactly 1.
        (length > 1e-12).then(|| Vec3::new(self.x / length, self.y / length, self.z / length))
    }

    /// Component-wise minimum.
    pub fn min(self, other: Vec3) -> Vec3 {
        Vec3::new(
            self.x.min(other.x),
            self.y.min(other.y),
            self.z.min(other.z),
        )
    }

    /// Component-wise maximum.
    pub fn max(self, other: Vec3) -> Vec3 {
        Vec3::new(
            self.x.max(other.x),
            self.y.max(other.y),
            self.z.max(other.z),
        )
    }

    /// The largest absolute coordinate.
    pub fn max_abs(self) -> f64 {
        self.x.abs().max(self.y.abs()).max(self.z.abs())
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, other: Vec3) -> Vec3 {
        Vec3::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }
}

impl AddAssign for Vec3 {
    fn add_assign(&mut self, other: Vec3) {
        *self = *self + other;
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, other: Vec3) -> Vec3 {
        Vec3::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, factor: f64) -> Vec3 {
        Vec3::new(self.x * factor, self.y * factor, self.z * factor)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

/// A plane `normal . p = dist` with a unit normal.
///
/// For brush sides the normal points out of the brush, so the inside of the
/// brush is where `normal . p <= dist`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    /// Unit normal.
    pub normal: Vec3,
    /// Distance from the origin along the normal.
    pub dist: f64,
}

impl Plane {
    /// The plane through three points as written in a VMF side.
    ///
    /// Hammer lists the points clockwise as seen from outside the brush, so
    /// the normal is `(p3 - p1) x (p2 - p1)`. Returns `None` when the points
    /// are on one line.
    pub fn from_points(points: [Vec3; 3]) -> Option<Plane> {
        let [p1, p2, p3] = points;
        let normal = (p3 - p1).cross(p2 - p1).normalized()?;
        Some(Plane {
            normal,
            dist: normal.dot(p1),
        })
    }

    /// Signed distance of a point: positive in front of (outside) the plane.
    pub fn distance_to(&self, point: Vec3) -> f64 {
        self.normal.dot(point) - self.dist
    }
}

/// An axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    /// Smallest coordinates.
    pub min: Vec3,
    /// Largest coordinates.
    pub max: Vec3,
}

impl Aabb {
    /// The box around the given points, or `None` if there are none.
    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Option<Aabb> {
        let mut points = points.into_iter();
        let first = points.next()?;
        Some(points.fold(Aabb::point(first), |aabb, point| aabb.including(point)))
    }

    /// A box that contains a single point.
    pub fn point(point: Vec3) -> Aabb {
        Aabb {
            min: point,
            max: point,
        }
    }

    /// The box grown to contain a point.
    pub fn including(self, point: Vec3) -> Aabb {
        Aabb {
            min: self.min.min(point),
            max: self.max.max(point),
        }
    }

    /// The smallest box containing both boxes.
    pub fn union(self, other: Aabb) -> Aabb {
        Aabb {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Width, depth and height.
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// The center point.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// The box moved by an offset.
    pub fn translated(&self, offset: Vec3) -> Aabb {
        Aabb {
            min: self.min + offset,
            max: self.max + offset,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_normal_points_out_of_a_hammer_box() {
        // Top and -X sides of a Hammer box from -64 to 64.
        let top = Plane::from_points([
            Vec3::new(-64.0, 64.0, 64.0),
            Vec3::new(64.0, 64.0, 64.0),
            Vec3::new(64.0, -64.0, 64.0),
        ])
        .unwrap();
        assert_eq!(top.normal, Vec3::new(0.0, 0.0, 1.0));
        assert_eq!(top.dist, 64.0);
        let left = Plane::from_points([
            Vec3::new(-64.0, 64.0, 64.0),
            Vec3::new(-64.0, -64.0, 64.0),
            Vec3::new(-64.0, -64.0, -64.0),
        ])
        .unwrap();
        assert_eq!(left.normal, Vec3::new(-1.0, 0.0, 0.0));
        assert_eq!(left.dist, 64.0);
        assert!(left.distance_to(Vec3::ZERO) < 0.0);
    }

    #[test]
    fn collinear_points_give_no_plane() {
        let points = [
            Vec3::ZERO,
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(2.0, 2.0, 2.0),
        ];
        assert!(Plane::from_points(points).is_none());
    }

    #[test]
    fn aabb_from_points() {
        let aabb =
            Aabb::from_points([Vec3::new(1.0, -2.0, 3.0), Vec3::new(-1.0, 5.0, 0.0)]).unwrap();
        assert_eq!(aabb.min, Vec3::new(-1.0, -2.0, 0.0));
        assert_eq!(aabb.max, Vec3::new(1.0, 5.0, 3.0));
        assert_eq!(aabb.size(), Vec3::new(2.0, 7.0, 3.0));
        assert_eq!(aabb.center(), Vec3::new(0.0, 1.5, 1.5));
        assert!(Aabb::from_points([]).is_none());
    }
}
