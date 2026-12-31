//! What lies along each side of a floor. It is decided once, on the whole outline, for all that is built there.

use frato_geom::DVec2;

use crate::area::{Area, Range, is_straight, nexts, overlap};
use crate::error::{FloorError, Note, Result};
use crate::joists::SHORTEST;
use crate::plan::{Floor, STRAIGHT};

/// How a side of the floor lies to the joists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Course {
    /// It runs with them.
    Along,
    /// They end at it square.
    Square,
    /// They meet it at 45 degrees or more: they run through to it.
    Across,
    /// They meet it at less than that: a timber lies along it, and they end at that.
    Beside,
}

impl Course {
    fn of(from: DVec2, to: DVec2) -> Self {
        let way = to - from;
        let along = way.normalize_or_zero();
        if along.x.abs() < STRAIGHT {
            Self::Along
        } else if along.y.abs() < STRAIGHT {
            Self::Square
        } else if way.x.abs() >= way.y.abs() || is_straight(way.y.abs() - way.x.abs(), way.y) {
            Self::Across
        } else {
            Self::Beside
        }
    }

    pub fn is_askew(self) -> bool {
        matches!(self, Self::Across | Self::Beside)
    }
}

/// A side of the outline.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    pub number: u32,
    pub course: Course,
    /// How wide the timbers along it are that joists end at: the rim, or the edge timbers of a steep side.
    pub width: f64,
    /// From its begin to its end.
    pub way: DVec2,
    /// No side of the floor but the end of the timber along the one beside it, which is square.
    pub is_end: bool,
}

/// The sides of a floor with what lies along them, in the order of both outlines.
#[derive(Debug, Clone)]
pub(crate) struct Sides {
    pub all: Vec<Side>,
    /// The outline of the floor. An end of a timber begins and ends in one point of it.
    pub outer: Area,
    /// What the timbers leave of it for the joists.
    pub inner: Area,
}

impl Sides {
    /// None if the timbers have no room.
    fn new(whole: &Area, own: &[Side], has_square_ends: bool) -> Option<Self> {
        let before = own.iter().cycle().skip(own.len().max(1) - 1);
        let sides = own.iter().zip(before).zip(&whole.corners);
        let sides = sides.flat_map(|((side, before), corner)| {
            let [way, way_before] = [side.way, before.way].map(DVec2::normalize_or_zero);
            // Beside a side without a timber that is nearly in line with it one ends square. Cut along that side it
            // would run out in a long wedge. At a corner that points into the floor the joist along that side goes on
            // beside the timber, which ends at it.
            let bend = way_before.perp_dot(way);
            let is_in_line = way.dot(way_before) > 0.0 && bend > 0.0 && bend < 0.5;
            let end = match (before.width > 0.0, side.width > 0.0) {
                (false, true) => Some((side, way.perp() * side.width)),
                (true, false) => Some((before, -way_before.perp() * before.width)),
                _ => None,
            };
            let end = end.filter(|_| is_in_line && has_square_ends);
            let end = end.map(|(of, way)| Side {
                way,
                is_end: true,
                ..*of
            });
            let both = end.into_iter().chain([*side]);
            both.map(|side| (*corner, side))
        });
        let (corners, all): (Vec<DVec2>, Vec<Side>) = sides.unzip();
        let outer = Area {
            corners,
            size: whole.size,
        };
        let inner = outer.behind(&all)?;
        Some(Self { all, outer, inner })
    }
}

