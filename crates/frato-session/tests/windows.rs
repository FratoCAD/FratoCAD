//! Windows in walls through the public interface and on the real kernel. The measures of the parts themselves are
//! tested in `frato-window`; here it is about what the commands make of them and how a window follows its wall.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use common::*;
use frato_command::{
    Cell, CommandError, CommandHost, ConstructionView, Language, ListRow, Message, Outcome,
};
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// Studs and a sheet outside, the first thing that people try.
const STUDS_AND_SHEET: &str = "ständer 160; platte 15";

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

/// A wall of 5 m along X with its inner face at Y = 0, so that a person inside sees X to the right.
fn with_wall(more: Value) -> Session {
    let mut session = real();
    let mut wall = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "side": "left"});
    for (key, value) in more.as_object().unwrap() {
        wall[key] = value.clone();
    }
    run(&mut session, "wall.create", wall);
    session
}

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

fn windows(session: &Session) -> Vec<ConstructionView> {
    let all = session.constructions().into_iter();
    all.filter(|c| c.kind == "windows").collect()
}

/// Position, width, height and sill of the openings of all walls, by number.
fn openings(session: &Session) -> Vec<(u64, [f64; 4])> {
    let all = session.constructions().into_iter();
    let walls = all.filter(|c| c.kind == "walls");
    let openings = walls.flat_map(|c| c.params["openings"].as_array().unwrap().clone());
    let mut openings: Vec<(u64, [f64; 4])> = openings
        .map(|own| {
            let sizes = ["position", "width", "height", "sill"];
            let sizes = sizes.map(|name| own[name].as_f64().unwrap());
            (own["id"].as_u64().unwrap(), sizes)
        })
        .collect();
    openings.sort_by_key(|(id, _)| *id);
    openings
}

/// The parts of a window by name, with their number, and whether they stand in the lists.
fn parts(session: &Session, window: &ConstructionView) -> BTreeMap<String, (usize, bool)> {
    let mut parts = BTreeMap::new();
    for element in session.elements() {
        if window.elements.contains(&element.id) {
            assert_eq!(element.group, window.name);
            let count: &mut (usize, bool) = parts.entry(element.name).or_default();
            *count = (count.0 + 1, !element.auxiliary);
        }
    }
    parts
}

/// The smallest and the largest corner of the part of this name.
fn room(session: &mut Session, name: &str) -> [[f64; 3]; 2] {
    let part = session.elements().into_iter().find(|e| e.name == name);
    let (_, corners) = wood(session, part.unwrap().id);
    let end = |of: fn(i64, i64) -> i64| {
        [0, 1, 2].map(|axis| {
            let along = corners.iter().map(|corner| corner[axis]);
            along.reduce(of).unwrap() as f64 / 100.0
        })
    };
    [end(i64::min), end(i64::max)]
}

/// The volume of all parts of this name.
fn volume(session: &mut Session, name: &str) -> f64 {
    let all = session.elements().into_iter();
    let ids: Vec<u64> = all.filter(|e| e.name == name).map(|e| e.id).collect();
    assert!(!ids.is_empty(), "no {name}");
    ids.into_iter().map(|id| wood(session, id).0).sum()
}

fn assert_no_clashes(session: &mut Session) {
    session.wait_idle();
    let found = run(session, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));
}

/// The first worked example of the specification, section 6: one line, and all parts are there. The frame is
/// 1200 - 2 * 15 = 1170 wide and 1200 - 15 - 30 = 1155 high. Its outer face lies level with that of the studs, 15 + 160
/// from the inner face of the wall.
#[test]
fn one_line_builds_a_window_into_a_wall() {
    let mut session = with_wall(json!({}));
    let put = json!({"wall": 1, "position": 1500});
    let outcome = run(&mut session, "windows.create", put);
    assert_eq!(outcome.notes, vec![]);
    assert_eq!(outcome.value["window"], 1);
    let sizes = ["frame_width", "frame_height", "width", "height", "sill"];
    let sizes = sizes.map(|name| outcome.value[name].as_f64().unwrap());
    assert_eq!(sizes, [1170.0, 1155.0, 1200.0, 1200.0, 900.0]);
    assert_eq!(openings(&session), [(1, [1500.0, 1200.0, 1200.0, 900.0])]);

    let window = windows(&session).remove(0);
    assert_eq!(window.name, "Fenster 1");
    // What the joiner brings stands in no list of timbers.
    let expected = [
        ("Blendrahmen", 1, false),
        ("Fensterbank außen", 1, true),
        ("Fensterbank innen", 1, true),
        ("Flügel", 1, false),
        ("Griff", 1, false),
        ("Keilbrett", 1, true),
        ("Laibungsbrett außen", 3, true),
        ("Laibungsbrett innen", 3, true),
        ("Scheibe", 1, false),
        ("Tragklotz", 2, true),
    ];
    let expected = expected.map(|(name, count, listed)| (name.to_owned(), (count, listed)));
    assert_eq!(parts(&session, &window), BTreeMap::from(expected));
    let frame = room(&mut session, "Blendrahmen");
    assert_eq!(frame, [[1515.0, 97.0, 930.0], [2685.0, 175.0, 2085.0]]);
    assert_no_clashes(&mut session);

    // Somebody clicks into the opening again.
    let again = json!({"at": [2000, 0, 1500]});
    let error = run_err(&mut session, "windows.create", again);
    assert!(matches!(error, CommandError::BadParameter { name, .. } if name == "opening"));
}

/// The second example. The sheet reaches 45 into the opening at the sides and at the top, and below up to the sill:
/// 30 - 35 * tan 5° - 2 / cos 5° = 24.93. So its hole is 1110 by 1200 - 45 - 24.93 = 1130.07.
#[test]
fn boards_come_and_go_with_the_build_up() {
    let mut session = with_wall(json!({"layers": STUDS_AND_SHEET}));
    let put = json!({"wall": 1, "position": 1500});
    run(&mut session, "wall.opening", put.clone());
    let bare = volume(&mut session, "Beplankung außen");
    let outcome = run(&mut session, "windows.create", put);
    assert_eq!(outcome.notes, vec![]);
    let window = windows(&session).remove(0);
    let slope = 5_f64.to_radians();
    let below = 30.0 - 35.0 * slope.tan() - 2.0 / slope.cos();
    let covered = 1200.0 * 1200.0 - 1110.0 * (1200.0 - 45.0 - below);
    let sheet = volume(&mut session, "Beplankung außen");
    assert!(
        (sheet - bare - covered * 15.0).abs() < 10.0,
        "{sheet} {bare}"
    );
    let plain = parts(&session, &window);
    let own = ["Fensterbank außen", "Tragklotz"];
    let listed = plain.iter().filter(|(_, (_, listed))| *listed);
    assert_eq!(listed.map(|(name, _)| name).collect::<Vec<_>>(), own);
    assert_no_clashes(&mut session);

    // With battens and a sheet inside it gets the boards, and they go again with these layers.
    run(
        &mut session,
        "wall.edit",
        json!({"wall": 1, "build_up": "outer"}),
    );
    let window = windows(&session).remove(0);
    assert_eq!(parts(&session, &window)["Laibungsbrett außen"], (3, true));
    assert_eq!(parts(&session, &window)["Fensterbank innen"], (1, true));
    // Whoever says that there are none gets none, whatever the wall is made of.
    run(&mut session, "windows.inside", json!({"reveal": 0}));
    let window = windows(&session).remove(0);
    assert!(!parts(&session, &window).contains_key("Laibungsbrett innen"));
    assert_no_clashes(&mut session);
    run(
        &mut session,
        "wall.edit",
        json!({"wall": 1, "layers": STUDS_AND_SHEET}),
    );
    let window = windows(&session).remove(0);
    assert_eq!(parts(&session, &window), plain);

    // Without the window the sheet ends at the timbers again.
    run(&mut session, "windows.delete", json!({"windows": 1}));
    assert_eq!(openings(&session).len(), 1);
    assert!((volume(&mut session, "Beplankung außen") - bare).abs() < 1.0);
}

/// What is held stays, and the other one follows. A frame of 1170 in an opening of 1180 has gaps of 5, in one of 1174 of 2,
/// and does not fit into one of 1160.
#[test]
fn the_frame_follows_the_opening_or_the_opening_the_frame() {
    let mut session = with_wall(json!({}));
    let ordered = json!({"wall": 1, "position": 1500, "frame_width": 1170, "frame_height": 1255});
    let outcome = run(&mut session, "windows.create", ordered);
    // 1170 + 2 * 15, and 1255 + 15 + 30.
    assert_eq!(openings(&session), [(1, [1500.0, 1200.0, 1300.0, 900.0])]);
    assert_eq!(outcome.value["frame_width"], 1170.0);

    let width = |session: &mut Session, width: f64| {
        run(
            session,
            "wall.opening",
            json!({"opening": 1, "width": width}),
        )
    };
    for (opening, gap, is_usual) in [(1180.0, "5", true), (1174.0, "2", false)] {
        let outcome = width(&mut session, opening);
        assert!(
            says(&outcome, "Fenster 1 behält seinen Rahmen 1170 × 1255"),
            "{outcome:?}"
        );
        assert!(says(&outcome, &format!("seitlich {gap} und oben 15")));
        assert_eq!(says(&outcome, "Üblich"), !is_usual, "{outcome:?}");
    }
    let before = fingerprint(&session);
    let narrow = json!({"opening": 1, "width": 1160});
    let error = run_err(&mut session, "wall.opening", narrow);
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
    assert_eq!(fingerprint(&session), before);

    // The frame is not ordered after all. The gaps stay as they are now, 2 at each side.
    run(&mut session, "windows.edit", json!({"hold": "opening"}));
    let outcome = width(&mut session, 1004.0);
    assert_eq!(outcome.notes, vec![]);
    let window = windows(&session).remove(0);
    assert_eq!(window.params["frame_width"], 1000.0);
    // Another frame changes the opening from its middle: 1500 + 1004 / 2 = 2002, less (900 + 2 * 2) / 2.
    let smaller = json!({"frame_width": 900});
    let outcome = run(&mut session, "windows.edit", smaller);
    assert!(says(&outcome, "Fuge ist seitlich 2. Üblich sind 5 bis 40."));
    assert_eq!(openings(&session), [(1, [1550.0, 904.0, 1300.0, 900.0])]);
    // Unless somebody says that the opening stays: (904 - 864) / 2 = 20.
    let smaller = json!({"frame_width": 864, "hold": "opening"});
    let outcome = run(&mut session, "windows.edit", smaller);
    assert_eq!(outcome.notes, vec![]);
    assert_eq!(outcome.value["gap_sides"], 20.0);
    assert_eq!(openings(&session), [(1, [1550.0, 904.0, 1300.0, 900.0])]);
    assert_no_clashes(&mut session);
}

/// A frame is at most 6000 wide, with the gaps of 15 an opening of 6030. Where the wall ends before that, the wall says
/// so: no smaller number of the window helps there.
#[test]
fn a_refusal_names_the_limit_of_the_frame_or_the_wall() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [8000, 0, 0]});
    run(&mut session, "wall.create", wall);
    let frame = "höchstens 6030 × 6045 mm groß sein, denn der Rahmen geht bis 6000 × 6000 mm";
    let beyond = "ragt über die Wand 1 hinaus";
    let refuse = |session: &mut Session, id: &str, params: Value, reason: &str| {
        let before = fingerprint(session);
        let error = run_err(session, id, params.clone());
        let CommandError::Refused(message) = &error else {
            panic!("{id} {params}: {error:?}")
        };
        assert!(message.de.contains(reason), "{id} {params}: {message:?}");
        assert_eq!(fingerprint(session), before);
    };
    for (position, width, reason) in [
        (500, 7000, frame),
        (500, 9000, beyond),
        (1500, 12000, beyond),
    ] {
        let put = json!({"wall": 1, "position": position, "width": width});
        refuse(&mut session, "windows.create", put.clone(), reason);
        // Nobody knows the number of an opening that is not there.
        let long = "ragt über die Wand 1 hinaus, die 8000 mm lang ist";
        if position == 1500 {
            refuse(&mut session, "windows.create", put.clone(), long);
            refuse(&mut session, "wall.opening", put, long);
        }
    }
    // The same later. The window keeps its middle at 4000, and an opening the place where it begins.
    let put = json!({"wall": 1, "position": 3400});
    run(&mut session, "windows.create", put);
    for (id, params, reason) in [
        ("windows.edit", json!({"width": 7000}), frame),
        ("windows.edit", json!({"width": 9000}), beyond),
        (
            "wall.opening",
            json!({"opening": 1, "position": 500, "width": 7000}),
            frame,
        ),
        ("wall.opening", json!({"opening": 1, "width": 7000}), beyond),
    ] {
        refuse(&mut session, id, params, reason);
    }
}

