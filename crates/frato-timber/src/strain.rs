//! Whether a joint still fits the timbers it was made for.
//!
//! Joints are worked out anew after every change, so a notch follows its purlin however deep that goes. A joint
//! that leaves less than half of a timber where it stood with more before does not fit any more. What was drawn that deep
//! was meant, and is only remarked upon once. So the joint remembers which of the two it is. It remembers as well that a
//! notch took wood before a change and takes none after it.
//!
//! A groove for a loose tongue has wood on both sides of it. A panel that gets thinner or a tongue that gets thicker leaves
//! less of it. That does not fit any more if one side keeps less than half of the thickness of the tongue.
//!
//! A peg stays where it is when the timbers of its tenon are turned, moved or get other measures, and the tenon can be given
//! others itself. It does not fit any more if less of the tenon is left beside it than it is thick (`peg.rs`).
//!
//! A fastener does not fit any more if there is air between timbers that lay against each other (`stayed.rs`).

use std::collections::BTreeMap;

use frato_geom::{Convex, Cut, DVec3, Plane};

use crate::element::{Element, ElementId, Kind};
use crate::fastener::Bodies;
use crate::geometry::{Beam, MIN_COS, face_plane};
use crate::in_the_open::InTheOpen;
use crate::joint::{Birdsmouth, Joint, JointId, JointParams};
use crate::model::Model;
use crate::part::{IssueKind, JointIssue, Part};
use crate::peg::{Peg, peg_of, tenons_of};
use crate::solve::{birdsmouth_in_reach, solve};
use crate::wood::{NOTHING, meets, taken, wood, wood_between};

/// Depths that differ by less than this are the same, and a gap of less is none, in millimetres.
const SAME: f64 = 1.0;
/// Timbers that share less than this lie beside each other, in millimetres. No saw works that finely.
const BESIDE: f64 = 0.05;
/// What a place can be off by the rounding of numbers, in millimetres.
const ROUNDING: f64 = 1e-6;
/// More than this part of a timber gone is all of it.
const ALL: f64 = 0.999;

/// How far a joint goes into one of its timbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Depth {
    pub element: ElementId,
    pub depth: f64,
    /// How thick that timber is in this direction.
    pub thickness: f64,
}

impl Depth {
    fn share(&self) -> f64 {
        self.depth / self.thickness
    }

    /// Whether less than half of the timber is left.
    pub fn is_deep(&self) -> bool {
        self.depth > self.thickness / 2.0 + 0.05
    }

    pub fn is_through(&self) -> bool {
        self.depth > self.thickness - 0.05
    }
}

/// What a panel keeps on both sides of the groove for a timber that lies in its plane, clearance taken off.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Groove {
    element: ElementId,
    /// Of the side that has less, and of the other one; below zero if the groove reaches out of the panel.
    small: f64,
    large: f64,
    thickness: f64,
    clearance: f64,
}

impl Groove {
    fn needed(&self) -> f64 {
        self.thickness / 2.0
    }

    fn is_thin(&self) -> bool {
        self.small < self.needed() - 0.05
    }

    /// Whether the timber did not look out of the panel.
    fn is_within(&self) -> bool {
        self.small > -self.clearance - 0.05
    }

    /// How much wood is left where it is too little. `drawn` is what the smaller side had when that was drawn: a strip that
    /// was drawn even with a side has nothing there, and the other side counts.
    fn too_little(&self, drawn: Option<f64>) -> Option<f64> {
        let small = self.small.max(0.0);
        if self.large < 0.05 {
            return Some(0.0);
        }
        match drawn {
            _ if !self.is_thin() => None,
            Some(drawn) if small >= drawn - SAME => {
                (drawn < 0.05 && self.large < self.needed() - 0.05).then_some(self.large)
            }
            _ => Some(small),
        }
    }

    fn misfit(&self, left: f64) -> Misfit {
        Misfit::Thin {
            element: self.element,
            left,
            needed: self.needed(),
        }
    }
}

