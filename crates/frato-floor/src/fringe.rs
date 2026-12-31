//! The noggings along the sides that the joists run through to and that are askew to them. The joists keep all of their
//! bearing on the wall there, and between two of them short timbers lie along the edge, so that the sheets have wood.
//! They reach from one joist to the next: where the side ends before that, the row goes on along the sides beside it.

use frato_geom::{DVec2, DVec3, GeomError};

use crate::area::{EPS, EXACT, Place, Range, nexts, overlap, without};
use crate::blocking::NARROWEST;
use crate::division::Cells;
use crate::joists::{Layout, Timber};
use crate::laying::Field;
use crate::output::{End, EndCut, Member, Role};
use crate::plan::{Floor, Section};
use crate::sides::{Course, Sides};

/// So many square millimetres of two timbers may lie in each other by rounding.
const DUST: f64 = 5.0;

/// A corner at one end of a strip, and the way that the side beside it leaves it.
#[derive(Debug, Clone, Copy)]
struct Corner {
    at: DVec2,
    way: DVec2,
    is_ahead: bool,
}

impl Corner {
    /// The side beside it with the floor on its left.
    fn side(&self) -> Line {
        let way = if self.is_ahead { self.way } else { -self.way };
        (self.at, way)
    }
}

/// What lies across the joists, or ends in a strip: from where to where across them and along them.
type Taken = (Range, Range);

/// A point and a direction.
type Line = (DVec2, DVec2);

/// The strip along a side that its noggings fill.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fringe {
    side: u32,
    /// The side is askew to the joists. Along others noggings only lead on to the next joist.
    pub is_askew: bool,
    /// The floor lies on the left of the way from one to the other.
    from: DVec2,
    to: DVec2,
    /// The corners before and after those.
    before: DVec2,
    after: DVec2,
    width: f64,
}

/// The strips along the sides that joists end at and that no timber lies along, in the order of the outline.
/// With a rim there are none.
pub(crate) fn fringes(floor: &Floor, sides: &Sides) -> Vec<Fringe> {
    if floor.rules.rim.is_some() || !floor.rules.edges {
        return Vec::new();
    }
    // Without those that the timbers beside them leave nothing of.
    let lines = nexts(&sides.inner.corners).zip(&sides.all);
    let lines = lines.filter(|((from, to), _)| from.distance(*to) > EPS);
    let lines: Vec<_> = lines.collect();
    let before = lines.iter().cycle().skip(lines.len().max(1) - 1);
    let after = lines.iter().cycle().skip(1);
    let strips = lines.iter().zip(before.zip(after));
    let strips = strips.filter(|((_, side), _)| side.width == 0.0 && side.course != Course::Along);
    let strips = strips.map(|((line, side), (before, after))| Fringe {
        side: side.number,
        is_askew: side.course.is_askew(),
        from: line.0,
        to: line.1,
        before: before.0.0,
        after: after.0.1,
        width: floor.block_width(),
    });
    strips.collect()
}

impl Fringe {
    fn along(&self) -> DVec2 {
        (self.to - self.from).normalize_or(DVec2::X)
    }

    /// Where it lies across the joists.
    fn x(&self) -> Range {
        [self.from.x.min(self.to.x), self.from.x.max(self.to.x)]
    }

    /// The floor lies above it.
    fn is_low(&self) -> bool {
        self.to.x > self.from.x
    }

    /// The edge of the floor and the inner edge of the strip at a line along the joists.
    fn at(&self, x: f64) -> [DVec2; 2] {
        let along = self.along();
        let y = self.from.y + (x - self.from.x) * along.y / along.x;
        [y, y + self.width / along.x].map(|y| DVec2::new(x, y))
    }

    /// Whether something between these lines gets into it.
    pub fn hits(&self, x: Range, y: Range) -> bool {
        let own = self.x();
        self.would_hit([x[0].max(own[0]), x[1].min(own[1])], y)
    }

