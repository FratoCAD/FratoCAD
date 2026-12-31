//! Joists in pieces that do not meet blunt: side by side over the wall, or in one line with a splice.

use frato_geom::DVec2;

use crate::area::{Area, Bound, EPS, Range, covers, overlap, without};
use crate::division::Cells;
use crate::joists::{Hole, Timber};
use crate::output::{Role, Spliced};
use crate::walls::{Meeting, Run, Wall, stack_width};

/// A wall this near to the end of a joist is one that it ends on.
const NEAR: f64 = 200.0;

/// What the steel of a hanger takes on the timber that carries, beside the one that hangs.
const FLANGE: f64 = 42.0;
/// What it takes along the timber that hangs.
const CHEEK: f64 = 80.0;

/// From where to where something lies across the joists and along them.
type Taken = (Range, Range);

/// What decides whether a piece can stand aside.
pub(crate) struct Room<'a> {
    pub area: &'a Area,
    pub walls: &'a [Wall],
    pub cells: &'a Cells,
    pub holes: &'a [Hole],
    /// Of a joist.
    pub width: f64,
    /// So far from the edge of the floor the pieces end, for the noggings along one that is askew.
    pub strip: f64,
}

/// A joist, or both of a double one, by their places in the list.
struct Stack {
    members: Vec<usize>,
    /// How far a piece of it stands aside.
    width: f64,
}

/// Where a piece lies with its slanting ends.
fn body(piece: &Timber) -> Taken {
    (piece.x, reaches(piece))
}

/// From where to where a piece is sawn, with its slanting ends.
pub(crate) fn reaches(piece: &Timber) -> Range {
    let low = piece.low.tip(f64::max, f64::min).min(piece.low.square);
    let high = piece.high.tip(f64::min, f64::max).max(piece.high.square);
    [low, high]
}

/// Puts every second piece of the joists beside the one before it. Returns the middles of the joists that stay blunt over
/// some wall because there is no room beside them, and where along the joists others go on.
pub(crate) fn put_beside(room: &Room, runs: &mut [Run]) -> (Vec<f64>, Vec<(f64, f64)>) {
    let mut taken: Vec<Vec<Taken>> = runs
        .iter()
        .map(|run| run.pieces.iter().map(body).collect())
        .collect();
    let stacks = stacks(runs, room.width);
    // Those that can go to one side only take their place first.
    let mut order: Vec<(usize, &Stack)> = stacks
        .iter()
        .map(|stack| {
            let sides = [stack.width, -stack.width].into_iter().filter(|by| {
                let count = pieces_of(stack, runs);
                (0..count).any(|at| fits(room, runs, &taken, stack, at, *by).is_some())
            });
            (sides.count(), stack)
        })
        .collect();
    order.sort_by_key(|(sides, _)| *sides);
    let (mut butted, mut breaks) = (Vec::new(), Vec::new());
    for (_, stack) in order {
        let count = pieces_of(stack, runs);
        let shifts = |phase: usize| {
            let shifts = (0..count).map(|at| {
                let line = turns(stack, runs, at);
                let sides = [stack.width, -stack.width].into_iter();
                let mut sides = sides.filter(|_| (line + phase) % 2 == 1);
                // Pieces that meet blunt over an askew wall go together.
                let is_free = |by: &f64| {
                    let mut all = (0..count).filter(|at| turns(stack, runs, *at) == line);
                    all.all(|at| fits(room, runs, &taken, stack, at, *by).is_some())
                };
                sides.find(is_free).unwrap_or(0.0)
            });
            shifts.collect::<Vec<f64>>()
        };
        let blunt = |shifts: &[f64]| shifts.windows(2).filter(|two| is_same(two)).count();
        // The first piece stays in its place unless only the others can.
        let (first, second) = (shifts(0), shifts(1));
        let shifts = if blunt(&second) < blunt(&first) {
            second
        } else {
            first
        };
        for member in &stack.members {
            let places: Vec<Option<Timber>> = shifts
                .iter()
                .enumerate()
                .map(|(at, by)| {
                    let run = runs.get(*member)?;
                    if *by == 0.0 {
                        run.pieces.get(at).cloned()
                    } else {
                        placed(room, run, at, *by)
                    }
                })
                .collect();
            let Some(run) = runs.get_mut(*member) else {
                continue;
            };
            for (piece, place) in run.pieces.iter_mut().zip(places) {
                if let Some(place) = place {
                    *piece = place;
                }
            }
            for (at, meeting) in run.meetings.iter().enumerate() {
                let Some([before, after]) = run.pieces.get_mut(at..at + 2) else {
                    continue;
                };
                let Some(two) = shifts.get(at..at + 2) else {
                    continue;
                };
                let middle = meeting.at + meeting.slope * two.iter().sum::<f64>() / 2.0;
                let reach = if is_same(two) { 0.0 } else { meeting.reach };
                before.high = Bound::at(middle + reach);
                after.low = Bound::at(middle - reach);
                if !is_same(two) {
                    breaks.push((middle, reach));
                }
            }
            if let Some(taken) = taken.get_mut(*member) {
                *taken = run.pieces.iter().map(body).collect();
            }
        }
        if blunt(&shifts) > 0
            && let Some(piece) = first_piece(stack, runs)
        {
            butted.push(piece.middle);
        }
    }
    butted.sort_by(f64::total_cmp);
    breaks.sort_by(|a, b| a.0.total_cmp(&b.0));
    breaks.dedup_by(|next, last| {
        let is_same = next.0 - last.0 < 1.0;
        if is_same {
            last.1 = last.1.max(next.1);
        }
        is_same
    });
    (butted, breaks)
}

