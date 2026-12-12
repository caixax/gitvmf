//! Object by object comparison: solids, sides, entities, groups.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use gitvmf_vmf::values::parse_texture_axis;
use gitvmf_vmf::{
    Aabb, Block, Connection, Document, Editor, Entity, Item, ON_EPSILON, Side, Solid, Vec3,
};

use super::{
    Bounds, ChangeType, ConnectionInfo, Detail, KeyChange, ObjectChange, ObjectKind, VisgroupNames,
};

/// Side keys compared one by one; anything else on a side is compared as a
/// whole.
const SIDE_KEYS: [&str; 9] = [
    "id",
    "plane",
    "material",
    "uaxis",
    "vaxis",
    "rotation",
    "lightmapscale",
    "smoothing_groups",
    "dispinfo",
];

/// Side data derived from the planes (Hammer++ stores exact vertices),
/// never compared on its own.
const DERIVED_SIDE_DATA: [&str; 1] = ["vertices_plus"];

/// Editor keys that only record what is shown in Hammer.
const EDITOR_VIEW_KEYS: [&str; 3] = ["visgroupshown", "visgroupautoshown", "logicalpos"];

fn offset_array(offset: Vec3) -> [f64; 3] {
    [offset.x, offset.y, offset.z]
}

fn same_offset(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(&b).all(|(a, b)| (a - b).abs() < ON_EPSILON)
}

fn by_id<T: Copy>(items: &[T], id: impl Fn(&T) -> Option<u64>) -> HashMap<u64, T> {
    items
        .iter()
        .filter_map(|item| Some((id(item)?, *item)))
        .collect()
}

/// Compares two lists of solids, appending changes to `out`.
pub(super) fn diff_solids(
    old: &[Solid<'_>],
    new: &[Solid<'_>],
    entity: Option<u64>,
    names: &VisgroupNames,
    out: &mut Vec<ObjectChange>,
) {
    let old_by_id = by_id(old, |solid| solid.id().ok());
    let mut seen = HashSet::new();
    for solid in new {
        let Ok(id) = solid.id() else { continue };
        seen.insert(id);
        match old_by_id.get(&id) {
            Some(previous) => {
                if previous.is_hidden() == solid.is_hidden()
                    && previous.block().content_eq(solid.block())
                {
                    continue;
                }
                let (details, bounds) = solid_details(*previous, *solid, names);
                if !details.is_empty() {
                    out.push(solid_change(
                        id,
                        ChangeType::Modified,
                        entity,
                        bounds,
                        details,
                    ));
                }
            }
            None => out.push(solid_change(
                id,
                ChangeType::Added,
                entity,
                bounds_of(*solid),
                Vec::new(),
            )),
        }
    }
    for solid in old {
        if let Ok(id) = solid.id()
            && !seen.contains(&id)
        {
            out.push(solid_change(
                id,
                ChangeType::Removed,
                entity,
                bounds_of(*solid),
                Vec::new(),
            ));
        }
    }
}

fn solid_change(
    id: u64,
    change: ChangeType,
    entity: Option<u64>,
    bounds: Option<Aabb>,
    details: Vec<Detail>,
) -> ObjectChange {
    ObjectChange {
        kind: ObjectKind::Solid,
        id,
        change,
        classname: None,
        targetname: None,
        entity,
        bounds: bounds.map(Bounds::from),
        origin: None,
        details,
    }
}

fn bounds_of(solid: Solid<'_>) -> Option<Aabb> {
    solid.geometry().ok().map(|geometry| geometry.aabb)
}

/// Whether two point sets are the same after moving the first by `offset`.
fn same_points(old: &[Vec3], new: &[Vec3], offset: Vec3) -> bool {
    old.len() == new.len()
        && old.iter().all(|point| {
            let moved = *point + offset;
            new.iter().any(|other| other.distance(moved) < ON_EPSILON)
        })
}

fn plane_texts<'a>(sides: &[Side<'a>]) -> Vec<&'a str> {
    let mut texts: Vec<&str> = sides
        .iter()
        .map(|side| side.block().get("plane").unwrap_or_default())
        .collect();
    texts.sort_unstable();
    texts
}

