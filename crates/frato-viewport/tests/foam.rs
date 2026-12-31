#![allow(clippy::unwrap_used)] // test helpers

//! Building foam without a window: how much of it there is in the end, and where it does not go.

use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame};
use frato_viewport::primitives::box_mesh;
use frato_viewport::{Camera, Foam, Nozzle, Scene, SceneItem, StandardView};

const SIZE: DVec2 = DVec2::new(800.0, 600.0);

fn camera(view: StandardView, target: DVec3, distance: f64) -> Camera {
    let mut camera = Camera {
        target,
        distance,
        ..Camera::default()
    };
    camera.set_view(view);
    camera
}

/// Holds the tube at the middle of the view for some seconds.
fn spray(foam: &mut Foam, scene: &Scene, camera: &Camera, seconds: f64, a_second: u32) {
    let nozzle = Nozzle {
        camera,
        size: SIZE,
        at: SIZE / 2.0,
    };
    for _ in 0..(seconds * f64::from(a_second)).round() as u32 {
        foam.advance(scene, 1.0 / f64::from(a_second), Some(&nozzle));
    }
}

/// Until nothing moves any more: every lump is hard after 8.5 seconds at most.
fn wait(foam: &mut Foam, scene: &Scene, a_second: u32) {
    for _ in 0..9 * a_second {
        foam.advance(scene, 1.0 / f64::from(a_second), None);
    }
    foam.finish();
}

/// The volume of a lump grows by 2.5, and that of the whole with it. When the tube closes after half a second the
/// lumps are 0.25 seconds old on the average, and have not begun to swell.
#[test]
fn foam_grows_after_the_tube_is_closed_and_comes_to_rest() {
    let scene = Scene::new();
    let camera = camera(StandardView::Isometric, DVec3::ZERO, 2000.0);
    let grown = [30, 120].map(|a_second| {
        let mut foam = Foam::new();
        spray(&mut foam, &scene, &camera, 0.5, a_second);
        foam.advance(&scene, 0.0, None);
        foam.finish();
        let fresh = foam.volume();
        assert!(!foam.is_at_rest());
        wait(&mut foam, &scene, a_second);
        let grown = foam.volume();
        let times = grown / fresh;
        assert!((2.0..3.0).contains(&times), "{fresh} became {grown}");
        assert!(foam.is_at_rest());
        let before: Vec<DVec3> = foam.corners().collect();
        wait(&mut foam, &scene, a_second);
        assert!(foam.is_at_rest() && foam.corners().eq(before));
        grown
    });
    let [few, many] = grown;
    assert!((few / many - 1.0).abs() < 0.03, "{few} and {many}");
}

/// 200 on all sides inside, of boards 22 thick, without the board in front. Seen from 2400 a fresh lump has a radius
/// below 20, and the grid of its skin half of that: so much a corner may be off a board, and no more.
#[test]
fn foam_fills_a_box_and_goes_through_none_of_its_boards() {
    let mut scene = Scene::new();
    let (low, high) = (DVec3::ZERO, DVec3::splat(200.0));
    let (out, thick) = (high + 22.0, 22.0);
    let boards = [
        (
            DVec3::new(-thick, 0.0, -thick),
            DVec3::new(0.0, out.y, out.z),
        ),
        (DVec3::new(high.x, 0.0, -thick), out),
        (
            DVec3::new(0.0, high.y, 0.0),
            DVec3::new(high.x, out.y, high.z),
        ),
        (DVec3::new(0.0, 0.0, -thick), DVec3::new(high.x, out.y, 0.0)),
        (
            DVec3::new(0.0, 0.0, high.z),
            DVec3::new(high.x, out.y, out.z),
        ),
    ];
    for (id, (min, max)) in (1..).zip(boards) {
        let mesh = Arc::new(box_mesh(min, max));
        scene.insert(SceneItem::new(id, mesh, Frame::WORLD, [0.7; 3]));
    }
    let camera = camera(StandardView::Front, high / 2.0, 2400.0);
    let mut foam = Foam::new();
    spray(&mut foam, &scene, &camera, 8.0, 60);
    wait(&mut foam, &scene, 60);
    let inside = 0.6 * (high - low).element_product();
    assert!(foam.volume() > inside, "only {}", foam.volume());
    let front = foam.corners().map(|corner| corner.y).reduce(f64::min);
    assert!(front.unwrap() < -10.0, "nothing comes out: {front:?}");
    for corner in foam.corners().filter(|corner| corner.y > 0.0) {
        let beyond = (corner - high).max(low - corner);
        assert!(beyond.max_element() < 10.0, "{corner} is behind a board");
    }
}
