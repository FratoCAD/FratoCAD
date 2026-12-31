//! Measuring on picked objects: distance with its parts, angles, areas. Plain functions; the
//! window shows the result and can use it as the next input value.
//!
//! These values come from the display meshes and the picked points. Lengths and areas that go into
//! lists or drawings come from the solid model (`CONTRIBUTING.md`, rules for the code), not from here.

use frato_geom::DVec3;

use crate::report::EdgeRef;
use crate::scene::{ItemId, Scene};
use crate::workplane::WorkPlane;

/// The distance between two points and its parts along three axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distance {
    pub length: f64,
    /// Signed parts from the first to the second point.
    pub dx: f64,
    pub dy: f64,
    pub dz: f64,
}

/// Between world points; the parts run along world X, Y and Z.
pub fn distance(a: DVec3, b: DVec3) -> Distance {
    let d = b - a;
    Distance {
        length: d.length(),
        dx: d.x,
        dy: d.y,
        dz: d.z,
    }
}

/// Between world points; the parts run along the plane's X, Y and its normal.
pub fn distance_in_plane(a: DVec3, b: DVec3, plane: &WorkPlane) -> Distance {
    let d = plane.to_local(b) - plane.to_local(a);
    Distance {
        length: d.length(),
        dx: d.x,
        dy: d.y,
        dz: d.z,
    }
}

/// The angle between two directions, and its supplement. Both lines or faces have two readings,
/// depending on which way each is taken; the window offers both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Angle {
    /// Between the directions as given, 0 to π.
    pub radians: f64,
    /// π minus that: the angle with one direction reversed.
    pub supplement: f64,
}

/// The angle between directions `a` and `b`; `None` if either is zero.
pub fn angle_between(a: DVec3, b: DVec3) -> Option<Angle> {
    let (a, b) = (a.try_normalize()?, b.try_normalize()?);
    let radians = a.dot(b).clamp(-1.0, 1.0).acos();
    Some(Angle {
        radians,
        supplement: std::f64::consts::PI - radians,
    })
}

/// Between two edges, each taken from its first to its second point.
pub fn angle_between_edges(first: &EdgeRef, second: &EdgeRef) -> Option<Angle> {
    angle_between(first.b - first.a, second.b - second.a)
}

/// Between two faces: the angle of their outward normals. For two faces of a convex solid the
/// angle inside the solid is the supplement.
pub fn angle_between_faces(
    scene: &Scene,
    first: (ItemId, u32),
    second: (ItemId, u32),
) -> Option<Angle> {
    angle_between(
        face_normal(scene, first.0, first.1)?,
        face_normal(scene, second.0, second.1)?,
    )
}

fn face_triangles(scene: &Scene, item: ItemId, face: u32) -> Option<Vec<[DVec3; 3]>> {
    let entry = scene.entry(item)?;
    let mesh = &entry.item.mesh;
    let frame = &entry.item.frame;
    let at = |i: u32| {
        mesh.positions
            .get(usize::try_from(i).ok()?)
            .map(|p| frame.point_to_world(*p))
    };
    let found: Vec<[DVec3; 3]> = mesh
        .triangles
        .iter()
        .zip(&mesh.triangle_faces)
        .filter(|(_, f)| **f == face)
        .filter_map(|([a, b, c], _)| Some([at(*a)?, at(*b)?, at(*c)?]))
        .collect();
    (!found.is_empty()).then_some(found)
}

/// The corners of the triangles of a face, for a view that shows all of it.
pub(crate) fn face_points(scene: &Scene, item: ItemId, face: u32) -> Vec<DVec3> {
    let triangles = face_triangles(scene, item, face);
    triangles.into_iter().flatten().flatten().collect()
}

/// The outward unit normal of a face, averaged over its triangles by area.
pub fn face_normal(scene: &Scene, item: ItemId, face: u32) -> Option<DVec3> {
    face_triangles(scene, item, face)?
        .iter()
        .map(|[a, b, c]| (*b - *a).cross(*c - *a))
        .sum::<DVec3>()
        .try_normalize()
}

/// The area of a face in square millimetres.
pub fn face_area(scene: &Scene, item: ItemId, face: u32) -> Option<f64> {
    Some(
        face_triangles(scene, item, face)?
            .iter()
            .map(|[a, b, c]| (*b - *a).cross(*c - *a).length() * 0.5)
            .sum(),
    )
}

/// Something the user picked to measure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Picked {
    Point(DVec3),
    Edge { a: DVec3, b: DVec3 },
    Face { item: ItemId, face: u32 },
}

