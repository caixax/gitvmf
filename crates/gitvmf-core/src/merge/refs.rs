//! Renumbering objects and rewriting the references to their ids.
//!
//! When both sides of a merge add an object with the same id, the one from
//! "theirs" gets a free id. Everything that refers to the old ids must
//! follow; the places that hold ids are listed here, in one table, and in
//! `docs/id-references.md`.

use std::collections::{HashMap, HashSet};

use gitvmf_vmf::{Block, Document, Item};

/// Keyvalues that hold space separated side ids, by entity class.
pub const SIDE_REFERENCES: [(&str, &str); 4] = [
    ("info_overlay", "sides"),
    ("info_overlay_transition", "sides"),
    ("info_overlay_transition", "sides2"),
    ("env_cubemap", "sides"),
];

/// Editor keys that hold a group id or visgroup ids.
pub const GROUP_KEY: &str = "groupid";
/// Editor key that holds a visgroup id (repeated for each visgroup).
pub const VISGROUP_KEY: &str = "visgroupid";

/// Ids handed out during a merge, above every id of the three versions.
#[derive(Debug, Clone, Default)]
pub struct IdAllocator {
    used_objects: HashSet<u64>,
    used_sides: HashSet<u64>,
    used_visgroups: HashSet<u64>,
}

impl IdAllocator {
    /// Records every id used in the given documents.
    pub fn new(documents: &[&Document]) -> Self {
        let mut allocator = IdAllocator::default();
        for document in documents {
            allocator.collect(&document.items);
        }
        allocator
    }

    fn collect(&mut self, items: &[Item]) {
        for block in items.iter().filter_map(Item::as_block) {
            let id = |key: &str| {
                block
                    .get(key)
                    .and_then(|value| value.trim().parse::<u64>().ok())
            };
            if block.is_named("side") {
                self.used_sides.extend(id("id"));
            } else if block.is_named("visgroup") {
                self.used_visgroups.extend(id("visgroupid"));
            } else if ["world", "solid", "entity", "group"]
                .iter()
                .any(|name| block.is_named(name))
            {
                self.used_objects.extend(id("id"));
            }
            self.collect(&block.items);
        }
    }

    fn next(used: &mut HashSet<u64>) -> u64 {
        let id = used.iter().max().map_or(1, |max| max + 1);
        used.insert(id);
        id
    }

    /// A free object id (solids, entities, groups).
    pub fn object(&mut self) -> u64 {
        IdAllocator::next(&mut self.used_objects)
    }

    /// A free visgroup id.
    pub fn visgroup(&mut self) -> u64 {
        IdAllocator::next(&mut self.used_visgroups)
    }

    /// Gives an object and all its sides (and nested solids) new ids.
    /// Returns the old to new side ids.
    pub fn renumber(&mut self, block: &mut Block) -> (u64, HashMap<u64, u64>) {
        let mut sides = HashMap::new();
        let new_id = self.object();
        block.set("id", new_id.to_string());
        self.renumber_children(block, &mut sides);
        (new_id, sides)
    }

    fn renumber_children(&mut self, block: &mut Block, sides: &mut HashMap<u64, u64>) {
        for child in block.blocks_mut() {
            if child.is_named("side") {
                let new = IdAllocator::next(&mut self.used_sides);
                if let Some(old) = child.get("id").and_then(|id| id.trim().parse().ok()) {
                    sides.insert(old, new);
                }
                child.set("id", new.to_string());
            } else if child.is_named("solid") {
                let new = self.object();
                child.set("id", new.to_string());
                self.renumber_children(child, sides);
            } else if child.is_named("hidden") {
                self.renumber_children(child, sides);
            }
        }
    }
}

/// Rewrites side id references in an entity.
pub fn rewrite_side_references(entity: &mut Block, sides: &HashMap<u64, u64>) {
    if sides.is_empty() {
        return;
    }
    let class = entity
        .get("classname")
        .unwrap_or_default()
        .to_ascii_lowercase();
    for (owner, key) in SIDE_REFERENCES {
        if class != owner {
            continue;
        }
        if let Some(value) = entity.get(key) {
            let rewritten: Vec<String> = value
                .split_whitespace()
                .map(
                    |id| match id.parse::<u64>().ok().and_then(|id| sides.get(&id)) {
                        Some(new) => new.to_string(),
                        None => id.to_owned(),
                    },
                )
                .collect();
            entity.set(key, rewritten.join(" "));
        }
    }
}

/// Rewrites group and visgroup ids in the editor blocks of an object and
/// everything inside it.
pub fn rewrite_editor_references(
    block: &mut Block,
    groups: &HashMap<u64, u64>,
    visgroups: &HashMap<u64, u64>,
) {
    if groups.is_empty() && visgroups.is_empty() {
        return;
    }
    if let Some(editor) = block.block_mut("editor") {
        for pair in editor.key_values_mut() {
            let map = if pair.is_key(GROUP_KEY) {
                groups
            } else if pair.is_key(VISGROUP_KEY) {
                visgroups
            } else {
                continue;
            };
            if let Some(new) = pair
                .value
                .trim()
                .parse::<u64>()
                .ok()
                .and_then(|id| map.get(&id))
            {
                pair.value = new.to_string();
            }
        }
    }
    for child in block.blocks_mut() {
        if child.is_named("solid") || child.is_named("hidden") {
            rewrite_editor_references(child, groups, visgroups);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renumbering_rewrites_sides_and_references() {
        let document = Document::parse_str(
            "world { \"id\" \"1\" solid { \"id\" \"5\" side { \"id\" \"7\" } side { \"id\" \"8\" } } }",
        )
        .unwrap();
        let mut allocator = IdAllocator::new(&[&document]);
        let mut solid = document
            .world()
            .unwrap()
            .solids()
            .next()
            .unwrap()
            .block()
            .clone();
        let (id, sides) = allocator.renumber(&mut solid);
        assert_eq!(id, 6);
        assert_eq!(sides, HashMap::from([(7, 9), (8, 10)]));

        let mut overlay = Block::new("entity");
        overlay.push_key_value("classname", "info_overlay");
        overlay.push_key_value("sides", "7 8 99");
        rewrite_side_references(&mut overlay, &sides);
        assert_eq!(overlay.get("sides"), Some("9 10 99"));

        let mut editor = Block::new("editor");
        editor.push_key_value("groupid", "3");
        editor.push_key_value("visgroupid", "2");
        editor.push_key_value("visgroupid", "4");
        solid.push_block(editor);
        rewrite_editor_references(
            &mut solid,
            &HashMap::from([(3, 30)]),
            &HashMap::from([(4, 40)]),
        );
        let editor = solid.block("editor").unwrap();
        assert_eq!(editor.get("groupid"), Some("30"));
        assert_eq!(
            editor.get_all("visgroupid").collect::<Vec<_>>(),
            ["2", "40"]
        );
    }
}
