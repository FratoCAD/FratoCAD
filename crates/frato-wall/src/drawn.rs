//! Details that somebody drew once. Every side of a part is held by a line of the place, such as an edge of
//! the opening or a face of the framing, and so the part fits another place of the same kind.
//! Specification: `docs/specs/details.md`, section 4.
//!
//! A place has coordinates of its own. At an opening `along` goes from its left edge to the right, as seen
//! from the room, and at a joint between two elements the same way from the joint. At a corner it goes from the crossing of the two base lines into the wall that holds the
//! part. `across` goes from the base line, the side of the room, to the outside, and `up` from the foot.

use frato_geom::DVec3;
use serde::{Deserialize, Serialize};

use crate::error::{Result, WallError};
use crate::fitting::Levels;
use crate::junction::Zones;
use crate::model::{OpeningId, WallId};
use crate::place::{EPS, WallGeo};

/// Most parts of a drawn detail.
pub const MAX_DRAWN: usize = 200;
/// A side as near as this to a line lies on it.
const ON_LINE: f64 = 1.0;
/// Most copies of a part that is repeated.
const MAX_COPIES: usize = 100;
/// No part is thinner, in millimetres.
const THINNEST: f64 = 1.0;
/// Nothing of a detail is further from its place.
const FARTHEST: f64 = 1.0e5;
const MAX_LINES: usize = 60;

/// A line of a place that can hold the side of a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Line {
    /// The edges of an opening as seen from the room, and the line between them.
    Left,
    Right,
    Middle,
    /// Where two elements of a wall meet.
    Joint,
    /// The face of a wall towards the room, and the other one. Along a wall it is the other wall of the
    /// corner that they belong to, and so it is with the next two.
    Room,
    Outside,
    /// The faces of the framing: `Inner(0)` and `Outer(0)`; higher numbers are the far faces of the layers
    /// beyond.
    Inner(u8),
    Outer(u8),
    Foot,
    /// The upper side of the bottom plate.
    PlateTop,
    /// The lower and the upper edge of an opening.
    Sill,
    Lintel,
    /// The underside of the top plates, and the upper edge of the wall.
    PlatesUnder,
    Top,
}

/// A line and how far beyond it a side lies, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hold {
    pub line: Line,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub at: f64,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// What holds the two sides of a part in one direction. With the same line on both sides it keeps its size.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Held {
    pub low: Hold,
    pub high: Hold,
}

impl Held {
    pub fn stretches(&self) -> bool {
        self.low.line != self.high.line
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Along,
    Across,
    Up,
}

impl Direction {
    pub const ALL: [Self; 3] = [Self::Along, Self::Across, Self::Up];

    /// Of three values the one for this direction.
    pub fn of(self, [along, across, up]: [f64; 3]) -> f64 {
        match self {
            Self::Along => along,
            Self::Across => across,
            Self::Up => up,
        }
    }
}

/// How a part shall be held in one direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// Between the lines beside it.
    Stretch,
    /// By the nearest of them, with its size.
    Shift,
    /// By the lower one, and by the higher one.
    Near,
    Far,
    /// By the line between the edges of an opening.
    Middle,
}

/// How a part is repeated from where it was drawn up to the same distance from another line.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spread {
    pub direction: Direction,
    /// The line up to which it is repeated.
    pub to: Line,
    pub by: Spacing,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    /// From one to the next; the last distance may be smaller.
    Every(f64),
    /// So many in all, at equal distances.
    Count(u8),
}

/// A part of a drawn detail: a box along the three directions of its place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawnPart {
    /// Kept while others come and go.
    pub id: u32,
    pub name: String,
    pub material: String,
    /// A sheet and no timber.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_sheet: bool,
    /// The direction of its length, or of what is thin in a sheet.
    pub runs: Direction,
    pub along: Held,
    pub across: Held,
    pub up: Held,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<Spread>,
    /// It belongs to the wall that ends at the corner and not to the one that runs through.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub of_other: bool,
}

/// The box around a part, `(along, across, up)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub low: [f64; 3],
    pub high: [f64; 3],
}

