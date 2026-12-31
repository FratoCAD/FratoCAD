//! The second form of the drawing: sections with a name, all numbers with the low byte first,
//! texts in Unicode, and every element with its points. What the places in the elements mean is
//! written in `docs/specs/cadwork-2d-file.md`.
//!
//! An element has parts of varying length, and not all of them are known. So an element that does
//! not end where the next one begins does not cost the plan: the reader looks for the next one,
//! which it knows by its layer, its points and its counts.

use std::collections::BTreeMap;

use frato_io_dxf::Unit;

use crate::color::Paint;
use crate::error::{Limit, PlanError, Result};
use crate::left_out::What;
use crate::plan::{Builder, Dimension, Framed, Line, Origin, Place, Step, Text};
use crate::text::rich;
use crate::{Limits, Options, Plan, View};

/// A named section of the drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section<'a> {
    pub name: String,
    /// Where the data begin in the stream.
    pub offset: usize,
    pub data: &'a [u8],
}

const CONTENTS: &str = "TABLE OF CONTENT";
const MAX_SECTIONS: usize = 1000;
/// Longest name of a section and of a layer.
const MAX_NAME: usize = 1000;

/// Bytes with the low byte of each number first. A place outside has no value.
#[derive(Debug, Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn array<const N: usize>(self, at: usize) -> Option<[u8; N]> {
        self.0.get(at..at.checked_add(N)?)?.try_into().ok()
    }

    fn int(self, at: usize) -> Option<i32> {
        self.array(at).map(i32::from_le_bytes)
    }

    fn double(self, at: usize) -> Option<f64> {
        self.array(at).map(f64::from_le_bytes)
    }

    /// The number of an element: 8 bytes, of which the upper half has always been zero.
    fn number(self, at: usize) -> Option<u64> {
        let number = self.array(at).map(u64::from_le_bytes)?;
        (1..=u64::from(u32::MAX))
            .contains(&number)
            .then_some(number)
    }

    /// A number of things of which each needs `size` bytes, so that they still fit.
    fn count(self, at: usize, size: usize) -> Option<usize> {
        let count = usize::try_from(self.int(at)?).ok()?;
        let end = at.checked_add(4)?.checked_add(count.checked_mul(size)?)?;
        (end <= self.0.len()).then_some(count)
    }

    /// A text with its length before it, and where it ends. It ends with a zero, which belongs to
    /// its length; an empty text may lack it.
    fn text(self, at: usize) -> Option<(String, usize)> {
        let count = self.count(at, 2)?;
        let end = at + 4 + 2 * count;
        let (units, _) = self.0.get(at + 4..end)?.as_chunks::<2>();
        let units = match units.split_last() {
            Some((&[0, 0], units)) => units,
            Some(_) => return None,
            None => units,
        };
        let units = units.iter().map(|&unit| u16::from_le_bytes(unit));
        let letters = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER));
        Some((letters.collect(), end))
    }

    /// The first two of the three coordinates of a point.
    fn place(self, at: usize) -> Place {
        let [x, y] = [self.double(at)?, self.double(at.checked_add(8)?)?];
        (x.is_finite() && y.is_finite()).then_some([x, y])
    }
}

fn marker(name: &str) -> Vec<u8> {
    let text = format!("\n***** {name} *****\n\0");
    let units = text.encode_utf16().flat_map(u16::to_le_bytes);
    let length = u32::try_from(text.len()).unwrap_or(0).to_le_bytes();
    length.into_iter().chain(units).collect()
}

/// Whether these bytes are a drawing of the second form.
pub(crate) fn is_stream(bytes: &[u8]) -> bool {
    bytes.starts_with(&marker("INFORMATION"))
}

/// The sections of a drawing of the second form, which are listed at its end.
pub fn sections(bytes: &[u8]) -> Result<Vec<Section<'_>>> {
    if !is_stream(bytes) {
        return Err(PlanError::NotAPlan);
    }
    let damaged = |offset| PlanError::Damaged {
        offset,
        what: "list of sections",
    };
    let marker = marker(CONTENTS);
    let list = bytes.windows(marker.len()).rposition(|w| w == marker);
    let list = list.ok_or(damaged(bytes.len()))?;
    let data = Bytes(bytes);
    let at = list + marker.len();
    let count = data.count(at, 8).filter(|&count| count <= MAX_SECTIONS);
    let count = count.ok_or(damaged(at))?;
    let mut starts = Vec::with_capacity(count + 1);
    for number in 0..count {
        let place = at + 4 + 8 * number;
        let start = data.array(place).map(u64::from_le_bytes);
        let start = start.and_then(|start| usize::try_from(start).ok());
        let start = start.filter(|&start| start < list);
        starts.push(start.ok_or(damaged(place))?);
    }
    let ends = starts.iter().copied().skip(1).chain([list]);
    let sections = starts.iter().zip(ends).map(|(&start, end)| {
        let section = Bytes(bytes.get(..end)?);
        section.count(start, 2).filter(|&count| count <= MAX_NAME)?;
        let (name, offset) = section.text(start)?;
        let name = name.strip_prefix("\n***** ")?.strip_suffix(" *****\n")?;
        Some(Section {
            name: name.to_owned(),
            offset,
            data: section.0.get(offset..)?,
        })
    });
    sections
        .zip(&starts)
        .map(|(section, &start)| section.ok_or(damaged(start)))
        .collect()
}

