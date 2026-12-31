//! Sheet layers: rows, vertical joints on studs, openings cut out.

use std::collections::BTreeMap;

use frato_geom::{Areas, DVec2, DVec3, Frame, Region};

use crate::builder::{LayerCtx, MAX_MEMBERS_PER_WALL, MIN_PIECE, Op};
use crate::edge::{Edge, Foot, Piece};
use crate::error::{Result, WallError};
use crate::model::{LayerRole, LengthBy, PanelRules, StartEdge};
use crate::output::Panel;
use crate::place::{EPS, WallGeo, grid_lines};
use crate::segment::Segment;

pub(crate) struct PanelInput<'a> {
    pub ctx: &'a LayerCtx<'a>,
    pub rules: &'a PanelRules,
    pub ops: &'a [Op],
    /// Where a vertical joint may lie. `None`: anywhere.
    pub supports: Option<&'a [f64]>,
}

/// What is left of a sheet above, below or beside an opening breaks off if it is narrower.
const LEAST_BRIDGE: f64 = 50.0;

/// The lengths of sheets that every dealer has.
const USUAL_LENGTHS: [f64; 3] = [2500.0, 2800.0, 3000.0];
/// A lower piece at the foot or the head of a wall whose sheets do not cover it nobody cuts and puts up.
const LOWEST_PIECE: f64 = 400.0;

/// The rules for the rows of a layer: where the wall says how long the sheets are, the shortest that covers the
/// layer. If none does, they are as long as ever, without low pieces unless the edge slopes.
fn fitted(c: &LayerCtx, rules: &PanelRules) -> PanelRules {
    let mut out = rules.clone();
    if rules.length_by != LengthBy::Wall || !rules.standing {
        return out;
    }
    let top = c.edge.highest();
    let material = c.wall.layers.get(c.layer).map(|layer| &layer.material);
    let own = material.and_then(|name| rules.lengths.get(name.trim()));
    let lengths = own.map_or(&USUAL_LENGTHS[..], Vec::as_slice);
    let covering = lengths.iter().filter(|length| **length >= top - c.h0 - EPS);
    if let Some(length) = covering.copied().reduce(f64::min) {
        out.sheet_length = length;
        return out;
    }
    if !lengths.contains(&rules.sheet_length) {
        let longest = lengths.iter().copied().reduce(f64::max);
        out.sheet_length = longest.unwrap_or(rules.sheet_length);
    }
    if c.foot.is_level() && top - c.edge.lowest((c.u0, c.u1)) < EPS {
        out.smallest_strip = rules.smallest_strip.max(LOWEST_PIECE);
    }
    out
}

fn sheet_sizes(rules: &PanelRules) -> (f64, f64) {
    if rules.standing {
        (rules.sheet_width, rules.sheet_length)
    } else {
        (rules.sheet_length, rules.sheet_width)
    }
}

/// Where rows of sheets start and end between `h0` and `h1`, with both of these.
pub fn row_boundaries(h0: f64, h1: f64, rules: &PanelRules) -> Vec<f64> {
    let (_, row_height) = sheet_sizes(rules);
    let mut ys = vec![h0];
    let mut y = h0 + row_height;
    while y < h1 - EPS && ys.len() < 10_000 {
        ys.push(y);
        y += row_height;
    }
    ys.push(h1);
    let tail = match ys.as_slice() {
        [.., a, b, c] => Some((*a, *b, *c)),
        _ => None,
    };
    if let Some((a, b, c)) = tail
        && c - b < rules.smallest_strip - EPS
        && c - rules.smallest_strip - a >= rules.smallest_strip - EPS
    {
        let len = ys.len();
        if let Some(slot) = ys.get_mut(len - 2) {
            *slot = c - rules.smallest_strip;
        }
    }
    ys
}

/// Whether what a sheet shows between two places over `bottom` is a strip: narrower or lower than `least`.
fn is_strip(edge: &Edge, across: (f64, f64), (bottom, top): (f64, f64), least: f64) -> bool {
    let height = edge.highest_over(across).min(top) - bottom;
    across.1 - across.0 < least - EPS || height < least.min(top - bottom) - EPS
}