    /// The same as if it went on beyond its ends.
    fn would_hit(&self, x: Range, y: Range) -> bool {
        let points = x.map(|x| self.at(x));
        let heights = points.iter().flatten().map(|point| point.y);
        let (low, high) = heights.fold((f64::MAX, f64::MIN), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        x[1] - x[0] > EPS && overlap([low, high], y)
    }

    /// Whether a joist gets into it between these lines.
    fn is_in_way(&self, joist: &Timber, x: Range) -> bool {
        let x = [x[0].max(joist.x[0]), x[1].min(joist.x[1])];
        let [a, b] = x.map(|x| joist.y_at(x));
        self.would_hit(x, [a[0].min(b[0]), a[1].max(b[1])])
    }

    /// Whether noggings can end at a joist: it runs to the edge, not only into the strip.
    fn is_parted_by(&self, joist: &Timber, x: Range) -> bool {
        let middle = f64::midpoint(x[0].max(joist.x[0]), x[1].min(joist.x[1]));
        let [edge, inner] = self.at(middle).map(|point| point.y);
        let [low, high] = joist.y_at(middle);
        let half = f64::midpoint(edge, inner);
        let is_through = if self.is_low() {
            low <= half
        } else {
            high >= half
        };
        is_through && self.is_in_way(joist, x)
    }

    /// Whether the strip `next` goes on where this one ends, the same way across the joists.
    fn leads_to(&self, next: &Self) -> bool {
        self.to.distance(next.from) < EPS && self.is_low() == next.is_low()
    }

    fn corner(&self, is_ahead: bool) -> Corner {
        let (at, other) = if is_ahead {
            (self.to, self.after)
        } else {
            (self.from, self.before)
        };
        Corner {
            at,
            way: (other - at).normalize_or_zero(),
            is_ahead,
        }
    }

    /// The piece of it between two lines along the joists, anticlockwise.
    fn piece(&self, [from, to]: Range) -> Vec<DVec2> {
        let ([a, b], [c, d]) = (self.at(from), self.at(to));
        if self.is_low() {
            vec![a, c, d, b]
        } else {
            vec![c, a, b, d]
        }
    }
}

/// What is free of a strip between two joists, or between one and a corner.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    fringe: Fringe,
    x: Range,
}

impl Stretch {
    fn length(&self) -> f64 {
        self.x[1] - self.x[0]
    }

    /// Whether it goes up to the corner at an end of its strip.
    fn reaches(&self, is_ahead: bool) -> bool {
        let [low, high] = self.x;
        let end = if is_ahead == self.fringe.is_low() {
            high
        } else {
            low
        };
        (end - self.fringe.corner(is_ahead).at.x).abs() < EPS
    }

    /// The same in parts, in the way of the outline, between the ends of the boxes that get into it.
    fn apart(&self, boxes: &[Taken]) -> Vec<Self> {
        let boxes = boxes.iter().filter(|(x, y)| {
            let x = [x[0].max(self.x[0]), x[1].min(self.x[1])];
            self.fringe.would_hit(x, *y)
        });
        let [low, high] = self.x;
        let mut stops: Vec<f64> = boxes.flat_map(|(x, _)| *x).collect();
        stops.retain(|x| low + EPS < *x && *x < high - EPS);
        stops.sort_by(f64::total_cmp);
        stops.dedup_by(|next, last| *next - *last < EPS);
        let mut from = low;
        let parts = stops.into_iter().chain([high]).map(|to| Self {
            x: [std::mem::replace(&mut from, to), to],
            ..*self
        });
        let mut parts: Vec<Self> = parts.collect();
        if !self.fringe.is_low() {
            parts.reverse();
        }
        parts
    }

    /// Whether `next` goes on at the corner where this one ends.
    fn leads_to(&self, next: &Self) -> bool {
        self.fringe.leads_to(&next.fringe) && self.reaches(true) && next.reaches(false)
    }
}

/// The free stretches from one joist to the next, around the corners in between, where any of them is askew.
fn runs(fringes: &[Fringe], joists: &[&Timber]) -> Vec<Vec<Stretch>> {
    let count = fringes.len();
    let before = fringes.iter().cycle().skip(count.max(1) - 1);
    let start = fringes.iter().zip(before);
    let start = start
        .into_iter()
        .position(|(own, before)| !before.leads_to(own));
    let mut runs: Vec<Vec<Stretch>> = Vec::new();
    for fringe in fringes.iter().cycle().skip(start.unwrap_or(0)).take(count) {
        let own = fringe.x();
        let taken = joists
            .iter()
            .filter(|joist| fringe.is_parted_by(joist, own));
        let mut free = taken.fold(vec![own], |free, joist| without(&free, joist.x));
        if !fringe.is_low() {
            free.reverse();
        }
        for x in free {
            let next = Stretch { fringe: *fringe, x };
            let last = runs.last_mut();
            match last.filter(|run| run.last().is_some_and(|last| last.leads_to(&next))) {
                Some(run) => run.push(next),
                None => runs.push(vec![next]),
            }
        }
    }
    runs.retain(|run| run.iter().any(|own| own.fringe.is_askew));
    runs
}