/// Why a joint does not fit its timbers any more.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Misfit {
    Deep(Depth),
    /// A panel keeps too little wood beside the groove for a tongue.
    Thin {
        element: ElementId,
        left: f64,
        needed: f64,
    },
    /// The timbers do not touch each other, although the cut could be made.
    Apart,
    /// It took wood from a timber and takes none there any more.
    Empty,
    /// A tenon or a dovetail stands in the open beside the timber that it is let into.
    Open(InTheOpen),
    /// Less of the tenon is left beside a peg than it is thick; nothing is said of how much if a hole is not wholly in it.
    Pegged {
        left: Option<f64>,
        needed: f64,
    },
    /// So much air is between the timbers of a fastener that lay against each other.
    Loose(f64),
}

/// What a change did to the joints.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Strained {
    /// These do not fit any more, and did before or fitted better.
    pub lost: Vec<(JointId, Misfit)>,
    /// These were drawn that deep just now.
    pub drawn: Vec<(JointId, Depth)>,
}

/// The elements that a notch with or without a partner takes wood from.
fn hosts_of(params: &JointParams) -> &[ElementId] {
    match params {
        JointParams::Notch(p) => &p.hosts,
        JointParams::Recess(p) => std::slice::from_ref(&p.element),
        _ => &[],
    }
}

/// The parts of a model, each worked out once.
pub(crate) struct Parts<'a> {
    model: &'a Model,
    bodies: Bodies<'a>,
    known: BTreeMap<ElementId, Option<Part>>,
    /// Only a whole-model check merits indexing all joints up front.
    index: Option<BTreeMap<ElementId, Vec<&'a Joint>>>,
}

impl<'a> Parts<'a> {
    pub(crate) fn of(model: &'a Model) -> Self {
        Self {
            model,
            bodies: Bodies::new(model),
            known: BTreeMap::new(),
            index: None,
        }
    }

