//! An outline from what a tape measures: the lengths of its sides and of some diagonals. Corners count from 0 here and run
//! counter-clockwise; side `k` goes from corner `k` to the next one. Specification: `docs/specs/as-measured.md`, section 2A.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use frato_geom::DVec2;

/// A tape cannot tell a triangle that is flatter than this from a line, in mm of the lengths.
const FLAT: f64 = 0.05;
/// Sides that come closer than this meet, in mm.
const MEET: f64 = 1.0;
/// Outlines whose corners lie within this are the same one, and lengths that differ by no more fit equally well, in mm.
const SAME: f64 = 5.0;
/// A corner that is off the line of its neighbours by less than this may point either way for all that somebody sees, in mm.
const STRAIGHT: f64 = 30.0;
/// An outline that is somewhere narrower than this is no room if the same lengths give a wider one, in mm.
const NARROW: f64 = 100.0;
/// So many shapes are followed for each stretch of the outline, those that fit best.
const MAX_SHAPES: usize = 16;
/// A tape is not off by more than both of these: a share of the length, and mm.
const TOO_MUCH: (f64, f64) = (0.01, 30.0);
/// A length that has less than this share of its own error left in it is checked by no other.
const UNCHECKED: f64 = 1e-6;
/// The outline is spread as soon as no corner moves by more than this any longer, in mm.
const STILL: f64 = 1e-9;
/// Sums of squares that differ by no more than this share, and by no more than this, differ by rounding alone.
const ROUNDING: f64 = 1e-9;
/// Steps that spreading takes at most; it needs about five.
const MAX_STEPS: usize = 200;
/// What a diagonal costs that is not measured yet, and what it costs more if it may run outside or surely does.
const COSTS: [usize; 3] = [10_000, 1, 100];
/// Costs of what cannot be had.
const NEVER: usize = 1 << 40;

/// Two corners, the lower one first.
type Pair = (usize, usize);

/// A measured length between two corners, the lower one first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Taped {
    pub from: usize,
    pub to: usize,
    pub length: f64,
}

impl Taped {
    fn ends(&self) -> Pair {
        (self.from, self.to)
    }

    /// The side that it is in an outline of so many corners, if it is one.
    pub fn side(&self, count: usize) -> Option<usize> {
        if self.to - self.from == 1 {
            Some(self.from)
        } else {
            (self.to - self.from + 1 == count).then_some(self.to)
        }
    }

    /// How much longer it was measured than it is between these corners.
    pub fn off(&self, corners: &[DVec2]) -> f64 {
        let ends = corners.get(self.from).zip(corners.get(self.to));
        ends.map_or(0.0, |(from, to)| self.length - from.distance(*to))
    }

