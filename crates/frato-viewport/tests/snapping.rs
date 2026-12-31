#![allow(clippy::unwrap_used)] // test helpers

//! The priority of snap kinds, on edge-only meshes seen from above in a parallel view.

use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame, Mesh};
use frato_viewport::primitives::box_mesh;
use frato_viewport::{
    Camera, LockDirection, PointInput, Projection, Scene, SceneItem, Section, SnapKind, SnapKinds,
    SnapQuery, StandardView, pick_report, resolve_point, snap,
};

/// An item made of straight edges only. Its positions are the edge ends, so they give its bounds.
fn wires(id: u64, lines: &[[DVec3; 2]], extra_bounds: &[DVec3]) -> SceneItem {
    let mut mesh = Mesh::default();
    for line in lines {
        mesh.positions.extend(line);
        mesh.edges.push(line.to_vec());
    }
    mesh.positions.extend(extra_bounds);
    SceneItem::new(id, Arc::new(mesh), Frame::WORLD, [1.0; 3])
}

fn p(x: f64, y: f64) -> DVec3 {
    DVec3::new(x, y, 0.0)
}

struct View {
    scene: Scene,
    camera: Camera,
    size: DVec2,
}

impl View {
    fn new(items: Vec<SceneItem>) -> Self {
        let mut scene = Scene::new();
        for item in items {
            scene.insert(item);
        }
        let size = DVec2::new(1200.0, 800.0);
        let mut camera = Camera {
            projection: Projection::Parallel,
            ..Camera::default()
        };
        camera.set_view(StandardView::Top);
        camera.fit(&scene.corners(), size);
        Self {
            scene,
            camera,
            size,
        }
    }

    /// The snap for a cursor placed `dx`, `dy` pixels from the screen position of `at`.
    fn snap_near(&self, at: DVec3, dx: f64, dy: f64) -> Option<(SnapKind, DVec3)> {
        let (px, _) = self.camera.project(at, self.size).unwrap();
        let query = SnapQuery::new(px + DVec2::new(dx, dy), self.size, 14.0);
        snap(&self.scene, &self.camera, &query).map(|s| (s.kind, s.point))
    }
}

#[test]
fn kinds_win_in_the_documented_order() {
    // Item 1 runs along y = 100; item 2 crosses it at its interior point (250, 100) and again
    // ends on it at (900, 100); item 3 crosses at the middle of both (500, 100).
    let view = View::new(vec![
        wires(1, &[[p(0.0, 100.0), p(1000.0, 100.0)]], &[]),
        wires(2, &[[p(250.0, -200.0), p(250.0, 400.0)]], &[]),
        wires(3, &[[p(500.0, -100.0), p(500.0, 300.0)]], &[]),
        wires(4, &[[p(900.0, 100.0), p(900.0, 500.0)]], &[]),
    ]);
    let cases = [
        // crossing of two interiors: intersection, not on-edge
        (
            p(250.0, 100.0),
            3.0,
            2.0,
            SnapKind::Intersection,
            p(250.0, 100.0),
        ),
        // crossing at the middle of both edges: intersection beats the midpoints
        (
            p(500.0, 100.0),
            0.0,
            0.0,
            SnapKind::Intersection,
            p(500.0, 100.0),
        ),
        // a T: the end of item 4 lies on item 1, a point both share
        (
            p(900.0, 100.0),
            2.0,
            2.0,
            SnapKind::Intersection,
            p(900.0, 100.0),
        ),
        // a free end of an edge
        (p(0.0, 100.0), 4.0, -3.0, SnapKind::EdgeEnd, p(0.0, 100.0)),
        // middle of item 2 (250, 100) is its crossing; use item 4's middle instead
        (
            p(900.0, 300.0),
            0.0,
            3.0,
            SnapKind::EdgeMidpoint,
            p(900.0, 300.0),
        ),
        // somewhere along an edge, nothing special near
        (p(700.0, 100.0), 0.0, 4.0, SnapKind::OnEdge, p(700.0, 100.0)),
    ];
    for (at, dx, dy, kind, point) in cases {
        let (got, found) = view.snap_near(at, dx, dy).unwrap();
        assert_eq!(got, kind, "at {at:?}");
        assert!((found - point).length() < 1e-6, "at {at:?}: {found:?}");
    }
}

