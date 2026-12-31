//! Finds out how a body of flat faces was cut from a box: by straight cuts, and by notches that each
//! lie between a few planes. Only what comes out exactly the same counts.

use glam::DVec3;

use crate::brep::{Curve, Loop, Surface};
use crate::convex::fan;
use crate::{Brep, Convex, Plane};

/// A notch between more planes than this is none that is found.
const MOST_PLANES: usize = 6;
/// More notches than this that overlap in one place are none that are found.
const MOST_OVERLAPS: usize = 3;
/// Directions that differ by less than this, as the sine of the angle, are the same.
const SAME_WAY: f64 = 1e-6;

/// What a body is made of a box with.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Carving {
    /// Straight cuts; what lies on the side of the normal is gone.
    pub cuts: Vec<Plane>,
    /// The planes of each notch; what lies on the side of the normals of all of them is gone.
    pub notches: Vec<Vec<Plane>>,
}

/// A face of the body.
struct Side {
    plane: Plane,
    /// Outline and holes.
    rings: Vec<Vec<DVec3>>,
    /// The edges, each with the way it runs along this face.
    edges: Vec<(u32, DVec3)>,
}

impl Carving {
    /// How the body comes out of the box between two corners, with at most so many cuts and notches
    /// together. `near` is how far the file may be rounded, in millimetres.
    ///
    /// What lies behind a face with all of the body can be cut straight. The other faces belong to
    /// notches: those of one notch meet in its inner corners. If they are the sides of a tenon that
    /// meet its shoulder, each side makes a notch of its own with the shoulder. The result is held
    /// against the body: the faces of a notch lie on its outside, no face of the body may lie inside a
    /// notch, and the volumes must agree but for the rounding.
    pub fn of(brep: &Brep, low: DVec3, high: DVec3, near: f64, most: usize) -> Option<Self> {
        let is_plain = matches!(brep.pieces.as_slice(), [piece] if piece.shells.len() == 1);
        let many = 6 + most.saturating_mul(MOST_PLANES);
        if !is_plain || !brep.is_closed() || brep.faces.len() > many {
            return None;
        }
        let inside = |v: &DVec3| (*v - low).min(high - *v).min_element() >= -near;
        if !brep.vertices.iter().all(inside) {
            return None;
        }
        let sides: Option<Vec<Side>> = (0..brep.faces.len())
            .map(|at| Side::of(brep, at, (low.x, high.x), near))
            .collect();
        let sides = sides?;
        let on_the_box = |side: &Side| {
            [DVec3::X, DVec3::Y, DVec3::Z].into_iter().any(|axis| {
                let level = if side.plane.normal().dot(axis) > 0.0 {
                    high.dot(axis)
                } else {
                    low.dot(axis)
                };
                let mut corners = side.rings.iter().flatten();
                corners.all(|corner| (corner.dot(axis) - level).abs() <= near)
            })
        };
        let mut cuts: Vec<Plane> = Vec::new();
        let mut inner: Vec<&Side> = Vec::new();
        for side in &sides {
            let ahead = |v: &DVec3| side.plane.signed_distance(*v) > near;
            if brep.vertices.iter().any(ahead) {
                inner.push(side);
            } else if !on_the_box(side) && !cuts.iter().any(|cut| side.lies_in(cut, near)) {
                cuts.push(side.plane);
            }
        }
        let mut notches = Vec::new();
        while let Some(first) = inner.pop() {
            let mut group = vec![first];
            let mut at = 0;
            while let Some(side) = group.get(at).copied() {
                let (joined, rest) = inner.into_iter().partition(|other| side.turns_in(other));
                inner = rest;
                group.extend::<Vec<&Side>>(joined);
                at += 1;
            }
            let mut planes: Vec<Plane> = Vec::new();
            // What is left between a notch and a side of the box is no wood if it is thinner than the
            // file is rounded.
            let is_skin = |plane: &Plane| {
                let edge = DVec3::select(plane.normal().cmpgt(DVec3::ZERO), low, high);
                let is_square = plane.normal().abs().max_element() == 1.0;
                is_square && plane.signed_distance(edge) >= -near
            };
            for side in &group {
                let is_known = planes.iter().any(|plane| side.lies_in(plane, near));
                if !is_known && !is_skin(&side.plane) {
                    planes.push(side.plane);
                }
            }
            match planes.as_slice() {
                [] => return None,
                // All that it left standing beside it was such a skin.
                [cut] => cuts.push(*cut),
                planes if planes.len() > MOST_PLANES => return None,
                _ => {
                    let cuts_into = |plane: &&Plane| group.iter().any(|s| s.is_behind(plane, near));
                    let (sides, ground): (Vec<&Plane>, Vec<&Plane>) =
                        planes.iter().partition(cuts_into);
                    match (ground.as_slice(), sides.as_slice()) {
                        // Its faces are the outside of the notch.
                        (_, []) => notches.push(planes),
                        // A shoulder that goes round the corner of a tenon, or all around it.
                        ([shoulder], [_, _, ..]) => {
                            notches.extend(sides.iter().map(|side| vec![**shoulder, **side]));
                        }
                        // The planes leave some of it standing.
                        _ => return None,
                    }
                }
            }
        }
        if cuts.len() + notches.len() > most {
            return None;
        }
        let found = Self { cuts, notches };
        found
            .is_the_shape_of(&sides, low, high, near)
            .then_some(found)
    }

