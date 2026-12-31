//! Where the joints between the elements of a roof lie. Both sides of a level ridge have them at the same places if
//! they can; where something is in the way on one side only, each finds its own. Specification:
//! `docs/specs/elements.md`, section 3.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::{DVec2, DVec3, Frame};
use frato_wall::{
    Cause, Cuts, Cutting, ElementLimits, Limits, Load, RaftersAtJoint, SHORTEST_ELEMENT,
};

use crate::division::{
    Divided, Division, ElementJoint, InWay, Joint, JointName, RoofElement, Room, Weights, elements,
    is_carried, is_rafter,
};
use crate::error::{Gap, Note, Obstacle, Result, WayOut};
use crate::faces::slope_of;
use crate::framing::{Around, Framing, OpeningPart, Row, Slope, What, frame_around};
use crate::layers::{Covering, cover};
use crate::openings::{Hole, OpeningKind, TOUCH, holes};
use crate::plan::{RoofPlan, Wall};
use crate::roof::Roof;
use crate::rules::{FramingRules, Section};
use crate::spread::{Spread, eaves_direction, groups, halves, spreads, straight_edges};

/// Places this near are the same, in millimetres.
const SAME_PLACE: f64 = 0.05;
/// An element is too large if it passes a limit by more than this share.
const ROUNDING: f64 = 1e-9;
/// A window is moved by whole steps of this, and limits are named in them.
const STEP: f64 = 10.0;
/// A window is not proposed to move further.
const FARTHEST: f64 = 1000.0;
/// So many places of windows are tried before a wider limit is proposed.
const MAX_MOVES: usize = 16;
/// So often a limit is raised until an element can stay.
const MAX_WIDER: usize = 4;
const KINDS: [RaftersAtJoint; 3] = [
    RaftersAtJoint::Own,
    RaftersAtJoint::Shared,
    RaftersAtJoint::Between,
];

fn corners(frame: Frame, length: f64, section: Section) -> impl Iterator<Item = DVec3> {
    let Section { width, height } = section;
    let sides = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
    let ends = [0.0, length].into_iter();
    ends.flat_map(move |x| sides.map(|(y, z)| frame.point_to_world(DVec3::new(x, y, z))))
}

/// Whether each side of a ridge may have joints of its own. A joint with a rafter at it puts that in or takes one
/// away, so where every rafter needs the one opposite only joints between two may differ.
pub fn sides_may_differ(rules: &FramingRules, division: &Division) -> bool {
    let own = division.joints.iter().filter_map(|joint| joint.rafters);
    let mut kinds = own.chain([division.rafters]);
    !rules.has_pairs() || kinds.all(|kind| kind == RaftersAtJoint::Between)
}

/// A roof in one piece, and what is in the way of joints.
struct Whole<'a> {
    roof: &'a Roof,
    rules: &'a FramingRules,
    framing: Framing,
    covering: Covering,
    holes: Vec<Hole>,
    /// A corner of the roof. Seen from there the numbers are exact, wherever the house stands.
    base: DVec2,
    spreads: Vec<Spread>,
    /// See [`Division::is_former`].
    is_former: bool,
}

/// Slopes that have their joints at the same places.
#[derive(Clone, Copy)]
struct Slopes<'a> {
    spread: &'a Spread,
    surfaces: &'a [usize],
    /// Those on one side of the ridge, while the others have joints of their own.
    alone: bool,
}

/// What is in the way from one place to another.
#[derive(Clone, Copy)]
struct Taken {
    from: f64,
    to: f64,
    what: Obstacle,
}

/// What decides where the joints of such slopes lie.
struct Way<'a> {
    slopes: Slopes<'a>,
    kinds: Vec<(RaftersAtJoint, Cutting)>,
    /// Of the kind that the roof has, with the limits and what weighs.
    usual: Cutting,
    /// Lines right beside openings and dormers, for that kind.
    beside: Vec<f64>,
    taken: Vec<Taken>,
}

/// A joint that has its place: that of somebody, or one that lies there on the other side of the ridge.
#[derive(Clone, Copy)]
struct Given {
    /// Its place in the list of joints by hand.
    joint: Option<usize>,
    at: f64,
    rafters: RaftersAtJoint,
}

/// How slopes are cut.
struct Found {
    given: Vec<Given>,
    cuts: Cuts,
    /// From where to where it is too large, and by which share.
    large: Vec<(f64, f64, f64)>,
}

impl Found {
    fn excess(&self) -> f64 {
        self.large.iter().map(|(.., share)| share).sum()
    }

    fn is_good(&self) -> bool {
        self.large.is_empty() && self.cuts.missed.is_empty()
    }

    /// Whether it keeps to the limits as well as another one, with no more joints.
    fn is_as_good_as(&self, other: &Self) -> bool {
        self.excess() <= other.excess() + ROUNDING
            && self.cuts.cuts.len() <= other.cuts.cuts.len()
            && self.cuts.missed.len() <= other.cuts.missed.len()
    }

    /// Whether nobody put a joint there, but the limits or the other side did.
    fn is_by_limit(&self, cause: Cause) -> bool {
        match cause {
            Cause::Limit(_) => true,
            Cause::Hand(id) => {
                let own = usize::try_from(id).ok().and_then(|id| self.given.get(id));
                own.is_some_and(|own| own.joint.is_none())
            }
        }
    }

    fn has(&self, at: f64) -> bool {
        let mut cuts = self.cuts.cuts.iter();
        cuts.any(|cut| (cut.at - at).abs() < SAME_PLACE)
    }
}

