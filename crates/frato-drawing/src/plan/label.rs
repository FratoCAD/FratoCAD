//! Writes the part numbers: into the part if there is room, or beside it with a line to it.

use std::collections::BTreeSet;

use frato_geom::DVec2;

use super::block::Block;
use super::far::Far;
use super::picture::Seen;
use crate::canvas::{Canvas, MARGIN};
use crate::error::Result;
use crate::hidden::Budget;
use crate::sheet::NoRoom;
use crate::things::{Moves, Named, ThingKind};

/// Height of a part number.
const LABEL: f64 = 2.2;
/// A longer number is cut.
const LONGEST: f64 = 30.0;
/// Between a number and the edges of its part.
const INSIDE: f64 = 0.35;
/// Between a number beside its part and any line, if there is a choice.
const ROOM: f64 = 0.9;
/// A part with less visible edge than this on the paper is too small to be named.
const SPECK: f64 = 2.0;

/// A view in its place, with what its part numbers need.
pub(crate) struct Labels<'a> {
    pub(crate) block: &'a Block<'a>,
    /// The lower left corner of the picture.
    pub(crate) at: DVec2,
    /// The number of each part of the plan, empty for none.
    pub(crate) names: &'a [String],
    /// A number without room is no loss: the parts have their numbers on another plan. Lines to numbers
    /// stay short then.
    pub(crate) if_room: bool,
    /// Boards of layers. Their numbers come after all others and are no loss either.
    pub(crate) layers: &'a [Vec<usize>],
    pub(crate) far: &'a Far<'a>,
}

/// After so many numbers without room the others of the view are not tried far off any more.
const MOST_LOST: usize = 20;
/// How far a number may stand from its part.
const RADII: [f64; 8] = [3.0, 4.5, 6.5, 9.0, 12.0, 16.0, 21.0, 27.0];
/// The same where numbers are there only if there is room.
const SHORT_RADII: [f64; 3] = [3.0, 4.5, 6.5];

/// A text and its half size, level or upright.
struct Name {
    text: String,
    half: DVec2,
    thing: Option<u32>,
}