/// One nogging before it is cut: the strip it lies in, from where to where, and the lines it ends at.
#[derive(Debug, Clone)]
struct Part {
    fringe: Fringe,
    x: Range,
    /// Without what goes on past a corner.
    edge: Range,
    lines: Vec<Line>,
}

impl Part {
    /// What is left of it between these lines beside the boxes that get into it.
    fn shape(&self, x: Range, boxes: &[Taken]) -> Vec<DVec2> {
        let shape = self.fringe.piece(x);
        let shape = self
            .lines
            .iter()
            .fold(shape, |shape, line| left_of(&shape, *line));
        let boxes = boxes.iter().filter(|own| self.is_hit(x, own));
        boxes.fold(shape, |shape, (at, y)| {
            // Along the edge they lie on the side of the floor. Past a corner that points into the floor they can also
            // lie on the other side.
            let ends = [x[0].max(at[0]), x[1].min(at[1])].map(|x| self.fringe.at(x)[0].y);
            let is_at_edge = overlap(self.edge, *at);
            let is_above = if self.fringe.is_low() {
                is_at_edge || y[0] > ends[0].max(ends[1]) - 1.0
            } else {
                !is_at_edge && y[1] > ends[0].min(ends[1]) + 1.0
            };
            let line = if is_above {
                (DVec2::new(0.0, y[0]), DVec2::NEG_X)
            } else {
                (DVec2::new(0.0, y[1]), DVec2::X)
            };
            left_of(&shape, line)
        })
    }

    fn is_hit(&self, x: Range, (at, y): &Taken) -> bool {
        let x = [x[0].max(at[0]), x[1].min(at[1])];
        self.fringe.would_hit(x, *y)
    }

    /// Its pieces: elements end in between.
    fn shapes(&self, boxes: &[Taken], cells: &Cells) -> Vec<Vec<DVec2>> {
        // A girder that leaves no room for one along a square side holds the noggings beside it.
        if !self.fringe.is_askew && boxes.iter().any(|own| self.is_hit(self.x, own)) {
            return Vec::new();
        }
        let along = self.fringe.along();
        let [low, high] = self.x;
        let joints = cells.crossings(self.fringe.from, along);
        let joints = joints.map(|at| self.fringe.from.x + along.x * at);
        let mut joints: Vec<f64> = joints
            .filter(|x| low + EPS < *x && *x < high - EPS)
            .collect();
        joints.sort_by(f64::total_cmp);
        let mut from = low;
        let pieces = joints.into_iter().chain([high]).map(|to| {
            let x = [from, to];
            from = to;
            self.shape(x, boxes)
        });
        pieces.collect()
    }
}

/// The noggings of a run. They part where a box begins or ends that leaves them less than their width, but one goes on
/// past that as long as it loses nothing by it. One that is too short is covered by the one beside it, if that lies nearly
/// in line with it.
fn parts(run: &[Stretch], boxes: &[Taken]) -> Vec<Part> {
    let length = |group: &[Stretch]| group.iter().map(Stretch::length).sum::<f64>();
    let fills = |group: &[Stretch]| {
        let part = part(group)?;
        Some(area(&part.shape(part.x, boxes)))
    };
    let mut groups: Vec<Vec<Stretch>> = Vec::new();
    for next in run.iter().flat_map(|own| own.apart(boxes)) {
        let joined = groups.last().and_then(|last| {
            let mut all = last.clone();
            all.push(next);
            let is_short = length(last) < NARROWEST || next.length() < NARROWEST;
            let is_one = all.iter().all(|own| own.fringe.side == next.fringe.side);
            let [before, after, whole] = [fills(last)?, fills(&[next])?, fills(&all)?];
            let lost = if is_short {
                before.min(after) / 2.0
            } else {
                0.0
            };
            let is_whole = whole > before + after - lost - DUST;
            ((is_short || is_one) && is_whole).then_some(all)
        });
        match (groups.last_mut(), joined) {
            (Some(last), Some(joined)) => *last = joined,
            _ => groups.push(vec![next]),
        }
    }
    groups.iter().filter_map(|group| part(group)).collect()
}

