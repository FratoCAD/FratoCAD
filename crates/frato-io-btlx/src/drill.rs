//! A cylinder cut away: `Drilling`.
//!
//! The axis meets a side of the part at `(StartX, StartY)` of that side. The drill goes in along
//! the direction `u` (inward, so `u.z < 0` in the coordinates of the side): `Inclination` is the
//! angle between the side and the axis, `asin(-u.z)`, 90 degrees for a hole square to the face;
//! `Angle` turns the part of the axis that lies in the side, from the negative X direction
//! towards positive Y: `u = (-cos a cos i, sin a cos i, -sin i)`. `Depth` is measured square to
//! the side, down to where the axis meets the flat bottom of the hole; without `DepthLimited` the
//! hole goes through. That is only said of one whose bottom meets the wood nowhere, whichever sides
//! it has left by: where the axis is out and a slanting bottom still stands in the wood, the machine
//! would drill on.

use frato_geom::{Convex, Cut, DVec3, Frame, Plane, Shape};

use crate::bounds::SKIN;
use crate::finished::takes;
use crate::processing::Processing;
use crate::reason::Reason;
use crate::side::Dims;

const TOLERANCE: f64 = 1e-6;

/// The cylinder of this frame (part coordinates) runs along its Z for `height`. One that starts inside the part and comes out
/// of it is drilled from there. Where only its rim is in the end of the part, its axis meets the side drawn on beyond that end.
pub(crate) fn drilling(
    dims: &Dims,
    frame: &Frame,
    radius: f64,
    height: f64,
) -> Result<Processing, Reason> {
    let (start, axis) = (frame.origin(), frame.z());
    let either_way = |ends: Ends| match from_start(dims, start, axis, radius, height, ends) {
        Err(Reason::HoleInside) => {
            let end = start + axis * height;
            from_start(dims, end, -axis, radius, height, ends)
        }
        found => found,
    };
    let is_in = || {
        let wood = Convex::block(DVec3::ZERO, DVec3::new(dims.length, dims.hy, dims.wz))?;
        let round = Shape::cylinder(*frame, radius, height).ok()?;
        takes(&Cut::Remove(round), &wood).then_some(())
    };
    match either_way(Ends::Count) {
        Err(Reason::HoleMissesPart) if is_in().is_some() => either_way(Ends::GoOn),
        found => found,
    }
}

/// Whether the part ends at its end faces for the axis of a hole, or its long sides go on.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ends {
    Count,
    GoOn,
}

fn from_start(
    dims: &Dims,
    start: DVec3,
    axis: DVec3,
    radius: f64,
    height: f64,
    ends: Ends,
) -> Result<Processing, Reason> {
    let a = axis.normalize_or_zero();
    if a == DVec3::ZERO || !start.is_finite() {
        return Err(Reason::Degenerate);
    }
    let size = [dims.length, dims.hy, dims.wz];
    let (mut t_in, mut t_out) = (f64::NEG_INFINITY, f64::INFINITY);
    let mut entry: Option<(usize, bool)> = None;
    for (k, ((o, d), hi)) in start
        .to_array()
        .into_iter()
        .zip(a.to_array())
        .zip(size)
        .enumerate()
        .skip(usize::from(ends == Ends::GoOn))
    {
        if d.abs() < 1e-12 {
            if o < 0.0 || o > hi {
                return Err(Reason::HoleMissesPart);
            }
            continue;
        }
        let (t0, t1) = ((0.0 - o) / d, (hi - o) / d);
        let (low, high) = (t0.min(t1), t0.max(t1));
        if low > t_in {
            t_in = low;
            entry = Some((k, d > 0.0));
        }
        t_out = t_out.min(high);
    }
    let Some((face_axis, positive)) = entry else {
        return Err(Reason::HoleMissesPart);
    };
    if t_in > height - TOLERANCE || t_out < TOLERANCE || t_out - t_in < TOLERANCE {
        return Err(Reason::HoleMissesPart);
    }
    if t_in < -TOLERANCE {
        return Err(Reason::HoleInside);
    }
    let id = match (face_axis, positive) {
        (0, true) => 5,
        (0, false) => 6,
        (1, true) => 1,
        (1, false) => 3,
        (_, true) => 2,
        (_, false) => 4,
    };
    let side = dims.side(id).ok_or(Reason::Degenerate)?;
    let entry_point = side.coords(start + a * t_in);
    let u = side.vector(a);
    // Even a nearly axial bore can walk across the end of a long timber.
    // Measure the drift from entry to the floor or the exit, not in the air.
    let sideways = u.x.hypot(u.y);
    let square = -u.z >= 1.0 - 1e-9 && sideways * (height.min(t_out) - t_in) < 0.01;
    let inclination = (-u.z).atan2(sideways).to_degrees();
    if !square && !(0.1..=179.9).contains(&inclination) {
        return Err(Reason::AnglesOutOfRange);
    }
    let angle = if square {
        0.0
    } else {
        let degrees = u.y.atan2(-u.x).to_degrees();
        if degrees < 0.0 {
            degrees + 360.0
        } else {
            degrees
        }
    };
    let through = is_through(size.into(), start + a * (height + SKIN), a, radius)?;
    let mut processing = Processing::new("Drilling", id)
        .number("StartX", entry_point.x)
        .number("StartY", entry_point.y)
        .number("Angle", angle)
        .number("Inclination", if square { 90.0 } else { inclination })
        .flag("DepthLimited", !through);
    let depth = -side.coords(start + a * height).z;
    if !through {
        processing = processing.number("Depth", depth);
    }
    let sizes = 0.0..=50_000.0;
    let is_in_range = (through || sizes.contains(&depth))
        && sizes.contains(&(2.0 * radius))
        && entry_point.x.abs() <= 100_000.0
        && entry_point.y.abs() <= 50_000.0;
    if !is_in_range {
        return Err(Reason::ValueOutOfRange("the drilling", "der Bohrung"));
    }
    Ok(processing.number("Diameter", 2.0 * radius))
}

/// A bore starting in the wood is written from the other end. If its floor still
/// meets the wood there, drilling from outside also takes the wedge at the mouth.
pub(crate) fn partial_mouth(dims: &Dims, cut: &Cut) -> bool {
    let Cut::Remove(Shape::Cylinder {
        frame,
        radius,
        height,
    }) = cut
    else {
        return false;
    };
    let size = DVec3::new(dims.length, dims.hy, dims.wz);
    // As in from_start: wood immediately behind the start, even if the
    // axis lies in a face. An axis entering through a face starts outside.
    let start = frame.origin();
    let before = start - frame.z() * TOLERANCE;
    let inside = before.min_element() >= 0.0 && (size - before).min_element() >= 0.0;
    let end = start + frame.z() * (*height + SKIN);
    inside && matches!(is_through(size, end, frame.z(), *radius), Ok(false))
}

/// Whether a round floor, `along` pointing out of the hole's far end, meets the wood nowhere. The axis has been in the wood
/// before. So what a drill would still take beyond the floor hangs together with the floor, and there is none if the
/// wood beyond is nowhere nearer to the middle than the radius.
fn is_through(size: DVec3, middle: DVec3, along: DVec3, radius: f64) -> Result<bool, Reason> {
    let blank = Convex::block(DVec3::ZERO, size).ok_or(Reason::Degenerate)?;
    let floor = Plane::new(middle, along).map_err(|_| Reason::Degenerate)?;
    let beyond = blank.in_front(&floor);
    Ok(beyond.is_none_or(|wood| wood.distance(middle) >= radius))
}