/// How a solid changed, and its new bounds.
fn solid_details(
    old: Solid<'_>,
    new: Solid<'_>,
    names: &VisgroupNames,
) -> (Vec<Detail>, Option<Aabb>) {
    let mut details = Vec::new();
    if old.is_hidden() != new.is_hidden() {
        details.push(Detail::Hidden {
            hidden: new.is_hidden(),
        });
    }
    let old_sides: Vec<Side<'_>> = old.sides().collect();
    let new_sides: Vec<Side<'_>> = new.sides().collect();

    let mut offset = None;
    let bounds;
    if plane_texts(&old_sides) == plane_texts(&new_sides) {
        bounds = bounds_of(new);
    } else {
        match (old.geometry(), new.geometry()) {
            (Ok(before), Ok(after)) => {
                bounds = Some(after.aabb);
                if !same_points(&before.vertices, &after.vertices, Vec3::ZERO) {
                    let moved_by = after.aabb.min - before.aabb.min;
                    if same_points(&before.vertices, &after.vertices, moved_by) {
                        offset = Some(moved_by);
                        details.push(Detail::Moved {
                            offset: offset_array(moved_by),
                        });
                    } else {
                        details.push(Detail::Reshaped {
                            old: Some(before.aabb.into()),
                            new: Some(after.aabb.into()),
                        });
                    }
                }
            }
            (before, after) => {
                bounds = after.as_ref().ok().map(|geometry| geometry.aabb);
                details.push(Detail::Reshaped {
                    old: before.ok().map(|geometry| geometry.aabb.into()),
                    new: after.ok().map(|geometry| geometry.aabb.into()),
                });
            }
        }
    }

    side_details(&old_sides, &new_sides, offset, &mut details);
    editor_details(old.editor(), new.editor(), names, &mut details);
    if other_items_differ(old.block(), new.block(), &["id", "side", "editor"]) {
        details.push(Detail::Other {
            what: "other brush data changed".into(),
        });
    }
    (details, bounds)
}

fn same_plane(old: Side<'_>, new: Side<'_>, offset: Vec3) -> bool {
    match (old.plane(), new.plane()) {
        (Ok(a), Ok(b)) => {
            a.normal.distance(b.normal) < 1e-6
                && (a.dist + a.normal.dot(offset) - b.dist).abs() < ON_EPSILON
        }
        _ => old.block().get("plane") == new.block().get("plane"),
    }
}

/// Pairs old and new sides: by id first, then by plane, so sides Hammer
/// gave new ids (after vertex editing or clipping) still match.
fn match_sides<'a>(old: &[Side<'a>], new: &[Side<'a>], offset: Vec3) -> Vec<(Side<'a>, Side<'a>)> {
    let mut used = vec![false; old.len()];
    let index_by_id: HashMap<u64, usize> = old
        .iter()
        .enumerate()
        .filter_map(|(index, side)| Some((side.id().ok()?, index)))
        .collect();
    let mut pairs = Vec::new();
    let mut unmatched = Vec::new();
    for side in new {
        match side.id().ok().and_then(|id| index_by_id.get(&id)) {
            Some(&index) if !used[index] => {
                used[index] = true;
                pairs.push((old[index], *side));
            }
            _ => unmatched.push(*side),
        }
    }
    for side in unmatched {
        if let Some(index) =
            (0..old.len()).find(|&index| !used[index] && same_plane(old[index], side, offset))
        {
            used[index] = true;
            pairs.push((old[index], side));
        }
    }
    pairs
}

fn axis_equal(old: Option<&str>, new: Option<&str>, ignore_shift: bool) -> bool {
    match (
        old.and_then(parse_texture_axis),
        new.and_then(parse_texture_axis),
    ) {
        (Some(a), Some(b)) => {
            a.axis.distance(b.axis) < 1e-6
                && (a.scale - b.scale).abs() < 1e-9
                && (ignore_shift || (a.shift - b.shift).abs() < 1e-6)
        }
        _ => old == new,
    }
}

