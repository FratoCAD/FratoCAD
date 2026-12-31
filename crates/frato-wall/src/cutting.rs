//! Where something long is taken apart into elements that can be carried: a wall along its line, a floor
//! across its joists. Joints lie where somebody put them, and at others that keep every element as short
//! and as light as it has to be. Specification: `docs/specs/elements.md`, section 1.

use std::collections::BTreeMap;

use crate::place::EPS;

/// Most joints that somebody can put in a wall, a floor or a roof.
pub const MAX_JOINTS: usize = 60;
/// Most joints that limits give a stretch between two of those, or from end to end.
pub const MAX_BY_LIMIT: usize = 200;
/// No element is shorter, in millimetres.
pub const SHORTEST_ELEMENT: f64 = 300.0;
/// A limit is kept if it is passed by no more than this share.
const ROUNDING: f64 = 1e-9;

/// A part in one piece: from where to where it reaches, and what it weighs in kilograms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Load {
    pub from: f64,
    pub to: f64,
    pub weight: f64,
}

/// How large an element may be; zero for any size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Limits {
    pub longest: f64,
    /// In kilograms.
    pub heaviest: f64,
    /// So far an element reaches over the joint at its end.
    pub lap: f64,
}

/// Why a joint is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Somebody put it there and gave it this number.
    Hand(u32),
    /// It keeps to the limits: the first one, the second.
    Limit(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub cause: Cause,
    pub at: f64,
}

/// A joint that cannot be where somebody put it: it is somewhere else, or nowhere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Missed {
    pub joint: u32,
    pub from: f64,
    pub to: Option<f64>,
}

/// Where all joints lie.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cuts {
    /// In their order.
    pub cuts: Vec<Cut>,
    pub missed: Vec<Missed>,
    /// The limits need more than [`MAX_BY_LIMIT`] joints. There are so many, and the elements stay larger.
    pub are_too_many: bool,
}

impl Load {
    /// What of it lies before a place.
    fn before(&self, at: f64) -> f64 {
        let share = (at - self.from) / (self.to - self.from).max(EPS);
        self.weight * share.clamp(0.0, 1.0)
    }
}

/// So often something is divided until no element weighs more than it may with all that is in it.
pub const MAX_ROUNDS: usize = 4;

/// An element as it came out.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Weighed {
    /// In kilograms, with all that is in it.
    pub weight: f64,
    /// Of that the [`Load`]s by which the joints were found.
    pub loads: f64,
    /// One more joint could lie in it.
    pub has_room: bool,
}

/// How many elements weigh more than they may although one more joint could lie in them.
pub fn too_heavy(heaviest: f64, elements: &[Weighed]) -> usize {
    let is_over = |own: &&Weighed| own.has_room && is_over(own.weight, heaviest);
    elements.iter().filter(is_over).count()
}

/// Whether a list that rounds up shows more than is allowed. Zero allows any weight.
pub fn is_over(weight: f64, heaviest: f64) -> bool {
    heaviest > 0.0 && weight > heaviest + 1e-3
}

/// The joints lie by the parts that are there before anything is divided. Of what comes on top of them, or is spread in
/// another way, only the elements tell: this is the limit to divide by next. None if none is too heavy.
pub fn lighter(by: f64, heaviest: f64, elements: &[Weighed]) -> Option<f64> {
    let over = elements
        .iter()
        .filter(|own| own.has_room && is_over(own.weight, heaviest));
    let least = over
        .map(|own| own.loads * heaviest / own.weight)
        .reduce(f64::min)?;
    Some((least.min(by) * 0.99).max(1.0))
}

/// A layer of an element as far as it counts in its weight.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Laid {
    /// It never makes parts.
    pub is_membrane: bool,
    pub thickness: f64,
    pub density: f64,
    /// It has parts in the element.
    pub is_there: bool,
    /// Of its sheets in the element.
    pub area: f64,
    /// How far it goes in the element if it makes no parts.
    pub room: f64,
}

/// What the layers without parts weigh at most, in kilograms. One that lies between two with parts covers as much as the
/// sheets of the nearest one, or as far as it goes itself, and the others are put on later.
pub fn membranes(layers: &[Laid]) -> f64 {
    let own = layers.iter().enumerate().filter(|(_, own)| own.is_membrane);
    let own = own.map(|(place, own)| {
        let is_before = layers.iter().take(place).any(|own| own.is_there);
        let is_inside = is_before && layers.iter().skip(place).any(|own| own.is_there);
        let sheets = layers.iter().enumerate();
        let sheets = sheets.filter(|(_, own)| own.area > 0.0 && own.thickness > 0.0);
        let nearest = sheets.min_by_key(|(other, _)| other.abs_diff(place));
        let area = nearest.map_or(0.0, |(_, own)| own.area).max(own.room);
        let area = if is_inside { area } else { 0.0 };
        area * own.thickness * own.density.max(0.0) / 1e9
    });
    own.sum()
}

