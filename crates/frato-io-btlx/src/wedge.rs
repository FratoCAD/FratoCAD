//! A cut between two faces that meet in a line: `BirdsMouth` where it opens to a side of the part,
//! `DoubleCut` where it opens to an end.
//!
//! `BirdsMouth`: the line in which both faces meet, the valley, runs from the point
//! `(StartX, StartY)`, `StartDepth` below the side, across the part to `StartY + Width`, where it
//! lies `Depth` below the side. `Angle` is the one between the reference edge and the valley seen
//! from above, `Inclination1` and `Inclination2` are those of the faces, measured square to the
//! valley from a line parallel to the side. For `Orientation start`, `Angle` counts from the
//! direction of the start of the part and the inclinations from that of its end; for `end` it is
//! the other way round. What goes lies between both faces, and as neither front nor back is
//! limited, across the whole part. With `WidthCounterPartLimited` the first face is only
//! `WidthCounterPart` wide, measured square to the valley: there a third face ends the notch,
//! parallel to the second one.
//!
//! `DoubleCut`: two planes through the point `(StartX, StartY)` on the side, each with the `Angle`
//! and the `Inclination` of a `JackRafterCut`, the first one nearer to the reference edge. With
//! `Angle1` smaller than `Angle2` the wood between them goes and leaves a notch in the end.

use frato_geom::DVec3;

use crate::bounds::{Bound, SAME, SKIN};
use crate::jack::Slant;
use crate::processing::{Fit, Processing};
use crate::side::Dims;

/// The two faces of a purlin that a rafter lies against, square to them and into the purlin.
#[derive(Clone, Copy)]
pub(crate) struct Rest {
    pub seat: DVec3,
    pub heel: DVec3,
}

