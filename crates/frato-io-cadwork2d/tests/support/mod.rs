//! Writes small plans by hand, byte by byte as `docs/specs/cadwork-2d-file.md` describes them:
//! here the older form of records, in [`stream`] the newer one of sections.

pub mod stream;

use std::io::{Cursor, Write};

pub type Point = (f64, f64);

/// A point of an element: a place, or a number that is written as it is.
#[derive(Clone, Copy)]
pub enum P {
    At(f64, f64),
    Number(i32),
}

/// How a line goes on after a corner.
#[derive(Clone, Copy)]
pub enum Go {
    Straight,
    /// Counterclockwise over a point.
    Left(f64, f64),
    /// Clockwise over a point.
    Right(f64, f64),
    Gap,
}

#[derive(Clone)]
pub struct Line {
    pub corners: Vec<(P, Go)>,
    pub color: i16,
    pub hatch_color: i16,
    pub line_type: i16,
    pub hatch: i16,
    pub name: Vec<u8>,
}

impl Line {
    pub fn new(corners: Vec<(P, Go)>) -> Self {
        Self {
            corners,
            color: 8,
            hatch_color: 8,
            line_type: 1,
            hatch: 0,
            name: b"Wand|Haus|EG".to_vec(),
        }
    }

    /// Straight from corner to corner.
    pub fn straight(corners: &[Point]) -> Self {
        let corners = corners.iter().map(|&(x, y)| (P::At(x, y), Go::Straight));
        Self::new(corners.collect())
    }
}

#[derive(Clone)]
pub struct Text {
    /// Lower left, lower right and upper left corner of the box.
    pub corners: [P; 3],
    pub content: Vec<u8>,
    /// The content in Unicode, as newer files have it.
    pub reads: &'static str,
    pub color: i16,
    pub percent: i16,
    /// 10000 for text from a drawing of another program.
    pub code: i32,
}

impl Text {
    pub fn new(corners: [P; 3], content: &[u8], reads: &'static str) -> Self {
        Self {
            corners,
            content: content.to_vec(),
            reads,
            color: 8,
            percent: 75,
            code: 20_000,
        }
    }
}

#[derive(Clone)]
pub struct Dimension {
    pub kind: i16,
    pub points: [P; 6],
}

pub const NODE_COLOR: i16 = 9;
pub const DIMENSION_COLOR: i16 = 3;

#[derive(Clone, Default)]
pub struct View {
    pub number: i32,
    pub name: &'static [u8],
    pub scale: f64,
    pub lines: Vec<Line>,
    pub texts: Vec<Text>,
    pub dimensions: Vec<Dimension>,
    pub nodes: Vec<P>,
}

/// How the older form is written.
#[derive(Clone, Copy)]
pub struct Form {
    /// The version that the file says it has.
    pub version: i32,
    /// The widths of the rows of lines, texts and dimensions in steps of two bytes.
    pub widths: [usize; 3],
    /// Records of a point mark.
    pub node: usize,
    /// How many of the units of the file are one metre.
    pub metre: f64,
}

pub const FORM_40: Form = Form {
    version: 40,
    widths: [50, 36, 52],
    node: 22,
    metre: 1.0,
};
pub const FORM_42: Form = Form {
    version: 42,
    widths: [53, 38, 53],
    ..FORM_40
};
/// Nobody knows how wide the rows of dimensions are.
pub const FORM_43: Form = Form {
    version: 43,
    widths: [57, 42, 61],
    node: 23,
    metre: 1000.0,
};

/// A zip archive with these entries.
pub fn packed(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, content) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(content).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn record(&mut self, data: &[u8]) {
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        self.0.extend(length);
        self.0.extend(data);
        self.0.extend(length);
    }

    pub fn int(&mut self, value: i32) {
        self.record(&value.to_be_bytes());
    }

    fn table(&mut self, count: usize, data: &[u8]) {
        self.int(i32::try_from(count).unwrap());
        self.record(data);
    }

    fn marker(&mut self, name: &str) {
        self.record(format!("***** {name} *****").as_bytes());
    }
}

/// A row of a table: zero but for the values at the given places.
fn row(width: usize, values: &[(usize, &[u8])]) -> Vec<u8> {
    let mut row = vec![0; 2 * width];
    for (at, bytes) in values {
        row[2 * at..2 * at + bytes.len()].copy_from_slice(bytes);
    }
    row
}

fn length(bytes: &[u8]) -> i32 {
    i32::try_from(bytes.len()).unwrap()
}

struct Points(Vec<Point>, f64);

impl Points {
    fn number(&mut self, point: P) -> i32 {
        match point {
            P::Number(number) => number,
            P::At(x, y) => {
                self.0.push((x * self.1, y * self.1));
                i32::try_from(self.0.len()).unwrap()
            }
        }
    }
}

pub const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";

/// The file up to the first section, with the table of views.
pub fn head(version: i32, views: &[(i32, &[u8], f64, [i32; 5])]) -> Writer {
    let mut out = Writer::default();
    out.int(version);
    if version < 43 {
        out.record(PICTURE);
    }
    out.int(21);
    out.record(&[b' '; 72]);
    // Every view begins with its number, which is the last record of the view before it.
    let number = |at: usize| views.get(at).map_or(2, |v| v.0);
    out.int(number(0));
    for (at, (_, name, scale, counts)) in views.iter().enumerate() {
        let mut padded = name.to_vec();
        padded.resize(256, b' ');
        out.record(&padded);
        out.record(&scale.to_be_bytes());
        for size in [
            4, 4, 4, 2, 2, 2, 2, 8, 4, 8, 8, 4, 4, 4, 4, 4, 8, 4, 4, 4, 8, 8, 8, 8, 8, 8, 8, 8, 8,
            8, 8, 8,
        ] {
            out.record(&vec![0; size]);
        }
        let [points, nodes, lines, texts, dimensions] = *counts;
        for count in [points, 0, 0, nodes, lines, texts, dimensions] {
            out.int(count);
        }
        for _ in 0..18 {
            out.int(0);
        }
        out.int(number(at + 1));
    }
    out
}

