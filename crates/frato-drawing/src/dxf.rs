use std::io::Write;

use frato_geom::DVec2;

use crate::sheet::{Dash, Line, LineKind, Sheet};

/// Writes one sheet as DXF, release 12, its texts in the code page Windows-1252 that the header names.
///
/// Everything lies in model space, multiplied by the sheet's scale, so that one drawing unit is one
/// millimetre of the part. Across a break line the drawing is shorter than the part, and a view of
/// an end may have a smaller scale of its own, which then stands beside it. Every kind of line has
/// its layer; texts and filled arrow heads have one each. Lines that somebody drew with a pen of their own have a layer
/// for each width.
pub fn to_dxf(sheet: &Sheet) -> Vec<u8> {
    let scale = sheet.scale;
    let mut out = Tags(Vec::new());
    out.tag(0, "SECTION").tag(2, "HEADER");
    out.tag(9, "$ACADVER").tag(1, "AC1009");
    // 4 is for millimetres.
    out.tag(9, "$INSUNITS").tag(70, 4);
    out.tag(9, "$DWGCODEPAGE").tag(3, "ANSI_1252");
    out.tag(9, "$INSBASE").point(0, DVec2::ZERO);
    out.tag(9, "$EXTMIN").point(0, DVec2::ZERO);
    out.tag(9, "$EXTMAX").point(0, sheet.size * scale);
    out.tag(9, "$LTSCALE").number(40, 1.0);
    out.tag(0, "ENDSEC");
    out.tag(0, "SECTION").tag(2, "TABLES");
    let pens = sheet.pens();
    let is_dotted = pens.iter().any(|pen| pen.dash == Dash::Dotted);
    let count = 3 + usize::from(is_dotted);
    out.tag(0, "TABLE").tag(2, "LTYPE").tag(70, count);
    line_type(&mut out, "CONTINUOUS", &[], scale);
    line_type(&mut out, "FRATO_DASHED", LineKind::Hidden.pattern(), scale);
    line_type(&mut out, "FRATO_CENTRE", LineKind::Centre.pattern(), scale);
    if is_dotted {
        let dash = Dash::Dotted;
        line_type(&mut out, name_of(dash), dash.pattern(), scale);
    }
    out.tag(0, "ENDTAB");
    let layer = |kind: LineKind| match kind {
        LineKind::Existing => (kind.name(), 8, "CONTINUOUS"),
        LineKind::Demolished => (kind.name(), 2, "FRATO_DASHED"),
        LineKind::NewWork => (kind.name(), 1, "CONTINUOUS"),
        LineKind::Cut | LineKind::Layer | LineKind::Visible => (kind.name(), 7, "CONTINUOUS"),
        LineKind::Edge => (kind.name(), 4, "CONTINUOUS"),
        LineKind::Hidden | LineKind::Above => (kind.name(), 8, "FRATO_DASHED"),
        LineKind::Centre => (kind.name(), 1, "FRATO_CENTRE"),
        LineKind::Hatch => (kind.name(), 9, "CONTINUOUS"),
        LineKind::Dimension => (kind.name(), 3, "CONTINUOUS"),
        LineKind::Frame => (kind.name(), 5, "CONTINUOUS"),
    };
    let mut layers: Vec<_> = sheet.kinds().into_iter().map(layer).collect();
    let mut widths: Vec<String> = pens.iter().map(|pen| pen_layer(pen.width)).collect();
    widths.dedup();
    let widths = widths.iter().map(|name| (name.as_str(), 7, "CONTINUOUS"));
    layers.extend(widths);
    layers.extend([("ARROWS", 3, "CONTINUOUS"), ("TEXT", 2, "CONTINUOUS")]);
    out.tag(0, "TABLE").tag(2, "LAYER").tag(70, layers.len());
    for (name, colour, line_type) in layers {
        out.tag(0, "LAYER").tag(2, name).tag(70, 0);
        out.tag(62, colour).tag(6, line_type);
    }
    out.tag(0, "ENDTAB");
    out.tag(0, "TABLE").tag(2, "STYLE").tag(70, 1);
    out.tag(0, "STYLE").tag(2, "FRATO").tag(70, 0);
    out.number(40, 0.0).number(41, 1.0).number(50, 0.0);
    out.tag(71, 0).number(42, 2.5 * scale);
    out.tag(3, "arial.ttf").tag(4, "");
    out.tag(0, "ENDTAB").tag(0, "ENDSEC");
    out.tag(0, "SECTION").tag(2, "BLOCKS").tag(0, "ENDSEC");
    out.tag(0, "SECTION").tag(2, "ENTITIES");
    for shade in &sheet.shades {
        for [a, b, c, d] in &shade.pieces {
            out.tag(0, "SOLID").tag(8, LineKind::Hatch.name());
            out.tag(62, grey(shade.grey));
            out.point(0, *a * scale).point(1, *b * scale);
            out.point(2, *d * scale).point(3, *c * scale);
        }
    }
    for line in &sheet.lines {
        let own = line.pen.map(|pen| pen_layer(pen.width));
        let layer = own.as_deref().unwrap_or(line.kind.name());
        if let [from, to] = line.points.as_slice() {
            out.tag(0, "LINE").tag(8, layer);
            line_type_of(&mut out, line);
            out.point(0, *from * scale).point(1, *to * scale);
            continue;
        }
        // Flag 128 lets the dashes run on over the corners.
        out.tag(0, "POLYLINE").tag(8, layer);
        line_type_of(&mut out, line);
        out.tag(66, 1);
        out.point(0, DVec2::ZERO).tag(70, 128);
        for point in &line.points {
            out.tag(0, "VERTEX").tag(8, layer).point(0, *point * scale);
        }
        out.tag(0, "SEQEND").tag(8, layer);
    }
    let areas = sheet.areas.iter();
    let areas = areas.map(|area| (area.corners.as_slice(), LineKind::Hatch.name()));
    let marks = sheet
        .fills
        .iter()
        .map(|fill| (fill.points.as_slice(), "ARROWS"));
    for (fill, layer) in areas.chain(marks) {
        let mut corners = fill.iter().map(|corner| *corner * scale);
        if let (Some(a), Some(b), Some(c)) = (corners.next(), corners.next(), corners.next()) {
            // The third and the fourth corner of a SOLID are crossed over.
            let d = corners.next().unwrap_or(c);
            out.tag(0, "SOLID").tag(8, layer);
            out.point(0, a).point(1, b).point(2, d).point(3, c);
        }
    }
    // Release 12 has no pictures: a frame with the name of the firm holds the place of its logo.
    for picture in &sheet.pictures {
        let (low, high) = (picture.at * scale, (picture.at + picture.size) * scale);
        let layer = LineKind::Frame.name();
        out.tag(0, "POLYLINE").tag(8, layer).tag(66, 1);
        out.point(0, DVec2::ZERO).tag(70, 1);
        for corner in [
            low,
            DVec2::new(high.x, low.y),
            high,
            DVec2::new(low.x, high.y),
        ] {
            out.tag(0, "VERTEX").tag(8, layer).point(0, corner);
        }
        out.tag(0, "SEQEND").tag(8, layer);
    }
    let names = sheet.pictures.iter().flat_map(|picture| &picture.name);
    for text in sheet.texts.iter().chain(names) {
        let along = if text.upright { DVec2::Y } else { DVec2::X };
        out.tag(0, "TEXT").tag(8, "TEXT");
        out.point(0, text.at * scale);
        out.number(40, text.height * scale).text(1, &text.content);
        out.number(50, if text.upright { 90.0 } else { 0.0 });
        // Fitted between two points, so that another typeface takes the same room.
        out.tag(7, "FRATO").tag(72, 5);
        out.point(1, (text.at + along * text.width) * scale);
    }
    out.tag(0, "ENDSEC").tag(0, "EOF");
    out.0
}