/// Where things stand in the elements. It changed with the file version.
#[derive(Debug, Clone, Copy)]
struct Layout {
    /// Bytes after the name of a layer; the first are its scale.
    layer: usize,
    /// Bytes after the last layer.
    layers_end: &'static [usize],
    /// From one point to the next in texts, dimensions, point marks and frames.
    point: usize,
    line: LineLayout,
    /// The length of the content of a text, and the bytes after the content.
    text: (usize, usize),
    /// The length of the name of a point mark, and the bytes after it.
    node: (usize, usize),
    dimension: usize,
    /// The corners of a frame, the length of its text, and the bytes after the text.
    frame: (usize, usize, usize),
}

#[derive(Debug, Clone, Copy)]
struct LineLayout {
    /// A count and as many whole numbers.
    numbers: usize,
    /// That count; `None` if it is that of the points.
    count: Option<usize>,
    /// Bytes from there to the name, and from the name to the corners. `None` without a name.
    name: Option<(usize, usize)>,
    /// Bytes between the whole numbers and the corners without a name.
    gap: usize,
    /// Bytes after the points.
    end: usize,
}

/// File versions 29 and 30.
const LAYOUT_30: Layout = Layout {
    layer: 200,
    layers_end: &[56, 60],
    point: 24,
    line: LineLayout {
        numbers: 216,
        count: Some(10),
        name: Some((40, 16)),
        gap: 0,
        end: 24,
    },
    text: (217, 180),
    node: (142, 209),
    dimension: 428,
    frame: (354, 450, 16),
};
/// File version 33.
const LAYOUT_33: Layout = Layout {
    layer: 221,
    layers_end: &[56, 60],
    point: 28,
    line: LineLayout {
        numbers: 224,
        count: None,
        name: None,
        gap: 12,
        end: 92,
    },
    text: (233, 100),
    node: (146, 145),
    dimension: 376,
    frame: (274, 386, 16),
};

/// Unknown texts in a line can push its corners back; they are looked for this far.
const LATER: usize = 64 * 1024;

/// An element with the index of its view.
struct Found<T> {
    view: usize,
    /// False for one that cadwork does not draw.
    visible: bool,
    element: T,
}

/// All elements of a section that could be read.
struct Elements<T> {
    list: Vec<Found<T>>,
    /// How many the section promises beyond that.
    missing: usize,
    /// Whether they fill the section without a gap.
    exact: bool,
}

/// An element, where the known part of it ends, and where the next one usually begins.
type Read<T> = Option<(T, usize, usize)>;

/// The corners of a line, the number of its points, and where they end.
struct Chain {
    corners: Vec<(Place, Step)>,
    points: usize,
    end: usize,
}

struct Reader<'a> {
    data: Bytes<'a>,
    layout: &'static Layout,
    /// The layers by number, with the index of their view.
    layers: &'a BTreeMap<i32, usize>,
    /// Steps of work left, so that no file can make the search for elements endless.
    steps: usize,
}

impl<'a> Reader<'a> {
    fn new(data: Bytes<'a>, layout: &'static Layout, layers: &'a BTreeMap<i32, usize>) -> Self {
        Self {
            data,
            layout,
            layers,
            steps: data.0.len().saturating_mul(4).saturating_add(1 << 20),
        }
    }

    fn spend(&mut self, steps: usize) -> Option<()> {
        self.steps = self.steps.checked_sub(steps)?;
        Some(())
    }

