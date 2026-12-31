//! Bodies without a hollow side: a box and what planes leave of it.

use std::collections::BTreeMap;

use glam::DVec3;

use crate::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece, Surface};
use crate::{Brep, Frame, Plane, Result};

/// A corner this near to a plane lies in it, in millimetres.
const IN_PLANE: f64 = 1e-7;
/// The tolerance that such a body has as a boundary.
const TOLERANCE: f64 = 1e-3;

/// A convex body with flat faces.
#[derive(Debug, Clone, PartialEq)]
pub struct Convex {
    corners: Vec<DVec3>,
    faces: Vec<Side>,
}

#[derive(Debug, Clone, PartialEq)]
struct Side {
    /// It looks out of the body.
    normal: DVec3,
    /// Places in the list of corners, counter-clockwise as seen from outside.
    ring: Vec<usize>,
}

impl Convex {
    /// The box between two corners, or `None` if it has no inside.
    pub fn block(low: DVec3, high: DVec3) -> Option<Self> {
        let size = high - low;
        if !(size.is_finite() && low.is_finite() && size.min_element() > IN_PLANE) {
            return None;
        }
        let corners = (0..8u8).map(|at| {
            let pick = |bit: u8, low: f64, high: f64| if at & bit == 0 { low } else { high };
            DVec3::new(
                pick(1, low.x, high.x),
                pick(2, low.y, high.y),
                pick(4, low.z, high.z),
            )
        });
        let faces = [
            (DVec3::NEG_X, [0, 4, 6, 2]),
            (DVec3::X, [1, 3, 7, 5]),
            (DVec3::NEG_Y, [0, 1, 5, 4]),
            (DVec3::Y, [2, 6, 7, 3]),
            (DVec3::NEG_Z, [0, 2, 3, 1]),
            (DVec3::Z, [4, 5, 7, 6]),
        ];
        let faces = faces.map(|(normal, ring)| Side {
            normal,
            ring: ring.to_vec(),
        });
        Some(Self {
            corners: corners.collect(),
            faces: faces.to_vec(),
        })
    }

    /// What lies behind a plane, on the side its normal does not point to; `None` if nothing does.
    pub fn behind(&self, plane: &Plane) -> Option<Self> {
        let heights = self.corners.iter().map(|corner| {
            let height = plane.signed_distance(*corner);
            if height.abs() <= IN_PLANE {
                0.0
            } else {
                height
            }
        });
        let heights: Vec<f64> = heights.collect();
        if !heights.iter().any(|height| *height < 0.0) {
            return None;
        }
        if !heights.iter().any(|height| *height > 0.0) {
            return Some(self.clone());
        }
        let mut next = Self {
            corners: Vec::new(),
            faces: Vec::new(),
        };
        // A corner that stays has its own number twice, one on an edge that is cut those of its ends.
        let mut places = BTreeMap::<(usize, usize), usize>::new();
        // The edges of the new face, from each corner to the next.
        let mut rim = BTreeMap::<usize, usize>::new();
        for face in &self.faces {
            let mut ring: Vec<(usize, bool)> = Vec::new();
            let onwards = face.ring.iter().cycle().skip(1);
            for (a, b) in face.ring.iter().copied().zip(onwards.copied()) {
                let (from, to) = (*self.corners.get(a)?, *self.corners.get(b)?);
                let (up, down) = (*heights.get(a)?, *heights.get(b)?);
                let mut place = |key: (usize, usize), point: DVec3| {
                    *places.entry(key).or_insert_with(|| {
                        next.corners.push(point);
                        next.corners.len() - 1
                    })
                };
                if up <= 0.0 {
                    ring.push((place((a, a), from), up == 0.0));
                }
                if up * down < 0.0 {
                    let at = from + (to - from) * (up / (up - down));
                    ring.push((place((a.min(b), a.max(b)), at), true));
                }
            }
            if ring.len() < 3 || ring.iter().all(|(_, in_plane)| *in_plane) {
                continue;
            }
            let onwards = ring.iter().cycle().skip(1);
            for ((a, first), (b, second)) in ring.iter().zip(onwards) {
                if *first && *second {
                    rim.insert(*b, *a);
                }
            }
            next.faces.push(Side {
                normal: face.normal,
                ring: ring.into_iter().map(|(place, _)| place).collect(),
            });
        }
        let start = *rim.keys().next()?;
        let mut ring = vec![start];
        while let Some(on) = ring.last().and_then(|last| rim.get(last)) {
            if *on == start || ring.len() > rim.len() {
                break;
            }
            ring.push(*on);
        }
        if ring.len() != rim.len() || ring.len() < 3 {
            return None;
        }
        next.faces.push(Side {
            normal: plane.normal(),
            ring,
        });
        Some(next)
    }

