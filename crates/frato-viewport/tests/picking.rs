#![allow(clippy::unwrap_used)] // test helpers

use std::sync::Arc;
use std::time::Instant;

use frato_geom::{DVec2, DVec3, Frame, Mesh};
use frato_viewport::primitives::box_mesh;
use frato_viewport::{
    Camera, Projection, Ray, Scene, SceneItem, SnapKind, SnapQuery, StandardView, Target,
    TargetQuery, snap,
};

fn unit_box() -> Arc<Mesh> {
    Arc::new(box_mesh(DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0)))
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame::new(DVec3::new(x, y, z), DVec3::X, DVec3::Y).unwrap()
}

fn ray_down(x: f64, y: f64) -> Ray {
    Ray {
        origin: DVec3::new(x, y, 10_000.0),
        dir: -DVec3::Z,
    }
}

#[test]
fn known_ray_hits_known_item_and_face() {
    let mut scene = Scene::new();
    scene.insert(SceneItem::new(7, unit_box(), at(0.0, 0.0, 0.0), [1.0; 3]));
    let hit = scene.pick(&ray_down(500.0, 50.0)).unwrap();
    assert_eq!(hit.item, 7);
    assert_eq!(hit.face, 5, "the +Z face");
    assert!((hit.point - DVec3::new(500.0, 50.0, 200.0)).length() < 1e-9);
    assert!((hit.distance - 9800.0).abs() < 1e-9);
    // A side ray hits the -X face.
    let side = Ray {
        origin: DVec3::new(-500.0, 50.0, 100.0),
        dir: DVec3::X,
    };
    assert_eq!(scene.pick(&side).unwrap().face, 0);
    // A miss.
    assert!(scene.pick(&ray_down(2000.0, 50.0)).is_none());
}

#[test]
fn ray_hits_items_with_a_rotated_frame() {
    let mut scene = Scene::new();
    let frame = Frame::new(DVec3::new(0.0, 0.0, 0.0), DVec3::Y, -DVec3::X).unwrap();
    scene.insert(SceneItem::new(1, unit_box(), frame, [1.0; 3]));
    // Local X now runs along world Y: the box spans y 0..1000 and x -100..0.
    let hit = scene.pick(&ray_down(-50.0, 900.0)).unwrap();
    assert!((hit.point.z - 200.0).abs() < 1e-9);
    assert!(scene.pick(&ray_down(50.0, 900.0)).is_none());
}

#[test]
fn the_nearest_visible_item_wins() {
    let mut scene = Scene::new();
    for (id, height) in [(1, 0.0), (2, 500.0), (3, -500.0)] {
        let frame = at(0.0, 0.0, height);
        scene.insert(SceneItem::new(id, unit_box(), frame, [1.0; 3]));
    }
    for (nearest, top) in [(2, 700.0), (1, 200.0), (3, -300.0)] {
        let hit = scene.pick(&ray_down(500.0, 50.0)).unwrap();
        assert_eq!(hit.item, nearest);
        assert!((hit.point.z - top).abs() < 1e-9);
        scene.set_visible(nearest, false);
    }
    assert!(scene.pick(&ray_down(500.0, 50.0)).is_none());
}

#[test]
fn parallel_target_takes_the_front_box_even_past_the_eye() {
    let mut scene = Scene::new();
    let size = DVec2::new(1000.0, 800.0);
    let mut camera = Camera {
        target: DVec3::new(500.0, 50.0, 0.0),
        distance: 300.0,
        projection: Projection::Parallel,
        ..Camera::default()
    };
    camera.set_view(StandardView::Top);
    for (id, z) in [(1, 0.0), (2, 4000.0)] {
        scene.insert(SceneItem::new(id, unit_box(), at(0.0, 0.0, z), [1.0; 3]));
    }
    let query = TargetQuery {
        cursor: size * 0.5,
        size,
        radius_px: 4.0,
        respect_occlusion: true,
    };
    // Both boxes cover the middle. Looking down, their top faces are at 4200 and 200.
    for (id, z) in [(2, 4200.0), (1, 200.0)] {
        let hit = scene.target(&camera, &query).unwrap();
        assert_eq!(hit.target, Target::Item(id));
        assert!((hit.point - DVec3::new(500.0, 50.0, z)).length() < 1e-8);
        scene.set_visible(id, false);
    }
}

fn snap_scene() -> (Scene, Camera, DVec2) {
    let mut scene = Scene::new();
    scene.insert(SceneItem::new(1, unit_box(), at(0.0, 0.0, 0.0), [1.0; 3]));
    let size = DVec2::new(1000.0, 800.0);
    let mut camera = Camera::default();
    camera.set_view(StandardView::Front);
    camera.fit(&scene.corners(), size);
    (scene, camera, size)
}

fn query(cursor: DVec2, size: DVec2) -> SnapQuery {
    SnapQuery::new(cursor, size, 14.0)
}

#[test]
fn snaps_to_a_face_away_from_edges_and_to_nothing_in_empty_space() {
    // Edge ends, midpoints and the order between kinds are in tests/snapping.rs.
    let (scene, camera, size) = snap_scene();
    let target = DVec3::new(300.0, 0.0, 100.0);
    let (px, _) = camera.project(target, size).unwrap();
    let s = snap(&scene, &camera, &query(px, size)).unwrap();
    assert_eq!(s.kind, SnapKind::Face);
    assert!((s.point - target).length() < 1e-6);
    assert!(snap(&scene, &camera, &query(DVec2::new(3.0, 3.0), size)).is_none());
}