/// Whether one more joint could lie in an element from one place to another, with these lines free.
pub fn has_room(free: &[f64], (from, to): (f64, f64)) -> bool {
    let inside = (from + SHORTEST_ELEMENT)..=(to - SHORTEST_ELEMENT);
    free.iter().any(|line| inside.contains(line))
}

/// What decides where the joints lie.
#[derive(Debug, Clone, Default)]
pub struct Cutting {
    /// From where to where it reaches.
    pub ends: (f64, f64),
    /// Where a joint lies if nobody says it more exactly, for example on the studs of the grid; ascending.
    pub lines: Vec<f64>,
    /// From a joint to the outer face of what stands beside it.
    pub half: f64,
    /// Where nothing of a joint may lie.
    pub taken: Vec<(f64, f64)>,
    pub limits: Limits,
    /// The elements are as large as they may be from the start on, and the last two share the rest. Otherwise
    /// they are as even as they can be.
    pub is_full: bool,
    /// The parts, by what is carried by itself: the two halves of a wall, the rows of a floor. The heaviest
    /// of them counts.
    pub loads: Vec<Vec<Load>>,
    /// What stands on one side of a joint and is not among the parts, in kilograms.
    pub beside: f64,
}

impl Cutting {
    fn is_free(&self, at: f64) -> bool {
        let mut taken = self.taken.iter();
        !taken.any(|(from, to)| at - self.half < to - EPS && at + self.half > from + EPS)
    }

    /// The lines on which a joint has room, if there were no other one.
    pub fn free_lines(&self) -> Vec<f64> {
        let (low, high) = self.ends;
        let inside = (low + SHORTEST_ELEMENT)..=(high - SHORTEST_ELEMENT);
        let lines = self.lines.iter().copied();
        lines
            .filter(|line| inside.contains(line) && self.is_free(*line))
            .collect()
    }

    /// All joints in their order. `given` are the numbers and places of those that somebody put; one that has no
    /// room there goes to the nearest free line.
    pub fn joints(&self, given: Vec<(u32, f64)>) -> Cuts {
        let given = given.into_iter().map(|(joint, at)| (joint, at, self));
        self.joints_each(given.collect())
    }

    /// The same where a joint that somebody put may have lines of its own and need more or less room: each comes
    /// with what says so.
    pub fn joints_each(&self, mut given: Vec<(u32, f64, &Self)>) -> Cuts {
        let (low, high) = self.ends;
        let mut missed = Vec::new();
        given.truncate(MAX_JOINTS);
        given.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        let mut joints: Vec<Cut> = Vec::new();
        for (joint, place, own) in given {
            let before = joints.last().map_or(low, |cut| cut.at);
            let fits = |at: f64| {
                at >= before + SHORTEST_ELEMENT && at <= high - SHORTEST_ELEMENT && own.is_free(at)
            };
            let other = || nearest(own.lines.iter().copied().filter(|line| fits(*line)), place);
            let here = Some(place).filter(|at| fits(*at));
            let at = here.or_else(other);
            if here.is_none() {
                missed.push(Missed {
                    joint,
                    from: place,
                    to: at,
                });
            }
            let cause = Cause::Hand(joint);
            joints.extend(at.map(|at| Cut { cause, at }));
        }

        let starts = std::iter::once(low).chain(joints.iter().map(|cut| cut.at));
        let ends = joints.iter().map(|cut| cut.at);
        let ends = ends.chain(std::iter::once(high));
        let mut lines = self.lines.clone();
        lines.retain(|line| self.is_free(*line));
        let stretches = starts.zip(ends);
        let more = stretches.map(|ends| Stretch::new(self, ends, &lines).joints());
        let more: Vec<(Vec<f64>, bool)> = more.collect();
        let are_too_many = more.iter().any(|(_, are_too_many)| *are_too_many);
        let more = more.into_iter().flat_map(|(own, _)| own);
        joints.extend((1..).zip(more).map(|(number, at)| Cut {
            cause: Cause::Limit(number),
            at,
        }));
        joints.sort_by(|a, b| a.at.total_cmp(&b.at));
        Cuts {
            cuts: joints,
            missed,
            are_too_many,
        }
    }
}

/// What lies between two joints that stay, or the ends.
struct Stretch<'a> {
    cutting: &'a Cutting,
    /// Where it begins, the free lines in it, and where it ends.
    places: Vec<f64>,
    /// What lies before each place, by what is carried by itself.
    before: Vec<Vec<f64>>,
}

/// The best way from a place to the end.
#[derive(Clone, Copy, Default)]
struct Ahead {
    /// By how much the elements are too large in all, as a share of what they may have.
    excess: f64,
    joints: usize,
    /// How much of what it may have the largest one uses up.
    most: f64,
    /// The place of the next joint, or the end.
    next: usize,
}