    /// What lies in front of a plane, on the side its normal points to.
    pub fn in_front(&self, plane: &Plane) -> Option<Self> {
        self.behind(&Plane::new(plane.origin(), -plane.normal()).ok()?)
    }

    pub fn corners(&self) -> &[DVec3] {
        &self.corners
    }

    /// The planes it lies behind.
    pub fn planes(&self) -> impl Iterator<Item = Plane> + '_ {
        self.faces.iter().filter_map(|face| {
            let corner = self.corners.get(*face.ring.first()?)?;
            Plane::new(*corner, face.normal).ok()
        })
    }

    /// The normal of each face, which looks out of the body, and its corners counter-clockwise as seen from outside.
    pub fn faces(&self) -> impl Iterator<Item = (DVec3, Vec<DVec3>)> + '_ {
        self.faces.iter().map(|face| {
            let ring = face.ring.iter().filter_map(|at| self.corners.get(*at));
            (face.normal, ring.copied().collect())
        })
    }

    /// How thin it is, measured square to one of its faces.
    pub fn thinnest(&self) -> f64 {
        let depth = |plane: Plane| {
            let depths = self.corners.iter().map(|own| -plane.signed_distance(*own));
            depths.fold(0.0, f64::max)
        };
        self.planes().map(depth).reduce(f64::min).unwrap_or(0.0)
    }

    /// How far a point lies outside of it; 0 if it does not.
    pub fn distance(&self, point: DVec3) -> f64 {
        let mut planes = self.planes();
        if planes.all(|plane| plane.signed_distance(point) <= 0.0) {
            return 0.0;
        }
        let to_face = |face: &Side| {
            let ring = face.ring.iter().filter_map(|at| self.corners.get(*at));
            let ring: Vec<DVec3> = ring.copied().collect();
            let onwards = ring.iter().cycle().skip(1);
            let (mut is_over, mut to_edge) = (true, f64::INFINITY);
            for (a, b) in ring.iter().zip(onwards) {
                let (edge, own) = (*b - *a, point - *a);
                is_over &= face.normal.dot(edge.cross(own)) >= 0.0;
                let along = own.dot(edge) / edge.length_squared().max(f64::MIN_POSITIVE);
                to_edge = to_edge.min(own.distance(edge * along.clamp(0.0, 1.0)));
            }
            match ring.first() {
                Some(corner) if is_over => face.normal.dot(point - *corner).abs(),
                _ => to_edge,
            }
        };
        let faces = self.faces.iter().map(to_face);
        faces.fold(f64::INFINITY, f64::min)
    }

    pub fn volume(&self) -> f64 {
        let Some(tip) = self.corners.first() else {
            return 0.0;
        };
        let pyramid = |face: &Side| {
            let corners = face
                .ring
                .iter()
                .filter_map(|place| self.corners.get(*place));
            let corners: Vec<DVec3> = corners.map(|corner| *corner - *tip).collect();
            fan(&corners)
        };
        self.faces.iter().map(pyramid).sum()
    }

    /// Its volume and its middle.
    pub fn bulk(&self) -> (f64, DVec3) {
        let Some(tip) = self.corners.first() else {
            return (0.0, DVec3::ZERO);
        };
        let mut all = (0.0, DVec3::ZERO);
        for face in &self.faces {
            let corners = face.ring.iter();
            let corners = corners.filter_map(|place| self.corners.get(*place));
            let corners: Vec<DVec3> = corners.map(|corner| *corner - *tip).collect();
            let Some((first, rest)) = corners.split_first() else {
                continue;
            };
            for pair in rest.windows(2) {
                if let [a, b] = pair {
                    let own = first.cross(*a).dot(*b) / 6.0;
                    all = (all.0 + own, all.1 + (*first + *a + *b) / 4.0 * own);
                }
            }
        }
        let (volume, moment) = all;
        if volume > 0.0 {
            (volume, *tip + moment / volume)
        } else {
            (0.0, *tip)
        }
    }

    /// The same body as a boundary.
    pub fn brep(&self) -> Result<Brep> {
        let number = |place: usize| u32::try_from(place).unwrap_or(u32::MAX);
        let corner = |place: usize| self.corners.get(place).copied().unwrap_or_default();
        let mut brep = Brep {
            tolerance: TOLERANCE,
            vertices: self.corners.clone(),
            ..Brep::default()
        };
        let mut edges = BTreeMap::<(usize, usize), u32>::new();
        for face in &self.faces {
            let onwards = face.ring.iter().cycle().skip(1);
            let mut ring = Vec::new();
            let mut along = DVec3::ZERO;
            for (a, b) in face.ring.iter().copied().zip(onwards.copied()) {
                let (from, to) = (a.min(b), a.max(b));
                let way = corner(to) - corner(from);
                if way.length() > along.length() {
                    along = way;
                }
                let edge = *edges.entry((from, to)).or_insert_with(|| {
                    brep.edges.push(Edge {
                        curve: Curve::Line {
                            origin: corner(from),
                            direction: way.normalize_or_zero(),
                        },
                        range: [0.0, way.length()],
                        vertices: [number(from), number(to)],
                    });
                    number(brep.edges.len() - 1)
                });
                ring.push(EdgeUse {
                    edge,
                    forward: a < b,
                });
            }
            let origin = face
                .ring
                .first()
                .map_or(DVec3::ZERO, |place| corner(*place));
            brep.faces.push(Face {
                surface: Surface::Plane(Frame::new(origin, along, face.normal.cross(along))?),
                forward: true,
                loops: vec![Loop::Edges(ring)],
            });
        }
        brep.pieces.push(Piece {
            shells: vec![(0..number(brep.faces.len())).collect()],
        });
        Ok(brep)
    }
}

