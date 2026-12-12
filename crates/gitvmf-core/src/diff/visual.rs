//! Visual diff maps: a VMF that opens in Hammer with the changes grouped in
//! visgroups.
//!
//! The visual map is the new version with three extra visgroups:
//! `gitvmf_added`, `gitvmf_modified` and `gitvmf_removed`. Added and changed
//! objects are put in the first two; removed objects are copied back from
//! the old version into the third, renumbered if their ids are taken, so
//! they can be seen too. Each marked object also gets a color (green, yellow
//! or red) so the changes stand out in the 2D views.

use std::collections::HashSet;

use gitvmf_vmf::{Block, Document, Item};

use super::{ChangeType, MapDiff, ObjectKind};

/// Visgroup holding added objects.
pub const ADDED_VISGROUP: &str = "gitvmf_added";
/// Visgroup holding changed objects.
pub const MODIFIED_VISGROUP: &str = "gitvmf_modified";
/// Visgroup holding removed objects.
pub const REMOVED_VISGROUP: &str = "gitvmf_removed";

const ADDED_COLOR: &str = "0 255 0";
const MODIFIED_COLOR: &str = "255 200 0";
const REMOVED_COLOR: &str = "255 0 0";

/// Builds the visual diff map from the two versions and their difference.
pub fn visual_diff(old: &Document, new: &Document, diff: &MapDiff) -> Document {
    let mut out = new.clone();
    let mut ids = IdAllocator::new(&out);

    let visgroup_start = out.id_summary().next_free(gitvmf_vmf::IdSpace::Visgroup);
    let groups = [
        (ADDED_VISGROUP, ADDED_COLOR),
        (MODIFIED_VISGROUP, MODIFIED_COLOR),
        (REMOVED_VISGROUP, REMOVED_COLOR),
    ];
    let visgroups = visgroups_block(&mut out);
    for (offset, (name, color)) in (0u64..).zip(groups) {
        let mut visgroup = Block::new("visgroup");
        visgroup.push_key_value("name", name);
        visgroup.push_key_value("visgroupid", (visgroup_start + offset).to_string());
        visgroup.push_key_value("color", color);
        visgroups.push_block(visgroup);
    }
    let added = (visgroup_start, ADDED_COLOR);
    let modified = (visgroup_start + 1, MODIFIED_COLOR);
    let removed = (visgroup_start + 2, REMOVED_COLOR);

    for change in &diff.objects {
        let id = change.id.to_string();
        let mark = match change.change {
            ChangeType::Added => added,
            ChangeType::Modified => modified,
            ChangeType::Removed => removed,
        };
        match (change.kind, change.change) {
            (ObjectKind::Group, _) => {}
            (ObjectKind::Solid, ChangeType::Added | ChangeType::Modified) => {
                if let Some(solid) = find_block(&mut out.items, "solid", &id) {
                    mark_object(solid, mark);
                }
            }
            (ObjectKind::Entity, ChangeType::Added | ChangeType::Modified) => {
                if let Some(entity) = find_top_entity(&mut out.items, &id) {
                    mark_object(entity, mark);
                    if change.change == ChangeType::Added {
                        mark_solids(entity, mark);
                    }
                }
            }
            (ObjectKind::Solid, ChangeType::Removed) => {
                let Some(solid) = find_block_ref(&old.items, "solid", &id) else {
                    continue;
                };
                let mut solid = solid.clone();
                ids.renumber(&mut solid);
                mark_object(&mut solid, mark);
                let parent = change
                    .entity
                    .and_then(|entity| find_top_entity(&mut out.items, &entity.to_string()));
                match parent {
                    Some(entity) => entity.push_block(solid),
                    None => {
                        if let Some(world) = out.block_mut("world") {
                            world.push_block(solid);
                        }
                    }
                }
            }
            (ObjectKind::Entity, ChangeType::Removed) => {
                let Some(entity) = find_top_entity_ref(&old.items, &id) else {
                    continue;
                };
                let mut entity = entity.clone();
                ids.renumber(&mut entity);
                mark_object(&mut entity, mark);
                mark_solids(&mut entity, mark);
                let index = out
                    .items
                    .iter()
                    .position(|item| {
                        item.as_block().is_some_and(|block| {
                            ["cameras", "cordon", "cordons"]
                                .iter()
                                .any(|name| block.is_named(name))
                        })
                    })
                    .unwrap_or(out.items.len());
                out.items.insert(index, Item::Block(entity));
            }
        }
    }
    out
}

/// The `visgroups` block, created after `versioninfo` when missing.
fn visgroups_block(document: &mut Document) -> &mut Block {
    if document.block("visgroups").is_none() {
        let index = document
            .items
            .iter()
            .position(|item| {
                item.as_block()
                    .is_some_and(|block| block.is_named("versioninfo"))
            })
            .map_or(0, |index| index + 1);
        document
            .items
            .insert(index, Item::Block(Block::new("visgroups")));
    }
    document
        .block_mut("visgroups")
        .expect("the visgroups block exists")
}

