//! Lists on pages to print (`docs/specs/lists.md`, "On paper"): the columns as wide as what stands in them, the heading
//! on every page, and in the foot the date and which page of how many it is.

use std::ops::Range;
use std::sync::Arc;

use frato_geom::DVec2;

use crate::error::{DrawingError, Result};
use crate::layout::SheetSettings;
use crate::sheet::{Language, Line, LineKind, Orientation, Paper, Picture, Sheet, Text};
use crate::words::{Faces, clean};

/// Where the text of a column stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Left,
    Middle,
    /// For numbers. They are never broken or cut.
    Right,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintedColumn {
    pub heading: String,
    pub side: Side,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintedRow {
    pub cells: Vec<String>,
    /// A sum of the rows above it, in bold with a line over it. It never begins a page.
    pub is_sum: bool,
    /// Which cell says what the sum is of. It begins at the left of its column whatever stands in that, goes on over the
    /// empty cells after it, and has several lines where that is not enough.
    pub label: Option<usize>,
}

impl PrintedRow {
    /// The columns that the label reaches over.
    fn label_columns(&self) -> Option<Range<usize>> {
        let label = self.label?;
        let after = self.cells.iter().skip(label + 1);
        let empty = after.take_while(|cell| cell.is_empty()).count();
        (label < self.cells.len()).then(|| label..label + 1 + empty)
    }
}

/// A list as it is to appear, all numbers written already.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrintedTable {
    pub title: String,
    /// Lines below the title: what the list belongs to.
    pub head: Vec<String>,
    pub columns: Vec<PrintedColumn>,
    pub rows: Vec<PrintedRow>,
    /// Paragraphs below the last row.
    pub notes: Vec<String>,
}

/// Most pages of one file.
const MOST_PAGES: usize = 5000;
/// Most characters of one cell. What is cut ends with an ellipsis.
const LONGEST_CELL: usize = 500;
/// The heights of the letters to try, in millimetres.
const SIZES: [f64; 3] = [2.2, 2.0, 1.8];
/// From one line to the next, in heights of the letters.
const PITCH: f64 = 1.75;
/// Room at both sides of a column, and above and below a row.
const ASIDE: f64 = 1.3;
const ABOVE: f64 = 0.9;
/// A text gets no wider column than this for its own sake; it has several lines then.
const WIDEST_TEXT: f64 = 60.0;
/// The least width of a text that is broken, in heights of the letters.
const LEAST_TEXT: f64 = 11.0;
/// What each column gets at most of the room that is left.
const SPARE: f64 = 5.0;
const TITLE: f64 = 4.0;
const SMALL: f64 = 2.0;
const LOGO: DVec2 = DVec2::new(55.0, 16.0);
/// A logo is not drawn coarser than with so many dots per inch.
const COARSEST: f64 = 150.0;

/// The paper of a table, the height of its letters and the widths of its columns.
struct Fit {
    settings: SheetSettings,
    height: f64,
    widths: Vec<f64>,
}

fn cell_text(text: &str) -> String {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= LONGEST_CELL {
        return words(text);
    }
    let cut: String = text.chars().take(LONGEST_CELL).collect();
    format!("{}…", words(&cut))
}

/// The widest letter or word that cannot be broken nicely.
fn longest_word(faces: &Faces, text: &str) -> f64 {
    let words = text.split_inclusive([' ', '-', '/']);
    words.fold(0.0, |most: f64, word| {
        most.max(faces.width(word.trim_end(), 1.0, true))
    })
}

