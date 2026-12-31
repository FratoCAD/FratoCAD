//! Short timbers between the joists ("Füllhölzer"): at their ends, over walls and in rows.

use crate::area::{Area, Bound, EPS, LEVEL, Range, covers, nexts, overlap, without};
use crate::division::Cells;
use crate::error::{FloorError, Result};
use crate::fringe::Fringe;
use crate::joists::{Layout, Timber};
use crate::output::Role;
use crate::plan::{Floor, MAX_PARTS};
use crate::sides::{Side, Sides};
use crate::walls::Wall;

/// No timber is put into a narrower gap.
pub(crate) const NARROWEST: f64 = 100.0;

/// One line of blocking.
struct Row {
    name: String,
    /// Ends the names of its timbers.
    end: &'static str,
    x: Range,
    y: Range,
    /// Half of the depth of the wall it stands on.
    half: Option<f64>,
}

impl Row {
    /// Where elements end in the middle of it, each gets a row of its own, on the wall under it.
    fn apart(self, cells: &Cells) -> Vec<Self> {
        let mut ends = cells.rows.iter().map(|row| row.at);
        let end = ends.find(|at| *at > self.y[0] + EPS && *at < self.y[1] - EPS);
        let Some(end) = end else { return vec![self] };
        let width = self.y[1] - self.y[0];
        let width = self.half.map_or(width, |half| width.min(half.max(10.0)));
        vec![
            Self {
                y: [end - width, end],
                name: self.name.clone(),
                ..self
            },
            Self {
                y: [end, end + width],
                end: "+1",
                ..self
            },
        ]
    }
}

/// Whether a joist lies along all of the row, if need be with the piece that goes on in its line.
fn is_along(joist: &Timber, near: &[&Timber], row: Range) -> bool {
    if covers(joist.y(), row) {
        return true;
    }
    let name = |timber: &Timber| timber.key.split('+').next().map(str::to_owned);
    let own = near
        .iter()
        .filter(|other| (other.x[0] - joist.x[0]).abs() < EPS && name(other) == name(joist));
    own.fold(vec![row], |left, other| without(&left, other.y()))
        .is_empty()
}

/// Adds the blocking that the rules want, beside the noggings along askew sides. Joists are still in one piece, but for
/// those whose pieces lie side by side.
pub(crate) fn block(
    floor: &Floor,
    fringes: &[Fringe],
    sides: &Sides,
    walls: &[Wall],
    cells: &Cells,
    layout: &mut Layout,
) -> Result<()> {
    let area = &sides.inner;
    let rows = rows(floor, area, &sides.all, walls).into_iter();
    for row in rows.flat_map(|row| row.apart(cells)) {
        let near: Vec<&Timber> = layout
            .timbers
            .iter()
            .filter(|timber| overlap(timber.y(), row.y))
            .collect();
        let mut joists: Vec<&Timber> = near.iter().copied().filter(|t| !t.is_across).collect();
        joists.sort_by(|a, b| a.x[0].total_cmp(&b.x[0]));
        let across: Vec<&Timber> = near.into_iter().filter(|t| t.is_across).collect();
        let mut blocks = Vec::new();
        for (left, right) in joists.iter().zip(joists.iter().skip(1)) {
            let gap = [left.x[1], right.x[0]];
            let middle = (gap[0] + gap[1]) / 2.0;
            let is_open = gap[1] - gap[0] >= NARROWEST
                && (row.x[0]..=row.x[1]).contains(&middle)
                && is_along(left, &joists, row.y)
                && is_along(right, &joists, row.y)
                && !across.iter().any(|timber| timber.hits(gap, row.y))
                && !layout
                    .holes
                    .iter()
                    .any(|hole| overlap(hole.x, gap) && overlap(hole.y, row.y))
                && area.span_with(gap, row.y).is_some()
                && !fringes
                    .iter()
                    .any(|fringe| fringe.is_askew && fringe.hits(gap, row.y));
            if is_open {
                blocks.push(Timber {
                    // Named by the joist on its left, whichever piece of it, so that it stays the same while others
                    // change.
                    key: format!(
                        "{}/block-{}{}",
                        row.name,
                        left.key
                            .split('+')
                            .next()
                            .unwrap_or_default()
                            .replace('/', "."),
                        row.end
                    ),
                    role: Role::Block,
                    x: gap,
                    low: Bound::at(row.y[0]),
                    high: Bound::at(row.y[1]),
                    middle,
                    joint: middle,
                    is_across: true,
                    opening: None,
                    drop: 0.0,
                });
            }
        }
        layout.timbers.extend(blocks);
        if layout.timbers.len() > MAX_PARTS {
            return Err(FloorError::TooManyParts);
        }
    }
    Ok(())
}

fn rows(floor: &Floor, area: &Area, sides: &[Side], walls: &[Wall]) -> Vec<Row> {
    let rules = floor.rules.blocking;
    let width = floor.block_width();
    // Sides that joists end at square: where they lie, how far they go, and whether the floor is above.
    let level: Vec<(u32, f64, Range, bool)> = nexts(&area.corners)
        .zip(sides)
        .filter(|((from, to), _)| (from.y - to.y).abs() < EPS)
        .map(|((from, to), side)| {
            let x = [from.x.min(to.x), from.x.max(to.x)];
            (side.number, from.y, x, to.x > from.x)
        })
        .collect();
    let mut rows = Vec::new();
    if rules.ends {
        rows.extend(level.iter().map(|(side, at, x, is_low)| Row {
            name: format!("s{side}"),
            end: "",
            half: None,
            x: *x,
            y: if *is_low {
                [*at, at + width]
            } else {
                [at - width, *at]
            },
        }));
    }
    if rules.walls {
        let across = walls.iter().filter(|w| w.runs_across() && !w.is_on_top);
        for wall in across {
            let [low, high] = wall.y();
            let (at, x) = ((low + high) / 2.0, wall.x());
            // Those at the ends of the joists are asked for by themselves.
            let is_outer = level.iter().any(|(_, side, along, _)| {
                (side - at).abs() <= wall.half + LEVEL && overlap(*along, x)
            });
            if !is_outer {
                rows.push(Row {
                    name: wall.id.to_string(),
                    end: "",
                    half: Some(wall.half),
                    x,
                    y: [at - width / 2.0, at + width / 2.0],
                });
            }
        }
    }
    if let Some(distance) = rules.rows {
        let fields = (area.size.y / distance - 1e-9).ceil().max(1.0);
        for row in 1..fields as u32 {
            let at = area.size.y * f64::from(row) / fields;
            rows.push(Row {
                name: format!("row{row}"),
                end: "",
                half: None,
                x: [0.0, area.size.x],
                y: [at - width / 2.0, at + width / 2.0],
            });
        }
    }
    rows
}
