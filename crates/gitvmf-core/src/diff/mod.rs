//! Semantic differences between two versions of a map.
//!
//! Objects are matched by id: solids, entities, groups and visgroups. A
//! matched object that differs is described in terms a mapper uses: moved
//! by an offset, reshaped, retextured, keyvalue changed, output added. Both
//! maps should be normalized first (see [`crate::normalize`]) so editor
//! state does not show up; [`diff_bytes`] does that.
//!
//! The result serializes to the JSON format documented in
//! `docs/diff-json.md`.

mod objects;
mod text;
pub mod visual;

use std::collections::HashMap;
use std::fmt;

use gitvmf_vmf::{Aabb, Block, Document, Item};
use serde::Serialize;

use crate::normalize::{NormalizeError, NormalizeOptions, strip_editor_state};

pub use text::{DiffLine, LineKind, format_offset, format_point, render};

/// Everything that differs between two versions of a map.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MapDiff {
    /// Changed worldspawn keyvalues, such as `skyname`.
    pub world: Vec<KeyChange>,
    /// Added, removed and changed solids, entities and groups. Solids of a
    /// brush entity follow their entity and name it in `entity`.
    pub objects: Vec<ObjectChange>,
    /// Added, removed and changed visgroups.
    pub visgroups: Vec<VisgroupChange>,
    /// Other top level blocks that changed, such as `versioninfo`.
    pub other: Vec<String>,
}

/// Kind of a map object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectKind {
    /// A brush.
    Solid,
    /// An entity.
    Entity,
    /// A Hammer group.
    Group,
}

/// What happened to an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeType {
    /// It is new.
    Added,
    /// It is gone.
    Removed,
    /// It exists in both versions and differs.
    Modified,
}

/// A bounding box in JSON friendly form.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Bounds {
    /// Smallest corner.
    pub min: [f64; 3],
    /// Largest corner.
    pub max: [f64; 3],
}

impl Bounds {
    /// The middle of the box.
    pub fn center(&self) -> [f64; 3] {
        [0, 1, 2].map(|axis| (self.min[axis] + self.max[axis]) / 2.0)
    }

    /// Width, depth and height.
    pub fn size(&self) -> [f64; 3] {
        [0, 1, 2].map(|axis| self.max[axis] - self.min[axis])
    }
}

impl From<Aabb> for Bounds {
    fn from(aabb: Aabb) -> Self {
        Bounds {
            min: [aabb.min.x, aabb.min.y, aabb.min.z],
            max: [aabb.max.x, aabb.max.y, aabb.max.z],
        }
    }
}

/// One added, removed or changed object.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ObjectChange {
    /// Solid, entity or group.
    pub kind: ObjectKind,
    /// Its id.
    pub id: u64,
    /// What happened.
    pub change: ChangeType,
    /// Entity class name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classname: Option<String>,
    /// Entity name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targetname: Option<String>,
    /// For a solid of a brush entity: the entity id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity: Option<u64>,
    /// Where the object is (the old place for removed objects).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Bounds>,
    /// Where a point entity is (the old place for removed ones).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<[f64; 3]>,
    /// How a changed object differs. Empty for added and removed objects,
    /// and for a brush entity whose only changes are in its solids.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<Detail>,
}

impl ObjectChange {
    /// Where the object is: a point entity's origin, else the middle of its
    /// bounds. The new place for changed objects, the old one for removed
    /// objects.
    pub fn position(&self) -> Option<[f64; 3]> {
        self.origin
            .or_else(|| self.bounds.as_ref().map(Bounds::center))
    }
}

/// A connection (entity output) in readable parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConnectionInfo {
    /// Output name, such as `OnTrigger`.
    pub output: String,
    /// Target entity name.
    pub target: String,
    /// Input name, such as `Open`.
    pub input: String,
    /// Parameter, possibly empty.
    pub parameter: String,
    /// Delay in seconds, as written.
    pub delay: String,
    /// Times to fire, `-1` for unlimited, as written.
    pub times: String,
}

