//! Dormers with a gable or a hipped roof through the public interface: their measures by hand (`docs/specs/dormers.md`,
//! section 10), changes from one kind to another, and all kinds on the real kernel.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_4, SQRT_2};
use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ElementView};
use frato_geom::DVec3;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// 10 000 by 8000, gables at x = 0 and 10 000, side 1 at y = 0. The rafters reach 500 over the eaves and 400
/// over the gables, and their upper edge is at 3000 over the edge of the house.
fn roof(session: &mut Session, pitch: f64) {
    let outline = [[0, 0], [10_000, 0], [10_000, 8000], [0, 8000]].map(|[x, y]| [x, y, 3000]);
    let params = json!({"outline": outline, "pitch": pitch, "measure": "rafter"});
    run(session, "roof.create", params);
}

fn called(session: &Session, name: &str) -> Vec<ElementView> {
    let all = session.elements().into_iter();
    all.filter(|e| e.name == name).collect()
}

fn dormers(session: &Session) -> Vec<Value> {
    let mut all = session.constructions().into_iter();
    let params = all.find(|c| c.kind == "roof").unwrap().params;
    params["dormers"].as_array().unwrap().clone()
}

fn close(value: &Value, expected: f64, what: &str) {
    let value = value.as_f64().unwrap();
    assert!(
        (value - expected).abs() < 0.01,
        "{what}: {value}, not {expected}"
    );
}

/// The rows of the list for the roofer that are about the first side, a dormer, or everything.
fn listed(session: &mut Session, count: usize) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.csv");
    let list = run(
        session,
        "list.roof",
        json!({"path": path, "language": "de"}),
    )
    .value;
    let surfaces = list["surfaces"].as_array().unwrap();
    let slopes = surfaces.iter().filter(|row| row["dormer"] == 1);
    assert_eq!(slopes.clone().count(), count);
    for slope in slopes.clone() {
        close(&slope["pitch"], FRAC_PI_4, "dormer pitch");
    }
    let area = |row: &Value| row["area_m2"].as_f64().unwrap();
    // Turning the front into a hip redistributes the same area among three slopes.
    close(&json!(slopes.map(area).sum::<f64>()), 8.27, "dormer");
    let total = surfaces.iter().map(area).sum::<f64>();
    close(&json!(total), 139.63, "total");
    assert!((total - area(&list)).abs() < 1e-9);
    let text = std::fs::read_to_string(path).unwrap();
    let rows = text.lines().skip(1);
    let rows = rows.filter(|row| {
        ["Seite 1;", "Gaube", "Σ"]
            .iter()
            .any(|word| row.contains(word))
    });
    rows.map(|row| row.replace("Dach 1;", "")).collect()
}