/// Where the lines of a place are, in each of its directions. The first of several at one place is the one
/// that holds a part.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lines {
    pub along: Vec<(Line, f64)>,
    pub across: Vec<(Line, f64)>,
    pub up: Vec<(Line, f64)>,
}

fn is_nobody(id: &u64) -> bool {
    *id == 0
}

/// The parts of a detail as somebody drew them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Drawn {
    /// Which detail this is, 0 if nobody said. As long as it stays, a part with the same number is the same one.
    #[serde(skip_serializing_if = "is_nobody")]
    pub id: u64,
    /// Where the lines were in the drawing: what a part is held by can be said anew without it.
    pub lines: Lines,
    /// The same for the wall that ends at the corner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<Lines>,
    pub parts: Vec<DrawnPart>,
}

impl Drawn {
    /// The lines of the wall that a part belongs to, as they were drawn.
    pub fn lines_of(&self, part: &DrawnPart) -> &Lines {
        let other = self.other.as_ref().filter(|_| part.of_other);
        other.unwrap_or(&self.lines)
    }

    /// How much there is of its parts, as large as they were drawn.
    pub(crate) fn volume(&self) -> f64 {
        let spans = self.parts.iter();
        let spans = spans.filter_map(|part| part.span(self.lines_of(part)));
        let volumes = spans.map(|span| -> f64 {
            let sides = Direction::ALL.iter();
            let sides = sides.map(|way| (way.of(span.high) - way.of(span.low)).max(0.0));
            sides.product()
        });
        volumes.sum()
    }

    /// Whether it can be built from: numbers that are numbers, and not too many of anything.
    pub(crate) fn is_sound(&self) -> bool {
        let is_near = |value: f64| value.is_finite() && value.abs() <= FARTHEST;
        let held = |held: Held| is_near(held.low.at) && is_near(held.high.at);
        let text = |text: &str| text.chars().count() <= 200 && !text.contains(char::is_control);
        let lines = std::iter::once(&self.lines).chain(&self.other);
        let mut lines = lines.flat_map(|own| [&own.along, &own.across, &own.up]);
        let mut seen = std::collections::BTreeSet::new();
        lines.all(|own| own.len() <= MAX_LINES && own.iter().all(|line| is_near(line.1)))
            && self.parts.len() <= MAX_DRAWN
            && self.parts.iter().all(|part| {
                let spread = part.spread.is_none_or(|spread| match spread.by {
                    Spacing::Every(every) => {
                        every.is_finite() && (10.0..=FARTHEST).contains(&every)
                    }
                    Spacing::Count(count) => (2..=100).contains(&count),
                });
                seen.insert(part.id)
                    && text(&part.name)
                    && text(&part.material)
                    && Direction::ALL.iter().all(|way| held(part.held(*way)))
                    && spread
            })
    }
}

impl Lines {
    pub fn of(&self, direction: Direction) -> &[(Line, f64)] {
        match direction {
            Direction::Along => &self.along,
            Direction::Across => &self.across,
            Direction::Up => &self.up,
        }
    }

    pub fn at(&self, direction: Direction, line: Line) -> Option<f64> {
        let own = |line: Line| {
            let mut lines = self.of(direction).iter();
            lines.find(|own| own.0 == line).map(|own| own.1)
        };
        // A wall with fewer layers holds at its face what another one holds at a layer.
        own(line).or_else(|| match line {
            Line::Inner(_) => own(Line::Room),
            Line::Outer(_) => own(Line::Outside),
            _ => None,
        })
    }

    /// The line that lies nearest to a place, the one between the edges only if it is there exactly.
    pub fn nearest(&self, direction: Direction, place: f64) -> Option<Line> {
        let far = |line: &&(Line, f64)| (line.1 - place).abs();
        let lines = self.of(direction).iter();
        let lines = lines.filter(|line| line.0 != Line::Middle || far(line) <= ON_LINE);
        // Of several at one place the first one.
        let nearest = lines.reduce(|best, line| {
            if far(&line) < far(&best) - ON_LINE {
                line
            } else {
                best
            }
        });
        nearest.map(|line| line.0)
    }

