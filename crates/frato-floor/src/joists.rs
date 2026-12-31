//! Which timbers lie where: first those beside openings, then those along the edges, those on walls and
//! beside them, the grid, and last the girders between the joists.

use frato_geom::DVec2;

use crate::area::{
    Area, Bound, EPS, LEVEL, Place, Range, Span, covers, nexts, overlap, spans, without,
};
use crate::blocking::block;
use crate::division::Cells;
use crate::error::{FloorError, Note, Result};
use crate::fringe::fringes;
use crate::girders::girders;
use crate::output::{Member, Role, Spliced};
use crate::plan::{
    AlongWalls, AtJoint, Floor, GridStart, JoistRules, MAX_PARTS, Opening, PieceJoint, Spacing,
};
use crate::sides::{Side, Sides};
use crate::walls::{Of, Wall, joints_over_walls, walls};

/// Whatever the rules say, a timber is at least this long.
pub(crate) const SHORTEST: f64 = 1.0;
/// So much of a sheet lies on a joist at least, on each side of a joint.
const LEAST_REST: f64 = 30.0;

/// A timber in the plan of the floor.
#[derive(Debug, Clone)]
pub(crate) struct Timber {
    pub key: String,
    pub role: Role,
    pub x: Range,
    pub low: Bound,
    pub high: Bound,
    /// Its middle, or that of a double one.
    pub middle: f64,
    /// Where a joint of sheets lies on it.
    pub joint: f64,
    /// It lies across the joists.
    pub is_across: bool,
    /// The opening it belongs to.
    pub opening: Option<u32>,
    /// How far its underside lies below that of the joists.
    pub drop: f64,
}

impl Timber {
    pub fn y(&self) -> Range {
        [self.low.square, self.high.square]
    }

    /// From where to where it lies under a line along it, with the slanting cuts at its ends.
    pub fn y_at(&self, x: f64) -> Range {
        let part = (x - self.x[0]) / (self.x[1] - self.x[0]).max(EPS);
        if self.is_across {
            return self.y();
        }
        [
            self.low.at_part(part, f64::max).min(self.low.square),
            self.high.at_part(part, f64::min).max(self.high.square),
        ]
    }

    /// Whether they share some of the plan.
    pub fn hits(&self, x: Range, y: Range) -> bool {
        overlap(self.x, x) && overlap(self.y(), y)
    }
}

/// An opening with the distance around it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hole {
    pub id: u32,
    pub x: Range,
    pub y: Range,
    /// How far the headers reach down and up; no further than `y` where the opening ends at the edge.
    pub outer: Range,
    /// From trimmer to trimmer.
    pub headers: Range,
}

pub(crate) struct Layout {
    pub timbers: Vec<Timber>,
    pub holes: Vec<Hole>,
    /// So many joists were too short.
    pub short: usize,
    /// So many are too long, without a wall for a joint.
    pub long: usize,
    /// The largest clear distance between two walls or girders that carry a joist.
    pub span: Option<f64>,
    /// The pieces that a splice joins.
    pub splices: Vec<Spliced>,
    /// The middles of the joists whose pieces stay blunt for want of room.
    pub butted: Vec<f64>,
    /// Where joists go on in another line, along them, and how far they run past that.
    pub breaks: Vec<(f64, f64)>,
    /// Beams under the joists and their posts.
    pub girders: Vec<Member>,
    /// What the layers below the joists end at.
    pub bodies: Vec<Wall>,
    /// The walls of the floor and its girders that joists lie on.
    pub walls: Vec<Wall>,
    pub notes: Vec<Note>,
}

/// One or two timbers side by side.
#[derive(Debug, Clone, Copy)]
struct Bundle {
    count: u32,
    width: f64,
}

impl Bundle {
    fn new(is_double: bool, width: f64) -> Self {
        let count = if is_double { 2 } else { 1 };
        Self { count, width }
    }

    fn total(self) -> f64 {
        f64::from(self.count) * self.width
    }

    /// Each timber with the letter that ends its name, beginning at `from`; to the left if `to_left`.
    fn timbers(self, from: f64, to_left: bool) -> impl Iterator<Item = (&'static str, Range)> {
        let place = move |index: u32| {
            let near = f64::from(index) * self.width;
            if to_left {
                [from - near - self.width, from - near]
            } else {
                [from + near, from + near + self.width]
            }
        };
        ["", "b"].into_iter().zip((0..self.count).map(place))
    }
}

/// A stretch of a joist between edges of the floor and headers.
#[derive(Debug, Clone, Copy)]
struct Piece {
    low: Bound,
    high: Bound,
    ends_at_header: bool,
    span: usize,
    /// Counted in its span.
    index: usize,
}

impl Piece {
    fn y(&self) -> Range {
        [self.low.square, self.high.square]
    }

    /// Tells the pieces of one joist apart; the first one needs nothing.
    fn suffix(&self) -> String {
        let count = |sign: char, number: usize| match number {
            0 => String::new(),
            _ => format!("{sign}{number}"),
        };
        count('.', self.span) + &count('-', self.index)
    }
}

