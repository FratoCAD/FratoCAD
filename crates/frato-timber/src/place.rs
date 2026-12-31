//! Where things lie to each other: the place of a joint, and the gap between two elements.

use frato_geom::{DVec3, Frame};

use crate::element::{Element, ElementId};
use crate::geometry::{Beam, MIN_COS, blank_corners, face_plane, line_closest};
use crate::joint::{End, Face, Joint, JointParams, RidgeCut};
use crate::model::Model;
use crate::solve::{beam, ridge_apex};
use crate::steel::Side;

/// How often [`Model::distance`] goes from one box to the other and back.
const WAYS_TO_AND_FRO: usize = 50;

/// The place of a joint: the point in the world that belongs to both of its elements. Where a guest
/// stands on a host, it is where the axis of the guest goes through the face of the host; where a
/// rafter lies on a purlin, it is on the axis of the purlin. It is found also where the joint does not
/// fit at the moment. `None` for what has no such place.
pub(crate) fn joint_place(model: &Model, params: &JointParams) -> Option<DVec3> {
    match params {
        JointParams::Trim(p) => on_face(model, (p.guest, p.guest_end), (p.host, p.host_face)),
        JointParams::Tenon(p) => on_face(model, (p.guest, p.guest_end), (p.host, p.host_face)),
        JointParams::Step(p) => on_face(model, (p.guest, p.guest_end), (p.host, p.host_face)),
        JointParams::Dovetail(p) => on_face(model, (p.guest, p.guest_end), (p.host, p.host_face)),
        JointParams::Hanger(p) => on_face(model, (p.guest, p.guest_end), (p.host, p.host_face)),
        JointParams::Bracket(p) => p.place(model),
        JointParams::HalfLap(p) => crossing(model, p.first, p.second),
        JointParams::Bridle(p) => crossing(model, p.first, p.second),
        JointParams::Birdsmouth(p) => nearest(model, p.purlin, p.rafter).map(|(at, _)| at),
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            ..
        }) => {
            let (a, b) = (beam(model, *first).ok()?, beam(model, *second).ok()?);
            let (pa, pb) = ridge_apex((&a, *first_end), (&b, *second_end));
            Some((pa + pb) / 2.0)
        }
        JointParams::Splice(p) => {
            let end = |id: ElementId, end: End| {
                let beam = beam(model, id).ok()?;
                Some(beam.frame.point_to_world(beam.centre(beam.end_x(end))))
            };
            Some((end(p.first, p.first_end)? + end(p.second, p.second_end)?) / 2.0)
        }
        JointParams::EndCut(_)
        | JointParams::RidgeCut(RidgeCut::Plumb { .. })
        | JointParams::Drilling(_)
        | JointParams::PlaneCut(_)
        | JointParams::Notch(_)
        | JointParams::Recess(_)
        | JointParams::Head(_)
        | JointParams::EdgeProfile(_)
        | JointParams::Fastener(_) => None,
    }
}

impl Model {
    /// Where the guest of a joint stands on the side of `host`, or of a piece of that: how far along it the axis of the
    /// guest arrives, and how far from there to both sides it is near, which is what it covers and once its thickness.
    /// Of two timbers that cross, each is the guest of the other.
    pub fn stand(&self, joint: &Joint, host: ElementId) -> Option<(f64, f64)> {
        let (guest, name, face) = match &joint.params {
            JointParams::Trim(p) => (p.guest, p.host, p.host_face),
            JointParams::Tenon(p) => (p.guest, p.host, p.host_face),
            JointParams::Step(p) => (p.guest, p.host, p.host_face),
            JointParams::Dovetail(p) => (p.guest, p.host, p.host_face),
            JointParams::Hanger(p) => (p.guest, p.host, p.host_face),
            JointParams::HalfLap(p) => return self.crosses(joint, host, [p.first, p.second]),
            JointParams::Birdsmouth(p) => return self.crosses(joint, host, [p.rafter, p.purlin]),
            _ => return None,
        };
        if joint.name_of(host) != name || matches!(face, Face::XMin | Face::XMax) {
            return None;
        }
        let (guest, host) = (beam(self, guest).ok()?, beam(self, host).ok()?);
        let at = host.frame.point_to_local(joint_place(self, &joint.params)?);
        let (_, outward) = face_plane(&host, face);
        let slant = host
            .frame
            .vector_to_world(outward)
            .dot(guest.frame.x())
            .abs();
        Some((at.x, nearness(&guest, slant)))
    }

    /// The same for the timbers of a joint that sits where they cross.
    fn crosses(&self, joint: &Joint, host: ElementId, pair: [ElementId; 2]) -> Option<(f64, f64)> {
        let name = joint.name_of(host);
        let guest = pair.into_iter().find(|id| *id != name)?;
        let (at, _) = nearest(self, host, guest)?;
        let (guest, host) = (beam(self, guest).ok()?, beam(self, host).ok()?);
        let slant = host.frame.x().cross(guest.frame.x()).length();
        let at = host.frame.point_to_local(at).x;
        // An end that is no further away than this may be one that a lap with a back cut moves.
        let ends = guest.width().hypot(guest.height()) / slant.max(MIN_COS);
        Some((at, nearness(&guest, slant).max(ends)))
    }
}

/// What a timber covers of another one to each side of its axis, and once its thickness. `slant` is the sine of the angle
/// between it and the side it is on.
fn nearness(guest: &Beam<'_>, slant: f64) -> f64 {
    let thick = guest.width().max(guest.height());
    thick / 2.0 / slant.max(MIN_COS) + thick
}

