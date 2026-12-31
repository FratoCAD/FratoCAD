//! Texts that somebody wrote, and notes with a line to what they are about.

use frato_geom::DVec2;
use serde::{Deserialize, Serialize};

use super::super::fasteners::free;
use super::super::picture::Placed;
use super::{Ground, Own, OwnSign, SignKind};
use crate::canvas::{Canvas, circle};
use crate::chain::FIGURE;
use crate::layout::rectangle;
use crate::row::Blank;
use crate::sheet::{Language, LineKind, Oddity};
use crate::table::Side;
use crate::things::{Moves, ThingKind};
use crate::title_data::TitleField;
use crate::words::{number, whole_length};

/// From one line of a text to the next, in heights of its capitals.
const ROW: f64 = 1.7;
/// The line of a note ends in a level piece this long, and so far from the text, in mm on the paper.
const SHOULDER: f64 = 2.0;
const BESIDE: f64 = 0.8;
/// From a text to its frame, and to the lines that end beside it.
const FRAME: f64 = 1.2;
const AROUND: f64 = 0.4;
/// Longest name of a field between its braces.
const LONGEST_FIELD: usize = 40;
/// Up to so many bytes of a line, fields are filled in.
const FULL: usize = 1000;
/// The scale bar has this many pieces.
const PIECES: u32 = 5;

/// How a text looks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OwnLetters {
    /// The height of a capital in mm on the paper.
    pub height: f64,
    #[serde(default)]
    pub is_bold: bool,
    /// To be read from the right. A note is always level.
    #[serde(default)]
    pub is_upright: bool,
    /// Which end of the lines stands at the place of the text.
    #[serde(default)]
    pub side: Side,
    #[serde(default)]
    pub is_framed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnText {
    /// On the base line of its first line, as [`OwnShape::points`](super::OwnShape::points).
    pub at: DVec2,
    /// Its lines, with a line break between them. Fields stand in braces, such as `{scale}`.
    pub text: String,
    pub letters: OwnLetters,
}

/// What stands at the end of the line of a note.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnTip {
    #[default]
    Arrow,
    Dot,
    Plain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OwnNote {
    /// As [`OwnText::at`]. None if what it was about is gone.
    pub tip: Option<DVec2>,
    /// From the tip to the end of the line at the text, in mm on the paper.
    pub by: DVec2,
    pub text: String,
    pub letters: OwnLetters,
    pub end: OwnTip,
}

/// What the fields in a text say.
pub(super) struct Fields<'a> {
    /// Those of the whole sheet.
    pub(super) sheet: &'a dyn Fn(&TitleField) -> Option<String>,
    /// The scale of the view that the text belongs to.
    pub(super) scale: Option<f64>,
    /// The part a note is about.
    pub(super) part: Option<&'a Placed>,
    pub(super) language: Language,
}

impl Fields<'_> {
    fn value(&self, name: &str) -> Option<String> {
        let name = name.trim().to_lowercase();
        if let Some(text) = self.part.and_then(|part| self.of_part(part, &name)) {
            return Some(text);
        }
        let field = TitleField::of_word(&name)?;
        if let (TitleField::Scale, Some(scale)) = (&field, self.scale) {
            return Some(format!("1:{}", number(scale, 1, self.language)));
        }
        (self.sheet)(&field)
    }

    fn of_part(&self, placed: &Placed, name: &str) -> Option<String> {
        let num = |value: f64| number(value, 1, self.language);
        let part = &placed.part;
        Some(match name {
            // As in the lists.
            "part" | "teil" | "bauteil" if part.name.trim().is_empty() => format!("#{}", part.id),
            "part" | "teil" | "bauteil" => part.name.clone(),
            "part_number" | "part number" | "teilenummer" => part.part_number.clone(),
            "size" | "abmessung" => match &part.blank {
                Blank::Rect { width, height, .. } => format!("{} × {}", num(*width), num(*height)),
                Blank::Round { diameter, .. } => format!("Ø {}", num(*diameter)),
                Blank::Panel { thickness, .. } => {
                    let size = part.blank.bounds().size();
                    format!("{} × {} × {}", num(size.x), num(size.y), num(*thickness))
                }
            },
            "length" | "länge" => {
                let length = part.length.unwrap_or_else(|| placed.size().x);
                whole_length(length, self.language)
            }
            "material" => part.material.clone(),
            _ => return None,
        })
    }

    /// The lines of a text with the values of its fields, and what is odd in it.
    fn lines(&self, canvas: &mut Canvas<'_>, own: u64, text: &str, is_bold: bool) -> Vec<String> {
        let mut lines = Vec::new();
        for line in text.lines() {
            let mut out = String::new();
            let mut rest = line;
            while let Some((before, after)) = rest.split_once('{') {
                out.push_str(before);
                let field = after.split_once('}');
                let field = field.filter(|(name, _)| {
                    !name.contains('{') && name.chars().count() <= LONGEST_FIELD
                });
                let Some((name, after)) = field else {
                    out.push('{');
                    rest = after;
                    continue;
                };
                // So many long values have no room on any paper, and that they are missing is told.
                let value = self
                    .value(name)
                    .filter(|value| out.len() + value.len() <= FULL);
                if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
                    out.push_str(&value);
                } else {
                    out.push_str(&format!("{{{name}}}"));
                    let odd = Oddity::Field(name.to_owned());
                    canvas.sheet.odd.push((own, odd));
                }
                rest = after;
            }
            out.push_str(rest);
            let plain: String = out
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            lines.push(plain.trim_end().to_owned());
        }
        let face = canvas.faces.face(is_bold);
        let mut lacking: Vec<char> = Vec::new();
        for letter in lines.iter().flat_map(|line| line.chars()) {
            if face.glyph(letter).0 == 0 && !lacking.contains(&letter) && lacking.len() < 10 {
                lacking.push(letter);
            }
        }
        if !lacking.is_empty() {
            let odd = Oddity::Letters(lacking.into_iter().collect());
            canvas.sheet.odd.push((own, odd));
        }
        lines
    }
}

