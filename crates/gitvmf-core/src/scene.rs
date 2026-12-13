//! A 3D picture of a map change for the viewer: the brushes and entities of
//! the newer version, plus the removed ones from the older version, as
//! triangles grouped by object and marked with what happened to them.
//!
//! Unchanged objects keep only their faces that are not tool textures
//! (`tools/...`), so the sky shell and nodraw faces do not hide the changes.
//! Point entities are drawn as small boxes around their origin. Objects
//! that moved or changed shape are also drawn where they were, marked
//! [`Status::Before`].

use std::collections::{HashMap, HashSet};

use gitvmf_vmf::{Document, Entity, Solid, Vec3};

use crate::diff::{ChangeType, Detail, MapDiff, ObjectKind};

/// Half the size of the box drawn for a point entity.
const POINT_SIZE: f64 = 8.0;

/// What happened to an object, for its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// The same in both versions.
    Unchanged,
    /// New in the newer version.
    Added,
    /// Gone from the newer version, drawn where it was.
    Removed,
    /// Changed.
    Modified,
    /// Where a moved or reshaped object was, from the older map.
    Before,
}

impl From<ChangeType> for Status {
    fn from(change: ChangeType) -> Self {
        match change {
            ChangeType::Added => Status::Added,
            ChangeType::Removed => Status::Removed,
            ChangeType::Modified => Status::Modified,
        }
    }
}

/// One brush or entity of the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    /// Solid or entity. The brushes of a brush entity are solids that name
    /// their entity in `entity`.
    pub kind: ObjectKind,
    /// Its id.
    pub id: u64,
    /// For a brush of a brush entity, the entity id.
    pub entity: Option<u64>,
    /// What happened to it.
    pub status: Status,
    /// Entity class name, for entities and the brushes of brush entities.
    pub classname: Option<String>,
    /// Its triangles: `triangles[first..first + count]` in the scene.
    pub first: usize,
    /// Number of triangles.
    pub count: usize,
    /// Smallest corner.
    pub min: [f32; 3],
    /// Largest corner.
    pub max: [f32; 3],
}

impl SceneObject {
    /// The middle of the object.
    pub fn center(&self) -> [f32; 3] {
        [0, 1, 2].map(|axis| (self.min[axis] + self.max[axis]) / 2.0)
    }
}

/// A triangle with the index of its object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triangle {
    /// Corners, counter-clockwise seen from the front.
    pub corners: [[f32; 3]; 3],
    /// Unit normal.
    pub normal: [f32; 3],
    /// Index into [`Scene::objects`].
    pub object: usize,
}

/// A map change ready to draw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// Every object with at least one triangle: changed objects first,
    /// then where moved objects were, then unchanged objects.
    pub objects: Vec<SceneObject>,
    /// Every triangle, grouped by object in the order of `objects`.
    pub triangles: Vec<Triangle>,
}

impl Scene {
    /// Builds the scene of a change from the older map (if any), the newer
    /// map and their differences. Both maps should have their editor state
    /// stripped, like for [`crate::diff::diff_maps`].
    pub fn build(old: Option<&Document>, new: &Document, diff: &MapDiff) -> Scene {
        let mut changes: HashMap<(bool, u64), Status> = HashMap::new();
        let mut moved: HashSet<(bool, u64)> = HashSet::new();
        for object in &diff.objects {
            let is_entity = match object.kind {
                ObjectKind::Solid => false,
                ObjectKind::Entity => true,
                ObjectKind::Group => continue,
            };
            changes.insert((is_entity, object.id), object.change.into());
            if object
                .details
                .iter()
                .any(|detail| matches!(detail, Detail::Moved { .. } | Detail::Reshaped { .. }))
            {
                moved.insert((is_entity, object.id));
            }
        }
        let mut builder = Builder {
            moved,
            ..Builder::default()
        };
        builder.add_map(new, &changes, false);
        if let Some(old) = old {
            builder.add_map(old, &changes, true);
        }
        builder.finish()
    }

    /// The objects that were added, removed or changed.
    pub fn changed(&self) -> impl Iterator<Item = (usize, &SceneObject)> {
        self.objects.iter().enumerate().filter(|(_, object)| {
            matches!(
                object.status,
                Status::Added | Status::Removed | Status::Modified
            )
        })
    }