/// The same crossing as above, at the middle of both edges. What is switched off leaves the place to
/// the next kind in the order.
#[test]
fn a_kind_that_is_switched_off_leaves_its_place_to_the_next() {
    let view = View::new(vec![
        wires(1, &[[p(0.0, 100.0), p(1000.0, 100.0)]], &[]),
        wires(3, &[[p(500.0, -100.0), p(500.0, 300.0)]], &[]),
    ]);
    let (px, _) = view.camera.project(p(500.0, 100.0), view.size).unwrap();
    let mut query = SnapQuery::new(px + DVec2::new(2.0, 1.0), view.size, 14.0);
    let next = |_| {
        let found = snap(&view.scene, &view.camera, &query)?;
        query.kinds = query.kinds.without(found.kind);
        Some(found.kind)
    };
    let kinds: Vec<SnapKind> = (0..4).map_while(next).collect();
    let expected = [
        SnapKind::Intersection,
        SnapKind::EdgeMidpoint,
        SnapKind::OnEdge,
    ];
    assert_eq!(kinds, expected);
    // The same switches for the point that a command asks for.
    let input = PointInput {
        snap_kinds: query.kinds,
        ..PointInput::default()
    };
    let point = resolve_point(&view.scene, &view.camera, view.size, query.cursor, &input);
    assert_eq!(point.snap, None);
}

#[test]
fn an_end_wins_over_a_nearer_point_on_the_edge() {
    let view = View::new(vec![wires(
        1,
        &[[p(0.0, 100.0), p(1000.0, 100.0)]],
        &[p(0.0, 400.0)],
    )]);
    // The cursor is 9 pixels along the edge: on the edge itself, but within 14 px of the end.
    let (kind, point) = view.snap_near(p(0.0, 100.0), 9.0, 0.0).unwrap();
    assert_eq!((kind, point), (SnapKind::EdgeEnd, p(0.0, 100.0)));
}

#[test]
fn axis_lines_are_found_where_nothing_else_is() {
    let view = View::new(vec![wires(
        1,
        &[[p(0.0, 300.0), p(1000.0, 300.0)]],
        &[p(0.0, 0.0)],
    )]);
    // On the world X axis, away from any edge.
    let (kind, point) = view.snap_near(p(600.0, 0.0), 0.0, 3.0).unwrap();
    assert_eq!(kind, SnapKind::AxisLine);
    assert!((point - p(600.0, 0.0)).length() < 1e-6);
    // The parallel through a reference point, y = 150, offered when given.
    let (px, _) = view.camera.project(p(600.0, 150.0), view.size).unwrap();
    let mut query = SnapQuery::new(px, view.size, 14.0);
    assert!(snap(&view.scene, &view.camera, &query).is_none());
    query.reference = Some(p(100.0, 150.0));
    let s = snap(&view.scene, &view.camera, &query).unwrap();
    assert_eq!(s.kind, SnapKind::AxisLine);
    assert!((s.point - p(600.0, 150.0)).length() < 1e-6);
    // Under a block the axis is there for drawing. Whoever measures means the block, and beside it the axis again.
    let (low, high) = (
        DVec3::new(500.0, -200.0, 100.0),
        DVec3::new(900.0, 200.0, 300.0),
    );
    let mut view = view;
    let block = Arc::new(box_mesh(low, high));
    view.scene
        .insert(SceneItem::new(2, block, Frame::WORLD, [1.0; 3]));
    for (x, aids_behind, kind, z) in [
        (620.0, true, SnapKind::AxisLine, 0.0),
        (620.0, false, SnapKind::Face, 300.0),
        (300.0, false, SnapKind::AxisLine, 0.0),
    ] {
        let (px, _) = view.camera.project(p(x, 0.0), view.size).unwrap();
        let input = PointInput {
            aids_behind,
            ..PointInput::default()
        };
        let found = resolve_point(&view.scene, &view.camera, view.size, px, &input);
        assert_eq!(found.snap.map(|snap| snap.kind), Some(kind), "{x}");
        assert!((found.point.z - z).abs() < 1e-6, "{x}: {found:?}");
    }
}

