//! How an element balances at the crane: where its centre of gravity is and where slings are best fixed. Arithmetic
//! only; `lifting_points.rs` weighs the parts and `slings.rs` knows what the slings pull. Specification:
//! `docs/specs/elements.md`, section 5.

use frato_geom::DVec3;

use crate::hang::NEAR_TIMBER;

/// Two points are best between these shares of the size of the element apart, and half of it if there is a choice.
const APART: [f64; 2] = [0.35, 0.7];
/// So much it counts that they are closer together or further apart, compared with being off the centre.
const TOO_FAR: f64 = 0.5;
/// On a joist the points lie by this share of its length before and behind the centre of gravity.
const BEFORE: f64 = 0.25;
/// Two points are at least this far apart, in millimetres. A point belongs to a timber whose middle is up to
/// [`NEAR_TIMBER`] away, so nearer than twice that two of them may be one, which then carries the load of both.
pub(crate) const LEAST: f64 = 2.0 * NEAR_TIMBER;
/// So many pairs of studs or joists are tried for a proposal.
const MOST_PAIRS: usize = 200;
/// If a rectangle has no timber under a corner, places are tried in so many steps along each joist,
const STEPS: u32 = 12;
/// so many of them on each of so many pairs, the best ones first.
const MOST_PLACES: usize = 12;
const MOST_UNEVEN: usize = 5;
/// The centre is at least this far inside of them, in millimetres.
const INSIDE: f64 = 10.0;

/// A load with this many decimals, never less than it is. What only the arithmetic added does not count.
pub(crate) fn up(load: f64, decimals: i32) -> f64 {
    let scale = 10_f64.powi(decimals);
    (load * scale - 1e-6).ceil().max(0.0) / scale
}

/// Something heavy: kilograms, and where their middle is.
pub(crate) type Mass = (f64, DVec3);

/// All of it, and where the middle of all is; none if nothing weighs anything.
pub(crate) fn centre(masses: impl Iterator<Item = Mass>) -> Option<Mass> {
    let (sum, moment) = masses.fold((0.0, DVec3::ZERO), |(sum, moment), (mass, at)| {
        (sum + mass, moment + at * mass)
    });
    let centre = moment / sum;
    (sum > 0.0 && centre.is_finite()).then_some((sum, centre))
}

/// Where a sling can be fixed: anywhere on the top of a joist, or over a stud, whose two ends are the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Carrier {
    pub from: DVec3,
    pub to: DVec3,
}

impl Carrier {
    pub fn is_point(&self) -> bool {
        self.from.distance(self.to) < 1.0
    }

    /// The place on it that is nearest to another one, seen from above.
    pub fn nearest(&self, place: DVec3) -> DVec3 {
        let way = (self.to - self.from).with_z(0.0);
        let along = if self.is_point() {
            0.0
        } else {
            (place - self.from).dot(way) / way.length_squared()
        };
        self.from.lerp(self.to, along.clamp(0.0, 1.0))
    }
}

/// How an element lies: along a wall or across the joists, the other level direction, and how large it is that way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lie {
    pub across: DVec3,
    pub size: f64,
    /// Out of the side from which the slings leave, if that is not up.
    pub out: Option<DVec3>,
}

impl Lie {
    pub fn out(&self) -> DVec3 {
        self.out.unwrap_or(DVec3::Z)
    }
}

/// Why nothing can carry an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoPoints {
    /// There are not two timbers for it.
    TooFew,
    /// All of them are on one side of the centre of gravity.
    OneSide,
    /// Nowhere on two of them.
    NoPlace,
}

/// Why there is no proposal on these.
pub(crate) fn why_none(carriers: &[Carrier], centre: DVec3, lie: Lie) -> NoPoints {
    let is_before = |own: &Carrier| (own.from - centre).dot(lie.across) < 0.0;
    let before = carriers.iter().filter(|own| is_before(own)).count();
    if carriers.len() < 2 {
        NoPoints::TooFew
    } else if before == 0 || before == carriers.len() {
        NoPoints::OneSide
    } else {
        NoPoints::NoPlace
    }
}

/// Places on two joists of which one may be short, such as rafters at a hip: two on each, with the centre between all of
/// them. First the ones that have it in their middle, and of these the ones that are furthest apart.
fn uneven(pair: [&Carrier; 2], centre: DVec3, across: DVec3) -> Vec<Vec<DVec3>> {
    let aside = DVec3::Z.cross(across);
    let [a, b] = pair.map(|own| (own.from - centre).dot(across));
    let share = a / (a - b);
    let places = pair.map(|own| {
        let place = |step: u32| own.from.lerp(own.to, f64::from(step) / f64::from(STEPS));
        let pairs = (1..STEPS).flat_map(|low| (low + 1..STEPS).map(move |high| [low, high]));
        let pairs = pairs.map(|pair| pair.map(place));
        let pairs = pairs.filter(|[low, high]| low.distance(*high) >= LEAST);
        pairs.collect::<Vec<[DVec3; 2]>>()
    });
    let [first, second] = &places;
    let all = first
        .iter()
        .flat_map(|a| second.iter().map(move |b| (a, b)));
    let all = all.filter_map(|(a, b)| {
        // How far the line through both lower points, and the one through both upper ones, is from the centre.
        let from = |a: DVec3, b: DVec3| (a.lerp(b, share) - centre).dot(aside);
        let (low, high) = (from(a[0], b[0]), from(a[1], b[1]));
        let (low, high) = (low.min(high), low.max(high));
        let beside = ((low + high) / (high - low)).abs();
        (low < -INSIDE && high > INSIDE).then(|| {
            let cost = ((beside * 10.0).round() as i64, low - high);
            (cost, vec![a[0], a[1], b[0], b[1]])
        })
    });
    let mut all: Vec<_> = all.collect();
    all.sort_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    all.into_iter()
        .take(MOST_PLACES)
        .map(|(_, own)| own)
        .collect()
}