impl Ahead {
    fn is_better(&self, other: &Self) -> bool {
        if (self.excess - other.excess).abs() > ROUNDING {
            return self.excess < other.excess;
        }
        let fewer = self.joints.cmp(&other.joints);
        fewer.then(self.most.total_cmp(&other.most)).is_lt()
    }
}

impl<'a> Stretch<'a> {
    /// `lines` are the free ones.
    fn new(cutting: &'a Cutting, (from, to): (f64, f64), lines: &[f64]) -> Self {
        let inside = (from + SHORTEST_ELEMENT)..=(to - SHORTEST_ELEMENT);
        let lines = lines.iter().copied().filter(|line| inside.contains(line));
        let places = std::iter::once(from).chain(lines);
        let places: Vec<f64> = places.chain(std::iter::once(to)).collect();
        let before = |loads: &Vec<Load>| {
            let sum = |at: &f64| loads.iter().map(|load| load.before(*at)).sum();
            places.iter().map(sum).collect()
        };
        let is_weighed = cutting.limits.heaviest > 0.0;
        let loads = cutting.loads.iter().filter(|_| is_weighed);
        Self {
            before: loads.map(before).collect(),
            cutting,
            places,
        }
    }

    fn at(&self, place: usize) -> f64 {
        let last = self.places.last().copied().unwrap_or_default();
        self.places.get(place).copied().unwrap_or(last)
    }

    /// How much of what it may have an element between two places uses up. It is too large above 1.
    fn use_of(&self, from: usize, to: usize) -> f64 {
        let Cutting {
            ends,
            limits,
            beside,
            ..
        } = self.cutting;
        let (start, end) = (self.at(from), self.at(to));
        let joints = [start > ends.0 + EPS, end < ends.1 - EPS];
        // With what laps over its end.
        let length = end - start + if joints[1] { limits.lap } else { 0.0 };
        let own = self.before.iter().map(|sums| {
            let sum = |place: usize| sums.get(place).copied().unwrap_or_default();
            sum(to) - sum(from)
        });
        let joints = joints.into_iter().filter(|joint| *joint).count();
        let weight = own.fold(0.0, f64::max) + beside * joints as f64;
        let share = |value: f64, most: f64| if most > 0.0 { value / most } else { 0.0 };
        share(length, limits.longest).max(share(weight, limits.heaviest))
    }

    fn is_small(&self, from: usize, to: usize) -> bool {
        self.use_of(from, to) <= 1.0 + ROUNDING
    }

    /// Where the element from a place on may end: as long as it is small, or no joint has room in it.
    fn nexts(&self, from: usize, end: usize) -> impl Iterator<Item = usize> {
        let far = |a: usize, b: usize| self.at(b) - self.at(a) >= SHORTEST_ELEMENT;
        let least = self.at(from) + SHORTEST_ELEMENT;
        let first = self.places.partition_point(|at| *at < least);
        let first = first.clamp(from + 1, end.max(from + 1));
        let is_right = move |to: &usize| {
            let is_whole = *to <= first || !far(first, *to);
            is_whole || self.is_small(from, *to)
        };
        let inside = (first..end).take_while(is_right);
        let inside = inside.filter(move |to| far(*to, end));
        inside.chain(std::iter::once(end).filter(is_right))
    }

    /// The best ways from all places up to `end`: with as little too large as can be, and with the fewest joints.
    fn ahead(&self, end: usize) -> Vec<Ahead> {
        // The last comes first.
        let mut all = vec![Ahead::default()];
        for from in (0..end).rev() {
            let ways = self.nexts(from, end).map(|next| {
                let rest = all.get(end - next).copied().unwrap_or_default();
                let used = self.use_of(from, next);
                let over = if used > 1.0 + ROUNDING {
                    used - 1.0
                } else {
                    0.0
                };
                Ahead {
                    excess: over + rest.excess,
                    joints: rest.joints + usize::from(next < end),
                    most: used.max(rest.most),
                    next,
                }
            });
            let best = ways.reduce(|best, own| if own.is_better(&best) { own } else { best });
            all.push(best.unwrap_or(Ahead {
                next: end,
                ..Ahead::default()
            }));
        }
        all.reverse();
        all
    }

