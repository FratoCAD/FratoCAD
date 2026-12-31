//! The small part list beside the title block.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use frato_geom::DVec2;

use super::picture::Placed;
use crate::canvas::Canvas;
use crate::old::{PartState, count_states};
use crate::row::Blank;
use crate::sheet::{Language, LineKind};
use crate::words::{Faces, Words, clean, number, whole_length};

/// Height of a row and of its text.
const ROW: f64 = 3.9;
const TEXT: f64 = 1.8;
const HEADER: f64 = 1.4;
/// A block of columns is at least this wide.
const LEAST_WIDTH: f64 = 118.0;
const APART: f64 = 5.0;
/// What a text keeps free of the width of its column.
const PADDING: f64 = 1.5;
/// The same with remarks.
const LEAST_WITH_REMARKS: f64 = 150.0;
/// The same for parts of which none is to be made: their quantity says how many are old.
const SHARES_WITH_STATES: [f64; 6] = [0.11, 0.14, 0.27, 0.28, 0.20, 0.0];
const SHARES_WITH_BOTH: [f64; 6] = [0.08, 0.11, 0.21, 0.22, 0.16, 0.22];
/// Number, quantity, name, size, material, and the remark if one of the parts has any.
const SHARES: [f64; 6] = [0.11, 0.08, 0.29, 0.30, 0.22, 0.0];
const SHARES_WITH_REMARKS: [f64; 6] = [0.08, 0.06, 0.23, 0.23, 0.17, 0.23];

#[derive(Clone)]
struct Entry {
    number: String,
    count: String,
    /// What of them is not to be made, on a line of its own that stays with the row.
    below: Option<String>,
    name: String,
    size: String,
    material: String,
    remark: String,
}

impl Entry {
    fn lines(&self) -> usize {
        1 + usize::from(self.below.is_some())
    }
}

/// One row for equal parts.
pub(crate) struct PartList {
    entries: Vec<Entry>,
    /// Also on a page without any, so that all have the same columns.
    has_remarks: bool,
    has_states: bool,
}

impl PartList {
    pub(crate) fn new(parts: &[Placed], language: Language, words: &Words) -> Self {
        let mut rows: BTreeMap<[String; 5], Vec<PartState>> = BTreeMap::new();
        for placed in parts.iter().filter(|placed| !placed.part.around) {
            let part = &placed.part;
            let size = match part.size.as_str() {
                "" => size_text(placed, language),
                size => size.to_owned(),
            };
            let texts = [
                &part.part_number,
                &part.name,
                &size,
                &part.material,
                &part.remark,
            ];
            rows.entry(texts.map(|text| clean(text)))
                .or_default()
                .push(part.state);
        }
        let mut has_states = false;
        let mut entries: Vec<Entry> = rows
            .into_iter()
            .map(|([number, name, size, material, remark], states)| {
                let (new, old) = count_states(states);
                let (count, below) = old.quantity(new, words);
                has_states |= new == 0;
                Entry {
                    number,
                    count,
                    below,
                    name,
                    size,
                    material,
                    remark,
                }
            })
            .collect();
        entries.sort_by(|a, b| natural(&a.number, &b.number));
        let has_remarks = entries.iter().any(|entry| !entry.remark.is_empty());
        Self {
            entries,
            has_remarks,
            has_states,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The first rows, as many as have room in a box.
    pub(crate) fn page(&self, room: DVec2) -> Self {
        let most = self.fitting(Self::rows(room.y), self.columns(room.x), 0);
        Self {
            entries: self.entries.iter().take(most).cloned().collect(),
            has_remarks: self.has_remarks,
            has_states: self.has_states,
        }
    }

    pub(crate) fn skip(&mut self, count: usize) {
        self.entries.drain(..count.min(self.entries.len()));
    }

    /// How many rows have room below the heading.
    fn rows(height: f64) -> usize {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "paper is small"
        )]
        let rows = ((height / ROW).floor() - 1.0).max(1.0) as usize;
        rows
    }

