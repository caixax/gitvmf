//! Semantic diff of edited copies of the handcrafted fixtures.

use std::path::Path;

use gitvmf_core::config::CordonHandling;
use gitvmf_core::diff::{ChangeType, Detail, MapDiff, diff_bytes, diff_maps, render};
use gitvmf_core::normalize::NormalizeOptions;
use gitvmf_vmf::values::parse_plane_points;
use gitvmf_vmf::{Block, Document, Item, KeyValue};

fn fixture(name: &str) -> Document {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/vmf")
        .join(name);
    Document::parse(&std::fs::read(path).unwrap()).unwrap()
}

fn text(diff: &MapDiff) -> String {
    render(diff)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The block with this name and id anywhere in the items, depth first.
fn find<'a>(items: &'a mut [Item], name: &str, id: &str) -> Option<&'a mut Block> {
    for item in items {
        let Item::Block(block) = item else { continue };
        if block.is_named(name) && block.get("id") == Some(id) {
            return Some(block);
        }
        if let Some(found) = find(&mut block.items, name, id) {
            return Some(found);
        }
    }
    None
}

fn number(value: f64) -> String {
    format!("{value}")
}

/// Moves a solid like Hammer does with texture lock on: planes and texture
/// shifts change.
fn move_solid(solid: &mut Block, offset: [f64; 3]) {
    for side in solid.blocks_mut().filter(|block| block.is_named("side")) {
        let points = parse_plane_points(side.get("plane").unwrap()).unwrap();
        let moved: Vec<String> = points
            .iter()
            .map(|point| {
                format!(
                    "({} {} {})",
                    number(point.x + offset[0]),
                    number(point.y + offset[1]),
                    number(point.z + offset[2])
                )
            })
            .collect();
        side.set("plane", moved.join(" "));
        let uaxis = side.get("uaxis").unwrap().replace(" 0] ", " 16] ");
        side.set("uaxis", uaxis);
    }
}

#[test]
fn unchanged_maps_have_no_differences() {
    for name in [
        "brushes.vmf",
        "entities.vmf",
        "visgroups.vmf",
        "hammerplusplus.vmf",
    ] {
        let document = fixture(name);
        assert!(diff_maps(&document, &document).is_empty(), "{name}");
    }
}

#[test]
fn resaved_map_has_no_differences() {
    let original = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/vmf/entities.vmf"),
    )
    .unwrap();
    let resaved = String::from_utf8(original.clone())
        .unwrap()
        .replace("\"mapversion\" \"12\"", "\"mapversion\" \"13\"")
        .replace("[-512 -384 256]", "[0 0 0]")
        .replace("\"active\" \"0\"", "\"active\" \"1\"");
    let options = NormalizeOptions {
        cordons: CordonHandling::Local,
    };
    assert!(
        diff_bytes(&original, resaved.as_bytes(), options)
            .unwrap()
            .is_empty()
    );
    // With saved cordons, toggling the cordon is a real change.
    let saved = NormalizeOptions {
        cordons: CordonHandling::Saved,
    };
    let diff = diff_bytes(&original, resaved.as_bytes(), saved).unwrap();
    assert_eq!(diff.other, ["cordon"]);
}

#[test]
fn renumbered_sides_are_not_changes() {
    let old = fixture("brushes.vmf");
    let mut new = old.clone();
    let solid = find(&mut new.items, "solid", "2").unwrap();
    for (index, side) in solid
        .blocks_mut()
        .filter(|block| block.is_named("side"))
        .enumerate()
    {
        side.set("id", (500 + index).to_string());
    }
    // Hammer also rewrites the side order sometimes.
    let sides: Vec<Item> = solid
        .items
        .iter()
        .filter(|item| item.as_block().is_some_and(|block| block.is_named("side")))
        .cloned()
        .collect();
    solid
        .items
        .retain(|item| !item.as_block().is_some_and(|block| block.is_named("side")));
    for side in sides.into_iter().rev() {
        solid.items.insert(1, side);
    }
    assert!(diff_maps(&old, &new).is_empty());
}

