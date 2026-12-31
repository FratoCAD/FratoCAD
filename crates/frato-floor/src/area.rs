//! The outline of the floor in its own plan: X across the joists, Y along them, the lowest corner of
//! both at the origin.

use frato_geom::{DVec2, DVec3, Frame, GeomError, Region};

use crate::plan::{Floor, STRAIGHT};
use crate::sides::Side;

/// Lengths that differ by less than this are the same.
pub(crate) const EPS: f64 = 0.05;
/// An edge that lies less askew than this over the width of a timber is square to it. Sides are straightened first, so the
/// flattest one there is, 5 over 100 m, has 0.004 over 80.
pub(crate) const EXACT: f64 = 1.0e-3;
/// A side or a wall that leaves the direction of the joists, or the one square to them, by no more than this from end
/// to end runs in it: points are rounded, and nobody builds that. It decides for the whole crate.
pub(crate) const LEVEL: f64 = 5.0;
/// An opening that comes this near to an edge of the floor reaches it: a side that is made straight goes no further.
const SNAP: f64 = LEVEL / 2.0;
/// What is left of adding and taking away, in millimetres.
const NOISE: f64 = 1.0e-6;
/// A strip that is narrower than this beside a corner gets no cut of its own.
const SLIVER: f64 = 0.2;

/// From, to.
pub type Range = [f64; 2];

/// Whether two ranges share more than a line.
pub(crate) fn overlap(a: Range, b: Range) -> bool {
    a[0] < b[1] - EPS && b[0] < a[1] - EPS
}

pub(crate) fn covers(outer: Range, inner: Range) -> bool {
    outer[0] <= inner[0] + EPS && inner[1] <= outer[1] + EPS
}

/// What is left of the ranges without `hole`.
pub fn without(ranges: &[Range], hole: Range) -> Vec<Range> {
    if hole[1] - hole[0] < EPS {
        return ranges.to_vec();
    }
    let pieces = ranges.iter().flat_map(|&[low, high]| {
        if overlap([low, high], hole) {
            [[low, hole[0]], [hole[1], high]]
        } else {
            [[low, high], [high, high]]
        }
    });
    pieces.filter(|[low, high]| high - low > EPS).collect()
}

/// Every corner with the one after it.
pub(crate) fn nexts(corners: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    let next = corners.iter().copied().cycle().skip(1);
    corners.iter().copied().zip(next)
}

/// Whether a line that leaves a direction by `aside` over a length of `ahead` runs in it.
pub(crate) fn is_straight(aside: f64, ahead: f64) -> bool {
    aside.abs() <= LEVEL && aside.abs() < ahead.abs()
}

/// The outline with every side that hardly leaves the direction of the joists, or the one square to them, right in it.
/// Sides in a row that bend away together, as those of an arc, stay as they are.
fn straightened(corners: &[DVec2]) -> Vec<DVec2> {
    let mut out = corners.to_vec();
    for is_level in [true, false] {
        let turned = |c: DVec2| if is_level { c } else { DVec2::new(c.y, c.x) };
        // The corners that lie on one line have the number of the first of them.
        let mut lines: Vec<usize> = (0..corners.len()).collect();
        let next = (1..corners.len()).chain([0]);
        for ((from, to), (index, next)) in nexts(corners).zip(next.enumerate()) {
            let way = turned(to) - turned(from);
            let (Some(&own), Some(&other)) = (lines.get(index), lines.get(next)) else {
                continue;
            };
            if is_straight(way.y, way.x) {
                for line in lines.iter_mut().filter(|line| **line == other) {
                    *line = own;
                }
            }
        }
        for line in 0..corners.len() {
            let own = corners.iter().zip(&lines).filter(|(_, own)| **own == line);
            let heights = own.map(|(corner, _)| turned(*corner).y);
            let (low, high) = heights.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            if high <= low || high - low > LEVEL {
                continue;
            }
            for (corner, _) in out.iter_mut().zip(&lines).filter(|(_, own)| **own == line) {
                let own = if is_level {
                    &mut corner.y
                } else {
                    &mut corner.x
                };
                *own = f64::midpoint(low, high);
            }
        }
    }
    if Region::new(out.clone(), Vec::new()).is_ok() {
        out
    } else {
        corners.to_vec()
    }
}