/// A visgroup mentioned in a change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VisgroupRef {
    /// Its id.
    pub id: u64,
    /// Its name, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// How a changed object differs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Detail {
    /// The whole object moved, keeping its shape.
    Moved {
        /// Movement in world units.
        offset: [f64; 3],
    },
    /// The shape changed.
    Reshaped {
        /// Old bounds, when they can be computed.
        #[serde(skip_serializing_if = "Option::is_none")]
        old: Option<Bounds>,
        /// New bounds, when they can be computed.
        #[serde(skip_serializing_if = "Option::is_none")]
        new: Option<Bounds>,
    },
    /// Sides got another material.
    Material {
        /// Ids of the sides (new ids).
        sides: Vec<u64>,
        /// Previous material.
        old: String,
        /// New material.
        new: String,
    },
    /// Texture axes, rotation, lightmap scale or smoothing changed.
    TextureAlignment {
        /// Ids of the sides.
        sides: Vec<u64>,
    },
    /// Displacement data changed.
    Displacement {
        /// Ids of the sides.
        sides: Vec<u64>,
    },
    /// A keyvalue was added, removed or changed.
    KeyValue {
        /// The key.
        key: String,
        /// Previous value, `None` if it was not set.
        old: Option<String>,
        /// New value, `None` if it was removed.
        new: Option<String>,
    },
    /// An output connection was added.
    ConnectionAdded {
        /// The connection.
        connection: ConnectionInfo,
    },
    /// An output connection was removed.
    ConnectionRemoved {
        /// The connection.
        connection: ConnectionInfo,
    },
    /// Visgroup membership changed.
    Visgroups {
        /// Visgroups the object joined.
        added: Vec<VisgroupRef>,
        /// Visgroups the object left.
        removed: Vec<VisgroupRef>,
    },
    /// Hammer group membership changed.
    Group {
        /// Previous group.
        old: Option<u64>,
        /// New group.
        new: Option<u64>,
    },
    /// The editor color changed.
    Color {
        /// Previous color.
        old: Option<String>,
        /// New color.
        new: Option<String>,
    },
    /// The editor comments changed.
    Comments {
        /// Previous comments.
        old: Option<String>,
        /// New comments.
        new: Option<String>,
    },
    /// The object was hidden or shown with Hammer's hide command.
    Hidden {
        /// Whether it is hidden now.
        hidden: bool,
    },
    /// Something else changed, described in words.
    Other {
        /// What changed.
        what: String,
    },
}

/// A keyvalue that differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyChange {
    /// The key.
    pub key: String,
    /// Previous value, `None` if it was not set.
    pub old: Option<String>,
    /// New value, `None` if it was removed.
    pub new: Option<String>,
}

/// A visgroup that was added, removed or changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VisgroupChange {
    /// Its id.
    pub id: u64,
    /// What happened.
    pub change: ChangeType,
    /// Its name (the old one for removed visgroups).
    pub name: String,
    /// What changed: `name`, `color` or `parent`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<KeyChange>,
}

/// Counts of changes, for summaries and save messages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DiffSummary {
    /// Solids added.
    pub solids_added: usize,
    /// Solids removed.
    pub solids_removed: usize,
    /// Solids changed.
    pub solids_changed: usize,
    /// Entities added.
    pub entities_added: usize,
    /// Entities removed.
    pub entities_removed: usize,
    /// Entities changed.
    pub entities_changed: usize,
    /// Groups added, removed or changed.
    pub groups_changed: usize,
    /// Visgroups added, removed or changed.
    pub visgroups_changed: usize,
    /// Worldspawn keyvalues changed.
    pub world_changed: bool,
    /// Other blocks changed.
    pub other_changed: usize,
}

impl MapDiff {
    /// Whether the two versions are the same.
    pub fn is_empty(&self) -> bool {
        self.world.is_empty()
            && self.objects.is_empty()
            && self.visgroups.is_empty()
            && self.other.is_empty()
    }

