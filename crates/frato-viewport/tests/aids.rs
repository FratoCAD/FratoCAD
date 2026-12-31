#![allow(clippy::unwrap_used)] // test helpers

//! Aids, small parts and notes under the pointer.

use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame};
use frato_viewport::primitives::{box_mesh, cylinder_mesh};
use frato_viewport::{
    Aid, AidShape, Camera, Dimension, Highlight, Language, LassoMode, LassoShape, Marker, Part,
    Projection, Scene, SceneItem, Section, SnapKind, SnapQuery, StandardView, Target, TargetQuery,
    snap,
};

const SIZE: DVec2 = DVec2::new(1200.0, 800.0);

fn p(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.0)
}

/// From above, one pixel is one millimetre, (500, 200) is in the middle.
fn from_above() -> Camera {
    let mut camera = Camera {
        projection: Projection::Parallel,
        target: p(500.0, 200.0),
        ..Camera::default()
    };
    camera.set_view(StandardView::Top);
    camera.distance *= 1.0 / camera.pixel_size_at_target(SIZE.y);
    camera
}

fn px(camera: &Camera, point: DVec3) -> DVec2 {
    camera.project(point, SIZE).unwrap().0
}

fn target(scene: &Scene, camera: &Camera, point: DVec3) -> Option<Target> {
    let query = TargetQuery {
        cursor: px(camera, point),
        size: SIZE,
        radius_px: 6.0,
        respect_occlusion: true,
    };
    scene.target(camera, &query).map(|hit| hit.target)
}

/// Aids at the height 0, on which a slab lies with its top from x 700 to 800.
fn drawing() -> Scene {
    let mut scene = Scene::new();
    let slab = box_mesh(DVec3::new(700.0, -100.0, -50.0), p(800.0, 200.0));
    scene.insert(SceneItem::new(1, Arc::new(slab), Frame::WORLD, [1.0; 3]));
    let line = |a, b| AidShape::Line { a, b };
    let below = DVec3::new(0.0, 0.0, -100.0);
    let arc = vec![
        p(0.0, 400.0),
        p(100.0, 420.0),
        p(200.0, 420.0),
        p(300.0, 400.0),
    ];
    let shapes = [
        (1, line(p(100.0, 50.0), p(900.0, 50.0))),
        (
            2,
            AidShape::Endless {
                point: p(300.0, 7000.0),
                direction: DVec3::Y,
            },
        ),
        (3, AidShape::Point(p(850.0, 150.0))),
        (
            4,
            AidShape::Polyline {
                points: vec![p(950.0, 300.0), p(1050.0, 300.0), p(1050.0, 380.0)],
                closed: true,
            },
        ),
        (5, AidShape::Plan(Arc::new(vec![arc]))),
        // Under the slab, where it cannot be seen.
        (6, line(p(720.0, 100.0) + below, p(780.0, 100.0) + below)),
    ];
    for (id, shape) in shapes {
        scene.insert_aid(Aid::new(id, shape));
    }
    scene.update_aid(5, |aid| aid.locked = true);
    scene
}

#[test]
fn aids_give_snap_points() {
    use SnapKind::{EdgeEnd, EdgeMidpoint, Face, Intersection, OnEdge, Perpendicular};
    let scene = drawing();
    let camera = from_above();
    // The point asked from, for the foot of a perpendicular.
    let from = p(400.0, 300.0);
    // (cursor, kind, aid, point)
    let cases = [
        (p(103.0, 53.0), EdgeEnd, Some(1), p(100.0, 50.0)),
        (p(503.0, 47.0), EdgeMidpoint, Some(1), p(500.0, 50.0)),
        // Two aids cross, one of them without ends.
        (p(303.0, 52.0), Intersection, Some(1), p(300.0, 50.0)),
        // An edge of the slab and an aid; the point belongs to the slab.
        (p(703.0, 52.0), Intersection, None, p(700.0, 50.0)),
        // Straight below (400, 300) on aid 1.
        (p(406.0, 53.0), Perpendicular, Some(1), p(400.0, 50.0)),
        (p(200.0, 54.0), OnEdge, Some(1), p(200.0, 50.0)),
        (p(304.0, 250.0), OnEdge, Some(2), p(300.0, 250.0)),
        (p(846.0, 153.0), EdgeEnd, Some(3), p(850.0, 150.0)),
        // A corner of a polyline and the middle of its closing piece.
        (p(1048.0, 303.0), EdgeEnd, Some(4), p(1050.0, 300.0)),
        (p(1000.0, 342.0), EdgeMidpoint, Some(4), p(1000.0, 340.0)),
        // A curve in a plan, also a locked one: its ends and its middle, but no inner point.
        (p(2.0, 402.0), EdgeEnd, Some(5), p(0.0, 400.0)),
        (p(150.0, 423.0), EdgeMidpoint, Some(5), p(150.0, 420.0)),
        (p(103.0, 425.0), OnEdge, Some(5), p(103.0, 420.0)),
        // Hidden by the slab.
        (p(750.0, 103.0), Face, None, p(750.0, 103.0)),
    ];
    for (cursor, kind, aid, point) in cases {
        let mut query = SnapQuery::new(px(&camera, cursor), SIZE, 8.0);
        query.reference = Some(from);
        let found = snap(&scene, &camera, &query).unwrap();
        assert_eq!((found.kind, found.aid), (kind, aid), "at {cursor:?}");
        assert!(
            (found.point - point).length() < 1e-6,
            "{cursor:?} {found:?}"
        );
    }
}

