//! Typed views read from the handcrafted fixtures.

mod common;

use common::fixture;
use gitvmf_vmf::{FieldError, IdKind, IdSpace, Separator, Vec3};

#[test]
fn world_and_brushes() {
    let document = fixture("brushes.vmf");
    let world = document.world().unwrap();
    assert_eq!(world.id(), Ok(1));
    assert_eq!(world.classname(), Some("worldspawn"));
    assert_eq!(world.skyname(), Some("sky_gitvmf_test"));

    let solids: Vec<_> = world.solids().collect();
    let ids: Vec<_> = solids.iter().map(|solid| solid.id().unwrap()).collect();
    assert_eq!(ids, [2, 3, 4, 6]);
    let hidden: Vec<_> = solids.iter().map(|solid| solid.is_hidden()).collect();
    assert_eq!(hidden, [false, false, true, false]);

    let floor = solids[0];
    assert_eq!(floor.sides().count(), 6);
    let top = floor.sides().next().unwrap();
    assert_eq!(top.id(), Ok(1));
    assert_eq!(top.material(), Ok("gitvmf_test/floor_tiles"));
    assert_eq!(
        top.plane_points().unwrap()[0],
        Vec3::new(-256.0, 256.0, 0.0)
    );
    let plane = top.plane().unwrap();
    assert_eq!(plane.normal, Vec3::new(0.0, 0.0, 1.0));
    assert_eq!(plane.dist, 0.0);
    assert_eq!(top.uaxis().unwrap().axis, Vec3::new(1.0, 0.0, 0.0));
    assert_eq!(top.vaxis().unwrap().scale, 0.25);
    assert_eq!(top.rotation(), Ok(0.0));
    assert_eq!(top.lightmap_scale(), Ok(16));
    assert_eq!(top.smoothing_groups(), Ok(0));
    assert!(top.dispinfo().is_none());
    assert!(!floor.has_displacement());
    assert_eq!(floor.planes().unwrap().len(), 6);

    let editor = floor.editor().unwrap();
    assert_eq!(editor.color(), Ok(Some([0, 180, 233])));
    assert_eq!(editor.visgroup_ids(), Ok(vec![]));
    assert_eq!(editor.group_id(), Ok(None));
    assert_eq!(editor.visgroup_shown(), Ok(Some(true)));
}

#[test]
fn groups_and_members() {
    let document = fixture("brushes.vmf");
    let world = document.world().unwrap();
    let groups: Vec<_> = world.groups().collect();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].id(), Ok(5));
    assert_eq!(groups[0].editor().unwrap().color(), Ok(Some([0, 100, 0])));
    let member = world.solids().find(|solid| solid.id() == Ok(6)).unwrap();
    assert_eq!(member.editor().unwrap().group_id(), Ok(Some(5)));
}

#[test]
fn displacement() {
    let document = fixture("displacement.vmf");
    let solid = document.solids().next().unwrap();
    assert!(solid.has_displacement());
    let dispinfo = solid.sides().next().unwrap().dispinfo().unwrap();
    assert_eq!(dispinfo.power(), Ok(2));
    assert_eq!(dispinfo.vertices_per_row(), Ok(5));
    assert_eq!(
        dispinfo.start_position(),
        Ok(Vec3::new(-256.0, -256.0, 0.0))
    );
    assert_eq!(dispinfo.elevation(), Ok(0.0));
    assert_eq!(dispinfo.subdiv(), Ok(false));
    assert_eq!(dispinfo.flags(), Ok(0));
    let distances = dispinfo.rows("distances");
    assert_eq!(distances.len(), 5);
    assert_eq!(distances[2], "0 16 32 16 0");
    assert_eq!(dispinfo.rows("triangle_tags").len(), 4);
    assert!(dispinfo.rows("missing").is_empty());
}

#[test]
fn entities_and_connections() {
    let document = fixture("entities.vmf");
    let entities: Vec<_> = document.entities().collect();
    let ids: Vec<_> = entities.iter().map(|entity| entity.id().unwrap()).collect();
    assert_eq!(ids, [2, 3, 4, 6, 8, 9, 10, 11]);

    let start = entities[0];
    assert_eq!(start.classname(), Some("info_player_start"));
    assert_eq!(start.origin(), Ok(Some(Vec3::new(0.0, -128.0, 8.0))));
    assert_eq!(start.targetname(), None);
    assert!(!start.is_brush_entity());

    let button = entities[2];
    assert_eq!(button.targetname(), Some("button_alarm"));
    assert!(button.is_brush_entity());
    assert_eq!(
        button
            .solids()
            .map(|solid| solid.id().unwrap())
            .collect::<Vec<_>>(),
        [5]
    );
    let connections: Vec<_> = button.connections().map(Result::unwrap).collect();
    assert_eq!(connections.len(), 2);
    assert_eq!(connections[0].output, "OnPressed");
    assert_eq!(connections[0].target, "door_main");
    assert_eq!(connections[0].input, "Open");
    assert_eq!(connections[1].delay_seconds(), Some(0.5));
    assert_eq!(connections[1].times_to_fire(), Some(1));

    let door = entities[3];
    let door_connection = door.connections().next().unwrap().unwrap();
    assert_eq!(door_connection.parameter, "say door open, close it soon");

    let relay = entities[4];
    let relay_connections: Vec<_> = relay.connections().map(Result::unwrap).collect();
    assert_eq!(relay_connections[1].input, "StopSound");
    assert_eq!(relay_connections[1].delay, "10");
    assert!(
        relay_connections
            .iter()
            .all(|connection| connection.separator == Separator::Escape)
    );

    let sound = entities[5];
    assert!(sound.is_hidden());
    assert_eq!(sound.get("message"), Some("gitvmf_test/alarm_loop.wav"));

    let solid_ids: Vec<_> = document.solids().map(|solid| solid.id().unwrap()).collect();
    assert_eq!(solid_ids, [5, 7]);
}