    /// Whether it is the box itself.
    pub fn is_empty(&self) -> bool {
        self.cuts.is_empty() && self.notches.is_empty()
    }

    fn is_the_shape_of(&self, sides: &[Side], low: DVec3, high: DVec3, near: f64) -> bool {
        let block = Convex::block(low, high);
        let mut cuts = self.cuts.iter();
        let Some(rest) = block.and_then(|block| cuts.try_fold(block, |body, cut| body.behind(cut)))
        else {
            return false;
        };
        let gone: Option<Vec<_>> = self
            .notches
            .iter()
            .map(|planes| Some((within(&rest, planes)?, planes.as_slice())))
            .collect();
        let Some(gone) = gone.and_then(|gone| volume_of_all(&gone, MOST_OVERLAPS)) else {
            return false;
        };
        // Inside the box; what lies in a side of it does not count either.
        let axes = [DVec3::X, DVec3::Y, DVec3::Z];
        let inward = axes.iter().flat_map(|axis| [(low, *axis), (high, -*axis)]);
        let inward = inward.filter_map(|(corner, normal)| Plane::new(corner, normal).ok());
        let inward: Vec<Plane> = inward.collect();
        for planes in &self.notches {
            let crosses = |side: &Side| {
                let (mut inside, mut around) = (0.0, 0.0);
                for ring in &side.rings {
                    let mut planes = planes.iter().chain(&inward);
                    let ring = planes.try_fold(ring.clone(), |ring, plane| {
                        let ring = ahead(&ring, plane, near);
                        (!ring.is_empty()).then_some(ring)
                    });
                    let ring = ring.unwrap_or_default();
                    inside += area(&ring, side.plane.normal());
                    let onwards = ring.iter().cycle().skip(1);
                    around += ring
                        .iter()
                        .zip(onwards)
                        .map(|(a, b)| a.distance(*b))
                        .sum::<f64>();
                }
                // A strip as narrow as the file is rounded does not count.
                inside.abs() > near * around
            };
            if sides.iter().any(crosses) {
                return false;
            }
        }
        // Measured from a corner of the box, so that small numbers are taken from each other.
        let rings = sides.iter().flat_map(|side| &side.rings);
        let volume: f64 = rings
            .map(|ring| fan(&ring.iter().map(|corner| *corner - low).collect::<Vec<_>>()))
            .sum();
        let size = high - low;
        let play = near * 2.0 * (size.x * size.y + size.y * size.z + size.z * size.x);
        (volume - (rest.volume() - gone)).abs() <= play
    }
}

/// What lies in front of all the planes.
fn within(body: &Convex, planes: &[Plane]) -> Option<Convex> {
    let mut planes = planes.iter();
    planes.try_fold(body.clone(), |body, plane| body.in_front(plane))
}

