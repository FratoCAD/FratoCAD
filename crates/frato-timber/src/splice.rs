//! The splice ("Längsstoß"): two beams in one line, lengthened so that they overlap, each keeping
//! one half of the overlap.
//!
//! It is worked out in the first beam's frame. Seen from the side, x runs along the beams from the
//! middle of the joint out of the first one, y from the first beam's lower side to the open one.

use frato_geom::{Cut, DVec2, DVec3, Frame, Region, Shape};

use crate::element::ElementId;
use crate::geometry::{
    ALIGNED, Beam, MAX_END_GAP, MEET_TOLERANCE, OVERSHOOT, Solve, face_plane, rect_corners, reframe,
};
use crate::joint::{Splice, SpliceKind};
use crate::model::Model;
use crate::part::IssueKind;
use crate::solve::{Contribution, rect_beam};

/// The blunt end of a scarf and the height of the hook, as a share of the height of the beam.
const BLUNT: f64 = 1.0 / 6.0;
/// So much wood is left at least where the limit is, and so high is a step at least.
const LEAST: f64 = 0.1;

/// What the first beam loses, seen from the side. The joint looks the same turned by half a turn
/// about its middle, so the second beam loses the same.
fn loss(p: &Splice, height: f64) -> Solve<Region> {
    let step = p.step.unwrap_or(BLUNT * height);
    // Between two blunt ends has to be a slope, and above and below a hook wood that holds it.
    let limits = match p.kind {
        SpliceKind::HalfLap => [(p.face_clearance, height), (0.0, height)],
        SpliceKind::Hooked => [(step, height), (p.face_clearance, step)],
        SpliceKind::Scarf | SpliceKind::HookedScarf => {
            [(step, height / 2.0), (p.face_clearance, step)]
        }
    };
    for (depth, limit) in limits {
        if depth > limit - LEAST {
            return Err(IssueKind::TooDeep { depth, limit });
        }
    }
    let half = p.length / 2.0;
    let (back, front) = (-half - p.clearance, half + OVERSHOOT);
    let (low, high) = ((height - step) / 2.0, (height + step) / 2.0);
    // Where the first beam ends at the hook, and how far a slanting face has fallen until there.
    let hook = p.wedge / 2.0;
    let fallen = (height - step) / 2.0 * hook / half;
    let face: &[(f64, f64)] = match p.kind {
        SpliceKind::HalfLap => &[(back, height / 2.0), (front, height / 2.0)],
        SpliceKind::Scarf => &[
            (back, height - step),
            (-half, height - step),
            (half, step),
            (front, step),
        ],
        SpliceKind::Hooked => &[(back, low), (hook, low), (hook, high), (front, high)],
        SpliceKind::HookedScarf => &[
            (back, height - step),
            (-half, height - step),
            (hook, low - fallen),
            (hook, high - fallen),
            (half, step),
            (front, step),
        ],
    };
    // Each beam gives its share of the room between the faces.
    let deeper = p.face_clearance / 2.0;
    // Below a high hook, or beside a long wedge, that can be more than there is.
    let least = face
        .iter()
        .fold(height, |least, (_, y)| least.min(y - deeper));
    if least < LEAST {
        return Err(IssueKind::TooDeep {
            depth: height - least,
            limit: height,
        });
    }
    let face = face.iter().map(|(x, y)| (*x, y - deeper));
    let above = [(front, height + OVERSHOOT), (back, height + OVERSHOOT)];
    let mut corners: Vec<DVec2> = face.chain(above).map(DVec2::from).collect();
    corners.dedup_by(|a, b| a.distance(*b) < 1e-9);
    Ok(Region::new(corners, Vec::new())?)
}

pub(crate) fn splice(
    model: &Model,
    p: &Splice,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let first = rect_beam(model, p.first)?;
    let second = rect_beam(model, p.second)?;
    let u = Beam::outward(p.first_end);
    let placed = |v: DVec3| first.frame.point_to_local(second.frame.point_to_world(v));
    let end = second.end_x(p.second_end);
    let corners = rect_corners(first.width(), first.height());
    let same_section = rect_corners(second.width(), second.height())
        .iter()
        .map(|c| placed(DVec3::new(end, c.x, c.y)))
        .all(|c| {
            corners
                .iter()
                .any(|own| own.distance(DVec2::new(c.y, c.z)) <= MEET_TOLERANCE)
        });
    let towards = second.frame.vector_to_world(Beam::outward(p.second_end));
    if !same_section || first.frame.vector_to_local(towards).dot(u) > -ALIGNED {
        return Err(IssueKind::NotInLine);
    }

    let tip = first.centre(first.end_x(p.first_end));
    let gap = u.dot(placed(second.centre(end)) - tip);
    let beyond = (gap + p.length) / 2.0;
    if beyond.abs() > MAX_END_GAP {
        return Err(IssueKind::FarFromEnd);
    }
    if p.length / 2.0 + p.clearance > first.length.min(second.length) + gap / 2.0 - 1e-6 {
        return Err(IssueKind::CutsAwayPart);
    }
    let (beam, end, side) = if target == p.first {
        (&first, p.first_end, 1.0)
    } else if target == p.second {
        (&second, p.second_end, -1.0)
    } else {
        return Ok(Contribution::default());
    };
    let (_, up) = face_plane(&first, p.open);
    let (height, width) = first.section_along(up)?;
    let across = u.cross(up);
    let origin =
        tip + u * (gap / 2.0) - up * (side * height / 2.0) - across * (width / 2.0 + OVERSHOOT);
    let frame = Frame::new(origin, u * side, up * side)?;
    let mut result = Contribution::default();
    result.end_at(beam, end, beyond, range)?;
    result.cuts.push(Cut::Remove(Shape::prism(
        reframe(first.frame, &frame, beam.frame)?,
        loss(p, height)?,
        width + 2.0 * OVERSHOOT,
    )?));
    Ok(result)
}
