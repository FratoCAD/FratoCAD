//! The outline of a house from its walls: a line around the outer face of the studs, where the wall
//! plate of a roof lies.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec2;
use frato_wall::Wall;

use crate::wall_plan::{direction, inward};

/// Walls that turn by less than this stand in one line (sine of the angle).
const STRAIGHT: f64 = 1.0e-4;
/// Walls that turn by less than this go on in each other (sine of 5 degrees), as for their ends.
pub(crate) const BEND: f64 = 0.0872;
/// Tops that differ by less than this are at one height, in mm.
pub(crate) const LEVEL: f64 = 0.5;

/// One side of a house.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HouseSide {
    /// Where it begins; it ends at the corner of the next one.
    pub corner: DVec2,
    /// The top of the studs.
    pub top: f64,
    /// From the outer to the inner face of the studs.
    pub depth: f64,
    /// From the outer face of the studs to the inner one of the whole wall.
    pub room: f64,
}

/// Why there is no outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoHouse {
    /// The walls close no ring.
    Open,
    /// There are several rings beside each other.
    Several,
}

/// A piece of a wall between two places where walls meet.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    from: usize,
    to: usize,
    /// By its place among the walls.
    wall: usize,
}

/// The places where walls meet, and the pieces between them.
struct Net {
    places: Vec<DVec2>,
    pieces: Vec<Piece>,
}

/// The outer sides of the house that these walls make, anticlockwise. Walls inside do not count, and
/// neither do walls that lead to nowhere. `tolerance` says how near an end has to be to a wall to meet
/// it.
pub(crate) fn around(walls: &[&Wall], tolerance: f64) -> Result<Vec<HouseSide>, NoHouse> {
    let mut net = Net::of(walls, tolerance.max(1e-3));
    let mut rings: Vec<Vec<Piece>> = Vec::new();
    loop {
        net.drop_ends();
        let Some(ring) = net.outer_ring() else {
            break;
        };
        // A wall that joins two houses is passed on both sides.
        let ends = |piece: &Piece| (piece.from.min(piece.to), piece.from.max(piece.to));
        let mut passed = BTreeSet::new();
        let bridges: BTreeSet<(usize, usize)> = ring
            .iter()
            .map(ends)
            .filter(|piece| !passed.insert(*piece))
            .collect();
        if bridges.is_empty() {
            net.drop_connected(ring.first().map_or(0, |piece| piece.from));
            rings.push(ring);
        } else {
            net.pieces.retain(|piece| !bridges.contains(&ends(piece)));
        }
    }
    let corners = |ring: &[Piece]| -> Vec<DVec2> { ring.iter().map(|p| net.at(p.from)).collect() };
    rings.sort_by(|a, b| area(&corners(b)).total_cmp(&area(&corners(a))));
    let mut rings = rings.into_iter();
    let house = rings.next().ok_or(NoHouse::Open)?;
    // Rooms that stand by themselves inside of the house are no houses.
    let wall = corners(&house);
    let is_beside = |ring: Vec<Piece>| {
        let first = corners(&ring).first().copied();
        first.is_some_and(|corner| !inside(&wall, corner))
    };
    if rings.any(is_beside) {
        return Err(NoHouse::Several);
    }
    Ok(sides(&net, walls, &house))
}

/// Positive for a line that runs anticlockwise.
pub(crate) fn area(corners: &[DVec2]) -> f64 {
    let origin = corners.first().copied().unwrap_or_default();
    let nexts = corners.iter().cycle().skip(1);
    let twice = corners
        .iter()
        .zip(nexts)
        .map(|(a, b)| (*a - origin).perp_dot(*b - origin));
    twice.sum::<f64>() / 2.0
}

pub(crate) fn inside(ring: &[DVec2], point: DVec2) -> bool {
    let nexts = ring.iter().cycle().skip(1);
    ring.iter().zip(nexts).fold(false, |inside, (a, b)| {
        let spans = (a.y > point.y) != (b.y > point.y);
        inside != (spans && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x)
    })
}

/// How far along a wall another one meets or crosses it.
fn meetings(wall: &Wall, other: &Wall, tolerance: f64) -> Vec<f64> {
    let (along, length) = (direction(wall), wall.length());
    let ends = [other.start, other.end].into_iter().filter_map(|end| {
        let away = end - wall.start;
        let is_near = away.perp_dot(along).abs() <= tolerance;
        is_near.then(|| away.dot(along))
    });
    let (step, away) = (direction(other), other.start - wall.start);
    let cross = along.perp_dot(step);
    let crosses =
        cross.abs() > STRAIGHT && (0.0..=other.length()).contains(&(away.perp_dot(along) / cross));
    let crossing = crosses.then(|| away.perp_dot(step) / cross);
    ends.chain(crossing)
        .filter(|at| (0.0..=length).contains(at))
        .collect()
}