/// The volume that notches take together, each given with its planes. What several share counts once.
/// `None` if more than `depth` of them overlap in one place.
fn volume_of_all(notches: &[(Convex, &[Plane])], depth: usize) -> Option<f64> {
    let mut sum = 0.0;
    for (at, (body, _)) in notches.iter().enumerate() {
        let later = notches.iter().skip(at + 1);
        let shared = later.filter_map(|(_, planes)| Some((within(body, planes)?, *planes)));
        let shared: Vec<_> = shared.collect();
        sum += body.volume();
        if !shared.is_empty() {
            sum -= volume_of_all(&shared, depth.checked_sub(1)?)?;
        }
    }
    Some(sum)
}

impl Side {
    /// `None` if the face or an edge of it is not flat and straight. `ends` are where the timber
    /// begins and ends along X.
    fn of(brep: &Brep, at: usize, ends: (f64, f64), near: f64) -> Option<Self> {
        let face = brep.faces.get(at)?;
        let Surface::Plane(frame) = &face.surface else {
            return None;
        };
        let normal = if face.forward { frame.z() } else { -frame.z() };
        let corner = |place: u32| brep.vertices.get(usize::try_from(place).ok()?).copied();
        let (mut rings, mut edges) = (Vec::new(), Vec::new());
        for ring in &face.loops {
            let Loop::Edges(uses) = ring else {
                return None;
            };
            let mut corners = Vec::new();
            for used in uses {
                let edge = brep.edges.get(usize::try_from(used.edge).ok()?)?;
                if !matches!(edge.curve, Curve::Line { .. }) {
                    return None;
                }
                let [from, to] = edge.vertices;
                let (from, to) = if used.forward { (from, to) } else { (to, from) };
                let (from, to) = (corner(from)?, corner(to)?);
                corners.push(from);
                edges.push((used.edge, to - from));
            }
            rings.push(corners);
        }
        // Two cuts that meet at the end of the timber would leave a face as narrow as the file is
        // rounded there, so each runs through the end itself.
        let mut corners = rings.iter().flatten();
        let first = *corners.clone().next()?;
        let at_the_end = corners.find_map(|corner| {
            let mut ends = [ends.0, ends.1].into_iter();
            let end = ends.find(|end| (corner.x - end).abs() <= near)?;
            Some(corner.with_x(end))
        });
        // What is square to the box but for rounding is meant square, and lies in the middle of it.
        let corners = || rings.iter().flatten().copied();
        let middle = corners().sum::<DVec3>() / corners().count().max(1) as f64;
        let square = [DVec3::X, DVec3::Y, DVec3::Z].into_iter().find_map(|axis| {
            let along = axis.dot(normal);
            let normal = axis * along.signum();
            let through = at_the_end.filter(|_| axis == DVec3::X).unwrap_or(middle);
            let is_near = corners().all(|c| (c - through).dot(normal).abs() <= near);
            (along.abs() > 0.9 && is_near).then_some((through, normal))
        });
        let (through, normal) = square.unwrap_or((at_the_end.unwrap_or(first), normal));
        Some(Self {
            plane: Plane::new(through, normal).ok()?,
            rings,
            edges,
        })
    }

    fn lies_in(&self, plane: &Plane, near: f64) -> bool {
        let (a, b) = (self.plane.normal(), plane.normal());
        let mut corners = self.rings.iter().flatten();
        a.dot(b) > 0.0
            && a.cross(b).length() < SAME_WAY.sqrt()
            && corners.all(|corner| plane.signed_distance(*corner).abs() <= near)
    }

    /// Whether a corner lies behind the plane.
    fn is_behind(&self, plane: &Plane, near: f64) -> bool {
        let mut corners = self.rings.iter().flatten();
        corners.any(|corner| plane.signed_distance(*corner) < -near)
    }

    /// Whether the two faces meet in an inner corner, where the wood is on the outside of the bend.
    fn turns_in(&self, other: &Self) -> bool {
        self.edges.iter().any(|(edge, _)| {
            let there = other.edges.iter().find(|(number, _)| number == edge);
            there.is_some_and(|(_, along)| {
                // From the edge into the other face, which lies to the left of its outline.
                let into = other.plane.normal().cross(*along).normalize_or_zero();
                into.dot(self.plane.normal()) > SAME_WAY
            })
        })
    }
}

