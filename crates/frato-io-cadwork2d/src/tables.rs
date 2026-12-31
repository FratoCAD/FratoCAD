//! The first form of the drawing: tables of points, point marks, lines, texts, dimensions and
//! views. What the places in the rows mean is written in `docs/specs/cadwork-2d-file.md`.

use std::iter::once;
use std::ops::{Range, RangeInclusive};

use frato_io_dxf::Unit;

use crate::color::Paint;
use crate::error::{Limit, PlanError, Result};
use crate::file::is_png;
use crate::left_out::What;
use crate::plan::{Builder, Dimension, Framed, Line, Origin, Place, Step, Text};
use crate::record::{Record, Row};
use crate::text::{RICH, RichText, plain, rich, windows};
use crate::{Limits, Options, Plan, View};

/// Widths of the table rows in steps of two bytes.
#[derive(Debug, Clone, Copy)]
struct Widths {
    line: usize,
    text: usize,
    dimension: usize,
}

impl Widths {
    /// The widths of the versions that were seen. New values were only ever added at the end of a
    /// row, and not always with a new version number, so other widths are tried too.
    fn of(version: i32) -> Self {
        let [line, text, dimension] = match version {
            ..=41 => [50, 36, 52],
            42 => [53, 38, 53],
            // No file of version 43 had dimensions; theirs is a guess.
            _ => [57, 42, 57],
        };
        Self {
            line,
            text,
            dimension,
        }
    }
}

const LINE_WIDTHS: RangeInclusive<usize> = 50..=80;
const TEXT_WIDTHS: RangeInclusive<usize> = 36..=60;
const DIMENSION_WIDTHS: RangeInclusive<usize> = 52..=80;
/// How many records a point mark has, and which of them is the length of its name.
const NODES: [(usize, usize); 2] = [(22, 10), (23, 11)];

/// Each corner of a line: how it goes on, the point on the arc, the corner, a flag.
const CORNER: usize = 6;

/// Line types with a meaning of their own: the frame of a text with formatting and that of a
/// picture.
const TEXT_FRAME: i16 = 0;
const PICTURE_FRAME: i16 = 5;

#[derive(Debug, Clone, Copy)]
struct NodeRow {
    point: i32,
    color: i16,
}

#[derive(Debug, Clone, Copy)]
struct LineRow<'a> {
    row: Row<'a>,
    corners: &'a [u8],
    /// The name, or the content of a text with formatting.
    name: &'a [u8],
}

#[derive(Debug, Clone, Copy)]
struct TextRow<'a> {
    row: Row<'a>,
    content: &'a [u8],
}

/// A view and the elements in it. The tables hold the elements view after view.
#[derive(Debug, Clone, Default)]
struct ViewRow<'a> {
    number: i32,
    name: &'a [u8],
    scale: Option<f64>,
    nodes: Range<usize>,
    lines: Range<usize>,
    texts: Range<usize>,
    dimensions: Range<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct Tables<'a> {
    version: i32,
    program: Option<i32>,
    /// The small picture of the plan, a PNG file.
    pub(crate) preview: Option<&'a [u8]>,
    views: Vec<ViewRow<'a>>,
    /// False if the table of views does not fit the elements; there is one view for all then.
    views_known: bool,
    points: Vec<[f64; 2]>,
    nodes: Vec<NodeRow>,
    lines: Vec<LineRow<'a>>,
    texts: Vec<TextRow<'a>>,
    dimensions: Vec<Row<'a>>,
}