fn side_details(
    old: &[Side<'_>],
    new: &[Side<'_>],
    offset: Option<Vec3>,
    details: &mut Vec<Detail>,
) {
    let moved = offset.is_some();
    let mut materials: BTreeMap<(String, String), Vec<u64>> = BTreeMap::new();
    let mut alignment = Vec::new();
    let mut displacement = Vec::new();
    let mut other = false;
    for (before, after) in match_sides(old, new, offset.unwrap_or(Vec3::ZERO)) {
        let side_id = after.id().unwrap_or_default();
        let (old_material, new_material) = (
            before.block().get("material").unwrap_or_default(),
            after.block().get("material").unwrap_or_default(),
        );
        if !old_material.eq_ignore_ascii_case(new_material) {
            materials
                .entry((old_material.to_owned(), new_material.to_owned()))
                .or_default()
                .push(side_id);
        }
        let aligned = axis_equal(
            before.block().get("uaxis"),
            after.block().get("uaxis"),
            moved,
        ) && axis_equal(
            before.block().get("vaxis"),
            after.block().get("vaxis"),
            moved,
        ) && ["rotation", "lightmapscale", "smoothing_groups"]
            .iter()
            .all(|key| before.block().get(key) == after.block().get(key));
        if !aligned {
            alignment.push(side_id);
        }
        let ignored: &[&str] = if moved { &["startposition"] } else { &[] };
        let same_displacement = match (
            before.block().block("dispinfo"),
            after.block().block("dispinfo"),
        ) {
            (None, None) => true,
            (Some(a), Some(b)) => blocks_equal_except(a, b, ignored),
            _ => false,
        };
        if !same_displacement {
            displacement.push(side_id);
        }
        let skipped: Vec<&str> = SIDE_KEYS
            .iter()
            .chain(&DERIVED_SIDE_DATA)
            .copied()
            .collect();
        if other_items_differ(before.block(), after.block(), &skipped) {
            other = true;
        }
    }
    for ((old, new), sides) in materials {
        details.push(Detail::Material { sides, old, new });
    }
    if !alignment.is_empty() {
        details.push(Detail::TextureAlignment { sides: alignment });
    }
    if !displacement.is_empty() {
        details.push(Detail::Displacement {
            sides: displacement,
        });
    }
    if other {
        details.push(Detail::Other {
            what: "other side data changed".into(),
        });
    }
}

/// Whether two blocks are equal when the given keys are ignored at the top
/// level of the blocks.
fn blocks_equal_except(a: &Block, b: &Block, ignored: &[&str]) -> bool {
    let keep = |item: &&Item| match item {
        Item::KeyValue(pair) => !ignored.iter().any(|key| pair.is_key(key)),
        Item::Block(_) => true,
    };
    let a: Vec<&Item> = a.items.iter().filter(keep).collect();
    let b: Vec<&Item> = b.items.iter().filter(keep).collect();
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.content_eq(b))
}

/// Whether the items of two blocks differ, leaving out keys and blocks with
/// the given names.
fn other_items_differ(a: &Block, b: &Block, skipped: &[&str]) -> bool {
    let keep = |item: &&Item| {
        let name = match item {
            Item::KeyValue(pair) => &pair.key,
            Item::Block(block) => &block.name,
        };
        !skipped.iter().any(|skip| name.eq_ignore_ascii_case(skip))
    };
    let a: Vec<&Item> = a.items.iter().filter(keep).collect();
    let b: Vec<&Item> = b.items.iter().filter(keep).collect();
    a.len() != b.len() || a.iter().zip(&b).any(|(a, b)| !a.content_eq(b))
}

fn editor_details(
    old: Option<Editor<'_>>,
    new: Option<Editor<'_>>,
    names: &VisgroupNames,
    details: &mut Vec<Detail>,
) {
    let visgroups = |editor: Option<Editor<'_>>| -> BTreeSet<u64> {
        editor
            .and_then(|editor| editor.visgroup_ids().ok())
            .unwrap_or_default()
            .into_iter()
            .collect()
    };
    let (old_visgroups, new_visgroups) = (visgroups(old), visgroups(new));
    if old_visgroups != new_visgroups {
        details.push(Detail::Visgroups {
            added: new_visgroups
                .difference(&old_visgroups)
                .map(|id| names.reference(*id))
                .collect(),
            removed: old_visgroups
                .difference(&new_visgroups)
                .map(|id| names.reference(*id))
                .collect(),
        });
    }
    let group =
        |editor: Option<Editor<'_>>| editor.and_then(|editor| editor.group_id().ok().flatten());
    if group(old) != group(new) {
        details.push(Detail::Group {
            old: group(old),
            new: group(new),
        });
    }
    let value = |editor: Option<Editor<'_>>, key: &str| {
        editor.and_then(|editor| editor.block().get(key).map(str::to_owned))
    };
    if value(old, "color") != value(new, "color") {
        details.push(Detail::Color {
            old: value(old, "color"),
            new: value(new, "color"),
        });
    }
    if value(old, "comments") != value(new, "comments") {
        details.push(Detail::Comments {
            old: value(old, "comments"),
            new: value(new, "comments"),
        });
    }
    let handled = ["color", "visgroupid", "groupid", "comments"];
    let skipped: Vec<&str> = handled.iter().chain(&EDITOR_VIEW_KEYS).copied().collect();
    let other = match (old, new) {
        (Some(a), Some(b)) => other_items_differ(a.block(), b.block(), &skipped),
        (None, None) => false,
        (Some(only), None) | (None, Some(only)) => {
            other_items_differ(only.block(), &Block::new("editor"), &skipped)
        }
    };
    if other {
        details.push(Detail::Other {
            what: "other editor data changed".into(),
        });
    }
}

