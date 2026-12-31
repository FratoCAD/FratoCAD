//! The bridle joint ("Scherzapfen"): two timbers that meet at their ends at an angle. The first ends in a tenon as
//! deep as the second is high, the second has a slot that is open at its end and at both sides.
//!
//! Both axes lie in one plane, or in two side by side. Seen square to it, each timber ends at the far side of the
//! other; the outer thirds of the first end at the near side already, and so does the middle one of the second.

use frato_geom::{Cut, DVec3, Frame, Shape};

use crate::element::ElementId;
use crate::geometry::{Beam, MAX_END_GAP, MIN_COS, OVERSHOOT, Solve, line_closest, plane_local};
use crate::joint::{Bridle, End};
use crate::model::Model;
use crate::part::IssueKind;
use crate::solve::{Contribution, end_plane_cut, rect_beam};

/// One of the two timbers, seen in the world.
struct Side<'a> {
    beam: Beam<'a>,
    end: End,
    /// Where its axis is nearest to that of the other one.
    hit: DVec3,
    /// Its extent square to its axis in the plane of the joint.
    height: f64,
    /// Out of it through the side that the other timber ends at.
    far: DVec3,
}

struct Seat<'a> {
    first: Side<'a>,
    second: Side<'a>,
    /// Square to the plane of the joint.
    across: DVec3,
    /// The wood that both have in common along `across`.
    common: (f64, f64),
}

impl<'a> Seat<'a> {
    fn of(
        model: &'a Model,
        (first, first_end): (ElementId, End),
        (second, second_end): (ElementId, End),
    ) -> Solve<Self> {
        let (a, b) = (rect_beam(model, first)?, rect_beam(model, second)?);
        let out = |beam: &Beam, end| beam.frame.vector_to_world(Beam::outward(end));
        let (da, db) = (out(&a, first_end), out(&b, second_end));
        let tip = |beam: &Beam, end| beam.frame.point_to_world(beam.centre(beam.end_x(end)));
        let (pa, pb) = (tip(&a, first_end), tip(&b, second_end));
        let cross = da.cross(db);
        if cross.length() < 1e-3 {
            return Err(IssueKind::ParallelAxes);
        }
        if cross.length() < MIN_COS {
            return Err(IssueKind::AngleTooSteep);
        }
        let (t, s) = line_closest(pa, da, pb, db).ok_or(IssueKind::ParallelAxes)?;
        if t.abs().max(s.abs()) > MAX_END_GAP {
            return Err(IssueKind::FarFromEnd);
        }
        let across = cross.normalize();
        let (thick_a, height_a) = a.section_along(a.frame.vector_to_local(across))?;
        let (thick_b, height_b) = b.section_along(b.frame.vector_to_local(across))?;
        let (at_a, at_b) = (across.dot(pa), across.dot(pb));
        let low = (at_a - thick_a / 2.0).max(at_b - thick_b / 2.0);
        let high = (at_a + thick_a / 2.0).min(at_b + thick_b / 2.0);
        if high - low < 1e-6 {
            return Err(IssueKind::NoOverlap);
        }
        Ok(Self {
            first: Side {
                beam: a,
                end: first_end,
                hit: pa + da * t,
                height: height_a,
                far: across.cross(da),
            },
            second: Side {
                beam: b,
                end: second_end,
                hit: pb + db * s,
                height: height_b,
                far: db.cross(across),
            },
            across,
            common: (low, high),
        })
    }

    /// Whether one of the two goes on behind the other by more than it is high, as where a post stands under the middle
    /// of a beam. The joint would saw it off there.
    fn goes_through(&self) -> bool {
        let past = |own: &Side<'_>, other: &Side<'_>| {
            let out = own.beam.frame.vector_to_world(Beam::outward(own.end));
            let tip = own
                .beam
                .frame
                .point_to_world(own.beam.centre(own.beam.end_x(own.end)));
            let sine = other.far.dot(out);
            let cosine = (1.0 - sine * sine).max(0.0).sqrt();
            let toe = (other.height + own.height * cosine) / 2.0 / sine;
            (tip - own.hit).dot(out) > toe + own.height
        };
        past(&self.first, &self.second) || past(&self.second, &self.first)
    }

