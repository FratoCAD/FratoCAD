//! Shed dormers through the public interface, with their front and cheeks; volumes and clashes on the real
//! kernel. Where their timbers lie in the roof is measured in `frato-roof`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::f64::consts::FRAC_PI_4;
use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ElementView, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

/// 10 000 by 8000 at 45 degrees, gables at x = 0 and 10 000, side 1 at y = 0. The rafters reach 500 over
/// the eaves, and their upper edge is at 3000 over the edge of the house.
fn roof(session: &mut Session) {
    let outline = [[0, 0], [10_000, 0], [10_000, 8000], [0, 8000]].map(|[x, y]| [x, y, 3000]);
    let params = json!({"outline": outline, "pitch": FRAC_PI_4, "measure": "rafter"});
    run(session, "roof.create", params);
}

fn dormers(session: &Session) -> Vec<Value> {
    let mut all = session.constructions().into_iter();
    let params = all.find(|c| c.kind == "roof").unwrap().params;
    params["dormers"].as_array().unwrap().clone()
}

fn called(session: &Session, name: &str) -> Vec<ElementView> {
    let all = session.elements().into_iter();
    all.filter(|e| e.name == name).collect()
}

/// Its parts on the front and the cheeks, and its rafters.
fn own(session: &Session, dormer: u32) -> usize {
    let subgroup = format!("Gaube {dormer}");
    let all = session.elements().into_iter();
    all.filter(|e| e.subgroup == subgroup).count()
}

fn close(value: &Value, expected: f64, what: &str) {
    let value = value.as_f64().unwrap();
    assert!(
        (value - expected).abs() < 0.01,
        "{what}: {value}, not {expected}"
    );
}