/// Writes the lines of a text, and a frame around them. Lines that are there already end beside it.
fn write(
    canvas: &mut Canvas<'_>,
    at: DVec2,
    lines: &[String],
    letters: OwnLetters,
    (is_upright, zoom): (bool, f64),
) {
    let height = letters.height * zoom;
    let (along, down) = if is_upright {
        (DVec2::Y, DVec2::X)
    } else {
        (DVec2::X, DVec2::NEG_Y)
    };
    let widths = lines
        .iter()
        .map(|line| canvas.faces.width(line, height, letters.is_bold));
    let widths: Vec<f64> = widths.collect();
    let widest = widths.iter().copied().fold(0.0, f64::max);
    let share = match letters.side {
        Side::Left => 0.0,
        Side::Middle => 0.5,
        Side::Right => 1.0,
    };
    let mut starts = Vec::with_capacity(lines.len());
    let mut row = at;
    for width in &widths {
        starts.push(row - along * *width * share);
        row += down * height * ROW;
    }
    let first = at - along * widest * share;
    let last = row - down * height * ROW;
    let ends = [
        first - down * height,
        first + along * widest,
        last,
        last + along * widest,
    ];
    let whole = ends.into_iter().map(|at| (at, at));
    let whole = whole.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
    let (low, high) = whole.unwrap_or_default();
    if letters.is_framed {
        let room = FRAME * zoom;
        canvas.clear(low - room, high + room);
        canvas.line(LineKind::Dimension, rectangle(low - room, high + room));
    } else {
        for (start, width) in starts
            .iter()
            .zip(&widths)
            .filter(|(_, width)| **width > 0.0)
        {
            let (from, to) = (*start, *start + along * *width - down * height);
            let room = AROUND * zoom;
            canvas.clear(from.min(to) - room, from.max(to) + room);
        }
    }
    for (start, line) in starts.into_iter().zip(lines) {
        canvas.text(start, is_upright, height, letters.is_bold, line);
    }
}

impl OwnText {
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        ground: Ground<'_>,
        fields: &Fields<'_>,
    ) {
        let thing = canvas.begin_own(own.id, ThingKind::OwnText, Moves::Freely, &own.parts);
        let at = ground.place(self.at);
        canvas.measured(thing, vec![at]);
        let letters = self.letters;
        let lines = fields.lines(canvas, own.id, &self.text, letters.is_bold);
        write(
            canvas,
            at,
            &lines,
            letters,
            (letters.is_upright, ground.zoom),
        );
    }
}

impl OwnNote {
    /// Nothing is drawn if what it is about is gone.
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        ground: Ground<'_>,
        fields: &Fields<'_>,
    ) -> Option<()> {
        let tip = ground.place(self.tip?);
        let zoom = ground.zoom;
        let thing = canvas.begin_own(own.id, ThingKind::OwnNote, Moves::Freely, &own.parts);
        let end = tip + self.by * zoom;
        canvas.measured(thing, vec![tip, end]);
        let letters = self.letters;
        let lines = fields.lines(canvas, own.id, &self.text, letters.is_bold);
        let is_left = self.by.x < 0.0;
        let out = if is_left { DVec2::NEG_X } else { DVec2::X };
        let shoulder = end + out * SHOULDER * zoom;
        let line = vec![tip, end, shoulder];
        match self.end {
            OwnTip::Arrow => canvas.arrow(tip, (tip - end).normalize_or_zero()),
            OwnTip::Dot => canvas.dot(tip),
            OwnTip::Plain => {}
        }
        canvas.line(LineKind::Dimension, line);
        let letters = OwnLetters {
            side: if is_left { Side::Right } else { Side::Left },
            ..letters
        };
        // The level piece meets the middle of the first line, or the frame around all of them.
        let room = if letters.is_framed { FRAME } else { BESIDE };
        let beside = shoulder + out * room * zoom;
        let at = beside - DVec2::Y * letters.height * zoom / 2.0;
        write(canvas, at, &lines, letters, (false, zoom));
        Some(())
    }
}

