//! The newer form: named sections, the low byte first.

use super::{DIMENSION_COLOR, Go, NODE_COLOR, P, Point, View};

/// How the elements are laid out.
#[derive(Clone, Copy)]
pub struct Form {
    pub version: i32,
    /// Lengths and places of version 33; else those of 29 and 30.
    pub late: bool,
    /// Every element has data in it that nobody knows about, before and after its known parts.
    pub surprises: bool,
}

pub const FORM_30: Form = Form {
    version: 30,
    late: false,
    surprises: false,
};
pub const FORM_33: Form = Form {
    version: 33,
    late: true,
    surprises: false,
};

/// Things that only this form has, or has another way.
#[derive(Default)]
pub struct More {
    /// Counts of the sections with pictures and with text boxes.
    pub pictures: i32,
    pub text_boxes: i32,
    /// Red, green, blue and 0 for the colours 996 of a line and of its area.
    pub values: [[u8; 4]; 2],
    /// The first line lies on a layer that is not there.
    pub lost_line: bool,
    /// The first corner of the last line goes on in a way that nobody knows.
    pub strange_curve: bool,
}

struct Bytes(Vec<u8>);

impl Bytes {
    fn int(&mut self, value: i32) {
        self.0.extend(value.to_le_bytes());
    }

    fn count(&mut self, value: usize) {
        self.int(i32::try_from(value).unwrap());
    }

    fn text(&mut self, text: &str) {
        let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
        self.count(units.len());
        self.0
            .extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    }

    /// Zeros up to a place that is counted from `start`.
    fn up_to(&mut self, start: usize, place: usize) {
        assert!(self.0.len() <= start + place);
        self.0.resize(start + place, 0);
    }

    fn put(&mut self, at: usize, bytes: &[u8]) {
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
    }

    /// The numbers of the file are millimetres.
    fn point(&mut self, (x, y): Point, late: bool) {
        for value in [1000.0 * x, 1000.0 * y, 2.5] {
            self.0.extend(value.to_le_bytes());
        }
        if late {
            self.int(0);
        }
    }

    fn head(&mut self, number: &mut u64, layer: i32, drawn: bool) -> usize {
        *number += 7;
        let start = self.0.len();
        self.0.extend(number.to_le_bytes());
        self.int(layer);
        self.0.push(u8::from(drawn));
        start
    }

    /// A text, and numbers that look like the beginning of an element on layer 1.
    fn surprise(&mut self, form: Form) {
        if form.surprises {
            self.text("Pfosten|Haus|EG");
            for value in [534, 0, 1, 1] {
                self.int(value);
            }
            self.up_to(self.0.len(), 400);
        }
    }
}

fn place(point: P) -> Point {
    match point {
        P::At(x, y) => (x, y),
        P::Number(_) => (0.0, 0.0),
    }
}

