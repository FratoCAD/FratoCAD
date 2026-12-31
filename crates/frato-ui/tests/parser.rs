//! What the parser accepts, what it refuses, and where it points.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::f64::consts::PI;

use frato_command::{
    Choice, CommandSpec, Fallback, Language, Message, ParamKind, ParamSpec, Text, former_name,
    german_name, typed_name,
};
use frato_geom::DVec3;
use frato_session::SPECS;
use frato_ui::input::{Context, Unit, find, line, matches_start, value};
use serde_json::{Value, json};

const ENDS: ParamKind = ParamKind::Choice(&[
    Choice {
        key: "start",
        label: Text::new("Start", "Anfang"),
        also: &[],
    },
    Choice {
        key: "end",
        label: Text::new("End", "Ende"),
        also: &[],
    },
]);

const RESPECTS: ParamKind = match ENDS {
    ParamKind::Choice(choices) => ParamKind::Choices(choices),
    other => other,
};

fn context() -> Context<'static> {
    Context {
        language: Language::German,
        reference: Some(DVec3::new(1000.0, 200.0, 0.0)),
        pointer: None,
        square: None,
        selection: &[],
        elements: &[1, 2, 3, 12, 14, 20, 21],
        units: &[],
        joints: &[(7, "joint.tenon"), (8, "joint.step")],
    }
}

fn near(value: &Value, expected: &Value) -> bool {
    if let (Some(value), Some(expected)) = (value.as_f64(), expected.as_f64()) {
        return (value - expected).abs() < 1e-9;
    }
    match (value.as_array(), expected.as_array()) {
        (Some(values), Some(all)) => {
            values.len() == all.len() && values.iter().zip(all).all(|(a, b)| near(a, b))
        }
        _ => value == expected,
    }
}

#[test]
fn typed_values_become_what_the_session_expects() {
    let length = |text, expected: f64| (ParamKind::Length, text, json!(expected));
    let angle = |text, degrees: f64| (ParamKind::Angle, text, json!(degrees.to_radians()));
    let flag = |text, expected: bool| (ParamKind::Flag, text, json!(expected));
    for (kind, text, expected) in [
        length("5000", 5000.0),
        length(" 12,5 ", 12.5),
        length("12.5", 12.5),
        length(",5", 0.5),
        length("1.234,5", 1234.5),
        length("1,234.5", 1234.5),
        length("1.234.567,8", 1_234_567.8),
        length("2,5m", 2500.0),
        length("24 cm", 240.0),
        length("80MM", 80.0),
        length("−80", -80.0),
        length("--80", 80.0),
        length("2500 + 120 - 20", 2600.0),
        length("10-2-3", 5.0),
        length("2+3*4", 14.0),
        length("100/10:2", 5.0),
        length("2*(1,2m-80)", 2240.0),
        length("(1+2) m", 3000.0),
        angle("30", 30.0),
        angle("22,5 grad", 22.5),
        angle("90°-22.5", 67.5),
        (ParamKind::Angle, "1 rad", json!(1.0)),
        (ParamKind::Number, "0,5", json!(0.5)),
        (ParamKind::Count, "2*3+1", json!(7)),
        (ParamKind::CountFromZero, "0", json!(0)),
        flag("ja", true),
        flag("Y", true),
        flag("aus", false),
        flag("No", false),
        (ENDS, "a", json!("start")),
        (ENDS, "END", json!("end")),
        (ParamKind::Text, " Sparren links ", json!("Sparren links")),
        (ParamKind::Text, "\"a b\"", json!("a b")),
        (
            ParamKind::Path,
            r#""C:\a b\c.frato""#,
            json!(r"C:\a b\c.frato"),
        ),
        (ParamKind::Element, "#12", json!(12)),
        (ParamKind::Element, " Holz  E12 ", json!(12)),
        (ParamKind::Joint, "7", json!(7)),
        (ParamKind::Joint, "j7", json!(7)),
        (ParamKind::Joint, "Verbindung #7", json!(7)),
        (ParamKind::Elements, "12;14 #1, 12", json!([12, 14, 1])),
        (ParamKind::Elements, "2-13", json!([2, 3, 12])),
        (
            ParamKind::Elements,
            "HÖLZER 12, e14-E20",
            json!([12, 14, 20]),
        ),
        (
            ParamKind::Elements,
            "alle",
            json!([1, 2, 3, 12, 14, 20, 21]),
        ),
        (ParamKind::Point, "1,5; 2.5 ;-3", json!([1.5, 2.5, -3.0])),
        (
            ParamKind::Point,
            "2500+120;20cm;(1+2)*10",
            json!([2620.0, 200.0, 30.0]),
        ),
        (
            ParamKind::Point,
            " @ 500;0;-20",
            json!([1500.0, 200.0, -20.0]),
        ),
        (ParamKind::Direction, "-x", json!([-1.0, 0.0, 0.0])),
        (ParamKind::Direction, "+Y", json!([0.0, 1.0, 0.0])),
        (
            ParamKind::Points,
            "0;0;0 1m; 0; 0  @0;50+50;0",
            json!([[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 100.0, 0.0]]),
        ),
        (RESPECTS, "ende; Anf", json!(["end", "start"])),
        (ParamKind::Point, "x2,5m", json!([3500.0, 200.0, 0.0])),
        (ParamKind::Point, " Y-200", json!([1000.0, 0.0, 0.0])),
        (
            ParamKind::Point,
            "z 500+20 mm",
            json!([1000.0, 200.0, 520.0]),
        ),
        (
            ParamKind::Points,
            "x500 z 20 @1;1;1",
            json!([
                [1500.0, 200.0, 0.0],
                [1500.0, 200.0, 20.0],
                [1501.0, 201.0, 21.0]
            ]),
        ),
        // Two values lie on height 0, or as high as the point they count from.
        (ParamKind::Point, "1,5;20cm", json!([1.5, 200.0, 0.0])),
        (
            ParamKind::Points,
            "0;0;30 @8m;0 1;2",
            json!([[0.0, 0.0, 30.0], [8000.0, 0.0, 30.0], [1.0, 2.0, 0.0]]),
        ),
        // 3000 and 4000 are 5000 in plan, and 45 degrees rise by as much.
        (
            ParamKind::Point,
            "@3000;4000;45°",
            json!([4000.0, 4200.0, 5000.0]),
        ),
        (
            ParamKind::Direction,
            "0;-2;-45 grad",
            json!([0.0, -2.0, -2.0]),
        ),
        // A direction never starts from the last point.
        (ParamKind::Direction, "@0;800;0", json!([0.0, 800.0, 0.0])),
    ] {
        let value =
            value(kind, text, &context()).unwrap_or_else(|error| panic!("{text}: {error:?}"));
        assert!(near(&value, &expected), "{text}: {value}");
    }
    let selected = Context {
        selection: &[14],
        ..context()
    };
    assert_eq!(
        value(ParamKind::Element, "auswahl", &selected),
        Ok(json!(14))
    );
    assert_eq!(
        value(ParamKind::Elements, "selection", &selected),
        Ok(json!([14]))
    );
}

#[test]
fn the_pointer_shows_the_way_for_a_length_and_the_place_on_an_axis() {
    // 300 along X and 400 along Y from the last point, so 500 away from it.
    let pointed = Context {
        pointer: Some(DVec3::new(1300.0, 600.0, 0.0)),
        ..context()
    };
    for (text, expected) in [
        ("250", [1150.0, 400.0, 0.0]),
        ("-0,5m", [700.0, -200.0, 0.0]),
        ("x", [1300.0, 200.0, 0.0]),
        (" Y ", [1000.0, 600.0, 0.0]),
        // A typed length on an axis has its own sign.
        ("y-100", [1000.0, 100.0, 0.0]),
        ("1;2;3", [1.0, 2.0, 3.0]),
    ] {
        let value = value(ParamKind::Point, text, &pointed).unwrap();
        assert!(
            vector(&value).distance(expected.into()) < 1e-9,
            "{text}: {value}"
        );
    }
}

/// A roof that rises by 3 in 4 along Y: its normal is (0, -0.6, 0.8). The last point is (1000, 200, 0).
#[test]
fn n_is_square_to_the_work_plane() {
    let on_a_roof = Context {
        square: Some(DVec3::new(0.0, -0.6, 0.8)),
        pointer: Some(DVec3::new(1000.0, 200.0, 500.0)),
        ..context()
    };
    for (kind, text, expected) in [
        (ParamKind::Point, "n3000", [1000.0, -1600.0, 2400.0]),
        (ParamKind::Point, "N-0,5m", [1000.0, 500.0, -400.0]),
        // As far as the pointer lies above the plane: 500 x 0.8.
        (ParamKind::Point, "n", [1000.0, -40.0, 320.0]),
        (ParamKind::Direction, "n", [0.0, -0.6, 0.8]),
        (ParamKind::Direction, "-n", [0.0, 0.6, -0.8]),
    ] {
        let read = value(kind, text, &on_a_roof).unwrap();
        assert!(
            vector(&read).distance(expected.into()) < 1e-9,
            "{text}: {read}"
        );
        let error = value(kind, text, &context()).unwrap_err();
        assert!(
            error.message.de.contains("Arbeitsebene"),
            "{text}: {error:?}"
        );
        let at = text.to_lowercase().find('n').unwrap();
        assert_eq!(error.at, at..at + 1, "{text}");
    }
    // In a whole line a bolt goes in, a post stands on the roof, what is moved goes up from it, and a turn is about it.
    let on_a_line = Context {
        pointer: None,
        ..on_a_roof
    };
    for (text, name, expected) in [
        ("bolzen 0;0;0 -n", "direction", [0.0, 0.6, -0.8]),
        ("balken 0;0;0 n1000 100x100", "end", [0.0, -600.0, 800.0]),
        ("schieben #1 n100", "by", [0.0, -60.0, 80.0]),
        ("drehen #1 0;0;0 n 30", "axis", [0.0, -0.6, 0.8]),
    ] {
        let read = &json_of(text, &on_a_line)[name];
        assert!(near(read, &json!(expected)), "{text}: {read}");
    }
}

fn vector(value: &Value) -> DVec3 {
    DVec3::from_array(serde_json::from_value(value.clone()).unwrap())
}

/// Kind, text, the bytes the error points at, a part of the German message.
type Refused = (
    ParamKind,
    &'static str,
    std::ops::Range<usize>,
    &'static str,
);