/// The rows of a layer as far as they can be: where a joint would leave only a strip of the sheet above
/// or below an opening, it moves down until none is left or it is wide enough. So it does where only a tip of
/// the sheets would stand over it, as beside the purlin in a ridge.
fn rows(c: &LayerCtx, rules: &PanelRules, ops: &[Op]) -> Vec<f64> {
    let (bottom, top) = (c.h0, c.edge.highest());
    let tip = rules.smallest_strip;
    let rules = &fitted(c, rules);
    let usual = row_boundaries(bottom, top, rules);
    let (_, row_height) = sheet_sizes(rules);
    let least = rules.smallest_strip.max(EPS);
    let role = c.wall.layers.get(c.layer).map(|layer| layer.role);
    let leaves_tip = |y: f64| {
        let mut over = c.edge.stretches_above(y).into_iter();
        role == Some(LayerRole::Panel)
            && over.any(|across| is_strip(&c.edge, across, (y, f64::INFINITY), tip))
    };
    let lower = |y: f64| {
        let mut lower = ops.iter().filter_map(|op| {
            if y > op.zt + EPS && y < op.zt + LEAST_BRIDGE - EPS {
                Some(op.zt)
            } else if y < op.zb - EPS && y > op.zb - LEAST_BRIDGE + EPS {
                Some(op.zb - LEAST_BRIDGE)
            } else {
                None
            }
        });
        lower.next()
    };
    let mut joints = usual.iter().copied().skip(1);
    let mut ys = vec![bottom];
    let mut from = bottom;
    while ys.len() < 10_000 {
        let reach = from + row_height;
        let mut next = joints.next().unwrap_or(top).min(reach);
        if next >= top - EPS {
            break;
        }
        // Rows that end lower may need one more at the top.
        if top - next < least - EPS && top - least >= from + least {
            next = top - least;
        }
        let mut moved = next;
        while let Some(y) = lower(moved) {
            moved = y;
        }
        let mut deeper = moved;
        while deeper >= from + least && (leaves_tip(deeper) || lower(deeper).is_some()) {
            deeper = lower(deeper).unwrap_or((deeper - 1.0).floor());
        }
        if deeper >= from + least {
            moved = deeper;
        }
        from = if moved >= from + least { moved } else { next };
        ys.push(from);
    }
    ys.push(top);
    ys
}

/// Heights of the joints between rows.
pub(crate) fn joint_heights(c: &LayerCtx, rules: &PanelRules, ops: &[Op]) -> Vec<f64> {
    let ys = rows(c, rules, ops);
    let count = ys.len();
    ys.into_iter()
        .skip(1)
        .take(count.saturating_sub(2))
        .collect()
}