/// 2400 wide, 1200 high in front, at 15 degrees, with its front 1000 behind the edge of the house: 1500 root 2
/// up the slope from the eaves.
#[test]
fn a_dormer_is_measured_changed_and_removed() {
    let (mut s, _) = Fake::session();
    let error = run_err(&mut s, "roof.dormer", json!({"side": 1}));
    assert!(error.to_string().contains("no roof yet"), "{error}");
    roof(&mut s);
    let whole = (drawn(&s), s.constructions());
    let root = 2.0_f64.sqrt();
    let tan = 15.0_f64.to_radians().tan();

    let new = json!({"side": 1, "position": 3800, "up": 1500.0 * root, "trimmer_joint": "none"});
    let outcome = run(&mut s, "roof.dormer", new);
    assert_eq!(outcome.value, json!({"dormer": 1, "roof": 1}));
    // Four header ends, six cut rafter ends and two inner shed rafters. No other notices.
    assert_eq!(outcome.notes.len(), 1);
    assert!(says(&outcome, "Wechsel ohne Verbindung: 12."));
    let dormer = dormers(&s)[0].clone();
    let depth = 1200.0 / (1.0 - tan);
    // Between the cheeks are 2160, less four studs of 60. The plate is 1066.51 high (see `frato-roof`): less
    // plates, the timber of the sill and a lintel of 160 that is 726.
    for (value, expected, what) in [
        (&dormer["place"][0], 5000.0, "x"),
        (&dormer["place"][1], 1000.0, "y"),
        (&dormer["foot"], 4000.0, "foot"),
        (&dormer["depth"], depth, "depth"),
        (&dormer["window"]["width"], 1920.0, "window"),
        (&dormer["window"]["height"], 720.0, "window"),
        (&dormer["window"]["sill"], 120.0, "sill"),
    ] {
        close(value, expected, what);
    }
    assert_eq!(called(&s, "Gaubensparren").len(), 4);
    assert_eq!(called(&s, "Sturz").len(), 2);

    // Side 1 is 10.8 by 4.5 root 2 = 68.731 and loses 2.4 by 1.63923 root 2 = 5.564. The dormer has a roof of 2.4
    // by 1.93923 / cos 15, runs along the roof on both sides for 1.63923 root 2, has two triangles of 1.2 by
    // 1.63923 as cheeks, and a front of 2.4 by 1.2 less the window.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.csv");
    let list = run(&mut s, "list.roof", json!({"path": path, "language": "de"}));
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().skip(1).collect();
    let expected = [
        "Dach 1;Dachfläche;Seite 1;1;;63,17;45,0",
        "Dach 1;Dachfläche;Seite 3;1;;68,73;45,0",
        "Dach 1;Dachfläche;Gaube 1;1;;4,82;15,0",
        "Dach 1;Traufe;;2;21,60;;",
        "Dach 1;Ortgang;;4;25,46;;",
        "Dach 1;First;;1;10,80;;",
        "Dach 1;Traufe;Gaube 1;1;2,40;;",
        "Dach 1;Ortgang;Gaube 1;2;4,02;;",
        "Dach 1;Knick;Gaube 1;1;2,40;;",
        "Dach 1;Wandanschluss;Gaube 1;3;7,04;;",
        "Dach 1;Wangen;Gaube 1;2;;1,97;",
        "Dach 1;Front;Gaube 1;1;;1,50;",
        "Σ;Dachfläche;;;;136,72;",
    ];
    assert_eq!(lines, expected);
    close(&list.value["area_m2"], 136.7162, "area");
    let slopes = list.value["surfaces"].as_array().unwrap();
    assert_eq!(slopes.len(), 3);
    assert_eq!(slopes[2]["dormer"], 1);
    let pitch = 15_f64.to_radians();
    close(&slopes[2]["pitch"], pitch, "shed pitch");
    close(
        &slopes[2]["area_m2"],
        2.4 * (depth + 300.) / 1000. / pitch.cos(),
        "shed area",
    );
    close(&list.value["lengths"]["eaves"], 21_600.0 + 2400.0, "eaves");

    // Said by the ends of its front, whichever comes first, it is the same.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((drawn(&s), s.constructions()), whole);
    let ends = json!({"from": [6200, 1000, 0], "to": [3800, 1000, 0]});
    run(&mut s, "roof.dormer", ends);
    let again = dormers(&s)[0].clone();
    for name in ["position", "up", "depth", "width", "foot"] {
        close(&again[name], dormer[name].as_f64().unwrap(), name);
    }

    // What is not given stays, and so do the numbers of its parts.
    let post = called(&s, "Gaubensparren")[0].id;
    let oak = json!({"elements": [post], "material": "D30"});
    run(&mut s, "edit.attributes", oak);
    let change = json!({"dormer": 1, "height": 1100, "up": 1400.0 * root, "window_width": 1000});
    run(&mut s, "roof.dormer", change);
    let now = dormers(&s)[0].clone();
    close(&now["place"][1], 900.0, "further down");
    close(&now["place"][0], 5000.0, "not aside");
    close(&now["depth"], 1100.0 / (1.0 - tan), "depth");
    // The window is as high as fits still.
    close(&now["window"]["width"], 1000.0, "window");
    close(&now["window"]["height"], 620.0, "window");
    let oak = called(&s, "Gaubensparren").into_iter();
    assert_eq!(oak.filter(|e| e.material == "D30").count(), 1);

    // At 45 degrees the same 1400 * sqrt(2) along either slope is 1400 in plan
    // from the eaves at y = 8500 and -500. The centre of the slope is elsewhere.
    for (side, y) in [(3, 7100.), (1, 900.)] {
        run(
            &mut s,
            "roof.dormer",
            json!({"dormer":1, "side":side, "position":3800}),
        );
        close(
            &dormers(&s)[0]["place"][1],
            y,
            "same distance from the eaves",
        );
    }

    // A second one at the other side, and the roof changes under both.
    let second = json!({"side": 3, "width": 1200, "window": false, "double": false});
    let outcome = run(&mut s, "roof.dormer", second);
    assert_eq!(outcome.value["dormer"], 2);
    assert_eq!(dormers(&s)[1]["window"], json!(null));
    let places = |s: &Session| -> Vec<Value> {
        dormers(s)
            .iter()
            .map(|dormer| dormer["place"].clone())
            .collect()
    };
    let before = places(&s);
    run(&mut s, "roof.edit", json!({"pitch": 0.75, "overhang": 600}));
    assert_eq!(places(&s), before);
    close(
        &dormers(&s)[0]["depth"],
        1100.0 / (0.75_f64.tan() - tan),
        "depth",
    );
    let refused = run_err(&mut s, "roof.edit", json!({"pitch": 0.5})).to_string();
    assert!(refused.contains("over the ridge"), "{refused}");
    // One with a pitch of its own does not get flatter with the roof.
    let given = json!({"dormer": 1, "pitch": 15.0_f64.to_radians()});
    run(&mut s, "roof.dormer", given);
    let error = run_err(&mut s, "roof.edit", json!({"pitch": 0.3})).to_string();
    assert!(error.contains("dormer 1 has to be flatter"), "{error}");
    run(&mut s, "edit.undo", json!({}));

    // One value for its place leaves the other as it is.
    run(
        &mut s,
        "roof.dormer",
        json!({"dormer": 2, "position": 1500}),
    );
    run(&mut s, "roof.dormer", json!({"dormer": 2, "up": 1000}));
    let place = dormers(&s)[1].clone();
    close(&place["position"], 1500.0, "position");
    close(&place["up"], 1000.0, "up");

    // Without timbers it still has to fit.
    run(&mut s, "roof.frame", json!({"timbers": false}));
    assert!(s.elements().is_empty());
    assert_eq!(
        s.scene().outlines.len(),
        2 + 2,
        "the roofs of both are drawn"
    );
    let error = run_err(&mut s, "roof.dormer", json!({"dormer": 1, "height": 3000}));
    assert!(error.to_string().contains("over the ridge"), "{error}");
    run(&mut s, "edit.undo", json!({}));

    let remove = json!({"dormer": 1, "remove": true});
    run(&mut s, "roof.dormer", remove);
    assert_eq!((own(&s, 1), dormers(&s).len()), (0, 1));
    assert!(own(&s, 2) > 0);
    run(&mut s, "roof.dormer", json!({"dormer": 2, "remove": true}));
    run(
        &mut s,
        "roof.edit",
        json!({"pitch": FRAC_PI_4, "overhang": 500}),
    );
    let sizes = |all: Vec<ElementView>| -> Vec<(String, i64)> {
        let mut all: Vec<_> = all
            .into_iter()
            .map(|e| (e.name, (e.length * 100.0).round() as i64))
            .collect();
        all.sort();
        all
    };
    assert_eq!(
        sizes(s.elements()),
        sizes(whole.0),
        "the roof is whole again"
    );

    // What is taken out of a dormer by hand is there in the next one with its number.
    let bare = json!({"side": 1, "window": false});
    run(&mut s, "roof.dormer", bare.clone());
    let full = own(&s, 1);
    let parts = ["Gaubensparren", "Rähm"].map(|name| called(&s, name)[0].id);
    run(&mut s, "edit.delete", json!({"elements": parts}));
    assert_eq!(own(&s, 1), full - 2);
    run(&mut s, "roof.dormer", json!({"dormer": 1, "remove": true}));
    run(&mut s, "roof.dormer", bare);
    assert_eq!(own(&s, 1), full);
    run(&mut s, "roof.dormer", json!({"dormer": 1, "remove": true}));

    for (params, part) in [
        (json!({}), "say where the dormer goes"),
        (json!({"from": [1000, 1000, 0]}), "both ends of the front"),
        (json!({"position": 100}), "on which side"),
        (json!({"side": 2}), "no roof surface rises"),
        (json!({"at": [1000, 9000, 0]}), "no roof surface over"),
        (json!({"at": [900, 1000, 0]}), "needs at least 1320 mm"),
        (json!({"dormer": 5, "up": 100}), "no dormer 5"),
        (json!({"remove": true}), "say which dormer"),
        (json!({"side": 1, "layers": "panel 15"}), "layer of studs"),
        (
            json!({"side": 1, "window_width": 1930}),
            "can be 1920 mm wide and 726 mm high",
        ),
        (json!({"side": 1, "sill": 60}), "The window does not fit"),
        (
            json!({"side": 1, "pitch": 0.8}),
            "dormer 1 has to be flatter",
        ),
        // 500 / (1 - tan 15) = 683 deep, and 720 of build-up before the cheeks begin.
        (
            json!({"side": 1, "height": 500, "layers": "panel 600; studs 120"}),
            "cheeks of dormer 1 would be only 683 mm long",
        ),
        // At the front of a cheek the rafters take 165.64, the plates 60 / cos 15 and 60 √2, and the least stud is 100:
        // 412.6.
        (json!({"side": 1, "height": 300}), "at least 413 mm high"),
    ] {
        let error = run_err(&mut s, "roof.dormer", params).to_string();
        assert!(error.contains(part), "{error}");
    }
    // Too low for a window nobody asked for.
    let outcome = run(&mut s, "roof.dormer", json!({"side": 1, "height": 600}));
    assert!(says(&outcome, "kein Platz für ein Fenster"), "{outcome:?}");
}