const REFUSED: &[Refused] = &[
    (ParamKind::Length, "", 0..0, "fehlt"),
    (ParamKind::Length, "   ", 3..3, "fehlt"),
    (ParamKind::Length, "abc", 0..1, "„a“ gehört hier nicht hin"),
    (ParamKind::Length, "80 zoll", 3..7, "keine Längeneinheit"),
    (ParamKind::Length, "80°", 2..4, "keine Längeneinheit"),
    (ParamKind::Length, "80m²", 3..5, "„²“ gehört hier nicht hin"),
    (ParamKind::Length, "1,2,3", 0..5, "nur ein Komma"),
    (ParamKind::Length, "1.234.567", 0..9, "nur ein Komma"),
    (ParamKind::Length, "1234.567,8", 0..10, "nur ein Komma"),
    (ParamKind::Length, "5,", 2..2, "fehlt eine Ziffer"),
    (ParamKind::Length, ".", 1..1, "fehlt eine Ziffer"),
    (ParamKind::Length, "2500+", 5..5, "fehlt eine Zahl"),
    (
        ParamKind::Length,
        "2500++*3",
        6..7,
        "„*“ gehört hier nicht hin",
    ),
    (ParamKind::Length, "(2+3", 4..4, "schließende Klammer"),
    (ParamKind::Length, "2+3)", 3..4, "nicht geöffnet"),
    (ParamKind::Length, "()", 1..2, "„)“ gehört hier nicht hin"),
    (ParamKind::Length, "10 20", 3..5, "fehlt ein Rechenzeichen"),
    (ParamKind::Length, "10/0", 3..4, "Durch null"),
    (ParamKind::Length, "10/(2-2)", 3..8, "Durch null"),
    (ParamKind::Length, "2m*3m", 3..5, "Nur ein Faktor"),
    (ParamKind::Length, "5m/800mm", 3..8, "Nur ein Faktor"),
    (ParamKind::Length, "(2m)m", 4..5, "schon eine Einheit"),
    (ParamKind::Angle, "30mm", 2..4, "keine Winkeleinheit"),
    (ParamKind::Number, "0,5mm", 3..5, "keine Einheit"),
    (ParamKind::Count, "0", 0..1, "ganze Zahl ab 1"),
    (ParamKind::Count, "-2", 0..2, "ganze Zahl ab 1"),
    (ParamKind::Count, "2,5", 0..3, "ganze Zahl ab 1"),
    (ParamKind::Count, "99999999", 0..8, "ganze Zahl ab 1"),
    (ParamKind::CountFromZero, "-1", 0..2, "ganze Zahl ab 0"),
    (ParamKind::Flag, "vielleicht", 0..10, "ja oder nein"),
    (ENDS, "mitte", 0..5, "Anfang, Ende"),
    (ParamKind::Point, "5000", 4..4, "x;y oder x;y;z"),
    (ParamKind::Point, "1;2;", 4..4, "Z-Wert fehlt"),
    (ParamKind::Point, "1;;3", 2..2, "Y-Wert fehlt"),
    (ParamKind::Point, ";2;3", 0..0, "X-Wert fehlt"),
    (ParamKind::Point, "1;2;3;4", 6..7, "nur drei Werte"),
    (ParamKind::Point, "1;2;abc", 4..5, "„a“"),
    // Whose commas stand between the values gets the same values back as a point.
    (ParamKind::Point, " 0,0", 1..4, "Meinst du 0;0?"),
    (ParamKind::Point, "@1,2,3", 0..6, "Meinst du @1;2;3?"),
    (ParamKind::Point, "1,5,-2,5", 0..8, "Meinst du 1,5;-2,5?"),
    (ParamKind::Point, "1,,3", 0..4, "Semikolon: x;y oder"),
    (ParamKind::Point, "@1;x;3", 3..4, "„x“"),
    (ParamKind::Point, "0;0;@5", 4..5, "„@“"),
    (ParamKind::Point, "1;2;5°", 4..7, "@4000;0;5°"),
    (ParamKind::Point, "@0;0; 5°", 6..9, "waagerechte Strecke"),
    (ParamKind::Point, "@1;0;90°", 5..9, "höchstens 89°"),
    (ParamKind::Point, "x", 0..1, "mit der Maus"),
    (ParamKind::Point, "x5a", 2..3, "„a“"),
    (ParamKind::Point, "nein", 0..1, "„n“ gehört hier nicht hin"),
    (ParamKind::Points, "0;0;0 1;", 8..8, "Y-Wert fehlt"),
    (RESPECTS, "ende, mitte", 6..11, "Anfang, Ende"),
    (ParamKind::Direction, "0;0;0", 0..5, "Länge über null"),
    (ParamKind::Direction, " oben", 1..5, "eine Achse wie z"),
    (ParamKind::Direction, "0,1", 0..3, "Meinst du 0;1?"),
    (ParamKind::Element, "#99", 0..3, "#99 gibt es nicht"),
    (ParamKind::Element, "Sparren", 0..7, "gehört ein Holz hin"),
    (ParamKind::Element, "auswahl", 0..7, "genau ein Holz"),
    (ParamKind::Element, "#", 0..1, "gehört ein Holz hin"),
    (ParamKind::Element, "#1,#2", 0..5, "genau ein Holz"),
    (
        ParamKind::Element,
        "99999999999999999999999",
        0..23,
        "gehört ein Holz hin",
    ),
    (ParamKind::Elements, "12, 99", 4..6, "#99 gibt es nicht"),
    (ParamKind::Elements, "4-9", 0..3, "In diesem Bereich"),
    (ParamKind::Elements, "4-b", 2..3, "gehören Hölzer hin"),
    (
        ParamKind::Elements,
        "Holz 99",
        5..7,
        "Holz #99 gibt es nicht",
    ),
    (ParamKind::Element, "Holz", 0..4, "gehört ein Holz hin"),
    (ParamKind::Element, "J7", 0..2, "gehört ein Holz hin"),
    (ParamKind::Elements, "auswahl", 0..7, "nichts ausgewählt"),
    (ParamKind::Elements, ",;", 0..2, "indestens ein Holz"),
    (
        ParamKind::Joint,
        "#12",
        0..3,
        "Verbindung #12 gibt es nicht",
    ),
    (
        ParamKind::Joint,
        "Zapfen",
        0..6,
        "gehört eine Verbindung hin",
    ),
];

#[test]
fn refused_values_say_why_and_where() {
    for (kind, text, at, message) in REFUSED {
        let error = value(*kind, text, &context())
            .err()
            .unwrap_or_else(|| panic!("{text:?} was accepted"));
        assert_eq!(error.at, *at, "{text:?}: {error:?}");
        assert!(error.message.de.contains(message), "{text:?}: {error:?}");
        assert!(!error.message.en.is_empty());
    }
    let without_reference = Context {
        reference: None,
        ..context()
    };
    for text in [" @1;2;3", " x500"] {
        let error = value(ParamKind::Point, text, &without_reference).unwrap_err();
        assert_eq!(error.at, 1..2, "{text}");
    }
    let huge = "9".repeat(400);
    let error = value(ParamKind::Length, &huge, &context()).unwrap_err();
    assert!(error.message.de.contains("zu groß"));
    let nested = format!("{}1{}", "(".repeat(60), ")".repeat(60));
    let error = value(ParamKind::Length, &nested, &context()).unwrap_err();
    assert_eq!(error.at, 32..33);
}

fn json_of(text: &str, context: &Context<'_>) -> Value {
    let line = line(&SPECS, text, context).unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let mut object = serde_json::Map::new();
    object.insert("id".into(), line.spec.id.into());
    for given in line.given {
        object.insert(line.slots[given.index].param.name.into(), given.value);
    }
    Value::Object(object)
}

#[test]
fn lines_fill_the_parameters_in_order_by_name_and_from_the_selection() {
    for (text, expected) in [
        (
            "railing.edit 1 posts=0",
            json!({"id": "railing.edit", "railing": 1, "posts": 0}),
        ),
        (
            "detail.rule name=D situation=door kings=0",
            json!({"id": "detail.rule", "name": "D", "situation": "door", "kings": 0}),
        ),
        // Lines of version 0.8.0: what a command learned since then stands behind what it had, so that `_` skips the same.
        (
            "floor 0;0 4000;0 4000;3000 0;3000 2500 bottom _ _ _ _ 320",
            json!({
                "id": "floor.create", "height": 2500.0, "measure": "bottom", "joist_height": 320.0,
                "outline": [[0.0, 0.0, 0.0], [4000.0, 0.0, 0.0], [4000.0, 3000.0, 0.0], [0.0, 3000.0, 0.0]],
            }),
        ),
        (
            "floordata 1 2500 bottom _ 9000",
            json!({"id": "floor.edit", "floor": 1, "height": 2500.0, "measure": "bottom", "length": 9000.0}),
        ),
        (
            "wall 0;0 5000;0 2500 outer right _ _ 300",
            json!({
                "id": "wall.create", "start": [0.0, 0.0, 0.0], "end": [5000.0, 0.0, 0.0], "height": 2500.0,
                "build_up": "outer", "side": "right", "base": 300.0,
            }),
        ),
        (
            "walldata 1 2600 _ _ _ _ 300",
            json!({"id": "wall.edit", "wall": 1, "height": 2600.0, "base": 300.0}),
        ),
        (
            "rooflayers tiles _ _ _ 340",
            json!({"id": "roof.layers", "build_up": "tiles", "gauge": 340.0}),
        ),
        // A preset has the values of its command, the language among them.
        (
            "preset floor P _ _ _ _ _ _ _ _ _ _ _ en",
            json!({"id": "preset.save", "kind": "floor.create", "name": "P", "language": "en"}),
        ),
        (
            "preset wall P _ _ _ _ _ _ _ _ _ en",
            json!({"id": "preset.save", "kind": "wall.create", "name": "P", "language": "en"}),
        ),
        (
            "list production a.csv _ _ _ yes",
            json!({"id": "list.export", "layout": "production", "path": "a.csv", "colour": true}),
        ),
    ] {
        assert_eq!(json_of(text, &context()), expected, "{text}");
    }
    let beam = json!({
        "id": "beam.create", "start": [0.0, 0.0, 0.0], "end": [5000.0, 0.0, 0.0],
        "width": 80.0, "height": 200.0,
    });
    for text in [
        "balken 0;0;0 5000;0;0 80 200",
        "  Balken 0;0;0  5000;0;0  80  200 ",
        "beam 0;0;0 5m;0;0 8cm 20 cm",
        "balken 0; 0; 0 5000; 0; 0 80x200",
        "balken 0;0;0 5000;0;0 80×200",
        "beam.create 0;0;0 2500 + 2500;0;0 80 200",
        "balken 0;0;0 5000;0;0 höhe=200 breite=80",
        "balken 0;0;0 5000;0;0 height=200 80",
        "balken hö=200 0;0;0 5000;0;0 80",
        "balken 0;0;0 5000;0;0 2 * 40 (100 + 100)",
        // `@` counts from the point before it, not from the last command.
        "balken 0;0;0 @5000;0;0 80 200",
        "balken 0;0;0 x5000 80 200",
        "balken 0;0 5000;0 80 200",
        "balken 0; 0 5000; 0 80 200",
    ] {
        assert_eq!(json_of(text, &context()), beam, "{text}");
    }
    assert_eq!(
        json_of(
            r#"balken 0;0;0 0;0;1m _ 240 name="Stütze Mitte""#,
            &context()
        ),
        json!({
            "id": "beam.create", "start": [0.0, 0.0, 0.0], "end": [0.0, 0.0, 1000.0],
            "height": 240.0, "name": "Stütze Mitte",
        }),
    );
    // Where something is there already, two values leave the height to it, and three mean what they say.
    for (text, name, expected) in [
        (
            "treppendaten 1 start=1000;1000",
            "start",
            json!([1000.0, 1000.0]),
        ),
        (
            "treppendaten 1 start=1000;1000;0",
            "start",
            json!([1000.0, 1000.0, 0.0]),
        ),
        (
            "treppendaten 1 start=1;2;3 to=@0;500",
            "to",
            json!([1.0, 502.0, 3.0]),
        ),
        ("treppendaten 1 start=1;2;3 to=4;5", "to", json!([4.0, 5.0])),
        ("schieben #1 by=500;0", "by", json!([500.0, 0.0, 0.0])),
        ("treppe 1;2 3;4", "to", json!([3.0, 4.0, 0.0])),
    ] {
        assert_eq!(json_of(text, &context())[name], expected, "{text}");
    }
    // `80 -200` are two values, `80 - 200` would be one.
    assert_eq!(
        json_of("balken 0;0;0 5000;0;0 80 -200", &context())["height"],
        json!(-200.0)
    );
    // `first` is the ridge joint in German and nothing in English.
    assert_eq!(json_of("first", &context())["id"], json!("joint.ridge"));
    assert_eq!(
        json_of(r"öffnen C:\Meine Dateien\Haus 1.frato", &context()),
        json!({"id": "file.open", "path": r"C:\Meine Dateien\Haus 1.frato"}),
    );
    for text in ["oeffnen", "offnen", "ÖFFNEN", "open"] {
        assert_eq!(json_of(text, &context()), json!({"id": "file.open"}));
    }
}