/// Keyvalues that differ between two blocks, comparing keys without regard
/// to ASCII case and keeping repeated keys. New keys come in the order of
/// the new block, removed ones after them.
pub(super) fn key_changes(old: &Block, new: &Block, skipped: &[&str]) -> Vec<KeyChange> {
    let mut order: Vec<String> = Vec::new();
    let mut spelling: HashMap<String, String> = HashMap::new();
    let mut values: HashMap<String, (Vec<&str>, Vec<&str>)> = HashMap::new();
    for (block, is_new) in [(new, true), (old, false)] {
        for pair in block.key_values() {
            if skipped.iter().any(|skip| pair.is_key(skip)) {
                continue;
            }
            let key = pair.key.to_ascii_lowercase();
            if !values.contains_key(&key) {
                order.push(key.clone());
                spelling.insert(key.clone(), pair.key.clone());
            }
            let entry = values.entry(key).or_default();
            if is_new {
                entry.1.push(&pair.value);
            } else {
                entry.0.push(&pair.value);
            }
        }
    }
    order
        .into_iter()
        .filter_map(|key| {
            let (old_values, new_values) = &values[&key];
            (old_values != new_values).then(|| KeyChange {
                key: spelling[&key].clone(),
                old: (!old_values.is_empty()).then(|| old_values.join(", ")),
                new: (!new_values.is_empty()).then(|| new_values.join(", ")),
            })
        })
        .collect()
}

fn connection_info(output: &str, value: &str) -> ConnectionInfo {
    match Connection::parse(output, value) {
        Ok(connection) => ConnectionInfo {
            output: connection.output.to_owned(),
            target: connection.target.to_owned(),
            input: connection.input.to_owned(),
            parameter: connection.parameter.to_owned(),
            delay: connection.delay.to_owned(),
            times: connection.times.to_owned(),
        },
        Err(_) => ConnectionInfo {
            output: output.to_owned(),
            target: value.to_owned(),
            input: String::new(),
            parameter: String::new(),
            delay: String::new(),
            times: String::new(),
        },
    }
}

