//! Commands that start at the active point.

use super::*;

#[test]
fn a_move_starts_at_the_active_point_and_the_next_one_is_held_to_an_axis() {
    let point = |x, y, z| Some(DVec3::new(x, y, z));
    let mut stage = Stage::new(Host::truss());
    stage.host().select(&[1]);
    // It arrives while the command is asking already.
    stage.write("schieben\npunkt\n");
    stage.window().set_active_point(point(100.0, 0.0, 0.0));
    stage.write("\n");
    assert_eq!(stage.question(), "Nach Punkt");
    let typed = |stage: &mut Stage, keys: &str| {
        stage.write(keys);
        let running = stage.window().running().unwrap();
        assert_eq!(running.reference, point(100.0, 0.0, 0.0));
        (running.lock, running.distance, running.target)
    };
    assert_eq!(typed(&mut stage, "500\n"), (None, Some(500.0), None));
    assert!(stage.shows("mit der Maus"), "nobody knows where to");
    stage.press(Key::Escape);
    stage.window().set_pointer(point(400.0, 50.0, 30.0));
    for (keys, expected) in [
        ("x", (Some(Axis::X), None, point(400.0, 0.0, 0.0))),
        // Another letter takes its place, the same one releases it.
        ("y", (Some(Axis::Y), None, point(100.0, 50.0, 0.0))),
        ("y", (None, None, None)),
        ("z", (Some(Axis::Z), None, point(100.0, 0.0, 30.0))),
        (
            "-20",
            (Some(Axis::Z), Some(-20.0), point(100.0, 0.0, -20.0)),
        ),
    ] {
        assert_eq!(typed(&mut stage, keys), expected, "{keys}");
    }
    stage.press(Key::Escape).write("x\n");
    let expected = json!({"way": "points", "from": [100.0, 0.0, 0.0], "to": [400.0, 0.0, 0.0]});
    assert_eq!(stage.last(), ("modify.move", expected));
    // Run again, the line means the same points, wherever the pointer is.
    stage.press(Key::ArrowUp);
    assert_eq!(stage.line(), "schieben 100;0;0 400;0;0");
    stage.press(Key::Escape);

    // What is clicked was held to the axis by the viewport.
    stage.write("schieben\n");
    assert!(stage.pick(Pick::Point(DVec3::X)));
    // A click on the axis cross holds the point to the axis, as the letter does.
    assert!(stage.pick(Pick::Axis(Axis::X)));
    assert_eq!(stage.line(), "x");
    assert!(stage.pick(Pick::Point(DVec3::new(7.0, 8.0, 9.0))));
    let expected = json!({"way": "points", "from": [1.0, 0.0, 0.0], "to": [7.0, 8.0, 9.0]});
    assert_eq!(stage.last(), ("modify.move", expected));
}

/// The work plane leans by 3 in 4 along X, so its normal is (0.6, 0, 0.8).
#[test]
fn a_point_is_held_to_the_line_square_to_the_work_plane() {
    let mut stage = Stage::new(Host::truss());
    stage.window().set_square(Some(DVec3::new(0.6, 0.0, 0.8)));
    stage.write("balken\n0;0;0\nn");
    let running = stage.window().running().unwrap();
    assert_eq!(running.lock, Some(Axis::Square));
    stage.write("1000");
    let target = stage.window().running().unwrap().target.unwrap();
    assert!(target.distance(DVec3::new(600.0, 0.0, 800.0)) < 1e-9);
    stage.write("\n");
    stage.press_with(Modifiers::CTRL, Key::Enter);
    let end = stage.last().1["end"].clone();
    assert_eq!(end, json!([600.0, 0.0, 800.0]));

    // Run again, the line means the same point in another work plane.
    stage.window().set_square(None);
    stage.press(Key::ArrowUp);
    assert!(
        stage.line().starts_with("balken 0;0;0 600;0;800"),
        "{}",
        stage.line()
    );
}

