//! The section view: a plane that takes away what lies before it, a slab that takes away what
//! lies before and behind it, or a box that takes away all around it. What is taken away is neither drawn, picked, caught by a lasso nor
//! snapped to.

use frato_geom::{Aabb, DVec3, Plane};
use serde::{Deserialize, Serialize};

use crate::camera::{Camera, Ray};
use crate::workplane::WorkPlane;

/// The face number of a [`Hit`](crate::Hit) on the area cut by the front plane of the section.
pub const FRONT_CUT: u32 = u32::MAX;
/// The same for the back plane of a slab.
pub const BACK_CUT: u32 = u32::MAX - 1;
/// No face at all: a click beside a part that only its nearest point was caught by.
pub(crate) const NO_FACE: u32 = u32::MAX - 2;

/// The same for the sides of a box: to its right, its left, above and below, as its front is seen.
const SIDE_CUTS: [u32; 4] = [NO_FACE - 1, NO_FACE - 2, NO_FACE - 3, NO_FACE - 4];

/// Most planes that a section has.
pub(crate) const MOST_PLANES: usize = 6;

/// A box is never made thinner than this, in millimetres.
const THINNEST: f64 = 1.0;

/// What lies this near to a cutting plane lies on it, in millimetres. A face that is flush with the
/// plane is not cut.
pub(crate) const FLUSH: f64 = 1e-3;

/// A cutting plane given by a point and a normal. What lies on the side of the normal is taken away,
/// so the normal points to the viewer. With a depth, what lies deeper than that is taken away too.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Section {
    front: Plane,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    depth: Option<f64>,
    /// Makes a slab a box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    across: Option<Across>,
}

/// How far a box reaches beside the point of its front, half to each side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Across {
    /// Of length 1 and in the front plane.
    right: DVec3,
    width: f64,
    height: f64,
}

impl Section {
    /// `None` for a normal of no length or for numbers that are not finite.
    pub fn new(point: DVec3, normal: DVec3) -> Option<Self> {
        let front = Plane::new(point, normal).ok()?;
        Some(Self {
            front,
            depth: None,
            across: None,
        })
    }

    /// The box with these bounds. Its front is the side that looks most in this direction. `None` if the box
    /// has no room inside.
    pub fn around(bounds: &Aabb, to_viewer: DVec3) -> Option<Self> {
        let size = bounds.size();
        let has_room = size.is_finite() && size.min_element() >= THINNEST;
        let axes = [
            (DVec3::X, size.x, (DVec3::Y, size.y, size.z)),
            (DVec3::Y, size.y, (DVec3::X, size.x, size.z)),
            (DVec3::Z, size.z, (DVec3::X, size.x, size.y)),
        ];
        let share = |axis: DVec3| axis.dot(to_viewer).abs();
        let axes = axes.into_iter().filter(|_| has_room);
        let (axis, depth, (right, width, height)) =
            axes.max_by(|a, b| share(a.0).total_cmp(&share(b.0)))?;
        let normal = if axis.dot(to_viewer) < 0.0 {
            -axis
        } else {
            axis
        };
        let front = Self::new(bounds.centre() + normal * depth * 0.5, normal)?;
        let across = Across {
            right,
            width,
            height,
        };
        Some(Self {
            across: Some(across),
            ..front.with_depth(Some(depth))
        })
    }

    /// Put together anew from what a file said, which may hold directions of no length.
    pub fn checked(self) -> Option<Self> {
        let anew = Self::new(self.point(), self.normal())?.with_depth(self.depth());
        let across = self.across.and_then(|across| {
            let right = across.right - anew.normal() * across.right.dot(anew.normal());
            let right = right.try_normalize()?;
            let size = [across.width, across.height];
            let is_sound = size.iter().all(|s| s.is_finite() && *s >= THINNEST);
            (is_sound && anew.depth().is_some()).then_some(Across { right, ..across })
        });
        Some(Self { across, ..anew })
    }

    pub fn from_plane(plane: &WorkPlane) -> Option<Self> {
        Self::new(plane.origin, plane.normal)
    }

    /// Square to the view, through the point the camera looks at.
    pub fn from_view(camera: &Camera) -> Option<Self> {
        Self::new(camera.target, -camera.forward())
    }

    /// Makes it a slab of this thickness, or a single plane again. A box stays one and gets this depth.
    pub fn with_depth(self, depth: Option<f64>) -> Self {
        Self {
            depth,
            across: self.across.filter(|_| depth.is_some()),
            ..self
        }
    }

    /// Of a box: a direction in its front, how far it reaches along that and how far square to it. The point of the
    /// section is in the middle.
    pub fn across(&self) -> Option<(DVec3, f64, f64)> {
        let across = self.across.filter(|_| self.depth().is_some())?;
        Some((across.right, across.width, across.height))
    }

