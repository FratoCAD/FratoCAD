//! What the slings pull when an element hangs at rest from one hook, on slings of one length that still differ a little.
//! Nobody knows how long they are, nor which of them is the longer one, so what counts is the most over all of that.
//! Arithmetic only. Specification: `docs/specs/elements.md`, section 5.
//!
//! An element turns until its centre of gravity is as far below the hook as the slings let it. Seen from the element
//! the hook goes as far from the centre as it can. There one, two or three slings are taut, or more, and the others
//! reach. If the line from the hook to the centre meets the points of the taut ones above the centre, no other place is
//! as far away, so there is only this one. If it meets them below the centre, it takes three taut slings to keep the
//! element from turning over, and it can have other positions beside.
//!
//! With one length *l* for the shortest, the places at which the hook can be are a small patch. A pull is greatest at
//! a corner of it, and there two of the limits count: a sling is as given or longer by all it can be, or one of three
//! just goes slack. Over all lengths each corner is a [`Path`] that is known exactly: *a* + *b* *l* ± *c* √(a square of
//! *l*). So the lengths are known too at which a sling goes taut or slack on it, and no state is missed between two.

use std::collections::BTreeSet;

use frato_geom::DVec3;

use crate::balance::{LEAST, Lie};

/// While the element lies level, the slings are at least this steep at every point.
const FLATTEST: f64 = std::f64::consts::FRAC_PI_3;
/// Each sling may be longer than it is meant to be, compared with the others, by up to so much, in millimetres.
const SAME: f64 = 10.0;
/// A position does not count as held if it is lost with the centre of gravity higher by so much, in millimetres.
const HIGHER: f64 = 1.0;
/// Slings of ten kilometres pull like endlessly long ones, to a hundredth of a per cent.
const LONGEST: f64 = 1e7;
/// So many lengths are looked at besides those at which something changes.
const LOOKS: usize = 24;
/// Less than this is nothing.
const ROUNDING: f64 = 1e-6;
/// A sling that lacks less than this is taut, in millimetres.
const TOUCHING: f64 = 1e-4;
/// More points than this are refused.
const MOST_POINTS: usize = 8;

/// How an element hangs from its points.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Hanging {
    Known(Loads),
    /// One of the points can come to carry all of it, as they lie at such different heights or so close together.
    Unequal,
    /// With some of the slings it has no upright position at all, or more than one: it can turn over.
    Unsteady,
}

/// The most that comes to each point, in the order of the points, on slings of any length that are not too flat. As
/// shares of the whole weight. They do not come all at once, so together they are more than that.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Loads {
    /// Straight down.
    pub loads: Vec<f64>,
    /// Along the sling.
    pub pulls: Vec<f64>,
    /// Out of level in radians, along [`Lie::across`] and square to it.
    pub tilt: [f64; 2],
    /// In one of the positions the centre of gravity lies above the plane of the points that carry.
    pub is_top_heavy: bool,
}

/// How much each of three points counts in the place that is nearest to this one between them, or beside them. Not
/// finite if they are in line.
fn weights([a, b, c]: [DVec3; 3], place: DVec3) -> [f64; 3] {
    let square = (b - a).cross(c - a);
    let share = |from: DVec3, to: DVec3| {
        (from - place).cross(to - place).dot(square) / square.length_squared()
    };
    [share(b, c), share(c, a), share(a, b)]
}

/// The place that is equally far from three points. Not finite if they are in line.
fn middle_of([a, b, c]: [DVec3; 3]) -> DVec3 {
    let (ab, ac) = (b - a, c - a);
    let square = ab.cross(ac);
    let to = square.cross(ab) * ac.length_squared() + ac.cross(square) * ab.length_squared();
    a + to / (2.0 * square.length_squared())
}

/// Where a square of the length is nothing, from its three factors, the highest one last. Not finite if nowhere.
fn roots([none, one, two]: [f64; 3]) -> [f64; 2] {
    let half = (one * one - 4.0 * two * none).max(0.0).sqrt();
    let part = -(one + half.copysign(one)) / 2.0;
    [part / two, none / part]
}

/// A sling at its point, which is seen from the centre of gravity.
#[derive(Debug, Clone, Copy)]
struct Sling {
    number: usize,
    point: DVec3,
    /// By so much it is longer than the shortest.
    longer: f64,
}

impl Sling {
    fn with(self, more: f64) -> Self {
        Self {
            longer: self.longer + more,
            ..self
        }
    }

    fn bit(&self) -> u32 {
        1 << self.number
    }

    /// What the hook has to be over for the element to be upright: the centre of gravity, or if the slings leave to a
    /// side their points. Otherwise they would run through the element.
    fn over(&self, lie: Lie) -> DVec3 {
        lie.out.map_or(DVec3::ZERO, |_| self.point)
    }

    /// Whether the element is upright on it with the hook there.
    fn leaves(&self, hook: DVec3, lie: Lie) -> bool {
        (hook - self.over(lie)).dot(lie.out()) > 0.0
    }
}

/// Something that is *way* · hook + *start* + *rise* × length.
#[derive(Debug, Clone, Copy)]
struct Measure {
    way: DVec3,
    start: f64,
    rise: f64,
}

/// A plane, seen from a point: all from there with *way* · it = *start* + *rise* × length.
type Plane = Measure;

/// Where the hook is on slings of any length, while two things about it stay the same.
struct Path {
    /// This sling is taut all the way.
    base: Sling,
    /// From its point to the hook: *start* + *rise* × length + *side* × √[`Self::square`].
    start: DVec3,
    rise: DVec3,
    side: DVec3,
    square: [f64; 3],
    /// It stays in the plane in which these two alone can hold the element.
    pair: Option<[Sling; 2]>,
}

impl Path {
    /// Both places in two planes, as far from the point of `base` as its sling is long. None if the planes are parallel.
    fn both(base: Sling, planes: [Plane; 2], pair: Option<[Sling; 2]>) -> Option<[Self; 2]> {
        let [a, b] = planes;
        let line = a.way.cross(b.way);
        if line.length() <= ROUNDING * a.way.length() * b.way.length() {
            return None;
        }
        let ways = [b.way.cross(line), line.cross(a.way)].map(|way| way / line.length_squared());
        let [start, rise] = [[a.start, b.start], [a.rise, b.rise]]
            .map(|[one, two]| ways.iter().zip([one, two]).map(|(way, by)| *way * by).sum());
        let (start, rise): (DVec3, DVec3) = (start, rise);
        let square = [
            base.longer.powi(2) - start.length_squared(),
            2.0 * (base.longer - start.dot(rise)),
            1.0 - rise.length_squared(),
        ];
        let side = line.normalize();
        Some([side, -side].map(|side| Self {
            base,
            start,
            rise,
            side,
            square,
            pair,
        }))
    }

    /// The hook, seen from the centre of gravity. None if these slings are too short for each other.
    fn hook(&self, length: f64) -> Option<DVec3> {
        let [none, one, two] = self.square;
        let square = none + length * (one + length * two);
        (square > -1e-9 * length * length).then(|| {
            self.base.point + self.start + self.rise * length + self.side * square.max(0.0).sqrt()
        })
    }