    pub(crate) fn bodies(&self) -> &Bodies<'a> {
        &self.bodies
    }

    pub(crate) fn part(&mut self, id: ElementId) -> Option<&Part> {
        let (model, bodies) = (self.model, &self.bodies);
        let made = || {
            if let Some(index) = &self.index {
                let own = index.get(&id).map_or(&[][..], Vec::as_slice);
                return model.part_with(id, own, bodies).ok();
            }
            let joints = model.joints();
            let own = joints.filter(|joint| joint.enabled && joint.elements().contains(&id));
            model.part_with(id, &own.collect::<Vec<_>>(), bodies).ok()
        };
        self.known.entry(id).or_insert_with(made).as_ref()
    }

    /// Whether a joint takes wood from an element that the cuts at its ends leave. `None` if its cut cannot be made, which is
    /// an issue of the part.
    fn takes(&mut self, joint: JointId, id: ElementId) -> Option<bool> {
        self.gone(joint, id).map(|gone| !gone.is_empty())
    }

    /// What a joint takes from an element in this way, in the frame of that.
    pub(crate) fn gone(&mut self, joint: JointId, id: ElementId) -> Option<Vec<Convex>> {
        let model = self.model;
        let element = model.element(id)?;
        let part = self.part(id)?;
        let mut issues = part.issues.iter();
        if issues.any(|issue| issue.joint == joint && !issue.kind.is_advice()) {
            return None;
        }
        let mut body = wood(element)?;
        if let Kind::Beam { length, .. } = &element.kind {
            body = wood_between(element, -part.extension.0, length + part.extension.1)?;
        }
        let ends = part.cuts.iter().filter(|cut| cut.joint != joint);
        for end in ends {
            if let Cut::Trim(plane) = &end.cut {
                body = body.behind(plane)?;
            }
        }
        let own = part.cuts.iter().filter(|cut| cut.joint == joint);
        Some(own.filter_map(|own| taken(&own.cut, &body)).collect())
    }

    /// Whether a rafter lies beside its purlin. Its birdsmouth is worked out from the sides of the purlin, however long that
    /// is, so the cut alone does not say it.
    fn beside(&mut self, id: JointId, p: &Birdsmouth) -> Option<IssueKind> {
        let model = self.model;
        let (rafter, purlin) = (model.element(p.rafter)?, model.element(p.purlin)?);
        let gone = self.gone(id, p.rafter)?;
        let purlin = Beam::of(purlin)?;
        // Along the edge between seat and heel, which is the purlin itself unless the heel is at its end.
        let (_, seat) = face_plane(&purlin, p.seat);
        let (_, heel) = face_plane(&purlin, p.heel);
        let along = seat.cross(heel).abs();
        let mut ends = vec![(-along, 0.0), (along, along.dot(purlin.size()))];
        if along.x > 0.5
            && let Some(part) = self.with_ends(p.purlin)
        {
            let (before, behind) = part.extension;
            ends = vec![(-along, before), (along, purlin.length + behind)];
            ends.extend(part.cuts.iter().filter_map(|cut| match &cut.cut {
                Cut::Trim(plane) if plane.normal().x.abs() > MIN_COS => {
                    Some((plane.normal(), plane.normal().dot(plane.origin())))
                }
                _ => None,
            }));
        }
        let place = |at: &DVec3| {
            let at = rafter.frame.point_to_world(*at);
            purlin.frame.point_to_local(at)
        };
        let reach = |wood: &Convex| {
            let places = wood.corners().iter().map(|at| place(at).dot(along));
            places.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            })
        };
        let is_on = |gone: &Convex| {
            let on = ends.iter().try_fold(gone.clone(), |wood, (out, at)| {
                let point = purlin.frame.point_to_world(*out * *at);
                let point = rafter.frame.point_to_local(point);
                let out = purlin.frame.vector_to_world(*out);
                wood.behind(&Plane::new(point, rafter.frame.vector_to_local(out)).ok()?)
            });
            on.is_some_and(|on| {
                let (low, high) = reach(&on);
                on.volume() > NOTHING && high - low >= BESIDE - ROUNDING
            })
        };
        if gone.is_empty() || gone.iter().any(is_on) {
            return None;
        }
        let reaches = gone.iter().map(reach);
        let (low, high) = reaches.fold((f64::MAX, f64::MIN), |(low, high), own| {
            (low.min(own.0), high.max(own.1))
        });
        // How far it has to go back from each end to lie on the purlin as wide as it is.
        let places: Vec<DVec3> = gone.iter().flat_map(Convex::corners).map(place).collect();
        let back = ends.iter().map(|(out, at)| {
            let beyond = places.iter().map(|place| out.dot(*place) - at);
            let share = out.dot(along);
            (
                share.signum(),
                beyond.fold(f64::MIN, f64::max) / share.abs(),
            )
        });
        let back: Vec<(f64, f64)> = back.collect();
        let furthest = back.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1));
        let (side, far) = furthest.unwrap_or((0.0, 0.0));
        let by = -side * far;
        let fits = |(side, far): &(f64, f64)| far + side * by <= BESIDE;
        let by = if back.iter().all(fits) { by } else { 0.0 };
        Some(IssueKind::Beside {
            guest: p.rafter,
            host: p.purlin,
            of: high - low,
            gap: (far - (high - low)).max(0.0),
            by: purlin.frame.vector_to_world(along * by),
        })
    }

    /// A timber with those of its joints that can end it, if it has any.
    fn with_ends(&self, id: ElementId) -> Option<Part> {
        let model = self.model;
        // What lies in its sides cuts nothing off, and a purlin can have dozens of that.
        let own = |joint: &&Joint| {
            let is_in_side = matches!(
                joint.params,
                JointParams::Birdsmouth(_) | JointParams::Notch(_) | JointParams::Recess(_)
            );
            !is_in_side && !joint.params.is_hardware()
        };
        let ends: Vec<&Joint> = match &self.index {
            Some(index) => index.get(&id)?.iter().copied().filter(own).collect(),
            None => model
                .joints()
                .filter(own)
                .filter(|j| j.enabled && j.elements().contains(&id))
                .collect(),
        };
        if ends.is_empty() {
            return None;
        }
        model.part_with(id, &ends, &self.bodies).ok()
    }

    /// Why a joint cuts nothing although nothing is wrong with it: its timbers only touch.
    pub(crate) fn idle(&mut self, id: JointId) -> Option<IssueKind> {
        let model = self.model;
        let joint = model.joint(id).filter(|joint| joint.enabled)?;
        // The timbers that it needs wood of, and whether of each of them.
        let (needed, each) = match &joint.params {
            JointParams::Birdsmouth(p) => {
                if let Some(beside) = self.beside(id, p) {
                    return Some(beside);
                }
                (vec![p.rafter], true)
            }
            JointParams::Notch(p) => (p.hosts.clone(), false),
            JointParams::Tenon(p) => (vec![p.host], true),
            JointParams::Dovetail(p) => (vec![p.host], true),
            JointParams::Step(p) => (vec![p.host], true),
            JointParams::HalfLap(p) => {
                let first = (p.ratio > 0.0).then_some(p.first);
                let second = (p.ratio < 1.0).then_some(p.second);
                (first.into_iter().chain(second).collect(), true)
            }
            _ => return None,
        };
        let mut without = needed
            .iter()
            .map(|element| self.takes(id, *element) == Some(false));
        let is_idle = if each {
            without.any(|without| without)
        } else {
            without.all(|without| without)
        };
        is_idle.then_some(IssueKind::OnlyTouch)
    }
}

