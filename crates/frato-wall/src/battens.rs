//! Batten layers: vertical or horizontal strips, split where an opening is in the way.

use frato_geom::{Areas, DVec2};

use crate::builder::{Builder, LayerCtx, Op, Slab, Strips, cut_out};
use crate::edge::{Soffit, clip, extent, under};
use crate::error::{Result, WallError};
use crate::model::{BattenRules, LayerRole, StartEdge};
use crate::output::{Member, MemberRole};
use crate::place::{EPS, grid_lines, label};

/// Gap that two neighbouring battens keep at least, in millimetres.
const MIN_GAP: f64 = 20.0;

/// The battens of a layer, and how wide a field between two of them is that had to stay wider than the grid.
pub(crate) type Battens = (Vec<Member>, Option<f64>);

pub(crate) fn batten_layer(
    ctx: &LayerCtx,
    rules: &BattenRules,
    role: LayerRole,
    (ops, studs): (&[Op], &[f64]),
) -> Result<Battens> {
    if role == LayerRole::BattensVertical {
        upright(ctx, rules, ops, studs)
    } else {
        lying(ctx, rules, ops)
    }
}

/// The name of a batten and its two sides.
type Place = (String, f64, f64);

/// Where battens are between `lo` and `hi`: one flush with each edge, the others on the grid of this `step`. One that
/// would lie too near to that at an edge is not needed, unless the field beside it gets wider than the grid without it:
/// then it moves aside, onto one of the `studs` if it can. If it finds no room there, all between the two at the edges
/// are spread evenly, with one more if the grid needs it. The last one is called `end`. With them comes the width of
/// a field that stays wider than the grid, because even so they would lie too near to each other.
fn places(
    ctx: &LayerCtx,
    (width, step): (f64, f64),
    (lo, hi): (f64, f64),
    grid: Vec<(i64, f64)>,
    studs: &[f64],
) -> Result<(Vec<Place>, Option<f64>)> {
    if hi - lo < 2.0 * width + EPS {
        return Err(WallError::WallTooShort {
            wall: ctx.wall.id,
            length: hi - lo,
            needed: 2.0 * width,
        });
    }
    let half = width / 2.0;
    let (first, last) = (lo + half, hi - half);
    let clear = width + MIN_GAP;
    let is_clear = |axis: f64| axis >= first + clear - EPS && axis <= last - clear + EPS;
    let (clear_ones, near): (Vec<_>, Vec<_>) = grid.into_iter().partition(|own| is_clear(own.1));
    let mut axes: Vec<(String, f64)> = vec![("start".to_owned(), first)];
    axes.extend(clear_ones.into_iter().map(|(at, axis)| (label(at), axis)));
    axes.push(("end".to_owned(), last));
    for &(number, axis) in &near {
        // The field in which it lies, or the one beside the batten that it would lie on.
        let mut fields = axes.iter().zip(axes.iter().skip(1)).enumerate();
        let wide = fields.find(|(_, ((_, from), (_, to)))| {
            to - from > step + EPS && (from - clear..=to + clear).contains(&axis)
        });
        let Some((field, ((_, from), (_, to)))) = wide else {
            continue;
        };
        let (low, high) = ((to - step).max(from + clear), (from + step).min(to - clear));
        if low > high + EPS {
            continue;
        }
        let on_stud = studs.iter().copied();
        let on_stud = on_stud.filter(|stud| (low - EPS..=high + EPS).contains(stud));
        let on_stud = on_stud.min_by(|a, b| (a - axis).abs().total_cmp(&(b - axis).abs()));
        let place = on_stud.unwrap_or(axis.clamp(low, high.max(low)));
        axes.insert(field + 1, (label(number), place));
    }
    let fields = axes.iter().zip(axes.iter().skip(1));
    let widest = fields.map(|(from, to)| to.1 - from.1).fold(0.0, f64::max);
    let mut wide = (widest > step + EPS).then_some(widest);
    if wide.is_some() {
        let least = ((last - first - EPS) / step).ceil().max(1.0);
        let counts = [least.max(axes.len() as f64 - 1.0), least];
        let count = counts
            .into_iter()
            .find(|count| (last - first) / count >= clear - EPS);
        if let Some(count) = count {
            let near = near.iter().map(|(number, axis)| (label(*number), *axis));
            axes = spread(axes, near.collect(), count as usize);
            wide = None;
        }
    }
    let places = axes.into_iter();
    let places = places.map(|(name, axis)| (name, axis - half, axis + half));
    Ok((places.collect(), wide))
}

/// So many fields of one width between the first and the last of the battens. Those in between keep their names, and one
/// more has that of one that found no room.
fn spread(axes: Vec<(String, f64)>, near: Vec<(String, f64)>, count: usize) -> Vec<(String, f64)> {
    let (Some(first), Some(last)) = (axes.first().cloned(), axes.last().cloned()) else {
        return axes;
    };
    let mut names = axes;
    names.pop();
    names.remove(0);
    for own in near {
        let is_new = names.iter().all(|(name, _)| *name != own.0);
        if is_new && names.len() + 1 < count {
            names.push(own);
        }
    }
    names.sort_by(|a, b| a.1.total_cmp(&b.1));
    let names = names.into_iter().map(|(name, _)| name);
    let more = (1..).map(|number| format!("even{number}"));
    let apart = (last.1 - first.1) / count.max(1) as f64;
    let between = names.chain(more).zip(1..count);
    let between = between.map(|(name, number)| (name, first.1 + apart * number as f64));
    let between: Vec<(String, f64)> = between.collect();
    [vec![first], between, vec![last]].concat()
}

