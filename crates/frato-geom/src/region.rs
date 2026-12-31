use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::{GeomError, POINT_TOLERANCE, Result};

/// A flat outline with holes. The outline runs counter-clockwise, the holes clockwise.
///
/// One that is read from a file has corners and an area, but whether it crosses itself and where its holes
/// lie is only known after [`Region::check`]: that is for the reader of the whole file, who has one amount of
/// work for all outlines.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "RawRegion", into = "RawRegion")]
pub struct Region {
    outer: Vec<DVec2>,
    holes: Vec<Vec<DVec2>>,
    is_checked: bool,
}

impl PartialEq for Region {
    /// Whether it was checked is not part of what it is.
    fn eq(&self, other: &Self) -> bool {
        self.outer == other.outer && self.holes == other.holes
    }
}

#[derive(Serialize, Deserialize)]
struct RawRegion {
    outer: Vec<DVec2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    holes: Vec<Vec<DVec2>>,
}

impl From<Region> for RawRegion {
    fn from(region: Region) -> Self {
        Self {
            outer: region.outer,
            holes: region.holes,
        }
    }
}

impl TryFrom<RawRegion> for Region {
    type Error = GeomError;

    fn try_from(raw: RawRegion) -> Result<Self> {
        let RawRegion { outer, holes } = raw;
        check_corners(&outer)?;
        for hole in &holes {
            check_corners(hole)?;
        }
        Self::directed(outer, holes)
    }
}

impl Region {
    /// The corners may come in either direction; the last one is not repeated.
    pub fn new(outer: Vec<DVec2>, holes: Vec<Vec<DVec2>>) -> Result<Self> {
        let corners = outer.len() + holes.iter().map(Vec::len).sum::<usize>();
        let most = corners
            .saturating_mul(PAIRS_PER_CORNER)
            .min(PAIRS_OF_A_FILE);
        Self::new_within(outer, holes, &mut OutlineWork(most))
    }

    /// The same for one of many outlines of a file. [`GeomError::TooIntricate`] if there is not enough work left for it.
    pub fn new_within(
        outer: Vec<DVec2>,
        holes: Vec<Vec<DVec2>>,
        work: &mut OutlineWork,
    ) -> Result<Self> {
        check_corners(&outer)?;
        for hole in &holes {
            check_corners(hole)?;
        }
        check_places(&outer, &holes, work)?;
        let region = Self::directed(outer, holes)?;
        Ok(Self {
            is_checked: true,
            ..region
        })
    }

    fn directed(outer: Vec<DVec2>, holes: Vec<Vec<DVec2>>) -> Result<Self> {
        let holes = holes.into_iter().map(|hole| turned(hole, false));
        Ok(Self {
            outer: turned(outer, true)?,
            holes: holes.collect::<Result<_>>()?,
            is_checked: false,
        })
    }

    /// Checks what [`Region`] says about outlines from files. [`GeomError::TooIntricate`] if there is not
    /// enough work left for it; any other error says what is wrong with the outline.
    pub fn check(&mut self, work: &mut OutlineWork) -> Result<()> {
        if !self.is_checked {
            check_places(&self.outer, &self.holes, work)?;
            self.is_checked = true;
        }
        Ok(())
    }

    /// Whether it is known that nothing crosses and every hole lies in its place.
    pub fn is_checked(&self) -> bool {
        self.is_checked
    }

    /// A rectangle with one corner at the origin.
    pub fn rectangle(width: f64, height: f64) -> Result<Self> {
        crate::positive(width, "width")?;
        crate::positive(height, "height")?;
        Self::new(
            vec![
                DVec2::ZERO,
                DVec2::new(width, 0.0),
                DVec2::new(width, height),
                DVec2::new(0.0, height),
            ],
            Vec::new(),
        )
    }

    pub fn outer(&self) -> &[DVec2] {
        &self.outer
    }

    pub fn holes(&self) -> &[Vec<DVec2>] {
        &self.holes
    }

    pub fn area(&self) -> f64 {
        signed_area(&self.outer) + self.holes.iter().map(|h| signed_area(h)).sum::<f64>()
    }
}

