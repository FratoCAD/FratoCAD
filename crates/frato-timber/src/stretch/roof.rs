//! Two rafters that meet at a ridge, and where they go when one side moves.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec3, Frame};

use super::frame::{Ends, Joined, Link, Support};
use super::shape::{is_level, moved_by, reaching, sign, slants, turned};
use super::{ACROSS, Left, SAME, Slope, Work};
use crate::element::{Element, ElementId};
use crate::error::Result;
use crate::geometry::Beam;
use crate::joint::{End, JointParams, RidgeCut};
use crate::model::Model;
use crate::solve::ridge_apex;

/// Rafters whose directions in plan have at least this share against each other face each other.
const FACING: f64 = 0.99;

/// Two rafters that meet at a ridge, each with its end there.
#[derive(Clone)]
pub(super) struct Pair {
    pub first: (ElementId, End),
    pub second: (ElementId, End),
    /// What lies along the ridge or stands under it and is joined to both.
    pub tops: Vec<ElementId>,
    /// The beams from one to the other.
    pub collars: Vec<ElementId>,
}

/// The feet of two rafters that move.
pub(super) enum Feet {
    None,
    /// Only the foot of this rafter moves.
    One(ElementId),
    Both,
}

/// How far the ridge of a pair went.
pub(super) struct Ridge<'a> {
    pub pair: &'a Pair,
    pub went: DVec3,
    /// Whether one of the rafters has another place against the other.
    pub is_bent: bool,
}

/// The end of a rafter at a timber along the ridge.
struct Head {
    rafter: (ElementId, End),
    /// Its direction in plan, to the ridge.
    towards: DVec3,
    place: DVec3,
    width: f64,
}

/// One of the two rafters: how far its foot goes, and what it keeps its distance to.
struct Rafter<'a> {
    at: (ElementId, End),
    element: &'a Element,
    by: DVec3,
    foot: Support,
    head: Support,
}

/// Where the two rafters of a pair go.
struct Plan {
    went: DVec3,
    /// Each with its new frame before it was made longer.
    rafters: [(ElementId, Frame, Element); 2],
    /// What the rafters keep their distance to.
    held: Vec<ElementId>,
}

/// The direction in plan of a timber, out of one of its ends.
fn in_plan(element: &Element, end: End) -> Option<DVec3> {
    let along = element.frame.x() * sign(end);
    along.with_z(0.0).try_normalize()
}

impl Pair {
    fn new(first: (ElementId, End), second: (ElementId, End)) -> Self {
        Self {
            first,
            second,
            tops: Vec::new(),
            collars: Vec::new(),
        }
    }

    /// The rafters that are cut against each other.
    pub fn with_a_cut(model: &Model) -> Vec<Self> {
        let joints = model.joints().filter(|joint| joint.enabled);
        let pairs = joints.filter_map(|joint| match &joint.params {
            JointParams::RidgeCut(RidgeCut::Pair {
                first,
                first_end,
                second,
                second_end,
                ..
            }) => Some(Self::new((*first, *first_end), (*second, *second_end))),
            _ => None,
        });
        pairs.collect()
    }

    /// Where their upper edges meet, or would if they went on.
    pub fn apex(&self, model: &Model) -> Option<DVec3> {
        self.meet(model.element(self.first.0)?, model.element(self.second.0)?)
    }

    fn meet(&self, first: &Element, second: &Element) -> Option<DVec3> {
        let (a, b) = (Beam::of(first)?, Beam::of(second)?);
        let (a, b) = ridge_apex((&a, self.first.1), (&b, self.second.1));
        Some((a + b) / 2.0)
    }

    /// Which of the two have their foot on something that moves.
    pub fn feet(&self, ends: &BTreeMap<ElementId, Ends>) -> Feet {
        let foot =
            |(id, ridge): (ElementId, End)| ends.get(&id).is_some_and(|e| e.at(ridge.opposite()));
        match (foot(self.first), foot(self.second)) {
            (true, false) => Feet::One(self.first.0),
            (false, true) => Feet::One(self.second.0),
            (true, true) => Feet::Both,
            (false, false) => Feet::None,
        }
    }

    fn is_between(&self, id: ElementId) -> bool {
        self.tops.contains(&id) || self.collars.contains(&id)
    }
}