    /// The bounds of the changed objects, or of everything when nothing
    /// changed. `None` for an empty scene.
    pub fn focus_bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let union = |objects: &mut dyn Iterator<Item = &SceneObject>| {
            objects.fold(None, |bounds: Option<([f32; 3], [f32; 3])>, object| {
                Some(match bounds {
                    None => (object.min, object.max),
                    Some((min, max)) => (
                        [0, 1, 2].map(|axis| min[axis].min(object.min[axis])),
                        [0, 1, 2].map(|axis| max[axis].max(object.max[axis])),
                    ),
                })
            })
        };
        union(&mut self.changed().map(|(_, object)| object))
            .or_else(|| union(&mut self.objects.iter()))
    }

    /// The object hit first by a ray, preferring changed objects: an
    /// unchanged object is only returned when the ray hits nothing that
    /// changed. Returns the object index and the distance along the ray.
    pub fn pick(&self, origin: [f32; 3], direction: [f32; 3]) -> Option<(usize, f32)> {
        let mut changed: Option<(usize, f32)> = None;
        let mut unchanged: Option<(usize, f32)> = None;
        for triangle in &self.triangles {
            let status = self.objects[triangle.object].status;
            if status == Status::Before {
                continue;
            }
            let Some(distance) = ray_triangle(origin, direction, &triangle.corners) else {
                continue;
            };
            let best = if status == Status::Unchanged {
                &mut unchanged
            } else {
                &mut changed
            };
            if best.is_none_or(|(_, nearest)| distance < nearest) {
                *best = Some((triangle.object, distance));
            }
        }
        changed.or(unchanged)
    }
}