/// Pairs on both sides of the centre of gravity, those first that balance the element best.
fn pairs(carriers: &[Carrier], centre: DVec3, lie: Lie) -> Vec<[&Carrier; 2]> {
    let away = |carrier: &Carrier| (carrier.from - centre).dot(lie.across);
    let before = carriers.iter().filter(|own| away(own) < 0.0);
    let pairs = before.flat_map(|first| {
        let behind = carriers.iter().filter(|own| away(own) > 0.0);
        behind.map(move |second| (first, second))
    });
    let pairs = pairs.map(|(first, second)| {
        let size = lie.size.max(1.0);
        let (a, b) = (away(first) / size, away(second) / size);
        let apart = b - a;
        let excess = (APART[0] - apart).max(apart - APART[1]).max(0.0);
        // In steps, so that pairs that are as good as each other are equal.
        let cost = ((a + b) / 2.0).abs() + TOO_FAR * excess;
        let costs = [cost, (apart - 0.5).abs()].map(|cost| (cost * 10_000.0).round() as i64);
        // Of those the inner ones, and then the first along the element: the order of the timbers says nothing.
        let inner = (apart * 10_000.0).round() as i64;
        let places = [first, second].map(|own| away(own).round() as i64);
        ((costs, inner, places), [first, second])
    });
    let mut pairs: Vec<_> = pairs.collect();
    pairs.sort_by_key(|(cost, _)| *cost);
    pairs.into_iter().map(|(_, pair)| pair).collect()
}

/// For joists on which no rectangle fits: points that do, two on each. None on studs.
pub(crate) fn uneven_proposal(
    carriers: &[Carrier],
    centre: DVec3,
    lie: Lie,
    fit: impl Fn(&[DVec3]) -> bool,
) -> Option<Vec<DVec3>> {
    let pairs = pairs(carriers, centre, lie).into_iter();
    let joists = pairs.filter(|pair| pair.iter().all(|own| !own.is_point()));
    let mut points = joists
        .take(MOST_UNEVEN)
        .flat_map(|pair| uneven(pair, centre, lie.across));
    points.find(|points| fit(points))
}

/// The points that balance the element best of those that `fit`: two over studs, or two on each of two joists, which
/// are the corners of a rectangle then. None if there is nothing to fix a sling to on both sides of the centre of
/// gravity.
pub(crate) fn proposal(
    carriers: &[Carrier],
    centre: DVec3,
    lie: Lie,
    fit: impl Fn(&[DVec3]) -> bool,
) -> Option<Vec<DVec3>> {
    let pairs = pairs(carriers, centre, lie).into_iter();
    let mut points = pairs.take(MOST_PAIRS).map(|pair| {
        // As far before as behind, and on both joists alike.
        let steps = pair.map(|carrier| {
            let middle = carrier.nearest(centre);
            let room = middle
                .distance(carrier.from)
                .min(middle.distance(carrier.to));
            room.min(carrier.from.distance(carrier.to) * BEFORE)
        });
        let step = steps[0].min(steps[1]);
        let points = pair.iter().flat_map(|carrier| {
            if carrier.is_point() {
                return vec![carrier.from];
            }
            let middle = carrier.nearest(centre);
            let step = (carrier.to - carrier.from).normalize_or_zero() * step;
            vec![middle - step, middle + step]
        });
        points.collect::<Vec<DVec3>>()
    });
    points.find(|points| fit(points))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    // A quarter of 5000 is 1250, one of 4000 is 1000: the shorter joist has the say, or the slings would be unequal.
    #[test]
    fn a_proposal_on_joists_of_different_length_is_a_rectangle() {
        let joist = |x: f64, length: f64| Carrier {
            from: DVec3::new(x, 0.0, 0.0),
            to: DVec3::new(x, length, 0.0),
        };
        let lie = Lie {
            across: DVec3::X,
            size: 1200.0,
            out: None,
        };
        let joists = [joist(0.0, 5000.0), joist(600.0, 4000.0)];
        let centre = DVec3::new(300.0, 2300.0, -300.0);
        let points = proposal(&joists, centre, lie, |_| true).unwrap();
        let places: Vec<[f64; 2]> = points.iter().map(|own| [own.x, own.y]).collect();
        let sides = [1300.0, 3300.0];
        assert_eq!(places[..2], sides.map(|y| [0.0, y]));
        assert_eq!(places[2..], sides.map(|y| [600.0, y]));
    }

    // Studs every 500 in a wall of 5000 whose centre is in its middle: 1500 and 3500 are 0.4 of its length apart, 1000
    // and 4000 are 0.6, and half of it is wanted. Both are as good, and the
    // inner ones count, whatever stud was made first.
    #[test]
    fn pairs_that_are_as_good_go_by_their_place() {
        let stud = |at: u32| {
            let head = DVec3::new(f64::from(at) * 500.0, 0.0, 2500.0);
            Carrier {
                from: head,
                to: head,
            }
        };
        let lie = Lie {
            across: DVec3::X,
            size: 5000.0,
            out: None,
        };
        let mut studs: Vec<Carrier> = (0..=10).map(stud).collect();
        for off in [-1e-9, 1e-9] {
            studs.reverse();
            let centre = DVec3::new(2500.0 + off, 0.0, 1250.0);
            let points = proposal(&studs, centre, lie, |_| true).unwrap();
            let places: Vec<f64> = points.iter().map(|own| own.x).collect();
            assert_eq!(places, [1500.0, 3500.0]);
        }
    }
}