    pub fn is_box(&self) -> bool {
        self.across.is_some()
    }

    /// Moved along the normal; a slab keeps its thickness. Of a box only the front moves, and not through its back.
    pub fn moved(self, by: f64) -> Self {
        let (by, depth) = match self.depth().filter(|_| self.is_box()) {
            Some(depth) => {
                let by = by.max(THINNEST - depth);
                (by, Some(depth + by))
            }
            None => (by, self.depth),
        };
        let front = Plane::new(self.point() + self.normal() * by, self.normal());
        front.map_or(self, |front| Self {
            front,
            depth,
            ..self
        })
    }

    /// Seen from the other side: a plane then keeps what it took away, a slab or a box stays where it is.
    pub fn turned(self) -> Self {
        let point = self.point() - self.normal() * self.depth().unwrap_or(0.0);
        Plane::new(point, -self.normal()).map_or(self, |front| Self { front, ..self })
    }

    pub fn point(&self) -> DVec3 {
        self.front.origin()
    }

    pub fn normal(&self) -> DVec3 {
        self.front.normal()
    }

    /// The thickness of the slab or the box; none for a single plane.
    pub fn depth(&self) -> Option<f64> {
        self.depth.filter(|depth| depth.is_finite() && *depth > 0.0)
    }

    /// The cutting planes with the face number of what they cut. The normals point to the side that
    /// is taken away.
    pub(crate) fn planes(&self) -> impl Iterator<Item = (u32, Plane)> + use<> {
        let back = self.depth().and_then(|depth| {
            let plane = Plane::new(self.point() - self.normal() * depth, -self.normal());
            Some((BACK_CUT, plane.ok()?))
        });
        let (point, normal) = (self.point(), self.normal());
        let sides = self.across.into_iter().flat_map(move |across| {
            let up = normal.cross(across.right);
            let (width, height) = (across.width * 0.5, across.height * 0.5);
            let ways = [
                (across.right, width),
                (-across.right, width),
                (up, height),
                (-up, height),
            ];
            let plane = |(way, by): (DVec3, f64)| Plane::new(point + way * by, way).ok();
            SIDE_CUTS.into_iter().zip(ways.map(plane))
        });
        let sides = sides.filter_map(|(face, plane)| Some((face, plane?)));
        std::iter::once((FRONT_CUT, self.front))
            .chain(back)
            .chain(sides)
    }

    /// The plane of a cut face, with X level.
    pub(crate) fn cut_plane(&self, face: u32) -> Option<WorkPlane> {
        let (_, plane) = self.planes().find(|(number, _)| *number == face)?;
        let level = DVec3::Z.cross(plane.normal());
        let x = if level.length() > 1e-6 {
            level
        } else {
            DVec3::X
        };
        WorkPlane::new(plane.origin(), x, plane.normal())
    }

    /// Whether a point is still there.
    pub fn keeps(&self, point: DVec3) -> bool {
        self.planes()
            .all(|(_, plane)| plane.signed_distance(point) <= FLUSH)
    }

    /// Whether nothing is left of a body inside these corners.
    pub(crate) fn hides(&self, corners: &[DVec3]) -> bool {
        self.planes().any(|(_, plane)| {
            corners
                .iter()
                .all(|corner| plane.signed_distance(*corner) >= -FLUSH)
        })
    }

    /// What is left of a segment. A segment that only touches a plane from outside is gone.
    pub fn clip_segment(&self, a: DVec3, b: DVec3) -> Option<(DVec3, DVec3)> {
        let (mut a, mut b) = (a, b);
        for (_, plane) in self.planes() {
            let (da, db) = (plane.signed_distance(a), plane.signed_distance(b));
            if da.max(db) <= FLUSH {
                continue;
            }
            if da.min(db) >= -FLUSH {
                return None;
            }
            let cut = a + (b - a) * (da / (da - db)).clamp(0.0, 1.0);
            if da > db {
                a = cut;
            } else {
                b = cut;
            }
        }
        Some((a, b))
    }

    /// What is left of a triangle: a polygon, or nothing.
    pub(crate) fn clip_triangle(&self, corners: [DVec3; 3]) -> Vec<DVec3> {
        let mut polygon = corners.to_vec();
        for (_, plane) in self.planes() {
            let mut kept = Vec::with_capacity(5);
            let next = polygon.iter().cycle().skip(1);
            for (a, b) in polygon.iter().zip(next) {
                let (da, db) = (plane.signed_distance(*a), plane.signed_distance(*b));
                if da <= FLUSH {
                    kept.push(*a);
                }
                if da.max(db) > FLUSH && da.min(db) < -FLUSH {
                    kept.push(*a + (*b - *a) * (da / (da - db)).clamp(0.0, 1.0));
                }
            }
            polygon = kept;
        }
        polygon
    }

