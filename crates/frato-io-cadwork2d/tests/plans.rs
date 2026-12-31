//! Plans written by hand, byte by byte, and what becomes of them.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

mod support;

use frato_io_cadwork2d::{Limits, Options, OriginChoice, Plan, PlanError, read_plan};
use frato_io_dxf::{DVec3, Entity, Polyline, Shape};

use support::stream::{self, More};
use support::{
    Dimension, FORM_40, FORM_42, FORM_43, Form, Go, Line, P, PICTURE, Text, View, Writer, head,
    packed, plan,
};

/// The end of the name of the section `LAYER` in the newer form.
const LAYER: &[u8] = b"R\0 \0*\0*\0*\0*\0*\0\n\0\0\0";

/// With the coordinates of the file.
fn read(bytes: &[u8]) -> Plan {
    let options = Options {
        origin: OriginChoice::Keep,
        ..Options::default()
    };
    read_plan(bytes, &options).unwrap()
}

/// A number as short as it can be, without a negative zero.
fn n(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0 + 0.0;
    format!("{rounded}")
}

fn at(p: DVec3) -> String {
    assert_eq!(p.z, 0.0);
    format!("({} {})", n(p.x), n(p.y))
}

fn polyline(p: &Polyline) -> String {
    let mut out = String::from(if p.closed { "closed" } else { "open" });
    for v in &p.vertices {
        out += &format!(" {}", at(v.pos));
        if v.bulge != 0.0 {
            out += &format!("~{}", n(v.bulge));
        }
    }
    out
}

fn shape(shape: &Shape) -> String {
    match shape {
        Shape::Line(l) => format!("line {} {}", at(l.a), at(l.b)),
        Shape::Arc(a) => {
            // A start a rounding error below zero is 360 degrees.
            let start = a.start.to_degrees().round() % 360.0;
            let (center, radius, turn) = (at(a.center), n(a.radius), n(a.sweep().to_degrees()));
            format!("arc {center} r{radius} from {start} by {turn}")
        }
        Shape::Circle(c) => format!("circle {} r{}", at(c.center), n(c.radius)),
        Shape::Polyline(p) => polyline(p),
        Shape::Point(p) => format!("point {}", at(*p)),
        Shape::Text(t) => format!(
            "text {:?} {} h{} {}deg w{} {}",
            t.anchor,
            at(t.position),
            n(t.height),
            n(t.rotation.to_degrees()),
            t.width_factor,
            t.content
        ),
        Shape::Hatch(h) => {
            let loops = h.loops.iter().flatten().map(self::shape);
            format!(
                "hatch {}{}: {}",
                h.pattern,
                if h.solid { " filled" } else { "" },
                loops.collect::<Vec<_>>().join(", ")
            )
        }
        other => panic!("{other:?}"),
    }
}

fn shapes<'a>(entities: impl Iterator<Item = &'a Entity>) -> Vec<String> {
    entities.map(|e| shape(&e.shape)).collect()
}

fn notes(plan: &Plan) -> Vec<&str> {
    plan.drawing.notes.iter().map(|n| n.en.as_str()).collect()
}

/// The first words of every note.
fn starts(plan: &Plan) -> Vec<String> {
    let words = |note: &str| {
        note.split_whitespace()
            .take(5)
            .collect::<Vec<_>>()
            .join(" ")
    };
    notes(plan).into_iter().map(words).collect()
}

fn line(corners: Vec<(P, Go)>) -> Line {
    Line::new(corners)
}