impl OwnSign {
    pub(super) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        own: &Own,
        ground: Ground<'_>,
        (scale, fields): (f64, &Fields<'_>),
    ) {
        let thing = canvas.begin_own(own.id, ThingKind::OwnSign, Moves::Freely, &own.parts);
        let at = ground.place(self.at);
        let mut points = vec![at];
        let size = self.size * ground.zoom;
        match self.kind {
            SignKind::North(way) => {
                north_arrow(canvas, at, way, size / 2.0);
            }
            SignKind::Scale => {
                scale_bar(canvas, at, size, (scale, ground.zoom), fields.language);
            }
            SignKind::Fastener {
                own: kind,
                diameter,
                to,
            } => {
                let to = to.map(|to| ground.place(to));
                points.extend(to);
                let width = diameter / scale * ground.zoom;
                let half = free(canvas, kind, (at, to), (width, ground.zoom));
                if !self.text.is_empty() {
                    let lines = fields.lines(canvas, own.id, &self.text, false);
                    self.beside(canvas, &lines, (at, to.unwrap_or(at)), (half, ground.zoom));
                }
            }
        }
        canvas.measured(thing, points);
    }

    /// Writes beside the middle of a fastener: above one that lies, else at its right.
    fn beside(
        &self,
        canvas: &mut Canvas<'_>,
        lines: &[String],
        (at, to): (DVec2, DVec2),
        (half, zoom): (f64, f64),
    ) {
        let across = (to - at).try_normalize().map_or(DVec2::X, DVec2::perp);
        let is_lying = across.y.abs() > across.x.abs();
        let way = if is_lying { across.y } else { across.x };
        let place = at.midpoint(to) + across * way.signum() * (half + BESIDE * zoom);
        let letters = OwnLetters {
            height: FIGURE,
            is_bold: false,
            is_upright: false,
            side: if is_lying { Side::Middle } else { Side::Left },
            is_framed: false,
        };
        let more = f64::from(u16::try_from(lines.len().saturating_sub(1)).unwrap_or(u16::MAX));
        let up = if is_lying {
            more * ROW
        } else {
            more * ROW / 2.0 - 0.5
        };
        write(
            canvas,
            place + DVec2::Y * up * FIGURE * zoom,
            lines,
            letters,
            (false, zoom),
        );
    }
}

/// A bar of so many equal pieces, as long as `size` has room for with a round length in the building.
fn scale_bar(
    canvas: &mut Canvas<'_>,
    at: DVec2,
    size: f64,
    (scale, zoom): (f64, f64),
    language: Language,
) {
    // One millimetre of the canvas in the building.
    let real = scale / zoom;
    let pieces = f64::from(PIECES);
    let most = (size / pieces * real).max(1.0);
    let ten = 10f64.powf(most.log10().floor());
    let piece = [5.0, 2.0, 1.0].into_iter().map(|share| share * ten);
    let piece = piece.into_iter().find(|piece| *piece <= most * 1.000_001);
    let piece = piece.unwrap_or(ten);
    let (unit, name) = match piece * pieces {
        whole if whole >= 1000.0 => (1000.0, "m"),
        whole if whole >= 10.0 => (10.0, "cm"),
        _ => (1.0, "mm"),
    };
    let (long, high) = (piece / real, 1.2 * zoom);
    canvas.line(
        LineKind::Dimension,
        rectangle(at, at + DVec2::new(long * pieces, high)),
    );
    let height = 2.0 * zoom;
    let mut free = f64::MIN;
    for index in 0..=PIECES {
        let place = at + DVec2::X * long * f64::from(index);
        if index % 2 == 0 && index < PIECES {
            let end = place + DVec2::new(long, high);
            let corners = rectangle(place, end).into_iter().take(4);
            canvas.fill(corners.collect());
        }
        let is_last = index == PIECES;
        let value = number(piece * f64::from(index) / unit, 3, language);
        let half = canvas.faces.width(&value, height, false) / 2.0;
        let last = number(piece * pieces / unit, 3, language);
        let last = canvas.faces.width(&last, height, false) / 2.0;
        // The last value has the unit and comes first where there is no room for all.
        let before_last = at.x + long * pieces - last - 1.0;
        if is_last || place.x - half > free && (place.x + half < before_last) {
            let text = if is_last {
                format!("{value} {name}")
            } else {
                value
            };
            let above = DVec2::new(-half, high + 0.8 * zoom);
            canvas.text(place + above, false, height, false, &text);
            free = place.x + half + 1.0;
        }
    }
}

/// The arrow to the north, in a square whose sides are twice `half`.
pub(crate) fn north_arrow(canvas: &mut Canvas<'_>, middle: DVec2, north: DVec2, half: f64) {
    let one = half / 7.0;
    let (foot, tip) = (middle - north * 6.0 * one, middle + north * 3.0 * one);
    canvas.line(LineKind::Edge, vec![foot, tip]);
    canvas.arrow(tip, north);
    canvas.line(
        LineKind::Dimension,
        circle(middle - north * 1.5 * one, 2.5 * one),
    );
    let height = crate::chain::FIGURE * one;
    let size = DVec2::new(canvas.faces.width("N", height, false), height);
    let at = middle + north * 5.2 * one - size / 2.0;
    canvas.text(at, false, height, false, "N");
}