/// Without the corners on a line that is askew to the joists: a timber along it goes on there. Each side that is left
/// keeps the lowest number of its parts.
fn joined(corners: &mut Vec<DVec2>, sides: &mut Vec<u32>) {
    let is_askew = |way: DVec2| {
        let along = way.normalize_or_zero();
        along.x.abs() >= STRAIGHT && along.y.abs() >= STRAIGHT
    };
    let mut index = 0;
    while index < corners.len() && corners.len() > 3 && corners.len() == sides.len() {
        let count = corners.len();
        let at = |offset: usize| corners.get((index + offset) % count).copied();
        let (Some(before), Some(own), Some(after)) = (at(count - 1), at(0), at(1)) else {
            return;
        };
        let (way, along) = (own - before, (after - before).normalize_or_zero());
        let is_on = is_askew(way)
            && is_askew(after - own)
            && way.dot(after - own) > 0.0
            && way.perp_dot(along).abs() < EPS;
        if !is_on {
            index += 1;
            continue;
        }
        corners.remove(index);
        let number = sides.remove(index);
        // The side before it goes on; the first corner is on the last side.
        let last = sides.len() - 1;
        if let Some(side) = sides.get_mut(index.checked_sub(1).unwrap_or(last)) {
            *side = number.min(*side);
        }
    }
}

/// Where the floor lies in the world.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    origin: DVec2,
    across: DVec2,
    along: DVec2,
    level: f64,
    tilt: Option<Tilt>,
}

#[derive(Debug, Clone, Copy)]
struct Tilt {
    rise: DVec2,
    x: DVec3,
    y: DVec3,
    up: DVec3,
}

impl Tilt {
    fn new(along: DVec2, rise: DVec2) -> Self {
        let y = along.extend(along.dot(rise)).normalize();
        let up = (-rise).extend(1.0).normalize();
        Self {
            rise,
            x: y.cross(up),
            y,
            up,
        }
    }
}

// Where the top projects beyond an edge, pull that edge back by the
// projection of the depth. Intersect consecutive shifted lines, rather
// than shortening every joist alike (which would miss the rim).
fn setback(corners: &[DVec2], shift: DVec2) -> Vec<DVec2> {
    let origin = corners.first().copied().unwrap_or_default();
    let sign = nexts(corners)
        .map(|(a, b)| (a - origin).perp_dot(b - origin))
        .sum::<f64>()
        .signum();
    let offset = |edge: DVec2| {
        let inside = edge.perp().normalize_or_zero() * sign;
        inside * (-shift.dot(inside)).max(0.0)
    };
    corners
        .last()
        .into_iter()
        .chain(corners)
        .copied()
        .zip(nexts(corners))
        .map(|(a, (b, c))| {
            let from = (b - a).normalize_or_zero();
            let to = (c - b).normalize_or_zero();
            let cross = from.perp_dot(to);
            let d = offset(from);
            if cross.abs() < 1e-10 {
                b + d
            } else {
                b + d + from * ((offset(to) - d).perp_dot(to) / cross)
            }
        })
        .collect()
}

impl Place {
    pub fn plan(&self, point: DVec2) -> DVec2 {
        let from = point - self.origin;
        if let Some(t) = self.tilt {
            let d = from.extend(t.rise.dot(from));
            return DVec2::new(d.dot(t.x), d.dot(t.y));
        }
        DVec2::new(from.dot(self.across), from.dot(self.along))
    }

    /// Where a layer of a sloping floor has to end so that its face at this height stands past none of these sides in the
    /// world, counter-clockwise whichever way they run. None for a level floor.
    pub fn plumb_below(&self, corners: &[DVec2], up: f64) -> Option<Vec<DVec2>> {
        let shift = self.tilt?.up.truncate() * up;
        let mut outline: Vec<DVec2> = corners.iter().map(|at| self.plan(*at - shift)).collect();
        if nexts(&outline).map(|(a, b)| a.perp_dot(b)).sum::<f64>() < 0.0 {
            outline.reverse();
        }
        Some(outline)
    }

    pub fn point(&self, x: f64, y: f64, up: f64) -> DVec3 {
        if let Some(t) = self.tilt {
            return self.origin.extend(self.level) + x * t.x + y * t.y + up * t.up;
        }
        let point = self.origin + self.across * x + self.along * y;
        point.extend(self.level + up)
    }