/// The nogging along the longest of these; none if it would leave the others by more than half of its width.
fn part(group: &[Stretch]) -> Option<Part> {
    let longest = group.iter().enumerate();
    let (at, base) = longest.reduce(|a, b| if b.1.length() > a.1.length() { b } else { a })?;
    let along = base.fringe.along();
    let mut part = Part {
        fringe: base.fringe,
        x: base.x,
        edge: base.x,
        lines: Vec::new(),
    };
    for (index, other) in group.iter().enumerate().filter(|(index, _)| *index != at) {
        let is_near = other.x.iter().all(|x| {
            let aside = other.fringe.at(*x)[0].y - base.fringe.at(*x)[0].y;
            (aside * along.x).abs() <= base.fringe.width / 2.0
        });
        if !is_near {
            return None;
        }
        part.x = [part.x[0].min(other.x[0]), part.x[1].max(other.x[1])];
        let turn = along.perp_dot(other.fringe.along());
        if (index > at) == (turn > 0.0) {
            part.lines.push((other.fringe.from, other.fringe.along()));
        }
    }
    part.edge = part.x;
    Some(part)
}

/// Lets a part go on where its run ends at a corner instead of a joist. `is_met` says whether another run ends there.
fn go_on(part: &mut Part, corner: Corner, is_met: bool, joists: &[&Timber], boxes: &[Taken]) {
    let (fringe, way) = (part.fringe, corner.way);
    let along = fringe.along();
    let turn = along.perp_dot(way);
    let is_right = corner.is_ahead == fringe.is_low();
    let sign = if is_right { 1.0 } else { -1.0 };
    // How far the next joist is, or the end of a girder. One in which the corner lies is there already if it gets into
    // the strip right there.
    let is_there = |x: f64, y: Range| {
        let [edge, inner] = fringe.at(x).map(|point| point.y);
        overlap([edge.min(inner), edge.max(inner)], y)
    };
    let near = |x: Range| if is_right { x[0] } else { x[1] };
    let ahead = |x: Range| (near(x) - corner.at.x) * sign;
    let is_around = |x: Range| x[0] < corner.at.x - EPS && corner.at.x + EPS < x[1];
    let free = joists.iter().filter(|joist| {
        if is_around(joist.x) {
            is_there(corner.at.x, joist.y_at(corner.at.x))
        } else {
            ahead(joist.x) > -EPS && fringe.is_in_way(joist, joist.x)
        }
    });
    let girders = boxes
        .iter()
        .filter(|(x, y)| ahead(*x) > -EPS && is_there(near(*x), *y));
    let free = free.map(|joist| joist.x).chain(girders.map(|(x, _)| *x));
    let free = free.map(|x| ahead(x).max(0.0)).reduce(f64::min);
    let on = if turn <= 0.0 {
        // The floor gets wider there.
        free.unwrap_or(0.0)
    } else if way.x * sign > EXACT {
        // So does the strip, up to the timber along the next side.
        let on = (way.x.abs() * fringe.width / turn).min(2.0 * fringe.width);
        on.min(free.unwrap_or(on))
    } else {
        0.0
    };
    if turn > 0.0 {
        let (at, side) = corner.side();
        // In a tip both sides have noggings, which meet halfway.
        let is_tip = is_met && way.x * sign < 0.0;
        let side = if is_tip {
            (side - along).normalize_or_zero()
        } else {
            side
        };
        part.lines.push((at, side));
    }
    if is_right {
        part.x[1] += on.max(0.0);
    } else {
        part.x[0] -= on.max(0.0);
    }
}

/// What of a shape lies on the floor: at a neck of it another side can run through the strip.
fn on_floor(mut shape: Vec<DVec2>, corners: &[DVec2]) -> Vec<DVec2> {
    for (from, to) in nexts(corners) {
        // The part of that side that lies in the shape, more than on its edge.
        let mut inside = [0.0_f64, 1.0];
        for (a, b) in nexts(&shape) {
            let along = (b - a).normalize_or_zero();
            let [start, end] = [from, to].map(|point| along.perp_dot(point - a) - EPS);
            let at = start / (start - end);
            match (start > 0.0, end > 0.0) {
                (true, true) => {}
                (false, true) => inside[0] = inside[0].max(at),
                (true, false) => inside[1] = inside[1].min(at),
                (false, false) => inside = [1.0, 0.0],
            }
        }
        if (inside[1] - inside[0]) * from.distance(to) > EPS {
            shape = left_of(&shape, (from, to - from));
        }
    }
    shape
}

