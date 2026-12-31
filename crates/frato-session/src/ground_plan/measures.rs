//! The chains of dimensions around the house and along its walls.

use std::collections::HashSet;

use frato_drawing::{Blank, InnerChain, Marks, PlanPart};
use frato_geom::{DVec2, DVec3};
use frato_wall::{Opening, Wall};

use super::{Lie, USEFUL_GROUND};
use crate::wall_lines::{CORNER, From, LEVEL, Run, Slab, across_rooms, is_open_to, outline};
use crate::wall_plan::{direction, inward};

/// From the face of a wall to the line with its openings, on the paper.
const BESIDE_WALL: f64 = 5.0;

/// So far to the side of a wall that runs up the sheet or to the right.
fn sideways(upright: bool, off: f64) -> DVec2 {
    if upright {
        DVec2::new(off, 0.0)
    } else {
        DVec2::new(0.0, off)
    }
}

/// The faces of the walls that stand square on the side of the house that one sees from there, along that side.
fn faces_at(from: From, slabs: &[Slab]) -> Vec<f64> {
    let upright = from.is_beside();
    // Along the side, and across it: how far the wall reaches towards the viewer and away.
    let along = |at: DVec2| if upright { at.y } else { at.x };
    let across = |slab: &Slab| {
        let (low, high) = if upright {
            (slab.low.x, slab.high.x)
        } else {
            (slab.low.y, slab.high.y)
        };
        match from {
            From::Below | From::Left => (low, high),
            From::Right | From::Above => (-high, -low),
        }
    };
    let meets = |own: &&Slab| {
        let ends = (along(own.low), along(own.high));
        let middle = f64::midpoint(ends.0, ends.1);
        let near = across(own).0;
        slabs.iter().any(|front| {
            let is_there =
                along(front.low) - CLADDING < ends.0 && ends.1 < along(front.high) + CLADDING;
            // Not `clamp`: a wall may be thinner than that.
            let at = middle
                .min(along(front.high) - 1.0)
                .max(along(front.low) + 1.0);
            front.is(upright)
                && is_there
                && near < across(front).1 + CLADDING
                && is_open_to(from, slabs, front.wall, at)
        })
    };
    let own = slabs.iter().filter(|slab| slab.is(!upright));
    let own = own.filter(meets);
    own.flat_map(|slab| [along(slab.low), along(slab.high)])
        .collect()
}

