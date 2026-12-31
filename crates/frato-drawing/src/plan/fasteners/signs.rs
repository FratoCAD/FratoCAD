//! The signs of the fasteners and what stands beside them.

use std::collections::{BTreeMap, BTreeSet};

use frato_geom::DVec2;

use super::together::{Axes, join_rows};
use super::{FastenerLook, FastenerShape, SeenFastener, joint_key};
use crate::canvas::{Canvas, circle};
use crate::chain::FIGURE;
use crate::hidden::Index;
use crate::hidden::Span;
use crate::plan::block::Block;
use crate::plan::drawn::led;
use crate::plan::far::Far;
use crate::row::numbered;
use crate::sheet::{LineKind, NoRoom};
use crate::things::{Moves, Named, ThingKind};
use crate::words::clean;

/// A circle is at least so wide on the paper.
const LEAST_CIRCLE: f64 = 1.2;
/// So far a cross reaches beyond the shank.
const BEYOND: f64 = 0.4;
/// So far the axis reaches beyond the ends.
const OVERHANG: f64 = 1.0;
/// Half the stroke for a head or a nut at least, and its share of the diameter.
const LEAST_HEAD: f64 = 0.9;
const HEAD: f64 = 0.75;
/// Half of what lies at least between the two lines of a dowel.
const LEAST_DOWEL: f64 = 0.4;
/// Fasteners in this distance on the paper lie next to each other.
const NEXT: f64 = 6.0;
/// Equal ones farther from each other than this on the paper have a label each.
const APART: f64 = 60.0;
/// Those that lie in one square of this size are not looked at one by one for that.
const CLOSE: f64 = 10.0;
/// The second stroke of a nut: so far beyond the first, and so long as a share of it.
const NUT: (f64, f64) = (0.7, 0.55);
/// A label is tried at so many of its fasteners.
const MOST_TIPS: usize = 8;
/// So far a label stands from its fasteners at most, and where it is there only if there is room.
const REACH: f64 = 32.0;
const SHORT_REACH: f64 = 8.0;
/// The line of a label begins on the sign itself. Whether it crosses that must not hang on rounding.
const CLEAR: f64 = 0.05;
/// After so many labels without room the others of the view are not tried any more.
const MOST_LOST: usize = 20;
/// A longer label is cut.
const LONGEST: f64 = 60.0;
/// So many kinds of fasteners there are, see [`FastenerShape`].
const MOST_KINDS: usize = 7;
/// Two signs in one place are one.
const SAME: f64 = 0.05;

impl SeenFastener {
    /// The ends of the axis on the paper.
    fn on_paper(&self, block: &Block<'_>, at: DVec2) -> [DVec2; 2] {
        self.ends.map(|end| block.place(at, end))
    }

    /// Half the width of its circle on the paper.
    fn radius(&self, block: &Block<'_>) -> f64 {
        let least = LEAST_CIRCLE * block.frame.zoom;
        (self.own.diameter / block.scale).max(least) / 2.0
    }

    /// Whether one looks along it, so that its axis would be no longer than its circle is wide.
    fn is_end_on(&self, block: &Block<'_>, [from, to]: [DVec2; 2]) -> bool {
        from.distance(to) < 2.0 * self.radius(block)
    }

    /// Where a line to it can end.
    fn tips(&self, block: &Block<'_>, at: DVec2) -> Vec<DVec2> {
        let ends = self.on_paper(block, at);
        if self.own.shape.is_sheet() {
            return vec![ends[0]];
        }
        if self.is_end_on(block, ends) {
            let ways = [DVec2::Y, DVec2::X, DVec2::NEG_Y, DVec2::NEG_X];
            return ways.map(|way| ends[0] + way * self.radius(block)).to_vec();
        }
        let longest = self.runs.iter().copied();
        let longest = longest.max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
        let (from, to) = longest.unwrap_or((0.0, 1.0));
        let shares = [0.5, 0.25, 0.75].map(|share| from + (to - from) * share);
        shares.map(|share| ends[0].lerp(ends[1], share)).to_vec()
    }
}

