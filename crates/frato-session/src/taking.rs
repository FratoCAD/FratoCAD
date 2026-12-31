//! Where along a beam a joint takes wood, for splitting and welding: a joint that works on both pieces
//! belongs to both, and a cut of one piece must not grow into the next.

use std::panic::{AssertUnwindSafe, catch_unwind};

use frato_geom::{Convex, Cut, DVec3, Frame, Plane, Shape};
use frato_timber::wood::sides;
pub(crate) use frato_timber::wood::{NOTHING, meets, taken, wood, wood_between};
use frato_timber::{Element, ElementId, JointParams, Kind, Model, Part, PlaneCut, Recess, Section};

use crate::engine::ROUNDING;
use crate::geometry::Geometry;

/// Shorter than this is no timber (mm).
const SPLINTER: f64 = 0.1;
/// A notch that comes nearer to an end than this may be what makes the end (mm).
const NEAR_END: f64 = 1.0;
/// A chip that breaks off is no piece of the timber: smaller than this, as `model.check` has it (mm3).
const CHIP: f64 = 1_000.0;
/// More planes than this a notch does not have.
const MOST_SIDES: usize = 6;

/// From where to where this wood goes along X.
fn along(wood: &Convex) -> (f64, f64) {
    let along = wood.corners().iter().map(|corner| corner.x);
    along.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)))
}

/// What the planes at its ends leave of a squared beam. None for a round one and one of steel, as nobody can tell the
/// end of a slanting cut from the box around it.
fn between_ends(element: &Element, part: &Part) -> Option<Convex> {
    let Kind::Beam {
        section: Section::Rect { .. },
        length,
    } = &element.kind
    else {
        return None;
    };
    let (before, beyond) = part.extension;
    let blank = wood_between(element, -before, length + beyond)?;
    let mut ends = part.cuts.iter().filter_map(|cut| match &cut.cut {
        Cut::Trim(plane) => Some(plane),
        Cut::Remove(_) => None,
    });
    ends.try_fold(blank, |blank, plane| blank.behind(plane))
}

/// How long a beam is to be sawn: from the first to the last point of what its end cuts leave. For a round one the
/// blank.
pub(crate) fn sawn_length(element: &Element, part: &Part) -> f64 {
    between_ends(element, part).map_or_else(
        || part.gross_length(),
        |left| {
            let (low, high) = along(&left);
            high - low
        },
    )
}

/// From where to where the finished beam goes along its axis, tenons included, as [`crate::engine::Engine::span`] has it
/// later. Where nothing but planes makes the ends of a squared beam they tell it, else its solid does. None for what is
/// no beam and for what has no solid.
pub(crate) fn finished_span(
    geometry: &dyn Geometry,
    model: &Model,
    id: ElementId,
) -> Option<(f64, f64)> {
    let (element, part) = (model.element(id)?, model.part(id).ok()?);
    if !element.has_free_length() {
        return None;
    }
    let drawn = (-part.extension.0, element.length() + part.extension.1);
    if part.cuts.is_empty() {
        return Some(drawn);
    }
    let planes = between_ends(element, &part);
    if let Some(left) = &planes {
        let (low, high) = along(left);
        let is_at_end = |cut: &Cut| {
            let gone = taken(cut, left).map(|gone| along(&gone));
            gone.is_some_and(|(from, to)| from < low + NEAR_END || to > high - NEAR_END)
        };
        let mut tools = part.cuts.iter().map(|cut| &cut.cut);
        if !tools.any(|cut| matches!(cut, Cut::Remove(_)) && is_at_end(cut)) {
            return Some((low, high));
        }
    }
    let around = catch_unwind(AssertUnwindSafe(|| {
        let done = geometry.evaluate(&part).ok()?;
        let around = geometry.bounds(&done.solid, &Frame::WORLD).ok();
        let is_nothing = around.is_some() && done.volume <= NOTHING;
        (done.is_solid() && !is_nothing).then_some(around)
    }));
    let Some(around) = around.ok()?? else {
        // A geometry that measures no solids has nothing better than the planes.
        return planes.as_ref().map(along);
    };
    let settled = |found: f64, drawn: f64| {
        if (found - drawn).abs() < ROUNDING {
            drawn
        } else {
            found
        }
    };
    let (from, to) = (
        settled(around.min.x, drawn.0),
        settled(around.max.x, drawn.1),
    );
    (from.is_finite() && to.is_finite() && from < to).then_some((from, to))
}

/// The same cut as a joint that needs no other timber. `None` for round tools and for shapes that a notch
/// cannot have.
pub(crate) fn own_cut(cut: &Cut, element: ElementId) -> Option<JointParams> {
    match cut {
        Cut::Trim(plane) => Some(JointParams::PlaneCut(PlaneCut {
            element,
            point: plane.origin(),
            normal: plane.normal(),
            keep: plane.origin() - plane.normal(),
        })),
        Cut::Remove(shape) => {
            let (sides, is_exact) = sides(shape);
            let fits = is_exact && sides.len() <= MOST_SIDES;
            fits.then_some(JointParams::Recess(Recess {
                element,
                sides,
                counted: None,
            }))
        }
    }
}

/// The plane of a cut, its normal towards the wood that goes, in the frame of the element.
pub(crate) fn removing(cut: &PlaneCut) -> Option<Plane> {
    let normal = cut.normal.try_normalize()?;
    let normal = if normal.dot(cut.keep - cut.point) > 0.0 {
        -normal
    } else {
        normal
    };
    Plane::new(cut.point, normal).ok()
}

