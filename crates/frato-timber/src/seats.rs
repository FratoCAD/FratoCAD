//! A joint is laid out on the drawn timbers. Before making its cuts, see whether another end cut
//! has taken the guest away from its seat. Work with the planes from the layout, not Model::part:
//! each timber can be both host and guest of the other.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use frato_geom::{Convex, Cut, DVec2, DVec3, Plane};

use crate::anchor::shapes;
use crate::element::{ElementId, Kind};
use crate::fastener::Bodies;
use crate::geometry::{Beam, clip_polygon, face_plane, plane_local, recut};
use crate::in_the_open::Edges;
use crate::joint::{Joint, JointId, JointParams};
use crate::model::Model;
use crate::part::{IssueKind, JointIssue};
use crate::solve::{Contribution, solve};
use crate::wood::{NOTHING, shared_within, taken, wood, wood_between};

/// A cut flush with the shoulder leaves no tenon. Allow only for rounding, in mm.
const FLUSH: f64 = 1e-6;

#[derive(Default)]
pub(crate) struct Seats {
    ends: RefCell<BTreeMap<ElementId, Rc<Ends>>>,
    checks: RefCell<BTreeMap<JointId, Rc<SeatCheck>>>,
}

#[derive(Default)]
struct SeatCheck {
    issues: Vec<IssueKind>,
    /// A divided timber can still bear on the next piece.
    offcuts: Vec<ElementId>,
    /// A saw can miss the toe beside a tongue that it takes away completely.
    shoulder: Option<Plane>,
}

struct Ends {
    range: (f64, f64),
    planes: Vec<(JointId, Plane)>,
    rips: Vec<Plane>,
}

impl Ends {
    /// A jack can be trimmed right through its birdsmouth by another roof joint.
    /// No pocket is left in the purlin. Only a separate saw cut on the rafter
    /// itself can take this seat away, even if a trim and a saw occur together.
    fn other<'a>(
        &'a self,
        joint: &Joint,
        model: &'a Model,
    ) -> impl Iterator<Item = &'a Plane> + Clone {
        let id = joint.id;
        let saw_only = matches!(joint.params, JointParams::Birdsmouth(_));
        self.planes.iter().filter_map(move |(own, plane)| {
            if *own == id
                || (saw_only && !matches!(model.joint(*own)?.params, JointParams::PlaneCut(_)))
            {
                return None;
            }
            Some(plane)
        })
    }
}

/// A jack can still have a toe smaller than a cubic millimetre at a valley.
fn still_bears(joint: &Joint, left: Option<Convex>) -> bool {
    left.is_some_and(|body| {
        matches!(joint.params, JointParams::Birdsmouth(_)) || body.volume() > NOTHING
    })
}