/// The fasteners of a view whose lower left corner is `at`. Those that are left out become things all the same, so
/// that they can be shown again.
pub(crate) fn symbols(canvas: &mut Canvas<'_>, block: &Block<'_>, at: DVec2) {
    let mut drawn: BTreeSet<[i64; 6]> = BTreeSet::new();
    for seen in &block.frame.picture.fasteners {
        let own = &seen.own;
        if seen.look == Some(FastenerLook::None) {
            canvas.draw_fastener(own.joint, &own.joins);
            canvas.leave_out_thing();
            continue;
        }
        if seen.look != Some(FastenerLook::Symbol) || own.shape.is_sheet() || seen.is_covered() {
            continue;
        }
        canvas.draw_fastener(own.joint, &own.joins);
        let ends = seen.on_paper(block, at);
        // Those that lie one behind the other are one sign.
        let [a, b] = ends.map(|end| end.to_array().map(cell));
        let ([ax, ay], [bx, by]) = (a, b);
        if !drawn.insert([ax, ay, bx, by, cell(own.diameter), own.shape as i64]) {
            continue;
        }
        if seen.is_end_on(block, ends) {
            end_on(canvas, block, seen, ends[0]);
        } else {
            from_side(canvas, block, seen, ends);
        }
    }
    canvas.draw_as(None);
}

#[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
fn cell(at: f64) -> i64 {
    (at / SAME).round() as i64
}

/// The sign of a fastener that one looks along.
fn end_on(canvas: &mut Canvas<'_>, block: &Block<'_>, seen: &SeenFastener, middle: DVec2) {
    let radius = seen.radius(block);
    if seen.own.shape != FastenerShape::Screw {
        canvas.line(LineKind::Edge, circle(middle, radius));
    }
    match seen.own.shape {
        FastenerShape::Dowel | FastenerShape::Peg => canvas.disc(middle, radius),
        FastenerShape::Bolt | FastenerShape::Rod | FastenerShape::Screw => {
            // The places of the holes have a cross already where these are asked for.
            let picture = block.frame.picture;
            let has_cross = |own: &DVec2| own.distance(seen.ends[0]) < 0.5;
            if picture.bores.iter().any(|bore| has_cross(&bore.at)) {
                return;
            }
            let arm = radius + BEYOND * block.frame.zoom;
            for way in [DVec2::X, DVec2::Y] {
                let ends = vec![middle - way * arm, middle + way * arm];
                canvas.line(LineKind::Edge, ends);
            }
        }
        FastenerShape::Hole | FastenerShape::Plate | FastenerShape::Folded => {}
    }
}

/// The sign of a fastener seen from the side or at a slant.
fn from_side(canvas: &mut Canvas<'_>, block: &Block<'_>, seen: &SeenFastener, ends: [DVec2; 2]) {
    let own = &seen.own;
    let length = own.ends[0].distance(own.ends[1]);
    let lying = Lying {
        shape: own.shape,
        width: own.diameter / block.scale,
        ends,
        runs: &seen.runs,
        seats: own.seats.iter().map(|seat| seat / length).collect(),
        zoom: block.frame.zoom,
        pens: [LineKind::Edge, LineKind::Hidden],
    };
    lying.draw(canvas);
}

/// A fastener that somebody puts on a plan and the model does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeFastener {
    Bolt,
    Screw,
    Dowel,
    Nail,
    Hole,
}

/// The sign of a fastener that the model does not have, `width` on the canvas: thinner than the others, and an open
/// circle where one looks along it. Says how far it reaches to each side of its axis.
pub(crate) fn free(
    canvas: &mut Canvas<'_>,
    own: FreeFastener,
    (at, to): (DVec2, Option<DVec2>),
    (width, zoom): (f64, f64),
) -> f64 {
    let radius = width.max(LEAST_CIRCLE * zoom) / 2.0;
    let Some(to) = to.filter(|to| to.distance(at) >= 2.0 * radius) else {
        canvas.line(LineKind::Dimension, circle(at, radius));
        return radius;
    };
    let (shape, seats) = match own {
        FreeFastener::Bolt => (FastenerShape::Bolt, vec![0.0, 1.0]),
        FreeFastener::Screw => (FastenerShape::Screw, vec![0.0]),
        // A head and no thread.
        FreeFastener::Nail => (FastenerShape::Bolt, vec![0.0]),
        FreeFastener::Dowel => (FastenerShape::Dowel, Vec::new()),
        FreeFastener::Hole => (FastenerShape::Hole, Vec::new()),
    };
    let lying = Lying {
        shape,
        width,
        ends: [at, to],
        runs: &[(0.0, 1.0)],
        seats,
        zoom,
        pens: [LineKind::Dimension, LineKind::Above],
    };
    lying.draw(canvas);
    lying.half()
}