/// From above the upper and the lower edge of a block lie at one place in the picture. The upper one is seen.
#[test]
fn of_points_at_one_place_the_nearer_one_is_meant() {
    let block = |x: f64| {
        let mesh = box_mesh(
            DVec3::new(x, 0.0, 0.0),
            DVec3::new(x + 100.0, 5000.0, 200.0),
        );
        SceneItem::new(1 + x as u64, Arc::new(mesh), Frame::WORLD, [1.0; 3])
    };
    let view = View::new(vec![block(0.0), block(700.0)]);
    for x in [0.0, 100.0, 700.0, 800.0] {
        for (y, kind) in [(1234.0, SnapKind::OnEdge), (0.0, SnapKind::EdgeEnd)] {
            let (got, point) = view.snap_near(p(x, y), 0.0, 0.0).unwrap();
            assert_eq!((got, point.z), (kind, 200.0), "{x} {y}");
        }
    }
}

/// A few pixels beside 0;0;0 the point is that one, and not one on an axis. A corner there goes before it.
#[test]
fn the_origin_is_caught_like_a_corner() {
    let line = [p(300.0, 300.0), p(1000.0, 300.0)];
    let beside = View::new(vec![wires(1, &[line], &[p(-300.0, -300.0)])]);
    let there = View::new(vec![wires(1, &[line, [p(0.0, 0.0), p(300.0, 300.0)]], &[])]);
    for (view, kind) in [(beside, SnapKind::Origin), (there, SnapKind::EdgeEnd)] {
        let found = view.snap_near(DVec3::ZERO, 4.0, 7.0);
        assert_eq!(found, Some((kind, DVec3::ZERO)));
    }
}

/// The width and the height of a timber from 3000;0;0, in the view that a new drawing has.
#[test]
fn a_measure_follows_the_pointer_along_its_own_line() {
    let from = p(3000.0, 0.0);
    // An edge that ends 2400 above the start, but 500 beside the line up.
    let [low, high] = [0.0, 2400.0].map(|z| DVec3::new(3500.0, 0.0, z));
    let mut view = View::new(vec![wires(1, &[[low, high]], &[p(0.0, 0.0)])]);
    // The height of a timber along +Y that rises 3 in 5.
    let leaning = DVec3::new(0.0, -0.6, 0.8);
    let find = |view: &View, way: DVec3, over: DVec3| {
        let input = PointInput {
            from: Some(from),
            lock: Some(LockDirection::Edge {
                a: DVec3::ZERO,
                b: way,
            }),
            measures: true,
            ..PointInput::default()
        };
        let (cursor, _) = view.camera.project(over, view.size).unwrap();
        let found = resolve_point(&view.scene, &view.camera, view.size, cursor, &input);
        ((found.point - from).dot(way), found)
    };
    for projection in [Projection::Parallel, Projection::Perspective] {
        view.camera.projection = projection;
        view.camera.set_view(StandardView::Isometric);
        view.camera.fit(&view.scene.corners(), view.size);
        for (way, over, size, is_caught) in [
            // In the open, in whole millimetres and on both sides.
            (DVec3::Z, from + DVec3::Z * 640.3, 640.0, false),
            (DVec3::Z, from - DVec3::Z * 640.3, -640.0, false),
            (DVec3::NEG_X, from - DVec3::X * 720.0, 720.0, false),
            (leaning, from + leaning * 640.0, 640.0, false),
            // A corner says its height, wherever it is.
            (DVec3::Z, high, 2400.0, true),
        ] {
            let (found, at) = find(&view, way, over);
            assert!((found - size).abs() < 1e-6, "{way} {over}: {found}");
            assert_eq!((at.snap.is_some(), at.is_blind), (is_caught, false));
        }
        // The edge has the pointer in front of it, but does not say how high.
        let (found, at) = find(&view, DVec3::Z, low.lerp(high, 0.3));
        assert!(at.snap.is_none() && found != 720.0, "{found}");
    }
    // Seen from above no place says how high something is.
    view.camera.set_view(StandardView::Top);
    view.camera.projection = Projection::Parallel;
    let (_, at) = find(&view, DVec3::Z, from + DVec3::Y * 200.0);
    assert!(at.is_blind);
    let (found, at) = find(&view, DVec3::Y, from + DVec3::Y * 200.0);
    assert!((found - 200.0).abs() < 1e-6 && !at.is_blind);
}