/// The joints of one row of sheets between `u0` and `u1`, ascending. The grid lies in a layer that is
/// `length` long and is moved by `shift`. With `supports`, the ascending lines where a joint may lie, a
/// joint goes to the last of them that the sheet reaches. Where the grid does not fit to them, the row does not
/// return to it with a short sheet.
pub fn row_joints(
    rules: &PanelRules,
    length: f64,
    (u0, u1): (f64, f64),
    shift: f64,
    supports: Option<&[f64]>,
) -> Vec<f64> {
    let (width, _) = sheet_sizes(rules);
    // Without a least width a joint would come to lie on the one before it, again and again.
    let min = rules.smallest_strip.max(MIN_PIECE);
    let nominal: Vec<f64> = grid_lines(
        rules.start_edge,
        length,
        width,
        shift,
        u0 - width,
        u1 + width,
    )
    .into_iter()
    .map(|(_, x)| x)
    .collect();
    let snap = |x: f64| -> f64 {
        supports
            .and_then(|axes| axes.iter().rev().find(|&&a| a <= x + EPS).copied())
            .unwrap_or(x)
    };
    let mut joints: Vec<f64> = Vec::new();
    let is_support = |x: f64| supports.is_none_or(|axes| axes.iter().any(|a| (a - x).abs() <= EPS));
    let mut previous = u0;
    let mut given_up = f64::NEG_INFINITY;
    let mut guard = 0;
    while u1 - previous > width + EPS && guard < 10_000 {
        guard += 1;
        let mut next = None;
        for &joint in nominal
            .iter()
            .filter(|&&j| j > previous.max(given_up) + EPS)
        {
            let snapped = snap(joint.min(previous + width));
            // Where no support comes before it, one after it may do.
            let mut later = supports.into_iter().flatten().copied();
            let later = later.find(|a| *a > snapped);
            let snapped = match later {
                Some(later) if !is_support(snapped) && later <= previous + width + EPS => later,
                _ => snapped,
            };
            if snapped > previous + min - EPS {
                next = Some(snapped);
                if joint > previous + width + EPS && !is_support(joint) {
                    given_up = joint;
                }
                break;
            }
            // The support before the first joint may be the end of the row itself. Without that joint the row
            // would have those of the row before: it goes to the next support.
            let mut later = supports.into_iter().flatten().copied();
            let later = later.find(|a| *a >= joint - EPS);
            next = later.filter(|a| {
                let sheet = *a - previous;
                joints.is_empty() && sheet > min - EPS && sheet <= width + EPS
            });
            if next.is_some() || joint > previous + width {
                break;
            }
        }
        let joint = next.unwrap_or(previous + width);
        joints.push(joint);
        previous = joint;
    }
    if u1 - previous < min - EPS
        && let Some(last) = joints.pop()
    {
        let before = joints.last().copied().unwrap_or(u0);
        let target = snap(u1 - min);
        joints.push(if target > before + min - EPS {
            target
        } else {
            last
        });
    }
    joints
}

/// What of a row can be seen under the upper edge, and where its joints may lie.
struct Row<'a> {
    edge: &'a Edge,
    /// Its lower and its upper end.
    heights: (f64, f64),
    /// From left to right; a purlin in the wall may lie between two of them.
    stretches: &'a [(f64, f64)],
    supports: Option<&'a [f64]>,
    /// The joints of the row under it.
    under: &'a [f64],
}

