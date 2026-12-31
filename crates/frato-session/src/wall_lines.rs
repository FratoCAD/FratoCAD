//! Which walls of a storey somebody sees who walks round it, and the dimension lines inside it. Both the
//! overview of a house and the ground plan go by this, so that they give the same places. What is drawn is in
//! `docs/specs/plans.md`.

use std::collections::BTreeSet;

use frato_drawing::InnerChain;
use frato_geom::DVec2;

/// Faces that differ by less than this are in one line, in mm.
pub(crate) const LEVEL: f64 = 5.0;
/// A chain runs through a stretch at least so long between two walls, in mm.
const LEAST_ROOM: f64 = 400.0;

/// Where an askew wall meets another one, what is seen of one of them over no more than this belongs to the corner, and
/// their outer faces meet no farther than this from where both are drawn.
pub(crate) const CORNER: f64 = 300.0;

/// Walls as a piece of a key, by their numbers. Keys end somewhere, and what was changed at a longer one could not be read
/// again. So of many walls those that follow each other are written as `1to44`, which says the same. Only of what is still
/// too long the first and the last one are named, with their number and a sum of all of them, which is the same on every
/// computer and in every version. Such a key is not found again with one wall more.
pub(crate) fn key_of(walls: &BTreeSet<u32>) -> String {
    const LONGEST: usize = 100;
    let all: Vec<u32> = walls.iter().copied().collect();
    let whole = (all.iter().map(u32::to_string))
        .collect::<Vec<_>>()
        .join("-");
    let (Some(first), Some(last)) = (walls.first(), walls.last()) else {
        return whole;
    };
    if whole.len() <= LONGEST {
        return whole;
    }
    let runs = all.chunk_by(|a, b| a.checked_add(1) == Some(*b));
    let runs = runs.map(|run| match run {
        [first, _, .., last] => format!("{first}to{last}"),
        few => (few.iter().map(u32::to_string))
            .collect::<Vec<_>>()
            .join("-"),
    });
    let runs = runs.collect::<Vec<_>>().join("-");
    if runs.len() <= LONGEST {
        return runs;
    }
    // FNV-1a with 64 bits.
    let bytes = walls.iter().flat_map(|wall| wall.to_le_bytes());
    let sum = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{first}-to-{last}-of-{}-x{sum:016x}", walls.len())
}

/// How a wall lies in the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Run {
    Level,
    Upright,
    /// Along neither axis. It hides what stands behind it and ends the house as others do, but has no chains.
    Askew,
}

impl Run {
    pub fn along(upright: bool) -> Self {
        if upright { Self::Upright } else { Self::Level }
    }
}

/// A wall in plan as it is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Slab {
    /// The number of the wall.
    pub wall: u32,
    pub low: DVec2,
    pub high: DVec2,
    pub run: Run,
    /// Its outline, convex and counterclockwise. That of a wall along an axis is a box.
    pub corners: Vec<DVec2>,
}

impl Slab {
    /// Around the points of a wall, which are drawn; none without any.
    pub fn around(wall: u32, run: Run, points: Vec<DVec2>) -> Option<Self> {
        let first = *points.first()?;
        let (low, high) = points.iter().fold((first, first), |(low, high), at| {
            (low.min(*at), high.max(*at))
        });
        let corners = if run == Run::Askew {
            hull(points)
        } else {
            let (right, up) = (DVec2::new(high.x, low.y), DVec2::new(low.x, high.y));
            vec![low, right, high, up]
        };
        Some(Self {
            wall,
            low,
            high,
            run,
            corners,
        })
    }

    pub fn is(&self, upright: bool) -> bool {
        self.run == Run::along(upright)
    }

    fn sides(&self) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
        let next = self.corners.iter().cycle().skip(1);
        self.corners.iter().copied().zip(next.copied())
    }

    /// The shares of a line at which it enters and leaves, if it runs through.
    pub fn stretch_of(&self, from: DVec2, way: DVec2) -> Option<(f64, f64)> {
        let (mut enters, mut leaves) = (f64::NEG_INFINITY, f64::INFINITY);
        for (a, b) in self.sides() {
            let along = (b - a).normalize_or_zero();
            let (inside, turn) = (along.perp_dot(from - a), along.perp_dot(way));
            if turn.abs() < 1e-9 {
                if inside <= 1e-9 && along != DVec2::ZERO {
                    return None;
                }
            } else if turn > 0.0 {
                enters = enters.max(-inside / turn);
            } else {
                leaves = leaves.min(-inside / turn);
            }
        }
        (leaves > enters).then_some((enters, leaves))
    }
}

