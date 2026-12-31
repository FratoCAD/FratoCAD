//! A slanting splice: `SimpleScarf`.
//!
//! The end of the part is cut at `StartX`, blunt for `DepthRefSide` below the side; from there a
//! slope falls over `Length` to a second blunt face that is `DepthOppSide` high, measured from the
//! opposite side. All wood beyond goes. The side is the one on which the part is longest. The
//! clearance of our splice in front of the other beam's end is a narrow `Lap` beside it.

use frato_geom::{DVec2, Frame, Region};

use crate::bounds::{Bound, SAME, SKIN, traces};
use crate::boxes::lap;
use crate::processing::{Processing, best};
use crate::side::Dims;

/// `region` is what the splice takes away, seen from the side: X runs out of the beam from the
/// middle of the joint, Y from the side that stays to the open one. `length` is the overlap.
pub(crate) fn scarf(
    dims: &Dims,
    frame: &Frame,
    region: &Region,
    length: f64,
) -> Option<Vec<Processing>> {
    let id = (1..=4u8).find(|id| dims.side(*id).is_some_and(|s| s.z.dot(-frame.y()) > SAME))?;
    let side = dims.side(id)?;
    let place = |p: DVec2| side.coords(frame.origin() + frame.x() * p.x + frame.y() * p.y);
    let out = side.vector(frame.x()).x;
    let corners = region.outer();
    // The lowest corner at one end of the slope.
    let low = |x: f64| {
        let there = corners.iter().filter(|c| (c.x - x).abs() < 1e-6);
        there.copied().reduce(|a, b| if b.y < a.y { b } else { a })
    };
    let (tip, back) = (low(length / 2.0)?, low(-length / 2.0)?);
    if out.abs() < SAME || back.y <= tip.y {
        return None;
    }
    let (at_tip, at_back) = (place(tip), place(back));
    let deep = dims.thickness(id) + at_back.z;
    if at_tip.x.abs() > 100_000.0 || length > 50_000.0 || at_tip.z > 0.0 || deep < 0.0 {
        return None;
    }
    let mut found = vec![
        Processing::new("SimpleScarf", id)
            .word("Orientation", if out > 0.0 { "end" } else { "start" })
            .number("StartX", at_tip.x)
            .number("Length", length)
            .number("DepthRefSide", -at_tip.z)
            .number("DepthOppSide", deep)
            .word("NumDrillHole", "0"),
    ];
    let first = corners.iter().map(|c| c.x).fold(f64::MAX, f64::min);
    if first < back.x - SKIN {
        let point = |x: f64| frame.origin() + frame.x() * x + frame.y() * back.y;
        let gap = [
            Bound::new(frame.x(), point(first)),
            Bound::new(-frame.x(), point(back.x)),
            Bound::new(frame.y(), point(first)),
        ];
        let faces = traces(dims, &gap)?;
        found.push(best(1..=4, |id| lap(dims, &faces, id))?.processing);
    }
    Some(found)
}