/// The letters of Windows that the tests use have the same numbers in Unicode.
fn letters(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

pub fn plan(form: Form, views: &[View], more: &More) -> Vec<u8> {
    let late = form.late;
    let empty = || Bytes(vec![0; 4]);
    let [mut lines, mut frames, mut texts, mut dimensions, mut nodes] = [(); 5].map(|()| empty());
    let mut counts = [0i32; 5];
    let mut number = 100u64;
    let last_line = views.iter().map(|v| v.lines.len()).sum::<usize>();
    let mut line_number = 0;
    for view in views {
        for line in &view.lines {
            line_number += 1;
            if line.line_type == 0 {
                counts[1] += 1;
                let start = frames.head(&mut number, view.number, true);
                frames.up_to(start, 22);
                frames.int(line.color.into());
                frames.up_to(start, if late { 274 } else { 354 });
                for corner in 0..4 {
                    frames.point(place(line.corners[corner].0), late);
                }
                frames.up_to(start, if late { 386 } else { 450 });
                frames.text(&letters(&line.name));
                frames.up_to(frames.0.len(), 16);
                frames.surprise(form);
                continue;
            }
            counts[0] += 1;
            let layer = if more.lost_line && counts[0] == 1 {
                -5
            } else {
                view.number
            };
            let start = lines.head(&mut number, layer, line.color >= 0);
            lines.up_to(start, if late { 224 } else { 216 });
            let [color, fill] = [line.color, line.hatch_color].map(i32::from);
            for (at, value) in [
                (20, color.abs()),
                (24, fill),
                (44, line.line_type.into()),
                (52, line.hatch.into()),
            ] {
                lines.put(start + at, &value.to_le_bytes());
            }
            lines.put(start + 28, &more.values[0]);
            lines.put(start + 32, &more.values[1]);

            // Each point stands once; the last corner of a closed line is the first point again.
            let mut points: Vec<Point> = Vec::new();
            let mut corners = Vec::new();
            let last = line.corners.len() - 1;
            for (at, &(corner, go)) in line.corners.iter().enumerate() {
                let corner = place(corner);
                let index = if at == last && last > 1 && corner == points[0] {
                    -1
                } else {
                    points.push(corner);
                    i32::try_from(points.len()).unwrap()
                };
                let mut over = |x, y| {
                    points.push((x, y));
                    i32::try_from(points.len()).unwrap()
                };
                let (kind, on) = match go {
                    _ if at == last => (0, 0),
                    Go::Straight => (1, 0),
                    Go::Gap => (1, 1),
                    Go::Left(x, y) => (2, over(x, y)),
                    Go::Right(x, y) => (3, over(x, y)),
                };
                let strange = more.strange_curve && line_number == last_line && at == 0;
                corners.push([if strange { 7 } else { kind }, on, index, 1]);
            }
            let numbers = if late { points.len() } else { 10 };
            lines.count(numbers);
            lines.up_to(lines.0.len(), 4 * numbers);
            if late {
                lines.up_to(lines.0.len(), 12);
                lines.surprise(form);
            } else {
                lines.up_to(lines.0.len(), 40);
                lines.text(&letters(&line.name));
                lines.up_to(lines.0.len(), 16);
            }
            lines.count(corners.len());
            corners.iter().flatten().for_each(|&v| lines.int(v));
            lines.count(points.len());
            points.iter().for_each(|&p| lines.point(p, false));
            lines.up_to(lines.0.len(), if late { 92 } else { 24 });
            lines.surprise(form);
        }
        for text in &view.texts {
            counts[2] += 1;
            let start = texts.head(&mut number, view.number, true);
            texts.up_to(start, 16);
            let [a, b, c] = text.corners.map(place);
            for corner in [a, b, c, (b.0 + c.0 - a.0, b.1 + c.1 - a.1)] {
                texts.point(corner, late);
            }
            let rest = texts.0.len();
            texts.up_to(start, if late { 233 } else { 217 });
            texts.put(rest + 16, &i32::from(text.color).to_le_bytes());
            texts.put(rest + 36, &i32::from(text.percent).to_le_bytes());
            texts.text(text.reads);
            texts.up_to(texts.0.len(), if late { 100 } else { 180 });
            texts.surprise(form);
        }
        for dimension in &view.dimensions {
            counts[3] += 1;
            let start = dimensions.head(&mut number, view.number, true);
            dimensions.up_to(start, 16);
            dimensions.int(dimension.kind.into());
            for point in dimension.points {
                dimensions.point(place(point), late);
            }
            let rest = dimensions.0.len();
            dimensions.up_to(start, if late { 376 } else { 428 });
            dimensions.put(rest + 36, &i32::from(DIMENSION_COLOR).to_le_bytes());
            dimensions.surprise(form);
        }
        for &node in &view.nodes {
            counts[4] += 1;
            let start = nodes.head(&mut number, view.number, true);
            nodes.point(place(node), late);
            let rest = nodes.0.len();
            nodes.up_to(start, if late { 146 } else { 142 });
            nodes.put(rest + 4, &i32::from(NODE_COLOR).to_le_bytes());
            nodes.text("Punkt");
            nodes.up_to(nodes.0.len(), if late { 145 } else { 209 });
            nodes.surprise(form);
        }
    }
    for (section, count) in [
        &mut lines,
        &mut frames,
        &mut texts,
        &mut dimensions,
        &mut nodes,
    ]
    .into_iter()
    .zip(counts)
    {
        section.put(0, &count.to_le_bytes());
    }

    let mut information = Bytes(vec![]);
    information.int(form.version);
    information.int(0);
    information.text("path and licence");
    let mut layers = Bytes(vec![]);
    layers.count(views.len());
    for view in views {
        layers.int(view.number);
        layers.text(&letters(view.name));
        let tail = layers.0.len();
        layers.0.extend(view.scale.to_le_bytes());
        layers.up_to(tail, if late { 221 } else { 200 });
    }
    layers.up_to(layers.0.len(), 56);
    let only = |count: i32| Bytes(count.to_le_bytes().to_vec());

    let mut out = Bytes(vec![]);
    let mut starts = Vec::new();
    for (name, section) in [
        ("INFORMATION", information),
        ("LAYER", layers),
        ("NODE", nodes),
        ("LINE", lines),
        ("TEXT", texts),
        ("DIMENSION", dimensions),
        ("PARAGRAPH", frames),
        ("TEXTBOX", only(more.text_boxes)),
        ("IMAGE", only(more.pictures)),
        ("PDF", only(0)),
    ] {
        starts.push(out.0.len() as u64);
        out.text(&format!("\n***** {name} *****\n"));
        out.0.extend(section.0);
    }
    out.text("\n***** TABLE OF CONTENT *****\n");
    out.count(starts.len());
    out.0
        .extend(starts.iter().flat_map(|start| start.to_le_bytes()));
    out.0
}
