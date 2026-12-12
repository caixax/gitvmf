//! Object ids and the spaces they live in.
//!
//! Hammer numbers map objects from one counter: the world, solids,
//! entities and groups never share an id. Sides have their own counter, and
//! so do visgroups. New ids must therefore be allocated per [`IdSpace`],
//! not per object kind.

use std::collections::HashSet;
use std::fmt;

use crate::tree::{Block, Document};
use crate::values::{FieldError, parse_number, parse_required};

/// The kind of object an id belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IdKind {
    /// The `world` block.
    World,
    /// A brush.
    Solid,
    /// A brush face.
    Side,
    /// An entity.
    Entity,
    /// A Hammer group.
    Group,
    /// A visgroup.
    Visgroup,
}

impl IdKind {
    /// Every kind, in declaration order.
    pub const ALL: [IdKind; 6] = [
        IdKind::World,
        IdKind::Solid,
        IdKind::Side,
        IdKind::Entity,
        IdKind::Group,
        IdKind::Visgroup,
    ];

    /// The id space this kind draws its ids from.
    pub fn space(self) -> IdSpace {
        match self {
            IdKind::World | IdKind::Solid | IdKind::Entity | IdKind::Group => IdSpace::Object,
            IdKind::Side => IdSpace::Side,
            IdKind::Visgroup => IdSpace::Visgroup,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

impl fmt::Display for IdKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IdKind::World => "world",
            IdKind::Solid => "solid",
            IdKind::Side => "side",
            IdKind::Entity => "entity",
            IdKind::Group => "group",
            IdKind::Visgroup => "visgroup",
        })
    }
}

/// A set of ids that must not collide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IdSpace {
    /// World, solids, entities and groups.
    Object,
    /// Brush sides.
    Side,
    /// Visgroups.
    Visgroup,
}

impl IdSpace {
    /// Every space.
    pub const ALL: [IdSpace; 3] = [IdSpace::Object, IdSpace::Side, IdSpace::Visgroup];
}

impl fmt::Display for IdSpace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IdSpace::Object => "object",
            IdSpace::Side => "side",
            IdSpace::Visgroup => "visgroup",
        })
    }
}

/// Count and largest id per kind of object.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdSummary {
    max: [Option<u64>; 6],
    count: [usize; 6],
}

impl IdSummary {
    /// The largest valid id of a kind, if any object of that kind has one.
    pub fn max(&self, kind: IdKind) -> Option<u64> {
        self.max[kind.index()]
    }

    /// How many objects of a kind have a valid id.
    pub fn count(&self, kind: IdKind) -> usize {
        self.count[kind.index()]
    }

    /// The largest id in a space.
    pub fn max_in_space(&self, space: IdSpace) -> Option<u64> {
        IdKind::ALL
            .iter()
            .filter(|kind| kind.space() == space)
            .filter_map(|&kind| self.max(kind))
            .max()
    }

    /// The first id above every id in use in a space, the start of a free
    /// range for new objects.
    pub fn next_free(&self, space: IdSpace) -> u64 {
        self.max_in_space(space).map_or(1, |max| max + 1)
    }

    fn record(&mut self, kind: IdKind, id: u64) {
        let slot = &mut self.max[kind.index()];
        *slot = Some(slot.map_or(id, |max| max.max(id)));
        self.count[kind.index()] += 1;
    }
}

/// Something wrong with the ids of a map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdProblem {
    /// An object has no id or an id that is not a number.
    Unreadable {
        /// Kind of the object.
        kind: IdKind,
        /// Why the id cannot be read.
        error: FieldError,
    },
    /// Two or more objects of one space share an id.
    Duplicate {
        /// The space where the collision happens.
        space: IdSpace,
        /// The shared id.
        id: u64,
    },
}

impl fmt::Display for IdProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdProblem::Unreadable { kind, error } => write!(f, "a {kind} has a bad id: {error}"),
            IdProblem::Duplicate { space, id } => {
                write!(f, "{space} id {id} is used more than once")
            }
        }
    }
}

impl Document {
    /// Count and largest id per kind. Unreadable ids are skipped; see
    /// [`Document::id_problems`].
    pub fn id_summary(&self) -> IdSummary {
        let mut summary = IdSummary::default();
        self.visit_ids(|kind, id| {
            if let Ok(id) = id {
                summary.record(kind, id);
            }
        });
        summary
    }