    /// Reads the elements one after the other. Where one does not end as usual, the next one is
    /// looked for.
    fn elements<T>(&mut self, read: fn(&mut Self, usize) -> Read<T>) -> Elements<T> {
        let count = self.data.count(0, 0).unwrap_or(0);
        let mut list = Vec::new();
        let (mut at, mut known, mut exact) = (4, 4, true);
        while list.len() < count {
            let mut next = self.element(at, read);
            if next.is_none() {
                exact = false;
                let data = self.data;
                next = (known..data.0.len()).find_map(|at| self.element(at, read));
            }
            let Some((found, end_known, end)) = next else {
                break;
            };
            list.push(found);
            (known, at) = (end_known, end);
        }
        Elements {
            missing: count - list.len(),
            exact: exact && (count == 0 || at == self.data.0.len()),
            list,
        }
    }

    /// Every element begins with its number, its layer and whether it is drawn.
    fn element<T>(&mut self, at: usize, read: fn(&mut Self, usize) -> Read<T>) -> Read<Found<T>> {
        self.data.number(at)?;
        let view = *self.layers.get(&self.data.int(at + 8)?)?;
        let [visible] = self.data.array(at + 12)?;
        if visible > 1 {
            return None;
        }
        let (element, known, end) = read(self, at)?;
        let found = Found {
            view,
            visible: visible == 1,
            element,
        };
        Some((found, known, end))
    }

    /// The colour with this number and, where it has one, its value.
    fn paint(&self, number: usize, value: usize) -> Option<Paint> {
        Some(Paint {
            number: self.data.int(number)?,
            value: self.data.int(value)?,
        })
    }

    /// The corners of a box. Only a parallelogram is one, and not one point.
    fn corners(&self, at: usize, opposite: [[usize; 2]; 2]) -> Option<[Place; 4]> {
        let corners = [0, 1, 2, 3].map(|n| self.data.place(at + n * self.layout.point));
        let sum = |[a, b]: [usize; 2]| {
            let ([ax, ay], [bx, by]) = ((*corners.get(a)?)?, (*corners.get(b)?)?);
            Some([ax + bx, ay + by])
        };
        let ([ax, ay], [bx, by]) = (sum(opposite[0])?, sum(opposite[1])?);
        let size = ax.abs().max(ay.abs()).max(1.0);
        let off = (ax - bx).abs().max((ay - by).abs());
        let is_box = off <= 1e-9 * size && corners.iter().any(|corner| *corner != corners[0]);
        is_box.then_some(corners)
    }

    fn line(&mut self, at: usize) -> Read<Line> {
        let layout = &self.layout.line;
        let (color, fill) = (self.paint(at + 20, at + 28)?, self.paint(at + 24, at + 32)?);
        let (line_type, pattern) = (self.data.int(at + 44)?, self.data.int(at + 52)?);
        let count = self.data.count(at + layout.numbers, 4)?;
        let after = at + layout.numbers + 4 + 4 * count;
        let usual = match layout.name {
            None => Some(after + layout.gap),
            Some((before, behind)) => {
                let name = after + before;
                let length = self.data.count(name, 2);
                length.map(|length| name + 4 + 2 * length + behind)
            }
        };
        let chain = match usual.and_then(|usual| self.chain(usual)) {
            Some(chain) => chain,
            // The numbers tell whether this can be the line that the corners belong to.
            None => (after..after + LATER)
                .find_map(|later| {
                    self.spend(1)?;
                    self.chain(later).filter(|chain| chain.corners.len() > 1)
                })
                .filter(|chain| count == layout.count.unwrap_or(chain.points))?,
        };
        let line = Line {
            color,
            fill,
            line_type,
            pattern,
            corners: chain.corners,
        };
        Some((line, chain.end, chain.end + layout.end))
    }

    /// The corners of a line and its points: a count and four numbers for each corner (how the
    /// line goes on, the point on an arc or whether the piece is a gap, the point, 1), a count and
    /// the points.
    fn chain(&mut self, at: usize) -> Option<Chain> {
        let data = self.data;
        let count = data.count(at, 16).filter(|&count| count > 0)?;
        let points = at + 4 + 16 * count;
        let point_count = data.count(points, 24)?;
        let number = |at: usize| data.int(at);
        // The last corner is the end; -1 is the first point again.
        let is_corner = |n: usize| {
            let corner = at + 4 + 16 * n;
            let [kind, point, one] = [number(corner)?, number(corner + 8)?, number(corner + 12)?];
            let there =
                point == -1 || usize::try_from(point).is_ok_and(|p| (1..=point_count).contains(&p));
            let ends = kind == 0;
            Some(one == 1 && there && (0..=99).contains(&kind) && ends == (n + 1 == count))
        };
        let checked = (0..count)
            .take_while(|&n| is_corner(n) == Some(true))
            .count();
        self.spend(checked)?;
        if checked < count {
            return None;
        }
        let place = |number: i32| -> Place {
            let number = usize::try_from(number).unwrap_or(1).checked_sub(1)?;
            let inside = number < point_count;
            inside.then(|| data.place(points + 4 + 24 * number))?
        };
        let corner = |n: usize| {
            let corner = at + 4 + 16 * n;
            let (kind, on) = (number(corner)?, number(corner + 4)?);
            let step = match kind {
                2 | 3 => Step::Arc(place(on)),
                1 if on == 1 => Step::Gap,
                0 | 1 => Step::Straight,
                _ => Step::Unknown,
            };
            Some((place(number(corner + 8)?), step))
        };
        let corners = (0..count).map(corner).collect::<Option<_>>()?;
        Some(Chain {
            corners,
            points: point_count,
            end: points + 4 + 24 * point_count,
        })
    }

