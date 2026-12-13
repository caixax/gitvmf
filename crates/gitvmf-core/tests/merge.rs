//! Three-way merges of edited copies of the handcrafted fixtures.

use std::path::Path;

use gitvmf_core::diff::diff_maps;
use gitvmf_core::merge::{CONFLICT_OURS, CONFLICT_THEIRS, ConflictKind, merge_maps};
use gitvmf_vmf::{Block, Document, Item};
use proptest::prelude::*;

fn fixture(name: &str) -> Document {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/vmf")
        .join(name);
    Document::parse(&std::fs::read(path).unwrap()).unwrap()
}

fn entity_mut<'a>(document: &'a mut Document, id: &str) -> &'a mut Block {
    fn find<'a>(items: &'a mut [Item], id: &str) -> Option<&'a mut Block> {
        for item in items {
            let Item::Block(block) = item else { continue };
            if block.is_named("entity") && block.get("id") == Some(id) {
                return Some(block);
            }
            if block.is_named("hidden")
                && let Some(found) = find(&mut block.items, id)
            {
                return Some(found);
            }
        }
        None
    }
    find(&mut document.items, id).unwrap()
}

fn entity(id: &str, class: &str, name: &str) -> Block {
    let mut block = Block::new("entity");
    block.push_key_value("id", id);
    block.push_key_value("classname", class);
    block.push_key_value("targetname", name);
    block.push_key_value("origin", "0 0 0");
    block
}

fn remove_entity(document: &mut Document, id: &str) {
    document.items.retain(|item| {
        !item
            .as_block()
            .is_some_and(|b| b.is_named("entity") && b.get("id") == Some(id))
    });
}

/// Ids of objects in a visgroup of a merged map.
fn members(document: &Document, visgroup: &str) -> Vec<u64> {
    let Some(id) = document
        .all_visgroups()
        .into_iter()
        .find(|group| group.name() == Ok(visgroup))
        .and_then(|group| group.id().ok())
    else {
        return Vec::new();
    };
    let mut found: Vec<u64> = document
        .entities()
        .filter(|entity| {
            entity
                .editor()
                .is_some_and(|editor| editor.visgroup_ids() == Ok(vec![id]))
        })
        .filter_map(|entity| entity.id().ok())
        .collect();
    found.extend(
        document
            .solids()
            .filter(|solid| {
                solid
                    .editor()
                    .is_some_and(|e| e.visgroup_ids().is_ok_and(|ids| ids.contains(&id)))
            })
            .filter_map(|solid| solid.id().ok()),
    );
    found
}

fn assert_valid(document: &Document) {
    let reparsed = Document::parse(&document.to_bytes().unwrap()).unwrap();
    assert_eq!(reparsed.id_problems(), []);
}

#[test]
fn changes_on_one_side_are_taken() {
    let base = fixture("entities.vmf");
    let mut theirs = base.clone();
    entity_mut(&mut theirs, "6").set("speed", "150");
    remove_entity(&mut theirs, "10");
    theirs.push_block(entity("20", "info_target", "spawn_marker"));
    let (merged, report) = merge_maps(&base, &base, &theirs);
    assert!(report.is_clean());
    assert!(diff_maps(&merged, &theirs).is_empty());
    let (merged, report) = merge_maps(&base, &theirs, &base);
    assert!(report.is_clean());
    assert!(merged.content_eq(&theirs));
}

#[test]
fn different_keys_of_one_entity_are_merged() {
    let base = fixture("entities.vmf");
    let mut ours = base.clone();
    entity_mut(&mut ours, "6").set("speed", "150");
    entity_mut(&mut ours, "3").set("_light", "255 0 0 200");
    let mut theirs = base.clone();
    entity_mut(&mut theirs, "6").set("wait", "4");
    entity_mut(&mut theirs, "6")
        .block_mut("connections")
        .unwrap()
        .push_key_value("OnClose", "relay_alarm,Trigger,,0,1");
    let (merged, report) = merge_maps(&base, &ours, &theirs);
    assert!(report.is_clean(), "{report:?}");
    let door = merged.entities().find(|e| e.id() == Ok(6)).unwrap();
    assert_eq!(door.get("speed"), Some("150"));
    assert_eq!(door.get("wait"), Some("4"));
    assert_eq!(door.connections().count(), 2);
    let light = merged.entities().find(|e| e.id() == Ok(3)).unwrap();
    assert_eq!(light.get("_light"), Some("255 0 0 200"));
    assert_valid(&merged);
}