/// The corner (3000, 60, 200) of the tie beam is the usual answer where a command starts, but only while it lies on
/// what the command works on, and never in a line that says everything.
#[test]
fn enter_takes_the_active_point_where_a_command_starts() {
    let corner = json!([3000.0, 60.0, 200.0]);
    let at_corner = |chosen: u64| {
        let mut stage = Stage::new(Host::truss());
        stage.host().select(&[chosen]);
        stage.run();
        let point = Some(DVec3::new(3000.0, 60.0, 200.0));
        stage.window().set_active_point(point);
        stage
    };
    for (asks, rest, id, name) in [
        ("schieben\npunkt\n", "0;0;0\n", "modify.move", "from"),
        ("kopieren\npunkt\n", "0;0;0\n\r", "modify.copy", "from"),
        ("verteilen\n\n", "0;0;0\n4\n\r", "modify.divide", "from"),
        // With 90° offered Ctrl+Enter would turn once more.
        ("drehen\n\n", "90\n", "modify.rotate", "centre"),
        ("spiegeln\n\n", "x\n\r", "modify.mirror", "point"),
        ("auftrennen\n", "x\n\r", "modify.split", "point"),
        ("kappen\n", "x\n0;0;0\n\r", "joint.plane_cut", "point"),
        ("bohren\n", "z\n\r", "joint.drill", "start"),
    ] {
        let mut stage = at_corner(1);
        stage.write(asks).write("\n").write(rest);
        let (last, params) = stage.last();
        assert_eq!((last, &params[name]), (id, &corner), "{asks}");

        // The post is chosen, and the point is at the tie beam: a turn has its own usual middle, the others have none.
        let mut stage = at_corner(4);
        stage.write(asks);
        assert_eq!(asked(&mut stage), Some(name), "{asks}");
        stage.write("\n");
        let is_open = asked(&mut stage) == Some(name);
        assert_eq!(is_open, id != "modify.rotate", "{asks}");
        assert!(!stage.shows("3000;60;200"), "{asks}");
    }
    // A cut is made at the end where it lies, or at the one that is clicked.
    for (click, end) in [(None, "end"), (Some(-3000.0), "start")] {
        let mut stage = at_corner(1);
        stage.write("schnitt\n\n");
        match click {
            None => {
                stage.write("\n");
            }
            Some(x) => assert!(stage.pick(Pick::Point(DVec3::new(x, 60.0, 200.0)))),
        }
        stage.write("45\n\r");
        let expected = json!({"element": 1, "end": end, "tilt": FRAC_PI_4, "turn": 0.0});
        assert_eq!(stage.last(), ("joint.end_cut", expected));
    }
    // Along a direction it goes from the active point to the one that is given, else that one is the first.
    for (chosen, next) in [(1, "count"), (4, "to")] {
        let mut stage = at_corner(chosen);
        stage.write("kopieren\nx\n500;0;0\n");
        assert_eq!(asked(&mut stage), Some(next));
    }

    let mut stage = at_corner(1);
    stage.write("drehen\n\n");
    let hint = stage
        .bar()
        .accesskit_node()
        .placeholder()
        .map(str::to_owned);
    assert!(
        !hint.unwrap().contains("Mitte"),
        "the strip says that it is the point"
    );
    stage.press(Key::Escape).press(Key::Escape);
    // With a direction a distance is asked, and no point answers that.
    stage.write("spiegeln\nx\n\n");
    assert_eq!(asked(&mut stage), Some("distance"));
    stage.press(Key::Escape).press(Key::Escape);
    stage.write("drehen winkel=90\n");
    assert_eq!(stage.last(), ("modify.rotate", json!({"angle": FRAC_PI_2})));
}

fn asked(stage: &mut Stage) -> Option<&'static str> {
    stage.window().running()?.asked
}

/// Two beams of 2000 side by side, 1500 apart. The first one is moved with its corner to that of the second.
#[test]
fn a_command_starts_at_no_corner_of_another_part() {
    let mut host = Host::default();
    for y in [0, 1500] {
        let beam = json!({"start": [0, y, 0], "end": [2000, y, 0], "width": 100, "height": 200});
        host.run("beam.create", &beam);
    }
    let mut stage = Stage::new(host);
    let corners = [0.0, 1500.0].map(|y| DVec3::new(2000.0, y, 200.0));
    stage.host().select(&[1]);
    stage.window().set_active_point(Some(corners[0]));
    stage.write("schieben\npunkt\n\n2000;1500;200\n");
    // The last click is marked. The corner lies there now, and is back at its place when the move is undone.
    stage.window().set_active_point(Some(corners[1]));
    for (undo, next) in [("", "to"), ("rückgängig\n", "to")] {
        stage.write(undo);
        stage.host().select(&[1]);
        stage.write("schieben\npunkt\n\n");
        assert_eq!(asked(&mut stage), Some(next), "{undo:?}");
        stage.press(Key::Escape).press(Key::Escape);
        stage.press(Key::Escape).press(Key::Escape);
    }

    // The second one is chosen inside of the command, and its corner is the one that was clicked.
    stage.host().select(&[]);
    stage.window().set_active_point(Some(corners[0]));
    stage.write("schieben\n");
    assert!(stage.pick(Pick::Element(2)));
    stage.window().set_active_point(Some(corners[1]));
    stage.write("\npunkt\n\n0;0;0\n");
    let expected = json!({"elements": [2], "way": "points", "from": corners[1].to_array(),
        "to": [0.0, 0.0, 0.0]});
    assert_eq!(stage.last(), ("modify.move", expected));
}