/// The boards at a new window are called as the language calls them.
#[test]
fn the_timbers_at_a_window_are_named_in_the_language() {
    for (language, names) in [
        (Language::English, ["Larch", "Spruce", "Spruce"]),
        (Language::German, ["Lärche", "Fichte", "Fichte"]),
    ] {
        let mut session = real();
        session.speak(language);
        let wall = json!({"start": [0, 0, 0], "end": [5000, 0, 0]});
        run(&mut session, "wall.create", wall);
        let put = json!({"wall": 1, "position": 800});
        run(&mut session, "windows.create", put);
        let window = windows(&session).remove(0);
        let rules = &window.params;
        let known = [
            &rules["outside"]["reveal_material"],
            &rules["inside"]["reveal_material"],
            &rules["inside"]["sill_material"],
        ];
        assert_eq!(
            known,
            names.map(|name| json!(name)).each_ref(),
            "{:?}",
            window.params
        );
    }
}

/// `Lärche` and `Larch` are one material. A new window takes the word of a row of somebody's own, else the one that
/// the drawing has already, else that of the language.
#[test]
fn a_new_window_calls_its_timbers_as_the_drawing_does() {
    let dir = tempfile::tempdir().unwrap();
    // The outer board: 0.95 x 0.055 x 0.020 m3, with the 900 kg/m3 of the row 0.9405 kg, with the 600 that ship 0.627.
    let (own, shipped) = (0.9405, 0.627);
    for (row, before, language, larch, spruce, weight) in [
        (
            Some(["Lärche", "Lärche"]),
            None,
            "en",
            "Lärche",
            "Spruce",
            own,
        ),
        (Some(["Larch", "Larch"]), None, "de", "Larch", "Fichte", own),
        // The row goes before the word of the first window.
        (
            Some(["Lärche", "Lärche"]),
            Some("en"),
            "en",
            "Lärche",
            "Spruce",
            own,
        ),
        (
            Some(["Larch", "Larch"]),
            Some("de"),
            "de",
            "Larch",
            "Fichte",
            own,
        ),
        // A row that has both words leaves it to the drawing and the language.
        (
            Some(["Larch", "Lärche"]),
            Some("en"),
            "de",
            "Larch",
            "Spruce",
            own,
        ),
        (
            Some(["Larch", "Lärche"]),
            None,
            "de",
            "Lärche",
            "Fichte",
            own,
        ),
        (None, Some("de"), "en", "Lärche", "Fichte", shipped),
        (None, Some("en"), "de", "Larch", "Spruce", shipped),
        (None, None, "en", "Larch", "Spruce", shipped),
        (None, None, "de", "Lärche", "Fichte", shipped),
    ] {
        let case = format!("{row:?} {before:?} {language}");
        let mut session = real();
        let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0]});
        run(&mut session, "wall.create", wall);
        let put = |session: &mut Session, position: u32, language: &str| {
            let put = json!({"wall": 1, "position": position, "width": 1000, "language": language});
            run(session, "windows.create", put);
        };
        if let Some(language) = before {
            put(&mut session, 4000, language);
        }
        if let Some([name, german]) = row {
            let row =
                json!({"name": name, "name_de": german, "density": 900, "stock_lengths": "4100"});
            run(&mut session, "material.set", row);
        }
        put(&mut session, 1000, language);
        let window = windows(&session).pop().unwrap();
        let rules = &window.params;
        assert_eq!(rules["outside"]["reveal_material"], larch, "{case}");
        assert_eq!(rules["inside"]["reveal_material"], spruce, "{case}");
        assert_eq!(rules["inside"]["sill_material"], spruce, "{case}");

        let table = session.list("production", None).unwrap();
        let place = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
        let (material, each) = (place("material"), place("weight_each"));
        let of_larch =
            |row: &&ListRow| matches!(&row.cells[material], Cell::Text(own) if own == larch);
        let weights = table.rows.iter().filter(of_larch);
        let mut weights = weights.map(|row| match row.cells[each] {
            Cell::Number { value, .. } => value,
            _ => 0.0,
        });
        assert!(weights.any(|own| (own - weight).abs() < 1e-6), "{case}");
    }

    // In a drawing that has both words the remark names each once.
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [9000, 0, 0]});
    run(&mut session, "wall.create", wall);
    for (n, material) in ["Lärche", "Larch", "Fichte", "Spruce"].iter().enumerate() {
        let y = 9000 + 500 * n;
        let beam = json!({"start": [0, y, 0], "end": [1000, y, 0], "width": 80, "height": 80, "material": material});
        run(&mut session, "beam.create", beam);
    }
    let plan = json!({"path": dir.path().join("c.csv")});
    let outcome = run(&mut session, "list.cutting", plan);
    let stock = |note: &&Message| note.en.starts_with("Stock lengths");
    let note = outcome.notes.iter().find(stock).unwrap();
    for (text, words) in [
        (&note.en, ["Larch", "Spruce"]),
        (&note.de, ["Lärche", "Fichte"]),
    ] {
        let once = words.map(|word| text.matches(word).count());
        assert_eq!(once, [1, 1], "{text}");
    }
}

/// A wall takes its window along, a window that is moved by itself its opening, and a copy gets an opening of its own.
#[test]
fn a_window_goes_with_its_opening() {
    let mut session = with_wall(json!({}));
    let put = json!({"wall": 1, "position": 800, "width": 1000});
    run(&mut session, "windows.create", put);
    let wall = |session: &Session| {
        let all = session.constructions().into_iter();
        let walls = all.filter(|c| c.kind == "walls");
        walls.flat_map(|c| c.elements).collect::<Vec<u64>>()
    };
    // The frame from 815 to 1785 across, 97 to 175 deep and from 930 on.
    let timbers = wall(&session);
    let along = json!({"elements": timbers, "by": [0, 3000, 200]});
    run(&mut session, "modify.move", along);
    let frame = room(&mut session, "Blendrahmen");
    assert_eq!(frame[0], [815.0, 3097.0, 1130.0]);

    let own = windows(&session).remove(0).elements;
    let aside = json!({"elements": own, "by": [100, 0, -50]});
    let outcome = run(&mut session, "modify.move", aside);
    assert_eq!(outcome.notes, vec![]);
    assert_eq!(openings(&session), [(1, [900.0, 1000.0, 1200.0, 850.0])]);
    // Out of the wall it does not go.
    let out = json!({"elements": own, "by": [0, 400, 0]});
    let outcome = run(&mut session, "modify.move", out);
    assert!(
        says(&outcome, "Fenster 1 bleibt in seiner Wand"),
        "{outcome:?}"
    );
    assert_eq!(
        room(&mut session, "Blendrahmen")[0],
        [915.0, 3097.0, 1080.0]
    );

    let copy = json!({"elements": own, "by": [2000, 0, 0], "count": 1});
    run(&mut session, "modify.copy", copy);
    let expected = [
        (1, [900.0, 1000.0, 1200.0, 850.0]),
        (2, [2900.0, 1000.0, 1200.0, 850.0]),
    ];
    assert_eq!(openings(&session), expected);
    let titles: Vec<String> = windows(&session).into_iter().map(|w| w.name).collect();
    assert_eq!(titles, ["Fenster 1", "Fenster 2"]);
    assert_no_clashes(&mut session);

    let gone = json!({"opening": 1, "remove": true});
    let outcome = run(&mut session, "wall.opening", gone);
    assert!(
        says(&outcome, "Mit der Öffnung ist auch Fenster 1 gelöscht"),
        "{outcome:?}"
    );
    assert_eq!(windows(&session).len(), 1);

    // The walls become plain timbers; the window stays what and where it is.
    let timbers = json!({"elements": wall(&session)});
    let before = room(&mut session, "Blendrahmen");
    run(&mut session, "construction.dissolve", timbers);
    run(&mut session, "windows.edit", json!({"leaves": 2}));
    let window = windows(&session).remove(0);
    assert_eq!(parts(&session, &window)["Flügel"], (2, false));
    assert_eq!(room(&mut session, "Blendrahmen"), before);
}

/// Whoever copies the timbers of a wall gets its window with it, and a mirrored wall of plain parts has one too.
#[test]
fn a_copied_wall_has_its_window() {
    let mut session = with_wall(json!({}));
    let put = json!({"wall": 1, "position": 800, "width": 1000});
    run(&mut session, "windows.create", put);
    let all = session.constructions().into_iter();
    let walls = all.filter(|c| c.kind == "walls");
    let timbers: Vec<u64> = walls.flat_map(|c| c.elements).collect();
    let copy = json!({"elements": timbers, "by": [0, 3000, 0], "count": 2});
    run(&mut session, "modify.copy", copy);
    let all = windows(&session).into_iter();
    let all = all.map(|window| (window.name.clone(), window.params["opening"].clone()));
    let expected = [("Fenster 1", 1), ("Fenster 2", 2), ("Fenster 3", 3)];
    let expected = expected.map(|(name, opening)| (name.to_owned(), json!(opening)));
    assert_eq!(all.collect::<Vec<_>>(), expected);

    let frames = |session: &Session| {
        let all = session.elements().into_iter();
        let frames = all.filter(|e| e.name == "Blendrahmen");
        let mut places = frames.map(|e| session.place(e.id).unwrap().low[1]);
        let mut found: Vec<f64> = places.by_ref().collect();
        found.sort_by(f64::total_cmp);
        found
    };
    let each = frames(&session).len() / 3;
    let mirror =
        json!({"elements": timbers, "point": [0, -1000, 0], "normal": [0, 1, 0], "copy": false});
    run(&mut session, "modify.mirror", mirror);
    // The first wall stands on the other side now, with its frame.
    let found = frames(&session);
    assert_eq!(found.len(), 3 * each);
    assert!(
        found[each - 1] < -2000.0 && found[each] > 3000.0,
        "{found:?}"
    );
}