#[test]
fn the_same_key_changed_twice_is_a_conflict_kept_in_visgroups() {
    let base = fixture("entities.vmf");
    let mut ours = base.clone();
    entity_mut(&mut ours, "6").set("speed", "150");
    let mut theirs = base.clone();
    entity_mut(&mut theirs, "6").set("speed", "200");
    let (merged, report) = merge_maps(&base, &ours, &theirs);
    assert_eq!(report.conflicts.len(), 1);
    let conflict = &report.conflicts[0];
    assert_eq!(conflict.kind, ConflictKind::BothChanged);
    assert_eq!(conflict.object, "entity 6 func_door 'door_main'");
    let theirs_id = conflict.theirs_id.unwrap();
    assert_eq!(members(&merged, CONFLICT_OURS), [6]);
    assert_eq!(members(&merged, CONFLICT_THEIRS), [theirs_id]);
    let copy = merged.entities().find(|e| e.id() == Ok(theirs_id)).unwrap();
    assert_eq!(copy.get("speed"), Some("200"));
    // The copy brings its brush with new ids.
    assert_ne!(copy.solids().next().unwrap().id(), Ok(7));
    assert_valid(&merged);
}

#[test]
fn objects_added_on_both_sides_with_one_id_are_both_kept() {
    let base = fixture("brushes.vmf");
    let mut ours = base.clone();
    let mut theirs = base.clone();
    // Both sides copy the crate (solid 6) as solid 30 with sides 100 to 105.
    let mut copy = ours
        .world()
        .unwrap()
        .solids()
        .find(|s| s.id() == Ok(6))
        .unwrap()
        .block()
        .clone();
    copy.set("id", "30");
    for (side, id) in copy.blocks_mut().filter(|b| b.is_named("side")).zip(100..) {
        side.set("id", id.to_string());
    }
    ours.block_mut("world").unwrap().push_block(copy.clone());
    copy.block_mut("side")
        .unwrap()
        .set("material", "GITVMF_TEST/OTHER");
    theirs.block_mut("world").unwrap().push_block(copy);
    // Theirs also adds an overlay on its new brush.
    let mut overlay = entity("31", "info_overlay", "");
    overlay.push_key_value("sides", "100 101");
    theirs.push_block(overlay);

    let (merged, report) = merge_maps(&base, &ours, &theirs);
    assert!(report.is_clean(), "{report:?}");
    assert_eq!(report.renumbered.len(), 1);
    let new_id = report.renumbered[0].to;
    let theirs_solid = merged.solids().find(|s| s.id() == Ok(new_id)).unwrap();
    let new_sides: Vec<String> = theirs_solid
        .sides()
        .map(|s| s.id().unwrap().to_string())
        .collect();
    let overlay = merged
        .entities()
        .find(|e| e.classname() == Some("info_overlay"))
        .unwrap();
    assert_eq!(
        overlay.get("sides").unwrap(),
        format!("{} {}", new_sides[0], new_sides[1])
    );
    assert!(merged.solids().any(|s| s.id() == Ok(30)));
    assert_valid(&merged);
}

#[test]
fn changed_here_and_deleted_there_is_a_conflict() {
    let base = fixture("entities.vmf");
    let mut ours = base.clone();
    entity_mut(&mut ours, "10").set("EndU", "2");
    let mut theirs = base.clone();
    remove_entity(&mut theirs, "10");
    let (merged, report) = merge_maps(&base, &ours, &theirs);
    assert_eq!(
        report.conflicts[0].kind,
        ConflictKind::ChangedHereDeletedThere
    );
    assert_eq!(members(&merged, CONFLICT_OURS), [10]);

    let (merged, report) = merge_maps(&base, &theirs, &ours);
    assert_eq!(
        report.conflicts[0].kind,
        ConflictKind::DeletedHereChangedThere
    );
    assert_eq!(members(&merged, CONFLICT_THEIRS), [10]);
    assert_valid(&merged);
}

#[test]
fn map_settings_merge_by_key() {
    let base = fixture("brushes.vmf");
    let mut ours = base.clone();
    ours.block_mut("world").unwrap().set("skyname", "sky_ours");
    let mut theirs = base.clone();
    theirs
        .block_mut("world")
        .unwrap()
        .set("detailvbsp", "theirs.vbsp");
    let (merged, report) = merge_maps(&base, &ours, &theirs);
    assert!(report.is_clean());
    let world = merged.world().unwrap();
    assert_eq!(world.skyname(), Some("sky_ours"));
    assert_eq!(world.get("detailvbsp"), Some("theirs.vbsp"));

    theirs
        .block_mut("world")
        .unwrap()
        .set("skyname", "sky_theirs");
    let (merged, report) = merge_maps(&base, &ours, &theirs);
    assert_eq!(report.conflicts[0].kind, ConflictKind::MapSetting);
    assert_eq!(merged.world().unwrap().skyname(), Some("sky_ours"));
}