impl Joined<'_> {
    /// Finds the rafters that meet at a timber without a cut between them, and what is joined to both
    /// rafters of each pair.
    pub(super) fn find_ridges(&mut self) {
        let mut taken: BTreeSet<ElementId> = self
            .pairs
            .iter()
            .flat_map(|p| [p.first.0, p.second.0])
            .collect();
        let mut pairs = std::mem::take(&mut self.pairs);
        for id in self.elements() {
            let Some(beam) = self.model.element(id).and_then(Beam::of) else {
                continue;
            };
            let along = beam.frame.x();
            if slants(along) {
                continue;
            }
            let mut heads: Vec<Head> = Vec::new();
            for link in self.links(id) {
                let is_known = heads.iter().any(|head| head.rafter.0 == link.to);
                if !is_known && !taken.contains(&link.to) {
                    heads.extend(self.head(link, along));
                }
            }
            while let Some(head) = heads.pop() {
                let clear = beam.width() + beam.height() + head.width;
                let facing = heads.iter().enumerate().filter_map(|(at, other)| {
                    let gap = other.place.distance(head.place);
                    let is_facing = other.towards.dot(head.towards) < -FACING;
                    (is_facing && gap <= clear + other.width).then_some((at, gap))
                });
                if let Some((at, _)) = facing.min_by(|a, b| a.1.total_cmp(&b.1)) {
                    let other = heads.swap_remove(at);
                    taken.extend([head.rafter.0, other.rafter.0]);
                    pairs.push(Pair::new(head.rafter, other.rafter));
                }
            }
        }
        for pair in &mut pairs {
            self.find_between(pair);
        }
        self.pairs = pairs;
    }

    /// A slanting timber whose upper end is at a timber across it.
    fn head(&self, link: &Link, across: DVec3) -> Option<Head> {
        let element = self.model.element(link.to)?;
        let along = element.frame.x();
        let is_beam = element.has_free_length();
        if !is_beam || !slants(along) {
            return None;
        }
        let end = if along.z > 0.0 { End::End } else { End::Start };
        let is_upper =
            (self.along(link.to, link.place)? > element.length() / 2.0) == (end == End::End);
        let towards = in_plan(element, end)?;
        let is_across = towards.dot(across).abs() < 1.0 - FACING;
        (is_upper && is_across).then(|| Head {
            rafter: (link.to, end),
            towards,
            place: link.place,
            width: Beam::of(element).map_or(0.0, |beam| beam.width()),
        })
    }

    fn find_between(&self, pair: &mut Pair) {
        let first = self.model.element(pair.first.0);
        let Some(towards) = first.and_then(|first| in_plan(first, pair.first.1)) else {
            return;
        };
        let of_second: BTreeSet<ElementId> =
            self.links(pair.second.0).iter().map(|l| l.to).collect();
        let of_first: BTreeSet<ElementId> = self.links(pair.first.0).iter().map(|l| l.to).collect();
        for id in of_first.intersection(&of_second) {
            let Some(element) = self.model.element(*id) else {
                continue;
            };
            let along = element.frame.x();
            if !element.has_free_length() || slants(along) {
                continue;
            }
            let share = towards.dot(along).abs();
            if share < 1.0 - FACING {
                pair.tops.push(*id);
            } else if share > FACING && is_level(along) {
                pair.collars.push(*id);
            }
        }
    }
}

