//! Views in projection: a plan under an elevation has every stud of it on the same plumb line, and a side view beside it
//! every plate at the same height.

use frato_geom::{DVec2, DVec3};

use super::GAP;
use super::block::Block;
use super::input::Direction;
use crate::things::SheetView;

/// Directions and scales that differ by less than this are the same.
const SAME: f64 = 1e-9;

/// How far the second of two views of one scale lies off the plumb line and off the level line on which it shows the same
/// places as the first one, to the right and up. None where their directions have no such line in common.
pub fn off_line(one: &SheetView, other: &SheetView) -> [Option<f64>; 2] {
    if (one.scale - other.scale).abs() > 1e-6 {
        return [None; 2];
    }
    let between = other.origin - one.origin;
    let off = |a: DVec3, b: DVec3, from: f64, to: f64| {
        let is_shared = a.dot(b) > 1.0 - SAME;
        is_shared.then(|| to - from - between.dot(a) / one.scale)
    };
    [
        off(one.right, other.right, one.low.x, other.low.x),
        off(one.up, other.up, one.low.y, other.low.y),
    ]
}

/// Moves views in the lower rows sideways until they are in line with one above them, where there is room for that.
/// `places` has their corners row by row.
pub(super) fn line_up(rows: &[Vec<&Block<'_>>], places: &mut [DVec2], width: f64) {
    let blocks: Vec<(usize, &Block<'_>)> = rows
        .iter()
        .enumerate()
        .flat_map(|(row, blocks)| blocks.iter().map(move |block| (row, *block)))
        .collect();
    let is_flat = |block: &Block<'_>| block.frame.view.direction != Direction::Isometric;
    for (index, (row, block)) in blocks.iter().enumerate() {
        let picture = block.frame.picture;
        let above = blocks.iter().take(index).zip(places.iter());
        let above = above.filter(|((other, _), _)| other < row);
        let mut wanted = above.filter_map(|((_, other), at)| {
            let own = other.frame.picture;
            let is_alike = is_flat(block)
                && is_flat(other)
                && (other.scale - block.scale).abs() < 1e-6
                && own.viewer.right.dot(picture.viewer.right) > 1.0 - SAME;
            is_alike.then_some(at.x + (picture.low.x - own.low.x) / block.scale)
        });
        let Some(wanted) = wanted.next_back() else {
            continue;
        };
        // From the end of the view before it to the start of the next one.
        let beside = |other: Option<usize>| {
            let other = other?;
            let (number, own) = blocks.get(other)?;
            (number == row).then_some((*own, places.get(other)?.x))
        };
        let least =
            beside(index.checked_sub(1)).map_or(0.0, |(own, x)| x + own.size.x + own.after.x + GAP);
        let most = beside(index.checked_add(1)).map_or(width, |(own, x)| x - own.before.x - GAP);
        let has_room =
            wanted - block.before.x >= least && wanted + block.size.x + block.after.x <= most;
        if let Some(place) = places.get_mut(index).filter(|_| has_room) {
            place.x = wanted;
        }
    }
}
