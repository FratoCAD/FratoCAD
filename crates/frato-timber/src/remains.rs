//! What is left of a joint through many timbers when one of them goes, and where it stays when others were worked out
//! anew. A row of bores or screws belongs to all of its timbers, not to the first one: it keeps its place in the world.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec3;

use crate::element::{Element, ElementId};
use crate::fastener::{Bodies, Fastener, FastenerKind, Piece, is_near, meant, pieces, timbers};
use crate::joint::{Drilling, Joint, JointId, JointParams, Notch};
use crate::model::Model;
use crate::spans::Line;

/// The timbers that each of these lines goes through. `None` if the cuts of one of them do not work.
fn met(
    bodies: &Bodies<'_>,
    elements: &[ElementId],
    lines: &[Line],
    (from, to): (f64, f64),
) -> Option<Vec<Vec<ElementId>>> {
    let met = lines.iter().map(|line| {
        let mut found = pieces(bodies, elements, line).ok()?;
        found.retain(|piece| piece.span.to > from && piece.span.from < to);
        Some(timbers(&found))
    });
    met.collect()
}

/// Whether screws that went through the timbers `was`, line by line, are not seated anew in the timbers `is`: at least one has its
/// head and its tip in the same ones, and none has its head in another one.
fn sits_as_before(was: &[Vec<ElementId>], is: &[Vec<ElementId>]) -> bool {
    let lines = || was.iter().zip(is).filter(|(was, _)| !was.is_empty());
    lines().all(|(was, is)| is.is_empty() || was.first() == is.first())
        && lines().any(|(was, is)| was.first() == is.first() && was.last() == is.last())
}

/// All of the axis: a fastener goes through its timbers, wherever it was started.
const EVERYWHERE: (f64, f64) = (f64::MIN, f64::MAX);

impl Joint {
    fn is_bore(&self) -> bool {
        match &self.params {
            JointParams::Drilling(_) => true,
            JointParams::Fastener(p) => p.parts.kind == FastenerKind::Bore,
            _ => false,
        }
    }

