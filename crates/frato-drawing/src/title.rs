//! The title block: a table in the lower right corner, its fields in rows as the [`TitleForm`] says.

use frato_geom::DVec2;

use crate::canvas::Canvas;
use crate::chain::FIGURE;
use crate::error::{DrawingError, Result};
use crate::layout::SheetSettings;
use crate::old::OldParts;
use crate::row::{Blank, PartRow};
use crate::sheet::{Language, LineKind, Orientation, Sheet, Text};
use crate::title_data::{Firm, ProjectText, TitleField, TitleForm, TitleKind};
use crate::words::{Faces, LONGEST, Words, clean, number, whole_length};

/// The strip under the views is at least so high, whatever the block: the views of the ends need the room.
pub(crate) const STRIP: f64 = 46.0;
const LABEL: f64 = 1.4;
const VALUE: f64 = 2.3;
/// The sizes a text goes through that does not fit on one line, down to that of the labels.
const SMALLER: [f64; 6] = [2.8, VALUE, 2.0, 1.8, 1.6, LABEL];

/// The letters of a block. Each list begins with the usual size and goes down to the smallest.
struct Letters {
    label: &'static [f64],
    /// On one line, usual and large.
    value: &'static [f64],
    large: &'static [f64],
    /// In lines, where one line has no room.
    broken: &'static [f64],
    broken_large: &'static [f64],
    firm: &'static [f64],
    address: &'static [f64],
    change: &'static [f64],
    /// What the label and the margins leave of the height of a field to lines.
    above: f64,
    /// Under a value on one line, usual and large.
    under: [f64; 2],
    /// The height of the headings of the table of changes, and of one of its rows.
    table: [f64; 2],
}

const WORKSHOP: Letters = Letters {
    label: &[LABEL],
    value: &[VALUE],
    large: &[4.2, 3.4, 2.8, VALUE],
    broken: &[VALUE, 2.0, 1.8, 1.6, LABEL],
    broken_large: &SMALLER,
    firm: &[3.4, 2.8, VALUE],
    address: &[2.0, 1.8, 1.6, LABEL],
    change: &[1.8, 1.6, LABEL],
    above: 3.6,
    under: [1.2, 2.2],
    table: [3.2, 3.9],
};

/// An authority reads a copy of a copy: nothing below 2 mm, but for what is too long.
const PERMIT: Letters = Letters {
    label: &[2.0, 1.8],
    value: &[2.8, 2.5],
    large: &[4.2, 3.4],
    broken: &[2.5, 2.2, 2.0, 1.8],
    broken_large: &[3.4, 2.8, 2.5, 2.2, 2.0, 1.8],
    firm: &[3.4, 2.8, 2.5, 2.2, 2.0, 1.8],
    address: &[2.2, 2.0, 1.8],
    change: &[2.0, 1.8],
    above: 4.6,
    under: [1.2, 1.6],
    table: [4.4, 4.4],
};

impl Letters {
    fn of(kind: TitleKind) -> &'static Self {
        match kind {
            TitleKind::Part | TitleKind::Plan => &WORKSHOP,
            TitleKind::Permit => &PERMIT,
        }
    }

    fn least(&self) -> f64 {
        self.label.last().copied().unwrap_or(LABEL)
    }

    fn height_of_table(&self, changes: usize) -> f64 {
        let [headings, change] = self.table;
        headings + f64::from(u32::try_from(changes).unwrap_or(u32::MAX)) * change
    }
}
/// From one line to the next, as a multiple of the height of the letters: under a label, and where there is room.
const PITCH: f64 = 1.35;
const WIDE_PITCH: f64 = 1.5;
/// What has to be free beside two columns, for the part list or the views of the ends.
const BESIDE: f64 = 110.0;
/// Beside a text in its cell.
const ASIDE: f64 = 1.5;
/// A logo gets at least so much of its row.
const LEAST_LOGO: f64 = 8.0;
/// The most rows of the table of changes.
const MOST_CHANGES: usize = 5;
/// A logo is not drawn coarser than with so many dots per inch.
const COARSEST: f64 = 72.0;

/// The rows that are drawn, once the fields without anything to show are gone.
pub(crate) struct Block<'a> {
    kind: TitleKind,
    /// The width of one column.
    column: f64,
    /// Whether something had to go to make room for the drawing.
    pub is_cut: bool,
    /// The rows at the edge of the sheet, and those in a column left of them.
    rows: Vec<Row<'a>>,
    beside: Vec<Row<'a>>,
}

struct Row<'a> {
    height: f64,
    large: bool,
    /// The fields in each place from the top, with its share of the width in millimetres.
    cells: Vec<(Vec<&'a TitleField>, f64)>,
    /// How many changes the table shows, in the row that is one.
    changes: usize,
}