/// The word before the `=` is that of any command, and what else has a name may stand on both sides of the file.
#[test]
fn a_file_can_be_named_and_a_name_can_hold_the_sign() {
    for (text, expected) in [
        ("speichern path=haus.frato", json!({"path": "haus.frato"})),
        ("speichern Pfad=haus.frato", json!({"path": "haus.frato"})),
        (
            "save file=my house.frato",
            json!({"path": "my house.frato"}),
        ),
        (
            r#"öffnen datei="C:/a b/haus.frato""#,
            json!({"path": "C:/a b/haus.frato"}),
        ),
        ("katalogordner pfad=C:/Holz", json!({"path": "C:/Holz"})),
        ("speichern path=", json!({})),
        // Blanks around the sign.
        ("speichern path = y.frato", json!({"path": "y.frato"})),
        ("speichern datei =a b.frato", json!({"path": "a b.frato"})),
        // Quotation marks around all of it, or a word that is none of the command's.
        (
            r#"speichern "path=x.frato""#,
            json!({"path": "path=x.frato"}),
        ),
        ("speichern a=b.frato", json!({"path": "a=b.frato"})),
        // With other values, and where the file is not the only question.
        (
            "öffnen discard=ja path=a b.frato",
            json!({"path": "a b.frato", "discard": true}),
        ),
        (
            "öffnen path=a b.frato discard=ja",
            json!({"path": "a b.frato", "discard": true}),
        ),
        (
            "liste order file=a.csv",
            json!({"layout": "order", "path": "a.csv"}),
        ),
        (
            "liste order file = a.csv",
            json!({"layout": "order", "path": "a.csv"}),
        ),
        (
            "liste order datei = a.csv",
            json!({"layout": "order", "path": "a.csv"}),
        ),
        (
            "liste order file =a.csv",
            json!({"layout": "order", "path": "a.csv"}),
        ),
        (
            "liste order file= a.csv",
            json!({"layout": "order", "path": "a.csv"}),
        ),
        (
            r#"liste order file = "a b.csv""#,
            json!({"layout": "order", "path": "a b.csv"}),
        ),
        (
            "einzelteil pfad=a.pdf a3",
            json!({"path": "a.pdf", "paper": "a3"}),
        ),
        (
            "einzelteil pfad = a.pdf a3",
            json!({"path": "a.pdf", "paper": "a3"}),
        ),
    ] {
        let mut found = json_of(text, &context());
        found.as_object_mut().unwrap().remove("id");
        assert_eq!(found, expected, "{text}");
    }
    // Every command that takes a file accepts blanks around the `=`.
    for spec in SPECS.iter() {
        let Some(file) = spec
            .params
            .iter()
            .find(|param| param.kind == ParamKind::Path)
        else {
            continue;
        };
        for (language, word, key) in [
            (Language::German, spec.word.de, "datei"),
            (Language::English, spec.word.en, "file"),
        ] {
            let own = Context {
                language,
                ..context()
            };
            for text in [
                format!("{word} {key} = a.dat"),
                format!("{word} {key} =a.dat"),
                format!("{word} {key}= a.dat"),
            ] {
                let found = json_of(&text, &own);
                assert_eq!(found["id"], json!(spec.id), "{text}");
                assert_eq!(found[file.name], json!("a.dat"), "{text}");
            }
        }
    }
    // A value that is given twice is no part of the name.
    for (text, twice) in [
        ("öffnen a.frato discard=ja discard=nein", 16..23),
        ("öffnen discard=ja path=a.frato discard=ja", 8..15),
    ] {
        let error = line(&SPECS, text, &context()).unwrap_err();
        assert_eq!(error.message.en, "This was already given", "{text}");
        assert_eq!(text.get(error.at), text.get(twice), "{text}");
    }
    // The check of the model recommends these for a timber that has no hole for a joint.
    let joints = [(7, "fastener.create")];
    let with_bolt = Context {
        joints: &joints,
        ..context()
    };
    for (typed, kind) in [
        ("bolzen", "bolt"),
        ("holzschraube", "screw"),
        ("stabdübel", "dowel"),
        ("gewindestange", "rod"),
        ("bore", "bore"),
    ] {
        let found = json_of(&format!("ändern 7 art={typed}"), &with_bolt);
        assert_eq!(found["kind"], json!(kind), "{typed}");
    }
    for list in ["7-9;11", "#7-#9"] {
        let found = json_of(&format!("ändern {list} länge=240"), &with_bolt);
        assert_eq!(found["joints"], list);
        assert_eq!(found["length"], json!(240.0));
    }
    // Changing a plane cut with an angle explains why it cannot be done and what can.
    let joints = [(7, "joint.plane_cut")];
    let with_cut = Context {
        joints: &joints,
        ..context()
    };
    for text in [
        "ändern 7 neigung=30",
        "ändern 7 drehung=15",
        "ändern 7 30",
        "ändern 7 30°",
        "change 7 tilt=30",
        "change 7 turn=15",
    ] {
        let error = line(&SPECS, text, &with_cut).unwrap_err();
        assert!(
            error.message.en.contains("plane cut") && error.message.en.contains("end cut"),
            "{text}: {:?}",
            error.message
        );
        assert!(
            error.message.de.contains("Kappschnitt") && error.message.de.contains("Stirnschnitt"),
            "{text}: {:?}",
            error.message
        );
    }
}

/// `lagerlängen 6000 13000`: a text that is all a command takes needs no quotation marks.
#[test]
fn a_text_that_is_alone_takes_the_whole_line() {
    const ALONE: &[ParamSpec] = &[ParamSpec {
        name: "vehicles",
        label: Text::new("Lorries", "Lkw"),
        kind: ParamKind::Text,
        fallback: Fallback::Optional,
    }];
    let specs = [CommandSpec {
        id: "test.lone",
        word: Text::new("lorries", "lkwarten"),
        params: ALONE,
        ..SPECS[0]
    }];
    for (text, expected) in [
        ("lkwarten 6000 13000", json!(["6000 13000"])),
        (
            "lkwarten Sattel 13600x2480x1200 24000; Kurz 7000x2480x1200 10000",
            json!(["Sattel 13600x2480x1200 24000; Kurz 7000x2480x1200 10000"]),
        ),
        ("lkwarten vehicles=6000 13000", json!(["6000 13000"])),
        ("lkwarten \"6000 13000\"", json!(["6000 13000"])),
        ("lkwarten", json!([])),
    ] {
        let read = line(&specs, text, &context()).unwrap();
        let values: Vec<&Value> = read.given.iter().map(|given| &given.value).collect();
        assert_eq!(json!(values), expected, "{text}");
    }
    assert!(line(&specs, "lkwarten \"6000\" 13000", &context()).is_err());
}

/// A bare number is a wall, floor or roof element as with `umladen`, and a list of them goes on without quotation marks.
#[test]
fn the_load_plan_takes_numbers_of_elements() {
    for (text, expected) in [
        ("verladen 3", json!({"numbers": "3"})),
        (
            "verladen order=3 5 1-2 battens=90",
            json!({"order": "3 5 1-2", "battens": 90.0}),
        ),
        (
            "verladen 3 5 1-2 order=5,1 2 vehicle=Kurz",
            json!({"numbers": "3 5 1-2", "order": "5,1 2", "vehicle": "Kurz"}),
        ),
        ("verladen #3", json!({"elements": [3]})),
    ] {
        let read = line(&SPECS, text, &context()).unwrap();
        let given = read.given.iter();
        let given = given.map(|own| {
            (
                read.slots[own.index].param.name.to_owned(),
                own.value.clone(),
            )
        });
        assert_eq!(Value::Object(given.collect()), expected, "{text}");
    }
}