    /// A side at `place` held by a line of this direction.
    pub fn hold(&self, direction: Direction, line: Line, place: f64) -> Option<Hold> {
        let at = tidy(place - self.at(direction, line)?);
        let at = if at.abs() <= ON_LINE { 0.0 } else { at };
        Some(Hold { line, at })
    }

    /// What holds a part between two places. If it lies on a line with both sides it stretches between
    /// them. So it does in a direction in which it `may_grow` if its two sides are nearest to two lines,
    /// like those of a lintel that lies on studs beside the opening. Otherwise it keeps its size at the
    /// nearest line.
    pub fn found(
        &self,
        direction: Direction,
        (low, high): (f64, f64),
        may_grow: bool,
    ) -> Option<Held> {
        let lines = self.of(direction);
        let on = |place: f64| {
            let mut lines = lines.iter();
            lines
                .find(|line| (line.1 - place).abs() <= ON_LINE)
                .map(|line| line.0)
        };
        let shifted = |line: Line| {
            // Exact on both sides, so that it keeps its size.
            let place = self.at(direction, line)?;
            let by = |side: f64| Hold {
                line,
                at: tidy(side - place),
            };
            Some(Held {
                low: by(low),
                high: by(high),
            })
        };
        let between = |from: Line, to: Line| {
            let low = self.hold(direction, from, low)?;
            Some(Held {
                low,
                high: self.hold(direction, to, high)?,
            })
        };
        if let (Some(from), Some(to)) = (on(low), on(high)) {
            return between(from, to);
        }
        let nearest = [low, high].map(|side| self.nearest(direction, side));
        if let [Some(from), Some(to)] = nearest
            && may_grow
            && from != to
        {
            return between(from, to);
        }
        if let Some(line) = on(low).or(on(high)) {
            return shifted(line);
        }
        let middle = (low + high) / 2.0;
        let is_middle =
            |line: &&(Line, f64)| line.0 == Line::Middle && (line.1 - middle).abs() <= ON_LINE;
        if let Some(line) = lines.iter().find(is_middle) {
            return shifted(line.0);
        }
        let [one, other] = nearest;
        let (one, other) = (one?, other?);
        let far = |line: Line, side: f64| Some((self.at(direction, line)? - side).abs());
        let is_other = far(other, high)? < far(one, low)?;
        shifted(if is_other { other } else { one })
    }

    /// The same as somebody says it. None if there are no such lines.
    pub fn held_as(&self, direction: Direction, (low, high): (f64, f64), way: Way) -> Option<Held> {
        let mut lines: Vec<(Line, f64)> = self.of(direction).to_vec();
        lines.retain(|line| line.0 != Line::Middle);
        lines.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (first, last) = (*lines.first()?, *lines.last()?);
        let mut below = lines.iter().rev();
        let below = below.find(|line| line.1 <= low + ON_LINE);
        let above = lines.iter().find(|line| line.1 >= high - ON_LINE);
        let (mut near, mut far) = (*below.unwrap_or(&first), *above.unwrap_or(&last));
        if near == far {
            // It lies beyond all lines, so the other one is at the other side.
            if low >= near.1 - ON_LINE {
                near = first;
            } else {
                far = last;
            }
        }
        let by = |line: Line| {
            let place = self.at(direction, line)?;
            let hold = |side: f64| Hold {
                line,
                at: tidy(side - place),
            };
            Some(Held {
                low: hold(low),
                high: hold(high),
            })
        };
        match way {
            Way::Stretch if near.0 == far.0 => None,
            Way::Stretch => Some(Held {
                low: self.hold(direction, near.0, low)?,
                high: self.hold(direction, far.0, high)?,
            }),
            Way::Near => by(near.0),
            Way::Far => by(far.0),
            Way::Middle => by(Line::Middle),
            Way::Shift => {
                let [near, far] = [near, far].map(|line| {
                    let away = (line.1 - low).abs().min((line.1 - high).abs());
                    (line.0, away)
                });
                by(if far.1 < near.1 { far.0 } else { near.0 })
            }
        }
    }