/// One view with every kind of element; the numbers are metres.
fn floor_plan() -> View {
    use Go::{Gap, Left, Right, Straight};
    use P::At;
    let half = 0.5f64.sqrt();
    View {
        number: 1,
        name: b"Grundriss k\xFCrzer",
        scale: 0.02,
        lines: vec![
            Line {
                color: 5,
                line_type: 3,
                ..Line::straight(&[(0.0, 0.0), (5.0, 0.0)])
            },
            // A quarter of the circle about zero with radius 1, there and back.
            line(vec![(At(1.0, 0.0), Left(half, half)), (At(0.0, 1.0), Straight)]),
            line(vec![(At(0.0, 1.0), Right(half, half)), (At(1.0, 0.0), Straight)]),
            // Round a corner with radius 1 about (2, 1), then the other way about (4, 2).
            line(vec![
                (At(0.0, 0.0), Straight),
                (At(2.0, 0.0), Left(2.0 + half, 1.0 - half)),
                (At(3.0, 1.0), Straight),
                (At(3.0, 2.0), Right(4.0 - half, 2.0 + half)),
                (At(4.0, 3.0), Straight),
            ]),
            // Two halves about (10, 10) with radius 2.
            line(vec![
                (At(12.0, 10.0), Left(10.0, 12.0)),
                (At(8.0, 10.0), Left(10.0, 8.0)),
                (At(12.0, 10.0), Straight),
            ]),
            // A square of 4 m with a hole of 1 m; the way to the hole and back is not drawn. One
            // corner stands there twice.
            Line {
                hatch: 31,
                hatch_color: 3,
                ..line(vec![
                    (At(0.0, 0.0), Straight),
                    (At(4.0, 0.0), Gap),
                    (At(2.0, 1.0), Straight),
                    (At(1.0, 1.0), Straight),
                    (At(1.0, 2.0), Straight),
                    (At(2.0, 2.0), Straight),
                    (At(2.0, 1.0), Gap),
                    (At(4.0, 0.0), Straight),
                    (At(4.0, 4.0), Straight),
                    (At(4.0, 4.0), Straight),
                    (At(0.0, 4.0), Straight),
                    (At(0.0, 0.0), Straight),
                ])
            },
            // The line of a section, drawn at its ends only.
            line(vec![
                (At(0.0, 9.0), Straight),
                (At(1.0, 9.0), Gap),
                (At(3.0, 9.0), Straight),
                (At(4.0, 9.0), Straight),
            ]),
            // Formatted text in its frame, written upwards.
            Line {
                line_type: 0,
                color: 4, // Of the frame; that of the letters is in the text.
                name: b"{\\rtf1\\ansi {\\fonttbl {\\f0 Arial;}}{\\f51\\fs16\\cf8 K\\'fcche\\par 12 m\xB2}}"
                    .to_vec(),
                ..Line::straight(&[(6.0, 6.0), (6.0, 7.0), (6.2, 7.0), (6.2, 6.0), (6.0, 6.0)])
            },
        ],
        texts: vec![
            Text {
                color: 5,
                ..Text::new([At(1.0, 1.0), At(1.0, 1.4), At(0.9, 1.0)], b"3,45\xB5", "3,45⁵")
            },
            Text::new(
                [At(0.0, 0.0), At(1.0, 0.0), At(0.0, 0.1)],
                b"\xC02,5\xB3 45\xBE m\xB2 ",
                "±2,5³ 45° m² ",
            ),
            Text {
                code: 10_000,
                ..Text::new(
                    [At(0.0, 0.0), At(1.0, 0.0), At(0.0, 0.1)],
                    b"\xC0 50\xB12 45\xB0 m\xB2",
                    "À 50±2 45° m²",
                )
            },
        ],
        dimensions: vec![
            Dimension {
                kind: 1,
                points: [
                    At(0.0, 0.0),
                    At(3.0, 0.0),
                    At(0.0, -1.0),
                    At(3.0, -1.0),
                    At(0.0, -0.1),
                    // No extension line on this side.
                    At(3.0, -1.0),
                ],
            },
            // From the X axis back to the Y axis below: 90 degrees the short way, clockwise.
            Dimension {
                kind: 3,
                points: [
                    At(0.0, 0.0),
                    At(0.0, 0.0),
                    At(2.0, 0.0),
                    At(0.0, -2.0),
                    At(1.0, 0.0),
                    At(0.0, -1.0),
                ],
            },
            Dimension {
                kind: 4,
                points: [
                    At(0.0, 0.0),
                    At(0.0, 0.0),
                    At(0.0, 0.0),
                    P::Number(99_999),
                    At(1.0, 2.5),
                    At(1.5, 2.5),
                ],
            },
        ],
        nodes: vec![At(7.0, 8.0), At(8.0, 8.0)],
    }
}

fn sheet() -> View {
    let corners = [
        (0.0, 0.0),
        (0.42, 0.0),
        (0.42, 0.297),
        (0.0, 0.297),
        (0.0, 0.0),
    ];
    View {
        number: 1000,
        name: b"Blatt",
        scale: 1.0,
        lines: vec![Line {
            hatch: 1, // No pattern.
            ..Line::straight(&corners)
        }],
        ..View::default()
    }
}