    /// The joint without the timber `id` that goes, for joints that can have many. `None` if what is left makes no sense:
    /// a bore without wood, a screw with one part, a notch without its partner. The bodies still have the timber.
    pub(crate) fn without(&self, id: ElementId, bodies: &Bodies<'_>) -> Option<Self> {
        let keep = |all: &[ElementId]| -> Vec<ElementId> {
            all.iter().copied().filter(|other| *other != id).collect()
        };
        let params = match &self.params {
            JointParams::Drilling(bore) => {
                let elements = keep(&bore.elements);
                elements.first()?;
                let (origin, direction) = bore.place(bodies);
                let rest = Drilling {
                    elements,
                    origin,
                    direction,
                    ..bore.clone()
                };
                // It gets an anchor in another timber while these lie as they did.
                bodies.model.anchored(JointParams::Drilling(rest), bodies)
            }
            JointParams::Fastener(fastener) => {
                let elements = keep(&fastener.elements);
                JointParams::Fastener(Box::new(fastener.within(elements, id, bodies)?))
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
            _ => return None,
        };
        let rest = Self {
            params,
            ..self.clone()
        };
        Some(rest.tidied())
    }
}

impl Fastener {
    /// In the timbers that are left, on the same lines.
    fn within(
        &self,
        elements: Vec<ElementId>,
        gone: ElementId,
        bodies: &Bodies<'_>,
    ) -> Option<Self> {
        let model = bodies.model;
        let axes = self.world_axes(model)?;
        let first = *elements.first()?;
        let is_bore = self.parts.kind == FastenerKind::Bore;
        let least = usize::try_from(self.least).unwrap_or(usize::MAX);
        let mut left = least.min(elements.len());
        // One that held a single timber before, as a bolt with a steel plate does, may go on so.
        let needed = |had: usize| if is_bore { 1 } else { had.clamp(1, 2) };
        let met = met(bodies, &self.elements, &axes.lines(), EVERYWHERE);
        let had = met.iter().flatten().map(Vec::len).max().unwrap_or(0);
        if let Some(met) = met.filter(|_| had > 0) {
            let rest = |met: &Vec<ElementId>| met.iter().filter(|id| **id != gone).count();
            let needed = needed(had);
            if met.iter().map(rest).max().unwrap_or(0) < needed {
                return None;
            }
            // A line that has too few now is told. All others are as they are meant to be.
            let whole = met.iter().filter(|met| met.len() >= least).map(rest);
            let whole = whole.filter(|rest| *rest >= needed).min();
            left = whole.map_or(left, |whole| whole.min(least));
        } else if elements.len() < needed(self.elements.len()) {
            return None;
        }
        let mut next = Self {
            elements,
            least: u32::try_from(left.max(least.min(1))).unwrap_or(u32::MAX),
            ..self.clone()
        };
        if self.elements.first() != Some(&first) {
            next.axes = axes.to_local(&model.element(first)?.frame);
        }
        self.seated_as_it_was(next, gone, bodies)
    }
}

impl Model {
    /// Whether this is the hole of a peg through one of these joints, which goes with it. Through a tenon it goes across.
    pub(crate) fn is_peg_of(&self, bore: &Joint, gone: &[Joint]) -> bool {
        let own = bore.params.elements();
        let mut gone = gone.iter().filter(|joint| !joint.is_bore());
        bore.is_bore()
            && gone.any(|joint| {
                let others = joint.params.elements();
                own.iter().all(|id| others.contains(id))
                    && (!matches!(joint.params, JointParams::Tenon(_)) || {
                        let lines = lines(&Bodies::new(self), bore);
                        let mut lines = lines.iter();
                        lines.any(|line| self.crosses_tenon(joint, line, reach(bore), radius(bore)))
                    })
            })
    }

    /// Whether these bores or fasteners have no place where their timbers are joined or cross, as a row through the studs of a
    /// wall: there is more air than wood between its first timber and the last one, or the timbers only lie side by side.
    pub fn is_row(&self, joint: &Joint) -> bool {
        is_row(&Bodies::new(self), joint)
    }