/// Raising side 3 by 4000 puts the ridge at (8000 + 4000) / 2 = 6000.
/// Its slope is only 2000 * sqrt(2) = 2828 mm long. At 5000 the front
/// would be back on side 1, where the whole dormer would fit.
#[test]
fn the_dormer_must_stay_on_the_requested_slope() {
    let (mut s, _) = Fake::session();
    let outline = [[0, 0, 0], [10000, 0, 0], [10000, 8000, 0], [0, 8000, 0]];
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"height":2500,"pitch":FRAC_PI_4,"shape":"gable","overhang":0,"verge":300}),
    );
    run(&mut s, "roof.edit", json!({"side":3,"height":6500}));
    run(
        &mut s,
        "roof.dormer",
        json!({"side":1,"position":3000,"up":5000,"width":1500,"height":900,"pitch":15_f64.to_radians()}),
    );
    let before = (drawn(&s), s.constructions());
    for (params, kept) in [
        (json!({"dormer":1,"side":3}), true),
        (json!({"dormer":1,"side":3,"up":5000}), false),
    ] {
        let error = run_err(&mut s, "roof.dormer", params).to_string();
        assert!(
            error.contains("side 3") && error.contains("2828"),
            "{error}"
        );
        assert_eq!(error.contains("kept"), kept, "{error}");
        assert_eq!((drawn(&s), s.constructions()), before);
    }
}

