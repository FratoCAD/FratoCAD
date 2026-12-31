//! Which timbers are joined where, and which of their ends go along.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec3, Frame};

use super::roof::{Feet, Pair};
use super::shape::{is_upright, sign, slants};
use super::{ACROSS, Left, SAME, Slope, Stretch};
use crate::element::{ElementId, Kind};
use crate::finished::Finished;
use crate::geometry::Beam;
use crate::joint::{End, Joint, JointId, JointParams};
use crate::model::Model;
use crate::place::{Around, crossing, joint_place};
use crate::solve::birdsmouth_seat;

/// Which ends of a timber go along.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Ends {
    start: bool,
    end: bool,
}

impl Ends {
    pub const BOTH: Self = Self {
        start: true,
        end: true,
    };
    const NONE: Self = Self {
        start: false,
        end: false,
    };

    fn only(end: End) -> Self {
        Self {
            start: end == End::Start,
            end: end == End::End,
        }
    }

    pub fn at(self, end: End) -> bool {
        match end {
            End::Start => self.start,
            End::End => self.end,
        }
    }

    /// The end that moves while the other one stays.
    pub fn single(self) -> Option<End> {
        match (self.start, self.end) {
            (true, false) => Some(End::Start),
            (false, true) => Some(End::End),
            _ => None,
        }
    }
}

/// Another element that a joint ties to one, and where.
#[derive(Clone, Copy)]
pub(super) struct Link {
    pub joint: JointId,
    pub to: ElementId,
    pub place: DVec3,
}

/// A place that a timber keeps its distance to, and the element there if it is one of a joint.
#[derive(Clone, Copy)]
pub(super) struct Support {
    pub at: Option<ElementId>,
    pub place: DVec3,
}

impl From<&Link> for Support {
    fn from(link: &Link) -> Self {
        Self {
            at: Some(link.to),
            place: link.place,
        }
    }
}

/// The part of a timber that gets longer, and the part that stays.
struct Border {
    end: End,
    /// Half way between what moves and what is firm.
    middle: f64,
    /// Half way between what moves and the far end of the timber.
    half: f64,
    /// What holds it.
    firm: Vec<ElementId>,
}

/// The ends of each element that go along, and those that cannot follow.
#[derive(Default)]
pub(super) struct Touched {
    pub ends: BTreeMap<ElementId, Ends>,
    pub left: BTreeMap<ElementId, Left>,
    /// The purlins that go with the rafters on them, and what goes with those.
    pub under_rafters: BTreeSet<ElementId>,
}

/// The elements with what ties them together. Two rafters that meet are not tied but a hinge.
pub(super) struct Joined<'a> {
    pub model: &'a Model,
    links: BTreeMap<ElementId, Vec<Link>>,
    pub pairs: Vec<Pair>,
}

impl<'a> Joined<'a> {
    pub fn of(model: &'a Model) -> Self {
        let pairs = Pair::with_a_cut(model);
        let hinges: BTreeSet<_> = pairs.iter().map(|p| key(p.first.0, p.second.0)).collect();
        let mut links: BTreeMap<ElementId, Vec<Link>> = BTreeMap::new();
        for joint in model.joints().filter(|joint| joint.enabled) {
            for (a, b) in tied(joint) {
                if hinges.contains(&key(a, b)) {
                    continue;
                }
                if let Some(place) = place_between(model, joint, a, b) {
                    let joint = joint.id;
                    let mut link = |from, to| {
                        let link = Link { joint, to, place };
                        links.entry(from).or_default().push(link);
                    };
                    link(a, b);
                    link(b, a);
                }
            }
        }
        let mut joined = Self {
            model,
            links,
            pairs,
        };
        joined.find_ridges();
        joined
    }

    pub fn elements(&self) -> impl Iterator<Item = ElementId> {
        self.links.keys().copied()
    }