impl Labels<'_> {
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, budget: &mut Budget) -> Result<()> {
        let boards: BTreeSet<usize> = self.layers.iter().flatten().copied().collect();
        self.write(canvas, budget, |index| !boards.contains(&index))?;
        if boards.is_empty() {
            return Ok(());
        }
        let last = Labels {
            if_room: true,
            ..*self
        };
        last.write(canvas, budget, |index| boards.contains(&index))
    }

    /// The numbers of some of the parts.
    fn write(
        &self,
        canvas: &mut Canvas<'_>,
        budget: &mut Budget,
        is_own: impl Fn(usize) -> bool,
    ) -> Result<()> {
        let scale = self.block.scale;
        let mut outside = Vec::new();
        let all = self.block.frame.picture.seen.iter();
        for seen in all.filter(|seen| is_own(seen.index)) {
            let Some(name) = self.names.get(seen.index).filter(|name| !name.is_empty()) else {
                continue;
            };
            if !seen.is_cut && seen.length / scale < SPECK {
                continue;
            }
            let text = canvas.faces.fit(name, LABEL, true, LONGEST);
            let half = DVec2::new(canvas.faces.width(&text, LABEL, true), LABEL) / 2.0;
            let id = self.block.frame.picture.id(seen.index);
            let mut own = Named::part(id);
            own.key = format!("number/{}", own.key);
            let thing = canvas.begin(ThingKind::Number, Moves::Freely, own);
            canvas.belongs_to(self.on_paper(seen.low.midpoint(seen.high)));
            let name = Name { text, half, thing };
            if !self.write_inside(canvas, seen, &name, budget)? {
                outside.push((seen, name));
            }
        }
        let mut lost = 0;
        for (seen, name) in outside {
            canvas.draw_as(name.thing);
            if self.write_beside(canvas, seen, &name, budget)? {
                continue;
            }
            // Rather on a lifting point than missing.
            let before = canvas.cover_rings(true);
            let is_written = !before
                && (self.write_inside(canvas, seen, &name, budget)?
                    || self.write_beside(canvas, seen, &name, budget)?);
            canvas.cover_rings(before);
            if is_written || self.if_room {
                continue;
            }
            if lost < MOST_LOST && self.write_far_off(canvas, seen, &name, budget)? {
                continue;
            }
            lost += 1;
            canvas.sheet.leave_out(NoRoom::Number(name.text));
        }
        canvas.draw_as(None);
        Ok(())
    }

    fn on_paper(&self, point: DVec2) -> DVec2 {
        self.block.place(self.at, point)
    }

    /// Whether a part is what one sees at a place of the paper.
    fn is_seen_at(&self, seen: &Seen, at: DVec2, budget: &mut Budget) -> Result<bool> {
        let picture = self.block.frame.picture;
        Ok(picture.part_at(self.block.model(self.at, at), budget)? == Some(seen.index))
    }

    /// Places on the part, the best first.
    fn spots(&self, seen: &Seen) -> Vec<DVec2> {
        let (low, high) = (self.on_paper(seen.low), self.on_paper(seen.high));
        if let Some(axis) = seen.axis {
            let [from, to] = axis.map(|end| self.on_paper(end));
            let across = (to - from).normalize_or_zero().perp();
            // The width of a level or upright beam is known; that of a slanting one hardly matters,
            // for a wrong place is found out.
            let width = (high - low).min_element() / 4.0;
            let shifts = [0.0, 1.0, -1.0].map(|side| across * side * width);
            return shares(from.distance(to), 5.0)
                .into_iter()
                .flat_map(|share| shifts.map(|shift| from.lerp(to, share) + shift))
                .collect();
        }
        let size = high - low;
        let mut spots: Vec<(f64, DVec2)> = Vec::new();
        for x in shares(size.x, 8.0) {
            for y in shares(size.y, 8.0) {
                let at = DVec2::new(x, y);
                spots.push((at.distance_squared(DVec2::splat(0.5)), low + size * at));
            }
        }
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        spots.into_iter().map(|(_, at)| at).collect()
    }

    fn write_inside(
        &self,
        canvas: &mut Canvas<'_>,
        seen: &Seen,
        name: &Name,
        budget: &mut Budget,
    ) -> Result<bool> {
        let room = (seen.high - seen.low) / self.block.scale;
        let spots = self.spots(seen);
        for upright in [false, true] {
            let half = if upright {
                DVec2::new(name.half.y, name.half.x)
            } else {
                name.half
            };
            if (half * 2.0).cmpgt(room).any() {
                continue;
            }
            for at in &spots {
                let is_free = canvas.is_free(*at - half - MARGIN, *at + half + MARGIN)
                    && !canvas.is_crossed(*at - half - INSIDE, *at + half + INSIDE);
                if is_free && self.is_seen_at(seen, *at, budget)? {
                    write(canvas, *at, half, upright, &name.text);
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Where the line to a number may begin.
    fn anchors(&self, seen: &Seen, budget: &mut Budget) -> Result<Vec<DVec2>> {
        let mut anchors = Vec::new();
        for spot in self.spots(seen) {
            if self.is_seen_at(seen, spot, budget)? {
                anchors.push(spot);
            }
            if anchors.len() == 5 {
                break;
            }
        }
        if let (true, Some((a, b))) = (anchors.is_empty(), seen.longest) {
            anchors.push(self.on_paper(a.midpoint(b)));
        }
        Ok(anchors)
    }

    /// Writes it where the sheet is empty.
    fn write_far_off(
        &self,
        canvas: &mut Canvas<'_>,
        seen: &Seen,
        name: &Name,
        budget: &mut Budget,
    ) -> Result<bool> {
        let anchors = self.anchors(seen, budget)?;
        let Some([middle, tip, end]) = self.far.find(canvas, name.half, &anchors, 0.0) else {
            return Ok(false);
        };
        canvas.lead(tip, end, None);
        write(canvas, middle, name.half, false, &name.text);
        Ok(true)
    }

    fn write_beside(
        &self,
        canvas: &mut Canvas<'_>,
        seen: &Seen,
        name: &Name,
        budget: &mut Budget,
    ) -> Result<bool> {
        let half = name.half;
        let picture = self.block.frame.picture;
        let taken = self.far.taken(canvas);
        let mut best: Option<(f64, DVec2, DVec2, DVec2)> = None;
        let radii = if self.if_room {
            SHORT_RADII.as_slice()
        } else {
            &RADII
        };
        for (turn, anchor) in self.anchors(seen, budget)?.into_iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "at most five")]
            let turn = turn as f64 * 0.2;
            for radius in radii {
                for step in 0..16 {
                    let direction =
                        DVec2::from_angle(std::f64::consts::TAU / 16.0 * f64::from(step));
                    let middle = anchor + direction * radius + half * direction;
                    // The line is to be taken neither for an edge nor for hatching.
                    let misleading = match step % 4 {
                        0 => 0.5,
                        2 if seen.is_cut => 0.8,
                        _ => 0.0,
                    };
                    let cost = turn + radius * 0.12 + misleading;
                    if best.is_some_and(|best| best.0 <= cost) {
                        continue;
                    }
                    if taken.is_in(middle - half - INSIDE, middle + half + INSIDE)
                        || !canvas.is_free(middle - half - MARGIN, middle + half + MARGIN)
                        || canvas.is_crossed(middle - half - INSIDE, middle + half + INSIDE)
                    {
                        continue;
                    }
                    let is_close = canvas.is_crossed(middle - half - ROOM, middle + half + ROOM);
                    let cost = cost + if is_close { 0.8 } else { 0.0 };
                    let way = (middle - anchor).normalize_or_zero();
                    let exit = (half / way.abs().max(DVec2::splat(1e-9))).min_element();
                    let end = middle - way * (exit + 0.6);
                    let (low, high) = (middle - half - INSIDE, middle + half + INSIDE);
                    let is_in_row = canvas.is_in_row(low, high);
                    let is_over_row = canvas.is_over_row(anchor, end);
                    // Rather beyond the end of a row of dimensions, or with a line through one, than no number, if one
                    // belongs there.
                    if canvas.is_between_ends(low, high)
                        || self.if_room && (is_in_row || is_over_row)
                        || canvas.hits_text(anchor, end)
                    {
                        continue;
                    }
                    let cost = cost + if is_over_row { 10.0 } else { 0.0 };
                    let cost = cost + if is_in_row { 20.0 } else { 0.0 };
                    // Better beside all parts than on another one.
                    let point = self.block.model(self.at, middle);
                    let on_part = picture.part_at(point, budget)?.is_some();
                    let cost = cost + if on_part { 2.5 } else { 0.0 };
                    if best.is_none_or(|best| cost < best.0) {
                        best = Some((cost, middle, anchor, end));
                    }
                }
            }
        }
        let Some((_, middle, anchor, end)) = best else {
            return Ok(false);
        };
        canvas.lead(anchor, end, None);
        write(canvas, middle, half, false, &name.text);
        Ok(true)
    }
}

fn write(canvas: &mut Canvas<'_>, middle: DVec2, half: DVec2, upright: bool, text: &str) {
    let at = if upright {
        middle + DVec2::new(half.x, -half.y)
    } else {
        middle - half
    };
    canvas.text(at, upright, LABEL, true, text);
}

/// Shares of a length, the middle first and then alternately to both sides.
fn shares(length: f64, step: f64) -> Vec<f64> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped first"
    )]
    let steps = (length / step / 2.0).clamp(2.0, 20.0) as u32;
    let mut shares = vec![0.5];
    for index in 1..=steps {
        let shift = 0.5 * f64::from(index) / f64::from(steps + 1);
        shares.extend([0.5 - shift, 0.5 + shift]);
    }
    shares
}