    /// The part of a ray that runs through what is left.
    pub(crate) fn clip_ray(&self, ray: &Ray) -> Option<Span> {
        let mut span = Span::WHOLE;
        for (face, plane) in self.planes() {
            let height = plane.signed_distance(ray.origin);
            let speed = ray.dir.dot(plane.normal());
            if speed.abs() < 1e-12 {
                if height > FLUSH {
                    return None;
                }
                continue;
            }
            let meets = -height / speed;
            if speed > 0.0 {
                span.to = span.to.min(meets);
            } else if meets > span.from {
                span.from = meets;
                span.entered = Some(face);
            }
        }
        (span.from <= span.to).then_some(span)
    }
}

/// A stretch of a ray, and the cutting plane through which the ray came in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Span {
    pub from: f64,
    pub to: f64,
    pub entered: Option<u32>,
}

impl Span {
    pub const WHOLE: Self = Self {
        from: 0.0,
        to: f64::INFINITY,
        entered: None,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_and_turning_keep_the_right_side() {
        // Taken away: everything above z = 100.
        let plane = Section::new(DVec3::new(5.0, 6.0, 100.0), DVec3::Z * 3.0).unwrap();
        // The slab z 60..100.
        let slab = plane.with_depth(Some(40.0));
        // (section, heights that stay, heights that are taken away)
        let cases = [
            (plane, vec![-500.0, 99.0, 100.0], vec![101.0]),
            (plane.moved(50.0), vec![101.0, 150.0], vec![151.0]),
            (plane.turned(), vec![100.0, 900.0], vec![99.0]),
            (slab, vec![60.0, 80.0, 100.0], vec![59.0, 101.0]),
            (slab.moved(-30.0), vec![31.0, 69.0], vec![29.0, 71.0]),
            (slab.turned(), vec![61.0, 99.0], vec![59.0, 101.0]),
            // A thickness that is none makes no slab.
            (plane.with_depth(Some(-3.0)), vec![-500.0], vec![101.0]),
        ];
        for (section, stay, gone) in cases {
            for (heights, kept) in [(stay, true), (gone, false)] {
                for z in heights {
                    let point = DVec3::new(-70.0, 8.0, z);
                    assert_eq!(section.keeps(point), kept, "{section:?} at {z}");
                }
            }
        }

        // The box x 0..100, y -20..20, z 0..60, seen from the front: its front is y = -20.
        let bounds = Aabb {
            min: DVec3::new(0.0, -20.0, 0.0),
            max: DVec3::new(100.0, 20.0, 60.0),
        };
        let whole = Section::around(&bounds, DVec3::new(0.3, -0.8, 0.5)).unwrap();
        assert_eq!(whole.normal(), -DVec3::Y);
        let inside = |y: f64| {
            let at = |x, z| DVec3::new(x, y, z);
            [at(1.0, 1.0), at(99.0, 1.0), at(1.0, 59.0), at(99.0, 59.0)]
        };
        let beside = |y: f64| {
            let at = |x, z| DVec3::new(x, y, z);
            [
                at(-1.0, 30.0),
                at(101.0, 30.0),
                at(50.0, -1.0),
                at(50.0, 61.0),
            ]
        };
        // (box, how far it reaches along y): only the front moves, and the back is where it was.
        let cases = [
            (whole, -20.0, 20.0),
            (whole.moved(30.0), -50.0, 20.0),
            (whole.moved(-30.0), 10.0, 20.0),
            (whole.moved(-500.0), 19.0, 20.0),
            (whole.turned().moved(30.0), -20.0, 50.0),
            (whole.turned().checked().unwrap(), -20.0, 20.0),
        ];
        for (section, from, to) in cases {
            for y in [from + 0.5, to - 0.5] {
                assert!(
                    inside(y).iter().all(|p| section.keeps(*p)),
                    "{section:?} {y}"
                );
                assert!(
                    !beside(y).iter().any(|p| section.keeps(*p)),
                    "{section:?} {y}"
                );
            }
            for y in [from - 0.5, to + 0.5] {
                assert!(
                    !inside(y).iter().any(|p| section.keeps(*p)),
                    "{section:?} {y}"
                );
            }
        }
        // Without a depth it is a plane again, and nothing to look into is no box.
        assert!(whole.with_depth(None).keeps(DVec3::new(-9.0, 900.0, 0.0)));
        let flat = Aabb {
            max: DVec3::new(100.0, -20.0, 60.0),
            ..bounds
        };
        assert!(Section::around(&flat, DVec3::X).is_none());
        assert!(Section::new(DVec3::ZERO, DVec3::ZERO).is_none());
        assert!(Section::new(DVec3::NAN, DVec3::Z).is_none());
    }
}