/// The layer of the lines with a pen of this width: `PEN_25` for 0.25 mm.
fn pen_layer(width: f64) -> String {
    format!("PEN_{:02.0}", width * 100.0)
}

fn name_of(dash: Dash) -> &'static str {
    match dash {
        Dash::Full => "CONTINUOUS",
        Dash::Dashed => "FRATO_DASHED",
        Dash::DashDotted => "FRATO_CENTRE",
        Dash::Dotted => "FRATO_DOTTED",
    }
}

/// What a line with a pen of its own says itself, because its layer does not.
fn line_type_of(out: &mut Tags, line: &Line) {
    let dash = line.pen.map(|pen| pen.dash);
    if let Some(dash) = dash.filter(|dash| *dash != Dash::Full) {
        out.tag(6, name_of(dash));
    }
}

/// The colour of the usual table that is nearest to a grey between 0 for black and 1 for white. A black and a white
/// that change with the ground of the screen are not among them.
fn grey(share: f64) -> u8 {
    const GREYS: [(u8, f64); 5] = [
        (250, 0.2),
        (251, 0.36),
        (252, 0.52),
        (253, 0.68),
        (254, 0.84),
    ];
    let far = |own: &(u8, f64)| (own.1 - share).abs();
    let nearest = GREYS.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    nearest.map_or(253, |(colour, _)| colour)
}