/// From where to where elements are too large with these joints, and by which share.
fn too_large(cutting: &Cutting, cuts: &Cuts) -> Vec<(f64, f64, f64)> {
    let Cutting {
        ends,
        limits,
        loads,
        beside,
        ..
    } = cutting;
    let starts = std::iter::once(ends.0).chain(cuts.cuts.iter().map(|cut| cut.at));
    let stops = cuts.cuts.iter().map(|cut| cut.at);
    let stops = stops.chain([ends.1]);
    let last = cuts.cuts.len();
    let share = |value: f64, most: f64| if most > 0.0 { value / most } else { 0.0 };
    let all = starts.zip(stops).enumerate().filter_map(|(index, ends)| {
        let (from, to) = ends;
        let joints = usize::from(index > 0) + usize::from(index < last);
        let weights = loads.iter().map(|loads| {
            let own = loads.iter().map(|load| {
                let part = (to.min(load.to) - from.max(load.from)).max(0.0);
                load.weight * (part / (load.to - load.from).max(SAME_PLACE)).min(1.0)
            });
            own.sum::<f64>()
        });
        let weight = weights.fold(0.0, f64::max) + beside * joints as f64;
        let used = share(to - from, limits.longest).max(share(weight, limits.heaviest));
        (used > 1.0 + ROUNDING).then_some((from, to, used - 1.0))
    });
    all.collect()
}

impl Way<'_> {
    fn cutting(&self, rafters: RaftersAtJoint) -> &Cutting {
        let mut kinds = self.kinds.iter();
        kinds
            .find_map(|(kind, cutting)| (*kind == rafters).then_some(cutting))
            .unwrap_or(&self.usual)
    }

    /// Whether a joint has room there, if there were no other one.
    fn is_free(&self, rafters: RaftersAtJoint, at: f64) -> bool {
        let own = Cutting {
            lines: vec![at],
            loads: Vec::new(),
            ..self.cutting(rafters).clone()
        };
        !own.free_lines().is_empty()
    }

    /// Where one more joint would have room.
    fn free(&self) -> Vec<f64> {
        let mut free = self.usual.free_lines();
        free.extend(&self.beside);
        free.sort_by(f64::total_cmp);
        free
    }

    /// The joints for the limits beside those that are given. Lines beside an opening serve only where those of the
    /// rafters leave an element too large.
    fn cut(&self, given: Vec<Given>, has_beside: bool) -> Found {
        let mut usual = self.usual.clone();
        loop {
            let own = (0..).zip(&given);
            let own = own.map(|(id, joint)| (id, joint.at, self.cutting(joint.rafters)));
            let cuts = usual.joints_each(own.collect());
            let large = too_large(&usual, &cuts);
            let more = self.beside.iter().copied().filter(|line| {
                let mut large = large.iter();
                let is_new = |own: &f64| (own - line).abs() >= SAME_PLACE;
                large.any(|(from, to, _)| (from..to).contains(&line))
                    && usual.lines.iter().all(is_new)
            });
            let more: Vec<f64> = more.filter(|_| has_beside && !cuts.are_too_many).collect();
            if more.is_empty() {
                return Found { given, cuts, large };
            }
            usual.lines.extend(more);
            usual.lines.sort_by(f64::total_cmp);
        }
    }

    /// The joints of the other side as far as they do not make this one worse than it is by itself.
    fn cut_like(&self, places: &BTreeSet<Spot>, own: Found, usual: RaftersAtJoint) -> Found {
        let wanted = places.iter().map(|place| place.0);
        let wanted = wanted.filter(|at| !own.has(*at) && self.is_free(usual, *at));
        let wanted: Vec<Given> = wanted
            .map(|at| Given {
                joint: None,
                at,
                rafters: usual,
            })
            .collect();
        let with = |more: &[Given]| {
            let given = own.given.iter().chain(more).copied();
            Some(self.cut(given.collect(), true)).filter(|found| found.is_as_good_as(&own))
        };
        if wanted.is_empty() {
            return own;
        }
        // Those of its own that are at such places stay there while others move.
        let stays = own.cuts.cuts.iter().filter(|cut| {
            let is_limit = matches!(cut.cause, Cause::Limit(_));
            is_limit && places.iter().any(|at| (at.0 - cut.at).abs() < SAME_PLACE)
        });
        let mut kept: Vec<Given> = stays
            .map(|cut| Given {
                joint: None,
                at: cut.at,
                rafters: usual,
            })
            .collect();
        let all: Vec<Given> = kept.iter().chain(&wanted).copied().collect();
        if let Some(found) = with(&all) {
            return found;
        }
        let mut best = None;
        for one in wanted {
            kept.push(one);
            match with(&kept) {
                Some(found) => best = Some(found),
                None => drop(kept.pop()),
            }
        }
        best.unwrap_or(own)
    }
}

/// A place along the eaves that can be put in order.
#[derive(Clone, Copy, PartialEq)]
struct Spot(f64);

impl Eq for Spot {}

impl PartialOrd for Spot {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Spot {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl<'a> Whole<'a> {
    fn of(roof: &'a Roof, rules: &'a FramingRules, around: &Around) -> Result<Self> {
        let corner = roof.edges.iter().flatten().next().copied();
        let base = corner.unwrap_or_default();
        let alone = Around {
            joints: None,
            ..*around
        };
        Ok(Self {
            roof,
            rules,
            framing: frame_around(roof, rules, &alone)?,
            covering: Covering::default(),
            holes: holes(roof, rules, around.openings, around.dormers)?,
            base,
            spreads: spreads(&roof.moved(-base.extend(0.0)), rules, &[], None)?,
            is_former: false,
        })
    }