/// Old drawings have bare openings. All get their window in one line, one that is like another one takes over how it is built
/// in, and a file keeps it all.
#[test]
fn all_openings_get_their_windows_at_once() {
    let mut session = with_wall(json!({}));
    for (position, kind) in [(300, "window"), (1700, "window"), (3200, "door")] {
        let opening = json!({"wall": 1, "position": position, "kind": kind, "width": 1000});
        run(&mut session, "wall.opening", opening);
    }
    let narrow = json!({"wall": 1, "position": 4500, "width": 200});
    run(&mut session, "wall.opening", narrow);
    let first = json!({"opening": 1});
    run(&mut session, "windows.create", first);
    let fit = json!({"gap_sides": 10, "place": "middle", "box_height": 200, "box_depth": 110});
    run(&mut session, "windows.fit", fit);
    let like = windows(&session)[0].elements[0];
    let all = json!({"all": true, "like": like, "remark": "Sicherheitsglas"});
    let outcome = run(&mut session, "windows.create", all.clone());
    // The one that has a window keeps it, and a door is none. The narrow one cannot take one, for the smallest frame of
    // 200 needs 220 with these gaps, and that does not keep the others from theirs.
    assert_eq!(outcome.value["window"], 2);
    let without = "Wand 1, Öffnung 4: kein Fenster. Die Öffnung ist zu klein für den Rahmen: Sie muss mindestens 220 ×";
    assert!(says(&outcome, without), "{outcome:?}");
    let second = &windows(&session)[1];
    let has = ["opening", "place", "box_height", "remark"].map(|name| second.params[name].clone());
    assert_eq!(
        has,
        [
            json!(2),
            json!("middle"),
            json!(200.0),
            json!("Sicherheitsglas")
        ]
    );
    // 1000 - 2 * 10 wide, and 1200 - 200 - 15 - 30 high under its box.
    let size = ["frame_width", "frame_height"].map(|name| second.params[name].clone());
    assert_eq!(size, [json!(980.0), json!(955.0)]);
    let before = fingerprint(&session);
    let error = run_err(&mut session, "windows.create", all);
    assert!(
        matches!(&error, CommandError::Refused(message) if message.de.starts_with(without)),
        "{error:?}"
    );
    assert_eq!(fingerprint(&session), before);

    // A house door has a leaf, no pane and no sills.
    let outcome = run(&mut session, "windows.create", json!({"opening": 3}));
    assert_eq!(outcome.notes, vec![]);
    let door = windows(&session).remove(2);
    assert_eq!(door.name, "Tür 3");
    let door = parts(&session, &door);
    assert_eq!(door["Türblatt"], (1, false));
    assert!(!door.contains_key("Scheibe") && !door.contains_key("Fensterbank außen"));
    assert_no_clashes(&mut session);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("windows.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let mut read = real();
    let outcome = run(&mut read, "file.open", json!({"path": path}));
    assert_eq!(outcome.notes, vec![]);
    assert_eq!(
        format!("{:?}", read.constructions()),
        format!("{:?}", session.constructions())
    );
    // It is still a window: it follows.
    run(
        &mut read,
        "wall.opening",
        json!({"opening": 1, "width": 900}),
    );
    assert_eq!(windows(&read)[0].params["frame_width"], 880.0);
}

/// Whoever builds windows in his own way keeps that in his group. Gaps of 10 leave a frame of 1180 in an opening of 1200, and the
/// usual ones of 15 one of 1170.
#[test]
fn a_group_of_details_says_how_windows_are_built_in() {
    let mut session = with_wall(json!({"details": "Holzrahmen 160"}));
    let own = json!({"wall": 1, "position": 1500, "place": "middle"});
    run(&mut session, "windows.create", own);
    run(&mut session, "windows.fit", json!({"gap_sides": 10}));
    let group = json!({"name": "Mein Betrieb", "wall": 1});
    run(&mut session, "detail.save", group);
    for (y, details) in [(5000, "Mein Betrieb"), (10_000, "ohne")] {
        let wall = json!({"start": [0, y, 0], "end": [5000, y, 0], "details": details});
        run(&mut session, "wall.create", wall);
    }
    for window in [
        json!({"wall": 2, "position": 1500}),
        json!({"wall": 2, "position": 3200, "place": "flush"}),
        json!({"wall": 3, "position": 1500}),
    ] {
        run(&mut session, "windows.create", window);
    }
    let built = |session: &Session| -> Vec<(Value, Value)> {
        let windows = windows(session).into_iter();
        let values = windows.map(|w| (w.params["frame_width"].clone(), w.params["place"].clone()));
        values.collect()
    };
    let as_group = (json!(1180.0), json!("middle"));
    let mut expected = vec![
        as_group.clone(),
        as_group.clone(),
        (json!(1180.0), json!("flush")),
        (json!(1170.0), json!("flush")),
    ];
    assert_eq!(built(&session), expected);

    // The third wall gets the group too, and its window with it.
    let regroup = json!({"wall": 3, "details": "Mein Betrieb"});
    let outcome = run(&mut session, "wall.edit", regroup);
    assert!(
        says(&outcome, "wie es die Gruppe Mein Betrieb sagt: Fenster 4"),
        "{outcome:?}"
    );
    expected[3] = as_group;
    assert_eq!(built(&session), expected);
    assert_no_clashes(&mut session);

    // A detail without rules of its own goes by the usual one, 800 - 2 * 10. Then the group learns gaps of 20 for
    // it. They go with the detail and do not come back with another one of the same name.
    let strong = json!({"name": "Mein Betrieb", "situation": "window", "detail": "Schwer"});
    let with = |name: &str, value: Value| {
        let mut params = strong.clone();
        params[name] = value;
        params
    };
    let put_in = |session: &mut Session, opening: u64, wall: u64, position: u64| {
        let own = json!({"wall": wall, "position": position, "width": 800, "detail": "Schwer"});
        run(session, "wall.opening", own);
        run(session, "windows.create", json!({"opening": opening}));
        built(session).pop().unwrap().0
    };
    run(&mut session, "detail.rule", with("jacks", json!(2)));
    assert_eq!(put_in(&mut session, 5, 3, 3300), json!(780.0));
    let wide = json!({"windows": 5, "gap_sides": 20});
    run(&mut session, "windows.fit", wide);
    run(
        &mut session,
        "detail.save",
        json!({"name": "Mein Betrieb", "wall": 3}),
    );
    assert_eq!(put_in(&mut session, 6, 3, 300), json!(760.0));
    run(&mut session, "detail.rule", with("remove", json!(true)));
    run(&mut session, "detail.rule", with("jacks", json!(2)));
    assert_eq!(put_in(&mut session, 7, 2, 300), json!(780.0));
}

/// The frames by the number of their opening, in the order of the fields: width and height.
fn frames(session: &Session, opening: u64) -> Vec<[f64; 2]> {
    let own = windows(session).into_iter();
    let mut own: Vec<(u64, [f64; 2])> = own
        .filter(|window| window.params["opening"] == opening)
        .map(|window| {
            let size =
                ["frame_width", "frame_height"].map(|name| window.params[name].as_f64().unwrap());
            (window.params["field"].as_u64().unwrap(), size)
        })
        .collect();
    own.sort_by_key(|(field, _)| *field);
    own.into_iter().map(|(_, size)| size).collect()
}

/// Where the parts of all windows are.
fn places(session: &Session) -> Vec<(u64, [f64; 3])> {
    let ids = windows(session)
        .into_iter()
        .flat_map(|window| window.elements);
    ids.map(|id| (id, session.place(id).unwrap().low)).collect()
}

/// A sample of 3 m with a window from 900 to 2100, or a door from 1000 to 2000, gets a post of 100 from here up to that
/// height, and is taken as a detail.
fn with_post(session: &mut Session, situation: &str, detail: &str, from: [f64; 2], top: f64) {
    let which = json!({"name": "Holzrahmen 160", "situation": situation});
    run(session, "detail.sample", which);
    let [along, foot] = from;
    let post = json!({"start": [along, -175, foot], "end": [along, -175, top], "width": 100, "height": 160,
        "name": "Pfosten"});
    run(session, "beam.create", post);
    let draw = json!({"name": "Holzrahmen 160", "detail": detail});
    run(session, "detail.draw", draw);
}

/// A post of 100 in the middle of an opening of 900 leaves two fields of 400, and frames of 400 - 2 * 15 = 370 in them; in
/// one of 2400 there are two of 1150 and frames of 1120, in one of 2000 two of 950 and frames of 920. 1000 high they
/// are 955, 1300 high 1255. Without the post there is one of 2000 - 30 = 1970.
#[test]
fn a_post_in_an_opening_stands_between_two_windows() {
    let mut session = real();
    with_post(
        &mut session,
        "window",
        "Zweiflügelig",
        [1450.0, 900.0],
        2100.0,
    );
    let details = json!("Holzrahmen 160");
    let wall = json!({"start": [0, 4000, 0], "end": [9000, 4000, 0], "details": details});
    run(&mut session, "wall.create", wall);
    for (position, measure, width, height) in
        [(1000, "start", 900, 1000), (4200, "middle", 2400, 1300)]
    {
        let put = json!({"wall": 2, "position": position, "measure": measure, "width": width, "height": height});
        let outcome = run(&mut session, "windows.create", put);
        assert!(says(&outcome, "„Pfosten“"), "{outcome:?}");
    }
    let small = [[370.0, 955.0]; 2];
    assert_eq!(frames(&session, 2), small);
    assert_eq!(frames(&session, 4), [[1120.0, 1255.0]; 2]);
    // The two windows in opening 2 are 2 and 3, so the next opening is 4.
    let sizes = openings(&session);
    assert_eq!(
        sizes[1..],
        [
            (2, [1000.0, 900.0, 1000.0, 900.0]),
            (4, [3000.0, 2400.0, 1300.0, 900.0])
        ]
    );
    assert_no_clashes(&mut session);

    // An opening that is there gets another width with its windows, and its middle stays where it is.
    let put = json!({"wall": 2, "position": 6000, "width": 900, "height": 1000, "sill": 900});
    run(&mut session, "wall.opening", put);
    run(
        &mut session,
        "windows.create",
        json!({"opening": 6, "width": 1300}),
    );
    assert_eq!(openings(&session)[3], (6, [5800.0, 1300.0, 1000.0, 900.0]));
    assert_eq!(frames(&session, 6), [[570.0, 955.0]; 2]);
    run(
        &mut session,
        "wall.opening",
        json!({"opening": 6, "remove": true}),
    );

    // Moved by hand they stay between the timbers.
    let before = places(&session);
    let own = windows(&session)[0].elements.clone();
    let by = json!({"elements": own, "by": [100, 0, 0]});
    let outcome = run(&mut session, "modify.move", by);
    assert!(
        says(&outcome, "bleibt zwischen den Hölzern der Öffnung 2"),
        "{outcome:?}"
    );
    assert_eq!(places(&session), before);

    // They follow the opening. One that was taken out stays out until all empty places are filled.
    let edit = json!({"opening": 4, "width": 2000});
    run(&mut session, "wall.opening", edit);
    assert_eq!(frames(&session, 4), [[920.0, 1255.0]; 2]);
    run(&mut session, "windows.delete", json!({"windows": 2}));
    run(
        &mut session,
        "wall.edit",
        json!({"wall": 2, "height": 2900}),
    );
    assert_eq!(frames(&session, 2), small[..1]);
    let outcome = run(
        &mut session,
        "windows.create",
        json!({"all": true, "wall": 2}),
    );
    assert_eq!(outcome.value["field"], 1, "{outcome:?}");
    assert_eq!(frames(&session, 2), small);
    let size = json!({"windows": 2, "width": 1000});
    let error = run_err(&mut session, "windows.edit", size);
    assert!(error.to_string().contains("opening 2"), "{error:?}");

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fields.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let mut session = real();
    let outcome = run(&mut session, "file.open", json!({"path": path}));
    assert_eq!(outcome.notes, vec![]);

    // Another detail becomes the usual one, and the wall takes it: one window is left, and its frame is ordered. Then the
    // other way round, and there is no room for that frame any more.
    let usual = |session: &mut Session, detail: &str| {
        let rule = json!({"name": "Holzrahmen 160", "situation": "window", "detail": detail, "usual": true});
        run(session, "detail.rule", rule);
        run(session, "wall.edit", json!({"wall": 2, "details": details}))
    };
    let outcome = usual(&mut session, "Fenster");
    assert!(says(&outcome, "Weggefallen: Fenster"), "{outcome:?}");
    assert_eq!(frames(&session, 2), [[870.0, 955.0]]);
    assert_eq!(frames(&session, 4), [[1970.0, 1255.0]]);
    assert_no_clashes(&mut session);
    let mut alone = windows(&session).into_iter();
    let alone = alone.find(|window| window.params["opening"] == 2).unwrap();
    let ordered = json!({"windows": alone.params["number"], "hold": "frame"});
    run(&mut session, "windows.edit", ordered);
    let outcome = usual(&mut session, "Zweiflügelig");
    assert!(says(&outcome, "„Pfosten“"), "{outcome:?}");
    let released = "nicht mehr nach seinem Rahmen 870 × 955";
    assert!(says(&outcome, released), "{outcome:?}");
    assert_eq!(frames(&session, 2), small);
    assert_eq!(frames(&session, 4), [[920.0, 1255.0]; 2]);
    assert_no_clashes(&mut session);

    // The sheets around the parts of a window that is none any more stay as they were, whichever of the two it is.
    let shapes = |session: &mut Session| {
        let ids: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        let shapes = ids
            .into_iter()
            .map(|id| (id, wood(session, id).0.round() as i64));
        shapes.collect::<Vec<_>>()
    };
    let before = shapes(&mut session);
    let field = |session: &Session, field: u64| {
        let mut all = windows(session).into_iter();
        let own = all.find(|own| own.params["opening"] == 4 && own.params["field"] == field);
        own.unwrap()
    };
    for at in [1, 2] {
        let own = field(&session, at).elements;
        run(
            &mut session,
            "construction.dissolve",
            json!({"elements": own}),
        );
        assert_eq!(frames(&session, 4).len(), 1);
        assert_eq!(shapes(&mut session), before, "field {at}");
        run(&mut session, "edit.undo", json!({}));
        // Taken out, it does leave the sheets another shape.
        let number = field(&session, at).params["number"].clone();
        run(&mut session, "windows.delete", json!({"windows": number}));
        let now = shapes(&mut session);
        assert!(now.iter().any(|own| !before.contains(own)), "field {at}");
        run(&mut session, "edit.undo", json!({}));
    }

    // The second one alone takes the whole opening when the post goes, and that stays where it is, on whichever side of
    // its line the wall is.
    let other =
        json!({"start": [0, 9000, 0], "end": [5000, 9000, 0], "side": "left", "details": details});
    run(&mut session, "wall.create", other);
    let put = json!({"wall": 3, "position": 1000, "width": 2000, "height": 1300});
    run(&mut session, "windows.create", put);
    let sizes = openings(&session);
    let other = sizes.last().unwrap().0;
    for opening in [4, other] {
        let mut all = windows(&session).into_iter();
        let is_first =
            |own: &ConstructionView| own.params["opening"] == opening && own.params["field"] == 1;
        let first = all.find(is_first).unwrap().params["number"].clone();
        run(&mut session, "windows.delete", json!({"windows": first}));
    }
    usual(&mut session, "Fenster");
    run(
        &mut session,
        "wall.edit",
        json!({"wall": 3, "details": details}),
    );
    for opening in [4, other] {
        assert_eq!(frames(&session, opening), [[1970.0, 1255.0]]);
    }
    assert_eq!(openings(&session), sizes);
}

/// A window cannot stand around a timber that ends in the middle of its opening. An opening that would come with the
/// window does not come to be either, so it is not named by a number.
#[test]
fn a_timber_that_ends_in_an_opening_keeps_windows_out() {
    let mut session = real();
    with_post(&mut session, "window", "Halb", [1450.0, 900.0], 1700.0);
    let wall = json!({"start": [0, 4000, 0], "end": [5000, 4000, 0], "details": "Holzrahmen 160"});
    run(&mut session, "wall.create", wall);
    let before = fingerprint(&session);
    for (put, start) in [
        (json!({"opening": 1}), ""),
        (
            json!({"all": true}),
            "Muster Fenster, Öffnung 1: kein Fenster. ",
        ),
        (json!({"wall": 2, "position": 1000}), ""),
    ] {
        let error = run_err(&mut session, "windows.create", put);
        let said = format!("{start}„Pfosten“ steht mitten in der Öffnung, wo");
        assert!(
            matches!(&error, CommandError::Refused(message) if message.de.starts_with(&said)),
            "{error:?}"
        );
        assert_eq!(fingerprint(&session), before);
    }
}

/// By the number of the field: how the window there opens, and which of these parts it has.
fn openers(session: &Session, opening: u64) -> Vec<(u64, String, Vec<String>)> {
    let own = windows(session).into_iter();
    let own = own.filter(|window| window.params["opening"] == opening);
    let mut own: Vec<_> = own
        .map(|window| {
            let mut names: Vec<String> = parts(session, &window).into_keys().collect();
            names
                .retain(|name| ["Flügel", "Griff", "Scheibe", "Türblatt"].contains(&name.as_str()));
            let opens = window.params["opens"].as_str().unwrap().to_owned();
            (window.params["field"].as_u64().unwrap(), opens, names)
        })
        .collect();
    own.sort();
    own
}

/// The post stands 250 before one edge of the door, so in one of 1700 it leaves 1350 on the other side. This wider field
/// gets the leaf, 1350 - 2 * 15 wide and with a gap of 10 below 2100 - 15 - 10 high, and the one of 250 a pane that does
/// not open, 220 wide and with the gap of a window below, 2100 - 15 - 30 high. The outer sheet ends 25 inside the edges of
/// both fields, the inner one 5, at the sides and at the top. There is none below them.
///
/// Without the post the leaf has 1700 - 30. In a door of 600 both fields are 250 wide, and the leaf stays where it is. In
/// one of 500 there are 150 left beside the post: no window fits into that, and the leaf goes into the other field.
#[test]
fn a_post_in_a_door_leaves_one_way_through() {
    for (post, leaf) in [(1650.0, 0), (1250.0, 1)] {
        let mut session = real();
        with_post(&mut session, "door", "Seitenteil", [post, 0.0], 2100.0);
        let details = json!("Holzrahmen 160");
        let wall = json!({"start": [0, 4000, 0], "end": [5000, 4000, 0], "details": details});
        run(&mut session, "wall.create", wall);
        let door =
            json!({"wall": 2, "position": 1000, "kind": "door", "width": 1700, "height": 2100});
        run(&mut session, "wall.opening", door.clone());
        let sheets = ["Beplankung außen", "Beplankung innen"];
        let before = sheets.map(|name| volume(&mut session, name));
        run(&mut session, "windows.create", json!({"opening": 2}));
        let door_of = |session: &Session| {
            let mut all = windows(session).into_iter();
            let door = all.find(|window| window.params["opens"] == "turn");
            door.unwrap().params["number"].clone()
        };
        let gap = json!({"windows": door_of(&session), "gap_bottom": 10});
        run(&mut session, "windows.fit", gap);
        for ((name, before), covers) in sheets.into_iter().zip(before).zip([25.0, 5.0]) {
            let gained = volume(&mut session, name) - before;
            let open = (1600.0 - 4.0 * covers) * (2100.0 - covers);
            let expected = (1600.0 * 2100.0 - open) * 15.0;
            assert!(
                (gained - expected).abs() < 10.0,
                "{name}: {gained} {expected}"
            );
        }

        let assert_built = |session: &mut Session, wide: f64| {
            let mut sizes = vec![[wide, 2075.0], [220.0, 2055.0]];
            let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
            let mut own = vec![
                ("turn".to_owned(), names(&["Griff", "Türblatt"])),
                ("fixed".to_owned(), names(&["Scheibe"])),
            ];
            if leaf == 1 {
                sizes.reverse();
                own.reverse();
            }
            assert_eq!(frames(session, 2), sizes);
            let own = (1..)
                .zip(own)
                .map(|(at, (opens, names))| (at, opens, names));
            assert_eq!(openers(session, 2), own.collect::<Vec<_>>());
            assert_no_clashes(session);
        };
        let assert_alone = |session: &mut Session, wide: f64| {
            assert_eq!(frames(session, 2), [[wide, 2075.0]]);
            let own = openers(session, 2);
            assert_eq!((own.len(), own[0].1.as_str()), (1, "turn"));
            assert_no_clashes(session);
        };
        assert_built(&mut session, 1320.0);
        let order = run(&mut session, "list.windows", json!({}));
        let lines = order.value["lines"].as_array().unwrap().iter();
        let lines = lines.map(|line| (line["kind"].clone(), line["opens"].clone()));
        let expected = [("window", "fixed"), ("door", "turn")];
        let expected = expected.map(|(kind, opens)| (json!(kind), json!(opens)));
        assert_eq!(lines.collect::<Vec<_>>(), expected);

        // A group that is made from the wall has the gap from the leaf, not from the pane.
        run(
            &mut session,
            "detail.save",
            json!({"name": "Haustüren", "wall": 2}),
        );
        let wall = json!({"start": [0, 9000, 0], "end": [5000, 9000, 0], "details": "Haustüren"});
        run(&mut session, "wall.create", wall);
        let mut other = door;
        other["wall"] = json!(3);
        run(&mut session, "wall.opening", other);
        run(&mut session, "windows.create", json!({"opening": 4}));
        assert_eq!(frames(&session, 4), frames(&session, 2));
        for _ in 0..4 {
            run(&mut session, "edit.undo", json!({}));
        }

        let usual = |session: &mut Session, detail: &str| {
            let rule =
                json!({"name": details, "situation": "door", "detail": detail, "usual": true});
            run(session, "detail.rule", rule);
            run(session, "wall.edit", json!({"wall": 2, "details": details}))
        };
        let outcome = usual(&mut session, "Tür");
        assert!(says(&outcome, "Weggefallen: Fenster"), "{outcome:?}");
        assert_alone(&mut session, 1670.0);
        usual(&mut session, "Seitenteil");
        assert_built(&mut session, 1320.0);

        let wide = |session: &mut Session, width: f64| {
            run(
                session,
                "wall.opening",
                json!({"opening": 2, "width": width}),
            )
        };
        wide(&mut session, 600.0);
        assert_built(&mut session, 220.0);
        let outcome = wide(&mut session, 500.0);
        let open = "In der Öffnung 2 bleibt ein Feld von 150 × 2100 offen";
        assert!(says(&outcome, open), "{outcome:?}");
        assert_alone(&mut session, 220.0);
        wide(&mut session, 1700.0);
        assert_built(&mut session, 1320.0);

        // The pane alone becomes the door when the post goes, with the gap of a door that nobody said anything of: none.
        let door = json!({"windows": door_of(&session)});
        run(&mut session, "windows.delete", door);
        usual(&mut session, "Tür");
        assert_eq!(frames(&session, 2), [[1670.0, 2085.0]]);
        assert_eq!(openers(&session, 2)[0].1, "turn");
    }
}

/// A transom of 100 lies over a door of 1000, 1700 up, and a post of 100 stands under it, 250 before the other edge. The
/// light over both is the widest field, but one goes through the door below it: the leaf is 650 - 2 * 15 wide and 1700 - 15
/// high, the pane beside it 220 by 1700 - 45, and the one above 970 by 300 - 45. On a threshold of 100 the lower ones are
/// 100 lower.
#[test]
fn the_leaf_of_a_door_is_in_the_lowest_fields() {
    for threshold in [0.0, 100.0] {
        let mut session = real();
        let group = "Holzrahmen 160";
        let which = json!({"name": group, "situation": "door"});
        run(&mut session, "detail.sample", which);
        transom(&mut session, [1000.0, 2000.0], 1700.0);
        if threshold > 0.0 {
            transom(&mut session, [1000.0, 2000.0], 0.0);
        }
        let post = json!({"start": [1650, -175, threshold], "end": [1650, -175, 1700], "width": 100, "height": 160,
        "name": "Pfosten"});
        run(&mut session, "beam.create", post);
        run(&mut session, "detail.draw", json!({"name": group}));
        let wall = json!({"start": [0, 4000, 0], "end": [5000, 4000, 0], "details": group});
        run(&mut session, "wall.create", wall);
        let door =
            json!({"wall": 2, "position": 1000, "kind": "door", "width": 1000, "height": 2100});
        run(&mut session, "wall.opening", door);
        run(&mut session, "windows.create", json!({"opening": 2}));
        let opens = openers(&session, 2).into_iter().map(|own| own.1);
        let size = |own: [f64; 2]| (own[0], own[1]);
        let sizes = frames(&session, 2).into_iter().map(size);
        let mut all: Vec<_> = opens.zip(sizes).collect();
        all.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
        let expected = [
            ("turn", (620.0, 1685.0 - threshold)),
            ("fixed", (220.0, 1655.0 - threshold)),
            ("fixed", (970.0, 255.0)),
        ];
        assert_eq!(all, expected.map(|(opens, size)| (opens.to_owned(), size)));
        assert_no_clashes(&mut session);
    }
}

/// A timber of 100 x 160 from here to there along the framing of a sample, as high above the floor as this.
fn transom(session: &mut Session, [from, to]: [f64; 2], up: f64) {
    let transom = json!({"start": [from, -95, up + 50.0], "end": [to, -95, up + 50.0], "width": 160, "height": 100,
        "name": "Kämpfer"});
    let transom = made(&run(session, "beam.create", transom), "element");
    let low = session.place(transom).unwrap().low;
    let by = [from - low[0], -175.0 - low[1], up - low[2]];
    let to_wall = json!({"elements": [transom], "by": by});
    run(session, "modify.move", to_wall);
    assert_eq!(
        session.place(transom).unwrap().high,
        [to, -15.0, up + 100.0]
    );
}

/// A transom of 100 hangs 400 below the upper edge of its opening. In one of 1200 it leaves 700 below it. In one of 700
/// these are 200, too low for the smallest frame of 200 with its gaps of 45. The transom itself would fit there, so it is not
/// the reason that is given.
#[test]
fn a_field_that_gets_too_low_is_the_reason_of_a_refusal() {
    let mut session = real();
    let group = "Holzrahmen 160";
    let which = json!({"name": group, "situation": "window"});
    run(&mut session, "detail.sample", which);
    transom(&mut session, [900.0, 2100.0], 1600.0);
    run(&mut session, "detail.draw", json!({"name": group}));
    let wall = json!({"start": [0, 4000, 0], "end": [5000, 4000, 0], "details": group});
    run(&mut session, "wall.create", wall);
    let put = json!({"wall": 2, "position": 1000, "width": 1000, "height": 1200, "sill": 300});
    run(&mut session, "windows.create", put);
    assert_eq!(frames(&session, 2), [[970.0, 655.0], [970.0, 355.0]]);
    let lower = json!({"opening": 2, "height": 700});
    let error = run_err(&mut session, "wall.opening", lower);
    let said = "Öffnung 2, Feld zwischen den Hölzern: Fenster 2: Die Öffnung ist zu klein";
    assert!(
        matches!(&error, CommandError::Refused(message) if message.de.starts_with(said)),
        "{error:?}"
    );
}

/// What stands in an opening along the wall and up: number, kind and way of opening, and the left edge of the frame, its
/// lower edge, width and height.
fn standing(session: &Session, opening: u64) -> Vec<(u64, String, [f64; 4])> {
    let frames = session.elements().into_iter();
    let frames: Vec<u64> = frames
        .filter(|own| own.name == "Blendrahmen")
        .map(|own| own.id)
        .collect();
    let own = windows(session).into_iter();
    let own = own.filter(|window| window.params["opening"] == opening);
    let mut own: Vec<_> = own
        .map(|window| {
            let frame = window.elements.iter().filter(|id| frames.contains(id));
            let low = frame.map(|id| session.place(*id).unwrap().low);
            let low = low
                .reduce(|a, b| [a[0].min(b[0]), a[1], a[2].min(b[2])])
                .unwrap();
            let size =
                ["frame_width", "frame_height"].map(|name| window.params[name].as_f64().unwrap());
            let word = |name: &str| window.params[name].as_str().unwrap().to_owned();
            let whole = |value: f64| (value * 100.0).round() / 100.0;
            let place = [whole(low[0]), whole(low[2]), size[0], size[1]];
            (
                window.params["number"].as_u64().unwrap(),
                format!("{} {}", word("kind"), word("opens")),
                place,
            )
        })
        .collect();
    own.sort_by(|a, b| (a.2[0], a.2[1]).partial_cmp(&(b.2[0], b.2[1])).unwrap());
    own
}

/// A step: a command, what stands there after it, and what a note says.
type Step = (
    &'static str,
    Value,
    Vec<(u64, &'static str, [f64; 4])>,
    &'static str,
);

/// Does one step after the other in opening 2. After each no two windows stand in one field, there is no more than one
/// leaf, nothing clashes, and a window that is gone without having been taken away is named. Nothing is said twice, nor that
/// somebody moved a window, and where nothing is expected no field is said to be open.
fn assert_steps(session: &mut Session, what: &str, steps: Vec<Step>) {
    for (at, (command, params, expected, said)) in steps.into_iter().enumerate() {
        let what = format!("{what}, step {}: {command}", at + 1);
        let before = windows(session);
        let outcome = run(session, command, params);
        let expected = expected
            .into_iter()
            .map(|(number, kind, place)| (number, kind.to_owned(), place));
        assert_eq!(standing(session, 2), expected.collect::<Vec<_>>(), "{what}");
        let is_said = match said {
            "" => !says(&outcome, "offen"),
            _ => says(&outcome, said),
        };
        assert!(is_said, "{what}: {outcome:?}");
        let notes: BTreeSet<&String> = outcome.notes.iter().map(|note| &note.de).collect();
        assert_eq!(notes.len(), outcome.notes.len(), "{what}: {outcome:?}");
        assert!(!says(&outcome, "bleibt zwischen"), "{what}: {outcome:?}");
        let now = windows(session);
        let fields: BTreeSet<_> = now.iter().map(|own| own.params["field"].as_u64()).collect();
        assert_eq!(fields.len(), now.len(), "{what}");
        assert!(
            now.iter()
                .filter(|own| own.params["kind"] == "door")
                .count()
                < 2,
            "{what}"
        );
        if !["windows.delete", "edit.undo"].contains(&command) {
            for own in before
                .iter()
                .filter(|own| now.iter().all(|other| other.name != own.name))
            {
                let is_named =
                    |note: &Message| note.de.contains("Weggefallen") && note.de.contains(&own.name);
                assert!(
                    outcome.notes.iter().any(is_named),
                    "{what}, {}: {outcome:?}",
                    own.name
                );
            }
        }
        assert_no_clashes(session);
    }
}

/// Holds the timber of this name in the detail that was drawn last by the edge at the start or at the end of the wall,
/// as a wall along X has its left edge as seen from the room at its end.
fn hold(session: &mut Session, situation: &str, name: &str, along: &str) {
    let groups = session.detail_groups().into_iter();
    let mut details = groups
        .filter(|own| own.name.de == "Holzrahmen 160")
        .flat_map(|own| own.details);
    let detail = details
        .find(|own| own.situation == situation && own.is_usual)
        .unwrap();
    let part = detail
        .parts
        .iter()
        .find(|own| own.name == name)
        .unwrap()
        .part;
    let held =
        json!({"name": "Holzrahmen 160", "situation": situation, "part": part, "along": along});
    run(session, "detail.part", held);
}

/// Wall 2 with opening 2.
fn with_opening(session: &mut Session, opening: Value) {
    let wall = json!({"start": [0, 4000, 0], "end": [9000, 4000, 0], "details": "Holzrahmen 160"});
    run(session, "wall.create", wall);
    let mut opening = opening;
    opening["wall"] = json!(2);
    run(session, "wall.opening", opening);
}

/// Two posts of 100, held 400 and 900 before the end of an opening of 1200 high, 900 up.
fn with_two_posts() -> Session {
    let mut session = real();
    let group = "Holzrahmen 160";
    run(
        &mut session,
        "detail.sample",
        json!({"name": group, "situation": "window"}),
    );
    for (name, along) in [("Pfosten 1", 1100), ("Pfosten 2", 1600)] {
        let post = json!({"start": [along, -175, 900], "end": [along, -175, 2100], "width": 100, "height": 160, "name": name});
        run(&mut session, "beam.create", post);
    }
    run(
        &mut session,
        "detail.draw",
        json!({"name": group, "detail": "Dreiteilig"}),
    );
    for name in ["Pfosten 1", "Pfosten 2"] {
        hold(&mut session, "window", name, "near");
    }
    with_opening(
        &mut session,
        json!({"position": 1000, "width": 1700, "height": 1200, "sill": 900}),
    );
    session
}

/// Every window stays between its timbers, whatever becomes of the others. A frame is 2 * 15 narrower than its field and
/// 15 + 30 lower, a leaf 15 lower than its field. The fields are worked out in the comments on the steps.
#[test]
fn windows_stay_between_their_timbers() {
    let usual = |detail: &str| json!({"name": "Holzrahmen 160", "situation": "window", "detail": detail, "usual": true});
    let again = json!({"wall": 2, "details": "Holzrahmen 160"});
    let tilt = "window tilt_turn";
    let middle = (3, tilt, [1815.0, 930.0, 370.0, 1155.0]);
    let last = (4, tilt, [2315.0, 930.0, 370.0, 1155.0]);
    let steps: Vec<Step> = vec![
        // 1000 to 1700, 1800 to 2200 and 2300 to 2700.
        (
            "windows.create",
            json!({"opening": 2}),
            vec![(2, tilt, [1015.0, 930.0, 670.0, 1155.0]), middle, last],
            "in 3 Felder",
        ),
        // Seen from the other side of the wall the first field is at the other end: 1000 to 1400, 1500 to 1900 and 2000 to 2700.
        (
            "wall.edit",
            json!({"wall": 2, "side": "left"}),
            vec![
                (4, tilt, [1015.0, 930.0, 370.0, 1155.0]),
                (3, tilt, [1515.0, 930.0, 370.0, 1155.0]),
                (2, tilt, [2015.0, 930.0, 670.0, 1155.0]),
            ],
            "",
        ),
        (
            "edit.undo",
            json!({}),
            vec![(2, tilt, [1015.0, 930.0, 670.0, 1155.0]), middle, last],
            "",
        ),
        // The first post stands in front of the opening and its two studs of 60. What is left of the middle field, 1920 to 2200,
        // keeps its window.
        (
            "wall.opening",
            json!({"opening": 2, "position": 1920, "width": 780}),
            vec![(3, tilt, [1935.0, 930.0, 250.0, 1155.0]), last],
            "",
        ),
        (
            "edit.undo",
            json!({}),
            vec![(2, tilt, [1015.0, 930.0, 670.0, 1155.0]), middle, last],
            "",
        ),
        // 150 are left in front of the first post.
        (
            "wall.opening",
            json!({"opening": 2, "position": 1550, "width": 1150}),
            vec![middle, last],
            "150 × 1200 offen",
        ),
        ("windows.delete", json!({"windows": 3}), vec![last], ""),
        // 1275 to 2975 around the same middle. Both empty fields get a window, and the
        // number of the opening is free again: 1275 to 1975 and 2075 to 2475.
        (
            "windows.create",
            json!({"opening": 2, "width": 1700}),
            vec![
                (2, tilt, [1290.0, 930.0, 670.0, 1155.0]),
                (5, tilt, [2090.0, 930.0, 370.0, 1155.0]),
                (4, tilt, [2590.0, 930.0, 370.0, 1155.0]),
            ],
            "",
        ),
        ("edit.undo", json!({}), vec![last], ""),
        // The first field is there again and gets a window, the middle one stays empty.
        (
            "wall.opening",
            json!({"opening": 2, "position": 1000, "width": 1700}),
            vec![(2, tilt, [1015.0, 930.0, 670.0, 1155.0]), last],
            "",
        ),
        // 1275 to 2425 around the same middle: 150 in front of the first post again, the middle field from 1525 and the last one
        // from 2025.
        (
            "windows.create",
            json!({"opening": 2, "width": 1150}),
            vec![
                (5, tilt, [1540.0, 930.0, 370.0, 1155.0]),
                (4, tilt, [2040.0, 930.0, 370.0, 1155.0]),
            ],
            "150 × 1200 offen",
        ),
        (
            "edit.undo",
            json!({}),
            vec![(2, tilt, [1015.0, 930.0, 670.0, 1155.0]), last],
            "",
        ),
        ("edit.undo", json!({}), vec![last], ""),
        (
            "wall.opening",
            json!({"opening": 2, "height": 1100}),
            vec![(4, tilt, [2315.0, 930.0, 370.0, 1055.0])],
            "",
        ),
        // The first post stands in front of the opening and its two studs of 60. 1920 to 2200 is what is left of the middle
        // field, and it stays empty.
        (
            "wall.opening",
            json!({"opening": 2, "position": 1920, "width": 780}),
            vec![(4, tilt, [2315.0, 930.0, 370.0, 1055.0])],
            "",
        ),
        (
            "detail.rule",
            usual("Fenster"),
            vec![(4, tilt, [2315.0, 930.0, 370.0, 1055.0])],
            "",
        ),
        (
            "wall.edit",
            again.clone(),
            vec![(4, tilt, [1935.0, 930.0, 750.0, 1055.0])],
            "",
        ),
    ];
    assert_steps(&mut with_two_posts(), "posts", steps);
}

/// A group with the detail of both posts builds windows in with 20 at the sides. The other one gets another detail, without the
/// first post: 1000 to 2200 are one field then. The first window has it, as it stands at the edge of the opening still, and
/// the last one is where it was. When the wall gets the first group again, fields and gaps change at once: 700 - 2 * 20 and
/// 400 - 2 * 20 are the frames.
#[test]
fn a_group_changes_fields_and_gaps_at_once() {
    let tilt = "window tilt_turn";
    let mut session = with_two_posts();
    let (middle, last) = (
        (3, tilt, [1815.0, 930.0, 370.0, 1155.0]),
        (4, tilt, [2315.0, 930.0, 370.0, 1155.0]),
    );
    run(&mut session, "windows.create", json!({"opening": 2}));
    let steps: Vec<Step> = vec![(
        "windows.fit",
        json!({"windows": 2, "gap_sides": 20}),
        vec![(2, tilt, [1020.0, 930.0, 660.0, 1155.0]), middle, last],
        "",
    )];
    assert_steps(&mut session, "gaps", steps);
    run(
        &mut session,
        "detail.save",
        json!({"name": "Fuge", "wall": 2}),
    );
    let elements = session.elements().into_iter();
    let mut posts = elements
        .filter(|own| own.name == "Pfosten 1")
        .map(|own| own.id);
    let in_sample = json!({"elements": [posts.next().unwrap()]});
    run(&mut session, "edit.delete", in_sample);
    run(
        &mut session,
        "detail.draw",
        json!({"name": "Holzrahmen 160", "detail": "Zweiteilig"}),
    );
    let steps: Vec<Step> = vec![
        (
            "wall.edit",
            json!({"wall": 2, "details": "Holzrahmen 160"}),
            vec![(2, tilt, [1020.0, 930.0, 1160.0, 1155.0]), last],
            "",
        ),
        (
            "wall.edit",
            json!({"wall": 2, "details": "Fuge"}),
            vec![
                (2, tilt, [1020.0, 930.0, 660.0, 1155.0]),
                (5, tilt, [1820.0, 930.0, 360.0, 1155.0]),
                (4, tilt, [2320.0, 930.0, 360.0, 1155.0]),
            ],
            "in 3 Felder",
        ),
    ];
    assert_steps(&mut session, "groups", steps);
}

/// The detail of both posts is drawn on: the second one moves by 250 to 150 before the end of the opening, and a third one of 100
/// comes 525 before the end. That leaves 1000 to 1700, 1800 to 2075, 2175 to 2450 and a strip of 150. The last window goes with
/// its field, and the one in the new field does not get its number.
#[test]
fn a_window_that_goes_keeps_its_number_to_itself() {
    let tilt = "window tilt_turn";
    let mut session = with_two_posts();
    run(&mut session, "windows.create", json!({"opening": 2}));
    let elements = session.elements().into_iter();
    let mut posts = elements
        .filter(|own| own.name == "Pfosten 2")
        .map(|own| own.id);
    let aside = json!({"elements": [posts.next().unwrap()], "by": [250, 0, 0]});
    run(&mut session, "modify.move", aside);
    let post = json!({"start": [1475, -175, 900], "end": [1475, -175, 2100], "width": 100, "height": 160, "name": "Pfosten 3"});
    run(&mut session, "beam.create", post);
    run(
        &mut session,
        "detail.draw",
        json!({"name": "Holzrahmen 160", "detail": "Dreiteilig"}),
    );
    for name in ["Pfosten 2", "Pfosten 3"] {
        hold(&mut session, "window", name, "near");
    }
    let steps: Vec<Step> = vec![(
        "wall.edit",
        json!({"wall": 2, "details": "Holzrahmen 160"}),
        vec![
            (2, tilt, [1015.0, 930.0, 670.0, 1155.0]),
            (3, tilt, [1815.0, 930.0, 245.0, 1155.0]),
            (5, tilt, [2190.0, 930.0, 245.0, 1155.0]),
        ],
        "150 × 1200 offen",
    )];
    assert_steps(&mut session, "drawn on", steps);
}

/// The parts of a window that is none any more keep their room in the layers, and their weight in the element, when another
/// field gets too narrow, also if there is no other window.
#[test]
fn a_dissolved_window_keeps_its_room_beside_a_narrow_field() {
    let all = [vec![], vec![3], vec![3, 4]].map(|dissolved: Vec<u64>| {
        let mut session = with_two_posts();
        run(&mut session, "windows.create", json!({"opening": 2}));
        if dissolved.len() == 2 {
            run(&mut session, "windows.delete", json!({"windows": 2}));
        }
        for number in &dissolved {
            let own = windows(&session).into_iter();
            let own = own.filter(|own| own.params["number"] == *number);
            let own: Vec<u64> = own.flat_map(|own| own.elements).collect();
            run(
                &mut session,
                "construction.dissolve",
                json!({"elements": own}),
            );
        }
        run(
            &mut session,
            "wall.opening",
            json!({"opening": 2, "position": 1550, "width": 1150}),
        );
        let left: Vec<u64> = standing(&session, 2).iter().map(|own| own.0).collect();
        let mut expected = vec![3, 4];
        expected.retain(|number| !dissolved.contains(number));
        assert_eq!(left, expected);
        assert_no_clashes(&mut session);
        run(
            &mut session,
            "wall.joint",
            json!({"wall": 2, "position": 6250}),
        );
        let done = run(&mut session, "wall.divide", json!({"wall": 2}));
        let weight = done.value["elements"][0]["weight"].as_f64().unwrap();
        let sheets = ["Beplankung außen", "Beplankung innen"];
        let [outside, inside] = sheets.map(|name| volume(&mut session, name).round());
        [outside, inside, weight.round()]
    });
    assert_eq!([all[1], all[2]], [all[0]; 2]);
}

/// A post of 100, 500 from the start of a door 2100 high. The leaf keeps its number in the widest field.
#[test]
fn the_leaf_keeps_its_number_in_another_field() {
    let mut session = real();
    with_post(&mut session, "door", "Seitenteil", [1500.0, 0.0], 2100.0);
    hold(&mut session, "door", "Pfosten", "far");
    with_opening(
        &mut session,
        json!({"position": 1000, "kind": "door", "width": 1000, "height": 2100}),
    );
    let (leaf, pane, opened) = ("door turn", "window fixed", "window turn");
    let at_first = (2, leaf, [1015.0, 0.0, 470.0, 2085.0]);
    let steps: Vec<Step> = vec![
        // 1000 to 1500 and 1600 to 2000.
        (
            "windows.create",
            json!({"opening": 2, "name": "Eingang"}),
            vec![at_first, (3, pane, [1615.0, 30.0, 370.0, 2055.0])],
            "",
        ),
        ("windows.delete", json!({"windows": 3}), vec![at_first], ""),
        // 800 to 1300 and 1400 to 2200.
        (
            "windows.create",
            json!({"opening": 2, "width": 1400}),
            vec![
                (3, pane, [815.0, 30.0, 470.0, 2055.0]),
                (2, leaf, [1415.0, 0.0, 770.0, 2085.0]),
            ],
            "",
        ),
        // A side light that opens is built often. It goes on doing so in another field.
        (
            "windows.edit",
            json!({"windows": 3, "opens": "turn"}),
            vec![
                (3, opened, [815.0, 30.0, 470.0, 2055.0]),
                (2, leaf, [1415.0, 0.0, 770.0, 2085.0]),
            ],
            "",
        ),
        (
            "wall.opening",
            json!({"opening": 2, "position": 1000, "width": 1000}),
            vec![at_first, (3, opened, [1615.0, 30.0, 370.0, 2055.0])],
            "",
        ),
        (
            "wall.opening",
            json!({"opening": 2, "width": 750, "position": 1000}),
            vec![at_first],
            "150 × 2100 offen",
        ),
        (
            "edit.undo",
            json!({}),
            vec![at_first, (3, opened, [1615.0, 30.0, 370.0, 2055.0])],
            "",
        ),
    ];
    assert_steps(&mut session, "side light", steps);
}

/// A transom of 100, held 500 below the upper edge of a door 1000 wide. In one of 750 there are 150 below it: nobody goes
/// through there, and the light above it is none either.
#[test]
fn no_leaf_goes_into_the_light_above_a_door() {
    let mut session = real();
    let which = json!({"name": "Holzrahmen 160", "situation": "door"});
    run(&mut session, "detail.sample", which);
    transom(&mut session, [1000.0, 2000.0], 1500.0);
    run(
        &mut session,
        "detail.draw",
        json!({"name": "Holzrahmen 160"}),
    );
    with_opening(
        &mut session,
        json!({"position": 1000, "kind": "door", "width": 1000, "height": 2100}),
    );
    let light = |up: f64| (3, "window fixed", [1015.0, up, 970.0, 455.0]);
    let steps: Vec<Step> = vec![
        // 0 to 1500 and 1600 to 2100.
        (
            "windows.create",
            json!({"opening": 2}),
            vec![
                (2, "door turn", [1015.0, 0.0, 970.0, 1485.0]),
                light(1630.0),
            ],
            "",
        ),
        // 250 to 750.
        (
            "wall.opening",
            json!({"opening": 2, "height": 750}),
            vec![light(280.0)],
            "1000 × 150 offen",
        ),
        (
            "wall.opening",
            json!({"opening": 2, "height": 2100}),
            vec![
                (2, "door turn", [1015.0, 0.0, 970.0, 1485.0]),
                light(1630.0),
            ],
            "",
        ),
    ];
    assert_steps(&mut session, "transom", steps);
}

/// In an opening of 450 a post of 100 leaves 175 on both sides, too narrow for any window, and in one of 1300 x 180 the fields of
/// 600 are too low. No window is put in there, and those that are there go when their opening gets so small. A window that is
/// copied out from between timbers has no opening.
#[test]
fn what_has_no_field_is_said() {
    let mut session = real();
    with_post(
        &mut session,
        "window",
        "Zweiflügelig",
        [1450.0, 900.0],
        2100.0,
    );
    with_opening(
        &mut session,
        json!({"position": 1000, "width": 450, "height": 1200, "sill": 900}),
    );
    for (width, height, said) in [
        (1300, 180, "600 × 180, 600 × 180"),
        (450, 1200, "175 × 1200, 175 × 1200"),
        (1300, 1200, ""),
    ] {
        let size = json!({"opening": 2, "width": width, "height": height});
        run(&mut session, "wall.opening", size);
        if !said.is_empty() {
            for put in [json!({"opening": 2}), json!({"all": true, "wall": 2})] {
                let error = run_err(&mut session, "windows.create", put);
                assert!(
                    matches!(&error, CommandError::Refused(message) if message.de.contains(said)),
                    "{error:?}"
                );
            }
            // The opening of the sample has room for two.
            let outcome = run(&mut session, "windows.create", json!({"all": true}));
            assert!(
                says(&outcome, "Wand 2, Öffnung 2: kein Fenster. "),
                "{outcome:?}"
            );
            assert!(says(&outcome, said), "{outcome:?}");
            run(&mut session, "edit.undo", json!({}));
        }
    }
    run(&mut session, "windows.create", json!({"opening": 2}));
    let small = json!({"opening": 2, "width": 450});
    let outcome = run(&mut session, "wall.opening", small);
    assert!(windows(&session).is_empty());
    for said in [
        "Weggefallen: Fenster 2, Fenster 3",
        "175 × 1200, 175 × 1200 offen",
    ] {
        assert!(says(&outcome, said), "{outcome:?}");
    }
    run(&mut session, "edit.undo", json!({}));
    let own = windows(&session).remove(0).elements;
    let copy = json!({"elements": own, "by": [2500, 0, 0], "count": 1});
    let outcome = run(&mut session, "modify.copy", copy);
    let said =
        "Fenster 4 ist die Kopie eines Fensters zwischen Hölzern und hat keine eigene Öffnung";
    assert!(says(&outcome, said), "{outcome:?}");
}

/// Openings of 600 at 1200 and at 2700 of one wall and at 350 of another one get windows in openings of 1700 around their
/// middles: from 650 to 2350, from 2150 to 3850, which is 200 into the first one, and from 200 before the wall.
#[test]
fn openings_that_get_wider_are_filled_one_after_the_other() {
    let mut session = with_wall(json!({}));
    let other = json!({"start": [0, 9000, 0], "end": [5000, 9000, 0], "side": "left"});
    run(&mut session, "wall.create", other);
    for (wall, position) in [(1, 1200), (1, 2700), (2, 350)] {
        let opening =
            json!({"wall": wall, "position": position, "width": 600, "height": 1200, "sill": 900});
        run(&mut session, "wall.opening", opening);
    }
    let outcome = run(
        &mut session,
        "windows.create",
        json!({"all": true, "width": 1700}),
    );
    let filled: Vec<_> = windows(&session)
        .iter()
        .map(|own| own.params["opening"].clone())
        .collect();
    assert_eq!(filled, [json!(1)]);
    for said in [
        "Wand 1, Öffnung 2: kein Fenster. ",
        "Wand 2, Öffnung 3: kein Fenster. ",
    ] {
        assert!(says(&outcome, said), "{outcome:?}");
    }
    assert_eq!(openings(&session)[0].1[..2], [650.0, 1700.0]);
    assert_eq!(openings(&session)[1].1[..2], [2700.0, 600.0]);
}

/// The order for the joiner: 1000 - 2 * 15 wide and 1200 - 15 - 30 high for the windows, 885 - 2 * 15 by 2005 - 15 for the
/// door, which has no gap below. The third window is another one because of its hinges alone.
#[test]
fn equal_windows_stand_in_one_line_of_the_order() {
    let mut session = with_wall(json!({"end": [8000, 0, 0]}));
    for (position, more) in [
        (300, json!({})),
        (1800, json!({"hinge": "right"})),
        (3300, json!({})),
        (4800, json!({"opens": "fixed", "remark": "Milchglas"})),
    ] {
        let mut window = json!({"wall": 1, "position": position, "width": 1000});
        for (key, value) in more.as_object().unwrap() {
            window[key] = value.clone();
        }
        run(&mut session, "windows.create", window);
    }
    let door = json!({"wall": 1, "position": 6300, "kind": "door"});
    run(&mut session, "wall.opening", door);
    let door = json!({"opening": 5, "name": "Hauseingang"});
    run(&mut session, "windows.create", door);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("windows.csv");
    let list = json!({"path": path, "language": "de"});
    let outcome = run(&mut session, "list.windows", list);
    assert_eq!(outcome.value["lines"][0]["windows"], json!([1, 3]));
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    let expected = [
        "Position;Anzahl;Art;Rahmenbreite [mm];Rahmenhöhe [mm];Rahmendicke [mm];Material;Flügel;Öffnet;\
         Bänder von innen;Brüstungshöhe [mm];Öffnung Breite [mm];Öffnung Höhe [mm];Bemerkung",
        "\"F1, F3\";2;Fenster;970;1155;78;Holz;1;Dreh-Kipp;links;900;1000;1200;",
        "F2;1;Fenster;970;1155;78;Holz;1;Dreh-Kipp;rechts;900;1000;1200;",
        "F4;1;Fenster;970;1155;78;Holz;1;fest;;900;1000;1200;Milchglas",
        "Hauseingang;1;Haustür;855;1990;78;Holz;1;Drehen;links;0;885;2005;",
        "Σ;5;;;;;;;;;;;;",
    ];
    assert_eq!(lines, expected);
}

/// The columns for bars, threshold, glass and colours are there because somebody typed something in them; nobody wants a
/// colour inside.
const TERRACE: [&str; 4] = [
    "Position;Anzahl;Art;Rahmenbreite [mm];Rahmenhöhe [mm];Rahmendicke [mm];Material;Flügel;Öffnet;\
     Bänder von innen;Brüstungshöhe [mm];Öffnung Breite [mm];Öffnung Höhe [mm];Sprossen;Schwelle [mm];\
     Glas;Ug [W/(m²K)];Uw [W/(m²K)];Farbe außen;Bemerkung",
    "F2;1;Fenster;1170;1155;78;Holz;1;Dreh-Kipp;links;900;1200;1200;\
     \"2 × 3 Felder je Flügel (1 senkrecht, 2 waagerecht), 25 mm, glasteilend\";;;;;RAL 7016;",
    "T1;1;Terrassentür;3000;2200;78;Holz;2;\"Schieben, rechter Flügel beweglich\";;0;3030;2215;;20;\
     \"3-fach, Sicherheitsglas\";0,50;0,80;;",
    "Σ;2;;;;;;;;;;;;;;;;;;",
];

/// A sliding door with a frame of 3000 × 2200 and a window with 2 × 3 panes. Of the door, over its threshold of 20:
/// frame (3000 × 2200 - 2860 × 2110) × 78 = 44 101 200; leaves 1459.5 × 2102 with panes of 1309.5 × 1952 in them, each 37
/// deep, so 2 × 511 725 × 37 = 37 867 650. Of the window: frame (1170 × 1155 - 1030 × 1015) × 78 = 23 860 200; casement
/// (1022 × 1007 - 872 × 857) × 78 = 21 984 300; and between its six panes the bars 25 × 857 + 2 × 2 × 423.5 × 25 =
/// 63 775, times 78 = 4 974 450.
#[test]
fn a_sliding_door_and_bars_stay_through_turning_and_saving() {
    let mut session = with_wall(json!({"end": [8000, 0, 0]}));
    let opening =
        json!({"wall": 1, "position": 500, "width": 3030, "height": 2215, "kind": "door"});
    run(&mut session, "wall.opening", opening);
    let door = json!({"opening": 1, "opens": "slide", "hinge": "right",
        "glass": "3-fach", "ug": 0.5, "uw": 0.8, "safety": true});
    run(&mut session, "windows.create", door);
    let window = json!({"wall": 1, "position": 5000, "bars": "2x3", "bar_kind": "dividing",
        "colour_outside": "RAL 7016"});
    run(&mut session, "windows.create", window);

    let frames = 44_101_200.0 + 23_860_200.0;
    let casements = 37_867_650.0 + (1022.0 * 1007.0 - 872.0 * 857.0) * 78.0;
    let check = |session: &mut Session, what: &str| {
        for (name, wanted) in [
            ("Blendrahmen", frames),
            ("Flügel", casements),
            ("Sprosse", 4_974_450.0),
        ] {
            let is = volume(session, name);
            assert!(
                (is - wanted).abs() < 1.0,
                "{what}, {name}: {is} for {wanted}"
            );
        }
        assert_no_clashes(session);
    };
    let dir = tempfile::tempdir().unwrap();
    let list = |session: &mut Session| {
        let path = dir.path().join("windows.csv");
        let ask = json!({"path": path, "language": "de"});
        run(session, "list.windows", ask);
        let text = std::fs::read_to_string(path).unwrap();
        let text = text.trim_start_matches('\u{feff}').lines();
        text.map(str::to_owned).collect::<Vec<String>>()
    };
    check(&mut session, "new");
    assert_eq!(list(&mut session), TERRACE);
    // The wall looks to +Y, so the leaf on the right goes to -X, which is the left of the IFC door.
    let path = dir.path().join("door.ifc");
    run(&mut session, "file.export_ifc", json!({"path": path}));
    let ifc = std::fs::read_to_string(path).unwrap();
    assert!(ifc.contains(".SLIDING_TO_LEFT.") && !ifc.contains(".SLIDING_TO_RIGHT."));

    let all: Vec<u64> = session.elements().iter().map(|e| e.id).collect();
    let turn = json!({"elements": all, "axis": [0, 0, 1], "angle": 23_f64.to_radians()});
    run(&mut session, "modify.rotate", turn);
    check(&mut session, "turned");
    let path = dir.path().join("a.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let mut session = real();
    run(&mut session, "file.open", json!({"path": path}));
    check(&mut session, "opened");
    assert_eq!(list(&mut session), TERRACE);
    let english = run(&mut session, "list.windows", json!({"language": "en"}));
    let [window, door] = [0, 1].map(|line| &english.value["lines"][line]);
    assert_eq!(
        (&window["bars"], &window["bar_kind"]),
        (&json!("2x3"), &json!("dividing"))
    );
    assert_eq!(
        (&door["opens"], &door["hinge"]),
        (&json!("slide"), &json!("right"))
    );

    // Values stay with a wider opening: every pane is 100 / 2 wider.
    let wide = json!({"windows": 2, "width": 1300});
    run(&mut session, "windows.edit", wide);
    let bars = (25.0 * 857.0 + 2.0 * 2.0 * 473.5 * 25.0) * 78.0;
    let is = volume(&mut session, "Sprosse");
    assert!((is - bars).abs() < 1.0, "{is} for {bars}");
    run(&mut session, "edit.undo", json!({}));

    // Mirrored they are parts, as every window.
    let mirror = json!({"elements": all, "point": [0, 0, 0], "normal": [1, 0, 0]});
    run(&mut session, "modify.mirror", mirror);
    check(&mut session, "mirrored");
}

/// A door with panes keeps them, and a threshold of 20, in whatever way it opens, until somebody takes the threshold away.
/// The fixed light beside it is a window without one.
#[test]
fn a_terrace_door_stays_one_and_the_light_beside_it_is_none() {
    let mut session = real();
    with_post(&mut session, "door", "Seitenteil", [1650.0, 0.0], 2100.0);
    let wall = json!({"start": [0, 4000, 0], "end": [5000, 4000, 0], "details": "Holzrahmen 160"});
    run(&mut session, "wall.create", wall);
    let door = json!({"wall": 2, "position": 1000, "kind": "door", "width": 1700, "height": 2100});
    run(&mut session, "wall.opening", door);
    let slides = json!({"opening": 2, "opens": "slide", "bars": "2x2"});
    run(&mut session, "windows.create", slides);
    let mut doors = windows(&session).into_iter();
    let door = doors.find(|window| window.params["opens"] == "slide");
    let door = door.unwrap().params["number"].clone();
    let edits = [
        (json!({}), json!("2x2"), json!(20.0)),
        (json!({"opens": "turn"}), json!("2x2"), json!(20.0)),
        (json!({"opens": "fixed"}), json!("2x2"), json!(20.0)),
        (
            json!({"opens": "turn", "threshold": 0}),
            json!(null),
            json!(null),
        ),
    ];
    for (mut edit, bars, threshold) in edits {
        let said = edit.to_string();
        if edit != json!({}) {
            edit["windows"] = door.clone();
            run(&mut session, "windows.edit", edit);
        }
        let list = run(&mut session, "list.windows", json!({}));
        let lines = list.value["lines"].as_array().unwrap().iter();
        let lines = lines.map(|line| [&line["kind"], &line["bars"], &line["threshold"]]);
        let wanted = [
            [&json!("window"), &json!("2x2"), &json!(null)],
            [&json!("door"), &bars, &threshold],
        ];
        assert_eq!(lines.collect::<Vec<_>>(), wanted, "{said}");
    }
}

/// What nobody can build is refused with the reason, and what was typed before stays.
#[test]
fn odd_bars_and_leaves_are_refused_with_their_limits() {
    let mut session = with_wall(json!({}));
    let door = json!({"wall": 1, "position": 3000, "kind": "door"});
    run(&mut session, "wall.opening", door);
    run(&mut session, "windows.create", json!({"opening": 1}));
    run(
        &mut session,
        "windows.create",
        json!({"wall": 1, "position": 500, "bars": "300; 600,5/400"}),
    );
    let before = windows(&session);
    for (params, reason) in [
        (json!({"windows": 2, "bars": "50x50"}), "12"),
        (json!({"windows": 2, "bars": "2x"}), "2x3"),
        (json!({"windows": 2, "bars": "900"}), "872 × 857"),
        (json!({"windows": 2, "bar_width": 2000}), "100"),
        (json!({"windows": 2, "opens": "slide", "width": 330}), "630"),
        (json!({"windows": 2, "threshold": 500}), "100"),
        (json!({"windows": 2, "ug": 50}), "10"),
        (json!({"windows": 1, "bars": "2x3"}), "threshold=20"),
        (json!({"windows": 1, "bar_width": 30}), "bars=2x3"),
    ] {
        let error = run_err(&mut session, "windows.edit", params.clone());
        let said = format!("{error:?}");
        assert!(said.contains(reason), "{params}: {said}");
    }
    assert_eq!(windows(&session), before);
    assert_eq!(before[1].params["bars"], json!("300;600.5/400"));
    run(
        &mut session,
        "windows.edit",
        json!({"windows": 2, "bars": "keine"}),
    );
    assert!(session.elements().iter().all(|part| part.name != "Sprosse"));
}

/// In IFC the window is one thing with what the joiner brings, and boards and sills stand beside it. The machine gets
/// neither frame nor pane. On its sheet stand the gaps with the frame, 15 + 1170 + 15 and 30 + 1155 + 15, and its place in the
/// wall of 230: 97 behind the inner face, 78 for the frame, and 55 in front of it.
#[test]
fn a_window_goes_into_files_and_on_a_sheet() {
    let mut session = with_wall(json!({}));
    let put = json!({"wall": 1, "position": 1500, "leaves": 2, "remark": "Ug 0,7"});
    run(&mut session, "windows.create", put);
    let dir = tempfile::tempdir().unwrap();
    let mut written = |command: &str, name: &str, mut params: Value| {
        let path = dir.path().join(name);
        params["path"] = json!(path);
        session.wait_idle();
        let outcome = run(&mut session, command, params);
        (std::fs::read_to_string(path).unwrap(), outcome)
    };
    let (ifc, _) = written("file.export_ifc", "a.ifc", json!({}));
    let whole = ifc.lines().find(|line| line.contains("=IFCWINDOW("));
    let whole = whole.unwrap();
    assert!(whole.contains("'Fenster 1'"), "{whole}");
    let number = whole.split('=').next().unwrap();
    let parts = format!("$,$,$,{number},(");
    let parts = ifc.lines().find(|line| line.contains(&parts)).unwrap();
    // A frame, and two casements with their panes and one handle.
    assert_eq!(parts.matches('#').count() - 2, 6, "{parts}");
    assert!(ifc.contains("'Remark',$,IFCLABEL('Ug 0,7'),$)"));

    let (btlx, _) = written("file.export_btlx", "a.btlx", json!({"language": "de"}));
    assert!(btlx.contains("Keilbrett") && !btlx.contains("Blendrahmen"));

    let own = windows(&session).remove(0).elements;
    let written = |session: &mut Session, params: Value| {
        let path = dir.path().join("a.svg");
        // One part says which window it is.
        let mut all = json!({"path": path, "elements": [own[0]], "language": "de"});
        for (key, value) in params.as_object().unwrap() {
            all[key] = value.clone();
        }
        let outcome = run(session, "sheet.plan", all);
        (std::fs::read_to_string(path).unwrap(), outcome)
    };
    let (sheet, outcome) = written(&mut session, json!({"paper": "a2"}));
    let plan = &outcome.value["plans"][0];
    assert_eq!((&plan["views"], &plan["omitted"]), (&json!(3), &json!(0)));
    // To be made are six boards, two sills, the wedge and three blocks; six come from the joiner.
    assert_eq!(
        (&plan["name"], &plan["parts"], &plan["bought"]),
        (&json!("Fenster 1"), &json!(12), &json!(6))
    );
    for value in ["1170", "1155", "97", "78", "55"] {
        assert!(sheet.contains(&format!(">{value}<")), "{value} is missing");
    }
    // Its frame of "Holz" weighs as softwood, as at the crane, and nobody is asked for a density.
    assert!(!says(&outcome, "Holz"), "{:?}", outcome.notes);
    assert!(sheet.contains("Von innen") && sheet.contains("Laibungsbrett innen"));
    // The wall is around it, 250 on every side: 1200 + 2 * 250 on a sheet of 1 to 10. But its timbers belong to
    // another sheet.
    assert!(sheet.contains(">1:10<"));
    let heights = |path: &str| -> Vec<f64> {
        let points = path.split(['M', 'L']).skip(1);
        let heights = points.filter_map(|point| point.trim().split(' ').nth(1));
        heights.filter_map(|y| y.parse().ok()).collect()
    };
    let paths = sheet.split(" d=\"").skip(1);
    let mut paths = paths.map(|rest| heights(rest.split('"').next().unwrap()));
    let is_wall = |ys: &[f64]| (ys[0] - ys[1]).abs() > 169.9 && (ys[0] - ys[1]).abs() < 170.1;
    assert!(paths.any(|heights| heights.windows(2).any(is_wall)));
    assert!(!sheet.contains("Rähm") && !sheet.contains("Beplankung"));
    // The list of materials says how cut faces are filled, those of the wall around it too: as gypsum they get dots.
    let mut marks = sheet.matches("\"FILL\"").count();
    for (what, material) in [
        ("the studs around it", "C24"),
        ("frame and casement", "Holz"),
    ] {
        let row = json!({"name": material, "kind": "gypsum", "density": 420});
        run(&mut session, "material.set", row);
        let (dotted, _) = written(&mut session, json!({"paper": "a2"}));
        let more = dotted.matches("\"FILL\"").count();
        assert!(more > marks + 50, "{what}: {marks}, then {more}");
        marks = more;
    }
}

/// What the joiner brings is a sheet, a small part or a shutter in other programs, whichever way it runs, and never a
/// timber.
#[test]
fn a_handle_is_no_column() {
    let mut session = with_wall(json!({}));
    let put = json!({"wall": 1, "position": 1500});
    run(&mut session, "windows.create", put);
    let fit = json!({"windows": 1, "box_height": 200, "box_depth": 110});
    run(&mut session, "windows.fit", fit);
    session.wait_idle();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.ifc");
    run(&mut session, "file.export_ifc", json!({"path": path}));
    let file = std::fs::read_to_string(path).unwrap();
    for (name, expected) in [
        ("Griff", "IFCDISCRETEACCESSORY"),
        ("Rollladenkasten", "IFCSHADINGDEVICE"),
        ("Blendrahmen", "IFCPLATE"),
        ("Scheibe", "IFCPLATE"),
    ] {
        let name = format!("',$,'{name}',");
        let lines = file.lines().filter(|line| line.contains(&name));
        let classes = lines.filter_map(|line| line.split_once('=')?.1.split('(').next());
        assert_eq!(Vec::from_iter(classes), [expected], "{name}");
    }
}

/// The outer layers of the upper walls go down over the edge of the floor, also under a door. The door that comes into the
/// opening changes nothing there: at the sides and at the top the sheet reaches 25 over the frame, and it still covers
/// the floor below. So it gains 885 by 2005 less 835 by 1980.
#[test]
fn a_door_leaves_the_edge_of_the_floor_covered() {
    let mut session = real();
    let ring = [[0, 0], [6000, 0], [6000, 4000], [0, 4000]];
    for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let ends = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]});
        run(&mut session, "wall.create", ends);
    }
    run(&mut session, "floor.create", json!({}));
    run(&mut session, "wall.frame", json!({"over_floor": true}));
    run(&mut session, "wall.above", json!({}));
    let door = json!({"wall": 5, "position": 2000, "kind": "door"});
    run(&mut session, "wall.opening", door);
    let before = volume(&mut session, "Beplankung außen");
    run(&mut session, "windows.create", json!({"opening": 1}));
    let gained = volume(&mut session, "Beplankung außen") - before;
    let expected = (885.0 * 2005.0 - 835.0 * 1980.0) * 15.0;
    assert!((gained - expected).abs() < 10.0, "{gained} {expected}");
    assert_no_clashes(&mut session);

    // The door is in the storey of its wall.
    let of_wall = session.elements().into_iter().find(|e| e.group == "Wand 5");
    let name = json!({"elements": [of_wall.unwrap().id], "name": "OG"});
    run(&mut session, "storey.name", name);
    let door = windows(&session).remove(0).elements;
    let parts = session.elements().into_iter();
    let mut parts = parts.filter(|e| door.contains(&e.id));
    assert!(parts.all(|e| e.storey == "OG"));
}