/// The columns of a row between its joints, with their numbers, as far as they can be seen. Where a joint leaves only a
/// strip of a sheet at the end of a stretch, the sheet beside it covers that too, if it is wide enough. If not,
/// the joint goes to the next place where both sheets are.
fn columns(input: &PanelInput, xs: &[f64], row: &Row) -> Vec<(usize, f64, f64)> {
    let (width, _) = sheet_sizes(input.rules);
    let least = input.rules.smallest_strip;
    let is_strip = |from: f64, to: f64| is_strip(row.edge, (from, to), row.heights, least);
    let mut xs = xs.to_vec();
    for index in 1..xs.len().saturating_sub(1) {
        let around = (xs.get(index - 1), xs.get(index), xs.get(index + 1));
        let (Some(&before), Some(&joint), Some(&after)) = around else {
            continue;
        };
        let holds = |(from, to): &(f64, f64)| *from + EPS < joint && joint < *to - EPS;
        let Some(at) = row.stretches.iter().position(holds) else {
            continue;
        };
        let Some(&(from, to)) = row.stretches.get(at) else {
            continue;
        };
        let (left, right) = (before.max(from), after.min(to));
        let at_start = before < from + EPS && is_strip(left, joint);
        let at_end = after > to - EPS && is_strip(joint, right);
        if !at_start && !at_end {
            continue;
        }
        if right - left <= width + EPS {
            // Without another stretch in it the sheet is the only one there.
            let last = at.checked_sub(1).and_then(|n| row.stretches.get(n));
            let next = row.stretches.get(at + 1);
            let place = if at_start {
                last.map_or(before, |last| if last.1 > before { from } else { before })
            } else {
                next.map_or(after, |next| if next.0 < after { to } else { after })
            };
            if let Some(slot) = xs.get_mut(index) {
                *slot = place;
            }
            continue;
        }
        let fits = |place: f64| {
            place - left <= width + EPS
                && right - place <= width + EPS
                && !is_strip(left, place)
                && !is_strip(place, right)
        };
        let steps = (0..100).map(|step| least + f64::from(step) * 25.0);
        let anywhere: Vec<f64> = steps.flat_map(|more| [left + more, right - more]).collect();
        let places = row.supports.unwrap_or(&anywhere);
        let is_free = |place: &f64| !row.under.iter().any(|under| (under - place).abs() < EPS);
        let good = |places: &[f64]| -> Vec<f64> {
            let good = places.iter().copied().filter(|place| fits(*place));
            good.collect()
        };
        let nearest = |a: &f64, b: &f64| (a - joint).abs().total_cmp(&(b - joint).abs());
        let mut found = good(places);
        if found.is_empty() {
            // So low under a flat roof that no stud stands there.
            found = good(&anywhere);
        }
        let place = found.iter().copied().filter(is_free).min_by(nearest);
        if let Some(place) = place.or_else(|| found.iter().copied().min_by(nearest))
            && let Some(slot) = xs.get_mut(index)
        {
            *slot = place;
        }
    }
    let nexts = xs.iter().skip(1);
    let all = xs.iter().zip(nexts).enumerate();
    all.map(|(number, (x0, x1))| (number, *x0, *x1))
        .filter(|(_, x0, x1)| {
            let mut seen = row.stretches.iter();
            seen.any(|(from, to)| x1.min(*to) - x0.max(*from) > 0.0)
        })
        .collect()
}

/// Where the sheets of an element begin: at its joint, so that the first one is whole.
fn beginning(edge: StartEdge, segment: &Segment) -> StartEdge {
    match (edge, &segment.start, &segment.end) {
        (StartEdge::WallStart, Some(joint), _) | (StartEdge::WallEnd, _, Some(joint)) => {
            StartEdge::Grid(joint.at)
        }
        _ => edge,
    }
}

