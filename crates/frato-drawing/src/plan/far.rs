//! A last place for a text that finds none near its view: farther away, where the sheet is empty.

use std::cell::OnceCell;

use frato_geom::DVec2;

use super::drawn::led_quickly;
use crate::canvas::Canvas;
use crate::hidden::span_in;

/// So far such a text stands from what it is about at most, on the paper.
const FARTHEST: f64 = 150.0;
/// The line begins at so many places at most.
const MOST_TIPS: usize = 8;
/// Around the text.
const ROOM: DVec2 = DVec2::new(1.8, 0.9);

/// Where the texts of a view may stand if there is no room beside it.
pub(crate) struct Far<'a> {
    /// The part of the sheet for views.
    pub(crate) page: (DVec2, DVec2),
    /// The other views with their dimensions. A text in one of them would be taken for one of its own.
    pub(crate) others: Vec<(DVec2, DVec2)>,
    /// Of the whole sheet, made for the first text that is looked for.
    pub(crate) taken: &'a OnceCell<Taken>,
}

impl Far<'_> {
    pub(crate) fn taken(&self, canvas: &Canvas<'_>) -> &Taken {
        self.taken.get_or_init(|| Taken::of(canvas, self.page))
    }

    /// The middle of a text of this half size with the line to one of these places, beginning so far beyond it.
    pub(crate) fn find(
        &self,
        canvas: &mut Canvas<'_>,
        half: DVec2,
        tips: &[DVec2],
        clear: f64,
    ) -> Option<[DVec2; 3]> {
        let taken = self.taken(canvas);
        let near = canvas.area();
        canvas.keep_inside(self.page.0, self.page.1);
        let has_room = |middle: DVec2| {
            let (low, high) = (middle - half - ROOM, middle + half + ROOM);
            let touches = |(a, b): &(DVec2, DVec2)| low.cmplt(*b).all() && a.cmplt(high).all();
            !self.others.iter().any(touches)
                && canvas.is_free(low, high)
                && !canvas.is_crossed(low, high)
                && !canvas.is_in_row(low, high)
        };
        let step = tips.len().div_ceil(MOST_TIPS).max(1);
        let some = tips.iter().step_by(step);
        let places: Vec<(DVec2, DVec2)> = some.map(|tip| (*tip, DVec2::ZERO)).collect();
        let is_taken = |middle: DVec2| taken.is_in(middle - half - ROOM, middle + half + ROOM);
        let found = led_quickly(
            canvas,
            half,
            &places,
            (FARTHEST, clear),
            (&is_taken, &has_room),
        );
        canvas.keep_inside(near.0, near.1);
        found.map(|(middle, tip, end)| [middle, tip, end])
    }
}

/// Size of the squares of [`Taken`]. A box for a text is higher than two of them, so there is always one within it.
const SQUARE: f64 = 1.0;
/// So far within a square something has to be to count, for a place on its edge may be one beside it.
const WITHIN: f64 = 1e-6;
/// Most squares along one side: a sheet is not longer than a few metres.
const MOST_SQUARES: usize = 4_000;

/// The small squares of a sheet with a line or a text in them. A box around one of them is not
/// empty, and that is known at once. What is drawn later is not in here, so any other box has to be looked at.
pub(crate) struct Taken {
    low: DVec2,
    size: [usize; 2],
    /// How many are taken left of and below each corner, one row of corners after the other.
    before: Vec<u32>,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "`as` saturates at zero"
)]
fn whole(value: f64) -> usize {
    value as usize
}

#[expect(clippy::cast_precision_loss, reason = "a few thousand")]
fn millimetres(count: usize) -> f64 {
    count as f64 * SQUARE
}

impl Taken {
    fn of(canvas: &Canvas<'_>, (low, high): (DVec2, DVec2)) -> Self {
        let size = ((high - low) / SQUARE).to_array();
        let size = size.map(|own| whole(own).min(MOST_SQUARES));
        let mut own = Self {
            low,
            size,
            before: vec![0; (size[0] + 1) * (size[1] + 1)],
        };
        for line in &canvas.sheet.lines {
            for (a, b) in line.points.iter().zip(line.points.iter().skip(1)) {
                own.take_line(*a - low, *b - low);
            }
        }
        let texts = canvas.sheet.texts.iter().map(crate::sheet::Text::bounds);
        for (from, to) in texts {
            own.take_box(from - low, to - low);
        }
        // Each corner knows the squares of its own row and all below it.
        let columns = size[0] + 1;
        for row in 1..=size[1] {
            let (below, rest) = own.before.split_at_mut(row * columns);
            let below = below.iter().skip((row - 1) * columns);
            let mut in_row = 0;
            for (corner, below) in rest.iter_mut().take(columns).zip(below) {
                in_row += *corner;
                *corner = in_row + below;
            }
        }
        own
    }

