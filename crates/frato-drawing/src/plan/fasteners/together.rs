//! Which fasteners come under one label.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use frato_geom::DVec2;

use super::signs::{Lots, Unit};

/// The axes of the timbers of a view on the paper, by [`PlanPart::id`](crate::PlanPart::id).
pub(super) type Axes = BTreeMap<u64, DVec2>;

/// A lot and what it covers across a timber.
type Span = (usize, f64, f64);

/// Equal ones that lie in a row on one timber.
struct Row {
    timber: u64,
    /// The lots in it.
    lots: Vec<usize>,
}

/// Joins what lies in a row on one timber, as long as it has the same in `alike`. The longest rows come first, so that of
/// boards on rafters those give the labels of which there are fewer. `room` is how far those of a row may lie from each
/// other across the timber.
pub(super) fn join_rows<K: Ord>(
    lots: &mut Lots,
    units: &[Unit<'_>],
    axes: &Axes,
    alike: impl Fn(usize) -> K,
    room: f64,
) {
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for at in 0..units.len() {
        members.entry(lots.first(at)).or_default().push(at);
    }
    let mut by_timber: BTreeMap<(u64, K), Vec<Span>> = BTreeMap::new();
    for (lot, all) in &members {
        let own = || all.iter().filter_map(|at| units.get(*at));
        let Some(first) = own().next() else { continue };
        let mut joins = first.joins.to_vec();
        joins.sort_unstable();
        joins.dedup();
        joins.retain(|timber| own().all(|unit| unit.joins.contains(timber)));
        for timber in joins {
            let Some(along) = axes.get(&timber) else {
                continue;
            };
            let across = along.perp();
            let ends = own().flat_map(|unit| &unit.ends).map(|end| end.dot(across));
            let (low, high) = ends.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            let own = by_timber.entry((timber, alike(*lot))).or_default();
            own.push((*lot, low, high));
        }
    }
    let mut rows: Vec<Row> = Vec::new();
    for ((timber, _), mut all) in by_timber {
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut end = f64::MIN;
        for (at, (lot, low, high)) in all.into_iter().enumerate() {
            if at == 0 || low > end + room {
                rows.push(Row {
                    timber,
                    lots: Vec::new(),
                });
                end = high;
            }
            end = end.max(high);
            if let Some(row) = rows.last_mut() {
                row.lots.push(lot);
            }
        }
    }
    // A row only gets shorter when others take from it, so its old length is the most that it can have.
    let mut waiting: BinaryHeap<(usize, Reverse<u64>, Reverse<usize>)> = BinaryHeap::new();
    for (number, row) in rows.iter().enumerate() {
        waiting.push((row.lots.len(), Reverse(row.timber), Reverse(number)));
    }
    let mut taken = vec![false; units.len()];
    while let Some((length, timber, number)) = waiting.pop() {
        if length < 2 {
            break;
        }
        let Some(row) = rows.get_mut(number.0) else {
            continue;
        };
        row.lots
            .retain(|lot| !taken.get(*lot).copied().unwrap_or(true));
        if row.lots.len() < length {
            waiting.push((row.lots.len(), timber, number));
            continue;
        }
        let first = row.lots.first().copied();
        for lot in &row.lots {
            if let Some(own) = taken.get_mut(*lot) {
                *own = true;
            }
            lots.join(first.unwrap_or(*lot), *lot);
        }
    }
}