#[test]
fn lines_say_the_same_in_one_of_two_ways() {
    let (one, several) = (&[12][..], &[12, 14][..]);
    let up = [0.0, 0.0, 500.0];
    for (selection, text, expected) in [
        // With a selection the elements are left out, unless they are named. A distance does not
        // start from the last point.
        (
            several,
            "schieben @0;0;500",
            json!({"way": "distance", "by": up}),
        ),
        (
            several,
            "schieben strecke=0;0;500",
            json!({"way": "distance", "by": up}),
        ),
        (
            several,
            "schieben #1 0;0;0 0;0;500",
            json!({"elements": [1], "way": "points", "from": [0.0, 0.0, 0.0], "to": up}),
        ),
        (
            several,
            "schieben 0;0;100 @0;0;400",
            json!({"way": "points", "from": [0.0, 0.0, 100.0], "to": up}),
        ),
        (
            &[],
            "kopieren #1, #2 @0;0;500 3",
            json!({"elements": [1, 2], "way": "distance", "by": up, "count": 3}),
        ),
        // The value itself says what it is for, whatever the order.
        (
            one,
            "kopieren x 625",
            json!({"way": "distance", "along": "x", "distance": 625.0}),
        ),
        (
            one,
            "kopieren x -625 4",
            json!({"way": "distance", "along": "x", "distance": -625.0, "count": 4}),
        ),
        (
            one,
            "kopieren x625 2",
            json!({"way": "distance", "by": [625.0, 0.0, 0.0], "count": 2}),
        ),
        (
            &[],
            "kopieren 1 625 y",
            json!({"elements": [1], "way": "distance", "along": "y", "distance": 625.0}),
        ),
        (
            one,
            "kopieren 0;0;0 0;0;500 3",
            json!({"way": "points", "from": [0.0, 0.0, 0.0], "to": up, "count": 3}),
        ),
        (
            one,
            "kopieren drehen z 180",
            json!({"way": "turn", "about": "z", "angle": PI}),
        ),
        (
            one,
            "kopieren drehen 0;0;500 180 3 y",
            json!({"way": "turn", "about": "y", "centre": up, "angle": PI, "count": 3}),
        ),
        (
            one,
            "kopieren drehen zwei 0;0;0 0;0;500 180",
            json!({"way": "turn", "about": "points", "from": [0.0, 0.0, 0.0], "to": up,
                "angle": PI}),
        ),
        (
            one,
            "kopieren winkel=180",
            json!({"way": "turn", "angle": PI}),
        ),
        (one, "drehen 180", json!({"angle": PI})),
        (
            one,
            "strecken 500",
            json!({"way": "length", "change": 500.0}),
        ),
        (
            one,
            "strecken =3500",
            json!({"way": "length", "measure": 3500.0}),
        ),
        (
            one,
            "strecken länge -500 anfang",
            json!({"way": "length", "change": -500.0, "end": "start"}),
        ),
        (
            one,
            "strecken höhe = 240 unten",
            json!({"way": "height", "measure": 240.0, "stays": "bottom"}),
        ),
        (
            one,
            "strecken höhe=240",
            json!({"way": "height", "measure": 240.0}),
        ),
        (
            one,
            "strecken x 500",
            json!({"way": "side", "along": "x", "distance": 500.0}),
        ),
        (
            one,
            "strecken 0;0;0 0;0;500 höhe",
            json!({"way": "side", "from": [0.0, 0.0, 0.0], "to": up, "keep": "height"}),
        ),
        (
            &[],
            "strecken kasten 0;0;0 0;0;500 z500 bleibt=first",
            json!({"way": "box", "corner": [0.0, 0.0, 0.0], "opposite": up, "by": up,
                "keep": "ridge"}),
        ),
        (
            one,
            "drehen 0;0;500 0;0;1 180",
            json!({"centre": up, "axis": [0.0, 0.0, 1.0], "angle": PI}),
        ),
        // The name of a parameter goes before a label, and a distance of three numbers is one.
        (
            one,
            "rotate centre=0;0;500 axis=0;0;1 angle=180",
            json!({"centre": up, "axis": [0.0, 0.0, 1.0], "angle": PI}),
        ),
        (
            one,
            "copy distance=0;0;500",
            json!({"way": "distance", "by": up}),
        ),
        (
            one,
            "drehen 0;0;500 z 180",
            json!({"centre": up, "about": "z", "angle": PI}),
        ),
        (
            one,
            "verteilen 0;0;0 0;0;500 4 ja",
            json!({"from": [0.0, 0.0, 0.0], "to": up, "parts": 4, "last": true}),
        ),
        (
            one,
            "verteilen 0;0;0 0;0;500 abstand=80 ja",
            json!({"from": [0.0, 0.0, 0.0], "to": up, "spacing": 80.0, "last": true}),
        ),
        // Length, width and height of a part are directions, joined to the number or not, and a point says how far as
        // well as a distance. The whole words are measures.
        (
            one,
            "kopieren l-625 3",
            json!({"way": "distance", "along": "l", "distance": -625.0, "count": 3}),
        ),
        (
            one,
            "move w 100",
            json!({"way": "distance", "along": "w", "distance": 100.0}),
        ),
        (
            one,
            "schieben x 0;0;500",
            json!({"way": "distance", "along": "x", "to": up}),
        ),
        // What stays free before the target may be said before it is.
        (
            one,
            "schieben stop_short=50 x 0;0;500",
            json!({"way": "distance", "along": "x", "to": up, "stop_short": 50.0}),
        ),
        (
            one,
            "kopieren b 0;0;0 0;0;500 2",
            json!({"way": "distance", "along": "w", "from": [0.0, 0.0, 0.0], "to": up, "count": 2}),
        ),
        (
            one,
            "strecken h90",
            json!({"way": "height", "change": 90.0}),
        ),
        (
            one,
            "strecken l 250",
            json!({"way": "length", "change": 250.0}),
        ),
        (
            one,
            "strecken b=240",
            json!({"way": "width", "measure": 240.0}),
        ),
        (
            one,
            "stretch w -20",
            json!({"way": "width", "change": -20.0}),
        ),
        (
            one,
            "strecken seite l 250",
            json!({"way": "side", "along": "l", "distance": 250.0}),
        ),
        (
            one,
            "strecken höhe 90",
            json!({"way": "height", "change": 90.0}),
        ),
        (
            one,
            "spiegeln x500",
            json!({"along": "x", "distance": 500.0}),
        ),
        (
            one,
            "spiegeln l 0;0;500 n",
            json!({"along": "l", "point": up, "copy": false}),
        ),
        (
            one,
            "spiegeln 0;0;500 x j",
            json!({"point": up, "normal": [1.0, 0.0, 0.0], "copy": true}),
        ),
        (
            one,
            "verteilen b 2000 4 n",
            json!({"along": "w", "distance": 2000.0, "parts": 4, "last": false}),
        ),
        (
            one,
            "verteilen z 0;0;500 abstand=80",
            json!({"along": "z", "to": up, "spacing": 80.0}),
        ),
        // One element is no pair, so the pair follows; several are joined where they touch.
        (
            one,
            "zapfen 1 2 30",
            json!({"guest": 1, "host": 2, "thickness": 30.0}),
        ),
        (several, "zapfen 30", json!({"thickness": 30.0})),
        (
            several,
            "zapfen #1 #2 30",
            json!({"guest": 1, "host": 2, "thickness": 30.0}),
        ),
        (
            &[],
            "umriss 0;0;0 x1m @0;0;500 22 Boden",
            json!({
                "points": [[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 0.0, 500.0]],
                "thickness": 22.0, "name": "Boden",
            }),
        ),
        // Without a selection, elements come where they are named, or are asked for afterwards.
        (
            &[],
            "schieben 0;0 0;0;500",
            json!({"way": "points", "from": [0.0, 0.0], "to": up}),
        ),
        (
            &[],
            "schieben @0;0;500 #1",
            json!({"elements": [1], "way": "distance", "by": up}),
        ),
        (
            &[],
            "länge ende 500 #1",
            json!({"elements": [1], "end": "end", "by": 500.0}),
        ),
        // All are no pair, and one selected element is the first of a pair.
        (
            &[],
            "zapfen alle",
            json!({"elements": [1, 2, 3, 12, 14, 20, 21]}),
        ),
        // A path with what follows it, and all elements because none are named.
        (
            &[],
            "einzelteil a.pdf a3",
            json!({"path": "a.pdf", "paper": "a3"}),
        ),
        // Lists need no commas: the numbers of plans behind a file, and what lies on a plan up to the next number.
        (
            &[],
            "plandrucken haus.pdf drawings=1 2",
            json!({"path": "haus.pdf", "drawings": ["1", "2"]}),
        ),
        (
            &[],
            "implanschieben front top/name section 5 3",
            json!({"things": ["front", "top/name", "section"], "right": 5.0, "up": 3.0}),
        ),
        // The sides of a plan in the words of the list, short, several, and with a name before them.
        (&[], "planzeichnen von vorn", json!({"views": ["front"]})),
        (
            &[],
            "planzeichnen beplankung=reihen",
            json!({"sheathing":"rows"}),
        ),
        (
            &[],
            "planeinstellen beplankung=ohne",
            json!({"sheathing":"none"}),
        ),
        (
            &[],
            "planzeichnen vorn, von oben paper=a1",
            json!({"views": ["front", "top"], "paper": "a1"}),
        ),
        (
            &[],
            "planzeichnen #1 views=from the front name=Wand",
            json!({"elements": [1], "views": ["front"], "name": "Wand"}),
        ),
        (
            &[],
            "planansicht von links scale=20",
            json!({"view": "left", "scale": 20.0}),
        ),
        (
            &[],
            "btlx \"C:/mein haus/a.btlx\"",
            json!({"path": "C:/mein haus/a.btlx"}),
        ),
        (
            &[],
            "liste order a.csv group=Wand* language=en",
            json!({"layout": "order", "path": "a.csv", "group": "Wand*", "language": "en"}),
        ),
        (one, "zapfen auswahl #1", json!({"guest": 12, "host": 1})),
        (one, "kerve hölzer=#1,#2,#3", json!({"elements": [1, 2, 3]})),
        (&[], "auflösen #3", json!({"elements": [3]})),
        // Other ways to write the number of an element or a joint, alone or in a list.
        (&[], "auflösen Holz 3", json!({"elements": [3]})),
        (
            several,
            "schieben Hölzer 1, E2 @0;0;500",
            json!({"elements": [1, 2], "way": "distance", "by": up}),
        ),
        (
            several,
            "zapfen Holz 1 e2 30",
            json!({"guest": 1, "host": 2, "thickness": 30.0}),
        ),
        (
            &[],
            "ändern Verbindung 7 50",
            json!({"joint": 7, "thickness": 50.0}),
        ),
        // One joint, several, or all of a kind. What is selected counts for none of them.
        (one, "lösen #7", json!({"joint": 7})),
        (one, "lösen 97-104", json!({"joints": "97-104"})),
        (&[], "lösen 97;99", json!({"joints": "97;99"})),
        (&[], "lösen 97, 99", json!({"joints": "97, 99"})),
        (
            &[],
            "lösen hölzer=1,2 art=screw",
            json!({"elements": [1, 2], "kind": "screw"}),
        ),
        // They could be names, so they are where a name has its turn.
        (
            &[],
            "attribute E12 E3",
            json!({"elements": [12], "name": "E3"}),
        ),
        (one, "attribute E3", json!({"name": "E3"})),
        (one, "attribute #3", json!({"elements": [3]})),
        (
            one,
            "attribute Holz 3",
            json!({"name": "Holz", "group": "3"}),
        ),
        // The wall and how far along it go together, and the rest keeps its order.
        (
            &[],
            "öffnung 1 3500 tür 900 2100",
            json!({"wall": 1, "position": 3500.0, "kind": "door", "width": 900.0, "height": 2100.0}),
        ),
        (
            &[],
            "fenster 1 1500 1200 1000",
            json!({"wall": 1, "position": 1500.0, "width": 1200.0, "height": 1000.0}),
        ),
        // Some words say a value as well.
        (
            &[],
            "tür 1 1500 1200 2100",
            json!({"wall": 1, "position": 1500.0, "kind": "door", "width": 1200.0, "height": 2100.0}),
        ),
        (&[], "fenster alle", json!({"all": true})),
        // A word for a timber says its name.
        (
            &[],
            "pfosten 0;0;0 0;0;3000",
            json!({"start": [0.0, 0.0, 0.0], "end": [0.0, 0.0, 3000.0], "name": "Pfosten"}),
        ),
        (
            &[],
            "walmdach alle 1 rad",
            json!({"elements": [1, 2, 3, 12, 14, 20, 21], "shape": "hip", "pitch": 1.0}),
        ),
        // Two corners or the middle.
        (
            &[],
            "treppenloch 1000;500 4m;1,5m",
            json!({"from": [1000.0, 500.0], "to": [4000.0, 1500.0], "kind": "stairs"}),
        ),
        // The number of steps says their rise as well, so the going comes next. A straight stair has no
        // turn to tell, only the side of its line.
        (
            &[],
            "treppe 0;0 0;4m 2700 900 15 270 gerade aufgesattelt rechts",
            json!({"start": [0.0, 0.0, 0.0], "to": [0.0, 4000.0, 0.0], "height": 2700.0,
                "width": 900.0, "steps": 15, "going": 270.0, "form": "straight",
                "strings": "cut", "side": "right"}),
        ),
        (
            &[],
            "U-Treppe 0;0 0;4m 2700 900 15 270 rechts 8 200",
            json!({"start": [0.0, 0.0, 0.0], "to": [0.0, 4000.0, 0.0], "height": 2700.0,
                "width": 900.0, "steps": 15, "going": 270.0, "form": "half_landing",
                "turn": "right", "first": 8, "gap": 200.0}),
        ),
        (
            &[],
            "gewendelte Treppe 0;0 0;4m 2700 900 15 270 rechts start",
            json!({"start": [0.0, 0.0, 0.0], "to": [0.0, 4000.0, 0.0], "height": 2700.0,
                "width": 900.0, "steps": 15, "going": 270.0, "form": "quarter_winding",
                "turn": "right", "at": "start"}),
        ),
        // What stands where a length has its turn is the point that the end goes to.
        (
            several,
            "länge anfang 0;0;50",
            json!({"end": "start", "to": [0.0, 0.0, 50.0]}),
        ),
        (several, "länge 0;0;50", json!({"to": [0.0, 0.0, 50.0]})),
        // An axis is a direction where no pointer says how far.
        (
            &[],
            "bolzen 0;0;0 -y Holzschraube",
            json!({"start": [0.0, 0.0, 0.0], "direction": [0.0, -1.0, 0.0], "kind": "screw"}),
        ),
    ] {
        let context = Context {
            selection,
            ..context()
        };
        let mut given = json_of(text, &context);
        given.as_object_mut().unwrap().remove("id");
        assert_eq!(given, expected, "{text}");
    }
}

