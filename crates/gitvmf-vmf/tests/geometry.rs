//! Brush geometry computed from the handcrafted fixtures.

mod common;

use common::fixture;
use gitvmf_vmf::{Aabb, GeometryError, ON_EPSILON, Vec3, values::parse_vec3};

#[test]
fn box_and_wedge_bounds() {
    let document = fixture("brushes.vmf");
    let solids: Vec<_> = document.solids().collect();

    let floor = solids[0].geometry().unwrap();
    assert_eq!(floor.vertices.len(), 8);
    assert_eq!(
        floor.aabb,
        Aabb {
            min: Vec3::new(-256.0, -256.0, -16.0),
            max: Vec3::new(256.0, 256.0, 0.0),
        }
    );

    let wedge = solids[1].geometry().unwrap();
    assert_eq!(wedge.vertices.len(), 6);
    assert_eq!(
        wedge.aabb,
        Aabb {
            min: Vec3::ZERO,
            max: Vec3::new(128.0, 64.0, 64.0),
        }
    );
    let face_sizes: Vec<_> = wedge.faces.iter().map(Vec::len).collect();
    assert_eq!(face_sizes, [4, 4, 3, 3, 4]);
}

#[test]
fn every_fixture_brush_has_geometry() {
    for name in [
        "brushes.vmf",
        "displacement.vmf",
        "entities.vmf",
        "visgroups.vmf",
        "hammerplusplus.vmf",
    ] {
        let document = fixture(name);
        for solid in document.solids() {
            let geometry = solid
                .geometry()
                .unwrap_or_else(|error| panic!("{name} solid {:?}: {error}", solid.id()));
            assert!(geometry.faces.iter().all(|face| face.len() >= 3));
        }
    }
}

#[test]
fn faces_match_hammer_plus_plus_vertices() {
    let document = fixture("hammerplusplus.vmf");
    let solid = document.solids().next().unwrap();
    let geometry = solid.geometry().unwrap();
    for (side, face) in solid.sides().zip(&geometry.faces) {
        let expected: Vec<Vec3> = side
            .block()
            .block("vertices_plus")
            .unwrap()
            .get_all("v")
            .map(|v| parse_vec3(v).unwrap())
            .collect();
        assert_eq!(face.len(), expected.len());
        for point in &expected {
            assert!(
                face.iter().any(|p| p.distance(*point) < ON_EPSILON),
                "side {:?}: {point:?} not in {face:?}",
                side.id()
            );
        }
    }
}

#[test]
fn bad_sides_are_reported_with_their_position() {
    let mut document = fixture("brushes.vmf");
    let world = document.block_mut("world").unwrap();
    let solid = world.block_mut("solid").unwrap();
    solid.blocks_mut().nth(2).unwrap().set("plane", "broken");
    let error = document.solids().next().unwrap().geometry().unwrap_err();
    assert!(matches!(
        error,
        GeometryError::InvalidSide { side_index: 2, .. }
    ));
    assert_eq!(
        error.to_string(),
        "side 3 of the brush: \"plane\" has an invalid value \"broken\""
    );
}