/// Whether the boxes around two shapes overlap.
fn is_near(one: &[DVec2], other: &[DVec2]) -> bool {
    let around = |shape: &[DVec2]| {
        let low = shape.iter().copied().fold(DVec2::MAX, DVec2::min);
        let high = shape.iter().copied().fold(DVec2::MIN, DVec2::max);
        ([low.x, high.x], [low.y, high.y])
    };
    let (one, other) = (around(one), around(other));
    overlap(one.0, other.0) && overlap(one.1, other.1)
}

/// How much a shape covers that runs anticlockwise.
fn area(shape: &[DVec2]) -> f64 {
    nexts(shape).map(|(a, b)| a.perp_dot(b)).sum::<f64>() / 2.0
}

/// What of a shape lies on the left of a line.
fn left_of(shape: &[DVec2], (from, along): Line) -> Vec<DVec2> {
    let beside = |point: DVec2| along.perp_dot(point - from);
    let pieces = nexts(shape).flat_map(|(a, b)| {
        let (at_a, at_b) = (beside(a), beside(b));
        let crossing = (at_a * at_b < 0.0).then(|| a.lerp(b, at_a / (at_a - at_b)));
        (at_a >= 0.0).then_some(a).into_iter().chain(crossing)
    });
    pieces.collect()
}

/// The timber that fills a shape along a line with the floor on its left.
fn timber(
    shape: &[DVec2],
    fringe: &Fringe,
    height: f64,
    place: &Place,
) -> Result<Member, GeomError> {
    let along = fringe.along();
    let own = shape.iter().map(|point| {
        let from = *point - fringe.from;
        DVec2::new(from.dot(along), from.dot(along.perp()))
    });
    let own: Vec<DVec2> = own.collect();
    let start = (DVec2::MAX, DVec2::MIN);
    let (low, high) = own
        .iter()
        .fold(start, |(low, high), p| (low.min(*p), high.max(*p)));
    let (low, high, width) = (low.x, high.x, high.y);
    let cuts = nexts(&own).filter_map(|(a, b)| {
        let is_face = (a.y - b.y).abs() < EPS;
        let is_square = (a.x - b.x).abs() < EXACT && (a.x - low < EPS || high - a.x < EPS);
        let out = DVec2::new(b.y - a.y, a.x - b.x).normalize_or_zero();
        (!is_face && !is_square).then(|| EndCut {
            end: if out.x < 0.0 { End::Start } else { End::End },
            point: DVec3::new(a.x - low, a.y, 0.0),
            normal: out.extend(0.0),
        })
    });
    Ok(Member {
        key: String::new(),
        role: Role::Block,
        frame: place.frame_along(fringe.from + along * low, 0.0, along)?,
        length: high - low,
        section: Section {
            // Beside a header there may be less room.
            width: if width < fringe.width - EPS {
                width
            } else {
                fringe.width
            },
            height,
        },
        cuts: cuts.collect(),
        layer: None,
        element: None,
    })
}

/// A shape without what another one takes of it, cut along that side of the other that leaves the most.
fn cut_beside(shape: Vec<DVec2>, other: &[DVec2]) -> Vec<DVec2> {
    let both = Field::new(std::slice::from_ref(&shape)).within(&[other.to_vec()]);
    if both.area() <= DUST {
        return shape;
    }
    let cut = nexts(other).map(|(from, to)| left_of(&shape, (from, from - to)));
    let cut = cut.map(|shape| (area(&shape), shape));
    let most = cut.reduce(|a, b| if b.0 > a.0 { b } else { a });
    most.map_or(shape, |(_, shape)| shape)
}