impl Net {
    fn of(walls: &[&Wall], tolerance: f64) -> Self {
        let mut net = Self {
            places: Vec::new(),
            pieces: Vec::new(),
        };
        let mut known = BTreeSet::new();
        for (index, wall) in walls.iter().enumerate() {
            let others = walls.iter().filter(|other| other.id != wall.id);
            let mut stops: Vec<f64> = others
                .flat_map(|other| meetings(wall, other, tolerance))
                .chain([0.0, wall.length()])
                .collect();
            stops.sort_by(f64::total_cmp);
            let mut places = Vec::with_capacity(stops.len());
            for at in stops {
                places.push(net.place(wall.start + direction(wall) * at, tolerance));
            }
            places.dedup();
            for (from, to) in places.iter().zip(places.iter().skip(1)) {
                let (from, to) = (*from, *to);
                if known.insert((from.min(to), from.max(to))) {
                    let wall = index;
                    net.pieces.push(Piece { from, to, wall });
                }
            }
        }
        net
    }

    /// The place at a point, a new one if there is none near.
    fn place(&mut self, point: DVec2, tolerance: f64) -> usize {
        let mut known = self.places.iter();
        if let Some(index) = known.position(|place| place.distance(point) <= tolerance) {
            return index;
        }
        self.places.push(point);
        self.places.len() - 1
    }

    fn at(&self, place: usize) -> DVec2 {
        self.places.get(place).copied().unwrap_or_default()
    }

    /// Takes out what leads to a place where nothing goes on.
    fn drop_ends(&mut self) {
        loop {
            let mut met: BTreeMap<usize, usize> = BTreeMap::new();
            for piece in &self.pieces {
                *met.entry(piece.from).or_default() += 1;
                *met.entry(piece.to).or_default() += 1;
            }
            let before = self.pieces.len();
            let goes_on = |place: usize| met.get(&place).is_some_and(|count| *count > 1);
            self.pieces.retain(|p| goes_on(p.from) && goes_on(p.to));
            if self.pieces.len() == before {
                return;
            }
        }
    }

    /// Takes out everything that hangs together with a place.
    fn drop_connected(&mut self, place: usize) {
        let mut reached = BTreeSet::from([place]);
        loop {
            let before = self.pieces.len();
            self.pieces.retain(|piece| {
                let touches = reached.contains(&piece.from) || reached.contains(&piece.to);
                if touches {
                    reached.extend([piece.from, piece.to]);
                }
                !touches
            });
            if self.pieces.len() == before {
                return;
            }
        }
    }

    /// Walks around the outside of what holds the lowest place, the house on the left.
    fn outer_ring(&self) -> Option<Vec<Piece>> {
        let ends = self.pieces.iter().flat_map(|piece| [piece.from, piece.to]);
        let start = ends.min_by(|a, b| {
            let (a, b) = (self.at(*a), self.at(*b));
            a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x))
        })?;
        // Whoever comes to the lowest place from the left has everything ahead or on the left.
        let (mut here, mut heading, mut from) = (start, DVec2::X, None);
        let mut ring: Vec<Piece> = Vec::new();
        for _ in 0..=2 * self.pieces.len() {
            // The rightmost way that does not lead straight back.
            let ways = self.pieces.iter().filter_map(|piece| {
                let to = if piece.from == here {
                    piece.to
                } else if piece.to == here {
                    piece.from
                } else {
                    return None;
                };
                let way = self.at(to) - self.at(here);
                let next = Piece {
                    from: here,
                    to,
                    wall: piece.wall,
                };
                Some((Some(to) == from, heading.angle_to(way), next))
            });
            let (.., next) = ways.min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
            if ring.first() == Some(&next) {
                return Some(ring);
            }
            ring.push(next);
            heading = self.at(next.to) - self.at(here);
            from = Some(here);
            here = next.to;
        }
        None
    }
}

/// A stretch of the ring in one line.
#[derive(Debug, Clone, Copy)]
struct Run {
    from: DVec2,
    /// Points out of the house.
    out: DVec2,
    /// From the base line to the outer face of the studs.
    offset: f64,
    /// The same to their inner face.
    inner: f64,
    /// And to the inner face of the wall.
    room: f64,
    top: f64,
}

impl Run {
    fn goes_on(&self, next: &Self) -> bool {
        self.turns_less(next, STRAIGHT)
    }

    fn turns_less(&self, next: &Self, sine: f64) -> bool {
        self.out.perp_dot(next.out).abs() < sine && self.out.dot(next.out) > 0.0
    }

    /// Reaches as far out and in as the other one does.
    fn widen(&mut self, other: &Self) {
        self.offset = self.offset.max(other.offset);
        self.inner = self.inner.min(other.inner);
        self.room = self.room.min(other.room);
    }
}

/// The runs with the one before each.
fn with_previous(runs: &[Run]) -> impl Iterator<Item = (&Run, &Run)> {
    runs.iter().cycle().skip(runs.len().max(1) - 1).zip(runs)
}