    pub fn links(&self, id: ElementId) -> &[Link] {
        self.links.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Where an element is joined to another one in this state of the model. A bolt goes its own way
    /// until it is settled, so there it is where the two cross.
    pub fn place(&self, model: &Model, id: ElementId, link: &Link) -> Option<DVec3> {
        let mut joints = self.links(id).iter().filter(|l| l.to == link.to);
        let firm = joints.find_map(|l| model.joint(l.joint).filter(|joint| !is_loose(joint)));
        match firm {
            Some(joint) => place_between(model, joint, id, link.to),
            None => crossing(model, id, link.to),
        }
    }

    /// Whether it is a notch over a purlin there.
    fn is_seat(&self, link: &Link) -> bool {
        let joint = self.model.joint(link.joint);
        joint.is_some_and(|joint| matches!(joint.params, JointParams::Birdsmouth(_)))
    }

    /// Which ends lie in the box, or which corners of a panel do.
    pub fn in_box(&self, is_in: &dyn Fn(DVec3) -> bool) -> Touched {
        let mut touched = Touched::default();
        for (id, element) in self.model.elements() {
            let world = |local: DVec3| element.frame.point_to_world(local);
            let ends = match (Beam::of(element), &element.kind) {
                (Some(beam), _) => Ends {
                    start: is_in(world(beam.centre(0.0))),
                    end: is_in(world(beam.centre(beam.length))),
                },
                (None, Kind::Panel { outline, thickness }) => {
                    let corners = outline.outer().iter();
                    let at_faces = corners.flat_map(|c| [c.extend(0.0), c.extend(*thickness)]);
                    let (inside, outside): (Vec<DVec3>, Vec<DVec3>) =
                        at_faces.partition(|corner| is_in(world(*corner)));
                    if inside.is_empty() {
                        Ends::NONE
                    } else if outside.is_empty() {
                        Ends::BOTH
                    } else {
                        touched.left.insert(id, Left::Shape);
                        Ends::NONE
                    }
                }
                (None, _) => Ends::NONE,
            };
            if ends != Ends::NONE {
                touched.ends.insert(id, ends);
            }
        }
        touched
    }

    /// The chosen elements, those that are joined to nothing else, and the ends that hang on them.
    pub fn along_with(&self, chosen: &BTreeSet<ElementId>, stretch: &Stretch) -> Touched {
        let untouched = &stretch.untouched;
        let mut chosen = chosen.clone();
        let mut under_rafters = BTreeSet::new();
        // What went along by sliding, and on what. It does not make the moving end of that, which something firm may part
        // from it.
        let mut slid: BTreeSet<(ElementId, ElementId)> = BTreeSet::new();
        loop {
            let hangs = |id: &ElementId| self.links(*id).iter().any(|l| chosen.contains(&l.to));
            let near = self
                .elements()
                .filter(|id| !chosen.contains(id) && !untouched.contains(id));
            let near: BTreeSet<ElementId> = near.filter(hangs).collect();
            // Where each is held by what stays for sure, and then by whatever turns out to stay with it.
            let mut firm: BTreeMap<ElementId, Vec<Support>> = BTreeMap::new();
            for id in &near {
                let held = self
                    .links(*id)
                    .iter()
                    .filter(|link| !chosen.contains(&link.to) && !near.contains(&link.to));
                let mut held: Vec<Support> = held.map(Support::from).collect();
                if held.is_empty() {
                    let foot = self.foot(*id, stretch.by);
                    held.extend(foot.map(|place| Support { at: None, place }));
                }
                if !held.is_empty() {
                    firm.insert(*id, held);
                }
            }
            let mut stays = firm.clone();
            let mut touched = Touched::default();
            let mut in_the_way = BTreeMap::new();
            loop {
                touched.ends.clear();
                touched.left.clear();
                let mut border = BTreeMap::new();
                for (id, held) in &stays {
                    let reaches = self.can_follow(*id, stretch);
                    match reaches.and_then(|()| self.border(*id, &chosen, &slid, held)) {
                        Ok(own) => {
                            touched.ends.insert(*id, Ends::only(own.end));
                            border.insert(*id, own);
                        }
                        Err(why) => {
                            let blocked = in_the_way.get(id).copied();
                            let blocked = blocked.filter(|_| !firm.contains_key(id));
                            let is_slanting = why == Left::Slants;
                            let why = blocked.filter(|_| is_slanting).unwrap_or(why);
                            touched.left.insert(*id, why);
                        }
                    }
                }
                let mut is_settled = true;
                for id in &near {
                    let mut held: Vec<Support> = Vec::new();
                    for link in self.links(*id) {
                        let Some(own) = border.get(&link.to) else {
                            if touched.left.contains_key(&link.to) {
                                held.push(link.into());
                            }
                            continue;
                        };
                        // A brace slides on a post that gets longer, unless something firm is in its way there.
                        let past = match self.slides(*id, link, own, stretch.by) {
                            Some(None) => {
                                slid.insert((*id, link.to));
                                continue;
                            }
                            Some(past) => past,
                            None => None,
                        };
                        // What is at the part of a tie that stays is held there.
                        let along = self.along(link.to, link.place);
                        let stays_there = along.is_some_and(|x| match own.end {
                            End::Start => x > own.middle,
                            End::End => x < own.middle,
                        });
                        if let Some(past) = past {
                            let why = Left::InTheWay { on: link.to, past };
                            in_the_way.entry(*id).or_insert(why);
                        }
                        if stays_there || past.is_some() {
                            held.push(link.into());
                        }
                    }
                    held.extend(firm.get(id).into_iter().flatten());
                    if held.len() > stays.get(id).map_or(0, Vec::len) {
                        stays.insert(*id, held);
                        is_settled = false;
                    }
                }
                if is_settled {
                    break;
                }
            }
            let follow = near.iter().filter(|id| !stays.contains_key(*id));
            let mut follow: Vec<ElementId> = follow.copied().collect();
            let with_them = |id: &ElementId| {
                let mut links = self.links(*id).iter();
                links.any(|link| under_rafters.contains(&link.to))
            };
            let with_them: Vec<ElementId> = follow.iter().copied().filter(with_them).collect();
            under_rafters.extend(with_them);
            let whole = chosen.iter().filter(|id| !untouched.contains(*id));
            touched.ends.extend(whole.map(|id| (*id, Ends::BOTH)));
            // Rafters with their feet on something that moves go as a whole, unless one has to turn.
            for pair in &self.pairs {
                let whole = match pair.feet(&touched.ends) {
                    Feet::Both => vec![pair.first.0, pair.second.0],
                    Feet::One(moving) if stretch.slope == Slope::Pitch => vec![moving],
                    _ => Vec::new(),
                };
                let new = |id: &ElementId| !chosen.contains(id) && !untouched.contains(id);
                follow.extend(whole.into_iter().filter(new));
            }
            let mut under = self.under_rafters(&chosen, stretch.by);
            under.retain(|id| !untouched.contains(id));
            under_rafters.extend(&under);
            follow.extend(under);
            if follow.is_empty() {
                touched.under_rafters = under_rafters;
                return touched;
            }
            chosen.extend(follow);
            slid.retain(|(id, _)| chosen.contains(id));
        }
    }

    /// The purlins that go with the rafters on them: all that are notched over one of these go as a whole, since what
    /// they stand on goes, and the purlin would lie across the way. Its posts get longer or slide on what they
    /// stand on, as under a ridge. What only holds the ridge has rules of its own.
    fn under_rafters(&self, chosen: &BTreeSet<ElementId>, by: DVec3) -> Vec<ElementId> {
        let foot = |rafter: ElementId| {
            let firm = |link: &&Link| {
                let joint = self.model.joint(link.joint);
                joint.is_some_and(|joint| !is_loose(joint))
            };
            let links = self.links(rafter).iter().filter(firm);
            links.min_by(|a, b| a.place.z.total_cmp(&b.place.z))
        };
        let goes = |purlin: ElementId, rafter: ElementId| {
            let foot = foot(rafter);
            let stands = foot.is_some_and(|foot| foot.to != purlin && chosen.contains(&foot.to));
            stands && chosen.contains(&rafter)
        };
        let carries = |id: &ElementId| {
            let seats = self.links(*id).iter().filter(|link| {
                let joint = self.model.joint(link.joint).map(|joint| &joint.params);
                matches!(joint, Some(JointParams::Birdsmouth(p)) if p.purlin == *id)
            });
            let mut rafters = seats.map(|link| link.to).peekable();
            rafters.peek().is_some() && rafters.all(|rafter| goes(*id, rafter))
        };
        let is_across = |id: &ElementId| {
            let along = self.model.element(*id).map(|element| element.frame.x());
            along.is_some_and(|along| by.reject_from(along).length() > ACROSS)
        };
        let at_ridge = |id: &ElementId| self.pairs.iter().any(|pair| pair.tops.contains(id));
        let others = self.elements().filter(|id| !chosen.contains(id));
        others
            .filter(|id| !at_ridge(id) && is_across(id) && carries(id))
            .collect()
    }

    /// The lower end of a post that is joined to nothing there. It stands on the ground, so it stays
    /// when all else goes up or down.
    fn foot(&self, id: ElementId, by: DVec3) -> Option<DVec3> {
        let beam = Beam::of(self.model.element(id)?)?;
        let up = beam.frame.x();
        let foot = if up.z > 0.0 { 0.0 } else { beam.length };
        let clear = beam.width().max(beam.height());
        let mut links = self.links(id).iter();
        let is_free = links.all(|link| {
            let along = beam.frame.point_to_local(link.place).x;
            (along - foot).abs() > clear
        });
        let stands = is_upright(up) && by.truncate().length() <= ACROSS;
        (stands && is_free).then(|| beam.frame.point_to_world(beam.centre(foot)))
    }

    pub fn along(&self, id: ElementId, place: DVec3) -> Option<f64> {
        Some(self.model.element(id)?.frame.point_to_local(place).x)
    }

    /// Whether a timber of which one end moves can get longer, or turn with its roof.
    fn can_follow(&self, id: ElementId, stretch: &Stretch) -> Result<(), Left> {
        let along = self.model.element(id).map(|element| element.frame.x());
        let along = along.ok_or(Left::Shape)?;
        let is_rafter = |pair: &Pair| pair.first.0 == id || pair.second.0 == id;
        if stretch.by.reject_from(along).length() <= ACROSS || self.pairs.iter().any(is_rafter) {
            Ok(())
        } else if !slants(along) {
            Err(Left::Across)
        } else if stretch.slope == Slope::Pitch {
            Err(Left::Slants)
        } else {
            Ok(())
        }
    }

    /// Whether a slanting timber goes along on one that gets longer along itself: it slides there, and the answer holds what
    /// is firm there and in its way. That is what its wood would run into, so a rail at another side of the post is not.
    /// `None` if it does not belong to the moving end: one that begins in the far half of a post is a strut that stays there.
    /// What else is joined to the post does not count for that, or two equal braces would go two ways.
    fn slides(
        &self,
        id: ElementId,
        link: &Link,
        border: &Border,
        by: DVec3,
    ) -> Option<Option<ElementId>> {
        let (own, on) = (self.model.element(id)?, self.model.element(link.to)?);
        let axis = on.frame.x();
        if !slants(own.frame.x()) || by.reject_from(axis).length() > ACROSS {
            return None;
        }
        let foot = self.along(link.to, link.place)?;
        if sign(border.end) * (foot - border.half) < 0.0 {
            return None;
        }
        let wood = |id: ElementId| {
            let part = self.model.part(id).ok()?;
            let own = &self.model.element(id)?.frame;
            Finished::of(&part, own, &Frame::WORLD)
        };
        let own = wood(id)?;
        let others = border.firm.iter().filter(|other| **other != id);
        let hits = others.filter_map(|other| Some((*other, own.runs_into(&wood(*other)?, by)?)));
        let first = hits.min_by(|a, b| a.1.total_cmp(&b.1));
        Some(first.map(|(other, _)| other))
    }

    /// The end of a timber that hangs on the chosen elements, and where its fixed part begins.
    fn border(
        &self,
        id: ElementId,
        chosen: &BTreeSet<ElementId>,
        slid: &BTreeSet<(ElementId, ElementId)>,
        firm: &[Support],
    ) -> Result<Border, Left> {
        let element = self.model.element(id).filter(|own| own.has_free_length());
        let length = element.and_then(Beam::of).ok_or(Left::Shape)?.length;
        let span = |places: &mut dyn Iterator<Item = DVec3>| {
            let along = places.filter_map(|place| self.along(id, place));
            along.fold((f64::MAX, f64::MIN), |(low, high), x| {
                (low.min(x), high.max(x))
            })
        };
        let moves = |link: &&Link| chosen.contains(&link.to) && !slid.contains(&(link.to, id));
        let moving = self.links(id).iter().filter(moves);
        let moving = span(&mut moving.map(|l| l.place));
        let holds: Vec<ElementId> = firm.iter().filter_map(|own| own.at).collect();
        let firm = span(&mut firm.iter().map(|own| own.place));
        if moving.0 > firm.1 {
            Ok(Border {
                end: End::End,
                middle: (moving.0 + firm.1) / 2.0,
                half: moving.0 / 2.0,
                firm: holds,
            })
        } else if moving.1 < firm.0 {
            Ok(Border {
                end: End::Start,
                middle: (moving.1 + firm.0) / 2.0,
                half: (moving.1 + length) / 2.0,
                firm: holds,
            })
        } else {
            Err(Left::Mixed)
        }
    }

    /// The link nearest to an end.
    pub fn outermost(
        &self,
        id: ElementId,
        end: End,
        counts: &dyn Fn(&Link) -> bool,
    ) -> Option<Link> {
        let frame = &self.model.element(id)?.frame;
        let out = |link: &Link| sign(end) * frame.point_to_local(link.place).x;
        let links = self.links(id).iter().filter(|link| counts(link));
        links.max_by(|a, b| out(a).total_cmp(&out(b))).copied()
    }

    /// The place that a slanting timber keeps its distance to in the half towards one end: the purlin it
    /// is notched over, or the ridge, or the outermost joint of those that count, or its end.
    pub fn support(
        &self,
        id: ElementId,
        end: End,
        counts: &dyn Fn(&Link) -> bool,
    ) -> Option<Support> {
        let beam = Beam::of(self.model.element(id)?)?;
        let is_here = |link: &Link| {
            let along = self.along(id, link.place).unwrap_or(0.0);
            (along > beam.length / 2.0) == (end == End::End)
        };
        let here = |link: &Link| counts(link) && is_here(link);
        let seat = self.outermost(id, end, &|link| here(link) && self.is_seat(link));
        let at = |link: Link| Support {
            at: Some(link.to),
            place: link.place,
        };
        let ridge = || {
            let mut pairs = self.pairs.iter();
            let pair = pairs.find(|p| p.first == (id, end) || p.second == (id, end))?;
            let place = pair.apex(self.model)?;
            Some(Support { at: None, place })
        };
        let found = seat.map(at).or_else(ridge);
        let found = found.or_else(|| self.outermost(id, end, &here).map(at));
        Some(found.unwrap_or_else(|| Support {
            at: None,
            place: beam.frame.point_to_world(beam.centre(beam.end_x(end))),
        }))
    }
}

/// A bolt, a bracket or a bore, which goes its own way.
fn is_loose(joint: &Joint) -> bool {
    matches!(
        joint.params,
        JointParams::Fastener(_) | JointParams::Bracket(_) | JointParams::Drilling(_)
    )
}

fn key(a: ElementId, b: ElementId) -> (ElementId, ElementId) {
    (a.min(b), a.max(b))
}

/// Whether a point lies in the box between two corners.
pub(super) fn inside(point: DVec3, a: DVec3, b: DVec3) -> bool {
    let (low, high) = (a.min(b).to_array(), a.max(b).to_array());
    let mut sides = point.to_array().into_iter().zip(low.into_iter().zip(high));
    sides.all(|(p, (low, high))| high - low <= SAME || (p >= low - SAME && p <= high + SAME))
}

/// The pairs a joint ties together. The guests of a notch are not tied to each other.
fn tied(joint: &Joint) -> Vec<(ElementId, ElementId)> {
    if let JointParams::Notch(p) = &joint.params {
        let pairs = p
            .hosts
            .iter()
            .flat_map(|a| p.guests.iter().map(|b| (*a, *b)));
        return pairs.collect();
    }
    joint.pairs()
}

/// Where a joint ties two elements together. For a birdsmouth it is the edge of the purlin.
fn place_between(model: &Model, joint: &Joint, a: ElementId, b: ElementId) -> Option<DVec3> {
    let found = match &joint.params {
        JointParams::Birdsmouth(p) => {
            let seat = birdsmouth_seat(model, p).ok();
            let rafter = model.element(p.rafter)?;
            seat.map(|seat| rafter.frame.point_to_world(seat.place))
        }
        JointParams::Fastener(p) => p.world_axes(model).map(|axes| axes.start),
        JointParams::Drilling(p) => Some(p.origin),
        other => joint_place(model, other),
    };
    found.or_else(|| {
        let (a, b) = (model.element(a)?, model.element(b)?);
        Some(Around::of(a).nearest(Around::of(b).middle))
    })
}