pub(crate) fn panel_layer(input: &PanelInput) -> Result<Vec<Panel>> {
    let c = input.ctx;
    let grid = PanelRules {
        start_edge: beginning(input.rules.start_edge, c.segment),
        ..input.rules.clone()
    };
    let ys = rows(c, input.rules, input.ops);
    let mut out = Vec::new();
    let mut under: Vec<f64> = Vec::new();
    for (row, rows) in ys.windows(2).enumerate() {
        let (Some(&y0), Some(&y1)) = (rows.first(), rows.get(1)) else {
            continue;
        };
        let Some(seen) = c.edge.above(&Foot::level(y0)) else {
            continue;
        };
        // Of a wall on a slope only what lies above that.
        let slope = (!c.foot.is_level()).then_some(c.foot);
        let mut across = (seen.start(), seen.end());
        if let Some(place) = slope.map(|foot| foot.place_at(y1)) {
            if c.foot.at(across.0) > y1 {
                across.0 = across.0.max(place);
            }
            if c.foot.at(across.1) > y1 {
                across.1 = across.1.min(place);
            }
        }
        let shift = if row % 2 == 1 {
            input.rules.row_offset
        } else {
            0.0
        };
        // A joint close beside an opening would leave only a strip there.
        let beside = |axis: f64| {
            input.ops.iter().any(|op| {
                let near = |a: f64, b: f64| b - a > EPS && b - a < LEAST_BRIDGE - EPS;
                op.zb < y1 - EPS && op.zt > y0 + EPS && (near(axis, op.x0) || near(op.x1, axis))
            })
        };
        let supports: Option<Vec<f64>> = input.supports.map(|axes| {
            let good = axes.iter().filter(|axis| !beside(**axis));
            good.copied().collect()
        });
        let mut xs = vec![c.u0];
        let ends = (c.u0, c.u1);
        xs.extend(row_joints(
            &grid,
            c.geo.length,
            ends,
            shift,
            supports.as_deref(),
        ));
        xs.push(c.u1);
        let stretches = c.edge.stretches_above(y0).into_iter();
        let stretches = stretches.map(|(from, to)| (from.max(across.0), to.min(across.1)));
        let stretches: Vec<_> = stretches.filter(|(from, to)| to > from).collect();
        let shown = columns(
            input,
            &xs,
            &Row {
                edge: &c.edge,
                heights: (y0, y1),
                stretches: &stretches,
                supports: supports.as_deref(),
                under: &under,
            },
        );
        under = shown.iter().map(|(_, x0, _)| *x0).collect();
        for (column, x0, x1) in shown {
            let holes: Vec<[f64; 4]> = input
                .ops
                .iter()
                .filter_map(|op| clip(op, x0, x1, y0, y1))
                .collect();
            let edge = c.edge.seen_from(x0, y0);
            let foot = slope.filter(|foot| foot.highest((x0, x1)) > y0);
            let foot_here = foot.map(|foot| foot.seen_from(x0, y0));
            let mut regions = cell_regions(x1 - x0, y1 - y0, &holes, (&edge, foot_here))?;
            interrupt(&mut regions, c, DVec2::new(x0, y0))?;
            if foot.is_some() || c.edge.lowest((x0, x1)) < y1 {
                // Tips and slivers that nobody could cut or fix.
                regions.retain(|region| {
                    let (low, high) = bounds(region);
                    (high - low).min_element() >= MIN_PIECE
                });
            }
            let several = regions.len() > 1;
            if out.len() + regions.len() > MAX_MEMBERS_PER_WALL {
                return Err(WallError::TooManyParts {
                    wall: c.wall.id,
                    limit: MAX_MEMBERS_PER_WALL,
                });
            }
            for (piece, outline) in regions.into_iter().enumerate() {
                let (low, high) = bounds(&outline);
                let suffix = if several {
                    format!("-{piece}")
                } else {
                    String::new()
                };
                out.push(Panel {
                    head: Vec::new(),
                    key: c.key(&format!("sheet-r{row}c{column}{suffix}")),
                    wall: c.wall.id,
                    layer: c.layer,
                    frame: panel_frame(c.geo, x0, y0, c.ta, c.tb)?,
                    outline,
                    thickness: c.tb - c.ta,
                    bevels: Vec::new(),
                    in_gable: c.in_gable,
                    segment: Some(c.segment.index),
                    material: c
                        .wall
                        .layers
                        .get(c.layer)
                        .map(|layer| layer.material.clone())
                        .unwrap_or_default(),
                    name: String::new(),
                    wall_min: DVec3::new(x0 + low.x, c.ta, y0 + low.y),
                    wall_max: DVec3::new(x0 + high.x, c.tb, y0 + high.y),
                });
            }
        }
    }
    Ok(out)
}

/// The room of a layer between its edges and the openings, as if one sheet filled it. Timbers in it are not taken away.
pub(crate) fn filling(c: &LayerCtx, material: &str, ops: &[Op]) -> Result<Vec<Panel>> {
    let (x0, x1, y0, y1) = (c.u0, c.u1, c.h0, c.edge.highest());
    let holes = ops.iter().filter_map(|op| clip(op, x0, x1, y0, y1));
    let holes: Vec<[f64; 4]> = holes.collect();
    let foot = (!c.foot.is_level()).then(|| c.foot.seen_from(x0, y0));
    let edge = c.edge.seen_from(x0, y0);
    let mut regions = cell_regions(x1 - x0, y1 - y0, &holes, (&edge, foot))?;
    interrupt(&mut regions, c, DVec2::new(x0, y0))?;
    let sheets = regions.into_iter().enumerate().map(|(piece, outline)| {
        let (low, high) = bounds(&outline);
        Ok(Panel {
            head: Vec::new(),
            key: c.key(&format!("filling-{piece}")),
            wall: c.wall.id,
            layer: c.layer,
            frame: panel_frame(c.geo, x0, y0, c.ta, c.tb)?,
            outline,
            thickness: c.tb - c.ta,
            bevels: Vec::new(),
            in_gable: c.in_gable,
            segment: Some(c.segment.index),
            material: material.to_owned(),
            name: String::new(),
            wall_min: DVec3::new(x0 + low.x, c.ta, y0 + low.y),
            wall_max: DVec3::new(x0 + high.x, c.tb, y0 + high.y),
        })
    });
    sheets.collect()
}