/// Two walls, one of two parts, a roof, windows and a door, two of them with the same name and two whose names go
/// on behind that.
fn units() -> Vec<Unit> {
    let unit = |name: &str, [en, de]: [&str; 2], elements: &[u64]| Unit {
        name: name.into(),
        title: Message::new(en, de),
        elements: elements.to_vec(),
    };
    vec![
        unit("Giebel, Süd", ["Wall 1", "Wand 1"], &[1, 2, 3]),
        unit("Wand 1 / 2", ["Wall 1 / 2", "Wand 1 / 2"], &[3]),
        unit("Wand 2", ["Wall 2", "Wand 2"], &[12]),
        unit("Dach 1", ["Roof 1", "Dach 1"], &[]),
        unit("Fenster 1", ["Window 1", "Fenster 1"], &[14, 20]),
        unit("Küche", ["Window 2", "Fenster 2"], &[21]),
        unit("Küche", ["Door 3", "Tür 3"], &[20]),
        unit("Küche Süd", ["Window 4", "Fenster 4"], &[7]),
        unit("Küche Süd links", ["Window 5", "Fenster 5"], &[8]),
    ]
}

#[test]
fn a_wall_or_a_window_is_named_as_in_the_lists() {
    let units = units();
    let context = |selection| Context {
        units: &units,
        selection,
        ..context()
    };
    let one = |ids: Value| json!({"elements": ids});
    let copy =
        |ids: Value| json!({"elements": ids, "way": "distance", "along": "x", "distance": 500.0});
    let chosen: &[u64] = &[2];
    for (selection, text, expected) in [
        (chosen, "wählen Fenster 1", one(json!([14, 20]))),
        (&[], "select window 1", one(json!([14, 20]))),
        (&[], "wählen  fenster1 ", one(json!([14, 20]))),
        (&[], "wählen Tür 3", one(json!([20]))),
        // The longest name counts, and a name can have a comma.
        (&[], "wählen Wand 1 / 2", one(json!([3]))),
        (
            &[],
            "wählen Küche Süd mode=add",
            json!({"elements": [7], "mode": "add"}),
        ),
        (&[], "wählen Küche Süd links", one(json!([8]))),
        (&[], "wählen Giebel, Süd", one(json!([1, 2, 3]))),
        (&[], "wählen \"Giebel, Süd\"", one(json!([1, 2, 3]))),
        // Several, each element once.
        (
            &[],
            "wählen Wand 1, Wand 1 / 2, #12",
            one(json!([1, 2, 3, 12])),
        ),
        (
            &[],
            "wählen hölzer=Wand 2 mode=add",
            json!({"elements": [12], "mode": "add"}),
        ),
        (&[], "löschen Fenster 1", one(json!([14, 20]))),
        (
            &[],
            "lösen Wand 1 art=screw",
            json!({"elements": [1, 2, 3], "kind": "screw"}),
        ),
        (
            &[],
            "lösen Wand 1 holzschraube",
            json!({"elements": [1, 2, 3], "kind": "screw"}),
        ),
        (&[], "kopieren Wand 1 x 500", copy(json!([1, 2, 3]))),
        // What is named goes before what is chosen.
        (chosen, "kopieren Wand 2 x 500", copy(json!([12]))),
        // Where a name of an element is asked for it stays one.
        (
            chosen,
            "attribute Wand 2",
            json!({"name": "Wand", "group": "2"}),
        ),
        // Numbers are elements as before.
        (&[], "wählen 1, 2", one(json!([1, 2]))),
    ] {
        let mut given = json_of(text, &context(selection));
        given.as_object_mut().unwrap().remove("id");
        assert_eq!(given, expected, "{text}");
    }
    for (text, at, message) in [
        ("löschen Wand 9", "Wand 9", "„Wand 9“ gibt es nicht"),
        ("löschen Wand 1, 2", "2", "Schreib #2 für das Holz"),
        (
            "löschen Küche",
            "Küche",
            "So heißen mehrere: Fenster 2, Tür 3",
        ),
        ("löschen Dach 1", "Dach 1", "keine Hölzer"),
        ("löschen Wand 1, #99", "#99", "99"),
    ] {
        let error = line(&SPECS, text, &context(&[]))
            .err()
            .unwrap_or_else(|| panic!("{text:?} was accepted"));
        assert_eq!(&text[error.at.clone()], at, "{text:?}: {error:?}");
        assert!(error.message.de.contains(message), "{text:?}: {error:?}");
    }
}

