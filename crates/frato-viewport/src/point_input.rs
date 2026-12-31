//! Point input: what the cursor means as a point once locks and a typed distance are in play.
//! The window owns the state (it knows the running command); this module only computes.

use frato_geom::{DVec2, DVec3, POINT_TOLERANCE};

use crate::camera::{Camera, Projection, Ray};
use crate::geometry::{closest_on_line_to_ray, project_on_line};
use crate::scene::Scene;
use crate::snapping::{Snap, SnapKinds, SnapQuery, snap};
use crate::workplane::WorkPlane;

/// A direction the point is held to, starting at the `from` point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LockDirection {
    X,
    Y,
    Z,
    /// Along a picked edge.
    Edge {
        a: DVec3,
        b: DVec3,
    },
}

impl LockDirection {
    /// The unit direction; `None` for an edge of no length.
    pub fn direction(&self) -> Option<DVec3> {
        match self {
            Self::X => Some(DVec3::X),
            Self::Y => Some(DVec3::Y),
            Self::Z => Some(DVec3::Z),
            Self::Edge { a, b } => (*b - *a).try_normalize(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointInput {
    /// The point already given (first pick of a move, for example). Locks start here.
    pub from: Option<DVec3>,
    pub lock: Option<LockDirection>,
    /// The place on the lock says how wide or high something is. In the open it is the one that the cursor seems to lie
    /// on, in whole millimetres; only a caught point is carried over to the line.
    pub measures: bool,
    /// A typed distance from `from` along the lock. Positive goes towards the cursor's side of
    /// `from`, negative to the other side.
    pub typed_distance: Option<f64>,
    /// When set, a point without lock is projected onto this plane.
    pub plane: Option<WorkPlane>,
    pub snap_radius: f64,
    /// The kinds of points the cursor snaps to.
    pub snap_kinds: SnapKinds,
    /// See [`SnapQuery::aids_behind`].
    pub aids_behind: bool,
    pub respect_occlusion: bool,
}

impl Default for PointInput {
    fn default() -> Self {
        Self {
            from: None,
            lock: None,
            measures: false,
            typed_distance: None,
            plane: None,
            snap_radius: 12.0,
            snap_kinds: SnapKinds::ALL,
            aids_behind: true,
            respect_occlusion: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedPoint {
    pub point: DVec3,
    /// The snap that decided the point, if any (also when it was projected onto a lock).
    pub snap: Option<Snap>,
    /// The line the point was held to: origin and unit direction.
    pub locked_to: Option<(DVec3, DVec3)>,
    pub typed: bool,
    /// The view looks along the line that is measured on, so the cursor says nothing about the place.
    pub is_blind: bool,
    /// Only a part that is not finished says where the point is: see [`SceneItem::unfinished`](crate::SceneItem).
    pub unfinished: bool,
}

/// The sine of ten degrees. A line or a plane that is seen flatter gives no place.
const NEARLY_FLAT: f64 = 0.17;

/// The point `distance` from `from` along `dir`, on the side of `towards` (a signed distance
/// reverses the side).
pub fn point_at_distance(from: DVec3, dir: DVec3, distance: f64, towards: DVec3) -> DVec3 {
    let side = if (towards - from).dot(dir) < 0.0 {
        -1.0
    } else {
        1.0
    };
    from + dir * (side * distance)
}

/// Without a work plane a point in empty space lies in the main plane that faces the viewer: the
/// level one unless the view is nearly level itself. It goes through `through`, so that a beam
/// started on a wall plate stays at its height.
fn main_plane(camera: &Camera, through: DVec3) -> Option<WorkPlane> {
    let view = camera.forward();
    let (x, normal) = if view.z.abs() >= NEARLY_FLAT {
        (DVec3::X, DVec3::Z)
    } else if view.y.abs() >= view.x.abs() {
        (DVec3::X, DVec3::Y)
    } else {
        (DVec3::Y, DVec3::X)
    };
    WorkPlane::new(through, x, normal)
}

/// Resolves the cursor to a point: the snap point if there is one, else the point on the element
/// under the cursor, else a point in empty space (see `main_plane`). A lock then holds it to
/// a line through `from`, and a typed distance fixes it on that line.
pub fn resolve_point(
    scene: &Scene,
    camera: &Camera,
    size: DVec2,
    cursor: DVec2,
    input: &PointInput,
) -> ResolvedPoint {
    let ray = scene.ray(camera, cursor, size);
    let in_plane = |plane: &WorkPlane| match camera.projection {
        Projection::Perspective => plane.intersect_ray(&ray),
        Projection::Parallel => {
            let line = Ray {
                origin: camera.point_on_target_plane(cursor, size),
                dir: ray.dir,
            };
            plane.intersect_line(&line)
        }
    };
    let query = SnapQuery {
        respect_occlusion: input.respect_occlusion,
        reference: input.from,
        kinds: input.snap_kinds,
        aids_behind: input.aids_behind,
        ..SnapQuery::new(cursor, size, input.snap_radius)
    };
    let snapped = snap(scene, camera, &query);
    let mut unfinished = false;
    let free = match &input.plane {
        Some(plane) => in_plane(plane)
            .unwrap_or_else(|| plane.project(camera.point_on_target_plane(cursor, size))),
        None => scene
            .pick_in(&ray, camera.projection)
            .map(|hit| {
                unfinished = snapped.is_none() && scene.is_unfinished(hit.item);
                hit.point
            })
            .or_else(|| {
                // Towards the horizon a pixel means metres; no point is taken from there.
                const FAR: f64 = 20.0;
                let point = in_plane(&main_plane(camera, input.from.unwrap_or_default())?)?;
                ((point - camera.target).length() < FAR * camera.distance).then_some(point)
            })
            .unwrap_or_else(|| camera.point_on_target_plane(cursor, size)),
    };
    let cursor_point = snapped.map_or(free, |s| s.point);
    let line = input
        .from
        .zip(input.lock.as_ref().and_then(LockDirection::direction));
    let Some((from, dir)) = line else {
        return ResolvedPoint {
            point: input
                .plane
                .map_or(cursor_point, |plane| plane.project(cursor_point)),
            snap: snapped,
            locked_to: None,
            typed: false,
            is_blind: false,
            unfinished,
        };
    };
    if let Some(distance) = input.typed_distance {
        return ResolvedPoint {
            point: point_at_distance(from, dir, distance, cursor_point),
            snap: snapped,
            locked_to: Some((from, dir)),
            typed: true,
            is_blind: false,
            unfinished: false,
        };
    }
    if input.measures {
        return measure(&ray, (from, dir), snapped);
    }
    let point = match snapped {
        Some(s) => project_on_line(s.point, from, dir),
        None => closest_on_line_to_ray(&ray, from, dir)
            .unwrap_or_else(|| project_on_line(free, from, dir)),
    };
    ResolvedPoint {
        point,
        snap: snapped,
        locked_to: Some((from, dir)),
        typed: false,
        is_blind: false,
        unfinished: false,
    }
}

/// How far the cursor is along the line. An edge or a face behind it says nothing, and neither does the start.
fn measure(ray: &Ray, (from, dir): (DVec3, DVec3), snapped: Option<Snap>) -> ResolvedPoint {
    let says = |snap: &Snap| snap.kind.is_point() && snap.point.distance(from) > POINT_TOLERANCE;
    let snap = snapped.filter(says);
    let is_flat = ray.dir.cross(dir).length() < NEARLY_FLAT;
    let open = closest_on_line_to_ray(ray, from, dir).filter(|_| !is_flat);
    let whole = |point: DVec3| from + dir * (point - from).dot(dir).round();
    let caught = snap.map(|snap| project_on_line(snap.point, from, dir));
    let point = caught.or(open.map(whole));
    ResolvedPoint {
        point: point.unwrap_or(from),
        snap,
        locked_to: Some((from, dir)),
        typed: false,
        is_blind: point.is_none(),
        unfinished: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::StandardView;

    /// Parallel top view of an empty scene around the origin: pixels map to the plane z = 0.
    fn top() -> (Camera, DVec2) {
        let mut camera = Camera {
            projection: crate::camera::Projection::Parallel,
            distance: 1000.0,
            ..Camera::default()
        };
        camera.set_view(StandardView::Top);
        (camera, DVec2::new(1000.0, 800.0))
    }

    #[test]
    fn locks_and_typed_distances_hold_the_point_on_a_line() {
        let (camera, size) = top();
        let scene = Scene::new();
        let at = |p: DVec3| camera.project(p, size).unwrap().0;
        let from = DVec3::new(100.0, 0.0, 0.0);
        let edge = LockDirection::Edge {
            a: DVec3::ZERO,
            b: DVec3::new(1.0, 1.0, 0.0),
        };
        // (lock, from, cursor over this world point, typed distance, expected point)
        let cases = [
            // Along X the cursor's y is ignored.
            (
                LockDirection::X,
                from,
                DVec3::new(400.0, 50.0, 0.0),
                None,
                DVec3::new(400.0, 0.0, 0.0),
            ),
            (
                LockDirection::Y,
                from,
                DVec3::new(400.0, 50.0, 0.0),
                None,
                DVec3::new(100.0, 50.0, 0.0),
            ),
            // Along the 45 degree edge through (0,0) the foot of (400,200) is (300,300).
            (
                edge,
                DVec3::ZERO,
                DVec3::new(400.0, 200.0, 0.0),
                None,
                DVec3::new(300.0, 300.0, 0.0),
            ),
            // Typed 250: the cursor is on the +X side of `from`, then on the -X side.
            (
                LockDirection::X,
                from,
                DVec3::new(300.0, 0.0, 0.0),
                Some(250.0),
                DVec3::new(350.0, 0.0, 0.0),
            ),
            (
                LockDirection::X,
                from,
                DVec3::new(-300.0, 0.0, 0.0),
                Some(250.0),
                DVec3::new(-150.0, 0.0, 0.0),
            ),
            // A negative typed distance reverses the side.
            (
                LockDirection::X,
                from,
                DVec3::new(300.0, 0.0, 0.0),
                Some(-50.0),
                DVec3::new(50.0, 0.0, 0.0),
            ),
        ];
        for (lock, from, over, typed, expected) in cases {
            let input = PointInput {
                from: Some(from),
                lock: Some(lock),
                typed_distance: typed,
                ..PointInput::default()
            };
            let r = resolve_point(&scene, &camera, size, at(over), &input);
            assert!(
                (r.point - expected).length() < 1e-6,
                "{lock:?} {typed:?}: {:?}",
                r.point
            );
            assert_eq!(r.typed, typed.is_some());
        }
    }

    #[test]
    fn a_point_in_empty_space_lies_in_the_main_plane_that_faces_the_viewer() {
        let from = DVec3::new(500.0, 400.0, 300.0);
        // The coordinate that the view cannot tell is taken from `from`.
        for (view, normal) in [
            (StandardView::Isometric, DVec3::Z),
            (StandardView::Top, DVec3::Z),
            (StandardView::Front, DVec3::Y),
            (StandardView::Left, DVec3::X),
        ] {
            let mut camera = Camera::default();
            camera.set_view(view);
            let size = DVec2::new(1000.0, 800.0);
            let input = PointInput {
                from: Some(from),
                snap_radius: 0.0,
                ..PointInput::default()
            };
            let cursor = DVec2::new(400.0, 500.0);
            let r = resolve_point(&Scene::new(), &camera, size, cursor, &input);
            assert!((r.point - from).dot(normal).abs() < 1e-6, "{view:?}");
            let back = camera.project(r.point, size).unwrap().0;
            assert!((back - cursor).length() < 1e-6, "{view:?}");
        }
    }

    #[test]
    fn point_input_is_projected_onto_the_work_plane() {
        let (camera, size) = top();
        let cursor = camera
            .project(DVec3::new(200.0, 300.0, 0.0), size)
            .unwrap()
            .0;
        // A level plane at z = 100, and a plane through the origin leaning 45 degrees (x + z = 0).
        let level = WorkPlane::new(DVec3::new(0.0, 0.0, 100.0), DVec3::X, DVec3::Z).unwrap();
        let leaning = WorkPlane::new(DVec3::ZERO, DVec3::Y, DVec3::new(1.0, 0.0, 1.0)).unwrap();
        for (plane, expected) in [
            (level, DVec3::new(200.0, 300.0, 100.0)),
            (leaning, DVec3::new(200.0, 300.0, -200.0)),
        ] {
            let input = PointInput {
                plane: Some(plane),
                ..PointInput::default()
            };
            let r = resolve_point(&Scene::new(), &camera, size, cursor, &input);
            assert!((r.point - expected).length() < 1e-6, "{:?}", r.point);
        }
    }
}