#[test]
fn visgroups_added_on_both_sides_are_both_kept() {
    let base = fixture("visgroups.vmf");
    let add = |document: &mut Document, name: &str| {
        let mut group = Block::new("visgroup");
        group.push_key_value("name", name);
        group.push_key_value("visgroupid", "9");
        document.block_mut("visgroups").unwrap().push_block(group);
    };
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    add(&mut ours, "Lights");
    add(&mut theirs, "Sounds");
    let solid = |document: &mut Document| {
        let world = document.block_mut("world").unwrap();
        let solid = world.block_mut("solid").unwrap();
        solid
            .block_mut("editor")
            .unwrap()
            .push_key_value("visgroupid", "9");
    };
    solid(&mut theirs);
    let (merged, report) = merge_maps(&base, &ours, &theirs);
    let names: Vec<String> = merged
        .all_visgroups()
        .iter()
        .map(|group| group.name().unwrap().to_owned())
        .collect();
    assert!(
        names.contains(&"Lights".to_owned()) && names.contains(&"Sounds".to_owned()),
        "{names:?}"
    );
    let sounds = merged
        .all_visgroups()
        .into_iter()
        .find(|g| g.name() == Ok("Sounds"))
        .unwrap();
    assert_ne!(sounds.id(), Ok(9));
    // Their solid change is a conflict-free take that now points at the
    // renumbered visgroup.
    assert!(
        report
            .renumbered
            .iter()
            .any(|r| r.object == "visgroup 'Sounds'")
    );
    let editor = merged.solids().next().unwrap().editor().unwrap();
    assert!(
        editor
            .visgroup_ids()
            .unwrap()
            .contains(&sounds.id().unwrap())
    );
    assert_valid(&merged);
}

#[derive(Debug, Clone)]
enum Edit {
    SetKey(usize, &'static str, String),
    DeleteEntity(usize),
    AddEntity(u64, String),
    DeleteSolid(usize),
}

fn edit() -> impl Strategy<Value = Edit> {
    prop_oneof![
        (
            0usize..8,
            prop::sample::select(vec!["speed", "targetname", "origin", "wait", "spawnflags"]),
            "[a-z0-9 ]{1,6}"
        )
            .prop_map(|(i, key, value)| Edit::SetKey(i, key, value)),
        (0usize..8).prop_map(Edit::DeleteEntity),
        (20u64..24, "[a-z]{1,6}").prop_map(|(id, name)| Edit::AddEntity(id, name)),
        (0usize..2).prop_map(Edit::DeleteSolid),
    ]
}

fn apply(base: &Document, edits: &[Edit]) -> Document {
    let mut document = base.clone();
    for edit in edits {
        let ids: Vec<String> = document
            .entities()
            .filter_map(|e| e.id().ok())
            .map(|id| id.to_string())
            .collect();
        match edit {
            Edit::SetKey(index, key, value) => {
                if let Some(id) = ids.get(index % ids.len().max(1)) {
                    entity_mut(&mut document, id).set(key, value.clone());
                }
            }
            Edit::DeleteEntity(index) => {
                if let Some(id) = ids.get(index % ids.len().max(1)).cloned() {
                    remove_entity(&mut document, &id);
                }
            }
            Edit::AddEntity(id, name) => {
                if !ids.contains(&id.to_string()) {
                    document.push_block(entity(&id.to_string(), "info_target", name));
                }
            }
            Edit::DeleteSolid(index) => {
                let id = document.solids().nth(*index).and_then(|s| s.id().ok());
                if let Some(id) = id {
                    for item in &mut document.items {
                        if let Some(block) = item.as_block_mut().filter(|b| b.is_named("entity")) {
                            block.items.retain(|item| {
                                !item.as_block().is_some_and(|b| {
                                    b.is_named("solid") && b.get("id") == Some(&id.to_string())
                                })
                            });
                        }
                    }
                }
            }
        }
    }
    document
}

proptest! {
    #[test]
    fn merges_are_always_valid_maps(
        ours_edits in prop::collection::vec(edit(), 0..6),
        theirs_edits in prop::collection::vec(edit(), 0..6),
    ) {
        let base = fixture("entities.vmf");
        let ours = apply(&base, &ours_edits);
        let theirs = apply(&base, &theirs_edits);
        let (merged, report) = merge_maps(&base, &ours, &theirs);
        let reparsed = Document::parse(&merged.to_bytes().unwrap()).unwrap();
        prop_assert_eq!(reparsed.id_problems(), vec![]);
        if ours_edits.is_empty() {
            prop_assert!(report.is_clean());
            prop_assert!(diff_maps(&merged, &theirs).is_empty());
        }
        if theirs_edits.is_empty() {
            prop_assert!(report.is_clean());
            prop_assert!(merged.content_eq(&ours));
        }
        // Merging with itself changes nothing.
        let (same, report) = merge_maps(&base, &ours, &ours);
        prop_assert!(report.is_clean());
        prop_assert!(same.content_eq(&ours));
    }
}