#[test]
fn cyrillic_names_among_western_ones_are_told_by_their_letters() {
    // The bytes are Windows-1251 for the Russian names and Windows-1252 for the others.
    let files: [&[(&[u8], &str)]; 2] = [
        &[
            (b"\xD8\xF2\xE0\xEC\xEF", "Штамп"),
            (b"Grundri\xDF \xE0 c\xF4t\xE9", "Grundriß à côté"),
            // A word without a vowel and the number sign beside one that is sure.
            (b"\xCD\xF3\xEB\xFC \xF2\xF7\xEA.\xB91", "Нуль тчк.№1"),
            // The old files have a sign of their own where the Cyrillic A is.
            (b"\xC0\xF0\xEA\xE0 3\xD74", "Арка 3×4"),
        ],
        // One short word of accented letters is no proof.
        &[(b"\xC6\xD8\xC5", "ÆØÅ"), (b"\xC9t\xE9", "Été")],
    ];
    for names in files {
        let named = |(at, (name, _)): (usize, &(&'static [u8], _))| View {
            number: i32::try_from(at).unwrap() + 1,
            name,
            ..floor_plan()
        };
        let views: Vec<View> = names.iter().enumerate().map(named).collect();
        for bytes in [
            plan(FORM_42, &views),
            stream::plan(stream::FORM_33, &views, &More::default()),
        ] {
            let read: Vec<String> = read(&bytes).views.into_iter().map(|v| v.name).collect();
            let want: Vec<&str> = names.iter().map(|(_, name)| *name).collect();
            assert_eq!(read, want);
        }
    }
}

#[test]
fn each_scale_goes_to_its_own_corner() {
    let view = |number, scale, a: (f64, f64), b: (f64, f64)| View {
        number,
        name: b"Ansicht",
        scale,
        lines: vec![Line::straight(&[a, b])],
        ..View::default()
    };
    // In metres. The corner of the first view 1:50 is (114.25, -66.5), in whole metres (114, -67);
    // the second keeps its place to it, 6 m further left and higher. That of the sheet is
    // (0.2, -0.3), so (0, -1); that of the map lies 283 km out.
    let views = [
        view(1, 0.02, (114.25, -66.5), (118.25, -66.5)),
        view(2, 0.02, (108.25, -60.5), (109.25, -60.5)),
        view(1000, 1.0, (0.2, -0.3), (0.62, -0.3)),
        view(14, 1e-5, (283_079.5, -51_361.5), (283_080.5, -51_361.5)),
    ];
    let plan = read_plan(&plan(FORM_42, &views), &Options::default()).unwrap();
    let drawing = &plan.drawing;
    let shown: Vec<String> = drawing.entities.iter().map(|e| shape(&e.shape)).collect();
    let lines = [
        "line (250 500) (4250 500)",
        "line (-5750 6500) (-4750 6500)",
        "line (200 700) (620 700)",
        "line (500 500) (1500 500)",
    ];
    assert_eq!(shown, lines);
    let offsets: Vec<String> = drawing.layers.iter().map(|l| at(l.offset)).collect();
    let corners = [
        "(114000 -67000)",
        "(114000 -67000)",
        "(0 -1000)",
        "(283079000 -51362000)",
    ];
    assert_eq!(offsets, corners);
}

#[test]
fn every_element_has_its_true_size() {
    let empty = View {
        number: 2,
        name: b"Leer",
        scale: 0.1,
        ..View::default()
    };
    let views = [floor_plan(), empty, sheet()];
    let old = |form: Form| plan(form, &views);
    let new = |form| stream::plan(form, &views, &More::default());
    let zip = |drawing: Vec<u8>| {
        let other: &[u8] = b"a database";
        packed(&[
            ("CONTENT_2D.FDB", other),
            ("PNG2.PNG", PICTURE),
            ("CONTENT_2D.BIN", &drawing),
        ])
    };
    let version = |version, form: Form| Form { version, ..form };
    let late = stream::FORM_33;
    let surprises = |form| stream::Form {
        surprises: true,
        ..form
    };
    let millimetres = Form {
        metre: 1000.0,
        ..FORM_42
    };
    // Three rows of 48 are as long as four of version 41.
    let own = Form {
        version: 41,
        widths: [55, 48, 54],
        ..FORM_40
    };
    // Every form has the same plan. A version that nobody has tried is said so.
    let files = [
        ("40", old(FORM_40), true),
        ("42", old(FORM_42), true),
        ("41 like 40", old(version(41, FORM_40)), false),
        ("41 with rows of its own", old(own), false),
        ("42 in millimetres", old(millimetres), true),
        ("43", zip(old(FORM_43)), true),
        ("30", zip(new(stream::FORM_30)), true),
        ("33", zip(new(late)), true),
        (
            "32",
            zip(new(stream::Form {
                version: 32,
                ..late
            })),
            false,
        ),
        ("30 with more", zip(new(surprises(stream::FORM_30))), true),
        ("33 with more", zip(new(surprises(late))), true),
    ];
    for (version, bytes, tested) in files {
        let plan = read(&bytes);
        let layers: Vec<&str> = plan
            .drawing
            .layers
            .iter()
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(layers, ["Grundriss kürzer 1:50", "Blatt 1:1"]);
        let numbers: Vec<_> = plan.views.iter().map(|v| (v.number, v.scale)).collect();
        assert_eq!(numbers, [(1, Some(0.02)), (1000, Some(1.0))]);

        // A quarter turn has the bulge tan(90 / 4 degrees) = 0.414. Size 16 of the formatted text
        // is 2 mm on paper, 100 mm at 1:50.
        assert_eq!(
            shapes(plan.drawing.on_layer(0)),
            [
                "line (0 0) (5000 0)",
                "arc (0 0) r1000 from 0 by 90",
                "arc (0 0) r1000 from 0 by 90",
                "open (0 0) (2000 0)~0.414 (3000 1000) (3000 2000)~-0.414 (4000 3000)",
                "circle (10000 10000) r2000",
                "hatch cadwork 31: closed (2000 1000) (1000 1000) (1000 2000) (2000 2000), \
                 closed (4000 0) (4000 4000) (0 4000) (0 0)",
                "closed (2000 1000) (1000 1000) (1000 2000) (2000 2000)",
                "closed (4000 0) (4000 4000) (0 4000) (0 0)",
                "line (0 9000) (1000 9000)",
                "line (3000 9000) (4000 9000)",
                "text TopLeft (6000 6000) h100 90deg w1 Küche\n12 m²",
                "line (0 -1000) (3000 -1000)",
                "line (0 -100) (0 -1000)",
                "arc (0 0) r2000 from 270 by 90",
                "line (1000 0) (2000 0)",
                "line (0 -1000) (0 -2000)",
                "line (1000 2500) (1500 2500)",
                "text BaselineLeft (1000 1000) h100 90deg w0.75 3,45⁵",
                "text BaselineLeft (0 0) h100 0deg w0.75 ±2,5³ 45° m²",
                "text BaselineLeft (0 0) h100 0deg w0.75 À 50±2 45° m²",
                "point (7000 8000)",
                "point (8000 8000)",
            ],
            "version {version}"
        );
        assert_eq!(
            shapes(plan.drawing.on_layer(1)),
            ["closed (0 0) (420 0) (420 297) (0 297)"]
        );

        let look = |index: usize| {
            let e = plan.drawing.on_layer(0).nth(index).unwrap();
            let color = [e.color.r, e.color.g, e.color.b];
            (color, plan.drawing.linetype_name(e.linetype))
        };
        assert_eq!(look(0), ([255, 0, 0], "cadwork 3"));
        assert_eq!(look(1), ([255, 255, 255], "Continuous"));
        assert_eq!(look(5), ([0, 255, 0], "Continuous"));
        assert_eq!(look(10), ([255, 255, 255], "Continuous"));
        // A dimension, its text, and the point mark.
        assert_eq!(look(11), ([0, 255, 0], "Continuous"));
        assert_eq!(look(17), ([255, 0, 0], "Continuous"));
        assert_eq!(look(20), ([0, 168, 81], "Continuous"));
        assert_eq!(plan.preview.as_deref(), Some(PICTURE));
        // From the angle at y = -2 m to the top of the circle at 12 m.
        let (low, high) = plan.drawing.extents.unwrap();
        assert_eq!((low.y, high.y), (-2000.0, 12_000.0));
        // The ends of the dimensions, and the version that nobody has tried.
        let expected = if tested { 1 } else { 2 };
        let notes = notes(&plan);
        assert_eq!(notes.len(), expected, "version {version}: {notes:?}");
    }
}

#[test]
fn notes_say_what_is_missing() {
    use P::{At, Number};
    let short = [(0.0, 0.0), (1.0, 0.0)];
    let place = [At(0.0, 0.0), At(1.0, 0.0), At(0.0, 1.0)];
    let with = |change: fn(&mut Line)| {
        let mut line = Line::straight(&short);
        change(&mut line);
        line
    };
    let view = View {
        lines: vec![
            with(|l| l.color = -4),
            with(|l| l.line_type = 5),
            with(|l| l.line_type = 5),
            with(|l| l.line_type = 0),
            // Points that are not there, not numbers or beyond every building.
            with(|l| l.corners[1].0 = Number(0)),
            with(|l| l.corners[1].0 = Number(-1)),
            with(|l| l.corners[1].0 = Number(i32::MAX)),
            with(|l| l.corners[0].0 = At(f64::NAN, 0.0)),
            with(|l| l.corners[0].0 = At(0.0, 1e300)),
            with(|l| l.corners.clear()),
            // Without length.
            with(|l| l.corners[1].0 = At(0.0, 0.0)),
            with(|l| l.color = 77),
        ],
        texts: vec![
            Text::new([At(0.0, 0.0), Number(0), At(0.0, 1.0)], b"x", "x"),
            Text::new(place, b"", ""),
            Text {
                color: 40,
                ..Text::new(place, b"HolzHolz", "HolzHolz")
            },
        ],
        dimensions: vec![Dimension {
            kind: 9,
            points: [At(0.0, 0.0); 6],
        }],
        nodes: vec![Number(12_345)],
        ..floor_plan()
    };
    let options = Options {
        limits: Limits {
            max_text: 5,
            ..Limits::default()
        },
        ..Options::default()
    };
    let bytes = plan(FORM_40, &[view]);
    let plan = read_plan(&bytes, &options).unwrap();
    let left = shapes(plan.drawing.entities.iter());
    let text = "text BaselineLeft (0 0) h1000 0deg w0.75 HolzH";
    assert_eq!(left, ["line (0 0) (1000 0)", text]);
    assert_eq!(
        starts(&plan),
        [
            "2 picture(s) were left out.",
            "1 element(s) that cadwork does",
            "1 text frame(s) without a",
            "8 element(s) have unreadable points",
            "1 dimension(s) of an unknown",
            "1 text(s) were too long",
            "2 element(s) have a cadwork",
            "1 line element(s) have no",
        ]
    );
    assert!(notes(&plan)[6].contains("40, 77"));
}

#[test]
fn newer_files_have_colours_of_their_own_and_other_gaps() {
    use P::At;
    let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)];
    let short = Line::straight(&[(0.0, 0.0), (1.0, 0.0)]);
    let framed = |name: &[u8]| Line {
        line_type: 0,
        color: 4,
        name: name.to_vec(),
        ..Line::straight(&square)
    };
    let view = View {
        lines: vec![
            short.clone(), // On a layer that is not there.
            Line {
                color: 996,
                hatch_color: 996,
                hatch: 2,
                ..Line::straight(&square)
            },
            Line {
                color: -4,
                ..short.clone()
            },
            framed(b"{\\rtf1 }"),
            framed(b"{\\rtf1\\fs8\\cf999 EG}"),
            line(vec![
                (At(f64::NAN, 0.0), Go::Straight),
                (At(1.0, 0.0), Go::Straight),
            ]),
            short,
        ],
        texts: vec![],
        dimensions: vec![],
        nodes: vec![],
        ..floor_plan()
    };
    let more = More {
        pictures: 2,
        text_boxes: 1,
        values: [[1, 2, 3, 0], [211, 231, 221, 0]],
        lost_line: true,
        strange_curve: true,
    };
    let plan = read(&stream::plan(stream::FORM_30, &[view], &more));
    assert_eq!(
        shapes(plan.drawing.entities.iter()),
        [
            "hatch cadwork 2 filled: closed (0 0) (1000 0) (1000 1000) (0 1000)",
            "closed (0 0) (1000 0) (1000 1000) (0 1000)",
            "line (0 0) (1000 0)",
            // Size 8 is 1 mm on paper, 50 mm at 1:50.
            "text TopLeft (0 0) h50 0deg w1 EG",
        ]
    );
    let colors = plan
        .drawing
        .entities
        .iter()
        .map(|e| [e.color.r, e.color.g, e.color.b]);
    assert_eq!(
        colors.collect::<Vec<_>>(),
        [[211, 231, 221], [1, 2, 3], [255, 255, 255], [153, 153, 153]]
    );
    assert_eq!(
        starts(&plan),
        [
            "2 picture(s) were left out.",
            "1 text box(es) were left",
            "1 element(s) that cadwork does",
            "1 text frame(s) without a",
            "2 element(s) have unreadable points",
            "1 piece(s) of a line",
        ]
    );
}