/// The part of an outline that lies further than `near` in front of a plane.
fn ahead(ring: &[DVec3], plane: &Plane, near: f64) -> Vec<DVec3> {
    let onwards = ring.iter().cycle().skip(1);
    let mut out = Vec::new();
    for (a, b) in ring.iter().zip(onwards) {
        let (from, to) = (
            plane.signed_distance(*a) - near,
            plane.signed_distance(*b) - near,
        );
        if from >= 0.0 {
            out.push(*a);
        }
        if (from >= 0.0) != (to >= 0.0) {
            out.push(*a + (*b - *a) * (from / (from - to)));
        }
    }
    out
}

/// The area inside an outline, positive if it runs counter-clockwise about the normal.
fn area(ring: &[DVec3], normal: DVec3) -> f64 {
    let Some((first, rest)) = ring.split_first() else {
        return 0.0;
    };
    let pairs = rest.iter().zip(rest.iter().skip(1));
    let twice = pairs.map(|(a, b)| (*a - *first).cross(*b - *first).dot(normal));
    twice.sum::<f64>() / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;
    use crate::brep::{Edge, EdgeUse, Face, Piece};

    /// A body from its faces. Each has its outline and its holes, on the left of which it lies as seen
    /// from outside.
    fn body(faces: Vec<Vec<Vec<DVec3>>>) -> Brep {
        let number = |place: usize| u32::try_from(place).unwrap();
        let mut brep = Brep {
            tolerance: 1e-3,
            ..Brep::default()
        };
        for rings in &faces {
            let mut loops = Vec::new();
            for ring in rings {
                let mut uses = Vec::new();
                for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let [a, b] = [from, to].map(|corner| {
                        let known = brep.vertices.iter().position(|there| there == corner);
                        number(known.unwrap_or_else(|| {
                            brep.vertices.push(*corner);
                            brep.vertices.len() - 1
                        }))
                    });
                    let back = brep.edges.iter().position(|edge| edge.vertices == [b, a]);
                    uses.push(EdgeUse {
                        edge: number(back.unwrap_or(brep.edges.len())),
                        forward: back.is_none(),
                    });
                    if back.is_none() {
                        brep.edges.push(Edge {
                            curve: Curve::Line {
                                origin: *from,
                                direction: (*to - *from).normalize(),
                            },
                            range: [0.0, from.distance(*to)],
                            vertices: [a, b],
                        });
                    }
                }
                loops.push(Loop::Edges(uses));
            }
            let outline = &rings[0];
            let along = outline[1] - outline[0];
            let onwards = outline.iter().zip(outline.iter().skip(1));
            let normal: DVec3 = onwards
                .map(|(a, b)| (*a - outline[0]).cross(*b - outline[0]))
                .sum();
            brep.faces.push(Face {
                surface: Surface::Plane(
                    Frame::new(outline[0], along, normal.cross(along)).unwrap(),
                ),
                forward: true,
                loops,
            });
        }
        brep.pieces.push(Piece {
            shells: vec![(0..number(brep.faces.len())).collect()],
        });
        brep
    }

    /// The faces of a timber 60 wide along Y with this outline in X and Z, counter-clockwise as seen
    /// from the front, against Y: front, back, and one for each side of the outline.
    fn faces(outline: &[(f64, f64)]) -> Vec<Vec<Vec<DVec3>>> {
        let at = |y: f64| outline.iter().map(move |(x, z)| DVec3::new(*x, y, *z));
        let (front, back): (Vec<_>, Vec<_>) = (at(0.0).collect(), at(60.0).collect());
        let mut faces = vec![
            vec![front.clone()],
            vec![back.iter().rev().copied().collect()],
        ];
        for at in 0..front.len() {
            let next = (at + 1) % front.len();
            faces.push(vec![vec![front[next], front[at], back[at], back[next]]]);
        }
        faces
    }

    fn timber(outline: &[(f64, f64)]) -> Brep {
        body(faces(outline))
    }

    /// The planes of a cut or a notch as `x`, `z` and the way they look, each in whole numbers.
    fn seen(planes: &[Plane]) -> Vec<[i64; 4]> {
        let round = |value: f64| value.round() as i64;
        let mut seen: Vec<_> = planes
            .iter()
            .map(|plane| {
                let (at, normal) = (plane.origin(), plane.normal() * 100.0);
                let level = plane.normal().dot(at);
                [
                    round(normal.x),
                    round(normal.y),
                    round(normal.z),
                    round(level),
                ]
            })
            .collect();
        seen.sort_unstable();
        seen
    }

    #[test]
    fn cuts_and_notches_are_found() {
        // Outline, straight cuts, notches with their planes: the normal in hundredths and the level.
        type Case = (
            &'static str,
            Vec<(f64, f64)>,
            Vec<[i64; 4]>,
            Vec<Vec<[i64; 4]>>,
        );
        let cases: [Case; 5] = [
            // The lower end is cut under 45 degrees, the seat of the birdsmouth rises with 3 in 4 and
            // the heel stands square on it: 400 to 500 below, with the corner at (436, 48).
            (
                "a rafter",
                vec![
                    (0.0, 0.0),
                    (400.0, 0.0),
                    (436.0, 48.0),
                    (500.0, 0.0),
                    (1000.0, 0.0),
                    (1000.0, 200.0),
                    (200.0, 200.0),
                ],
                vec![[-71, 0, 71, 0]],
                vec![vec![[-60, 0, -80, -300], [80, 0, -60, 320]]],
            ),
            (
                "a groove across and a step at the end",
                vec![
                    (0.0, 0.0),
                    (1000.0, 0.0),
                    (1000.0, 80.0),
                    (900.0, 80.0),
                    (900.0, 200.0),
                    (500.0, 200.0),
                    (500.0, 150.0),
                    (300.0, 150.0),
                    (300.0, 200.0),
                    (0.0, 200.0),
                ],
                vec![],
                vec![
                    vec![[-100, 0, 0, -500], [0, 0, 100, 150], [100, 0, 0, 300]],
                    vec![[0, 0, 100, 80], [100, 0, 0, 900]],
                ],
            ),
            // Files have such: beside the step at the end a skin of 0.004 was left standing.
            (
                "a step with a skin",
                vec![
                    (0.0, 0.0),
                    (1000.0, 0.0),
                    (1000.0, 0.004),
                    (800.0, 0.004),
                    (800.0, 120.0),
                    (1000.0, 120.0),
                    (1000.0, 200.0),
                    (0.0, 200.0),
                ],
                vec![],
                vec![vec![[0, 0, -100, -120], [100, 0, 0, 800]]],
            ),
            // Two steps, one on the other: both notches take the corner beyond (900, 100).
            (
                "a stair",
                vec![
                    (0.0, 0.0),
                    (1000.0, 0.0),
                    (1000.0, 50.0),
                    (900.0, 50.0),
                    (900.0, 100.0),
                    (800.0, 100.0),
                    (800.0, 200.0),
                    (0.0, 200.0),
                ],
                vec![],
                vec![
                    vec![[0, 0, 100, 50], [100, 0, 0, 900]],
                    vec![[0, 0, 100, 100], [100, 0, 0, 800]],
                ],
            ),
            (
                "a plain timber",
                vec![(0.0, 0.0), (1000.0, 0.0), (1000.0, 200.0), (0.0, 200.0)],
                vec![],
                vec![],
            ),
        ];
        let (low, high) = (DVec3::ZERO, DVec3::new(1000.0, 60.0, 200.0));
        for (name, outline, cuts, notches) in cases {
            let found = Carving::of(&timber(&outline), low, high, 0.01, 12);
            let found = found.unwrap_or_else(|| panic!("{name}"));
            assert_eq!(seen(&found.cuts), cuts, "{name}");
            let mut there: Vec<_> = found.notches.iter().map(|n| seen(n)).collect();
            there.sort_unstable();
            assert_eq!(there, notches, "{name}");
        }
        // A tenon of 20 x 100, 100 long, on a timber that is 60 x 200: the shoulder at 900 goes all
        // around it. The four notches overlap at the corners.
        let mut with_tenon = faces(&[(0.0, 0.0), (900.0, 0.0), (900.0, 200.0), (0.0, 200.0)]);
        let at = |x: f64| {
            let foot = [(20.0, 50.0), (20.0, 150.0), (40.0, 150.0), (40.0, 50.0)];
            foot.map(|(y, z)| DVec3::new(x, y, z))
        };
        let (foot, end) = (at(900.0), at(1000.0));
        with_tenon[3].push(foot.to_vec());
        with_tenon.push(vec![end.iter().rev().copied().collect()]);
        for side in 0..4 {
            let next = (side + 1) % 4;
            with_tenon.push(vec![vec![foot[next], foot[side], end[side], end[next]]]);
        }
        let found = Carving::of(&body(with_tenon), low, high, 0.01, 12).unwrap();
        let mut there: Vec<_> = found.notches.iter().map(|n| seen(n)).collect();
        there.sort_unstable();
        let sides = [
            [0, -100, 0, -20],
            [0, 0, -100, -50],
            [0, 0, 100, 150],
            [0, 100, 0, 40],
        ];
        assert_eq!(there, sides.map(|side| vec![side, [100, 0, 0, 900]]));
        assert!(found.cuts.is_empty());

        // What lies in no set of planes. In the last one the planes would take away less than the
        // rounding of the whole outside, 0.01 x 544 000 mm2, so that its volume says nothing.
        let others = [
            (
                "a groove that is wider at its ground than at its mouth",
                vec![
                    (0.0, 0.0),
                    (1000.0, 0.0),
                    (1000.0, 200.0),
                    (500.0, 200.0),
                    (500.0, 50.0),
                    (300.0, 50.0),
                    (300.0, 100.0),
                    (400.0, 100.0),
                    (400.0, 200.0),
                    (0.0, 200.0),
                ],
            ),
            // Its lower side could only be a straight cut at 170, through all of the timber.
            (
                "a groove with a lower side",
                vec![
                    (0.0, 0.0),
                    (1000.0, 0.0),
                    (1000.0, 170.0),
                    (970.0, 170.0),
                    (970.0, 150.0),
                    (900.0, 150.0),
                    (900.0, 200.0),
                    (0.0, 200.0),
                ],
            ),
            // The step over 150 would go on through 1.5 x 50 x 60 of it.
            (
                "a groove with a step, and a thin wall at the end",
                vec![
                    (0.0, 0.0),
                    (1000.0, 0.0),
                    (1000.0, 200.0),
                    (998.5, 200.0),
                    (998.5, 100.0),
                    (950.0, 100.0),
                    (950.0, 150.0),
                    (900.0, 150.0),
                    (900.0, 200.0),
                    (0.0, 200.0),
                ],
            ),
        ];
        for (name, outline) in others {
            let found = Carving::of(&timber(&outline), low, high, 0.01, 12);
            assert_eq!(found, None, "{name}");
        }
        // On the ground of a step stands a pyramid of 10 x 20, 0.5 high. The volume says nothing here
        // either: at the edges of the step, its slopes are 1 to 1.5 above the ground.
        let step = [
            (0.0, 0.0),
            (1000.0, 0.0),
            (1000.0, 150.0),
            (980.0, 150.0),
            (980.0, 200.0),
            (0.0, 200.0),
        ];
        let mut with_pyramid = faces(&step);
        let foot = [(985.0, 20.0), (985.0, 40.0), (995.0, 40.0), (995.0, 20.0)];
        let foot = foot.map(|(x, y)| DVec3::new(x, y, 150.0));
        with_pyramid[4].push(foot.to_vec());
        for (from, to) in foot.iter().zip(foot.iter().cycle().skip(1)) {
            with_pyramid.push(vec![vec![*to, *from, DVec3::new(990.0, 30.0, 150.5)]]);
        }
        let found = Carving::of(&body(with_pyramid), low, high, 0.01, 12);
        assert_eq!(found, None);
        // Nor is anything found in a box that the timber stands out of.
        let plain = timber(&[(0.0, 0.0), (1000.0, 0.0), (1000.0, 200.0), (0.0, 200.0)]);
        assert_eq!(Carving::of(&plain, low, high - DVec3::X, 0.01, 12), None);
    }
}