impl<'a> Tables<'a> {
    pub(crate) fn read(records: &[Record<'a>], limits: &Limits) -> Result<Self> {
        let version = records.first().and_then(Record::int).unwrap_or(0);
        let start = records.iter().position(|r| r.marker() == Some("POINTS"));
        let Some((head, drawing)) = start.and_then(|at| records.split_at_checked(at)) else {
            return Err(PlanError::NoDrawing);
        };

        let points = section(drawing, "POINTS")?.blob(8)?;
        let (corners, []) = points.data.as_chunks::<24>() else {
            return Err(points.damaged("points"));
        };
        let nodes = section(drawing, "NOEUDS")?;
        let mut lines = section(drawing, "LIGNES")?;
        let line_blob = lines.blob(2)?;
        // One number per line, the order of drawing.
        let line_count = lines.next()?.data.len() / 4;
        let mut texts = section(drawing, "TEXTES")?;
        texts.next()?;
        for _ in 0..texts.count()? {
            texts.next()?; // A font.
        }
        let text_blob = texts.blob(2)?;
        let letters = texts.blob(1)?;
        let mut dimensions = section(drawing, "COTES")?;
        // Without dimensions version 43 leaves out their table, and the groups follow at once.
        let dimension_blob = match dimensions.records.first().and_then(Record::int) {
            Some(-1) if version >= 43 => &[],
            _ => dimensions.blob(2)?.data,
        };

        let elements = [
            line_count,
            text_blob.data.len() / (2 * TEXT_WIDTHS.start()),
            dimension_blob.len() / (2 * DIMENSION_WIDTHS.start()),
        ];
        if elements.iter().sum::<usize>() > limits.max_elements {
            return Err(PlanError::Limit(Limit::Elements));
        }

        let widths = Widths::of(version);
        let misfit = || match version {
            40 | 42 => line_blob.damaged("table rows"),
            _ => PlanError::UnknownVersion(version),
        };
        // The rows of lines have the width that fills their table with as many lines as there are.
        let lines = once(widths.line)
            .chain(LINE_WIDTHS)
            .find_map(|width| line_rows(line_blob.data, width, line_count))
            .ok_or_else(misfit)?;
        let (mut views, totals) = read_views(head).unwrap_or_default();
        // The table of views says how many dimensions there are.
        let dimensions = dimension_blob
            .len()
            .checked_div(2 * totals.dimensions)
            .into_iter()
            .chain(once(widths.dimension))
            .filter(|width| DIMENSION_WIDTHS.contains(width))
            .find_map(|width| rows(dimension_blob, width))
            .ok_or_else(misfit)?;
        let names = dimensions.iter().map(|row| usize::try_from(row.short(33)));
        let dimension_names: usize = names.flatten().sum();
        // The rows of texts and the point marks are those whose lengths of texts and names use up
        // the letters.
        let named = once(widths.text)
            .chain(TEXT_WIDTHS)
            .flat_map(|width| NODES.map(|node| (width, node)))
            .find_map(|(width, node)| {
                let texts = rows(text_blob.data, width)?;
                let mut lines = lines.clone();
                let (texts, nodes, _) =
                    share_letters(letters.data, texts, nodes.records, node, &mut lines)
                        .filter(|(_, _, rest)| *rest == dimension_names)?;
                Some((lines, texts, nodes))
            });
        let (lines, texts, nodes) = named.ok_or_else(misfit)?;

        let found = Totals {
            points: corners.len(),
            nodes: nodes.len(),
            lines: lines.len(),
            texts: texts.len(),
            dimensions: dimensions.len(),
        };
        let views_known = totals == found && !views.is_empty();
        if !views_known {
            views = vec![ViewRow {
                nodes: 0..found.nodes,
                lines: 0..found.lines,
                texts: 0..found.texts,
                dimensions: 0..found.dimensions,
                ..ViewRow::default()
            }];
        }
        Ok(Self {
            version,
            // Up to version 42 the preview stands before it; later it has a file of its own.
            program: records.iter().skip(1).take(2).find_map(Record::int),
            preview: records.get(1).map(|r| r.data).filter(|data| is_png(data)),
            views,
            views_known,
            points: corners
                .iter()
                .map(|p| [double(p, 0), double(p, 8)])
                .collect(),
            nodes,
            lines,
            texts,
            dimensions,
        })
    }

    /// Hands the plan over, view by view.
    pub(crate) fn build(&self, options: &Options, preview: Option<Vec<u8>>) -> Plan {
        let (unit, unit_known) = self.unit();
        let mut to = Builder::new(options, unit);
        for view in &self.views {
            to.add_view(View {
                number: view.number,
                name: plain(view.name, false),
                scale: view.scale,
            });
            for line in self.lines.get(view.lines.clone()).unwrap_or(&[]) {
                self.line(line, &mut to);
            }
            let dimensions = self.dimensions.get(view.dimensions.clone());
            for row in dimensions.unwrap_or(&[]) {
                to.dimension(&Dimension {
                    kind: row.short(0).into(),
                    points: [1, 3, 5, 7, 9, 11].map(|at| self.point(row.int(at))),
                    color: Paint::number(row.short(23)),
                });
            }
            for text in self.texts.get(view.texts.clone()).unwrap_or(&[]) {
                // Text that came in with a drawing of another program has plain Windows
                // characters.
                let foreign = text.row.int(24) == 10_000;
                to.text(Text {
                    corners: [0, 2, 4].map(|at| self.point(text.row.int(at))),
                    color: Paint::number(text.row.short(14)),
                    width_percent: text.row.short(21).into(),
                    content: plain(text.content, foreign),
                });
            }
            for node in self.nodes.get(view.nodes.clone()).unwrap_or(&[]) {
                to.mark(self.point(node.point), Paint::number(node.color));
            }
        }
        let origin = Origin {
            version: self.version,
            program: self.program,
            tested: matches!(self.version, 40 | 42 | 43),
            views_known: self.views_known,
            unit,
            unit_known,
        };
        to.finish(&origin, options, preview)
    }

    /// The point with a number, counted from one.
    fn point(&self, number: i32) -> Place {
        let index = usize::try_from(number).ok()?.checked_sub(1)?;
        self.points.get(index).copied()
    }

    fn line(&self, line: &LineRow<'_>, to: &mut Builder) {
        let row = line.row;
        let color = Paint::number(row.short(2));
        if color.number < 0 {
            return to.leave_out(What::Hidden, 1);
        }
        let (corners, _) = line.corners.as_chunks::<{ 2 * CORNER }>();
        let corners = corners.iter().map(|corner| {
            let corner = Row(corner);
            let step = match corner.short(0) {
                2 | 3 => Step::Arc(self.point(corner.int(1))),
                1 if corner.int(1) == 1 => Step::Gap,
                0 | 1 => Step::Straight,
                _ => Step::Unknown,
            };
            (self.point(corner.int(3)), step)
        });
        match row.short(11) {
            PICTURE_FRAME => to.leave_out(What::Picture, 1),
            TEXT_FRAME => {
                let name = windows(line.name);
                let text = if name.starts_with(RICH) {
                    rich(&name)
                } else {
                    RichText::default()
                };
                let mut places = corners.map(|(place, _)| place);
                to.framed(Framed {
                    corners: [(); 3].map(|()| places.next().flatten()),
                    color,
                    text,
                });
            }
            line_type => to.line(&Line {
                color,
                fill: Paint::number(row.short(3)),
                line_type: line_type.into(),
                pattern: row.short(13).into(),
                corners: corners.collect(),
            }),
        }
    }

    /// The unit of the coordinates, and whether that is certain. No place in the file says it, and
    /// files of one version differ. But the box of a text is as high as a capital letter, and that
    /// height stands beside it in tenths of a millimetre on paper.
    fn unit(&self) -> (Unit, bool) {
        let (mut metres, mut millimetres) = (0usize, 0usize);
        for view in &self.views {
            let Some(scale) = view.scale else { continue };
            for text in self.texts.get(view.texts.clone()).unwrap_or(&[]) {
                let corner = |at: usize| self.point(text.row.int(at));
                let (Some([x, y]), Some([top_x, top_y])) = (corner(0), corner(4)) else {
                    continue;
                };
                let on_paper = f64::from(text.row.real(8)) / 10.0;
                let ratio = (top_x - x).hypot(top_y - y) * scale / on_paper;
                if (0.5..2.0).contains(&ratio) {
                    millimetres += 1;
                } else if (0.5e-3..2.0e-3).contains(&ratio) {
                    metres += 1;
                }
            }
        }
        if metres == millimetres {
            // The plans of versions 40 and 42 have metres, those of version 43 millimetres.
            let likely = if self.version < 43 {
                Unit::Metre
            } else {
                Unit::Millimetre
            };
            return (likely, false);
        }
        let unit = if metres > millimetres {
            Unit::Metre
        } else {
            Unit::Millimetre
        };
        (unit, true)
    }
}

/// How many elements there are of each kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Totals {
    points: usize,
    nodes: usize,
    lines: usize,
    texts: usize,
    dimensions: usize,
}

