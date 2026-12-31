//! Flat areas that are put together, cut out of each other and taken apart, on whole numbers, so that edges that
//! touch give the same corners.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::DVec2;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{IntOverlayOptions, Overlay};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::{IntContour, IntShape};

/// Steps per millimetre while areas are cut.
const STEPS: f64 = 1.0e6;
/// Corners further out than this are brought back, in millimetres.
const REACH: f64 = 1.0e7;
/// A corner that lies no further than this off the line of its neighbours is none, in millimetres.
const STRAIGHT: f64 = 0.05;
/// How near [`Areas::middle`] comes to the widest place, in millimetres.
const NEAR_MIDDLE: f64 = 5.0;
/// Squares that [`Areas::middle`] looks at before it takes the best place so far.
const MOST_SQUARES: usize = 4000;
/// What a place loses for each millimetre away from the balance point, so that of many equal ones the one in the
/// middle of a long room is taken.
const AWAY: f64 = 0.02;

/// Areas in one plane, each with holes. They do not lie over each other.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Areas(Vec<IntShape<i64>>);

impl Areas {
    /// What closed lines cover together, whichever way round they run. None of them may cross itself.
    pub fn of<'a>(outlines: impl IntoIterator<Item = &'a [DVec2]>) -> Self {
        let mut shapes = Vec::new();
        for outline in outlines {
            let mut ring: IntContour<i64> = outline.iter().map(|corner| step(*corner)).collect();
            if ring.len() < 3 {
                continue;
            }
            if doubled(outline) < 0.0 {
                ring.reverse();
            }
            shapes.push(vec![ring]);
        }
        Self(combine(&shapes, &[], OverlayRule::Subject))
    }

    /// The areas and these others as one.
    #[must_use]
    pub fn with(&self, others: &Self) -> Self {
        Self(combine(&self.0, &others.0, OverlayRule::Union))
    }

    /// What of the areas the others leave open.
    #[must_use]
    pub fn without(&self, others: &Self) -> Self {
        Self(combine(&self.0, &others.0, OverlayRule::Difference))
    }

    /// What of the areas the others cover.
    #[must_use]
    pub fn within(&self, others: &Self) -> Self {
        Self(combine(&self.0, &others.0, OverlayRule::Intersect))
    }

    /// The parts that do not hang together.
    pub fn pieces(&self) -> impl Iterator<Item = Self> + '_ {
        self.0.iter().map(|shape| Self(vec![shape.clone()]))
    }

    /// What the areas close in without covering it.
    #[must_use]
    pub fn closed_in(&self) -> Self {
        let Some((low, high)) = self.bounds() else {
            return Self::default();
        };
        let (low, high) = (low - 1000.0, high + 1000.0);
        let around = [
            low,
            DVec2::new(high.x, low.y),
            high,
            DVec2::new(low.x, high.y),
        ];
        let left = Self::of([around.as_slice()]).without(self);
        // The one that reaches the edge is everything outside.
        let is_outside = |piece: &Self| {
            let bounds = piece.bounds();
            bounds
                .is_some_and(|(from, to)| from.cmple(low + 1.0).any() || to.cmpge(high - 1.0).any())
        };
        let inside = left.pieces().filter(|piece| !is_outside(piece));
        Self(inside.flat_map(|piece| piece.0).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// In square millimetres.
    pub fn area(&self) -> f64 {
        let rings = self.0.iter().flatten();
        rings
            .map(|ring| doubled(&points(ring)) / 2.0)
            .sum::<f64>()
            .abs()
    }

    /// Where they balance; none if they have no area. The mean of a plane over the areas is its height there.
    pub fn balance_point(&self) -> Option<DVec2> {
        let rings: Vec<Vec<DVec2>> = self.0.iter().flatten().map(points).collect();
        balance(&rings)
    }

    /// The length of all its lines, those around holes too, in millimetres.
    pub fn girth(&self) -> f64 {
        let rings = self.rings();
        let lines = rings.iter().flat_map(|ring| lines(ring));
        lines.map(|(a, b)| a.distance(b)).sum()
    }

    /// The lines around the areas and around their holes, without corners on a straight line. The inside is always on
    /// their left.
    pub fn rings(&self) -> Vec<Vec<DVec2>> {
        let rings = self.0.iter().flatten();
        let rings = rings.map(|ring| plain(points(ring)));
        rings.filter(|ring| ring.len() > 2).collect()
    }

    /// The corners of the rectangle around everything.
    pub fn bounds(&self) -> Option<(DVec2, DVec2)> {
        let corners = self.0.iter().flatten().flatten().map(|at| unstep(*at));
        corners.fold(None, |bounds: Option<(DVec2, DVec2)>, at| {
            Some(bounds.map_or((at, at), |(low, high)| (low.min(at), high.max(at))))
        })
    }

    pub fn contains(&self, point: DVec2) -> bool {
        let rings = self.0.iter().flatten();
        rings.fold(false, |inside, ring| inside != is_in(&points(ring), point))
    }

    /// The place inside that is furthest from every edge, and how far that is. Of several the one nearest to the
    /// balance point.
    pub fn middle(&self) -> Option<(DVec2, f64)> {
        let rings: Vec<Vec<DVec2>> = self.0.iter().flatten().map(points).collect();
        let (low, high) = self.bounds()?;
        let centre = balance(&rings).unwrap_or(low.midpoint(high));
        // More than 0 inside.
        let clear = |at: DVec2| {
            let mut inside = false;
            let mut nearest = f64::MAX;
            for ring in &rings {
                inside ^= is_in(ring, at);
                for (a, b) in lines(ring) {
                    nearest = nearest.min(at.distance(nearest_on(a, b, at)));
                }
            }
            if inside { nearest } else { -nearest }
        };
        let square = |at: DVec2, half: f64| {
            let clear = clear(at);
            Square {
                at,
                half,
                clear,
                worth: clear - AWAY * at.distance(centre),
            }
        };
        let size = high - low;
        let half = size.min_element().max(size.max_element() / 50.0).max(1.0) / 2.0;
        let mut open = BinaryHeap::new();
        let count = (size / (2.0 * half)).ceil().max(DVec2::ONE);
        for x in 0..count.x as u32 {
            for y in 0..count.y as u32 {
                let step = DVec2::new(f64::from(x), f64::from(y)) * 2.0 + 1.0;
                open.push(square(low + step * half, half));
            }
        }
        let mut best = square(centre, 0.0);
        for _ in 0..MOST_SQUARES {
            let Some(next) = open.pop() else { break };
            if next.worth > best.worth {
                best = next;
            }
            if next.most() <= best.worth + NEAR_MIDDLE {
                break;
            }
            let half = next.half / 2.0;
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                open.push(square(next.at + DVec2::new(x, y) * half, half));
            }
        }
        (best.clear > 0.0).then_some((best.at, best.clear))
    }
}