impl<'a> Work<'a> {
    /// Moves and turns the rafters of the roofs of which one side moves, or only the ridge.
    pub(super) fn bend_roofs(&mut self) -> Result<Vec<Ridge<'a>>> {
        let joined = self.joined;
        let mut ridges = Vec::new();
        for pair in &joined.pairs {
            let rafters = [pair.first.0, pair.second.0];
            let is_free = |id: &ElementId| self.is_free(*id) && !self.settled.contains(id);
            let (mut went, mut is_bent) = (DVec3::ZERO, false);
            if rafters.iter().all(is_free) {
                match self.plan(pair) {
                    Ok(Some(plan)) => {
                        (went, is_bent) = (plan.went, true);
                        self.apply(pair, plan)?;
                    }
                    Ok(None) => {
                        if matches!(pair.feet(&self.ends), Feet::Both) {
                            went = self.stretch.by;
                            self.ends.extend(rafters.map(|id| (id, Ends::BOTH)));
                        }
                    }
                    Err(why) => {
                        for id in rafters {
                            if self.ends.remove(&id).is_some() {
                                self.left.insert(id, why);
                            }
                        }
                    }
                }
            }
            ridges.push(Ridge {
                pair,
                went,
                is_bent,
            });
        }
        Ok(ridges)
    }

    fn apply(&mut self, pair: &Pair, plan: Plan) -> Result<()> {
        let is_side = matches!(pair.feet(&self.ends), Feet::One(..));
        if is_side && plan.went.length() > SAME {
            self.done.ridges.push(plan.went);
        }
        for (id, frame, next) in plan.rafters {
            let Some(element) = self.before.element(id) else {
                continue;
            };
            let is_turned = frame.x().distance(element.frame.x()) > 1e-9;
            let is_moved = frame.origin().distance(element.frame.origin()) > SAME;
            if is_turned || is_moved {
                self.motions.insert(id, (element.frame, frame));
            }
            if is_turned {
                self.done.turned.push(id);
            } else {
                if is_moved {
                    self.done.moved.push(id);
                }
                if (next.length() - element.length()).abs() > SAME {
                    self.done.longer.push(id);
                }
            }
            self.put(id, next)?;
        }
        self.settled.extend(plan.held);
        for id in pair.tops.iter().chain(&pair.collars) {
            self.ends.remove(id);
            self.left.remove(id);
            self.settled.insert(*id);
        }
        Ok(())
    }

    /// Where the rafters go. `None` if they stay or both go as they are.
    fn plan(&self, pair: &Pair) -> std::result::Result<Option<Plan>, Left> {
        let (by, slope) = (self.stretch.by, self.stretch.slope);
        let at_ridge = |(id, end): (ElementId, End)| self.ends.get(&id).is_some_and(|e| e.at(end));
        let moving = match pair.feet(&self.ends) {
            Feet::One(id) => Some(id),
            // The ridge alone goes up or down.
            Feet::None if at_ridge(pair.first) && at_ridge(pair.second) => None,
            Feet::None | Feet::Both => return Ok(None),
        };
        if slope == Slope::Pitch && moving.is_none() {
            return Err(Left::Slants);
        }
        let first = self.rafter(pair, pair.first, moving)?;
        let second = self.rafter(pair, pair.second, moving)?;
        let apex = pair.meet(first.element, second.element);
        let apex = apex.ok_or(Left::Slants)?;
        let went = match slope {
            _ if moving.is_none() => by,
            Slope::Pitch | Slope::Ridge => DVec3::ZERO,
            Slope::Height => {
                // The ridge goes in the ratio of the two sides.
                let run = |rafter: &Rafter| (rafter.foot.place - apex).with_z(0.0).length();
                let (a, b) = (run(&first), run(&second));
                let resting = if first.by == DVec3::ZERO { a } else { b };
                let share = if a + b > ACROSS {
                    resting / (a + b)
                } else {
                    0.0
                };
                by.with_z(0.0) * share
            }
        };
        let place = |rafter: &Rafter| {
            let next = if slope == Slope::Pitch || rafter.by == went {
                moved_by(rafter.element, rafter.by).ok()
            } else {
                let foot = (rafter.foot.place, rafter.by);
                turned(rafter.element, foot, (rafter.head.place, went))
            };
            next.ok_or(Left::Slants)
        };
        let (a, b) = (place(&first)?, place(&second)?);
        let meets = pair.meet(&a, &b).ok_or(Left::Slants)?;
        let longer = |rafter: &Rafter, next: &Element| {
            let (id, end) = rafter.at;
            let longer = reaching(rafter.element, next, end, (apex, meets));
            let longer = longer.and_then(|longer| longer.validate().map(|()| longer));
            longer
                .map(|longer| (id, next.frame, longer))
                .map_err(|_| Left::Slants)
        };
        Ok(Some(Plan {
            went: if slope == Slope::Pitch {
                meets - apex
            } else {
                went
            },
            rafters: [longer(&first, &a)?, longer(&second, &b)?],
            held: [first, second].iter().filter_map(|r| r.foot.at).collect(),
        }))
    }

    /// One rafter of a pair, if the movement does not run out of its plane.
    fn rafter(
        &self,
        pair: &Pair,
        at: (ElementId, End),
        moving: Option<ElementId>,
    ) -> std::result::Result<Rafter<'a>, Left> {
        let (id, end) = at;
        let element = self.before.element(id).ok_or(Left::Slants)?;
        let towards = in_plan(element, end).ok_or(Left::Slants)?;
        if self.stretch.by.dot(towards.cross(DVec3::Z)).abs() > ACROSS {
            return Err(Left::Across);
        }
        let is_moving = moving == Some(id);
        let at_foot = |link: &Link| !pair.is_between(link.to) && self.goes_along(link) == is_moving;
        let at_top = |link: &Link| pair.tops.contains(&link.to);
        let foot = self.joined.support(id, end.opposite(), &at_foot);
        let head = self.joined.support(id, end, &at_top);
        Ok(Rafter {
            at,
            element,
            by: if is_moving {
                self.stretch.by
            } else {
                DVec3::ZERO
            },
            foot: foot.ok_or(Left::Slants)?,
            head: head.ok_or(Left::Slants)?,
        })
    }
}