/// The noggings between the timbers that the sides leave room for.
pub(crate) fn noggings(
    floor: &Floor,
    sides: &Sides,
    place: &Place,
    layout: &Layout,
    cells: &Cells,
) -> Result<Vec<Member>, GeomError> {
    let mut members = Vec::new();
    let mut shapes: Vec<Vec<DVec2>> = Vec::new();
    let ground = std::slice::from_ref(&sides.inner.corners);
    let (across, joists): (Vec<&Timber>, Vec<&Timber>) =
        layout.timbers.iter().partition(|timber| timber.is_across);
    // What lies across the joists they end at, or run beside.
    let holes = layout.holes.iter().map(|hole| (hole.headers, hole.outer));
    let boxes = across.iter().map(|timber| (timber.x, timber.y()));
    let boxes: Vec<Taken> = holes.chain(boxes).collect();
    let runs = runs(&fringes(floor, sides), &joists);
    let ends = runs.iter().flat_map(|run| {
        let ends = [(run.first(), false), (run.last(), true)];
        ends.into_iter().filter_map(|(own, is_ahead)| {
            let own = own.filter(|own| own.reaches(is_ahead))?;
            Some((own.fringe.corner(is_ahead).at, is_ahead))
        })
    });
    let ends: Vec<(DVec2, bool)> = ends.collect();
    for run in &runs {
        // Joists that hang in a girder there end in the strip.
        let ending = joists.iter().filter(|joist| {
            run.iter().any(|Stretch { fringe, x }| {
                fringe.is_in_way(joist, *x) && !fringe.is_parted_by(joist, *x)
            })
        });
        let ending = ending.map(|joist| {
            let [a, b] = joist.x.map(|x| joist.y_at(x));
            (joist.x, [a[0].min(b[0]), a[1].max(b[1])])
        });
        let boxes: Vec<Taken> = boxes.iter().copied().chain(ending).collect();
        let mut parts = parts(run, &boxes);
        for (part, own, is_ahead) in [
            (0, run.first(), false),
            (parts.len().max(1) - 1, run.last(), true),
        ] {
            let own = own.filter(|own| own.reaches(is_ahead));
            if let (Some(part), Some(own)) = (parts.get_mut(part), own) {
                let corner = own.fringe.corner(is_ahead);
                let mut others = ends.iter().filter(|(_, other)| *other != is_ahead);
                let is_met = others.any(|(at, _)| at.distance(corner.at) < EPS);
                go_on(part, corner, is_met, &joists, &boxes);
            }
        }
        // Only where enough of it is askew there are noggings, or where all joists get blocking at their ends.
        let ends = parts.iter().map(|part| part.x);
        let ends = ends.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
        let length = ends.map_or(0.0, |[low, high]| high - low);
        let square = run.iter().filter(|own| !own.fringe.is_askew);
        let askew = length - square.map(Stretch::length).sum::<f64>();
        if length < NARROWEST || (askew < NARROWEST && !floor.rules.blocking.ends) {
            continue;
        }
        // Named by the joist on the left of all of them.
        let first = parts
            .iter()
            .reduce(|a, b| if b.x[0] < a.x[0] { b } else { a });
        let beside = first.and_then(|first| {
            let at = |joist: &&&Timber| (joist.x[1] - first.x[0]).abs() < EPS;
            let mut beside = joists.iter().filter(at);
            beside.find(|joist| first.fringe.is_parted_by(joist, joist.x))
        });
        let beside = beside.map_or(String::new(), |joist| joist.key.replace('/', "."));
        for part in &parts {
            let fringe = &part.fringe;
            for (number, shape) in part.shapes(&boxes, cells).into_iter().enumerate() {
                let shape = on_floor(shape, &sides.inner.corners);
                // The end of a joist at a corner may reach into it from beside.
                let ends = joists.iter().map(|joist| {
                    let [left, right] = joist.x;
                    let [a, b] = joist.x.map(|x| joist.y_at(x));
                    let corners = [(left, a[0]), (right, b[0]), (right, b[1]), (left, a[1])];
                    corners.map(DVec2::from).to_vec()
                });
                let near = ends.filter(|own| is_near(own, &shape));
                let shape = near.fold(shape.clone(), |shape, own| cut_beside(shape, &own));
                let shape = shapes
                    .iter()
                    .fold(shape, |shape, other| cut_beside(shape, other));
                let body = Field::new(std::slice::from_ref(&shape));
                // In a narrow tip there is no room for it.
                if body.area() < NARROWEST * fringe.width / 2.0
                    || body.without(ground).area() > DUST
                    || body.within(&shapes).area() > DUST
                {
                    continue;
                }
                let middle = shape.iter().sum::<DVec2>() / shape.len().max(1) as f64;
                let end = if number == 0 {
                    String::new()
                } else {
                    format!("+{number}")
                };
                members.push(Member {
                    key: format!("s{}/block-{beside}{end}", fringe.side),
                    element: cells.at(middle),
                    ..timber(&shape, fringe, floor.rules.joist.height, place)?
                });
                shapes.push(shape);
            }
        }
    }
    Ok(members)
}