#[test]
fn views_keep_apart_or_fall_together() {
    let view = |number, name, scale| View {
        number,
        name,
        scale,
        ..sheet()
    };
    let views = [
        view(1, b"Detail" as &[u8], 2.0),
        view(2, b"", 0.03000030000300003),
        view(3, b"Schnitt", 0.05),
        view(4, b"Schnitt", 0.05),
        // Wider than any building, as views at the edge of a big sheet are in true size.
        View {
            lines: vec![Line::straight(&[(0.0, 0.0), (3000.0, 0.0)])],
            ..view(5, b"Ohne", f64::NAN)
        },
    ];
    // Without a text or a dimension there is nothing to tell the unit from but the version.
    for (form, unit) in [(FORM_40, "metres"), (FORM_43, "millimetres")] {
        let plan = read(&plan(form, &views));
        let names = plan.drawing.layers.iter().map(|l| l.name.as_str());
        assert_eq!(
            names.collect::<Vec<_>>(),
            [
                "Detail 2:1",
                "2 1:33.33",
                "Schnitt 1:20",
                "Schnitt 1:20 (4)",
                "Ohne"
            ]
        );
        assert_eq!(shapes(plan.drawing.on_layer(4)), ["line (0 0) (3000000 0)"]);
        let [note] = notes(&plan)[..] else {
            panic!("{:?}", notes(&plan));
        };
        assert!(note.contains(&format!("; {unit} were assumed")), "{note}");
    }

    // A table that promises one line more than there is: everything on one layer, and said so.
    let good = head(40, &[(1, b"Blatt", 1.0, [5, 0, 1, 0, 0])]).0;
    let wrong = head(40, &[(1, b"Blatt", 1.0, [5, 0, 2, 0, 0])]).0;
    let mut bytes = plan(FORM_40, &[view(1, b"Blatt", 1.0)]);
    assert!(bytes.starts_with(&good));
    bytes.splice(..good.len(), wrong);
    let plan = read(&bytes);
    assert_eq!(plan.drawing.entities.len(), 1);
    assert_eq!(plan.views[0].scale, None);
    let said = |note: &&str| note.starts_with("The views and their scales could not be read");
    assert!(notes(&plan).iter().any(said));
}