    /// Counts of changes.
    pub fn summary(&self) -> DiffSummary {
        let mut summary = DiffSummary {
            world_changed: !self.world.is_empty(),
            visgroups_changed: self.visgroups.len(),
            other_changed: self.other.len(),
            ..DiffSummary::default()
        };
        for object in &self.objects {
            let counter = match (object.kind, object.change) {
                (ObjectKind::Solid, ChangeType::Added) => &mut summary.solids_added,
                (ObjectKind::Solid, ChangeType::Removed) => &mut summary.solids_removed,
                (ObjectKind::Solid, ChangeType::Modified) => &mut summary.solids_changed,
                (ObjectKind::Entity, ChangeType::Added) => &mut summary.entities_added,
                (ObjectKind::Entity, ChangeType::Removed) => &mut summary.entities_removed,
                (ObjectKind::Entity, ChangeType::Modified) => &mut summary.entities_changed,
                (ObjectKind::Group, _) => &mut summary.groups_changed,
            };
            *counter += 1;
        }
        summary
    }
}

impl fmt::Display for DiffSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plural = |count: usize, one: &str, many: &str| {
            if count == 1 {
                format!("1 {one}")
            } else {
                format!("{count} {many}")
            }
        };
        let mut parts = Vec::new();
        for (count, what) in [
            (self.solids_added, "added"),
            (self.solids_removed, "removed"),
            (self.solids_changed, "changed"),
        ] {
            if count > 0 {
                parts.push(format!("{} {what}", plural(count, "solid", "solids")));
            }
        }
        for (count, what) in [
            (self.entities_added, "added"),
            (self.entities_removed, "removed"),
            (self.entities_changed, "changed"),
        ] {
            if count > 0 {
                parts.push(format!("{} {what}", plural(count, "entity", "entities")));
            }
        }
        if self.groups_changed > 0 {
            parts.push(format!(
                "{} changed",
                plural(self.groups_changed, "group", "groups")
            ));
        }
        if self.visgroups_changed > 0 {
            parts.push(format!(
                "{} changed",
                plural(self.visgroups_changed, "visgroup", "visgroups")
            ));
        }
        if self.world_changed {
            parts.push("map settings changed".to_owned());
        }
        if self.other_changed > 0 {
            parts.push("other data changed".to_owned());
        }
        if parts.is_empty() {
            f.write_str("no changes")
        } else {
            f.write_str(&parts.join(", "))
        }
    }
}

/// Compares two maps. Both should already be normalized.
pub fn diff_maps(old: &Document, new: &Document) -> MapDiff {
    let names = VisgroupNames::new(old, new);
    let mut diff = MapDiff {
        world: match (old.block("world"), new.block("world")) {
            (Some(old), Some(new)) => objects::key_changes(old, new, &["id", "mapversion"]),
            _ => Vec::new(),
        },
        ..MapDiff::default()
    };

    fn world_solids(document: &Document) -> Vec<gitvmf_vmf::Solid<'_>> {
        document
            .world()
            .map(|world| world.solids().collect())
            .unwrap_or_default()
    }
    objects::diff_solids(
        &world_solids(old),
        &world_solids(new),
        None,
        &names,
        &mut diff.objects,
    );
    objects::diff_groups(old, new, &names, &mut diff.objects);
    let old_entities: Vec<_> = old.entities().collect();
    let new_entities: Vec<_> = new.entities().collect();
    objects::diff_entities(&old_entities, &new_entities, &names, &mut diff.objects);

    diff.visgroups = visgroup_changes(old, new);
    diff.other = other_changes(old, new);
    diff
}

/// Parses, normalizes and compares two versions of a map file.
pub fn diff_bytes(
    old: &[u8],
    new: &[u8],
    options: NormalizeOptions,
) -> Result<MapDiff, NormalizeError> {
    let mut old = Document::parse(old)?;
    let mut new = Document::parse(new)?;
    strip_editor_state(&mut old, options);
    strip_editor_state(&mut new, options);
    Ok(diff_maps(&old, &new))
}

/// Visgroup names from both versions, the new name winning.
pub(crate) struct VisgroupNames(HashMap<u64, String>);