    /// Lays its layers.
    fn lay(&mut self, plan: &RoofPlan, around: &Around, weights: &Weights) -> Result<()> {
        let alone = Around {
            joints: None,
            ..*around
        };
        let (roof, rules, framing) = (self.roof, self.rules, &self.framing);
        self.covering = cover(roof, plan, framing, rules, weights.layers, &alone)?;
        Ok(())
    }

    fn along(&self, spread: &Spread, point: DVec2) -> f64 {
        spread.dir.dot(point - self.base)
    }

    fn reach(&self, spread: &Spread, points: impl Iterator<Item = DVec3>) -> (f64, f64) {
        points
            .map(|point| self.along(spread, point.truncate()))
            .fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            })
    }

    fn wall(&self, side: usize) -> Option<&Wall> {
        self.roof.walls.iter().find(|wall| wall.side == side)
    }

    fn sides_of(&self, slopes: Slopes) -> BTreeSet<usize> {
        let own = slopes.surfaces.iter();
        let own = own.filter_map(|index| self.roof.surfaces.get(*index));
        own.flat_map(|surface| surface.sides.iter().copied())
            .collect()
    }

    /// The side by which slopes are named, and where that begins.
    fn first_side(&self, slopes: Slopes) -> Option<(&Wall, f64)> {
        let mut own = slopes.surfaces.iter();
        let side = own.find_map(|index| self.roof.surfaces.get(*index)?.sides.first())?;
        let wall = self.wall(*side)?;
        Some((wall, self.along(slopes.spread, wall.from)))
    }

