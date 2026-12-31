//! The dovetail ("Schwalbenschwanz"): a guest hung or slid into the side of the host.
//!
//! It is worked out in the guest's frame: `u` runs along the axis into the host, `up` towards the
//! side the guest comes in from, `across` square to both.

use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Region, Shape};

use crate::element::ElementId;
use crate::geometry::{
    Beam, MEET_TOLERANCE, OVERSHOOT, Solve, clip_polygon, face_plane, host_plane, reframe,
};
use crate::in_the_open::{Edge, Edges};
use crate::joint::Dovetail;
use crate::model::Model;
use crate::part::IssueKind;
use crate::solve::{Contribution, axis_hit, rect_beam, shoulder_toe};

/// The flank must meet the host face at least at this angle (radians), or its edge is a splinter.
const SHARPEST_EDGE: f64 = 0.1;

/// Lengths and widths that are tried for one that fits go in steps of this (mm).
const STEP: f64 = 10.0;
/// How much longer than wanted a dovetail may get for that.
const LONGER: f64 = 50.0;

/// A dovetail that is too wide for its slant is refused with measures that fit.
pub(crate) fn dovetail(
    model: &Model,
    p: &Dovetail,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let made = cuts(model, p, target, range);
    if !matches!(made, Err(IssueKind::AngleTooSteep)) {
        return made;
    }
    match fitting(model, p, range) {
        Some((width, length)) => Err(IssueKind::DovetailTooWide { width, length }),
        None => made,
    }
}

/// The width and the length nearest to the wanted ones that fit at both timbers: the shortest dovetail that is
/// at least a third as wide as the guest, else the widest one.
fn fitting(model: &Model, p: &Dovetail, range: (f64, f64)) -> Option<(f64, f64)> {
    let guest = rect_beam(model, p.guest).ok()?;
    let host = rect_beam(model, p.host).ok()?;
    let (_, entry_out) = face_plane(&host, p.entry);
    let up = host.frame.vector_to_world(entry_out);
    let (_, across) = guest.section_along(guest.frame.vector_to_local(up)).ok()?;
    let steps = |from: f64| (0..).map(move |step| from + STEP * f64::from(step));
    let mut best: Option<(f64, f64)> = None;
    let lengths = steps(p.length).take_while(|length| *length <= p.length + LONGER);
    for length in lengths {
        let widest = (p.width / STEP).ceil() * STEP - STEP;
        let mut widths = steps(0.0)
            .map(|less| widest - less)
            .take_while(|width| *width >= STEP);
        let fits = |width: &f64| {
            let (width, length) = (*width, length);
            let tried = Dovetail {
                width,
                length,
                ..*p
            };
            [p.guest, p.host]
                .into_iter()
                .all(|id| cuts(model, &tried, id, range).is_ok())
        };
        let Some(width) = widths.find(fits) else {
            continue;
        };
        if best.is_none_or(|(most, _)| width > most) {
            best = Some((width, length));
        }
        if width >= across / 3.0 {
            break;
        }
    }
    best
}

/// How a dovetail stands, in the frame of its guest.
struct Seat<'a> {
    guest: Beam<'a>,
    host: Beam<'a>,
    shoulder: Plane,
    /// How far the axis of the guest goes on from its end to the shoulder.
    reach: f64,
    /// Out of the end of the guest, towards the side it is put in from, and square to both.
    u: DVec3,
    up: DVec3,
    across: DVec3,
    /// Of the guest, along `up` and along `across`.
    height: f64,
    width: f64,
    /// Where the axis of the guest meets the shoulder.
    centre: DVec3,
    /// How wide the dovetail is there.
    neck: f64,
}

impl<'a> Seat<'a> {
    fn of(model: &'a Model, p: &Dovetail) -> Solve<Self> {
        let guest = rect_beam(model, p.guest)?;
        let host = rect_beam(model, p.host)?;
        let shoulder = host_plane(guest.frame, &host, p.host_face)?;
        let reach = axis_hit(&guest, p.guest_end, &host, p.host_face, &shoulder)?;
        let u = Beam::outward(p.guest_end);
        let (_, entry_out) = face_plane(&host, p.entry);
        let up = guest
            .frame
            .vector_to_local(host.frame.vector_to_world(entry_out));
        let (height, width) = guest.section_along(up)?;
        let up = up.round();
        let centre = guest.centre(guest.end_x(p.guest_end)) + u * reach;
        Ok(Self {
            guest,
            host,
            shoulder,
            reach,
            u,
            up,
            across: up.cross(u),
            height,
            width,
            centre,
            neck: p.width - 2.0 * p.length * p.flank.tan(),
        })
    }
}