/// A window has the number of its opening, whatever else was made before. The door is 1, so the windows are 2 and 3, and
/// a copy of the wall goes on with 4 to 6. Earlier versions counted windows by themselves: such a file has the
/// windows 1 and 2 in the openings 2 and 3, and what may mean two things there is asked and not guessed.
#[test]
fn openings_and_windows_have_one_counting() {
    let mut session = with_wall(json!({}));
    for (position, kind) in [(300, "door"), (1700, "window"), (3200, "window")] {
        let opening = json!({"wall": 1, "position": position, "kind": kind, "width": 1000});
        run(&mut session, "wall.opening", opening);
    }
    for opening in [2, 3] {
        // No number means two things in this drawing, so nothing is said of earlier versions.
        let outcome = run(&mut session, "windows.create", json!({"opening": opening}));
        assert!(!says(&outcome, "zählen gemeinsam"), "{outcome:?}");
    }
    let numbers = |session: &Session| {
        let own = windows(session).into_iter();
        let own =
            own.map(|c| [&c.params["number"], &c.params["opening"]].map(|n| n.as_u64().unwrap()));
        own.collect::<Vec<_>>()
    };
    assert_eq!(numbers(&session), [[2, 2], [3, 3]]);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let format = Format::new(&[]);
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    for own in document["constructions"].as_array_mut().unwrap() {
        if let Some(opening) = own["recipe"]["opening"].as_u64() {
            own["recipe"]["number"] = json!(opening - 1);
            // The keys of its parts have the number as well.
            let (now, then) = (format!("win{opening}/"), format!("win{}/", opening - 1));
            *own = serde_json::from_str(&own.to_string().replace(&now, &then)).unwrap();
        }
    }
    format.save(&path, &Package::new(document)).unwrap();

    let walls = session.elements().into_iter().map(|own| own.id);
    let copy = json!({"elements": walls.collect::<Vec<_>>(), "by": [0, 9000, 0]});
    run(&mut session, "modify.copy", copy);
    assert_eq!(numbers(&session)[2..], [[5, 5], [6, 6]]);
    run(
        &mut session,
        "wall.opening",
        json!({"opening": 2, "remove": true}),
    );
    assert_eq!(numbers(&session), [[3, 3], [5, 5], [6, 6]]);

    // A copy goes on with the openings 4 to 6. Before, its windows would have been 3 and 4. It is said once, and for
    // another drawing anew.
    let mut old = real();
    for _ in 0..2 {
        run(
            &mut old,
            "file.open",
            json!({"path": path, "discard": true}),
        );
        let all: Vec<u64> = old.elements().iter().map(|own| own.id).collect();
        for (along, is_told) in [(9000, true), (18000, false)] {
            let copy = json!({"elements": all, "by": [0, along, 0]});
            let outcome = run(&mut old, "modify.copy", copy);
            let told = "darum hat das neue Fenster oder die Tür die Nummer 5 und nicht 3 wie";
            assert_eq!(says(&outcome, told), is_told, "{outcome:?}");
        }
    }
    run(
        &mut old,
        "file.open",
        json!({"path": path, "discard": true}),
    );
    assert_eq!(numbers(&old), [[1, 2], [2, 3]]);
    let before = fingerprint(&old);
    let error = run_err(
        &mut old,
        "wall.opening",
        json!({"opening": 2, "remove": true}),
    );
    let CommandError::BadParameter { message, .. } = &error else {
        panic!("{error:?}");
    };
    for part in [
        "Fenster 2 steht in der Öffnung 3",
        "„fenster=2“ oder „fenster=1“",
    ] {
        assert!(message.de.contains(part), "{message:?}");
    }
    assert_eq!(fingerprint(&old), before);
    // The door has no window, so its number is taken, and it is said.
    let outcome = run(
        &mut old,
        "wall.opening",
        json!({"opening": 1, "width": 900}),
    );
    assert!(says(&outcome, "Gemeint ist die Öffnung 1"), "{outcome:?}");
    // The door goes, and typed again the line does not reach the window of that number.
    run(
        &mut old,
        "wall.opening",
        json!({"opening": 1, "remove": true}),
    );
    let before = fingerprint(&old);
    for params in [
        json!({"opening": 1, "remove": true}),
        json!({"opening": 1, "width": 800}),
    ] {
        let error = run_err(&mut old, "wall.opening", params);
        let CommandError::BadParameter { message, .. } = &error else {
            panic!("{error:?}");
        };
        let way = "Es gibt keine Öffnung 1. Fenster 1 steht in der Öffnung 2: „fenster=1“";
        assert_eq!(message.de, way);
        assert_eq!(fingerprint(&old), before);
    }
    run(
        &mut old,
        "wall.opening",
        json!({"window": 2, "remove": true}),
    );
    assert_eq!(numbers(&old), [[1, 2]]);
    // The largest number was 3, and it is free again.
    run(
        &mut old,
        "windows.create",
        json!({"wall": 1, "position": 3200}),
    );
    assert_eq!(numbers(&old), [[1, 2], [3, 3]]);
}