/// brushes.vmf and a copy with typical brush edits.
fn brush_scenario() -> (Document, Document) {
    let old = fixture("brushes.vmf");
    let mut new = old.clone();
    {
        let world = new.block_mut("world").unwrap();
        world.set("skyname", "sky_gitvmf_night");
    }
    move_solid(
        find(&mut new.items, "solid", "2").unwrap(),
        [64.0, 0.0, 0.0],
    );
    {
        let wedge = find(&mut new.items, "solid", "3").unwrap();
        let slope = find(&mut wedge.items, "side", "11").unwrap();
        slope.set("material", "GITVMF_TEST/GRASS");
        let bottom = find(&mut wedge.items, "side", "7").unwrap();
        bottom.set("rotation", "45");
    }
    {
        // Remove the hidden brush.
        let world = new.block_mut("world").unwrap();
        let hidden = world.block_mut("hidden").unwrap();
        hidden.items.clear();
    }
    {
        // A copy of the grouped crate, moved, with new ids.
        let mut copy = find(&mut new.items, "solid", "6").unwrap().clone();
        copy.set("id", "30");
        for (index, side) in copy
            .blocks_mut()
            .filter(|block| block.is_named("side"))
            .enumerate()
        {
            side.set("id", (100 + index).to_string());
        }
        move_solid(&mut copy, [0.0, 256.0, 0.0]);
        let editor = copy.block_mut("editor").unwrap();
        editor.remove_key("groupid");
        new.block_mut("world").unwrap().push_block(copy);
    }
    {
        let crate_solid = find(&mut new.items, "solid", "6").unwrap();
        let editor = crate_solid.block_mut("editor").unwrap();
        editor.set("color", "255 0 0");
        editor.set("visgroupshown", "0");
        // Make it taller: reshaped, not moved.
        let top = find(&mut crate_solid.items, "side", "18").unwrap();
        top.set("plane", "(-128 192 96) (-64 192 96) (-64 128 96)");
    }

    (old, new)
}

#[test]
fn brush_edits_are_described() {
    let (old, new) = brush_scenario();
    let diff = diff_maps(&old, &new);
    insta::assert_snapshot!("brush_edits", text(&diff));
    insta::assert_json_snapshot!("brush_edits_json", diff);
    assert_eq!(
        diff.summary().to_string(),
        "1 solid added, 1 solid removed, 3 solids changed, map settings changed"
    );
}

/// entities.vmf and a copy with typical entity edits.
fn entity_scenario() -> (Document, Document) {
    let old = fixture("entities.vmf");
    let mut new = old.clone();
    {
        let door = find(&mut new.items, "entity", "6").unwrap();
        door.set("speed", "150");
        door.block_mut("connections")
            .unwrap()
            .push_key_value("OnClose", "relay_alarm,Trigger,,0,1");
        let door_solid = find(&mut door.items, "solid", "7").unwrap();
        let front = find(&mut door_solid.items, "side", "12").unwrap();
        front.set("material", "GITVMF_TEST/METAL_DOOR_DAMAGED");
    }
    {
        // Move the whole button: origin and brush.
        let button = find(&mut new.items, "entity", "4").unwrap();
        button.set("origin", "200 -8 80");
        move_solid(
            find(&mut button.items, "solid", "5").unwrap(),
            [0.0, 0.0, 16.0],
        );
    }
    {
        let light = find(&mut new.items, "entity", "3").unwrap();
        light.set("origin", "-32 0 192");
        light.set("_light", "255 200 150 400");
        light.remove_key("_lightscaleHDR");
    }
    {
        let relay = find(&mut new.items, "entity", "8").unwrap();
        let connections = relay.block_mut("connections").unwrap();
        connections.items.remove(0);
    }
    new.items.retain(|item| {
        !item
            .as_block()
            .is_some_and(|block| block.is_named("entity") && block.get("id") == Some("10"))
    });
    {
        let mut marker = Block::new("entity");
        marker.items.push(KeyValue::new("id", "20").into());
        marker.push_key_value("classname", "info_target");
        marker.push_key_value("targetname", "spawn_marker");
        marker.push_key_value("origin", "0 64 0");
        new.push_block(marker);
    }

    (old, new)
}

#[test]
fn entity_edits_are_described() {
    let (old, new) = entity_scenario();
    let diff = diff_maps(&old, &new);
    insta::assert_snapshot!("entity_edits", text(&diff));
    insta::assert_json_snapshot!("entity_edits_json", diff);

    // The button moved as a whole: one move on the entity, none per solid.
    let button = diff.objects.iter().find(|object| object.id == 4).unwrap();
    assert_eq!(button.change, ChangeType::Modified);
    assert!(matches!(button.details.as_slice(), [Detail::Moved { .. }]));
    assert!(!diff.objects.iter().any(|object| object.id == 5));
}

