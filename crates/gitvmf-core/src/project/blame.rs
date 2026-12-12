//! The history of one solid or entity (`gitvmf blame`).
//!
//! Every saved version of the map is read in order and the object is
//! compared between consecutive versions, so each change shows who made it,
//! when and in which version. For entities, each current keyvalue is also
//! traced back to the version that gave it its value.

use std::collections::HashMap;

use gitvmf_vcs::{Commit, Vcs};
use gitvmf_vmf::{Block, Document};
use serde::Serialize;

use super::{Project, ProjectError};
use crate::diff::{ChangeType, ObjectChange, ObjectKind, diff_maps};
use crate::normalize::strip_editor_state;

/// The object being traced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlameTarget {
    /// The map it is in.
    pub map: String,
    /// Solid or entity.
    pub kind: ObjectKind,
    /// Its id.
    pub id: u64,
    /// Entity class name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classname: Option<String>,
    /// Entity name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targetname: Option<String>,
}

/// A version that created, changed or removed the object.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BlameEvent {
    /// Short id of the version.
    pub version: String,
    /// Who saved it.
    pub author: String,
    /// When, `YYYY-MM-DD HH:MM`.
    pub date: String,
    /// The version message (first line).
    pub message: String,
    /// What happened to the object.
    pub change: ChangeType,
    /// For changes: how the object (and, for a brush entity, its solids)
    /// changed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ObjectChange>,
}

/// Where the current value of an entity keyvalue comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyBlame {
    /// The key.
    pub key: String,
    /// Its current value (repeated keys joined with `, `).
    pub value: String,
    /// Short id of the version that gave it this value.
    pub version: String,
    /// Who saved that version.
    pub author: String,
    /// When, `YYYY-MM-DD HH:MM`.
    pub date: String,
}

/// The history of one object.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Blame {
    /// The object.
    pub target: BlameTarget,
    /// Versions that created, changed or removed it, oldest first.
    pub events: Vec<BlameEvent>,
    /// For entities: each current keyvalue and the version that set it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub key_values: Vec<KeyBlame>,
}

fn parse_stored(bytes: &[u8]) -> Option<Document> {
    let mut document = Document::parse(bytes).ok()?;
    strip_editor_state(&mut document, crate::normalize::NormalizeOptions::default());
    Some(document)
}

/// The object's block and whether it is hidden.
fn find_object(document: &Document, kind: ObjectKind, id: u64) -> Option<(Block, bool)> {
    match kind {
        ObjectKind::Solid => document
            .solids()
            .find(|solid| solid.id() == Ok(id))
            .map(|solid| (solid.block().clone(), solid.is_hidden())),
        ObjectKind::Entity => document
            .entities()
            .find(|entity| entity.id() == Ok(id))
            .map(|entity| (entity.block().clone(), entity.is_hidden())),
        ObjectKind::Group => None,
    }
}

/// A map holding only the object (and the visgroups, for their names), so
/// comparing two of them describes just that object.
fn isolate(document: &Document, kind: ObjectKind, id: u64) -> Option<Document> {
    let (object, hidden) = find_object(document, kind, id)?;
    let mut map = Document::new();
    map.set_newline(document.newline());
    if let Some(visgroups) = document.block("visgroups") {
        map.push_block(visgroups.clone());
    }
    let wrapped = if hidden {
        let mut block = Block::new("hidden");
        block.push_block(object);
        block
    } else {
        object
    };
    match kind {
        ObjectKind::Entity => map.push_block(wrapped),
        _ => {
            let mut world = Block::new("world");
            world.push_block(wrapped);
            map.push_block(world);
        }
    }
    Some(map)
}

/// Keyvalues of an entity block by lower case key, repeated keys joined,
/// in file order. The id is left out.
fn key_values(entity: &Block) -> Vec<(String, String, String)> {
    let mut order: Vec<(String, String, String)> = Vec::new();
    for pair in entity.key_values() {
        if pair.is_key("id") {
            continue;
        }
        let lower = pair.key.to_ascii_lowercase();
        match order.iter_mut().find(|(key, ..)| *key == lower) {
            Some((_, _, value)) => {
                value.push_str(", ");
                value.push_str(&pair.value);
            }
            None => order.push((lower, pair.key.clone(), pair.value.clone())),
        }
    }
    order
}

