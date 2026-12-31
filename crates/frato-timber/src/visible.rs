//! The drawn end of a timber goes back into its wood, and everything else stays where it is.
//!
//! When somebody makes a timber longer or shorter, the cuts at its end go along with that end (`settle.rs`). Here the drawn end
//! only moves up to a place that a cut has already, or will have next: what lies in the wood keeps its place in the world, and
//! what lay in the wood that goes has nothing left to do.

use std::collections::BTreeSet;
use std::mem::{Discriminant, discriminant};

use frato_geom::{Convex, Cut, DVec3, Plane};

use crate::chamfer::Chamfer;
use crate::element::{Element, ElementId, Kind};
use crate::error::{ModelError, Result};
use crate::fastener::{Bodies, pieces};
use crate::joint::{Drilling, End, Joint, JointId, JointParams, Notch};
use crate::model::Model;
use crate::part::{IssueKind, Part};
use crate::pieces::end_of;
use crate::strain::Parts;
use crate::wood::{taken, wood_between};

/// What became of the joints of timbers whose drawn ends went back. Nothing was taken out if one is `held` or `needs` more.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Emptied {
    /// These worked on nothing but the wood that is gone, and are gone as well.
    pub gone: Vec<JointId>,
    /// These are no longer in this timber and stay in their others.
    pub left: Vec<(JointId, ElementId)>,
    /// This one belongs to the end of this timber that went back and took something from the wood that stays, so the end
    /// cannot go there.
    pub held: Option<(JointId, ElementId)>,
    /// These take something from the wood that stays and cannot be made at so short a timber.
    pub needs: Vec<Need>,
}

/// How long a timber has to be drawn so that a joint can still be made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Need {
    pub joint: JointId,
    pub element: ElementId,
    pub end: End,
    /// Where the end has to be along the timber, from its drawn start as it was.
    pub at: f64,
}

/// What a joint is to a timber whose drawn end went back.
enum State {
    Stays,
    Done,
    Held,
    Needs(f64),
}

impl Model {
    /// Leaves the cuts, notches and profiles of a timber where they are in the world after its length was changed; `before` is
    /// the timber as it was. [`Self::hold_cuts`] lets them go along with the end instead.
    pub fn leave_cuts(&mut self, id: ElementId, before: &Element) -> Result<()> {
        let after = self.element(id).ok_or(ModelError::UnknownElement(id))?;
        let by = after.frame.point_to_local(before.frame.origin());
        let own = self
            .joints()
            .filter(|joint| joint.params.elements() == [id]);
        let next =
            own.filter_map(|joint| Some((joint.id, left(&joint.params, (before, after), by)?)));
        for (joint, params) in next.collect::<Vec<_>>() {
            self.replace_joint(joint, params)?;
        }
        Ok(())
    }

    /// Takes the joints out of timbers that took wood from them, or sat at one of these `ends`, and have none there after those
    /// ends went back. `new` is the joint that ends a timber now. The other timbers of a bore, a row of fasteners or a notch
    /// keep theirs. A row stays as long as one of its fasteners still goes through the timber.
    pub fn drop_emptied(
        &mut self,
        before: &Self,
        ends: &[(ElementId, End)],
        new: Option<JointId>,
    ) -> Result<Emptied> {
        let mut emptied = Emptied::default();
        let mut done: Vec<(&Joint, Vec<ElementId>)> = Vec::new();
        let short: BTreeSet<ElementId> = ends.iter().map(|(id, _)| *id).collect();
        let (mut were, mut are) = (Parts::of(before), Parts::of(self));
        for was in before.joints().filter(|joint| Some(joint.id) != new) {
            let Some(joint) = self.joint(was.id) else {
                continue;
            };
            let own: BTreeSet<ElementId> = was.elements().into_iter().collect();
            let mut out = Vec::new();
            for id in own.intersection(&short).copied() {
                let of_it = ends.iter().filter(|(own, _)| *own == id);
                let of_it: Vec<End> = of_it.map(|(_, end)| *end).collect();
                match self.state((before, &mut were), &mut are, (was, joint), (id, &of_it)) {
                    State::Stays => {}
                    State::Done => out.push(id),
                    State::Held => {
                        emptied.held = Some((was.id, id));
                        return Ok(emptied);
                    }
                    State::Needs(at) => {
                        let middle = before.element(id).map_or(0.0, Element::length) / 2.0;
                        let end = match of_it.as_slice() {
                            [end] => *end,
                            _ if at < middle => End::Start,
                            _ => End::End,
                        };
                        emptied.needs.push(Need {
                            joint: was.id,
                            element: id,
                            end,
                            at,
                        });
                    }
                }
            }
            if !out.is_empty() {
                done.push((was, out));
            }
        }
        if !emptied.needs.is_empty() {
            return Ok(emptied);
        }
        drop(are);
        let bodies = Bodies::new(before);
        let mut rests = Vec::new();
        let mut gone = Vec::new();
        for (was, out) in done {
            match self.without(before, &bodies, was, &out) {
                Some(rest) => rests.push((was, rest, out)),
                None => gone.push(was.clone()),
            }
        }
        for (was, rest, out) in rests {
            // The hole of a peg goes with its tenon.
            if before.is_peg_of(was, &gone) {
                self.remove_joint(was.id)?;
                emptied.gone.push(was.id);
            } else {
                self.rename_joint(rest)?;
                emptied.left.extend(out.into_iter().map(|id| (was.id, id)));
            }
        }
        for joint in gone {
            self.remove_joint(joint.id)?;
            emptied.gone.push(joint.id);
        }
        emptied.gone.sort_unstable();
        Ok(emptied)
    }