/// The same joint at another place of the element, for those that are given in its frame.
pub(crate) fn shift(params: &mut JointParams, by: DVec3) {
    match params {
        JointParams::PlaneCut(cut) => {
            cut.point += by;
            cut.keep += by;
        }
        JointParams::Recess(recess) => *recess = recess.shifted(by),
        _ => {}
    }
}

/// The same cut somewhere else.
pub(crate) fn moved(cut: &Cut, by: DVec3) -> Option<Cut> {
    let mut cut = cut.clone();
    match &mut cut {
        Cut::Trim(plane) => *plane = Plane::new(plane.origin() + by, plane.normal()).ok()?,
        Cut::Remove(
            Shape::Block { frame, .. }
            | Shape::Prism { frame, .. }
            | Shape::Cylinder { frame, .. }
            | Shape::Body { frame, .. },
        ) => *frame = frame.moved(by).ok()?,
    }
    Some(cut)
}

/// Whether this cut takes all of that wood. One whose shape is only known by the box around it does not count.
pub(crate) fn covers(cut: &Cut, wood: &Convex) -> bool {
    let is_known = match cut {
        Cut::Trim(_) | Cut::Remove(Shape::Cylinder { .. }) => true,
        Cut::Remove(shape) => sides(shape).1,
    };
    is_known && volume(cut, wood) > wood.volume() - NOTHING
}

/// How much a cut takes from this wood (mm3).
pub(crate) fn volume(cut: &Cut, wood: &Convex) -> f64 {
    taken(cut, wood).map_or(0.0, |gone| gone.volume())
}

/// What some bores took from this wood and others take now: how much is gone that was there, and how much is there
/// that was gone (mm3).
pub(crate) fn compared(was: &[Cut], now: &[Cut], wood: &Convex) -> (f64, f64) {
    let beyond = |cuts: &[Cut], others: &[Cut]| -> f64 {
        let gone = cuts.iter().filter_map(|cut| taken(cut, wood));
        gone.map(|gone| {
            let most = others.iter().map(|other| volume(other, &gone));
            gone.volume() - most.fold(0.0, f64::max)
        })
        .filter(|more| *more > NOTHING)
        .sum()
    };
    (beyond(now, was), beyond(was, now))
}

/// How many bodies the cuts of a part leave, told by its solid. Planes alone leave one of a squared timber. One, if the
/// geometry cannot tell.
pub(crate) fn bodies(geometry: &dyn Geometry, part: &Part) -> usize {
    let mut cuts = part.cuts.iter().map(|cut| &cut.cut);
    if matches!(part.blank, Shape::Block { .. }) && cuts.all(|cut| matches!(cut, Cut::Trim(_))) {
        return 1;
    }
    let found = catch_unwind(AssertUnwindSafe(|| {
        let made = geometry.evaluate(part).ok()?;
        let pieces = made
            .is_solid()
            .then(|| geometry.pieces(&made.solid))?
            .ok()?;
        Some(pieces.iter().filter(|piece| piece.volume >= CHIP).count())
    }));
    found.ok().flatten().unwrap_or(1)
}

/// What is left of a part (mm3). `None` if the geometry cannot tell.
pub(crate) fn volume_left(geometry: &dyn Geometry, part: &Part) -> Option<f64> {
    let made = catch_unwind(AssertUnwindSafe(|| geometry.evaluate(part)));
    made.ok()?.ok().map(|made| made.volume)
}

/// Whether these cuts leave nothing of a part. Planes and boxes tell most of it; only when the cuts could take
/// everything together, the geometry is asked.
pub(crate) fn is_nothing_left(geometry: &dyn Geometry, element: &Element, part: &Part) -> bool {
    let (before, _) = part.extension;
    let length = part.gross_length() - before;
    let Some(blank) = wood_between(element, -before, length) else {
        return false;
    };
    let mut rest = blank;
    for cut in &part.cuts {
        if let Cut::Trim(plane) = &cut.cut {
            let mut corners = rest.corners().iter();
            if corners.all(|corner| plane.signed_distance(*corner) > -1e-6) {
                return true;
            }
            // Without an answer it stays as large as it was, and the geometry tells.
            rest = rest.behind(plane).unwrap_or(rest);
        }
    }
    let is_there = |rest: &Convex| {
        let along = rest.corners().iter().map(|corner| corner.x);
        let (low, high) = along.fold((f64::MAX, f64::MIN), |(l, h), x| (l.min(x), h.max(x)));
        high - low > SPLINTER && rest.volume() > NOTHING
    };
    if !is_there(&rest) {
        return true;
    }
    let tools = part.cuts.iter().map(|cut| &cut.cut);
    let tools = tools.filter(|cut| matches!(cut, Cut::Remove(_)));
    let removed: f64 = tools.map(|cut| volume(cut, &rest)).sum();
    // The box around a round timber has wood at its corners that is not there, and most of that around steel is air.
    let is_round = element.profile().is_some()
        || matches!(
            &element.kind,
            Kind::Beam {
                section: Section::Round { .. },
                ..
            }
        );
    if !is_round && removed < rest.volume() / 2.0 {
        return false;
    }
    let made = catch_unwind(AssertUnwindSafe(|| geometry.evaluate(part)));
    made.is_ok_and(|made| match made {
        Ok(made) => made.is_solid() && made.volume <= NOTHING,
        Err(error) => error.nothing_left,
    })
}