/// The dimension lines around and in the storey. For a permit the middle one outside gives the walls inside as well, and
/// a line across the rooms that says no more than those outside is left out.
pub(super) fn marks(
    walls: &[&Wall],
    slabs: &[Slab],
    openings: &[(&Opening, &Wall)],
    lie: Lie,
    busy: &[(DVec2, DVec2)],
    for_permit: bool,
) -> Marks {
    let jambs = |opening: &Opening, wall: &Wall| {
        let at = |along: f64| lie.flat(wall.start + direction(wall) * along);
        [at(opening.position), at(opening.position + opening.width)]
    };
    let along = |upright: bool, at: DVec2| if upright { at.y } else { at.x };
    let mut rows: [Vec<Vec<f64>>; 4] = Default::default();
    let mut row_keys: [Vec<String>; 4] = Default::default();
    let mut measured: HashSet<u32> = HashSet::new();
    let mut ends_outside: Vec<(bool, f64)> = Vec::new();
    let sides = rows.iter_mut().zip(&mut row_keys);
    for (from, (rows, keys)) in From::ALL.into_iter().zip(sides) {
        let steps = outline(from, slabs);
        ends_outside.extend(steps.iter().map(|at| (from.is_beside(), *at)));
        let mut first = steps.clone();
        for (opening, wall) in openings {
            let is_facing = slabs
                .iter()
                .any(|slab| slab.wall == wall.id.0 && slab.is(from.is_beside()));
            let ends = jambs(opening, wall).map(|at| along(from.is_beside(), at));
            let middle = f64::midpoint(ends[0], ends[1]);
            if is_facing && is_open_to(from, slabs, wall.id.0, middle) {
                first.extend(ends);
                measured.insert(opening.id.0);
            }
        }
        first.sort_by(f64::total_cmp);
        first.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        let whole = [steps.first(), steps.last()].into_iter().flatten();
        let whole: Vec<f64> = whole.copied().collect();
        let mut middle = steps.clone();
        if for_permit {
            middle.extend(faces_at(from, slabs));
            middle.sort_by(f64::total_cmp);
            middle.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        }
        // None says no more than the one farther out, and the whole size is the outermost.
        let has_openings = first != middle && first != whole;
        let has_steps = middle != whole;
        for (key, row, is_there) in [
            ("openings", first, has_openings),
            ("steps", middle, has_steps),
        ] {
            if is_there {
                keys.push(key.to_owned());
                rows.push(row);
            }
        }
        keys.push("whole".to_owned());
        rows.push(whole);
    }
    let mut inside = Vec::new();
    // The lines across the rooms keep off those along the walls and their values.
    let mut busy = busy.to_vec();
    for slab in slabs.iter().filter(|slab| slab.run != Run::Askew) {
        let upright = slab.is(true);
        let own: Vec<&(&Opening, &Wall)> = openings
            .iter()
            .filter(|(opening, wall)| wall.id.0 == slab.wall && !measured.contains(&opening.id.0))
            .collect();
        let Some(wall) = walls.iter().find(|wall| wall.id.0 == slab.wall) else {
            continue;
        };
        if own.is_empty() && !ends_free(slab, slabs, &ends_outside) {
            continue;
        }
        // On the side of the body of the wall, away from which the doors swing.
        let out = lie.flat(inward(wall));
        let (at, off, near) = if upright && out.x > 0.0 {
            (slab.high.x, BESIDE_WALL, slab.high.x + 50.0)
        } else if upright {
            (slab.low.x, -BESIDE_WALL, slab.low.x - 50.0)
        } else if out.y > 0.0 {
            (slab.high.y, BESIDE_WALL, slab.high.y + 50.0)
        } else {
            (slab.low.y, -BESIDE_WALL, slab.low.y - 50.0)
        };
        let ends = (along(upright, slab.low), along(upright, slab.high));
        // At a corner whose layers belong to the other wall the side goes on to the outer face of that wall.
        let face = at;
        let ends = slabs.iter().fold(ends, |ends, other| {
            let own = |at: DVec2| (along(upright, at), along(!upright, at));
            let ((from, near), (to, far)) = (own(other.low), own(other.high));
            let is_flush = if off > 0.0 { far } else { near };
            if other.run == Run::Askew
                || (is_flush - face).abs() > LEVEL
                || to - from > CORNER * 2.0
            {
                return ends;
            }
            let first = from < ends.0 && ends.0 - from < CORNER && to > ends.0 - 1.0;
            let last = to > ends.1 && to - ends.1 < CORNER && from < ends.1 + 1.0;
            (
                if first { from } else { ends.0 },
                if last { to } else { ends.1 },
            )
        });
        let mut places = vec![ends.0, ends.1];
        // Where the line meets the others.
        let (start, way) = if upright {
            (DVec2::new(near, 0.0), DVec2::Y)
        } else {
            (DVec2::new(0.0, near), DVec2::X)
        };
        let met = slabs.iter().filter(|other| !other.is(upright));
        let met: Vec<(f64, f64)> = met
            .filter_map(|other| other.stretch_of(start, way))
            .collect();
        let faces = met.iter().flat_map(|(enters, leaves)| [*enters, *leaves]);
        places.extend(faces.filter(|at| ends.0 < *at && *at < ends.1));
        for (opening, wall) in own {
            places.extend(jambs(opening, wall).map(|at| along(upright, at)));
        }
        places.sort_by(f64::total_cmp);
        // Where the wall reaches into another one, that thickness is measured across the rooms.
        let is_within = |a: f64, b: f64| {
            let at = f64::midpoint(a, b);
            met.iter()
                .any(|(enters, leaves)| *enters < at && at < *leaves)
        };
        while matches!(places.as_slice(), [a, b, _, ..] if is_within(*a, *b)) {
            places.remove(0);
        }
        while matches!(places.as_slice(), [.., _, a, b] if is_within(*a, *b)) {
            places.pop();
        }
        let reach = sideways(upright, off.signum() * 2.0 * BESIDE_WALL * USEFUL_GROUND);
        busy.push((
            slab.low.min(slab.low + reach),
            slab.high.max(slab.high + reach),
        ));
        inside.push(InnerChain {
            key: format!("wall-{}", slab.wall),
            upright,
            at,
            off,
            places,
            lengths: Vec::new(),
        });
    }
    let mut across = across_rooms(slabs, &busy);
    if for_permit {
        across.retain(|chain| {
            let mut sides = From::ALL.into_iter().zip(&rows);
            let is_given = |rows: &[Vec<f64>]| {
                let mut places = chain.places.iter();
                places.all(|at| rows.iter().flatten().any(|own| (own - at).abs() < 0.5))
            };
            !sides.any(|(from, rows)| from.is_beside() == chain.upright && is_given(rows))
        });
    }
    inside.extend(across);
    Marks {
        rows,
        row_keys,
        inside,
        ..Marks::default()
    }
}

/// So far the cladding of one wall may stand off another one at a corner, in mm.
const CLADDING: f64 = 100.0;

/// Whether a wall ends in a room or in the open, where no other wall meets it, at a place that no dimension line outside
/// gives.
fn ends_free(slab: &Slab, slabs: &[Slab], outside: &[(bool, f64)]) -> bool {
    let upright = slab.is(true);
    let size = slab.high - slab.low;
    // The last piece of the wall at each end, as long as the wall is thick.
    let ends = if upright {
        let piece = DVec2::new(size.x, size.x.min(size.y));
        [
            (slab.low.y, slab.low, slab.low + piece),
            (slab.high.y, slab.high - piece, slab.high),
        ]
    } else {
        let piece = DVec2::new(size.y.min(size.x), size.y);
        [
            (slab.low.x, slab.low, slab.low + piece),
            (slab.high.x, slab.high - piece, slab.high),
        ]
    };
    ends.into_iter().any(|(end, low, high)| {
        let mut others = slabs.iter().filter(|other| other.wall != slab.wall);
        let mut given = outside.iter();
        let is_met = others.any(|other| {
            (other.low - CLADDING).cmplt(high).all() && low.cmplt(other.high + CLADDING).all()
        });
        !is_met && !given.any(|(side, at)| *side == upright && (at - end).abs() < 1.0)
    })
}

/// The axis and the width of a level timber.
pub(super) fn lying(part: &PlanPart) -> Option<(DVec2, DVec2, f64)> {
    if part.frame.x().z.abs() > 0.1 || !matches!(part.blank, Blank::Rect { .. }) {
        return None;
    }
    let size = part.blank.bounds().size();
    let across = DVec3::Z.cross(part.frame.x()).normalize_or_zero();
    let wide = |axis: DVec3, size: f64| (axis.dot(across) * size).abs();
    let width = wide(part.frame.y(), size.y) + wide(part.frame.z(), size.z);
    let end = |x: f64| {
        let at = DVec3::new(x, size.y / 2.0, size.z / 2.0);
        part.frame.point_to_world(at).truncate()
    };
    Some((end(0.0), end(size.x), width))
}