fn sides(net: &Net, walls: &[&Wall], ring: &[Piece]) -> Vec<HouseSide> {
    let run = |piece: &Piece| {
        let from = net.at(piece.from);
        let out = -(net.at(piece.to) - from).normalize_or_zero().perp();
        let wall = walls.get(piece.wall)?;
        let ([inner, offset], top) = studs(wall, out);
        let room = (inward(wall).dot(out) * wall.thickness()).min(0.0);
        Some(Run {
            from,
            out,
            offset,
            inner,
            room,
            top,
        })
    };
    let mut runs: Vec<Run> = ring.iter().filter_map(run).collect();
    // Walls in one line make one side if they are of one height; the outermost says where it is.
    let corner = with_previous(&runs).position(|(before, next)| !before.goes_on(next));
    runs.rotate_left(corner.unwrap_or(0));
    let mut merged: Vec<Run> = Vec::with_capacity(runs.len());
    for mut run in runs {
        if let Some(last) = merged.last_mut().filter(|last| last.goes_on(&run)) {
            run.widen(last);
            if (last.top - run.top).abs() <= LEVEL {
                (last.offset, last.inner, last.room) = (run.offset, run.inner, run.room);
                continue;
            }
        }
        merged.push(run);
    }
    // Two sides with a slight bend between them reach equally far out as well: otherwise their lines would meet metres
    // away from it. Seen from a corner that is no such bend, as the first side may begin at one.
    let corner = with_previous(&merged).position(|(before, next)| !before.turns_less(next, BEND));
    let first = corner.unwrap_or(0);
    merged.rotate_left(first);
    let mut before: Option<Run> = None;
    for run in &mut merged {
        if let Some(before) = before.filter(|before| before.turns_less(run, BEND)) {
            run.widen(&before);
        }
        before = Some(*run);
    }
    let mut next: Option<Run> = None;
    for run in merged.iter_mut().rev() {
        if let Some(next) = next.filter(|next| run.turns_less(next, BEND)) {
            run.widen(&next);
        }
        next = Some(*run);
    }
    merged.rotate_right(first);
    with_previous(&merged)
        .map(|(a, b)| HouseSide {
            corner: b.from + pushed_out((a.out, a.offset), (b.out, b.offset)),
            top: b.top,
            depth: b.offset - b.inner,
            room: b.offset - b.room,
        })
        .collect()
}

/// How the corner between two sides moves when each of them is pushed out in its direction by so much.
pub(crate) fn pushed_out((a, by_a): (DVec2, f64), (b, by_b): (DVec2, f64)) -> DVec2 {
    let cross = a.perp_dot(b);
    if cross.abs() < STRAIGHT {
        return b * by_b;
    }
    // Where both lines meet afterwards.
    DVec2::new(by_a * b.y - by_b * a.y, by_b * a.x - by_a * b.x) / cross
}

/// The corners of a house with every side moved inwards by what `by` says; none if nothing is left
/// between two sides.
pub(crate) fn inset(house: &[HouseSide], by: impl Fn(&HouseSide) -> f64) -> Option<Vec<DVec2>> {
    let nexts = house.iter().cycle().skip(1);
    let sides = house.iter().zip(nexts).map(|(side, next)| {
        let along = (next.corner - side.corner).normalize_or_zero();
        (side.corner, -along.perp(), -by(side))
    });
    let sides: Vec<(DVec2, DVec2, f64)> = sides.collect();
    let previous = sides.iter().cycle().skip(sides.len().max(1) - 1);
    let corners = sides.iter().zip(previous).map(|(side, before)| {
        let (corner, out, by) = *side;
        corner + pushed_out((before.1, before.2), (out, by))
    });
    let corners: Vec<DVec2> = corners.collect();
    let nexts = corners.iter().cycle().skip(1);
    let mut after = corners.iter().zip(nexts).zip(&sides);
    let is_left = after.all(|((from, to), (_, out, _))| (*to - *from).dot(out.perp()) > 0.0);
    is_left.then_some(corners)
}

/// Where the inner and the outer face of the studs of a wall are, seen from its base line, and how high
/// they reach. A wall without studs counts as a whole.
pub(crate) fn studs(wall: &Wall, out: DVec2) -> ([f64; 2], f64) {
    let framing = wall.bearing();
    let up_to = |count: usize| -> f64 { wall.layers.iter().take(count).map(|l| l.thickness).sum() };
    let (near, far, below) = match framing {
        Some(index) => {
            let below = wall.layers.get(index).map_or(0.0, |layer| layer.top);
            (up_to(index), up_to(index + 1), below)
        }
        None => (0.0, wall.thickness(), 0.0),
    };
    let sign = inward(wall).dot(out).signum();
    let faces = [near, far].map(|face| face * sign);
    let faces = [faces[0].min(faces[1]), faces[0].max(faces[1])];
    (faces, wall.base + wall.height - below)
}