/// Where `schieben` starts with this part chosen, if an empty Enter tells it.
fn start_of_move(stage: &mut Stage, part: u64) -> Option<Vec<f64>> {
    stage.host().select(&[part]);
    stage.write_at_once("schieben\npunkt\n\n");
    let running = stage.window().running();
    let from = running.and_then(|run| run.params.get("from").cloned());
    let next = if from.is_some() { "to" } else { "from" };
    assert_eq!(asked(stage), Some(next));
    for _ in 0..4 {
        stage.press(Key::Escape);
    }
    serde_json::from_value(from?).ok()
}

/// Two beams of 2000, 100 wide and 200 high, side by side with 1500 between their starts. The corner (2000, 0, 200) of the
/// first one is the active point; where its end goes, or that of the first copy, the next command starts. Undone, it is
/// back where the command started, and done again it goes along again.
#[test]
fn the_active_point_goes_along_with_its_part() {
    let corner = [2000.0, 0.0, 200.0];
    let two_beams = || {
        let mut host = Host::default();
        for y in [0, 1500] {
            let beam =
                json!({"start": [0, y, 0], "end": [2000, y, 0], "width": 100, "height": 200});
            host.run("beam.create", &beam);
        }
        host
    };
    for (line, part, from, expected) in [
        ("schieben x 500", 1, corner, [2500.0, 0.0, 200.0]),
        ("schieben @100;200;300", 1, corner, [2100.0, 200.0, 500.0]),
        ("schieben 0;0;0 0;0;1000", 1, [0.0; 3], [0.0, 0.0, 1000.0]),
        // Without heights it is the corner of before that goes 600 along x.
        ("schieben 2000;0 2600;0", 1, corner, [2600.0, 0.0, 200.0]),
        ("kopieren b 600 3", 3, corner, [2000.0, 600.0, 200.0]),
        // A quarter turn about the start: x goes to y.
        ("drehen z 0;0;0 90", 1, corner, [0.0, 2000.0, 200.0]),
        (
            "kopieren drehen z 0;0;0 90 2",
            3,
            corner,
            [0.0, 2000.0, 200.0],
        ),
        // The original keeps it, and without one it goes to the image: the plane is at 300.
        ("spiegeln b 400", 1, corner, corner),
        ("spiegeln b 400 n", 1, corner, [2000.0, 600.0, 200.0]),
        ("spiegeln x 2500;0;0 n", 1, corner, [3000.0, 0.0, 200.0]),
        // The end that was clicked goes, and the section grows on both sides of the axis.
        ("länge 500", 1, corner, [2500.0, 0.0, 200.0]),
        ("strecken l -250", 1, corner, [1750.0, 0.0, 200.0]),
        ("strecken h 40", 1, corner, [2000.0, 0.0, 220.0]),
        // The end belongs to the new piece.
        ("auftrennen 1000;0;0 x", 3, corner, corner),
        // It lies on the first one, which stays.
        ("schieben #2 x 500", 1, corner, corner),
        // The second one is joined to it, and there are two copies of the first number.
        (
            "koppeln #1-2\nkopieren #1 drehen z 0;0;0 90",
            3,
            corner,
            [0.0, 2000.0, 200.0],
        ),
    ] {
        let mut stage = Stage::new(two_beams());
        stage.host().select(&[1]);
        stage.run();
        stage.window().set_active_point(Some(corner.into()));
        for (typed, part, expected) in [
            (line, part, expected),
            ("rückgängig", 1, from),
            ("wieder", part, expected),
        ] {
            stage.write_at_once(&format!("{typed}\n"));
            let start = start_of_move(&mut stage, part).unwrap_or_default();
            let mut ends = start.iter().zip(expected);
            let is_there = start.len() == 3 && ends.all(|(own, at)| (own - at).abs() < 1e-6);
            assert!(is_there, "{line}, {typed}: {start:?}");
        }
    }

    // Another place of the beam was clicked since, and that goes back with it.
    let mut stage = Stage::new(two_beams());
    stage.host().select(&[1]);
    stage.write("schieben x 500\n");
    let clicked = DVec3::new(1000.0, 0.0, 200.0);
    stage.window().set_active_point(Some(clicked));
    stage.write("rückgängig\n");
    assert_eq!(start_of_move(&mut stage, 1), Some(vec![500.0, 0.0, 200.0]));
}