/// Distance along the ray to the triangle (both faces), if it is hit.
fn ray_triangle(origin: [f32; 3], direction: [f32; 3], corners: &[[f32; 3]; 3]) -> Option<f32> {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let edge1 = sub(corners[1], corners[0]);
    let edge2 = sub(corners[2], corners[0]);
    let p = cross(direction, edge2);
    let determinant = dot(edge1, p);
    if determinant.abs() < 1e-9 {
        return None;
    }
    let inverse = 1.0 / determinant;
    let t = sub(origin, corners[0]);
    let u = dot(t, p) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(t, edge1);
    let v = dot(direction, q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let distance = dot(edge2, q) * inverse;
    (distance > 1e-4).then_some(distance)
}

#[derive(Default)]
struct Builder {
    /// Objects that moved or changed shape, as (is entity, id).
    moved: HashSet<(bool, u64)>,
    changed: Vec<(SceneObject, Vec<Triangle>)>,
    before: Vec<(SceneObject, Vec<Triangle>)>,
    unchanged: Vec<(SceneObject, Vec<Triangle>)>,
}

impl Builder {
    /// Adds the objects of a map. For the older map only removed objects
    /// are added, and where moved or reshaped objects were.
    fn add_map(&mut self, document: &Document, changes: &HashMap<(bool, u64), Status>, old: bool) {
        let moved = self.moved.clone();
        let status_of = |is_entity: bool, id: u64| {
            let status = changes
                .get(&(is_entity, id))
                .copied()
                .unwrap_or(Status::Unchanged);
            if old && status == Status::Modified && moved.contains(&(is_entity, id)) {
                Status::Before
            } else {
                status
            }
        };
        let wanted = |status: Status| {
            if old {
                matches!(status, Status::Removed | Status::Before)
            } else {
                status != Status::Removed
            }
        };
        if let Some(world) = document.world() {
            for solid in world.solids() {
                let Ok(id) = solid.id() else { continue };
                let status = status_of(false, id);
                if wanted(status) {
                    self.add_solid(solid, id, None, None, status);
                }
            }
        }
        for entity in document.entities() {
            let Ok(id) = entity.id() else { continue };
            let entity_status = status_of(true, id);
            let classname = entity.classname().map(str::to_owned);
            if entity.is_brush_entity() {
                for solid in entity.solids() {
                    let Ok(solid_id) = solid.id() else { continue };
                    let status = match status_of(false, solid_id) {
                        Status::Unchanged => entity_status,
                        own => own,
                    };
                    if wanted(status) {
                        self.add_solid(solid, solid_id, Some(id), classname.clone(), status);
                    }
                }
            } else if wanted(entity_status) {
                self.add_point(entity, id, classname, entity_status);
            }
        }
    }

    fn add_solid(
        &mut self,
        solid: Solid<'_>,
        id: u64,
        entity: Option<u64>,
        classname: Option<String>,
        status: Status,
    ) {
        let Ok(geometry) = solid.geometry() else {
            return;
        };
        let materials: Vec<String> = solid
            .sides()
            .map(|side| side.material().unwrap_or_default().to_ascii_lowercase())
            .collect();
        let mut triangles = Vec::new();
        for (index, face) in geometry.faces.iter().enumerate() {
            let tool = materials
                .get(index)
                .is_some_and(|material| material.starts_with("tools/"));
            if status == Status::Unchanged && tool {
                continue;
            }
            fan(face, &mut triangles);
        }
        let min = point(geometry.aabb.min);
        let max = point(geometry.aabb.max);
        self.push(
            SceneObject {
                kind: ObjectKind::Solid,
                id,
                entity,
                status,
                classname,
                first: 0,
                count: 0,
                min,
                max,
            },
            triangles,
        );
    }

    fn add_point(
        &mut self,
        entity: Entity<'_>,
        id: u64,
        classname: Option<String>,
        status: Status,
    ) {
        let Ok(Some(origin)) = entity.origin() else {
            return;
        };
        let size = Vec3 {
            x: POINT_SIZE,
            y: POINT_SIZE,
            z: POINT_SIZE,
        };
        let (min, max) = (origin - size, origin + size);
        let corner = |x: bool, y: bool, z: bool| Vec3 {
            x: if x { max.x } else { min.x },
            y: if y { max.y } else { min.y },
            z: if z { max.z } else { min.z },
        };
        // Six faces, counter-clockwise from outside.
        let faces = [
            [(0, 0, 0), (0, 1, 0), (1, 1, 0), (1, 0, 0)],
            [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)],
            [(0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1)],
            [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)],
            [(0, 0, 0), (0, 0, 1), (0, 1, 1), (0, 1, 0)],
            [(1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1)],
        ];
        let mut triangles = Vec::new();
        for face in faces {
            let polygon: Vec<Vec3> = face
                .iter()
                .map(|&(x, y, z)| corner(x == 1, y == 1, z == 1))
                .collect();
            fan(&polygon, &mut triangles);
        }
        self.push(
            SceneObject {
                kind: ObjectKind::Entity,
                id,
                entity: None,
                status,
                classname,
                first: 0,
                count: 0,
                min: point(min),
                max: point(max),
            },
            triangles,
        );
    }

    fn push(&mut self, object: SceneObject, triangles: Vec<Triangle>) {
        if triangles.is_empty() {
            return;
        }
        match object.status {
            Status::Unchanged => self.unchanged.push((object, triangles)),
            Status::Before => self.before.push((object, triangles)),
            _ => self.changed.push((object, triangles)),
        }
    }

    fn finish(self) -> Scene {
        let mut scene = Scene::default();
        let all = self
            .changed
            .into_iter()
            .chain(self.before)
            .chain(self.unchanged);
        for (mut object, triangles) in all {
            let index = scene.objects.len();
            object.first = scene.triangles.len();
            object.count = triangles.len();
            scene
                .triangles
                .extend(triangles.into_iter().map(|triangle| Triangle {
                    object: index,
                    ..triangle
                }));
            scene.objects.push(object);
        }
        scene
    }
}

fn point(vector: Vec3) -> [f32; 3] {
    [vector.x as f32, vector.y as f32, vector.z as f32]
}