/// Several ways to say one thing, and what the command gets of it.
#[test]
fn what_people_type_first_means_what_they_mean() {
    let roof = json!([[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [5.0, 4.0, 0.0]]);
    let pair = |id: &str| json!({"id": id, "elements": [2, 3]});
    for (texts, expected) in [
        (
            &[
                "zuschnitt 4000 5000 6000",
                "zuschnitt lager=\"4000 5000 6000\"",
            ][..],
            json!({"id": "list.cutting", "stock": "4000 5000 6000"}),
        ),
        (
            &["zuschnitt 5x8000 6000"],
            json!({"id": "list.cutting", "stock": "5x8000 6000"}),
        ),
        (
            &[
                "zuschnitt 5000 6000 sägeschnitt=5",
                "zuschnitt 5000 6000 kerf=5",
            ],
            json!({"id": "list.cutting", "stock": "5000 6000", "kerf": 5.0}),
        ),
        (
            &["zuschnitt 6000 sägeschnitt=4 5000 plan.csv"],
            json!({"id": "list.cutting", "stock": "6000 5000", "kerf": 4.0, "path": "plan.csv"}),
        ),
        (
            &["plattenzuschnitt 2500x1250 2800x1250"],
            json!({"id": "list.boards", "stock": "2500x1250 2800x1250"}),
        ),
        (
            &[
                r"zuschnitt C:\a\plan.csv 5000 6000",
                r"zuschnitt 5000 6000 C:\a\plan.csv",
            ],
            json!({"id": "list.cutting", "path": r"C:\a\plan.csv", "stock": "5000 6000"}),
        ),
        (
            &["stückliste datei.csv"],
            json!({"id": "list.export", "path": "datei.csv"}),
        ),
        (
            &["querschnitt #1 80x180 unten"],
            json!({"id": "modify.section", "elements": [1], "width": 80.0, "height": 180.0,
                "keep": "bottom"}),
        ),
        (&["zapfen #2,#3"], pair("joint.tenon")),
        (&["kopfband #2 #3", "kopfband #2,#3"], pair("joint.brace")),
        (
            &[
                "dachdaten dach=1 umriss=0;0;0 5;0;0 5;4;0",
                "dachdaten roof=1 outline=0;0;0 5;0;0 5;4;0",
            ],
            json!({"id": "roof.edit", "roof": 1, "outline": roof}),
        ),
    ] {
        for text in texts {
            assert_eq!(json_of(text, &context()), expected, "{text}");
        }
    }
}

/// The same name on both sides: what a line meant before the parameters got short names, it still means, or it is
/// refused with the names that are clear.
#[test]
fn a_short_name_takes_no_line_away_that_worked() {
    let units = units();
    let context = Context {
        units: &units,
        ..context()
    };
    for (text, name, expected) in [
        ("treppe geschoss=2800", "height", json!(2800.0)),
        // One number is the distance along the wall, two are a place in the model.
        ("öffnung öffnung=1 stelle=1811", "position", json!(1811.0)),
        ("öffnung stelle=1811;0", "at", json!([1811.0, 0.0])),
        ("elementstoß stelle=1811", "position", json!(1811.0)),
        ("treppe geschoss=EG", "storey", json!("EG")),
        ("dach giebel=500", "verge", json!(500.0)),
        ("dach giebel=1;3", "gables", json!("1;3")),
        ("dachwechsel öffnung=ja", "remove", json!(true)),
        ("dachwechsel öffnung=2", "opening", json!(2)),
        ("dachdaten dach=1", "roof", json!(1)),
        ("carport höhe=200", "ledger_height", json!(200.0)),
        ("carport höhe=2400", "height", json!(2400.0)),
        ("bolzen 0;0;0 y anzahl_der_reihen=2", "rows", json!(2)),
        ("detailmuster ort=0;0", "at", json!([0.0, 0.0])),
        ("implanwerte own/1 richtung=links", "side", json!("left")),
        (
            "implanwerte own/1 richtung=waagerecht",
            "along",
            json!("level"),
        ),
        // Timber 1 is in wall 1, and timber 12 in no wall of that number.
        ("carport wand=1", "wall", json!(1)),
        ("carport wand=12", "elements", json!([12])),
        ("carport wand=Wand 2", "elements", json!([12])),
    ] {
        assert_eq!(json_of(text, &context)[name], expected, "{text}");
    }
    for (text, names) in [
        (
            "dachdaten neigung=35",
            ["dachneigung=35", "knickneigung=35"],
        ),
        (
            "dachdaten dach=35",
            ["Ein Dach 35 gibt es nicht", "dachneigung=35"],
        ),
        ("carport wand=2", ["wand=Wand 2", "hölzer=2"]),
        ("detailmuster stelle=0;0", ["stelle", "ort=0;0"]),
        (
            "bolzen 0;0;0 y anzahl=2",
            ["anzahl_in_der_reihe=", "anzahl_der_reihen="],
        ),
        (
            "balkenlage hölzer=100",
            ["hölzer=#100", "füllholzbreite=100"],
        ),
        (
            "fensteraußen fensterbank=2",
            ["fensterbankdicke=2", "unter_rahmen=2"],
        ),
        (
            "fensterinnen fensterbank=25",
            ["fensterbankdicke=25", "seitenüberstand=25"],
        ),
    ] {
        let error = line(&SPECS, text, &context)
            .err()
            .unwrap_or_else(|| panic!("{text:?} was accepted"));
        let said = &error.message.de;
        assert!(
            names.iter().all(|name| said.contains(name)),
            "{text}: {said}"
        );
    }
}

#[test]
fn refused_lines_point_at_the_wrong_word() {
    for (text, at, message) in [
        ("", 0..0, ""),
        ("blaken 0;0;0", 0..6, "Vielleicht „balken“?"),
        ("rückgänig 1", 0..11, "Vielleicht „zurück“?"),
        ("dachbalken 1", 0..10, "Vielleicht „balken“?"),
        ("zapfn 1", 0..5, "Vielleicht „zapfen“"),
        // What the saw takes needs its name.
        ("zuschnitt 5000 6000 5", 20..21, "sägeschnitt=5"),
        ("zuschnitt 5000 trim=10 5", 23..24, "sägeschnitt=5"),
        ("zuschnitt 13.000 6.000", 10..16, "ohne Punkt: 13000"),
        ("xyzzy", 0..5, "„xyzzy“ gibt es nicht. Das Wort suchen"),
        ("  xyzzy 1", 2..7, "gibt es nicht."),
        ("balken 0;0;0 5000;", 18..18, "Ende: Der Y-Wert fehlt"),
        ("wand 0,0 8000,0", 5..8, "Anfangspunkt: Zwischen x, y und z"),
        ("balken 0;0;0 5000;0;0 80 zwei", 25..26, "Höhe: „z“"),
        (
            "balken 0;0;0 5000;0;0 80 200 _ a b 5 rot c",
            41..42,
            "So viele Angaben",
        ),
        ("balken 0;0;0 tiefe=3", 13..18, "Möglich sind: anfang, ende"),
        // Diameter, direction or depth?
        ("bohren d=16", 7..8, "richtung=, durchmesser= oder tiefe="),
        ("balken breite=3 breite=4", 16..22, "schon angegeben"),
        ("balken 0;0;0 name=\"Spar", 18..23, "Anführungszeichen"),
        ("löschen Balken", 9..15, "Hölzer: Hier gehören Hölzer hin"),
        (
            "kerve #1,#2,#3",
            6..14,
            "Sparren: Hier gehört genau ein Holz hin. Als Paar: kerve #1 #2. Für alle, die sich \
             berühren: kerve hölzer=#1,#2,#3",
        ),
        (
            "schieben 1 0;0;0 1;0;0 strecke=0;0;1",
            23..30,
            "passt nicht zu den anderen",
        ),
        ("schieben x 500 7", 15..16, "So viele Angaben"),
        (
            "schieben x 500 stop_short=50",
            15..25,
            "passt nicht zu den anderen",
        ),
        (
            "kopieren hoch 500",
            9..13,
            "Wie: Zur Wahl stehen: Distanz, Drehen, Punkt zu Punkt",
        ),
        (
            "strecken #1 breite 20 anfang",
            22..28,
            "Bleibt: Zur Wahl stehen",
        ),
        (
            "strecken #1 500 richtung=x",
            16..24,
            "passt nicht zu den anderen",
        ),
        (
            "drehen x 90 achsrichtung=y",
            12..24,
            "passt nicht zu den anderen",
        ),
        ("umriss 0;0;0 1;0;0 1;", 21..21, "Eckpunkte: Der Y-Wert"),
        ("speichern_unter x", 0..15, "gibt es nicht"),
        // Points for a command that works on timbers that are there: it says what it does and what makes one.
        (
            "sparren 0;0;0 5000;0;3000",
            8..13,
            "„sparren“ nimmt die Nummern vorhandener Hölzer",
        ),
        ("sparren 0;0;0 5000;0;3000", 8..13, "mit „balken“ an"),
        // What it is about comes first: only then are its values known.
        (
            "ändern dicke=50",
            8..13,
            "Möglich sind: verbindung, verbindungen, aktiv",
        ),
        (
            "ändern #7 50 60 70 2 längs rund 10 0 0 5",
            41..42,
            "So viele Angaben",
        ),
        ("ändern #7 breite=x", 18..19, "Zapfenbreite: „x“"),
    ] {
        let error = line(&SPECS, text, &context())
            .err()
            .unwrap_or_else(|| panic!("{text:?} was accepted"));
        assert_eq!(error.at, at, "{text:?}: {error:?}");
        assert!(error.message.de.contains(message), "{text:?}: {error:?}");
    }
}

/// The words of the manual and of the shop name a kind of material too, not only the labels of the choice.
#[test]
fn a_choice_is_found_by_its_other_words() {
    let known = context();
    for (text, key, value) in [
        ("materialzeile X kind=platte", "kind", "sheet"),
        ("materialzeile X kind=Dämmung", "kind", "insulation"),
        ("materialrow X kind=panel", "kind", "sheet"),
        ("materialzeile X grain=holz", "grain", "timber"),
        ("materialzeile X price=2 unit=Stück", "unit", "piece"),
    ] {
        let line = json_of(text, &known);
        assert_eq!(line[key], value, "{text}");
    }
}

/// A hyphen in a word may be left out or typed, and the minus of a number stays one.
#[test]
fn words_are_found_with_and_without_their_hyphens() {
    for (typed, command) in [
        ("u-wert", "list.u_value"),
        ("uwert", "list.u_value"),
        ("ltreppe", "stair.create"),
        ("l-treppe", "stair.create"),
    ] {
        let found = find(&SPECS, typed, Language::German).map(|spec| spec.id);
        assert_eq!(found, Some(command), "{typed}");
    }
    assert!(!matches_start("U-Wert", "u-2") && matches_start("U-Wert", "uw"));
}

/// `alle` means all elements, except where it is one of the choices of the command itself: `zeigen
/// alle` hid everything once.
/// `None`: refused at the number, because of the choice.
#[test]
fn a_number_goes_past_the_choices_that_it_is_none_of() {
    let all = context().elements;
    for (text, expected) in [
        (
            "dach alle 35",
            Some(json!({"elements": all, "pitch": 35_f64.to_radians()})),
        ),
        (
            "dach alle walm 35",
            Some(json!({"elements": all, "shape": "hip", "pitch": 35_f64.to_radians()})),
        ),
        (
            "versatz #3 #1 30",
            Some(json!({"guest": 3, "host": 1, "depth": 30.0})),
        ),
        ("nummern 100", Some(json!({"start": 100}))),
        (
            "verschrauben #1,#2 12",
            Some(json!({"elements": [1, 2], "diameter": 12.0})),
        ),
        // Past two choices with a direction between them.
        (
            "kopfband #1,#2 600 45 80 100 60",
            Some(json!({"elements": [1, 2], "leg": 600.0,
            "angle": 45_f64.to_radians(), "width": 80.0, "height": 100.0, "tenon": 60.0})),
        ),
        // `1` is yes for the lower plate, `2` can only be how many there are above.
        (
            "ständerwerk #1 625 60 160 _ _ 40 2",
            Some(json!({"elements": [1], "spacing": 625.0,
            "stud_width": 60.0, "stud_depth": 160.0, "plate_height": 40.0, "top_plates": 2})),
        ),
        (
            "ständerwerk #1 625 60 160 _ _ 40 1 2",
            Some(
                json!({"elements": [1], "spacing": 625.0, "stud_width": 60.0,
            "stud_depth": 160.0, "plate_height": 40.0, "bottom_plate": true, "top_plates": 2}),
            ),
        ),
        // Which end is told by what was clicked, or asked for.
        ("länge #3 500", Some(json!({"elements": [3], "by": 500.0}))),
        // The layers of a wall could be a number.
        ("wand 0;0;0 5000;0;0 2600 300", None),
    ] {
        match (line(&SPECS, text, &context()), expected) {
            (Ok(_), Some(expected)) => {
                let read = json_of(text, &context());
                let (all, read) = (expected.as_object().unwrap(), read.as_object().unwrap());
                let fits = |(name, value): (&String, &Value)| near(&read[name], value);
                assert!(all.iter().all(fits), "{text}: {read:?}");
                assert_eq!(read.len(), all.len() + 1, "{text}: {read:?}");
            }
            (Err(error), None) => {
                assert!(
                    error.message.de.contains("Zur Wahl stehen"),
                    "{text}: {error:?}"
                );
                assert_eq!(&text[error.at], text.rsplit(' ').next().unwrap());
            }
            (read, _) => panic!("{text}: {read:?}"),
        }
    }
}

#[test]
fn all_means_the_elements_unless_the_command_has_a_choice_for_it() {
    let mut by_choice = Vec::new();
    for spec in SPECS.iter() {
        let takes = |kind| spec.params.iter().any(|param| param.kind == kind);
        // Where a name comes first, `alle` is a name, and where a single timber or joint does, it is none.
        let is_named = spec.params.first().is_some_and(|param| {
            matches!(
                param.kind,
                ParamKind::Text | ParamKind::Element | ParamKind::Joint
            )
        });
        // Only at a house a carport takes the parts of its wall.
        let is_named = is_named || spec.id == "canopy.create";
        if !takes(ParamKind::Elements) || takes(ParamKind::Path) || is_named {
            continue;
        }
        for (word, all) in [(spec.word.de, "alle"), (spec.word.en, "all")] {
            let mut given = json_of(&format!("{word} {all}"), &context());
            given.as_object_mut().unwrap().remove("id");
            if given == json!({"mode": "all"}) {
                by_choice.push(spec.id);
            } else if spec.id == "sheathing.fasten" {
                assert_eq!(given, json!({"elements":"all"}));
            } else {
                let every = json!([1, 2, 3, 12, 14, 20, 21]);
                assert!(given.as_object().unwrap().values().eq([&every]), "{given}");
            }
        }
    }
    let twice = ["edit.select", "edit.select", "edit.show", "edit.show"];
    assert_eq!(by_choice, twice);
}

/// A small generator, so that the test needs no crate and always tries the same texts.
struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        usize::try_from(self.0 >> 33).unwrap() % below
    }
}