#[test]
fn entity_visgroup_membership() {
    let document = fixture("visgroups.vmf");
    let solid = document.solids().next().unwrap();
    assert_eq!(solid.editor().unwrap().visgroup_ids(), Ok(vec![2, 3]));
    let entity = document.entities().next().unwrap();
    assert_eq!(entity.editor().unwrap().visgroup_ids(), Ok(vec![1]));
}

#[test]
fn field_errors_are_reported() {
    let mut document = fixture("brushes.vmf");
    {
        let world = document.block_mut("world").unwrap();
        let solid = world.block_mut("solid").unwrap();
        let side = solid.block_mut("side").unwrap();
        side.set("plane", "(0 0 0) (1 1 1) (2 2 2)");
        side.remove_key("material");
    }
    let side = document.solids().next().unwrap().sides().next().unwrap();
    assert!(matches!(side.plane(), Err(FieldError::Invalid { .. })));
    assert!(side.plane_points().is_ok());
    assert_eq!(
        side.material(),
        Err(FieldError::Missing {
            key: "material".into()
        })
    );
}

#[test]
fn version_info_and_view_settings() {
    let document = fixture("minimal.vmf");
    let version = document.version_info().unwrap();
    assert_eq!(version.editor_version(), Ok(400));
    assert_eq!(version.editor_build(), Ok(9540));
    assert_eq!(version.map_version(), Ok(3));
    assert_eq!(version.format_version(), Ok(100));
    assert_eq!(version.is_prefab(), Ok(false));
    let view = document.view_settings().unwrap();
    assert_eq!(view.snap_to_grid(), Ok(Some(true)));
    assert_eq!(view.show_grid(), Ok(Some(true)));
    assert_eq!(view.show_logical_grid(), Ok(Some(false)));
    assert_eq!(view.grid_spacing(), Ok(Some(16)));
    assert_eq!(view.show_3d_grid(), Ok(Some(false)));
    assert_eq!(document.world().unwrap().solids().count(), 0);
    assert_eq!(document.visgroups().count(), 0);
}

#[test]
fn nested_visgroups() {
    let document = fixture("visgroups.vmf");
    let top: Vec<_> = document
        .visgroups()
        .map(|visgroup| visgroup.name().unwrap())
        .collect();
    assert_eq!(top, ["Gameplay", "Detail"]);
    let all: Vec<_> = document
        .all_visgroups()
        .iter()
        .map(|visgroup| (visgroup.name().unwrap(), visgroup.id().unwrap()))
        .collect();
    assert_eq!(
        all,
        [
            ("Gameplay", 1),
            ("Doors", 2),
            ("Triggers", 4),
            ("Detail", 3)
        ]
    );
    let gameplay = document.visgroups().next().unwrap();
    assert_eq!(gameplay.color(), Ok(Some([65, 45, 0])));
    assert_eq!(gameplay.children().count(), 2);
}

#[test]
fn cameras_and_old_style_cordon() {
    let document = fixture("brushes.vmf");
    let cameras = document.cameras().unwrap();
    assert_eq!(cameras.active_camera(), Ok(Some(0)));
    let camera = cameras.cameras().next().unwrap();
    assert_eq!(camera.position(), Ok(Vec3::new(-512.0, -384.0, 256.0)));
    assert_eq!(camera.look(), Ok(Vec3::new(0.0, 0.0, 64.0)));
    let cordon = document.cordon().unwrap();
    assert_eq!(cordon.name(), None);
    assert_eq!(cordon.active(), Ok(Some(false)));
    let boxes = cordon.boxes().unwrap();
    assert_eq!(boxes.len(), 1);
    assert_eq!(boxes[0].min, Vec3::new(-1024.0, -1024.0, -512.0));
    assert_eq!(boxes[0].max, Vec3::new(1024.0, 1024.0, 512.0));
    assert!(document.cordons().is_none());
}

#[test]
fn hammer_plus_plus_blocks() {
    let document = fixture("hammerplusplus.vmf");
    let cordons = document.cordons().unwrap();
    assert_eq!(cordons.active(), Ok(Some(false)));
    let all: Vec<_> = cordons.cordons().collect();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].name(), Some("main area"));
    assert_eq!(all[0].active(), Ok(Some(true)));
    assert_eq!(all[0].boxes().unwrap().len(), 1);
    let lobby = all[1].boxes().unwrap();
    assert_eq!(lobby.len(), 2);
    assert_eq!(lobby[1].max, Vec3::new(2304.0, 256.0, 256.0));
    assert!(document.cordon().is_none());

    // Unknown blocks stay reachable through the generic tree.
    let side = document.solids().next().unwrap().sides().next().unwrap();
    let vertices = side.block().block("vertices_plus").unwrap();
    assert_eq!(
        vertices.get_all("v").collect::<Vec<_>>(),
        ["-128 128 16", "128 128 16", "128 -128 16", "-128 -128 16"]
    );
}

#[test]
fn fixtures_have_consistent_ids() {
    for name in [
        "minimal.vmf",
        "brushes.vmf",
        "displacement.vmf",
        "entities.vmf",
        "visgroups.vmf",
        "hammerplusplus.vmf",
        "windows1252.vmf",
    ] {
        let document = fixture(name);
        assert_eq!(document.id_problems(), [], "{name}");
    }
    let summary = fixture("entities.vmf").id_summary();
    assert_eq!(summary.max_in_space(IdSpace::Object), Some(11));
    assert_eq!(summary.max(IdKind::Side), Some(12));
    assert_eq!(summary.count(IdKind::Entity), 8);
}