    fn place(&self, direction: Direction, held: Held) -> Option<(f64, f64)> {
        let side = |side: Hold| Some(self.at(direction, side.line)? + side.at);
        Some((side(held.low)?, side(held.high)?))
    }
}

/// A thousandth is as good as a drawing gets.
fn tidy(value: f64) -> f64 {
    let value = (value * 1000.0).round() / 1000.0;
    if value == 0.0 { 0.0 } else { value }
}

/// There is no room for a part in this direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NoRoom(pub Direction);

impl DrawnPart {
    /// A part that was drawn here, held by the lines of its place as [`Lines::found`] says. A timber can
    /// grow in its length, a sheet in its two long sides. None if the place has no lines.
    pub fn found(
        id: u32,
        lines: &Lines,
        span: Span,
        runs: Direction,
        is_sheet: bool,
    ) -> Option<Self> {
        let held = |way: Direction| {
            let ends = (way.of(span.low), way.of(span.high));
            lines.found(way, ends, (way == runs) != is_sheet)
        };
        Some(Self {
            id,
            name: String::new(),
            material: String::new(),
            is_sheet,
            runs,
            along: held(Direction::Along)?,
            across: held(Direction::Across)?,
            up: held(Direction::Up)?,
            spread: None,
            of_other: false,
        })
    }

    pub fn held(&self, direction: Direction) -> Held {
        match direction {
            Direction::Along => self.along,
            Direction::Across => self.across,
            Direction::Up => self.up,
        }
    }

    pub fn hold(&mut self, direction: Direction, held: Held) {
        match direction {
            Direction::Along => self.along = held,
            Direction::Across => self.across = held,
            Direction::Up => self.up = held,
        }
    }

    /// Where it is at a place with these lines, without its copies; none if the place lacks a line.
    pub fn span(&self, lines: &Lines) -> Option<Span> {
        let own = |way| lines.place(way, self.held(way));
        let (along, across, up) = (
            own(Direction::Along)?,
            own(Direction::Across)?,
            own(Direction::Up)?,
        );
        Some(Span {
            low: [along.0, across.0, up.0],
            high: [along.1, across.1, up.1],
        })
    }

    /// From where to where it is along a wall.
    pub(crate) fn stretch(&self, lines: &Lines) -> Option<(f64, f64)> {
        lines.place(Direction::Along, self.along)
    }

    /// Where it is with its copies; none if it is not there or has no room.
    pub fn spans(&self, lines: &Lines) -> Vec<Span> {
        self.fit(lines).unwrap_or_default()
    }

    /// Where the part and its copies are at a place with these lines. One that nothing is left of in
    /// height is not there: a high opening has no room for what stands above a low one.
    fn fit(&self, lines: &Lines) -> std::result::Result<Vec<Span>, NoRoom> {
        let Some(first) = self.span(lines) else {
            return Ok(Vec::new());
        };
        let is_flat = |way: &Direction| way.of(first.high) - way.of(first.low) <= THINNEST;
        if let Some(way) = Direction::ALL.into_iter().find(is_flat) {
            return match way {
                Direction::Up => Ok(Vec::new()),
                _ => Err(NoRoom(way)),
            };
        }
        let spread = self.spread.and_then(|spread| {
            let near = self.held(spread.direction).low.line;
            let near = lines.at(spread.direction, near)?;
            Some((spread, (near, lines.at(spread.direction, spread.to)?)))
        });
        Ok(match spread {
            Some((spread, ends)) => repeated(first, spread, ends),
            None => vec![first],
        })
    }
}