    /// What the joint, as it `was` and as it is now, is to a timber of which these ends went back.
    fn state(
        &self,
        (before, were): (&Self, &mut Parts<'_>),
        are: &mut Parts<'_>,
        (was, joint): (&Joint, &Joint),
        (id, ends): (ElementId, &[End]),
    ) -> State {
        let at_end = end_of(&was.params, id).filter(|end| ends.contains(end));
        let is_done = |is_done| if is_done { State::Done } else { State::Stays };
        if !was.enabled {
            return is_done(at_end.is_some());
        }
        if at_end.is_some() && !stays_at_its_host(&was.params, id) {
            let is_seen = self.took_from((before, were), are, (id, was.id));
            return if is_seen { State::Held } else { State::Done };
        }
        if matches!(was.params, JointParams::Fastener(_)) {
            let holds = |parts: &Parts<'_>, joint| goes_through(parts.bodies(), joint, id);
            return is_done(holds(were, was) == Some(true) && holds(are, joint) == Some(false));
        }
        let (old, new) = (troubles(were, was), troubles(are, joint));
        // One that did not work at this end must not begin to now.
        if at_end.is_some() && !old.is_empty() {
            return State::Done;
        }
        let known = were.gone(was.id, id);
        let is_known = known.is_some();
        let took = known.filter(|gone| !gone.is_empty());
        let is_empty = are.gone(was.id, id).is_some_and(|gone| gone.is_empty());
        if is_empty && (at_end.is_some() || took.is_some()) {
            return State::Done;
        }
        if new.iter().all(|kind| old.contains(kind)) {
            return State::Stays;
        }
        match took {
            // It did not work before, and nobody can tell what it would take.
            None if !is_known => State::Stays,
            // It would still cut, so the timber has to be drawn as far as that goes.
            Some(_) if self.took_from((before, were), are, (id, was.id)) => {
                let Some((low, high)) = reach(before, were, (id, was.id)) else {
                    return State::Held;
                };
                let middle = before.element(id).map_or(0.0, Element::length) / 2.0;
                let at_start = match ends {
                    [end] => *end == End::Start,
                    _ => low.midpoint(high) < middle,
                };
                State::Needs(if at_start { low } else { high })
            }
            _ => State::Done,
        }
    }

    /// Whether a joint of `before` took something from the wood that this timber has now.
    fn took_from(
        &self,
        (before, were): (&Self, &mut Parts<'_>),
        are: &mut Parts<'_>,
        (id, joint): (ElementId, JointId),
    ) -> bool {
        let (Some(was), Some(is)) = (before.element(id), self.element(id)) else {
            return false;
        };
        let (Some(old), Some(new)) = (were.part(id), are.part(id)) else {
            return false;
        };
        // In the frame of the timber as it was.
        let by = was.frame.point_to_local(is.frame.origin());
        let Some(left) = behind_ends(is, new, joint, by) else {
            return false;
        };
        let mut own = old.cuts.iter().filter(|cut| cut.joint == joint);
        own.any(|cut| taken(&cut.cut, &left).is_some())
    }

    /// A joint of `before` without these timbers, at the same place in the world, or none if it needs them.
    fn without(
        &self,
        before: &Self,
        bodies: &Bodies<'_>,
        was: &Joint,
        out: &[ElementId],
    ) -> Option<Joint> {
        let keep = |all: &[ElementId]| -> Vec<ElementId> {
            let all = all.iter().copied();
            all.filter(|id| !out.contains(id)).collect()
        };
        let params = match &was.params {
            JointParams::Drilling(bore) => {
                let elements = keep(&bore.elements);
                elements.first()?;
                let (origin, direction) = bore.place(bodies);
                let rest = Drilling {
                    elements,
                    origin,
                    direction,
                    anchor: None,
                    ..bore.clone()
                };
                self.anchored(JointParams::Drilling(rest), &Bodies::new(self))
            }
            JointParams::Fastener(_) => {
                let rest = out
                    .iter()
                    .try_fold(was.clone(), |rest, id| rest.without(*id, bodies));
                let JointParams::Fastener(mut row) = rest?.params else {
                    return None;
                };
                // The timber that carries it now may have become shorter at its start.
                let carrier = self.element(*row.elements.first()?)?;
                row.axes = row.world_axes(before)?.to_local(&carrier.frame);
                JointParams::Fastener(row)
            }
            JointParams::Notch(notch) => {
                let (hosts, guests) = (keep(&notch.hosts), keep(&notch.guests));
                hosts.first().zip(guests.first())?;
                JointParams::Notch(Notch {
                    hosts,
                    guests,
                    ..notch.clone()
                })
            }
            _ => return was.within(&|other| !out.contains(&other)),
        };
        Some(Joint {
            params,
            ..was.clone()
        })
    }
}

/// Whether any fastener of a row goes through this timber. `None` if nobody can tell.
fn goes_through(bodies: &Bodies<'_>, joint: &Joint, id: ElementId) -> Option<bool> {
    let JointParams::Fastener(row) = &joint.params else {
        return None;
    };
    let lines = row.world_axes(bodies.model)?.lines();
    let met = lines.iter().map(|line| pieces(bodies, &[id], line).ok());
    let met = met.collect::<Option<Vec<_>>>()?;
    Some(met.iter().any(|met| !met.is_empty()))
}

/// The same cut in the frame of the timber with another length. `by` is where its drawn start was. `None` if nothing changes.
fn left(params: &JointParams, (was, is): (&Element, &Element), by: DVec3) -> Option<JointParams> {
    match params {
        JointParams::PlaneCut(cut) => {
            let mut cut = *cut;
            cut.point += by;
            cut.keep += by;
            Some(JointParams::PlaneCut(cut))
        }
        JointParams::Recess(recess) => {
            let moved = recess.shifted(by);
            // A stop of a chamfer that lies beyond the end is none.
            let chamfer = Chamfer::of(recess, was).and_then(|_| Chamfer::of(&moved, is));
            let chamfer = chamfer.and_then(|chamfer| chamfer.recess(recess.element, is).ok());
            Some(JointParams::Recess(chamfer.unwrap_or(moved)))
        }
        JointParams::EdgeProfile(profile) => {
            let [start, end] = profile.stops;
            let beyond = is.length() - was.length() - by.x;
            let stops = [(start + by.x).max(0.0), (end + beyond).max(0.0)];
            Some(JointParams::EdgeProfile(crate::EdgeProfile {
                stops,
                ..*profile
            }))
        }
        _ => None,
    }
}

/// From where to where along a timber a joint cuts it, also beyond the cuts that end it.
fn reach(
    model: &Model,
    parts: &mut Parts<'_>,
    (id, joint): (ElementId, JointId),
) -> Option<(f64, f64)> {
    let (element, part) = (model.element(id)?, parts.part(id)?);
    let Kind::Beam { length, .. } = &element.kind else {
        return None;
    };
    let wood = wood_between(element, -part.extension.0, length + part.extension.1)?;
    let own = part.cuts.iter().filter(|cut| cut.joint == joint);
    let cut: Vec<Convex> = own.filter_map(|own| taken(&own.cut, &wood)).collect();
    let along = cut.iter().flat_map(Convex::corners).map(|at| at.x);
    along.fold(None, |span, x| match span {
        Some((low, high)) => Some((x.min(low), x.max(high))),
        None => Some((x, x)),
    })
}

/// Whether a joint at an end of this timber is made at the other one, wherever the drawn end is. The others are counted from
/// the end.
fn stays_at_its_host(params: &JointParams, id: ElementId) -> bool {
    match params {
        JointParams::Trim(p) => p.guest == id,
        JointParams::Tenon(p) => p.guest == id,
        JointParams::Step(p) => p.guest == id,
        JointParams::Dovetail(p) => p.guest == id,
        JointParams::RidgeCut(crate::RidgeCut::Pair { .. }) => true,
        _ => false,
    }
}

/// The wood that the end cuts of a timber leave, without those of one joint and moved by `by`.
fn behind_ends(element: &Element, part: &Part, without: JointId, by: DVec3) -> Option<Convex> {
    let (before, beyond) = part.extension;
    let length = match &element.kind {
        Kind::Beam { length, .. } => *length,
        _ => return None,
    };
    let wood = wood_between(element, by.x - before, by.x + length + beyond)?;
    let mut ends = part.cuts.iter().filter(|cut| cut.joint != without);
    ends.try_fold(wood, |wood, end| match &end.cut {
        Cut::Trim(plane) => wood.behind(&Plane::new(plane.origin() + by, plane.normal()).ok()?),
        Cut::Remove(_) => Some(wood),
    })
}

/// What keeps a joint from being made, by kind.
fn troubles(parts: &mut Parts<'_>, joint: &Joint) -> Vec<Discriminant<IssueKind>> {
    let mut found = Vec::new();
    for id in joint.elements() {
        let issues = parts.part(id).map(|part| part.issues.as_slice());
        let own = issues.unwrap_or_default().iter();
        let own = own.filter(|issue| issue.joint == joint.id && !issue.kind.is_advice());
        found.extend(own.map(|issue| discriminant(&issue.kind)));
    }
    found.extend(parts.idle(joint.id).map(|kind| discriminant(&kind)));
    found
}