#[test]
fn an_edge_end_behind_another_item_is_not_offered() {
    let mut scene = Scene::new();
    // A big slab in front (smaller y is nearer to a front camera) hides the small box behind it.
    scene.insert(SceneItem::new(
        1,
        Arc::new(box_mesh(
            DVec3::new(-500.0, -400.0, -500.0),
            DVec3::new(2000.0, -300.0, 800.0),
        )),
        Frame::WORLD,
        [1.0; 3],
    ));
    scene.insert(SceneItem::new(2, unit_box(), at(0.0, 0.0, 0.0), [1.0; 3]));
    let size = DVec2::new(1000.0, 800.0);
    let mut camera = Camera::default();
    camera.set_view(StandardView::Front);
    camera.fit(&scene.corners(), size);
    let hidden = DVec3::new(1000.0, 100.0, 200.0);
    let (px, _) = camera.project(hidden, size).unwrap();
    let s = snap(&scene, &camera, &query(px, size)).unwrap();
    assert_eq!(s.item, Some(1), "the slab, not the box behind it");
    let mut open = query(px, size);
    open.respect_occlusion = false;
    assert_eq!(snap(&scene, &camera, &open).unwrap().item, Some(2));
}

fn many_beams(count: u64) -> Scene {
    let mesh = unit_box();
    let mut scene = Scene::new();
    for i in 0..count {
        let origin = DVec3::new((i % 50) as f64 * 1200.0, (i / 50) as f64 * 400.0, 0.0);
        scene.insert(SceneItem::new(
            i + 1,
            Arc::clone(&mesh),
            at(origin.x, origin.y, origin.z),
            [1.0; 3],
        ));
    }
    scene
}

#[test]
fn picks_in_a_large_scene_find_the_right_beam() {
    let scene = many_beams(2000);
    // Beam i = 123 sits at column 23, row 2.
    let hit = scene
        .pick(&ray_down(23.0 * 1200.0 + 500.0, 2.0 * 400.0 + 50.0))
        .unwrap();
    assert_eq!(hit.item, 124);
}

/// Run with `cargo test -p frato-viewport --release -- --ignored --nocapture`.
#[test]
#[ignore = "timing, run by hand"]
fn two_thousand_beams_pick_and_snap_in_time() {
    let scene = many_beams(2000);
    let size = DVec2::new(1600.0, 900.0);
    let mut camera = Camera::default();
    camera.fit(&scene.corners(), size);
    let rounds = 200;
    let start = Instant::now();
    let mut found = 0;
    for i in 0..rounds {
        let cursor = DVec2::new(100.0 + f64::from(i) * 7.0, 200.0 + f64::from(i) * 3.0);
        if scene.pick(&camera.ray(cursor, size)).is_some() {
            found += 1;
        }
    }
    let pick = start.elapsed() / rounds;
    let start = Instant::now();
    for i in 0..rounds {
        let cursor = DVec2::new(100.0 + f64::from(i) * 7.0, 200.0 + f64::from(i) * 3.0);
        let _ = snap(&scene, &camera, &query(cursor, size));
    }
    let snap_time = start.elapsed() / rounds;
    println!("2000 beams: pick {pick:?}, snap {snap_time:?} per cursor position ({found} hits)");
    assert!(pick.as_millis() < 5, "pick took {pick:?}");
    assert!(snap_time.as_millis() < 10, "snap took {snap_time:?}");
}

#[test]
fn a_pick_reports_element_face_nearest_edge_and_own_snap() {
    use frato_viewport::{SnapKinds, pick_report};
    let (mut scene, camera, size) = snap_scene();
    // A slab in front of the box covers nothing near the cursor but owns an end near it.
    scene.insert(SceneItem::new(
        2,
        Arc::new(box_mesh(
            DVec3::new(-300.0, -50.0, -300.0),
            DVec3::new(-100.0, -10.0, -100.0),
        )),
        Frame::WORLD,
        [1.0; 3],
    ));
    // Front view: cursor a little above the middle of the bottom front edge of item 1.
    let (px, _) = camera.project(DVec3::new(500.0, 0.0, 12.0), size).unwrap();
    let pick = |kinds| pick_report(&scene, &camera, px, size, 14.0, kinds).unwrap();
    let r = pick(SnapKinds::ALL);
    assert_eq!((r.item, r.face), (1, 2), "front face is face 2");
    let edge = r.edge.unwrap();
    assert!((edge.a.z.abs() < 1e-9 && edge.b.z.abs() < 1e-9) && edge.a.y.abs() < 1e-9);
    assert!((edge.nearest.z - 0.0).abs() < 1e-6, "on the bottom edge");
    let snap = r.snap.unwrap();
    assert_eq!(snap.kind, SnapKind::EdgeMidpoint);
    assert!((snap.point - DVec3::new(500.0, 0.0, 0.0)).length() < 1e-9);
    assert!((r.point - DVec3::new(500.0, 0.0, 12.0)).length() < 1e-6);
    // A kind that is switched off is not taken for the active point either.
    let without = pick(SnapKinds::ALL.without(SnapKind::EdgeMidpoint));
    assert_ne!(without.snap.unwrap().kind, SnapKind::EdgeMidpoint);
}