/// What the columns need for letters of the height 1: the whole text, and the longest word of the heading. A label only
/// needs what a text that is broken does.
fn needs(table: &PrintedTable, faces: &Faces) -> Vec<(f64, f64)> {
    let mut needs: Vec<(f64, f64)> = (table.columns.iter())
        .map(|column| (0.0, longest_word(faces, &column.heading)))
        .collect();
    for row in &table.rows {
        for (index, ((whole, _), cell)) in needs.iter_mut().zip(&row.cells).enumerate() {
            if row.label != Some(index) {
                *whole = whole.max(faces.width(cell, 1.0, row.is_sum));
            }
        }
    }
    for row in &table.rows {
        let Some(over) = row.label_columns() else {
            continue;
        };
        let label = row.cells.get(over.start).map(String::as_str);
        let label = faces.width(label.unwrap_or_default(), 1.0, row.is_sum);
        let columns = needs.get(over.clone()).unwrap_or_default().iter();
        let there: f64 = columns.map(|(whole, heading)| whole.max(*heading)).sum();
        let missing = label.min(LEAST_TEXT) - there;
        if missing > 0.0
            && let Some((whole, heading)) = needs.get_mut(over.start)
        {
            *whole = whole.max(*heading) + missing;
        }
    }
    needs
}

/// The widths of the columns in this `room`, or nothing if the numbers have none. `is_tight` breaks texts that would
/// have a wide column otherwise.
fn widths(
    table: &PrintedTable,
    needs: &[(f64, f64)],
    height: f64,
    room: f64,
    is_tight: bool,
) -> Option<Vec<f64>> {
    let sides = 2.0 * ASIDE + 0.01;
    let mut wanted = Vec::new();
    for (column, (whole, heading)) in table.columns.iter().zip(needs) {
        let (whole, heading) = (whole * height, heading * height);
        let (least, most) = if column.side == Side::Left {
            let most = whole.min(WIDEST_TEXT).max(heading);
            (whole.min(LEAST_TEXT * height).max(heading), most)
        } else {
            (whole.max(heading), whole.max(heading))
        };
        wanted.push((least + sides, most + sides));
    }
    let sum = |cap: f64| -> f64 {
        let widths = wanted.iter().map(|(least, most)| most.min(cap).max(*least));
        widths.sum()
    };
    let mut cap = f64::MAX;
    if sum(cap) > room {
        if !is_tight || sum(0.0) > room {
            return None;
        }
        // The widest texts give way first.
        let (mut low, mut high) = (0.0, WIDEST_TEXT.max(room));
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            if sum(middle) > room {
                high = middle;
            } else {
                low = middle;
            }
        }
        cap = low;
    }
    #[expect(clippy::cast_precision_loss, reason = "a table has few columns")]
    let spare = ((room - sum(cap)) / wanted.len().max(1) as f64).clamp(0.0, SPARE);
    let widths = wanted.iter();
    Some(
        widths
            .map(|(least, most)| most.min(cap).max(*least) + spare)
            .collect(),
    )
}

/// Upright if everything has room there, else landscape, and only what is too wide for that on the larger paper.
fn fitted(table: &PrintedTable, settings: &SheetSettings, faces: &Faces) -> Result<Fit> {
    let needs = needs(table, faces);
    let [large, usual, small] = SIZES;
    let upright = (Paper::A4, Orientation::Upright);
    let across = (Paper::A4, Orientation::Landscape);
    let larger = (Paper::A3, Orientation::Landscape);
    let ways = [
        (upright, &[large, usual][..], false),
        (across, &[large, usual, small][..], false),
        (across, &[usual, small][..], true),
        (larger, &[usual, small][..], false),
        (larger, &[usual, small][..], true),
    ];
    for ((paper, orientation), heights, is_tight) in ways {
        let settings = SheetSettings {
            paper,
            orientation,
            ..settings.clone()
        };
        let (low, high) = settings.frame();
        for height in heights {
            if let Some(widths) = widths(table, &needs, *height, high.x - low.x, is_tight) {
                return Ok(Fit {
                    settings,
                    height: *height,
                    widths,
                });
            }
        }
    }
    Err(DrawingError::TooWide)
}

