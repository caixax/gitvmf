//! Three-way merge of maps, object by object.
//!
//! The merge starts from "ours" and brings in what "theirs" changed since
//! "base", object by object (world brushes, entities, groups, visgroups,
//! map settings and other blocks):
//!
//! - changed on one side only: that change is taken;
//! - changed the same way on both sides: kept once;
//! - added on both sides with the same id: theirs gets a free id, and
//!   references to its old ids are rewritten;
//! - an entity changed on both sides: keyvalues, outputs and brushes are
//!   merged when the two sides touched different parts;
//! - anything else is a conflict: both versions are kept, in the visgroups
//!   `gitvmf_conflict_ours` and `gitvmf_conflict_theirs`, so it can be
//!   resolved in Hammer. Text conflict markers are never written.
//!
//! The three maps should be normalized first (see [`crate::normalize`]).

pub mod refs;

use std::collections::HashMap;

use gitvmf_vmf::{Block, Document, Item};
use serde::{Deserialize, Serialize};

use refs::{IdAllocator, rewrite_editor_references, rewrite_side_references};

/// Visgroup holding our version of conflicting objects.
pub const CONFLICT_OURS: &str = "gitvmf_conflict_ours";
/// Visgroup holding their version of conflicting objects.
pub const CONFLICT_THEIRS: &str = "gitvmf_conflict_theirs";

/// Why something could not be merged automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    /// Both sides changed the object differently.
    BothChanged,
    /// We changed the object and they deleted it.
    ChangedHereDeletedThere,
    /// We deleted the object and they changed it.
    DeletedHereChangedThere,
    /// Both sides set a map setting (worldspawn keyvalue) differently.
    MapSetting,
    /// Both sides changed another block differently.
    Block,
}

/// One conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
    /// Why it is a conflict.
    pub kind: ConflictKind,
    /// What it is about, such as `entity 5 func_door 'door_main'`.
    pub object: String,
    /// The id of our version in the result, if kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ours_id: Option<u64>,
    /// The id of their version in the result, if kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theirs_id: Option<u64>,
}

/// An object of theirs that got a new id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Renumbered {
    /// The object, such as `solid 12`.
    pub object: String,
    /// Its id in their version.
    pub from: u64,
    /// Its id in the result.
    pub to: u64,
}

/// What a merge did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeReport {
    /// How many of their changes were taken.
    pub taken: usize,
    /// Objects of theirs that got new ids.
    pub renumbered: Vec<Renumbered>,
    /// What needs a decision in Hammer.
    pub conflicts: Vec<Conflict>,
}

impl MergeReport {
    /// Whether everything merged without conflicts.
    pub fn is_clean(&self) -> bool {
        self.conflicts.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Group,
    Solid,
    Entity,
}

#[derive(Debug, Clone)]
struct Entry {
    block: Block,
    hidden: bool,
}

impl Entry {
    fn same(&self, other: &Entry) -> bool {
        self.hidden == other.hidden && self.block.content_eq(&other.block)
    }
}

fn same(a: Option<&Entry>, b: Option<&Entry>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same(b),
        (None, None) => true,
        _ => false,
    }
}

fn id_of(block: &Block) -> Option<u64> {
    block.get("id").and_then(|id| id.trim().parse().ok())
}

/// The objects of a kind, in file order.
fn collect(document: &Document, kind: Kind) -> Vec<(u64, Entry)> {
    let entry = |block: &Block, hidden| {
        id_of(block).map(|id| {
            (
                id,
                Entry {
                    block: block.clone(),
                    hidden,
                },
            )
        })
    };
    match kind {
        Kind::Group => document
            .world()
            .map(|world| {
                world
                    .groups()
                    .filter_map(|group| entry(group.block(), false))
                    .collect()
            })
            .unwrap_or_default(),
        Kind::Solid => document
            .world()
            .map(|world| {
                world
                    .solids()
                    .filter_map(|solid| entry(solid.block(), solid.is_hidden()))
                    .collect()
            })
            .unwrap_or_default(),
        Kind::Entity => document
            .entities()
            .filter_map(|entity| entry(entity.block(), entity.is_hidden()))
            .collect(),
    }
}

fn label(kind: Kind, block: &Block) -> String {
    let id = block.get("id").unwrap_or("?");
    match kind {
        Kind::Group => format!("group {id}"),
        Kind::Solid => format!("solid {id}"),
        Kind::Entity => {
            let mut text = format!(
                "entity {id} {}",
                block.get("classname").unwrap_or("(no class)")
            );
            if let Some(name) = block.get("targetname").filter(|name| !name.is_empty()) {
                text.push_str(&format!(" '{name}'"));
            }
            text
        }
    }
}