    fn take(&mut self, column: usize, row: usize) {
        if column < self.size[0] && row < self.size[1] {
            let corner = (row + 1) * (self.size[0] + 1) + column + 1;
            if let Some(own) = self.before.get_mut(corner) {
                *own = 1;
            }
        }
    }

    /// The squares from the one with `low` to that with `high`.
    fn between(&self, low: f64, high: f64, axis: usize) -> std::ops::Range<usize> {
        let end = if high < 0.0 {
            0
        } else {
            whole(high / SQUARE) + 1
        };
        let most = self.size.get(axis).copied().unwrap_or_default();
        whole(low / SQUARE)..end.min(most)
    }

    fn take_line(&mut self, a: DVec2, b: DVec2) {
        for row in self.between(a.y.min(b.y), a.y.max(b.y), 1) {
            // The piece of the line in this row of squares.
            let foot = millimetres(row);
            let low = DVec2::new(a.x.min(b.x) - 1.0, foot);
            let high = DVec2::new(a.x.max(b.x) + 1.0, foot + SQUARE);
            let Some((from, to)) = span_in(a, b, low, high) else {
                continue;
            };
            let [from, to] = [from, to].map(|share| a.lerp(b, share).x);
            for column in self.between(from.min(to), from.max(to), 0) {
                let low = DVec2::new(millimetres(column), foot);
                if span_in(a, b, low + WITHIN, low + SQUARE - WITHIN).is_some() {
                    self.take(column, row);
                }
            }
        }
    }

    fn take_box(&mut self, low: DVec2, high: DVec2) {
        let (low, high) = (low + WITHIN, high - WITHIN);
        if low.cmpge(high).any() {
            return;
        }
        for row in self.between(low.y, high.y, 1) {
            for column in self.between(low.x, high.x, 0) {
                self.take(column, row);
            }
        }
    }

    /// Whether a square that is taken lies within a box as a whole. False says nothing.
    pub(crate) fn is_in(&self, low: DVec2, high: DVec2) -> bool {
        let first = ((low - self.low) / SQUARE).ceil().max(DVec2::ZERO);
        let last = ((high - self.low) / SQUARE).floor();
        if last.cmple(first).any() {
            return false;
        }
        let [left, lower] = first.to_array().map(whole);
        let [right, upper] = last.to_array().map(whole);
        let (right, upper) = (right.min(self.size[0]), upper.min(self.size[1]));
        let at = |column: usize, row: usize| {
            let corner = self.before.get(row * (self.size[0] + 1) + column);
            corner.copied().unwrap_or_default()
        };
        left < right
            && lower < upper
            && at(right, upper) + at(left, lower) > at(left, upper) + at(right, lower)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::{LineKind, Sheet};
    use crate::words::Faces;

    const SIZE: DVec2 = DVec2::new(420.0, 297.0);
    /// Of a part number.
    const HALF: DVec2 = DVec2::new(4.0, 1.1);

    /// A sheet with lines 3 mm from each other, level and slanting, as far as `right`.
    fn dense(faces: &Faces, right: f64) -> Canvas<'_> {
        let sheet = Sheet::blank(SIZE, 1.0, String::new(), String::new());
        let mut canvas = Canvas::new(sheet, faces);
        for step in 0..99 {
            let up = 3.0 * f64::from(step) + 0.5;
            let ends = |by: f64| vec![DVec2::new(0.0, up), DVec2::new(right, up + by)];
            canvas.line(LineKind::Visible, ends(0.0));
            canvas.line(LineKind::Visible, ends(40.0));
        }
        canvas
    }