    /// After a wall, a roof, a floor or a stair was worked out anew: the rows of bores and fasteners keep their place in the
    /// world where as many of their timbers are met there as where the timber that carries them went. If all of their timbers
    /// went as one piece, they go with them. `around` names all timbers of the constructions of a joint, and none for a joint that is
    /// not meant. A screw of a row that would have its head or its tip in another timber at both places goes.
    /// What is at a joint or a crossing is no row and goes along with that, however short the way: a bore here, and a fastener in
    /// [`Self::settle_fasteners`], for which it is named.
    pub fn keep_rows(
        &mut self,
        before: &Self,
        around: impl Fn(&Joint) -> Vec<ElementId>,
    ) -> crate::Result<KeptRows> {
        let mut next: Vec<(JointId, JointParams)> = Vec::new();
        let mut rows = KeptRows::default();
        let (then, bodies) = (Bodies::new(before), Bodies::new(self));
        for joint in self.joints() {
            let elements = joint.params.elements();
            let around = around(joint);
            let old = before.joint(joint.id).filter(|_| elements.len() > 1);
            let Some(old) = old.filter(|_| !around.is_empty()) else {
                continue;
            };
            let (there, here) = (lines(&then, old), lines(&bodies, joint));
            let by = there.iter().zip(&here).map(|(there, here)| {
                let aside = here.origin - there.origin;
                aside.reject_from_normalized(there.direction).length()
            });
            let by = by.fold(0.0, f64::max);
            let went = self.went_as_one(before, &elements, false);
            if !went && !is_row(&then, old) {
                if matches!(joint.params, JointParams::Fastener(_)) {
                    rows.seated.push(joint.id);
                } else if let Some((was, is)) = there.first().zip(here.first()) {
                    let place = self.beside_seat(before, &elements, was, is);
                    let bored = place.and_then(|place| self.bored_at(joint, place, &bodies));
                    next.extend(bored.map(|bored| (joint.id, bored)));
                }
                continue;
            }
            let is_told =
                || by >= TOLD && is_row(&then, old) && !self.went_as_one(before, &around, true);
            let mut both = there.iter().zip(&here);
            let is_there = both.all(|(there, here)| {
                there.origin.distance(here.origin) < SAME_PLACE
                    && there.direction.distance(here.direction) < SAME_WAY
            });
            let is_screw = matches!(&joint.params, JointParams::Fastener(row) if row.parts.kind == FastenerKind::Screw);
            if is_there && !is_screw || went {
                if is_told() {
                    rows.moved.push((joint.id, by));
                }
                continue;
            }
            let timbers = |bodies, lines: &[Line]| met(bodies, &elements, lines, reach(joint));
            let was = is_screw.then(|| timbers(&then, &there)).flatten();
            let count = |lines: &[Line]| {
                let met = timbers(&bodies, lines).unwrap_or_default();
                let sits = was.as_ref().is_none_or(|was| sits_as_before(was, &met));
                (met.iter().map(Vec::len).sum::<usize>(), sits)
            };
            let (mut hits, sits_there) = count(&there);
            let (mut goes, sits_here) = count(&here);
            match (sits_there, sits_here) {
                (false, false) => {
                    rows.lost.push(joint.id);
                    continue;
                }
                (false, true) => hits = 0,
                (true, false) => goes = 0,
                (true, true) => {}
            }
            if hits >= goes {
                let kept = self.put_back((before, old), joint, &bodies);
                next.extend(kept.map(|kept| (joint.id, kept)));
            } else if is_told() {
                rows.moved.push((joint.id, by));
            }
        }
        drop(bodies);
        for (id, params) in next {
            self.replace_joint(id, params)?;
        }
        for id in &rows.lost {
            self.remove_joint(*id)?;
        }
        Ok(rows)
    }

    /// The joint at the place in the world that `old` had before.
    fn put_back(
        &self,
        (before, old): (&Self, &Joint),
        joint: &Joint,
        bodies: &Bodies<'_>,
    ) -> Option<JointParams> {
        match (&old.params, &joint.params) {
            (JointParams::Fastener(old), JointParams::Fastener(is)) => {
                let carrier = self.element(*is.elements.first()?)?;
                let mut kept = is.clone();
                kept.axes = old.world_axes(before)?.to_local(&carrier.frame);
                Some(JointParams::Fastener(kept))
            }
            (JointParams::Drilling(old), JointParams::Drilling(_)) => {
                self.bored_at(joint, old.place(&Bodies::new(before)), bodies)
            }
            _ => None,
        }
    }

    /// The bore with its beginning and its direction somewhere else in the world.
    fn bored_at(
        &self,
        joint: &Joint,
        (origin, direction): (DVec3, DVec3),
        bodies: &Bodies<'_>,
    ) -> Option<JointParams> {
        let JointParams::Drilling(is) = &joint.params else {
            return None;
        };
        let kept = Drilling {
            origin,
            direction,
            anchor: None,
            ..is.clone()
        };
        Some(self.anchored(JointParams::Drilling(kept), bodies))
    }

    /// Where a bore on the line `was` has to be so that it goes along with the place where these timbers are joined or cross. `None`
    /// if the timber that it begins in took it there already. How deep it begins is for that timber to say.
    fn beside_seat(
        &self,
        before: &Self,
        elements: &[ElementId],
        was: &Line,
        is: &Line,
    ) -> Option<(DVec3, DVec3)> {
        let wanted = was.origin + self.seat_shift(before, elements, was.origin, was.direction)?;
        let aside = (wanted - is.origin).reject_from_normalized(was.direction);
        if is.direction.distance(was.direction) >= SAME_WAY {
            Some((wanted, was.direction))
        } else {
            (aside.length() >= SAME_PLACE).then(|| (is.origin + aside, was.direction))
        }
    }