    pub fn depth(&self, point: DVec3, up: f64) -> f64 {
        match self.tilt {
            Some(t) => (point - self.origin.extend(self.level)).dot(t.up) + up,
            None => point.z + up - self.level,
        }
    }

    /// A frame at a point of the plan, with X along the joists or across them, and Z up.
    pub fn frame(&self, x: f64, y: f64, up: f64, runs_along: bool) -> Result<Frame, GeomError> {
        let direction = if runs_along { DVec2::Y } else { DVec2::X };
        self.frame_along(DVec2::new(x, y), up, direction)
    }

    /// The same with X in any direction of the plan.
    pub fn frame_along(&self, at: DVec2, up: f64, direction: DVec2) -> Result<Frame, GeomError> {
        if let Some(t) = self.tilt {
            let x = t.x * direction.x + t.y * direction.y;
            return Frame::new(self.point(at.x, at.y, up), x, t.up.cross(x));
        }
        let direction = self.across * direction.x + self.along * direction.y;
        let direction = direction.extend(0.0);
        Frame::new(
            self.point(at.x, at.y, up),
            direction,
            DVec3::Z.cross(direction),
        )
    }

    /// A frame with X up, Y in a direction of the plan and Z on the left of that.
    pub fn upright(&self, at: DVec2, up: f64, direction: DVec2) -> Result<Frame, GeomError> {
        let direction = self.across * direction.x + self.along * direction.y;
        Frame::new(self.point(at.x, at.y, up), DVec3::Z, direction.extend(0.0))
    }
}

/// Where a strip of the floor ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bound {
    /// Up to here the whole width of the strip is floor.
    pub square: f64,
    /// Where a single edge of the floor crosses the two sides of the strip.
    pub edge: Option<[f64; 2]>,
    /// Where the next edge does, if one corner of the floor points out of the strip: each cuts it on its side.
    pub next: Option<[f64; 2]>,
}

impl Bound {
    pub fn at(square: f64) -> Self {
        Self {
            square,
            edge: None,
            next: None,
        }
    }

    /// The edges that cut the strip.
    pub(crate) fn edges(&self) -> impl Iterator<Item = Range> {
        self.edge.into_iter().chain(self.next)
    }

    /// Where the strip ends on a line along it, at this part of its width.
    pub(crate) fn at_part(&self, part: f64, nearer: fn(f64, f64) -> f64) -> f64 {
        let edges = self.edges().map(|[a, b]| a + (b - a) * part);
        edges.reduce(nearer).unwrap_or(self.square)
    }

    /// The part of the width at which the corner lies.
    pub(crate) fn corner(&self) -> Option<f64> {
        let (Some([a, b]), Some([c, d])) = (self.edge, self.next) else {
            return None;
        };
        Some((a - c) / ((a - c) - (b - d)))
    }

    /// The farthest point of the strip.
    pub(crate) fn tip(&self, nearer: fn(f64, f64) -> f64, farther: fn(f64, f64) -> f64) -> f64 {
        let corner = self.corner().unwrap_or_default();
        let ends = [0.0, corner, 1.0].map(|part| self.at_part(part, nearer));
        ends.into_iter().reduce(farther).unwrap_or(self.square)
    }

    /// True if one edge of the floor ends the strip square.
    pub fn is_level(&self) -> bool {
        self.next.is_none() && self.edge.is_some_and(|[a, b]| (a - b).abs() < EXACT)
    }

    /// The end of two strips side by side, `other` on the right.
    fn or(self, other: Self, nearer: fn(f64, f64) -> f64) -> Self {
        let same = |[a, b]: Range, [c, d]: Range| (a - c).abs() < EPS && (b - d).abs() < EPS;
        let (edge, next) = match (self.edge, self.next, other.edge) {
            (Some(own), None, Some(new)) if same(own, new) => (self.edge, None),
            (Some(_), Some(own), Some(new)) if same(own, new) => (self.edge, self.next),
            // A corner that points out: each edge is the nearer one on its side.
            (Some(own), None, Some(new)) => {
                let [left, right] = [own[0] - new[0], own[1] - new[1]];
                let is_out = nearer(own[0], new[0]) == own[0] && nearer(own[1], new[1]) == new[1];
                let corner = left / (left - right);
                if is_out && corner.is_finite() {
                    (self.edge, other.edge)
                } else {
                    (None, None)
                }
            }
            _ => (None, None),
        };
        Self {
            square: nearer(self.square, other.square),
            edge,
            next,
        }
    }