    /// The lengths at which something is nothing, and maybe others.
    fn turns(&self, own: &Measure) -> [f64; 2] {
        let start = own.way.dot(self.base.point + self.start) + own.start;
        let rise = own.way.dot(self.rise) + own.rise;
        let side = own.way.dot(self.side).powi(2);
        let [none, one, two] = self.square;
        roots([
            start * start - side * none,
            2.0 * start * rise - side * one,
            rise * rise - side * two,
        ])
    }

    /// More than nothing as long as another sling reaches the hook.
    fn reach(&self, other: &Sling) -> Measure {
        let (own, base) = (other.longer, self.base.longer);
        Measure {
            way: 2.0 * (other.point - self.base.point),
            start: own * own - base * base + self.base.point.length_squared()
                - other.point.length_squared(),
            rise: 2.0 * (own - base),
        }
    }
}

/// The plane in which the hook is if both slings are taut, seen from the point of the first.
fn between(base: &Sling, other: &Sling) -> Plane {
    let way = other.point - base.point;
    let (a, b) = (base.longer, other.longer);
    Plane {
        way,
        start: (a * a - b * b + way.length_squared()) / 2.0,
        rise: a - b,
    }
}

/// What all slings can do together.
struct Slings {
    all: Vec<Sling>,
    twos: Vec<[Sling; 2]>,
    /// Without those whose points are in line.
    threes: Vec<[Sling; 3]>,
    lie: Lie,
}

/// What was seen of the states of rest.
struct Seen {
    most: Loads,
    /// The taut slings, whether they meet the line to the hook above the centre of gravity, and whether that is upright.
    states: BTreeSet<(u32, bool, bool)>,
    /// Two slings go over to a third one while the element is turning over.
    turns_over: bool,
}

impl Slings {
    fn new(points: &[DVec3], centre: DVec3, longer: &[f64], lie: Lie) -> Self {
        let longer = longer.iter().copied().chain(std::iter::repeat(0.0));
        let all = points.iter().zip(longer).enumerate();
        let all = all.map(|(number, (point, longer))| Sling {
            number,
            point: *point - centre,
            longer,
        });
        let all: Vec<Sling> = all.collect();
        let after = |own: &Sling| all.iter().skip(own.number + 1).copied();
        let twos = all.iter().flat_map(|a| after(a).map(|b| [*a, b]));
        let twos: Vec<[Sling; 2]> = twos.collect();
        let threes = twos.iter().flat_map(|[a, b]| after(b).map(|c| [*a, *b, c]));
        let threes = threes.filter(|[a, b, c]| {
            let (b, c) = (b.point - a.point, c.point - a.point);
            b.cross(c).length() > 0.01 * b.length().max(c.length())
        });
        Self {
            threes: threes.collect(),
            twos,
            all,
            lie,
        }
    }

    /// The ways of the hook on which the limits of two slings count: each is longer by one of `spares`, and one by none.
    fn paths(&self, spares: &[f64]) -> Vec<Path> {
        let pairs = spares
            .iter()
            .flat_map(|a| spares.iter().map(move |b| [*a, *b]));
        let pairs: Vec<[f64; 2]> = pairs.collect();
        let has_none = |spares: &[f64]| spares.contains(&0.0);
        let mut paths = Vec::new();
        // These show soonest whether the element can turn over.
        for pair in &self.twos {
            let [a, b] = pair;
            let way = a.point.cross(b.point);
            let plane = Plane {
                way,
                start: 0.0,
                rise: 0.0,
            };
            for own in pair {
                let others = self.all.iter().filter(|other| {
                    // Both slings of the pair once, and each of them with every other one.
                    other.number > own.number || !pair.iter().any(|one| one.number == other.number)
                });
                for (other, [first, second]) in
                    others.flat_map(|own| pairs.iter().map(move |two| (own, two)))
                {
                    if has_none(&[*first, *second]) {
                        let base = own.with(*first);
                        let planes = [plane, between(&base, &other.with(*second))];
                        paths.extend(Path::both(base, planes, Some(*pair)).into_iter().flatten());
                    }
                }
            }
        }
        for [a, b, c] in &self.threes {
            for [first, second] in &pairs {
                for third in spares {
                    if has_none(&[*first, *second, *third]) {
                        let base = a.with(*first);
                        let planes = [
                            between(&base, &b.with(*second)),
                            between(&base, &c.with(*third)),
                        ];
                        paths.extend(Path::both(base, planes, None).into_iter().flatten());
                    }
                }
            }
        }
        paths
    }

    /// The lengths that are looked at on a path: some all over, and each at which a sling goes taut or slack.
    fn looks(&self, path: &Path, least: f64, spare: f64) -> Vec<f64> {
        let some = (0..=LOOKS).map(|step| {
            let share = step as f64 / LOOKS as f64;
            1.0 / ((1.0 - share) / least + share / LONGEST)
        });
        let reach = self
            .all
            .iter()
            .flat_map(|own| [path.reach(own), path.reach(&own.with(spare))]);
        let slack = self.twos.iter().map(|[a, b]| Measure {
            way: a.point.cross(b.point),
            start: 0.0,
            rise: 0.0,
        });
        // Where the hook comes over to the other side of a point.
        let sides = match self.lie.out {
            Some(_) => self.all.len(),
            None => 1,
        };
        let out = self.lie.out();
        let slack = slack.chain(self.all.iter().take(sides).map(|own| Measure {
            way: out,
            start: -own.over(self.lie).dot(out),
            rise: 0.0,
        }));
        let turns = reach.chain(slack).map(|own| path.turns(&own));
        let turns = turns.chain([roots(path.square)]).flatten();
        let turns = turns.filter(|length| *length > least && *length < LONGEST);
        some.chain(turns).collect()
    }

    /// Notes how the element hangs if the hook is here, seen from the centre of gravity, and each sling is as long as this
    /// and as it is meant to be longer, or longer still by up to `spare`. Whether it is at rest then and upright.
    fn look(
        &self,
        hook: DVec3,
        [length, spare]: [f64; 2],
        pair: Option<[Sling; 2]>,
        seen: &mut Seen,
    ) -> bool {
        let far = hook.length();
        // Nearly upside down it does not come from upright.
        if hook.dot(self.lie.out()) < -0.9 * far {
            return false;
        }
        let mut taut = 0;
        for own in &self.all {
            let lacks = hook.distance(own.point) - length - own.longer;
            if lacks > spare + TOUCHING {
                return false;
            }
            if lacks > -TOUCHING {
                taut |= own.bit();
            }
        }
        let is_taut = |own: &Sling| taut & own.bit() != 0;
        let up = hook / far;
        let mut is_at_rest = false;
        if let Some(pair) = pair.filter(|pair| pair.iter().all(is_taut)) {
            let [a, b] = pair.map(|own| hook - own.point);
            let square = a.cross(b);
            let shares =
                [up.cross(b), a.cross(up)].map(|own| own.dot(square) / square.length_squared());
            let held = pair.iter().zip(shares);
            if held.clone().all(|(_, share)| share * length > -ROUNDING) {
                if shares.iter().sum::<f64>() * far > 1.0 {
                    is_at_rest |= seen.note(held, hook, self.lie);
                } else if pair.iter().all(|own| own.leaves(hook, self.lie)) {
                    seen.turns_over |= taut.count_ones() > 2;
                }
            }
        }
        for three in self.threes.iter().filter(|three| three.iter().all(is_taut)) {
            let [a, b, c] = three.map(|own| hook - own.point);
            let square = a.dot(b.cross(c));
            let shares = [b.cross(c), c.cross(a), a.cross(b)].map(|own| own.dot(up) / square);
            let held = three.iter().zip(shares);
            if held.clone().all(|(_, share)| share * length > -ROUNDING) {
                is_at_rest |= seen.note(held, hook, self.lie);
            }
        }
        is_at_rest
    }

