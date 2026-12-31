//! The work plane: a plane that point input is projected onto. Plain data, so the window can store
//! named planes in the document or the user profile.

use frato_geom::{DVec3, Frame, Mesh};
use serde::{Deserialize, Serialize};

use crate::camera::{Camera, Ray};
use crate::scene::{ItemId, Scene};

const MIN_LENGTH: f64 = 1e-9;

/// An origin and an orthonormal pair: `x` in the plane and the `normal`. Local Y is
/// `normal × x`, so local X, Y and the normal form a right-handed set.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WorkPlane {
    pub origin: DVec3,
    pub x: DVec3,
    pub normal: DVec3,
}

/// A plane with a name, as the window stores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedPlane {
    pub name: String,
    pub plane: WorkPlane,
}

impl WorkPlane {
    /// Builds a plane from an origin, a direction in the plane and the normal. `x_hint` is
    /// made perpendicular to the normal. `None` for zero or parallel vectors.
    pub fn new(origin: DVec3, x_hint: DVec3, normal: DVec3) -> Option<Self> {
        let normal = normal.try_normalize()?;
        let x = (x_hint - normal * x_hint.dot(normal)).try_normalize()?;
        (origin.is_finite() && x.length() > MIN_LENGTH).then_some(Self { origin, x, normal })
    }

    /// The ground plane through the origin.
    pub fn ground() -> Self {
        Self {
            origin: DVec3::ZERO,
            x: DVec3::X,
            normal: DVec3::Z,
        }
    }

    /// The plane of the screen through the view target, facing the viewer.
    pub fn from_view(camera: &Camera) -> Self {
        Self {
            origin: camera.target,
            x: camera.right(),
            normal: -camera.forward(),
        }
    }

    /// Through three points: X runs from `a` to `b`, the normal follows the right-hand rule on
    /// `a`, `b`, `c`.
    pub fn from_three_points(a: DVec3, b: DVec3, c: DVec3) -> Option<Self> {
        Self::new(a, b - a, (b - a).cross(c - a))
    }

    /// Stood upright through its origin, facing the same way as seen from above. `None` for a plane within
    /// one degree of level: which way it faces would be chance then.
    pub fn plumb(&self) -> Option<Self> {
        const ONE_DEGREE: f64 = 0.017_452; // its sine
        let level = self.normal.with_z(0.0);
        if level.length() <= ONE_DEGREE {
            return None;
        }
        Self::new(self.origin, self.x, level)
    }

    /// Laid level through its origin. X keeps its direction as seen from above.
    pub fn level(&self) -> Option<Self> {
        let laid = |x| Self::new(self.origin, x, DVec3::Z);
        // Only one of the two can be upright.
        laid(self.x).or_else(|| laid(self.y()))
    }

    /// Containing the edge `a..b` and the direction `dir`; X runs along the edge.
    pub fn from_edge_and_direction(a: DVec3, b: DVec3, dir: DVec3) -> Option<Self> {
        Self::new(a, b - a, (b - a).cross(dir))
    }

    /// The plane of a face of an element: its outward normal, through its centre, X along the
    /// longest triangle side of the face. For a face that the section has cut it is the plane of the
    /// section.
    pub fn from_face(scene: &Scene, item: ItemId, face: u32) -> Option<Self> {
        let entry = scene.entry(item)?;
        if let Some(cut) = scene.section().and_then(|section| section.cut_plane(face)) {
            return Some(cut);
        }
        let (mesh, frame) = (&entry.item.mesh, &entry.item.frame);
        let FlatFace {
            centre,
            normal,
            longest,
        } = FlatFace::of(mesh, frame, face)?;
        // Prefer the longest edge of the element that lies in the face; a diagonal of the
        // triangulation is the fallback.
        let flat = |p: DVec3| lies_in(p, centre, normal);
        let mut x = longest;
        let mut best = 0.0;
        for line in &mesh.edges {
            for pair in line.windows(2) {
                if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                    let (a, b) = (frame.point_to_world(*a), frame.point_to_world(*b));
                    if flat(a) && flat(b) && a.distance(b) > best {
                        best = a.distance(b);
                        x = b - a;
                    }
                }
            }
        }
        Self::new(centre, x, normal)
    }

    pub fn y(&self) -> DVec3 {
        self.normal.cross(self.x)
    }

    pub fn signed_distance(&self, point: DVec3) -> f64 {
        (point - self.origin).dot(self.normal)
    }

    /// The nearest point of the plane.
    pub fn project(&self, point: DVec3) -> DVec3 {
        point - self.normal * self.signed_distance(point)
    }

    /// Where a ray meets the plane, in front of its origin. `None` if parallel or behind.
    pub fn intersect_ray(&self, ray: &Ray) -> Option<DVec3> {
        let t = self.intersection(ray)?;
        (t >= 0.0).then(|| ray.at(t))
    }

    /// Where the line meets the plane, on either side of its origin.
    pub(crate) fn intersect_line(&self, line: &Ray) -> Option<DVec3> {
        Some(line.at(self.intersection(line)?))
    }

    fn intersection(&self, ray: &Ray) -> Option<f64> {
        let along = ray.dir.dot(self.normal);
        if along.abs() < 1e-12 {
            return None;
        }
        Some((self.origin - ray.origin).dot(self.normal) / along)
    }

    /// Plane coordinates (x, y) and the height above the plane.
    pub fn to_local(&self, point: DVec3) -> DVec3 {
        let d = point - self.origin;
        DVec3::new(d.dot(self.x), d.dot(self.y()), d.dot(self.normal))
    }

    pub fn to_world(&self, local: DVec3) -> DVec3 {
        self.origin + self.x * local.x + self.y() * local.y + self.normal * local.z
    }
}