/// 2400 wide and 1200 high on 45 degrees, with its front 1000 behind the edge of the house.
#[test]
fn a_dormer_changes_its_kind() {
    let (mut s, _) = Fake::session();
    roof(&mut s, FRAC_PI_4);
    let new = json!({"kind": "gable", "side": 1, "position": 3800, "up": 1500.0 * SQRT_2});
    run(&mut s, "roof.dormer", new);
    let gable = dormers(&s)[0].clone();
    // The underside of the rafters is 1200 - 200 √2 = 917.16 over the outer face of the cheeks. The ends of the
    // lintel are 180 inside of that, and the slanting plate is 60 √2 high there: with 160 of lintel and the usual
    // sill of 120 there are 732 left.
    for (value, expected, what) in [
        (&gable["pitch"], FRAC_PI_4, "as steep as the roof"),
        (&gable["depth"], 1200.0, "depth"),
        (&gable["tip"], 2400.0, "tip"),
        (&gable["side_overhang"], 300.0, "over the cheeks"),
        (&gable["window"]["width"], 1920.0, "window"),
        (&gable["window"]["height"], 730.0, "window"),
    ] {
        close(value, expected, what);
    }
    // The side of 68.731 loses 6.109. Two surfaces of 4.137, and a front of 4.32 less 1.92 by 0.73.
    let expected = [
        "Dachfläche;Seite 1;1;;62,62;45,0",
        "Dachfläche;Gaube 1;2;;8,27;45,0",
        "Traufe;Gaube 1;2;2,40;;",
        "Ortgang;Gaube 1;2;4,24;;",
        "First;Gaube 1;1;2,70;;",
        "Kehle;Gaube 1;2;5,20;;",
        "Wandanschluss;Gaube 1;3;5,79;;",
        "Wangen;Gaube 1;2;;1,44;",
        "Front;Gaube 1;1;;2,92;",
        "Σ;Dachfläche;;;;139,63;",
    ];
    assert_eq!(listed(&mut s, 2), expected);
    let before = (s.elements(), s.constructions());

    // Under a hip the lintel stays below the level plate: 1200 - 160 √2 - 60 are 913.73 up to the foot purlin, less
    // 60, 160 and 120 that is 573.
    run(&mut s, "roof.dormer", json!({"dormer": 1, "kind": "hip"}));
    close(&dormers(&s)[0]["window"]["height"], 570.0, "window");
    let expected = [
        "Dachfläche;Seite 1;1;;62,62;45,0",
        "Dachfläche;Gaube 1;3;;8,27;45,0",
        "Traufe;Gaube 1;3;5,40;;",
        "First;Gaube 1;1;1,20;;",
        "Grat;Gaube 1;2;5,20;;",
        "Kehle;Gaube 1;2;5,20;;",
        "Wandanschluss;Gaube 1;3;5,79;;",
        "Wangen;Gaube 1;2;;1,44;",
        "Front;Gaube 1;1;;1,79;",
        "Σ;Dachfläche;;;;139,63;",
    ];
    assert_eq!(listed(&mut s, 3), expected);

    // A shed is flatter by itself, and a gable gets its pitch back. The place stays.
    run(&mut s, "roof.dormer", json!({"dormer": 1, "kind": "shed"}));
    let shed = dormers(&s)[0].clone();
    close(&shed["pitch"], 15_f64.to_radians(), "pitch of a shed");
    assert_eq!(shed["place"], gable["place"]);
    run(&mut s, "roof.dormer", json!({"dormer": 1, "kind": "gable"}));
    assert_eq!(dormers(&s)[0], gable);
    let sizes = |s: &Session| -> Vec<(String, String, i64)> {
        let all = s.elements().into_iter();
        let all = all.map(|e| (e.subgroup, e.name, (e.length * 10.0).round() as i64));
        let mut all: Vec<_> = all.collect();
        all.sort();
        all
    };
    let again = sizes(&s);
    for _ in 0..3 {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!((s.elements(), s.constructions()), before);
    assert_eq!(sizes(&s), again);

    // What does not go leaves everything as it was.
    for (params, part) in [
        (
            json!({"dormer": 1, "kind": "shed", "side_overhang": 100}),
            "a shed dormer ends with its cheeks",
        ),
        (
            json!({"dormer": 1, "kind": "shed", "pitch": 0.7}),
            "has to be flatter",
        ),
        (json!({"dormer": 1, "pitch": 1.4}), "5 to 75 degrees"),
        (
            json!({"dormer": 1, "up": 3500}),
            "over the ridge of the main roof",
        ),
        (
            json!({"dormer": 1, "height": 1800, "layers": "panel 1600; studs 120"}),
            "between the cheeks",
        ),
        (
            json!({"dormer": 1, "window_height": 740}),
            "1920 mm wide and 732 mm high",
        ),
    ] {
        let error = run_err(&mut s, "roof.dormer", params).to_string();
        assert!(error.contains(part), "{error}");
        assert_eq!((s.elements(), s.constructions()), before);
    }

    // It goes along with the roof and follows its pitch: 1200 / tan 40.
    let parts: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    run(
        &mut s,
        "modify.move",
        json!({"elements": parts, "by": [500, 0, 250]}),
    );
    let moved = dormers(&s)[0].clone();
    close(&moved["place"][0], 5500.0, "moved");
    close(&moved["foot"], 4250.0, "lifted");
    let pitch = 40_f64.to_radians();
    run(&mut s, "roof.edit", json!({"pitch": pitch}));
    close(&dormers(&s)[0]["depth"], 1200.0 / pitch.tan(), "depth");
    // What was done by hand to a rafter of the dormer stays, and goes along with its front.
    let rafter = s
        .elements()
        .into_iter()
        .find(|e| e.name == "Gaubensparren")
        .unwrap();
    let oak = json!({"elements": [rafter.id], "material": "D30"});
    run(&mut s, "edit.attributes", oak);
    let place = |s: &mut Session| {
        s.wait_idle();
        let scene = s.scene();
        let mut items = scene.items.iter();
        let item = items.find(|item| item.id == rafter.id).unwrap();
        item.frame.origin()
    };
    let was = place(&mut s);
    let along = json!({"elements": [rafter.id], "by": [30, 0, 0]});
    run(&mut s, "modify.move", along);
    let aside = json!({"dormer": 1, "position": 4000});
    run(&mut s, "roof.dormer", aside);
    let gone = place(&mut s) - was;
    assert!(gone.distance(DVec3::new(230.0, 0.0, 0.0)) < 0.01, "{gone}");
    run(&mut s, "roof.dormer", json!({"dormer": 1, "height": 1300}));
    let oak = s.elements().into_iter().filter(|e| e.material == "D30");
    assert_eq!(oak.count(), 1);
}

/// The cladding of the front and the cheeks of a gable dormer on the real kernel. In front the underside of the rafters goes
/// from 917.16 at the cheeks to 2117.16 under the ridge, whose board ends at 2120. Over the cheeks, 120 wide, the
/// foot purlins stand out through the cladding, and that ends 913.73 high there. Beside the cheeks it ends 15
/// lower than at their studs and begins 15 before those of the front.
#[test]
fn the_front_of_a_gable_dormer_goes_up_to_its_roof() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    roof(&mut s, FRAC_PI_4);
    run(
        &mut s,
        "roof.dormer",
        json!({"kind": "gable", "at": [5000, 1000, 0]}),
    );
    let mut sheets = 0.0;
    for sheet in s
        .elements()
        .into_iter()
        .filter(|e| e.name == "Beplankung außen")
    {
        sheets += wood(&mut s, sheet.id).0 / 15.0;
    }
    let under = 1200.0 - 200.0 * SQRT_2;
    let slopes = 2.0 * 1080.0 * (under + 1200.0 - 540.0);
    let front = slopes + 2.0 * 120.0 * (1200.0 - 160.0 * SQRT_2 - 60.0) - 1920.0 * 730.0;
    let expected = front + under * under;
    assert!((sheets - expected).abs() < 1.0, "{sheets}, not {expected}");

    // With 50 overhang the verge rafter stands in the plane of the boards, outside of 45 of panel and battens. The board that
    // closes the corner is 40 wide, from 5 to 45 beyond the studs, which end at x = 6000. Its upper edge falls with
    // the rafter, 45 degrees, so by 40.
    let mut s = Session::new(Arc::new(KernelGeometry));
    roof(&mut s, FRAC_PI_4);
    let layers = "ständer 120; platte 15; lattung 30; schalung 24";
    let dormer = json!({"kind": "gable", "at": [5000, 1000, 0], "width": 2000, "overhang": 50, "layers": layers});
    run(&mut s, "roof.dormer", dormer);
    let boards = called(&s, "Schalung").into_iter();
    let boards: Vec<_> = boards.map(|board| wood(&mut s, board.id).1).collect();
    let top = |corners: &BTreeSet<[i64; 3]>, x: i64| {
        let at = corners.iter().filter(|corner| corner[0] == x);
        at.map(|corner| corner[2]).max()
    };
    let mut falls = boards
        .iter()
        .filter_map(|board| Some(top(board, 600_500)? - top(board, 604_500)?));
    assert_eq!((falls.next(), falls.next()), (Some(4000), None));
    let found = run(&mut s, "model.check", json!({"find": ["overlap"]}));
    assert_eq!(found.value["findings"], json!([]));
}