/// The pages of one table while they are filled.
struct Pages<'a> {
    faces: &'a Faces,
    table: &'a PrintedTable,
    fit: Fit,
    low: DVec2,
    high: DVec2,
    done: Vec<Sheet>,
    page: Sheet,
    /// The upper edge of what is still free.
    y: f64,
    /// Where the rows of this page begin.
    begin: f64,
}

/// The lines of every cell of a row, and how high it is.
type Cells = (Vec<Vec<String>>, f64);

impl<'a> Pages<'a> {
    fn new(table: &'a PrintedTable, fit: Fit, faces: &'a Faces) -> Self {
        let (mut low, high) = fit.settings.frame();
        // For the foot.
        low.y += SMALL * 2.6;
        let page = Sheet::blank(DVec2::ZERO, 1.0, String::new(), String::new());
        Self {
            faces,
            table,
            fit,
            low,
            high,
            done: Vec::new(),
            page,
            y: 0.0,
            begin: 0.0,
        }
    }

    fn text(&mut self, at: DVec2, height: f64, bold: bool, content: String) {
        if content.is_empty() {
            return;
        }
        self.page.texts.push(Text {
            at,
            upright: false,
            height,
            width: self.faces.width(&content, height, bold),
            bold,
            content,
            thing: None,
        });
    }

    fn rule(&mut self, kind: LineKind, y: f64, width: f64) {
        let points = vec![DVec2::new(self.low.x, y), DVec2::new(self.low.x + width, y)];
        self.page.lines.push(Line {
            kind,
            pen: None,
            points,
            thing: None,
        });
    }

    fn width(&self) -> f64 {
        self.fit.widths.iter().sum()
    }

    /// The logo at the upper right, or the name of the firm. Gives how wide and how high it is.
    fn firm(&mut self) -> DVec2 {
        let firm = self.fit.settings.firm.clone();
        if let Some(logo) = &firm.logo {
            let [across, up] = logo.size();
            let pixels = DVec2::new(f64::from(across), f64::from(up)).max(DVec2::ONE);
            let zoom = (LOGO / pixels).min_element().min(25.4 / COARSEST);
            let size = pixels * zoom;
            self.page.pictures.push(Picture {
                at: self.high - size,
                size,
                logo: Arc::clone(logo),
                name: Vec::new(),
                thing: None,
            });
            return size;
        }
        let half = (self.high.x - self.low.x) / 2.0;
        let name = self.faces.fit(&firm.name, SMALL, false, half);
        let width = self.faces.width(&name, SMALL, false);
        let at = DVec2::new(self.high.x - width, self.high.y - TITLE);
        self.text(at, SMALL, false, name);
        DVec2::new(width, 0.0)
    }

    /// A new page with what stands above the rows.
    fn begin(&mut self) -> Result<()> {
        let is_first = self.done.is_empty();
        let title = clean(&self.table.title);
        let size = self.fit.settings.size();
        self.page = Sheet::blank(size, 1.0, title.clone(), String::new());
        self.page.author = self.fit.settings.author();
        let head = self.table.head.iter().map(|line| clean(line));
        let head: Vec<String> = head.filter(|line| !line.is_empty()).collect();
        let whole = self.high.x - self.low.x;
        if is_first {
            let beside = self.firm();
            let room = whole - beside.x - 4.0;
            let mut y = self.high.y;
            // Some titles are a whole sentence that has to be read.
            let height = if self.faces.width(&title, TITLE, true) > 1.5 * room {
                SIZES[0]
            } else {
                TITLE
            };
            let lines = self.faces.broken(&title, height, true, room, true);
            for (index, line) in lines.unwrap_or_default().into_iter().enumerate() {
                y -= if index == 0 { height } else { height * PITCH };
                self.text(DVec2::new(self.low.x, y), height, true, line);
            }
            y -= 1.5;
            for line in &head {
                y -= SMALL * PITCH;
                let line = self.faces.fit(line, SMALL, false, room);
                self.text(DVec2::new(self.low.x, y), SMALL, false, line);
            }
            self.y = y.min(self.high.y - beside.y) - 4.0;
        } else {
            let line = std::iter::once(title).chain(head);
            let line = line.collect::<Vec<_>>().join(" · ");
            let line = self.faces.fit(&line, SMALL, false, whole);
            let y = self.high.y - SMALL;
            self.text(DVec2::new(self.low.x, y), SMALL, false, line);
            self.y = y - 3.0;
        }
        let headings: Vec<String> = (self.table.columns.iter())
            .map(|column| cell_text(&column.heading))
            .collect();
        let headings = PrintedRow {
            cells: headings,
            is_sum: true,
            label: None,
        };
        let (cells, high) = self.cells(&headings)?;
        let width = self.width();
        // The headings stand on the line below them.
        self.draw(&headings, &cells, high, true);
        self.y -= high;
        self.rule(LineKind::Frame, self.y, width);
        self.begin = self.y;
        Ok(())
    }