fn lies_in(point: DVec3, centre: DVec3, normal: DVec3) -> bool {
    (point - centre).dot(normal).abs() < 1e-6 * (1.0 + centre.length())
}

/// A face of an element that lies in one plane, in the world.
pub(crate) struct FlatFace {
    /// The centre of its area, which need not lie on it: a face can be an L or have a hole.
    pub centre: DVec3,
    normal: DVec3,
    /// The longest side of its triangles.
    longest: DVec3,
}

impl FlatFace {
    /// `None` for a face that is not there, and for one that is bent, such as the wall of a bore.
    pub fn of(mesh: &Mesh, frame: &Frame, face: u32) -> Option<Self> {
        let own = || {
            let triangles = mesh.triangles.iter().zip(&mesh.triangle_faces);
            let own = triangles.filter(|(_, own)| **own == face);
            own.filter_map(|(corners, _)| {
                let [a, b, c] = corners.map(|i| mesh.positions.get(usize::try_from(i).ok()?));
                Some([a?, b?, c?].map(|corner| frame.point_to_world(*corner)))
            })
        };
        let (mut area_normal, mut centroid, mut weight) = (DVec3::ZERO, DVec3::ZERO, 0.0);
        let mut longest = DVec3::ZERO;
        for [a, b, c] in own() {
            let cross = (b - a).cross(c - a);
            let area = cross.length() * 0.5;
            area_normal += cross * 0.5;
            centroid += (a + b + c) / 3.0 * area;
            weight += area;
            for side in [b - a, c - b, a - c] {
                if side.length() > longest.length() {
                    longest = side;
                }
            }
        }
        (weight > MIN_LENGTH).then_some(())?;
        let (centre, normal) = (centroid / weight, area_normal.try_normalize()?);
        let is_flat = own()
            .flatten()
            .all(|corner| lies_in(corner, centre, normal));
        is_flat.then_some(Self {
            centre,
            normal,
            longest,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::primitives::box_mesh;
    use crate::scene::SceneItem;

    fn close(a: DVec3, b: DVec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn planes_from_three_points_edges_and_faces() {
        // Three points in the plane x = 5: a at (5,0,0), b along +Y, c along +Z. X runs +Y, the
        // right-hand normal of (+Y) x (+Z) is +X.
        let p = WorkPlane::from_three_points(
            DVec3::new(5.0, 0.0, 0.0),
            DVec3::new(5.0, 2.0, 0.0),
            DVec3::new(5.0, 0.0, 3.0),
        )
        .unwrap();
        assert!(close(p.x, DVec3::Y) && close(p.normal, DVec3::X) && close(p.y(), DVec3::Z));
        // An edge along X and the direction +Z make the plane y = const, normal (+X) x (+Z) = -Y.
        let p = WorkPlane::from_edge_and_direction(DVec3::ZERO, DVec3::X * 4.0, DVec3::Z).unwrap();
        assert!(close(p.x, DVec3::X) && close(p.normal, -DVec3::Y));
        // The +Z face (face 5) of a 1000 x 100 x 200 box lying at x 50: normal +Z, centre at the
        // middle of the top, local height of the face is zero.
        let mut scene = Scene::new();
        let frame = Frame::new(DVec3::new(50.0, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap();
        scene.insert(SceneItem::new(
            9,
            Arc::new(box_mesh(DVec3::ZERO, DVec3::new(1000.0, 100.0, 200.0))),
            frame,
            [1.0; 3],
        ));
        let p = WorkPlane::from_face(&scene, 9, 5).unwrap();
        assert!(close(p.normal, DVec3::Z));
        assert!(close(p.origin, DVec3::new(550.0, 50.0, 200.0)));
        assert!(p.x.dot(DVec3::X).abs() > 1.0 - 1e-9 || p.x.dot(DVec3::Y).abs() > 1.0 - 1e-9);
        // Degenerate input gives nothing instead of NaN.
        assert!(WorkPlane::from_three_points(DVec3::ZERO, DVec3::X, DVec3::X * 2.0).is_none());
        assert!(WorkPlane::from_face(&scene, 9, 77).is_none());
        // A face that is not flat, such as the wall of a bore, gives no plane.
        let mut bent = box_mesh(DVec3::ZERO, DVec3::ONE);
        bent.triangle_faces.fill(0);
        scene.insert(SceneItem::new(10, Arc::new(bent), Frame::WORLD, [1.0; 3]));
        assert!(WorkPlane::from_face(&scene, 10, 0).is_none());
    }

    #[test]
    fn planes_are_evened_out_to_plumb_and_level() {
        let origin = DVec3::new(10.0, 20.0, 30.0);
        // (X and normal of the plane, those of the plumb one, X of the level one)
        let cases = [
            // A wall along X that leans back by 3 in 4: upright it faces -Y as before.
            (
                [DVec3::X, DVec3::new(0.0, -0.8, 0.6)],
                Some([DVec3::X, -DVec3::Y]),
                DVec3::X,
            ),
            // X climbs with a slope that faces +X: seen from above that is the way it faces, and in the
            // upright plane it is straight up or down.
            (
                [DVec3::new(-0.8, 0.0, 0.6), DVec3::new(0.6, 0.0, 0.8)],
                Some([DVec3::Z, DVec3::X]),
                -DVec3::X,
            ),
            // Upright with X straight up: level takes the other direction, Y = normal × X = Y × Z.
            ([DVec3::Z, DVec3::Y], Some([DVec3::Z, DVec3::Y]), DVec3::X),
            // Level but for a hundredth in one metre, as measured points are: it faces nowhere.
            ([DVec3::X, DVec3::new(0.0, 0.01, 1.0)], None, DVec3::X),
        ];
        for ([x, normal], plumb, level) in cases {
            let plane = WorkPlane::new(origin, x, normal).unwrap();
            let is = |found: WorkPlane, x, normal| {
                found.origin == origin && close(found.x, x) && close(found.normal, normal)
            };
            assert_eq!(plane.plumb().is_some(), plumb.is_some(), "{plane:?}");
            let stands = plane.plumb().zip(plumb);
            assert!(stands.is_none_or(|(found, [x, normal])| is(found, x, normal)));
            assert!(is(plane.level().unwrap(), level, DVec3::Z), "{plane:?}");
        }
    }

    #[test]
    fn points_move_between_world_and_plane_and_rays_meet_it() {
        let p = WorkPlane::new(DVec3::new(0.0, 0.0, 100.0), DVec3::X, DVec3::Z).unwrap();
        let world = DVec3::new(30.0, -40.0, 130.0);
        assert!(close(p.to_local(world), DVec3::new(30.0, -40.0, 30.0)));
        assert!(close(p.to_world(p.to_local(world)), world));
        assert!(close(p.project(world), DVec3::new(30.0, -40.0, 100.0)));
        let down = Ray {
            origin: DVec3::new(7.0, 8.0, 500.0),
            dir: -DVec3::Z,
        };
        assert!(close(
            p.intersect_ray(&down).unwrap(),
            DVec3::new(7.0, 8.0, 100.0)
        ));
        let up = Ray {
            origin: DVec3::new(7.0, 8.0, 500.0),
            dir: DVec3::Z,
        };
        assert!(p.intersect_ray(&up).is_none(), "behind the ray origin");
    }

    #[test]
    fn named_planes_survive_storage() {
        let named = NamedPlane {
            name: "roof south".into(),
            plane: WorkPlane::new(
                DVec3::new(1.0, 2.0, 3.0),
                DVec3::X,
                DVec3::new(0.0, -1.0, 1.0),
            )
            .unwrap(),
        };
        let json = serde_json::to_string(&named).unwrap();
        assert_eq!(serde_json::from_str::<NamedPlane>(&json).unwrap(), named);
    }
}
