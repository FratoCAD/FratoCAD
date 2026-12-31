#![allow(clippy::unwrap_used)] // test helpers

//! The edge under the pointer: what is hidden or cut away is never found.

use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame};
use frato_viewport::primitives::{box_mesh, cylinder_mesh};
use frato_viewport::{
    Aid, AidShape, Camera, Projection, Scene, SceneItem, Section, SnapQuery, StandardView,
    edge_under, face_under,
};

const SIZE: DVec2 = DVec2::new(1200.0, 800.0);
const BACK: u64 = 1;
const FRONT: u64 = 2;
const ROUND: u64 = 3;
const LINE: u64 = 4;

/// Seen from the front: a beam of 3000 x 100 x 200, before its middle a post of 400 x 100 x 1000, above them a round
/// timber along Z and beside it a construction line.
fn view() -> (Scene, Camera) {
    let mut scene = Scene::new();
    let at = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let mut put = |id, mesh| {
        scene.insert(SceneItem::new(id, Arc::new(mesh), Frame::WORLD, [1.0; 3]));
    };
    put(BACK, box_mesh(at(0.0, 0.0, 0.0), at(3000.0, 100.0, 200.0)));
    put(
        FRONT,
        box_mesh(at(1300.0, -100.0, -400.0), at(1700.0, 0.0, 600.0)),
    );
    put(ROUND, cylinder_mesh(100.0, 200.0, 24));
    scene.update(ROUND, |item| {
        item.frame = Frame::new(at(500.0, 0.0, 800.0), DVec3::X, -DVec3::Z).unwrap();
    });
    let shape = AidShape::Line {
        a: at(2000.0, 0.0, 700.0),
        b: at(2800.0, 0.0, 700.0),
    };
    scene.insert_aid(Aid::new(LINE, shape));
    let mut camera = Camera {
        projection: Projection::Parallel,
        ..Camera::default()
    };
    camera.set_view(StandardView::Front);
    camera.fit(&scene.corners(), SIZE);
    (scene, camera)
}

#[test]
fn an_edge_is_found_where_it_is_seen_and_with_what_the_section_leaves_of_it() {
    let (mut scene, camera) = view();
    let query = |x: f64, z: f64| {
        let (at, _) = camera.project(DVec3::new(x, 0.0, z), SIZE).unwrap();
        SnapQuery::new(at + DVec2::new(0.0, 3.0), SIZE, 8.0)
    };
    // Where, what is found, and between which X its edge goes.
    let cases = [
        (
            "top edge left of the post",
            700.0,
            200.0,
            Some((BACK, 0.0, 3000.0)),
        ),
        ("the same behind the post", 1500.0, 200.0, None),
        (
            "top edge of the post",
            1500.0,
            600.0,
            Some((FRONT, 1300.0, 1700.0)),
        ),
        ("rim of the round timber", 500.0, 900.0, None),
        (
            "construction line",
            2500.0,
            700.0,
            Some((LINE, 2000.0, 2800.0)),
        ),
    ];
    let found = |scene: &Scene, x: f64, z: f64| {
        let edge = edge_under(scene, &camera, &query(x, z))?;
        let [a, b] = edge.ends.map(|end| end.x);
        assert!((edge.point.x - x).abs() < 1e-6, "{edge:?}");
        Some((edge.item.or(edge.aid)?, a.min(b), a.max(b)))
    };
    for (name, x, z, wanted) in cases {
        assert_eq!(found(&scene, x, z), wanted, "{name}");
    }
    // Of the two top edges in one line of sight the one before is meant.
    let edge = edge_under(&scene, &camera, &query(700.0, 200.0)).unwrap();
    assert_eq!(edge.point.y, 0.0);
    // The post is cut away, and the beam to its middle in width.
    scene.set_section(Section::new(DVec3::new(0.0, 50.0, 0.0), -DVec3::Y));
    let edge = edge_under(&scene, &camera, &query(1500.0, 200.0)).unwrap();
    assert_eq!((edge.item, edge.point.y), (Some(BACK), 100.0));
    assert_eq!(face_under(&scene, &camera, &query(1500.0, 100.0)), None);
    scene.set_section(Section::new(DVec3::new(1000.0, 0.0, 0.0), DVec3::X));
    assert_eq!(found(&scene, 700.0, 200.0), Some((BACK, 0.0, 1000.0)));
    assert_eq!(found(&scene, 1500.0, 200.0), None);
    let face = face_under(&scene, &camera, &query(700.0, 100.0)).unwrap();
    assert_eq!((face.item, face.normal), (BACK, -DVec3::Y));

    // Twenty joists behind a board that is 30 higher: its edge is seen, and theirs, which are nearer to the pointer, not.
    let mut scene = Scene::new();
    let board = box_mesh(DVec3::ZERO, DVec3::new(2000.0, 40.0, 230.0));
    scene.insert(SceneItem::new(
        FRONT,
        Arc::new(board),
        Frame::WORLD,
        [1.0; 3],
    ));
    for joist in 0..20_u32 {
        let y = 100.0 * f64::from(joist) + 100.0;
        let mesh = box_mesh(DVec3::new(0.0, y, 0.0), DVec3::new(2000.0, y + 60.0, 200.0));
        let own = SceneItem::new(
            10 + u64::from(joist),
            Arc::new(mesh),
            Frame::WORLD,
            [1.0; 3],
        );
        scene.insert(own);
    }
    let mut camera = camera;
    // How many millimetres fill the 1200 pixels, and how high the pointer is. The board ends at 230.
    for (width, z, wanted) in [
        // Up to 0.2 pixels a millimetre: the pointer is on the edges of the joists, and 6 below that of the board.
        (6000.0, 200.0, Some(FRONT)),
        // Up to 0.04 pixels a millimetre, so the board is 9 high. In its middle its face is meant, and near its edge and
        // beside it the edge.
        (30000.0, 115.0, None),
        (30000.0, 195.0, Some(FRONT)),
        (30000.0, 380.0, Some(FRONT)),
    ] {
        camera.fit(&[DVec3::ZERO, DVec3::new(width, 0.0, 0.0)], SIZE);
        let (at, _) = camera.project(DVec3::new(800.0, 0.0, z), SIZE).unwrap();
        let edge = edge_under(&scene, &camera, &SnapQuery::new(at, SIZE, 9.0));
        assert_eq!(edge.and_then(|edge| edge.item), wanted, "{width}, {z}");
    }
}