    /// All slopes at a ridge, or those of a side without the ones across.
    fn slopes_at<'s>(&self, spread: &'s Spread, side: usize, both: bool) -> Slopes<'s> {
        let all = Slopes {
            spread,
            surfaces: &spread.surfaces,
            alone: false,
        };
        let mut halves = spread.halves.iter().map(|surfaces| Slopes {
            surfaces,
            alone: true,
            ..all
        });
        let own = halves.find(|own| !both && self.sides_of(*own).contains(&side));
        own.unwrap_or(all)
    }

    fn ends(&self, slopes: Slopes) -> (f64, f64) {
        if !slopes.alone {
            return slopes.spread.ends;
        }
        let own = slopes.surfaces.iter();
        let own = own.filter_map(|index| self.roof.surfaces.get(*index));
        self.reach(
            slopes.spread,
            own.flat_map(|surface| surface.polygon.iter().copied()),
        )
    }

    /// Where no joint may lie, as [`Cutting::taken`]: at openings and dormers with the timbers beside them, at
    /// verges and walls, and at the end of a hipped ridge.
    fn taken(&self, slopes: Slopes, rafters: RaftersAtJoint) -> Vec<Taken> {
        let spread = slopes.spread;
        let width = self.rules.rafter.width;
        let edges = slopes.surfaces.iter().flat_map(|surface| {
            let edges = straight_edges(self.roof, *surface, spread.dir).into_iter();
            edges.map(|(at, ..)| at - spread.dir.dot(self.base))
        });
        let edges: Vec<f64> = edges.collect();
        let mut holes = self.holes.iter();
        let has_openings = holes.any(|own| slopes.surfaces.contains(&own.surface));
        let is_between = rafters == RaftersAtJoint::Between;
        // By the timbers as they stand, and not as the grid has them.
        let by_timbers = has_openings && !self.is_former;
        let places = spread.places.iter().filter_map(|place| {
            let is_at_edge = || edges.iter().any(|edge| (edge - place.at).abs() < width);
            let what = match place.row {
                Row::Verge(_) if !slopes.alone || is_at_edge() => Obstacle::Verge,
                Row::Fixed(_) => Obstacle::Fixed,
                _ if is_between && !by_timbers => Obstacle::Rafter,
                _ => return None,
            };
            Some(Taken {
                from: place.at - width / 2.0,
                to: place.at + width / 2.0,
                what,
            })
        });
        let mut taken: Vec<Taken> = places.collect();
        let side = |surface: usize| {
            let surface = self.roof.surfaces.get(surface);
            surface.and_then(|own| own.sides.first().copied())
        };
        let members = self.framing.members.iter();
        let members = members.filter(|own| slopes.surfaces.contains(&own.surface));
        if is_between && by_timbers {
            // Beside a dormer they are not where the grid has them.
            let own = members.clone().filter(|own| is_rafter(own));
            taken.extend(own.map(|own| {
                let (from, to) = self.reach(spread, corners(own.frame, own.length, own.section));
                let what = Obstacle::Rafter;
                Taken { from, to, what }
            }));
        }
        taken.extend(members.filter_map(|own| {
            let What::Opening(gap, part) = own.key.what else {
                return None;
            };
            // Headers end at the rafters beside the opening. With a rafter for each element the last one of the element
            // is such a one.
            let is_edge = rafters == RaftersAtJoint::Own && !self.is_former;
            let beside = match part {
                OpeningPart::Rafter(_) => return None,
                OpeningPart::HeaderBelow
                | OpeningPart::HeaderAbove
                | OpeningPart::SecondBelow
                | OpeningPart::SecondAbove
                    if !is_edge =>
                {
                    width
                }
                _ => 0.0,
            };
            let (low, high) = self.reach(spread, corners(own.frame, own.length, own.section));
            let side = side(own.surface)?;
            Some(Taken {
                from: low - beside,
                to: high + beside,
                what: Obstacle::Gap { gap, side },
            })
        }));
        // What is on the cheeks of a dormer may reach further than the timbers under them, and its roof further still.
        for hole in &self.holes {
            let Some((dormer, _)) = &hole.dormer else {
                continue;
            };
            let surface = self.roof.surfaces.get(hole.surface);
            if let Some(surface) = surface.filter(|_| slopes.surfaces.contains(&hole.surface)) {
                let more = dormer.reach_with_layers(self.rules) - dormer.reach(self.rules, 0.0);
                let more = if self.is_former { more } else { more + TOUCH };
                let eaves = eaves_direction(surface);
                let ends = [hole.room.0 - more, hole.room.1 + more];
                let ends = ends.map(|at| (eaves * at).extend(0.0));
                let (from, to) = self.reach(spread, ends.into_iter());
                let side = side(hole.surface).unwrap_or_default();
                let what = Obstacle::Gap { gap: hole.id, side };
                taken.push(Taken { from, to, what });
            }
        }
        taken
    }

    /// Where joints of one kind may lie on slopes that belong together.
    fn cutting(&self, slopes: Slopes, rafters: RaftersAtJoint) -> Cutting {
        let places = &slopes.spread.places;
        let width = self.rules.rafter.width;
        let nexts = places.iter().skip(1);
        let (lines, half) = match rafters {
            RaftersAtJoint::Between => {
                let pairs = places.iter().zip(nexts);
                let lines = pairs.map(|(a, b)| f64::midpoint(a.at, b.at));
                (lines.collect(), 0.0)
            }
            RaftersAtJoint::Own | RaftersAtJoint::Shared => {
                let is_own = rafters == RaftersAtJoint::Own;
                let lines = places.iter().map(|place| place.at);
                (lines.collect(), if is_own { width } else { width / 2.0 })
            }
        };
        let taken = self.taken(slopes, rafters).into_iter();
        Cutting {
            ends: self.ends(slopes),
            lines,
            half,
            taken: taken.map(|own| (own.from, own.to)).collect(),
            ..Cutting::default()
        }
    }

    /// The places right beside openings and dormers where a joint has room.
    fn beside(&self, slopes: Slopes, cutting: &Cutting, rafters: RaftersAtJoint) -> Vec<f64> {
        let width = self.rules.rafter.width;
        let members = self.framing.members.iter();
        let own = members.filter(|own| is_rafter(own) && slopes.surfaces.contains(&own.surface));
        let own = own.map(|own| {
            let all = corners(own.frame, own.length, own.section);
            let (low, high) = self.reach(slopes.spread, all);
            f64::midpoint(low, high)
        });
        let own: Vec<f64> = own.collect();
        let lines = openings_in(&self.taken(slopes, rafters));
        let lines = lines.into_iter().flat_map(|(_, from, to)| {
            if rafters != RaftersAtJoint::Between {
                return [Some(from - cutting.half), Some(to + cutting.half)];
            }
            // In the middle between what is there and the next rafter.
            let before = own.iter().map(|at| at + width / 2.0);
            let before = before.filter(|at| *at < from).reduce(f64::max);
            let after = own.iter().map(|at| at - width / 2.0);
            let after = after.filter(|at| *at > to).reduce(f64::min);
            [
                before.map(|at| f64::midpoint(at, from)),
                after.map(|at| f64::midpoint(at, to)),
            ]
        });
        let mut lines: Vec<f64> = lines.flatten().collect();
        lines.sort_by(f64::total_cmp);
        lines.dedup_by(|a, b| (*a - *b).abs() < SAME_PLACE);
        let own = Cutting {
            lines,
            loads: Vec::new(),
            ..cutting.clone()
        };
        own.free_lines()
    }

    fn way<'s>(
        &self,
        slopes: Slopes<'s>,
        division: &Division,
        (limits, weights): (Limits, &Weights),
    ) -> Way<'s> {
        let kinds = KINDS.map(|kind| (kind, self.cutting(slopes, kind)));
        let usual = kinds.iter().find(|(kind, _)| *kind == division.rafters);
        let usual = usual.map(|(_, cutting)| cutting.clone());
        // Half of the rafter that one of those at the joint takes the place of counts already.
        let beside = match division.rafters {
            RaftersAtJoint::Between => 0.0,
            RaftersAtJoint::Own | RaftersAtJoint::Shared => {
                self.heaviest_rafter(slopes, weights) / 2.0
            }
        };
        let usual = Cutting {
            limits,
            is_full: division.limits.is_some_and(|limits| limits.is_full),
            loads: self.loads(slopes, weights),
            beside,
            ..usual.unwrap_or_default()
        };
        Way {
            beside: self.beside(slopes, &usual, division.rafters),
            taken: self.taken(slopes, division.rafters),
            kinds: kinds.into(),
            slopes,
            usual,
        }
    }

    /// The parts of every slope by where they lie along the eaves.
    fn loads(&self, slopes: Slopes, weights: &Weights) -> Vec<Vec<Load>> {
        let spread = slopes.spread;
        let mut loads: BTreeMap<Slope, Vec<Load>> = BTreeMap::new();
        let own = slopes.surfaces.iter();
        for surface in own.filter_map(|index| self.roof.surfaces.get(*index)) {
            loads.entry(slope_of(surface)).or_default();
        }
        let mut put = |slope: Slope, (from, to): (f64, f64), weight: f64| {
            if let Some(own) = loads.get_mut(&slope) {
                own.push(Load { from, to, weight });
            }
        };
        for own in self.framing.members.iter().filter(|own| is_carried(own)) {
            if let Some(surface) = self.roof.surfaces.get(own.surface) {
                let reach = self.reach(spread, corners(own.frame, own.length, own.section));
                put(slope_of(surface), reach, weights.member(own));
            }
        }
        for own in &self.covering.sheets {
            if let Some(slope) = own.on.slope() {
                let points = own.outline.outer().iter();
                let points = points.map(|point| own.frame.point_to_world(point.extend(0.0)));
                put(slope, self.reach(spread, points), weights.sheet(own));
            }
        }
        for own in &self.covering.battens {
            if let Some(slope) = own.on.slope() {
                let reach = self.reach(spread, corners(own.frame, own.length, own.section));
                put(slope, reach, weights.batten(own));
            }
        }
        loads.into_values().collect()
    }

    /// What one more rafter weighs, as each side of a joint has one.
    fn heaviest_rafter(&self, slopes: Slopes, weights: &Weights) -> f64 {
        let members = self.framing.members.iter();
        let own = members.filter(|own| is_rafter(own) && slopes.surfaces.contains(&own.surface));
        own.map(|own| weights.member(own)).fold(0.0, f64::max)
    }

    /// What is in the way of a joint of this kind at a place.
    fn at_place(&self, slopes: Slopes, rafters: RaftersAtJoint, at: f64) -> Vec<Obstacle> {
        let half = self.cutting(slopes, rafters).half;
        let taken = self.taken(slopes, rafters).into_iter();
        let taken = taken
            .filter(|own| at - half < own.to - SAME_PLACE && at + half > own.from + SAME_PLACE);
        let mut all: BTreeSet<Obstacle> = taken.map(|own| own.what).collect();
        let (low, high) = self.ends(slopes);
        if at < low + SHORTEST_ELEMENT || at > high - SHORTEST_ELEMENT {
            all.insert(Obstacle::End);
        }
        // It stands at the opening because of that.
        if all.iter().any(|own| matches!(own, Obstacle::Gap { .. })) {
            all.remove(&Obstacle::Rafter);
        }
        all.into_iter().collect()
    }
}