fn connections<'a>(entity: Entity<'a>) -> Vec<(&'a str, &'a str)> {
    entity
        .block()
        .blocks_named("connections")
        .flat_map(Block::key_values)
        .map(|pair| (pair.key.as_str(), pair.value.as_str()))
        .collect()
}

/// Items of `a` that are not in `b`, counting repeats, in the order of `a`.
fn missing_from<'a>(a: &[(&'a str, &'a str)], b: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    let mut remaining = b.to_vec();
    a.iter()
        .filter(
            |item| match remaining.iter().position(|other| other == *item) {
                Some(index) => {
                    remaining.remove(index);
                    false
                }
                None => true,
            },
        )
        .copied()
        .collect()
}

fn entity_details(old: Entity<'_>, new: Entity<'_>, names: &VisgroupNames) -> Vec<Detail> {
    let mut details = Vec::new();
    if old.is_hidden() != new.is_hidden() {
        details.push(Detail::Hidden {
            hidden: new.is_hidden(),
        });
    }
    match (old.origin(), new.origin()) {
        (Ok(Some(before)), Ok(Some(after))) => {
            if before.distance(after) >= ON_EPSILON {
                details.push(Detail::Moved {
                    offset: offset_array(after - before),
                });
            }
        }
        _ => {
            let (before, after) = (old.get("origin"), new.get("origin"));
            if before != after {
                details.push(Detail::KeyValue {
                    key: "origin".into(),
                    old: before.map(str::to_owned),
                    new: after.map(str::to_owned),
                });
            }
        }
    }
    for change in key_changes(old.block(), new.block(), &["id", "origin"]) {
        details.push(Detail::KeyValue {
            key: change.key,
            old: change.old,
            new: change.new,
        });
    }
    let (old_connections, new_connections) = (connections(old), connections(new));
    for (output, value) in missing_from(&old_connections, &new_connections) {
        details.push(Detail::ConnectionRemoved {
            connection: connection_info(output, value),
        });
    }
    for (output, value) in missing_from(&new_connections, &old_connections) {
        details.push(Detail::ConnectionAdded {
            connection: connection_info(output, value),
        });
    }
    editor_details(old.editor(), new.editor(), names, &mut details);
    let handled = ["connections", "solid", "hidden", "editor"];
    let blocks_only = |block: &Block| -> Vec<Item> {
        block
            .blocks()
            .filter(|child| !handled.iter().any(|name| child.is_named(name)))
            .map(|child| Item::Block(child.clone()))
            .collect()
    };
    let (old_blocks, new_blocks) = (blocks_only(old.block()), blocks_only(new.block()));
    if old_blocks.len() != new_blocks.len()
        || old_blocks
            .iter()
            .zip(&new_blocks)
            .any(|(a, b)| !a.content_eq(b))
    {
        details.push(Detail::Other {
            what: "other entity data changed".into(),
        });
    }
    details
}

fn entity_change(
    entity: Entity<'_>,
    id: u64,
    change: ChangeType,
    details: Vec<Detail>,
) -> ObjectChange {
    let bounds = entity
        .solids()
        .filter_map(bounds_of)
        .reduce(Aabb::union)
        .map(Bounds::from);
    let origin = match bounds {
        Some(_) => None,
        None => entity.origin().ok().flatten().map(offset_array),
    };
    ObjectChange {
        kind: ObjectKind::Entity,
        id,
        change,
        classname: entity.classname().map(str::to_owned),
        targetname: entity.targetname().map(str::to_owned),
        entity: None,
        bounds,
        origin,
        details,
    }
}