    /// The same end where a girder with a face at `at` takes a part of what sticks out.
    pub(crate) fn up_to(self, at: f64, width: f64, nearer: fn(f64, f64) -> f64) -> Self {
        let level = [at, at];
        let (edge, next) = match (self.edge, self.next) {
            (Some(own), None) if nearer(own[0], at) == own[0] => (Some(own), Some(level)),
            (Some(own), None) => (Some(level), Some(own)),
            _ => (None, None),
        };
        Self { edge, next, ..self }.plain(width)
    }

    /// Without a cut that takes next to nothing of the width.
    fn plain(self, width: f64) -> Self {
        match self.corner().map(|corner| corner * width) {
            Some(corner) if corner < SLIVER || corner > width - SLIVER => Self::at(self.square),
            _ => self,
        }
    }
}

/// A stretch along the joists in which a strip is floor over its whole width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Span {
    pub low: Bound,
    pub high: Bound,
}

impl Span {
    pub fn range(&self) -> Range {
        [self.low.square, self.high.square]
    }
}

/// The outline.
#[derive(Debug, Clone)]
pub(crate) struct Area {
    /// Anticlockwise.
    pub corners: Vec<DVec2>,
    pub size: DVec2,
}

impl Area {
    /// The outline with the place of the floor, and the numbers of its sides in the same order.
    pub fn new(floor: &Floor, rise: DVec2) -> Option<(Self, Place, Vec<u32>)> {
        let along = floor.along.normalize_or(DVec2::Y);
        let mut place = Place {
            origin: floor.corners.first().copied().unwrap_or_default(),
            across: DVec2::new(along.y, -along.x),
            along,
            level: floor.level,
            tilt: (rise != DVec2::ZERO).then(|| Tilt::new(along, rise)),
        };
        let inset;
        let outline = if let Some(t) = place.tilt {
            inset = setback(&floor.corners, t.up.truncate() * floor.rules.joist.height);
            // At a narrow return the two mitres may pass one another. A
            // reversed edge can still enclose a perfectly valid but wrong area.
            if nexts(&floor.corners)
                .zip(nexts(&inset))
                .any(|((a, b), (c, d))| (b - a).dot(d - c) <= 0.0)
            {
                return None;
            }
            &inset
        } else {
            &floor.corners
        };
        let mut corners: Vec<DVec2> = outline.iter().map(|c| place.plan(*c)).collect();
        if place.tilt.is_some() {
            Region::new(corners.clone(), Vec::new()).ok()?;
        }
        corners = straightened(&corners);
        let mut sides = floor.sides.clone();
        let twice: f64 = nexts(&corners).map(|(a, b)| a.perp_dot(b)).sum();
        if twice < 0.0 {
            corners.reverse();
            sides.reverse();
            if !sides.is_empty() {
                sides.rotate_left(1);
            }
        }
        if floor.rules.rim.is_none() {
            joined(&mut corners, &mut sides);
        }
        let low = corners.iter().copied().fold(DVec2::MAX, DVec2::min);
        let high = corners.iter().copied().fold(DVec2::MIN, DVec2::max);
        for corner in &mut corners {
            *corner -= low;
        }
        if place.tilt.is_some() {
            let origin = place.point(low.x, low.y, 0.0);
            place.origin = origin.truncate();
            place.level = origin.z;
        } else {
            place.origin += place.across * low.x + place.along * low.y;
        }
        let size = high - low;
        Some((Self { corners, size }, place, sides))
    }

    /// The stretches of a strip that are floor, from the lowest to the highest.
    pub fn spans(&self, strip: Range) -> Vec<Span> {
        let is_upright = |a: DVec2, b: DVec2| (a.x - b.x).abs() < NOISE;
        // Beside a side that runs along the strip the strip may begin a little too early. Any other corner counts.
        let upright = nexts(&self.corners).filter(|(a, b)| is_upright(*a, *b));
        let upright: Vec<f64> = upright.map(|(a, _)| a.x).collect();
        let beside = |at: f64| {
            let near = upright.iter().copied();
            near.filter(move |x| (x - at).abs() < EPS)
        };
        let from = beside(strip[0]).fold(strip[0], f64::max) + NOISE;
        let to = beside(strip[1]).fold(strip[1], f64::min) - NOISE;
        spans_in(std::slice::from_ref(&self.corners), strip, [from, to])
    }