fn upright(ctx: &LayerCtx, rules: &BattenRules, ops: &[Op], studs: &[f64]) -> Result<Battens> {
    let ends = (ctx.u0, ctx.u1);
    let (length, step) = (ctx.geo.length, rules.vertical_spacing);
    let grid = grid_lines(rules.start_edge, length, step, 0.0, ends.0, ends.1);
    let mut b = Builder::new(ctx);
    let (places, wide) = places(ctx, (rules.width, step), ends, grid, studs)?;
    for (name, from, to) in places {
        // The stretches of its length where nothing is in the way.
        let mut pieces = vec![(ctx.h0, f64::INFINITY)];
        for op in ops
            .iter()
            .filter(|op| from < op.x1 - EPS && to > op.x0 + EPS)
        {
            pieces = cut_out(pieces, op.zb, op.zt);
        }
        if !ctx.contacts.is_empty() {
            let high = ctx.edge.highest();
            let strip = [
                DVec2::new(from, ctx.h0),
                DVec2::new(to, ctx.h0),
                DVec2::new(to, high),
                DVec2::new(from, high),
            ];
            let cut = ctx.contacts.within(&Areas::of([strip.as_slice()]));
            for (low, high) in cut.pieces().filter_map(|piece| piece.bounds()) {
                pieces = cut_out(pieces, low.y, high.y);
            }
        }
        let shapes = pieces.iter().map(|heights| {
            let shape = under(ctx.edge.pieces(), (from, to), *heights);
            ctx.foot.above(&shape)
        });
        let long = shapes.filter(|shape| {
            let (low, high) = extent(shape, DVec2::Y);
            high - low >= rules.smallest_piece
        });
        for (index, shape) in long.enumerate() {
            let t = (ctx.ta, ctx.tb);
            let key = format!("batten-{name}-{index}");
            let role = MemberRole::BattenVertical;
            b.add_slab(key, role, Slab { shape, t }, DVec2::Y, None, [None, None])?;
        }
    }
    Ok((b.out, wide))
}

fn lying(ctx: &LayerCtx, rules: &BattenRules, ops: &[Op]) -> Result<Battens> {
    let (width, step) = (rules.width, rules.horizontal_spacing);
    let heights = (ctx.h0, ctx.edge.highest());
    let grid = grid_lines(
        StartEdge::Grid(heights.0),
        0.0,
        step,
        0.0,
        heights.0,
        heights.1,
    );
    let (mut places, wide) = places(ctx, (width, step), heights, grid, &[])?;
    // The uppermost follows the upper edge, and the others end at it.
    places.pop();
    let soffit = Soffit::new(&ctx.edge, 1, width);
    // So does the lowest with a lower edge that slopes.
    let base = if ctx.foot.is_level() {
        ctx.foot
    } else {
        places.retain(|(name, ..)| name != "start");
        ctx.foot.raised(width)
    };
    let role = MemberRole::BattenHorizontal;
    let t = (ctx.ta, ctx.tb);
    let is_long = |(from, to): &(f64, f64)| to - from >= rules.smallest_piece;
    // The stretches of a member where no opening is in the way.
    let free = |shape: &[DVec2]| {
        let hits = ops.iter().filter(|op| {
            let part = clip(shape, DVec2::X * op.x0, DVec2::NEG_X);
            let part = clip(&part, DVec2::X * op.x1, DVec2::X);
            let (low, high) = extent(&part, DVec2::Y);
            low < op.zt - EPS && high > op.zb + EPS
        });
        let whole = vec![extent(shape, DVec2::X)];
        let mut pieces = hits.fold(whole, |pieces, op| cut_out(pieces, op.x0, op.x1));
        if !ctx.contacts.is_empty() {
            let cut = ctx.contacts.within(&Areas::of([shape]));
            for (low, high) in cut.pieces().filter_map(|piece| piece.bounds()) {
                pieces = cut_out(pieces, low.x, high.x);
            }
        }
        pieces.retain(is_long);
        pieces
    };
    let mut b = Builder::new(ctx);
    for (name, low, high) in places {
        let corner = DVec2::new;
        let row = [
            corner(ctx.u0, low),
            corner(ctx.u1, low),
            corner(ctx.u1, high),
            corner(ctx.u0, high),
        ];
        for (index, across) in free(&row).into_iter().enumerate() {
            let shapes = soffit.bands(across, (low, high)).into_iter();
            let shapes = shapes.map(|shape| base.above(&shape));
            let long = shapes.filter(|shape| is_long(&extent(shape, DVec2::X)));
            for (part, shape) in long.enumerate() {
                let key = match part {
                    0 => format!("batten-{name}-{index}"),
                    _ => format!("batten-{name}-{index}.{part}"),
                };
                b.add_slab(key, role, Slab { shape, t }, DVec2::X, None, [None, None])?;
            }
        }
    }
    if !ctx.foot.is_level() {
        let whole = b.on_slope(&ctx.foot, width);
        let along = ctx.foot.direction();
        for (index, (from, to)) in free(&whole).into_iter().enumerate() {
            let part = clip(&whole, DVec2::X * from, DVec2::NEG_X);
            let shape = clip(&part, DVec2::X * to, DVec2::X);
            let key = format!("batten-start-{index}");
            b.add_slab(key, role, Slab { shape, t }, along, None, [None, None])?;
        }
    }
    let last = Strips {
        edge: &ctx.edge,
        role,
        rows: 1,
        upper: None,
        thick: width,
        t,
        foot: base,
    };
    b.follow(&last, free, |_, piece, index| match piece {
        0 => format!("batten-end-{index}"),
        _ => format!("batten-end.{piece}-{index}"),
    })?;
    Ok((b.out, wide))
}