/// From where to where each opening and dormer reaches.
fn openings_in(taken: &[Taken]) -> Vec<(Obstacle, f64, f64)> {
    let mut all: BTreeMap<Obstacle, (f64, f64)> = BTreeMap::new();
    for own in taken {
        if let Obstacle::Gap { .. } = own.what {
            let ends = all.entry(own.what).or_insert((own.from, own.to));
            *ends = (ends.0.min(own.from), ends.1.max(own.to));
        }
    }
    let all = all.into_iter();
    all.map(|(what, (from, to))| (what, from, to)).collect()
}

/// Each half by itself, with as many joints as can be at the same places as those of the others.
fn alike(ways: &[Way], alone: Vec<Vec<Given>>, usual: RaftersAtJoint) -> Vec<Found> {
    let places = |found: &Found| -> Vec<Spot> {
        let cuts = found.cuts.cuts.iter();
        let own = cuts.filter(|cut| found.is_by_limit(cut.cause));
        own.map(|cut| Spot(cut.at)).collect()
    };
    let from = |first: usize| -> Vec<Found> {
        let mut known: BTreeSet<Spot> = BTreeSet::new();
        let mut all: Vec<(usize, Found)> = Vec::new();
        let others = (0..ways.len()).filter(|index| *index != first);
        for index in std::iter::once(first).chain(others) {
            let (Some(way), Some(given)) = (ways.get(index), alone.get(index)) else {
                continue;
            };
            let found = way.cut_like(&known, way.cut(given.clone(), true), usual);
            known.extend(places(&found));
            all.push((index, found));
        }
        all.sort_by_key(|(index, _)| *index);
        all.into_iter().map(|(_, found)| found).collect()
    };
    let common = |all: &[Found]| {
        let cuts = all.iter().enumerate().map(|(index, own)| {
            let others = || all.iter().skip(index + 1);
            let cuts = own.cuts.cuts.iter();
            cuts.filter(|cut| others().any(|other| other.has(cut.at)))
                .count()
        });
        cuts.sum::<usize>()
    };
    let first = from(0);
    // Whoever begins gives the places. More than two sides at one ridge are rare, and need not be tried all.
    if ways.len() != 2 {
        return first;
    }
    let second = from(1);
    if common(&second) > common(&first) {
        second
    } else {
        first
    }
}

/// Finds the joints between the elements of a roof.
pub fn divide(
    roof: &Roof,
    plan: &RoofPlan,
    rules: &FramingRules,
    around: &Around,
    division: &Division,
    weights: &Weights,
) -> Result<Divided> {
    division.check()?;
    let mut whole = Whole::of(roof, rules, around)?;
    whole.is_former = division.is_former;
    if division.limits.is_some_and(|own| own.heaviest > 0.0) {
        whole.lay(plan, around, weights)?;
    }
    joints_of(&whole, division, weights)
}