/// Its cuts may still take the place away. What stands behind it stays hidden, and it can be chosen.
#[test]
fn a_part_without_its_cuts_gives_no_point() {
    let slab = |id: u64, height: f64, unfinished: bool| {
        let corners = [(0.0, 0.0), (800.0, 0.0), (800.0, 600.0), (0.0, 600.0)];
        let corners = corners.map(|(x, y)| DVec3::new(x, y, height));
        let mesh = Mesh {
            positions: corners.to_vec(),
            normals: vec![DVec3::Z; 4],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            triangle_faces: vec![0, 0],
            edges: vec![corners.iter().chain(&corners[..1]).copied().collect()],
        };
        SceneItem {
            unfinished,
            ..SceneItem::new(id, Arc::new(mesh), Frame::WORLD, [1.0; 3])
        }
    };
    for unfinished in [true, false] {
        let view = View::new(vec![slab(1, 100.0, unfinished), slab(2, 0.0, false)]);
        for place in [
            p(800.0, 600.0),
            p(800.0, 250.0),
            p(400.0, 300.0),
            p(300.0, 200.0),
        ] {
            let (cursor, _) = view.camera.project(place, view.size).unwrap();
            // Just inside, so that the ray meets the upper one.
            let cursor = cursor + DVec2::new(-1.0, 1.0);
            let input = PointInput {
                snap_kinds: SnapKinds::ALL.without(SnapKind::AxisLine),
                ..PointInput::default()
            };
            let found = resolve_point(&view.scene, &view.camera, view.size, cursor, &input);
            let on = found.snap.and_then(|snap| snap.item);
            assert_eq!(found.unfinished, unfinished, "{place}: {found:?}");
            assert_eq!(on, (!unfinished).then_some(1), "{place}");
            let kinds = SnapKinds::ALL;
            let clicked = pick_report(&view.scene, &view.camera, cursor, view.size, 14.0, kinds);
            let clicked = clicked.unwrap();
            assert_eq!((clicked.item, clicked.unfinished), (1, unfinished));
            assert_eq!(clicked.snap.is_none(), unfinished, "{place}");
        }
    }
}

#[test]
fn a_cut_end_still_offers_its_section_corner() {
    // The edges stop at x = 800 (a mitred end lost its corner); the bounds reach x = 1000.
    let view = View::new(vec![wires(
        1,
        &[
            [p(0.0, 0.0), p(800.0, 0.0)],
            [p(0.0, 200.0), p(800.0, 200.0)],
        ],
        &[p(1000.0, 0.0), p(1000.0, 200.0), p(0.0, 0.0)],
    )]);
    let (kind, point) = view.snap_near(p(1000.0, 200.0), 3.0, 3.0).unwrap();
    assert_eq!((kind, point), (SnapKind::SectionCorner, p(1000.0, 200.0)));
    // Where an edge end already is a corner it keeps the kind of the edge end.
    let (kind, _) = view.snap_near(p(0.0, 200.0), 2.0, 2.0).unwrap();
    assert_eq!(kind, SnapKind::EdgeEnd);
}

/// An L of 400 x 200 with 100 x 200 on top of it at the left. The areas are 4 to 1 and their middles (200, 100) and
/// (50, 300), so the centre of the whole is at (170, 140).
#[test]
fn a_face_offers_the_centre_of_its_area_unless_it_is_cut_away() {
    let mut mesh = Mesh::default();
    for [(left, low), (right, high)] in
        [[(0.0, 0.0), (400.0, 200.0)], [(0.0, 200.0), (100.0, 400.0)]]
    {
        let first = u32::try_from(mesh.positions.len()).unwrap();
        let corners = [(left, low), (right, low), (right, high), (left, high)];
        mesh.positions.extend(corners.map(|(x, y)| p(x, y)));
        for corners in [[0, 1, 2], [0, 2, 3]] {
            mesh.triangles.push(corners.map(|corner| first + corner));
            mesh.triangle_faces.push(7);
        }
    }
    let item = SceneItem::new(1, Arc::new(mesh), Frame::WORLD, [1.0; 3]);
    let mut view = View::new(vec![item]);
    let centre = p(170.0, 140.0);
    let (kind, point) = view.snap_near(centre, -7.0, 5.0).unwrap();
    assert_eq!(kind, SnapKind::FaceCentre);
    assert!(point.distance(centre) < 1e-9, "{point}");
    // Farther away than the search goes, the place under the pointer counts.
    let (kind, point) = view.snap_near(centre, -30.0, 0.0).unwrap();
    assert!(kind == SnapKind::Face && point.distance(centre) > 1.0);
    // What lies beyond X = 169 is gone, and the centre with it.
    let section = Section::new(p(169.0, 0.0), DVec3::X);
    view.scene.set_section(section);
    let (kind, _) = view.snap_near(centre, -7.0, 5.0).unwrap();
    assert_eq!(kind, SnapKind::Face);
}