    /// The outline without a strip along every side, as wide as the timbers that `sides` have. Where
    /// the strips beside a side meet before its own ends, both of its corners lie there. None if the strips have no
    /// room. The size stays that of the whole.
    pub fn behind(&self, sides: &[Side]) -> Option<Self> {
        let sides = self.corners.iter().zip(sides);
        let sides = sides.map(|(from, side)| {
            let width = if side.is_end { 0.0 } else { side.width };
            (*from, side.way, width)
        });
        let sides: Vec<(DVec2, DVec2, f64)> = sides.collect();
        let mut left: Vec<usize> = (0..sides.len()).collect();
        let corners = loop {
            let own: Vec<_> = left.iter().filter_map(|index| sides.get(*index)).collect();
            if own.len() < 3 {
                return None;
            }
            // The corner at the begin of each side that is left.
            let before = own.iter().cycle().skip(own.len() - 1);
            let moved = own.iter().zip(before);
            let moved = moved.map(|(side, before)| meeting(before, side));
            let moved = moved.collect::<Option<Vec<DVec2>>>()?;
            // Of those that would run backwards the one that vanishes first as the strips grow.
            let lost = nexts(&moved).zip(&own).enumerate();
            let lost = lost.filter_map(|(at, ((from, to), (_, way, _)))| {
                let length = way.length();
                let rest = (to - from).dot(way.normalize_or_zero());
                (rest <= 1.0).then(|| (at, length / (length - rest).max(NOISE)))
            });
            let lost = lost.reduce(|a, b| if b.1 < a.1 { b } else { a });
            let Some((lost, _)) = lost else {
                break moved;
            };
            left.remove(lost);
        };
        if Region::new(corners.clone(), Vec::new()).is_err() {
            return None;
        }
        // A side that is gone begins and ends where the next one begins.
        let all = (0..sides.len()).map(|index| {
            let next = left.iter().position(|own| *own >= index).unwrap_or(0);
            corners.get(next).copied()
        });
        Some(Self {
            corners: all.collect::<Option<Vec<DVec2>>>()?,
            size: self.size,
        })
    }

    /// The stretch of a strip that has all of `along` in it.
    pub fn span_with(&self, strip: Range, along: Range) -> Option<Span> {
        let mut spans = self.spans(strip).into_iter();
        spans.find(|span| covers(span.range(), along))
    }

    /// True if the edge of the floor runs along the joists at `x`, all along the range.
    pub fn is_edge(&self, x: f64, along: Range) -> bool {
        let edges = nexts(&self.corners).filter(|(a, b)| {
            (a.x - x).abs() < EPS && (b.x - x).abs() < EPS && (a.y - b.y).abs() > EPS
        });
        let left = edges.fold(vec![along], |left, (a, b)| {
            without(&left, [a.y.min(b.y), a.y.max(b.y)])
        });
        left.is_empty()
    }

    /// The rectangle with the distance around it. Where the edge of the floor is no further away than
    /// that, it ends there, and it ends at a rim as wide as `rim` that it reaches into.
    pub fn grown(&self, x: Range, y: Range, by: f64, rim: f64) -> (Range, Range) {
        let swapped: Vec<DVec2> = self.corners.iter().map(|c| DVec2::new(c.y, c.x)).collect();
        (
            grown_across(&self.corners, x, y, by, 0.0),
            grown_across(&swapped, y, x, by, rim),
        )
    }
}

/// Where two sides meet that move to the left; each is where it begins, its way and how far it moves.
fn meeting(
    (from, way, by): &(DVec2, DVec2, f64),
    (next, next_way, by_next): &(DVec2, DVec2, f64),
) -> Option<DVec2> {
    let (along, next_along) = (way.normalize_or_zero(), next_way.normalize_or_zero());
    let cross = along.perp_dot(next_along);
    if cross.abs() < STRAIGHT {
        let is_next = (*from + *way).distance(*next) < EPS;
        return is_next.then(|| *next + next_along.perp() * *by_next);
    }
    let to = *from + *way;
    let corner = if to.distance(*next) < NOISE {
        *next
    } else {
        *from + along * ((*next - *from).perp_dot(next_along) / cross)
    };
    Some(corner + (next_along * *by - along * *by_next) / cross)
}