impl Row<'_> {
    fn fields(&self) -> impl Iterator<Item = &TitleField> {
        self.cells
            .iter()
            .flat_map(|(fields, _)| fields.iter().copied())
    }

    /// How much would be lost with it; none if it has to stay.
    fn worth(&self, kind: TitleKind) -> Option<u8> {
        let mut worths = self.fields().map(|field| worth(field, kind));
        worths.try_fold(0, |most, own| Some(most.max(own?)))
    }
}

/// What goes first where a sheet has no room: the lower number. None for what every sheet has to say.
fn worth(field: &TitleField, kind: TitleKind) -> Option<u8> {
    use TitleField as F;
    if kind == TitleKind::Permit && field.is_of_permit() {
        return None;
    }
    Some(match field {
        F::Number | F::Name | F::Count | F::Material | F::Size | F::Length => return None,
        F::Project | F::Scale | F::Date | F::Content => return None,
        F::Own1 | F::Own2 | F::Own3 | F::Own4 | F::Own5 | F::Own6 | F::Other(_) => 0,
        F::ProjectRemark => 1,
        F::DrawnBy | F::CheckedBy | F::ClientSignature | F::DesignerSignature => 2,
        F::ProjectNumber | F::Client | F::Site | F::Parcel | F::Designer => 3,
        F::Logo | F::Firm | F::Address => 4,
        F::Index | F::IndexDate | F::Change | F::Changes => 5,
        F::Paper | F::File | F::Measures => 6,
        F::Group | F::Volume | F::Weight | F::State => 7,
        F::Remark => 8,
    })
}

/// A sheet as it came out with a block, and what it could not show.
pub(crate) struct Attempt {
    pub sheet: Sheet,
    /// Sides that only point to the opposite one instead of having their dimensions.
    pub brief: usize,
}

impl Attempt {
    fn lacks(&self) -> [usize; 3] {
        [self.sheet.omitted, self.sheet.unlisted, self.brief]
    }

    /// Whether everything is there that the other one shows.
    fn has_all_of(&self, other: &Self) -> bool {
        let pairs = self.lacks().into_iter().zip(other.lacks());
        pairs.into_iter().all(|(own, other)| own <= other)
    }
}