/// The part and its copies from its own line to another one. The last one is as far from that as the first
/// from its own.
fn repeated(first: Span, spread: Spread, (own, line): (f64, f64)) -> Vec<Span> {
    let way = spread.direction;
    let (low, high) = (way.of(first.low), way.of(first.high));
    let moved = |by: f64| {
        let shift = |ends: [f64; 3]| {
            let mut all = Direction::ALL.into_iter().zip(ends);
            let mut next = || {
                let (own, end) = all.next().unwrap_or_default();
                if own == way { end + by } else { end }
            };
            [next(), next(), next()]
        };
        Span {
            low: shift(first.low),
            high: shift(first.high),
        }
    };
    let sign = if line >= high { 1.0 } else { -1.0 };
    let size = high - low;
    let near = if sign > 0.0 { low } else { high };
    let beside = ((near - own) * sign).max(0.0);
    let whole = ((line - near) * sign - size - beside).max(0.0);
    let steps: Vec<f64> = match spread.by {
        Spacing::Every(every) if every > EPS => {
            let count = (whole / every + EPS).floor().max(0.0) as usize;
            let steps = (0..=count.min(MAX_COPIES)).map(|step| step as f64 * every);
            let mut steps: Vec<f64> = steps.collect();
            if steps.last().is_some_and(|last| whole - last > size) {
                steps.push(whole);
            }
            steps
        }
        Spacing::Count(count) if count > 1 && whole > EPS => {
            let gaps = f64::from(count - 1);
            let steps = (0..count).map(|step| whole * f64::from(step) / gaps);
            steps.collect()
        }
        _ => vec![0.0],
    };
    steps.into_iter().map(|by| moved(by * sign)).collect()
}

/// The lines of a wall across it, framing first.
pub(crate) fn faces(zones: &Zones, depth: Option<f64>) -> Vec<(Line, f64)> {
    let count = zones.thickness.len();
    let number = |far: usize| u8::try_from(far).unwrap_or(u8::MAX);
    let mut out = Vec::new();
    if zones.framing < count {
        let (from, to) = zones.range(zones.framing);
        let to = depth.map_or(to, |depth| from + depth);
        out.extend([(Line::Inner(0), from), (Line::Outer(0), to)]);
    }
    out.extend([(Line::Room, 0.0), (Line::Outside, zones.total)]);
    for layer in (0..zones.framing.min(count)).rev() {
        out.push((
            Line::Inner(number(zones.framing - layer)),
            zones.range(layer).0,
        ));
    }
    for layer in zones.framing + 1..count {
        out.push((
            Line::Outer(number(layer - zones.framing)),
            zones.range(layer).1,
        ));
    }
    out
}

/// The lines from the foot to the top of a wall over a stretch of it, with those of an opening there.
pub(crate) fn heights(
    levels: Levels,
    over: (f64, f64),
    opening: Option<(f64, f64)>,
) -> Vec<(Line, f64)> {
    let Levels {
        foot,
        base,
        soffit,
        edge,
    } = levels;
    let mut out = vec![
        (Line::PlateTop, base.lowest(over)),
        (Line::PlatesUnder, soffit.lowest(over)),
    ];
    if let Some((sill, lintel)) = opening {
        out.extend([(Line::Sill, sill), (Line::Lintel, lintel)]);
    }
    out.extend([
        (Line::Foot, foot.lowest(over)),
        (Line::Top, edge.lowest(over)),
    ]);
    out
}

/// A place in a wall for a drawn detail: where its coordinates begin along the wall, and its lines.
#[derive(Debug, Clone)]
pub struct Spot {
    pub wall: WallId,
    pub(crate) geo: WallGeo,
    pub(crate) origin: f64,
    /// `along` runs against the wall. So it does at the corner at its end.
    pub is_turned: bool,
    pub lines: Lines,
}

/// How far parts reach along a wall from a place with these lines, on both sides of the place.
pub(crate) fn reach<'a>(
    along: Vec<(Line, f64)>,
    parts: impl IntoIterator<Item = &'a DrawnPart>,
) -> (f64, f64) {
    let lines = Lines {
        along,
        ..Lines::default()
    };
    let own = parts.into_iter();
    let own = own.filter_map(|part| lines.place(Direction::Along, part.along));
    own.fold((0.0, 0.0), |(low, high): (f64, f64), (a, z)| {
        (low.min(a), high.max(z))
    })
}