    fn text(&mut self, at: usize) -> Read<Text> {
        let (length, end) = self.layout.text;
        // Lower left, lower right, upper left, upper right.
        let [left, right, top, _] = self.corners(at + 16, [[0, 3], [1, 2]])?;
        let rest = at + 16 + 4 * self.layout.point;
        self.spend(self.data.count(at + length, 2)?)?;
        let (content, known) = self.data.text(at + length)?;
        let text = Text {
            corners: [left, right, top],
            color: self.paint(rest + 16, rest + 20)?,
            width_percent: self.data.int(rest + 36)?,
            content: content.trim_end().to_owned(),
        };
        Some((text, known, known + end))
    }

    /// A text with formatting.
    fn frame(&mut self, at: usize) -> Read<Framed> {
        let (corners, length, end) = self.layout.frame;
        // Upper left, upper right, lower right, lower left.
        let [left, right, below, _] = self.corners(at + corners, [[0, 2], [1, 3]])?;
        self.spend(self.data.count(at + length, 2)?)?;
        let (content, known) = self.data.text(at + length)?;
        let framed = Framed {
            corners: [left, right, below],
            color: self.paint(at + 22, at + 26)?,
            text: rich(&content),
        };
        Some((framed, known, known + end))
    }

    fn dimension(&mut self, at: usize) -> Read<Dimension> {
        let kind = self
            .data
            .int(at + 16)
            .filter(|kind| (1..=99).contains(kind))?;
        let points = [0, 1, 2, 3, 4, 5].map(|n| self.data.place(at + 20 + n * self.layout.point));
        let rest = at + 20 + 6 * self.layout.point;
        if points.contains(&None) || points.iter().all(|point| *point == points[0]) {
            return None;
        }
        let dimension = Dimension {
            kind,
            points,
            color: self.paint(rest + 36, rest + 40)?,
        };
        Some((dimension, rest + 44, at + self.layout.dimension))
    }

    fn node(&mut self, at: usize) -> Read<(Place, Paint)> {
        let place = self.data.place(at + 13)?;
        let rest = at + 13 + self.layout.point;
        let color = self.paint(rest + 4, rest + 8)?;
        // Bytes without a meaning, most often zeros, are no point mark.
        if !(0..=999).contains(&color.number) || (color.number == 0 && place == [0.0, 0.0]) {
            return None;
        }
        let (length, end) = self.layout.node;
        let name = self.data.count(at + length, 2);
        let end = name.map_or(rest + 12, |count| at + length + 4 + 2 * count + end);
        Some(((Some(place), color), rest + 12, end))
    }
}

struct Drawing<'a> {
    version: i32,
    sections: Vec<Section<'a>>,
    views: Vec<View>,
    layers: BTreeMap<i32, usize>,
    /// The known layouts, the likelier one first.
    layouts: [&'static Layout; 2],
}