    fn cells(&self, row: &PrintedRow) -> Result<Cells> {
        let (height, bold) = (self.fit.height, row.is_sum);
        let label = row.label_columns();
        let mut most = 1_usize;
        let mut cells = Vec::new();
        for (index, width) in self.fit.widths.iter().enumerate() {
            let text = row.cells.get(index).map(String::as_str).unwrap_or_default();
            let own = label.clone().filter(|over| over.start == index);
            let over = own.and_then(|over| self.fit.widths.get(over));
            let width = over.map_or(*width, |widths| widths.iter().sum());
            let room = width - 2.0 * ASIDE;
            let lines = if self.faces.width(text, height, bold) <= room {
                vec![text.to_owned()]
            } else {
                let lines = self.faces.broken(text, height, bold, room, true);
                lines.ok_or(DrawingError::TooWide)?
            };
            most = most.max(lines.len());
            cells.push(lines);
        }
        #[expect(clippy::cast_precision_loss, reason = "a cell has few lines")]
        let lines = (most - 1) as f64;
        Ok((cells, height * (1.0 + lines * PITCH) + 2.0 * ABOVE))
    }

    /// Writes a row below `self.y`; `is_heading` puts its lines at the bottom.
    fn draw(&mut self, row: &PrintedRow, cells: &[Vec<String>], high: f64, is_heading: bool) {
        let (height, bold) = (self.fit.height, row.is_sum);
        let mut left = self.low.x;
        let columns = self.table.columns.iter().zip(self.fit.widths.clone());
        for (index, ((column, width), lines)) in columns.zip(cells).enumerate() {
            let side = if row.label == Some(index) {
                Side::Left
            } else {
                column.side
            };
            #[expect(clippy::cast_precision_loss, reason = "a cell has few lines")]
            let below = lines.len().saturating_sub(1) as f64 * height * PITCH;
            let mut y = if is_heading {
                self.y - high + ABOVE + below
            } else {
                self.y - ABOVE - height
            };
            for line in lines {
                let own = self.faces.width(line, height, bold);
                let x = match side {
                    Side::Left => left + ASIDE,
                    Side::Middle => left + (width - own) / 2.0,
                    Side::Right => left + width - ASIDE - own,
                };
                self.text(DVec2::new(x, y), height, bold, line.clone());
                y -= height * PITCH;
            }
            left += width;
        }
    }

    fn row(&mut self, row: &PrintedRow, (cells, high): &Cells) {
        let width = self.width();
        if row.is_sum {
            self.rule(LineKind::Frame, self.y, width);
        } else if self.y < self.begin {
            self.rule(LineKind::Dimension, self.y, width);
        }
        self.draw(row, cells, *high, false);
        self.y -= high;
    }

    fn turn(&mut self) -> Result<()> {
        if self.done.len() >= MOST_PAGES {
            return Err(DrawingError::Limit("pages of a list"));
        }
        let blank = Sheet::blank(DVec2::ZERO, 1.0, String::new(), String::new());
        self.done.push(std::mem::replace(&mut self.page, blank));
        self.begin()
    }