impl VisgroupNames {
    fn new(old: &Document, new: &Document) -> Self {
        let mut names = HashMap::new();
        for document in [old, new] {
            for visgroup in document.all_visgroups() {
                if let (Ok(id), Ok(name)) = (visgroup.id(), visgroup.name()) {
                    names.insert(id, name.to_owned());
                }
            }
        }
        VisgroupNames(names)
    }

    pub(crate) fn reference(&self, id: u64) -> VisgroupRef {
        VisgroupRef {
            id,
            name: self.0.get(&id).cloned(),
        }
    }
}

/// Visgroup id to (name, color, parent id).
fn visgroup_table(document: &Document) -> Vec<(u64, String, Option<String>, Option<u64>)> {
    fn walk(
        block: &Block,
        parent: Option<u64>,
        out: &mut Vec<(u64, String, Option<String>, Option<u64>)>,
    ) {
        for child in block.blocks_named("visgroup") {
            let Some(id) = child
                .get("visgroupid")
                .and_then(|id| id.trim().parse().ok())
            else {
                continue;
            };
            out.push((
                id,
                child.get("name").unwrap_or_default().to_owned(),
                child.get("color").map(str::to_owned),
                parent,
            ));
            walk(child, Some(id), out);
        }
    }
    let mut out = Vec::new();
    for block in document.blocks_named("visgroups") {
        walk(block, None, &mut out);
    }
    out
}

fn visgroup_changes(old: &Document, new: &Document) -> Vec<VisgroupChange> {
    let old_table = visgroup_table(old);
    let new_table = visgroup_table(new);
    let mut changes = Vec::new();
    for (id, name, color, parent) in &new_table {
        match old_table.iter().find(|(old_id, ..)| old_id == id) {
            None => changes.push(VisgroupChange {
                id: *id,
                change: ChangeType::Added,
                name: name.clone(),
                details: Vec::new(),
            }),
            Some((_, old_name, old_color, old_parent)) => {
                let mut details = Vec::new();
                if old_name != name {
                    details.push(KeyChange {
                        key: "name".into(),
                        old: Some(old_name.clone()),
                        new: Some(name.clone()),
                    });
                }
                if old_color != color {
                    details.push(KeyChange {
                        key: "color".into(),
                        old: old_color.clone(),
                        new: color.clone(),
                    });
                }
                if old_parent != parent {
                    details.push(KeyChange {
                        key: "parent".into(),
                        old: old_parent.map(|id| id.to_string()),
                        new: parent.map(|id| id.to_string()),
                    });
                }
                if !details.is_empty() {
                    changes.push(VisgroupChange {
                        id: *id,
                        change: ChangeType::Modified,
                        name: name.clone(),
                        details,
                    });
                }
            }
        }
    }
    for (id, name, ..) in &old_table {
        if !new_table.iter().any(|(new_id, ..)| new_id == id) {
            changes.push(VisgroupChange {
                id: *id,
                change: ChangeType::Removed,
                name: name.clone(),
                details: Vec::new(),
            });
        }
    }
    changes
}

/// Top level blocks other than the ones compared object by object.
fn other_changes(old: &Document, new: &Document) -> Vec<String> {
    const HANDLED: [&str; 4] = ["world", "entity", "hidden", "visgroups"];
    let mut names: Vec<String> = Vec::new();
    for document in [new, old] {
        for block in document.blocks() {
            let name = block.name.to_ascii_lowercase();
            if !HANDLED.contains(&name.as_str()) && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let blocks_of = |document: &Document, name: &str| -> Vec<Item> {
        document
            .blocks_named(name)
            .map(|block| Item::Block(block.clone()))
            .collect()
    };
    names
        .into_iter()
        .filter(|name| {
            let old_blocks = blocks_of(old, name);
            let new_blocks = blocks_of(new, name);
            old_blocks.len() != new_blocks.len()
                || old_blocks
                    .iter()
                    .zip(&new_blocks)
                    .any(|(a, b)| !a.content_eq(b))
        })
        .collect()
}