/// Draws a sheet for which the drawing comes before the block. It is drawn first as it would be if nobody had said
/// anything about project, firm and changes. With all of that the block gives way until the drawing shows everything
/// it shows without, at the same scale or the next smaller one of `scales`. `draw` draws with a block at the largest scale
/// that has room, or says [`DrawingError::DoesNotFit`] if that is smaller than one to the number it is given.
pub(crate) fn drawn_first(
    settings: &SheetSettings,
    kind: TitleKind,
    scales: &[f64],
    is_blank: impl Fn(&TitleField) -> bool,
    mut draw: impl FnMut(&Block<'_>, f64) -> Result<Attempt>,
) -> Result<Sheet> {
    let form = settings.title.form(kind);
    form.check(kind)?;
    let mut blocks = Block::all(form, settings, kind);
    let bare = SheetSettings {
        data: ProjectText::default(),
        firm: Firm::default(),
        changes: Vec::new(),
        ..settings.clone()
    };
    let mut plain = Block::all(form, &bare, kind);
    let count = |blocks: &[Block<'_>]| blocks.first().map(Block::count);
    let has_more = count(&plain) != count(&blocks);
    let found = first_drawn(&mut plain, &is_blank, |block| draw(block, f64::INFINITY))?;
    let Some(alone) = found else {
        let is_high = |block: &Block<'_>| block.strip() > least_strip(kind);
        let last = plain.last().filter(|block| is_high(block));
        let is_block = last.is_some_and(|block| draw(&block.nothing(), f64::INFINITY).is_ok());
        return Err(if is_block {
            DrawingError::TitleTooHigh
        } else {
            DrawingError::DoesNotFit
        });
    };
    if !has_more {
        return Ok(alone.sheet);
    }
    let scale = alone.sheet.scale;
    let next = scales.iter().copied().filter(|other| *other > scale);
    let smallest = next.fold(f64::INFINITY, f64::min);
    let smallest = if smallest.is_finite() {
        smallest
    } else {
        scale
    };
    let found = first_drawn(&mut blocks, &is_blank, |block| {
        let drawn = draw(block, smallest)?;
        if drawn.has_all_of(&alone) {
            Ok(drawn)
        } else {
            Err(DrawingError::DoesNotFit)
        }
    })?;
    if let Some(found) = found {
        return Ok(found.sheet);
    }
    // The rows that are left are all that a sheet has to say.
    let least = blocks.last().map(|block| draw(block, f64::INFINITY));
    match least {
        Some(Err(DrawingError::DoesNotFit)) | None => {
            let mut sheet = alone.sheet;
            sheet.is_block_cut = true;
            Ok(sheet)
        }
        Some(least) => Ok(least?.sheet),
    }
}

/// The first sheet that has room, while each of the blocks gives way as far as it can.
fn first_drawn(
    blocks: &mut [Block<'_>],
    is_blank: &impl Fn(&TitleField) -> bool,
    mut draw: impl FnMut(&Block<'_>) -> Result<Attempt>,
) -> Result<Option<Attempt>> {
    for block in blocks {
        loop {
            match draw(block) {
                Err(DrawingError::DoesNotFit) => {}
                drawn => return drawn.map(Some),
            }
            if !block.give_room(is_blank) {
                break;
            }
        }
    }
    Ok(None)
}

fn least_strip(kind: TitleKind) -> f64 {
    match kind {
        TitleKind::Part | TitleKind::Plan => STRIP,
        TitleKind::Permit => 0.0,
    }
}

fn whole(rows: &[Row<'_>]) -> f64 {
    rows.iter().map(|row| row.height).sum()
}

impl<'a> Block<'a> {
    /// In two columns if the paper has room for them.
    pub(crate) fn new(form: &'a TitleForm, settings: &SheetSettings, kind: TitleKind) -> Self {
        let (low, high) = settings.frame();
        let has_two = high.x - low.x >= 2.0 * form.width + BESIDE;
        Self::in_columns(form, settings, kind, has_two)
    }

    /// As usual, and then in one column, which leaves more of the width to a long part list.
    fn all(form: &'a TitleForm, settings: &SheetSettings, kind: TitleKind) -> Vec<Self> {
        let mut all = vec![Self::new(form, settings, kind)];
        if all.iter().any(|block| !block.beside.is_empty()) {
            all.push(Self::in_columns(form, settings, kind, false));
        }
        all
    }

    fn in_columns(
        form: &'a TitleForm,
        settings: &SheetSettings,
        kind: TitleKind,
        has_two: bool,
    ) -> Self {
        let (low, high) = settings.frame();
        // An upright sheet with holes is narrower than the widest form.
        let whole_width = form.width.min(high.x - low.x);
        let (mut rows, mut beside) = (Vec::new(), Vec::new());
        for row in &form.rows {
            let is_kept = |field: &&TitleField| {
                field.is_on(kind) && !(field.is_optional(kind) && is_empty(field, kind, settings))
            };
            let kept = row.cells.iter().map(|cell| {
                let fields: Vec<_> = cell.fields().filter(is_kept).collect();
                (fields, cell.width)
            });
            let mut cells: Vec<_> = kept.filter(|(fields, _)| !fields.is_empty()).collect();
            let whole: f64 = cells.iter().map(|(_, width)| width).sum();
            for (_, width) in &mut cells {
                *width *= whole_width / whole;
            }
            if cells.is_empty() {
                continue;
            }
            let mut fields = cells.iter().flat_map(|(fields, _)| fields);
            let is_table = fields.any(|field| **field == TitleField::Changes);
            let (height, changes) = if is_table {
                let changes = settings.changes.len().min(MOST_CHANGES);
                (Letters::of(kind).height_of_table(changes), changes)
            } else {
                (row.height, 0)
            };
            let column = if row.beside && has_two {
                &mut beside
            } else {
                &mut rows
            };
            column.push(Row {
                height,
                large: row.large,
                cells,
                changes,
            });
        }
        // Rows that are all to stand beside have nothing to stand beside.
        if rows.is_empty() {
            std::mem::swap(&mut rows, &mut beside);
        }
        Self {
            kind,
            column: whole_width,
            is_cut: false,
            rows,
            beside,
        }
    }

    /// The number of fields.
    fn count(&self) -> usize {
        let rows = self.rows.iter().chain(&self.beside);
        rows.map(|row| row.fields().count()).sum()
    }

    /// Of the higher column.
    pub(crate) fn height(&self) -> f64 {
        whole(&self.rows).max(whole(&self.beside))
    }

    /// The height of the strip that the block stands in.
    pub(crate) fn strip(&self) -> f64 {
        self.height().max(least_strip(self.kind))
    }

    /// Without any rows, to see whether the block is what leaves no room.
    fn nothing(&self) -> Self {
        Self {
            kind: self.kind,
            column: self.column,
            is_cut: false,
            rows: Vec::new(),
            beside: Vec::new(),
        }
    }

    /// Gives way until it takes less room. False if nothing can go any more.
    fn give_room(&mut self, is_blank: &impl Fn(&TitleField) -> bool) -> bool {
        let room = |block: &Self| (block.strip(), block.width());
        let before = room(self);
        while room(self) == before {
            if !self.give_way(is_blank) {
                return false;
            }
        }
        true
    }

    /// Makes the higher column lower by one step: rows without a word in them go first, then the older changes, then the
    /// rows whose loss is the least. False if nothing can go any more.
    fn give_way(&mut self, is_blank: &impl Fn(&TitleField) -> bool) -> bool {
        let kind = self.kind;
        let rows = if whole(&self.beside) > whole(&self.rows) {
            &mut self.beside
        } else {
            &mut self.rows
        };
        let blank = rows
            .iter()
            .position(|row| row.worth(kind).is_some() && row.fields().all(is_blank));
        if let Some(at) = blank {
            rows.remove(at);
            return true;
        }
        if let Some(table) = rows.iter_mut().find(|row| row.changes > 1) {
            table.changes -= 1;
            table.height = Letters::of(kind).height_of_table(table.changes);
            self.is_cut = true;
            return true;
        }
        let worths = rows.iter().enumerate();
        let worths = worths.filter_map(|(at, row)| Some((row.worth(kind)?, at)));
        // Of two that are worth the same the lower one goes first.
        let least = worths.min_by_key(|(worth, at)| (*worth, std::cmp::Reverse(*at)));
        let Some((_, at)) = least else {
            return false;
        };
        rows.remove(at);
        self.is_cut = true;
        true
    }

    pub(crate) fn width(&self) -> f64 {
        if self.beside.is_empty() {
            self.column
        } else {
            2.0 * self.column
        }
    }

    /// The line over the strip beside the block, and down to the column at the edge of the sheet if that is lower.
    pub(crate) fn border(&self, low: DVec2, right: f64, top: f64) -> Vec<DVec2> {
        let left = right - self.column;
        let mut line = vec![DVec2::new(low.x, top), DVec2::new(left, top)];
        if top > low.y + whole(&self.rows) {
            line.push(DVec2::new(left, low.y + whole(&self.rows)));
        }
        line
    }

    /// Draws the block with its lower right corner at `at`. `value` gives label and text of the fields of the sheet itself.
    pub(crate) fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        at: DVec2,
        settings: &SheetSettings,
        words: &Words,
        value: impl Fn(&TitleField) -> Option<(&'static str, String)>,
    ) {
        let left = at - DVec2::new(self.column, 0.0);
        for (at, rows) in [
            (left, &self.rows),
            (left - DVec2::new(self.column, 0.0), &self.beside),
        ] {
            if !rows.is_empty() {
                self.draw_column(canvas, at, rows, settings, words, &value);
            }
        }
    }

    fn draw_column(
        &self,
        canvas: &mut Canvas<'_>,
        at: DVec2,
        rows: &[Row<'_>],
        settings: &SheetSettings,
        words: &Words,
        value: &impl Fn(&TitleField) -> Option<(&'static str, String)>,
    ) {
        let letters = Letters::of(self.kind);
        let height = whole(rows);
        let mut top = at.y + height;
        for row in rows {
            let bottom = top - row.height;
            canvas.line(
                LineKind::Dimension,
                vec![
                    DVec2::new(at.x, bottom),
                    DVec2::new(at.x + self.column, bottom),
                ],
            );
            let text = |field: &TitleField| {
                common(field, self.kind, settings, words)
                    .or_else(|| value(field).map(|(label, text)| (label.to_owned(), text)))
                    .unwrap_or_default()
            };
            let all = widths(canvas.faces, row, letters.least(), |field| match field {
                TitleField::Logo => (0.0, String::new()),
                TitleField::Firm => (0.0, settings.firm.name.clone()),
                TitleField::Address => (0.0, settings.firm.address.join(" ")),
                _ => {
                    let (label, text) = text(field);
                    (canvas.faces.width(&label, letters.least(), false), text)
                }
            });
            let mut left = at.x;
            for ((fields, _), width) in row.cells.iter().zip(all) {
                if left > at.x {
                    canvas.line(
                        LineKind::Dimension,
                        vec![DVec2::new(left, bottom), DVec2::new(left, top)],
                    );
                }
                let parts: f64 = fields.iter().map(|field| field.part_of_height()).sum();
                let mut ceiling = top;
                for field in fields {
                    if ceiling < top {
                        let from = DVec2::new(left, ceiling);
                        let line = vec![from, DVec2::new(left + width, ceiling)];
                        canvas.line(LineKind::Dimension, line);
                    }
                    let floor = ceiling - row.height * field.part_of_height() / parts;
                    let place = (DVec2::new(left, floor), DVec2::new(left + width, ceiling));
                    let of_firm = &settings.firm;
                    match field {
                        TitleField::Logo => logo(canvas, place, settings),
                        TitleField::Firm => {
                            free(canvas, place, &[clean(&of_firm.name)], letters.firm, true);
                        }
                        TitleField::Address => {
                            let lines = of_firm.address.iter().map(|line| clean(line));
                            let lines: Vec<String> =
                                lines.filter(|line| !line.is_empty()).collect();
                            free(canvas, place, &lines, letters.address, false);
                        }
                        TitleField::Changes => {
                            changes(canvas, place, row.changes, letters, settings, words);
                        }
                        _ => cell(canvas, place, row.large, letters, &text(field)),
                    }
                    ceiling = floor;
                }
                left += width;
            }
            top = bottom;
        }
        canvas.line(
            LineKind::Frame,
            vec![
                DVec2::new(at.x, at.y),
                DVec2::new(at.x, at.y + height),
                DVec2::new(at.x + self.column, at.y + height),
            ],
        );
    }
}

/// The widths of the places. Each has its share, but room for the labels and the longest word in the smallest letters, as
/// far as that is no more than an equal part. `text` gives the width of the label, and the text.
fn widths(
    faces: &Faces,
    row: &Row<'_>,
    smallest: f64,
    text: impl Fn(&TitleField) -> (f64, String),
) -> Vec<f64> {
    let whole: f64 = row.cells.iter().map(|(_, share)| share).sum();
    let equal = whole / f64::from(u32::try_from(row.cells.len()).unwrap_or(u32::MAX));
    let of_field = |field: &&TitleField| {
        if **field == TitleField::Logo {
            return LEAST_LOGO;
        }
        let (mut label, text) = text(field);
        // The line below a quantity stays whole.
        if let Some((_, below)) = text.split_once('\n') {
            label = label.max(faces.width(below, smallest, false));
        }
        let text = clean(&text);
        let words = text.split_inclusive([' ', '-', '/']);
        let words = words.map(|word| faces.width(word.trim_end(), smallest, row.large));
        words.fold(label, f64::max) + 2.0 * ASIDE + 0.01
    };
    let least = row.cells.iter().map(|(fields, _)| {
        let longest = fields.iter().map(of_field).fold(0.0, f64::max);
        longest.min(equal)
    });
    let least: Vec<f64> = least.collect();
    let mut widths: Vec<f64> = row.cells.iter().map(|(_, share)| *share).collect();
    // Whoever has too little is taken out with what it needs, and the others share the rest.
    let mut is_held = vec![false; widths.len()];
    loop {
        let mut has_changed = false;
        for ((width, least), is_held) in widths.iter_mut().zip(&least).zip(&mut is_held) {
            if !*is_held && *width < *least {
                (*width, *is_held, has_changed) = (*least, true, true);
            }
        }
        if !has_changed {
            return widths;
        }
        let of = |held: bool| {
            let own = widths.iter().zip(&is_held);
            own.filter_map(move |(width, is)| (*is == held).then_some(*width))
                .sum::<f64>()
        };
        let zoom = (whole - of(true)) / of(false).max(f64::MIN_POSITIVE);
        for (width, is_held) in widths.iter_mut().zip(&is_held) {
            if !is_held {
                *width *= zoom;
            }
        }
    }
}

/// Whether a field has nothing to say on a sheet. `value` gives the fields of the sheet itself.
pub(crate) fn is_blank(
    field: &TitleField,
    kind: TitleKind,
    settings: &SheetSettings,
    words: &Words,
    value: impl Fn(&TitleField) -> Option<(&'static str, String)>,
) -> bool {
    if field.is_optional(kind) {
        return is_empty(field, kind, settings);
    }
    let own = common(field, kind, settings, words).map(|(_, text)| text);
    let own = own.or_else(|| value(field).map(|(_, text)| text));
    own.is_none_or(|text| matches!(clean(&text).as_str(), "" | "–"))
}

fn is_empty(field: &TitleField, kind: TitleKind, settings: &SheetSettings) -> bool {
    match field {
        TitleField::Logo => settings.firm.logo.is_none(),
        TitleField::Firm => clean(&settings.firm.name).is_empty(),
        TitleField::Address => settings
            .firm
            .address
            .iter()
            .all(|line| clean(line).is_empty()),
        TitleField::Changes => settings.changes.is_empty(),
        _ => common(field, kind, settings, &Words::of(settings.language))
            .is_none_or(|(_, text)| clean(&text).is_empty()),
    }
}

/// Label and text of the fields that every sheet has alike.
pub(crate) fn common(
    field: &TitleField,
    kind: TitleKind,
    settings: &SheetSettings,
    words: &Words,
) -> Option<(String, String)> {
    let data = &settings.data;
    if let Some(line) = field.own_line() {
        let [heading, text] = data.own.get(line)?;
        return Some((clean(heading), text.clone()));
    }
    let last = settings.changes.first();
    let of_last = |of: fn(&crate::Change) -> &String| last.map(of).cloned().unwrap_or_default();
    let is_permit = kind == TitleKind::Permit;
    let (label, text) = match field {
        // An authority gets what somebody entered, in the words of its forms.
        TitleField::Project if is_permit => (words.building_project, data.name.clone()),
        TitleField::Client if is_permit => (words.builder, data.client.clone()),
        TitleField::Site if is_permit => (words.plot, data.site.clone()),
        TitleField::Date if is_permit => {
            let changed = last.map(|last| clean(&last.date));
            let changed = changed.filter(|date| !date.is_empty());
            (words.date, changed.unwrap_or_else(|| settings.date.clone()))
        }
        TitleField::Parcel => (words.parcel, data.parcel.clone()),
        TitleField::Designer => (words.designer, data.designer.clone()),
        TitleField::ClientSignature => (words.client_signature, String::new()),
        TitleField::DesignerSignature => (words.designer_signature, String::new()),
        TitleField::Project => (words.project, settings.project.clone()),
        TitleField::ProjectNumber => (words.project_number, data.number.clone()),
        TitleField::Client => (words.client, data.client.clone()),
        TitleField::Site => (words.site, data.site.clone()),
        TitleField::DrawnBy => (words.drawn_by, data.drawn_by.clone()),
        TitleField::CheckedBy => (words.checked_by, data.checked_by.clone()),
        TitleField::ProjectRemark => (words.project_remark, data.remark.clone()),
        TitleField::Index => (words.index, of_last(|last| &last.index)),
        TitleField::IndexDate => (words.index_date, of_last(|last| &last.date)),
        TitleField::Change => (words.change, of_last(|last| &last.text)),
        TitleField::File => (words.file, settings.file.clone()),
        TitleField::Date => (words.date, settings.date.clone()),
        TitleField::Paper => {
            let name = settings.paper.name();
            let text = match settings.orientation {
                Orientation::Upright => format!("{name} {}", words.upright),
                Orientation::Landscape | Orientation::Auto => name.to_owned(),
            };
            (words.paper, text)
        }
        _ => return None,
    };
    Some((label.to_owned(), text))
}

/// The quantity with the line below it, for [`cell`].
pub(crate) fn quantity(new: u32, old: OldParts, words: &Words) -> String {
    let (own, below) = old.quantity(new, words);
    match below {
        Some(below) => format!("{own}\n{below}"),
        None => own,
    }
}

/// Label and text of what only the sheet of a part has.
pub(crate) fn of_part(
    field: &TitleField,
    sheet: &Sheet,
    row: &PartRow,
    language: Language,
    words: &Words,
) -> Option<(&'static str, String)> {
    let num = |value: f64| number(value, 1, language);
    let extent = row.blank.bounds().size();
    Some(match field {
        TitleField::Number => (words.number, row.part_number.clone()),
        TitleField::Name => (words.name, row.name.clone()),
        TitleField::Count => (words.count, quantity(row.count, row.old, words)),
        TitleField::Material => (words.material, row.material.clone()),
        TitleField::Group => (words.group, row.group.clone()),
        TitleField::Size => match &row.blank {
            Blank::Rect { width, height, .. } => {
                (words.section, format!("{} × {}", num(*width), num(*height)))
            }
            Blank::Round { diameter, .. } => (words.section, format!("Ø {}", num(*diameter))),
            Blank::Panel { .. } => (words.size, format!("{} × {}", num(extent.x), num(extent.y))),
        },
        TitleField::Length => match &row.blank {
            Blank::Rect { length, .. } | Blank::Round { length, .. } => {
                (words.length, whole_length(*length, language))
            }
            Blank::Panel { thickness, .. } => (words.thickness, num(*thickness)),
        },
        TitleField::Volume => {
            // Four decimals would leave nothing of a small wedge.
            let cubic = row.net_volume / 1e9;
            let places = if cubic < 1e-3 { 6 } else { 4 };
            (
                words.volume,
                format!("{} m³", number(cubic, places, language)),
            )
        }
        TitleField::Weight => {
            let weight = row.weight.map(|weight| format!("{} kg", num(weight)));
            (words.weight, weight.unwrap_or_else(|| "–".to_owned()))
        }
        TitleField::Remark => {
            let problems = row.problems.iter().map(|[en, de]| match language {
                Language::English => en,
                Language::German => de,
            });
            let problems: Vec<&str> = problems.map(String::as_str).collect();
            let mut remark = problems.join(" ");
            // What is wrong comes first: a long comment is cut at its end.
            if !remark.is_empty() && !row.comment.is_empty() {
                remark.push_str(" – ");
            }
            remark.push_str(&row.comment);
            (words.comment, remark)
        }
        TitleField::Scale => {
            let mut scale = format!("1:{}", num(sheet.scale));
            if sheet.shortened {
                scale = format!("{scale}, {}", words.shortened);
            }
            (words.scale, scale)
        }
        TitleField::State => (words.state, sheet.fingerprint.clone()),
        _ => return None,
    })
}

/// A small label and the value under it.
fn cell(
    canvas: &mut Canvas<'_>,
    (low, high): (DVec2, DVec2),
    large: bool,
    letters: &Letters,
    (label, value): &(String, String),
) {
    let room = high.x - low.x - 2.0 * ASIDE;
    let faces = canvas.faces;
    let fits = |size: &&f64| faces.width(label, **size, false) <= room;
    let size = letters.label.iter().find(fits);
    let size = size.copied().unwrap_or_else(|| letters.least());
    let label = faces.fit(label, size, false, room);
    let at = DVec2::new(low.x + ASIDE, high.y - 1.0 - size);
    canvas.text(at, false, size, false, &label);
    if let Some((own, below)) = value.split_once('\n') {
        let small = letters.least();
        let raised = low.y + 0.8 + small * PITCH;
        let sizes = if large { letters.large } else { letters.value };
        let own_fits = |size: &&f64| {
            faces.width(own, **size, large) <= room
                && raised + **size <= high.y - letters.above + 1e-9
        };
        if faces.width(below, small, false) <= room
            && let Some(size) = sizes.iter().find(own_fits)
        {
            canvas.text(DVec2::new(low.x + ASIDE, raised), false, *size, large, own);
            canvas.text(
                DVec2::new(low.x + ASIDE, low.y + 0.8),
                false,
                small,
                false,
                below,
            );
            return;
        }
    }
    let is_cut = value.trim_end().chars().nth(LONGEST).is_some();
    let mut value = clean(value);
    if is_cut {
        value.push('…');
    }
    let (sizes, broken) = if large {
        (letters.large, letters.broken_large)
    } else {
        (letters.value, letters.broken)
    };
    let one_line = sizes
        .iter()
        .find(|size| faces.width(&value, **size, large) <= room);
    if let Some(size) = one_line {
        let [usual, up] = letters.under;
        let at = DVec2::new(low.x + ASIDE, low.y + if large { up } else { usual });
        canvas.text(at, false, *size, large, &value);
        return;
    }
    // A long value goes on in the next line, then gets smaller, and is cut only when nothing else is left.
    let room_of_lines = high.y - low.y - letters.above;
    let room = (DVec2::new(room, room_of_lines), PITCH);
    let (size, lines) = fitted(faces, &[value], broken, large, room);
    // What the lines leave free keeps their tails off the line below.
    let spare = room_of_lines - tall(lines.len(), size, PITCH);
    let up = if lines.len() > 1 {
        0.8 + spare.clamp(0.0, 1.2)
    } else {
        1.2
    };
    let mut at = DVec2::new(low.x + ASIDE, low.y + up);
    for line in lines.iter().rev() {
        canvas.text(at, false, size, large, line);
        at.y += size * PITCH;
    }
}

/// Lines without a label, in the middle of the height.
fn free(
    canvas: &mut Canvas<'_>,
    (low, high): (DVec2, DVec2),
    lines: &[String],
    sizes: &[f64],
    bold: bool,
) {
    let room = high - low - DVec2::new(2.0 * ASIDE, 2.0);
    let (size, lines) = fitted(canvas.faces, lines, sizes, bold, (room, WIDE_PITCH));
    let mut y = f64::midpoint(low.y, high.y) + tall(lines.len(), size, WIDE_PITCH) / 2.0 - size;
    for line in &lines {
        canvas.text(DVec2::new(low.x + ASIDE, y), false, size, bold, line);
        y -= size * WIDE_PITCH;
    }
}

/// The height of so many lines.
fn tall(lines: usize, size: f64, pitch: f64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "a few lines")]
    let steps = lines.saturating_sub(1) as f64;
    size + steps * size * pitch
}

/// The largest size in which the lines fit into the room, broken between words. In the smallest they are broken
/// anywhere, and what is left over is cut.
fn fitted(
    faces: &Faces,
    lines: &[String],
    sizes: &[f64],
    bold: bool,
    (room, pitch): (DVec2, f64),
) -> (f64, Vec<String>) {
    for size in sizes {
        let broken: Option<Vec<Vec<String>>> = lines
            .iter()
            .map(|line| faces.broken(line, *size, bold, room.x, false))
            .collect();
        if let Some(broken) = broken.map(|broken| broken.concat())
            && tall(broken.len(), *size, pitch) <= room.y + 1e-9
        {
            return (*size, broken);
        }
    }
    let size = sizes.last().copied().unwrap_or(LABEL);
    let broken = lines
        .iter()
        .filter_map(|line| faces.broken(line, size, bold, room.x, true));
    let mut broken = broken.collect::<Vec<_>>().concat();
    let count = (1..=broken.len())
        .rev()
        .find(|count| tall(*count, size, pitch) <= room.y + 1e-9);
    let count = count.unwrap_or(1);
    if broken.len() > count {
        broken.truncate(count);
        if let Some(last) = broken.last_mut() {
            *last = faces.cut(last, size, bold, room.x);
        }
    }
    (size, broken)
}

/// As large as the cell and the pixels allow, in the middle.
fn logo(canvas: &mut Canvas<'_>, (low, high): (DVec2, DVec2), settings: &SheetSettings) {
    let Some(logo) = &settings.firm.logo else {
        return;
    };
    let pixels = DVec2::new(f64::from(logo.width), f64::from(logo.height));
    let room = (high - low - 2.0 * ASIDE).max(DVec2::splat(1.0));
    let zoom = (room / pixels).min_element().min(25.4 / COARSEST);
    let size = pixels * zoom;
    let at = (low + high - size) / 2.0;
    let name = clean(&settings.firm.name);
    let name = if name.is_empty() {
        "Logo".to_owned()
    } else {
        name
    };
    // Where there are no pictures the name stands in the frame, smaller and in lines if it is long.
    let usual = (size.y * 0.5).min(FIGURE);
    // It is only for the screen of a CAD program, so it may be smaller than what is printed.
    let smaller = SMALLER.into_iter().chain([1.2, 1.0]);
    let smaller = smaller.filter(|own| *own < usual);
    let sizes: Vec<f64> = std::iter::once(usual).chain(smaller).collect();
    let faces = canvas.faces;
    let (letters, lines) = fitted(
        faces,
        &[name],
        &sizes,
        false,
        ((size - 0.6).max(size / 2.0), WIDE_PITCH),
    );
    let middle = at + size / 2.0;
    let mut y = middle.y + tall(lines.len(), letters, WIDE_PITCH) / 2.0 - letters;
    let mut texts = Vec::new();
    for content in lines {
        let width = faces.width(&content, letters, false);
        texts.push(Text {
            at: DVec2::new(middle.x - width / 2.0, y),
            upright: false,
            height: letters,
            width,
            bold: false,
            content,
            thing: None,
        });
        y -= letters * WIDE_PITCH;
    }
    canvas.picture(at, size, logo, texts);
}

/// The newest changes, the last one on top. How many older ones there are stands in the heading.
fn changes(
    canvas: &mut Canvas<'_>,
    (low, high): (DVec2, DVec2),
    shown: usize,
    letters: &Letters,
    settings: &SheetSettings,
    words: &Words,
) {
    let least = letters.least();
    let [headings, height] = letters.table;
    let columns = [low.x, low.x + 13.0, low.x + 34.0, high.x];
    let put = |canvas: &mut Canvas<'_>, y: f64, texts: [&str; 3], sizes: &[f64], bold: bool| {
        let cells = columns.iter().zip(columns.iter().skip(1)).zip(texts);
        for (at, ((left, right), text)) in cells.enumerate() {
            let room = right - left - 2.0 * ASIDE;
            let bold = bold && at == 0;
            let text = clean(text);
            let fits = |size: &&f64| canvas.faces.width(&text, **size, bold) <= room;
            let size = sizes.iter().find(fits).or(sizes.last()).copied();
            let size = size.unwrap_or(least);
            let text = canvas.faces.fit(&text, size, bold, room);
            canvas.text(DVec2::new(left + ASIDE, y), false, size, bold, &text);
        }
    };
    let mut y = high.y - headings;
    let change = match settings.changes.len().saturating_sub(shown) {
        0 => words.change.to_owned(),
        older => format!("{} (+ {older} {})", words.change, words.older),
    };
    let heads = [words.index, words.date, &change];
    put(canvas, y + 0.8, heads, letters.label, false);
    let line = |canvas: &mut Canvas<'_>, y: f64| {
        let line = vec![DVec2::new(low.x, y), DVec2::new(high.x, y)];
        canvas.line(LineKind::Dimension, line);
    };
    for change in settings.changes.iter().take(shown) {
        line(canvas, y);
        y -= height;
        let texts = [&*change.index, &change.date, &change.text];
        put(canvas, y + 1.0, texts, letters.change, true);
    }
}
