//! A plane that runs along the part, for a bevel or a ripped edge: `LongitudinalCut`.
//!
//! The plane goes through the line `StartY` from the reference edge. `Inclination` is the angle
//! between it and the side: positive, and it goes down towards the reference edge, negative, and
//! it goes down away from it. All wood above it goes; its normal out of the wood that stays is
//! `(0, -sin i, cos i)`. Without limits it runs over the whole length and right through.
//! `ToolPosition` says on which side of the plane the saw cuts: we choose the one that goes.

use crate::bounds::{Bound, SAME, SKIN};
use crate::processing::{Fit, Processing};
use crate::side::Dims;

/// True if a face runs along the part as far as anyone can measure.
pub(crate) fn runs_along(dims: &Dims, face: &Bound) -> bool {
    (face.normal.x * dims.length).abs() < SKIN
}

/// A face parallel to the side is a `Lap` and not this.
pub(crate) fn longitudinal_cut(dims: &Dims, face: &Bound, id: u8) -> Option<Fit> {
    let face = face.seen_from(&dims.side(id)?);
    let (length, width) = dims.side_size(id);
    let (y, z) = (face.normal.y, face.normal.z);
    if z < 1e-6 || z > SAME {
        return None;
    }
    let start_y = (face.level - face.normal.x * length / 2.0) / y;
    if !(-SKIN..=50_000.0).contains(&start_y) {
        return None;
    }
    // Where little wood stays, the plane meets no side that goes, only one of them drawn on.
    let beside = if start_y > width + SKIN { 1.0 } else { 0.0 };
    Some(Fit {
        deep: 0.0,
        off: 1.0 - z + beside,
        processing: Processing::new("LongitudinalCut", id)
            .mark("ToolPosition", if y < 0.0 { "right" } else { "left" })
            .number("StartX", 0.0)
            .number("StartY", start_y.max(0.0))
            .number("Inclination", (-y).atan2(z).to_degrees())
            .flag("StartLimited", false)
            .flag("EndLimited", false)
            .number("Length", length)
            .flag("DepthLimited", false)
            .number("Depth", 0.0)
            .number("AngleStart", 90.0)
            .number("AngleEnd", 90.0),
    })
}