pub(crate) fn read(bytes: &[u8], options: &Options, preview: Option<Vec<u8>>) -> Result<Plan> {
    let sections = sections(bytes)?;
    let drawing = Drawing::new(sections, &options.limits)?;
    let mut to = Builder::new(options, Unit::Millimetre);
    for view in &drawing.views {
        to.add_view(view.clone());
    }
    for (name, what) in [
        ("IMAGE", What::Picture),
        ("PDF", What::Picture),
        ("TEXTBOX", What::TextBox),
    ] {
        to.leave_out(what, drawing.count(name));
    }
    let read = [
        drawing.each("LINE", Reader::line, &mut to, |to, line| to.line(&line)),
        drawing.each("PARAGRAPH", Reader::frame, &mut to, Builder::framed),
        drawing.each("DIMENSION", Reader::dimension, &mut to, |to, dimension| {
            to.dimension(&dimension);
        }),
        drawing.each("TEXT", Reader::text, &mut to, Builder::text),
        drawing.each("NODE", Reader::node, &mut to, |to, (at, color)| {
            to.mark(at, color);
        }),
    ];
    let (found, missing) = read
        .into_iter()
        .fold((0, 0), |sum, part| (sum.0 + part.0, sum.1 + part.1));
    // A plan that can hardly be read has a layout that nobody knows.
    if missing > found {
        return Err(PlanError::UnknownVersion(drawing.version));
    }
    to.leave_out(What::Unreadable, missing);
    let origin = Origin {
        version: drawing.version,
        program: None,
        tested: matches!(drawing.version, 29 | 30 | 33),
        views_known: true,
        unit: Unit::Millimetre,
        unit_known: true,
    };
    Ok(to.finish(&origin, options, preview))
}

impl<'a> Drawing<'a> {
    fn new(sections: Vec<Section<'a>>, limits: &Limits) -> Result<Self> {
        let first = sections.first().ok_or(PlanError::NoDrawing)?;
        let version = Bytes(first.data).int(0).ok_or(PlanError::Damaged {
            offset: first.offset,
            what: "version",
        })?;
        let layouts = if version <= 31 {
            [&LAYOUT_30, &LAYOUT_33]
        } else {
            [&LAYOUT_33, &LAYOUT_30]
        };
        let mut drawing = Self {
            version,
            sections,
            views: Vec::new(),
            layers: BTreeMap::new(),
            layouts,
        };
        let kinds = ["LINE", "PARAGRAPH", "DIMENSION", "TEXT", "NODE"];
        let elements = kinds.map(|name| drawing.count(name));
        if elements.iter().sum::<usize>() > limits.max_elements {
            return Err(PlanError::Limit(Limit::Elements));
        }
        let data = drawing.section("LAYER").ok_or(PlanError::NoDrawing)?;
        let views = layouts.iter().find_map(|layout| read_layers(data, layout));
        drawing.views = views.ok_or(PlanError::UnknownVersion(version))?;
        for (index, view) in drawing.views.iter().enumerate() {
            drawing.layers.entry(view.number).or_insert(index);
        }
        Ok(drawing)
    }

    fn section(&self, name: &str) -> Option<Bytes<'a>> {
        let section = self.sections.iter().find(|section| section.name == name);
        section.map(|section| Bytes(section.data))
    }

    /// How many elements a section says it has.
    fn count(&self, name: &str) -> usize {
        let count = self.section(name).and_then(|data| data.int(0));
        count
            .and_then(|count| usize::try_from(count).ok())
            .unwrap_or(0)
    }

    /// Hands the elements of a section to the plan. Tells how many were read and how many not.
    fn each<'s, T>(
        &'s self,
        name: &str,
        read: fn(&mut Reader<'s>, usize) -> Read<T>,
        to: &mut Builder,
        put: fn(&mut Builder, T),
    ) -> (usize, usize) {
        let mut best: Option<Elements<T>> = None;
        let data = self.section(name).filter(|_| self.count(name) > 0);
        for layout in self.layouts {
            let Some(data) = data else { break };
            let found = Reader::new(data, layout, &self.layers).elements(read);
            let exact = found.exact;
            if exact
                || best
                    .as_ref()
                    .is_none_or(|b| found.list.len() > b.list.len())
            {
                best = Some(found);
            }
            if exact {
                break;
            }
        }
        let Some(Elements { list, missing, .. }) = best else {
            return (0, 0);
        };
        let count = list.len();
        for found in list {
            if found.visible {
                to.turn_to(found.view);
                put(to, found.element);
            } else {
                to.leave_out(What::Hidden, 1);
            }
        }
        (count, missing)
    }
}

/// The layers: number, name and scale. `None` if they do not fill the section.
fn read_layers(data: Bytes<'_>, layout: &Layout) -> Option<Vec<View>> {
    let count = data.count(0, layout.layer)?;
    let mut views = Vec::new();
    let mut at = 4;
    for _ in 0..count {
        data.count(at + 4, 2).filter(|&count| count <= MAX_NAME)?;
        let (name, rest) = data.text(at + 4)?;
        views.push(View {
            number: data.int(at)?,
            name: name.trim_end().to_owned(),
            scale: data
                .double(rest)
                .filter(|scale| (1e-6..=1e6).contains(scale)),
        });
        at = rest + layout.layer;
    }
    let end = data.0.len().checked_sub(at)?;
    layout.layers_end.contains(&end).then_some(views)
}