#[test]
fn refuses_other_files() {
    let good = plan(FORM_40, &[floor_plan(), sheet()]);
    let cut = |length: usize| good[..length].to_vec();
    // The first count after the marker says how many numbers the points have.
    let marker = b"***** POINTS *****";
    let points = good
        .windows(marker.len())
        .position(|w| w == marker)
        .unwrap();
    let mut count = good.clone();
    count[points + marker.len() + 4 + 4] = 0x7F;
    // A file with a table of lines and nothing else, and as many numbers for their order.
    let lines_only = |version, lines: &[u8], order: &[u8]| {
        let mut out = head(version, &[]);
        for name in ["POINTS", "NOEUDS", "LIGNES", "TEXTES", "COTES"] {
            out.record(format!("***** {name} *****").as_bytes());
            match name {
                "NOEUDS" => {}
                "LIGNES" => {
                    out.int(i32::try_from(lines.len() / 2).unwrap());
                    out.record(lines);
                    out.record(order);
                }
                "TEXTES" => {
                    for data in [&[0; 4][..], &[0; 4], &[0; 4], &[], &[0; 4], &[]] {
                        out.record(data);
                    }
                }
                _ => {
                    out.int(0);
                    out.record(&[]);
                }
            }
        }
        out.0
    };
    let mut first_only = Writer::default();
    first_only.int(40);
    first_only.int(21);

    let newer = stream::plan(stream::FORM_33, &[floor_plan()], &More::default());
    // Layers that are longer than in any known layout, and elements that belong to none of them.
    let layer = newer.windows(LAYER.len()).position(|w| w == LAYER).unwrap() + LAYER.len();
    let [mut longer, mut strange] = [newer.clone(), newer.clone()];
    longer.splice(layer + 300..layer + 300, [0; 8]);
    let list = longer.len() - 8 * 8; // From the third section on, everything moves by 8 bytes.
    for start in longer[list..].chunks_mut(8) {
        let moved = u64::from_le_bytes(start.try_into().unwrap()) + 8;
        start.copy_from_slice(&moved.to_le_bytes());
    }
    strange[layer + 4] = 99;
    // The name before the content is not the one in the list, and the content no packed data: the
    // first 7 asks for a kind of block that there is none of.
    let mut locked = packed(&[("CONTENT_2D.BIN", b"plan")]);
    locked[30] = b'?';
    locked[30 + "CONTENT_2D.BIN".len()] = 7;
    // 80 MiB of zeros pack to about 80 kB, more than a hundred times smaller.
    let bomb = packed(&[("CONTENT_2D.BIN", &vec![0; 80 * 1024 * 1024])]);

    let cases: [(&str, Vec<u8>, &str); 17] = [
        ("empty", vec![], "NotAPlan"),
        ("DXF", b"  0\nSECTION\n  2\nHEADER\n".to_vec(), "NotAPlan"),
        (
            "broken archive",
            b"PK\x03\x04 and so on".to_vec(),
            "Damaged",
        ),
        ("3D file", packed(&[("CONTENT_3D.FDB", b"x")]), "Archive"),
        ("bomb", bomb, "Limit(Bytes)"),
        ("locked", locked, "Locked"),
        ("newer, half", newer[..newer.len() / 2].to_vec(), "Damaged"),
        (
            "newer, last byte missing",
            newer[..newer.len() - 1].to_vec(),
            "Damaged",
        ),
        ("newer, longer layers", longer, "UnknownVersion(33)"),
        ("newer, strange elements", strange, "UnknownVersion(33)"),
        ("catalogue part", first_only.0, "NoDrawing"),
        ("half", cut(good.len() / 2), "Damaged"),
        ("last byte missing", cut(good.len() - 1), "Damaged"),
        ("no dimensions", cut(good.len() - 20 - 12), "Damaged"),
        ("too many points", count, "Damaged"),
        ("line missing", lines_only(40, &[], &[0; 4]), "Damaged"),
        // A row of three numbers has neither of the known widths.
        (
            "later version",
            lines_only(77, &[0; 6], &[0; 4]),
            "UnknownVersion(77)",
        ),
    ];
    for (name, bytes, expected) in cases {
        let error = read_plan(&bytes, &Options::default()).unwrap_err();
        let text = format!("{error:?}");
        assert!(text.starts_with(expected), "{name}: {text}");
        let message = error.localized();
        assert_ne!(message.en, message.de, "{name}");
    }

    let small = [
        Limits {
            max_bytes: 100,
            ..Limits::default()
        },
        Limits {
            max_records: 100,
            ..Limits::default()
        },
        Limits {
            max_elements: 10,
            ..Limits::default()
        },
    ];
    for limits in small {
        let options = Options {
            limits,
            ..Options::default()
        };
        let error = read_plan(&good, &options).unwrap_err();
        assert!(matches!(error, PlanError::Limit(_)), "{error:?}");
    }
}

/// Every byte of a file set to two other values, and the file cut at every place: nothing may
/// panic, and a cut file is never taken for a whole one.
#[test]
fn survives_damage_at_every_byte() {
    let mut small = floor_plan();
    small.lines.drain(..4);
    small.texts.truncate(1);
    let older = plan(FORM_42, &[floor_plan(), sheet()]);
    // The end mark is not needed, so a file without it is whole.
    let end = older.len() - 20;
    let newer = |form| stream::plan(form, &[small.clone()], &More::default());
    // One thread for each file: the three take as long as the longest of them.
    std::thread::scope(|scope| {
        for (good, end) in [
            (older, end),
            (newer(stream::FORM_30), usize::MAX),
            (newer(stream::FORM_33), usize::MAX),
        ] {
            scope.spawn(move || {
                let read = |bytes: &[u8]| read_plan(bytes, &Options::default());
                let mut bytes = good.clone();
                for at in 0..good.len() {
                    assert_eq!(read(&good[..at]).is_ok(), at == end, "cut at {at}");
                    for value in [0x7F, 0xFF] {
                        bytes[at] = value;
                        let _ = read(&bytes);
                    }
                    bytes[at] = good[at];
                }
            });
        }
    });
}