/// The same of a roof that lies there already, with its layers if elements may only be so heavy.
fn joints_of(whole: &Whole, division: &Division, weights: &Weights) -> Result<Divided> {
    division.check()?;
    let (roof, rules) = (whole.roof, whole.rules);
    let limits = division
        .limits
        .map_or_else(Limits::default, |limits| Limits {
            longest: limits.widest,
            heaviest: limits.heaviest,
            lap: 0.0,
        });
    let may_differ = sides_may_differ(rules, division);
    let mut by_hand: Vec<&ElementJoint> = division.joints.iter().collect();
    by_hand.sort_by_key(|joint| joint.id);
    let mut out = Divided::default();
    for spread in &whole.spreads {
        let given = by_hand.iter().enumerate();
        let given = given.filter(|(_, own)| spread.has_side(roof, own.side));
        let given = given.map(|(index, joint)| Given {
            joint: Some(index),
            at: whole.along(spread, joint.at),
            rafters: joint.rafters.unwrap_or(division.rafters),
        });
        let given: Vec<Given> = given.collect();
        let joint = |own: &Given| own.joint.and_then(|index| by_hand.get(index).copied());
        let is_alone = |own: &Given| joint(own).is_some_and(|joint| joint.alone);
        let all = whole.slopes_at(spread, usize::MAX, true);
        let way = whole.way(all, division, (limits, weights));
        let is_open = !openings_in(&way.taken).is_empty();
        let found = way.cut(given.clone(), false);

        let wants_alone = given.iter().any(is_alone);
        let is_done = !(wants_alone && may_differ) && (found.is_good() || !is_open);
        let is_done = is_done || division.is_former;
        if is_done || !may_differ || spread.halves.len() < 2 {
            let found = if is_done { found } else { way.cut(given, true) };
            whole.put_out(&way, &found, (division, &by_hand), &mut out);
            if spread.halves.len() > 1 {
                let both = found.given.iter().filter_map(joint).filter(|own| own.alone);
                let both = both.map(|own| Note::JointOnBothSides { joint: own.id });
                out.notes.extend(both);
            }
            continue;
        }

        let ways = spread.halves.iter().map(|surfaces| {
            let slopes = Slopes {
                spread,
                surfaces,
                alone: true,
            };
            whole.way(slopes, division, (limits, weights))
        });
        let ways: Vec<Way> = ways.collect();
        let mut lacking: BTreeMap<usize, BTreeSet<Obstacle>> = BTreeMap::new();
        let own = ways.iter().map(|way| {
            let sides = whole.sides_of(way.slopes);
            let is_home = |own: &Given| joint(own).is_some_and(|joint| sides.contains(&joint.side));
            let (mut here, others): (Vec<Given>, Vec<Given>) =
                given.iter().partition(|own| is_home(own));
            // One of the other side goes where it is or not at all, and none of this side gives way to it.
            let missed = |own: &[Given]| way.cut(own.to_vec(), false).cuts.missed;
            let usual = missed(&here);
            for own in others.into_iter().filter(|own| !is_alone(own)) {
                here.push(own);
                if !way.is_free(own.rafters, own.at) || missed(&here) != usual {
                    here.pop();
                }
            }
            let is_here = |own: &&Given| here.iter().any(|other| other.joint == own.joint);
            for own in given.iter().filter(|own| !is_alone(own) && !is_here(own)) {
                let mut in_way = whole.at_place(way.slopes, own.rafters, own.at);
                in_way.retain(|own| *own != Obstacle::End);
                if in_way.is_empty() && way.is_free(own.rafters, own.at) {
                    in_way.push(Obstacle::Joint);
                }
                if let Some(index) = own.joint {
                    lacking.entry(index).or_default().extend(in_way);
                }
            }
            here
        });
        let own: Vec<Vec<Given>> = own.collect();
        for (way, found) in ways.iter().zip(alike(&ways, own, division.rafters)) {
            whole.put_out(way, &found, (division, &by_hand), &mut out);
        }
        for (index, in_way) in lacking {
            if let Some(joint) = by_hand.get(index).filter(|_| !in_way.is_empty()) {
                out.notes.push(Note::JointOnOneSide {
                    joint: joint.id,
                    side: joint.side,
                    in_way: in_way.into_iter().collect(),
                });
            }
        }
    }
    // A side that has no surface any more.
    let is_known = |side: usize| whole.spreads.iter().any(|own| own.has_side(roof, side));
    for joint in division.joints.iter().filter(|own| !is_known(own.side)) {
        if let Some(wall) = whole.wall(joint.side) {
            out.notes.push(Note::JointMoved {
                joint: joint.id,
                side: joint.side,
                from: wall.dir.dot(joint.at - wall.from),
                to: None,
            });
        }
    }
    Ok(out)
}

impl Whole<'_> {
    /// Writes down what was found for some slopes.
    fn put_out(
        &self,
        way: &Way,
        found: &Found,
        (division, by_hand): (&Division, &[&ElementJoint]),
        out: &mut Divided,
    ) {
        let slopes = way.slopes;
        let Some((first, start)) = self.first_side(slopes) else {
            return;
        };
        let (alone, dir) = (slopes.alone, slopes.spread.dir);
        let point = |at: f64| first.from + dir * (at - start);
        out.too_many
            .extend(found.cuts.are_too_many.then_some((first.side, alone)));
        out.free.extend(way.free().into_iter().map(|at| Room {
            side: first.side,
            alone,
            at: point(at),
        }));
        out.in_way
            .extend(openings_in(&way.taken).into_iter().map(|own| InWay {
                side: first.side,
                alone,
                what: own.0,
                ends: [point(own.1), point(own.2)],
            }));
        let sides = self.sides_of(slopes);
        let joint = |id: u32| {
            let own = usize::try_from(id)
                .ok()
                .and_then(|id| found.given.get(id))?;
            by_hand.get(own.joint?).copied()
        };
        let mut numbers = 1..;
        for cut in &found.cuts.cuts {
            let hand = match cut.cause {
                Cause::Hand(id) => joint(id),
                Cause::Limit(_) => None,
            };
            let (name, rafters) = match hand {
                Some(own) => (JointName::Hand(own.id), own.rafters),
                None => (JointName::Limit(numbers.next().unwrap_or(u32::MAX)), None),
            };
            let side = hand.map(|own| own.side).filter(|own| sides.contains(own));
            let Some(wall) = self.wall(side.unwrap_or(first.side)) else {
                continue;
            };
            out.joints.push(Joint {
                name,
                side: wall.side,
                alone,
                at: wall.from + dir * (cut.at - self.along(slopes.spread, wall.from)),
                rafters: rafters.unwrap_or(division.rafters),
            });
        }
        for missed in &found.cuts.missed {
            let Some(own) = joint(missed.joint) else {
                continue;
            };
            let Some(wall) = self.wall(own.side) else {
                continue;
            };
            let sign = dir.dot(wall.dir).signum();
            let start = self.along(slopes.spread, wall.from);
            out.notes.push(Note::JointMoved {
                joint: own.id,
                side: wall.side,
                from: (missed.from - start) * sign,
                to: missed.to.map(|to| (to - start) * sign),
            });
        }
    }
}