/// Puts an object in a single visgroup with a color.
fn mark_object(object: &mut Block, (visgroup, color): (u64, &str)) {
    if object.block("editor").is_none() {
        object.push_block(Block::new("editor"));
    }
    let editor = object.block_mut("editor").expect("the editor block exists");
    editor.remove_key("visgroupid");
    editor.set("color", color);
    editor.push_key_value("visgroupid", visgroup.to_string());
    editor.set("visgroupshown", "1");
}

fn mark_solids(entity: &mut Block, mark: (u64, &str)) {
    for item in &mut entity.items {
        let Item::Block(block) = item else { continue };
        if block.is_named("solid") {
            mark_object(block, mark);
        } else if block.is_named("hidden") {
            mark_solids(block, mark);
        }
    }
}

/// A top level entity (possibly inside a top level `hidden` block).
fn find_top_entity<'a>(items: &'a mut [Item], id: &str) -> Option<&'a mut Block> {
    for item in items {
        let Item::Block(block) = item else { continue };
        if block.is_named("entity") && block.get("id") == Some(id) {
            return Some(block);
        }
        if block.is_named("hidden")
            && let Some(found) = find_top_entity(&mut block.items, id)
        {
            return Some(found);
        }
    }
    None
}

/// The first block with this name and id at any depth.
fn find_block<'a>(items: &'a mut [Item], name: &str, id: &str) -> Option<&'a mut Block> {
    for item in items {
        let Item::Block(block) = item else { continue };
        if block.is_named(name) && block.get("id") == Some(id) {
            return Some(block);
        }
        if let Some(found) = find_block(&mut block.items, name, id) {
            return Some(found);
        }
    }
    None
}

/// Read-only version of [`find_top_entity`].
fn find_top_entity_ref<'a>(items: &'a [Item], id: &str) -> Option<&'a Block> {
    items.iter().filter_map(Item::as_block).find_map(|block| {
        if block.is_named("entity") && block.get("id") == Some(id) {
            Some(block)
        } else if block.is_named("hidden") {
            find_top_entity_ref(&block.items, id)
        } else {
            None
        }
    })
}

/// Read-only version of [`find_block`].
fn find_block_ref<'a>(items: &'a [Item], name: &str, id: &str) -> Option<&'a Block> {
    items.iter().filter_map(Item::as_block).find_map(|block| {
        if block.is_named(name) && block.get("id") == Some(id) {
            Some(block)
        } else {
            find_block_ref(&block.items, name, id)
        }
    })
}

/// Hands out ids that are free in the visual map.
struct IdAllocator {
    objects: HashSet<u64>,
    sides: HashSet<u64>,
    next_object: u64,
    next_side: u64,
}

impl IdAllocator {
    fn new(document: &Document) -> Self {
        let mut allocator = IdAllocator {
            objects: HashSet::new(),
            sides: HashSet::new(),
            next_object: 1,
            next_side: 1,
        };
        allocator.collect(&document.items);
        allocator.next_object = allocator.objects.iter().max().map_or(1, |max| max + 1);
        allocator.next_side = allocator.sides.iter().max().map_or(1, |max| max + 1);
        allocator
    }

    fn collect(&mut self, items: &[Item]) {
        for block in items.iter().filter_map(Item::as_block) {
            let id = block.get("id").and_then(|id| id.trim().parse::<u64>().ok());
            if let Some(id) = id {
                if block.is_named("side") {
                    self.sides.insert(id);
                } else if ["world", "solid", "entity", "group"]
                    .iter()
                    .any(|name| block.is_named(name))
                {
                    self.objects.insert(id);
                }
            }
            self.collect(&block.items);
        }
    }

    /// Gives an object, and everything inside it, ids that are free,
    /// keeping the current ones when possible.
    fn renumber(&mut self, block: &mut Block) {
        let is_side = block.is_named("side");
        let is_object = ["solid", "entity", "group"]
            .iter()
            .any(|name| block.is_named(name));
        if is_side || is_object {
            let current = block.get("id").and_then(|id| id.trim().parse::<u64>().ok());
            let (used, next) = if is_side {
                (&mut self.sides, &mut self.next_side)
            } else {
                (&mut self.objects, &mut self.next_object)
            };
            let id = match current {
                Some(id) if !used.contains(&id) => id,
                _ => {
                    while used.contains(next) {
                        *next += 1;
                    }
                    *next
                }
            };
            used.insert(id);
            block.set("id", id.to_string());
        }
        for child in block.blocks_mut() {
            self.renumber(child);
        }
    }
}