/// The timbers beside one side of an opening, or of several.
#[derive(Debug, Clone)]
struct Lane {
    x: Range,
    span: Span,
    /// The openings by their place, and whether the lane lies on their left.
    users: Vec<(usize, bool)>,
}

/// `cells` are the elements that the floor is taken apart into.
pub(crate) fn lay(floor: &Floor, sides: &Sides, place: &Place, cells: &Cells) -> Result<Layout> {
    let area = &sides.inner;
    let mut walls = walls(floor, place);
    let mut laying = Laying {
        area,
        rules: &floor.rules,
        holes: holes(floor, area, place)?,
        girders: Vec::new(),
        timbers: Vec::new(),
        short: 0,
    };
    laying.openings(floor.header_width())?;
    let own_walls = walls.clone();
    let mut girders = girders(floor, area, place, &laying.holes, &own_walls, &[])?;
    walls.extend(girders.walls.iter().copied());
    laying.at_joints(cells, floor.division.joists);
    laying.edges(&sides.all)?;
    laying.on_walls(&walls);
    laying.grid(place)?;
    if !floor.girders.is_empty() {
        // With the actual joists we know the bearing below and the places
        // where pieces of a flush girder can meet.
        girders = crate::girders::girders(
            floor,
            area,
            place,
            &laying.holes,
            &own_walls,
            &laying.timbers,
        )?;
        walls.truncate(own_walls.len());
        walls.extend(girders.walls.iter().copied());
    }
    let carrying = own_walls.into_iter().filter(|wall| !wall.is_on_top);
    let bodies = carrying.chain(girders.bodies).collect();
    laying.end_at_joists(&mut girders.flush);
    laying.girders = girders.flush.iter().map(|g| (g.x, g.y())).collect();
    laying.beside_askew_edges(place);
    laying.check()?;
    laying.timbers.extend(girders.flush);
    let mut layout = Layout {
        bodies,
        girders: girders.members,
        notes: girders.notes,
        timbers: laying.timbers,
        holes: laying.holes,
        short: laying.short,
        long: 0,
        span: None,
        splices: Vec::new(),
        butted: Vec::new(),
        breaks: Vec::new(),
        walls: Vec::new(),
    };
    let fringes = fringes(floor, sides);
    // Between pieces side by side there is less room than between whole joists.
    let is_beside = floor.rules.joint == PieceJoint::Beside;
    if is_beside {
        joints_over_walls(&floor.rules, area, &walls, cells, &mut layout)?;
    }
    block(floor, &fringes, sides, &walls, cells, &mut layout)?;
    if !is_beside {
        joints_over_walls(&floor.rules, area, &walls, cells, &mut layout)?;
    }
    layout.walls = walls;
    Ok(layout)
}

/// The rectangle that an opening keeps free, with its distance. `rim` is how wide the rim is that the
/// area leaves out.
pub(crate) fn kept_free(
    opening: &Opening,
    along: DVec2,
    area: &Area,
    place: &Place,
    rim: f64,
) -> (Range, Range) {
    let middle = place.plan(opening.middle);
    let lies_along = opening
        .along
        .normalize_or_zero()
        .dot(along.normalize_or(DVec2::Y));
    let (across, along) = if lies_along.abs() > 0.5 {
        (opening.width / 2.0, opening.length / 2.0)
    } else {
        (opening.length / 2.0, opening.width / 2.0)
    };
    area.grown(
        [middle.x - across, middle.x + across],
        [middle.y - along, middle.y + along],
        opening.clear,
        rim,
    )
}

/// The openings in the plan of the floor.
fn holes(floor: &Floor, area: &Area, place: &Place) -> Result<Vec<Hole>> {
    let depth = Bundle::new(floor.rules.double.headers, floor.header_width()).total();
    let rim = floor.rules.rim.unwrap_or(0.0);
    let mut holes: Vec<Hole> = Vec::with_capacity(floor.openings.len());
    for opening in &floor.openings {
        let id = opening.id;
        let (x, y) = kept_free(opening, floor.along, area, place, rim);
        let Some(span) = area.span_with(x, y) else {
            return Err(FloorError::OpeningOutside(id));
        };
        let reaches = |bound: Bound, end: f64| bound.is_level() && (bound.square - end).abs() < EPS;
        let mut outer = y;
        if !reaches(span.low, y[0]) {
            outer[0] -= depth;
        }
        if !reaches(span.high, y[1]) {
            outer[1] += depth;
        }
        if !covers(span.range(), outer) {
            return Err(FloorError::OpeningNearEdge {
                opening: id,
                needed: depth + rim,
            });
        }
        let hole = Hole {
            id,
            x,
            y,
            outer,
            headers: x,
        };
        let mut others = holes.iter();
        if let Some(other) = others.find(|o| overlap(o.x, x) && overlap(o.y, y)) {
            return Err(FloorError::OpeningsTooClose {
                first: other.id,
                second: id,
            });
        }
        holes.push(hole);
    }
    Ok(holes)
}