/// The sign of a fastener that lies in the plane of the paper, or nearly.
struct Lying<'a> {
    shape: FastenerShape,
    /// On the canvas.
    width: f64,
    ends: [DVec2; 2],
    /// What is seen of the axis, as shares of it.
    runs: &'a [Span],
    /// Where the head and the nuts sit, as shares of the axis.
    seats: Vec<f64>,
    zoom: f64,
    /// For heads and nuts, and for the sides of a dowel.
    pens: [LineKind; 2],
}

impl Lying<'_> {
    /// Half of its breadth.
    fn half(&self) -> f64 {
        if matches!(self.shape, FastenerShape::Dowel | FastenerShape::Peg) {
            (self.width / 2.0).max(LEAST_DOWEL * self.zoom)
        } else {
            (self.width * HEAD).max(LEAST_HEAD * self.zoom)
        }
    }

    fn draw(&self, canvas: &mut Canvas<'_>) {
        let ([from, to], zoom) = (self.ends, self.zoom);
        let [stroke, side_pen] = self.pens;
        let along = (to - from).normalize_or_zero();
        let half = along.perp() * self.half();
        let is_seen = |share: f64| {
            let mut runs = self.runs.iter();
            runs.any(|run| share >= run.0 - 1e-6 && share <= run.1 + 1e-6)
        };
        for run in self.runs {
            let [mut a, mut b] = [run.0, run.1].map(|share| from.lerp(to, share));
            if matches!(self.shape, FastenerShape::Dowel | FastenerShape::Peg) {
                for side in [half, -half] {
                    canvas.line(side_pen, vec![a + side, b + side]);
                }
                continue;
            }
            if run.0 < 1e-6 {
                a -= along * OVERHANG * zoom;
            }
            if run.1 > 1.0 - 1e-6 && self.shape != FastenerShape::Screw {
                b += along * OVERHANG * zoom;
            }
            canvas.line(LineKind::Centre, vec![a, b]);
        }
        for (number, share) in self.seats.iter().copied().enumerate() {
            if is_seen(share.clamp(0.0, 1.0)) {
                let middle = from.lerp(to, share);
                canvas.line(stroke, vec![middle - half, middle + half]);
                let is_nut = match self.shape {
                    FastenerShape::Rod => true,
                    FastenerShape::Bolt => number > 0,
                    _ => false,
                };
                if is_nut {
                    let outwards = if share < 0.5 { -along } else { along };
                    let middle = middle + outwards * NUT.0 * zoom;
                    let half = half * NUT.1;
                    canvas.line(stroke, vec![middle - half, middle + half]);
                }
            }
        }
        if self.shape == FastenerShape::Screw && is_seen(1.0) {
            canvas.arrow(to, along);
        }
    }
}

/// The equal fasteners of a joint between the same parts that lie in one place.
pub(super) struct Unit<'a> {
    joint: u64,
    shape: FastenerShape,
    text: &'a str,
    pub(super) joins: &'a [u64],
    all: Vec<&'a SeenFastener>,
    /// The corners of what it covers on the paper.
    low: DVec2,
    high: DVec2,
    /// The ends of all of them on the paper.
    pub(super) ends: Vec<DVec2>,
    /// Units with the same number lie in one place, though they are of several joints.
    place: usize,
}

/// Which things belong together. Each lot goes by its first one.
pub(super) struct Lots(Vec<usize>);

impl Lots {
    fn of(count: usize) -> Self {
        Self((0..count).collect())
    }

    pub(super) fn first(&mut self, mut at: usize) -> usize {
        while let Some(next) = self.0.get(at).copied().filter(|next| *next != at) {
            let after = self.0.get(next).copied().unwrap_or(next);
            if let Some(own) = self.0.get_mut(at) {
                *own = after;
            }
            at = next;
        }
        at
    }

