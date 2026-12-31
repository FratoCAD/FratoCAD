//! Timbers that stayed where they are while what they are fastened to went elsewhere, and fasteners that do not hold their
//! timbers together any more. Nothing moves here. Specification: `docs/specs/fasteners.md`, "Moving".

use std::collections::BTreeSet;

use frato_geom::DVec3;

use crate::element::{Element, ElementId};
use crate::fastener::FastenerKind;
use crate::joint::{Joint, JointId, JointParams};
use crate::model::Model;
use crate::peg::{peg_of, tenons_of};
use crate::place::joint_place;

/// Gaps up to this are none, and nothing moved by less, in millimetres.
const SAME: f64 = 1.0;
/// The sine of the angle by which a timber turned that did not: 1 mm in 1 m.
const TURNED: f64 = 1e-3;

/// The line in the middle of a timber. A panel has none, its place is that of its frame.
fn middle(element: &Element) -> (DVec3, DVec3) {
    let across = element.section().map_or(DVec3::ZERO, |section| {
        DVec3::new(0.0, section.width() / 2.0, section.height() / 2.0)
    });
    let frame = &element.frame;
    (frame.point_to_world(across), frame.x())
}

/// How far a timber went at a place, square to itself, and whether it turned. One that only got longer went nowhere.
fn went(was: &Element, is: &Element, place: DVec3) -> (DVec3, bool) {
    if was.section().is_none() || is.section().is_none() {
        let now = is.frame.point_to_world(was.frame.point_to_local(place));
        return (now - place, false);
    }
    let (old, now) = (middle(was), middle(is));
    let near = |(origin, along): (DVec3, DVec3), point: DVec3| {
        origin + along * (point - origin).dot(along)
    };
    let from = near(old, place);
    (near(now, from) - from, old.1.cross(now.1).length() > TURNED)
}

impl Model {
    /// The free timbers that stayed where they are although a timber they are joined to moved or turned at that place.
    /// A joint that cuts the free one to fit takes its end along, so that one is left behind only by what goes across it. A
    /// fastener, a bracket or a hanger cuts nothing to length.
    pub fn left_behind(
        &self,
        before: &Self,
        is_free: impl Fn(ElementId) -> bool,
    ) -> BTreeSet<ElementId> {
        let mut found = BTreeSet::new();
        for joint in self.joints().filter(|joint| joint.enabled) {
            let Some(old) = before.joint(joint.id) else {
                continue;
            };
            let elements = joint.params.elements();
            let pairs = elements.iter().filter_map(|id| {
                let (was, is) = (before.element(*id)?, self.element(*id)?);
                let is_same =
                    std::ptr::eq(was, is) || (was.frame == is.frame && was.kind == is.kind);
                Some((*id, was, is, is_same))
            });
            let (free, others): (Vec<_>, Vec<_>) = pairs.partition(|(id, ..)| is_free(*id));
            let stayed: Vec<_> = free.iter().filter(|(.., is_same)| *is_same).collect();
            if stayed.is_empty() || others.iter().all(|(.., is_same)| *is_same) {
                continue;
            }
            let place = match &old.params {
                JointParams::Fastener(row) => row.world_axes(before).map(|axes| axes.middle()),
                other => joint_place(before, other),
            };
            let Some(place) = place else {
                continue;
            };
            let went: Vec<(DVec3, bool)> = others
                .iter()
                .filter(|(.., is_same)| !is_same)
                .map(|(_, was, is, _)| went(was, is, place))
                .collect();
            for (id, own, ..) in stayed {
                let along = own.frame.x();
                let is_left = went
                    .iter()
                    .any(|(by, turned)| match old.params.is_hardware() {
                        true => *turned || by.length() > SAME,
                        false => by.reject_from_normalized(along).length() > SAME,
                    });
                if is_left {
                    found.insert(*id);
                }
            }
        }
        found
    }

    /// How much air there is between the timbers of a screw, a bolt or the like. `None` for a bore, which holds nothing, and for
    /// the peg of a tenon.
    fn air(&self, joint: &Joint) -> Option<f64> {
        let JointParams::Fastener(row) = &joint.params else {
            return None;
        };
        let is_peg = || {
            let tenons = self.tenons();
            peg_of(joint).is_some_and(|peg| !tenons_of(&tenons, peg, joint.strained).is_empty())
        };
        if !joint.enabled || row.parts.kind == FastenerKind::Bore || is_peg() {
            return None;
        }
        let shafts = self.fastener_group(joint.id)?.shafts;
        shafts.iter().map(|shaft| shaft.air).reduce(f64::max)
    }

    /// The air of a fastener whose timbers lay against each other when it was made.
    pub(crate) fn new_air(&self, joint: &Joint) -> Option<f64> {
        let air = joint.strained.then(|| self.air(joint)).flatten();
        air.filter(|air| *air > SAME)
    }

    /// Finds the fasteners whose timbers lay against each other before a change and have air between them after it, and marks
    /// them. The mark goes when the air does, or when the joint itself is changed. `is_meant` leaves out those that know
    /// themselves where they belong.
    pub fn loosen(
        &mut self,
        before: &Self,
        is_meant: impl Fn(JointId) -> bool,
    ) -> Vec<(JointId, f64)> {
        let mut marks: Vec<(JointId, bool)> = Vec::new();
        let mut found = Vec::new();
        for joint in self.joints() {
            let is_fastener = matches!(joint.params, JointParams::Fastener(_));
            if !is_fastener || !joint.enabled || !is_meant(joint.id) {
                continue;
            }
            let has_moved = joint.params.elements().iter().any(|id| {
                match (before.element(*id), self.element(*id)) {
                    (Some(was), Some(is)) => {
                        !std::ptr::eq(was, is) && (was.frame != is.frame || was.kind != is.kind)
                    }
                    _ => true,
                }
            });
            let old = before.joint(joint.id);
            if !has_moved {
                if joint.strained && old.is_some_and(|old| old.params != joint.params) {
                    marks.push((joint.id, false));
                }
                continue;
            }
            let Some(old) = old else { continue };
            let Some(air) = self.air(joint) else { continue };
            let was_tight = || before.air(old).is_some_and(|air| air <= SAME);
            let is_loose = air > SAME && (joint.strained || was_tight());
            if is_loose && !old.strained {
                found.push((joint.id, air));
            }
            marks.push((joint.id, is_loose));
        }
        for (id, is_loose) in marks {
            self.mark_strained(id, is_loose);
        }
        found
    }
}