    /// Whether one sling alone can hold the element, while all others are longer by what they can be.
    fn is_alone(&self, least: f64) -> bool {
        let out = self.lie.out();
        let mut all = self.all.iter().filter(|own| own.point.dot(out) > 0.0);
        all.any(|own| {
            let up = own.point.normalize();
            let mut lengths = [least, LONGEST];
            for other in self.all.iter().filter(|other| other.number != own.number) {
                // The hook is straight over its point. Another sling reaches as long as start + rise × length is not less
                // than nothing.
                let (way, longer) = (own.point - other.point, other.longer + SAME);
                let rise = 2.0 * (longer - own.longer - up.dot(way));
                let start = longer.powi(2)
                    - own.longer.powi(2)
                    - way.length_squared()
                    - 2.0 * own.longer * up.dot(way);
                if rise > 0.0 {
                    lengths[0] = lengths[0].max(-start / rise);
                } else if rise < 0.0 {
                    lengths[1] = lengths[1].min(-start / rise);
                } else if start < 0.0 {
                    return false;
                }
            }
            lengths[0] <= lengths[1]
        })
    }

    fn seen(&self) -> Seen {
        Seen {
            most: Loads {
                loads: vec![0.0; self.all.len()],
                pulls: vec![0.0; self.all.len()],
                tilt: [0.0; 2],
                is_top_heavy: false,
            },
            states: BTreeSet::new(),
            turns_over: false,
        }
    }

    /// In how many upright positions the element can stay on slings that are just as long as they are meant to be.
    fn positions(&self, length: f64) -> usize {
        let mut seen = self.seen();
        let mut hooks: Vec<DVec3> = Vec::new();
        for path in self.paths(&[0.0]) {
            let hook = path.hook(length);
            let hook = hook.filter(|hook| self.look(*hook, [length, 0.0], path.pair, &mut seen));
            hooks.extend(hook.filter(|hook| hooks.iter().all(|own| own.distance(*hook) > 0.1)));
        }
        hooks.len()
    }

    /// The length from which the shortest sling is looked at, if the longest is at least so long.
    fn from(&self, least: f64) -> f64 {
        let more = self.all.iter().map(|own| own.longer).fold(0.0, f64::max);
        (least - more - SAME).max(1.0)
    }

    /// The most over all states of rest if the longest sling is at least so long. None if there is not always one upright
    /// position and only one.
    ///
    /// The number of positions only changes where the element turns over, which it does where it hangs from three slings, its
    /// centre is above their points and one of them goes slack; or where it comes to hang on its side. If neither can be,
    /// it is enough to count them once.
    fn at_rest(&self, least: f64) -> Option<Loads> {
        // Any length does that is long enough.
        if self.positions(least * 1.5) != 1 {
            return None;
        }
        let from = self.from(least);
        let mut seen = self.seen();
        for path in self.paths(&[0.0, SAME]) {
            for length in self.looks(&path, from, SAME) {
                if let Some(hook) = path.hook(length) {
                    self.look(hook, [length, SAME], path.pair, &mut seen);
                }
            }
            if seen.turns_over {
                return None;
            }
        }
        let is_on_its_side = |(taut, is_above, is_up): &(u32, bool, bool)| {
            *is_up && seen.states.contains(&(*taut, *is_above, false))
        };
        (!seen.states.iter().any(is_on_its_side)).then_some(seen.most)
    }
}

impl Seen {
    /// These slings hold the element, each with this share of the weight for each millimetre of it. Whether it is upright.
    fn note<'a>(
        &mut self,
        held: impl Iterator<Item = (&'a Sling, f64)> + Clone,
        hook: DVec3,
        lie: Lie,
    ) -> bool {
        let far = hook.length();
        let is_up = held.clone().all(|(own, _)| own.leaves(hook, lie));
        let taut = held.clone().map(|(own, _)| own.bit()).sum();
        let is_above = held.clone().map(|(_, share)| share).sum::<f64>() * far > 1.0;
        self.states.insert((taut, is_above, is_up));
        if !is_up {
            return false;
        }
        self.most.is_top_heavy |= !is_above;
        for (own, share) in held {
            let (sling, share) = (hook - own.point, share.max(0.0));
            if let Some(load) = self.most.loads.get_mut(own.number) {
                *load = load.max(share * sling.dot(hook) / far);
            }
            if let Some(pull) = self.most.pulls.get_mut(own.number) {
                *pull = pull.max(share * sling.length());
            }
        }
        let sides = [lie.across, DVec3::Z.cross(lie.across)];
        for (tilt, side) in self.most.tilt.iter_mut().zip(sides) {
            *tilt = tilt.max(hook.dot(side).atan2(hook.z).abs());
        }
        true
    }
}

/// The longest sling is never shorter than this if all stand at [`FLATTEST`] or steeper while the element lies level,
/// wherever the hook is then. The others may be. One is at least twice as long as its point is from the hook in plan, so it
/// is the smallest circle around the points that counts; and of two the lower one has the more to go, the more they differ
/// in height.
fn shortest(points: &[DVec3]) -> f64 {
    let plan: Vec<DVec3> = points.iter().map(|point| point.with_z(0.0)).collect();
    let pairs = || {
        let all = points.iter().enumerate();
        all.flat_map(|(place, a)| points.iter().skip(place + 1).map(move |b| *b - *a))
    };
    let circles = (0..plan.len()).flat_map(|a| {
        let plan = &plan;
        (a..plan.len()).flat_map(move |b| (b..plan.len()).map(move |c| [a, b, c]))
    });
    let circles = circles.filter_map(|[a, b, c]| {
        let (a, b, c) = (*plan.get(a)?, *plan.get(b)?, *plan.get(c)?);
        let middle = if b == c {
            a.midpoint(b)
        } else {
            middle_of([a, b, c])
        };
        let far = plan.iter().map(|point| point.distance(middle));
        let far = far.fold(0.0, f64::max);
        (far <= a.distance(middle) + ROUNDING).then_some(far)
    });
    let radius = circles.fold(f64::INFINITY, f64::min);
    let sloping = pairs().map(|way| way.with_z(0.0).length() + way.z.abs() / FLATTEST.tan());
    sloping.fold(radius / FLATTEST.cos(), f64::max)
}