    /// Missing, malformed and duplicate ids, in file order. Each duplicate
    /// id is reported once.
    pub fn id_problems(&self) -> Vec<IdProblem> {
        let mut problems = Vec::new();
        let mut seen: HashSet<(IdSpace, u64)> = HashSet::new();
        let mut reported: HashSet<(IdSpace, u64)> = HashSet::new();
        self.visit_ids(|kind, id| match id {
            Ok(id) => {
                let key = (kind.space(), id);
                if !seen.insert(key) && reported.insert(key) {
                    problems.push(IdProblem::Duplicate {
                        space: kind.space(),
                        id,
                    });
                }
            }
            Err(error) => problems.push(IdProblem::Unreadable { kind, error }),
        });
        problems
    }

    /// Calls `visit` for every id carrying object, in file order.
    fn visit_ids(&self, mut visit: impl FnMut(IdKind, Result<u64, FieldError>)) {
        for visgroup in self.all_visgroups() {
            visit(IdKind::Visgroup, visgroup.id());
        }
        if let Some(world) = self.world() {
            visit(IdKind::World, world.id());
            for solid in world.solids() {
                visit_solid(solid.block(), &mut visit);
            }
            for group in world.groups() {
                visit(IdKind::Group, group.id());
            }
        }
        for entity in self.entities() {
            visit(IdKind::Entity, entity.id());
            for solid in entity.solids() {
                visit_solid(solid.block(), &mut visit);
            }
        }
    }
}

fn visit_solid(solid: &Block, visit: &mut impl FnMut(IdKind, Result<u64, FieldError>)) {
    visit(IdKind::Solid, parse_required(solid, "id", parse_number));
    for side in solid.blocks_named("side") {
        visit(IdKind::Side, parse_required(side, "id", parse_number));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = r#"
visgroups { visgroup { "name" "a" "visgroupid" "3" visgroup { "name" "b" "visgroupid" "7" } } }
world {
    "id" "1"
    solid { "id" "2" side { "id" "1" } side { "id" "2" } }
    hidden { solid { "id" "9" side { "id" "12" } } }
    group { "id" "4" }
}
entity { "id" "5" solid { "id" "6" side { "id" "3" } } }
hidden { entity { "id" "8" } }
"#;

    #[test]
    fn summary_covers_every_kind_including_hidden_objects() {
        let summary = Document::parse_str(MAP).unwrap().id_summary();
        assert_eq!(summary.max(IdKind::World), Some(1));
        assert_eq!(summary.max(IdKind::Solid), Some(9));
        assert_eq!(summary.count(IdKind::Solid), 3);
        assert_eq!(summary.max(IdKind::Side), Some(12));
        assert_eq!(summary.count(IdKind::Side), 4);
        assert_eq!(summary.max(IdKind::Entity), Some(8));
        assert_eq!(summary.max(IdKind::Group), Some(4));
        assert_eq!(summary.max(IdKind::Visgroup), Some(7));
        assert_eq!(summary.max_in_space(IdSpace::Object), Some(9));
        assert_eq!(summary.next_free(IdSpace::Object), 10);
        assert_eq!(summary.next_free(IdSpace::Side), 13);
        assert_eq!(summary.next_free(IdSpace::Visgroup), 8);
    }

    #[test]
    fn empty_document_starts_ids_at_one() {
        let summary = Document::new().id_summary();
        assert_eq!(summary.max_in_space(IdSpace::Object), None);
        for space in IdSpace::ALL {
            assert_eq!(summary.next_free(space), 1);
        }
    }

    #[test]
    fn finds_duplicates_within_a_space_only() {
        let map = r#"
world { "id" "1" solid { "id" "2" side { "id" "2" } side { "id" "2" } side { "id" "2" } } }
entity { "id" "2" }
visgroups { visgroup { "name" "a" "visgroupid" "1" } }
"#;
        let problems = Document::parse_str(map).unwrap().id_problems();
        assert_eq!(
            problems,
            [
                IdProblem::Duplicate {
                    space: IdSpace::Side,
                    id: 2
                },
                IdProblem::Duplicate {
                    space: IdSpace::Object,
                    id: 2
                },
            ]
        );
        assert_eq!(
            problems[1].to_string(),
            "object id 2 is used more than once"
        );
    }

    #[test]
    fn reports_missing_and_malformed_ids() {
        let map = r#"world { "id" "x" solid { side { "id" "1" } } }"#;
        let problems = Document::parse_str(map).unwrap().id_problems();
        assert_eq!(problems.len(), 2);
        assert!(matches!(
            &problems[0],
            IdProblem::Unreadable {
                kind: IdKind::World,
                error: FieldError::Invalid { .. }
            }
        ));
        assert!(matches!(
            &problems[1],
            IdProblem::Unreadable {
                kind: IdKind::Solid,
                error: FieldError::Missing { .. }
            }
        ));
        assert_eq!(
            problems[1].to_string(),
            "a solid has a bad id: \"id\" is missing"
        );
    }
}