impl Model {
    /// How deep a joint goes into the timber that it takes most of. Only for kinds that lay a timber into the side of
    /// another: birdsmouths and notches. A mortise goes through, a half lap and a step have limits of their own, and a cut
    /// at an end takes the whole timber: all of that is meant.
    fn depth_of(&self, joint: &Joint) -> Option<Depth> {
        let hosts = match &joint.params {
            JointParams::Birdsmouth(p) => {
                let seat = birdsmouth_in_reach(self, p).ok()?;
                return Some(Depth {
                    element: p.rafter,
                    depth: seat.depth,
                    thickness: seat.thickness,
                });
            }
            JointParams::Notch(p) => p.hosts.clone(),
            JointParams::Recess(p) => vec![p.element],
            _ => return None,
        };
        let bodies = Bodies::new(self);
        let depths = hosts.into_iter().filter_map(|id| {
            let element = self.element(id)?;
            if !matches!(element.kind, Kind::Beam { .. }) {
                return None;
            }
            let (beam, wood) = (Beam::of(element)?, wood(element)?);
            let cuts = solve(&bodies, joint, id, (0.0, beam.length)).ok()?.cuts;
            let gone = cuts.iter().filter_map(|cut| match cut {
                Cut::Remove(_) => taken(cut, &wood),
                Cut::Trim(_) => None,
            });
            let depths = gone.filter_map(|gone| {
                let (depth, thickness) = depth_in(&beam, &gone, |from, to| {
                    wood_between(element, from, to).map_or(0.0, |wood| wood.volume())
                })?;
                Some(Depth {
                    element: id,
                    depth,
                    thickness,
                })
            });
            depths.max_by(|a, b| a.share().total_cmp(&b.share()))
        });
        depths.max_by(|a, b| a.share().total_cmp(&b.share()))
    }

    /// The groove that leaves its panel the least wood, if a joint lets a timber into panels that it lies in the plane of.
    /// If it lets it into beams as well, their depth counts.
    fn groove_of(&self, joint: &Joint) -> Option<Groove> {
        let JointParams::Notch(notch) = &joint.params else {
            return None;
        };
        let hosts = notch
            .hosts
            .iter()
            .filter_map(|id| Some((*id, self.element(*id)?)));
        let hosts: Vec<_> = hosts.collect();
        let is_panel = |(_, host): &(ElementId, &Element)| matches!(host.kind, Kind::Panel { .. });
        if !hosts.iter().all(is_panel) {
            return None;
        }
        let pairs = hosts.into_iter().flat_map(|(id, host)| {
            let guests = notch.guests.iter().filter_map(|id| self.element(*id));
            guests.map(move |guest| (id, host, guest))
        });
        let grooves = pairs.filter_map(|(id, host, guest)| {
            let Kind::Panel { thickness, .. } = &host.kind else {
                return None;
            };
            let beam = Beam::of(guest)?;
            let across = host.frame.z();
            let is_flat = beam.frame.x().dot(across).abs() < 1e-6;
            if !is_flat || !meets(host, guest, notch.clearance) {
                return None;
            }
            let (y, z) = (
                beam.frame.y() * beam.width(),
                beam.frame.z() * beam.height(),
            );
            let middle = beam.frame.origin() + beam.frame.x() * (beam.length / 2.0);
            let middle = host.frame.point_to_local(middle + (y + z) / 2.0).z;
            let own = y.dot(across).abs() + z.dot(across).abs();
            let half = own / 2.0 + notch.clearance;
            let (low, high) = (middle - half, thickness - middle - half);
            Some(Groove {
                element: id,
                small: low.min(high),
                large: low.max(high),
                thickness: own,
                clearance: notch.clearance,
            })
        });
        grooves.min_by(|a, b| {
            let small = a.small.max(0.0).total_cmp(&b.small.max(0.0));
            small.then(a.large.total_cmp(&b.large))
        })
    }