#[test]
fn hostile_input_never_panics() {
    const PIECES: [&str; 50] = [
        "0", "1", "9", ",", ".", ";", "@", "+", "-", "−", "*", "/", ":", "(", ")", " ", "\t", "mm",
        "cm", "m", "°", "rad", "x", "×", "#", "\"", "=", "_", "ä", "ß", "🪵", "\u{0}", "\u{301}",
        "balken", "schieben", "öffnen", "name", "höhe", "alle", "auswahl", "1e999", "NaN", "inf",
        "\u{200b}", "ändern", "#7", "y", "vorgabe", "Holz", "E1",
    ];
    let kinds = [
        ParamKind::Length,
        ParamKind::Angle,
        ParamKind::Count,
        ParamKind::CountFromZero,
        ParamKind::Counts,
        ParamKind::Number,
        ParamKind::Text,
        ParamKind::Flag,
        ENDS,
        RESPECTS,
        ParamKind::Point,
        ParamKind::Points,
        ParamKind::Direction,
        ParamKind::Element,
        ParamKind::Elements,
        ParamKind::Joint,
        ParamKind::Path,
    ];
    let mut random = Random(42);
    for round in 0..600 {
        let mut text = String::new();
        if round % 2 == 0 {
            let words = [
                "balken ",
                "schieben ",
                "zapfen ",
                "umriss ",
                "gleiche ",
                "ändern #7 ",
                "vorgabe zapfen ",
                "wanddaten ",
                "speichern ",
            ];
            text.push_str(words[round / 2 % words.len()]);
        }
        for _ in 0..random.next(14) {
            text.push_str(PIECES[random.next(PIECES.len())]);
        }
        let check = |error: frato_ui::input::InputError| {
            assert!(text.get(error.at.clone()).is_some(), "{text:?}: {error:?}");
        };
        if let Err(error) = line(&SPECS, &text, &context()) {
            check(error);
        }
        for kind in kinds {
            match value(kind, &text, &context()) {
                Ok(value) => assert!(!value.is_null(), "{text:?}"),
                Err(error) => check(error),
            }
        }
    }
    for text in [
        "(".repeat(100_000),
        "-".repeat(4_000),
        "1+".repeat(2_000),
        "balken ".repeat(500),
    ] {
        let _ = line(&SPECS, &text, &context());
        let _ = value(ParamKind::Length, &text, &context());
        let _ = value(ParamKind::Elements, &text, &context());
    }
}

/// The names that go by the value on purpose, so that lines of 0.6.0 stay what they were: `giebel=1` is an overhang and
/// `giebel=1;3` two sides. `a_short_name_takes_no_line_away_that_worked` says what comes of each.
const BY_VALUE: [(&str, &str); 4] = [
    ("roof.create", "gables"),
    ("roof.edit", "pitch"),
    ("floor.frame", "elements"),
    ("stair.create", "storey"),
];

/// Something to type for each kind of value, nothing for what no line can say.
fn samples(param: &ParamSpec) -> &'static [&'static str] {
    match param.kind {
        ParamKind::Length | ParamKind::Number | ParamKind::Amount => &["1811"],
        ParamKind::Angle => &["10"],
        ParamKind::Count | ParamKind::Counts | ParamKind::Joint | ParamKind::Keys => &["7"],
        ParamKind::CountFromZero => &["0"],
        ParamKind::Element => &["#1"],
        ParamKind::Elements => &["#1", "1"],
        ParamKind::Text => &["1", "Garten"],
        ParamKind::Flag => &["ja"],
        ParamKind::Choice([first, ..]) | ParamKind::Choices([first, ..]) => {
            std::slice::from_ref(&first.key)
        }
        ParamKind::Point | ParamKind::Points => &["1;2;3"],
        ParamKind::Direction => &["x"],
        ParamKind::Path => &["a.csv"],
        _ => &[],
    }
}