/// The edges of the dovetail: of both flanks, at its foot and at its top or where its host ends below that.
pub(crate) fn edges(model: &Model, p: &Dovetail) -> Solve<Edges> {
    let seat = Seat::of(model, p)?;
    let (point, out) = face_plane(&seat.host, p.entry);
    let centre = seat.guest.frame.point_to_world(seat.centre);
    let below = out.dot(point - seat.host.frame.point_to_local(centre));
    let foot = seat.height / 2.0 - p.height;
    let top = (seat.height / 2.0).min(below).max(foot);
    let flanks = [1.0, -1.0].map(|sign| {
        [foot, top].map(|at| Edge {
            from: seat.centre + seat.across * (sign * seat.neck / 2.0) + seat.up * at,
            way: seat.u + seat.across * (sign * p.flank.tan()),
            length: p.length,
        })
    });
    // Walk round the shoulder, not across the diagonal.
    let [[a, b], [c, d]] = flanks;
    Ok(Edges {
        edges: vec![a, b, d, c],
        shoulder: seat.shoulder,
    })
}

fn cuts(model: &Model, p: &Dovetail, target: ElementId, range: (f64, f64)) -> Solve<Contribution> {
    let Seat {
        guest,
        host,
        shoulder,
        reach,
        u,
        up,
        across,
        height,
        width,
        centre,
        neck,
    } = Seat::of(model, p)?;
    let (entry_point, entry_out) = face_plane(&host, p.entry);
    let (tan, cos) = (p.flank.tan(), p.flank.cos());
    if neck < MEET_TOLERANCE || p.width > width + 1e-9 || p.height > height + 1e-9 {
        return Err(IssueKind::TenonOutsideSection);
    }
    if shoulder.normal().dot(u).clamp(-1.0, 1.0).asin() < p.flank + SHARPEST_EDGE {
        return Err(IssueKind::AngleTooSteep);
    }

    let foot = height / 2.0 - p.height;
    // The side of the mortise at `x` beyond the shoulder; the clearance lies square to the flank.
    let side = |x: f64| neck / 2.0 + x * tan + p.clearance / cos;
    let deep = p.length + p.clearance;
    let inside = |v: DVec2| shoulder.signed_distance(centre + u * v.x + across * v.y);
    let tip = [DVec2::new(deep, side(deep)), DVec2::new(deep, -side(deep))];
    if tip.iter().any(|corner| inside(*corner) < MEET_TOLERANCE) {
        return Err(IssueKind::AngleTooSteep);
    }
    let (_, out) = face_plane(&host, p.host_face);
    let limit = out.dot(host.size()).abs();
    let depth = tip.iter().map(|corner| inside(*corner)).fold(0.0, f64::max);
    if depth > limit - 1e-6 {
        return Err(IssueKind::TooDeep { depth, limit });
    }
    // How far the foot lies under the side the guest comes in from.
    let foot_in_host = host
        .frame
        .point_to_local(guest.frame.point_to_world(centre + up * foot));
    let below = entry_out.dot(entry_point - foot_in_host);
    if below < 1e-6 {
        return Err(IssueKind::DoNotMeet);
    }
    if below > entry_out.dot(host.size()).abs() - 1e-6 {
        return Err(IssueKind::NoBearingWood);
    }

    let mut result = Contribution::default();
    if target == p.guest {
        // An oblique shoulder ends in a toe, which can lie further out than the tip of the dovetail.
        let toe = shoulder_toe(&guest, &shoulder);
        result.end_at(&guest, p.guest_end, reach + p.length.max(toe), range)?;
        let flank = |sign: f64| {
            (
                across * (sign * cos) - u * p.flank.sin(),
                centre + across * (sign * neck / 2.0),
            )
        };
        let sides = [
            Some(flank(1.0)),
            Some(flank(-1.0)),
            (p.height < height - 1e-9).then(|| (-up, centre + up * foot)),
            (toe > p.length + 1e-9).then(|| (u, centre + u * p.length)),
        ];
        result.cut_beside(&guest, &shoulder, centre, &sides, range)?;
    } else if target == p.host {
        // Between the flanks, from where they would meet, up to the tip; what lies clear of the
        // host is left out.
        let apex = DVec2::new(-(neck / 2.0 + p.clearance / cos) / tan, 0.0);
        let [left, right] = tip;
        let corners = clip_polygon(&[apex, right, left], |v| inside(v) + OVERSHOOT);
        let frame = Frame::new(centre + up * foot, u, across)?;
        result.cuts.push(Cut::Remove(Shape::prism(
            reframe(guest.frame, &frame, host.frame)?,
            Region::new(corners, Vec::new())?,
            below + OVERSHOOT,
        )?));
    }
    Ok(result)
}