/// Keep the same outline calculation for finishes, insulation and stock sheets.
fn interrupt(regions: &mut Vec<Region>, ctx: &LayerCtx, origin: DVec2) -> Result<()> {
    if ctx.contacts.is_empty() {
        return Ok(());
    }
    let in_wall = |ring: &[DVec2]| ring.iter().map(|p| *p + origin).collect::<Vec<_>>();
    for region in std::mem::take(regions) {
        let outer = Areas::of([in_wall(region.outer()).as_slice()]);
        let holes: Vec<_> = region.holes().iter().map(|ring| in_wall(ring)).collect();
        let own = outer.without(&Areas::of(holes.iter().map(Vec::as_slice)));
        if own.within(&ctx.contacts).is_empty() {
            regions.push(region);
            continue;
        }
        for piece in own.without(&ctx.contacts).pieces() {
            let mut rings = piece
                .rings()
                .into_iter()
                .map(|ring| ring.into_iter().map(|p| p - origin).collect());
            if let Some(first) = rings.next() {
                regions.push(Region::new(first, rings.collect())?);
            }
        }
    }
    Ok(())
}

/// The box around a sheet.
fn bounds(outline: &Region) -> (DVec2, DVec2) {
    let corners = outline.outer().iter();
    corners.fold(
        (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
        |(low, high), corner| (low.min(*corner), high.max(*corner)),
    )
}

/// The opening clipped to the cell and moved to the cell's own coordinates.
fn clip(op: &Op, x0: f64, x1: f64, y0: f64, y1: f64) -> Option<[f64; 4]> {
    let (a, z) = (op.x0.max(x0), op.x1.min(x1));
    let (b, t) = (op.zb.max(y0), op.zt.min(y1));
    (z - a > EPS && t - b > EPS).then_some([a - x0, b - y0, z - x0, t - y0])
}

/// The frame of a sheet with its lower start corner at `(u, h)`. The thickness grows along the
/// frame's Z axis, so the origin lies on the face from which the layer's depth range is reached.
fn panel_frame(geo: &WallGeo, u: f64, h: f64, ta: f64, tb: f64) -> Result<Frame> {
    let z = geo.d.cross(DVec3::Z);
    let t = if z.dot(geo.b) > 0.0 { ta } else { tb };
    Ok(Frame::new(geo.world(DVec3::new(u, t, h)), geo.d, DVec3::Z)?)
}

/// Values closer than this are one, in millimetres.
const SAME: f64 = 1e-6;

fn sorted(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() < SAME);
    values
}

/// Where a value stands in a sorted list that holds it.
fn place(values: &[f64], value: f64) -> usize {
    let found = values.iter().position(|other| *other > value - SAME);
    found.unwrap_or(values.len().saturating_sub(1))
}

/// Solid from a bottom to a top that may both slope from its left to its right end.
#[derive(Clone, Copy)]
struct Solid {
    bottom: Side,
    top: Side,
}

/// The heights of one side of a solid at its left and its right end.
#[derive(Clone, Copy)]
struct Side {
    left: f64,
    right: f64,
}

impl Side {
    fn map(self, height: impl Fn(f64) -> f64) -> Self {
        Self {
            left: height(self.left),
            right: height(self.right),
        }
    }

    fn middle(self) -> f64 {
        (self.left + self.right) / 2.0
    }
}