/// Splits a convex polygon into triangles around its first corner.
fn fan(polygon: &[Vec3], triangles: &mut Vec<Triangle>) {
    if polygon.len() < 3 {
        return;
    }
    let normal = (polygon[1] - polygon[0])
        .cross(polygon[2] - polygon[0])
        .normalized()
        .map_or([0.0, 0.0, 1.0], point);
    for pair in polygon[1..].windows(2) {
        triangles.push(Triangle {
            corners: [point(polygon[0]), point(pair[0]), point(pair[1])],
            normal,
            object: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::diff_maps;

    fn cube(id: u64, side: u64, x: f64, material: &str) -> String {
        let (x0, x1) = (x, x + 64.0);
        // The plane order and winding of a Hammer cube.
        let planes = [
            format!("({x0} 64 64) ({x1} 64 64) ({x1} 0 64)"),
            format!("({x0} 0 0) ({x1} 0 0) ({x1} 64 0)"),
            format!("({x0} 64 64) ({x0} 0 64) ({x0} 0 0)"),
            format!("({x1} 64 0) ({x1} 0 0) ({x1} 0 64)"),
            format!("({x1} 64 64) ({x0} 64 64) ({x0} 64 0)"),
            format!("({x1} 0 0) ({x0} 0 0) ({x0} 0 64)"),
        ];
        let sides: String = planes
            .iter()
            .enumerate()
            .map(|(index, plane)| {
                format!(
                    "\tside\n\t{{\n\t\t\"id\" \"{}\"\n\t\t\"plane\" \"{plane}\"\n\t\t\"material\" \"{material}\"\n\t}}\n",
                    side + index as u64
                )
            })
            .collect();
        format!("solid\n{{\n\t\"id\" \"{id}\"\n{sides}}}\n")
    }

    fn map(solids: &[String], entities: &str) -> Document {
        let text = format!(
            "world\n{{\n\"id\" \"1\"\n\"classname\" \"worldspawn\"\n{}}}\n{entities}",
            solids.concat()
        );
        Document::parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn changes_are_colored_and_removed_objects_come_back() {
        let light =
            "entity\n{\n\"id\" \"50\"\n\"classname\" \"light\"\n\"origin\" \"0 0 100\"\n}\n";
        let old = map(
            &[
                cube(2, 10, 0.0, "brick/wall"),
                cube(3, 20, 100.0, "brick/wall"),
                cube(4, 30, 200.0, "tools/toolsskybox"),
                cube(6, 50, 400.0, "brick/wall"),
            ],
            light,
        );
        let new = map(
            &[
                cube(2, 10, 0.0, "concrete/floor"),
                cube(4, 30, 200.0, "tools/toolsskybox"),
                cube(5, 40, 300.0, "brick/wall"),
                cube(6, 50, 464.0, "brick/wall"),
            ],
            light,
        );
        let diff = diff_maps(&old, &new);
        let scene = Scene::build(Some(&old), &new, &diff);
        let status = |id: u64| {
            scene
                .objects
                .iter()
                .find(|object| object.id == id)
                .map(|object| object.status)
        };
        assert_eq!(status(2), Some(Status::Modified));
        assert_eq!(status(3), Some(Status::Removed));
        assert_eq!(status(5), Some(Status::Added));
        assert_eq!(status(50), Some(Status::Unchanged));
        // The moved cube is drawn where it is and, see-through, where it was.
        assert_eq!(status(6), Some(Status::Modified));
        let before: Vec<_> = scene
            .objects
            .iter()
            .filter(|object| object.status == Status::Before)
            .collect();
        assert_eq!(before.len(), 1);
        assert_eq!((before[0].id, before[0].min[0]), (6, 400.0));
        assert_eq!(scene.changed().count(), 4);
        // The unchanged sky brush has only tool faces, so it is left out.
        assert_eq!(status(4), None);
        // Changed objects come first, each cube has 12 triangles.
        assert!(
            scene.objects[..4]
                .iter()
                .all(|o| o.status != Status::Unchanged)
        );
        assert!(scene.objects.iter().all(|o| o.count == 12));
        assert_eq!(scene.triangles.len(), 12 * 6);

        let (min, max) = scene.focus_bounds().unwrap();
        assert_eq!((min[0], max[0]), (0.0, 528.0));
        // Where the cube was cannot be picked.
        assert!(scene.pick([432.0, 32.0, 500.0], [0.0, 0.0, -1.0]).is_none());

        // A ray down onto the modified cube hits it at its top.
        let (index, distance) = scene.pick([32.0, 32.0, 500.0], [0.0, 0.0, -1.0]).unwrap();
        assert_eq!(scene.objects[index].id, 2);
        assert!((distance - 436.0).abs() < 1e-3);
        // Through the unchanged light box only when nothing changed is hit.
        let (index, _) = scene.pick([2.0, 2.0, 500.0], [0.0, 0.0, -1.0]).unwrap();
        assert_eq!(scene.objects[index].id, 2);
        let (index, _) = scene.pick([-4.0, -4.0, 500.0], [0.0, 0.0, -1.0]).unwrap();
        assert_eq!(scene.objects[index].id, 50);
        assert!(scene.pick([1000.0, 0.0, 500.0], [0.0, 0.0, -1.0]).is_none());
    }
}