    pub(super) fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.first(a), self.first(b));
        if let Some(own) = self.0.get_mut(a.max(b)) {
            *own = a.min(b);
        }
    }

    /// Joins those whose boxes are no farther apart than `room`.
    fn join_near(
        &mut self,
        boxes: &[(DVec2, DVec2)],
        room: f64,
        are_alike: impl Fn(usize, usize) -> bool,
    ) {
        let index = Index::new(boxes.iter().copied());
        for (at, (low, high)) in boxes.iter().enumerate() {
            for other in index.near(low - room, high + room) {
                let gap = boxes.get(other).map_or(f64::MAX, |own| {
                    (own.0 - high).max(low - own.1).max(DVec2::ZERO).length()
                });
                if other < at && gap <= room && are_alike(at, other) {
                    self.join(at, other);
                }
            }
        }
    }
}

/// In which place each of these fasteners lies: the number of one of them.
fn places(boxes: &[(DVec2, DVec2)], zoom: f64) -> Vec<usize> {
    // Many lie close together, as in a field of nails: these are one to begin with.
    #[expect(clippy::cast_possible_truncation, reason = "`as` saturates")]
    let cell = |at: f64| (at / (CLOSE * zoom)).floor() as i64;
    let mut cells: BTreeMap<[i64; 4], usize> = BTreeMap::new();
    let mut close: Vec<(DVec2, DVec2)> = Vec::new();
    let mut owns = Vec::with_capacity(boxes.len());
    for (low, high) in boxes {
        let key = [low.x, low.y, high.x, high.y].map(cell);
        let own = *cells.entry(key).or_insert(close.len());
        owns.push(own);
        match close.get_mut(own) {
            Some(known) => *known = (known.0.min(*low), known.1.max(*high)),
            None => close.push((*low, *high)),
        }
    }
    let mut lots = Lots::of(close.len());
    lots.join_near(&close, APART * zoom, |_, _| true);
    owns.into_iter().map(|own| lots.first(own)).collect()
}

/// All that a label can be asked for in a view, in the order of the joints.
fn units<'a>(block: &Block<'a>, at: DVec2) -> Vec<Unit<'a>> {
    let picture = block.frame.picture;
    let has_bores = !picture.bores.is_empty();
    let mut same: BTreeMap<(&str, Vec<u64>), Vec<&'a SeenFastener>> = BTreeMap::new();
    for seen in &picture.fasteners {
        let own = &seen.own;
        // Holes have a label of their own where they are asked for.
        let is_said = own.shape == FastenerShape::Hole && has_bores;
        let is_out = !seen.is_there() && !seen.is_covered();
        if seen.look.is_none() || own.text.is_empty() || is_said || is_out {
            continue;
        }
        let mut joins = own.joins.clone();
        joins.sort_unstable();
        joins.dedup();
        same.entry((&own.text, joins)).or_default().push(seen);
    }
    let mut units: Vec<Unit<'a>> = Vec::new();
    let mut before = 0;
    for ((text, _), all) in same {
        let boxes = all.iter().map(|seen| {
            let [a, b] = seen.on_paper(block, at);
            (a.min(b), a.max(b))
        });
        let boxes: Vec<(DVec2, DVec2)> = boxes.collect();
        let places = places(&boxes, block.frame.zoom);
        let mut own: BTreeMap<(u64, usize), Unit<'a>> = BTreeMap::new();
        for ((seen, (low, high)), place) in all.iter().copied().zip(boxes).zip(places) {
            let joint = seen.own.joint;
            let unit = own.entry((joint, place)).or_insert_with(|| Unit {
                joint,
                shape: seen.own.shape,
                text,
                joins: &seen.own.joins,
                all: Vec::new(),
                low,
                high,
                ends: Vec::new(),
                place: before + place,
            });
            unit.all.push(seen);
            unit.ends.extend(seen.on_paper(block, at));
            (unit.low, unit.high) = (unit.low.min(low), unit.high.max(high));
        }
        before += all.len();
        units.extend(own.into_values());
    }
    let order = |own: &Unit<'_>| {
        let first = own.all.first();
        let is_sheet = first.is_some_and(|seen| seen.own.shape.is_sheet());
        (own.joint, is_sheet, first.map(|seen| seen.number))
    };
    units.sort_by_key(order);
    // Where all are covered there is nothing to point at.
    let there = units
        .iter()
        .filter(|own| own.all.iter().any(|seen| seen.is_there()));
    let there: BTreeSet<usize> = there.map(|own| own.place).collect();
    units.retain(|own| there.contains(&own.place));
    units
}