    fn fill(mut self) -> Result<Vec<Sheet>> {
        self.begin()?;
        let mut waiting: Vec<(&PrintedRow, Cells)> = Vec::new();
        let mut rows = self.table.rows.iter().peekable();
        while let Some(row) = rows.next() {
            let cells = self.cells(row)?;
            waiting.push((row, cells));
            // The last row before the sums goes along with them, but no whole page does.
            if rows.peek().is_some_and(|next| next.is_sum) && waiting.len() < 10 {
                continue;
            }
            let high: f64 = waiting.iter().map(|(_, (_, high))| high).sum();
            if self.y - high < self.low.y && self.y < self.begin {
                self.turn()?;
            }
            for (row, cells) in waiting.drain(..) {
                if self.y - cells.1 < self.low.y && self.y < self.begin {
                    self.turn()?;
                }
                self.row(row, &cells);
            }
        }
        let width = self.width();
        self.rule(LineKind::Frame, self.y, width);
        self.y -= 2.0;
        let whole = self.high.x - self.low.x;
        for note in &self.table.notes {
            for line in self.faces.wrap(note, SMALL, whole) {
                if self.y - SMALL * PITCH < self.low.y {
                    self.turn()?;
                    self.y -= 2.0;
                }
                self.y -= SMALL * PITCH;
                self.text(DVec2::new(self.low.x, self.y), SMALL, false, line);
            }
        }
        self.done.push(self.page);
        Ok(self.done)
    }
}

/// The tables one after the other, each on pages of its own. The numbers of the pages go through all of them.
///
/// Of the settings only the language, the names of the file and the firm, the logo, the date, who drew it and the edge for
/// the punch are used: the paper is the smallest on which the columns have room, A4 or, for very many of them, A3.
pub fn table_sheets(tables: &[PrintedTable], settings: &SheetSettings) -> Result<Vec<Sheet>> {
    let faces = Faces::load()?;
    let mut sheets = Vec::new();
    for table in tables {
        if table.columns.is_empty() {
            return Err(DrawingError::NoSheet);
        }
        let mut table = table.clone();
        for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
            *cell = cell_text(cell);
        }
        let fit = fitted(&table, settings, &faces)?;
        sheets.extend(Pages::new(&table, fit, &faces).fill()?);
        if sheets.len() > MOST_PAGES {
            return Err(DrawingError::Limit("pages of a list"));
        }
    }
    let count = sheets.len();
    for (index, sheet) in sheets.iter_mut().enumerate() {
        let settings = SheetSettings {
            paper: if sheet.size.max_element() > Paper::A4.size().x {
                Paper::A3
            } else {
                Paper::A4
            },
            orientation: if sheet.size.x < sheet.size.y {
                Orientation::Upright
            } else {
                Orientation::Landscape
            },
            ..settings.clone()
        };
        let (low, high) = settings.frame();
        let page = match settings.language {
            Language::English => format!("Page {} of {count}", index + 1),
            Language::German => format!("Seite {} von {count}", index + 1),
        };
        let third = (high.x - low.x) / 3.0;
        let file = faces.fit(&settings.file, SMALL, false, third - 2.0);
        let date = faces.fit(&settings.date, SMALL, false, third - 2.0);
        let middle = f64::midpoint(low.x, high.x) - faces.width(&date, SMALL, false) / 2.0;
        let right = high.x - faces.width(&page, SMALL, false);
        for (x, content) in [(low.x, file), (middle, date), (right, page)] {
            if !content.is_empty() {
                sheet.texts.push(Text {
                    at: DVec2::new(x, low.y),
                    upright: false,
                    height: SMALL,
                    width: faces.width(&content, SMALL, false),
                    bold: false,
                    content,
                    thing: None,
                });
            }
        }
    }
    Ok(sheets)
}