/// The stretches of a strip along Y that lie inside of closed lines over the whole width. A line inside
/// of another one is a hole.
pub(crate) fn spans(rings: &[Vec<DVec2>], strip: Range) -> Vec<Span> {
    let mut spans = spans_in(rings, strip, [strip[0] + EPS, strip[1] - EPS]);
    for bound in spans
        .iter_mut()
        .flat_map(|own| [&mut own.low, &mut own.high])
    {
        if bound.next.is_some() {
            *bound = Bound::at(bound.square);
        }
    }
    spans
}

/// The same with what is looked at of the strip.
fn spans_in(rings: &[Vec<DVec2>], strip: Range, [from, to]: Range) -> Vec<Span> {
    if to <= from {
        return Vec::new();
    }
    let between = rings.iter().flatten().map(|corner| corner.x);
    let mut stops: Vec<f64> = between.filter(|x| from < *x && *x < to).collect();
    stops.extend([from, to]);
    stops.sort_by(f64::total_cmp);
    let mut spans: Option<Vec<Span>> = None;
    for part in stops.windows(2) {
        let &[from, to] = part else { continue };
        if to - from < 1e-9 {
            continue;
        }
        let here = slab(rings, [from, to], strip);
        spans = Some(match spans {
            None => here,
            Some(before) => meet(&before, &here),
        });
    }
    let mut spans = spans.unwrap_or_default();
    for span in &mut spans {
        span.low = span.low.plain(strip[1] - strip[0]);
        span.high = span.high.plain(strip[1] - strip[0]);
    }
    spans
}

/// The same for a strip without a corner between its sides.
fn slab(rings: &[Vec<DVec2>], [from, to]: Range, strip: Range) -> Vec<Span> {
    let edges = rings.iter().flat_map(|ring| nexts(ring));
    let crossing = edges.filter_map(|(a, b)| {
        let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
        if a.x > from || b.x < to || b.x - a.x < 1e-9 {
            return None;
        }
        let at = |x: f64| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
        Some(([at(from), at(to)], strip.map(at)))
    });
    let mut crossing: Vec<(Range, Range)> = crossing.collect();
    crossing.sort_by(|(a, _), (b, _)| (a[0] + a[1]).total_cmp(&(b[0] + b[1])));
    let pairs = crossing.chunks(2).filter_map(|pair| {
        let &[(low, low_edge), (high, high_edge)] = pair else {
            return None;
        };
        Some(Span {
            low: Bound {
                square: low[0].max(low[1]),
                edge: Some(low_edge),
                next: None,
            },
            high: Bound {
                square: high[0].min(high[1]),
                edge: Some(high_edge),
                next: None,
            },
        })
    });
    pairs
        .filter(|span| span.high.square - span.low.square > EPS)
        .collect()
}

fn grown_across(corners: &[DVec2], x: Range, y: Range, by: f64, reach: f64) -> Range {
    let edges = nexts(corners).filter_map(|(a, b)| {
        let is_beside = overlap(y, [a.y.min(b.y), a.y.max(b.y)]);
        ((a.x - b.x).abs() < EPS && is_beside).then_some(a.x)
    });
    let (mut low, mut high) = (x[0] - by, x[1] + by);
    for edge in edges {
        if (low - SNAP..=x[0] + SNAP + reach).contains(&edge) {
            low = edge;
        }
        if (x[1] - SNAP - reach..=high + SNAP).contains(&edge) {
            high = edge;
        }
    }
    [low, high]
}

/// What is floor in both of two strips side by side.
fn meet(first: &[Span], second: &[Span]) -> Vec<Span> {
    let pairs = first.iter().flat_map(|a| {
        second.iter().map(move |b| Span {
            low: a.low.or(b.low, f64::max),
            high: a.high.or(b.high, f64::min),
        })
    });
    pairs
        .filter(|span| span.high.square - span.low.square > EPS)
        .collect()
}