    /// Why a joint that was just made cuts nothing although its cut can be made: the timbers only touch.
    pub fn cuts_nothing(&self, id: JointId) -> Option<IssueKind> {
        Parts::of(self).idle(id)
    }

    /// Whether a joint that lays a timber into the side of another leaves less than half of it.
    pub fn is_deep(&self, id: JointId) -> bool {
        let depth = self.joint(id).and_then(|joint| self.depth_of(joint));
        depth.is_some_and(|depth| depth.is_deep())
    }

    /// Why this joint does not fit any more, if its cut can be made all the same. What cannot be made is an issue of the
    /// part.
    pub fn misfit(&self, id: JointId) -> Option<Misfit> {
        self.misfit_with(id, &mut Parts::of(self))
    }

    /// Check all joints with one cache of finished timbers and their seats. A rafter with
    /// several birdsmouths need only be worked out once.
    pub fn misfits(&self) -> impl Iterator<Item = (&Joint, Option<Misfit>)> {
        let mut parts = Parts::of(self);
        parts.index = Some(self.joints_by_element());
        self.joints()
            .map(move |joint| (joint, self.misfit_with(joint.id, &mut parts)))
    }

    fn misfit_with(&self, id: JointId, parts: &mut Parts<'_>) -> Option<Misfit> {
        let joint = self.joint(id).filter(|joint| joint.enabled)?;
        if let Some(air) = self.new_air(joint) {
            return Some(Misfit::Loose(air));
        }
        if let Some(peg) = peg_of(joint) {
            if !joint.strained {
                return None;
            }
            let mut tenons = self.tenons();
            tenons.retain(|tenon| tenon.enabled);
            let peg = self.peg_in(peg, &tenons_of(&tenons, peg, true))?;
            return Some(peg.misfit(peg.too_little(joint.drawn_left)?));
        }
        if let Some(open) = self.open_with(joint, parts) {
            return Some(Misfit::Open(open));
        }
        let is_seat = match &joint.params {
            // With further pieces the parts look themselves whether one of them lies there.
            JointParams::Birdsmouth(p)
                if joint.pieces.is_empty() && parts.beside(id, p).is_some() =>
            {
                return Some(Misfit::Apart);
            }
            JointParams::Birdsmouth(_) => true,
            _ => false,
        };
        if !is_seat && !joint.strained {
            return None;
        }
        let groove = self.groove_of(joint).filter(|_| joint.strained);
        let thin =
            groove.and_then(|groove| Some(groove.misfit(groove.too_little(joint.drawn_left)?)));
        if thin.is_some() {
            return thin;
        }
        // A notch right through is told by the pieces that the timber falls into, and a groove is measured by its sides.
        let is_lost = |depth: &Depth| {
            (is_seat && depth.is_through())
                || (joint.strained && groove.is_none() && depth.is_deep())
        };
        if let Some(depth) = self.depth_of(joint).filter(is_lost) {
            return Some(Misfit::Deep(depth));
        }
        let mut hosts = hosts_of(&joint.params).iter();
        let is_empty = hosts.any(|host| parts.takes(id, *host) == Some(false));
        is_empty.then_some(Misfit::Empty)
    }

    /// The timbers from which a notch takes no wood, and whether they lie apart from all that reached into them. None of a joint
    /// that is switched off or cannot be made for another reason.
    pub fn idle_hosts(&self, id: JointId) -> Vec<(ElementId, bool)> {
        let Some(joint) = self.joint(id).filter(|joint| joint.enabled) else {
            return Vec::new();
        };
        let mut parts = Parts::of(self);
        let hosts = hosts_of(&joint.params).iter().copied();
        let idle = hosts.filter_map(|host| match parts.takes(id, host) {
            Some(takes) => (!takes).then_some((host, false)),
            None => {
                let mut issues = parts.part(host)?.issues.iter();
                let is_apart =
                    |issue: &JointIssue| issue.joint == id && issue.kind == IssueKind::DoNotMeet;
                issues.any(is_apart).then_some((host, true))
            }
        });
        idle.collect()
    }