    /// Whether a tape is not off by so much.
    pub fn is_too_much(&self, off: f64) -> bool {
        let (share, least) = TOO_MUCH;
        off.abs() > least && off.abs() > share * self.length
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Wrong {
    /// So many of the diagonals count, and these would complete them.
    TooFew { count: usize, missing: Vec<Pair> },
    /// The longest one is the last. With the diagonals that help if the three corners lie nearly in one line.
    NoTriangle([Taped; 3], Vec<Pair>),
    /// The first of these sides crosses or touches the second.
    Crossing(usize, usize),
    /// No outline has these corners pointing inwards.
    NotInward,
    /// This one should be measured again first; the others make it so long.
    TooFar(Taped, f64),
    /// More than one outline fits.
    Several(Several),
    /// The lengths contradict each other.
    Astray,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Several {
    pub count: usize,
    /// Corners that point inwards in some of the outlines only.
    pub open: Vec<usize>,
    /// The corners that point inwards in one of them.
    pub example: Vec<usize>,
    /// The diagonal that decides, and whether it runs inside all of them.
    pub decides: Option<(Pair, bool)>,
}

/// The outline that the lengths give.
#[derive(Debug, Clone)]
pub(crate) struct Laid {
    /// By the lengths that settle it.
    pub corners: Vec<DVec2>,
    /// The corners in the order in which the triangles gave them.
    pub order: Vec<usize>,
    /// The diagonals that settle nothing and so check the others.
    pub checks: Vec<Taped>,
    /// With what does not fit spread over all lengths.
    pub spread: Vec<DVec2>,
}

/// Whether two diagonals cross whatever the outline looks like.
fn cross(a: Pair, b: Pair) -> bool {
    (a.0 < b.0 && b.0 < a.1 && a.1 < b.1) || (b.0 < a.0 && a.0 < b.1 && b.1 < a.1)
}

/// The triangles that cut an outline of `count` corners into the cheapest diagonals: for each pair of corners what those
/// between them cost, and the third corner of the triangle over them. A pair that is missing cannot be had.
fn triangles(
    count: usize,
    cost: impl Fn(Pair) -> usize,
    can: impl Fn([usize; 3]) -> bool,
) -> BTreeMap<Pair, (usize, usize)> {
    let mut all: BTreeMap<Pair, (usize, usize)> = BTreeMap::new();
    for span in 1..count {
        for from in 0..count - span {
            let to = from + span;
            if span == 1 {
                all.insert((from, to), (0, from));
                continue;
            }
            let of = |pair| all.get(&pair).map_or(NEVER, |(cost, _)| *cost);
            // The last corner that serves goes first, so that new diagonals start at corner 1.
            let thirds = (from + 1..to)
                .rev()
                .filter(|third| can([from, *third, to]))
                .map(|third| (of((from, third)) + of((third, to)), third));
            let best = thirds.min_by_key(|(cost, _)| *cost);
            let is_side = span == count - 1;
            let own = if is_side { 0 } else { cost((from, to)) };
            if let Some((below, third)) = best.filter(|(below, _)| below + own < NEVER) {
                all.insert((from, to), (below + own, third));
            }
        }
    }
    all
}

/// The diagonals of these triangles.
fn diagonals_of(count: usize, triangles: &BTreeMap<Pair, (usize, usize)>) -> Vec<Pair> {
    let mut found = Vec::new();
    let mut open = vec![(0, count - 1)];
    while let Some((from, to)) = open.pop() {
        let Some((_, third)) = triangles.get(&(from, to)).filter(|_| to - from > 1) else {
            continue;
        };
        for part in [(from, *third), (*third, to)] {
            if part.1 - part.0 > 1 {
                found.push(part);
                open.push(part);
            }
        }
    }
    found.sort_unstable();
    found
}

/// What was measured.
struct Survey<'a> {
    count: usize,
    lengths: BTreeMap<Pair, f64>,
    /// In the order in which they were given.
    diagonals: &'a [Taped],
    /// The corners that point inwards, if somebody said so.
    inward: Option<&'a BTreeSet<usize>>,
}

/// A way to lay the corners of a stretch of the outline: the first at the origin, the last on the X axis.
#[derive(Debug, Clone)]
struct Shape {
    /// The squares of what the diagonals within are off that settle nothing.
    misfit: f64,
    settling: Vec<Pair>,
    corners: Vec<DVec2>,
}

/// An outline with what does not fit spread over all lengths.
struct Fit {
    shape: Shape,
    spread: Vec<DVec2>,
    /// The squares of what is left, and the most of it.
    squares: f64,
    most: f64,
}

/// How far a corner stands out from the line of its neighbours, less than 0 if it points inwards.
fn outwards(before: DVec2, corner: DVec2, after: DVec2) -> f64 {
    let twice = (corner - before).perp_dot(after - corner);
    twice / before.distance(after).max(f64::MIN_POSITIVE)
}

fn all_outwards(corners: &[DVec2]) -> Vec<f64> {
    let before = corners.iter().cycle().skip(corners.len().max(1) - 1);
    let after = corners.iter().cycle().skip(1);
    let three = before.zip(corners).zip(after);
    three.map(|((a, b), c)| outwards(*a, *b, *c)).collect()
}

fn inward_of(corners: &[DVec2]) -> BTreeSet<usize> {
    let all = all_outwards(corners).into_iter().enumerate();
    all.filter_map(|(corner, out)| (out < 0.0).then_some(corner))
        .collect()
}

/// Whether all corners of one outline lie at those of the other.
fn same(a: &[DVec2], b: &[DVec2], within: f64) -> bool {
    a.iter().zip(b).all(|(a, b)| a.distance(*b) < within)
}

/// Twice the area.
fn doubled_area(corners: &[DVec2]) -> f64 {
    let nexts = corners.iter().cycle().skip(1);
    corners.iter().zip(nexts).map(|(a, b)| a.perp_dot(*b)).sum()
}

/// Whether two stretches of sides that share a corner meet anywhere else.
fn collide(left: &[DVec2], right: &[DVec2]) -> bool {
    let last = left.len().saturating_sub(2);
    left.windows(2).enumerate().any(|(at, own)| {
        right.windows(2).enumerate().any(|(place, other)| {
            let (&[a, b], &[c, d]) = (own, other) else {
                return false;
            };
            if at == last && place == 0 {
                beside(a, (c, d)).min(beside(d, (a, b))) < MEET
            } else {
                meet((a, b), (c, d))
            }
        })
    })
}

fn is_narrow(corners: &[DVec2]) -> bool {
    let count = corners.len();
    let nexts = corners.iter().enumerate().cycle().skip(1);
    let mut sides = corners.iter().enumerate().zip(nexts);
    sides.any(|((i, a), (j, b))| {
        let others = corners.iter().enumerate().take(count);
        let mut others = others.filter(|(k, _)| *k != i && *k != j);
        others.any(|(_, corner)| beside(*corner, (*a, *b)) < NARROW)
    })
}

impl Survey<'_> {
    fn length(&self, a: usize, b: usize) -> Option<f64> {
        self.lengths.get(&(a.min(b), a.max(b))).copied()
    }

    /// Whether three lengths make a triangle, if all three are there.
    fn is_triangle(&self, [a, b, c]: [usize; 3]) -> bool {
        let three = [self.length(a, b), self.length(b, c), self.length(a, c)];
        let known: Vec<f64> = three.into_iter().flatten().collect();
        let longest = known.iter().copied().fold(0.0, f64::max);
        known.len() < 3 || known.iter().sum::<f64>() - 2.0 * longest >= FLAT
    }

    fn is_given(&self, pair: Pair) -> bool {
        self.lengths.contains_key(&pair)
    }

    /// What it costs to measure a diagonal. If corners point inwards, those from there come first, and none that cuts off
    /// nothing but such corners: it runs outside.
    fn cost(&self, pair: Pair) -> usize {
        if self.is_given(pair) {
            return 0;
        }
        let [own, unsure, outside] = COSTS;
        let Some(inward) = self.inward.filter(|inward| !inward.is_empty()) else {
            return own;
        };
        let (from, to) = pair;
        let is_in = |corner: usize| inward.contains(&corner);
        let is_from_there = is_in(from) || is_in(to);
        let is_outside =
            (from + 1..to).all(is_in) || (to + 1..self.count).chain(0..from).all(is_in);
        own + if is_from_there { 0 } else { unsure } + if is_outside { outside } else { 0 }
    }

    /// The diagonals still to be measured. Triangles that are none settle nothing if `is_strict`.
    fn missing(&self, is_strict: bool) -> Vec<Pair> {
        let can = |three| !is_strict || self.is_triangle(three);
        let cut = triangles(self.count, |pair| self.cost(pair), can);
        let mut missing = diagonals_of(self.count, &cut);
        missing.retain(|pair| !self.is_given(*pair));
        missing
    }

    /// The first of the diagonals, as they were given, that cut the outline into triangles without crossing each other.
    fn first_settling(&self, is_strict: bool) -> Vec<Pair> {
        let mut held: Vec<Pair> = Vec::new();
        for own in self.diagonals {
            let own = own.ends();
            if held.iter().any(|other| cross(*other, own)) {
                continue;
            }
            held.push(own);
            let is_free = |pair| held.iter().all(|other| !cross(*other, pair));
            let cost = |pair| usize::from(!(self.is_given(pair) && is_free(pair)));
            let can = |three| !is_strict || self.is_triangle(three);
            let whole = triangles(self.count, cost, can);
            if whole
                .get(&(0, self.count - 1))
                .is_none_or(|(cost, _)| *cost > 0)
            {
                held.pop();
            }
        }
        held
    }

    /// Lays the triangles between these diagonals one after the other, corner 1 at the origin and side 1 along X. Each lies
    /// as it does in the outline `like`, without one the corners of all count counter-clockwise. With the corners in the
    /// order in which they came, or the first three lengths that make no triangle.
    fn lay(
        &self,
        settling: &[Pair],
        like: Option<&[DVec2]>,
    ) -> Result<(Vec<DVec2>, Vec<usize>), [Taped; 3]> {
        let count = self.count;
        let between = |a: usize, b: usize| {
            let (from, to) = (a.min(b), a.max(b));
            let length = self.length(a, b).unwrap_or_default();
            Taped { from, to, length }
        };
        // Counted from corner 2, the outline ends with corner 1, and side 1 is the one that closes it.
        let own = |place: usize| (place + 1) % count;
        let cost = |(a, b): Pair| {
            let pair = (own(a).min(own(b)), own(a).max(own(b)));
            let is_side = between(pair.0, pair.1).side(count).is_some();
            usize::from(!is_side && !settling.contains(&pair))
        };
        let cut = triangles(count, cost, |_| true);
        let first = self.length(0, 1).unwrap_or_default();
        let mut places = BTreeMap::from([(0, DVec2::ZERO), (1, DVec2::new(first, 0.0))]);
        let mut order = vec![0, 1];
        let mut open = VecDeque::from([(0, count - 1)]);
        while let Some((from, to)) = open.pop_front() {
            let Some((_, apex)) = cut.get(&(from, to)).filter(|_| to - from > 1) else {
                continue;
            };
            let (a, b, c) = (own(to), own(from), own(*apex));
            if !self.is_triangle([a, b, c]) {
                let mut three = [between(a, b), between(b, c), between(a, c)];
                // Sides go first when they are told, and the longest goes last.
                three.sort_by_key(|own| match own.side(count) {
                    Some(side) => (0, side, 0),
                    None => (1, own.from, own.to),
                });
                let longest = three.iter().map(|own| own.length).fold(0.0, f64::max);
                let last = three.iter().rposition(|own| own.length == longest);
                if let Some(rest) = last.and_then(|last| three.get_mut(last..)) {
                    rest.rotate_left(1);
                }
                return Err(three);
            }
            let is_turned = like.is_some_and(|like| {
                let three = like.get(a).zip(like.get(b)).zip(like.get(c));
                three.is_some_and(|((a, b), c)| (*b - *a).perp_dot(*c - *a) < 0.0)
            });
            if let (Some(at_a), Some(at_b)) = (places.get(&a), places.get(&b)) {
                let lengths = (between(a, c).length, between(b, c).length);
                let place = if is_turned {
                    third(*at_b, *at_a, lengths.1, lengths.0)
                } else {
                    third(*at_a, *at_b, lengths.0, lengths.1)
                };
                places.insert(c, place);
                order.push(c);
            }
            open.extend([(from, *apex), (*apex, to)]);
        }
        Ok((places.into_values().collect(), order))
    }

    /// Whether a corner may stand out so far, by what was said about the corners.
    fn may_stand(&self, corner: usize, out: f64) -> bool {
        self.inward
            .is_none_or(|inward| out.abs() < STRAIGHT || (out < 0.0) == inward.contains(&corner))
    }

    /// Whether a whole outline is one: no sides cross, its corners count counter-clockwise, and it is as it was said.
    fn is_outline(&self, corners: &[DVec2]) -> bool {
        let mut out = all_outwards(corners).into_iter().enumerate();
        doubled_area(corners) > 0.0
            && out.all(|(corner, out)| self.may_stand(corner, out))
            && crossing(corners).is_none()
    }

    /// The outlines whose diagonals fit best, whatever of them settle it, and whether one was left out that fits as well.
    ///
    /// A stretch of the outline between two corners with a known distance is a triangle with two shorter stretches on it, on
    /// either side. So the shapes of all stretches come from those of the shorter ones, and what the diagonals within are off
    /// only grows. Only the best [`MAX_SHAPES`] of each stretch are followed.
    fn shapes(&self) -> (Vec<Shape>, bool) {
        let mut all: BTreeMap<Pair, Vec<Shape>> = BTreeMap::new();
        let mut is_cut = false;
        for span in 1..self.count {
            for from in 0..self.count - span {
                let to = from + span;
                let Some(base) = self.length(from, to) else {
                    continue;
                };
                if span == 1 {
                    let own = Shape {
                        misfit: 0.0,
                        settling: Vec::new(),
                        corners: vec![DVec2::ZERO, DVec2::new(base, 0.0)],
                    };
                    all.insert((from, to), vec![own]);
                    continue;
                }
                let mut best = Best::default();
                for apex in from + 1..to {
                    let sides = self.length(from, apex).zip(self.length(apex, to));
                    let parts = all.get(&(from, apex)).zip(all.get(&(apex, to)));
                    if let (Some(sides), Some(parts)) = (sides, parts)
                        && self.is_triangle([from, apex, to])
                    {
                        self.join([from, apex, to], base, sides, parts, &mut best);
                    }
                }
                is_cut |= best.is_cut;
                all.insert((from, to), best.shapes);
            }
        }
        let whole = all.remove(&(0, self.count - 1)).unwrap_or_default();
        (whole, is_cut)
    }

    /// Lays the shapes of two stretches on the triangle between their ends.
    fn join(
        &self,
        [from, apex, to]: [usize; 3],
        base: f64,
        (left, right): (f64, f64),
        (lefts, rights): (&Vec<Shape>, &Vec<Shape>),
        best: &mut Best,
    ) {
        let end = DVec2::new(base, 0.0);
        // The diagonals from one stretch to the other, as places in both.
        let over = self.diagonals.iter().filter(|own| {
            (from..apex).contains(&own.from)
                && (apex + 1..=to).contains(&own.to)
                && own.ends() != (from, to)
        });
        let mut over: Vec<Taped> = over
            .map(|own| Taped {
                from: own.from - from,
                to: own.to - apex,
                length: own.length,
            })
            .collect();
        over.sort_by_key(Taped::ends);
        let new: Vec<Pair> = [(from, apex), (apex, to)]
            .into_iter()
            .filter(|pair| pair.1 - pair.0 > 1)
            .collect();
        let above = third(DVec2::ZERO, end, left, right);
        for top in [DVec2::new(above.x, -above.y), above] {
            let place = |shapes: &[Shape], at: DVec2, way: DVec2| -> Vec<Vec<DVec2>> {
                let turned = shapes.iter().map(|shape| {
                    let corners = shape.corners.iter();
                    corners.map(|corner| at + way.rotate(*corner)).collect()
                });
                turned.collect()
            };
            let placed_lefts = place(lefts, DVec2::ZERO, top / left);
            let placed_rights = place(rights, top, (end - top) / right);
            for (own, a) in lefts.iter().zip(&placed_lefts) {
                for (other, b) in rights.iter().zip(&placed_rights) {
                    let mut misfit = own.misfit + other.misfit;
                    for length in &over {
                        if misfit > best.limit() {
                            break;
                        }
                        let ends = a.get(length.from).zip(b.get(length.to));
                        misfit +=
                            ends.map_or(0.0, |(p, q)| (length.length - p.distance(*q)).powi(2));
                    }
                    if misfit > best.limit() {
                        continue;
                    }
                    let neighbours = a.iter().rev().nth(1).zip(b.get(1));
                    let out = neighbours.map_or(0.0, |(p, q)| outwards(*p, top, *q));
                    if !self.may_stand(apex, out) || collide(a, b) {
                        continue;
                    }
                    let corners: Vec<DVec2> = a.iter().chain(b.iter().skip(1)).copied().collect();
                    if corners.len() == self.count && !self.is_outline(&corners) {
                        continue;
                    }
                    let settling = own.settling.iter().chain(&other.settling).chain(&new);
                    let mut settling: Vec<Pair> = settling.copied().collect();
                    settling.sort_unstable();
                    best.take(Shape {
                        misfit,
                        settling,
                        corners,
                    });
                }
            }
        }
    }

    /// The outline of these lengths.
    fn outline(&self) -> Result<Laid, Wrong> {
        let missing = self.missing(false);
        if !missing.is_empty() {
            let count = self.count.saturating_sub(3 + missing.len());
            return Err(Wrong::TooFew { count, missing });
        }
        let mut lengths: Vec<Taped> = self.lengths.iter().map(taped).collect();
        lengths.sort_by_key(|own| (own.side(self.count).is_none(), own.ends()));
        let (shapes, is_cut) = self.shapes();
        if shapes.is_empty() {
            return Err(self.why_none());
        }
        let mut fits = self.fits(shapes, &lengths);
        fits.sort_by(|a, b| a.squares.total_cmp(&b.squares));
        let best = fits.first().ok_or(Wrong::Astray)?;
        if let Some((own, made)) = suspect(&best.spread, &lengths) {
            return Err(Wrong::TooFar(own, made));
        }
        let equal: Vec<&Fit> = fits
            .iter()
            .filter(|own| own.most <= best.most + SAME)
            .collect();
        let settling = &best.shape.settling;
        let is_checked = |pair: &Pair| self.diagonals.iter().any(|own| cross(own.ends(), *pair));
        // A part that no diagonal ties to the rest may be folded over, and one of its shapes may have been left out.
        let is_unsure = is_cut && !settling.iter().all(is_checked);
        if equal.len() > 1 || is_unsure {
            return Err(Wrong::Several(self.several(&equal)));
        }
        let turned = self.lay(settling, Some(&best.spread));
        let (corners, order) = turned.map_err(|three| Wrong::NoTriangle(three, Vec::new()))?;
        // Of two sets that come to the same the one that was given first counts.
        let checks_of = |set: &[Pair]| -> Vec<Taped> {
            let checks = lengths.iter().filter(|own| own.side(self.count).is_none());
            let checks = checks.filter(|own| !set.contains(&own.ends()));
            checks.copied().collect()
        };
        let most = |set: &[Pair], corners: &[DVec2]| {
            let offs = checks_of(set);
            offs.iter()
                .map(|own| own.off(corners).abs())
                .fold(0.0, f64::max)
        };
        let first = self.first_settling(true);
        let own = self.lay(&first, Some(&best.spread)).ok();
        let own = own.filter(|(other, _)| {
            same(other, &corners, SAME) && most(&first, other) <= most(settling, &corners) + SAME
        });
        let (settling, (corners, order)) = match own {
            Some(own) => (&first, own),
            None => (settling, (corners, order)),
        };
        Ok(Laid {
            corners,
            order,
            checks: checks_of(settling),
            spread: best.spread.clone(),
        })
    }

    /// Spreads what does not fit in each of these shapes, and leaves out what then is the same.
    fn fits(&self, shapes: Vec<Shape>, lengths: &[Taped]) -> Vec<Fit> {
        let mut fits: Vec<Fit> = Vec::new();
        for shape in shapes {
            let corners = laid_along(&shape.corners);
            let is_there = |fits: &[Fit], corners: &[DVec2]| {
                fits.iter().any(|own| same(&own.spread, corners, SAME))
            };
            if is_there(&fits, &corners) {
                continue;
            }
            let Some(spread) = spread(&corners, lengths) else {
                continue;
            };
            if doubled_area(&spread) <= 0.0
                || crossing(&spread).is_some()
                || is_there(&fits, &spread)
            {
                continue;
            }
            let offs = lengths.iter().map(|own| own.off(&spread).abs());
            fits.push(Fit {
                squares: offs.clone().map(|off| off * off).sum(),
                most: offs.fold(0.0, f64::max),
                shape,
                spread,
            });
        }
        // A corner nearly in line with its neighbours may point either way. If one outline is just as it was said, the same
        // one with this corner on the other side is out.
        if let Some(inward) = self.inward {
            let is_said = |own: &Fit| inward_of(&own.spread) == *inward;
            let said: Vec<Vec<DVec2>> = fits
                .iter()
                .filter(|own| is_said(own))
                .map(|own| own.spread.clone())
                .collect();
            let is_near = |own: &Fit| {
                said.iter()
                    .any(|other| same(&own.spread, other, 2.0 * STRAIGHT))
            };
            fits.retain(|own| is_said(own) || !is_near(own));
        }
        if fits.iter().any(|own| !is_narrow(&own.spread)) {
            fits.retain(|own| !is_narrow(&own.spread));
        }
        fits
    }

    /// Why no outline comes out, although there are enough diagonals.
    fn why_none(&self) -> Wrong {
        let first = self.first_settling(true);
        if first.len() + 3 < self.count {
            let three = self.lay(&self.first_settling(false), None);
            return three.map_or_else(
                |three| {
                    let [a, b, longest] = &three;
                    let is_near = !longest.is_too_much(longest.length - a.length - b.length);
                    let help = if is_near {
                        self.missing(true)
                    } else {
                        Vec::new()
                    };
                    Wrong::NoTriangle(three, help)
                },
                |_| Wrong::Astray,
            );
        }
        let laid = self.lay(&first, None).ok();
        match laid.and_then(|(corners, _)| crossing(&corners)) {
            Some((a, b)) => Wrong::Crossing(a, b),
            None if self.inward.is_some() => Wrong::NotInward,
            None => Wrong::Astray,
        }
    }

    /// What decides between these outlines.
    fn several(&self, fits: &[&Fit]) -> Several {
        let inward: Vec<BTreeSet<usize>> = fits.iter().map(|own| inward_of(&own.spread)).collect();
        let is_open = |corner: &usize| {
            let mut own = inward.iter().map(|own| own.contains(corner));
            let first = own.next();
            own.any(|other| Some(other) != first)
        };
        let outlines: Vec<&[DVec2]> = fits.iter().map(|own| own.spread.as_slice()).collect();
        let pairs =
            (0..self.count).flat_map(|from| (from + 2..self.count).map(move |to| (from, to)));
        let new = pairs.filter(|pair| *pair != (0, self.count - 1) && !self.is_given(*pair));
        let rated = new.map(|(from, to)| {
            let own = Taped {
                from,
                to,
                length: 0.0,
            };
            let mut lengths: Vec<f64> = outlines.iter().map(|own_of| -own.off(own_of)).collect();
            lengths.sort_by(f64::total_cmp);
            let steps = lengths.windows(2).map(|two| match two {
                [a, b] => b - a,
                _ => 0.0,
            });
            let least = steps.clone().fold(f64::INFINITY, f64::min);
            let widest: f64 = steps.sum();
            let is_inside = outlines.iter().all(|own| runs_inside(own, (from, to)));
            let is_deciding = least > 2.0 * SAME;
            (
                (from, to),
                is_deciding,
                is_inside,
                if is_deciding { least } else { widest },
            )
        });
        let decides = rated.reduce(|best, own| {
            let rank = |(_, is_deciding, is_inside, _): &(Pair, bool, bool, f64)| {
                (*is_deciding, *is_inside)
            };
            let is_better = rank(&own)
                .cmp(&rank(&best))
                .then(own.3.total_cmp(&best.3))
                .is_gt();
            if is_better { own } else { best }
        });
        Several {
            count: fits.len(),
            open: (0..self.count).filter(is_open).collect(),
            example: inward
                .iter()
                .find(|own| !own.is_empty())
                .map(|own| own.iter().copied().collect())
                .unwrap_or_default(),
            decides: decides.map(|(pair, _, is_inside, _)| (pair, is_inside)),
        }
    }
}

/// The best shapes of a stretch.
#[derive(Default)]
struct Best {
    shapes: Vec<Shape>,
    /// Whether one was left out that fits as well as the best.
    is_cut: bool,
}

impl Best {
    /// Shapes that fit worse than this are of no use.
    fn limit(&self) -> f64 {
        let worst = self.shapes.get(MAX_SHAPES - 1);
        let first = self.shapes.first();
        let (Some(worst), Some(first)) = (worst, first) else {
            return f64::INFINITY;
        };
        worst.misfit.max((first.misfit.sqrt() + SAME).powi(2))
    }