/// Compares two lists of entities, with their solids.
pub(super) fn diff_entities(
    old: &[Entity<'_>],
    new: &[Entity<'_>],
    names: &VisgroupNames,
    out: &mut Vec<ObjectChange>,
) {
    let old_by_id = by_id(old, |entity| entity.id().ok());
    let mut seen = HashSet::new();
    for entity in new {
        let Ok(id) = entity.id() else { continue };
        seen.insert(id);
        let Some(previous) = old_by_id.get(&id) else {
            out.push(entity_change(*entity, id, ChangeType::Added, Vec::new()));
            continue;
        };
        if previous.is_hidden() == entity.is_hidden() && previous.block().content_eq(entity.block())
        {
            continue;
        }
        let mut details = entity_details(*previous, *entity, names);
        let mut solid_changes = Vec::new();
        let old_solids: Vec<Solid<'_>> = previous.solids().collect();
        let new_solids: Vec<Solid<'_>> = entity.solids().collect();
        diff_solids(
            &old_solids,
            &new_solids,
            Some(id),
            names,
            &mut solid_changes,
        );
        collapse_moves(
            &mut details,
            &mut solid_changes,
            entity.get("origin").is_some(),
        );
        if details.is_empty() && solid_changes.is_empty() {
            continue;
        }
        out.push(entity_change(*entity, id, ChangeType::Modified, details));
        out.extend(solid_changes);
    }
    for entity in old {
        if let Ok(id) = entity.id()
            && !seen.contains(&id)
        {
            out.push(entity_change(*entity, id, ChangeType::Removed, Vec::new()));
        }
    }
}

/// When a brush entity moved as a whole, report the move once on the
/// entity instead of once per solid.
fn collapse_moves(details: &mut Vec<Detail>, solids: &mut Vec<ObjectChange>, has_origin: bool) {
    let moves: Vec<Option<[f64; 3]>> = solids
        .iter()
        .map(|change| match (change.change, change.details.as_slice()) {
            (ChangeType::Modified, [Detail::Moved { offset }]) => Some(*offset),
            _ => None,
        })
        .collect();
    let Some(Some(first)) = moves.first().copied() else {
        return;
    };
    if !moves
        .iter()
        .all(|offset| offset.is_some_and(|offset| same_offset(offset, first)))
    {
        return;
    }
    let entity_move = details.iter().find_map(|detail| match detail {
        Detail::Moved { offset } => Some(*offset),
        _ => None,
    });
    match entity_move {
        Some(offset) if same_offset(offset, first) => solids.clear(),
        None if !has_origin => {
            solids.clear();
            details.insert(0, Detail::Moved { offset: first });
        }
        _ => {}
    }
}

/// Compares the Hammer groups of the world.
pub(super) fn diff_groups(
    old: &Document,
    new: &Document,
    names: &VisgroupNames,
    out: &mut Vec<ObjectChange>,
) {
    type GroupEntry<'a> = (u64, Option<Editor<'a>>, &'a Block);
    fn groups(document: &Document) -> Vec<GroupEntry<'_>> {
        document
            .world()
            .map(|world| {
                world
                    .groups()
                    .filter_map(|group| Some((group.id().ok()?, group.editor(), group.block())))
                    .collect()
            })
            .unwrap_or_default()
    }
    let (old_groups, new_groups) = (groups(old), groups(new));
    let change = |id: u64, change: ChangeType, details: Vec<Detail>| ObjectChange {
        kind: ObjectKind::Group,
        id,
        change,
        classname: None,
        targetname: None,
        entity: None,
        bounds: None,
        origin: None,
        details,
    };
    for (id, editor, block) in &new_groups {
        match old_groups.iter().find(|(old_id, ..)| old_id == id) {
            None => out.push(change(*id, ChangeType::Added, Vec::new())),
            Some((_, old_editor, old_block)) => {
                if old_block.content_eq(block) {
                    continue;
                }
                let mut details = Vec::new();
                editor_details(*old_editor, *editor, names, &mut details);
                if !details.is_empty() {
                    out.push(change(*id, ChangeType::Modified, details));
                }
            }
        }
    }
    for (id, ..) in &old_groups {
        if !new_groups.iter().any(|(new_id, ..)| new_id == id) {
            out.push(change(*id, ChangeType::Removed, Vec::new()));
        }
    }
}