    /// How many entries fit in columns of so many lines, with some of the last column kept free. None is parted.
    fn fitting(&self, lines: usize, columns: usize, free: usize) -> usize {
        let mut count = 0;
        for column in 1..=columns {
            let mut left = lines
                - if column == columns {
                    free.min(lines)
                } else {
                    0
                };
            for entry in self.entries.iter().skip(count) {
                let Some(rest) = left.checked_sub(entry.lines()) else {
                    break;
                };
                left = rest;
                count += 1;
            }
        }
        count
    }

    /// The fewest lines in which all entries fit in so many columns.
    fn least_lines(&self, columns: usize) -> usize {
        let all: usize = self.entries.iter().map(Entry::lines).sum();
        let mut lines = all.div_ceil(columns.max(1));
        while lines < all && self.fitting(lines, columns, 0) < self.entries.len() {
            lines += 1;
        }
        lines
    }

    fn columns(&self, width: f64) -> usize {
        let least = if self.has_remarks {
            LEAST_WITH_REMARKS
        } else {
            LEAST_WIDTH
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "paper is small"
        )]
        let columns = ((width + APART) / (least + APART)).max(1.0) as usize;
        columns
    }

    /// The height that shows every row in this width.
    pub(crate) fn height(&self, width: f64) -> f64 {
        #[expect(clippy::cast_precision_loss, reason = "at most two lines per part")]
        let rows = self.least_lines(self.columns(width)) as f64;
        (rows + 1.0) * ROW + 2.0
    }

    /// Whether numbers, quantities or sizes would be cut in this width, such as beside the title block of an upright A4.
    pub(crate) fn is_cut(&self, width: f64, faces: &Faces) -> bool {
        let (width, shares) = self.column(width);
        self.entries.iter().any(|entry| {
            let cells = [(0, &entry.number), (1, &entry.count), (3, &entry.size)];
            cells.into_iter().any(|(at, cell)| {
                let room = shares.get(at).map_or(0.0, |share| share * width) - PADDING;
                faces.width(cell, TEXT, at == 0) > room
            })
        })
    }

    /// The width of one block of columns and their shares in it.
    fn column(&self, width: f64) -> (f64, &'static [f64; 6]) {
        #[expect(clippy::cast_precision_loss, reason = "paper is small")]
        let all = self.columns(width) as f64;
        let shares = match (self.has_remarks, self.has_states) {
            (true, true) => &SHARES_WITH_BOTH,
            (true, false) => &SHARES_WITH_REMARKS,
            (false, true) => &SHARES_WITH_STATES,
            (false, false) => &SHARES,
        };
        ((width - APART * (all - 1.0)) / all, shares)
    }

    /// Says instead of the rows that they stand elsewhere.
    pub(crate) fn draw_elsewhere(
        &self,
        canvas: &mut Canvas<'_>,
        low: DVec2,
        high: DVec2,
        words: &Words,
    ) {
        canvas.sheet.unlisted = self.entries.len();
        let text = format!("{} {}", self.entries.len(), words.rows_elsewhere);
        if canvas.faces.width(&text, TEXT, false) <= high.x - low.x {
            let at = DVec2::new(low.x + 0.5, high.y - ROW + 1.0);
            canvas.text(at, false, TEXT, false, &text);
        }
    }

    /// Fills the box from the upper left. Rows without room are counted in the last one.
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, low: DVec2, high: DVec2, words: &Words) {
        let columns = self.columns(high.x - low.x);
        let rows = Self::rows(high.y - low.y);
        let (width, shares) = self.column(high.x - low.x);
        let all = self.entries.len();
        let left_out = all - self.fitting(rows, columns, 0);
        canvas.sheet.unlisted = left_out;
        // Short lists stand in even columns.
        let (shown, columns, rows) = if left_out > 0 {
            (self.fitting(rows, columns, 1), columns, rows)
        } else {
            let mut fewer = 1..columns;
            let enough = fewer.find(|few| self.fitting(rows, *few, 0) == all);
            let columns = enough.unwrap_or(columns);
            (all, columns, self.least_lines(columns))
        };
        let head = [
            words.number,
            words.count,
            words.name,
            words.measures,
            words.material,
            if self.has_remarks { words.remark } else { "" },
        ];
        let mut entries = self.entries.iter().take(shown).peekable();
        for column in 0..columns {
            #[expect(clippy::cast_precision_loss, reason = "paper is small")]
            let left = low.x + column as f64 * (width + APART);
            let mut y = high.y - ROW;
            row(
                canvas,
                DVec2::new(left, y + 1.2),
                (width, shares),
                HEADER,
                &head,
            );
            let line = |y: f64| vec![DVec2::new(left, y), DVec2::new(left + width, y)];
            canvas.line(LineKind::Dimension, line(y));
            let mut free = rows;
            while let Some(entry) = entries.next_if(|entry| entry.lines() <= free) {
                free -= entry.lines();
                y -= ROW;
                let cells = [
                    entry.number.as_str(),
                    &entry.count,
                    &entry.name,
                    &entry.size,
                    &entry.material,
                    &entry.remark,
                ];
                row(
                    canvas,
                    DVec2::new(left, y + 1.0),
                    (width, shares),
                    TEXT,
                    &cells,
                );
                canvas.line(LineKind::Dimension, line(y));
                if let Some(below) = &entry.below {
                    y -= ROW;
                    let before: f64 = shares.iter().take(2).sum();
                    let at = DVec2::new(left + before * width + 0.5, y + 1.0);
                    let room = (1.0 - before) * width - PADDING;
                    let text = canvas.faces.fit(below, TEXT, false, room);
                    if text != *below {
                        canvas.sheet.shortened_texts += 1;
                    }
                    canvas.text(at, false, TEXT, false, &text);
                    canvas.line(LineKind::Dimension, line(y));
                }
            }
            if column + 1 == columns && left_out > 0 {
                let text = format!("+ {} {}", all - shown, words.more_rows);
                let at = DVec2::new(left, y - ROW + 1.0);
                canvas.text(at, false, TEXT, false, &text);
            }
        }
    }
}