#[test]
fn a_view_of_the_whole_shows_the_model_and_of_a_plan_what_is_around_it() {
    /// How far the corners reach along X.
    fn across(scene: &Scene) -> (f64, f64) {
        let corners = scene.all_corners();
        let along = corners.iter().map(|corner| corner.x);
        let low = along.clone().fold(f64::INFINITY, f64::min);
        (low, along.fold(f64::NEG_INFINITY, f64::max))
    }
    let plan = |lines: &[(f64, f64)]| {
        let lines = lines.iter().map(|(a, b)| vec![p(*a, 0.0), p(*b, 0.0)]);
        Aid::new(1, AidShape::Plan(Arc::new(lines.collect())))
    };
    // A slab from 700 to 800 that is 300 long.
    let mut scene = Scene::new();
    let slab = box_mesh(DVec3::new(700.0, -100.0, -50.0), p(800.0, 200.0));
    scene.insert(SceneItem::new(1, Arc::new(slab), Frame::WORLD, [1.0; 3]));
    // A plan of 100 m that begins 10 mm left of it, then one 40 m away.
    scene.insert_aid(plan(&[(690.0, 1e5)]));
    assert_eq!(across(&scene), (690.0, 1100.0));
    scene.insert_aid(plan(&[(4e4, 1e5)]));
    assert_eq!(across(&scene), (700.0, 800.0));
    // Alone, a plan is seen as a whole, but for a stray stroke 10 km away (2 of 602 points).
    let mut alone = Scene::new();
    alone.insert_aid(plan(&[(0.0, 1e5), (2e5, 3e5)]));
    assert_eq!(across(&alone), (0.0, 3e5));
    let mut lines = vec![(0.0, 1e5); 300];
    lines.push((1e7, 1e7 + 1.0));
    alone.insert_aid(plan(&lines));
    assert_eq!(across(&alone), (0.0, 1e5));
}

#[test]
fn a_section_cuts_aids_and_gives_no_points_beyond() {
    let mut scene = drawing();
    let camera = from_above();
    scene.set_section(Section::new(p(500.0, 0.0), DVec3::X));
    let at = |x: f64| {
        let query = SnapQuery::new(px(&camera, p(x, 50.0)), SIZE, 8.0);
        let aid = snap(&scene, &camera, &query).filter(|found| found.aid == Some(1));
        (
            aid.map(|found| found.kind),
            target(&scene, &camera, p(x, 50.0)),
        )
    };
    assert_eq!(at(400.0), (Some(SnapKind::OnEdge), Some(Target::Aid(1))));
    assert_eq!(at(600.0), (None, None));
    assert_eq!(at(900.0), (None, None));
}

#[test]
fn the_right_line_is_found_in_a_large_plan() {
    // 50,000 lines of 30 in a field of 250 x 200, every 40, and one line across all of them.
    let mut lines: Vec<Vec<DVec3>> = (0..50_000_u32)
        .map(|i| {
            let start = p(f64::from(i % 250) * 40.0, f64::from(i / 250) * 40.0);
            vec![start, start + DVec3::X * 30.0]
        })
        .collect();
    lines.push(vec![p(-20.0, 20.0), p(9980.0, 20.0)]);
    let mut scene = Scene::new();
    scene.insert_aid(Aid::new(9, AidShape::Plan(Arc::new(lines))));
    for (column, row) in [(0, 0), (123, 45), (249, 199), (200, 3)] {
        let start = p(f64::from(column) * 40.0, f64::from(row) * 40.0);
        for (view, end) in [
            (StandardView::Top, start),
            (StandardView::Isometric, start + DVec3::X * 30.0),
        ] {
            let mut camera = Camera {
                target: start,
                distance: 500.0,
                ..Camera::default()
            };
            camera.set_view(view);
            let query = SnapQuery::new(px(&camera, end) + 2.0, SIZE, 6.0);
            let found = snap(&scene, &camera, &query).unwrap();
            assert_eq!(found.kind, SnapKind::EdgeEnd, "{column} {row}");
            assert!((found.point - end).length() < 1e-6, "{found:?}");
        }
    }
}