/// The most that comes to each point while the element is held level, whichever two or three carry it. None if the
/// centre of gravity is not between the points.
fn level(points: &[DVec3], centre: DVec3) -> Option<Vec<f64>> {
    let plan: Vec<DVec3> = points.iter().map(|point| point.with_z(0.0)).collect();
    let centre = centre.with_z(0.0);
    let loads = if let [a, b] = plan[..] {
        let share = (centre - a).dot(b - a) / (b - a).length_squared();
        vec![1.0 - share, share]
    } else {
        let mut most = vec![0.0_f64; plan.len()];
        for (first, a) in plan.iter().enumerate() {
            for (second, b) in plan.iter().enumerate().skip(first + 1) {
                for (third, c) in plan.iter().enumerate().skip(second + 1) {
                    let shares = weights([*a, *b, *c], centre);
                    if shares.iter().all(|share| *share > -ROUNDING) {
                        for (place, share) in [first, second, third].into_iter().zip(shares) {
                            if let Some(most) = most.get_mut(place) {
                                *most = most.max(share);
                            }
                        }
                    }
                }
            }
        }
        most
    };
    loads.iter().all(|load| *load > ROUNDING).then_some(loads)
}

/// How long the slings are on which an element hangs as steeply as it is built in: the hook is over its centre of gravity
/// up the slope and over the middle of the points along `across`, and so high that the flattest sling stands at
/// [`FLATTEST`]. They differ by whole millimetres.
pub(crate) fn as_built(points: &[DVec3], centre: DVec3, across: DVec3) -> Vec<f64> {
    let along = points.iter().map(|point| point.dot(across));
    let middle = along.sum::<f64>() / points.len().max(1) as f64;
    let foot = centre + across * (middle - centre.dot(across));
    let high = points.iter().map(|point| {
        let aside = (*point - foot).with_z(0.0).length();
        point.z + aside * FLATTEST.tan()
    });
    let hook = foot.with_z(high.fold(f64::NEG_INFINITY, f64::max));
    let lengths = points.iter().map(|point| point.distance(hook));
    let longest = lengths.clone().fold(0.0, f64::max);
    lengths
        .map(|own| longest - (longest - own).round())
        .collect()
}