fn row(
    canvas: &mut Canvas<'_>,
    at: DVec2,
    (width, shares): (f64, &[f64; 6]),
    height: f64,
    cells: &[&str; 6],
) {
    let mut left = at.x;
    for (index, (cell, share)) in cells.iter().zip(shares).enumerate() {
        // No remarks, no column.
        if *share == 0.0 {
            continue;
        }
        let bold = index == 0 && height == TEXT;
        let room = share * width;
        let text = canvas.faces.fit(cell, height, bold, room - PADDING);
        if text != clean(cell) {
            canvas.sheet.shortened_texts += 1;
        }
        canvas.text(DVec2::new(left + 0.5, at.y), false, height, bold, &text);
        left += room;
    }
}

/// Section and length of a beam, extent and thickness of a panel. The length is that of the finished part,
/// written as on its own sheet and in the lists.
fn size_text(placed: &Placed, language: Language) -> String {
    let num = |value: f64| number(value, 1, language);
    let length = whole_length(
        placed.part.length.unwrap_or_else(|| placed.size().x),
        language,
    );
    let blank = &placed.part.blank;
    match blank {
        Blank::Rect { width, height, .. } => {
            format!("{} × {} × {length}", num(*width), num(*height))
        }
        Blank::Round { diameter, .. } => format!("Ø {} × {length}", num(*diameter)),
        Blank::Panel { thickness, .. } => {
            let size = blank.bounds().size();
            format!("{} × {} × {}", num(size.x), num(size.y), num(*thickness))
        }
    }
}

/// Orders 2 before 10, and rows without a number last.
fn natural(a: &str, b: &str) -> Ordering {
    let pieces = |text: &str| -> Vec<(u64, String)> {
        let mut pieces: Vec<(u64, String)> = Vec::new();
        let mut digits = String::new();
        for letter in text.chars() {
            if letter.is_ascii_digit() {
                digits.push(letter);
                continue;
            }
            if !digits.is_empty() {
                pieces.push((digits.parse().unwrap_or(u64::MAX), String::new()));
                digits.clear();
            }
            match pieces.last_mut() {
                Some((u64::MAX, word)) if !word.is_empty() => word.push(letter),
                _ => pieces.push((u64::MAX, letter.to_string())),
            }
        }
        if !digits.is_empty() {
            pieces.push((digits.parse().unwrap_or(u64::MAX), String::new()));
        }
        pieces
    };
    a.is_empty()
        .cmp(&b.is_empty())
        .then_with(|| pieces(a).cmp(&pieces(b)))
        .then_with(|| a.cmp(b))
}