impl Bodies<'_> {
    /// As in part_with, each plane has to reach the longest blank that any of the joints asks for.
    fn ends(&self, id: ElementId) -> Option<Rc<Ends>> {
        if let Some(ends) = self.seats.ends.borrow().get(&id) {
            return Some(Rc::clone(ends));
        }
        let length = self.model.element(id)?.length();
        let shaping = self.joints_of(id).iter().copied().filter(|j| {
            matches!(&j.params, JointParams::PlaneCut(p) if p.normal.normalize_or_zero().x.abs() <= FLUSH)
                || matches!(&j.params, JointParams::HalfLap(p) if p.back_cut.is_some())
                || shapes(self.model, &j.params, j.name_of(id))
        });
        let mut range = (0.0_f64, length);
        for j in shaping.clone() {
            if let Ok(own) = solve(self, j, id, (0.0, length)) {
                range.0 = range.0.min(-own.ext_start);
                range.1 = range.1.max(length + own.ext_end);
            }
        }
        let mut planes = Vec::new();
        let mut rips = Vec::new();
        for j in shaping {
            if let Ok(own) = solve(self, j, id, range) {
                for cut in own.cuts {
                    if let Cut::Trim(plane) = cut {
                        if plane.normal().x.abs() <= FLUSH {
                            rips.push(plane);
                        } else {
                            planes.push((j.id, plane));
                        }
                    }
                }
            }
        }
        let ends = Rc::new(Ends {
            range,
            planes,
            rips,
        });
        self.seats.ends.borrow_mut().insert(id, Rc::clone(&ends));
        Some(ends)
    }

    /// The same answer for both parts, including when only one of them is to be exported.
    fn seat_check(&self, joint: &Joint) -> Rc<SeatCheck> {
        if let Some(found) = self.seats.checks.borrow().get(&joint.id) {
            return Rc::clone(found);
        }
        let mut found = SeatCheck::default();
        let mut check = |guest, host| {
            if let Some(issue) = self.at_seat(joint, guest, host, &mut found) {
                found.issues.push(issue);
            }
        };
        match &joint.params {
            JointParams::Tenon(p) => check(p.guest, p.host),
            JointParams::Dovetail(p) => check(p.guest, p.host),
            JointParams::Step(p) => check(p.guest, p.host),
            JointParams::Birdsmouth(p) => check(p.rafter, p.purlin),
            JointParams::Notch(p) => {
                for guest in &p.guests {
                    for host in &p.hosts {
                        if guest != host {
                            check(*guest, *host);
                        }
                    }
                }
            }
            JointParams::HalfLap(p) => {
                check(p.first, p.second);
                check(p.second, p.first);
            }
            JointParams::Bridle(p) => {
                check(p.first, p.second);
                check(p.second, p.first);
            }
            JointParams::Splice(p) => {
                check(p.first, p.second);
                check(p.second, p.first);
            }
            _ => return Rc::default(),
        }
        let found = Rc::new(found);
        self.seats
            .checks
            .borrow_mut()
            .insert(joint.id, Rc::clone(&found));
        found
    }

    /// Test the actual portion of the seat on each piece. A moved piece with no
    /// cut does not vote. If we cannot establish the loss, leave the partner alone.
    fn divided_seat(
        &self,
        joint: &Joint,
        guest: ElementId,
        host: ElementId,
        check: &mut SeatCheck,
    ) -> Option<IssueKind> {
        let mut bearing = false;
        let mut lost = None;
        for piece in joint.pieces_of(guest) {
            let ends = self.ends(piece)?;
            let element = self.model.element(piece)?;
            let blank = wood_between(element, ends.range.0, ends.range.1)?;
            let mut work = solve(self, joint, piece, ends.range).ok()?;
            // At a ratio of zero the only tool is on the other timber.
            if let JointParams::HalfLap(p) = &joint.params
                && ((guest == p.first && p.ratio == 0.0) || (guest == p.second && p.ratio == 1.0))
            {
                for other in joint.pieces_of(host) {
                    let from = &self.model.element(other)?.frame;
                    let paired = solve(self, joint, other, self.ends(other)?.range).ok()?;
                    for cut in paired.cuts {
                        work.cuts.push(recut(from, cut, &element.frame).ok()?);
                    }
                }
            }
            let mut had = false;
            let mut has = false;
            for cut in work.cuts.iter().filter(|cut| matches!(cut, Cut::Remove(_))) {
                let Some(seat) = taken(cut, &blank) else {
                    continue;
                };
                had = true;
                let left = ends
                    .other(joint, self.model)
                    .try_fold(seat, |seat, p| seat.behind(p));
                has |= still_bears(joint, left);
            }
            if had && !has {
                check.offcuts.push(piece);
                lost = Some(IssueKind::SawnOff { guest: piece, host });
            }
            bearing |= has;
        }
        if bearing { None } else { lost }
    }

    fn at_seat(
        &self,
        joint: &Joint,
        guest: ElementId,
        host: ElementId,
        check: &mut SeatCheck,
    ) -> Option<IssueKind> {
        if joint.pieces.iter().any(|piece| piece.of == guest)
            && matches!(
                joint.params,
                JointParams::HalfLap(_) | JointParams::Birdsmouth(_)
            )
        {
            return self.divided_seat(joint, guest, host, check);
        }
        let ends = self.ends(guest)?;
        let tongue = matches!(
            joint.params,
            JointParams::Tenon(_) | JointParams::Dovetail(_)
        );
        if !tongue || ends.rips.is_empty() {
            ends.other(joint, self.model).next()?;
        }
        let gone = IssueKind::SawnOff { guest, host };
        let planes = ends.other(joint, self.model);
        let own = self.model.element(guest)?;
        let frame = &own.frame;
        if let JointParams::Notch(notch) = &joint.params {
            // One notch can have many hosts and guests. Test each pair, not every tool on every pair.
            let other = self.model.element(host)?;
            let seat = shared_within(own, wood(own)?, other, notch.clearance)?;
            if seat.volume() <= NOTHING {
                return None;
            }
            // A post fitted to this very face has its seat there. For a separate saw
            // cut the guest must still enter the pocket, allowing for its clearance.
            let left = ends.planes.iter().try_fold(seat, |body, (id, p)| {
                let trim = self
                    .model
                    .joint(*id)
                    .is_some_and(|j| matches!(&j.params, JointParams::Trim(t) if t.host == host));
                if trim {
                    let origin = p.origin() + p.normal() * FLUSH;
                    body.behind(&Plane::new(origin, p.normal()).ok()?)
                } else {
                    body.behind(p)
                }
            });
            return left.is_none().then_some(gone);
        }
        let model = self.model.united(joint);
        let timber = model.element(guest)?;
        let edges = match &joint.params {
            JointParams::Tenon(p) => Some((crate::tenon::edges(&model, p).ok()?, p.host_face)),
            JointParams::Dovetail(p) => {
                Some((crate::dovetail::edges(&model, p).ok()?, p.host_face))
            }
            _ => None,
        };
        if let Some((edges, face)) = edges {
            let host = Beam::of(model.element(host)?)?;
            let (_, normal) = face_plane(&host, face);
            let depth = normal.abs().dot(host.size());
            let from = timber.frame.point_to_local(frame.origin());
            let planes = planes.chain(&ends.rips);
            let cuts = planes
                .clone()
                .filter_map(|p| Plane::new(p.origin() + from, p.normal()).ok());
            let issue = edges.at_seat(cuts, depth, gone)?;
            if matches!(issue, IssueKind::SawnOff { .. }) {
                // A sloping saw can leave a wedge beyond the shoulder even though
                // the tongue is gone. Keep just that end plane, not the cheeks.
                let shoulder =
                    Plane::new(edges.shoulder.origin() - from, edges.shoulder.normal()).ok()?;
                let blank = wood_between(own, ends.range.0, ends.range.1)?;
                let beyond = blank
                    .in_front(&shoulder)
                    .and_then(|wood| planes.clone().try_fold(wood, |wood, p| wood.behind(p)));
                if beyond.is_some() {
                    check.shoulder = Some(shoulder);
                }
            }
            return Some(issue);
        }

        // A birdsmouth is cut in the guest itself. So is the other half of a lap when this
        // timber takes the whole depth. Otherwise look at the pocket cut for this guest.
        let in_guest = match &joint.params {
            JointParams::Birdsmouth(_) => true,
            JointParams::HalfLap(p) if p.first == guest => p.ratio == 1.0,
            JointParams::HalfLap(p) => p.ratio == 0.0,
            _ => false,
        };
        let target = if in_guest { guest } else { host };
        let receiver = self.model.element(target)?;
        let range = self.ends(target)?.range;
        let blank = match receiver.kind {
            Kind::Beam { .. } => wood_between(receiver, range.0, range.1)?,
            _ => wood(receiver)?,
        };
        let work = solve(self, joint, target, range).ok()?;
        let mut had_seat = false;
        for cut in &work.cuts {
            if !matches!(cut, Cut::Remove(_)) {
                continue;
            }
            let Some(seat) = taken(cut, &blank) else {
                continue;
            };
            had_seat = true;
            let left = planes.clone().try_fold(seat, |seat, p| {
                let origin = frame.point_to_world(p.origin());
                let normal = frame.vector_to_world(p.normal());
                seat.behind(&plane_local(&receiver.frame, origin, normal).ok()?)
            });
            if still_bears(joint, left) {
                return None;
            }
        }
        had_seat.then_some(gone)
    }

    /// A lap or splice can lengthen the other timber. Do not grow it for a missing guest.
    /// The sawn timber itself still needs its blank up to the saw.
    pub(crate) fn grows_for(&self, joint: &Joint, id: ElementId) -> bool {
        !self
            .seat_check(joint)
            .issues
            .iter()
            .any(|issue| matches!(issue, IssueKind::SawnOff { host, .. } if *host == id))
    }

    pub(crate) fn keep_seated(&self, joint: &Joint, id: ElementId, work: &mut Contribution) {
        let check = self.seat_check(joint);
        if check.offcuts.contains(&id) {
            work.cuts.clear();
        }
        for issue in &check.issues {
            if let IssueKind::SawnOff { guest, host } = issue {
                if matches!(joint.params, JointParams::Notch(_)) {
                    if id != *guest && id != *host {
                        continue;
                    }
                    if id == *host {
                        let mut kept = Contribution::default();
                        for (index, cut) in std::mem::take(&mut work.cuts).into_iter().enumerate() {
                            let place = work.place(index);
                            if place.partner != Some(*guest) {
                                kept.next_at(place);
                                kept.cuts.push(cut);
                            }
                        }
                        work.cuts = kept.cuts;
                        work.places = kept.places;
                    }
                } else {
                    work.cuts.clear();
                    work.places.clear();
                    if *guest == id
                        && let Some(plane) = check.shoulder
                    {
                        work.cuts.push(Cut::Trim(plane));
                    }
                }
            }
            work.warnings.push(issue.clone());
        }
    }
}