/// The volume between the origin and a flat outline, positive if the outline runs counter-clockwise
/// as seen from the far side.
pub(crate) fn fan(corners: &[DVec3]) -> f64 {
    let Some((first, rest)) = corners.split_first() else {
        return 0.0;
    };
    let pairs = rest.iter().zip(rest.iter().skip(1));
    pairs.map(|(a, b)| first.dot(a.cross(*b))).sum::<f64>() / 6.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_leave_the_volumes_derived_by_hand() {
        let block = Convex::block(DVec3::ZERO, DVec3::new(100.0, 60.0, 40.0)).unwrap();
        let plane = |origin: [f64; 3], normal: [f64; 3]| {
            Plane::new(DVec3::from(origin), DVec3::from(normal)).unwrap()
        };
        // Each row: planes, what they leave, and the faces, edges and corners of it.
        let cases: [(&str, Vec<Plane>, f64, [usize; 3]); 5] = [
            ("nothing cut", vec![], 240_000.0, [6, 12, 8]),
            // The plane touches the box along an edge and takes nothing.
            (
                "touched at an edge",
                vec![plane([100.0, 0.0, 40.0], [1.0, 0.0, 1.0])],
                240_000.0,
                [6, 12, 8],
            ),
            // From edge to edge: half of it, a wedge.
            (
                "through two edges",
                vec![plane([0.0, 0.0, 40.0], [40.0, 0.0, 100.0])],
                120_000.0,
                [5, 9, 6],
            ),
            // One corner off by 30 each way: 30^3 / 6 = 4500 less.
            (
                "a corner",
                vec![plane([70.0, 60.0, 40.0], [1.0, 1.0, 1.0])],
                235_500.0,
                [7, 15, 10],
            ),
            // A step of 30 x 60 x 10.
            (
                "a box in the corner",
                vec![
                    plane([70.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
                    plane([0.0, 0.0, 30.0], [0.0, 0.0, -1.0]),
                ],
                18_000.0,
                [6, 12, 8],
            ),
        ];
        for (name, planes, volume, counts) in cases {
            let body = planes
                .iter()
                .try_fold(block.clone(), |body, plane| body.behind(plane))
                .unwrap();
            assert!(
                (body.volume() - volume).abs() < 1e-6,
                "{name}: {}",
                body.volume()
            );
            let brep = body.brep().unwrap();
            let found = [brep.faces.len(), brep.edges.len(), brep.vertices.len()];
            assert_eq!(found, counts, "{name}");
            assert!(brep.is_closed(), "{name}");
        }
        let gone = plane([-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert_eq!(block.behind(&gone), None);
        assert_eq!(Convex::block(DVec3::ZERO, DVec3::new(1.0, 0.0, 1.0)), None);
    }
}