/// So many pairs may be compared for each corner. With n corners there are fewer than n2 / 2 pairs of edges,
/// n2 / 12 of a hole and an edge around it, and n2 / 3 steps from hole to hole, together less than n2. So up to
/// 4000 corners, as many as the readers of files take, nothing is refused.
const PAIRS_PER_CORNER: usize = 4_000;
/// The same for all outlines of a file, and for a single one however large it is: some seconds.
const PAIRS_OF_A_FILE: usize = 500_000_000;
/// With so few pairs for each corner no better direction is looked for.
const FEW_PAIRS: usize = 8;

/// How much work may still go into checking outlines, counted in pairs that are compared.
#[derive(Debug)]
pub struct OutlineWork(usize);

impl Default for OutlineWork {
    /// As much as all outlines of a file may take together.
    fn default() -> Self {
        Self(PAIRS_OF_A_FILE)
    }
}

impl OutlineWork {
    /// What is too much takes nothing, so that smaller outlines still get their share.
    fn take(&mut self, pairs: usize) -> Result<()> {
        self.0 = self.0.checked_sub(pairs).ok_or(GeomError::TooIntricate)?;
        Ok(())
    }
}

/// That nothing crosses or touches, and that the holes lie in the outline and not in each other.
fn check_places(outer: &[DVec2], holes: &[Vec<DVec2>], work: &mut OutlineWork) -> Result<()> {
    let rings: Vec<&[DVec2]> = std::iter::once(outer)
        .chain(holes.iter().map(Vec::as_slice))
        .collect();
    let ways = ways_of(&rings);
    let is_sound = lie_apart(&rings, &ways, work)?
        && all_inside(outer, holes, work)?
        && !are_nested(holes, &ways, work)?;
    if is_sound {
        Ok(())
    } else {
        Err(GeomError::MisplacedHole)
    }
}

fn check_corners(corners: &[DVec2]) -> Result<()> {
    if corners.iter().any(|corner| !corner.is_finite()) {
        return Err(GeomError::NotFinite("profile corner"));
    }
    let too_short = edges(corners).any(|(a, b)| a.distance(b) < POINT_TOLERANCE);
    if corners.len() < 3 || too_short {
        return Err(GeomError::DegenerateProfile);
    }
    if folds_back(corners) {
        return Err(GeomError::SelfIntersecting);
    }
    Ok(())
}

fn turned(mut corners: Vec<DVec2>, counter_clockwise: bool) -> Result<Vec<DVec2>> {
    let area = signed_area(&corners);
    if area.abs() < POINT_TOLERANCE * POINT_TOLERANCE {
        return Err(GeomError::DegenerateProfile);
    }
    if (area > 0.0) != counter_clockwise {
        corners.reverse();
    }
    Ok(corners)
}

fn edges(corners: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + Clone + '_ {
    corners
        .iter()
        .copied()
        .zip(corners.iter().copied().cycle().skip(1))
}

fn signed_area(corners: &[DVec2]) -> f64 {
    edges(corners).map(|(a, b)| a.perp_dot(b)).sum::<f64>() / 2.0
}

fn folds_back(corners: &[DVec2]) -> bool {
    edges(corners)
        .zip(edges(corners).cycle().skip(1))
        .any(|((a, b), (_, c))| {
            let (first, second) = (b - a, c - b);
            first.perp_dot(second) == 0.0 && first.dot(second) < 0.0
        })
}

/// Something that reaches from one place to another along a line.
trait Span {
    fn low(&self) -> f64;
    fn high(&self) -> f64;
}

/// Sorts by where the spans begin and counts the pairs that share a place.
fn sorted<T: Span>(spans: &mut [T]) -> usize {
    spans.sort_unstable_by(|a, b| a.low().total_cmp(&b.low()));
    let later = spans.iter().enumerate().map(|(place, span)| {
        let begun = spans.partition_point(|other| other.low() <= span.high());
        begun.saturating_sub(place + 1)
    });
    later.sum()
}