/// Where a joint is to lie.
#[derive(Debug, Clone, Copy)]
pub struct Wanted {
    pub side: usize,
    pub rafters: RaftersAtJoint,
    /// It lies on the other side of the ridge too.
    pub both: bool,
}

/// Where a joint has room on the slope of a side, from the left end of that as seen from outside: at the rafters
/// or between them and beside openings, or just at `place`.
pub fn free_places(
    roof: &Roof,
    rules: &FramingRules,
    around: &Around,
    wanted: Wanted,
    place: Option<f64>,
) -> Result<Vec<f64>> {
    let whole = Whole::of(roof, rules, around)?;
    let Some((slopes, start, sign)) = whole.side(wanted) else {
        return Ok(Vec::new());
    };
    let mut cutting = whole.cutting(slopes, wanted.rafters);
    match place {
        Some(place) => cutting.lines = vec![start + place * sign],
        None => {
            let beside = whole.beside(slopes, &cutting, wanted.rafters);
            cutting.lines.extend(beside);
        }
    }
    let free = cutting.free_lines().into_iter();
    let mut free: Vec<f64> = free.map(|at| (at - start) * sign).collect();
    free.sort_by(f64::total_cmp);
    Ok(free)
}

/// What is in the way of a joint at a place on the slope of a side, measured as [`free_places`] does.
pub fn in_the_way(
    roof: &Roof,
    rules: &FramingRules,
    around: &Around,
    wanted: Wanted,
    place: f64,
) -> Result<Vec<Obstacle>> {
    let whole = Whole::of(roof, rules, around)?;
    let own = whole.side(wanted);
    Ok(own.map_or_else(Vec::new, |(slopes, start, sign)| {
        whole.at_place(slopes, wanted.rafters, start + place * sign)
    }))
}

impl Whole<'_> {
    /// The slopes that a joint parts, where the left end of its side is, and whether places grow from there.
    fn side(&self, wanted: Wanted) -> Option<(Slopes<'_>, f64, f64)> {
        let mut spreads = self.spreads.iter();
        let spread = spreads.find(|spread| spread.has_side(self.roof, wanted.side))?;
        let wall = self.wall(wanted.side)?;
        let sign = spread.dir.dot(wall.dir).signum();
        let slopes = self.slopes_at(spread, wanted.side, wanted.both);
        Some((slopes, self.along(spread, wall.from), sign))
    }
}

/// The sides whose slopes have their joints at the same places as that of `side`, with this one: those on both sides of
/// the ridge, or on that of `side` alone. None if no surface rises from it.
pub fn sides_alike(roof: &Roof, side: usize, both: bool) -> BTreeSet<usize> {
    let sides = |group: Vec<usize>| -> BTreeSet<usize> {
        let own = group.iter().filter_map(|index| roof.surfaces.get(*index));
        own.flat_map(|surface| surface.sides.iter().copied())
            .collect()
    };
    let all = groups(roof).into_iter().flat_map(|group| {
        if both {
            vec![group]
        } else {
            halves(roof, &group)
        }
    });
    let mut all = all.map(sides);
    all.find(|own| own.contains(&side)).unwrap_or_default()
}

/// What makes an element small enough that is too large and has no room for a joint: a window that moves by as little as
/// can be, or else limits that let it stay. The joints are found by those of `division`, and the elements have to keep to
/// `limits`. None if nothing was found.
pub fn way_out(
    (roof, plan): (&Roof, &RoofPlan),
    rules: &FramingRules,
    around: &Around,
    (division, limits): (&Division, ElementLimits),
    weights: &Weights,
    element: &RoofElement,
) -> Option<WayOut> {
    let again = |whole: &Whole, around: &Around, by: ElementLimits, limits: ElementLimits| {
        let division = Division {
            limits: Some(by),
            ..division.clone()
        };
        Again::of((whole, plan), around, (&division, limits), weights)
    };
    let by = division.limits.unwrap_or_default();
    for (index, surface, by_far) in moves((roof, rules), around, element) {
        let mut openings = around.openings.to_vec();
        let (Some(moved), Some(surface)) = (openings.get_mut(index), roof.surfaces.get(surface))
        else {
            continue;
        };
        moved.middle += eaves_direction(surface) * by_far;
        let opening = moved.id;
        let around = Around {
            openings: &openings,
            joints: None,
            ..*around
        };
        let Ok(mut whole) = Whole::of(roof, rules, &around) else {
            continue;
        };
        // By the width alone first, as that is quick.
        let wide = |own: ElementLimits| ElementLimits {
            heaviest: 0.0,
            ..own
        };
        let mut found = again(&whole, &around, wide(by), wide(limits));
        let is_small = |own: &Again| own.too_large_at(element).next().is_none();
        found = found.filter(is_small);
        if limits.heaviest > 0.0 && found.is_some() {
            let laid = whole.lay(plan, &around, weights).ok();
            found = laid.and_then(|()| again(&whole, &around, by, limits));
            found = found.filter(is_small);
        }
        let joint = found.and_then(|own| own.joint_within(element));
        if let (Some(joint), Some(side)) = (joint, surface.sides.first()) {
            return Some(WayOut::Move {
                opening,
                side: *side,
                by: by_far,
                joint,
            });
        }
    }

    let more = |value: f64, most: &mut f64, spare: f64| {
        if *most > 0.0 && value > *most + spare {
            *most = (value / STEP - ROUNDING).ceil() * STEP;
        }
    };
    let mut wider = limits;
    more(element.to - element.from, &mut wider.widest, 1.0);
    more(element.weight, &mut wider.heaviest, 1e-3);
    let mut whole = Whole::of(roof, rules, around).ok()?;
    if limits.heaviest > 0.0 {
        whole.lay(plan, around, weights).ok()?;
    }
    // With other limits the joints may lie elsewhere, and what is there then may be a little larger.
    for _ in 0..MAX_WIDER {
        let found = again(&whole, around, wider, wider)?;
        let large: Vec<&RoofElement> = found.too_large_at(element).collect();
        if large.is_empty() {
            let is_more = |own: f64, before: f64| (own > before).then_some(own);
            return Some(WayOut::Limits {
                widest: is_more(wider.widest, limits.widest),
                heaviest: is_more(wider.heaviest, limits.heaviest),
            });
        }
        for own in large {
            more(own.to - own.from, &mut wider.widest, 1.0);
            more(own.weight, &mut wider.heaviest, 1e-3);
        }
    }
    None
}

