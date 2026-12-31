//! The step joint ("Versatz"): the end of a leaning guest stands in a notch of the host.
//!
//! It is worked out in the side view, the plane of both axes: the origin is where the guest axis
//! meets the host face, X runs along the face in the direction the guest pushes, Y out of the host.

use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Region, Shape};

use crate::element::ElementId;
use crate::geometry::{
    ALIGNED, Beam, OVERSHOOT, Solve, face_plane, host_plane, plane_local, wedge,
};
use crate::joint::{Step, StepKind};
use crate::model::Model;
use crate::part::IssueKind;
use crate::solve::{Contribution, axis_hit, rect_beam};

/// How far the guest may lean, in degrees between its axis and the host face. Flatter, the notch
/// becomes a splinter; steeper, there is no push along the host that a step could take.
const LEAN: std::ops::RangeInclusive<f64> = 10.0..=80.0;
/// The heel of a double step is this much deeper than its toe, so that the wood in front of the
/// two notches shears at different heights.
const HEEL_TO_TOE: f64 = 1.25;

/// Refuses angles (in radians) at which no step joint can be made.
pub(crate) fn check_lean(angle: f64) -> Solve<()> {
    let degrees = angle.to_degrees();
    if LEAN.contains(&degrees) {
        Ok(())
    } else {
        Err(IssueKind::StepAngle { degrees })
    }
}

/// One notch in the side view: down from `back` to `bottom` and up to `front`.
#[derive(Clone, Copy)]
struct Tooth {
    back: DVec2,
    bottom: DVec2,
    front: DVec2,
}

/// The heel and the toe of the joint for a guest `height` high in the side view.
fn teeth(
    p: &Step,
    angle: f64,
    height: f64,
    thickness: f64,
) -> Solve<(Option<Tooth>, Option<Tooth>)> {
    let (sin, cos) = angle.sin_cos();
    let front = DVec2::new(height / (2.0 * sin), 0.0);
    let back = -front;
    let fits = |depth: f64, limit: f64| {
        let limit = limit.min(thickness);
        if depth < limit - 1e-6 {
            Ok(())
        } else {
            Err(IssueKind::TooDeep { depth, limit })
        }
    };
    let heel_depth = match p.kind {
        StepKind::Toe => None,
        StepKind::Heel => Some(p.depth),
        StepKind::Double => Some(p.heel_depth.unwrap_or(p.depth * HEEL_TO_TOE)),
    };
    let mut heel = None;
    if let Some(depth) = heel_depth {
        fits(depth, height * cos)?;
        heel = Some(Tooth {
            back,
            bottom: back + DVec2::new(depth * cos / sin, -depth),
            front: back + DVec2::new(depth / (sin * cos), 0.0),
        });
    }
    let mut toe = None;
    if p.kind != StepKind::Heel {
        let back = heel.map_or(back, |heel| heel.front);
        let slope = (angle / 2.0).tan();
        fits(p.depth, height.min((front.x - back.x) / slope))?;
        toe = Some(Tooth {
            back,
            bottom: front - DVec2::new(p.depth * slope, p.depth),
            front,
        });
    }
    Ok((heel, toe))
}

