//! Side roofs that end at a main roof, through the public interface; volumes and clashes on the real kernel.
//! Where they meet and how their timbers are cut is measured in `frato-roof`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::f64::consts::{FRAC_PI_4, SQRT_2};
use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ElementView, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

/// A roof at 45 degrees over a rectangle, whose rafters are 3000 high over the walls, with the ridge along the
/// longer side.
fn roof(session: &mut Session, [x0, y0]: [i32; 2], [x1, y1]: [i32; 2], more: &Value) {
    let outline = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|[x, y]| [x, y, 3000]);
    let mut params = json!({"outline": outline, "pitch": FRAC_PI_4, "measure": "rafter"});
    let params_of = params.as_object_mut().unwrap();
    params_of.extend(more.as_object().unwrap().clone());
    run(session, "roof.create", params);
}

/// 10 000 by 8000 with the ridge along X, and a wing 4000 wide and 5000 long before its side at y = 0.
fn house_and_wing(session: &mut Session) {
    roof(session, [0, 0], [10_000, 8000], &json!({}));
    roof(session, [3000, -5000], [7000, 0], &json!({}));
}

fn plan_of(session: &Session, number: u32) -> Value {
    let all = session.constructions().into_iter();
    let mut all = all.filter(|c| c.kind == "roof").map(|c| c.params);
    all.find(|params| params["number"] == number).unwrap()
}

fn parts_of(session: &Session, number: u32) -> Vec<u64> {
    let all = session.constructions().into_iter();
    let mut all = all.filter(|c| c.kind == "roof");
    let own = all.find(|c| c.params["number"] == number).unwrap();
    own.elements
}

fn called(session: &Session, name: &str) -> Vec<ElementView> {
    let all = session.elements().into_iter();
    all.filter(|e| e.name == name).collect()
}

/// The length of the valleys of roof 2, in metres.
fn valleys(session: &Session) -> f64 {
    let lengths = plan_of(session, 2)["lengths"].clone();
    lengths["valley"].as_f64().unwrap_or(0.0) / 1000.0
}

fn close(value: f64, expected: f64, what: &str) {
    assert!(
        (value - expected).abs() < 1e-4 * expected.abs().max(1.0),
        "{what}: {value}, not {expected}"
    );
}

/// Names and lengths of all parts.
fn sizes(session: &Session) -> Vec<(String, i64)> {
    let all = session.elements().into_iter();
    let mut all: Vec<_> = all
        .map(|e| (e.name, (e.length * 100.0).round() as i64))
        .collect();
    all.sort();
    all
}