fn all_kinds(pitch: f64, is_double: bool) {
    let mut s = Session::new(Arc::new(KernelGeometry));
    roof(&mut s, pitch.to_radians());
    // On a flat roof a dormer reaches far up.
    let (height, width, y) = if pitch < 30.0 {
        (850, 1500, 0)
    } else {
        (1300, 2000, 700)
    };
    for (kind, x) in [("shed", 1700), ("gable", 5000), ("hip", 8300)] {
        let height = if kind == "shed" && pitch < 30.0 {
            650
        } else {
            height
        };
        let new = json!({"kind": kind, "at": [x, y, 0], "width": width, "height": height,
            "double": is_double, "layers": "platte 12.5; ständer 120; platte 15; lattung 30"});
        run(&mut s, "roof.dormer", new);
    }
    let found = |s: &mut Session, what: &str| {
        s.wait_idle();
        let check = run(s, "model.check", json!({})).value["findings"].clone();
        assert_eq!(check, json!([]), "{pitch} degrees, {what}");
    };
    found(&mut s, "bare");
    let laid = run(&mut s, "roof.layers", json!({"build_up": "insulated"}));
    // Both sides of a dormer have one gauge and are named once.
    let notes = laid.notes.iter().map(|note| &note.de);
    let notes: Vec<_> = notes.filter(|de| de.starts_with("Lattung")).collect();
    let named = |name: &str| {
        notes
            .iter()
            .map(|note| note.matches(name).count())
            .sum::<usize>()
    };
    assert_eq!(["Gaube 1", "Gaube 2"].map(named), [1, 1], "{notes:?}");
    found(&mut s, "with layers");
}

#[test]
fn all_kinds_fit_on_a_flat_roof() {
    all_kinds(25.0, true);
}

#[test]
fn all_kinds_fit_on_a_usual_roof() {
    all_kinds(45.0, false);
}

