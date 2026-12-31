#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing
)]

//! DXF texts written by hand; every expected value is derived in the comment next to it.

use std::f64::consts::{FRAC_PI_2, PI};

use frato_io_dxf::DVec3;
use frato_io_dxf::{
    Anchor, Color, Drawing, DxfError, Limits, Note, Options, OriginChoice, Shape, Unit, UnitBasis,
    UnitChoice, propose_unit, read_dxf,
};

// ---------------------------------------------------------------------------------------------
// A tiny writer of DXF, in ASCII and binary.

#[derive(Default, Clone)]
struct Doc(Vec<(i32, Vec<u8>)>);

impl Doc {
    fn g(mut self, code: i32, v: impl std::fmt::Display) -> Self {
        self.0.push((code, v.to_string().into_bytes()));
        self
    }
    fn raw(mut self, code: i32, v: &[u8]) -> Self {
        self.0.push((code, v.to_vec()));
        self
    }
    fn cat(mut self, other: Doc) -> Self {
        self.0.extend(other.0);
        self
    }
    fn ascii(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for (c, v) in &self.0 {
            out.extend_from_slice(format!("{c:>3}\r\n").as_bytes());
            out.extend_from_slice(v);
            out.extend_from_slice(b"\r\n");
        }
        out
    }
    fn binary(&self, r12: bool) -> Vec<u8> {
        let mut out = b"AutoCAD Binary DXF\r\n\x1a\0".to_vec();
        for (c, v) in &self.0 {
            if r12 {
                out.push(*c as u8);
            } else {
                out.extend_from_slice(&(*c as u16).to_le_bytes());
            }
            let text = String::from_utf8_lossy(v).to_string();
            match *c {
                10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059 => {
                    out.extend_from_slice(&text.trim().parse::<f64>().unwrap().to_le_bytes())
                }
                60..=79 | 170..=179 | 270..=289 | 370..=389 | 400..=409 | 1060..=1070 => {
                    out.extend_from_slice(&text.trim().parse::<i16>().unwrap().to_le_bytes())
                }
                90..=99 | 420..=429 | 440..=459 | 1071 => {
                    out.extend_from_slice(&text.trim().parse::<i32>().unwrap().to_le_bytes())
                }
                _ => {
                    out.extend_from_slice(v);
                    out.push(0);
                }
            }
        }
        out
    }
}

fn header(version: &str, units: Option<i64>, codepage: Option<&str>) -> Doc {
    let mut d = Doc::default()
        .g(0, "SECTION")
        .g(2, "HEADER")
        .g(9, "$ACADVER")
        .g(1, version);
    if let Some(u) = units {
        d = d.g(9, "$INSUNITS").g(70, u);
    }
    if let Some(c) = codepage {
        d = d.g(9, "$DWGCODEPAGE").g(3, c);
    }
    d.g(0, "ENDSEC")
}

/// (name, colour, flags, linetype)
fn layers(list: &[(&str, i32, i32, &str)]) -> Doc {
    let mut d = Doc::default()
        .g(0, "SECTION")
        .g(2, "TABLES")
        .g(0, "TABLE")
        .g(2, "LAYER")
        .g(70, list.len());
    for (name, color, flags, lt) in list {
        d = d
            .g(0, "LAYER")
            .g(2, name)
            .g(70, flags)
            .g(62, color)
            .g(6, lt);
    }
    d.g(0, "ENDTAB").g(0, "ENDSEC")
}

fn block(name: &str, base: (f64, f64), contents: Doc) -> Doc {
    Doc::default()
        .g(0, "BLOCK")
        .g(8, "0")
        .g(2, name)
        .g(70, 0)
        .g(10, base.0)
        .g(20, base.1)
        .g(30, 0)
        .g(3, name)
        .cat(contents)
        .g(0, "ENDBLK")
        .g(8, "0")
}

fn file(head: Doc, tables: Doc, blocks: Doc, entities: Doc) -> Doc {
    let mut d = head.cat(tables);
    d = d.g(0, "SECTION").g(2, "BLOCKS").cat(blocks).g(0, "ENDSEC");
    d.g(0, "SECTION")
        .g(2, "ENTITIES")
        .cat(entities)
        .g(0, "ENDSEC")
        .g(0, "EOF")
}

fn simple(entities: Doc) -> Doc {
    file(
        header("AC1015", Some(4), Some("ANSI_1252")),
        Doc::default(),
        Doc::default(),
        entities,
    )
}

fn line(layer: &str, a: (f64, f64), b: (f64, f64)) -> Doc {
    Doc::default()
        .g(0, "LINE")
        .g(8, layer)
        .g(10, a.0)
        .g(20, a.1)
        .g(30, 0)
        .g(11, b.0)
        .g(21, b.1)
        .g(31, 0)
}

fn insert(layer: &str, name: &str, at: (f64, f64), scale: (f64, f64), rot: f64) -> Doc {
    Doc::default()
        .g(0, "INSERT")
        .g(8, layer)
        .g(2, name)
        .g(10, at.0)
        .g(20, at.1)
        .g(30, 0)
        .g(41, scale.0)
        .g(42, scale.1)
        .g(43, 1)
        .g(50, rot)
}

fn mm() -> Options {
    Options {
        unit: UnitChoice::Fixed(Unit::Millimetre),
        origin: OriginChoice::Keep,
        ..Options::default()
    }
}