/// The ridge of the wing is 2000 above the walls and meets the main roof 2000 behind them. Both valleys begin where
/// the eaves meet, 500 before the walls, and are 2500 root 3 long.
#[test]
fn a_wing_follows_the_house_it_ends_at() {
    let (mut s, _) = Fake::session();
    roof(&mut s, [0, 0], [10_000, 8000], &json!({}));
    let error = run_err(&mut s, "roof.join", json!({}));
    assert!(error.to_string().contains("Two roofs"), "{error}");
    roof(&mut s, [3000, -5000], [7000, 0], &json!({}));
    let parted = sizes(&s);

    let outcome = run(&mut s, "roof.join", json!({}));
    let values = ["roof", "main", "side"].map(|name| outcome.value[name].clone());
    assert_eq!(values, [json!(2), json!(1), json!(3)]);
    assert!(says(
        &outcome,
        "Auf dem Hauptdach enden und brauchen dort ein Auflager, etwa einen Pfosten: 1 Firstpfette."
    ));
    let root = 3.0_f64.sqrt();
    close(valleys(&s), 5.0 * root, "both valleys");
    let join = json!([{"roof": 1, "side": 3, "board": {"thickness": 40.0}, "meets": true}]);
    assert_eq!(plan_of(&s, 2)["joins"], join);
    assert_eq!(plan_of(&s, 1)["side_roofs"], json!([2]));
    assert_eq!(called(&s, "Kehlbohle").len(), 2);

    // What one sees is measured. The front of the house is 10.8 by 4.5 root 2 = 68.73 and loses 5 by 2.5 / 2 of
    // root 2 = 8.84; a surface of the wing is 2.5 root 2 wide, and 4.9 long at the eaves and 7.4 at the ridge.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.csv");
    run(&mut s, "list.roof", json!({"path": path, "language": "de"}));
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().skip(1).collect();
    let expected = [
        "Dach 1;Dachfläche;Seite 1;1;;59,89;45,0",
        "Dach 1;Dachfläche;Seite 3;1;;68,73;45,0",
        "Dach 1;Traufe;;3;16,60;;",
        "Dach 1;Ortgang;;4;25,46;;",
        "Dach 1;First;;1;10,80;;",
        "Dach 2;Dachfläche;Seite 2;1;;21,74;45,0",
        "Dach 2;Dachfläche;Seite 4;1;;21,74;45,0",
        "Dach 2;Traufe;;2;9,80;;",
        "Dach 2;Ortgang;;2;7,07;;",
        "Dach 2;First;;1;7,40;;",
        "Dach 2;Kehle;;2;8,66;;",
        "Σ;Dachfläche;;;;172,11;",
    ];
    assert_eq!(lines, expected);

    // Every change works the join out anew. Aside it stays the same. 500 higher the eaves of the wing meet the
    // house at its walls and the ridge 2500 behind them.
    let wing = parts_of(&s, 2);
    let aside = json!({"elements": wing, "by": [1200, 0, 0]});
    run(&mut s, "modify.move", aside);
    close(valleys(&s), 5.0 * root, "aside");
    let up = json!({"elements": parts_of(&s, 2), "by": [0, 0, 500]});
    run(&mut s, "modify.move", up);
    close(valleys(&s), 5.0 * root, "higher");
    // The house 300 further away: the valleys only move.
    let away = json!({"elements": parts_of(&s, 1), "by": [0, 300, 0]});
    run(&mut s, "modify.move", away);
    close(valleys(&s), 5.0 * root, "further away");
    // Half as steep the ridge is 1000 + 500 above the walls of the house, which it meets 1500 behind them; the
    // eaves are 250 below their wall and 250 above that of the house, which they meet 250 behind it.
    let edit = |pitch: f64| json!({"roof": 2, "pitch": pitch, "height": 3500, "measure": "rafter"});
    run(&mut s, "roof.edit", edit(0.5_f64.atan()));
    let valley = (2.5_f64.powi(2) + 2.0 * 1.25_f64.powi(2)).sqrt();
    close(valleys(&s), 2.0 * valley, "flatter");

    // Too high or too far away it ends at its own side again, and says why. The join waits.
    let steep = run(&mut s, "roof.edit", edit(1.2));
    assert!(says(&steep, "höher als das Hauptdach"), "{steep:?}");
    assert_eq!((valleys(&s), called(&s, "Kehlbohle").len()), (0.0, 0));
    assert_eq!(plan_of(&s, 2)["joins"][0]["meets"], json!(false));
    assert_eq!(plan_of(&s, 1)["side_roofs"], json!([]));
    let again = run(&mut s, "roof.edit", edit(FRAC_PI_4));
    assert!(says(&again, "Dach 2 endet wieder an Dach 1"), "{again:?}");
    close(valleys(&s), 5.0 * root, "again");

    // The boards are changed by the same command, and what is not said stays.
    let boards = |s: &Session| -> Vec<Vec<f64>> {
        let boards = called(s, "Kehlbohle").into_iter();
        boards.map(|e| vec![e.width, e.height]).collect()
    };
    run(&mut s, "roof.join", json!({"width": 200}));
    run(
        &mut s,
        "roof.join",
        json!({"roof": 2, "main": 1, "thickness": 60}),
    );
    assert_eq!(boards(&s), vec![vec![200.0, 60.0]; 2]);
    run(&mut s, "roof.join", json!({"thickness": 0}));
    assert!(boards(&s).is_empty());
    for _ in 0..9 {
        run(&mut s, "edit.undo", json!({}));
    }
    close(valleys(&s), 5.0 * root, "undone");

    // Without the main roof the wing is what it was; so it is when they are parted.
    let gone = run(&mut s, "roof.delete", json!({"roof": 1}));
    assert!(says(&gone, "Das Hauptdach von Dach 2 ist weg"), "{gone:?}");
    assert_eq!(plan_of(&s, 2)["joins"], json!([]));
    run(&mut s, "edit.undo", json!({}));
    run(
        &mut s,
        "roof.join",
        json!({"roof": 2, "main": 1, "remove": true}),
    );
    assert_eq!(sizes(&s), parted);
    let error = run_err(&mut s, "roof.join", json!({"remove": true}));
    assert!(error.to_string().contains("no roof that is meant"));
}

