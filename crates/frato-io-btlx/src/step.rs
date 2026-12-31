//! The notch of a step joint in the host: `StepJointNotch`.
//!
//! The strut stands on the side from `StartX`, its back edge, for as long as it is high measured
//! aslant (`StrutHeight` square to it). It leans by `StrutInclination`, counted from the direction
//! of the end of the part (`Orientation start`) or of its start (`end`); we always choose the one
//! in which it is more than 90 degrees, so that the strut pushes away from `StartX`. `StepShape`:
//! `step` carries at the front, its face halving the outer angle, `StepDepth` deep; `heel` at the
//! back, square to the strut, `HeelDepth` deep; `double` is a heel with a step behind it. The
//! notch is as wide as the part, or with `NotchLimited` it runs from `StartY` for `NotchWidth`.

use frato_geom::{Cut, DVec2, DVec3, Shape};
use frato_timber::{Model, Section, Step, StepKind};

use crate::bounds::{SAME, SKIN};
use crate::processing::Processing;
use crate::side::Dims;

/// `cuts` are those of the joint in the host, in part coordinates: one tooth, or the heel and the
/// toe.
pub(crate) fn step_notch(model: &Model, p: &Step, dims: &Dims, cuts: &[Cut]) -> Option<Processing> {
    let mut teeth = Vec::new();
    let mut place = None;
    for cut in cuts {
        let Cut::Remove(Shape::Prism {
            frame,
            region,
            height,
        }) = cut
        else {
            return None;
        };
        // X runs along the face the way the strut pushes, Y out of the host.
        let bottom = region
            .outer()
            .iter()
            .copied()
            .reduce(|a, b| if b.y < a.y { b } else { a })?;
        let mut mouth: Vec<f64> = region
            .outer()
            .iter()
            .filter(|c| c.y > 0.0)
            .map(|c| bottom.x - (c.x - bottom.x) * bottom.y / (c.y - bottom.y))
            .collect();
        mouth.sort_by(f64::total_cmp);
        let [back, front] = mouth.as_slice() else {
            return None;
        };
        teeth.push((*back, bottom, *front));
        place = Some((*frame, *height));
    }
    let (frame, wide) = place?;
    let lean = |v: DVec2| v.y.atan2(v.x);
    let toe =
        |(_, bottom, front): (f64, DVec2, f64)| 2.0 * lean(DVec2::new(-bottom.y, front - bottom.x));
    let heel = |(back, bottom, _): (f64, DVec2, f64)| lean(DVec2::new(bottom.x - back, -bottom.y));
    let (shape, angle, heel_depth, step_depth, back) = match (p.kind, teeth.as_slice()) {
        (StepKind::Toe, [tooth]) => ("step", toe(*tooth), 0.0, -tooth.1.y, tooth.0),
        (StepKind::Heel, [tooth]) => ("heel", heel(*tooth), -tooth.1.y, 0.0, tooth.0),
        (StepKind::Double, [first, second]) => {
            ("double", heel(*first), -first.1.y, -second.1.y, first.0)
        }
        _ => return None,
    };
    let host = model.element(p.host)?;
    let across = host
        .frame
        .vector_to_world(dims.place.vector_to_world(frame.z()));
    let across = model.element(p.guest)?.frame.vector_to_local(across);
    let height = match model.element(p.guest)?.section()? {
        Section::Rect { height, .. } if across.y.abs() > across.z.abs() => height,
        Section::Rect { width, .. } => width,
        Section::Round { .. } => return None,
    };
    let id = (1..=4u8).find(|id| dims.side(*id).is_some_and(|s| s.z.dot(frame.y()) > SAME))?;
    let side = dims.side(id)?;
    let push = side.vector(frame.x()).x;
    if push.abs() < SAME {
        return None;
    }
    let origin = side.coords(frame.origin());
    let (_, whole) = dims.side_size(id);
    let other = origin.y + side.vector(frame.z()).y * wide;
    let (from, to) = (origin.y.min(other).max(0.0), origin.y.max(other).min(whole));
    let limited = from > SKIN || to < whole - SKIN;
    let (from, to) = if limited { (from, to) } else { (0.0, whole) };
    let inclination = 180.0 - angle.to_degrees();
    if origin.z.abs() > SKIN || to - from < SKIN || !(90.0..=179.9).contains(&inclination) {
        return None;
    }
    // What the parameters say must be what the model cuts.
    let last = teeth.last().filter(|_| p.kind != StepKind::Heel);
    if last.is_some_and(|t| ((t.2 - back) * angle.sin() - height).abs() > SKIN) {
        return None;
    }
    let start = DVec3::new(origin.x + push * back, from, 0.0);
    Some(
        Processing::new("StepJointNotch", id)
            .word("Orientation", if push > 0.0 { "start" } else { "end" })
            .number("StartX", start.x)
            .number("StartY", start.y)
            .number("StrutInclination", inclination)
            .flag("NotchLimited", limited)
            .number("NotchWidth", to - from)
            .number("StepDepth", step_depth)
            .number("HeelDepth", heel_depth)
            .number("StrutHeight", height)
            .word("StepShape", shape)
            .flag("Mortise", false),
    )
}