/// The rafters of the dormer above on the real kernel, 80 by 160: 165.644 high in a plumb cut. Their underside
/// is 1034.356 over the foot of the front, meets the roof 1412.96 behind that, and the header 1639.23 + 130.64
/// behind it, whose face leans by 45 degrees.
#[test]
fn dormers_fit_together_on_the_real_kernel() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    roof(&mut s);
    // These volumes describe the notches and plumb cuts before any screw bores.
    let new = json!({"at": [5000, 1000, 0], "layers": "platte 12.5; ständer 120; platte 15; konterlattung 40", "trimmer_joint":"none"});
    run(&mut s, "roof.dormer", new);
    let (tan, cos) = {
        let pitch = 15.0_f64.to_radians();
        (pitch.tan(), pitch.cos())
    };
    let (depth, plumb) = (1200.0 / (1.0 - tan), 160.0 / cos);
    let meets = (1200.0 - plumb) / (1.0 - tan);
    let outer = plumb * (300.0 + meets) + plumb * (depth - meets) / 2.0;
    let leans = plumb / (1.0 + tan);
    // The notch over the front is 120 long and 120 tan 15 high.
    let notch = 120.0 * 120.0 * tan / 2.0;
    let inner = plumb * (300.0 + depth) + plumb * leans / 2.0 - notch;
    let mut volumes: Vec<f64> = Vec::new();
    for rafter in called(&s, "Gaubensparren") {
        volumes.push(wood(&mut s, rafter.id).0 / 80.0);
    }
    volumes.sort_by(f64::total_cmp);
    for (volume, expected) in volumes.iter().zip([outer, outer, inner, inner]) {
        assert!((volume - expected).abs() < 1.0, "{volume}, not {expected}");
    }

    // The outer sheets of a cheek reach up to the roof of the dormer, and 15 before the studs of the front to
    // cover the edge of its sheets. The sheets of the front end 55 tan 15 below the underside of the rafters,
    // which fall to the outside.
    let cheek = (1200.0 + 15.0 * (1.0 - tan)).powi(2) / (2.0 * (1.0 - tan));
    let front = 2400.0 * (1200.0 - plumb - 55.0 * tan) - 1920.0 * 720.0;
    let mut sheets = 0.0;
    for sheet in called(&s, "Beplankung außen") {
        sheets += wood(&mut s, sheet.id).0 / 15.0;
        // Along the wall. Below the window a sheet may be as low as the parapet.
        assert!(sheet.length >= 300.0, "a strip of {}", sheet.length);
    }
    let expected = 2.0 * cheek + front;
    assert!((sheets - expected).abs() < 1.0, "{sheets}, not {expected}");

    let found = |s: &mut Session| {
        s.wait_idle();
        run(s, "model.check", json!({})).value["findings"].clone()
    };
    assert_eq!(found(&mut s), json!([]));
    // One rafter under each cheek; a narrow one beside a window, whose rafters are wider than its studs; and
    // one on the other side with a purlin under its front.
    run(
        &mut s,
        "roof.dormer",
        json!({"dormer": 1, "double": false, "at": [3000, 900, 0]}),
    );
    let narrow = json!({"at": [7500, 500, 0], "width": 1000, "height": 900, "pitch": 0.1,
        "rafter_width": 80, "rafter_height": 120, "layers": "ständer 60"});
    run(&mut s, "roof.dormer", narrow);
    run(
        &mut s,
        "roof.opening",
        json!({"at": [5500, 1500, 0], "width": 700}),
    );
    run(
        &mut s,
        "roof.frame",
        json!({"middle_purlins": "3800", "double": ["headers"]}),
    );
    run(
        &mut s,
        "roof.dormer",
        json!({"side": 3, "up": 1700, "width": 3000}),
    );
    assert_eq!(dormers(&s).len(), 3);
    assert_eq!(found(&mut s), json!([]));
}