/// The spans as they are seen along the way on which the fewest of them share a place, sorted, and how many
/// pairs that are.
fn seen_best<T: Span>(ways: &[DVec2], seen: impl Fn(DVec2) -> Vec<T>) -> (usize, Vec<T>) {
    let mut best = (usize::MAX, Vec::new());
    for way in ways {
        let mut spans = seen(*way);
        let pairs = sorted(&mut spans);
        if pairs < best.0 {
            best = (pairs, spans);
        }
        if best.0 <= FEW_PAIRS.saturating_mul(best.1.len()) {
            break;
        }
    }
    best
}

/// The ways to look along: the axes, what lies between them, and across and along the way that most of the
/// edges run. Long slots side by side share a place on every way but the one across them.
fn ways_of(rings: &[&[DVec2]]) -> [DVec2; 6] {
    let all = rings.iter().flat_map(|ring| edges(ring));
    // With the angle doubled there and back is the same way.
    let twice = all.map(|(a, b)| {
        let way = b - a;
        DVec2::new(way.x * way.x - way.y * way.y, 2.0 * way.x * way.y) / way.length()
    });
    let twice = twice.sum::<DVec2>();
    let most = DVec2::from_angle(twice.y.atan2(twice.x) / 2.0);
    let most = if most.is_finite() { most } else { DVec2::X };
    let between = DVec2::splat(std::f64::consts::FRAC_1_SQRT_2);
    [
        DVec2::X,
        DVec2::Y,
        most.perp(),
        most,
        between,
        between.perp(),
    ]
}

/// How far points reach along a way, with room for what is lost when they are measured.
fn reach(points: impl IntoIterator<Item = DVec2>, way: DVec2) -> (f64, f64) {
    points
        .into_iter()
        .fold((f64::MAX, f64::MIN), |(low, high), point| {
            let (at, room) = (point.dot(way), 4.0 * f64::EPSILON * point.length());
            (low.min(at - room), high.max(at + room))
        })
}

/// The pairs of sorted spans that share a place.
fn beside<T: Span>(spans: &[T]) -> impl Iterator<Item = (&T, &T)> {
    spans.iter().enumerate().flat_map(|(place, span)| {
        let later = spans.iter().skip(place + 1);
        later
            .take_while(|other| other.low() <= span.high())
            .map(move |other| (span, other))
    })
}

/// An edge with its reach along one axis and across it.
struct Side {
    ends: (DVec2, DVec2),
    along: (f64, f64),
    across: (f64, f64),
    ring: usize,
    place: usize,
}

impl Span for Side {
    fn low(&self) -> f64 {
        self.along.0
    }

    fn high(&self) -> f64 {
        self.along.1
    }
}

/// Whether no ring touches another one. A ring that crosses or touches itself is an error. Only edges are
/// compared that lie beside each other along the best of the ways.
fn lie_apart(rings: &[&[DVec2]], ways: &[DVec2], work: &mut OutlineWork) -> Result<bool> {
    let (pairs, sides) = seen_best(ways, |way| {
        let mut sides = Vec::with_capacity(rings.iter().map(|ring| ring.len()).sum());
        for (ring, corners) in rings.iter().enumerate() {
            sides.extend(edges(corners).enumerate().map(|(place, (a, b))| Side {
                ends: (a, b),
                along: reach([a, b], way),
                across: reach([a, b], way.perp()),
                ring,
                place,
            }));
        }
        sides
    });
    work.take(pairs)?;
    let mut is_apart = true;
    for (one, other) in beside(&sides) {
        if one.across.0 > other.across.1 || other.across.0 > one.across.1 {
            continue;
        }
        let is_same = one.ring == other.ring;
        if is_same {
            let last = rings
                .get(one.ring)
                .map_or(0, |ring| ring.len().saturating_sub(1));
            let steps = one.place.abs_diff(other.place);
            // Neighbours share a corner.
            if steps == 1 || steps == last {
                continue;
            }
        }
        if segments_touch(one.ends.0, one.ends.1, other.ends.0, other.ends.1) {
            if is_same {
                return Err(GeomError::SelfIntersecting);
            }
            is_apart = false;
        }
    }
    Ok(is_apart)
}