/// Glass and bars from the settings are for new windows. A house door has no pane to put them on, and `like` and what
/// is typed say it better. A frame of 270 has profiles narrower by 270 / 500, so its pane is 270 - 0.54 * 298 = 109 wide, too
/// narrow for two panes of 50 and a bar of 25: it stays without, and a note says so.
#[test]
fn usual_glass_and_bars_go_into_new_windows_only() {
    let mut session = with_wall(json!({"end": [9000, 0, 0]}));
    let window = |position: u32, more: Value| {
        let mut ask = json!({"wall": 1, "position": position});
        ask.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        ask
    };
    run(&mut session, "windows.create", window(500, json!({})));
    session.set_usual_window("VSG", "2x2");
    run(&mut session, "windows.create", window(2000, json!({})));
    let typed = window(3500, json!({"bars": "none", "glass": "ESG"}));
    run(&mut session, "windows.create", typed);
    run(
        &mut session,
        "wall.opening",
        window(5000, json!({"kind": "door"})),
    );
    run(&mut session, "windows.create", json!({"opening": 4}));
    let narrow = window(6500, json!({"width": 300}));
    let outcome = run(&mut session, "windows.create", narrow);
    assert!(
        says(
            &outcome,
            "Ohne Sprossen: Fenster 5. Die üblichen aus den Einstellungen, 2x2,"
        ),
        "{outcome:?}"
    );
    let list = run(&mut session, "list.windows", json!({"language": "en"}));
    let lines = list.value["lines"].as_array().unwrap().iter();
    let mut said: Vec<String> = lines
        .map(|line| format!("{} {}", line["glass"], line["bars"]))
        .collect();
    said.sort();
    let wanted = [
        r#""ESG" null"#,
        r#""VSG" "2x2""#,
        r#""VSG" null"#,
        "null null",
        "null null",
    ];
    assert_eq!(said, wanted);
    // One upright and two level ones beside it, on both faces of the pane.
    let bars = session.elements().into_iter();
    assert_eq!(bars.filter(|part| part.name == "Sprosse").count(), 6);
    // Another number of panes keeps the width of the bars.
    for change in [
        json!({"windows": 2, "bar_width": 40}),
        json!({"windows": 2, "bars": "2x3"}),
    ] {
        run(&mut session, "windows.edit", change);
    }
    assert_eq!(windows(&session)[1].params["bar_width"], json!(40.0));
    // More panes than any window can have.
    session.set_usual_window("", "50x50");
    let outcome = run(&mut session, "windows.create", window(7500, json!({})));
    assert!(says(&outcome, "50x50"), "{outcome:?}");
}