/// On 45 degrees a gable and a shed as usual, with 45 and 15 degrees, and gables with 38 and with 45 that somebody typed.
#[test]
fn a_dormer_goes_along_with_the_pitch_unless_it_has_its_own() {
    let (mut s, _) = Fake::session();
    let outline = [[0, 0], [14_000, 0], [14_000, 8000], [0, 8000]].map(|[x, y]| [x, y, 3000]);
    run(
        &mut s,
        "roof.create",
        json!({"outline": outline, "pitch": FRAC_PI_4, "measure": "rafter"}),
    );
    let rad = |degrees: f64| degrees.to_radians();
    for (x, more) in [
        (1800, json!({"kind": "gable"})),
        (5000, json!({"kind": "gable", "pitch": rad(38.0)})),
        (8200, json!({})),
        (11_400, json!({"kind": "gable", "pitch": rad(45.0)})),
    ] {
        let mut new = json!({"at": [x, 1000, 0], "width": 1600, "height": 1000});
        let more = more.as_object().unwrap().clone();
        new.as_object_mut().unwrap().extend(more);
        run(&mut s, "roof.dormer", new);
    }
    let pitches = |s: &Session| -> Vec<f64> {
        let all = dormers(s).into_iter();
        all.map(|own| (own["pitch"].as_f64().unwrap().to_degrees() * 1e6).round() / 1e6)
            .collect()
    };
    let stay = "Gauben mit eigener Neigung behalten sie: Gaube 2 (38,0°), Gaube 4 (45,0°)";
    for (change, expected, is_said) in [
        (json!({"pitch": rad(42.0)}), [42.0, 38.0, 15.0, 45.0], true),
        (json!({"overhang": 600}), [42.0, 38.0, 15.0, 45.0], false),
        // As steep as the roof up to 45 degrees.
        (json!({"pitch": rad(50.0)}), [45.0, 38.0, 15.0, 45.0], true),
    ] {
        let outcome = run(&mut s, "roof.edit", change);
        assert_eq!(pitches(&s), expected);
        assert_eq!(says(&outcome, stay), is_said, "{outcome:?}");
    }
}