/// The smallest convex outline around some points, counterclockwise.
///
/// Corners that lie on a line but for rounding count as one side. They are left out only afterwards: along a side square to
/// the first axis rounding alone decides their order, and an end of it would get lost.
pub(crate) fn hull(points: Vec<DVec2>) -> Vec<DVec2> {
    const ON_LINE: f64 = 1e-6;
    let mut corners = crate::carved::hull(points);
    let mut place = 0;
    while corners.len() > 2 && place < corners.len() {
        let count = corners.len();
        let at = |on: usize| corners.get((place + on) % count).copied();
        let (Some(own), Some(next), Some(before)) = (at(0), at(1), at(count - 1)) else {
            break;
        };
        let way = (next - before).normalize_or_zero();
        let is_between = (own - before).dot(next - own) > 0.0;
        let is_on_line = is_between && way.perp_dot(own - before).abs() < ON_LINE;
        if own.distance(next) < ON_LINE || is_on_line {
            corners.remove(place);
            // The one before has another next one now.
            place = place.saturating_sub(1);
        } else {
            place += 1;
        }
    }
    corners
}

/// From where one looks at the walls in plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum From {
    Below,
    Right,
    Above,
    Left,
}

impl From {
    pub const ALL: [Self; 4] = [Self::Below, Self::Right, Self::Above, Self::Left];

    /// Whether the walls seen from there run up the picture.
    pub fn is_beside(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }

    /// Along the side one looks at, and how far away.
    fn seen(self, at: DVec2) -> DVec2 {
        match self {
            Self::Below => at,
            Self::Right => DVec2::new(at.y, -at.x),
            Self::Above => DVec2::new(at.x, -at.y),
            Self::Left => DVec2::new(at.y, at.x),
        }
    }

    /// From where to where a wall reaches along the side.
    fn reach(self, slab: &Slab) -> (f64, f64) {
        let (a, b) = (self.seen(slab.low).x, self.seen(slab.high).x);
        (a.min(b), a.max(b))
    }

    /// How far away the face of a wall is at a place along the side.
    fn face(self, slab: &Slab, at: f64) -> Option<f64> {
        let sides = slab.sides().filter_map(|(a, b)| {
            let (a, b) = (self.seen(a), self.seen(b));
            let (a, b) = if a.x < b.x { (a, b) } else { (b, a) };
            let is_there = a.x < at && at < b.x;
            is_there.then(|| a.y + (b.y - a.y) * (at - a.x) / (b.x - a.x))
        });
        sides.reduce(f64::min)
    }

    /// The line of the outer face of a wall, by two points of it: the longest side that one sees.
    fn line(self, slab: &Slab) -> Option<(DVec2, DVec2)> {
        let middle = self.seen(slab.low.midpoint(slab.high));
        let sides = slab.sides().map(|(a, b)| (self.seen(a), self.seen(b)));
        // It has the middle of the wall behind it.
        let seen = sides.filter(|(a, b)| {
            let way = *b - *a;
            way.x.abs() > 1e-6 && a.y + way.y * (middle.x - a.x) / way.x < middle.y
        });
        seen.max_by(|(a, b), (c, d)| a.distance(*b).total_cmp(&c.distance(*d)))
    }

    /// Where along the side the outer faces of two walls meet at the corner that they make, if they make one.
    fn corner(self, one: &Slab, other: &Slab) -> Option<f64> {
        let ((a, b), (c, d)) = (self.line(one)?, self.line(other)?);
        let (way, across) = (b - a, d - c);
        let turn = way.perp_dot(across);
        if turn.abs() < 1e-9 {
            return None;
        }
        let at = a + way * ((c - a).perp_dot(across) / turn);
        let is_near = |slab: &Slab| {
            let mut corners = slab.corners.iter();
            corners.any(|corner| self.seen(*corner).distance(at) <= CORNER)
        };
        (is_near(one) && is_near(other)).then_some(at.x)
    }
}