    /// Finds the joints that do not fit any more after a change and marks them; those that fit again lose the mark, and so do
    /// those that were changed themselves, unless they still take no wood. `before` is the model as it was.
    pub fn strain(&mut self, before: &Self) -> Strained {
        let mut found = Strained::default();
        let mut marks: Vec<(JointId, bool)> = Vec::new();
        let mut drawn_lefts: Vec<(JointId, Option<f64>)> = Vec::new();
        let left = |depth: Depth| depth.thickness - depth.depth;
        let (mut old_parts, mut parts) = (Parts::of(before), Parts::of(self));
        let differs = |id: &ElementId| match (before.element(*id), self.element(*id)) {
            (Some(old), Some(new)) => {
                !std::ptr::eq(old, new) && (old.kind != new.kind || old.frame != new.frame)
            }
            _ => true,
        };
        self.strain_pegs(before, &differs, &mut marks, &mut drawn_lefts, &mut found);
        for joint in self.joints().filter(|joint| joint.enabled) {
            let is_measured = matches!(
                joint.params,
                JointParams::Birdsmouth(_) | JointParams::Notch(_) | JointParams::Recess(_)
            );
            let old = before.joint(joint.id).filter(|old| old.enabled);
            let has_moved = joint.elements().iter().any(differs);
            let is_same = old.is_some_and(|old| std::ptr::eq(old, joint) || old == joint);
            if !is_measured || (is_same && !has_moved) {
                continue;
            }
            let now = self.depth_of(joint);
            let deep = now.filter(Depth::is_deep);
            let Some(old) = old else {
                if joint.strained {
                    // A copy of one that does not fit, or such a one that is switched on again.
                    let lost = self.misfit(joint.id);
                    let lost = lost.filter(|why| *why != Misfit::Apart);
                    found.lost.extend(lost.map(|why| (joint.id, why)));
                    continue;
                }
                let thin = self.groove_of(joint).filter(Groove::is_thin);
                if let Some(groove) = thin.filter(|_| joint.drawn_left.is_none()) {
                    drawn_lefts.push((joint.id, Some(groove.small.max(0.0))));
                }
                if let Some(depth) = deep {
                    if joint.drawn_left.is_none() {
                        drawn_lefts.push((joint.id, Some(left(depth))));
                    }
                    found.drawn.push((joint.id, depth));
                }
                continue;
            };
            let grooves = before.groove_of(old).zip(self.groove_of(joint));
            let grooves = grooves.filter(|(was, _)| was.is_within() || old.strained);
            if let Some((was, now)) = grooves {
                // Clearance takes wood from the panel like a thicker tongue, so whoever changes it is told as well.
                let is_same_pair = match (&old.params, &joint.params) {
                    (JointParams::Notch(old), JointParams::Notch(now)) => {
                        old.hosts == now.hosts && old.guests == now.guests
                    }
                    _ => false,
                };
                let is_edited = !has_moved && !is_same_pair;
                let drawn = |groove: &Groove| groove.is_thin().then_some(groove.small.max(0.0));
                let accepted = if is_edited {
                    drawn(&now)
                } else {
                    let own = drawn(&was).filter(|_| !old.strained);
                    joint.drawn_left.or(own)
                };
                let had = was.too_little(accepted);
                let has = now.too_little(accepted);
                let is_worse = has.is_some_and(|has| had.is_none_or(|had| has < had - SAME));
                if joint.drawn_left != accepted {
                    drawn_lefts.push((joint.id, accepted));
                }
                // One of the panels can keep its groove while the other one has none any more.
                let hosts = hosts_of(&joint.params).iter();
                let empty = hosts.filter(|host| parts.takes(joint.id, **host) == Some(false));
                let empty: Vec<&ElementId> = empty.collect();
                let mut hosts = empty.iter().filter(|_| !is_edited);
                let is_gone = hosts.any(|host| old_parts.takes(joint.id, **host) == Some(true));
                let is_short = has.is_some() && (joint.strained || is_worse);
                let is_empty = is_gone || (joint.strained && !empty.is_empty());
                marks.push((joint.id, is_short || is_empty));
                if let Some(left) = has.filter(|_| is_worse) {
                    found.lost.push((joint.id, now.misfit(left)));
                } else if is_gone {
                    found.lost.push((joint.id, Misfit::Empty));
                }
                continue;
            }
            let was = before.depth_of(old);
            if !has_moved && old.params != joint.params {
                // Whoever changes the joint itself means it, but not that it still takes nothing.
                let mut hosts = hosts_of(&joint.params).iter();
                let is_empty = hosts.any(|host| parts.takes(joint.id, *host) == Some(false));
                marks.push((joint.id, joint.strained && is_empty));
                drawn_lefts.push((joint.id, deep.map(left)));
                let is_new = !was.is_some_and(|was| was.is_deep());
                found
                    .drawn
                    .extend(deep.filter(|_| is_new).map(|depth| (joint.id, depth)));
                continue;
            }
            if let Some(depth) = deep {
                let accepted = joint.drawn_left.or_else(|| {
                    (!joint.strained)
                        .then_some(was.filter(Depth::is_deep).map(left))
                        .flatten()
                });
                if joint.drawn_left.is_none() && accepted.is_some() {
                    drawn_lefts.push((joint.id, accepted));
                }
                if accepted.is_some_and(|accepted| left(depth) >= accepted - SAME) {
                    marks.push((joint.id, false));
                } else if !joint.strained
                    || was.is_none_or(|was| !was.is_deep() || left(was) > left(depth) + SAME)
                {
                    marks.push((joint.id, true));
                    found.lost.push((joint.id, Misfit::Deep(depth)));
                }
            } else {
                let hosts = hosts_of(&joint.params).iter();
                let empty = hosts.filter(|host| parts.takes(joint.id, **host) == Some(false));
                let empty: Vec<&ElementId> = empty.collect();
                let mut hosts = empty.iter();
                let is_new = hosts.any(|host| old_parts.takes(joint.id, **host) == Some(true));
                if is_new {
                    found.lost.push((joint.id, Misfit::Empty));
                }
                marks.push((joint.id, is_new || (joint.strained && !empty.is_empty())));
            }
            let is_apart = |model: &Self| model.misfit(joint.id) == Some(Misfit::Apart);
            if is_apart(self) && !is_apart(before) {
                found.lost.retain(|(id, _)| *id != joint.id);
                found.lost.push((joint.id, Misfit::Apart));
            }
        }
        if !found.drawn.is_empty() {
            // A copy is as deep as what it was made from.
            let known: Vec<Depth> = before
                .joints()
                .filter(|joint| joint.enabled)
                .filter_map(|joint| before.depth_of(joint))
                .filter(Depth::is_deep)
                .collect();
            let is_known = |depth: &Depth| {
                known.iter().any(|known| {
                    (known.depth - depth.depth).abs() < SAME
                        && (known.thickness - depth.thickness).abs() < SAME
                })
            };
            found.drawn.retain(|(_, depth)| !is_known(depth));
        }
        for (id, strained) in marks {
            self.mark_strained(id, strained);
        }
        for (id, drawn_left) in drawn_lefts {
            self.set_drawn_left(id, drawn_left);
        }
        found
    }

