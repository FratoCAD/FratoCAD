#![allow(clippy::unwrap_used)] // test helpers

use std::sync::Arc;

use frato_geom::{DVec2, DVec3, Frame};
use frato_viewport::primitives::box_mesh;
use frato_viewport::{
    Camera, LassoMode, LassoShape, Projection, Scene, SceneItem, StandardView, crossing,
    lasso_select, mode_for_drag,
};

/// Boxes A, B, C in a row (x 0..100, 200..300, 400..500; y 0..100), seen from above, and a hidden D
/// inside A's place.
struct Row {
    scene: Scene,
    camera: Camera,
    size: DVec2,
}

impl Row {
    fn new() -> Self {
        let mut scene = Scene::new();
        for (id, x) in [(1, 0.0), (2, 200.0), (3, 400.0), (4, 20.0)] {
            scene.insert(SceneItem::new(
                id,
                Arc::new(box_mesh(
                    DVec3::new(x, 0.0, 0.0),
                    DVec3::new(x + 100.0, 100.0, 50.0),
                )),
                Frame::WORLD,
                [1.0; 3],
            ));
        }
        scene.set_visible(4, false);
        let size = DVec2::new(1200.0, 400.0);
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

    /// Screen point of the world point (x, y) on the ground.
    fn px(&self, x: f64, y: f64) -> DVec2 {
        self.camera
            .project(DVec3::new(x, y, 0.0), self.size)
            .unwrap()
            .0
    }

    fn rect(&self, a: (f64, f64), b: (f64, f64)) -> LassoShape {
        LassoShape::Rectangle {
            a: self.px(a.0, a.1),
            b: self.px(b.0, b.1),
        }
    }

    fn select(&self, shape: &LassoShape, mode: LassoMode) -> Vec<u64> {
        lasso_select(&self.scene, &self.camera, self.size, shape, mode)
    }

    fn cross(&self, path: &[(f64, f64)]) -> Vec<u64> {
        let pts: Vec<DVec2> = path.iter().map(|p| self.px(p.0, p.1)).collect();
        crossing(&self.scene, &self.camera, self.size, &pts)
    }
}

#[test]
fn inside_and_touched_rectangles_and_polygons() {
    let r = Row::new();
    use LassoMode::{Inside, Touched};
    let cases = [
        // wholly around A, and reaching 50 into B
        (r.rect((-10.0, -10.0), (150.0, 110.0)), Inside, vec![1]),
        (r.rect((-10.0, -10.0), (250.0, 110.0)), Inside, vec![1]),
        (r.rect((-10.0, -10.0), (250.0, 110.0)), Touched, vec![1, 2]),
        // a rectangle lying inside B's top face touches B and holds none wholly
        (r.rect((230.0, 30.0), (260.0, 60.0)), Touched, vec![2]),
        (r.rect((230.0, 30.0), (260.0, 60.0)), Inside, vec![]),
        // a triangle that cuts only C's corner; the hidden D is never taken
        (
            LassoShape::Polygon(vec![
                r.px(380.0, 90.0),
                r.px(420.0, 90.0),
                r.px(420.0, 130.0),
            ]),
            Touched,
            vec![3],
        ),
        (
            r.rect((-10.0, -10.0), (600.0, 110.0)),
            Inside,
            vec![1, 2, 3],
        ),
        // fewer than three points is no lasso
        (
            LassoShape::Polygon(vec![r.px(0.0, 0.0), r.px(500.0, 100.0)]),
            Touched,
            vec![],
        ),
    ];
    for (i, (shape, mode, expected)) in cases.into_iter().enumerate() {
        assert_eq!(r.select(&shape, mode), expected, "case {i}");
    }
}

#[test]
fn the_drag_direction_decides_inside_or_touched() {
    let (a, b) = (DVec2::new(100.0, 100.0), DVec2::new(300.0, 250.0));
    assert_eq!(mode_for_drag(a, b), LassoMode::Inside);
    assert_eq!(mode_for_drag(b, a), LassoMode::Touched);
}

#[test]
fn a_crossing_line_returns_elements_in_the_order_of_crossing() {
    let r = Row::new();
    let cases = [
        (vec![(-50.0, 50.0), (550.0, 50.0)], vec![1, 2, 3]),
        (vec![(550.0, 50.0), (-50.0, 50.0)], vec![3, 2, 1]),
        // starts inside B, runs to C
        (vec![(250.0, 50.0), (550.0, 50.0)], vec![2, 3]),
        // bends: first C, then back over A (D is hidden), B never crossed
        (
            vec![(450.0, -50.0), (450.0, 150.0), (50.0, 150.0), (50.0, -50.0)],
            vec![3, 1],
        ),
        (vec![(-50.0, 150.0), (550.0, 150.0)], vec![]),
    ];
    for (path, expected) in cases {
        assert_eq!(r.cross(&path), expected, "{path:?}");
    }
}