impl Project {
    /// The history of a solid or entity, found by id or entity name in the
    /// last saved version, in any map or only in `map`.
    pub fn blame(&self, what: &str, map: Option<&str>) -> Result<Blame, ProjectError> {
        let head = self.repo.head()?.ok_or(ProjectError::NothingSavedYet)?;
        let wanted_map = map.map(|map| map.replace('\\', "/"));
        let maps: Vec<String> = self
            .repo
            .list_files(&head)?
            .into_iter()
            .filter(|path| path.to_ascii_lowercase().ends_with(".vmf"))
            .filter(|path| {
                wanted_map
                    .as_deref()
                    .is_none_or(|wanted| path.eq_ignore_ascii_case(wanted))
            })
            .collect();

        let id = what.trim().parse::<u64>().ok();
        let mut matches = Vec::new();
        for path in &maps {
            let Some(document) = self
                .repo
                .read_file(&head, path)?
                .and_then(|bytes| parse_stored(&bytes))
            else {
                continue;
            };
            let mut found = |kind, id, classname: Option<&str>, targetname: Option<&str>| {
                matches.push(BlameTarget {
                    map: path.clone(),
                    kind,
                    id,
                    classname: classname.map(str::to_owned),
                    targetname: targetname.map(str::to_owned),
                });
            };
            if let Some(id) = id {
                if document.solids().any(|solid| solid.id() == Ok(id)) {
                    found(ObjectKind::Solid, id, None, None);
                }
                if let Some(entity) = document.entities().find(|entity| entity.id() == Ok(id)) {
                    found(
                        ObjectKind::Entity,
                        id,
                        entity.classname(),
                        entity.targetname(),
                    );
                }
            } else {
                for entity in document.entities() {
                    if entity
                        .targetname()
                        .is_some_and(|name| name.eq_ignore_ascii_case(what.trim()))
                        && let Ok(id) = entity.id()
                    {
                        found(
                            ObjectKind::Entity,
                            id,
                            entity.classname(),
                            entity.targetname(),
                        );
                    }
                }
            }
        }
        let target = match matches.len() {
            0 => {
                return Err(ProjectError::TargetNotFound {
                    what: what.to_owned(),
                });
            }
            1 => matches.remove(0),
            _ => {
                return Err(ProjectError::AmbiguousTarget {
                    what: what.to_owned(),
                    matches: matches
                        .iter()
                        .map(|target| {
                            let kind = match target.kind {
                                ObjectKind::Entity => "entity",
                                _ => "solid",
                            };
                            format!("{kind} {} in {}", target.id, target.map)
                        })
                        .collect(),
                });
            }
        };
        self.trace(target)
    }

    fn trace(&self, target: BlameTarget) -> Result<Blame, ProjectError> {
        let mut versions = self.repo.log(None, Some(&target.map))?;
        versions.reverse();
        let mut events = Vec::new();
        let mut key_origins: HashMap<String, usize> = HashMap::new();
        let mut previous: Option<Document> = None;
        let mut last_object: Option<Block> = None;

        for (index, commit) in versions.iter().enumerate() {
            let Some(bytes) = self.repo.read_file(&commit.revision, &target.map)? else {
                previous = None;
                continue;
            };
            let Some(document) = parse_stored(&bytes) else {
                continue;
            };
            let old = previous
                .as_ref()
                .and_then(|document| isolate(document, target.kind, target.id));
            let new = isolate(&document, target.kind, target.id);
            let current = find_object(&document, target.kind, target.id).map(|(block, _)| block);
            let event = |change, changes| event_for(commit, change, changes);
            match (old, new) {
                (None, Some(_)) => {
                    events.push(event(ChangeType::Added, Vec::new()));
                    key_origins.clear();
                    if let Some(block) = &current {
                        for (key, ..) in key_values(block) {
                            key_origins.insert(key, index);
                        }
                    }
                }
                (Some(_), None) => events.push(event(ChangeType::Removed, Vec::new())),
                (Some(old), Some(new)) => {
                    let diff = diff_maps(&old, &new);
                    if !diff.objects.is_empty() {
                        events.push(event(ChangeType::Modified, diff.objects));
                    }
                    if let (Some(before), Some(after)) = (&last_object, &current) {
                        let before = key_values(before);
                        for (key, _, value) in key_values(after) {
                            let same = before.iter().any(|(old_key, _, old_value)| {
                                *old_key == key && *old_value == value
                            });
                            if !same {
                                key_origins.insert(key, index);
                            }
                        }
                    }
                }
                (None, None) => {}
            }
            last_object = current;
            previous = Some(document);
        }

        let key_values = match (target.kind, &last_object) {
            (ObjectKind::Entity, Some(entity)) => key_values(entity)
                .into_iter()
                .filter_map(|(key, spelling, value)| {
                    let commit = &versions[*key_origins.get(&key)?];
                    Some(KeyBlame {
                        key: spelling,
                        value,
                        version: commit.revision.short().to_owned(),
                        author: commit.author.name.clone(),
                        date: commit.date.clone(),
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(Blame {
            target,
            events,
            key_values,
        })
    }
}

fn event_for(commit: &Commit, change: ChangeType, changes: Vec<ObjectChange>) -> BlameEvent {
    BlameEvent {
        version: commit.revision.short().to_owned(),
        author: commit.author.name.clone(),
        date: commit.date.clone(),
        message: commit.summary.clone(),
        change,
        changes,
    }
}