/// The solid parts of a column from bottom to top: above the foot, under the edge, and without the holes.
/// Nothing begins or ends within the column.
fn solids(
    (x0, x1): (f64, f64),
    h: f64,
    holes: &[[f64; 4]],
    (edge, foot): (&[Piece], Option<Foot>),
) -> Vec<Solid> {
    let middle = (x0 + x1) / 2.0;
    let over = edge.iter().find(|p| p.from.x < middle && middle < p.to.x);
    let under = over.filter(|piece| piece.at(middle) < h);
    let side = |height: &dyn Fn(f64) -> f64| Side {
        left: height(x0).clamp(0.0, h),
        right: height(x1).clamp(0.0, h),
    };
    let mut out = vec![Solid {
        bottom: side(&|x| foot.map_or(0.0, |foot| foot.at(x))),
        top: side(&|x| under.map_or(h, |piece| piece.at(x))),
    }];
    for [a, bottom, z, top] in holes {
        if middle < *a || middle > *z {
            continue;
        }
        let parts = out.into_iter().flat_map(|solid| {
            let below = Solid {
                top: solid.top.map(|height| height.min(*bottom)),
                ..solid
            };
            let above = Solid {
                bottom: solid.bottom.map(|height| height.max(*top)),
                ..solid
            };
            [
                (*bottom > solid.bottom.middle()).then_some(below),
                (*top < solid.top.middle()).then_some(above),
            ]
        });
        out = parts.flatten().collect();
    }
    out.retain(|solid| solid.top.middle() - solid.bottom.middle() > SAME / 2.0);
    out
}

