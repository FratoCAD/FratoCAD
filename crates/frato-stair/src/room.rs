//! The room over a stair: how high it is under a ceiling, and the opening that a floor needs so that
//! nobody hits the head.
//!
//! Headroom is measured plumb over the plane through the front edges of the steps.

use frato_geom::{DVec2, DVec3};

/// A stretch of the way up that is level or rises evenly. The corners lie in the plane through the front
/// edges of the steps, or on a landing.
#[derive(Debug, Clone, PartialEq)]
pub struct Stretch {
    /// Where people walk: between the strings. A convex outline.
    pub walk: Vec<DVec3>,
    /// With everything that belongs to the stair there. A convex outline.
    pub whole: Vec<DVec3>,
}

/// A part of a railing that a floor may have to leave room for.
#[derive(Debug, Clone, PartialEq)]
pub struct Reach {
    /// The outline of its upper side.
    pub top: Vec<DVec3>,
    /// A post begins here. `None`: it is a handrail.
    pub foot: Option<f64>,
}

/// Something level that may lie over the stair, such as a floor.
#[derive(Debug, Clone, PartialEq)]
pub struct Ceiling {
    pub underside: f64,
    /// The way that lies as high as this or higher goes over it.
    pub top: f64,
    pub outline: Vec<DVec2>,
    /// Outlines of what is open in it.
    pub openings: Vec<Vec<DVec2>>,
}

/// So little of a ceiling over the edge of the way, and so short a piece of it, counts as nothing.
const EDGE: f64 = 0.5;

/// The least height between the way up and the ceiling. `None`: the ceiling is nowhere over it.
pub fn headroom(way: &[Stretch], ceiling: &Ceiling) -> Option<f64> {
    let highest = way.iter().filter_map(|stretch| {
        let slope = Slope::of(&stretch.walk)?;
        slope.highest_under(&stretch.walk, ceiling)
    });
    let highest = highest.reduce(f64::max)?;
    Some(ceiling.underside - highest)
}

/// Whether a railing goes through the ceiling somewhere beside its openings.
pub fn is_in_the_way(railing: &[Reach], ceiling: &Ceiling) -> bool {
    railing.iter().any(|part| {
        let mut walk = part.top.clone();
        if let Some(foot) = part.foot {
            // A post that goes on over the ceiling is in it like one that ends there.
            let under = ceiling.top - EDGE;
            if foot > under {
                return false;
            }
            for corner in &mut walk {
                corner.z = corner.z.min(under);
            }
        }
        let highest = Slope::of(&walk).and_then(|slope| slope.highest_under(&walk, ceiling));
        highest.is_some_and(|highest| highest > ceiling.underside + EDGE)
    })
}

/// Two opposite corners of the rectangle that has to stay open in a floor with this underside for `least`
/// headroom everywhere, and for the railing. The rectangle lies along `along` or square to it. `None`: no opening
/// is needed.
pub fn needed_opening(
    way: &[Stretch],
    railing: &[Reach],
    underside: f64,
    least: f64,
    along: DVec2,
) -> Option<[DVec2; 2]> {
    let along = along.normalize_or(DVec2::X);
    let level = underside - least;
    let places = way.iter().flat_map(|stretch| above(&stretch.whole, level));
    let beside = railing.iter().flat_map(|part| above(&part.top, underside));
    let mut places = places.chain(beside);
    let seen = |place: DVec2| DVec2::new(place.dot(along), place.dot(along.perp()));
    let first = seen(places.next()?);
    let (low, high) = places.fold((first, first), |(low, high), place| {
        let place = seen(place);
        (low.min(place), high.max(place))
    });
    Some([low, high].map(|corner| along * corner.x + along.perp() * corner.y))
}

/// The corners of the part of a flat convex outline that lies higher than `level`.
fn above(outline: &[DVec3], level: f64) -> Vec<DVec2> {
    let nexts = outline.iter().cycle().skip(1);
    let mut kept = Vec::new();
    for (from, to) in outline.iter().zip(nexts) {
        if from.z > level {
            kept.push(from.truncate());
        }
        if (from.z > level) != (to.z > level) {
            let share = (level - from.z) / (to.z - from.z);
            kept.push(from.lerp(*to, share).truncate());
        }
    }
    kept
}

/// The way a plane rises: `at` that far along `up` it is `at * grade + base` high.
struct Slope {
    up: DVec2,
    grade: f64,
    base: f64,
}

