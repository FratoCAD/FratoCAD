#![allow(clippy::unwrap_used)] // test helpers

//! What the section takes away is not there for the pointer, and the faces it makes are.

use std::sync::Arc;

use frato_geom::{Aabb, DVec2, DVec3, Frame};
use frato_viewport::primitives::box_mesh;
use frato_viewport::section::{BACK_CUT, FRONT_CUT};
use frato_viewport::{
    Camera, LassoMode, LassoShape, Projection, Ray, Scene, SceneItem, Section, SnapKind, SnapQuery,
    StandardView, WorkPlane, crossing, lasso_select, snap,
};

const SIZE: DVec2 = DVec2::new(1200.0, 800.0);

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Timber 1 lies along X from 0 to 1000, y 0..100, z 0..200. Timber 2 stands behind it (y 300..400)
/// and is longer, timber 3 before it (y -300..-200).
fn timbers() -> Scene {
    let mut scene = Scene::new();
    for (id, min, max) in [
        (1, v(0.0, 0.0, 0.0), v(1000.0, 100.0, 200.0)),
        (2, v(0.0, 300.0, 0.0), v(2000.0, 400.0, 200.0)),
        (3, v(0.0, -300.0, 0.0), v(1000.0, -200.0, 200.0)),
    ] {
        let mesh = Arc::new(box_mesh(min, max));
        scene.insert(SceneItem::new(id, mesh, Frame::WORLD, [1.0; 3]));
    }
    scene
}

/// Takes away what lies before the plane at this y, seen from the front.
fn from_front(y: f64) -> Section {
    Section::new(v(77.0, y, -5.0), -DVec3::Y).unwrap()
}

#[test]
fn a_ray_meets_the_cut_face_or_what_is_left_behind_it() {
    let slab = |y, depth| from_front(y).with_depth(Some(depth));
    // (section, x of the ray, does it run away from the viewer, item, face, y of the hit)
    let cases = [
        // Through timber 1 at y = 40: the ray starts inside it, on the cut face.
        (from_front(40.0), 500.0, true, Some((1, FRONT_CUT, 40.0))),
        // Beside it stands timber 2, whole, with its own front face (2 is -Y).
        (from_front(40.0), 1500.0, true, Some((2, 2, 300.0))),
        // In the gap between the two: timber 1 is gone.
        (from_front(200.0), 500.0, true, Some((2, 2, 300.0))),
        // From behind the section is not seen (3 is +Y).
        (from_front(40.0), 500.0, false, Some((2, 3, 400.0))),
        // A slab of 30: from behind one sees its other plane at 70, and timber 2 is gone.
        (slab(40.0, 30.0), 500.0, false, Some((1, BACK_CUT, 70.0))),
        (slab(40.0, 30.0), 500.0, true, Some((1, FRONT_CUT, 40.0))),
        (slab(40.0, 30.0), 1500.0, true, None),
        // Flush with the front of timber 1: an ordinary face. Flush with its back: nothing left.
        (from_front(0.0), 500.0, true, Some((1, 2, 0.0))),
        (from_front(100.0), 500.0, true, Some((2, 2, 300.0))),
        // A slab that ends flush with the back: it is cut in front all the same.
        (slab(40.0, 60.0), 500.0, true, Some((1, FRONT_CUT, 40.0))),
    ];
    let mut scene = timbers();
    for (section, x, away, expected) in cases {
        scene.set_section(Some(section));
        let sign = if away { 1.0 } else { -1.0 };
        let ray = Ray {
            origin: v(x, -5000.0 * sign, 100.0),
            dir: DVec3::Y * sign,
        };
        let hit = scene.pick(&ray);
        let found = hit.map(|hit| (hit.item, hit.face));
        let case = format!("{section:?} x {x} {away}");
        assert_eq!(
            found,
            expected.map(|(item, face, _)| (item, face)),
            "{case}"
        );
        if let (Some(hit), Some((.., y))) = (hit, expected) {
            assert!((hit.point - v(x, y, 100.0)).length() < 1e-6, "{case}");
            // Every face here is square to the ray and looks at the viewer.
            assert!((hit.normal + ray.dir).length() < 1e-9, "{case}");
        }
    }
}

#[test]
fn a_work_plane_can_be_taken_from_a_cut_face() {
    let mut scene = timbers();
    scene.set_section(Some(from_front(40.0)));
    let plane = WorkPlane::from_face(&scene, 1, FRONT_CUT).unwrap();
    assert!(plane.signed_distance(v(500.0, 40.0, 100.0)).abs() < 1e-9);
    assert!((plane.normal + DVec3::Y).length() < 1e-9 && plane.x.z.abs() < 1e-9);

    // The upper side of a box, at z = 150, is a cut face as well, and timber 2 beside the box is gone.
    let bounds = Aabb {
        min: v(-50.0, -50.0, -50.0),
        max: v(500.0, 200.0, 150.0),
    };
    scene.set_section(Section::around(&bounds, -DVec3::Y));
    let down = |x, y| Ray {
        origin: v(x, y, 5000.0),
        dir: -DVec3::Z,
    };
    let hit = scene.pick(&down(100.0, 60.0)).unwrap();
    assert!((hit.point - v(100.0, 60.0, 150.0)).length() < 1e-9);
    let plane = WorkPlane::from_face(&scene, hit.item, hit.face).unwrap();
    assert!((plane.normal - DVec3::Z).length() < 1e-9);
    assert!(plane.signed_distance(v(100.0, 60.0, 150.0)).abs() < 1e-9);
    assert!(scene.pick(&down(100.0, 350.0)).is_none() && scene.pick(&down(600.0, 60.0)).is_none());
}

