//! A timber that is drawn step by step: from where, how long, in which direction, how wide and how high.

use super::*;

#[derive(Debug, Clone, Copy)]
enum Do {
    Type(&'static str),
    /// The pointer lies there and has hold of this.
    Point([f64; 3], Hold),
    Click([f64; 3]),
    /// A click on the axis cross in the view.
    Axis(Axis),
}
use Do::{Click, Point, Type};

fn play(stage: &mut Stage, steps: &[Do]) {
    for step in steps {
        match *step {
            Type(keys) => {
                stage.write_at_once(keys);
            }
            Point(at, hold) => {
                stage.window().set_pointer(Some(DVec3::from_array(at)));
                stage.window().set_hold(hold);
                stage.run();
            }
            Click(at) => {
                assert!(stage.pick(Pick::Point(DVec3::from_array(at))), "{steps:?}");
            }
            Do::Axis(axis) => assert!(stage.pick(Pick::Axis(axis)), "{steps:?}"),
        }
    }
}

/// Every drawing is empty, so the first Enter takes 0;0;0.
#[test]
fn a_timber_asks_for_its_length_and_its_direction() {
    const BEAM: &str = "beam.create";
    // What lies in the open, and leads nowhere.
    const ASKEW: Do = Point([500.0, 300.0, 200.0], Hold::Nothing);
    let cases: &[(&[Do], &str, [f64; 3], serde_json::Value)] = &[
        // Enter takes 0;0;0, the direction of a post and, in the end, that nothing else is changed: 0.06 x 0.16 x 2.4 = 0.02304 cubic metres.
        (
            &[Type("stiel\n\n2400\n\n60\n160\n\n")],
            BEAM,
            [0.0, 0.0, 2400.0],
            json!({"width": 60.0, "height": 160.0}),
        ),
        // The pointer in the open says nothing about a number.
        (
            &[Type("balken\n\n"), ASKEW, Type("3000\ny\n\n")],
            BEAM,
            [0.0, 3000.0, 0.0],
            json!({}),
        ),
        (
            &[Type("balken\n\n-3000\nx\n\n")],
            BEAM,
            [-3000.0, 0.0, 0.0],
            json!({}),
        ),
        (
            &[Type("balken\n\n3000\n-\n\n")],
            BEAM,
            [-3000.0, 0.0, 0.0],
            json!({}),
        ),
        // The way is known: held to an axis by its letter, or caught at a point. 3-4-5: 2500 of 5000 is the half.
        (
            &[Type("balken\n\nz2400\n\n")],
            BEAM,
            [0.0, 0.0, 2400.0],
            json!({}),
        ),
        (
            &[
                Type("balken\n\n"),
                Point([3000.0, 4000.0, 0.0], Hold::Point),
                Type("2500\n\n"),
            ],
            BEAM,
            [1500.0, 2000.0, 0.0],
            json!({}),
        ),
        // A click on the axis cross says it as well, and one into the open does not.
        (
            &[
                Type("balken\n\n2400"),
                Click([500.0, 300.0, 0.0]),
                Click([500.0, 300.0, 0.0]),
                Do::Axis(Axis::Z),
                Type("\n"),
            ],
            BEAM,
            [0.0, 0.0, 2400.0],
            json!({}),
        ),
        // A post is as wide as the click is away along +X, and as high as along +Y.
        (
            &[
                Type("stiel\n\n2400\n\n"),
                Click([60.2, 900.0, 300.0]),
                Click([-40.0, 160.0, 0.0]),
                Type("\n"),
            ],
            BEAM,
            [0.0, 0.0, 2400.0],
            json!({"width": 60.0, "height": 160.0}),
        ),
        // Along +X the width goes to +Y, and the height up.
        (
            &[
                Type("balken\n\n3000\n\n"),
                Click([700.0, 120.0, 0.0]),
                Click([700.0, 0.0, 240.0]),
                Type("\n"),
            ],
            BEAM,
            [3000.0, 0.0, 0.0],
            json!({"width": 120.0, "height": 240.0}),
        ),
        // Up to 0;4000;3000 it leans 3-4-5: the width goes along -X, and the height along 0;-0.6;0.8, so 240 are 144 back and
        // 192 up.
        (
            &[
                Type("balken\n\n0;4000;3000\n"),
                Click([-120.0, 0.0, 0.0]),
                Click([0.0, -144.0, 192.0]),
                Type("\n"),
            ],
            BEAM,
            [0.0, 4000.0, 3000.0],
            json!({"width": 120.0, "height": 240.0}),
        ),
        // The same slope by its angle, 36.8699 degrees, along the level line.
        (
            &[
                Type("balken neigung=36,8699\n\ny4000\n"),
                Click([-120.0, 0.0, 0.0]),
                Click([0.0, -144.0, 192.0]),
                Type("\n"),
            ],
            BEAM,
            [0.0, 4000.0, 0.0],
            json!({"width": 120.0, "height": 240.0}),
        ),
        // Turned with its top to +X, a timber along +Y has its width upwards and its height along +X.
        (
            &[
                Type("balken oben=x\n\ny4000\n"),
                Click([0.0, 0.0, 120.0]),
                Click([240.0, 0.0, 0.0]),
                Type("\n"),
            ],
            BEAM,
            [0.0, 4000.0, 0.0],
            json!({"width": 120.0, "height": 240.0}),
        ),
        // A number that is typed goes before the place of the click.
        (
            &[
                Type("balken\n\n3000\n\n60"),
                Click([700.0, 120.0, 0.0]),
                Type("160"),
                Click([700.0, 0.0, 240.0]),
                Type("\n"),
            ],
            BEAM,
            [3000.0, 0.0, 0.0],
            json!({"width": 60.0, "height": 160.0}),
        ),
        (
            &[Type("rundholz\n\n2400\nz\n160\n\n")],
            "beam.round",
            [0.0, 0.0, 2400.0],
            json!({"diameter": 160.0}),
        ),
        (
            &[Type("stahlträger\n\n4000\n\nHEB 160\n\n")],
            "beam.steel",
            [4000.0, 0.0, 0.0],
            json!({"profile": "HEB 160"}),
        ),
    ];
    for (steps, id, end, section) in cases {
        let mut stage = Stage::new(Host::drawn());
        play(&mut stage, steps);
        let (drawn, params) = stage.last();
        assert_eq!(drawn, *id, "{steps:?} asks {}", stage.question());
        assert_eq!(params["start"], json!([0.0, 0.0, 0.0]), "{steps:?}");
        assert_eq!(params["end"], json!(end), "{steps:?}");
        for (name, value) in section.as_object().unwrap() {
            assert_eq!(&params[name], value, "{steps:?} {name}");
        }
        // Run again, the line means the same timber.
        stage.write("rückgängig\n");
        stage.press(Key::ArrowUp);
        stage.press(Key::ArrowUp);
        stage.write("\n");
        assert_eq!(stage.last(), (*id, params), "{steps:?}");
    }
}

/// In the German window `2.400` is not taken in silence for 2,4 where a length is asked for: both readings are said and the
/// question stays. The English one, whole lines and coordinates keep the point.
#[test]
fn a_point_between_thousands_is_asked_back() {
    // The steps, the text that stays with its question, and both readings.
    let asked = [
        ("balken\n\n2.400\n", "Ende oder Länge", "2400 oder 2,4?"),
        ("balken\n\nx2.400\n", "Ende oder Länge", "2400 oder 2,4?"),
        ("balken\n\n3000\n\n1.200x80\n", "Breite", "1200 oder 1,2?"),
        ("balken\n\n1.234.567\n", "Ende oder Länge", "1234567?"),
        ("schieben 1\nx\n1.500\n", "Abstand", "1500 oder 1,5?"),
    ];
    for (keys, question, readings) in asked {
        let is_new = keys.starts_with("balken");
        let mut stage = Stage::new(if is_new { Host::drawn() } else { Host::truss() });
        stage.write(keys);
        assert!(
            stage.question().starts_with(question),
            "{keys} {}",
            stage.question()
        );
        assert!(stage.shows(readings), "{keys}");
        assert!(stage.commands().is_empty(), "{keys}");
    }
    // A click for the direction does not get round the question.
    for keys in [
        "balken\n\nx5.000",
        "wand 0;0\n5.000",
        "schieben 1\nx\n5.000",
    ] {
        let is_new = !keys.starts_with("schieben");
        let mut stage = Stage::new(if is_new { Host::drawn() } else { Host::truss() });
        stage.write(keys);
        let question = stage.question();
        stage.pick(Pick::Point(DVec3::new(5.0, 0.0, 0.0)));
        assert!(stage.shows("5000 oder 5?"), "{keys}");
        assert_eq!(stage.question(), question, "{keys}");
        assert!(stage.commands().is_empty(), "{keys}");
    }
    // 0.500 is no thousand, and a metre has its millimetres behind the point.
    let taken = [
        ("balken\n\n0;0;2.400\n\n", 2.4),
        ("balken\n\nz2.400 m\n\n", 2400.0),
        ("balken\n\nz0.500\n\n", 0.5),
        ("balken 0;0;0 0;0;2.400 60 160\n", 2.4),
    ];
    for (keys, height) in taken {
        let mut stage = Stage::new(Host::drawn());
        stage.write(keys);
        assert_eq!(stage.last().1["end"], json!([0.0, 0.0, height]), "{keys}");
    }
    let settings = Settings {
        language: Language::English,
        ..Settings::default()
    };
    let mut stage = Stage::with(Host::drawn(), settings, [1280.0, 800.0], 1.0);
    stage.write("beam\n\nz2.400\n\n");
    assert_eq!(stage.last().1["end"], json!([0.0, 0.0, 2.4]));
}

/// A steel beam offers the profiles that go by their size, and one that is not in the list is typed as before.
#[test]
fn a_steel_beam_offers_its_profiles() {
    let mut stage = Stage::new(Host::drawn());
    stage.write("stahlträger\n\nx4000\n");
    assert!(stage.shows("IPE 80"));
    stage.write("b16");
    assert!(!stage.shows("HEA 160"));
    stage.click("HEB 160").write("\r");
    assert_eq!(stage.last().1["profile"], json!("HEB 160"));
    stage.write("stahlträger\n0;0;0\nx4000\nRHS 120x80x5\n\r");
    assert_eq!(stage.last().1["profile"], json!("RHS 120x80x5"));
}

/// The question, the pale timber and what is said on the way, and the way back.
#[test]
fn a_length_waits_for_its_direction() {
    let mut stage = Stage::new(Host::drawn());
    let end = |stage: &mut Stage| {
        let (_, params, asked) = stage.window().ahead().unwrap();
        assert_ne!(asked, Some("end"), "the pointer would take its place");
        params["end"].clone()
    };
    stage.write("balken\n\n2400");
    assert_eq!(stage.question(), "Ende oder Länge");
    assert!(stage.shows("2400, dann die Richtung"));
    assert_eq!(end(&mut stage), json!([2400.0, 0.0, 0.0]));
    stage.write("\n");
    assert_eq!(stage.question(), "Richtung");
    assert!(stage.shows("2400 nach X"));
    stage.press(Key::ArrowDown).press(Key::ArrowDown);
    assert!(stage.shows("2400 nach Z"));
    assert_eq!(end(&mut stage), json!([0.0, 0.0, 2400.0]));
    // A letter takes the place of another one.
    stage.write("xy");
    assert_eq!(stage.line(), "y");
    assert_eq!(end(&mut stage), json!([0.0, 2400.0, 0.0]));
    // Nothing is taken that is no direction, also not by Ctrl+Enter.
    stage.press(Key::Escape).write("abc\r");
    assert_eq!(stage.question(), "Richtung");
    stage.press(Key::Escape).press(Key::Escape);
    let back = (stage.question(), stage.line());
    assert_eq!(back, ("Ende oder Länge".into(), "2400".into()));
    stage.write("0\n");
    assert!(stage.shows("Ein Holz braucht eine Länge"));
    stage.press(Key::Escape);
    stage.write("1800\n").click("Z");
    assert_eq!(stage.question(), "Breite");
    let bar = stage.bar();
    let hint = bar.accesskit_node().placeholder().map(str::to_owned);
    assert!(hint.unwrap_or_default().starts_with("80 · Enter zeichnet"));

    // The origin is offered again, since nobody clicked another point.
    stage.write("\r");
    stage.write("balken\n\n");
    assert_eq!(stage.question(), "Ende oder Länge");
}

/// A click or a number that gives no width or height is refused where it is asked for, with the way out.
#[test]
fn a_width_on_the_wrong_side_names_the_way_out() {
    const OTHER_END: &str =
        "nicht andersherum. Fang an einer anderen Ecke an oder zeichne vom anderen Ende her";
    // Along +X the width goes to +Y, and for a post to +X.
    let cases: &[(&[Do], &str, &str, &str)] = &[
        (
            &[Type("stiel\n\n2400\n\n"), Click([-60.0, 0.0, 0.0])],
            "Breite",
            "nach X",
            OTHER_END,
        ),
        (
            &[Type("balken\n\n3000\n\n-80\n")],
            "Breite",
            "nach Y",
            OTHER_END,
        ),
        // Askew in plan there is no axis to name.
        (
            &[Type("balken\n\n3000;4000;0\n-80\n")],
            "Breite",
            "nach links",
            OTHER_END,
        ),
        // Drawn from the other end the height goes to the same side as before.
        (
            &[Type("balken\n\n3000\n\n80x-160\n")],
            "Breite",
            "Höhe geht vom Anfang aus nach Z",
            "nicht andersherum. Fang an einer anderen Ecke an",
        ),
        (
            &[Type("stiel\n\n2400\n\n"), Click([0.0, 90.0, 500.0])],
            "Breite",
            "nach X",
            "nicht davon entfernt. Klick weiter außen oder tippe eine Zahl",
        ),
        // From above nobody can see how high it is.
        (
            &[
                Type("balken\n\n3000\n\n80\n"),
                Point([0.0, 0.0, 0.0], Hold::Blind),
                Click([0.0, 0.0, 0.0]),
            ],
            "Höhe",
            "Die Ansicht schaut genau in diese Richtung",
            "Dreh die Ansicht oder tippe eine Zahl",
        ),
    ];
    for (steps, question, side, way_out) in cases {
        let mut stage = Stage::new(Host::drawn());
        play(&mut stage, steps);
        assert_eq!(stage.question(), *question, "{steps:?}");
        let said = stage.told(side);
        assert!(said.ends_with(way_out), "{said}");
        assert!(stage.commands().is_empty(), "{steps:?}");
    }
}

/// The field says when the pointer has 0;0;0, and that a round timber starts beside its axis.
#[test]
fn the_field_names_the_point_that_a_click_takes() {
    let mut stage = Stage::new(Host::drawn());
    let field = |stage: &Stage| {
        let hint = stage
            .bar()
            .accesskit_node()
            .placeholder()
            .map(str::to_owned);
        hint.unwrap_or_default()
    };
    stage.write("rundholz\n");
    let corner = "Ecke des Quadrats darum, nicht die Achse; ";
    assert_eq!(
        field(&stage),
        format!("{corner}0;0;0 mit Enter, oder Punkt anklicken")
    );
    play(&mut stage, &[Point([0.0, 0.0, 0.0], Hold::Origin)]);
    assert_eq!(
        field(&stage),
        format!("{corner}Nullpunkt 0;0;0, ein Klick nimmt ihn")
    );
    // From there on it leads nowhere.
    stage.write("\n");
    assert_eq!(field(&stage), "Länge tippen oder Punkt anklicken");
}