/// Where an object is, as indices from the document items down.
fn locate(document: &Document, kind: Kind, id: u64) -> Option<Vec<usize>> {
    let wanted = |block: &Block, name: &str| block.is_named(name) && id_of(block) == Some(id);
    let search = |items: &[Item], name: &str| -> Option<Vec<usize>> {
        for (index, item) in items.iter().enumerate() {
            let Item::Block(block) = item else { continue };
            if wanted(block, name) {
                return Some(vec![index]);
            }
            if block.is_named("hidden") {
                for (inner, child) in block.items.iter().enumerate() {
                    if child.as_block().is_some_and(|child| wanted(child, name)) {
                        return Some(vec![index, inner]);
                    }
                }
            }
        }
        None
    };
    match kind {
        Kind::Entity => search(&document.items, "entity"),
        Kind::Solid | Kind::Group => {
            let name = if kind == Kind::Solid {
                "solid"
            } else {
                "group"
            };
            let (world, block) = document
                .items
                .iter()
                .enumerate()
                .find_map(|(index, item)| {
                    item.as_block()
                        .filter(|b| b.is_named("world"))
                        .map(|b| (index, b))
                })?;
            let mut path = vec![world];
            path.extend(search(&block.items, name)?);
            Some(path)
        }
    }
}

fn item_at<'a>(items: &'a mut [Item], path: &[usize]) -> Option<&'a mut Block> {
    let (first, rest) = path.split_first()?;
    let block = items.get_mut(*first)?.as_block_mut()?;
    if rest.is_empty() {
        Some(block)
    } else {
        item_at(&mut block.items, rest)
    }
}

fn remove_at(items: &mut Vec<Item>, path: &[usize]) {
    match path {
        [index] => {
            if *index < items.len() {
                items.remove(*index);
            }
        }
        [first, rest @ ..] => {
            if let Some(block) = items.get_mut(*first).and_then(Item::as_block_mut) {
                remove_at(&mut block.items, rest);
            }
        }
        [] => {}
    }
}

/// The child block with this name, created at the end when missing.
fn child_mut<'a>(items: &'a mut Vec<Item>, name: &str, at: Option<usize>) -> &'a mut Block {
    let index = match items
        .iter()
        .position(|item| item.as_block().is_some_and(|block| block.is_named(name)))
    {
        Some(index) => index,
        None => {
            let index = at.unwrap_or(items.len()).min(items.len());
            items.insert(index, Item::Block(Block::new(name)));
            index
        }
    };
    items[index]
        .as_block_mut()
        .expect("the block was found or created")
}

fn append(document: &mut Document, kind: Kind, entry: Entry) {
    match kind {
        Kind::Entity => {
            let before = document
                .items
                .iter()
                .position(|item| {
                    item.as_block().is_some_and(|block| {
                        ["cameras", "cordon", "cordons"]
                            .iter()
                            .any(|name| block.is_named(name))
                    })
                })
                .unwrap_or(document.items.len());
            if entry.hidden {
                child_mut(&mut document.items, "hidden", Some(before)).push_block(entry.block);
            } else {
                document.items.insert(before, Item::Block(entry.block));
            }
        }
        Kind::Solid | Kind::Group => {
            let world = child_mut(&mut document.items, "world", None);
            if entry.hidden {
                child_mut(&mut world.items, "hidden", None).push_block(entry.block);
            } else {
                world.push_block(entry.block);
            }
        }
    }
}

fn replace(document: &mut Document, kind: Kind, id: u64, entry: Entry) {
    let Some(path) = locate(document, kind, id) else {
        append(document, kind, entry);
        return;
    };
    let hidden_now = path.len() > if kind == Kind::Entity { 1 } else { 2 };
    if hidden_now == entry.hidden {
        if let Some(block) = item_at(&mut document.items, &path) {
            *block = entry.block;
        }
    } else {
        remove_at(&mut document.items, &path);
        append(document, kind, entry);
    }
}

/// Values of every keyvalue of a block by lower case key, with the
/// spelling of the key.
fn values(block: &Block) -> Vec<(String, String, Vec<String>)> {
    let mut out: Vec<(String, String, Vec<String>)> = Vec::new();
    for pair in block.key_values() {
        let key = pair.key.to_ascii_lowercase();
        match out.iter_mut().find(|(existing, ..)| *existing == key) {
            Some((.., list)) => list.push(pair.value.clone()),
            None => out.push((key, pair.key.clone(), vec![pair.value.clone()])),
        }
    }
    out
}