    /// The timbers of this joint that are still there and that it cut in `before`.
    pub fn uncut(&self, before: &Self, joint: &Joint) -> Vec<ElementId> {
        let mut known = BTreeSet::new();
        let own = joint.elements().into_iter();
        own.filter(|id| known.insert(*id) && self.element(*id).is_some())
            .filter(|id| {
                let part = before.part(*id);
                part.is_ok_and(|part| part.cuts.iter().any(|cut| cut.joint == joint.id))
            })
            .collect()
    }

    /// For each of these joints: which of the timbers given with it its bores or fasteners go through, though it does not have
    /// them. One through which a hole at least as wide goes on the same axis already, from whatever joint, is not among them. In the order of the numbers.
    pub fn passed_by(&self, rows: &[(JointId, Vec<ElementId>)]) -> Vec<(JointId, Vec<PassedBy>)> {
        let bodies = Bodies::new(self);
        let found = rows.iter().map(|(id, others)| {
            let found = self.joint(*id).map(|joint| passed(&bodies, joint, others));
            (*id, found.unwrap_or_default())
        });
        found.filter(|(_, found)| !found.is_empty()).collect()
    }
}

/// What became of the rows that did not keep their place.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeptRows {
    /// Those that went elsewhere though their constructions did not go as a whole, and how far.
    pub moved: Vec<(JointId, f64)>,
    /// The screws that are gone, as they would have been seated anew.
    pub lost: Vec<JointId>,
    /// No rows: the fasteners at a joint or a crossing that did not go as one piece. They are where their first timber took them.
    pub seated: Vec<JointId>,
}

/// A timber on the line of a row of bores or fasteners that does not belong to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PassedBy {
    pub element: ElementId,
    /// The middle of its wood on the line, in the world.
    pub place: DVec3,
}

/// Lines closer than this are one, in millimetres.
const SAME_AXIS: f64 = 1.0;
/// Places and directions closer than this did not change.
const SAME_PLACE: f64 = 1e-6;
const SAME_WAY: f64 = 1e-9;
/// How far a row goes before somebody is told, in millimetres.
const TOLD: f64 = 0.05;
/// To begin with, for the smallest and the largest of many places.
const NOWHERE: (f64, f64) = (f64::MAX, f64::MIN);

/// [`Model::is_row`] in the timbers that are known already.
fn is_row(bodies: &Bodies<'_>, joint: &Joint) -> bool {
    let elements = joint.params.elements();
    let lines = lines(bodies, joint);
    let Some(line) = lines.first().filter(|_| elements.len() > 1) else {
        return false;
    };
    let pieces = pieces(bodies, &elements, line).unwrap_or_default();
    let (from, to) = pieces.iter().fold(NOWHERE, |(from, to), piece| {
        (from.min(piece.span.from), to.max(piece.span.to))
    });
    let wood: f64 = pieces.iter().map(|piece| piece.span.length()).sum();
    to - from > 2.0 * wood || !(bodies.model).has_seat(&elements, line.origin, line.direction)
}