/// How many joints before a piece have its neighbours on two lines.
fn turns(stack: &Stack, runs: &[Run], at: usize) -> usize {
    let run = stack.members.first().and_then(|first| runs.get(*first));
    let before = run.into_iter().flat_map(|run| run.meetings.iter().take(at));
    before.filter(|meeting| !meeting.is_askew).count()
}

fn is_same(two: &[f64]) -> bool {
    matches!(two, [a, b] if a == b)
}

fn first_piece<'a>(stack: &Stack, runs: &'a [Run]) -> Option<&'a Timber> {
    runs.get(*stack.members.first()?)?.pieces.first()
}

fn pieces_of(stack: &Stack, runs: &[Run]) -> usize {
    let first = stack.members.first().and_then(|first| runs.get(*first));
    first.map_or(0, |run| run.pieces.len())
}

/// The joists in pieces, both of a double one together. If their joints lie at different walls each is by itself, and has
/// no room beside the other one.
fn stacks(runs: &[Run], width: f64) -> Vec<Stack> {
    let mut stacks: Vec<Stack> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let Some(piece) = run.pieces.first().filter(|_| !run.meetings.is_empty()) else {
            continue;
        };
        let is_double = stack_width(piece) > width + EPS;
        let mut others = stacks.iter_mut();
        let other = others.find(|stack| {
            let [other] = stack.members.as_slice() else {
                return false;
            };
            let Some(other) = runs.get(*other).filter(|_| is_double) else {
                return false;
            };
            let near = |a: &Meeting, b: &Meeting| (a.at - b.at).abs() < EPS;
            let is_beside = other.pieces.first().is_some_and(|other| {
                (other.middle - piece.middle).abs() < EPS && overlap(other.y(), piece.y())
            });
            let mut both = other.meetings.iter().zip(&run.meetings);
            is_beside && other.meetings.len() == run.meetings.len() && both.all(|(a, b)| near(a, b))
        });
        match other {
            Some(stack) => {
                stack.members.push(index);
                stack.width += width;
            }
            None => stacks.push(Stack {
                members: vec![index],
                width,
            }),
        }
    }
    stacks
}

/// The pieces with this number of a stack, moved aside, if all of them have room there.
fn fits(
    room: &Room,
    runs: &[Run],
    taken: &[Vec<Taken>],
    stack: &Stack,
    at: usize,
    by: f64,
) -> Option<()> {
    for member in &stack.members {
        let run = runs.get(*member)?;
        let own = placed(room, run, at, by)?;
        let y = reaching(run, at, &own);
        let is_free = taken.iter().enumerate().all(|(index, other)| {
            stack.members.contains(&index)
                || !other
                    .iter()
                    .any(|(x, along)| overlap(*x, own.x) && overlap(*along, y))
        });
        let is_hung = run.pieces.get(at).is_none_or(|piece| {
            let across: Vec<&Timber> = across(runs).collect();
            stays_hung(&across, piece, &own)
                && !across.iter().any(|other| holds(other, piece, piece.y()))
        });
        if !is_free || !is_hung {
            return None;
        }
    }
    Some(())
}

