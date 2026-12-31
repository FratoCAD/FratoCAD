//! The changed shape of one element.

use frato_geom::{DVec2, DVec3, Region};

use super::{ACROSS, LEVEL, SAME};
use crate::element::{Element, Kind};
use crate::error::Result;
use crate::joint::End;

/// Which way along the axis is out at an end.
pub(super) fn sign(end: End) -> f64 {
    match end {
        End::Start => -1.0,
        End::End => 1.0,
    }
}

pub(super) fn is_level(along: DVec3) -> bool {
    along.z.abs() <= LEVEL
}

pub(super) fn is_upright(along: DVec3) -> bool {
    along.truncate().length() <= LEVEL
}

pub(super) fn slants(along: DVec3) -> bool {
    !is_level(along) && !is_upright(along)
}

pub(super) fn moved_by(element: &Element, by: DVec3) -> Result<Element> {
    let next = Element {
        frame: element.frame.moved(by)?,
        ..element.clone()
    };
    next.validate()?;
    Ok(next)
}

/// The element with one end further out by `by` along its axis. It may be less than nothing then.
pub(super) fn lengthened(element: &Element, end: End, by: f64) -> Result<Element> {
    let mut next = element.clone();
    if next.has_free_length() {
        next.set_length(next.length() + by)?;
        if end == End::Start {
            next.frame = next.frame.moved(-next.frame.x() * by)?;
        }
    }
    Ok(next)
}

/// `next`, with the end as far beyond the second place as it was beyond the first in `element`.
pub(super) fn reaching(
    element: &Element,
    next: &Element,
    end: End,
    places: (DVec3, DVec3),
) -> Result<Element> {
    let was = element.frame.point_to_local(places.0).x;
    let is = next.frame.point_to_local(places.1).x;
    let further = sign(end) * (is - was);
    if further.abs() <= SAME {
        return Ok(next.clone());
    }
    lengthened(next, end, further)
}

/// The slanting element moved and turned in its upright plane, so that its axis keeps its distance to
/// two places that went by different ways. It keeps its place along the axis to the first one, and its
/// length. `None` if there is no such place.
pub(super) fn turned(
    element: &Element,
    pivot: (DVec3, DVec3),
    other: (DVec3, DVec3),
) -> Option<Element> {
    let along = element.frame.x();
    let axis = along.cross(DVec3::Z).try_normalize()?;
    let is_aside = |by: DVec3| by.dot(axis).abs() > ACROSS;
    if !slants(along) || is_aside(pivot.1) || is_aside(other.1) {
        return None;
    }
    let up = axis.cross(along);
    let fixed = pivot.0 + pivot.1;
    let to = other.0 + other.1 - fixed;
    let offset = up.dot(other.0 - pivot.0);
    let (x, y) = (to.dot(along), to.dot(up));
    let reach = x.hypot(y);
    if reach <= offset.abs() {
        return None;
    }
    // The axis turns by t so that `to` is `offset` above it again: reach * sin(phi - t) = offset.
    let (phi, lift) = (y.atan2(x), (offset / reach).asin());
    let half_turn = std::f64::consts::PI;
    let turns = [phi - lift, phi - half_turn + lift];
    let turns = turns.map(|t| (t + half_turn).rem_euclid(2.0 * half_turn) - half_turn);
    let turn = turns
        .into_iter()
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    let frame = element.frame.moved(pivot.1).ok()?;
    let next = Element {
        frame: frame.rotated(fixed, axis, turn).ok()?,
        ..element.clone()
    };
    // A rafter that would fall over the plumb line or below the level has no pitch any more.
    let rises = |along: DVec3| along.z.signum();
    let is_like = next.frame.x().dot(along) > 0.0 && rises(next.frame.x()) == rises(along);
    (slants(next.frame.x()) && is_like).then_some(next)
}

/// Whether a corner of a panel is chosen: at either face, for the edge between the two goes as one.
pub(super) fn is_chosen(
    element: &Element,
    corner: DVec2,
    thickness: f64,
    is_in: &dyn Fn(DVec3) -> bool,
) -> bool {
    let mut faces = [0.0, thickness].into_iter();
    faces.any(|z| is_in(element.frame.point_to_world(corner.extend(z))))
}

/// A panel whose corners inside the box went along. Holes go as a whole, with their middle.
pub(super) fn widened(
    element: &Element,
    by: DVec3,
    is_in: &dyn Fn(DVec3) -> bool,
) -> Option<Element> {
    let Kind::Panel { outline, thickness } = &element.kind else {
        return None;
    };
    let shift = element.frame.vector_to_local(by);
    if shift.z.abs() > ACROSS {
        return None;
    }
    let shift = DVec2::new(shift.x, shift.y);
    let inside = |p: DVec2| is_chosen(element, p, *thickness, is_in);
    let moved = |p: &DVec2| if inside(*p) { *p + shift } else { *p };
    let outer = outline.outer().iter().map(moved).collect();
    let holes = outline.holes().iter().map(|hole| {
        let middle = hole.iter().copied().sum::<DVec2>() / hole.len().max(1) as f64;
        let by = if inside(middle) { shift } else { DVec2::ZERO };
        hole.iter().map(|p| *p + by).collect()
    });
    let next = Element {
        kind: Kind::Panel {
            outline: Region::new(outer, holes.collect()).ok()?,
            thickness: *thickness,
        },
        ..element.clone()
    };
    next.validate().ok()?;
    Some(next)
}