#[test]
fn a_lasso_takes_aids_but_not_locked_ones() {
    let scene = drawing();
    let camera = from_above();
    let taken = |a: DVec3, b: DVec3, mode| {
        let shape = LassoShape::Rectangle {
            a: px(&camera, a),
            b: px(&camera, b),
        };
        scene.lasso_aids(&camera, SIZE, &shape, mode)
    };
    use LassoMode::{Inside, Touched};
    let (low, high) = (p(-50.0, -50.0), p(920.0, 450.0));
    // The point and the lines 1 and 6 are inside; the endless one only passes through, the polyline
    // reaches beyond, the plan is locked.
    assert_eq!(taken(low, high, Inside), [1, 3, 6]);
    assert_eq!(taken(low, high, Touched), [1, 2, 3, 6]);
    assert_eq!(taken(p(920.0, 290.0), p(980.0, 310.0), Touched), [4]);
}

#[test]
fn each_kind_is_picked_by_its_own_id() {
    // A timber from x 0 to 1000 with its top at 100, and a bolt of 20 through it that stands out by
    // 10. Seen from above.
    let mut scene = Scene::new();
    let timber = box_mesh(DVec3::ZERO, DVec3::new(1000.0, 200.0, 100.0));
    scene.insert(SceneItem::new(7, Arc::new(timber), Frame::WORLD, [1.0; 3]));
    let bolt = Arc::new(cylinder_mesh(10.0, 120.0, 16));
    let place = |x: f64, z: f64| Frame::new(DVec3::new(x, 100.0, z), DVec3::X, DVec3::Y).unwrap();
    // The second bolt lies deeper and does not come out at the top.
    scene.insert_part(Part::new(
        7,
        31,
        Arc::clone(&bolt),
        place(200.0, -10.0),
        [0.5; 3],
    ));
    scene.insert_part(Part::new(8, 31, bolt, place(400.0, -30.0), [0.5; 3]));
    let above = DVec3::Z * 100.0;
    scene.insert_aid(Aid::new(
        7,
        AidShape::Line {
            a: p(600.0, 0.0) + above,
            b: p(600.0, 200.0) + above,
        },
    ));
    scene.set_markers(vec![Marker {
        id: 7,
        at: p(800.0, 100.0),
        text: "1".into(),
        kind: Highlight::Finding,
    }]);
    let measured = Dimension::new(7, p(0.0, 200.0), p(1000.0, 200.0), Language::German);
    scene.set_dimensions(vec![measured.beside(DVec3::Y)]);
    let camera = from_above();
    let cases = [
        (p(50.0, 100.0), Some(Target::Item(7))),
        (p(205.0, 100.0), Some(Target::Part(7))),
        (p(405.0, 100.0), Some(Target::Item(7))),
        (p(603.0, 100.0), Some(Target::Aid(7))),
        // The badge stands 24 points above the place; the marker itself lies in the timber.
        (p(805.0, 124.0), Some(Target::Marker(7))),
        // The line stands off by 30 points, which are 30 mm here.
        (p(300.0, 230.0), Some(Target::Dimension(7))),
        (p(300.0, 260.0), None),
    ];
    for (at, expected) in cases {
        assert_eq!(target(&scene, &camera, at), expected, "{at:?}");
    }
    // Cut at half height, a bolt and the timber around it end in the same plane: the bolt wins.
    scene.set_section(Section::new(DVec3::Z * 50.0, DVec3::Z));
    assert_eq!(
        target(&scene, &camera, p(405.0, 100.0)),
        Some(Target::Part(8))
    );
    // Marker and dimension lie at the height 0 and stay, the aid on the top is gone.
    assert_eq!(
        target(&scene, &camera, p(603.0, 100.0)),
        Some(Target::Item(7))
    );
    scene.show_parts(false);
    assert_eq!(
        target(&scene, &camera, p(405.0, 100.0)),
        Some(Target::Item(7))
    );
}

#[test]
fn a_dimension_with_a_place_of_its_own_is_met_there_and_belongs_to_the_whole_view() {
    let mut scene = Scene::new();
    let line = [p(0.0, 350.0), p(1000.0, 350.0)];
    scene.set_dimensions(vec![Dimension {
        line: Some(line),
        ..Dimension::new(7, p(0.0, 200.0), p(1000.0, 200.0), Language::German)
    }]);
    let at = |place| target(&scene, &from_above(), place);
    let met = [200.0, 230.0, 350.0].map(|y| at(p(300.0, y)));
    assert_eq!(met, [None, None, Some(Target::Dimension(7))]);
    assert_eq!(scene.all_corners(), line);
}

#[test]
fn a_dimension_says_its_length_as_on_a_drawing() {
    let say =
        |length: f64, language| Dimension::new(1, p(3.0, 0.0), p(3.0 + length, 0.0), language).text;
    assert_eq!(say(1250.04, Language::German), "1250");
    assert_eq!(say(1250.46, Language::German), "1250,5");
    assert_eq!(say(1250.46, Language::English), "1250.5");
}