/// The headers and the girders between the joists.
fn across(runs: &[Run]) -> impl Iterator<Item = &Timber> {
    let all = runs.iter().flat_map(|run| &run.pieces);
    all.filter(|timber| matches!(timber.role, Role::Header | Role::Girder))
}

/// Whether a header or a girder ends at a side of a piece.
fn holds(other: &Timber, piece: &Timber, y: Range) -> bool {
    let is_at = |a: f64, b: f64| (a - b).abs() < EPS;
    overlap(other.y(), y) && (is_at(other.x[1], piece.x[0]) || is_at(other.x[0], piece.x[1]))
}

/// Whether a piece that hangs in headers or girders would do so with its whole width in its new place too.
fn stays_hung(across: &[&Timber], piece: &Timber, own: &Timber) -> bool {
    let [low, high] = piece.y();
    [(low, 1), (high, 0)].into_iter().all(|(end, face)| {
        let mut hosts = across.iter().filter(|other| {
            let y = other.y();
            y.get(face).is_some_and(|face| (face - end).abs() < EPS)
        });
        let was = hosts.clone().any(|other| overlap(other.x, piece.x));
        !was || hosts.any(|other| covers(other.x, own.x))
    })
}

/// From where to where a piece lies when it runs past its joints.
fn reaching(run: &Run, at: usize, piece: &Timber) -> Range {
    let (_, [low, high]) = body(piece);
    let before = at.checked_sub(1).and_then(|at| run.meetings.get(at));
    let after = run.meetings.get(at);
    [
        before.map_or(low, |own| own.at - own.most),
        after.map_or(high, |own| own.at + own.most),
    ]
}

/// A piece in its place beside its own line, still from joint to joint, if the floor, its elements and the walls under it
/// let it be there.
fn placed(room: &Room, run: &Run, at: usize, by: f64) -> Option<Timber> {
    let piece = run.pieces.get(at)?;
    let x = piece.x.map(|x| x + by);
    let meetings = [at.checked_sub(1), Some(at)];
    let meetings = meetings.map(|at| at.and_then(|at| run.meetings.get(at)));
    // It is floor there all around the joints, and as far as the edge if the piece goes that far.
    let near = meetings.into_iter().flatten();
    let near = near.fold([f64::MAX, f64::MIN], |[low, high], own| {
        let reach = own.most + room.strip;
        [low.min(own.at - reach), high.max(own.at + reach)]
    });
    let both = [x[0].min(piece.x[0]), x[1].max(piece.x[1])];
    room.area.span_with(both, near)?;
    let span = room.area.span_with(x, near)?;
    let [mut low, mut high] = [piece.low, piece.high];
    if meetings[0].is_none() && low.edge.is_some() {
        low = span.low;
    }
    if meetings[1].is_none() && high.edge.is_some() {
        high = span.high;
    }
    let most = 3.0 * by.abs();
    let is_near = |new: Bound, old: Bound| (new.square - old.square).abs() <= most;
    if !is_near(low, piece.low) || !is_near(high, piece.high) {
        return None;
    }
    let own = Timber {
        x,
        low,
        high,
        middle: piece.middle + by,
        joint: piece.joint + by,
        ..piece.clone()
    };
    let y = reaching(run, at, &own);
    let is_in_hole = |hole: &Hole| {
        let is_beside = (hole.headers[0] - piece.x[1]).abs() < EPS
            || (hole.headers[1] - piece.x[0]).abs() < EPS;
        // The timber beside an opening stays there. Its other piece goes aside, past the header if need be.
        overlap(hole.outer, piece.y()) && is_beside || overlap(hole.x, x) && overlap(hole.y, y)
    };
    let is_possible = covers(span.range(), own.y())
        && !room.holes.iter().any(is_in_hole)
        && !is_with_a_wall(room, piece, y)
        && is_in_same_element(room, piece, &own)
        && is_carried(room, run, piece, &own);
    is_possible.then_some(own)
}