/// Copies of both belong to each other, a copy of the wing alone ends at the same house, and plain parts are made of
/// both or of none.
#[test]
fn copies_of_joined_roofs_are_joined() {
    let (mut s, _) = Fake::session();
    house_and_wing(&mut s);
    run(&mut s, "roof.join", json!({}));
    let own = |s: &Session, number: u32| plan_of(s, number)["joins"][0]["roof"].clone();
    let whole = sizes(&s);
    let both = [parts_of(&s, 1), parts_of(&s, 2)].concat();
    let copy = json!({"elements": both, "by": [30_000, 0, 0]});
    let outcome = run(&mut s, "modify.copy", copy);
    assert_eq!(s.constructions().len(), 4, "{outcome:?}");
    let twice = whole.iter().flat_map(|size| [size.clone(), size.clone()]);
    assert_eq!(sizes(&s), twice.collect::<Vec<_>>());
    let numbers: Vec<u32> = (3..=4).collect();
    let (main, wing) = match own(&s, 3).is_null() {
        true => (3, 4),
        false => (4, 3),
    };
    assert!(numbers.contains(&main));
    assert_eq!((own(&s, 2), own(&s, wing)), (json!(1), json!(main)));
    run(&mut s, "edit.undo", json!({}));

    // One so near the first that both would lie in the same place.
    let wing = parts_of(&s, 2);
    let near = json!({"elements": wing, "by": [3000, 0, 0]});
    run(&mut s, "modify.copy", near);
    let meets = [2, 3].map(|number| plan_of(&s, number)["joins"][0]["meets"].clone());
    assert_eq!(meets, [json!(true), json!(false)]);
    // As soon as the first one makes room it ends there too.
    let aside = json!({"elements": parts_of(&s, 2), "by": [-3000, 0, 0]});
    let outcome = run(&mut s, "modify.move", aside);
    assert!(
        says(&outcome, "Dach 3 endet wieder an Dach 1"),
        "{outcome:?}"
    );
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));

    let one = json!({"elements": [parts_of(&s, 2)[0]]});
    run(&mut s, "construction.dissolve", one);
    assert_eq!((s.constructions().len(), sizes(&s)), (0, whole));
}

/// Which roof ends at which one, and what does not go.
#[test]
fn roofs_that_do_not_fit_are_not_joined() {
    let (mut s, _) = Fake::session();
    house_and_wing(&mut s);
    // Further along the house, 6000 wide: as high as the house at 45 degrees with 8000 it is not, but it stands
    // 1000 past its end.
    roof(&mut s, [5000, 8000], [11_000, 15_000], &json!({}));
    for (params, part) in [
        (json!({}), "Choose timbers of two roofs"),
        (json!({"roof": 7}), "no roof 7"),
        (json!({"roof": 1, "main": 2}), "higher than the main roof"),
        (json!({"roof": 3, "main": 1}), "past the end of the wall"),
        (
            json!({"roof": 2, "main": 1, "side": 2}),
            "side 2 cannot end",
        ),
        (
            json!({"roof": 2, "main": 1, "thickness": 500}),
            "valley board",
        ),
    ] {
        let error = run_err(&mut s, "roof.join", params).to_string();
        assert!(error.contains(part), "{error}");
    }
    let before = s.constructions();
    let window = json!({"roof": 1, "side": 1, "position": 4500, "up": 2000});
    run(&mut s, "roof.opening", window);
    let error = run_err(&mut s, "roof.join", json!({"roof": 2, "main": 1}));
    assert!(
        error.to_string().contains("lies under the side roof"),
        "{error}"
    );
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.constructions(), before);

    // Four roofs around a court, each ending at the next one: the last would close the ring.
    let (mut s, _) = Fake::session();
    for (from, to) in [
        ([0, 0], [10_000, 4000]),
        ([10_000, 0], [14_000, 10_000]),
        ([4000, 10_000], [14_000, 14_000]),
        ([0, 4000], [4000, 14_000]),
    ] {
        roof(&mut s, from, to, &json!({}));
    }
    for (own, main) in [(1, 2), (2, 3), (3, 4)] {
        run(&mut s, "roof.join", json!({"roof": own, "main": main}));
    }
    let error = run_err(&mut s, "roof.join", json!({"roof": 4, "main": 1}));
    assert!(error.to_string().contains("already"), "{error}");
}