/// The seat of `rest` becomes the first face, whose width is that of the counterpart. Without it the
/// flatter face does. A third face can only be the one opposite the heel.
pub(crate) fn birds_mouth(
    dims: &Dims,
    faces: &[Bound],
    rest: Option<&Rest>,
    id: u8,
) -> Option<Fit> {
    let side = dims.side(id)?;
    let (_, width) = dims.side_size(id);
    let looks = |face: &Bound, way: DVec3| way.dot(face.normal) > SAME;
    let (a, b, breadth) = match faces {
        [a, b] => (a, b, None),
        [_, _, _] => {
            let Rest { seat, heel } = *rest?;
            let find = |way: DVec3| faces.iter().find(|face| looks(face, way));
            let (near, far) = (find(heel)?, find(-heel)?);
            (find(seat)?, near, Some(-(near.level + far.level)))
        }
        _ => return None,
    };
    if breadth.is_some_and(|breadth| breadth > 50_000.0) {
        return None;
    }
    let is_seat = |face: &Bound| rest.is_some_and(|rest| looks(face, rest.seat));
    let (a_is_seat, b_is_seat) = (is_seat(a), is_seat(b));
    let (a, b) = (a.seen_from(&side), b.seen_from(&side));
    let valley = a.normal.cross(b.normal);
    if valley.y.abs() < 1e-6 {
        return None;
    }
    // The valley as a point for each y across the side.
    let slope = valley / valley.y;
    let det = a.normal.x * b.normal.z - b.normal.x * a.normal.z;
    let foot = DVec3::new(
        (a.level * b.normal.z - b.level * a.normal.z) / det,
        0.0,
        (a.normal.x * b.level - b.normal.x * a.level) / det,
    );
    let at = |y: f64| foot + slope * y;
    let (mut from, mut to) = (0.0, width);
    // Where the valley comes out of the wood, the notch ends by itself.
    let out = -foot.z / slope.z;
    if at(from).z > 1e-6 {
        if slope.z >= 0.0 {
            return None;
        }
        from = out;
    }
    if at(to).z > 1e-6 {
        if slope.z <= 0.0 {
            return None;
        }
        to = out;
    }
    if to - from < SKIN {
        return None;
    }
    // Across the valley, seen from above, and up, square to it.
    let along = slope.normalize();
    let across = DVec3::new(slope.y, -slope.x, 0.0).normalize();
    let up = across.cross(along);
    let inclinations = |first: &Bound, second: &Bound| {
        let (n1, n2) = (first.normal, second.normal);
        let one = (-n1.dot(across)).atan2(n1.dot(up)).to_degrees();
        let two = n2.dot(across).atan2(-n2.dot(up)).to_degrees();
        let valid = |v: f64| (-1e-9..=180.0 + 1e-9).contains(&v);
        (valid(one) && valid(two) && one < two).then_some((one.max(0.0), two.min(180.0)))
    };
    let (one, two, first_is_seat, second_is_seat) = match inclinations(&a, &b) {
        Some((one, two)) => (one, two, a_is_seat, b_is_seat),
        None => {
            let (one, two) = inclinations(&b, &a)?;
            (one, two, b_is_seat, a_is_seat)
        }
    };
    let start = first_is_seat || (!second_is_seat && one <= 180.0 - two);
    let angle = 1.0f64.atan2(if start { -slope.x } else { slope.x });
    let (one, two) = if start {
        (one, two)
    } else {
        (180.0 - two, 180.0 - one)
    };
    let (begin, finish) = (at(from), at(to));
    let angle = angle.to_degrees();
    if !(0.1..=179.9).contains(&angle)
        || begin.x.abs() > 100_000.0
        || begin.z.min(finish.z) < -50_000.0
        || to.abs().max(from.abs()) > 50_000.0
    {
        return None;
    }
    let mut processing = Processing::new("BirdsMouth", id)
        .word("Orientation", if start { "start" } else { "end" })
        .number("StartX", begin.x)
        .number("StartY", from)
        .number("StartDepth", (-begin.z).max(0.0))
        .number("Angle", angle)
        .number("Inclination1", one)
        .number("Inclination2", two)
        .number("Depth", (-finish.z).max(0.0))
        .number("Width", to - from)
        .flag("WidthCounterPartLimited", breadth.is_some());
    if let Some(breadth) = breadth {
        processing = processing.number("WidthCounterPart", breadth);
    }
    let processing = processing
        .flag("HeightCounterPartLimited", false)
        .flag("FaceLimitedFront", false)
        .flag("FaceLimitedBack", false)
        .flag("LeadAngleParallel", true)
        .flag("LeadInclinationParallel", true)
        .flag("RafterNailHole", false);
    Some(Fit {
        deep: 0.0,
        // The side the notch opens to is the one both faces look at.
        off: 2.0 - a.normal.z - b.normal.z,
        processing,
    })
}

pub(crate) fn double_cut(dims: &Dims, faces: &[Bound], id: u8) -> Option<Fit> {
    let [a, b] = faces else { return None };
    let side = dims.side(id)?;
    let (a, b) = (a.seen_from(&side), b.seen_from(&side));
    let det = a.normal.x * b.normal.y - b.normal.x * a.normal.y;
    if det.abs() < 1e-6 {
        return None;
    }
    let x = (a.level * b.normal.y - b.level * a.normal.y) / det;
    let y = (a.normal.x * b.level - b.normal.x * a.level) / det;
    let (one, two) = (Slant::of(a.normal)?, Slant::of(b.normal)?);
    if one.end != two.end || x.abs() > 100_000.0 || y.abs() > 50_000.0 {
        return None;
    }
    let (one, two) = if one.angle < two.angle {
        (one, two)
    } else {
        (two, one)
    };
    let valley = a.normal.cross(b.normal).normalize_or_zero();
    Some(Fit {
        deep: 0.0,
        off: 1.0 - valley.z.abs(),
        processing: Processing::new("DoubleCut", id)
            .word("Orientation", if one.end { "end" } else { "start" })
            .number("StartX", x)
            .number("StartY", y)
            .number("Angle1", one.angle)
            .number("Inclination1", one.inclination)
            .number("Angle2", two.angle)
            .number("Inclination2", two.inclination),
    })
}