/// The sides of `whole` with these numbers. Along a side that is so steep to the joists that it runs beside them, a
/// timber lies as along one that runs with them. Where the floor is too narrow for all of these, the shortest sides go
/// without, and that is said.
pub(crate) fn sides(floor: &Floor, whole: &Area, numbers: &[u32]) -> Result<(Sides, Option<Note>)> {
    let rules = &floor.rules;
    let own = |wanted: f64, courses: &dyn Fn(Course) -> bool| {
        let sides = nexts(&whole.corners).zip(numbers);
        let sides = sides.map(|((from, to), number)| {
            let course = Course::of(from, to);
            Side {
                number: *number,
                course,
                width: if courses(course) { wanted } else { 0.0 },
                way: to - from,
                is_end: false,
            }
        });
        sides.collect::<Vec<_>>()
    };
    if let Some(rim) = rules.rim {
        let own = own(rim, &|course| course != Course::Along);
        let sides = Sides::new(whole, &own, false).ok_or(FloorError::Rim)?;
        return Ok((sides, None));
    }
    if !rules.edges {
        let sides = Sides::new(whole, &own(0.0, &|_| false), true);
        return Ok((sides.ok_or(FloorError::Unsolved)?, None));
    }
    let width = f64::from(rules.edge_count()) * rules.joist.width;
    let mut own = own(width, &|course| course == Course::Beside);
    let mut narrow = Vec::new();
    let mut sides = match Sides::new(whole, &own, true) {
        Some(sides) => sides,
        None => {
            narrow = one_by_one(whole, &mut own);
            Sides::new(whole, &own, true).ok_or(FloorError::Unsolved)?
        }
    };
    // Beside askew ones a side that runs with the joists may be too short for a joist of its own.
    for _ in 0..own.len() {
        let before = own.iter().cycle().skip(own.len().max(1) - 1);
        let after = own.iter().cycle().skip(1);
        let lines = nexts(&sides.inner.corners).zip(&sides.all);
        let lines = lines.filter(|(_, side)| !side.is_end);
        let bare = lines.zip(before.zip(after));
        let bare = bare.map(|(((from, to), side), (before, after))| {
            let is_bare = side.course == Course::Along
                && side.width == 0.0
                && (before.course.is_askew() || after.course.is_askew());
            is_bare && !has_joist(floor, &sides.inner, from, to)
        });
        let bare: Vec<bool> = bare.collect();
        if !bare.contains(&true) {
            break;
        }
        let mut wider = own.clone();
        for (side, _) in wider.iter_mut().zip(bare).filter(|(_, bare)| *bare) {
            side.width = width;
        }
        let Some(next) = Sides::new(whole, &wider, true) else {
            break;
        };
        (own, sides) = (wider, next);
    }
    let note = (!narrow.is_empty()).then_some(Note::NarrowSides(narrow));
    Ok((sides, note))
}

/// Leaves out the timbers that find no room beside the others, the longest ones first, and tells the numbers and lengths
/// of their sides.
fn one_by_one(whole: &Area, sides: &mut [Side]) -> Vec<(u32, f64)> {
    let wanted = sides.iter().map(|side| (side.way.length(), side.width));
    let mut order: Vec<(usize, (f64, f64))> = wanted.enumerate().collect();
    order.sort_by(|(_, a), (_, b)| b.0.total_cmp(&a.0));
    for side in &mut *sides {
        side.width = 0.0;
    }
    let mut narrow = Vec::new();
    for (index, (length, width)) in order {
        if width <= 0.0 {
            continue;
        }
        let set = |sides: &mut [Side], width: f64| {
            let side = sides.get_mut(index)?;
            side.width = width;
            Some(side.number)
        };
        let number = set(sides, width);
        if Sides::new(whole, sides, true).is_none() {
            set(sides, 0.0);
            narrow.extend(number.map(|number| (number, length)));
        }
    }
    narrow.sort_by_key(|(number, _)| *number);
    narrow
}

/// Whether a joist fits along a side that runs with them.
fn has_joist(floor: &Floor, area: &Area, from: DVec2, to: DVec2) -> bool {
    let width = floor.rules.joist.width;
    // The floor lies on the left of its edge.
    let (x, along): (Range, Range) = if to.y < from.y {
        ([from.x, from.x + width], [to.y, from.y])
    } else {
        ([from.x - width, from.x], [from.y, to.y])
    };
    let spans = area.spans(x).into_iter().map(|span| span.range());
    let mut beside = spans.filter(|span| overlap(*span, along));
    beside.any(|[low, high]| high - low >= floor.rules.shortest.max(SHORTEST))
}