/// The table of views before the drawing: around each name of 256 bytes stand the number of the
/// view, its scale and how many elements it has.
fn read_views<'a>(head: &[Record<'a>]) -> Option<(Vec<ViewRow<'a>>, Totals)> {
    const NAME: usize = 1;
    const COUNTS: usize = NAME + 34;
    let mut views = Vec::new();
    let mut totals = Totals::default();
    for view in head.windows(COUNTS + 7) {
        let length = |at: usize| view.get(at).map(|r| r.data.len());
        let is_view = [(NAME - 1, 4), (NAME, 256), (NAME + 1, 8), (NAME + 2, 4)]
            .iter()
            .all(|&(at, bytes)| length(at) == Some(bytes));
        if !is_view {
            continue;
        }
        let count = |at: usize| usize::try_from(view.get(COUNTS + at)?.int()?).ok();
        views.push(ViewRow {
            number: view.first()?.int()?,
            name: view.get(NAME)?.data,
            scale: view
                .get(NAME + 1)?
                .double()
                .filter(|scale| (1e-6..=1e6).contains(scale)),
            nodes: next_range(&mut totals.nodes, count(3)?)?,
            lines: next_range(&mut totals.lines, count(4)?)?,
            texts: next_range(&mut totals.texts, count(5)?)?,
            dimensions: next_range(&mut totals.dimensions, count(6)?)?,
        });
        next_range(&mut totals.points, count(0)?)?;
    }
    Some((views, totals))
}