pub(crate) fn step(
    model: &Model,
    p: &Step,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let guest = rect_beam(model, p.guest)?;
    let host = rect_beam(model, p.host)?;
    let outward = Beam::outward(p.guest_end);
    let shoulder = host_plane(guest.frame, &host, p.host_face)?;
    let reach = axis_hit(&guest, p.guest_end, &host, p.host_face, &shoulder)?;
    let (_, out) = face_plane(&host, p.host_face);
    let push = host
        .frame
        .vector_to_local(guest.frame.vector_to_world(outward));
    let sin = -push.dot(out);
    let angle = sin.clamp(-1.0, 1.0).asin();
    check_lean(angle)?;

    // The notch runs square across the host, and the guest must not be twisted against it.
    let across = (push + out * sin).normalize().cross(out);
    if across.abs().max_element() < ALIGNED {
        return Err(IssueKind::Askew);
    }
    let (width, height) = guest.section_along(
        guest
            .frame
            .vector_to_local(host.frame.vector_to_world(across)),
    )?;
    let across = across.round();
    let along = out.cross(across);
    let hit = guest.centre(guest.end_x(p.guest_end)) + outward * reach;
    let origin = host.frame.point_to_local(guest.frame.point_to_world(hit));
    let span = |direction: DVec3| {
        let (size, at) = (direction.dot(host.size()), direction.dot(origin));
        (size.min(0.0) - at, size.max(0.0) - at)
    };

    let (heel, toe) = teeth(p, angle, height, out.dot(host.size()).abs())?;
    let front = toe.or(heel).map_or(0.0, |tooth| tooth.front.x);
    if front > span(along).1 - 1e-6 {
        return Err(IssueKind::NoBearingWood);
    }
    let mut result = Contribution::default();
    if target == p.host {
        let (low, high) = span(across);
        let (mut from, mut to) = (-width / 2.0, width / 2.0);
        if p.full_width || from <= low + 1e-6 {
            from = low - OVERSHOOT;
        }
        if p.full_width || to >= high - 1e-6 {
            to = high + OVERSHOOT;
        }
        let frame = Frame::new(origin + across * from, along, out)?;
        for tooth in [heel, toe] {
            let Some(tooth) = tooth else {
                result.leave_out();
                continue;
            };
            // Both faces run on beyond the host face, so that nothing ends exactly in it.
            let longer = 1.0 - OVERSHOOT / tooth.bottom.y;
            let past = |corner: DVec2| tooth.bottom + (corner - tooth.bottom) * longer;
            let region = Region::new(
                vec![tooth.bottom, past(tooth.front), past(tooth.back)],
                Vec::new(),
            )?;
            result
                .cuts
                .push(Cut::Remove(Shape::prism(frame, region, to - from)?));
        }
        return Ok(result);
    }
    if target != p.guest {
        return Ok(result);
    }

    let axis = DVec2::new(angle.cos(), -sin);
    let corner = DVec2::new(height / (2.0 * sin), 0.0);
    if guest.length + reach - axis.dot(corner) <= 1e-9 {
        return Err(IssueKind::CutsAwayPart);
    }
    let plane = |at: DVec2, normal: DVec2| {
        let to_host = |v: DVec2| along * v.x + out * v.y;
        plane_local(
            guest.frame,
            host.frame.point_to_world(origin + to_host(at)),
            host.frame.vector_to_world(to_host(normal)),
        )
    };
    // The face that does not carry, and the farthest point of what stays in front of it.
    let (rest, tip): (Plane, DVec2) = match toe {
        Some(toe) => {
            let seat = (toe.bottom - toe.back).normalize();
            let down = DVec2::new(seat.y, -seat.x);
            let rise = toe.front - toe.bottom;
            let share = p.gap / -down.dot(rise);
            if !(0.0..1.0).contains(&share) {
                return Err(IssueKind::Degenerate);
            }
            let (sin, cos) = (angle / 2.0).sin_cos();
            let face = plane(toe.front, DVec2::new(cos, -sin))?;
            result.cuts.push(Cut::Trim(face));
            (
                plane(toe.back - down * p.gap, down)?,
                toe.bottom + rise * share,
            )
        }
        None => {
            result.leave_out();
            (
                plane(DVec2::new(0.0, p.gap), DVec2::NEG_Y)?,
                corner - axis * (p.gap / sin),
            )
        }
    };
    let mut farthest = axis.dot(tip);
    match heel {
        Some(heel) => {
            farthest = farthest.max(axis.dot(heel.bottom));
            let carrying = plane(heel.bottom, axis)?;
            let radius = guest.farthest(hit, range) + OVERSHOOT;
            result
                .cuts
                .push(Cut::Remove(wedge(&carrying, &rest, hit, radius)?));
        }
        None => {
            // Its only face is another one than the first of the wedge.
            result.leave_out();
            result.cuts.push(Cut::Trim(rest));
        }
    }
    result.extend(p.guest_end, reach + farthest);
    Ok(result)
}
