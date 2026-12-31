//! Tenons and dovetails that stand in the open beside the timber they are let into.
//!
//! The joint is worked out from the side that its timber meets, however long and wide that is. A post that is pushed over
//! the end of its plate keeps a tenon with only half a mortise. Here each edge of the tenon is followed from the shoulder to
//! its tip, or to the far side of the host if it goes right through, and measured against the sides and the ends of the
//! host, with what joints add to those ends and cut off them.
//!
//! What ends flush with the host is meant that way: an open mortise at the end of a plate, or a tenon as wide as its
//! plate. A bridle joint is a kind of its own and not looked at. What lies in another timber in line with the host, as
//! with two plates butted over a post, is not in the open either.

use frato_geom::{Cut, DVec3, Plane};

use crate::element::{Element, ElementId};
use crate::geometry::{ALIGNED, Beam, MIN_COS, Solve, face_plane};
use crate::joint::{Joint, JointId, JointParams};
use crate::model::Model;
use crate::strain::Parts;

/// What looks out by less is not worth a word, in millimetres.
const OUT: f64 = 0.1;

/// How much of a tenon is beside its host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InTheOpen {
    pub host: ElementId,
    pub out: f64,
    /// How large the tenon is in this direction.
    pub of: f64,
}

/// An edge of a tenon in the frame of its guest: from a point at the shoulder on, `way` times 0 to `length`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub from: DVec3,
    pub way: DVec3,
    pub length: f64,
}

/// The edges of a tenon and the plane it is let in from, which looks into the host.
pub(crate) struct Edges {
    pub shoulder: Plane,
    pub edges: Vec<Edge>,
}

/// Whether a timber can be the wood that goes on where a host ends: it runs the same way and is near enough to it.
pub fn is_near_in_line(host: &Element, other: &Element) -> bool {
    let (Some(host), Some(other)) = (Beam::of(host), Beam::of(other)) else {
        return false;
    };
    let gap = host
        .frame
        .point_to_local(other.frame.point_to_world(other.size() / 2.0));
    let gap = (gap - host.size() / 2.0).abs();
    let thick = |beam: &Beam<'_>| beam.width().hypot(beam.height());
    other.frame.x().dot(host.frame.x()).abs() > ALIGNED
        && gap.x <= (host.length + other.length) / 2.0 + thick(&host)
        && gap.y.hypot(gap.z) <= (thick(&host) + thick(&other)) / 2.0 + OUT
}

impl Model {
    /// How much of the tenon or dovetail of this joint is beside its host. `None` if it is wholly in the wood, if the joint
    /// is of another kind or if it cannot be made.
    pub fn in_the_open(&self, id: JointId) -> Option<InTheOpen> {
        let joint = self.joint(id).filter(|joint| joint.enabled)?;
        self.open_with(joint, &mut Parts::of(self))
    }

    pub(crate) fn open_with(&self, joint: &Joint, parts: &mut Parts<'_>) -> Option<InTheOpen> {
        if joint.pieces.is_empty() {
            self.beside_host(joint, parts).ok().flatten()
        } else {
            let model = self.united(joint);
            model
                .beside_host(joint, &mut Parts::of(&model))
                .ok()
                .flatten()
        }
    }

    fn beside_host(&self, joint: &Joint, parts: &mut Parts<'_>) -> Solve<Option<InTheOpen>> {
        let (guest, id, face, is_open_above, found) = match &joint.params {
            JointParams::Tenon(p) => {
                let edges = crate::tenon::edges(self, p)?;
                (p.guest, p.host, p.host_face, false, edges)
            }
            JointParams::Dovetail(p) => {
                let edges = crate::dovetail::edges(self, p)?;
                (p.guest, p.host, p.host_face, true, edges)
            }
            _ => return Ok(None),
        };
        let (Some(guest_element), Some(host)) =
            (self.element(guest), self.element(id).and_then(Beam::of))
        else {
            return Ok(None);
        };
        let (_, out_of_face) = face_plane(&host, face);
        let normal = found.shoulder.normal();
        let deep = out_of_face.abs().dot(host.size());
        let mut places = Vec::new();
        for edge in &found.edges {
            let into = normal.dot(edge.way);
            let start = -found.shoulder.signed_distance(edge.from) / into;
            let end = edge.length.min(start + deep / into);
            if into < 1e-6 || end <= start {
                continue;
            }
            places.extend([start, end].map(|at| {
                let at = guest_element
                    .frame
                    .point_to_world(edge.from + edge.way * at);
                host.frame.point_to_local(at)
            }));
        }
        let across = DVec3::ONE - DVec3::X - out_of_face.abs();
        let sides = [
            Some((DVec3::NEG_X, 0.0)),
            Some((DVec3::X, host.length)),
            (!is_open_above).then_some((-across, 0.0)),
            (!is_open_above).then_some((across, across.dot(host.size()))),
        ];
        let part = parts.part(id);
        let (before, behind) = part.map_or((0.0, 0.0), |part| part.extension);
        let longer = |way: DVec3| {
            if way.x < 0.0 { before } else { behind * way.x }
        };
        let mut limits: Vec<(DVec3, f64)> = sides
            .into_iter()
            .flatten()
            .map(|(way, at)| (way, at + longer(way)))
            .collect();
        for cut in part.iter().flat_map(|part| &part.cuts) {
            // Cuts that end the timber; one along it does not leave a tenon beside it.
            if let Cut::Trim(plane) = &cut.cut
                && cut.joint != joint.id
                && plane.normal().x.abs() > MIN_COS
            {
                limits.push((plane.normal(), plane.normal().dot(plane.origin())));
            }
        }
        let is_in_line = |place: DVec3| {
            let place = host.frame.point_to_world(place);
            self.elements().any(|(other, element)| {
                let Some(beam) = Beam::of(element).filter(|_| other != id && other != guest) else {
                    return false;
                };
                let at = beam.frame.point_to_local(place);
                beam.frame.x().dot(host.frame.x()).abs() > ALIGNED
                    && at.cmpge(DVec3::splat(-OUT)).all()
                    && at.cmple(beam.size() + OUT).all()
            })
        };
        let mut most: Option<InTheOpen> = None;
        for (way, limit) in limits {
            // What is beyond an end is measured along the host, also if that is cut off at a slant.
            let (axis, share) = if way.x.abs() > MIN_COS {
                (DVec3::X, way.x.abs())
            } else {
                (way, 1.0)
            };
            let along = places.iter().map(|place| axis.dot(*place));
            let (low, high) = along.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            let beyond = |place: &DVec3| (way.dot(*place) - limit) / share;
            let out = places.iter().map(|place| (place, beyond(place)));
            let out = out.filter(|(_, out)| *out > OUT && most.is_none_or(|most| *out > most.out));
            let out = out.filter(|(place, _)| !is_in_line(**place));
            let out = out.map(|(_, out)| out).fold(0.0, f64::max).min(high - low);
            if out > OUT && most.is_none_or(|most| out > most.out) {
                let of = high - low;
                most = Some(InTheOpen { host: id, out, of });
            }
        }
        Ok(most)
    }

    /// Whether this is the tenon of a timber that leans, such as a brace: along that timber and not square to its host.
    pub fn is_leaning_tenon(&self, id: JointId) -> bool {
        self.joint(id).is_some_and(|joint| match &joint.params {
            JointParams::Tenon(p) => crate::tenon::is_leaning(self, p),
            _ => false,
        })
    }
}
