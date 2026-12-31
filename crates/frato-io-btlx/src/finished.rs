//! A timber as long as it is when all its cuts are made.
//!
//! The model keeps the length that was drawn, and a joint cuts the rest off. Whoever loads the file asks for a blank of the
//! length in it, so that has to be the length of the lists: from the first to the last point of the finished timber.

use std::collections::BTreeSet;

use frato_geom::{Convex, Cut, DVec3, Shape};
use frato_timber::wood::taken;
use frato_timber::{JointId, Kind, Part};

use crate::bounds::{SAME, SKIN};

/// The part cut from a blank that begins and ends where the finished timber does: `from` and `to` along X of the element, measured
/// at its solid. Cuts that take nothing from this blank are no longer in it; a square one at its very end stays, as it makes that
/// end. Anything but a beam comes back as it is, and so does a beam with a place that it cannot have.
pub fn finished(part: &Part, (from, to): (f64, f64)) -> Part {
    shortened(part, from, to).unwrap_or_else(|| part.clone())
}

fn shortened(part: &Part, from: f64, to: f64) -> Option<Part> {
    let Kind::Beam { section, length } = &part.kind else {
        return None;
    };
    let shift = DVec3::X * (from + part.extension.0);
    let long = to - from;
    let blank = match &part.blank {
        Shape::Block { frame, size } => {
            Shape::block(frame.moved(shift).ok()?, DVec3::new(long, size.y, size.z))
        }
        Shape::Cylinder { frame, radius, .. } => {
            Shape::cylinder(frame.moved(shift).ok()?, *radius, long)
        }
        Shape::Prism { .. } | Shape::Body { .. } => return None,
    };
    let wood = Convex::block(
        DVec3::X * from,
        DVec3::new(to, section.width(), section.height()),
    )?;
    let mut own = part.clone();
    own.blank = blank.ok()?;
    own.extension = (-from, to - length);
    own.cuts
        .retain(|cut| makes_end(&cut.cut, from, to) || takes(&cut.cut, &wood));
    // Nobody misses a cut that has nothing to do here.
    let joints = |part: &Part| -> BTreeSet<JointId> { part.cuts.iter().map(|c| c.joint).collect() };
    let (were, are) = (joints(part), joints(&own));
    own.issues
        .retain(|issue| are.contains(&issue.joint) || !were.contains(&issue.joint));
    Some(own)
}

/// A square cut just where the blank ends.
fn makes_end(cut: &Cut, from: f64, to: f64) -> bool {
    let Cut::Trim(plane) = cut else {
        return false;
    };
    let away = plane.normal().x;
    let end = if away > 0.0 { to } else { from };
    away.abs() > SAME && (plane.origin().x - end).abs() < SKIN
}

/// Whether a cut takes some of this wood. A round one counts with the flat sides around it, so that none is missed whose rim alone
/// is in the wood.
pub(crate) fn takes(cut: &Cut, wood: &Convex) -> bool {
    let around = match cut {
        Cut::Remove(Shape::Cylinder {
            frame,
            radius,
            height,
        }) => Shape::cylinder(*frame, radius * AROUND, *height).ok(),
        _ => None,
    };
    match around {
        Some(around) => taken(&Cut::Remove(around), wood).is_some(),
        None => taken(cut, wood).is_some(),
    }
}

/// [`taken`] looks at a prism inside the round tool; this much larger it lies around it.
const AROUND: f64 = 1.02;