fn lookup<'a>(list: &'a [(String, String, Vec<String>)], key: &str) -> Option<&'a Vec<String>> {
    list.iter()
        .find(|(existing, ..)| existing == key)
        .map(|(.., values)| values)
}

/// Sets every value of a key, keeping its place when it has one value.
fn set_values(block: &mut Block, key: &str, values: Option<&Vec<String>>) {
    match values {
        Some(values)
            if values.len() == 1 && block.get(key).is_some() && block.get_all(key).count() == 1 =>
        {
            block.set(key, values[0].clone());
        }
        Some(values) => {
            block.remove_key(key);
            for value in values {
                block.push_key_value(key, value.clone());
            }
        }
        None => {
            block.remove_key(key);
        }
    }
}

/// Merges keyvalues three ways. Returns `false` on a conflict.
fn merge_key_values(
    base: &Block,
    ours: &Block,
    theirs: &Block,
    result: &mut Block,
    skip: &[&str],
) -> bool {
    let (b, o, t) = (values(base), values(ours), values(theirs));
    let mut keys: Vec<(String, String)> = Vec::new();
    for (key, spelling, _) in o.iter().chain(&t).chain(&b) {
        if !skip.contains(&key.as_str()) && !keys.iter().any(|(existing, _)| existing == key) {
            keys.push((key.clone(), spelling.clone()));
        }
    }
    for (key, spelling) in keys {
        let (bv, ov, tv) = (lookup(&b, &key), lookup(&o, &key), lookup(&t, &key));
        if tv == bv || ov == tv {
            continue;
        }
        if ov != bv {
            return false;
        }
        set_values(result, &spelling, tv);
    }
    true
}

fn pairs(block: &Block, name: &str) -> Vec<(String, String)> {
    block
        .blocks_named(name)
        .flat_map(Block::key_values)
        .map(|pair| (pair.key.clone(), pair.value.clone()))
        .collect()
}

fn blocks_named(block: &Block, name: &str) -> Vec<Block> {
    block.blocks_named(name).cloned().collect()
}

fn lists_equal(a: &[Block], b: &[Block]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.content_eq(b))
}

