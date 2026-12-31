//! Other axes for a body from another program. Its shape stays where it is; its length, width and height become others.

use frato_geom::{Aabb, DVec3, Frame, SharedBrep};

use crate::body::Body;
use crate::element::{Element, ElementId, Kind, Section};
use crate::error::{ModelError, Result};
use crate::joint::{Joint, JointParams};
use crate::model::Model;

/// Directions that differ by less are the same.
const SAME: f64 = 1e-9;
/// The least measure of the box around a body, in mm: a flat surface has no thickness.
const THIN: f64 = 1e-3;

impl Element {
    /// The same body with other axes: `x` for its length and `y` for its width, both in its own frame. `None` if it has these
    /// axes already, or a profile that gives them.
    pub fn with_axes(&self, x: DVec3, y: DVec3) -> Result<Option<Self>> {
        let Kind::Body(body) = &self.kind else {
            return Err(ModelError::Invalid("only a body can get other axes"));
        };
        // The profile of a steel beam says which way it lies.
        if body.profile.is_some() {
            return Ok(None);
        }
        let turned = Frame::new(DVec3::ZERO, x, y)?;
        if turned.x().distance(DVec3::X) < SAME && turned.y().distance(DVec3::Y) < SAME {
            return Ok(None);
        }
        // The timber it is cut from can be larger than the body. It stays the same if it is only named otherwise.
        let is_along = |v: DVec3| v.abs().max_element() > 1.0 - SAME;
        let around = if is_along(turned.x()) && is_along(turned.y()) {
            let corners = [DVec3::ZERO, body.size()];
            Aabb::around(corners.map(|corner| turned.point_to_local(corner)))
        } else {
            body.brep.seen_from(&turned)?.bounds()
        };
        let around = around.ok_or(ModelError::Invalid("a body needs faces or edges"))?;
        let own = turned.moved(turned.vector_to_world(around.min))?;
        let size = around.size().max(DVec3::splat(THIN));
        let section = match body.section {
            Section::Round { .. } if turned.x().x.abs() > 1.0 - SAME => body.section,
            _ => Section::Rect {
                width: size.y,
                height: size.z,
            },
        };
        let next = Self {
            frame: self.frame.compose(&own)?,
            kind: Kind::Body(Body {
                section,
                length: size.x,
                brep: SharedBrep::new(body.brep.seen_from(&own)?)?,
                source: body.source.clone(),
                profile: None,
            }),
            ..self.clone()
        };
        next.validate()?;
        Ok(Some(next))
    }
}

/// Whether this joint stays right when a body in it gets other axes. The others name a side or an end of it.
pub fn stays_with_axes(joint: &Joint) -> bool {
    match &joint.params {
        JointParams::PlaneCut(_)
        | JointParams::Recess(_)
        | JointParams::Notch(_)
        | JointParams::Drilling(_)
        | JointParams::Fastener(_) => true,
        JointParams::EndCut(_)
        | JointParams::Trim(_)
        | JointParams::Tenon(_)
        | JointParams::HalfLap(_)
        | JointParams::Birdsmouth(_)
        | JointParams::RidgeCut(_)
        | JointParams::Head(_)
        | JointParams::EdgeProfile(_)
        | JointParams::Step(_)
        | JointParams::Dovetail(_)
        | JointParams::Splice(_)
        | JointParams::Bridle(_)
        | JointParams::Hanger(_)
        | JointParams::Bracket(_) => false,
    }
}

impl Model {
    /// Puts `next`, the same body with other axes, in the place of an element. What [`stays_with_axes`] stays where it is.
    pub fn turn_axes(&mut self, id: ElementId, next: Element) -> Result<()> {
        let old = self.element(id).ok_or(ModelError::UnknownElement(id))?;
        let (old, new) = (old.frame, next.frame);
        let point = |p: DVec3| new.point_to_local(old.point_to_world(p));
        let vector = |v: DVec3| new.vector_to_local(old.vector_to_world(v));
        let mut moved = Vec::new();
        for joint in self.joints().filter(|own| own.elements().contains(&id)) {
            if !stays_with_axes(joint) {
                return Err(ModelError::Invalid("a joint needs the old axes"));
            }
            let mut params = joint.params.clone();
            match &mut params {
                JointParams::PlaneCut(cut) => {
                    (cut.point, cut.keep) = (point(cut.point), point(cut.keep));
                    cut.normal = vector(cut.normal);
                }
                JointParams::Recess(notch) => {
                    for side in &mut notch.sides {
                        (side.point, side.away) = (point(side.point), vector(side.away));
                    }
                    notch.counted = None;
                }
                // It gets a new anchor from its place in the world.
                JointParams::Drilling(bore) => bore.anchor = None,
                _ => continue,
            }
            moved.push((joint.id, params));
        }
        self.replace_element(id, next)?;
        for (joint, params) in moved {
            self.replace_joint(joint, params)?;
        }
        self.hold_fasteners(id, &old);
        Ok(())
    }
}