/// Whether a piece lies on a wall, under one or right beside one that runs with it.
fn is_with_a_wall(room: &Room, piece: &Timber, y: Range) -> bool {
    let near = if piece.role == Role::BesideWall {
        [piece.x[0] - 1.0, piece.x[1] + 1.0]
    } else {
        piece.x
    };
    let mut along = room.walls.iter().filter(|wall| wall.runs_along());
    along.any(|wall| overlap(wall.studs_across(), near) && overlap(wall.y(), y))
}

fn is_in_same_element(room: &Room, piece: &Timber, own: &Timber) -> bool {
    let middle = f64::midpoint(own.low.square, own.high.square);
    let element = room.cells.of(piece);
    let ends = own.x.map(|x| x.clamp(own.x[0] + 1.0, own.x[1] - 1.0));
    room.cells.cells.is_empty()
        || ends
            .into_iter()
            .all(|x| room.cells.at(DVec2::new(x, middle)) == element)
}

/// Whether what carries a piece at its joints and at its ends carries it in its new place as well.
fn is_carried(room: &Room, run: &Run, piece: &Timber, own: &Timber) -> bool {
    let [low, high] = own.y();
    let width = piece.x[1] - piece.x[0];
    let on = room.walls.iter().filter_map(|wall| {
        let (at, _) = wall.crossing(f64::midpoint(piece.x[0], piece.x[1]), width)?;
        let is_near = (low - NEAR..=high + NEAR).contains(&at);
        let is_joint = run.meetings.iter().any(|own| (own.at - at).abs() < EPS);
        (is_near || is_joint).then_some((at, wall.slope()))
    });
    let left = |x: Range, y: f64| {
        let middle = f64::midpoint(x[0], x[1]);
        let under = room.walls.iter().filter_map(|wall| wall.under(middle, y));
        let left = under.fold(vec![x], |left, own| without(&left, own));
        left.iter().map(|[from, to]| to - from).sum::<f64>()
    };
    let by = own.x[0] - piece.x[0];
    on.into_iter()
        .all(|(at, slope)| left(own.x, at + slope * by) <= left(piece.x, at) + 1.0)
}

/// Whether an end of a piece hangs in a header or a girder so near to this stretch that its hanger has no room.
fn is_hung_near(across: &[&Timber], piece: &Timber, y: Range) -> bool {
    let [low, high] = piece.y();
    across.iter().any(|other| {
        let [from, to] = other.y();
        overlap(other.x, piece.x)
            && ((to - low).abs() < EPS && low + CHEEK > y[0] + EPS
                || (from - high).abs() < EPS && high - CHEEK < y[1] - EPS)
    })
}

/// The pieces that a splice of this length joins, by their places in the list of all, and the middles of the joists where
/// a header or a girder ends at it, or so near that its hanger would lie on the splice.
pub(crate) fn spliced(runs: &[Run], holes: &[Hole], length: f64) -> (Vec<f64>, Vec<Spliced>) {
    let across: Vec<&Timber> = across(runs).collect();
    let (mut butted, mut splices) = (Vec::new(), Vec::new());
    let mut first = 0;
    for run in runs {
        let nexts = run.pieces.iter().skip(1);
        let joints = run.meetings.iter().zip(run.pieces.iter().zip(nexts));
        for (at, (meeting, (piece, next))) in joints.enumerate() {
            let y = [meeting.at - meeting.reach, meeting.at + meeting.reach];
            let is_beside = |hole: &Hole| {
                let ends = [hole.outer[0], hole.y[0], hole.y[1], hole.outer[1]];
                let is_touched = (hole.headers[0] - piece.x[1]).abs() < EPS
                    || (hole.headers[1] - piece.x[0]).abs() < EPS;
                is_touched && ends.iter().any(|end| (y[0]..=y[1]).contains(end))
            };
            let around = [y[0] - FLANGE, y[1] + FLANGE];
            let is_taken = across.iter().any(|other| holds(other, piece, around))
                || is_hung_near(&across, piece, y)
                || is_hung_near(&across, next, y)
                || holes.iter().any(is_beside);
            if is_taken {
                if butted.last() != Some(&piece.middle) {
                    butted.push(piece.middle);
                }
            } else {
                splices.push(Spliced {
                    first: first + at,
                    second: first + at + 1,
                    length,
                });
            }
        }
        first += run.pieces.len();
    }
    butted.sort_by(f64::total_cmp);
    butted.dedup_by(|a, b| (*a - *b).abs() < EPS);
    (butted, splices)
}