/// A part of a drawn detail in the coordinates of a wall, `(u, t, h)`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fit<'a> {
    pub part: &'a DrawnPart,
    /// 0 for the part itself.
    pub copy: usize,
    pub lo: DVec3,
    pub hi: DVec3,
}

impl Fit<'_> {
    pub fn is_upright(&self) -> bool {
        self.part.runs == Direction::Up && !self.part.is_sheet
    }

    pub fn across(&self) -> (f64, f64) {
        (self.lo.y, self.hi.y)
    }

    pub fn along(&self) -> (f64, f64) {
        (self.lo.x, self.hi.x)
    }

    /// What is added to the key of the place.
    pub fn number(&self) -> String {
        match self.copy {
            0 => self.part.id.to_string(),
            copy => format!("{}.{copy}", self.part.id),
        }
    }

    /// It was drawn into the bottom plate, or down to the floor in a door.
    pub fn begins_in_plate(&self) -> bool {
        let Hold { line, at } = self.part.up.low;
        match line {
            Line::Foot => true,
            Line::Sill => at > -EPS,
            Line::PlateTop => at < -EPS,
            _ => false,
        }
    }

    /// The same for the top plates.
    pub fn ends_in_plate(&self) -> bool {
        let Hold { line, at } = self.part.up.high;
        line == Line::Top || line == Line::PlatesUnder && at > EPS
    }

    /// Its lower or its upper end lies at a plate.
    pub fn is_at_plates(&self) -> (bool, bool) {
        let is_at = |hold: Hold, line: Line| hold.line == line && hold.at == 0.0;
        (
            is_at(self.part.up.low, Line::PlateTop),
            is_at(self.part.up.high, Line::PlatesUnder),
        )
    }

    /// It stands where the bottom plate lies.
    pub fn is_on_ground(&self) -> bool {
        let Hold { line, at } = self.part.up.low;
        line == Line::Foot && at == 0.0
    }

    /// A stud from plate to plate.
    pub fn is_full(&self) -> bool {
        let (at_foot, at_head) = self.is_at_plates();
        self.is_upright()
            && (at_foot || self.begins_in_plate())
            && (at_head || self.ends_in_plate())
    }

    /// Whether they fill the same space.
    pub fn meets(&self, other: &Self) -> bool {
        let both = self.hi.min(other.hi) - self.lo.max(other.lo);
        both.min_element() > ON_LINE
    }
}

impl Spot {
    /// A place given `along` in the coordinates of the wall.
    fn u(&self, along: f64) -> f64 {
        if self.is_turned {
            self.origin - along
        } else {
            self.origin + along
        }
    }

    /// The parts with their copies as they are here.
    pub(crate) fn fit<'a>(
        &self,
        parts: impl IntoIterator<Item = &'a DrawnPart>,
        opening: Option<OpeningId>,
    ) -> Result<Vec<Fit<'a>>> {
        let mut out = Vec::new();
        for part in parts {
            let spans = part
                .fit(&self.lines)
                .map_err(|NoRoom(_)| WallError::DrawnDoesNotFit {
                    wall: self.wall,
                    opening,
                    part: part.name.clone(),
                })?;
            for (copy, span) in spans.into_iter().enumerate() {
                let ([a, t0, h0], [z, t1, h1]) = (span.low, span.high);
                let (one, other) = (self.u(a), self.u(z));
                out.push(Fit {
                    part,
                    copy,
                    lo: DVec3::new(one.min(other), t0, h0),
                    hi: DVec3::new(one.max(other), t1, h1),
                });
            }
        }
        Ok(out)
    }

    /// A point of the world in the coordinates of the place, `(along, across, up)`.
    pub fn local(&self, point: DVec3) -> [f64; 3] {
        let geo = &self.geo;
        let from = point - geo.origin;
        let u = from.dot(geo.d);
        let along = if self.is_turned {
            self.origin - u
        } else {
            u - self.origin
        };
        [along, from.dot(geo.b), from.z]
    }
}