#[test]
fn corners_of_the_cut_are_snapped_to_and_lost_ones_are_not() {
    let mut scene = timbers();
    // The view in space from the right, the front and above, close to timber 1.
    let mut camera = Camera::default();
    camera.fit(&[v(0.0, 0.0, 0.0), v(1000.0, 100.0, 200.0)], SIZE);
    scene.set_visible(3, false);
    scene.set_section(Some(from_front(40.0)));
    let near = |point: DVec3| {
        let (px, _) = camera.project(point, SIZE).unwrap();
        snap(&scene, &camera, &SnapQuery::new(px, SIZE, 8.0))
    };
    let cases = [
        // The edges along Y run from 0 to 100; the plane cuts them at 40.
        (v(1000.0, 40.0, 200.0), SnapKind::CutCorner),
        (v(1000.0, 40.0, 0.0), SnapKind::CutCorner),
        (v(1000.0, 100.0, 200.0), SnapKind::EdgeEnd),
        // The middle of the whole edge is still there.
        (v(1000.0, 50.0, 200.0), SnapKind::EdgeMidpoint),
        // In the cut face there is only the face.
        (v(500.0, 40.0, 100.0), SnapKind::Face),
    ];
    for (point, kind) in cases {
        let found = near(point).unwrap();
        assert_eq!((found.kind, found.item), (kind, Some(1)), "{point:?}");
        assert!((found.point - point).length() < 1e-6, "{point:?}");
    }
    // Where the front edge was, nothing of it is found.
    for gone in [v(1000.0, 0.0, 200.0), v(500.0, 0.0, 200.0)] {
        let found = near(gone);
        assert!(found.is_none_or(|s| s.point.y >= 40.0 - 1e-6), "{found:?}");
    }
}

#[test]
fn a_lasso_takes_what_is_left() {
    // From above; what lies beyond x = 600 is taken away, so 600 of the 1000 of timber 1 are left.
    let mut scene = timbers();
    let mut camera = Camera {
        projection: Projection::Parallel,
        ..Camera::default()
    };
    camera.set_view(StandardView::Top);
    camera.fit(&scene.corners(), SIZE);
    let section = Section::new(v(600.0, 0.0, 0.0), DVec3::X);
    let px = |x, y| camera.project(v(x, y, 0.0), SIZE).unwrap().0;
    let rectangle = |from, to| LassoShape::Rectangle {
        a: px(from, -20.0),
        b: px(to, 120.0),
    };
    use LassoMode::{Inside, Touched};
    // (rectangle over timber 1, mode, taken without and with the section)
    let cases = [
        (rectangle(-20.0, 620.0), Inside, vec![], vec![1]),
        (rectangle(-20.0, 590.0), Inside, vec![], vec![]),
        (rectangle(700.0, 900.0), Touched, vec![1], vec![]),
        (rectangle(590.0, 900.0), Touched, vec![1], vec![1]),
    ];
    for (shape, mode, whole, cut) in cases {
        for (section, expected) in [(None, whole), (section, cut)] {
            scene.set_section(section);
            let taken = lasso_select(&scene, &camera, SIZE, &shape, mode);
            assert_eq!(taken, expected, "{shape:?} {section:?}");
        }
    }
    // A line across all timbers at x = 800.
    let path = [px(800.0, -500.0), px(800.0, 500.0)];
    assert!(crossing(&scene, &camera, SIZE, &path).is_empty());
    scene.set_section(None);
    assert_eq!(crossing(&scene, &camera, SIZE, &path), [3, 1, 2]);
}

#[test]
fn a_ghost_is_not_there_for_the_pointer() {
    let mut scene = timbers();
    scene.set_ghost(3, true);
    let ray = Ray {
        origin: v(500.0, -5000.0, 100.0),
        dir: DVec3::Y,
    };
    assert_eq!(scene.pick(&ray).unwrap().item, 1);
    let mut camera = Camera::default();
    camera.set_view(StandardView::Front);
    camera.fit(&scene.corners(), SIZE);
    // A corner of the ghost, and the whole picture as a lasso.
    let (px, _) = camera.project(v(1000.0, -300.0, 200.0), SIZE).unwrap();
    let found = snap(&scene, &camera, &SnapQuery::new(px, SIZE, 8.0));
    assert!(found.is_none_or(|snap| snap.item != Some(3)), "{found:?}");
    let all = LassoShape::Rectangle {
        a: DVec2::ZERO,
        b: SIZE,
    };
    let taken = lasso_select(&scene, &camera, SIZE, &all, LassoMode::Touched);
    assert_eq!(taken, [1, 2]);
}