    /// Twenty numbers of a view look for a place far off: how many find one, and how much was looked at for it.
    fn search(canvas: &mut Canvas<'_>) -> (usize, usize) {
        let taken = OnceCell::new();
        let far = Far {
            page: (DVec2::ZERO, SIZE),
            others: Vec::new(),
            taken: &taken,
        };
        let mut found = 0;
        for index in 0..20 {
            let tip = DVec2::new(200.0, 50.0 + 10.0 * f64::from(index));
            let tips = [0.0, 5.0, 10.0, 15.0, 20.0].map(|by| tip + DVec2::X * by);
            if let Some([middle, ..]) = far.find(canvas, HALF, &tips, 0.0) {
                canvas.text(middle - HALF, false, 2.2, true, "1234");
                found += 1;
            }
        }
        (found, canvas.steps.get())
    }

    /// Each number asked every line around 11 000 places once, and the plan of a house took three times as long.
    #[test]
    fn a_dense_sheet_does_not_cost_a_long_search_for_each_number() {
        let faces = Faces::load().unwrap();
        // No box as high as a number is empty anywhere, and that is known without looking at one line.
        assert_eq!(search(&mut dense(&faces, SIZE.x)), (0, 0));
        // On the right 100 mm are empty and all find a place there. The way to it crosses about 40 cells with 60 lines each,
        // for some twenty places: 50 000 for each number. All cells around such a way would be ten times as many.
        let (found, steps) = search(&mut dense(&faces, 320.0));
        assert_eq!(found, 20);
        assert!(steps < 20 * 50_000, "{steps}");
    }

    /// What is taken may leave nothing out: no box that is empty may count as taken.
    #[test]
    fn what_is_taken_is_never_an_empty_box() {
        let faces = Faces::load().unwrap();
        let mut canvas = dense(&faces, 150.0);
        canvas.text(DVec2::new(200.3, 100.7), false, 5.0, true, "Text");
        canvas.line(
            LineKind::Dimension,
            vec![DVec2::new(400.0, 10.0), DVec2::new(180.0, 290.0)],
        );
        let page = (DVec2::new(10.4, 5.2), SIZE);
        let taken = Taken::of(&canvas, page);
        let mut count = [0; 2];
        for column in 0..300 {
            for row in 0..200 {
                let low = page.0 + DVec2::new(f64::from(column), f64::from(row)) * 1.37;
                let high = low + DVec2::new(8.6, 4.0);
                let is_empty = canvas.is_free(low, high) && !canvas.is_crossed(low, high);
                let is_taken = taken.is_in(low, high);
                assert!(!(is_empty && is_taken), "{low}");
                count[usize::from(is_taken)] += 1;
            }
        }
        // Both happen often.
        assert!(count.iter().all(|own| *own > 10_000), "{count:?}");
    }

    /// Only the cells on the way of a line are asked, and every text and line on it is found all the same.
    #[test]
    fn a_line_meets_all_that_lies_on_its_way() {
        let faces = Faces::load().unwrap();
        let mut canvas = dense(&faces, 150.0);
        for index in 0..12 {
            let at = DVec2::new(
                160.3 + 20.0 * f64::from(index),
                7.7 + 23.0 * f64::from(index),
            );
            canvas.text(at, index % 2 == 0, 5.0, true, "Text");
        }
        let mut count = [0; 2];
        for turn in 0..360 {
            let way = DVec2::from_angle(std::f64::consts::TAU / 360.0 * f64::from(turn));
            for from in [DVec2::new(200.0, 150.0), DVec2::new(330.0, 200.0)] {
                let to = (from + way * 190.0).clamp(DVec2::ONE, SIZE - 1.0);
                let mut texts = canvas.sheet.texts.iter().map(crate::sheet::Text::bounds);
                let is_hit = texts.any(|(low, high)| crate::hidden::crosses(from, to, low, high));
                assert_eq!(canvas.hits_text(from, to), is_hit, "{from} {to}");
                let side = |p: DVec2, q: DVec2, at: DVec2| (q - p).perp_dot(at - p) > 0.0;
                let lines = canvas.sheet.lines.iter().filter(|line| {
                    let [a, b] = [line.points[0], line.points[1]];
                    side(a, b, from) != side(a, b, to) && side(from, to, a) != side(from, to, b)
                });
                let lines = lines.count();
                assert_eq!(canvas.crossings(from, to), lines, "{from} {to}");
                count[usize::from(is_hit)] += 1;
            }
        }
        assert!(count.iter().all(|own| *own > 50), "{count:?}");
    }
}
