//! How much of each joist lies on its walls. One with too little of it has to hang, and that is said.

use frato_geom::DVec2;

use crate::area::{Bound, EPS, nexts, overlap};
use crate::error::Note;
use crate::joists::{Layout, Timber};
use crate::laying::Field;
use crate::sides::Sides;
use crate::walls::{Of, Wall};

/// With less than this on its wall, in whole millimetres, a joist needs a hanger.
const LEAST_BEARING: f64 = 40.0;
/// A wall further from the end of a joist than this is none that it ends at.
const NEAR: f64 = 200.0;
/// So much of a joist is looked at from its end, square to the wall there.
const END: f64 = 400.0;
/// Walls nearer to each other than this carry a joist at one place.
const APART: f64 = 300.0;

/// The joists with less than that on a wall that they end at. Those with no wall at their end, though one lies along a part
/// of the side they run to, only if they are not carried at two places further in: such a joist stands out on purpose.
pub(crate) fn short_bearings(sides: &Sides, layout: &Layout) -> Option<Note> {
    let across: Vec<&Timber> = layout.timbers.iter().filter(|t| t.is_across).collect();
    let walls: Vec<&Wall> = layout.walls.iter().filter(|w| !w.is_on_top).collect();
    let mut short: Vec<(f64, f64)> = Vec::new();
    let joists = layout.timbers.iter().enumerate();
    for (place, timber) in joists.filter(|(_, t)| !t.is_across) {
        let hangs = |is_low: bool| {
            let end = if is_low {
                timber.low.square
            } else {
                timber.high.square
            };
            across.iter().any(|other| {
                let [low, high] = other.y();
                let face = if is_low { high } else { low };
                overlap(other.x, timber.x) && (face - end).abs() < EPS
            })
        };
        let hung = [hangs(true), hangs(false)];
        let ends = [(true, hung[0]), (false, hung[1])];
        let ends = ends.into_iter().filter(|(_, hangs)| !hangs);
        // Two pieces with a splice over the whole wall lie on it as one.
        let ends = ends.filter(|(is_low, _)| !is_spliced(layout, place, *is_low, &walls));
        let ends = ends.filter_map(|(is_low, _)| {
            let (on, is_met) = on_walls(timber, is_low, &walls).unzip();
            if is_met == Some(true) {
                return on;
            }
            let mut own = nexts(&sides.inner.corners).zip(nexts(&sides.outer.corners));
            let is_missed = on.is_some()
                || own.any(|(side, (from, to))| {
                    let mut walls = walls.iter().filter(|wall| matches!(wall.id, Of::Wall(_)));
                    ends_at(timber, is_low, side) && walls.any(|w| w.is_beside(from, to, NEAR))
                });
            (is_missed && !is_carried(timber, hung, &walls)).then_some(0.0)
        });
        if let Some(least) = ends.reduce(f64::min)
            && too_short(least)
        {
            short.push((f64::midpoint(timber.x[0], timber.x[1]), least));
        }
    }
    short.sort_by(|a, b| a.0.total_cmp(&b.0));
    (!short.is_empty()).then_some(Note::ShortBearings(short))
}

/// Whether this end of the timber with this place in the list is spliced, and the lap covers the wall there.
fn is_spliced(layout: &Layout, place: usize, is_low: bool, walls: &[&Wall]) -> bool {
    let mut splices = layout.splices.iter();
    let own = splices.find(|own| place == if is_low { own.second } else { own.first });
    let Some((own, timber)) = own.zip(layout.timbers.get(place)) else {
        return false;
    };
    let [low, high] = timber.y();
    let end = if is_low { low } else { high };
    let width = timber.x[1] - timber.x[0];
    let mut on = walls.iter().filter_map(|wall| {
        let (at, half) = wall.crossing(timber.middle, width)?;
        ((at - end).abs() < EPS).then(|| half + wall.slope().abs() * width / 2.0)
    });
    on.any(|half| own.length / 2.0 > half - EPS)
}