    /// The point in the middle of the common wood on the line through `at` square to the plane of the joint.
    fn middle(&self, at: DVec3) -> DVec3 {
        let (low, high) = self.common;
        at + self.across * ((low + high) / 2.0 - self.across.dot(at))
    }
}

impl Model {
    /// Whether two timbers of a bridle joint meet with their ends as drawn, and neither goes on past the other.
    pub fn meets_at_ends(&self, p: &Bridle) -> bool {
        let seat = Seat::of(self, (p.first, p.first_end), (p.second, p.second_end));
        seat.is_ok_and(|seat| !seat.goes_through())
    }
}

/// How thick the wood is that both timbers have in common, square to the plane of the joint.
pub(crate) fn common(
    model: &Model,
    first: (ElementId, End),
    second: (ElementId, End),
) -> Solve<f64> {
    let (low, high) = Seat::of(model, first, second)?.common;
    Ok(high - low)
}

pub(crate) fn bridle(
    model: &Model,
    p: &Bridle,
    target: ElementId,
    range: (f64, f64),
) -> Solve<Contribution> {
    let seat = Seat::of(model, (p.first, p.first_end), (p.second, p.second_end))?;
    let (low, high) = seat.common;
    if p.thickness + 2.0 * p.clearance > high - low - 1e-6 {
        return Err(IssueKind::TenonOutsideSection);
    }
    let (own, other, back) = if target == p.first {
        (&seat.first, &seat.second, 0.0)
    } else if target == p.second {
        (&seat.second, &seat.first, p.clearance)
    } else {
        return Ok(Contribution::default());
    };
    let (beam, n) = (&own.beam, other.far);
    let far = plane_local(beam.frame, other.hit + n * (other.height / 2.0), n)?;
    let near = plane_local(beam.frame, other.hit - n * (other.height / 2.0 + back), n)?;
    // Some whole wood has to be left behind the joint.
    let start = beam.support_max(beam.end_x(own.end.opposite()), near.normal());
    if start >= near.normal().dot(near.origin()) - 1e-9 {
        return Err(IssueKind::CutsAwayPart);
    }
    let mut out = end_plane_cut(beam, own.end, &far, range)?;
    let middle = seat.middle(own.hit);
    if target == p.first {
        let across = beam.frame.vector_to_local(seat.across);
        let middle = beam.frame.point_to_local(middle);
        let by = across * (p.thickness / 2.0);
        let sides = [(-across, middle - by), (across, middle + by)].map(Some);
        out.cut_beside(beam, &near, middle, &sides, range)?;
    } else {
        out.cuts.push(Cut::Remove(slot(&seat, p, middle)?));
    }
    Ok(out)
}

/// The slot in the second timber, in its frame: as wide as the tenon with the clearance on both sides, from the near
/// side of the first timber out through the end.
fn slot(seat: &Seat<'_>, p: &Bridle, middle: DVec3) -> Solve<Shape> {
    let (first, second) = (&seat.first, &seat.second);
    let frame = second.beam.frame;
    let (n, along) = (first.far, first.far.cross(seat.across));
    let out = frame.vector_to_world(Beam::outward(second.end));
    let (sine, cosine) = (n.dot(out), along.dot(out).abs());
    let deep = first.height / 2.0 + p.clearance;
    // The wood of a leaning timber goes sideways with every millimetre into the joint.
    let half = second.height / 2.0 / sine + (deep + OVERSHOOT) * cosine / sine + OVERSHOOT;
    let wide = p.thickness + 2.0 * p.clearance;
    let level = n.dot(first.hit) - n.dot(middle);
    let foot = middle + n * (level - deep);
    let origin = foot - seat.across * (wide / 2.0) - along * half;
    let world = Frame::new(origin, n, seat.across)?;
    let size = DVec3::new(deep + first.height / 2.0 + OVERSHOOT, wide, 2.0 * half);
    Ok(Shape::block(frame.relative(&world)?, size)?)
}