/// A square in which the widest place may lie.
#[derive(Debug, Clone, Copy)]
struct Square {
    at: DVec2,
    half: f64,
    clear: f64,
    worth: f64,
}

impl Square {
    /// What a place in it can be worth at most.
    fn most(&self) -> f64 {
        self.worth + self.half * std::f64::consts::SQRT_2 * (1.0 + AWAY)
    }
}

impl Ord for Square {
    fn cmp(&self, other: &Self) -> Ordering {
        let places = self.at.x.total_cmp(&other.at.x);
        let places = places.then(self.at.y.total_cmp(&other.at.y));
        self.most().total_cmp(&other.most()).then(places)
    }
}

impl PartialOrd for Square {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Square {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Square {}

/// The point of a line from `a` to `b` that is nearest to a place.
pub fn nearest_on(a: DVec2, b: DVec2, at: DVec2) -> DVec2 {
    let way = b - a;
    let share = (at - a).dot(way) / way.length_squared().max(f64::MIN_POSITIVE);
    a + way * share.clamp(0.0, 1.0)
}

fn step(point: DVec2) -> IntPoint<i64> {
    let limit = DVec2::splat(REACH);
    let steps = (point.clamp(-limit, limit) * STEPS).round();
    IntPoint::new(steps.x as i64, steps.y as i64)
}

fn unstep(point: IntPoint<i64>) -> DVec2 {
    DVec2::new(point.x as f64, point.y as f64) / STEPS
}

fn points(ring: &IntContour<i64>) -> Vec<DVec2> {
    ring.iter().map(|point| unstep(*point)).collect()
}

fn combine(
    first: &[IntShape<i64>],
    second: &[IntShape<i64>],
    rule: OverlayRule,
) -> Vec<IntShape<i64>> {
    let options = IntOverlayOptions::ogc();
    let mut overlay =
        Overlay::from_subj_and_clip_custom(first, second, options, Default::default());
    overlay.overlay(rule, FillRule::Positive)
}

/// Every corner with the next one.
fn lines(ring: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    let next = ring.iter().cycle().skip(1);
    ring.iter().copied().zip(next.copied())
}

/// Twice the area, more than 0 if the corners run counter-clockwise. Measured from a corner of its own, so that a
/// small area far out keeps its digits.
fn doubled(ring: &[DVec2]) -> f64 {
    let from = ring.first().copied().unwrap_or_default();
    let lines = lines(ring);
    lines.map(|(a, b)| (a - from).perp_dot(b - from)).sum()
}

fn balance(rings: &[Vec<DVec2>]) -> Option<DVec2> {
    let from = *rings.first()?.first()?;
    let (mut sum, mut whole) = (DVec2::ZERO, 0.0);
    for (a, b) in rings.iter().flat_map(|ring| lines(ring)) {
        let (a, b) = (a - from, b - from);
        let part = a.perp_dot(b);
        sum += (a + b) * part;
        whole += part;
    }
    (whole.abs() > 1e-9).then(|| from + sum / (3.0 * whole))
}

fn is_in(ring: &[DVec2], point: DVec2) -> bool {
    lines(ring).fold(false, |inside, (a, b)| {
        let spans = (a.y > point.y) != (b.y > point.y);
        inside ^ (spans && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x)
    })
}

/// The ring without corners that lie on the one before or on the line of their neighbours, and without those to which it goes
/// only to come back on the same line: what is cut along lines that nearly are one keeps such thorns.
fn plain(mut ring: Vec<DVec2>) -> Vec<DVec2> {
    let mut at = 0;
    let mut kept = 0;
    // Once around without anything to take away.
    while ring.len() > 2 && kept < ring.len() {
        let count = ring.len();
        at %= count;
        let corner = |at: usize| ring.get(at % count).copied().unwrap_or_default();
        let (before, own, after) = (corner(at + count - 1), corner(at), corner(at + 1));
        let is_none = own.distance(before) < STRAIGHT
            || own.distance(nearest_on(before, after, own)) < STRAIGHT
            || before.distance(nearest_on(own, after, before)) < STRAIGHT
            || after.distance(nearest_on(own, before, after)) < STRAIGHT;
        if is_none {
            ring.remove(at);
            kept = 0;
        } else {
            at += 1;
            kept += 1;
        }
    }
    ring
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Vec<DVec2> {
        let corners = [
            (x, y),
            (x + width, y),
            (x + width, y + height),
            (x, y + height),
        ];
        corners.map(|(x, y)| DVec2::new(x, y)).to_vec()
    }

    #[test]
    fn a_frame_closes_in_what_lies_in_it() {
        // A frame of four strips, one of them the other way round, and a post of 1 m in the middle, far out.
        let far = 900_000.0;
        let mut strips = [
            rectangle(far, 0.0, 6000.0, 500.0),
            rectangle(far, 3500.0, 6000.0, 500.0),
            rectangle(far, 0.0, 500.0, 4000.0),
            rectangle(far + 5500.0, 0.0, 500.0, 4000.0),
            rectangle(far + 2500.0, 1500.0, 1000.0, 1000.0),
        ];
        strips.iter_mut().take(1).for_each(|strip| strip.reverse());
        let frame = Areas::of(strips.iter().map(Vec::as_slice));
        let inside = frame.closed_in();
        assert_eq!(inside.pieces().count(), 1);
        assert!((inside.area() - (5000.0 * 3000.0 - 1.0e6)).abs() < 1.0);
        assert!((inside.girth() - (16_000.0 + 4000.0)).abs() < 1e-3);
        assert!(!inside.contains(DVec2::new(far + 3000.0, 2000.0)));
        // Beside the post there are 2000 to the left and to the right of it, and 3000 from wall to wall: the widest
        // place touches the side wall, the post at a corner or both long walls.
        let (middle, clear) = inside.middle().unwrap();
        assert!(inside.contains(middle));
        // The search ends a little before the very widest place.
        assert!((990.0..1300.0).contains(&clear), "{clear}");
    }

    #[test]
    fn a_thorn_is_no_part_of_the_line_around() {
        // 110 long and 0.04 wide, out of the middle of a side and as a slit into it, both askew.
        let turn = DVec2::from_angle(0.4);
        let turned = |ring: Vec<DVec2>| -> Vec<DVec2> {
            ring.into_iter().map(|at| turn.rotate(at)).collect()
        };
        let room = Areas::of([turned(rectangle(0.0, 0.0, 4000.0, 3000.0)).as_slice()]);
        let out = Areas::of([turned(rectangle(4000.0, 1000.0, 110.0, 0.04)).as_slice()]);
        let slit = Areas::of([turned(rectangle(3890.0, 1000.0, 110.0, 0.04)).as_slice()]);
        for area in [room.with(&out), room.without(&slit)] {
            assert!((area.girth() - 14_000.0).abs() < 0.1, "{}", area.girth());
            assert_eq!(area.rings()[0].len(), 4);
        }
    }

    #[test]
    fn the_middle_of_a_long_area_is_its_middle() {
        let long = Areas::of([rectangle(1000.0, 0.0, 8000.0, 2000.0).as_slice()]);
        let (middle, clear) = long.middle().unwrap();
        assert!(
            middle.distance(DVec2::new(5000.0, 1000.0)) < 50.0,
            "{middle}"
        );
        assert!((clear - 1000.0).abs() < 10.0);
        // In an angle it lies in the corner, not in the balance point outside of it.
        let legs = [
            rectangle(0.0, 0.0, 5000.0, 1000.0),
            rectangle(0.0, 0.0, 1000.0, 5000.0),
        ];
        let angle = Areas::of(legs.iter().map(Vec::as_slice));
        let (middle, _) = angle.middle().unwrap();
        assert!(
            angle.contains(middle) && middle.max_element() < 1000.0,
            "{middle}"
        );
    }
}
