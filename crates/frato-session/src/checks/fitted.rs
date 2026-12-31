//! A volume bound from the two *finished* boundaries. No assumption about which cut was made
//! where, or even that the pair belongs to a joint. If the bound does not settle the question,
//! the usual solid intersection has to give the volume, place and depth.

use std::sync::atomic::{AtomicBool, Ordering};

use frato_geom::brep::{Curve, Loop, Surface};
use frato_geom::{Brep, Cut, DVec3, Frame, Shape};
use frato_timber::Kind;

use super::{Geometry, Info, unless_stopped};

/// Only try small, worked rectangular timbers. In particular do not read a large imported
/// boundary for every neighbour. These limits decide cost, never the answer.
fn timber(info: &Info) -> bool {
    let part = &info.part;
    matches!(part.kind, Kind::Beam { .. })
        && matches!(part.blank, Shape::Block { .. })
        && part.cuts.len() <= 64
        && part.cuts.iter().all(|tool| match &tool.cut {
            Cut::Remove(Shape::Body { .. }) => false,
            Cut::Remove(Shape::Prism { region, .. }) => {
                region.outer().len() <= 8 && region.holes().is_empty()
            }
            _ => true,
        })
}

pub(super) fn bound(
    a: &Info,
    b: &Info,
    frame: &Frame,
    geometry: &dyn Geometry,
    limit: f64,
    stop: &AtomicBool,
) -> Option<f64> {
    if limit <= 0.0 || !timber(a) || !timber(b) {
        return None;
    }
    let (one, other) = (&a.part.cuts, &b.part.cuts);
    let manual = one.len() + other.len() == 1
        && one
            .iter()
            .chain(other)
            .all(|c| matches!(c.cut, Cut::Remove(Shape::Block { .. })));
    if !manual && !one.iter().any(|x| other.iter().any(|y| x.joint == y.joint)) {
        return None;
    }
    if !limit.is_finite() || !frame.origin().is_finite() {
        return None;
    }
    let read = |info: &Info, place: &Frame| {
        let solid = &info.done.as_ref()?.solid;
        let body = unless_stopped(stop, || geometry.boundary(solid)).ok()?;
        planes(&body, place)
    };
    let first = read(a, &Frame::WORLD)?;
    let second = read(b, frame)?;
    let allowance = rounding(&first)? + rounding(&second)?;
    if allowance > limit.min(1.0) {
        return None;
    }
    // Across the wall, even a brace has only faces square to the axis or along it.
    // The other directions can give a much looser bound.
    for axis in [DVec3::Y, DVec3::Z, DVec3::X] {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let one = shadow(&first, axis);
        let other = shadow(&second, axis);
        let low = |sides: &[Side]| {
            sides
                .iter()
                .flat_map(|s| &s.edges)
                .map(|(p, _)| p.dot(axis))
                .fold(f64::INFINITY, f64::min)
        };
        let base = low(&first).max(low(&second));
        let upper = shared(&one, &other, base, stop)?;
        if upper >= 0.0 && upper + allowance <= limit.min(1.0) {
            return Some(upper + allowance);
        }
    }
    None
}

struct Side {
    normal: DVec3,
    edges: Vec<(DVec3, DVec3)>,
}

/// Reserve the volume swept by rounding the placement, independently of the arithmetic
/// of the integral below. A fan from one corner covers the plane even for concave loops.
/// A point moves by less than 64 ulps of the largest allowed coordinate in the rigid
/// transform; use twice that for both readings and the full parallelogram of each side.
fn rounding(sides: &[Side]) -> Option<f64> {
    let mut area = 0.0;
    for side in sides {
        let origin = side.edges.first()?.0;
        let mut directed = DVec3::ZERO;
        for &(a, b) in &side.edges {
            let twice = (a - origin).cross(b - origin);
            directed += twice;
            area += twice.length();
        }
        // A pocket can open into the bottom of a blind bore. Taking away the circular
        // outside then leaves only a negative loop. Its face normal would give the
        // wrong sign for raising or lowering it.
        if directed.dot(side.normal) <= 0.0 {
            return None;
        }
    }
    Some(128.0 * f64::EPSILON * 1e5 * area)
}