    /// The same for pegs. They are looked at when they are switched off too, so that it is known when they come back.
    /// Other than a tongue one that was changed itself is not taken as it is: nothing is seen of the wood that is too little.
    fn strain_pegs(
        &self,
        before: &Self,
        differs: &impl Fn(&ElementId) -> bool,
        marks: &mut Vec<(JointId, bool)>,
        drawn_lefts: &mut Vec<(JointId, Option<f64>)>,
        found: &mut Strained,
    ) {
        let pegs = self
            .joints()
            .filter_map(|joint| Some((joint, peg_of(joint)?)));
        let pegs: Vec<_> = pegs.collect();
        if pegs.is_empty() {
            return;
        }
        let (tenons, old_tenons) = (self.tenons(), before.tenons());
        for (joint, peg) in pegs {
            let old = before.joint(joint.id);
            let mut own = tenons_of(&tenons, peg, joint.strained);
            if own.is_empty()
                && let Some(old) = old.and_then(peg_of)
            {
                // An edited row can miss the timber with the tenon.
                own = tenons_of(&tenons, old, false);
            }
            // Without its tenon a peg is a hole like any other. The tenon at the other end of the timber is not its own.
            let held = old.and_then(peg_of).filter(|_| joint.strained);
            let held = held.map_or_else(Vec::new, |old| tenons_of(&old_tenons, old, false));
            let is_gone = |tenon: &&Joint| self.joint(tenon.id).is_none();
            if !held.is_empty()
                && held.iter().all(is_gone)
                && tenons_of(&tenons, peg, false).is_empty()
            {
                marks.push((joint.id, false));
                drawn_lefts.push((joint.id, None));
                continue;
            }
            let is_changed = |joint: &Joint| {
                let old = before.joint(joint.id);
                !old.is_some_and(|old| std::ptr::eq(old, joint) || old == joint)
                    || joint.elements().iter().any(differs)
            };
            if own.is_empty() || !(is_changed(joint) || own.iter().any(|tenon| is_changed(tenon))) {
                continue;
            }
            let Some(now) = self.peg_in(peg, &own) else {
                continue;
            };
            let was = old.and_then(|old| {
                let peg = peg_of(old)?;
                before.peg_in(peg, &tenons_of(&old_tenons, peg, old.strained))
            });
            let is_told = |model: &Self| {
                let is_on = |id: JointId| model.joint(id).is_some_and(|joint| joint.enabled);
                is_on(joint.id) && own.iter().any(|tenon| is_on(tenon.id))
            };
            // What was too little without a mark was drawn that way.
            let accepted = joint.drawn_left.or_else(|| {
                let was = was.filter(|was| !joint.strained && was.too_little(None).is_some());
                was.map(|was| was.left.unwrap_or(0.0))
            });
            // As soon as there is enough, less than that is news again.
            let accepted = accepted.filter(|_| now.too_little(None).is_some());
            let has = now.too_little(accepted);
            let is_lost = match (has, was) {
                (Some(_), None) => joint.strained,
                (Some(None), Some(was)) => was.left.is_some() || joint.strained,
                (Some(Some(_)), Some(_)) => true,
                (None, _) => false,
            };
            marks.push((joint.id, is_lost));
            drawn_lefts.push((joint.id, accepted));
            let is_worse = was.is_none_or(|was| {
                was.left
                    .is_some_and(|was| now.left.is_none_or(|now| now < was - SAME))
                    || was.needed != now.needed
            });
            if let Some(left) = has.filter(|_| is_lost && is_told(self))
                && (is_worse || !joint.strained || !is_told(before))
            {
                found.lost.push((joint.id, now.misfit(left)));
            }
        }
    }
}