struct Tags(Vec<u8>);

impl Tags {
    fn tag(&mut self, code: u8, value: impl std::fmt::Display) -> &mut Self {
        // Writing to memory cannot fail.
        let _ = write!(self.0, "{code:>3}\r\n{value}\r\n");
        self
    }

    fn text(&mut self, code: u8, value: &str) -> &mut Self {
        let _ = write!(self.0, "{code:>3}\r\n");
        self.0.extend(encoded(value));
        self.0.extend(b"\r\n");
        self
    }

    fn number(&mut self, code: u8, value: f64) -> &mut Self {
        self.tag(code, format_args!("{value:.4}"))
    }

    /// The point with this index of an entity: groups 10, 20 and 30 for the first.
    fn point(&mut self, index: u8, at: DVec2) -> &mut Self {
        self.number(10 + index, at.x)
            .number(20 + index, at.y)
            .number(30 + index, 0.0)
    }
}

fn line_type(out: &mut Tags, name: &str, pattern: &[f64], scale: f64) {
    out.tag(0, "LTYPE").tag(2, name).tag(70, 0).tag(3, name);
    out.tag(72, 65).tag(73, pattern.len());
    out.number(40, pattern.iter().sum::<f64>() * scale);
    for (index, length) in pattern.iter().enumerate() {
        let sign = if index % 2 == 0 { 1.0 } else { -1.0 };
        out.number(49, sign * length * scale);
    }
}

/// The characters of Windows-1252 from 0x80 on; the five places without one hold a space.
const HIGH: &str = "€ ‚ƒ„…†‡ˆ‰Š‹Œ Ž  ‘’“”•–—˜™š›œ žŸ";

/// The byte of a character that is not ASCII, if the code page has it.
fn byte(letter: char) -> Option<u8> {
    match u8::try_from(letter) {
        Ok(byte) => (byte >= 0xA0).then_some(byte),
        Err(_) => (0x80..)
            .zip(HIGH.chars())
            .find(|(_, high)| *high == letter)
            .map(|(byte, _)| byte),
    }
}

/// The bytes of a text in Windows-1252, with an escape for what is not in it.
fn encoded(text: &str) -> Vec<u8> {
    let bytes = escaped(text, byte);
    // Readers take what happens to be UTF-8 for UTF-8: `Ü°` would become a Syriac sign.
    if !bytes.is_ascii() && std::str::from_utf8(&bytes).is_ok() {
        return escaped(text, |_| None);
    }
    bytes
}

/// A text with the escapes CAD programs know for every letter that has no `byte`. Control characters, which
/// would break the structure of the file, become spaces.
fn escaped(text: &str, byte: impl Fn(char) -> Option<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            _ if letter.is_control() => out.push(b' '),
            // A percent sign or a backslash would start an escape of its own.
            '%' => out.extend(b"%%%"),
            '\\' => out.extend(b"\\U+005C"),
            _ if letter.is_ascii() => out.extend(u8::try_from(letter)),
            _ => match byte(letter) {
                Some(byte) => out.push(byte),
                None => {
                    for unit in letter.encode_utf16(&mut [0; 2]) {
                        let _ = write!(out, "\\U+{unit:04X}");
                    }
                }
            },
        }
    }
    out
}