// The opening in the front of the dormer is 2160 less four studs of 60 wide, 1920, and 720 high, as above. The two roof
// windows are of one size and one pitch and stand in one line, the chimney is nobody's window.
#[test]
fn windows_in_roofs_are_in_the_list_for_the_joiner() {
    let (mut s, _) = Fake::session();
    roof(&mut s);
    let dormer = json!({"side": 1, "position": 3800, "up": 1500.0 * 2.0_f64.sqrt()});
    run(&mut s, "roof.dormer", dormer);
    for (kind, position) in [("window", 2000), ("window", 6000), ("chimney", 8000)] {
        let opening = json!({"kind": kind, "side": 3, "position": position, "up": 2000,
            "width": 780, "length": 1180});
        run(&mut s, "roof.opening", opening);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("windows.csv");
    let list = json!({"path": path, "language": "de"});
    let done = run(&mut s, "list.windows", list);
    let kinds: Vec<&Value> = done.value["lines"].as_array().unwrap().iter().collect();
    assert_eq!(kinds.len(), 2);
    assert_eq!(
        (&kinds[0]["kind"], &kinds[1]["kind"]),
        (&json!("dormer_window"), &json!("roof_window"))
    );
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().skip(1).collect();
    let expected = [
        "\"Dach 1, Gaube 1\";1;Gaubenfenster;;;;;;;;;1920;720;\"Maß der Öffnung, Rahmenmaß mit dem Tischler abstimmen\"",
        "\"Dach 1, Fenster 1; Dach 1, Fenster 2\";2;Dachfenster;;;;;;;;;780;1180;\"Öffnung in der Dachfläche, Höhe in der Schräge, Neigung 45°\"",
        "Σ;3;;;;;;;;;;;;",
    ];
    assert_eq!(lines, expected);
}

/// The rafters of the roof are 80 by 200. Under a shed of 15 on 45 degrees that is 200 cos 30 = 173, so 160 high; 240 give 207, so 200.
/// What somebody gave of the section stays, the rest goes along, also in a drawing that was saved in between.
#[test]
fn a_measure_of_the_rafters_that_nobody_gave_is_that_of_the_roof() {
    let (mut s, _) = Fake::session();
    roof(&mut s);
    for (x, more) in [
        (1800, json!({})),
        (5000, json!({"rafter_width": 60})),
        (8200, json!({"kind": "gable", "rafter_height": 140})),
    ] {
        let mut new = json!({"at": [x, 1500, 0], "width": 1600});
        let more = more.as_object().unwrap().clone();
        new.as_object_mut().unwrap().extend(more);
        run(&mut s, "roof.dormer", new);
    }
    let sections = |s: &Session| {
        [1, 2, 3].map(|dormer| {
            let all = called(s, "Gaubensparren").into_iter();
            let mut own = all.filter(|e| e.subgroup == format!("Gaube {dormer}"));
            let own = own.next().unwrap();
            [own.width, own.height]
        })
    };
    assert_eq!(sections(&s), [[80.0, 160.0], [60.0, 160.0], [80.0, 140.0]]);
    let folder = std::env::temp_dir().join(format!("frato-dormers-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("own.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut opened, _) = Fake::session();
    run(&mut opened, "file.open", json!({"path": path}));
    std::fs::remove_dir_all(&folder).unwrap();
    for session in [&mut s, &mut opened] {
        let thicker = json!({"rafter_width": 100, "rafter_height": 240});
        run(session, "roof.frame", thicker);
        assert_eq!(
            sections(session),
            [[100.0, 200.0], [60.0, 200.0], [100.0, 140.0]]
        );
    }
}