/// Merges an entity changed on both sides, when the changes do not touch
/// the same keyvalue or the same kind of child block.
fn merge_entity(base: &Entry, ours: &Entry, theirs: &Entry) -> Option<Entry> {
    let mut result = ours.block.clone();
    if !merge_key_values(
        &base.block,
        &ours.block,
        &theirs.block,
        &mut result,
        &["id"],
    ) {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    for block in [&ours.block, &theirs.block, &base.block] {
        for child in block.blocks() {
            let name = child.name.to_ascii_lowercase();
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    for name in names {
        if name == "connections" {
            let (b, o, t) = (
                pairs(&base.block, "connections"),
                pairs(&ours.block, "connections"),
                pairs(&theirs.block, "connections"),
            );
            let mut merged = o.clone();
            let mut remaining_base = b.clone();
            for pair in &t {
                match remaining_base.iter().position(|other| other == pair) {
                    Some(index) => {
                        remaining_base.remove(index);
                    }
                    None => merged.push(pair.clone()),
                }
            }
            // What theirs removed from base.
            let mut remaining_theirs = t.clone();
            for pair in &b {
                match remaining_theirs.iter().position(|other| other == pair) {
                    Some(index) => {
                        remaining_theirs.remove(index);
                    }
                    None => {
                        if let Some(index) = merged.iter().position(|other| other == pair) {
                            merged.remove(index);
                        }
                    }
                }
            }
            if merged != o {
                result
                    .items
                    .retain(|item| !item.as_block().is_some_and(|b| b.is_named("connections")));
                if !merged.is_empty() {
                    let mut block = Block::new("connections");
                    for (key, value) in merged {
                        block.push_key_value(key, value);
                    }
                    result.push_block(block);
                }
            }
            continue;
        }
        let (b, o, t) = (
            blocks_named(&base.block, &name),
            blocks_named(&ours.block, &name),
            blocks_named(&theirs.block, &name),
        );
        if lists_equal(&t, &b) || lists_equal(&o, &t) {
            continue;
        }
        if !lists_equal(&o, &b) {
            if name == "editor" {
                continue;
            }
            return None;
        }
        result.items.retain(|item| {
            !item
                .as_block()
                .is_some_and(|block| block.name.eq_ignore_ascii_case(&name))
        });
        for block in t {
            result.push_block(block);
        }
    }
    let hidden = if theirs.hidden != base.hidden && ours.hidden == base.hidden {
        theirs.hidden
    } else {
        ours.hidden
    };
    Some(Entry {
        block: result,
        hidden,
    })
}

/// Merges three versions of a map.
pub fn merge_maps(base: &Document, ours: &Document, theirs: &Document) -> (Document, MergeReport) {
    let mut out = ours.clone();
    let mut report = MergeReport::default();
    let mut ids = IdAllocator::new(&[base, ours, theirs]);
    let visgroup_map = merge_visgroups(base, ours, theirs, &mut out, &mut ids, &mut report);
    merge_world_settings(base, ours, theirs, &mut out, &mut report);
    merge_other_blocks(base, ours, theirs, &mut out, &mut report);

    let mut group_map: HashMap<u64, u64> = HashMap::new();
    let mut side_map: HashMap<u64, u64> = HashMap::new();
    let mut imported: Vec<(Kind, u64)> = Vec::new();
    let mut marks: Vec<(Kind, u64, bool)> = Vec::new();

    for kind in [Kind::Group, Kind::Solid, Kind::Entity] {
        let (b, o, t) = (
            collect(base, kind),
            collect(ours, kind),
            collect(theirs, kind),
        );
        let index = |list: &[(u64, Entry)]| -> HashMap<u64, usize> {
            list.iter()
                .enumerate()
                .map(|(i, (id, _))| (*id, i))
                .collect()
        };
        let (bi, oi, ti) = (index(&b), index(&o), index(&t));
        let mut order: Vec<u64> = o.iter().map(|(id, _)| *id).collect();
        for (id, _) in t.iter().chain(&b) {
            if !order.contains(id) {
                order.push(*id);
            }
        }
        for id in order {
            let bo = bi.get(&id).map(|&i| &b[i].1);
            let oo = oi.get(&id).map(|&i| &o[i].1);
            let to = ti.get(&id).map(|&i| &t[i].1);
            if same(bo, to) || same(oo, to) {
                continue;
            }
            if same(bo, oo) {
                match to {
                    Some(entry) => {
                        replace(&mut out, kind, id, entry.clone());
                        imported.push((kind, id));
                    }
                    None => {
                        if let Some(path) = locate(&out, kind, id) {
                            remove_at(&mut out.items, &path);
                        }
                    }
                }
                report.taken += 1;
                continue;
            }
            match (bo, oo, to) {
                (None, Some(_), Some(entry)) => {
                    let mut entry = entry.clone();
                    let (new_id, sides) = ids.renumber(&mut entry.block);
                    side_map.extend(sides);
                    if kind == Kind::Group {
                        group_map.insert(id, new_id);
                    }
                    report.renumbered.push(Renumbered {
                        object: label(kind, &entry.block).replacen(
                            &new_id.to_string(),
                            &id.to_string(),
                            1,
                        ),
                        from: id,
                        to: new_id,
                    });
                    append(&mut out, kind, entry);
                    imported.push((kind, new_id));
                }
                (Some(base_entry), Some(our_entry), Some(their_entry)) => {
                    let merged = (kind == Kind::Entity)
                        .then(|| merge_entity(base_entry, our_entry, their_entry))
                        .flatten();
                    if let Some(merged) = merged {
                        replace(&mut out, kind, id, merged);
                        report.taken += 1;
                        continue;
                    }
                    let mut copy = their_entry.clone();
                    let (new_id, sides) = ids.renumber(&mut copy.block);
                    side_map.extend(sides);
                    report.conflicts.push(Conflict {
                        kind: ConflictKind::BothChanged,
                        object: label(kind, &our_entry.block),
                        ours_id: Some(id),
                        theirs_id: Some(new_id),
                    });
                    append(&mut out, kind, copy);
                    imported.push((kind, new_id));
                    marks.push((kind, id, true));
                    marks.push((kind, new_id, false));
                }
                (Some(_), Some(our_entry), None) => {
                    report.conflicts.push(Conflict {
                        kind: ConflictKind::ChangedHereDeletedThere,
                        object: label(kind, &our_entry.block),
                        ours_id: Some(id),
                        theirs_id: None,
                    });
                    marks.push((kind, id, true));
                }
                (Some(_), None, Some(their_entry)) => {
                    report.conflicts.push(Conflict {
                        kind: ConflictKind::DeletedHereChangedThere,
                        object: label(kind, &their_entry.block),
                        ours_id: None,
                        theirs_id: Some(id),
                    });
                    append(&mut out, kind, their_entry.clone());
                    imported.push((kind, id));
                    marks.push((kind, id, false));
                }
                _ => {}
            }
        }
    }

    for (kind, id) in imported {
        if let Some(path) = locate(&out, kind, id)
            && let Some(block) = item_at(&mut out.items, &path)
        {
            rewrite_editor_references(block, &group_map, &visgroup_map);
            if kind == Kind::Entity {
                rewrite_side_references(block, &side_map);
            }
        }
    }
    if !marks.is_empty() {
        let ours_group = ids.visgroup();
        let theirs_group = ids.visgroup();
        let visgroups = child_mut(&mut out.items, "visgroups", Some(1));
        for (name, id, color) in [
            (CONFLICT_OURS, ours_group, "0 200 255"),
            (CONFLICT_THEIRS, theirs_group, "255 120 0"),
        ] {
            let mut visgroup = Block::new("visgroup");
            visgroup.push_key_value("name", name);
            visgroup.push_key_value("visgroupid", id.to_string());
            visgroup.push_key_value("color", color);
            visgroups.push_block(visgroup);
        }
        for (kind, id, is_ours) in marks {
            if let Some(path) = locate(&out, kind, id)
                && let Some(block) = item_at(&mut out.items, &path)
            {
                if block.block("editor").is_none() {
                    block.push_block(Block::new("editor"));
                }
                let visgroup = if is_ours { ours_group } else { theirs_group };
                if let Some(editor) = block.block_mut("editor") {
                    editor.push_key_value("visgroupid", visgroup.to_string());
                }
            }
        }
    }
    (out, report)
}

/// Visgroups by id: name, color and parent.
fn visgroup_table(document: &Document) -> Vec<(u64, Block, Option<u64>)> {
    fn walk(block: &Block, parent: Option<u64>, out: &mut Vec<(u64, Block, Option<u64>)>) {
        for child in block.blocks_named("visgroup") {
            if let Some(id) = child
                .get("visgroupid")
                .and_then(|id| id.trim().parse().ok())
            {
                let mut own = child.clone();
                own.items.retain(|item| item.as_key_value().is_some());
                out.push((id, own, parent));
                walk(child, Some(id), out);
            }
        }
    }
    let mut out = Vec::new();
    for block in document.blocks_named("visgroups") {
        walk(block, None, &mut out);
    }
    out
}

fn find_visgroup(items: &mut [Item], id: u64) -> Option<&mut Block> {
    for item in items {
        let Some(block) = item.as_block_mut() else {
            continue;
        };
        if block.is_named("visgroup")
            && block.get("visgroupid").and_then(|v| v.trim().parse().ok()) == Some(id)
        {
            return Some(block);
        }
        if let Some(found) = find_visgroup(&mut block.items, id) {
            return Some(found);
        }
    }
    None
}

fn remove_visgroup(items: &mut Vec<Item>, id: u64) -> bool {
    let position = items.iter().position(|item| {
        item.as_block().is_some_and(|block| {
            block.is_named("visgroup")
                && block.get("visgroupid").and_then(|v| v.trim().parse().ok()) == Some(id)
        })
    });
    if let Some(index) = position {
        items.remove(index);
        return true;
    }
    items
        .iter_mut()
        .filter_map(Item::as_block_mut)
        .any(|block| remove_visgroup(&mut block.items, id))
}

/// Merges visgroups and returns their visgroup ids that were renumbered.
fn merge_visgroups(
    base: &Document,
    ours: &Document,
    theirs: &Document,
    out: &mut Document,
    ids: &mut IdAllocator,
    report: &mut MergeReport,
) -> HashMap<u64, u64> {
    let (b, o, t) = (
        visgroup_table(base),
        visgroup_table(ours),
        visgroup_table(theirs),
    );
    let find =
        |list: &[(u64, Block, Option<u64>)], id: u64| list.iter().find(|(v, ..)| *v == id).cloned();
    let mut renumbered = HashMap::new();
    for (id, theirs_block, parent) in &t {
        let (bo, oo) = (find(&b, *id), find(&o, *id));
        let same_as = |other: &Option<(u64, Block, Option<u64>)>| {
            other
                .as_ref()
                .is_some_and(|(_, block, p)| block.content_eq(theirs_block) && p == parent)
        };
        if same_as(&bo) || same_as(&oo) {
            continue;
        }
        let mut block = theirs_block.clone();
        match (&bo, &oo) {
            (None, Some(_)) => {
                let new_id = ids.visgroup();
                block.set("visgroupid", new_id.to_string());
                renumbered.insert(*id, new_id);
                report.renumbered.push(Renumbered {
                    object: format!("visgroup '{}'", block.get("name").unwrap_or_default()),
                    from: *id,
                    to: new_id,
                });
            }
            (Some(base_entry), Some(ours_entry)) if base_entry.1.content_eq(&ours_entry.1) => {
                if let Some(existing) = find_visgroup(&mut out.items, *id) {
                    for pair in block.key_values() {
                        existing.set(&pair.key, pair.value.clone());
                    }
                    report.taken += 1;
                }
                continue;
            }
            (Some(_), _) => continue,
            (None, None) => {}
        }
        let parent = parent.map(|parent| *renumbered.get(&parent).unwrap_or(&parent));
        match parent.and_then(|parent| find_visgroup(&mut out.items, parent)) {
            Some(parent) => parent.push_block(block),
            None => child_mut(&mut out.items, "visgroups", Some(1)).push_block(block),
        }
        report.taken += 1;
    }
    for (id, base_block, _) in &b {
        let (oo, to) = (find(&o, *id), find(&t, *id));
        if to.is_none() && oo.is_some_and(|(_, block, _)| block.content_eq(base_block)) {
            remove_visgroup(&mut out.items, *id);
            report.taken += 1;
        }
    }
    renumbered
}

fn merge_world_settings(
    base: &Document,
    ours: &Document,
    theirs: &Document,
    out: &mut Document,
    report: &mut MergeReport,
) {
    let (Some(b), Some(o), Some(t)) = (
        base.block("world"),
        ours.block("world"),
        theirs.block("world"),
    ) else {
        return;
    };
    let (bv, ov, tv) = (values(b), values(o), values(t));
    let Some(world) = out.block_mut("world") else {
        return;
    };
    let mut keys: Vec<(String, String)> = Vec::new();
    for (key, spelling, _) in ov.iter().chain(&tv).chain(&bv) {
        if key != "id" && !keys.iter().any(|(existing, _)| existing == key) {
            keys.push((key.clone(), spelling.clone()));
        }
    }
    for (key, spelling) in keys {
        let (bk, ok, tk) = (lookup(&bv, &key), lookup(&ov, &key), lookup(&tv, &key));
        if tk == bk || ok == tk {
            continue;
        }
        if ok == bk {
            set_values(world, &spelling, tk);
            report.taken += 1;
        } else {
            report.conflicts.push(Conflict {
                kind: ConflictKind::MapSetting,
                object: format!("map setting {spelling} (ours kept)"),
                ours_id: None,
                theirs_id: None,
            });
        }
    }
}

fn merge_other_blocks(
    base: &Document,
    ours: &Document,
    theirs: &Document,
    out: &mut Document,
    report: &mut MergeReport,
) {
    const HANDLED: [&str; 4] = ["world", "entity", "hidden", "visgroups"];
    let mut names: Vec<String> = Vec::new();
    for document in [ours, theirs, base] {
        for block in document.blocks() {
            let name = block.name.to_ascii_lowercase();
            if !HANDLED.contains(&name.as_str()) && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let of = |document: &Document, name: &str| -> Vec<Block> {
        document.blocks_named(name).cloned().collect()
    };
    for name in names {
        let (b, o, t) = (of(base, &name), of(ours, &name), of(theirs, &name));
        if lists_equal(&t, &b) || lists_equal(&o, &t) {
            continue;
        }
        if !lists_equal(&o, &b) {
            report.conflicts.push(Conflict {
                kind: ConflictKind::Block,
                object: format!("{name} block (ours kept)"),
                ours_id: None,
                theirs_id: None,
            });
            continue;
        }
        let position = out
            .items
            .iter()
            .position(|item| {
                item.as_block()
                    .is_some_and(|block| block.name.eq_ignore_ascii_case(&name))
            })
            .unwrap_or(out.items.len());
        out.items.retain(|item| {
            !item
                .as_block()
                .is_some_and(|block| block.name.eq_ignore_ascii_case(&name))
        });
        for (offset, block) in t.into_iter().enumerate() {
            out.items
                .insert((position + offset).min(out.items.len()), Item::Block(block));
        }
        report.taken += 1;
    }
}