/// Whether a joist lies on walls or girders, or hangs, at two places that are apart.
fn is_carried(timber: &Timber, hung: [bool; 2], walls: &[&Wall]) -> bool {
    let [low, high] = timber.y();
    let ends = [(low, hung[0]), (high, hung[1])];
    let ends = ends.into_iter().filter(|(_, hangs)| *hangs);
    let mut places: Vec<f64> = ends.map(|(at, _)| at).collect();
    for wall in walls.iter().filter(|wall| wall.is_in_line(timber.x)) {
        let under = match wall.crossing(timber.middle, timber.x[1] - timber.x[0]) {
            Some((at, half)) => [at - half, at + half],
            None if wall.runs_along() => wall.y(),
            None => continue,
        };
        if overlap(under, [low, high]) {
            // Where it lies on a wall that runs with it, it does so all along that.
            let middle = f64::midpoint(under[0], under[1]);
            let own = if wall.runs_along() {
                under
            } else {
                [middle; 2]
            };
            places.extend(own.map(|at| at.clamp(low, high)));
        }
    }
    let first = places.iter().copied().fold(f64::MAX, f64::min);
    let last = places.iter().copied().fold(f64::MIN, f64::max);
    last - first >= APART
}

/// Whether a joist runs to this side of the outline.
fn ends_at(timber: &Timber, is_low: bool, (from, to): (DVec2, DVec2)) -> bool {
    // The floor lies on its left.
    if (to.x > from.x) != is_low {
        return false;
    }
    let low = timber.x[0].max(from.x.min(to.x));
    let high = timber.x[1].min(from.x.max(to.x));
    let is_at = |x: f64| {
        let y = from.y + (to.y - from.y) * (x - from.x) / (to.x - from.x);
        let [start, end] = timber.y_at(x);
        (y - if is_low { start } else { end }).abs() < 1.0
    };
    high - low > EPS && (is_at(low) || is_at(high))
}

fn ends(timber: &Timber) -> (Vec<DVec2>, Vec<DVec2>) {
    let [left, right] = timber.x;
    let line = |bound: &Bound, nearer: fn(f64, f64) -> f64| {
        let parts = [Some(0.0), bound.corner(), Some(1.0)];
        let points = parts.into_iter().flatten().map(|part| {
            let x = left + (right - left) * part;
            DVec2::new(x, bound.at_part(part, nearer))
        });
        points.collect::<Vec<_>>()
    };
    (line(&timber.low, f64::max), line(&timber.high, f64::min))
}

/// How much of the joist lies on the walls at one end, along it and in the mean of its width, and whether one of them is in
/// its line and not only beside it; none without a wall there.
fn on_walls(timber: &Timber, is_low: bool, walls: &[&Wall]) -> Option<(f64, bool)> {
    let [left, right] = timber.x;
    let (mut low, mut high) = ends(timber);
    let end = if is_low { &low } else { &high };
    let middle = end.iter().sum::<DVec2>() / end.len().max(1) as f64;
    let near = walls.iter().filter(|wall| wall.is_near(middle, NEAR));
    let near: Vec<&&Wall> = near.collect();
    // It crosses one that is askew to it for longer.
    let is_met = near.iter().any(|wall| wall.is_in_line(timber.x));
    let slant = near.iter().map(|wall| wall.slant()).reduce(f64::max)?;
    let studs: Vec<Vec<DVec2>> = near.iter().map(|wall| wall.studs().to_vec()).collect();
    if is_low {
        for point in &mut high {
            point.y = point.y.min(timber.low.square + END * slant);
        }
    } else {
        for point in &mut low {
            point.y = point.y.max(timber.high.square - END * slant);
        }
    }
    high.reverse();
    low.append(&mut high);
    let on = Field::new(&[low]).within(&studs).area() / (right - left).max(EPS);
    Some((on, is_met))
}

fn too_short(on: f64) -> bool {
    on < LEAST_BEARING - 0.5
}

/// Does any joist have enough bearing here? Measure the same mean length
/// as at a wall, including the cuts on slanted ends.
pub(crate) fn carries(wall: &Wall, joists: &[Timber]) -> bool {
    let studs = [wall.studs().to_vec()];
    joists
        .iter()
        .filter(|t| !t.is_across && wall.is_in_line(t.x))
        .any(|timber| {
            let (mut low, high) = ends(timber);
            low.extend(high.into_iter().rev());
            let on =
                Field::new(&[low]).within(&studs).area() / (timber.x[1] - timber.x[0]).max(EPS);
            !too_short(on)
        })
}