impl Peg {
    fn misfit(&self, left: Option<f64>) -> Misfit {
        Misfit::Pegged {
            left,
            needed: self.needed,
        }
    }
}

/// Whether every line along the timber runs into this piece. It is convex, so its reaching all four long edges is enough.
fn is_across(gone: &Convex, low: DVec3, high: DVec3) -> bool {
    [
        (low.y, low.z),
        (low.y, high.z),
        (high.y, low.z),
        (high.y, high.z),
    ]
    .into_iter()
    .all(|(y, z)| {
        let mut corners = gone.corners().iter();
        corners.any(|c| (c.y - y).abs() < SAME && (c.z - z).abs() < SAME)
    })
}

/// How deep a piece that is taken out goes into a timber, and how thick that is in this direction. `None` if it takes an end
/// off. A piece that spans the width goes into the height, and the other way round; at an edge the smaller share counts.
fn depth_in(beam: &Beam<'_>, gone: &Convex, whole: impl Fn(f64, f64) -> f64) -> Option<(f64, f64)> {
    let start = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    let corners = gone.corners().iter();
    let (low, high) = corners.fold(start, |(low, high), c| (low.min(*c), high.max(*c)));
    let size = high - low;
    let (width, height) = (beam.width(), beam.height());
    let spans = (size.y > width - SAME, size.z > height - SAME);
    Some(match spans {
        (true, true) if low.x < SAME || high.x > beam.length - SAME => return None,
        // What lies in the way all over the section leaves two pieces, however short it is along the timber.
        (true, true) if is_across(gone, low, high) => (height, height),
        (true, true) => {
            // Slanting pieces can reach all sides and still leave wood.
            let share = gone.volume() / whole(low.x, high.x).max(f64::MIN_POSITIVE);
            let share = if share > ALL { 1.0 } else { share };
            (height * share, height)
        }
        (true, false) => (size.z, height),
        (false, true) => (size.y, width),
        (false, false) if size.y / width < size.z / height => (size.y, width),
        (false, false) => (size.z, height),
    })
}