/// Whether each hole lies in the outline, which none of them touches: then one corner tells.
fn all_inside(outer: &[DVec2], holes: &[Vec<DVec2>], work: &mut OutlineWork) -> Result<bool> {
    work.take(outer.len().saturating_mul(holes.len()))?;
    let mut first = holes.iter().filter_map(|hole| hole.first());
    Ok(first.all(|corner| contains(outer, *corner)))
}

/// A hole with its reach along a way.
struct Reach<'a>(&'a [DVec2], f64, f64);

impl Span for Reach<'_> {
    fn low(&self) -> f64 {
        self.1
    }

    fn high(&self) -> f64 {
        self.2
    }
}

/// Whether one of the holes, which do not touch each other, lies in another one.
fn are_nested(holes: &[Vec<DVec2>], ways: &[DVec2], work: &mut OutlineWork) -> Result<bool> {
    let (pairs, all) = seen_best(ways, |way| {
        let seen = holes.iter().map(|hole| {
            let (low, high) = reach(hole.iter().copied(), way);
            Reach(hole, low, high)
        });
        seen.collect()
    });
    work.take(pairs)?;
    for (one, other) in beside(&all) {
        work.take(one.0.len() + other.0.len())?;
        let lies_in = |outer: &[DVec2], inner: &[DVec2]| {
            inner.first().is_some_and(|corner| contains(outer, *corner))
        };
        if lies_in(one.0, other.0) || lies_in(other.0, one.0) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn segments_touch(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    let within = |p: DVec2, q: DVec2, r: DVec2| {
        r.cmpge(p.min(q)).all() && r.cmple(p.max(q)).all() && side(p, q, r) == 0.0
    };
    let crossing = side(c, d, a) * side(c, d, b) < 0.0 && side(a, b, c) * side(a, b, d) < 0.0;
    crossing || within(c, d, a) || within(c, d, b) || within(a, b, c) || within(a, b, d)
}

pub(crate) fn contains(corners: &[DVec2], point: DVec2) -> bool {
    edges(corners).fold(false, |inside, (a, b)| {
        let spans = (a.y > point.y) != (b.y > point.y);
        if spans && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x {
            !inside
        } else {
            inside
        }
    })
}

/// How wide an area is at its narrow parts: the shorter side of the rectangle with this area and girth. For a
/// strip that is its width, however it lies, and for an angle or a tube the thickness of the wall.
pub fn narrow_side(area: f64, girth: f64) -> f64 {
    let quarter = girth / 4.0;
    quarter - (quarter * quarter - area).max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    fn square(x: f64, y: f64, size: f64) -> Vec<DVec2> {
        vec![
            DVec2::new(x, y),
            DVec2::new(x + size, y),
            DVec2::new(x + size, y + size),
            DVec2::new(x, y + size),
        ]
    }

    #[test]
    fn area_does_not_depend_on_direction() {
        let mut clockwise = square(0.0, 0.0, 10.0);
        clockwise.reverse();
        let region = Region::new(clockwise, vec![square(2.0, 2.0, 3.0)]).unwrap();
        assert_eq!(region.area(), 91.0);
    }

    #[test]
    fn bad_outlines_are_refused() {
        let bow_tie = vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(0.0, 10.0),
        ];
        assert_eq!(
            Region::new(bow_tie, vec![]),
            Err(GeomError::SelfIntersecting)
        );
        let line = vec![DVec2::ZERO, DVec2::X, DVec2::X * 2.0];
        assert!(Region::new(line, vec![]).is_err());
        assert_eq!(
            Region::new(vec![], vec![]),
            Err(GeomError::DegenerateProfile)
        );
        assert!(Region::new(vec![DVec2::NAN; 4], vec![]).is_err());
    }

    /// A band that winds round the middle again and again in twelve corners and back beside itself. On every
    /// way a good tenth of its edges share a place.
    fn spiral(corners: u32) -> Vec<DVec2> {
        let corner = |step: u32, out: f64| {
            DVec2::from_angle(TAU / 12.0 * f64::from(step))
                * (1000.0 + 0.001 * f64::from(step) + out)
        };
        let there = (0..corners / 2).map(|step| corner(step, 0.0));
        there
            .chain((0..corners / 2).rev().map(|step| corner(step, 0.005)))
            .collect()
    }

    /// Slots of 6000 x 3 side by side, 6 from one to the next, turned as a whole.
    fn slots(count: u32, angle: f64) -> Vec<Vec<DVec2>> {
        let slot = |place: u32| {
            let low = (f64::from(place) - f64::from(count) / 2.0) * 6.0;
            let corners = [(-3e3, 0.0), (3e3, 0.0), (3e3, 3.0), (-3e3, 3.0)];
            let turn = DVec2::from_angle(angle.to_radians());
            corners
                .map(|(x, y)| turn.rotate(DVec2::new(x, low + y)))
                .to_vec()
        };
        (0..count).map(slot).collect()
    }

    #[test]
    fn large_outlines_are_checked_and_endless_ones_refused() {
        // A polygon of n corners on a circle has the area n / 2 r2 sin(2 pi / n).
        let n = 20_000;
        let corner = |step: u32| DVec2::from_angle(TAU * f64::from(step) / f64::from(n)) * 1e4;
        let round: Vec<DVec2> = (0..n).map(corner).collect();
        let region = Region::new(round.clone(), vec![square(0.0, 0.0, 10.0)]).unwrap();
        let area = f64::from(n) / 2.0 * 1e8 * (TAU / f64::from(n)).sin() - 100.0;
        assert!((region.area() / area - 1.0).abs() < 1e-9);
        // One corner on the far side of the circle: its two edges cross others.
        let mut crossed = round;
        crossed[10] = DVec2::new(-2e4, 0.0);
        assert_eq!(
            Region::new(crossed, vec![]),
            Err(GeomError::SelfIntersecting)
        );
        // Up to 4000 corners nothing is refused.
        assert!(Region::new(spiral(4_000), vec![]).is_ok());
        assert_eq!(
            Region::new(spiral(80_000), vec![]),
            Err(GeomError::TooIntricate)
        );
    }

    /// Slots cost the same however they lie. Seen along one of them, all 999 would share every place: that
    /// alone are 500 000 pairs of slots and four times as many of their long edges.
    #[test]
    fn slots_take_little_work_whichever_way_they_run() {
        let outer = || square(-5e3, -5e3, 1e4);
        for angle in [0.0, 90.0, 45.0, 10.0, 100.0] {
            let holes = slots(999, angle);
            let mut work = OutlineWork(100_000);
            assert_eq!(check_places(&outer(), &holes, &mut work), Ok(()), "{angle}");
            // The same with one slot more that crosses all others, or lies in the last one.
            let across = slots(1, angle + 90.0);
            for more in [across, vec![inner(&holes[998])]] {
                let holes: Vec<_> = holes.iter().cloned().chain(more).collect();
                let found = Region::new(outer(), holes);
                assert_eq!(found, Err(GeomError::MisplacedHole), "{angle}");
            }
        }
    }

    /// The same outline half as large around its middle.
    fn inner(ring: &[DVec2]) -> Vec<DVec2> {
        let middle = ring.iter().sum::<DVec2>() / ring.len() as f64;
        ring.iter().map(|corner| (*corner + middle) / 2.0).collect()
    }

    #[test]
    fn holes_must_lie_inside_and_apart() {
        let outer = || square(0.0, 0.0, 10.0);
        let cases = [
            vec![square(20.0, 0.0, 2.0)],
            vec![square(8.0, 8.0, 5.0)],
            vec![square(0.0, 2.0, 3.0)],
            vec![square(1.0, 1.0, 5.0), square(2.0, 2.0, 1.0)],
            vec![square(1.0, 1.0, 4.0), square(3.0, 3.0, 4.0)],
        ];
        for holes in cases {
            assert_eq!(Region::new(outer(), holes), Err(GeomError::MisplacedHole));
        }
    }
}