/// What the program calls a value, its key and its short name lead to this very value: `schicht=1` once went to "nicht
/// ihre Schicht" of another one.
#[test]
fn every_name_of_a_value_leads_to_it() {
    let known = context();
    let mut wrong = Vec::new();
    for spec in SPECS.iter() {
        for param in spec.params {
            let samples = samples(param);
            // A stock below 100 is refused with its reason.
            let samples = if (spec.id, param.name) == ("list.cutting", "stock") {
                &["6000"][..]
            } else {
                samples
            };
            let mut names = vec![
                param.name.to_owned(),
                typed_name(spec, param, Language::German),
                typed_name(spec, param, Language::English),
            ];
            names.extend(german_name(spec.id, param.name).map(str::to_owned));
            names.sort();
            names.dedup();
            for name in names {
                let by_value = BY_VALUE.contains(&(spec.id, param.name));
                if by_value && Some(name.as_str()) == german_name(spec.id, param.name) {
                    continue;
                }
                for sample in samples {
                    let text = format!("{} {name}={sample}", spec.word.de);
                    let read = line(std::slice::from_ref(spec), &text, &known);
                    let is_told = read.as_ref().is_ok_and(|line| {
                        let mut given = line.given.iter();
                        given.any(|given| line.slots[given.index].param.name == param.name)
                    });
                    if !is_told {
                        let why = read.err().map(|error| error.message.de);
                        wrong.push(format!("{text}: not {}, {why:?}", param.name));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A short name that ends or begins the label of another value led to that one in 0.6.0: `richtung=links` in "Richtung der
/// Bemaßung". Where the value fits only that one, it still does.
#[test]
fn a_value_that_fits_only_the_older_name_still_goes_there() {
    let known = context();
    let mut lost = Vec::new();
    for spec in SPECS.iter() {
        let labels = |param: &ParamSpec| {
            [param.name, param.label.de, param.label.en].map(|label| {
                let label = label.split_once(" (").map_or(label, |(name, _)| name);
                label.to_lowercase().replace(' ', "_")
            })
        };
        let read = |name: &str, sample: &str| {
            let text = format!("{} {name}={sample}", spec.word.de);
            let read = line(std::slice::from_ref(spec), &text, &known).ok()?;
            let given = read.given.last()?;
            Some(read.slots[given.index].param.name)
        };
        for param in spec.params {
            let Some(short) = german_name(spec.id, param.name) else {
                continue;
            };
            let like = |fits: &dyn Fn(&str) -> bool| -> Vec<&ParamSpec> {
                let params = spec.params.iter();
                let like = params.filter(|param| labels(param).iter().any(|name| fits(name)));
                like.collect()
            };
            let mut older = like(&|name| name.starts_with(short));
            if older.is_empty() {
                older = like(&|name| name.ends_with(short));
            }
            let [older] = older.as_slice() else {
                continue;
            };
            // Every word is a text, so a wrong value would vanish there. And `balkenlage hölzer=100` is refused with both
            // names, see above.
            let is_asked = (spec.id, param.name) == ("floor.frame", "elements");
            if is_asked || older.kind == ParamKind::Text {
                continue;
            }
            if older.name == param.name || labels(param).iter().any(|name| name == short) {
                continue;
            }
            for sample in samples(older) {
                let fits_only_older =
                    read(older.name, sample).is_some() && read(param.name, sample).is_none();
                if fits_only_older && read(short, sample) != Some(older.name) {
                    lost.push(format!(
                        "{} {short}={sample}: {}, not {}",
                        spec.id, older.name, param.name
                    ));
                }
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// Three numbers of timbers with semicolons are timbers where the turn is with these, as in the field of the window; a
/// point stays one where they are no timbers, or where the timbers are chosen already.
#[test]
fn numbers_of_timbers_are_timbers_where_timbers_are_asked_for() {
    let nobody = context();
    let chosen = Context {
        selection: &[1],
        ..context()
    };
    for text in ["fasen 12;14;20", "schieben 12;14;20"] {
        let read = json_of(text, &nobody);
        assert_eq!(read["elements"], json!([12, 14, 20]), "{text}");
    }
    for (text, context) in [
        ("schieben 12;14;99", &nobody),
        ("schieben 12;14;20", &chosen),
        // Here the place comes first.
        ("bolzen 12;14;20", &nobody),
    ] {
        assert_eq!(json_of(text, context).get("elements"), None, "{text}");
    }
}

/// All Rust files of the program itself.
fn sources(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            sources(&path, found);
        } else if name.ends_with(".rs") && name != "tests.rs" {
            found.push(path);
        }
    }
}

/// What is wrong with a line that a German text recommends: `elementschrauben screw_from=other`.
fn not_german(line: &str) -> Option<String> {
    let words = line.split_whitespace();
    let command = words
        .clone()
        .next()
        .and_then(|word| find(&SPECS, word, Language::German));
    let own = command.and_then(|own| SPECS.iter().find(|spec| spec.id == own.id));
    // The values of a joint are those of the command that made it.
    let own = own.filter(|own| own.id != "joint.edit");
    let specs: Vec<_> = own.map_or_else(|| SPECS.iter().collect(), |own| vec![own]);
    let own_params = |spec: &'static CommandSpec| spec.params.iter().map(move |own| (spec, own));
    let params: Vec<_> = specs.into_iter().flat_map(own_params).collect();
    for word in words {
        let word = word.trim_matches(|c: char| matches!(c, ';' | ','));
        let Some((name, value)) = word.split_once('=') else {
            continue;
        };
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let (typed, english): (Vec<_>, Vec<_>) = (
            params
                .iter()
                .filter(|(spec, param)| typed_name(spec, param, Language::German) == name)
                .collect(),
            params
                .iter()
                .filter(|(_, param)| param.name == name)
                .collect(),
        );
        if typed.is_empty() {
            let mut meant: Vec<String> = english
                .iter()
                .map(|(spec, param)| typed_name(spec, param, Language::German))
                .collect();
            meant.sort();
            meant.dedup();
            return Some(format!("{name} → {}", meant.join(" | ")));
        }
        // A value without a German name is typed by its key: `from_stair=ja`.
        let is_named = |(spec, param): &(&CommandSpec, &ParamSpec)| {
            let label = param.label.de.split(" (").next().unwrap_or_default();
            label.to_lowercase() == name || german_name(spec.id, param.name).is_some()
        };
        if !typed.iter().any(|own| is_named(own)) {
            return Some(format!("{name} has no German name"));
        }
        if value.is_empty() || !value.chars().all(|c| c.is_alphabetic() || c == '_') {
            continue;
        }
        let mut german = Vec::new();
        for (_, param) in &typed {
            match param.kind {
                ParamKind::Flag => german.extend(["ja", "nein"].map(str::to_owned)),
                ParamKind::Choice(choices) | ParamKind::Choices(choices) => {
                    german.extend(choices.iter().map(|own| own.label.de.to_lowercase()));
                    let more = choices.iter().flat_map(|own| own.also);
                    german.extend(more.map(|&own| own.to_owned()));
                }
                // A text or a number says the same in both languages.
                _ => return None,
            }
        }
        if !german
            .iter()
            .any(|label| label.starts_with(&value.to_lowercase()))
        {
            return Some(format!("{name}={value} → {}", german.join(" | ")));
        }
    }
    None
}

/// What is wrong with a line that an English text recommends: a value with a name that no command has, or that its own has not.
fn not_english(line: &str) -> Option<String> {
    let word = line.split_whitespace().next()?;
    let own = find(&SPECS, word, Language::English).filter(|own| own.id != "joint.edit");
    let specs = SPECS
        .iter()
        .filter(|spec| own.is_none_or(|own| own.id == spec.id));
    let specs: Vec<_> = specs.collect();
    let names = line
        .split_whitespace()
        .filter_map(|word| word.split_once('='));
    let mut names = names
        .map(|(name, _)| name)
        .filter(|name| !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_'));
    // The one is of the window, the other a value inside a joint.
    let known = |name: &&str| {
        if ["zoom", "tenon_length"].contains(name) {
            return true;
        }
        let mut params = specs.iter().flat_map(|spec| spec.params);
        params.any(|param| param.name == *name)
    };
    names
        .find(|name| !known(name))
        .map(|name| format!("no value is called {name} in English"))
}

/// Whoever types what a message recommends sees the words of the own language. The lines are taken from the sources: a
/// message that nobody made in a test counts as well. Those of `onward.rs` in the session take their names from the
/// commands.
#[test]
fn texts_recommend_lines_with_the_names_of_their_language() {
    let mut files = Vec::new();
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    for own in ["frato-session", "frato-ui", "fratocad"] {
        sources(&crates.join(own).join("src"), &mut files);
    }
    let (mut wrong, mut count) = (Vec::new(), 0);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        // The tests of a file stand at its end.
        let text = text.split("#[cfg(test)]").next().unwrap_or_default();
        for row in text
            .lines()
            .filter(|row| !row.trim_start().starts_with("//"))
        {
            let english = row.split('“').skip(1);
            let english = english.filter_map(|own| Some(own.split_once('”')?.0));
            let english = english.filter(|own| !own.contains('„'));
            for line in english.chain(row.split('`').skip(1).step_by(2)) {
                if line.contains('=') {
                    count += 1;
                    let file = file.file_name().unwrap_or_default().to_string_lossy();
                    wrong.extend(not_english(line).map(|why| format!("{file}: “{line}”: {why}")));
                }
            }
            for quoted in row.split('„').skip(1) {
                let line = quoted.split('“').next().unwrap_or_default();
                if line.contains('=') {
                    count += 1;
                    let why = not_german(&line.replace('\\', ""));
                    let file = file.file_name().unwrap_or_default().to_string_lossy();
                    wrong.extend(why.map(|why| format!("{file}: „{line}“: {why}")));
                }
            }
        }
    }
    assert!(count > 60, "only {count} lines were found");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A line behind a button has no quotes in the sources: `format!("umwehrungsdaten {number} um_treppe=ja")`. One that cannot
/// be read gets no button, and nobody is told.
#[test]
fn lines_behind_buttons_are_read_in_their_language() {
    let mut files = Vec::new();
    let own = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    sources(&own.with_file_name("frato-session").join("src"), &mut files);
    let (mut wrong, mut count) = (Vec::new(), [0, 0]);
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for quoted in text
            .split("format!(")
            .skip(1)
            .filter_map(|own| own.trim_start().strip_prefix('"')?.split('"').next())
        {
            // A sentence has a space in front or no value with a name.
            if quoted.starts_with(' ') || !quoted.contains('=') {
                continue;
            }
            let word = quoted.split_whitespace().next().unwrap_or_default();
            let is = |language| {
                let mut words = SPECS.iter().map(|spec| spec.word);
                words.any(|own| own.en != own.de && own.get(language) == word)
            };
            let (at, language) = if is(Language::English) {
                (0, Language::English)
            } else if is(Language::German) {
                (1, Language::German)
            } else {
                continue;
            };
            // A line of points, then the sizes behind it. All else are numbers.
            let typed = quoted
                .replacen(" {}", " 0;0;2700 3000;0;2700", 1)
                .replace("{}", " ");
            let numbered = typed
                .split('{')
                .enumerate()
                .map(|(index, own)| match index {
                    0 => own.to_owned(),
                    _ => format!("1{}", own.split_once('}').map_or("", |own| own.1)),
                });
            let typed: String = numbered.collect();
            let known = Context {
                language,
                joints: &[(1, "joint.tenon")],
                ..context()
            };
            count[at] += 1;
            let why = match language {
                Language::English => not_english(&typed),
                Language::German => not_german(&typed),
            };
            let why = why.or_else(|| Some(format!("{:?}", line(&SPECS, &typed, &known).err()?)));
            wrong.extend(why.map(|why| format!("{}: {quoted}: {why}", file.display())));
        }
    }
    assert!(count.iter().all(|&own| own >= 5), "found {count:?}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Several numbers are a list where the numbers of walls are asked. Elsewhere a comma is that of a length, `#` means
/// timbers, and one number is what it always was.
#[test]
fn numbers_with_commas_are_several_walls() {
    let known = context();
    for (text, name, expected) in [
        ("wanddaten 1,2,3 höhe=2700", "wall", json!([1, 2, 3])),
        ("wanddaten wand=1-4 höhe=2700", "wall", json!([1, 2, 3, 4])),
        ("wandauf wand=1;2", "wall", json!([1, 2])),
        ("wanddaten 1,5 höhe=2700", "wall", json!([1, 5])),
        ("wanddaten 3 höhe=2700", "wall", json!(3)),
        ("wanddaten 3 höhe=1,5", "height", json!(1.5)),
        ("wanddaten #12,#14 höhe=2700", "elements", json!([12, 14])),
        ("tür alle", "all_doors", json!(true)),
        (
            "dachdaten umriss=\"0;0 10500;0 10500;8000\"",
            "outline",
            json!([[0.0, 0.0, 0.0], [10500.0, 0.0, 0.0], [10500.0, 8000.0, 0.0]]),
        ),
    ] {
        assert_eq!(json_of(text, &known)[name], expected, "{text}");
    }
    for text in ["wanddaten 4-1 höhe=2700", "wanddaten wand=0,2 höhe=2700"] {
        assert!(line(&SPECS, text, &known).is_err(), "{text}");
    }
}

/// Names that 0.7.0 taught for a value that is called otherwise now.
#[test]
fn names_of_the_version_before_go_on_being_read() {
    let known = context();
    for (text, name, expected) in [
        ("planzeichnen front schichten=layers", "layers", "layers"),
        (
            "bauantrag einzeln.pdf beplankung=einzeln",
            "sheets",
            "single",
        ),
    ] {
        assert_eq!(json_of(text, &known)[name], expected, "{text}");
    }
    let mut count = 0;
    for spec in SPECS.iter() {
        for param in spec.params {
            let Some(former) = former_name(spec.id, param.name) else {
                continue;
            };
            count += 1;
            let mut others = spec.params.iter().filter(|own| own.name != param.name);
            let is_taken = others.any(|own| typed_name(spec, own, Language::German) == former);
            assert!(!is_taken, "{} {former}", spec.id);
        }
    }
    assert!(count >= 7, "{count}");
}

#[test]
fn the_line_leaves_the_quotes_inside_a_selection_filter_alone() {
    let filter = r"name='A;B,C=D';width='60,5'";
    for (text, mode) in [
        ("ersetzen", "replace"),
        ("dazu", "add"),
        ("nur davon", "narrow"),
        ("weg davon", "remove"),
    ] {
        let text = format!(r#"wählen nach="{filter}" wie="{text}""#);
        assert_eq!(
            json_of(&text, &context()),
            json!({"id":"edit.select","filter":filter,"mode":mode})
        );
    }
    assert_eq!(
        json_of(r#"select filter="width=60,5" mode=narrow"#, &context()),
        json!({"id":"edit.select","filter":"width=60,5","mode":"narrow"})
    );
}