    /// The joints that the limits need, and whether that would be too many. Where no joint has room in an element
    /// that is too large, the next ones lie right beside it, and what is between two such is divided by itself.
    fn joints(&self) -> (Vec<f64>, bool) {
        let last = self.places.len().saturating_sub(1);
        if self.is_small(0, last) {
            return (Vec::new(), false);
        }
        let ahead = self.ahead(last);
        let next = |place: &usize| ahead.get(*place).map(|own| own.next);
        let path = std::iter::successors(Some(0), |place| next(place).filter(|to| to > place));
        let path: Vec<usize> = path.take(self.places.len()).collect();
        let mut places = Vec::new();
        let mut run = Vec::new();
        for place in path {
            let is_large = run
                .last()
                .is_some_and(|before| !self.is_small(*before, place));
            if is_large {
                places.extend(self.between(&run));
                run.clear();
            }
            run.push(place);
        }
        places.extend(self.between(&run));
        places.retain(|place| *place > 0 && *place < last);
        if places.len() > MAX_BY_LIMIT {
            return (self.many(), true);
        }
        (
            places.into_iter().map(|place| self.at(place)).collect(),
            false,
        )
    }

    /// The places from the first to the last of a run of small elements, as they are to be.
    fn between(&self, run: &[usize]) -> Vec<usize> {
        let (Some(from), Some(to)) = (run.first().copied(), run.last().copied()) else {
            return Vec::new();
        };
        let count = run.len().saturating_sub(2);
        let inside = if count == 0 {
            None
        } else if self.cutting.is_full {
            Some(self.full(from, to))
        } else if count <= MAX_BY_LIMIT {
            self.even(from, to, count)
        } else {
            None
        };
        let Some(inside) = inside else {
            return run.to_vec();
        };
        let mut all = vec![from];
        all.extend(inside);
        all.push(to);
        all
    }

    /// So many joints between two places, as evenly as the lines and the limits allow.
    fn even(&self, from: usize, to: usize, count: usize) -> Option<Vec<usize>> {
        let (start, length) = (self.at(from), self.at(to) - self.at(from));
        // For each joint where it can be: how far all up to it are from their places, and where the one before is.
        let mut steps: Vec<BTreeMap<usize, (f64, usize)>> =
            vec![BTreeMap::from([(from, (0.0, from))])];
        for number in 1..=count {
            let wanted = start + length * number as f64 / (count + 1) as f64;
            let mut step: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
            for (before, (off, _)) in steps.last().into_iter().flatten() {
                let nexts = self.nexts(*before, to).filter(|next| *next < to);
                for next in nexts.filter(|next| self.is_small(*before, *next)) {
                    let off = off + (self.at(next) - wanted).abs();
                    let best = step.entry(next).or_insert((off, *before));
                    if off < best.0 - EPS {
                        *best = (off, *before);
                    }
                }
            }
            steps.push(step);
        }
        let ends = steps.last()?.iter();
        let ends = ends.filter(|(place, _)| self.is_small(**place, to));
        let last = ends.reduce(
            |best, own| {
                if own.1.0 < best.1.0 - EPS { own } else { best }
            },
        );
        let mut place = *last?.0;
        let mut all = Vec::with_capacity(count);
        for step in steps.iter().skip(1).rev() {
            all.push(place);
            place = step.get(&place)?.1;
        }
        all.reverse();
        Some(all)
    }

    /// Joints for elements as large as they may be from the first place on. The last two share the rest.
    fn full(&self, from: usize, to: usize) -> Vec<usize> {
        let ahead = self.ahead(to);
        let leads_on = |place: &usize| ahead.get(*place).is_some_and(|own| own.excess == 0.0);
        let (mut all, mut start) = (Vec::new(), from);
        while !self.is_small(start, to) {
            if let Some(rest) = self.even(start, to, 1) {
                all.extend(rest);
                break;
            }
            let nexts = self.nexts(start, to).filter(|next| *next < to);
            let nexts = nexts.filter(|next| self.is_small(start, *next));
            let Some(next) = nexts.filter(leads_on).last() else {
                break;
            };
            all.push(next);
            start = next;
        }
        all
    }

    /// As many joints as there may be, evenly.
    fn many(&self) -> Vec<f64> {
        let (from, to) = (self.at(0), self.at(self.places.len()));
        let inside = self.places.len().saturating_sub(2);
        let mut all: Vec<f64> = Vec::with_capacity(MAX_BY_LIMIT);
        for number in 1..=MAX_BY_LIMIT {
            let wanted = from + (to - from) * number as f64 / (MAX_BY_LIMIT + 1) as f64;
            let least = all.last().map_or(from, |last| *last) + SHORTEST_ELEMENT;
            let free = self.places.iter().skip(1).take(inside).copied();
            all.extend(nearest(free.filter(|line| *line >= least), wanted));
        }
        all
    }
}

/// The line nearest to a place, and of two that are as near the first one, wherever in the world they lie.
fn nearest(lines: impl Iterator<Item = f64>, place: f64) -> Option<f64> {
    let far = |line: f64| (line - place).abs();
    lines.reduce(|best, line| {
        if far(line) < far(best) - EPS {
            line
        } else {
            best
        }
    })
}