    fn take(&mut self, new: Shape) {
        // The same shape by other diagonals is there once, as it fits best.
        let twin = self
            .shapes
            .iter()
            .position(|own| same(&own.corners, &new.corners, MEET));
        if let Some(twin) = twin {
            if self
                .shapes
                .get(twin)
                .is_some_and(|own| own.misfit <= new.misfit)
            {
                return;
            }
            self.shapes.remove(twin);
        }
        let place = self.shapes.partition_point(|own| {
            let order = own.misfit.total_cmp(&new.misfit);
            order.then_with(|| own.settling.cmp(&new.settling)).is_le()
        });
        self.shapes.insert(place, new);
        if self.shapes.len() > MAX_SHAPES {
            let first = self.shapes.first().map_or(0.0, |own| own.misfit.sqrt());
            let out = self.shapes.pop();
            self.is_cut |= out.is_some_and(|out| out.misfit.sqrt() <= first + SAME);
        }
    }
}

fn taped((pair, length): (&Pair, &f64)) -> Taped {
    Taped {
        from: pair.0,
        to: pair.1,
        length: *length,
    }
}

/// The same outline with corner 1 at the origin and side 1 along X.
fn laid_along(corners: &[DVec2]) -> Vec<DVec2> {
    let first = corners.first().copied().unwrap_or_default();
    let second = corners.get(1).copied().unwrap_or(DVec2::X);
    let way = (second - first).normalize_or(DVec2::X);
    let back = DVec2::new(way.x, -way.y);
    corners
        .iter()
        .map(|corner| back.rotate(*corner - first))
        .collect()
}

/// The third corner of a triangle, to the left of the way from `a` to `b`.
fn third(a: DVec2, b: DVec2, from_a: f64, from_b: f64) -> DVec2 {
    let base = a.distance(b);
    let along = (base * base + from_a * from_a - from_b * from_b) / (2.0 * base);
    let across = (from_a * from_a - along * along).max(0.0).sqrt();
    let way = (b - a) / base;
    a + way * along + way.perp() * across
}

/// The outline of these sides and diagonals, each diagonal once. `inward` are the corners that point into the room, if
/// that is known.
pub(crate) fn lay(
    sides: &[f64],
    diagonals: &[Taped],
    inward: Option<&BTreeSet<usize>>,
) -> Result<Laid, Wrong> {
    let lengths = all_lengths(sides, diagonals).into_iter();
    let survey = Survey {
        count: sides.len(),
        lengths: lengths.map(|own| (own.ends(), own.length)).collect(),
        diagonals,
        inward,
    };
    survey.outline()
}

/// The sides and these diagonals as lengths between corners.
pub(crate) fn all_lengths(sides: &[f64], diagonals: &[Taped]) -> Vec<Taped> {
    let count = sides.len().max(1);
    let own = sides.iter().enumerate().map(|(side, length)| {
        let next = (side + 1) % count;
        Taped {
            from: side.min(next),
            to: side.max(next),
            length: *length,
        }
    });
    own.chain(diagonals.iter().copied()).collect()
}

fn beside(point: DVec2, (from, to): (DVec2, DVec2)) -> f64 {
    let way = to - from;
    let along =
        ((point - from).dot(way) / way.length_squared().max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    point.distance(from + way * along)
}

/// Whether two stretches cross or come as close as [`MEET`].
fn meet(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> bool {
    let apart = |(from, to): (DVec2, DVec2), other: (DVec2, DVec2)| {
        let way = to - from;
        way.perp_dot(other.0 - from) * way.perp_dot(other.1 - from) < 0.0
    };
    let near = [
        beside(a.0, b),
        beside(a.1, b),
        beside(b.0, a),
        beside(b.1, a),
    ];
    apart(a, b) && apart(b, a) || near.iter().any(|gap| *gap < MEET)
}

/// Two sides of the outline that cross or touch, the later one first. Neighbours do if one folds back on the other.
pub(crate) fn crossing(corners: &[DVec2]) -> Option<(usize, usize)> {
    let nexts = corners.iter().cycle().skip(1);
    let sides: Vec<(DVec2, DVec2)> = corners.iter().copied().zip(nexts.copied()).collect();
    let count = sides.len();
    let pairs = sides.iter().enumerate().flat_map(|(later, side)| {
        let before = sides.iter().enumerate().take(later);
        before.map(move |(earlier, other)| ((later, *side), (earlier, *other)))
    });
    let mut pairs = pairs.filter(|((later, a), (earlier, b))| {
        // `a` begins where `b` ends, or, for the last side and the first, the other way round.
        if later - earlier == 1 {
            beside(a.1, *b).min(beside(b.0, *a)) < MEET
        } else if later - earlier == count - 1 {
            beside(a.0, *b).min(beside(b.1, *a)) < MEET
        } else {
            meet(*a, *b)
        }
    });
    pairs
        .next()
        .map(|((later, _), (earlier, _))| (later, earlier))
}

/// Whether the diagonal between these corners runs inside the outline.
fn runs_inside(corners: &[DVec2], (from, to): (usize, usize)) -> bool {
    let (Some(a), Some(b)) = (corners.get(from), corners.get(to)) else {
        return false;
    };
    let count = corners.len();
    let nexts = corners.iter().enumerate().cycle().skip(1);
    let mut sides = corners.iter().enumerate().zip(nexts);
    let is_clear = sides.all(|((i, p), (j, q))| {
        [i, j].iter().any(|end| *end == from || *end == to) || !meet((*a, *b), (*p, *q))
    });
    let middle = (*a + *b) / 2.0;
    let sides = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .take(count);
    let hits = sides.filter(|(p, q)| {
        (p.y > middle.y) != (q.y > middle.y)
            && middle.x < p.x + (q.x - p.x) * (middle.y - p.y) / (q.y - p.y)
    });
    is_clear && hits.count() % 2 == 1
}

/// The diagonal inside the outline that would check the most of those that settle it.
pub(crate) fn best_check(corners: &[DVec2], held: &[Taped]) -> Option<(usize, usize)> {
    let count = corners.len();
    let all = (0..count).flat_map(|from| (from + 2..count).map(move |to| (from, to)));
    let all = all.filter(|pair| *pair != (0, count - 1));
    let crossed = all.filter_map(|pair| {
        let crossed = held.iter().filter(|own| cross(own.ends(), pair)).count();
        (crossed > 0 && runs_inside(corners, pair)).then_some((crossed, pair))
    });
    // The first of those that cross equally many.
    let best = crossed.max_by_key(|(crossed, pair)| (*crossed, std::cmp::Reverse(*pair)));
    best.map(|(_, pair)| pair)
}

/// Solves linear equations; each row holds its right sides behind the `rows.len()` factors. With the solutions as rows.
fn solve(mut rows: Vec<Vec<f64>>) -> Option<Vec<Vec<f64>>> {
    let count = rows.len();
    for column in 0..count {
        let below = rows.iter().enumerate().skip(column);
        let sizes = below.filter_map(|(place, row)| Some((place, row.get(column)?.abs())));
        let (best, size) = sizes.max_by(|(_, a), (_, b)| a.total_cmp(b))?;
        if !size.is_normal() {
            return None;
        }
        rows.swap(column, best);
        let pivot = rows.get(column)?.clone();
        let head = *pivot.get(column)?;
        for (place, row) in rows.iter_mut().enumerate() {
            if place != column {
                let times = row.get(column)? / head;
                let pairs = row.iter_mut().zip(&pivot).skip(column);
                pairs.for_each(|(own, other)| *own -= times * other);
            }
        }
    }
    let solved = rows.iter().enumerate();
    solved
        .map(|(place, row)| {
            let head = row.get(place)?;
            Some(row.iter().skip(count).map(|own| own / head).collect())
        })
        .collect()
}

/// Which unknown a coordinate is; corner 1 and the direction of side 1 are fixed.
fn unknown(corner: usize, axis: usize) -> Option<usize> {
    match (corner, axis) {
        (0, _) | (1, 1) => None,
        (1, _) => Some(0),
        _ => Some(2 * corner - 3 + axis),
    }
}

/// How the length between two corners changes with each unknown.
fn slopes(own: &Taped, corners: &[DVec2]) -> Option<Vec<(usize, f64)>> {
    let (from, to) = (corners.get(own.from)?, corners.get(own.to)?);
    let way = (*to - *from).normalize_or_zero();
    let slopes = [
        (unknown(own.from, 0), -way.x),
        (unknown(own.from, 1), -way.y),
        (unknown(own.to, 0), way.x),
        (unknown(own.to, 1), way.y),
    ];
    let slopes = slopes.into_iter();
    Some(
        slopes
            .filter_map(|(place, slope)| Some((place?, slope)))
            .collect(),
    )
}

/// The normal equations of these lengths, with so many empty columns behind the factors.
fn equations(corners: &[DVec2], lengths: &[Taped], columns: usize) -> Option<Vec<Vec<f64>>> {
    let size = (2 * corners.len()).checked_sub(3)?;
    let mut rows = vec![vec![0.0; size + columns]; size];
    for own in lengths {
        let slopes = slopes(own, corners)?;
        for (place, slope) in &slopes {
            let row = rows.get_mut(*place)?;
            for (other, by) in &slopes {
                *row.get_mut(*other)? += slope * by;
            }
        }
    }
    Some(rows)
}

/// Moves the corners so that the squares of what the lengths are off become as small as they can. None if that comes to no end.
fn spread(corners: &[DVec2], lengths: &[Taped]) -> Option<Vec<DVec2>> {
    let sum =
        |corners: &[DVec2]| -> f64 { lengths.iter().map(|own| own.off(corners).powi(2)).sum() };
    let mut now = corners.to_vec();
    let mut damping = 1e-9;
    for _ in 0..MAX_STEPS {
        let mut rows = equations(&now, lengths, 1)?;
        for own in lengths {
            for (place, slope) in slopes(own, &now)? {
                *rows.get_mut(place)?.last_mut()? += slope * own.off(&now);
            }
        }
        for (place, row) in rows.iter_mut().enumerate() {
            *row.get_mut(place)? *= 1.0 + damping;
        }
        let step: Vec<f64> = solve(rows)?.into_iter().flatten().collect();
        let moved = now.iter().enumerate().map(|(corner, at)| {
            let by = |axis| unknown(corner, axis).and_then(|place| step.get(place));
            *at + DVec2::new(*by(0).unwrap_or(&0.0), *by(1).unwrap_or(&0.0))
        });
        let moved: Vec<DVec2> = moved.collect();
        let widest = step
            .iter()
            .fold(0.0_f64, |widest, own| widest.max(own.abs()));
        if !widest.is_finite() {
            return None;
        }
        if widest < STILL {
            return Some(moved);
        }
        if sum(&moved) <= sum(&now) * (1.0 + ROUNDING) + ROUNDING {
            now = moved;
            damping = (damping / 10.0).max(1e-12);
        } else {
            damping = (damping * 100.0).max(1e-6);
        }
    }
    None
}

/// For each length the share of its own error that is left in what it is off after spreading: 0 if no other length checks it.
fn shares_left(corners: &[DVec2], lengths: &[Taped]) -> Option<Vec<f64>> {
    let size = (2 * corners.len()).checked_sub(3)?;
    let mut rows = equations(corners, lengths, size)?;
    for (place, row) in rows.iter_mut().enumerate() {
        *row.get_mut(size + place)? = 1.0;
    }
    let inverse = solve(rows)?;
    let shares = lengths.iter().map(|own| {
        let slopes = slopes(own, corners)?;
        let mut taken = 0.0;
        for (place, slope) in &slopes {
            for (other, by) in &slopes {
                taken += slope * by * inverse.get(*place)?.get(*other)?;
            }
        }
        Some(1.0 - taken)
    });
    shares.collect()
}

/// The length to measure again first, and what the others make it, if it is further off them than a tape is.
///
/// Spreading hides an error: of 200 in a diagonal of four corners about 50 are left in each length. So each length is held
/// against the outline of all others; what it is off there is what is left in it, divided by its share. A length in which
/// little is left gets a large number by any small error of the others, so the suspect is the one with the most left for its
/// share, off / √share, as for an error of measuring that is equal for all. With a single check that is the same for all
/// lengths; then the one with the largest share speaks for them, which explains the misfit with the smallest error.
fn suspect(corners: &[DVec2], lengths: &[Taped]) -> Option<(Taped, f64)> {
    let shares = shares_left(corners, lengths)?;
    let rated = lengths.iter().enumerate().zip(shares);
    let rated = rated.filter(|(_, share)| *share > UNCHECKED);
    let rated: Vec<(usize, Taped, f64, f64)> = rated
        .map(|((place, own), share)| {
            let off = own.off(corners);
            (place, *own, share, off.abs() / share.sqrt())
        })
        .collect();
    let most = rated.iter().map(|own| own.3).fold(0.0, f64::max);
    let equal = rated.iter().filter(|own| own.3 >= most * (1.0 - 1e-6));
    let (place, own, share, _) = equal.max_by(|a, b| a.2.total_cmp(&b.2))?;
    let off = own.off(corners) / share;
    if !own.is_too_much(off) {
        return None;
    }
    let mut others = lengths.to_vec();
    others.remove(*place);
    let made = spread(corners, &others).map_or(off, |corners| own.off(&corners));
    Some((*own, own.length - made))
}