/// By how much which window in the way could move along the eaves of its surface, the least first: until an edge of it
/// comes to lie at a rafter. Then it parts as few as can be, and the next one is free.
fn moves(
    (roof, rules): (&Roof, &FramingRules),
    around: &Around,
    element: &RoofElement,
) -> Vec<(usize, usize, f64)> {
    let holes = holes(roof, rules, around.openings, around.dormers);
    let spreads = spreads(roof, rules, &[], None);
    let (Ok(holes), Ok(spreads)) = (holes, spreads) else {
        return Vec::new();
    };
    let is_in_way = |id: Gap| {
        let mut in_way = element.in_way.iter();
        in_way.any(|own| matches!(own, Obstacle::Gap { gap, .. } if *gap == id))
    };
    let mut moves: Vec<(usize, usize, f64)> = Vec::new();
    for (index, opening) in around.openings.iter().enumerate() {
        let id = Gap::Opening(opening.id);
        let hole = holes.iter().find(|hole| hole.id == id);
        let is_movable = opening.kind == OpeningKind::Window && is_in_way(id);
        let Some(hole) = hole.filter(|_| is_movable) else {
            continue;
        };
        let mut spreads = spreads.iter();
        let spread = spreads.find(|spread| spread.surfaces.contains(&hole.surface));
        let (Some(spread), Some(surface)) = (spread, roof.surfaces.get(hole.surface)) else {
            continue;
        };
        let sign = eaves_direction(surface).dot(spread.dir).signum();
        let half = rules.rafter.width / 2.0;
        for place in &spread.places {
            let at = place.at * sign;
            let right = ((at + half - hole.sides.0) / STEP - ROUNDING).ceil() * STEP;
            let left = ((at - half - hole.sides.1) / STEP + ROUNDING).floor() * STEP;
            moves.extend([(index, hole.surface, right), (index, hole.surface, left)]);
        }
    }
    moves.retain(|(.., by)| *by != 0.0 && by.abs() <= FARTHEST);
    moves.sort_by(|a, b| a.2.abs().total_cmp(&b.2.abs()));
    moves.truncate(MAX_MOVES);
    moves
}

/// A roof in elements once more, with something changed.
struct Again {
    elements: Vec<RoofElement>,
    /// Which of them are too large and have no room for a joint.
    large: Vec<usize>,
}

impl Again {
    fn of(
        (whole, plan): (&Whole, &RoofPlan),
        around: &Around,
        (division, limits): (&Division, ElementLimits),
        weights: &Weights,
    ) -> Option<Self> {
        let (roof, rules) = (whole.roof, whole.rules);
        let found = joints_of(whole, division, weights).ok()?;
        let around = Around {
            joints: Some(&found.joints),
            ..*around
        };
        let framing = frame_around(roof, rules, &around).ok()?;
        let covering = if limits.heaviest > 0.0 {
            cover(roof, plan, &framing, rules, weights.layers, &around).ok()?
        } else {
            Covering::default()
        };
        let parts = (&framing, &covering);
        let (elements, notes, _) = elements(roof, parts, Some(&found), Some(limits), weights);
        let large = notes.iter().filter_map(|note| match note {
            Note::ElementTooLarge {
                element,
                has_room: false,
                ..
            } => *element,
            _ => None,
        });
        Some(Self {
            large: large.collect(),
            elements,
        })
    }

    /// Those that are too large where an element was.
    fn too_large_at(&self, place: &RoofElement) -> impl Iterator<Item = &RoofElement> {
        let own = self.large.iter();
        let own = own.filter_map(|index| self.elements.get(*index));
        own.filter(move |own| {
            own.slope == place.slope && own.from < place.to - 1.0 && own.to > place.from + 1.0
        })
    }

    /// The joint that is nearest to the middle of where an element was.
    fn joint_within(&self, place: &RoofElement) -> Option<f64> {
        let middle = f64::midpoint(place.from, place.to);
        let ends = self.elements.iter().filter(|own| own.slope == place.slope);
        let ends = ends.map(|own| own.to);
        let ends = ends.filter(|at| (place.from + 1.0..place.to - 1.0).contains(at));
        ends.min_by(|a, b| (a - middle).abs().total_cmp(&(b - middle).abs()))
    }
}