impl From<&EdgeRef> for Picked {
    fn from(edge: &EdgeRef) -> Self {
        Self::Edge {
            a: edge.a,
            b: edge.b,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measurement {
    Distance(Distance),
    Angle(Angle),
    /// Length of one edge.
    Length(f64),
    Area(f64),
}

/// What measuring these picks means: two points give a distance, two edges or two faces an angle,
/// one edge its length, one face its area. Other pairs give `None`.
pub fn measure(scene: &Scene, first: &Picked, second: Option<&Picked>) -> Option<Measurement> {
    use Measurement::{Angle as A, Area, Distance as D, Length};
    match (first, second) {
        (Picked::Point(a), Some(Picked::Point(b))) => Some(D(distance(*a, *b))),
        (Picked::Edge { a, b }, None) => Some(Length(a.distance(*b))),
        (Picked::Edge { a, b }, Some(Picked::Edge { a: c, b: d })) => {
            angle_between(*b - *a, *d - *c).map(A)
        }
        (Picked::Face { item, face }, None) => face_area(scene, *item, *face).map(Area),
        (
            Picked::Face { item, face },
            Some(Picked::Face {
                item: other,
                face: other_face,
            }),
        ) => angle_between_faces(scene, (*item, *face), (*other, *other_face)).map(A),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
    use std::sync::Arc;

    use frato_geom::Frame;

    use super::*;
    use crate::primitives::box_mesh;
    use crate::scene::SceneItem;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn distance_parts_and_angles() {
        // 3-4-12 triangle: length 13.
        let d = distance(DVec3::new(1.0, 1.0, 1.0), DVec3::new(4.0, 5.0, 13.0));
        assert!(near(d.length, 13.0) && near(d.dx, 3.0) && near(d.dy, 4.0) && near(d.dz, 12.0));
        // In a plane through (0,0,10) with X along world Y: world (0,5,12) is x 5, y -0, height 2.
        let plane = WorkPlane::new(DVec3::new(0.0, 0.0, 10.0), DVec3::Y, DVec3::Z).unwrap();
        let d = distance_in_plane(
            DVec3::new(0.0, 0.0, 10.0),
            DVec3::new(0.0, 5.0, 12.0),
            &plane,
        );
        assert!(near(d.dx, 5.0) && near(d.dy, 0.0) && near(d.dz, 2.0));
        // Angles: X to (1,1,0) is 45 degrees; X to -X is 180 with a supplement of 0; zero fails.
        let a = angle_between(DVec3::X, DVec3::new(1.0, 1.0, 0.0)).unwrap();
        assert!(near(a.radians, FRAC_PI_4) && near(a.supplement, PI - FRAC_PI_4));
        let a = angle_between(DVec3::X, -DVec3::X * 3.0).unwrap();
        assert!(near(a.radians, PI) && near(a.supplement, 0.0));
        assert!(angle_between(DVec3::X, DVec3::ZERO).is_none());
    }

    #[test]
    fn faces_of_a_turned_box_have_their_area_and_angle() {
        // A 1000 x 100 x 200 box turned a quarter about Z: local X runs along world Y.
        let mut scene = Scene::new();
        let frame = Frame::new(DVec3::new(10.0, 0.0, 0.0), DVec3::Y, -DVec3::X).unwrap();
        scene.insert(SceneItem::new(
            5,
            Arc::new(box_mesh(DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0))),
            frame,
            [1.0; 3],
        ));
        // Faces: 5 is +Z (1000 x 100), 3 is local +Y (1000 x 200), 1 is local +X (100 x 200).
        let cases = [(5, 1.0e5), (3, 2.0e5), (1, 2.0e4)];
        for (face, area) in cases {
            assert!(
                near(face_area(&scene, 5, face).unwrap(), area),
                "face {face}"
            );
        }
        // Local +Y turned a quarter about Z points to world -X.
        let n = face_normal(&scene, 5, 3).unwrap();
        assert!((n - -DVec3::X).length() < 1e-9, "{n:?}");
        let angle = angle_between_faces(&scene, (5, 5), (5, 3)).unwrap();
        assert!(near(angle.radians, FRAC_PI_2));
        assert!(face_area(&scene, 5, 99).is_none() && face_area(&scene, 6, 0).is_none());
        // The dispatcher picks the measure from what was picked.
        let face = Picked::Face { item: 5, face: 5 };
        let edge = Picked::Edge {
            a: DVec3::ZERO,
            b: DVec3::new(0.0, 6.0, 8.0),
        };
        assert_eq!(measure(&scene, &face, None), Some(Measurement::Area(1.0e5)));
        assert_eq!(
            measure(&scene, &edge, None),
            Some(Measurement::Length(10.0))
        );
        assert_eq!(measure(&scene, &face, Some(&edge)), None);
    }
}