/// How it hangs; none if the centre of gravity is not between the points, or if two are too close to each other. Each
/// sling is meant to have one of the `lengths`, or all of them are longer than that by the same; without any they are of
/// one length.
pub(crate) fn hanging(
    points: &[DVec3],
    centre: DVec3,
    lengths: &[f64],
    lie: Lie,
) -> Option<Hanging> {
    let mut others = points.iter().enumerate();
    if !(2..=MOST_POINTS).contains(&points.len())
        || others.any(|(own, a)| points.iter().skip(own + 1).any(|b| a.distance(*b) < LEAST))
    {
        return None;
    }
    // Held level, what comes to each straight down is what an upright sling pulls.
    let level = level(points, centre)?;
    let base = lengths.iter().copied().fold(f64::INFINITY, f64::min);
    let longer: Vec<f64> = lengths.iter().map(|own| own - base).collect();
    let slings = Slings::new(points, centre, &longer, lie);
    let least = lengths.iter().copied().fold(shortest(points), f64::max);
    if slings.is_alone(slings.from(least)) {
        return Some(Hanging::Unequal);
    }
    let Some(mut most) = slings.at_rest(least) else {
        return Some(Hanging::Unsteady);
    };
    // Right in the plane of the points nothing brings it back, and nobody knows the centre to a hair.
    let higher = Slings::new(points, centre + lie.out() * HIGHER, &longer, lie);
    if higher.at_rest(least).is_none() {
        return Some(Hanging::Unsteady);
    }
    for (most, level) in most.loads.iter_mut().zip(&level) {
        *most = most.max(*level);
    }
    for (most, level) in most.pulls.iter_mut().zip(&level) {
        *most = most.max(level / FLATTEST.sin());
    }
    Some(Hanging::Known(most))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const LIE: Lie = Lie {
        across: DVec3::X,
        size: 1.0,
        out: None,
    };

    fn at(all: &[[f64; 3]]) -> Vec<DVec3> {
        all.iter().copied().map(DVec3::from_array).collect()
    }

    fn degrees(tilt: [f64; 2]) -> [f64; 2] {
        tilt.map(f64::to_degrees)
    }

    /// What the same comes to by another way. The slings are springs that can only pull and give by about a millionth of
    /// their length. The element is held still, and the hook goes from as far as it gets in the direction `from` the centre
    /// of gravity to where the energy is least. None if it does not come to rest, or not upright; else the hook, too.
    fn on_springs(
        points: &[DVec3],
        centre: DVec3,
        lengths: &[f64],
        from: DVec3,
    ) -> Option<(DVec3, Loads)> {
        let slings = || points.iter().zip(lengths);
        let furthest = slings().map(|(point, length)| {
            let way = *point - centre;
            let along = way.dot(from);
            along
                + (length * length - way.length_squared() + along * along)
                    .max(0.0)
                    .sqrt()
        });
        let mut hook = centre + from * furthest.fold(f64::INFINITY, f64::min);
        let mut stiff = 0.0;
        // Soft ones at first, but not from aside: they would let it slip to where it is level.
        let softest = if from == DVec3::Z { 2 } else { 5 };
        for power in softest..=6 {
            stiff = 10_f64.powi(power) / lengths[0];
            let energy = |hook: DVec3| {
                let given =
                    slings().map(|(point, length)| (hook.distance(*point) - length).max(0.0));
                given.map(|own| own * own * stiff / 2.0).sum::<f64>() - hook.distance(centre)
            };
            for _ in 0..200 {
                let far = hook - centre;
                let down = far.normalize();
                let mut slope = -down;
                // How the slope changes along each axis.
                let axes = [DVec3::X, DVec3::Y, DVec3::Z];
                let mut bend = axes.map(|axis| -axis.reject_from(down) / far.length());
                for (point, length) in slings() {
                    let way = hook - *point;
                    let pull = (way.length() - length) * stiff;
                    if pull > 0.0 {
                        slope += way.normalize() * pull;
                        for (bend, axis) in bend.iter_mut().zip(axes) {
                            *bend += axis.project_onto(way) * stiff
                                + axis.reject_from(way) * pull / way.length();
                        }
                    }
                }
                if slope.length() < 1e-9 {
                    break;
                }
                // Straight to where the slope would end, or nearer to steepest descent as long as that leads up.
                let mut more = 0.0;
                let next = loop {
                    let [a, b, c] = [0, 1, 2].map(|own| bend[own] + axes[own] * more);
                    let whole = a.dot(b.cross(c));
                    let step = DVec3::new(
                        slope.dot(b.cross(c)),
                        a.dot(slope.cross(c)),
                        a.dot(b.cross(slope)),
                    ) / -whole;
                    let is_bowl = a.x > 0.0 && a.x * b.y > a.y * b.x && whole > 0.0;
                    if is_bowl && energy(hook + step) <= energy(hook) + 1e-12 * lengths[0] {
                        break hook + step;
                    }
                    more = (more * 4.0).max(1e-4 / lengths[0]);
                    if more > stiff * 1e3 {
                        return None;
                    }
                };
                let is_still = next.distance(hook) < 1e-12 * lengths[0];
                hook = next;
                if is_still {
                    break;
                }
            }
        }
        let down = (hook - centre).normalize();
        let slings = slings().map(|(point, length)| {
            let way = hook - *point;
            way.normalize() * (way.length() - length).max(0.0) * stiff
        });
        let slings: Vec<DVec3> = slings.collect();
        let rest = slings.iter().sum::<DVec3>() - down;
        let loads = Loads {
            loads: slings.iter().map(|own| own.dot(down)).collect(),
            pulls: slings.iter().map(|own| own.length()).collect(),
            tilt: [down.x.atan2(down.z).abs(), down.y.atan2(down.z).abs()],
            is_top_heavy: {
                let shares = slings
                    .iter()
                    .zip(lengths)
                    .map(|(own, length)| own.length() / length);
                shares.sum::<f64>() * hook.distance(centre) < 1.0 - 1e-6
            },
        };
        (rest.length() < 1e-4 && down.z > 0.0).then_some((hook, loads))
    }

    /// All upright positions that are found from level and from each place where three slings are taut. Where two are
    /// it may stand on edge, and that is no position.
    fn positions_on_springs(
        points: &[DVec3],
        centre: DVec3,
        lengths: &[f64],
        out: DVec3,
    ) -> Vec<Loads> {
        let least = lengths.iter().copied().fold(f64::INFINITY, f64::min);
        let longer: Vec<f64> = lengths.iter().map(|own| own - least).collect();
        let paths = Slings::new(points, centre, &longer, LIE).paths(&[0.0]);
        let corners = paths.iter().filter(|path| path.pair.is_none());
        let sides = corners.filter_map(|path| path.hook(least));
        let sides = sides.map(DVec3::normalize).filter(|side| side.z > 0.0);
        let mut found: Vec<(DVec3, Loads)> = Vec::new();
        for from in std::iter::once(DVec3::Z).chain(sides) {
            let position = on_springs(points, centre, lengths, from);
            // No sling runs through the element.
            let is_outside = |hook: DVec3| points.iter().all(|own| (hook - own).dot(out) > 0.0);
            let position = position.filter(|(hook, _)| is_outside(*hook));
            let position = position.map(|(hook, loads)| ((hook - centre).normalize(), loads));
            let is_new = |up: DVec3| found.iter().all(|(own, _)| own.distance(up) > 0.01);
            let position = position.filter(|(up, _)| is_new(*up));
            found.extend(position);
        }
        found.into_iter().map(|(_, loads)| loads).collect()
    }

    // Two cases in which only the slings that stand at 60 degrees were looked at, with one length for which more comes to a
    // sling, and one of points at unequal distances. The numbers are those of the review that found them, which let the
    // element sink as deep as the slings let it.
    #[test]
    fn longer_slings_and_slack_ones_are_counted() {
        let sloping = at(&[[0.0, 0.0, 0.0], [900.0, 0.0, -350.0]]);
        let four = at(&[
            [0.0, 0.0, 0.0],
            [0.0, 220.0, 7.0],
            [610.0, -7.0, 220.0],
            [610.0, 213.0, 227.0],
        ]);
        let uneven = at(&[
            [0.0, 0.0, 0.0],
            [0.0, 2000.0, 0.0],
            [1000.0, 0.0, 0.0],
            [1000.0, 3000.0, 0.0],
        ]);
        let cases = [
            (
                &sloping,
                [100.0, 0.0, -2800.0],
                4000.0,
                vec![107.45, 895.35],
            ),
            (
                &sloping,
                [100.0, 0.0, -2800.0],
                3500.0,
                vec![128.95, 875.34],
            ),
            (
                &four,
                [80.0, 130.0, -2300.0],
                3500.0,
                vec![646.19, 354.27, 0.0, 0.0],
            ),
            (
                &uneven,
                [200.0, 1400.0, -300.0],
                4472.1,
                vec![506.0, 202.3, 0.0, 347.9],
            ),
        ];
        for (points, centre, length, expected) in cases {
            let centre = DVec3::from_array(centre);
            let lengths = vec![length; points.len()];
            let (_, found) = on_springs(points, centre, &lengths, DVec3::Z).unwrap();
            for (pull, expected) in found.pulls.iter().zip(&expected) {
                assert!((pull * 1000.0 - expected).abs() < 0.1, "{found:?}");
            }
            // The rule gives the same for any length from this one on, or more.
            let rest = Slings::new(points, centre, &[], LIE);
            let rest = rest.at_rest(length).unwrap();
            let both = rest.pulls.iter().zip(&found.pulls);
            assert!(
                both.clone().all(|(most, own)| *most > own - 1e-4),
                "{rest:?}"
            );
            let both = rest.tilt.iter().zip(found.tilt);
            assert!(
                both.clone().all(|(most, own)| *most > own - 1e-4),
                "{rest:?}"
            );
        }
        // On long slings the line between the first two would turn until the centre is square to it. That is at
        // (100 x 900 + 2800 x 350) / (900² + 350²) = 1.15 of the way, beyond the second point, which then has all.
        let centre = DVec3::new(100.0, 0.0, -2800.0);
        assert_eq!(hanging(&sloping, centre, &[], LIE), Some(Hanging::Unequal));
        // Its points are only 220 apart. If the second sling is 220 x 90 / 2300 = 8.6 shorter than the first, the centre hangs
        // straight below the second point, and the others are slack.
        let hung = hanging(&four, DVec3::new(80.0, 130.0, -2300.0), &[], LIE);
        assert_eq!(hung, Some(Hanging::Unequal));
    }

    // Named cases of the recalculation of 2026-12-24: points, centre of gravity, lengths of the slings that differ by 10 mm,
    // and what each pulls then in the position that is worst, as an independent solver has it. In U1 and N1 that is a second
    // position beside the first, and in N4 there is none that is upright.
    #[test]
    fn slings_that_differ_by_10_mm_pull_no_more_than_is_shown() {
        type Case<'a> = (&'a str, &'a [[f64; 3]], [f64; 3], &'a [f64], &'a [f64]);
        #[rustfmt::skip]
        let cases: [Case; 12] = [
            ("U1", &[[385.4, 874.2, 0.0], [1784.6, -70.0, 0.0], [2196.9, 4490.8, 0.0], [68.9, 5365.0, 0.0]],
                [964.5, 2904.9, 222.0], &[5712.2, 5702.2, 5712.2, 5702.2], &[0.0027, 0.5245, 0.0, 0.6257]),
            ("U2", &[[0.0, 0.0, 86.5], [1955.4, 0.0, 63.6], [1955.4, 2190.0, 88.0], [0.0, 2190.0, 93.9]],
                [1438.9, 1587.3, 218.8], &[2961.1, 2971.1, 2961.1, 2971.1], &[0.2795, 0.0121, 0.8182, 0.0]),
            ("U3", &[[0.0, 0.0, -5.4], [1524.0, 0.0, -177.4], [1524.0, 3494.3, -277.4], [0.0, 3494.3, -128.6]],
                [551.2, 1588.3, -675.4], &[4781.7, 4791.7, 4781.7, 4791.7], &[0.5840, 0.0, 0.4485, 0.0574]),
            ("U4", &[[0.0, 0.0, 0.0], [1243.5, 0.0, 401.1], [1243.5, 5820.7, 81.0], [0.0, 5820.7, -320.1]],
                [481.1, 1317.9, -219.5], &[6454.3, 6464.3, 6454.3, 6464.3], &[0.7355, 0.0905, 0.2636, 0.0]),
            ("U5", &[[86.9, -449.6, 0.0], [1260.1, -462.7, 0.0], [1333.6, 2723.0, 0.0], [114.3, 2709.3, 0.0]],
                [1242.6, 145.6, -283.4], &[3420.5, 3410.5, 3420.5, 3410.5], &[0.0, 0.8503, 0.1668, 0.0711]),
            ("U6", &[[0.0, 0.0, 0.0], [1103.3, 0.0, 0.0], [1103.3, 3661.8, 0.0], [0.0, 3661.8, 0.0]],
                [1092.7, 2866.7, -278.0], &[3826.3, 3836.3, 3826.3, 3826.3], &[0.0549, 0.2077, 0.8352, 0.0]),
            ("U7", &[[0.0, 0.0, 0.0], [681.8, 2821.6, 0.0], [1426.4, 5636.9, 0.0], [0.0, 5636.9, 0.0]],
                [1182.2, 4690.5, -784.5], &[111498.4, 111498.4, 111508.4, 111498.4], &[0.1702, 0.0, 0.8228, 0.0071]),
            ("N1", &[[0.0, 618.3, 0.0], [479.5, -232.5, 0.0], [479.5, 4459.0, 0.0], [0.0, 4145.8, 0.0]],
                [371.2, 3491.2, 81.4], &[4703.9, 4693.9, 4693.9, 4693.9], &[0.1192, 0.0362, 0.0, 0.8877]),
            ("N2", &[[0.0, 0.0, 0.0], [248.7, 0.0, 0.0], [248.7, 5398.0, 0.0], [0.0, 5398.0, 0.0]],
                [77.8, 3950.8, -722.7], &[5406.4, 5406.4, 5406.4, 5416.4], &[0.3366, 0.0, 0.5114, 0.2767]),
            ("N3", &[[0.0, 0.0, 41.7], [917.5, 0.0, 45.0], [917.5, 3195.1, -14.7], [0.0, 3195.1, -37.6]],
                [915.2, 187.5, -680.8], &[10850.5, 10860.5, 10850.5, 10860.5], &[0.0448, 0.8675, 0.0914, 0.0]),
            ("N4", &[[0.0, 44.2, -15.3], [486.0, -247.9, 27.2], [486.0, 1886.1, 7.6], [0.0, 2151.4, -16.3]],
                [373.6, 903.5, 236.7], &[2478.27, 2478.27, 2488.27, 2478.27], &[]),
            ("W1", &[[0.0, 0.0, 0.0], [433.4, 0.0, 0.0]],
                [235.3, 0.0, -2002.1], &[3422.9, 3432.9], &[0.5407, 0.4613]),
        ];
        let (mut unsteady, mut top_heavy) = (Vec::new(), Vec::new());
        for (name, points, centre, lengths, pulls) in cases {
            let (points, centre) = (at(points), DVec3::from_array(centre));
            let covers = |most: &Loads, least: f64| {
                let mut both = most.pulls.iter().zip(pulls);
                both.all(|(most, real)| *most > real - least)
            };
            // The springs find both positions, and none of N4.
            let found = positions_on_springs(&points, centre, lengths, DVec3::Z);
            let count = match name {
                "U1" | "N1" => 2,
                "N4" => 0,
                _ => 1,
            };
            assert_eq!(found.len(), count, "{name}: {found:?}");
            assert!(
                count == 0 || found.iter().any(|own| covers(own, 1e-3)),
                "{name}: {found:?}"
            );
            match hanging(&points, centre, &[], LIE) {
                Some(Hanging::Known(shown)) => {
                    assert!(covers(&shown, 2e-4), "{name}: {shown:?}");
                    top_heavy.extend(shown.is_top_heavy.then_some(name));
                }
                Some(Hanging::Unsteady) => unsteady.push(name),
                other => unreachable!("{name}: {other:?}"),
            }
        }
        // In U2 the centre is above the points too, but it has one position on all slings.
        assert_eq!(unsteady, ["U1", "N1", "N4"]);
        assert_eq!(top_heavy, ["U2"]);
        // Hangs on its side: the centre is 240 beside a sloping line. On endlessly long slings it is square to the line at
        // (260 x 2000 + 103.9 x 800) / (2000² + 800²) = 0.12998 of it, 103.99 high, and that is upright by a hair. With the
        // first sling 10 shorter that place goes down by 10 x 240 / (2000² + 800²) of the line, or 0.4.
        let sloping = at(&[[0.0, 0.0, 0.0], [2000.0, 0.0, 800.0]]);
        let hung = hanging(&sloping, DVec3::new(260.0, 240.0, 103.9), &[], LIE);
        assert_eq!(hung, Some(Hanging::Unsteady));
    }

    // Two cases of the review of 2026-12-24.
    // - Slings of 205 to the lower and 195 to the upper point stand both at 60 degrees: the hook is (102.5, 0, 102.5 √3), and
    //   from the points (0, 0, 0) and (200, 0, 5 √3) that is 205 and √(97.5² + 97.5² x 3) = 195. The longest has to be as long
    //   as the shortest of one length, 200 + 5 √3 / tan 60 = 205, but not the other one. From the centre at (50, 0, -300) the
    //   hook is (52.5, 0, 477.5), 480.4 away. The moments about the first point give the second
    //   (102.5 x 477.5 - 177.5 x 52.5) x 195 / (200 x 177.5 - 8.7 x 102.5) / 480.4 = 0.4646 of the weight.
    // - A square with the centre in its plane, right between the points. Two slings across from each other hold it in any
    //   position as long as the others reach. Half a millimetre lower a push is enough, 5 lower it comes back.
    #[test]
    fn the_shortest_slings_and_a_centre_between_the_points() {
        let wall = at(&[[0.0, 0.0, 0.0], [200.0, 0.0, 5.0 * 3_f64.sqrt()]]);
        let hung = hanging(&wall, DVec3::new(50.0, 0.0, -300.0), &[], LIE);
        assert!(
            matches!(&hung, Some(Hanging::Known(own)) if own.pulls[1] > 0.4646),
            "{hung:?}"
        );
        let [a, b, c] = [1000.0, 0.0, -1000.0];
        let square = at(&[[a, b, 0.0], [b, a, 0.0], [c, b, 0.0], [b, c, 0.0]]);
        for (depth, is_steady) in [(0.0, false), (0.5, false), (5.0, true)] {
            let hung = hanging(&square, DVec3::NEG_Z * depth, &[], LIE);
            let found = matches!(hung, Some(Hanging::Known(_)));
            assert!(found == is_steady, "{depth}: {hung:?}");
        }
    }

    // Shares of the weight in thousandths, and degrees. If one of two slings is 10 longer, the line between the points turns
    // by 10 / their distance, and the centre goes to the side by that x its depth. What comes to the last digit is from a
    // plain solver that tries all lengths.
    // - Half and half: 500 / sin 60 = 577.4. With 10 mm the line turns by 10 / 2000, and 1200 lower that is 6 aside, or 3 of
    //   1000 more: 503. On the shortest slings, 2000 and 1990, the pull is 578.7.
    // - The wall and the floor of `tests/lifting.rs`: level the lever gives 576.9 and 423.1, and three points of the floor a
    //   half and 429.2 on the side of the slack one. / sin 60 that is 666.1, and 577.4. On equal slings of 60 degrees it is
    //   525.3 for the other point of the wall as it hangs, and 497.7 there. What comes straight down is more than level too,
    //   as the side that hangs lower comes nearer to the hook. With 10 mm the wall turns by 10 / 1875 more, 6.3 aside at
    //   1182.3 below: 3.4 more of 1000, so 580.3. The floor leans by 10 / 625 = 0.9 degrees more, and one of its sides gets 1.0
    //   to 2.0 more.
    // - The same floor with a corner 250 further out. The sling of that corner is slack, and it hangs over the middle of the
    //   circle through the others, or the other way round.
    // - Of points at different heights the lower one has 330 while they are level. On long slings the line between them turns
    //   level, and the higher one has 1 - (660 x 2000 - 1000 x 250) / (2000² + 250²) = 736.6. It turns by atan 0.125 = 7.1.
    //   10 mm more turn it by another 0.3 degrees, and the centre goes 5 aside: 2.5 of 1000 and a little.
    // - The same with a sling of the lower point that is meant to be 250 longer. On long slings it hangs level, with the 670 of
    //   the lever and 2.5 more for the 10 mm. On short ones 250 is too much, and it leans the other way.
    #[test]
    fn what_comes_to_each_point_at_most() {
        let wall = [[1250.0, -80.0, 2500.0], [3125.0, -80.0, 2500.0]];
        let floor = |out: f64| {
            let last = [7500.0, 3750.0 + out, 0.0];
            [
                [6875.0, 1250.0, 0.0],
                [6875.0, 3750.0, 0.0],
                [7500.0, 1250.0, 0.0],
                last,
            ]
        };
        // Points, centre, longer, loads, pulls and tilt.
        type Case<'a> = (
            &'a [[f64; 3]],
            [f64; 3],
            &'a [f64],
            &'a [f64],
            &'a [f64],
            [f64; 2],
        );
        let cases: [Case; 7] = [
            (
                &[[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0]],
                [1000.0, 0.0, -1200.0],
                &[],
                &[503.0, 503.0],
                &[578.7, 578.7],
                [0.3, 0.0],
            ),
            (
                &floor(0.0),
                [7187.5, 2500.0, -65.0],
                &[],
                &[501.2; 4],
                &[578.7; 4],
                [1.0, 0.3],
            ),
            (
                &wall,
                [2043.3, -165.4, 1317.7],
                &[],
                &[580.3, 442.7],
                &[666.1, 527.0],
                [3.2, 4.1],
            ),
            (
                &floor(0.0),
                [7143.2, 2500.0, -65.3],
                &[],
                &[502.3, 502.3, 431.6, 431.6],
                &[578.6, 578.6, 500.4, 500.4],
                [2.1, 0.3],
            ),
            (
                &floor(250.0),
                [7143.2, 2500.0, -65.3],
                &[],
                &[561.5, 500.1, 431.0, 442.0],
                &[630.2, 577.4, 495.5, 525.4],
                [13.7, 0.3],
            ),
            (
                &[[0.0, 0.0, 0.0], [2000.0, 0.0, 250.0]],
                [660.0, 0.0, -1000.0],
                &[],
                &[739.3, 330.0],
                &[773.6, 391.9],
                [7.4, 0.0],
            ),
            (
                &[[0.0, 0.0, 0.0], [2000.0, 0.0, 250.0]],
                [660.0, 0.0, -1000.0],
                &[250.0, 0.0],
                &[672.7, 347.3],
                &[773.6, 425.1],
                [7.6, 0.0],
            ),
        ];
        for (points, centre, longer, loads, pulls, tilt) in cases {
            let hung = hanging(&at(points), DVec3::from_array(centre), longer, LIE);
            let Some(Hanging::Known(own)) = hung else {
                unreachable!("{points:?}: {hung:?}");
            };
            let is_like = |own: &[f64], expected: &[f64]| {
                let mut both = own.iter().zip(expected);
                both.all(|(own, expected)| (own * 1000.0 - expected).abs() < 0.15)
            };
            let is_fine = is_like(&own.loads, loads) && is_like(&own.pulls, pulls);
            let mut leans = degrees(own.tilt).into_iter().zip(tilt);
            assert!(
                is_fine && leans.all(|(own, expected)| (own - expected).abs() < 0.06),
                "{points:?}: {own:?}"
            );
        }
    }

    // Points on rafters 800 apart and 2600 up a slope, with the centre 420 along the eaves, 1400 up the slope and 33 under the
    // plane of the points. In thousandths of the weight and degrees. The lower points get most on the shortest slings: worked
    // out by another program that looks for the highest hook. An upper one does on endlessly long ones, together with those
    // beside it and below that: level that is 420 / 800. If the slings of one side are 10 longer the line down from the hook
    // leans by 10 / 800, and on 1603 + 10 of 2600 the slope is at 38.3 degrees instead of 40. So it goes 33 x 0.0125 / cos 38.3
    // aside: 420.53 / 800 = 525.7. At 70 degrees that is 420.997 / 800.
    // From 45 degrees on the element could also hang below the plane of its points with the hook higher than its centre, but
    // then the slings would run through it.
    #[test]
    fn a_steep_element_hangs_from_its_outer_side() {
        let cases = [
            (40.0, [621.2, 525.7], [656.3, 606.2], [1.0, 2.5]),
            (45.0, [639.2, 525.7], [669.9, 606.2], [1.0, 2.9]),
            (60.0, [693.9, 525.9], [713.1, 606.2], [1.0, 4.3]),
            (70.0, [728.6, 526.2], [741.1, 606.2], [0.9, 5.6]),
        ];
        for (pitch, loads, pulls, tilt) in cases {
            let (sin, cos) = f64::to_radians(pitch).sin_cos();
            let (up, out) = (DVec3::new(0.0, cos, sin), DVec3::new(0.0, -sin, cos));
            let point = |x: f64, y: f64| DVec3::X * x + up * y;
            let points = [[0.0, 0.0], [0.0, 2600.0], [800.0, 0.0], [800.0, 2600.0]];
            let points = points.map(|[x, y]| point(x, y));
            let centre = point(420.0, 1400.0) - out * 33.0;
            let lengths = as_built(&points, centre, DVec3::X);
            let hung = hanging(
                &points,
                centre,
                &lengths,
                Lie {
                    out: Some(out),
                    ..LIE
                },
            );
            let Some(Hanging::Known(own)) = hung else {
                unreachable!("{pitch}: {hung:?}");
            };
            // Of the two lower and the two upper ones the one that gets more.
            let most =
                |all: &[f64]| [all[0].max(all[2]), all[1].max(all[3])].map(|one| one * 1000.0);
            let is_like = |own: [f64; 2], expected: [f64; 2], off: f64| {
                own.iter().zip(expected).all(|(a, b)| (a - b).abs() < off)
            };
            assert!(
                is_like(most(&own.loads), loads, 0.15)
                    && is_like(most(&own.pulls), pulls, 0.15)
                    && is_like(degrees(own.tilt), tilt, 0.06),
                "{pitch}: {own:?}"
            );
        }
    }

    /// Numbers from 0 to 1, always the same ones.
    struct Chance(u64);

    impl Chance {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (self.0 >> 33) as f64 / f64::from(1_u32 << 31)
        }

        fn between(&mut self, least: f64, most: f64) -> f64 {
            least + (most - least) * self.next()
        }

        /// Somewhere between points, often near an edge or a corner.
        fn within(&mut self, points: &[DVec3]) -> DVec3 {
            let parts: Vec<f64> = points.iter().map(|_| self.next().powi(4) + 1e-3).collect();
            let all = points.iter().zip(&parts).map(|(own, part)| *own * *part);
            all.sum::<DVec3>() / parts.iter().sum::<f64>()
        }

        fn points(&mut self, kind: usize) -> Vec<DVec3> {
            let (a, b) = (self.between(250.0, 2500.0), self.between(250.0, 6000.0));
            let corners = [[0.0, 0.0], [0.0, b], [a, 0.0], [a, b]];
            let corners = corners.map(|[x, y]| DVec3::new(x, y, 0.0));
            match kind {
                // On the plate of a gable.
                0 => {
                    let slope = self.between(-0.7, 0.7);
                    vec![DVec3::ZERO, DVec3::new(b, 0.0, b * slope)]
                }
                // The corners of a rectangle that slopes.
                1 => {
                    let (x, y) = (self.between(-0.6, 0.6), self.between(-0.1, 0.1));
                    corners
                        .map(|own| own.with_z(own.x * x + own.y * y))
                        .to_vec()
                }
                // Moved by hand on joists of a floor.
                2 => corners
                    .map(|own| own + DVec3::Y * self.between(-0.15, 0.15) * b)
                    .to_vec(),
                // Anywhere, level or at any height.
                3 => {
                    let high = if self.next() < 0.5 { 200.0 } else { 0.0 };
                    let mut aside = |most: f64| self.between(-most, most);
                    corners
                        .map(|own| own + DVec3::new(aside(0.1 * a), aside(0.1 * b), aside(high)))
                        .to_vec()
                }
                // Nearly in one line, and long.
                4 => {
                    let all = [0.0, 0.3, 0.7, 1.0].map(|share| {
                        DVec3::new(
                            self.between(0.0, 60.0),
                            share * 2.0 * b,
                            self.between(-20.0, 20.0),
                        )
                    });
                    all.to_vec()
                }
                _ => {
                    let mut place = || {
                        let level = [self.between(0.0, 4000.0), self.between(0.0, 4000.0)];
                        DVec3::new(level[0], level[1], self.between(-150.0, 150.0))
                    };
                    vec![place(), place(), place()]
                }
            }
        }

        /// Slings that somebody takes who sees 60 degrees or more at every point: with the hook anywhere over the points
        /// and as low as that lets it, or longer, up to ten times as long as the points are apart.
        fn length(&mut self, points: &[DVec3]) -> f64 {
            let foot = self.within(points);
            let aside = |point: &DVec3| (*point - foot).with_z(0.0).length();
            let hook = points
                .iter()
                .map(|point| point.z + aside(point) * 3_f64.sqrt());
            let hook = foot.with_z(hook.fold(f64::NEG_INFINITY, f64::max));
            let least = points
                .iter()
                .map(|point| point.distance(hook))
                .fold(0.0, f64::max);
            least * self.between(1.0, 10.0_f64.sqrt()).powi(2).max(1.0)
        }
    }

    // Whatever is shown holds for all slings that are steep enough and differ by up to 10 mm, by the other way of reckoning. At
    // rest no sling may pull 0.2 % more than that, and the element may not lean more than 0.2 degrees further. From wherever
    // it starts it comes to the same upright position.
    #[test]
    fn no_sling_pulls_more_than_is_shown() {
        let mut chance = Chance(1);
        let (mut known, mut above, mut settled) = (0, 0, 0);
        for number in 0..480 {
            let mut points = chance.points(number % 6);
            // Every second one that slopes hangs as it is built, up to 70 degrees, on slings that are meant to differ.
            let is_built = number % 12 == 1;
            let mut out = DVec3::Z;
            if is_built {
                let (sin, cos) = chance.between(0.0, 70.0_f64.to_radians()).sin_cos();
                out = DVec3::new(-sin, 0.0, cos);
                let steep = |own: DVec3| DVec3::new(own.x * cos, own.y, own.x * sin);
                points = points.into_iter().map(steep).collect();
            }
            let depth = 10_f64.powf(chance.between(1.3, 3.5));
            // One in five has its centre above the points.
            let is_above = number % 5 == 0;
            let depth = if is_above { depth / -10.0 } else { depth };
            let mut centre = chance.within(&points) - out * depth;
            if number % 6 == 2 {
                let [x, y] = [0.1, 0.1].map(|most| chance.between(-most, most));
                let across = points[3] - points[0];
                centre = points[0].midpoint(points[3]) + across * DVec3::new(x, y, 0.0);
                centre.z = -depth.clamp(-60.0, 180.0);
            } else if points.len() == 2 {
                centre.y += depth * chance.between(-0.1, 0.1);
            }
            let meant = if is_built {
                as_built(&points, centre, DVec3::Y)
            } else {
                vec![0.0; points.len()]
            };
            let longest = meant.iter().copied().fold(0.0, f64::max);
            let Some(Hanging::Known(shown)) = hanging(
                &points,
                centre,
                &meant,
                Lie {
                    out: is_built.then_some(out),
                    ..LIE
                },
            ) else {
                continue;
            };
            known += 1;
            above += usize::from(is_above);
            for _ in 0..2 {
                let length = chance.length(&points);
                let only_ends = chance.next() < 0.5;
                // The longest is as long as that, and the others are up to 10 mm shorter.
                let less = points.iter().map(|_| {
                    let less = chance.next();
                    SAME * if only_ends { less.round() } else { less }
                });
                let less: Vec<f64> = less.collect();
                let least = less.iter().copied().fold(SAME, f64::min);
                let length = (length - longest).max(0.0) + least;
                let lengths = less.iter().zip(&meant);
                let lengths = lengths.map(|(less, meant)| meant + length - less);
                let lengths: Vec<f64> = lengths.collect();
                let found = positions_on_springs(&points, centre, &lengths, out);
                let what = || {
                    format!(
                        "{points:?}, {centre:?}, {lengths:?}: {found:?}, but shown is {shown:?}"
                    )
                };
                assert!(found.len() < 2, "{}", what());
                for real in &found {
                    settled += 1;
                    let loads = shown.loads.iter().zip(&real.loads);
                    let mut both = loads.chain(shown.pulls.iter().zip(&real.pulls));
                    let holds = both.all(|(shown, real)| *real < shown * 1.002 + 2e-4);
                    let mut leans = degrees(shown.tilt).into_iter().zip(degrees(real.tilt));
                    let holds = holds && leans.all(|(shown, real)| real < shown + 0.2);
                    let holds = holds && (shown.is_top_heavy || !real.is_top_heavy);
                    assert!(holds, "{}", what());
                }
            }
        }
        assert!(
            known > 320 && above > 16 && settled > known * 2 - 10,
            "{known} {above} {settled}"
        );
    }
}