/// `tür alle` fills the doorways and `fenster alle` the window openings. What is taken out leaves its opening, and the
/// message says how that goes too.
#[test]
fn doors_go_into_all_doorways_and_their_openings_stay() {
    let mut session = with_wall(json!({}));
    for opening in [
        json!({"wall": 1, "position": 300, "kind": "door"}),
        json!({"wall": 1, "position": 1500}),
        json!({"wall": 1, "position": 3500, "kind": "door"}),
    ] {
        run(&mut session, "wall.opening", opening);
    }
    run(&mut session, "windows.create", json!({"all_doors": true}));
    let numbers = |session: &Session| {
        let own = windows(session).into_iter();
        own.map(|own| own.params["opening"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(numbers(&session), [1, 3]);
    let error = run_err(&mut session, "windows.create", json!({"all_doors": true}));
    assert!(format!("{error:?}").contains("Tür"), "{error:?}");

    let outcome = run(&mut session, "windows.delete", json!({"windows": [1, 3]}));
    assert!(windows(&session).is_empty());
    let stays =
        "Öffnungen 1, 3 bleiben in der Wand. „öffnung öffnung=1;3 entfernen=ja“ schließt sie.";
    assert!(says(&outcome, stays), "{outcome:?}");
    // The opening of the window is left.
    let next = outcome
        .notes
        .iter()
        .find_map(|note| note.next.as_deref())
        .unwrap();
    run(&mut session, next.id, Value::Object(next.params.clone()));
    assert_eq!(openings(&session).len(), 1);
}

/// A 100 mm post divides a 2100 × 1000 opening into two fields of 1 m².
/// Neither field describes the whole 2.10 m², not even when it is the only one filled.
#[test]
fn the_u_value_of_a_window_is_only_for_an_undivided_opening() {
    for divided in [false, true] {
        let mut s = real();
        let mut more = json!({});
        if divided {
            with_post(&mut s, "window", "Pair", [1450., 900.], 2100.);
            more["details"] = json!("Holzrahmen 160");
        }
        let corners = [[0, 4000, 0], [5200, 4000, 0], [5200, 8100, 0], [0, 8100, 0]];
        for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            more["start"] = json!(start);
            more["end"] = json!(end);
            more["height"] = json!(2500);
            run(&mut s, "wall.create", more.clone());
        }
        let id = if divided { 2 } else { 1 };
        run(
            &mut s,
            "windows.create",
            json!({"wall":id,"position":1200,"width":2100,"height":1000,"uw":1.1}),
        );
        let check = |s: &mut Session, expected: Value| {
            let name = format!("opening {id}");
            let env = run(s, "list.envelope", json!({})).value;
            let row = env["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["part"] == name)
                .unwrap();
            assert_eq!(row["net_m2"], 2.1);
            assert_eq!(row["u_value"], expected, "{row}");
            assert_eq!(
                env["missing"]["u_value"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(name)),
                expected.is_null()
            );
        };
        if !divided {
            check(&mut s, json!(1.1));
            continue;
        }
        run(&mut s, "windows.edit", json!({"windows":3,"uw":2.7}));
        run(&mut s, "wall.opening", json!({"opening":2,"position":1800}));
        check(&mut s, Value::Null);
        run(&mut s, "windows.delete", json!({"windows":2}));
        check(&mut s, Value::Null);
        run(&mut s, "windows.create", json!({"opening":2,"uw":1.1}));
        check(&mut s, Value::Null);
        run(&mut s, "envelope.set", json!({"opening":2,"u_value":"1.8"}));
        check(&mut s, json!(1.8));
    }
}