/// Joists from x = 0 to 3000, the third one drawn the other way round. The strip names the end that was clicked, and a
/// click on it leads to the other one.
#[test]
fn the_strip_names_the_end_that_was_clicked() {
    let mut host = Host::default();
    for (y, [from, to]) in [(0, [0, 3000]), (600, [0, 3000]), (1200, [3000, 0])] {
        let joist = json!({"start": [from, y, 0], "end": [to, y, 0], "width": 80, "height": 200});
        host.run("beam.create", &joist);
    }
    let mut stage = Stage::new(host);
    let near = [10.0, 0.0, 0.0];
    let asks = "Ende (das Holz nahe daran anklicken)";
    for (selection, end, keys, expected) in [
        (
            &[1, 2][..],
            "Ende Anfang",
            "",
            json!({"by": 100.0, "near": near}),
        ),
        (
            &[1, 2, 3],
            "Ende je das nächste",
            "",
            json!({"by": 100.0, "near": near}),
        ),
        // Enter leaves it as it is.
        (
            &[1, 2],
            "Ende Anfang",
            "[]\n",
            json!({"by": 100.0, "near": near}),
        ),
        (
            &[1, 2],
            "Ende Anfang",
            "[]ende\n",
            json!({"by": 100.0, "end": "end"}),
        ),
        // The end is taken at the next question as well.
        (
            &[1, 2],
            "Ende Anfang",
            "ende\n",
            json!({"by": 100.0, "end": "end"}),
        ),
        (
            &[3],
            "Ende Ende",
            "anfang\n",
            json!({"by": 100.0, "end": "start"}),
        ),
    ] {
        stage.host().select(selection);
        // The third joist alone is clicked at its own end.
        let y = if selection == [3] { 1200.0 } else { 0.0 };
        let clicked = DVec3::new(10.0, y, 0.0);
        stage.window().set_active_point(Some(clicked));
        stage.write("länge\n");
        assert_eq!(stage.question(), "Änderung");
        let chip = stage.told("Ende ");
        assert_eq!(chip, end);
        if let Some(keys) = keys.strip_prefix("[]") {
            stage.click(&chip);
            assert_eq!(stage.question(), asks);
            stage.write(keys);
        } else {
            stage.write(keys);
        }
        stage.write("100\n");
        assert_eq!(
            stage.last(),
            ("modify.length", expected),
            "{selection:?} {keys:?}"
        );
        stage.write("rückgängig\n");
    }
    // A cut at 2000 puts 1200 past the finished middle (1000), before the drawn one (1500).
    stage.host().select(&[1]);
    stage.host().cut = Some((1, (0.0, 2000.0)));
    stage
        .window()
        .set_active_point(Some(DVec3::new(1200.0, 0.0, 0.0)));
    stage.write("länge\n");
    assert_eq!(stage.told("Ende "), "Ende Ende");
}

/// Which part of a timber stays is said by the click on it, for the question or before. A number says no place.
#[test]
fn trimming_keeps_the_part_that_was_clicked() {
    let mut host = Host::default();
    for (start, end) in [([0, 0, 0], [2000, 0, 0]), ([500, -800, 0], [500, 800, 0])] {
        let beam = json!({"start": start, "end": end, "width": 100, "height": 200});
        host.run("beam.create", &beam);
    }
    let mut stage = Stage::new(host);
    let (first, last) = (
        DVec3::new(100.0, 0.0, 100.0),
        DVec3::new(1900.0, 0.0, 100.0),
    );
    for (chosen_at, clicked_at, near) in [
        (None, Some(first), Some(first)),
        (None, Some(last), Some(last)),
        (Some(first), None, Some(first)),
        // The click for the question is the later one.
        (Some(first), Some(last), Some(last)),
        (None, None, None),
    ] {
        stage.host().select(&[]);
        if chosen_at.is_some() {
            stage.host().select(&[1]);
        }
        stage.window().set_active_point(chosen_at);
        stage.write("anpassen\n");
        match (chosen_at, clicked_at) {
            (_, Some(at)) => assert!(stage.pick(Pick::ElementAt(1, at))),
            (Some(_), None) => {
                stage.write("\n");
            }
            (None, None) => {
                stage.write("#1\n");
            }
        }
        assert!(stage.pick(Pick::ElementAt(2, last)), "{}", stage.question());
        let mut expected = json!({"guest": 1, "host": 2});
        if let Some(near) = near {
            expected["near"] = json!(near.to_array());
        }
        assert_eq!(stage.last(), ("joint.trim", expected));
        stage.write("rückgängig\n");
    }
}