/// The lines in the world on which a joint makes holes.
pub(crate) fn lines(bodies: &Bodies<'_>, joint: &Joint) -> Vec<Line> {
    match &joint.params {
        JointParams::Drilling(bore) => {
            let (origin, direction) = bore.place(bodies);
            let direction = direction.normalize_or_zero();
            vec![Line { origin, direction }]
        }
        JointParams::Fastener(row) => {
            let axes = row.world_axes(bodies.model);
            axes.map(|axes| axes.lines()).unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

/// From where to where on its lines a joint goes. A fastener finds that out by its timbers.
pub(crate) fn reach(joint: &Joint) -> (f64, f64) {
    match &joint.params {
        JointParams::Drilling(bore) => bore.depth.map_or(EVERYWHERE, |depth| (0.0, depth)),
        _ => EVERYWHERE,
    }
}

/// The radius of its narrowest hole.
pub(crate) fn radius(joint: &Joint) -> f64 {
    match &joint.params {
        JointParams::Drilling(bore) => bore.diameter / 2.0,
        JointParams::Fastener(row) if row.parts.kind == FastenerKind::Screw => {
            row.parts.thread_hole() / 2.0
        }
        JointParams::Fastener(row) => row.parts.hole() / 2.0,
        _ => 0.0,
    }
}

/// Whether a joint has a hole on this line already that goes through all of the stretch and is no thinner than `least`.
fn has_hole(
    bodies: &Bodies<'_>,
    joint: &Joint,
    line: &Line,
    (from, to): (f64, f64),
    least: f64,
) -> bool {
    let holes = match &joint.params {
        JointParams::Fastener(row) => bodies.holes(joint.id, row),
        _ => {
            let lines = lines(bodies, joint).into_iter();
            lines
                .map(|own| (own, reach(joint), radius(joint)))
                .collect()
        }
    };
    let mut holes = holes.into_iter();
    holes.any(|(own, (start, end), radius)| {
        let aside = own.origin - line.origin;
        let (at, way) = (
            aside.dot(line.direction),
            own.direction.dot(line.direction).signum(),
        );
        let ends = [at + way * start, at + way * end];
        line.direction.cross(own.direction).length() < 1e-3
            && aside.reject_from_normalized(line.direction).length() < SAME_AXIS
            && ends[0].min(ends[1]) < from + SAME_AXIS
            && ends[0].max(ends[1]) > to - SAME_AXIS
            && radius > least - SAME_PLACE
    })
}

fn passed(bodies: &Bodies<'_>, joint: &Joint, others: &[ElementId]) -> Vec<PassedBy> {
    let model = bodies.model;
    let own = joint.params.elements();
    let others = others.iter().filter(|id| !own.contains(id));
    let all = own.iter().chain(others);
    let all: Vec<(ElementId, &Element)> = all
        .filter_map(|id| Some((*id, model.element(*id)?)))
        .collect();
    let (from, to) = reach(joint);
    let on = |line: &Line| -> Vec<Piece> {
        let found = match &joint.params {
            JointParams::Fastener(row) => meant(bodies, &row.parts, row.axes.reach, &all, line),
            JointParams::Drilling(_) => {
                let near = all.iter().filter(|(_, element)| is_near(element, line));
                let near: Vec<ElementId> = near.map(|(id, _)| *id).collect();
                pieces(bodies, &near, line).map(|mut found| {
                    found.retain(|piece| piece.span.to > from && piece.span.from < to);
                    found
                })
            }
            _ => Ok(Vec::new()),
        };
        found.unwrap_or_default()
    };
    let mut passed: BTreeMap<ElementId, PassedBy> = BTreeMap::new();
    for line in lines(bodies, joint) {
        let found = on(&line);
        // A line that has lost all of its timbers does not run anywhere.
        if !found.iter().any(|piece| own.contains(&piece.element)) {
            continue;
        }
        for piece in found.iter().filter(|piece| !own.contains(&piece.element)) {
            let stretch = (piece.span.from.max(from), piece.span.to.min(to));
            let is_bored = || {
                let mut joints = model.joints().filter(|other| {
                    other.enabled && other.params.elements().contains(&piece.element)
                });
                joints.any(|other| has_hole(bodies, other, &line, stretch, radius(joint)))
            };
            if passed.contains_key(&piece.element) || is_bored() {
                continue;
            }
            let middle = (piece.span.from + piece.span.to) / 2.0;
            let found = PassedBy {
                element: piece.element,
                place: line.origin + line.direction * middle,
            };
            passed.insert(piece.element, found);
        }
    }
    passed.into_values().collect()
}