fn next_range(at: &mut usize, count: usize) -> Option<Range<usize>> {
    let start = *at;
    *at = start.checked_add(count)?;
    Some(start..*at)
}

fn double(bytes: &[u8], at: usize) -> f64 {
    bytes
        .get(at..at + 8)
        .and_then(|b| b.try_into().ok())
        .map_or(f64::NAN, f64::from_be_bytes)
}

fn rows(blob: &[u8], width: usize) -> Option<Vec<Row<'_>>> {
    let rows = blob.chunks_exact(2 * width);
    rows.remainder().is_empty().then(|| rows.map(Row).collect())
}

/// Rows of the given width, each followed by the number of its corners and the corners. `None`
/// unless they fill the blob exactly and are as many as expected.
fn line_rows(mut blob: &[u8], width: usize, expected: usize) -> Option<Vec<LineRow<'_>>> {
    let mut lines = Vec::new();
    while !blob.is_empty() {
        let (row, rest) = blob.split_at_checked(2 * width)?;
        let (count, rest) = rest.split_at_checked(2)?;
        let count = usize::try_from(Row(count).short(0)).ok()?;
        let (corners, rest) = rest.split_at_checked(2 * CORNER * count)?;
        lines.push(LineRow {
            row: Row(row),
            corners,
            name: &[],
        });
        blob = rest;
    }
    (lines.len() == expected).then_some(lines)
}

/// All texts and names of the drawing stand in one record, one after the other without a mark
/// between them; the tables hold the lengths. Also tells how many letters are left for the names
/// of the dimensions. `None` if there are too few.
fn share_letters<'a>(
    letters: &'a [u8],
    texts: Vec<Row<'a>>,
    nodes: &[Record<'_>],
    node: (usize, usize),
    lines: &mut [LineRow<'a>],
) -> Option<(Vec<TextRow<'a>>, Vec<NodeRow>, usize)> {
    let mut rest = letters;
    let mut take = |length: Option<usize>| {
        let (taken, after) = rest.split_at_checked(length?)?;
        rest = after;
        Some(taken)
    };
    let texts = texts.into_iter().map(|row| {
        let content = take(row.count(28))?;
        // The name of the part that the text belongs to.
        take(usize::try_from(row.short(30)).ok())?;
        Some(TextRow { row, content })
    });
    let texts = texts.collect::<Option<Vec<_>>>()?;
    // The point marks have no table; every value is a record of its own.
    let (records, name) = node;
    let nodes = nodes.chunks(records).map(|node| {
        let number = |at: usize| node.get(at).and_then(Record::int);
        let complete = node.len() == records;
        take(usize::try_from(number(name).filter(|_| complete)?).ok())?;
        Some(NodeRow {
            point: number(0)?,
            color: Row(node.get(2)?.data).short(0),
        })
    });
    let nodes = nodes.collect::<Option<Vec<_>>>()?;
    for line in lines {
        line.name = take(line.row.count(33))?;
    }
    Some((texts, nodes, rest.len()))
}

/// The records between one marker and the next.
struct Section<'r, 'a> {
    marker: &'r Record<'a>,
    records: &'r [Record<'a>],
}

fn section<'r, 'a>(drawing: &'r [Record<'a>], name: &str) -> Result<Section<'r, 'a>> {
    let mut rest = drawing;
    while let Some((marker, records)) = rest.split_first() {
        if marker.marker() == Some(name) {
            let end = records.iter().position(|r| r.marker().is_some());
            let records = end.and_then(|end| records.get(..end)).unwrap_or(records);
            return Ok(Section { marker, records });
        }
        rest = records;
    }
    Err(PlanError::NoDrawing)
}

impl<'r, 'a> Section<'r, 'a> {
    fn next(&mut self) -> Result<&'r Record<'a>> {
        let (first, rest) = self
            .records
            .split_first()
            .ok_or_else(|| self.marker.damaged("section ends early"))?;
        self.records = rest;
        Ok(first)
    }

    fn count(&mut self) -> Result<usize> {
        let record = self.next()?;
        record
            .int()
            .and_then(|count| usize::try_from(count).ok())
            .ok_or_else(|| record.damaged("count"))
    }

    /// A count and then a record with that many values of `size` bytes.
    fn blob(&mut self, size: usize) -> Result<Record<'a>> {
        let count = self.count()?;
        let record = self.next()?;
        if count.checked_mul(size) != Some(record.data.len()) {
            return Err(record.damaged("length of a table"));
        }
        Ok(*record)
    }
}