struct Laying<'a> {
    area: &'a Area,
    rules: &'a JoistRules,
    holes: Vec<Hole>,
    /// Those between the joists.
    girders: Vec<(Range, Range)>,
    timbers: Vec<Timber>,
    short: usize,
}

impl Laying<'_> {
    fn bundle(&self, is_double: bool) -> Bundle {
        Bundle::new(is_double, self.rules.joist.width)
    }

    /// Trimmers and headers.
    fn openings(&mut self, header_width: f64) -> Result<()> {
        let trimmers = self.bundle(self.rules.double.trimmers);
        let mut lanes: Vec<Lane> = Vec::new();
        for at in 0..self.holes.len() {
            for is_left in [true, false] {
                self.find_lane(&mut lanes, at, is_left, trimmers.total())?;
            }
        }
        for lane in &lanes {
            let Some(&(first, is_left)) = lane.users.first() else {
                continue;
            };
            for &(user, is_left) in &lane.users {
                if let Some(hole) = self.holes.get_mut(user) {
                    if is_left {
                        hole.headers[0] = lane.x[1];
                    } else {
                        hole.headers[1] = lane.x[0];
                    }
                }
            }
            let Some(id) = self.holes.get(first).map(|hole| hole.id) else {
                continue;
            };
            let side = side_name(is_left);
            let from = if is_left { lane.x[1] } else { lane.x[0] };
            for (letter, x) in trimmers.timbers(from, is_left) {
                // Each one fits the edge of the floor by itself.
                let span = self.area.span_with(x, lane.span.range());
                let span = span.unwrap_or(lane.span);
                self.timbers.push(Timber {
                    key: format!("o{id}/trimmer-{side}{letter}"),
                    role: Role::Trimmer,
                    x,
                    low: span.low,
                    high: span.high,
                    middle: (lane.x[0] + lane.x[1]) / 2.0,
                    joint: (lane.x[0] + lane.x[1]) / 2.0,
                    is_across: false,
                    opening: Some(id),
                    drop: 0.0,
                });
            }
        }
        let headers = Bundle::new(self.rules.double.headers, header_width);
        for hole in &self.holes {
            let id = hole.id;
            for (name, is_low) in [("start", true), ("end", false)] {
                let has_header = if is_low {
                    hole.outer[0] < hole.y[0] - EPS
                } else {
                    hole.outer[1] > hole.y[1] + EPS
                };
                if !has_header {
                    continue;
                }
                let from = if is_low { hole.y[0] } else { hole.y[1] };
                for (letter, y) in headers.timbers(from, is_low) {
                    if self.area.span_with(hole.headers, y).is_none() {
                        return Err(FloorError::OpeningNearEdge {
                            opening: id,
                            needed: headers.total(),
                        });
                    }
                    self.timbers.push(Timber {
                        key: format!("o{id}/header-{name}{letter}"),
                        role: Role::Header,
                        x: hole.headers,
                        low: Bound::at(y[0]),
                        high: Bound::at(y[1]),
                        middle: (hole.headers[0] + hole.headers[1]) / 2.0,
                        joint: (hole.headers[0] + hole.headers[1]) / 2.0,
                        is_across: true,
                        opening: Some(id),
                        drop: 0.0,
                    });
                }
            }
            // Where the trimmer had to keep clear of another opening, a short one closes the edge.
            let width = self.rules.joist.width;
            let gaps = [
                (true, hole.x[0] - hole.headers[0], hole.x[0]),
                (false, hole.headers[1] - hole.x[1], hole.x[1]),
            ];
            for (is_left, gap, from) in gaps {
                if gap < width - EPS {
                    continue;
                }
                for (_, x) in Bundle::new(false, width).timbers(from, is_left) {
                    self.timbers.push(Timber {
                        key: format!("o{id}/side-{}", side_name(is_left)),
                        role: Role::Trimmer,
                        x,
                        low: Bound::at(hole.y[0]),
                        high: Bound::at(hole.y[1]),
                        middle: (x[0] + x[1]) / 2.0,
                        joint: (x[0] + x[1]) / 2.0,
                        is_across: false,
                        opening: Some(id),
                        drop: 0.0,
                    });
                }
            }
        }
        Ok(())
    }

    /// Finds the timbers on one side of an opening, or lets it share those of another one. They run
    /// over the full span and keep clear of every opening. None are needed at the edge of the floor.
    fn find_lane(&self, lanes: &mut Vec<Lane>, at: usize, is_left: bool, width: f64) -> Result<()> {
        let Some(hole) = self.holes.get(at) else {
            return Ok(());
        };
        let mut from = if is_left { hole.x[0] } else { hole.x[1] };
        if self.area.is_edge(from, hole.outer) {
            return Ok(());
        }
        let mut moved_by = None;
        // Every step leaves one more opening behind.
        for _ in 0..=self.holes.len() {
            let x = if is_left {
                [from - width, from]
            } else {
                [from, from + width]
            };
            let Some(span) = self.area.span_with(x, hole.outer) else {
                return Err(match moved_by {
                    Some(other) => FloorError::OpeningsTooClose {
                        first: hole.id,
                        second: other,
                    },
                    None => FloorError::OpeningNearEdge {
                        opening: hole.id,
                        needed: width,
                    },
                });
            };
            let mut others = self.holes.iter();
            let in_the_way = others.find(|o| overlap(o.x, x) && overlap(o.outer, span.range()));
            if let Some(other) = in_the_way {
                from = if is_left { other.x[0] } else { other.x[1] };
                moved_by = Some(other.id);
                continue;
            }
            return self.settle_lane(
                lanes,
                at,
                is_left,
                Lane {
                    x,
                    span,
                    users: vec![(at, is_left)],
                },
            );
        }
        Err(FloorError::Unsolved)
    }

    fn settle_lane(
        &self,
        lanes: &mut Vec<Lane>,
        at: usize,
        is_left: bool,
        new: Lane,
    ) -> Result<()> {
        let serves = |lane: &Lane, (user, is_left): (usize, bool)| {
            self.holes.get(user).is_some_and(|hole| {
                let is_beside = if is_left {
                    lane.x[1] <= hole.x[0] + EPS
                } else {
                    lane.x[0] >= hole.x[1] - EPS
                };
                is_beside && covers(lane.span.range(), hole.outer)
            })
        };
        let mut all = lanes.iter_mut();
        let old = all.find(|l| overlap(l.x, new.x) && overlap(l.span.range(), new.span.range()));
        match old {
            None => lanes.push(new),
            Some(old) if serves(old, (at, is_left)) => old.users.push((at, is_left)),
            Some(old) if old.users.iter().all(|user| serves(&new, *user)) => {
                (old.x, old.span) = (new.x, new.span);
                old.users.push((at, is_left));
            }
            Some(old) => {
                let id = |at: usize| self.holes.get(at).map_or(0, |hole| hole.id);
                return Err(FloorError::OpeningsTooClose {
                    first: old.users.first().map_or(0, |(user, _)| id(*user)),
                    second: id(at),
                });
            }
        }
        Ok(())
    }

    /// The stretches of a strip between edges of the floor and headers.
    fn pieces(&self, x: Range) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for (number, span) in self.area.spans(x).into_iter().enumerate() {
            let mut left = vec![span.range()];
            for hole in self.holes.iter().filter(|hole| overlap(hole.headers, x)) {
                if overlap(hole.x, x) {
                    left = without(&left, hole.outer);
                } else {
                    // Between the opening and a trimmer that is further away.
                    left = without(&left, [hole.outer[0], hole.y[0]]);
                    left = without(&left, [hole.y[1], hole.outer[1]]);
                }
            }
            for (index, [low, high]) in left.into_iter().enumerate() {
                let [is_first, is_last] = [low == span.low.square, high == span.high.square];
                pieces.push(Piece {
                    low: if is_first { span.low } else { Bound::at(low) },
                    high: if is_last { span.high } else { Bound::at(high) },
                    ends_at_header: !(is_first && is_last),
                    span: number,
                    index,
                });
            }
        }
        pieces
    }

    /// Puts one or two timbers into the stretch in which `piece` lies, if they are long enough.
    fn put(&mut self, bundle: Bundle, from: f64, piece: &Piece, role: Role, name: &str, end: &str) {
        let middle = (piece.low.square + piece.high.square) / 2.0;
        for (letter, x) in bundle.timbers(from, false) {
            // Each one fits the edge of the floor by itself.
            let mut pieces = self.pieces(x).into_iter();
            let Some(own) = pieces.find(|p| p.low.square < middle && middle < p.high.square) else {
                continue;
            };
            if own.high.square - own.low.square < self.rules.shortest.max(SHORTEST) - EPS {
                self.short += 1;
                continue;
            }
            // Where a corner parts the strip of both, one of them may run through beside it.
            let is_same = |timber: &Timber| {
                (timber.x[0] - x[0]).abs() < EPS
                    && (timber.x[1] - x[1]).abs() < EPS
                    && overlap(timber.y(), own.y())
            };
            if bundle.count > 1 && self.timbers.iter().any(is_same) {
                continue;
            }
            self.timbers.push(Timber {
                key: format!("{name}{letter}{end}"),
                role: if own.ends_at_header { Role::Tail } else { role },
                x,
                low: own.low,
                high: own.high,
                middle: from + bundle.total() / 2.0,
                joint: from + bundle.total() / 2.0,
                is_across: false,
                opening: None,
                drop: 0.0,
            });
        }
    }

    /// The joists at the joints between elements, which are edges of these.
    fn at_joints(&mut self, cells: &Cells, joists: AtJoint) {
        let bundle = self.bundle(false);
        let width = bundle.total();
        for joint in &cells.joints {
            let places = match joists {
                AtJoint::Own => vec![(joint.at - width, "-left"), (joint.at, "-right")],
                AtJoint::Shared => vec![(joint.at - width / 2.0, "")],
            };
            for (from, side) in places {
                let name = format!("{}/joist{side}", joint.name);
                for piece in self.pieces([from, from + width]) {
                    self.put(bundle, from, &piece, Role::Edge, &name, &piece.suffix());
                }
            }
        }
    }

    /// The joists inside the edges that run along them.
    fn edges(&mut self, sides: &[Side]) -> Result<()> {
        if !self.rules.edges {
            return Ok(());
        }
        let bundle = self.bundle(self.rules.double.edges);
        let width = bundle.total();
        let mut found: Vec<(f64, u32, Range, Piece, usize)> = Vec::new();
        for ((from, to), side) in nexts(&self.area.corners).zip(sides) {
            // One with a timber of its own needs none.
            if (from.x - to.x).abs() > EPS || side.width > 0.0 {
                continue;
            }
            // The floor lies on the left of its edge.
            let (x, along) = if to.y < from.y {
                ([from.x, from.x + width], [to.y, from.y])
            } else {
                ([from.x - width, from.x], [from.y, to.y])
            };
            let pieces = self.pieces(x).into_iter();
            let beside = pieces.filter(|piece| overlap(along, piece.y()));
            for (number, piece) in beside.enumerate() {
                let length = piece.high.square - piece.low.square;
                found.push((length, side.number, x, piece, number));
            }
        }
        // The longest first: of two that are in each other's way it stays.
        found.sort_by_key(|(length, side, ..)| (-length.round() as i64, *side));
        // At an edge inside the outline one of the joists at a joint may lie already.
        let at_joints: Vec<(Range, Range)> = self
            .timbers
            .iter()
            .filter(|timber| timber.role == Role::Edge)
            .map(|timber| (timber.x, timber.y()))
            .collect();
        let mut put: Vec<(Range, Range)> = Vec::new();
        for (_, side, x, piece, number) in found {
            let is_taken =
                |(other, y): &(Range, Range)| overlap(*other, x) && overlap(*y, piece.y());
            if put.iter().chain(&at_joints).any(is_taken) {
                continue;
            }
            let mut trimmers = self.timbers.iter().filter(|t| t.role == Role::Trimmer);
            let in_the_way = trimmers.find(|t| overlap(t.x, x) && overlap(t.y(), piece.y()));
            if let Some(trimmer) = in_the_way {
                // The trimmer is then no further from the edge than one timber.
                if covers(trimmer.y(), piece.y()) {
                    continue;
                }
                let trimmers = self.bundle(self.rules.double.trimmers);
                return Err(FloorError::OpeningNearEdge {
                    opening: trimmer.opening.unwrap_or_default(),
                    needed: width + trimmers.total(),
                });
            }
            put.push((x, piece.y()));
            let end = if number == 0 {
                String::new()
            } else {
                format!("-{number}")
            };
            let name = format!("s{side}/joist");
            self.put(bundle, x[0], &piece, Role::Edge, &name, &end);
        }
        Ok(())
    }

    /// The joists of walls and girders that run along them. A wall at the edge of the floor and one that another
    /// timber lies over needs none.
    fn on_walls(&mut self, walls: &[Wall]) {
        let bundle = self.bundle(self.rules.double.walls);
        for wall in walls.iter().filter(|wall| wall.runs_along()) {
            let (studs, y) = (wall.studs_across(), wall.y());
            let near = [studs[0] - 2.0 * EPS, studs[1] + 2.0 * EPS];
            let is_outer = nexts(&self.area.corners).any(|(a, b)| {
                (a.x - b.x).abs() < EPS
                    && (near[0] - LEVEL..=near[1] + LEVEL).contains(&a.x)
                    && overlap(y, [a.y.min(b.y), a.y.max(b.y)])
            });
            if is_outer || self.timbers.iter().any(|timber| timber.hits(studs, y)) {
                continue;
            }
            let middle = (studs[0] + studs[1]) / 2.0;
            let (rule, on) = match wall.id {
                Of::Wall(_) => (self.rules.along_walls, Role::OnWall),
                Of::Girder(_) => (AlongWalls::On, Role::Joist),
            };
            let places = match rule {
                AlongWalls::None => Vec::new(),
                AlongWalls::On => vec![(middle - bundle.total() / 2.0, "", on)],
                AlongWalls::Beside => vec![
                    (studs[0] - bundle.total(), "-left", Role::BesideWall),
                    (studs[1], "-right", Role::BesideWall),
                ],
            };
            for (from, end, role) in places {
                let x = [from, from + bundle.total()];
                let name = format!("{}/joist{end}", wall.id);
                for piece in self.pieces(x) {
                    let is_free = !self.timbers.iter().any(|timber| timber.hits(x, piece.y()));
                    if is_free && overlap(piece.y(), y) {
                        self.put(bundle, from, &piece, role, &name, &piece.suffix());
                    }
                }
            }
        }
    }

    /// The joists of the grid, where there is room between those that have a place of their own.
    fn grid(&mut self, place: &Place) -> Result<()> {
        let size = self.area.size.x;
        let bundle = self.bundle(self.rules.double.joists);
        let half = bundle.total() / 2.0;
        let (start, step) = raster(self.rules, self.area, place);
        // A joist that moves away from its neighbour must not reach the next one.
        let gap = self.rules.min_clear.min((step.abs() - 2.0 * half) / 2.0);
        let fixed: Vec<(Range, Range)> = self.timbers.iter().map(|t| (t.x, t.y())).collect();
        let numbers = {
            let (a, b) = ((-start) / step, (size - start) / step);
            let (low, high) = ((a.min(b) - 1.0).floor(), (a.max(b) + 1.0).ceil());
            if high - low > MAX_PARTS as f64 {
                return Err(FloorError::TooManyParts);
            }
            low as i64..=high as i64
        };
        for number in numbers {
            let middle = start + number as f64 * step;
            let x = [middle - half, middle + half];
            let name = if number < 0 {
                format!("joistm{}", -number)
            } else {
                format!("joist{number}")
            };
            let next = [x[0] + step, x[1] + step];
            for piece in self.pieces(x) {
                let y = piece.y();
                let aside = || {
                    let is_floor = !self.area.spans(next).is_empty();
                    let next = clear_place(next, y, gap, &fixed).filter(|_| is_floor);
                    let next = next.map(|from| ([from, from + 2.0 * half], y));
                    let placed = self.timbers.iter().map(|t| (t.x, t.y()));
                    let near: Vec<(Range, Range)> = placed.chain(next).collect();
                    beside_place(x, y, (gap, step.abs()), &near)
                };
                let Some(from) = clear_place(x, y, gap, &fixed).or_else(aside) else {
                    continue;
                };
                let before = self.timbers.len();
                self.put(bundle, from, &piece, Role::Joist, &name, &piece.suffix());
                // One that moved a little keeps the joint of the sheets, whose size fits the grid.
                if (from - x[0]).abs() <= half - LEAST_REST {
                    let new = self.timbers.iter_mut().skip(before);
                    new.for_each(|timber| timber.joint = middle);
                }
            }
            if self.timbers.len() > MAX_PARTS {
                return Err(FloorError::TooManyParts);
            }
        }
        Ok(())
    }

    /// Lets a girder that an askew edge of the floor ends in the middle of a joist end at that joist, which runs on.
    fn end_at_joists(&self, girders: &mut [Timber]) {
        let askew = nexts(&self.area.corners)
            .filter(|(a, b)| (a.x - b.x).abs() > EPS && (a.y - b.y).abs() > EPS);
        let askew: Vec<(DVec2, DVec2)> = askew.collect();
        let is_on_edge = |x: f64, y: Range| {
            let ends = y.map(|y| DVec2::new(x, y));
            askew.iter().any(|(from, to)| {
                let along = (*to - *from).normalize_or_zero();
                ends.iter().any(|end| {
                    let way = *end - *from;
                    let is_beside = (0.0..=from.distance(*to)).contains(&way.dot(along));
                    is_beside && way.perp_dot(along).abs() < 1.0
                })
            })
        };
        for girder in girders {
            let y = girder.y();
            let joists = self.timbers.iter().filter(|joist| {
                let [a, b] = joist.x.map(|x| joist.y_at(x));
                !joist.is_across && overlap([a[0].min(b[0]), a[1].max(b[1])], y)
            });
            let joists: Vec<Range> = joists.map(|joist| joist.x).collect();
            let at = |end: f64| {
                let own = joists.iter().find(|x| x[0] + EPS < end && end < x[1] - EPS);
                own.copied().filter(|_| is_on_edge(end, y))
            };
            let [low, high] = girder.x;
            let x = [
                at(low).map_or(low, |x| x[1]),
                at(high).map_or(high, |x| x[0]),
            ];
            if x[1] - x[0] > self.rules.joist.width {
                girder.x = x;
            }
        }
    }

    /// What the girders that a strip along the joists crosses leave of a stretch of it.
    fn between_girders(&self, x: Range, y: Range) -> Vec<Range> {
        let own = self.girders.iter().filter(|(at, _)| overlap(*at, x));
        own.fold(vec![y], |left, (_, taken)| without(&left, *taken))
    }

    /// The stretches of a timber between the girders that it hangs in, without those that are too short to stay.
    fn stretches(&self, timber: &Timber) -> Vec<Range> {
        let mut left = self.between_girders(timber.x, timber.y());
        if left != [timber.y()] {
            let least = self.rules.shortest.max(SHORTEST) - EPS;
            left.retain(|[low, high]| high - low >= least);
        }
        left
    }

    /// The first piece of a strip between edges of the floor, headers and girders that shares some of `along`.
    fn piece_at(&self, x: Range, along: Range) -> Option<Piece> {
        let pieces = self.pieces(x).into_iter().flat_map(|piece| {
            let left = self.between_girders(x, piece.y()).into_iter();
            left.map(move |[low, high]| Piece {
                low: if low == piece.low.square {
                    piece.low
                } else {
                    Bound::at(low)
                },
                high: if high == piece.high.square {
                    piece.high
                } else {
                    Bound::at(high)
                },
                ..piece
            })
        });
        let mut pieces = pieces.filter(|piece| overlap(piece.y(), along));
        pieces.next()
    }

    /// The free stretches of a line across the joists.
    fn free_at(&self, y: f64) -> Vec<Range> {
        let turned = self.area.corners.iter().map(|c| DVec2::new(c.y, c.x));
        let floor = spans(&[turned.collect()], [y - 0.1, y + 0.1]);
        let floor: Vec<Range> = floor.iter().map(Span::range).collect();
        let is_at = |[low, high]: Range| low < y && y < high;
        let holes = self.holes.iter().filter(|hole| is_at(hole.outer));
        let timbers = self.timbers.iter();
        let timbers = timbers.filter(|timber| self.stretches(timber).into_iter().any(is_at));
        let girders = self.girders.iter().filter(|(_, own)| is_at(*own));
        let taken = holes.map(|hole| hole.headers).chain(timbers.map(|t| t.x));
        let taken = taken.chain(girders.map(|(x, _)| *x));
        taken.fold(floor, |left, taken| without(&left, taken))
    }

    /// Where the floor gets wider than the last joist that fits into it, along an edge that is askew to the joists, a
    /// field can be wider than the grid. If it is so for as long as a joist has to be, one stands aside there.
    fn beside_askew_edges(&mut self, place: &Place) {
        let is_askew = |(a, b): (DVec2, DVec2)| (a.x - b.x).abs() > EPS && (a.y - b.y).abs() > EPS;
        if !nexts(&self.area.corners).any(is_askew) {
            return;
        }
        let bundle = self.bundle(self.rules.double.joists);
        let half = bundle.total() / 2.0;
        let (start, step) = raster(self.rules, self.area, place);
        let gap = self.rules.min_clear.min((step.abs() - 2.0 * half) / 2.0);
        let most = step.abs() - self.rules.joist.width;
        let least = self.rules.shortest.max(100.0);
        let count = (self.area.size.y / least * 4.0).clamp(0.0, MAX_PARTS as f64) as u32;
        let is_wide = |free: &Range| free[1] - free[0] > most + 1.0;
        for number in 0..count {
            let y = (f64::from(number) + 0.5) * least / 4.0;
            // As far along as a joist has to be, at least.
            let along = [y, y + least / 2.0, y + least];
            for wide in self.free_at(y).into_iter().filter(is_wide) {
                // Where the middle of one can be for the fields on both sides of it.
                let mut room = [f64::NEG_INFINITY, f64::INFINITY];
                for at in along {
                    let free = self.free_at(at).into_iter();
                    let own = free.filter(is_wide).find(|free| overlap(*free, wide));
                    let Some([from, to]) = own else {
                        room = [0.0, -1.0];
                        break;
                    };
                    room[0] = room[0].max(from + gap + half).max(to - most - half);
                    room[1] = room[1].min(to - gap - half).min(from + most + half);
                }
                if room[0] > room[1] {
                    continue;
                }
                let line = ((room[0] + room[1]) / 2.0 - start) / step;
                let near = (start + line.round() * step).clamp(room[0], room[1]);
                let pieces = [near, room[0], room[1]].map(|middle| {
                    let x = [middle - half, middle + half];
                    let piece = self.piece_at(x, [along[0], along[2]])?;
                    let around = [x[0] - gap + EPS, x[1] + gap - EPS];
                    let beside = self.timbers.iter().filter(|t| overlap(t.x, around));
                    let mut beside = beside.flat_map(|t| self.stretches(t));
                    let is_free = !beside.any(|own| overlap(own, piece.y()));
                    is_free.then_some((x[0], piece))
                });
                let length = |piece: &Piece| piece.high.square - piece.low.square;
                let longest = pieces.into_iter().flatten().reduce(|one, other| {
                    let is_longer = length(&other.1) > length(&one.1) + EPS;
                    if is_longer { other } else { one }
                });
                let Some((from, _)) = longest.filter(|(_, own)| length(own) >= least) else {
                    continue;
                };
                let line = line.round() as i64;
                let sign = if line < 0 { "m" } else { "" };
                let mut name = format!("joist{sign}{}a", line.abs());
                while self.timbers.iter().any(|t| t.key.starts_with(&name)) {
                    name.push('a');
                }
                for (letter, x) in bundle.timbers(from, false) {
                    // Each one fits the edge of the floor by itself.
                    let own = self.piece_at(x, [along[0], along[2]]);
                    let own = own.filter(|own| {
                        let mut beside = self.timbers.iter().filter(|t| overlap(t.x, x));
                        length(own) >= least - EPS
                            && !beside.any(|t| {
                                let mut theirs = self.stretches(t).into_iter();
                                theirs.any(|y| overlap(y, own.y()))
                            })
                    });
                    let Some(own) = own else { continue };
                    self.timbers.push(Timber {
                        key: format!("{name}{letter}"),
                        role: if own.ends_at_header {
                            Role::Tail
                        } else {
                            Role::Joist
                        },
                        x,
                        low: own.low,
                        high: own.high,
                        middle: from + half,
                        joint: from + half,
                        is_across: false,
                        opening: None,
                        drop: 0.0,
                    });
                }
            }
        }
    }

    /// No timber may lie in another one or in an opening.
    fn check(&self) -> Result<()> {
        let mut order: Vec<&Timber> = self.timbers.iter().collect();
        order.sort_by(|a, b| a.x[0].total_cmp(&b.x[0]));
        for (index, timber) in order.iter().enumerate() {
            let holes = self.holes.iter();
            let holes = holes.filter(|o| overlap(o.x, timber.x) && overlap(o.y, timber.y()));
            let beside = order.iter().skip(index + 1);
            let beside = beside
                .take_while(|other| other.x[0] < timber.x[1] - EPS)
                .filter(|other| {
                    let own = self.stretches(timber);
                    let theirs = self.stretches(other);
                    own.iter()
                        .any(|own| theirs.iter().any(|y| overlap(*own, *y)))
                });
            let mut hits = holes
                .map(|hole| Some(hole.id))
                .chain(beside.map(|other| other.opening));
            if let Some(hit) = hits.next() {
                return Err(match (timber.opening, hit) {
                    (Some(first), Some(second)) if first != second => {
                        FloorError::OpeningsTooClose {
                            first: first.min(second),
                            second: first.max(second),
                        }
                    }
                    _ => FloorError::Unsolved,
                });
            }
        }
        Ok(())
    }
}