/// Fill only whole cylindrical tunnels. Each has one inward wall, two full circles and
/// a seam used twice. Each circle must be a loop by itself on a plane. Removing the wall
/// and its two rims then adds the closed cylinder to the winding number, never takes wood
/// away. A pin, a broken-out hole or any other curved face sends us back to the kernel.
fn planes(body: &Brep, place: &Frame) -> Option<Vec<Side>> {
    if body.edges.is_empty()
        || body.edges.len() > 256
        || body.faces.len() > 128
        || body.pieces.len() != 1
    {
        return None;
    }
    let mut rims = Vec::new();
    let mut openings = Vec::new();
    let mut sides = Vec::new();
    let edge = |at: u32| body.edges.get(usize::try_from(at).ok()?);
    let point = |at: u32| {
        let p = *body.vertices.get(usize::try_from(at).ok()?)?;
        let q = place.point_to_world(p);
        (p.is_finite() && q.is_finite() && p.abs().max(q.abs()).max_element() <= 1e5).then_some(q)
    };
    for face in &body.faces {
        let Surface::Plane(flat) = &face.surface else {
            if face.forward || !matches!(face.surface, Surface::Cylinder { .. }) {
                return None;
            }
            let mut seam = Vec::new();
            let start = rims.len();
            for ring in &face.loops {
                let Loop::Edges(uses) = ring else { return None };
                for part in uses {
                    let e = edge(part.edge)?;
                    match (&e.curve, e.vertices) {
                        (Curve::Circle { .. }, [a, b]) if a == b => rims.push(part.edge),
                        (Curve::Line { .. }, _) => seam.push(part.edge),
                        _ => return None,
                    }
                }
            }
            if rims.len() != start + 2
                || !matches!(seam.as_slice(), [] | [_, _])
                || seam.first() != seam.last()
            {
                return None;
            }
            continue;
        };
        let mut edges = Vec::new();
        for ring in &face.loops {
            let Loop::Edges(uses) = ring else { return None };
            if let [part] = uses.as_slice()
                && matches!(edge(part.edge)?.curve, Curve::Circle { .. })
            {
                openings.push(part.edge);
                continue;
            }
            for part in uses {
                let e = edge(part.edge)?;
                if !matches!(e.curve, Curve::Line { .. }) {
                    return None;
                }
                let [a, b] = e.vertices;
                let (p, q) = (point(a)?, point(b)?);
                edges.push(if part.forward { (p, q) } else { (q, p) });
            }
        }
        if !edges.is_empty() {
            let n = place.vector_to_world(flat.z());
            sides.push(Side {
                normal: if face.forward { n } else { -n },
                edges,
            });
        }
    }
    rims.sort_unstable();
    openings.sort_unstable();
    (rims == openings && !sides.is_empty()).then_some(sides)
}

/// A directed edge sweeps a signed trapezoid down to a common base in Y, then a prism
/// down to a common base in Z. All edges here run left to right; `positive` remembers
/// the sign (a top edge in a counterclockwise loop runs to the left).
struct Strip {
    left: DVec3,
    right: DVec3,
    top: f64,
    positive: bool,
}

/// A ray from above enters at an upward face (+1) and leaves at a downward face (-1).
/// Hence the sum below the faces is 1 inside and 0 outside. Raising every entry to the
/// highest corner of its plane and lowering every exit to the lowest can only increase
/// that sum. In projection, a second ray (from +Y) gives the same winding rule for
/// the directed edges of a face, including its holes. No polygon triangulation is needed.
fn shadow(sides: &[Side], axis: DVec3) -> Vec<Strip> {
    let project = |p: DVec3| {
        if axis == DVec3::Y {
            DVec3::new(p.z, p.x, p.y)
        } else if axis == DVec3::X {
            DVec3::new(p.y, p.z, p.x)
        } else {
            p
        }
    };
    let mut strips = Vec::new();
    for side in sides {
        let heights = side.edges.iter().map(|(p, _)| p.dot(axis));
        let top = if side.normal.dot(axis) >= 0.0 {
            heights.fold(f64::NEG_INFINITY, f64::max)
        } else {
            heights.fold(f64::INFINITY, f64::min)
        };
        for &(p, q) in &side.edges {
            let (a, b) = (project(p), project(q));
            if a.x != b.x {
                let positive = a.x > b.x;
                let (left, right) = if positive { (b, a) } else { (a, b) };
                strips.push(Strip {
                    left,
                    right,
                    top,
                    positive,
                });
            }
        }
    }
    strips
}

/// Mean height under the lower of two straight lines. When they cross, add the
/// triangle above the chord joining the two lower ends.
fn lower([a, b]: [f64; 2], [c, d]: [f64; 2]) -> f64 {
    let (u, v) = (a - c, b - d);
    let extra = if u.is_sign_positive() != v.is_sign_positive() && u != 0.0 && v != 0.0 {
        u.abs() * v.abs() / (u.abs() + v.abs())
    } else {
        0.0
    };
    (a.min(c) + b.min(d) + extra) * 0.5
}

/// Integrate the product of the two upper bounds by distributing the sums. Each
/// pair contributes its shared width times its mean common height times its depth.
/// The base in Z can start where the higher of the two solids begins.
fn shared(first: &[Strip], second: &[Strip], base: f64, stop: &AtomicBool) -> Option<f64> {
    if first.is_empty() || second.is_empty() {
        return None;
    }
    let mut sum = 0.0;
    for a in first {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        for b in second {
            let from = a.left.x.max(b.left.x);
            let to = a.right.x.min(b.right.x);
            let top = a.top.min(b.top);
            if from >= to || top <= base {
                continue;
            }
            let heights = |s: &Strip| {
                let d = s.right - s.left;
                [from, to].map(|x| s.left.y + (x - s.left.x) / d.x * d.y)
            };
            let y = lower(heights(a), heights(b));
            let signed = if a.positive == b.positive { y } else { -y };
            // The common Y base cancels on each closed contour. Allow for interpolation,
            // the crossing and the product before rounding the running sum upwards.
            let scale = |s: &Strip| s.left.y.abs().max(s.right.y.abs());
            let allowance = 128.0 * f64::EPSILON * (1.0 + scale(a) + scale(b));
            let term = (signed + allowance) * (to - from) * (top - base);
            sum = (sum + term).next_up();
        }
    }
    sum.is_finite().then_some(sum)
}
