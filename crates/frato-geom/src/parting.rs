//! What a straight line leaves of a flat outline with holes.

use glam::{DVec2, DVec3};

use crate::region::contains;
use crate::{Aabb, Convex, GeomError, Mesh, POINT_TOLERANCE, Plane, Region, Result};

/// A corner this near to the line lies in it, in millimetres.
const IN_LINE: f64 = 1e-7;

/// A place where the outline goes through the line: how far along, and how fast that changes just behind the line. The
/// second tells apart two edges that meet in a corner on the line.
type Place = (f64, f64);

/// A stretch of the outline behind the line, from where it comes to where it leaves.
struct Stretch {
    corners: Vec<DVec2>,
    from: Place,
    to: Place,
}

/// What of a flat polygon in space lies behind a plane.
fn clipped(ring: &[DVec3], plane: &Plane) -> Vec<DVec3> {
    let mut left = Vec::new();
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let (from, to) = (plane.signed_distance(*a), plane.signed_distance(*b));
        if from <= 0.0 {
            left.push(*a);
        }
        if from.min(to) < 0.0 && from.max(to) > 0.0 {
            left.push(*a + (*b - *a) * (from / (from - to)));
        }
    }
    left
}

impl Mesh {
    /// The smallest box around what planes leave of the surface, each of its points `placed` first; `None` if nothing is
    /// left. What lies in front of a plane goes.
    pub fn box_behind(&self, placed: impl Fn(DVec3) -> DVec3, planes: &[Plane]) -> Option<Aabb> {
        let points: Vec<DVec3> = self.positions.iter().map(|point| placed(*point)).collect();
        let left = self.triangles.iter().flat_map(|corners| {
            let corners = corners
                .iter()
                .filter_map(|index| points.get(usize::try_from(*index).ok()?));
            let triangle: Vec<DVec3> = corners.copied().collect();
            planes
                .iter()
                .fold(triangle, |left, plane| clipped(&left, plane))
        });
        Aabb::around(left)
    }
}