/// A line of the grid of joists, and the distance to the next one.
pub(crate) fn raster(rules: &JoistRules, area: &Area, place: &Place) -> (f64, f64) {
    let size = area.size.x;
    match rules.spacing {
        Spacing::Grid { distance, from } => match from {
            GridStart::First => (0.0, distance),
            GridStart::Last => (size, -distance),
            GridStart::Line(point) => (place.plan(point).x, distance),
        },
        Spacing::Even { largest } => {
            let double = if rules.edges {
                rules.double.edges
            } else {
                rules.double.joists
            };
            let inset = Bundle::new(double, rules.joist.width).total() / 2.0;
            let between = size - 2.0 * inset;
            if between < EPS {
                (size / 2.0, largest)
            } else {
                let count = (between / largest - 1e-9).ceil().max(1.0);
                (inset, between / count)
            }
        }
    }
}

fn side_name(is_left: bool) -> &'static str {
    if is_left { "left" } else { "right" }
}

/// Where a joist of the grid goes in whose place another one lies: nowhere, if the two on both sides of it are no
/// further apart than the grid, else beside the one that is in its way.
fn beside_place(
    x: Range,
    y: Range,
    (gap, step): (f64, f64),
    near: &[(Range, Range)],
) -> Option<f64> {
    let middle = |x: Range| f64::midpoint(x[0], x[1]);
    let (own, half) = (middle(x), (x[1] - x[0]) / 2.0);
    let beside = near.iter().filter(|(_, along)| overlap(*along, y));
    let mut beside: Vec<Range> = beside.map(|(other, _)| *other).collect();
    beside.sort_by(|a, b| middle(*a).total_cmp(&middle(*b)));
    let pairs = beside.iter().zip(beside.iter().skip(1));
    let mut wide = pairs.filter(|(left, right)| {
        let is_here = (middle(**left) - EPS..=middle(**right) + EPS).contains(&own);
        is_here && middle(**right) - middle(**left) > step + EPS
    });
    let (left, right) = wide.next()?;
    let (low, high) = (left[1] + gap + half, right[0] - gap - half);
    let low = low.max(middle(*right) - step);
    let high = high.min(middle(*left) + step);
    (low <= high + EPS).then(|| own.max(low).min(high) - half)
}

/// Where a joist of the grid goes: to its place, or as far aside as it needs to be clear of the others;
/// none if one of them already lies there, see [`beside_place`].
fn clear_place(x: Range, y: Range, gap: f64, fixed: &[(Range, Range)]) -> Option<f64> {
    let beside = || fixed.iter().filter(|(_, along)| overlap(*along, y));
    let mut by: f64 = 0.0;
    for (other, _) in beside() {
        if overlap(*other, x) {
            return None;
        }
        let (left, right) = (x[0] - other[1], other[0] - x[1]);
        if left > -EPS && left < gap - EPS {
            by = by.max(gap - left);
        } else if right > -EPS && right < gap - EPS {
            by = by.min(right - gap);
        }
    }
    let moved = [x[0] + by, x[1] + by];
    let mut others = beside();
    let has_room = others.all(|(other, _)| {
        moved[0] - other[1] > gap - 2.0 * EPS || other[0] - moved[1] > gap - 2.0 * EPS
    });
    has_room.then_some(moved[0])
}