fn on_face(model: &Model, guest: (ElementId, End), host: (ElementId, Face)) -> Option<DVec3> {
    let g = beam(model, guest.0).ok()?;
    let side = Side::of(model, host.0, host.1).ok()?;
    let normal = side.out;
    let from = g.frame.point_to_world(g.centre(g.end_x(guest.1)));
    let axis = g.frame.x();
    let along = normal.dot(axis);
    (along.abs() >= MIN_COS).then(|| from + axis * (normal.dot(side.point - from) / along))
}

/// The middle between the axes of two beams where they are nearest to each other.
pub(crate) fn crossing(model: &Model, a: ElementId, b: ElementId) -> Option<DVec3> {
    let (on_a, on_b) = nearest(model, a, b)?;
    Some((on_a + on_b) / 2.0)
}

/// The points on the axes of two beams that are nearest to each other. Parallel ones have none.
fn nearest(model: &Model, a: ElementId, b: ElementId) -> Option<(DVec3, DVec3)> {
    let (a, b) = (beam(model, a).ok()?, beam(model, b).ok()?);
    let start = |beam: &Beam<'_>| beam.frame.point_to_world(beam.centre(0.0));
    let (pa, pb) = (start(&a), start(&b));
    let (da, db) = (a.frame.x(), b.frame.x());
    let (t, s) = line_closest(pa, da, pb, db)?;
    Some((pa + da * t, pb + db * s))
}

/// The box around an element as drawn: its middle, and half of its extent along each axis of its
/// frame, all in the world.
#[derive(Clone, Copy)]
pub(crate) struct Around {
    pub middle: DVec3,
    half: [DVec3; 3],
}

impl Around {
    pub fn of(element: &Element) -> Self {
        let corners = blank_corners(element, (0.0, element.length()));
        Self::of_corners(&element.frame, &corners)
    }

    /// The box along the axes of a frame around points that are given in it.
    pub fn of_corners(frame: &Frame, corners: &[DVec3]) -> Self {
        let (low, high) = corners.iter().fold(
            (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
            |(l, h), c| (l.min(*c), h.max(*c)),
        );
        let half = (high - low) / 2.0;
        Self {
            middle: frame.point_to_world((low + high) / 2.0),
            half: [frame.x() * half.x, frame.y() * half.y, frame.z() * half.z],
        }
    }

    /// A box that starts at the origin of a frame in the world.
    pub fn of_block(frame: &Frame, size: DVec3) -> Self {
        let half = size / 2.0;
        Self {
            middle: frame.point_to_world(half),
            half: [frame.x() * half.x, frame.y() * half.y, frame.z() * half.z],
        }
    }

    /// Half of the extent along a direction.
    pub fn reach(&self, direction: DVec3) -> f64 {
        self.half.iter().map(|h| h.dot(direction).abs()).sum()
    }

    /// The place in the box that is nearest to a point.
    pub fn nearest(&self, point: DVec3) -> DVec3 {
        let from = point - self.middle;
        self.half.iter().fold(self.middle, |at, half| {
            let square = half.length_squared();
            let along = if square > 0.0 {
                (from.dot(*half) / square).clamp(-1.0, 1.0)
            } else {
                0.0
            };
            at + *half * along
        })
    }

    /// How far a point lies outside; 0 inside.
    pub fn distance(&self, point: DVec3) -> f64 {
        self.nearest(point).distance(point)
    }
}

/// The gap between the boxes of two elements; negative by how far one would have to move so that they
/// only touch. Two boxes are apart if they are so along the normal of a face or square to an edge of
/// each.
pub(crate) fn gap(a: &Around, b: &Around) -> f64 {
    let faces = a.half.iter().chain(&b.half).copied();
    let edges = a
        .half
        .iter()
        .flat_map(|p| b.half.iter().map(|q| p.cross(*q)));
    faces
        .chain(edges.filter(|axis| axis.length() > 1e-6))
        .filter_map(DVec3::try_normalize)
        .map(|axis| gap_along(a, b, axis))
        .fold(f64::MIN, f64::max)
}

/// The gap between two boxes in one direction, a unit vector; negative by how far they overlap in it.
pub(crate) fn gap_along(a: &Around, b: &Around, axis: DVec3) -> f64 {
    (b.middle - a.middle).dot(axis).abs() - a.reach(axis) - b.reach(axis)
}

impl Model {
    /// The gap between two elements as drawn, without their joints: 0 if they touch, negative by how
    /// far they reach into each other. Round timbers and outlines that are no rectangle count with the
    /// box around them.
    pub fn gap(&self, a: ElementId, b: ElementId) -> Option<f64> {
        let around = |id| self.element(id).map(Around::of);
        Some(gap(&around(a)?, &around(b)?))
    }

    /// How far two elements are apart as drawn, between the places where they are nearest to each
    /// other; 0 if they touch. The boxes around them count, as for [`Model::gap`].
    pub fn distance(&self, a: ElementId, b: ElementId) -> Option<f64> {
        let around = |id| self.element(id).map(Around::of);
        let (a, b) = (around(a)?, around(b)?);
        // Where a corner is nearest to a corner or an edge, no face and no pair of edges gives the
        // distance. Going from box to box finds the way there; whatever it finds, the gap along it is
        // never more than the distance.
        let (mut at, mut other) = (a.middle, b.middle);
        for _ in 0..WAYS_TO_AND_FRO {
            at = a.nearest(other);
            other = b.nearest(at);
        }
        let way = (other - at).try_normalize();
        let along = way.map_or(0.0, |way| gap_along(&a, &b, way));
        Some(gap(&a, &b).max(along).max(0.0))
    }
}