/// On the real kernel nothing is in the same place twice and nothing is left without an effect, whatever stands
/// under the roofs.
#[test]
fn joined_roofs_fit_together_on_the_real_kernel() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house_and_wing(&mut s);
    run(&mut s, "roof.join", json!({}));
    // See `frato-roof`: in its middle a board is 2000 root 3 - 143.09 (root 2 + 1 / root 2) - 20 root 1.5 long,
    // with 143.09 = 40 / root 3 + 120.
    let middle = 40.0 / 3.0_f64.sqrt() + 120.0;
    let length = 2000.0 * 3.0_f64.sqrt() - middle * 1.5 * SQRT_2 - 20.0 * 1.5_f64.sqrt();
    let boards = called(&s, "Kehlbohle");
    assert_eq!(boards.len(), 2);
    for board in boards {
        let volume = wood(&mut s, board.id).0;
        close(volume / 1e6, length * 240.0 * 40.0 / 1e6, "valley board");
    }
    // A wall in the house that goes up to its roof does so under the wing too.
    let across = json!({"start": [4000, 200, 0], "end": [4000, 3800, 0], "build_up": "inner"});
    run(&mut s, "wall.create", across);
    run(
        &mut s,
        "wall.edit",
        json!({"wall": 1, "top": "roof", "roof": 1}),
    );
    let studs = |s: &Session| {
        let mut all = called(s, "Ständer").into_iter();
        all.by_ref().map(|e| e.length.round()).collect::<Vec<f64>>()
    };
    let (joined, before) = (studs(&s), s.constructions().len());
    run(&mut s, "roof.join", json!({"remove": true}));
    assert_eq!((studs(&s), s.constructions().len()), (joined, before));
    run(&mut s, "edit.undo", json!({}));
    let found = |s: &mut Session| {
        s.wait_idle();
        run(s, "model.check", json!({})).value["findings"].clone()
    };
    assert_eq!(found(&mut s), json!([]));
    // Two that lean against each other have no notch. Seen from the side a jack rafter is a trapezoid, square to
    // the ridge line and to the board, both 45 degrees steep: 200 below its upper edge it is 200 shorter at
    // each end. That edge is 40 root 2 longer on the side towards the walls, as long as the blank, than in the
    // middle.
    let bare = json!({"roof": 2, "ridge": "none"});
    run(&mut s, "roof.frame", bare);
    let jacks = called(&s, "Sparren").into_iter();
    let jacks: Vec<_> = jacks.filter(|e| e.length < 2750.0).collect();
    assert!(jacks.len() > 3, "{}", jacks.len());
    for jack in jacks {
        let volume = wood(&mut s, jack.id).0;
        let length = jack.length - 40.0 * SQRT_2 - 200.0;
        close(volume / 1e6, length * 80.0 * 200.0 / 1e6, "jack rafter");
    }
    assert_eq!(found(&mut s), json!([]));
    // Purlins, collar ties and a higher and flatter wing; without boards; and one at the corner.
    let framing = json!({"roof": 2, "middle_purlins": "50%", "ridge": "board"});
    run(&mut s, "roof.frame", framing);
    let ties = json!({"roof": 1, "collar_ties": true, "collar_height": 4600});
    run(&mut s, "roof.frame", ties);
    assert_eq!(found(&mut s), json!([]));
    let higher = json!({"roof": 2, "height": 3900, "measure": "rafter", "pitch": 0.6});
    run(&mut s, "roof.edit", higher);
    assert_eq!(found(&mut s), json!([]));
    run(&mut s, "roof.join", json!({"thickness": 0}));
    assert_eq!(found(&mut s), json!([]));
    let corner = json!({"elements": parts_of(&s, 2), "by": [3000, 0, -900]});
    run(&mut s, "modify.move", corner);
    run(&mut s, "roof.join", json!({"thickness": 30}));
    assert!(plan_of(&s, 2)["joins"][0]["meets"] == json!(true));
    assert_eq!(found(&mut s), json!([]));
}