/// The units that come under one label, by their places in the list: equal ones in one place, next to each other or in a row on
/// one timber. What somebody changed by hand makes no difference: a sum is there as a whole or not at all.
fn merged(units: &[Unit<'_>], axes: &Axes, zoom: f64) -> Vec<Vec<usize>> {
    let boxes: Vec<(DVec2, DVec2)> = units.iter().map(|own| (own.low, own.high)).collect();
    let mut lots = Lots::of(units.len());
    let text = |at: usize| units.get(at).map(|own| own.text);
    lots.join_near(&boxes, NEXT * zoom, |a, b| text(a) == text(b));
    let mut firsts: BTreeMap<usize, usize> = BTreeMap::new();
    for (at, own) in units.iter().enumerate() {
        lots.join(*firsts.entry(own.place).or_insert(at), at);
    }
    join_rows(&mut lots, units, axes, text, NEXT * zoom);
    let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for at in 0..units.len() {
        found.entry(lots.first(at)).or_default().push(at);
    }
    found.into_values().collect()
}

/// The keys of labels, each of which stands for these units: one for every kind of fastener of every joint that it says
/// something of. How many labels a joint has goes by the scale and by what lies beside it, so each is known by the first of its
/// fasteners, and never by its place among the labels.
fn keys_of(units: &[Unit<'_>], labels: &[Vec<usize>]) -> Vec<Vec<String>> {
    let kinds = labels.iter().map(|own| {
        let mut kinds: Vec<((u64, &'static str), u32)> = Vec::new();
        for unit in own.iter().filter_map(|at| units.get(*at)) {
            let kind = (unit.joint, unit.shape.key());
            let first = unit.all.iter().map(|seen| seen.own.line).min();
            let first = first.unwrap_or_default();
            // The units stand in the order of their joints, and none has more kinds than there are.
            let mut known = kinds.iter_mut().rev().take(MOST_KINDS);
            match known.find(|own| own.0 == kind) {
                Some(own) => own.1 = own.1.min(first),
                None => kinds.push((kind, first)),
            }
        }
        let keys = kinds.into_iter().map(|((joint, kind), first)| {
            numbered(format!("fastening/{}/{kind}", joint_key(joint)), first)
        });
        keys.collect()
    });
    kinds.collect()
}

/// The signs that have been counted. What lies behind another one in the same place has none of its own.
#[derive(Default)]
struct Counted<'a>(BTreeMap<[i64; 2], Vec<(&'a str, [DVec2; 2])>>);

impl<'a> Counted<'a> {
    /// Whether nothing with this text and these ends on the paper was counted before, whichever end comes first.
    fn is_new(&mut self, text: &'a str, [from, to]: [DVec2; 2]) -> bool {
        if self.has(text, [from, to]) || self.has(text, [to, from]) {
            return false;
        }
        let key = from.to_array().map(cell);
        self.0.entry(key).or_default().push((text, [from, to]));
        true
    }

    fn has(&self, text: &str, ends: [DVec2; 2]) -> bool {
        let [x, y] = ends[0].to_array().map(cell);
        // Two that are equal but for rounding can lie on both sides of the edge of a cell.
        let near = (-1..=1).flat_map(|a| (-1..=1).map(move |b| [a, b]));
        let mut near = near.filter_map(|[a, b]| {
            let key = [x.saturating_add(a), y.saturating_add(b)];
            self.0.get(&key)
        });
        let is_same = |own: &(&str, [DVec2; 2])| {
            let far = own.1[0].distance(ends[0]).max(own.1[1].distance(ends[1]));
            own.0 == text && far < SAME
        };
        near.any(|own| own.iter().any(is_same))
    }
}

/// Writes beside the fasteners how many there are and which, and how many of them are covered, for which the word is given with
/// the labels that were hidden by hand. A section only counts what it shows. `if_room` says that those
/// without room are only counted.
pub(crate) fn labels(
    canvas: &mut Canvas<'_>,
    block: &Block<'_>,
    at: DVec2,
    (hidden, covered): (&BTreeSet<String>, &str),
    (if_room, far): (bool, &Far<'_>),
) {
    let units = units(block, at);
    let picture = block.frame.picture;
    let axes = picture.seen.iter().filter_map(|seen| {
        let [from, to] = seen.axis?;
        Some((picture.id(seen.index), (to - from).try_normalize()?))
    });
    let axes: Axes = axes.collect();
    let is_section = block.frame.view.cut.is_some();
    let mut counted = Counted::default();
    let mut lost = 0;
    let groups = merged(&units, &axes, block.frame.zoom);
    let keys = keys_of(&units, &groups);
    for (group, keys) in groups.into_iter().zip(keys) {
        let own = group.iter().filter_map(|at| units.get(*at));
        let mut own = own.peekable();
        let Some(first) = own.peek().copied() else {
            continue;
        };
        let own: Vec<&Unit<'_>> = own.collect();
        let is_hidden = keys.iter().any(|key| hidden.contains(key));
        let mut parts: Vec<u64> = Vec::new();
        for part in own.iter().flat_map(|own| own.joins) {
            if !parts.contains(part) {
                parts.push(*part);
            }
        }
        let mut keys = keys.into_iter();
        let name = Named {
            key: keys.next().unwrap_or_default(),
            also: keys.collect(),
            parts,
        };
        let all = own.iter().flat_map(|own| &own.all);
        let mut count = all.clone().count();
        let mut there: Vec<&&SeenFastener> = all.filter(|seen| seen.is_there()).collect();
        if is_section {
            there.retain(|seen| counted.is_new(first.text, seen.on_paper(block, at)));
            count = there.len();
        }
        if there.is_empty() {
            continue;
        }
        let rest = match count - there.len() {
            0 => String::new(),
            hidden => format!(", {hidden} {covered}"),
        };
        let text = match count {
            1 => clean(first.text),
            count => format!("{count}× {}", clean(first.text)),
        };
        let left = LONGEST - canvas.faces.width(&rest, FIGURE, false);
        let text = canvas.faces.fit(&text, FIGURE, false, left) + &rest;
        let step = there.len().div_ceil(MOST_TIPS).max(1);
        let some = there.iter().step_by(step);
        let tips: Vec<DVec2> = some.flat_map(|seen| seen.tips(block, at)).collect();
        canvas.begin(ThingKind::Fastening, Moves::Freely, name);
        canvas.belongs_to(tips.first().copied().unwrap_or(at));
        let reach = if if_room { SHORT_REACH } else { REACH };
        let far = (!if_room && !is_hidden).then_some(far);
        if lost >= MOST_LOST || !point_out(canvas, &text, &tips, (reach, far)) {
            lost += 1;
            if is_hidden {
                continue;
            }
            if if_room {
                canvas.sheet.unlabelled += count;
            } else {
                canvas.sheet.leave_out(NoRoom::Text(text));
            }
        }
    }
    canvas.draw_as(None);
}

/// Writes a text at a free place with a line to one of these places on the paper, if need be far off. False if there is no
/// room.
pub(crate) fn point_out(
    canvas: &mut Canvas<'_>,
    text: &str,
    tips: &[DVec2],
    (reach, far): (f64, Option<&Far<'_>>),
) -> bool {
    let half = DVec2::new(canvas.faces.width(text, FIGURE, false), FIGURE) / 2.0;
    let places: Vec<(DVec2, DVec2)> = tips.iter().map(|tip| (*tip, DVec2::ZERO)).collect();
    let room = DVec2::new(1.8, 0.7);
    let has_room = |middle: DVec2| {
        let (low, high) = (middle - half, middle + half);
        canvas.is_free(low - room, high + room)
            && !canvas.is_crossed(low - 0.5, high + 0.5)
            && !canvas.is_in_row(low, high)
    };
    let found = led(canvas, half, &places, (reach, CLEAR), &has_room);
    let found = found.map(|(middle, tip, end)| [middle, tip, end]);
    let found = found.or_else(|| far?.find(canvas, half, tips, CLEAR));
    let Some([middle, tip, end]) = found else {
        return false;
    };
    canvas.lead(tip, end, None);
    canvas.text(middle - half, false, FIGURE, false, text);
    true
}