/// Whether no other wall stands before this one at a place along the side.
pub(crate) fn is_open_to(from: From, slabs: &[Slab], wall: u32, at: f64) -> bool {
    let own = slabs.iter().find(|slab| slab.wall == wall);
    let Some(face) = own.and_then(|slab| from.face(slab, at)) else {
        return false;
    };
    let others = slabs.iter().filter(|slab| slab.wall != wall);
    let mut faces = others.filter_map(|other| from.face(other, at));
    !faces.any(|near| near < face - LEVEL)
}

/// Where the outside of the house begins and ends, steps back or forward or turns off, seen from one side. Every place
/// is a corner of the walls as they are drawn. A corner at an askew wall counts once and lies where the outer faces meet.
pub(crate) fn outline(from: From, slabs: &[Slab]) -> Vec<f64> {
    let corners = slabs.iter().flat_map(|slab| &slab.corners);
    let mut ends: Vec<f64> = corners.map(|corner| from.seen(*corner).x).collect();
    // The corner between an askew wall and another one may be where their faces meet.
    for (index, askew) in slabs.iter().enumerate() {
        if askew.run != Run::Askew {
            continue;
        }
        let others = slabs
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index);
        for (a, b) in others.flat_map(|(_, slab)| slab.sides()) {
            let share = askew.stretch_of(a, b - a);
            let shares = share.map_or([f64::NAN; 2], |(enters, leaves)| [enters, leaves]);
            let shares = shares
                .into_iter()
                .filter(|share| (0.0..=1.0).contains(share));
            ends.extend(shares.map(|share| from.seen(a.lerp(b, share)).x));
        }
    }
    ends.sort_by(f64::total_cmp);
    ends.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    // The places with the wall that begins there.
    let mut places: Vec<(f64, Option<&Slab>)> = Vec::new();
    // What one sees: a face so far away, and whose.
    let mut before: Option<(f64, &Slab)> = None;
    for (start, end) in ends.iter().zip(ends.iter().skip(1)) {
        let middle = f64::midpoint(*start, *end);
        let here = slabs
            .iter()
            .filter_map(|slab| Some((from.face(slab, middle)?, slab)));
        let face = here.min_by(|a, b| a.0.total_cmp(&b.0));
        let is_same = match (before, face) {
            (Some((a, one)), Some((b, other))) if !is_askew(one) && !is_askew(other) => {
                (a - b).abs() <= LEVEL
            }
            (Some((_, one)), Some((_, other))) => one.wall == other.wall,
            (None, None) => true,
            _ => false,
        };
        if !is_same {
            places.push((*start, face.map(|(_, slab)| slab)));
        }
        before = face;
    }
    if before.is_some() {
        places.extend(ends.last().map(|end| (*end, None)));
    }
    let mut at = 1;
    while let Some([(start, one), (middle, other), (end, _)]) = places.get(at - 1..at + 2) {
        let is_corner = one.is_some_and(is_askew) || other.is_some_and(is_askew);
        if is_corner && (middle - start).min(end - middle) <= CORNER {
            // The wider one of the two goes on.
            let wider = if middle - start < end - middle {
                *other
            } else {
                *one
            };
            places.remove(at);
            if let Some(place) = places.get_mut(at - 1) {
                place.1 = wider;
            }
        } else {
            at += 1;
        }
    }
    let walls = places.iter().zip(places.iter().skip(1));
    let corners = walls.map(|((_, one), (at, other))| {
        let (one, other) = ((*one)?, (*other)?);
        let corner = from
            .corner(one, other)
            .filter(|_| is_askew(one) || is_askew(other));
        corner.filter(|corner| (corner - at).abs() <= CORNER)
    });
    let corners: Vec<Option<f64>> = std::iter::once(None).chain(corners).collect();
    let places = places.into_iter().zip(corners);
    places
        .map(|((at, _), corner)| corner.unwrap_or(at))
        .collect()
}

fn is_askew(slab: &Slab) -> bool {
    slab.run == Run::Askew
}

/// The walls that no side of the house shows from their long side.
fn inner(slabs: &[Slab], upright: bool) -> Vec<Slab> {
    let sides = if upright {
        [From::Left, From::Right]
    } else {
        [From::Below, From::Above]
    };
    let is_inner = |slab: &&Slab| {
        slab.is(upright)
            && sides.iter().all(|from| {
                let (start, end) = from.reach(slab);
                !is_open_to(*from, slabs, slab.wall, f64::midpoint(start, end))
            })
    };
    slabs.iter().filter(is_inner).cloned().collect()
}