impl Slope {
    fn of(outline: &[DVec3]) -> Option<Self> {
        let [first, second, .., last] = outline else {
            return None;
        };
        let normal = (*second - *first).cross(*last - *first);
        if normal.z.abs() < 1e-9 {
            return None;
        }
        let grade = -normal.truncate() / normal.z;
        let up = grade.normalize_or(DVec2::X);
        Some(Self {
            up,
            grade: grade.length(),
            base: first.z - first.truncate().dot(grade),
        })
    }

    /// How high the way is where it lies highest under the ceiling.
    ///
    /// Between two neighbouring places at which outlines have corners or cross each other nothing
    /// changes but lengths: one line across the way tells whether something is over it there.
    fn highest_under(&self, walk: &[DVec3], ceiling: &Ceiling) -> Option<f64> {
        let seen = |place: DVec2| DVec2::new(place.dot(self.up), place.dot(self.up.perp()));
        let walk: Vec<DVec2> = walk.iter().map(|place| seen(place.truncate())).collect();
        let ring = |ring: &[DVec2]| ring.iter().copied().map(seen).collect::<Vec<_>>();
        let outline = ring(&ceiling.outline);
        let openings: Vec<Vec<DVec2>> = ceiling.openings.iter().map(|o| ring(o)).collect();

        let (low, high) = extent(walk.iter().map(|place| place.x))?;
        let high = if self.grade > 1e-9 {
            high.min((ceiling.top - self.base) / self.grade)
        } else if self.base < ceiling.top {
            high
        } else {
            return None;
        };
        let rings = || [&walk, &outline].into_iter().chain(&openings);
        let sides: Vec<(DVec2, DVec2)> = rings().flat_map(|ring| sides(ring)).collect();
        let mut places: Vec<f64> = rings().flatten().map(|place| place.x).collect();
        for (index, first) in sides.iter().enumerate() {
            let others = sides.iter().skip(index + 1);
            places.extend(others.filter_map(|second| crossing(*first, *second)));
        }
        places.push(high);
        places.retain(|place| (low..=high).contains(place));
        places.sort_by(|a, b| b.total_cmp(a));
        let mut upper = None;
        for lower in places {
            let from = *upper.get_or_insert(lower);
            if from - lower < EDGE {
                continue;
            }
            upper = Some(lower);
            let line = from.midpoint(lower);
            let mut covered = spans(&outline, line);
            let open = openings.iter().flat_map(|opening| spans(opening, line));
            let open: Vec<_> = open.collect();
            covered = open
                .iter()
                .fold(covered, |covered, open| without(&covered, *open));
            let (from_side, to_side) =
                extent(spans(&walk, line).into_iter().flat_map(<[f64; 2]>::from))?;
            let is_over = covered
                .iter()
                .any(|(start, end)| end.min(to_side - EDGE) - start.max(from_side + EDGE) > EDGE);
            if is_over {
                return Some(from * self.grade + self.base);
            }
        }
        None
    }
}

fn extent(mut values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let first = values.next()?;
    Some(values.fold((first, first), |(low, high), value| {
        (low.min(value), high.max(value))
    }))
}

fn sides(ring: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    let nexts = ring.iter().cycle().skip(1);
    ring.iter().copied().zip(nexts.copied())
}

/// Where two sides cross each other, by its place along X.
fn crossing((a, b): (DVec2, DVec2), (c, d): (DVec2, DVec2)) -> Option<f64> {
    let (first, second) = (b - a, d - c);
    let turn = first.perp_dot(second);
    let along = (c - a).perp_dot(second) / turn;
    let on_other = (c - a).perp_dot(first) / turn;
    let is_on = |share: f64| (0.0..=1.0).contains(&share);
    (is_on(along) && is_on(on_other)).then_some(a.x + first.x * along)
}

/// The stretches of an upright line that lie in a ring.
fn spans(ring: &[DVec2], x: f64) -> Vec<(f64, f64)> {
    let crossed = sides(ring).filter(|(a, b)| (a.x > x) != (b.x > x));
    let mut places: Vec<f64> = crossed
        .map(|(a, b)| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x))
        .collect();
    places.sort_by(f64::total_cmp);
    let (pairs, _) = places.as_chunks::<2>();
    pairs.iter().map(|[from, to]| (*from, *to)).collect()
}

/// What is left of some stretches beside another one.
fn without(stretches: &[(f64, f64)], gone: (f64, f64)) -> Vec<(f64, f64)> {
    let pieces = stretches
        .iter()
        .flat_map(|(from, to)| [(*from, to.min(gone.0)), (from.max(gone.1), *to)]);
    pieces.filter(|(from, to)| to > from).collect()
}