#[test]
fn all_kinds_fit_on_a_steep_roof() {
    all_kinds(60.0, true);
}

/// 14 000 by 10 000 on 45 degrees.
fn long_roof(session: &mut Session) {
    let outline = [[0, 0], [14_000, 0], [14_000, 10_000], [0, 10_000]].map(|[x, y]| [x, y, 3000]);
    let params = json!({"outline": outline, "pitch": FRAC_PI_4, "measure": "rafter"});
    run(session, "roof.create", params);
}

fn clashes(session: &mut Session) -> Value {
    session.wait_idle();
    run(session, "model.check", json!({})).value["findings"].clone()
}

/// The steeper the rafters, the deeper their underside lies at the face of the wall. Over a corner that must not come
/// into the plates of the walls.
#[test]
fn hip_rafters_leave_the_plates_whole_at_every_pitch() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    long_roof(&mut s);
    for (x, pitch, width) in [
        (1600, 30.0_f64, 1800),
        (4300, 45.0, 1800),
        (7000, 52.0, 1800),
        (9700, 60.0, 1800),
        (12_400, 75.0, 1200),
    ] {
        let new =
            json!({"kind": "hip", "at": [x, 600, 0], "pitch": pitch.to_radians(), "width": width});
        run(&mut s, "roof.dormer", new);
    }
    assert_eq!(clashes(&mut s), json!([]), "bare");
    run(&mut s, "roof.layers", json!({"build_up": "insulated"}));
    assert_eq!(clashes(&mut s), json!([]), "with layers");
}

/// Their eaves meet at 3000 from middle to middle. The layers end square to the roof, so the 85 of them stand out by
/// 85 sin 45 on both sides: 3120.2.
#[test]
fn dormers_beside_each_other_leave_room_for_their_layers() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    long_roof(&mut s);
    let gable = |x: i32| json!({"kind": "gable", "at": [x, 600, 0]});
    run(&mut s, "roof.dormer", gable(4000));
    run(&mut s, "roof.dormer", gable(7000));
    let layers = json!({"build_up": "insulated"});
    let error = run_err(&mut s, "roof.layers", layers.clone()).to_string();
    assert!(error.contains("at least 3121 mm"), "{error}");
    run(
        &mut s,
        "roof.dormer",
        json!({"dormer": 2, "at": [7121, 600, 0]}),
    );
    run(&mut s, "roof.layers", layers);
    assert_eq!(clashes(&mut s), json!([]));
    let nearer = json!({"dormer": 2, "at": [7118, 600, 0]});
    let error = run_err(&mut s, "roof.dormer", nearer).to_string();
    assert!(error.contains("at least 3121 mm"), "{error}");
}

/// On 45 degrees the rafters over the notch take 160 √2 of the front, the foot purlin and the plate of the cheek 60 each, the
/// slanting plate at its foot 60 √2, and the least stud is 100: 220 + 220 √2 = 531.1.
#[test]
fn a_front_that_is_too_low_names_the_least_height() {
    let (mut s, _) = Fake::session();
    roof(&mut s, FRAC_PI_4);
    for (kind, low) in [("gable", 400), ("hip", 531)] {
        let new = |height: i32| json!({"kind": kind, "at": [5000, 700, 0], "height": height});
        let error = run_err(&mut s, "roof.dormer", new(low)).to_string();
        assert!(error.contains("at least 532 mm"), "{kind}: {error}");
        run(&mut s, "roof.dormer", new(532));
        run(&mut s, "edit.undo", json!({}));
    }
}

/// Two elements share the rafter at their joint, and one counter batten in its middle. What the next one lays along the
/// valley of the dormer begins beside it. And of the rafter that a chimney cuts and the one that closes its side,
/// 27.4 further on, only one has a counter batten.
#[test]
fn counter_battens_of_two_elements_lie_beside_each_other() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let outline = [[0, 0], [12_000, 0], [12_000, 8000], [0, 8000]].map(|[x, y]| [x, y, 0]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": FRAC_PI_4, "spacing": 700});
    run(&mut s, "roof.create", roof);
    run(&mut s, "roof.layers", json!({"build_up": "tiles"}));
    let dormer = json!({"side": 1, "kind": "gable", "position": 4000, "width": 1600, "height": 1000, "up": 900,
        "double": false, "side_overhang": 60});
    run(&mut s, "roof.dormer", dormer);
    let chimney = json!({"side": 1, "kind": "chimney", "position": 3050, "up": 900, "width": 500, "length": 500});
    run(&mut s, "roof.opening", chimney);
    let divide = json!({"widest": 2500, "rafters": "shared"});
    run(&mut s, "roof.divide", divide);
    assert_eq!(clashes(&mut s), json!([]));
}