/// Dimension lines across the rooms: every inner wall is met by one of them, and each gives the faces of all walls
/// that it meets. They keep off the places that are `busy` if they can.
pub(crate) fn across_rooms(slabs: &[Slab], busy: &[(DVec2, DVec2)]) -> Vec<InnerChain> {
    let mut chains = Vec::new();
    for upright in [false, true] {
        // A line that runs to the right meets the walls that run up.
        let square = |at: DVec2| if upright { at.x } else { at.y };
        let mut open = inner(slabs, !upright);
        let mut ends: Vec<f64> = slabs
            .iter()
            .flat_map(|slab| &slab.corners)
            .map(|corner| square(*corner))
            .collect();
        ends.sort_by(f64::total_cmp);
        let rooms = ends.iter().zip(ends.iter().skip(1));
        let rooms = rooms.filter(|(a, b)| *b - *a >= LEAST_ROOM);
        let lines: Vec<(f64, f64)> = rooms
            .flat_map(|(a, b)| {
                let shares = [0.5, 0.38, 0.62, 0.25, 0.75, 0.14, 0.86];
                shares.map(|share: f64| (a + (b - a) * share, (share - 0.5).abs()))
            })
            .collect();
        let meets = |slab: &Slab, at: f64| square(slab.low) < at && at < square(slab.high);
        while !open.is_empty() {
            let cost = |(at, off): &(f64, f64)| {
                let met = open.iter().filter(|slab| meets(slab, *at)).count();
                let crossed = busy
                    .iter()
                    .filter(|(low, high)| square(*low) < *at && *at < square(*high))
                    .count();
                (met > 0).then_some(crossed as f64 * 0.6 + off - met as f64)
            };
            let best = lines
                .iter()
                .filter_map(|line| Some((cost(line)?, line.0)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, at)) = best else { break };
            open.retain(|slab| !meets(slab, at));
            let met = slabs.iter().filter(|slab| !slab.is(upright));
            let mut walls = BTreeSet::new();
            let (start, way) = if upright {
                (DVec2::new(at, 0.0), DVec2::Y)
            } else {
                (DVec2::new(0.0, at), DVec2::X)
            };
            let mut places: Vec<f64> = met
                .filter_map(|slab| {
                    let stretch = slab.stretch_of(start, way)?;
                    walls.insert(slab.wall);
                    Some(stretch)
                })
                .flat_map(|(enters, leaves)| [enters, leaves])
                .collect();
            places.sort_by(f64::total_cmp);
            let runs = if upright { "up" } else { "right" };
            chains.push(InnerChain {
                key: format!("across-{runs}-{}", key_of(&walls)),
                upright,
                at,
                off: 0.0,
                places,
                lengths: Vec::new(),
            });
        }
    }
    chains
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test helpers
mod tests {
    use super::*;

    fn slab(wall: u32, low: [f64; 2], high: [f64; 2]) -> Slab {
        let (low, high) = (DVec2::from(low), DVec2::from(high));
        let run = Run::along(high.y - low.y > high.x - low.x);
        Slab::around(wall, run, vec![low, high]).unwrap()
    }

    /// Points along the sides are off the line by the last digit once they are turned.
    #[test]
    fn corners_almost_on_one_line_do_not_change_the_hull() {
        let around = [[0.0, 0.0], [1250.0, 0.0], [2500.0, 0.0], [2500.0, 900.0]];
        let back = [[2500.0, 2700.0], [700.0, 2700.0], [0.0, 2700.0], [0.0, 1.0]];
        for degrees in [0.0_f64, 1.0, 10.0, 23.0, 45.0, 90.0, 137.0] {
            let turn = DVec2::from_angle(degrees.to_radians());
            let points = around
                .iter()
                .chain(&back)
                .map(|at| turn.rotate(DVec2::from(*at)));
            let found = hull(points.collect());
            let corners = [[0.0, 0.0], [2500.0, 0.0], [2500.0, 2700.0], [0.0, 2700.0]];
            let has = |at: [f64; 2]| {
                let at = turn.rotate(DVec2::from(at));
                found.iter().any(|own| own.distance(at) < 1e-6)
            };
            assert!(
                found.len() == 4 && corners.into_iter().all(has),
                "{degrees}: {found:?}"
            );
        }
    }

    /// An L of 10 by 8 m with walls 300 thick: 10 m wide up to 5 m, then only 6 m. Wall 7 parts the lower wing from
    /// left to right, wall 8 stands on it.
    fn house() -> Vec<Slab> {
        vec![
            slab(1, [0.0, 0.0], [10_000.0, 300.0]),
            slab(2, [9700.0, 300.0], [10_000.0, 4700.0]),
            slab(3, [6000.0, 4700.0], [10_000.0, 5000.0]),
            slab(4, [5700.0, 4700.0], [6000.0, 7700.0]),
            slab(5, [0.0, 7700.0], [6000.0, 8000.0]),
            slab(6, [0.0, 300.0], [300.0, 7700.0]),
            slab(7, [300.0, 3000.0], [9700.0, 3100.0]),
            slab(8, [4000.0, 300.0], [4100.0, 3000.0]),
        ]
    }

    #[test]
    fn the_outside_of_an_l_steps_back_and_inner_walls_are_met_once() {
        let slabs = house();
        // Only from above and from the right does one see the step of the L.
        let seen = [
            (From::Below, vec![0.0, 10_000.0]),
            (From::Right, vec![0.0, 5000.0, 8000.0]),
            (From::Above, vec![0.0, 6000.0, 10_000.0]),
            (From::Left, vec![0.0, 8000.0]),
        ];
        for (from, places) in seen {
            assert_eq!(outline(from, &slabs), places, "{from:?}");
        }
        // The wall that steps back is open to who looks from above, the inner one behind it is not.
        assert!(is_open_to(From::Above, &slabs, 3, 8000.0));
        assert!(!is_open_to(From::Above, &slabs, 7, 8000.0));
        assert!(!is_open_to(From::Below, &slabs, 7, 8000.0));
        // One line to the right meets wall 8, one upwards wall 7: 300, 2700, 100, 1600 and on to the outside.
        let chains = across_rooms(&slabs, &[]);
        let [level, upright] = chains.as_slice() else {
            panic!("{chains:?}");
        };
        assert!(!level.upright && upright.upright);
        assert_eq!(level.places, [0.0, 300.0, 4000.0, 4100.0, 9700.0, 10_000.0]);
        assert_eq!(upright.places[..4], [0.0, 300.0, 3000.0, 3100.0]);
        // Where a door swings the line goes elsewhere.
        let door = (DVec2::new(3000.0, 1500.0), DVec2::new(4000.0, 2500.0));
        let kept_off = across_rooms(&slabs, &[door]);
        assert!(!(1500.0..2500.0).contains(&kept_off[0].at), "{kept_off:?}");
    }

    /// 9000 along the front and 7500 along the back, 5500 deep; the wall on the right runs askew. Wall 5 stands inside.
    #[test]
    fn an_askew_wall_ends_the_house_and_hides_what_is_behind_it() {
        let askew = [
            [9000.0, 0.0],
            [9300.0, 0.0],
            [7800.0, 5500.0],
            [7500.0, 5500.0],
        ];
        let askew = askew.map(DVec2::from).to_vec();
        let slabs = [
            slab(1, [0.0, 0.0], [9000.0, 300.0]),
            Slab::around(2, Run::Askew, askew).unwrap(),
            slab(3, [0.0, 5200.0], [7500.0, 5500.0]),
            slab(4, [0.0, 300.0], [300.0, 5200.0]),
            slab(5, [4000.0, 300.0], [4100.0, 5200.0]),
        ];
        // The outer face reaches the back at 7800.
        assert_eq!(outline(From::Above, &slabs), [0.0, 7800.0, 9300.0]);
        assert_eq!(outline(From::Below, &slabs), [0.0, 9300.0]);
        assert_eq!(outline(From::Right, &slabs), [0.0, 5500.0]);
        assert!(!is_open_to(From::Right, &slabs, 5, 3000.0));
        // The line across the rooms at half the depth ends on both faces of the askew wall: 750 less than in front.
        let chains = across_rooms(&slabs, &[]);
        assert_eq!(chains[0].at, 2750.0);
        let wanted = [0.0, 300.0, 4000.0, 4100.0, 8250.0, 8550.0];
        let places = chains[0].places.iter().zip(wanted);
        assert!(
            places.clone().count() == 6 && places.into_iter().all(|(a, b)| (a - b).abs() < 1e-6)
        );
    }
}