fn read(d: &Doc) -> Drawing {
    read_dxf(&d.ascii(), &mm()).unwrap()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

fn near3(a: DVec3, b: (f64, f64, f64)) {
    near(a.x, b.0);
    near(a.y, b.1);
    near(a.z, b.2);
}

fn shapes(d: &Drawing) -> Vec<&Shape> {
    d.entities.iter().map(|e| &e.shape).collect()
}

fn lw(layer: &str, flags: i32, normal_z: f64, verts: &[(f64, f64, f64)]) -> Doc {
    let mut d = Doc::default()
        .g(0, "LWPOLYLINE")
        .g(8, layer)
        .g(90, verts.len())
        .g(70, flags);
    for (x, y, b) in verts {
        d = d.g(10, x).g(20, y);
        if *b != 0.0 {
            d = d.g(42, b);
        }
    }
    d.g(210, 0).g(220, 0).g(230, normal_z)
}

// ---------------------------------------------------------------------------------------------

#[test]
fn arcs_bulges_and_extrusion_direction() {
    // A bulge of 1 is a half circle, counterclockwise. Closed from (0,0) to (2,0): radius 1, area of
    // the half disc pi/2, counterclockwise so positive.
    let d = read(&simple(lw(
        "0",
        1,
        1.0,
        &[(0.0, 0.0, 1.0), (2.0, 0.0, 0.0)],
    )));
    let Shape::Polyline(p) = &d.entities[0].shape else {
        panic!("polyline expected")
    };
    near(p.area_xy(), PI / 2.0);
    // The arc bulges to the right of the way from (0,0) to (2,0): below the chord.
    let path = p.flatten(0.01);
    assert!(
        path.points
            .iter()
            .any(|q| (q.x - 1.0).abs() < 0.05 && (q.y + 1.0).abs() < 0.01)
    );
    assert!(
        path.points
            .iter()
            .all(|q| ((q.x - 1.0).hypot(q.y) - 1.0).abs() < 1e-9 || q.y.abs() < 1e-9)
    );

    // Extrusion direction (0,0,-1): the arbitrary axis algorithm gives X' = (-1,0,0), Y' = (0,1,0).
    // The arc in the file: centre (10,0), radius 5, 0 to 90 degrees. In the world: centre (-10,0);
    // (15,0) lies at (-15,0), angle 180 degrees; (10,5) lies at (-10,5), angle 90 degrees. The arc is
    // counterclockwise from 90 to 180 degrees.
    let arc = Doc::default()
        .g(0, "ARC")
        .g(8, "0")
        .g(10, 10)
        .g(20, 0)
        .g(30, 0)
        .g(40, 5)
        .g(50, 0)
        .g(51, 90)
        .g(210, 0)
        .g(220, 0)
        .g(230, -1);
    let d = read(&simple(arc));
    let Shape::Arc(a) = &d.entities[0].shape else {
        panic!("arc expected")
    };
    near3(a.center, (-10.0, 0.0, 0.0));
    near(a.radius, 5.0);
    near(a.start, FRAC_PI_2);
    near(a.end, PI);
    near3(a.normal, (0.0, 0.0, 1.0));
    near3(a.start_point(), (-10.0, 5.0, 0.0));
    near3(a.end_point(), (-15.0, 0.0, 0.0));

    // The same mirror for a polyline: file points (1,0) and (3,0) with bulge 1 (the arc passes
    // through (2,-1)) become (-1,0) and (-3,0), the arc still through (-2,-1). Travelling left
    // with the arc on the left is clockwise, so the bulge turns to -1.
    let d = read(&simple(lw(
        "0",
        0,
        -1.0,
        &[(1.0, 0.0, 1.0), (3.0, 0.0, 0.0)],
    )));
    let Shape::Polyline(p) = &d.entities[0].shape else {
        panic!()
    };
    near3(p.vertices[0].pos, (-1.0, 0.0, 0.0));
    near3(p.vertices[1].pos, (-3.0, 0.0, 0.0));
    near(p.vertices[0].bulge, -1.0);
    near3(p.normal, (0.0, 0.0, 1.0));
    assert!(
        p.flatten(0.01)
            .points
            .iter()
            .any(|q| (q.x + 2.0).abs() < 0.05 && (q.y + 1.0).abs() < 0.01)
    );
}

#[test]
fn blocks_turn_scale_unequally_and_nest() {
    // Block B, base point (1,0): a circle of radius 2 round the base point and a line from (1,0) to
    // (2,0). Insert at (10,0), scale (2,1), turned 90 degrees.
    // Circle: half diameters (2,0) and (0,2) become (4,0) and (0,2) by the scale, then (0,4) and
    // (-2,0) by the turn: an ellipse about (10,0), major axis (0,4), ratio 2/4, counterclockwise.
    // Line: (0,0) and (1,0) from the base point become (0,0) and (2,0), then (0,0) and (0,2), then
    // (10,0) and (10,2).
    let b = block(
        "B",
        (1.0, 0.0),
        Doc::default()
            .g(0, "CIRCLE")
            .g(8, "0")
            .g(10, 1)
            .g(20, 0)
            .g(30, 0)
            .g(40, 2)
            .cat(line("0", (1.0, 0.0), (2.0, 0.0)))
            .cat(line("0", (1.0, 0.0), (1.0, 1.0))),
    );
    let d = read(&file(
        header("AC1015", Some(4), None),
        Doc::default(),
        b,
        insert("0", "B", (10.0, 0.0), (2.0, 1.0), 90.0),
    ));
    let s = shapes(&d);
    let Shape::Ellipse(e) = s[0] else {
        panic!("ellipse expected, got {:?}", s[0])
    };
    near3(e.center, (10.0, 0.0, 0.0));
    near3(e.major, (0.0, 4.0, 0.0));
    near(e.ratio, 0.5);
    near3(e.normal, (0.0, 0.0, 1.0));
    assert!(e.is_full());
    let Shape::Line(l) = s[1] else { panic!() };
    near3(l.a, (10.0, 0.0, 0.0));
    near3(l.b, (10.0, 2.0, 0.0));
    // The line along the block's Y axis: (0,0) and (0,1) from the base point; scale (2,1) leaves
    // it, the turn by 90 degrees sends Y to -X: (0,0) and (-1,0); moved: (10,0) and (9,0).
    let Shape::Line(l) = s[2] else { panic!() };
    near3(l.a, (10.0, 0.0, 0.0));
    near3(l.b, (9.0, 0.0, 0.0));

    // Nested: B2 holds a line (0,0)-(1,0); A holds B2 at (5,0) turned 90 degrees. A is inserted at
    // (100,0) with scale 2. Inside A the line is (5,0)-(5,1); scaled (10,0)-(10,2); moved
    // (110,0)-(110,2). Layer 0 inside a block takes the layer of the insertion, and by layer
    // there means the colour of that layer (green, index 3).
    let b2 = block("B2", (0.0, 0.0), line("0", (0.0, 0.0), (1.0, 0.0)));
    let a = block(
        "A",
        (0.0, 0.0),
        insert("0", "B2", (5.0, 0.0), (1.0, 1.0), 90.0),
    );
    let ins = insert("Walls", "A", (100.0, 0.0), (2.0, 2.0), 0.0);
    let d = read(&file(
        header("AC1015", Some(4), None),
        layers(&[("Walls", 3, 0, "Continuous")]),
        b2.cat(a),
        ins,
    ));
    assert_eq!(d.entities.len(), 1);
    let Shape::Line(l) = &d.entities[0].shape else {
        panic!()
    };
    near3(l.a, (110.0, 0.0, 0.0));
    near3(l.b, (110.0, 2.0, 0.0));
    assert_eq!(d.layers[d.entities[0].layer].name, "Walls");
    assert_eq!(d.entities[0].color, Color::from_index(3));

    // Skew: IN holds the arc of radius 2 from 0 to 90 degrees about (0,0); OUT holds IN turned 30
    // degrees; OUT is inserted at (10,0) with scale (2,1). The arc runs from 30 to 120 degrees. A
    // point at angle t of the circle is (2 cos t, 2 sin t), after the scale (4 cos t, 2 sin t), so
    // (10 + 4 cos t, 2 sin t) at the end: t = 30: (13.464, 1); t = 120: (8, 1.732); the middle, t = 75:
    // (11.035, 1.932). The half diameters after the scale are neither perpendicular nor equally
    // long, so this needs the principal axes: an elliptical arc about (10,0), half axes 4 and 2.
    let inner = block(
        "IN",
        (0.0, 0.0),
        Doc::default()
            .g(0, "ARC")
            .g(8, "0")
            .g(10, 0)
            .g(20, 0)
            .g(30, 0)
            .g(40, 2)
            .g(50, 0)
            .g(51, 90),
    );
    let outer = block(
        "OUT",
        (0.0, 0.0),
        insert("0", "IN", (0.0, 0.0), (1.0, 1.0), 30.0),
    );
    let d = read(&file(
        header("AC1015", Some(4), None),
        Doc::default(),
        inner.cat(outer),
        insert("0", "OUT", (10.0, 0.0), (2.0, 1.0), 0.0),
    ));
    let Shape::Ellipse(e) = &d.entities[0].shape else {
        panic!("elliptical arc expected, got {:?}", d.entities[0].shape)
    };
    near3(e.center, (10.0, 0.0, 0.0));
    near(e.major.length(), 4.0);
    near(e.ratio, 0.5);
    near(e.end - e.start, FRAC_PI_2);
    let rad = |deg: f64| deg.to_radians();
    near3(
        e.point_at(e.start),
        (10.0 + 4.0 * rad(30.0).cos(), 2.0 * rad(30.0).sin(), 0.0),
    );
    near3(
        e.point_at(e.end),
        (10.0 + 4.0 * rad(120.0).cos(), 2.0 * rad(120.0).sin(), 0.0),
    );
    near3(
        e.point_at(0.5 * (e.start + e.end)),
        (10.0 + 4.0 * rad(75.0).cos(), 2.0 * rad(75.0).sin(), 0.0),
    );
}

#[test]
fn array_inserts_and_runaway_blocks() {
    // Two columns 10 apart: the line (0,0)-(1,0) at x = 0 and x = 10.
    let b = block("B", (0.0, 0.0), line("0", (0.0, 0.0), (1.0, 0.0)));
    let arr = insert("0", "B", (0.0, 0.0), (1.0, 1.0), 0.0)
        .g(70, 2)
        .g(71, 1)
        .g(44, 10)
        .g(45, 0);
    let d = read(&file(
        header("AC1015", Some(4), None),
        Doc::default(),
        b,
        arr,
    ));
    let xs: Vec<f64> = shapes(&d)
        .iter()
        .map(|s| match s {
            Shape::Line(l) => l.a.x,
            _ => f64::NAN,
        })
        .collect();
    assert_eq!(xs, vec![0.0, 10.0]);

    // A block that contains itself, and a block that is missing: left out and counted, no hang.
    let selfish = block(
        "S",
        (0.0, 0.0),
        insert("0", "S", (0.0, 0.0), (1.0, 1.0), 0.0),
    );
    let ents = insert("0", "S", (0.0, 0.0), (1.0, 1.0), 0.0).cat(insert(
        "0",
        "NOPE",
        (0.0, 0.0),
        (1.0, 1.0),
        0.0,
    ));
    let d = read(&file(
        header("AC1015", Some(4), None),
        Doc::default(),
        selfish,
        ents,
    ));
    assert!(d.entities.is_empty());
    assert_eq!(d.notes.len(), 2, "{:?}", d.notes);

    // Ten inserts of ten inserts ... eight levels deep would be 10^8 lines: an error, quickly.
    let mut blocks = Doc::default();
    for level in 0..8 {
        let mut inner = Doc::default();
        for _ in 0..10 {
            inner = if level == 0 {
                inner.cat(line("0", (0.0, 0.0), (1.0, 0.0)))
            } else {
                inner.cat(insert(
                    "0",
                    &format!("L{}", level - 1),
                    (0.0, 0.0),
                    (1.0, 1.0),
                    0.0,
                ))
            };
        }
        blocks = blocks.cat(block(&format!("L{level}"), (0.0, 0.0), inner));
    }
    let top = insert("0", "L7", (0.0, 0.0), (1.0, 1.0), 0.0);
    let started = std::time::Instant::now();
    let r = read_dxf(
        &file(header("AC1015", Some(4), None), Doc::default(), blocks, top).ascii(),
        &mm(),
    );
    assert!(matches!(r, Err(DxfError::Limit(_))), "{r:?}");
    assert!(started.elapsed().as_secs() < 10);
}

#[test]
fn text_in_both_encodings_and_formatting() {
    // (file version, code page, bytes of the value, expected text)
    let cases: Vec<(&str, Option<&str>, Vec<u8>, &str)> = vec![
        // 0xE4 is a-umlaut, 0xFC u-umlaut, 0xDF sharp s in Windows-1252.
        (
            "AC1015",
            Some("ANSI_1252"),
            b"W\xE4rme \xFC\xDF".to_vec(),
            "Wärme üß",
        ),
        // The same text as UTF-8 in a file of 2007.
        ("AC1021", None, "Wärme üß".as_bytes().to_vec(), "Wärme üß"),
        // DOS code page 850: 0x84 a-umlaut, 0x81 u-umlaut, 0xE1 sharp s.
        (
            "AC1009",
            Some("DOS850"),
            b"W\x84rme \x81\xE1".to_vec(),
            "Wärme üß",
        ),
        // 0x9D is O-slash in DOS 850 but the yen sign in DOS 437.
        ("AC1009", Some("DOS850"), b"\x9D".to_vec(), "Ø"),
        ("AC1009", Some("DOS437"), b"\x9D".to_vec(), "¥"),
        // UTF-8 in an old file that says ANSI_1252 (some exporters do) is still read right.
        (
            "AC1015",
            Some("ANSI_1252"),
            "Größe".as_bytes().to_vec(),
            "Größe",
        ),
        // Unicode escapes and the percent codes of single line text.
        (
            "AC1015",
            Some("ANSI_1252"),
            b"10%%d \\U+00DC %%c20".to_vec(),
            "10° Ü Ø20",
        ),
        // Two halves are one character beyond U+FFFF. A lone one, and one before another letter, stay.
        (
            "AC1009",
            Some("ANSI_1252"),
            b"\\U+D83D\\U+DE00 \\U+DE00 \\U+D83D\\U+00DC".to_vec(),
            "\u{1F600} \\U+DE00 \\U+D83DÜ",
        ),
    ];
    for (version, cp, bytes, expected) in cases {
        let t = Doc::default()
            .g(0, "TEXT")
            .g(8, "0")
            .g(10, 100)
            .g(20, 200)
            .g(30, 0)
            .g(40, 25)
            .raw(1, &bytes)
            .g(50, 90);
        let d = read(&file(
            header(version, Some(4), cp),
            Doc::default(),
            Doc::default(),
            t,
        ));
        let Shape::Text(t) = &d.entities[0].shape else {
            panic!()
        };
        assert_eq!(t.content, expected, "{version} {cp:?}");
        near3(t.position, (100.0, 200.0, 0.0));
        near(t.rotation, FRAC_PI_2);
        near(t.height, 25.0);
        assert_eq!(t.anchor, Anchor::BaselineLeft);
    }

    // MTEXT: chunks (3) come before the last one (1); font and height codes vanish, \P is a line
    // break, a stacked fraction is written with a slash. Attachment 5 is middle centre.
    let m = Doc::default()
        .g(0, "MTEXT")
        .g(8, "0")
        .g(10, 0)
        .g(20, 0)
        .g(30, 0)
        .g(40, 50)
        .g(71, 5)
        .g(3, "{\\fArial|b0;Raum 1}\\P")
        .g(1, "\\H2.5;Fl\\U+00E4che \\S1/2;");
    let d = read(&simple(m));
    let Shape::Text(t) = &d.entities[0].shape else {
        panic!()
    };
    assert_eq!(t.content, "Raum 1\nFläche 1/2");
    assert_eq!(t.anchor, Anchor::MiddleCenter);

    // What follows "101 Embedded Object" (column data with a direction of its own) is not the
    // direction of the text.
    let m = Doc::default()
        .g(0, "MTEXT")
        .g(8, "0")
        .g(10, 0)
        .g(20, 0)
        .g(30, 0)
        .g(40, 50)
        .g(1, "x")
        .g(101, "Embedded Object")
        .g(11, 0)
        .g(21, 1);
    let d = read(&simple(m));
    let Shape::Text(t) = &d.entities[0].shape else {
        panic!()
    };
    near(t.rotation, 0.0);

    // Group 50 of an MTEXT is in degrees. The vertical alignment is group 74 in an ATTRIB (73 is its
    // field length) and group 73 in a TEXT.
    let placed = |kind: &str| {
        let d = Doc::default().g(0, kind).g(8, "0").g(10, 0).g(20, 0);
        d.g(40, 200).g(1, "x")
    };
    let aligned = |kind: &str| placed(kind).g(11, 1000).g(21, 500).g(72, 1);
    let cases = [
        (placed("MTEXT").g(50, 90), Anchor::TopLeft, 90.0, 0.0),
        (
            aligned("ATTRIB").g(73, 0).g(74, 2),
            Anchor::MiddleCenter,
            0.0,
            1000.0,
        ),
        (
            aligned("ATTRIB").g(73, 3),
            Anchor::BaselineCenter,
            0.0,
            1000.0,
        ),
        (aligned("TEXT").g(73, 3), Anchor::TopCenter, 0.0, 1000.0),
        // Without the second point the first one is the left end of the base line, whatever 74 or 73 says.
        (placed("ATTRIB").g(74, 2), Anchor::BaselineLeft, 0.0, 0.0),
        (placed("TEXT").g(73, 2), Anchor::BaselineLeft, 0.0, 0.0),
        // Its plane seen from below: the X axis of it points to -X, so 30 degrees there are 150 from above.
        (
            placed("MTEXT").g(50, 30).g(230, -1),
            Anchor::TopLeft,
            150.0,
            0.0,
        ),
    ];
    for (doc, anchor, degrees, x) in cases {
        let d = read(&simple(doc));
        let Shape::Text(t) = &d.entities[0].shape else {
            panic!()
        };
        assert_eq!(t.anchor, anchor);
        near(t.rotation, f64::to_radians(degrees));
        near(t.position.x, x);
    }
}

#[test]
fn units_and_plausibility() {
    // (declared, metric, size in drawing units, expected unit, basis)
    // A plan of 12000 in mm is 12 m, believable. In metres the same number would be 12 km: not
    // believed, millimetres guessed. A plan 12 wide with "mm" would be 12 mm, not believed; metres
    // guessed (12 m). Unitless: 12 -> m, 1200 -> cm (12 m), 12000 -> mm. English drawings try
    // inches first: 480 in = 12.19 m.
    let cases = [
        (
            Some(Unit::Millimetre),
            None,
            Some(12000.0),
            Unit::Millimetre,
            UnitBasis::Declared,
        ),
        (
            Some(Unit::Metre),
            None,
            Some(12000.0),
            Unit::Millimetre,
            UnitBasis::Guessed,
        ),
        (
            Some(Unit::Millimetre),
            None,
            Some(12.0),
            Unit::Metre,
            UnitBasis::Guessed,
        ),
        (None, None, Some(12.0), Unit::Metre, UnitBasis::Guessed),
        (
            None,
            None,
            Some(1200.0),
            Unit::Centimetre,
            UnitBasis::Guessed,
        ),
        (
            None,
            None,
            Some(12000.0),
            Unit::Millimetre,
            UnitBasis::Guessed,
        ),
        (
            None,
            Some(false),
            Some(480.0),
            Unit::Inch,
            UnitBasis::Guessed,
        ),
        (
            Some(Unit::Inch),
            None,
            Some(480.0),
            Unit::Inch,
            UnitBasis::Declared,
        ),
        (
            Some(Unit::Metre),
            None,
            Some(12.0),
            Unit::Metre,
            UnitBasis::Declared,
        ),
    ];
    for (declared, metric, w, unit, basis) in cases {
        assert_eq!(
            propose_unit(declared, metric, w),
            (unit, basis),
            "{declared:?} {metric:?} {w:?}"
        );
    }

    // Through a file: a plan 12 wide without a unit is read as metres, and the caller can overrule.
    let plan = Doc::default()
        .cat(line("0", (0.0, 0.0), (12.0, 0.0)))
        .cat(line("0", (12.0, 0.0), (12.0, 8.0)));
    let bytes = file(
        header("AC1015", None, None),
        Doc::default(),
        Doc::default(),
        plan,
    )
    .ascii();
    let d = read_dxf(&bytes, &Options::default()).unwrap();
    assert_eq!(d.units.used, Unit::Metre);
    assert!(d.units.warning.is_some());
    let Shape::Line(l) = &d.entities[0].shape else {
        panic!()
    };
    near(l.b.x, 12000.0);
    let o = Options {
        unit: UnitChoice::Fixed(Unit::Centimetre),
        ..Options::default()
    };
    let d = read_dxf(&bytes, &o).unwrap();
    let Shape::Line(l) = &d.entities[0].shape else {
        panic!()
    };
    near(l.b.x, 120.0);
    assert_eq!(d.units.basis, UnitBasis::Chosen);
    assert_eq!(d.units.proposed, Unit::Metre);
}

#[test]
fn survey_coordinates_move_to_the_corner() {
    // Metres, a plan 12 m wide at easting 3500123.5 and northing 5400456.25. In millimetres the
    // corner is (3500123500, 5400456250); moved by whole metres: offset (3500123000, 5400456000, 0),
    // so the line runs from (500, 250) to (12500, 250).
    let ents = line("0", (3500123.5, 5400456.25), (3500135.5, 5400456.25));
    let bytes = file(
        header("AC1015", Some(6), None),
        Doc::default(),
        Doc::default(),
        ents,
    )
    .ascii();
    let d = read_dxf(&bytes, &Options::default()).unwrap();
    near3(d.layers[0].offset, (3_500_123_000.0, 5_400_456_000.0, 0.0));
    let Shape::Line(l) = &d.entities[0].shape else {
        panic!()
    };
    near3(l.a, (500.0, 250.0, 0.0));
    near3(l.b, (12500.0, 250.0, 0.0));
    // A plan near the origin stays, and the caller can forbid the move.
    let near_plan = line("0", (1.0, 1.0), (13.0, 1.0));
    let bytes2 = file(
        header("AC1015", Some(6), None),
        Doc::default(),
        Doc::default(),
        near_plan,
    )
    .ascii();
    let near_plan = read_dxf(&bytes2, &Options::default()).unwrap();
    assert_eq!(near_plan.layers[0].offset, DVec3::ZERO);
    let keep = Options {
        origin: OriginChoice::Keep,
        ..Options::default()
    };
    let d = read_dxf(&bytes, &keep).unwrap();
    assert_eq!(d.layers[0].offset, DVec3::ZERO);
    let Shape::Line(l) = &d.entities[0].shape else {
        panic!()
    };
    near(l.a.x, 3_500_123_500.0);
}

#[test]
fn outlines_from_loose_lines_and_arcs() {
    // A rectangle 4000 x 3000 from four lines with gaps of 0.4 at the corners, two of them drawn
    // the other way round: one closed outline, area 12 000 000.
    let rect = Doc::default()
        .cat(line("W", (0.0, 0.0), (3999.8, 0.0)))
        .cat(line("W", (4000.0, 3000.0), (4000.0, 0.2)))
        .cat(line("W", (3999.8, 3000.2), (0.0, 3000.0)))
        .cat(line("W", (0.0, 2999.8), (0.0, 0.2)))
        .cat(line("Other", (10.0, 10.0), (20.0, 20.0)));
    let d = read(&simple(rect));
    let w = d.layer_index("w").unwrap();
    let o = d.outlines(w, 1.0, 0.1);
    assert_eq!(o.closed.len(), 1);
    assert!(o.open.is_empty());
    assert_eq!(o.closed[0].vertices.len(), 4);
    // The corners with a gap take the end of the piece that came first, so the area is off by
    // a few hundred (gaps of 0.2 along sides 3000 long), not by more.
    assert!((o.closed[0].area_xy().abs() - 12_000_000.0).abs() < 1200.0);

    // A D shape: the arc (centre (4000,1000), radius 1000, from -90 to 90 degrees, so from (4000,0)
    // to (4000,2000)) first, then the lines, one drawn backwards.
    // Area 4000*2000 + half a disc of radius 1000 = 8 000 000 + pi/2 * 1 000 000.
    let arc = Doc::default()
        .g(0, "ARC")
        .g(8, "D")
        .g(10, 4000)
        .g(20, 1000)
        .g(30, 0)
        .g(40, 1000)
        .g(50, 270)
        .g(51, 90);
    let dshape = arc
        .cat(line("D", (0.0, 2000.0), (4000.0, 2000.0)))
        .cat(line("D", (0.0, 0.0), (0.0, 2000.0)))
        .cat(line("D", (0.0, 0.0), (4000.0, 0.0)));
    let d = read(&simple(dshape));
    let o = d.outlines(d.layer_index("D").unwrap(), 0.5, 0.1);
    assert_eq!(o.closed.len(), 1, "{o:?}");
    near(
        o.closed[0].area_xy().abs(),
        8_000_000.0 + FRAC_PI_2 * 1_000_000.0,
    );

    // Three pieces meeting in one point end the chains there: nothing closes.
    let t = Doc::default()
        .cat(line("T", (0.0, 0.0), (100.0, 0.0)))
        .cat(line("T", (100.0, 0.0), (200.0, 50.0)))
        .cat(line("T", (100.0, 0.0), (200.0, -50.0)));
    let d = read(&simple(t));
    let o = d.outlines(d.layer_index("T").unwrap(), 0.5, 0.1);
    assert!(o.closed.is_empty());
    assert_eq!(o.open.len(), 3);
}

#[test]
fn layers_colours_and_what_is_left_out() {
    let tables = layers(&[
        ("Walls", 1, 0, "DASHED"),
        ("Hidden", 2, 1, "Continuous"), // frozen
        ("Off", -3, 0, "Continuous"),   // negative colour: switched off
    ]);
    let ents = Doc::default()
        .cat(line("Walls", (0.0, 0.0), (100.0, 0.0)))
        .cat(line("Walls", (0.0, 0.0), (0.0, 100.0)).g(62, 5)) // blue
        .cat(line("Hidden", (0.0, 0.0), (50.0, 50.0)))
        .cat(line("Off", (0.0, 0.0), (60.0, 60.0)))
        .cat(line("Walls", (0.0, 0.0), (70.0, 70.0)).g(420, 0x12_34_56)) // true colour
        .cat(line("Walls", (0.0, 0.0), (80.0, 80.0)).g(67, 1)) // on a sheet
        .cat(Doc::default().g(0, "IMAGE").g(8, "0"))
        .cat(Doc::default().g(0, "IMAGE").g(8, "0"));
    let d = read(&file(
        header("AC1015", Some(4), None),
        tables,
        Doc::default(),
        ents,
    ));
    assert_eq!(d.entities.len(), 5);
    let walls = &d.layers[d.layer_index("walls").unwrap()];
    assert_eq!(walls.color, Color::rgb(255, 0, 0));
    assert!(walls.visible);
    assert_eq!(d.linetype_name(walls.linetype), "DASHED");
    assert!(!d.layers[d.layer_index("Hidden").unwrap()].visible);
    let off = &d.layers[d.layer_index("Off").unwrap()];
    assert!(!off.visible);
    assert_eq!(off.color, Color::rgb(0, 255, 0));
    assert_eq!(d.entities[0].color, Color::rgb(255, 0, 0)); // by layer
    assert_eq!(d.entities[1].color, Color::rgb(0, 0, 255)); // index 5
    assert_eq!(d.entities[4].color, Color::rgb(0x12, 0x34, 0x56));
    // One note for the two images, one for the sheet element: counted, not one line each.
    assert_eq!(d.notes.len(), 2, "{:?}", d.notes);
    let image_note = d.notes.iter().find(|n| n.en.contains("IMAGE")).unwrap();
    assert!(image_note.en.starts_with("2 "));
    assert!(image_note.de.starts_with("2 "));
}

#[test]
fn dimension_hatch_spline_and_ellipse() {
    // A dimension is its block: a line and a text.
    let b = block(
        "*D1",
        (0.0, 0.0),
        line("0", (0.0, 0.0), (1000.0, 0.0)).cat(
            Doc::default()
                .g(0, "MTEXT")
                .g(8, "0")
                .g(10, 500)
                .g(20, 100)
                .g(30, 0)
                .g(40, 50)
                .g(71, 8)
                .g(1, "1000"),
        ),
    );
    let ents = Doc::default()
        .g(0, "DIMENSION")
        .g(8, "0")
        .g(2, "*D1")
        .g(70, 0);
    // A hatch with a polyline path (square 10) and an edge path (line, arc: a half disc).
    let hatch = Doc::default()
        .g(0, "HATCH")
        .g(8, "0")
        .g(10, 0)
        .g(20, 0)
        .g(30, 0)
        .g(210, 0)
        .g(220, 0)
        .g(230, 1)
        .g(2, "SOLID")
        .g(70, 1)
        .g(71, 0)
        .g(91, 2)
        .g(92, 3)
        .g(72, 0)
        .g(73, 1)
        .g(93, 4)
        .g(10, 0)
        .g(20, 0)
        .g(10, 10)
        .g(20, 0)
        .g(10, 10)
        .g(20, 10)
        .g(10, 0)
        .g(20, 10)
        .g(97, 0)
        .g(92, 1)
        .g(93, 2)
        .g(72, 1)
        .g(10, 0)
        .g(20, 0)
        .g(11, 10)
        .g(21, 0)
        .g(72, 2)
        .g(10, 5)
        .g(20, 0)
        .g(40, 5)
        .g(50, 0)
        .g(51, 180)
        .g(73, 1)
        .g(97, 0)
        .g(75, 0)
        .g(76, 1);
    // A quadratic Bezier (0,0), (1000,2000), (2000,0), knots 0 0 0 1 1 1.
    let spline = Doc::default()
        .g(0, "SPLINE")
        .g(8, "0")
        .g(70, 8)
        .g(71, 2)
        .g(72, 6)
        .g(73, 3)
        .g(74, 0)
        .g(40, 0)
        .g(40, 0)
        .g(40, 0)
        .g(40, 1)
        .g(40, 1)
        .g(40, 1)
        .g(10, 0)
        .g(20, 0)
        .g(30, 0)
        .g(10, 1000)
        .g(20, 2000)
        .g(30, 0)
        .g(10, 2000)
        .g(20, 0)
        .g(30, 0);
    // The same with weights 1, 1/2, 1: the middle point is (P0 + 2 w P1 + P2) / (2 + 2 w) =
    // ((0,0) + (1000,2000) + (2000,0)) / 3 = (1000, 2000/3).
    let rational = Doc::default()
        .g(0, "SPLINE")
        .g(8, "0")
        .g(70, 12)
        .g(71, 2)
        .g(40, 0)
        .g(40, 0)
        .g(40, 0)
        .g(40, 1)
        .g(40, 1)
        .g(40, 1)
        .g(41, 1)
        .g(41, 0.5)
        .g(41, 1)
        .g(10, 0)
        .g(20, 0)
        .g(10, 1000)
        .g(20, 2000)
        .g(10, 2000)
        .g(20, 0);
    // An ellipse about (0,0), long half axis (4000,0), ratio 0.5: the point at 90 degrees is (0,2000).
    let ellipse = Doc::default()
        .g(0, "ELLIPSE")
        .g(8, "0")
        .g(10, 0)
        .g(20, 0)
        .g(30, 0)
        .g(11, 4000)
        .g(21, 0)
        .g(31, 0)
        .g(40, 0.5)
        .g(41, 0)
        .g(42, std::f64::consts::TAU);
    // A hatch whose only edge is a clockwise arc: centre (0,0), radius 10, stored angles 270 and
    // 360 (mirrored). Clockwise from -270 = 90 degrees to -360 = 0 degrees is the counterclockwise
    // quarter from 0 to 90 degrees: (10,0) to (0,10).
    let hatch_cw = Doc::default()
        .g(0, "HATCH")
        .g(8, "0")
        .g(2, "X")
        .g(70, 0)
        .g(91, 1)
        .g(92, 1)
        .g(93, 1)
        .g(72, 2)
        .g(10, 0)
        .g(20, 0)
        .g(40, 10)
        .g(50, 270)
        .g(51, 360)
        .g(73, 0);
    let d = read(&file(
        header("AC1015", Some(4), None),
        Doc::default(),
        b,
        ents.cat(hatch)
            .cat(spline)
            .cat(ellipse)
            .cat(hatch_cw)
            .cat(rational),
    ));
    let s = shapes(&d);
    assert!(matches!(s[0], Shape::Line(_)));
    let Shape::Text(t) = s[1] else { panic!() };
    assert_eq!(t.content, "1000");
    assert_eq!(t.anchor, Anchor::BottomCenter);
    let Shape::Hatch(h) = s[2] else { panic!() };
    assert!(h.solid);
    assert_eq!(h.loops.len(), 2);
    assert_eq!(h.loops[1].len(), 2);
    let paths = s[2].to_paths(0.01);
    assert_eq!(paths.len(), 2);
    let Shape::Polyline(sq) = &h.loops[0][0] else {
        panic!()
    };
    near(sq.area_xy(), 100.0);
    // Point of the Bezier at t = 1/2: 1/4 P0 + 1/2 P1 + 1/4 P2 = (1000, 1000). Every point of the
    // curve is (2000 t, 4000 t (1 - t)), that is y = x (2000 - x) / 1000.
    let Shape::Spline(sp) = s[3] else { panic!() };
    near3(sp.eval(0.5).unwrap(), (1000.0, 1000.0, 0.0));
    let pts = &s[3].to_paths(1.0)[0].points;
    assert!(pts.len() > 8);
    for p in pts {
        near(p.y, p.x * (2000.0 - p.x) / 1000.0);
    }
    let Shape::Ellipse(e) = s[4] else { panic!() };
    near3(e.point_at(FRAC_PI_2), (0.0, 2000.0, 0.0));
    let Shape::Spline(r) = s[6] else { panic!() };
    near3(r.eval(0.5).unwrap(), (1000.0, 2000.0 / 3.0, 0.0));
    // A cubic with the knots 0 to 7 runs from (P0 + 4 P1 + P2) / 6 = (1000, 1000/6) to
    // (P1 + 4 P2 + P3) / 6 = (2000, 5000/6): there one snaps to it, not to its control points.
    let mut open = Doc::default().g(0, "SPLINE").g(8, "0").g(70, 8).g(71, 3);
    for knot in 0..8 {
        open = open.g(40, knot);
    }
    for (x, y) in [(0, 0), (1000, 0), (2000, 1000), (3000, 1000)] {
        open = open.g(10, x).g(20, y);
    }
    let ends = read(&simple(open)).entities[0].shape.snap_points();
    assert_eq!(ends.len(), 2);
    near3(ends[0].position, (1000.0, 1000.0 / 6.0, 0.0));
    near3(ends[1].position, (2000.0, 5000.0 / 6.0, 0.0));
    let Shape::Hatch(h) = s[5] else { panic!() };
    let Shape::Arc(a) = &h.loops[0][0] else {
        panic!("arc expected")
    };
    near3(a.start_point(), (10.0, 0.0, 0.0));
    near3(a.end_point(), (0.0, 10.0, 0.0));
}

#[test]
fn old_polyline_binary_and_ascii_agree() {
    // R12 style: POLYLINE, VERTEX records, SEQEND; closed (flag 1), one bulge of 1 over a chord of
    // 2000: a half disc of radius 1000.
    let poly = Doc::default()
        .g(0, "POLYLINE")
        .g(8, "0")
        .g(66, 1)
        .g(70, 1)
        .g(0, "VERTEX")
        .g(8, "0")
        .g(10, 0)
        .g(20, 0)
        .g(30, 0)
        .g(42, 1)
        .g(0, "VERTEX")
        .g(8, "0")
        .g(10, 2000)
        .g(20, 0)
        .g(30, 0)
        .g(0, "SEQEND")
        .g(8, "0");
    let doc = simple(poly);
    let ascii = read(&doc);
    let Shape::Polyline(p) = &ascii.entities[0].shape else {
        panic!()
    };
    assert!(p.closed);
    near(p.area_xy(), PI * 1_000_000.0 / 2.0);
    // The same file as binary DXF, with codes of two bytes and of one byte, gives the same drawing.
    for r12 in [false, true] {
        let bin = read_dxf(&doc.binary(r12), &mm()).unwrap();
        assert_eq!(bin.entities, ascii.entities, "r12={r12}");
        assert_eq!(bin.version, "AC1015");
    }
}

/// The bulge of a corner is optional, also where the path says that there are some.
#[test]
fn a_hatch_keeps_its_corners_without_a_bulge() {
    let hatch = |flags: i32| {
        let start = Doc::default().g(0, "HATCH").g(8, "0").g(2, "SOLID");
        start.g(70, 1).g(91, 1).g(92, flags)
    };
    // A square of 1000 whose third side is a half circle outwards: 1000 2 + pi 500 2 / 2.
    let corners = [(0, 0), (1000, 0), (1000, 1000), (0, 1000)];
    let mut path = hatch(3).g(72, 1).g(73, 1).g(93, 4);
    for (place, (x, y)) in corners.into_iter().enumerate() {
        path = path.g(10, x).g(20, y);
        if place == 2 {
            path = path.g(42, 1);
        }
    }
    let d = read(&simple(path.g(97, 0).g(75, 0)));
    let Shape::Hatch(h) = &d.entities[0].shape else {
        panic!()
    };
    let Shape::Polyline(p) = &h.loops[0][0] else {
        panic!()
    };
    let bulges: Vec<f64> = p.vertices.iter().map(|v| v.bulge).collect();
    assert_eq!(bulges, [0.0, 0.0, 1.0, 0.0]);
    near(p.area_xy(), 1e6 + PI * 125_000.0);

    // Whoever looks for the point of each of these edges in all that follows takes 10^11 steps.
    let mut endless = hatch(1).g(93, 200_000);
    for _ in 0..200_000 {
        endless = endless.g(72, 1);
    }
    let start = std::time::Instant::now();
    assert!(read(&simple(endless)).entities.is_empty());
    assert!(start.elapsed().as_secs() < 20);
}

/// The groups of one edge of a hatch, from 72 on.
type Edge = [(i32, f64)];

/// A hatch with one loop of edges.
fn edge_hatch(normal_z: i32, edges: &[&Edge]) -> Doc {
    let start = Doc::default().g(0, "HATCH").g(8, "0").g(230, normal_z);
    let mut d = start.g(2, "SOLID").g(70, 1).g(91, 1).g(92, 1);
    d = d.g(93, edges.len());
    for (code, value) in edges.iter().copied().flatten() {
        d = d.g(*code, value);
    }
    d.g(97, 0).g(75, 0)
}

fn straight(x0: f64, y0: f64, x1: f64, y1: f64) -> [(i32, f64); 5] {
    [(72, 1.0), (10, x0), (20, y0), (11, x1), (21, y1)]
}

/// Arcs are kept counterclockwise, whichever way the loop runs; its outline has to close all the same.
#[test]
fn hatch_outlines_close_whichever_way_their_arcs_run() {
    // A square of 1000 whose right side is a half circle outwards: 1000 2 + pi 500 2 / 2.
    let round = 1e6 + PI * 125_000.0;
    let (bottom, top, left) = (
        straight(0.0, 0.0, 1000.0, 0.0),
        straight(1000.0, 1000.0, 0.0, 1000.0),
        straight(0.0, 1000.0, 0.0, 0.0),
    );
    let arc = |from: f64, to: f64, ccw: f64| {
        let centre = [(72, 2.0), (10, 1000.0), (20, 500.0), (40, 500.0)];
        [&centre[..], &[(50, from), (51, to), (73, ccw)]].concat()
    };
    let right = arc(270.0, 90.0, 1.0);
    let loops: [&Edge; 4] = [&bottom, &right, &top, &left];
    let arc_first: [&Edge; 4] = [&right, &top, &left, &bottom];
    // The same loop the other way round: from 90 degrees clockwise to -90, stored mirrored: 270 to 450.
    let (up, over, down) = (
        straight(0.0, 0.0, 0.0, 1000.0),
        straight(0.0, 1000.0, 1000.0, 1000.0),
        straight(1000.0, 0.0, 0.0, 0.0),
    );
    let clockwise = arc(270.0, 450.0, 0.0);
    let backwards: [&Edge; 4] = [&up, &over, &clockwise, &down];
    // Half an ellipse instead, half axes 500 (downwards) and 250: 1000 2 + pi 500 250 / 2.
    let oval = |from: f64, to: f64, ccw: f64, centre: (f64, f64), major: (f64, f64)| {
        let place = [(72, 3.0), (10, centre.0), (20, centre.1)];
        let size = [(11, major.0), (21, major.1), (40, 0.5)];
        [&place[..], &size, &[(50, from), (51, to), (73, ccw)]].concat()
    };
    let half = oval(0.0, 180.0, 1.0, (1000.0, 500.0), (0.0, -500.0));
    let bulging: [&Edge; 4] = [&bottom, &half, &top, &left];
    // A slice of the ellipse with the half axes 1000 and 500 between the directions 0 and 45 degrees.
    // These are angles: the slice ends where y = x, at 1000 / sqrt 5, that is at the parameter atan 2,
    // and its area is 1000 500 / 2 times that parameter.
    let tip = 1000.0 / 5f64.sqrt();
    let (out, back) = (
        straight(0.0, 0.0, 1000.0, 0.0),
        straight(tip, tip, 0.0, 0.0),
    );
    let slice_edge = oval(0.0, 45.0, 1.0, (0.0, 0.0), (1000.0, 0.0));
    let slice: [&Edge; 3] = [&out, &slice_edge, &back];
    let slice_area = 250_000.0 * 2f64.atan();
    // Clockwise from 45 to 0 degrees, stored mirrored: 315 to 360.
    let (there, home) = (
        straight(0.0, 0.0, tip, tip),
        straight(1000.0, 0.0, 0.0, 0.0),
    );
    let clockwise_edge = oval(315.0, 360.0, 0.0, (0.0, 0.0), (1000.0, 0.0));
    let clockwise_slice: [&Edge; 3] = [&there, &clockwise_edge, &home];

    // Two contours in one path; the way between them is drawn there and back, so it has no area.
    let square = |x: f64, y: f64| {
        let (r, t) = (x + 500.0, y + 500.0);
        let (low, right) = (straight(x, y, r, y), straight(r, y, r, t));
        [low, right, straight(r, t, x, t), straight(x, t, x, y)]
    };
    // The far end of the first line of the second contour is nearer to the square than its start. The
    // contour is 1000 300 less the triangle 500 300 / 2 at its corner: 225 000.
    let below = square(2000.0, -3000.0);
    let kite = [
        straight(0.0, 0.0, 1000.0, 0.0),
        straight(1000.0, 0.0, 500.0, 300.0),
        straight(500.0, 300.0, 0.0, 300.0),
        straight(0.0, 300.0, 0.0, 0.0),
    ];
    let lines: Vec<&Edge> = below.iter().chain(&kite).map(|e| &e[..]).collect();
    // The second contour begins with the arc, whose far end is the one near the square.
    let above = square(2000.0, 3000.0);
    let then_arc: Vec<&Edge> = above.iter().map(|e| &e[..]).chain(arc_first).collect();

    let cases: [(&str, &[&Edge], f64); 8] = [
        ("two contours", &lines, 250_000.0 + 225_000.0),
        (
            "the second begins with an arc",
            &then_arc,
            250_000.0 + round,
        ),
        ("arc", &loops, round),
        ("arc comes first", &arc_first, round),
        ("clockwise", &backwards, round),
        ("ellipse", &bulging, 1e6 + PI * 62_500.0),
        ("slice", &slice, slice_area),
        ("clockwise slice", &clockwise_slice, slice_area),
    ];
    for (name, edges, area) in cases {
        let block = block("B", (0.0, 0.0), edge_hatch(1, edges));
        let mirrored = insert("0", "B", (0.0, 0.0), (-1.0, 1.0), 0.0);
        let head = header("AC1015", Some(4), None);
        for (way, doc) in [
            ("as drawn", simple(edge_hatch(1, edges))),
            ("seen from below", simple(edge_hatch(-1, edges))),
            ("mirrored", file(head, Doc::default(), block, mirrored)),
        ] {
            let path = &read(&doc).entities[0].shape.to_paths(0.01)[0].points;
            let next = path.iter().cycle().skip(1);
            let twice: f64 = path
                .iter()
                .zip(next)
                .map(|(a, b)| a.x * b.y - b.x * a.y)
                .sum();
            // Chords within 0.01 of a curve shorter than 1600 take away less than 16.
            let found = (twice / 2.0).abs();
            assert!(
                (found - area).abs() < 16.0,
                "{name}, {way}: {found}, not {area}"
            );
        }
    }
}

/// What is not whole at the end of a file that was cut off is left out, and the note says so.
#[test]
fn a_file_cut_off_gives_whole_elements_and_a_note() {
    let vertex = |x: i32, y: i32| {
        let d = Doc::default().g(0, "VERTEX").g(8, "0");
        d.g(10, x).g(20, y)
    };
    let polyline = Doc::default().g(0, "POLYLINE").g(8, "0").g(66, 1).g(70, 0);
    let number = Doc::default().g(0, "ATTRIB").g(8, "0").g(10, 70).g(20, 80);
    let seqend = || Doc::default().g(0, "SEQEND").g(8, "0");
    let entities = line("0", (0.0, 0.0), (100.0, 0.0))
        .cat(polyline.cat(vertex(0, 7)).cat(vertex(5, 7)))
        .cat(vertex(5, 9).cat(seqend()))
        .cat(insert("0", "B", (10.0, 0.0), (1.0, 1.0), 0.0).g(66, 1))
        .cat(number.g(40, 5).g(1, "Room 17").cat(seqend()))
        .cat(line("0", (0.0, 3000.0), (4000.0, 3500.0)));
    let doc = file(
        header("AC1015", Some(4), None),
        Doc::default(),
        block("B", (0.0, 0.0), line("0", (0.0, 0.0), (1.0, 0.0))),
        entities,
    );
    let noted = |d: &Drawing| d.notes.iter().any(|n| n.en.contains("cut off"));

    // Wherever the cut is, nothing comes that is not in the whole file, and the note does.
    for bytes in [doc.ascii(), doc.binary(false), doc.binary(true)] {
        let whole = read_dxf(&bytes, &mm()).unwrap();
        assert_eq!(whole.entities.len(), 5);
        assert!(whole.notes.is_empty(), "{:?}", whole.notes);
        // In ASCII the line end after EOF may be missing.
        let eof = bytes.len() - if bytes.starts_with(b"Auto") { 0 } else { 2 };
        for end in 0..eof {
            let Ok(d) = read_dxf(&bytes[..end], &mm()) else {
                // Nothing to read yet: the first two lines are not there.
                assert!(end < 40, "cut at {end}");
                continue;
            };
            let same = whole.entities.starts_with(&d.entities);
            assert!(same, "cut at {end}: {:?}", d.entities);
            assert!(noted(&d), "cut at {end}");
        }
    }

    // Old programs end a file with Ctrl-Z, others fill it up with zero bytes.
    for tail in ["", "\x1a", "\0\0", "\r\n\x1a"] {
        let bytes = [doc.ascii().trim_ascii_end(), tail.as_bytes()].concat();
        let notes = read_dxf(&bytes, &mm()).unwrap().notes;
        assert!(notes.is_empty(), "{tail:?}: {notes:?}");
    }

    // How many of the five elements are whole when the file ends right after these words.
    let text = String::from_utf8(doc.ascii()).unwrap();
    for (words, whole) in [
        ("100\r\n", 0),                 // the rest of the first line is missing
        (" 31\r\n0\r\n  0\r\nPOLY", 1), // the first line is whole, the next element begins
        ("  0\r\nSEQEND", 2),           // the end of the polyline
        ("  0\r\nATTRIB\r\n", 3),       // the block is whole, its text is not
        ("Room 1", 3),
        (" 11\r\n4000\r\n", 4), // between two groups
        (" 11\r\n40", 4),       // inside the number
        (" 11\r\n4000\r\n 21\r\n", 4),
        ("3500\r\n 31\r\n0\r\n  0\r\nENDSEC", 5), // only the end of the file is missing
    ] {
        let from = text.find("ENTITIES").unwrap();
        let end = from + text[from..].find(words).unwrap() + words.len();
        let d = read_dxf(&text.as_bytes()[..end], &mm()).unwrap();
        assert_eq!(d.entities.len(), whole, "cut after {words:?}");
    }
}

/// An element with a number that cannot be read is left out and counted; it does not come with a zero.
#[test]
fn unreadable_numbers_leave_the_element_out() {
    let vertex = |x: i32| {
        let d = Doc::default().g(0, "VERTEX").g(8, "0").g(10, x);
        d.g(20, 0).g(30, 0).g(42, 0)
    };
    let chain = Doc::default().g(0, "POLYLINE").g(8, "0").g(66, 1);
    let chain = chain.cat(vertex(0)).cat(vertex(4000)).g(0, "SEQEND");
    let leader = Doc::default().g(0, "LEADER").g(8, "0").g(10, 0).g(20, 0);
    let leader = leader.g(30, 0).g(10, 50).g(20, 50).g(30, 0);
    let placed = insert("0", "B", (5.0, 5.0), (1.0, 1.0), 0.0)
        .g(70, 2)
        .g(71, 2)
        .g(44, 100)
        .g(45, 100);
    let within = block("B", (1.0, 2.0), line("0", (0.0, 0.0), (1.0, 0.0)));
    let head = header("AC1015", Some(4), None);
    let inserted = file(head, Doc::default(), within, placed);
    let hatch = |edge: &[(i32, f64)]| {
        let close = straight(5.0, 5.0, 9.0, 0.0);
        simple(edge_hatch(1, &[edge, &close]))
    };
    let arc = [
        (72, 2.0),
        (10, 7.0),
        (20, 3.0),
        (40, 5.0),
        (50, 0.0),
        (51, 90.0),
        (73, 1.0),
    ];
    let cases = [
        (
            "INSERT",
            &inserted,
            vec![10, 20, 41, 42, 50, 70, 71, 44, 45],
        ),
        ("BLOCK", &inserted, vec![10, 20, 30]),
        ("VERTEX", &simple(chain), vec![10, 20, 30, 42]),
        ("LEADER", &simple(leader), vec![10, 20, 30]),
        (
            "HATCH",
            &hatch(&straight(0.0, 1.0, 5.0, 5.0)),
            vec![93, 72, 10, 20, 11, 21],
        ),
        ("HATCH", &hatch(&arc), vec![40, 50, 51, 73]),
    ];
    for (record, doc, codes) in cases {
        assert!(!read(doc).entities.is_empty(), "{record}");
        for code in codes {
            // The first value with this code in the first record of this kind.
            let mut broken = doc.clone();
            let at = |(c, v): &(i32, Vec<u8>)| *c == 0 && v == record.as_bytes();
            let start = broken.0.iter().position(at).unwrap();
            let value = broken.0[start..].iter_mut().find(|(c, _)| *c == code);
            value.unwrap().1 = b"nan".to_vec();
            let d = read(&broken);
            assert!(d.entities.is_empty(), "{record} {code}: {:?}", d.entities);
            let kind = if record == "VERTEX" {
                "POLYLINE"
            } else {
                record
            };
            // That is the only note: a block that is there but unreadable is not called missing.
            let says = |n: &Note| {
                n.en.starts_with(&format!("1 {kind} element(s) have unreadable"))
            };
            let said = matches!(d.notes.as_slice(), [note] if says(note));
            assert!(said, "{record} {code}: {:?}", d.notes);
        }
    }

    // An edge of a hatch that lacks a group does not take that of the next one, which stays whole.
    for (edge, codes) in [
        (&straight(0.0, 1.0, 5.0, 5.0)[..], vec![10, 20, 11, 21]),
        (&arc[..], vec![10, 20, 40, 50, 51]),
    ] {
        for code in codes {
            let less: Vec<_> = edge.iter().copied().filter(|(c, _)| *c != code).collect();
            let d = read(&hatch(&less));
            let Shape::Hatch(own) = &d.entities[0].shape else {
                panic!("{:?}", d.entities);
            };
            let [Shape::Line(line)] = own.loops[0].as_slice() else {
                panic!("{code}: {:?}", own.loops);
            };
            near3(line.a, (5.0, 5.0, 0.0));
            near3(line.b, (9.0, 0.0, 0.0));
            let begins = "Bei 1 Kante(n) von Schraffuren";
            let said = d.notes.iter().any(|note| note.de.starts_with(begins));
            assert!(said, "{code}: {:?}", d.notes);
        }
    }
    // Without its direction a curve is drawn, counterclockwise, and the note counts it. A whole circle has none.
    let oval = |to: f64| {
        let ends = [(72, 3.0), (10, 7.0), (20, 3.0), (11, 5.0), (21, 0.0)];
        [&ends[..], &[(40, 0.5), (50, 0.0), (51, to)]].concat()
    };
    let circle = [&arc[..5], &[(51, 360.0)]].concat();
    for (edge, count) in [
        (arc[..6].to_vec(), 1),
        (oval(90.0), 1),
        (circle, 0),
        (oval(360.0), 0),
    ] {
        let d = read(&hatch(&edge));
        let Shape::Hatch(own) = &d.entities[0].shape else {
            panic!("{:?}", d.entities);
        };
        assert_eq!(own.loops[0].len(), 2, "{edge:?}");
        let begins = |note: &Note| note.de.starts_with("Bei 1 Bogen/Bögen am Rand");
        let said = d.notes.iter().filter(|note| begins(note)).count();
        assert_eq!(said, count, "{edge:?}: {:?}", d.notes);
    }
}

#[test]
#[allow(clippy::type_complexity)]
fn hostile_files() {
    let good = simple(line("0", (0.0, 0.0), (100.0, 0.0))).ascii();
    let limits = |f: fn(&mut Limits)| {
        let mut o = mm();
        f(&mut o.limits);
        o
    };
    type Check = fn(&Result<Drawing, DxfError>) -> bool;
    let bad_number = {
        let s = String::from_utf8(good.clone())
            .unwrap()
            .replace("100\r\n", "1e999\r\n");
        s.into_bytes()
    };
    let nan = {
        let s = String::from_utf8(good.clone())
            .unwrap()
            .replace("100\r\n", "nan\r\n");
        s.into_bytes()
    };
    let cases: Vec<(&str, Vec<u8>, Options, Check)> = vec![
        ("empty", vec![], mm(), |r| {
            matches!(r, Err(DxfError::NotDxf))
        }),
        ("text", b"hello world".to_vec(), mm(), |r| {
            matches!(r, Err(DxfError::NotDxf))
        }),
        ("dwg", b"AC1015\0\0\0\0\0".to_vec(), mm(), |r| {
            matches!(r, Err(DxfError::Dwg))
        }),
        (
            "binary noise",
            {
                let mut v = b"AutoCAD Binary DXF\r\n\x1a\0".to_vec();
                v.extend((0..400u32).map(|i| (i * 37 % 251) as u8));
                v
            },
            mm(),
            |r| r.is_err(),
        ),
        (
            "code is not a number",
            b"  0\nSECTION\n  2\nENTITIES\nabc\nLINE\n".to_vec(),
            mm(),
            |r| matches!(r, Err(DxfError::Syntax { .. })),
        ),
        ("number out of range", bad_number, mm(), |r| {
            r.as_ref()
                .is_ok_and(|d| d.entities.is_empty() && !d.notes.is_empty())
        }),
        ("nan", nan, mm(), |r| {
            r.as_ref().is_ok_and(|d| d.entities.is_empty())
        }),
        (
            "too many pairs",
            good.clone(),
            limits(|l| l.max_pairs = 10),
            |r| matches!(r, Err(DxfError::Limit(_))),
        ),
        ("too big", good.clone(), limits(|l| l.max_bytes = 10), |r| {
            matches!(r, Err(DxfError::Limit("file size")))
        }),
        (
            "too many entities",
            simple(line("0", (0.0, 0.0), (1.0, 0.0)).cat(line("0", (0.0, 0.0), (2.0, 0.0))))
                .ascii(),
            limits(|l| l.max_entities = 1),
            |r| matches!(r, Err(DxfError::Limit("number of elements"))),
        ),
        (
            "too many vertices",
            simple(lw(
                "0",
                0,
                1.0,
                &[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (2.0, 0.0, 0.0)],
            ))
            .ascii(),
            limits(|l| l.max_vertices = 2),
            |r| matches!(r, Err(DxfError::Limit("number of vertices"))),
        ),
        (
            "too many layers",
            simple(line("a", (0.0, 0.0), (1.0, 0.0)).cat(line("b", (0.0, 0.0), (1.0, 0.0))))
                .ascii(),
            limits(|l| l.max_layers = 2),
            |r| matches!(r, Err(DxfError::Limit("number of layers"))),
        ),
        (
            "too deep",
            {
                let b1 = block("B1", (0.0, 0.0), line("0", (0.0, 0.0), (50.0, 0.0)));
                let b2 = block(
                    "B2",
                    (0.0, 0.0),
                    insert("0", "B1", (0.0, 0.0), (1.0, 1.0), 0.0),
                );
                let b3 = block(
                    "B3",
                    (0.0, 0.0),
                    insert("0", "B2", (0.0, 0.0), (1.0, 1.0), 0.0),
                );
                file(
                    header("AC1015", Some(4), None),
                    Doc::default(),
                    b1.cat(b2).cat(b3),
                    insert("0", "B3", (0.0, 0.0), (1.0, 1.0), 0.0),
                )
                .ascii()
            },
            limits(|l| l.max_nesting = 2),
            |r| {
                r.as_ref()
                    .is_ok_and(|d| d.entities.is_empty() && d.notes.len() == 1)
            },
        ),
        (
            "long text",
            {
                let t = Doc::default()
                    .g(0, "TEXT")
                    .g(8, "0")
                    .g(10, 0)
                    .g(20, 0)
                    .g(30, 0)
                    .g(40, 5)
                    .g(1, "x".repeat(100_000));
                simple(t).ascii()
            },
            limits(|l| l.max_text = 50),
            |r| {
                r.as_ref().is_ok_and(
                    |d| matches!(&d.entities[0].shape, Shape::Text(t) if t.content.len() == 50),
                )
            },
        ),
        (
            "spline with broken knots",
            {
                let s = Doc::default()
                    .g(0, "SPLINE")
                    .g(8, "0")
                    .g(70, 8)
                    .g(71, 3)
                    .g(40, 0)
                    .g(10, 0)
                    .g(20, 0)
                    .g(10, 5)
                    .g(20, 5)
                    .g(11, 0)
                    .g(21, 0)
                    .g(11, 9)
                    .g(21, 9);
                simple(s).ascii()
            },
            mm(),
            |r| {
                r.as_ref().is_ok_and(|d| {
                    let shape = &d.entities[0].shape;
                    let ends = shape.snap_points();
                    // Drawn through the fit points, so one snaps to the last of those.
                    ends.last().is_some_and(|p| p.position.x == 9.0)
                        && shape.to_paths(0.1)[0].points.len() == 2
                        && d.notes.iter().any(|n| n.en.contains("spline"))
                })
            },
        ),
        (
            "comment lines come first",
            {
                let mut v = b"999\r\nmade by a test\r\n".to_vec();
                v.extend(good.clone());
                v
            },
            mm(),
            |r| r.as_ref().is_ok_and(|d| d.entities.len() == 1),
        ),
        (
            "zero scale block",
            {
                let b = block("B", (0.0, 0.0), line("0", (0.0, 0.0), (50.0, 0.0)));
                file(
                    header("AC1015", Some(4), None),
                    Doc::default(),
                    b,
                    insert("0", "B", (0.0, 0.0), (0.0, 0.0), 0.0),
                )
                .ascii()
            },
            mm(),
            |r| r.as_ref().is_ok_and(|d| d.entities.is_empty()),
        ),
    ];
    for (name, bytes, options, check) in cases {
        let started = std::time::Instant::now();
        let r = read_dxf(&bytes, &options);
        assert!(check(&r), "{name}: {r:?}");
        assert!(started.elapsed().as_secs() < 10, "{name} took long");
        if let Err(e) = &r {
            // Every error has a message in both languages.
            let n = e.localized();
            assert!(!n.en.is_empty() && !n.de.is_empty());
        }
    }
}