/// The whole file.
pub fn plan(form: Form, views: &[View]) -> Vec<u8> {
    let [line_width, text_width, dimension_width] = form.widths;
    let mut points = Points(vec![], form.metre);
    let (mut lines, mut texts, mut dimensions, mut nodes) = (vec![], vec![], vec![], vec![]);
    let (mut text_letters, mut line_letters): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
    let mut line_count = 0;
    let mut table = vec![];
    for view in views {
        let points_before = points.0.len();
        for line in &view.lines {
            line_count += 1;
            lines.extend(row(
                line_width,
                &[
                    (2, &line.color.to_be_bytes()),
                    (3, &line.hatch_color.to_be_bytes()),
                    (11, &line.line_type.to_be_bytes()),
                    (13, &line.hatch.to_be_bytes()),
                    (33, &length(&line.name).to_be_bytes()),
                ],
            ));
            lines.extend(i16::try_from(line.corners.len()).unwrap().to_be_bytes());
            for (at, &(corner, go)) in line.corners.iter().enumerate() {
                let (kind, on) = match go {
                    _ if at + 1 == line.corners.len() => (0i16, 0),
                    Go::Straight => (1, 0),
                    Go::Gap => (1, 1),
                    Go::Left(x, y) => (2, points.number(P::At(x, y))),
                    Go::Right(x, y) => (3, points.number(P::At(x, y))),
                };
                lines.extend(kind.to_be_bytes());
                lines.extend(on.to_be_bytes());
                lines.extend(points.number(corner).to_be_bytes());
                lines.extend(1i16.to_be_bytes());
            }
            line_letters.extend(&line.name);
        }
        for text in &view.texts {
            let [a, b, c] = text.corners.map(|p| points.number(p).to_be_bytes());
            let part = b"Balken|Haus|EG";
            // In tenths of a millimetre on paper.
            let height = match text.corners {
                [P::At(x, y), _, P::At(u, v)] => (u - x).hypot(v - y) * view.scale * 1e4,
                _ => 0.0,
            } as f32;
            texts.extend(row(
                text_width,
                &[
                    (0, &a),
                    (2, &b),
                    (4, &c),
                    (6, &c),
                    (8, &height.to_be_bytes()),
                    (14, &text.color.to_be_bytes()),
                    (21, &text.percent.to_be_bytes()),
                    (24, &text.code.to_be_bytes()),
                    (28, &length(&text.content).to_be_bytes()),
                    (30, &i16::try_from(part.len()).unwrap().to_be_bytes()),
                ],
            ));
            text_letters.extend(&text.content);
            text_letters.extend(part);
        }
        for dimension in &view.dimensions {
            let numbers = dimension.points.map(|p| points.number(p).to_be_bytes());
            let mut values: Vec<(usize, &[u8])> = numbers
                .iter()
                .enumerate()
                .map(|(at, number)| (1 + 2 * at, number.as_slice()))
                .collect();
            let (kind, color) = (dimension.kind.to_be_bytes(), DIMENSION_COLOR.to_be_bytes());
            values.extend([(0, kind.as_slice()), (23, color.as_slice())]);
            dimensions.extend(row(dimension_width, &values));
        }
        nodes.extend(view.nodes.iter().map(|&node| points.number(node)));
        let count = |n: usize| i32::try_from(n).unwrap();
        table.push((
            view.number,
            view.name,
            view.scale,
            [
                count(points.0.len() - points_before),
                count(view.nodes.len()),
                count(view.lines.len()),
                count(view.texts.len()),
                count(view.dimensions.len()),
            ],
        ));
    }

    let mut out = head(form.version, &table);
    out.marker("POINTS");
    let coordinates = points.0.iter().flat_map(|&(x, y)| [x, y, 2.5]);
    let coordinates: Vec<u8> = coordinates.flat_map(f64::to_be_bytes).collect();
    out.table(3 * points.0.len(), &coordinates);
    out.table(4 * points.0.len(), &vec![0; 8 * points.0.len()]);
    out.marker("PARABOLES");
    out.marker("CONIQUES");
    out.marker("NOEUDS");
    for &node in &nodes {
        let name = b"Punkt";
        out.int(node);
        out.int(0);
        out.record(&NODE_COLOR.to_be_bytes());
        for size in [4, 2, 2, 4, 4, 2, 4] {
            out.record(&vec![0; size]);
        }
        if form.node == 23 {
            out.record(&[0; 8]);
        }
        out.int(length(name));
        for size in [4, 2, 4, 2, 4, 8, 2, 2, 2, 2, 2] {
            out.record(&vec![0; size]);
        }
        text_letters.extend(name);
    }
    out.marker("LIGNES");
    out.table(lines.len() / 2, &lines);
    out.record(&vec![0; 4 * line_count]);
    out.marker("TEXTES");
    out.int(0);
    out.int(1);
    out.record(&[b' '; 32]);
    out.table(texts.len() / 2, &texts);
    text_letters.extend(line_letters);
    out.table(text_letters.len(), &text_letters);
    out.marker("COTES");
    if form.version == 43 && dimensions.is_empty() {
        out.int(-1); // The groups, which begin at once.
    } else {
        out.table(dimensions.len() / 2, &dimensions);
    }
    out.record(b"***EOF-OK***");
    out.0
}