#[test]
fn visgroup_edits_are_described() {
    let old = fixture("visgroups.vmf");
    let mut new = old.clone();
    {
        let visgroups = new.block_mut("visgroups").unwrap();
        let gameplay = visgroups.blocks_mut().next().unwrap();
        let doors = gameplay.blocks_mut().next().unwrap();
        doors.set("name", "Door frames");
        let mut lights = Block::new("visgroup");
        lights.push_key_value("name", "Lights");
        lights.push_key_value("visgroupid", "9");
        lights.push_key_value("color", "255 255 0");
        visgroups.push_block(lights);
    }
    {
        let solid = find(&mut new.items, "solid", "2").unwrap();
        let editor = solid.block_mut("editor").unwrap();
        editor.remove_key("visgroupid");
        editor.push_key_value("visgroupid", "2");
        editor.push_key_value("visgroupid", "9");
    }
    let diff = diff_maps(&old, &new);
    insta::assert_snapshot!("visgroup_edits", text(&diff));
}

/// Ids of the objects in a visgroup of a visual diff map.
fn members(document: &Document, visgroup: &str) -> Vec<String> {
    let id = document
        .all_visgroups()
        .into_iter()
        .find(|group| group.name() == Ok(visgroup))
        .and_then(|group| group.id().ok())
        .unwrap()
        .to_string();
    let mut found = Vec::new();
    fn walk(items: &[Item], id: &str, found: &mut Vec<String>) {
        for block in items.iter().filter_map(Item::as_block) {
            let member = block
                .block("editor")
                .is_some_and(|editor| editor.get_all("visgroupid").any(|value| value == id));
            if member && (block.is_named("solid") || block.is_named("entity")) {
                found.push(format!("{} {}", block.name, block.get("id").unwrap_or("?")));
            }
            walk(&block.items, id, found);
        }
    }
    walk(&document.items, &id, &mut found);
    found
}

#[test]
fn visual_diff_groups_changes_in_visgroups() {
    use gitvmf_core::diff::visual::visual_diff;

    let (old, new) = brush_scenario();
    let diff = diff_maps(&old, &new);
    let visual = visual_diff(&old, &new, &diff);
    // The visual map is a valid map that round-trips.
    let reparsed = Document::parse(&visual.to_bytes().unwrap()).unwrap();
    assert_eq!(reparsed.id_problems(), []);
    assert_eq!(members(&reparsed, "gitvmf_added"), ["solid 30"]);
    assert_eq!(
        members(&reparsed, "gitvmf_modified"),
        ["solid 2", "solid 3", "solid 6"]
    );
    assert_eq!(members(&reparsed, "gitvmf_removed"), ["solid 4"]);

    let (old, new) = entity_scenario();
    let diff = diff_maps(&old, &new);
    let visual = visual_diff(&old, &new, &diff);
    let reparsed = Document::parse(&visual.to_bytes().unwrap()).unwrap();
    assert_eq!(reparsed.id_problems(), []);
    assert_eq!(members(&reparsed, "gitvmf_added"), ["entity 20"]);
    assert_eq!(
        members(&reparsed, "gitvmf_modified"),
        ["entity 3", "entity 4", "entity 6", "solid 7", "entity 8"]
    );
    assert_eq!(members(&reparsed, "gitvmf_removed"), ["entity 10"]);
}

#[test]
fn removed_objects_get_free_ids_when_theirs_are_taken() {
    use gitvmf_core::diff::visual::visual_diff;

    let old = fixture("brushes.vmf");
    let mut new = old.clone();
    // Remove solid 3 and reuse its side ids for a new brush.
    let world = new.block_mut("world").unwrap();
    world.items.retain(|item| {
        !item
            .as_block()
            .is_some_and(|block| block.get("id") == Some("3"))
    });
    let mut replacement = find(&mut new.items, "solid", "6").unwrap().clone();
    replacement.set("id", "40");
    for (side, id) in replacement
        .blocks_mut()
        .filter(|block| block.is_named("side"))
        .zip([7, 8, 9, 10, 11, 99])
    {
        side.set("id", id.to_string());
    }
    move_solid(&mut replacement, [512.0, 0.0, 0.0]);
    new.block_mut("world").unwrap().push_block(replacement);

    let diff = diff_maps(&old, &new);
    let visual = visual_diff(&old, &new, &diff);
    assert_eq!(visual.id_problems(), []);
    assert_eq!(members(&visual, "gitvmf_removed"), ["solid 3"]);
    // The old wedge keeps its free id but its side ids are taken.
    let wedge = visual.solids().find(|solid| solid.id() == Ok(3)).unwrap();
    let side_ids: Vec<u64> = wedge.sides().map(|side| side.id().unwrap()).collect();
    assert_eq!(side_ids.len(), 5);
    assert!(
        side_ids.iter().all(|id| !(7..=11).contains(id)),
        "{side_ids:?}"
    );
}