impl Edges {
    /// Clip the footprint at the shoulder, not the whole beam end: at a slant the toe of the
    /// shoulder can still be there after the last wood of the tenon is gone. Work in guest Y,Z.
    fn at_seat(
        &self,
        planes: impl Iterator<Item = Plane>,
        depth: f64,
        gone: IssueKind,
    ) -> Option<IssueKind> {
        let n = self.shoulder.normal();
        let level = n.dot(self.shoulder.origin());
        let mut foot = Vec::new();
        let mut tips = Vec::new();
        for edge in &self.edges {
            let into = n.dot(edge.way);
            if into <= FLUSH {
                continue;
            }
            let start = -self.shoulder.signed_distance(edge.from) / into;
            let at = edge.from + edge.way * start;
            foot.push(DVec2::new(at.y, at.z));
            // A through tenon may be cut flush with the far side.
            let end = edge.length.min(start + depth / into);
            tips.push(edge.from + edge.way * end);
        }
        let mut shortened = false;
        for plane in planes {
            let at = |yz: DVec2| {
                let x = (level - n.y * yz.x - n.z * yz.y) / n.x;
                plane.signed_distance(DVec3::new(x, yz.x, yz.y))
            };
            // A rip may divide a tongue between pieces. Count it only if it
            // takes the entire footprint, not as a shortening of the tip.
            let end_cut = plane.normal().x.abs() > FLUSH;
            shortened |= end_cut && tips.iter().any(|tip| plane.signed_distance(*tip) > FLUSH);
            if foot.iter().any(|p| at(*p) >= -FLUSH) {
                foot = clip_polygon(&foot, |p| -at(p) - FLUSH);
                if foot.len() < 3 {
                    return Some(gone);
                }
                shortened |= end_cut;
            }
        }
        shortened.then_some(IssueKind::ShortTenon)
    }
}

impl Model {
    /// Only changes to a timber or one of its joints can remove a seat on it.
    pub fn new_seat_issues(
        &self,
        before: &Model,
        changed: &BTreeSet<ElementId>,
    ) -> Vec<JointIssue> {
        if changed.is_empty() {
            return Vec::new();
        }
        let (old, now) = (Bodies::new(before), Bodies::new(self));
        let mut found = Vec::new();
        for joint in self.joints().filter(|j| j.enabled) {
            if !joint.elements().iter().any(|id| changed.contains(id)) {
                continue;
            }
            let check = now.seat_check(joint);
            let issues = &check.issues;
            if issues.is_empty() {
                continue;
            }
            let was = before
                .joint(joint.id)
                .filter(|j| j.enabled)
                .map(|j| old.seat_check(j));
            for issue in issues.iter() {
                if !was.as_ref().is_some_and(|old| old.issues.contains(issue)) {
                    found.push(JointIssue {
                        joint: joint.id,
                        kind: issue.clone(),
                    });
                }
            }
        }
        found
    }
}