/// A `w` by `h` rectangle with rectangular holes cut out, as far as it lies under the upper edge of the
/// layer and above a lower one that slopes. Holes that touch the border make a notch and may cut it into
/// several pieces, so the answer is a list.
fn cell_regions(
    w: f64,
    h: f64,
    holes: &[[f64; 4]],
    (edge, foot): (&[Piece], Option<Foot>),
) -> Result<Vec<Region>> {
    let edge: Vec<Piece> = edge
        .iter()
        .filter(|piece| piece.from.x < w && piece.to.x > 0.0)
        .filter(|piece| piece.from.y.min(piece.to.y) < h)
        .copied()
        .collect();
    if holes.is_empty() && edge.is_empty() && foot.is_none() {
        return Ok(vec![Region::rectangle(w, h)?]);
    }
    // Upright lines at every place where something begins, ends or passes something else.
    let mut xs = vec![0.0, w];
    let mut levels = vec![0.0, h];
    for hole in holes {
        xs.extend([hole[0], hole[2]]);
        levels.extend([hole[1], hole[3]]);
    }
    for piece in &edge {
        xs.extend([piece.from.x, piece.to.x]);
        if !piece.is_level() {
            let crossings = levels
                .iter()
                .map(|level| piece.from.x + (level - piece.from.y) / piece.slope());
            xs.extend(crossings.filter(|x| (piece.from.x..=piece.to.x).contains(x)));
        }
    }
    if let Some(foot) = foot {
        // Where it meets the upper edge that ends anyway.
        xs.extend(levels.iter().map(|level| foot.place_at(*level)));
    }
    xs.retain(|x| (0.0..=w).contains(x));
    let xs = sorted(xs);
    let columns: Vec<Vec<Solid>> = xs
        .iter()
        .zip(xs.iter().skip(1))
        .map(|(x0, x1)| solids((*x0, *x1), h, holes, (&edge, foot)))
        .collect();
    // What is solid on both sides of each upright line, and the heights that matter there.
    let on_left = |i: usize| {
        i.checked_sub(1)
            .and_then(|i| columns.get(i))
            .into_iter()
            .flatten()
    };
    let on_right = |i: usize| columns.get(i).into_iter().flatten();
    let heights: Vec<Vec<f64>> = (0..xs.len())
        .map(|i| {
            let left = on_left(i).flat_map(|solid| [solid.bottom.right, solid.top.right]);
            let right = on_right(i).flat_map(|solid| [solid.bottom.left, solid.top.left]);
            sorted(left.chain(right).collect())
        })
        .collect();
    let corner = |(i, j): (usize, usize)| {
        let y = heights.get(i).and_then(|heights| heights.get(j));
        DVec2::new(xs.get(i).copied().unwrap_or(0.0), y.copied().unwrap_or(0.0))
    };
    // Directed boundary edges around what is solid, anticlockwise.
    let mut outgoing: BTreeMap<(usize, usize), Vec<(usize, usize)>> = BTreeMap::new();
    let mut lead = |from: (usize, usize), to: (usize, usize)| {
        if from != to {
            outgoing.entry(from).or_default().push(to);
        }
    };
    for (i, (here, next)) in heights.iter().zip(heights.iter().skip(1)).enumerate() {
        for solid in on_right(i) {
            let bottom = [
                place(here, solid.bottom.left),
                place(next, solid.bottom.right),
            ];
            lead((i, bottom[0]), (i + 1, bottom[1]));
            let top = [place(here, solid.top.left), place(next, solid.top.right)];
            lead((i + 1, top[1]), (i, top[0]));
        }
    }
    for (i, heights) in heights.iter().enumerate() {
        for (j, (low, high)) in heights.iter().zip(heights.iter().skip(1)).enumerate() {
            let middle = (low + high) / 2.0;
            let left = on_left(i).any(|s| s.bottom.right < middle && middle < s.top.right);
            let right = on_right(i).any(|s| s.bottom.left < middle && middle < s.top.left);
            match (left, right) {
                (true, false) => lead((i, j), (i, j + 1)),
                (false, true) => lead((i, j + 1), (i, j)),
                _ => {}
            }
        }
    }
    let mut loops: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut guard = 0;
    while let Some((&start, _)) = outgoing.iter().find(|(_, to)| !to.is_empty()) {
        guard += 1;
        if guard > 10_000 {
            return Err(WallError::Geometry("sheet outline".to_owned()));
        }
        let mut path = vec![start];
        let mut at = start;
        loop {
            let Some(next) = outgoing.get_mut(&at).and_then(|to| to.pop()) else {
                return Err(WallError::Geometry("open sheet outline".to_owned()));
            };
            if next == start {
                break;
            }
            path.push(next);
            at = next;
            if path.len() > 100_000 {
                return Err(WallError::Geometry("sheet outline".to_owned()));
            }
        }
        loops.push(path);
    }
    let mut outers: Vec<Vec<DVec2>> = Vec::new();
    let mut inners: Vec<Vec<DVec2>> = Vec::new();
    for path in loops {
        let points: Vec<DVec2> = path.into_iter().map(corner).collect();
        let points = without_collinear(&points);
        let area: f64 = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| a.perp_dot(*b))
            .sum::<f64>()
            / 2.0;
        if area > 0.0 {
            outers.push(points);
        } else {
            inners.push(points);
        }
    }
    outers
        .into_iter()
        .map(|outer| {
            let mine: Vec<Vec<DVec2>> = inners
                .iter()
                .filter(|hole| hole.first().is_some_and(|&point| contains(&outer, point)))
                .cloned()
                .collect();
            Ok(Region::new(outer, mine)?)
        })
        .collect()
}

/// Drops the corners that lie on a straight line between their neighbours.
fn without_collinear(path: &[DVec2]) -> Vec<DVec2> {
    let count = path.len();
    (0..count)
        .filter_map(|k| {
            let previous = path.get((k + count - 1) % count)?;
            let here = path.get(k)?;
            let next = path.get((k + 1) % count)?;
            let along = (*next - *previous).normalize_or_zero();
            let off = (*here - *previous).perp_dot(along).abs();
            (off > SAME).then_some(*here)
        })
        .collect()
}

fn contains(corners: &[DVec2], point: DVec2) -> bool {
    let mut inside = false;
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        if (a.y > point.y) != (b.y > point.y)
            && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
    }
    inside
}