impl Region {
    /// The corners of the smallest box around what planes leave of a plate with this outline, between two heights;
    /// `None` if nothing is left. What lies in front of a plane goes.
    pub fn box_behind(&self, heights: (f64, f64), planes: &[Plane]) -> Option<(DVec3, DVec3)> {
        let start = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
        let (low, high) = self
            .outer()
            .iter()
            .fold(start, |(l, h), corner| (l.min(*corner), h.max(*corner)));
        let block = Convex::block(low.extend(heights.0), high.extend(heights.1))?;
        let left = planes
            .iter()
            .try_fold(block, |left, plane| left.behind(plane))?;
        // The farthest point is a corner of what the planes leave, or it stands on an edge of the outline.
        let is_inside = |corner: DVec2| {
            let mut holes = self.holes().iter();
            contains(self.outer(), corner) && !holes.any(|hole| contains(hole, corner))
        };
        let corners = left.corners().iter().copied();
        let mut found: Vec<DVec3> = corners.filter(|at| is_inside(at.truncate())).collect();
        for ring in std::iter::once(self.outer()).chain(self.holes().iter().map(Vec::as_slice)) {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let wall = [
                    a.extend(heights.0),
                    b.extend(heights.0),
                    b.extend(heights.1),
                    a.extend(heights.1),
                ];
                found.extend(
                    planes
                        .iter()
                        .fold(wall.to_vec(), |wall, plane| clipped(&wall, plane)),
                );
            }
        }
        let first = *found.first()?;
        let around = found
            .iter()
            .fold((first, first), |(l, h), at| (l.min(*at), h.max(*at)));
        Some(around)
    }

    /// The parts that lie behind a line, on the side its normal does not point to. An outline with an inward corner
    /// may come apart into several; a hole on the line becomes part of the edge.
    pub fn behind(&self, point: DVec2, normal: DVec2) -> Result<Vec<Self>> {
        let normal = normal.try_normalize().ok_or(GeomError::DegenerateFrame)?;
        let along = normal.perp();
        let depth = |corner: DVec2| {
            let depth = normal.dot(point - corner);
            if depth.abs() <= IN_LINE { 0.0 } else { depth }
        };
        // Where the edge from a corner behind the line to one that is not behind it reaches the line.
        let crossing = |inner: DVec2, other: DVec2| {
            let (deep, beyond) = (depth(inner), depth(other));
            let at = if beyond == 0.0 {
                other
            } else {
                inner + (other - inner) * (deep / (deep - beyond))
            };
            (at, (along.dot(at), along.dot(inner - at) / deep))
        };

        let mut stretches: Vec<Stretch> = Vec::new();
        let mut holes: Vec<Vec<DVec2>> = Vec::new();
        for (at, ring) in std::iter::once(self.outer())
            .chain(self.holes().iter().map(Vec::as_slice))
            .enumerate()
        {
            let behind = ring.iter().filter(|corner| depth(**corner) > 0.0).count();
            if behind == ring.len() {
                if at == 0 {
                    return Ok(vec![self.clone()]);
                }
                holes.push(ring.to_vec());
            }
            if behind == 0 && at == 0 {
                return Ok(Vec::new());
            }
            if behind == 0 || behind == ring.len() {
                continue;
            }
            let Some(first) = ring.iter().position(|corner| depth(*corner) <= 0.0) else {
                continue;
            };
            let corners = ring.iter().cycle().skip(first).copied();
            let edges = corners.clone().zip(corners.skip(1)).take(ring.len());
            let mut open: Option<(Vec<DVec2>, Place)> = None;
            for (a, b) in edges {
                match (depth(a) > 0.0, depth(b) > 0.0) {
                    (false, true) => {
                        let (at, place) = crossing(b, a);
                        open = Some((vec![at, b], place));
                    }
                    (true, true) => {
                        if let Some((corners, _)) = &mut open {
                            corners.push(b);
                        }
                    }
                    (true, false) => {
                        let (at, to) = crossing(a, b);
                        if let Some((mut corners, from)) = open.take() {
                            corners.push(at);
                            stretches.push(Stretch { corners, from, to });
                        }
                    }
                    (false, false) => {}
                }
            }
        }

        // The wood lies to the left of its outline. So along the line it goes on from where one stretch leaves to where
        // the next one comes.
        let froms = stretches.iter().enumerate().map(|(k, s)| (s.from, true, k));
        let tos = stretches.iter().enumerate().map(|(k, s)| (s.to, false, k));
        let mut places: Vec<(Place, bool, usize)> = froms.chain(tos).collect();
        places.sort_by(|((a, m), ..), ((b, n), ..)| a.total_cmp(b).then(m.total_cmp(n)));
        let mut next = vec![None; stretches.len()];
        for pair in places.chunks(2) {
            let [(_, false, leaves), (_, true, comes)] = pair else {
                return Err(GeomError::SelfIntersecting);
            };
            if let Some(next) = next.get_mut(*leaves) {
                *next = Some(*comes);
            }
        }
        let mut rings: Vec<Vec<DVec2>> = Vec::new();
        for start in 0..stretches.len() {
            let mut ring: Vec<DVec2> = Vec::new();
            let mut at = start;
            while let Some(on) = next.get_mut(at).and_then(Option::take) {
                let corners = stretches.get(at).map(|stretch| stretch.corners.as_slice());
                for corner in corners.unwrap_or_default() {
                    if (ring.last()).is_none_or(|last| last.distance(*corner) >= POINT_TOLERANCE) {
                        ring.push(*corner);
                    }
                }
                at = on;
            }
            while let [first, .., last] = ring.as_slice()
                && first.distance(*last) < POINT_TOLERANCE
            {
                ring.pop();
            }
            if ring.len() > 2 {
                rings.push(ring);
            }
        }
        let mut held: Vec<Vec<Vec<DVec2>>> = vec![Vec::new(); rings.len()];
        for hole in holes {
            let corner = hole.first().copied().unwrap_or_default();
            let around = rings.iter().position(|ring| contains(ring, corner));
            let around = around.and_then(|around| held.get_mut(around));
            around.ok_or(GeomError::MisplacedHole)?.push(hole);
        }
        let parts = rings.into_iter().zip(held);
        parts.map(|(ring, holes)| Self::new(ring, holes)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(corners: &[[f64; 2]]) -> Vec<DVec2> {
        corners.iter().map(|corner| DVec2::from(*corner)).collect()
    }

    /// The areas behind and in front of a line, sorted, with the number of holes of each part.
    fn parts(region: &Region, point: [f64; 2], normal: [f64; 2]) -> Vec<Vec<(f64, usize)>> {
        let (point, normal) = (DVec2::from(point), DVec2::from(normal));
        let sides = [normal, -normal].map(|normal| {
            let parts = region.behind(point, normal).unwrap();
            let parts = parts.iter();
            let parts = parts.map(|part| ((part.area() * 1e6).round() / 1e6, part.holes().len()));
            let mut parts: Vec<_> = parts.collect();
            parts.sort_by(|a, b| a.0.total_cmp(&b.0));
            parts
        });
        sides.to_vec()
    }

    #[test]
    fn a_line_parts_an_outline_with_its_holes() {
        // 100 x 60 with a hole of 20 x 20 from 40, 20: 6000 - 400.
        let holed = Region::new(
            ring(&[[0., 0.], [100., 0.], [100., 60.], [0., 60.]]),
            vec![ring(&[[40., 20.], [60., 20.], [60., 40.], [40., 40.]])],
        )
        .unwrap();
        // Two legs of 20 x 40 on a foot of 60 x 20: 1200 + 2 * 800.
        let fork = Region::new(
            ring(&[
                [0., 0.],
                [60., 0.],
                [60., 60.],
                [40., 60.],
                [40., 20.],
                [20., 20.],
                [20., 60.],
                [0., 60.],
            ]),
            Vec::new(),
        )
        .unwrap();
        // A notch that comes down to a point at 30, 30: 60 * 60 - 60 * 30 / 2.
        let pointed = ring(&[[0., 0.], [60., 0.], [60., 60.], [30., 30.], [0., 60.]]);
        let pointed = Region::new(pointed, Vec::new()).unwrap();
        type Case<'a> = (
            &'a str,
            &'a Region,
            [f64; 2],
            [f64; 2],
            Vec<Vec<(f64, usize)>>,
        );
        let cases: [Case<'_>; 9] = [
            // 30 * 60, and the rest with the hole.
            (
                "beside the hole",
                &holed,
                [30., 0.],
                [1., 0.],
                vec![vec![(1800., 0)], vec![(3800., 1)]],
            ),
            // Each half loses half of the hole.
            (
                "through the hole",
                &holed,
                [50., 0.],
                [1., 0.],
                vec![vec![(2800., 0)], vec![(2800., 0)]],
            ),
            // Along the side of the hole: 40 * 60, and 60 * 60 - 400.
            (
                "along a side of the hole",
                &holed,
                [40., 0.],
                [1., 0.],
                vec![vec![(2400., 0)], vec![(3200., 0)]],
            ),
            // Through the middle, which is that of the hole too: always one half each.
            (
                "askew through the middle",
                &holed,
                [50., 30.],
                [1., 2.],
                vec![vec![(2800., 0)], vec![(2800., 0)]],
            ),
            (
                "along an edge",
                &holed,
                [100., 0.],
                [1., 0.],
                vec![vec![(5600., 1)], vec![]],
            ),
            (
                "across the legs",
                &fork,
                [0., 40.],
                [0., 1.],
                vec![vec![(2000., 0)], vec![(400., 0), (400., 0)]],
            ),
            (
                "between legs and foot",
                &fork,
                [0., 20.],
                [0., 1.],
                vec![vec![(1200., 0)], vec![(800., 0), (800., 0)]],
            ),
            // Above the point two triangles of 30 * 30 / 2, below it 60 * 30.
            (
                "through the point of a notch",
                &pointed,
                [0., 30.],
                [0., 1.],
                vec![vec![(1800., 0)], vec![(450., 0), (450., 0)]],
            ),
            // x + y = 60 runs through two corners and the point: 60 * 60 / 2 below, 900 less above.
            (
                "corner to corner",
                &pointed,
                [60., 0.],
                [1., 1.],
                vec![vec![(1800., 0)], vec![(900., 0)]],
            ),
        ];
        for (name, region, point, normal, expected) in cases {
            assert_eq!(parts(region, point, normal), expected, "{name}");
        }
    }
}
