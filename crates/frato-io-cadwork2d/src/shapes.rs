//! Curves from points: arcs over three points as polyline bulges, and what a chain of them is.

use std::f64::consts::{PI, TAU};

use frato_io_dxf::{Arc, Circle, DVec3, Line, Polyline, Shape, Vertex};

/// The bulge, tan(sweep / 4), of the arc from `a` over `on` to `b`; positive counterclockwise.
/// Points on one line give a straight piece.
pub(crate) fn bulge(a: DVec3, on: DVec3, b: DVec3) -> f64 {
    let (u, v) = (a - on, b - on);
    let lengths = u.length() * v.length();
    let sine = v.x * u.y - v.y * u.x;
    // The angle at `on` is half of the arc on the other side: sweep = 2 (pi - angle).
    if sine.abs() <= 1e-9 * lengths {
        return 0.0;
    }
    (lengths + u.dot(v)) / sine
}

/// Centre and radius of a piece with a bulge.
fn circle_of(a: DVec3, b: DVec3, bulge: f64) -> (DVec3, f64) {
    let chord = b - a;
    let left = DVec3::new(-chord.y, chord.x, 0.0);
    let center = 0.5 * (a + b) + left * ((1.0 - bulge * bulge) / (4.0 * bulge));
    (center, center.distance(a))
}

/// The arc from `a` to `b` with a bulge that is not zero.
pub(crate) fn arc(a: DVec3, b: DVec3, bulge: f64) -> Arc {
    let (center, radius) = circle_of(a, b, bulge);
    let from = if bulge > 0.0 { a } else { b };
    let start = (from.y - center.y).atan2(from.x - center.x).rem_euclid(TAU);
    Arc {
        center,
        radius,
        start,
        end: start + 4.0 * bulge.abs().atan(),
        normal: DVec3::Z,
        x_axis: DVec3::X,
    }
}

/// Cuts the corners of a line at its gaps. With each corner goes whether the piece to the next one
/// is a gap. A closed line is cut so that the pieces on both sides of its first corner stay one.
/// Points closer than `same` are the same point.
pub(crate) fn cut_at_gaps(mut corners: Vec<(Vertex, bool)>, same: f64) -> Vec<Vec<Vertex>> {
    let closed = match corners.as_slice() {
        [(first, _), _, .., (last, _)] => first.pos.distance(last.pos) <= same,
        _ => false,
    };
    let first_gap = corners.iter().position(|&(_, gap)| gap);
    if let Some(gap) = first_gap.filter(|_| closed) {
        corners.pop();
        let after = (gap + 1).min(corners.len());
        corners.rotate_left(after);
    }
    corners
        .split_inclusive(|&(_, gap)| gap)
        .filter(|run| run.len() > 1 || first_gap.is_none())
        .map(|run| run.iter().map(|&(vertex, _)| vertex).collect())
        .collect()
}

/// The simplest shape for a chain of pieces, each corner with the bulge to the next: line, arc,
/// circle or polyline. A chain without length gives a line without length.
pub(crate) fn chain(mut vertices: Vec<Vertex>, same: f64) -> Option<Shape> {
    // A line seen along its length, from a model, has the same corner twice.
    vertices.dedup_by(|next, before| {
        let twice = before.bulge == 0.0 && next.pos.distance(before.pos) <= same;
        if twice {
            before.bulge = next.bulge;
        }
        twice
    });
    let (first, last) = (*vertices.first()?, *vertices.last()?);
    if vertices.len() <= 2 {
        let straight = first.bulge == 0.0 || first.pos == last.pos;
        return Some(if straight {
            Shape::Line(Line {
                a: first.pos,
                b: last.pos,
            })
        } else {
            Shape::Arc(arc(first.pos, last.pos, first.bulge))
        });
    }
    let closed = first.pos.distance(last.pos) <= same;
    if closed {
        if let Some(circle) = full_circle(&vertices) {
            return Some(Shape::Circle(circle));
        }
        vertices.pop();
    }
    Some(Shape::Polyline(Polyline {
        vertices,
        closed,
        normal: DVec3::Z,
    }))
}

/// The circle that the arcs of a closed chain make up together, if they do.
fn full_circle(vertices: &[Vertex]) -> Option<Circle> {
    let mut sweep = 0.0;
    let mut circle: Option<(DVec3, f64)> = None;
    for pair in vertices.windows(2) {
        let [a, b] = pair else { return None };
        if a.bulge == 0.0 {
            return None;
        }
        let (center, radius) = circle_of(a.pos, b.pos, a.bulge);
        let (first, _) = *circle.get_or_insert((center, radius));
        if center.distance(first) > 1e-6 * radius {
            return None;
        }
        sweep += 4.0 * a.bulge.atan();
    }
    let (center, radius) = circle?;
    ((sweep.abs() - TAU).abs() < 1e-3 * PI).then_some(Circle {
        center,
        radius,
        normal: DVec3::Z,
    })
}
