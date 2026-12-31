//! Notches without another timber, on the real kernel: what goes, where it is, and what becomes of it
//! when the timber is changed, copied, split or written to a file.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::f64::consts::FRAC_PI_2;
use std::path::Path;
use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ObjectRef, Outcome};
use frato_geom::DVec3;
use frato_io_native::Format;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// 80 wide, 200 high and 3000 long, from the origin along X.
const BEAM: f64 = 80.0 * 200.0 * 3000.0;

fn with_beam() -> (Session, u64) {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let id = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    (session, id)
}

/// Whether every value of the first is one of the second, lengths within a thousandth.
fn are_in(some: &Value, all: &Value) -> bool {
    some.as_object()
        .unwrap()
        .iter()
        .all(|(key, value)| match (value.as_f64(), all[key].as_f64()) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-3,
            _ => *value == all[key],
        })
}

#[test]
fn a_notch_takes_what_was_derived_by_hand_and_tells_its_measures() {
    // What is given, the volume that goes, one of the new corners, and the measures it has then.
    let birdsmouth = json!({"side": "bottom", "at": 1000.0, "length": 120.0, "depth": 40.0,
        "corner": 90.0});
    let cases = [
        // A step at an end: 100 x 50 over the width of 80.
        (
            json!({"side": "top", "end": "end", "length": 100.0, "depth": 50.0}),
            100.0 * 50.0 * 80.0,
            [2900, 0, 150],
            json!({"side": "top", "end": "end", "at": 0.0, "length": 100.0, "depth": 50.0}),
        ),
        // A groove over the height of 200, 500 from the other end.
        (
            json!({"side": "back", "end": "end", "at": 500.0, "length": 60.0, "depth": 30.0}),
            60.0 * 30.0 * 200.0,
            [2440, 50, 200],
            json!({"side": "back", "end": "end", "at": 500.0, "length": 60.0, "depth": 30.0}),
        ),
        // A birdsmouth is a triangle of 120 x 40, by measures and by its corners.
        (
            birdsmouth.clone(),
            120.0 * 40.0 / 2.0 * 80.0,
            [1090, 80, 40],
            birdsmouth.clone(),
        ),
        (
            json!({"points": [[1120, 0, 0], [1090, 0, 40], [1000, 0, 0]]}),
            120.0 * 40.0 / 2.0 * 80.0,
            [1090, 80, 40],
            birdsmouth,
        ),
        // A slot right through, 30 wide, 20 from the front.
        (
            json!({"side": "top", "at": 400.0, "length": 100.0, "from": 20.0, "breadth": 30.0}),
            100.0 * 30.0 * 200.0,
            [500, 50, 0],
            json!({"at": 400.0, "length": 100.0, "from": 20.0, "breadth": 30.0}),
        ),
        // Out of the corner at the start.
        (
            json!({"side": "top", "length": 200.0, "depth": 60.0, "breadth": 25.0}),
            200.0 * 60.0 * 25.0,
            [200, 25, 140],
            json!({"end": "start", "at": 0.0, "length": 200.0, "depth": 60.0, "breadth": 25.0}),
        ),
        // Three planes that share no line: y over 40, z over 150, and x + z under 350. Seen from the
        // front (200 + 150) / 2 x 50 is gone, over a width of 40.
        (
            json!({"planes": [[[0, 40, 0], [0, 41, 0]], [[0, 0, 150], [0, 0, 151]],
                [[350, 0, 0], [349, 0, -1]]]}),
            (200.0 + 150.0) / 2.0 * 50.0 * 40.0,
            [200, 40, 150],
            json!({}),
        ),
    ];
    for (given, gone, corner, measures) in cases {
        let (mut session, id) = with_beam();
        let joint = recess(&mut session, id, given.clone());
        let (volume, corners) = wood(&mut session, id);
        assert!(
            (BEAM - volume - gone).abs() < 0.5,
            "{given}: {}",
            BEAM - volume
        );
        assert!(corners.contains(&corner.map(|at| at * 100)), "{given}");
        let shown = joint_params(&session, joint);
        assert!(are_in(&measures, &shown), "{given} became {shown}");
        assert_eq!(shown["planes"].is_array(), measures == json!({}), "{shown}");
        // Given back it is the same notch.
        let same = json!({"joint": joint, "params": shown});
        assert!(run(&mut session, "joint.edit", same).changed.is_empty());
    }
}

#[test]
fn a_notch_that_makes_no_sense_is_refused() {
    let (mut session, id) = with_beam();
    let before = fingerprint(&session);
    let cases = [
        // No depth, and all across: that is no notch but two timbers.
        json!({"at": 500, "length": 100}),
        json!({"points": [[500, 0, 0], [400, 0, 300], [700, 0, 300], [600, 0, 0]]}),
        // At an end it is a straight cut; and past the other side there is no ground.
        json!({"length": 100}),
        json!({"length": 100, "depth": 200}),
        json!({"at": 4000, "length": 100, "depth": 40}),
        json!({"at": 500, "length": 100, "corner": 50}),
        json!({"at": 500, "length": 100, "depth": -40}),
        // Not from the edge inwards and out again; not in one plane; on one line.
        json!({"points": [[500, 0, 0], [600, 0, 40], [700, 0, 20], [800, 0, 60]]}),
        json!({"points": [[500, 0, 0], [500, 0, 40], [600, 50, 40], [600, 0, 0]]}),
        json!({"points": [[500, 0, 0], [600, 0, 0], [700, 0, 0]]}),
        // Two ways at once, and one plane alone.
        json!({"points": [[500, 0, 0], [550, 0, 40], [600, 0, 0]], "depth": 40}),
        json!({"planes": [[[0, 0, 150], [0, 0, 151]]]}),
    ];
    for mut case in cases {
        case["elements"] = json!([id]);
        run_err(&mut session, "joint.recess", case);
        assert_eq!(fingerprint(&session), before);
    }
}

#[test]
fn a_notch_goes_with_its_end_or_stays_where_it_is() {
    let step = json!({"side": "top", "end": "end", "length": 100.0, "depth": 50.0});
    let first = json!({"side": "bottom", "length": 150.0, "depth": 30.0});
    let seat = json!({"at": 1000.0, "length": 120.0, "depth": 40.0, "corner": 90.0});
    let cut = json!({"point": [2700, 0, 0], "normal": [1, 0, 1], "keep": [0, 0, 0]});
    let gone = 80.0 * (100.0 * 50.0 + 150.0 * 30.0 + 120.0 * 40.0 / 2.0);
    // The change; how far the front corner of the first step, the seat, and the inner corner of the
    // step at the end move; what the timber is after it.
    let cases = [
        (
            "modify.length",
            json!({"end": "end", "by": 500}),
            [0, 0, 500],
        ),
        (
            "modify.length",
            json!({"end": "end", "by": -500}),
            [0, 0, -500],
        ),
        (
            "modify.length",
            json!({"end": "start", "by": 300}),
            [-300, 0, 0],
        ),
        ("modify.move", json!({"by": [70, 0, 0]}), [70, 70, 70]),
    ];
    for (command, mut change, moves) in cases {
        let (mut session, id) = with_beam();
        for values in [&step, &first, &seat] {
            recess(&mut session, id, values.clone());
        }
        change["elements"] = json!([id]);
        run(&mut session, command, change.clone());
        let (volume, corners) = wood(&mut session, id);
        let length = 3000.0 + change["by"].as_f64().unwrap_or(0.0);
        assert!(
            (volume - (length * 80.0 * 200.0 - gone)).abs() < 0.5,
            "{change}"
        );
        let places = [[150, 0, 30], [1090, 0, 40], [2900, 0, 150]];
        for ([x, y, z], by) in places.into_iter().zip(moves) {
            let corner = [x + by, y, z].map(|at| at * 100);
            assert!(corners.contains(&corner), "{change}: {corner:?}");
        }
    }

    // A timber that gets 40 higher, above or below: the seat stays 120 x 40, open to the underside, and goes down
    // with it to -40, and the slanted cut, x + z = 2700, goes on. Seen from the front the timber is a trapezium less
    // the seat.
    let cases = [
        (
            "bottom",
            (2700.0 + 2460.0) / 2.0 * 240.0 - 120.0 * 40.0 / 2.0,
            [246_000, 0, 24_000],
            4_000,
        ),
        (
            "top",
            (2740.0 + 2500.0) / 2.0 * 240.0 - 120.0 * 40.0 / 2.0,
            [250_000, 0, 20_000],
            0,
        ),
    ];
    for (keep, side, tip, ground) in cases {
        let (mut session, id) = with_beam();
        recess(&mut session, id, seat.clone());
        let mut cut = cut.clone();
        cut["elements"] = json!([id]);
        run(&mut session, "joint.plane_cut", cut);
        let higher = json!({"elements": [id], "height": 240, "keep": keep});
        run(&mut session, "modify.section", higher);
        let (volume, corners) = wood(&mut session, id);
        assert!((volume - 80.0 * side).abs() < 0.5, "{keep}: {volume}");
        assert!(
            corners.contains(&[109_000, 0, ground]) && corners.contains(&tip),
            "{keep}"
        );
    }
}

/// A notch counted from any end, in any side, keeps what was given for it, whatever becomes of the section and back.
#[test]
fn a_notch_keeps_its_measures_when_the_section_changes() {
    let sections = [
        [80.0, 240.0],
        [150.0, 150.0],
        [100.0, 130.0],
        [60.0, 300.0],
        [80.0, 200.0],
    ];
    for turn in [0.0, 23.0_f64.to_radians()] {
        for side in ["top", "bottom", "front", "back"] {
            for end in ["start", "end"] {
                let mut session = Session::new(Arc::new(KernelGeometry));
                let tip = [3000.0 * turn.cos(), 3000.0 * turn.sin(), 0.0];
                let id = beam(&mut session, [0.0; 3], tip, 80.0, 200.0);
                // A pocket 30 deep, 40 wide, 20 from the edge, 400 from the end.
                let given = json!({"side": side, "end": end, "at": 400.0, "length": 100.0,
                    "depth": 30.0, "from": 20.0, "breadth": 40.0});
                let joint = recess(&mut session, id, given.clone());
                for [width, height] in sections {
                    let change = json!({"elements": [id], "width": width, "height": height});
                    let case = format!("{side} {end} {turn} {width} x {height}");
                    run(&mut session, "modify.section", change);
                    let shown = joint_params(&session, joint);
                    assert!(are_in(&given, &shown), "{case}: {shown}");
                    let (volume, _) = wood(&mut session, id);
                    let wanted = width * height * 3000.0 - 100.0 * 30.0 * 40.0;
                    assert!((volume - wanted).abs() < 0.5, "{case}: {volume}");
                }
            }
        }
    }
}

/// A notch along an edge, given without measures as those in older drawings are: its depth may be counted from either of
/// two sides. That is said when the section grows at a side where the two do not come to the same, once.
#[test]
fn a_notch_along_an_edge_that_nobody_measured_is_told_with_another_section() {
    let plane = |on: [f64; 3], to: [f64; 3]| json!([on, to]);
    let (from, until) = (
        plane([300.0, 0.0, 0.0], [301.0, 0.0, 0.0]),
        plane([400.0, 0.0, 0.0], [399.0, 0.0, 0.0]),
    );
    // Along the upper edge at the left, and along the lower edge at the right, 30 by 185 and 30 by 15.
    let upper = json!({"planes": [from, until, plane([0.0, 50.0, 0.0], [0.0, 51.0, 0.0]),
        plane([0.0, 0.0, 15.0], [0.0, 0.0, 16.0])]});
    let lower = json!({"planes": [from, until, plane([0.0, 30.0, 0.0], [0.0, 29.0, 0.0]),
        plane([0.0, 0.0, 15.0], [0.0, 0.0, 14.0])]});
    let measured =
        json!({"side": "back", "at": 300.0, "length": 100.0, "depth": 30.0, "from": 15.0});
    for (given, [width, height], is_told) in [
        (&upper, [80.0, 240.0], true),
        (&upper, [120.0, 200.0], true),
        (&upper, [80.0, 200.0], false),
        (&lower, [120.0, 240.0], false),
        (&measured, [120.0, 240.0], false),
    ] {
        let (mut session, id) = with_beam();
        recess(&mut session, id, given.clone());
        let is_named = |outcome: &Outcome| {
            let mut notes = outcome.notes.iter();
            notes.any(|note| note.de.contains("Verbindung #1") && note.de.contains("nachsehen"))
        };
        let change = json!({"elements": [id], "width": width, "height": height});
        let case = format!("{given} {width} x {height}");
        let outcome = run(&mut session, "modify.section", change);
        assert_eq!(is_named(&outcome), is_told, "{case}: {:?}", outcome.notes);
        let away = json!({"elements": [id], "by": [0, 100, 0]});
        assert!(!is_named(&run(&mut session, "modify.move", away)), "{case}");
    }
}

/// The end that somebody counted from stays until another one is given, also where both would say the same.
#[test]
fn a_notch_is_counted_from_the_end_that_was_given() {
    let (mut session, id) = with_beam();
    let step = json!({"side": "front", "end": "end", "at": 0.0, "length": 150.0, "depth": 50.0});
    let joint = recess(&mut session, id, step);
    // What is changed, and where the notch begins and ends then.
    for (change, [from, to]) in [
        (json!({"at": 50.0}), [2800, 2950]),
        (json!({"at": 0.0}), [2850, 3000]),
        (json!({"at": 2000.0}), [850, 1000]),
        // Given another end, the measure is counted from there.
        (json!({"end": "start", "at": 2000.0}), [2000, 2150]),
        (json!({"at": 10.0}), [10, 160]),
        (json!({"end": "end"}), [2840, 2990]),
    ] {
        let edit = json!({"joint": joint, "params": change});
        run(&mut session, "joint.edit", edit);
        let (volume, corners) = wood(&mut session, id);
        assert!(
            (BEAM - volume - 150.0 * 50.0 * 200.0).abs() < 0.5,
            "{change}: {volume}"
        );
        for x in [from, to] {
            assert!(
                corners.contains(&[x * 100, 5_000, 0]),
                "{change}: {corners:?}"
            );
        }
    }
}

#[test]
fn copies_images_and_pieces_have_the_notch_too() {
    // Two notches that no turn of the timber hides: a slot near the start, open to the front only,
    // and a seat below.
    let (mut session, id) = with_beam();
    let slot = json!({"side": "front", "at": 300.0, "length": 100.0, "depth": 25.0, "from": 50.0});
    recess(&mut session, id, slot);
    let seat = json!({"at": 1000.0, "length": 120.0, "depth": 40.0, "corner": 90.0});
    recess(&mut session, id, seat);
    let (volume, corners) = wood(&mut session, id);

    let copy = json!({"elements": [id], "by": [0, 700, 0]});
    let image = json!({"elements": [id], "point": [0, 1000, 0], "normal": [0, 1, 0], "copy": true});
    let turn =
        json!({"elements": [id], "point": [1500, 0, 1000], "normal": [0, 0, 1], "copy": true});
    type Map = fn([i64; 3]) -> [i64; 3];
    let cases: [(&str, Value, Map); 3] = [
        ("modify.copy", copy, |[x, y, z]| [x, y + 70_000, z]),
        ("modify.mirror", image, |[x, y, z]| [x, 200_000 - y, z]),
        ("modify.mirror", turn, |[x, y, z]| [x, y, 200_000 - z]),
    ];
    for (command, given, map) in cases {
        run(&mut session, command, given.clone());
        let new = session.elements().iter().map(|e| e.id).max().unwrap();
        let there = wood(&mut session, new);
        assert!((there.0 - volume).abs() < 0.5, "{given}");
        assert_eq!(
            there.1,
            corners.iter().copied().map(map).collect(),
            "{given}"
        );
    }

    // Split in the middle of the seat both pieces have their share of it, and the slot stays with the
    // first. One timber again, it is as it was.
    let split = json!({"elements": [id], "point": [1090, 0, 0], "normal": [1, 0, 0]});
    let outcome = run(&mut session, "modify.split", split);
    let second = outcome.value["pieces"][0][1].as_u64().unwrap();
    let front = 1090.0 * 200.0 * 80.0 - 90.0 * 40.0 / 2.0 * 80.0 - 100.0 * 25.0 * 150.0;
    assert!((wood(&mut session, id).0 - front).abs() < 0.5);
    let back = 1910.0 * 200.0 * 80.0 - 30.0 * 40.0 / 2.0 * 80.0;
    assert!((wood(&mut session, second).0 - back).abs() < 0.5);
    run(
        &mut session,
        "modify.merge",
        json!({"elements": [id, second]}),
    );
    let whole = wood(&mut session, id);
    assert!((whole.0 - volume).abs() < 0.5);
    assert_eq!(whole.1, corners);

    // A step at an end stays as long as it was when that end becomes the middle.
    let (from, to) = ([0.0, 5000.0, 0.0], [1000.0, 5000.0, 0.0]);
    let first = beam(&mut session, from, to, 80.0, 200.0);
    let next = beam(&mut session, to, [3000.0, 5000.0, 0.0], 80.0, 200.0);
    let step = json!({"side": "top", "end": "end", "length": 100.0, "depth": 50.0});
    recess(&mut session, first, step);
    run(
        &mut session,
        "modify.merge",
        json!({"elements": [first, next]}),
    );
    let (volume, corners) = wood(&mut session, first);
    assert!((BEAM - volume - 100.0 * 50.0 * 80.0).abs() < 0.5);
    assert!(corners.contains(&[100_000, 500_000, 15_000]));
}

#[test]
fn only_a_drawing_with_a_notch_needs_a_new_program() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    let (mut session, id) = with_beam();
    // The first program knew neither bodies nor notches, the second one bodies, the third one notches too.
    let read_by = |path: &Path| {
        let first = Format::new(&[]).load::<Value>(path);
        let second = Format::new(&[Ok]).load::<Value>(path);
        let third = Format::new(&[Ok, Ok]).load::<Value>(path);
        (first.is_ok(), second.is_ok(), third.is_ok())
    };
    run(&mut session, "file.save", json!({"path": path}));
    assert_eq!(read_by(&path), (true, true, true));
    let joint = recess(
        &mut session,
        id,
        json!({"at": 1000.0, "length": 120.0, "depth": 40.0, "corner": 90.0}),
    );
    let (made, is) = (joint_params(&session, joint), wood(&mut session, id));
    run(&mut session, "file.save", json!({"path": path}));
    assert_eq!(read_by(&path), (false, false, true));
    let mut other = Session::new(Arc::new(KernelGeometry));
    run(&mut other, "file.open", json!({"path": path}));
    assert_eq!(joint_params(&other, joint), made);
    assert_eq!(wood(&mut other, id), is);

    // None of them would cut the second piece of a timber that was split in the middle of a joint.
    let post = beam(
        &mut other,
        [2000.0, 80.0, 0.0],
        [2000.0, 1000.0, 0.0],
        80.0,
        200.0,
    );
    let tenon = json!({"guest": post, "host": id});
    run(&mut other, "joint.tenon", tenon);
    let split = json!({"elements": [id], "point": [1960, 0, 0], "normal": [1, 0, 0]});
    run(&mut other, "modify.split", split);
    run(&mut other, "file.save", json!({"path": path}));
    assert_eq!(read_by(&path), (false, false, false));
}
#[test]
fn equal_notches_make_equal_parts_and_go_to_the_machine() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.btlx");
    let (mut session, first) = with_beam();
    let ahead = |y: f64| ([0.0, y, 0.0], [3000.0, y, 0.0]);
    let drawn = [
        ahead(500.0),
        ([3000.0, 1080.0, 0.0], [0.0, 1080.0, 0.0]),
        ahead(1500.0),
    ];
    let [second, turned, other] = drawn.map(|(from, to)| beam(&mut session, from, to, 80.0, 200.0));
    // The same seat by measures, by its corners the other way round, and on a timber that was drawn
    // from its other end; and one with its corner elsewhere.
    let seat = |end: &str, at: f64, corner: f64| json!({"end": end, "at": at, "length": 120.0, "depth": 40.0, "corner": corner});
    let corners = json!({"points": [[1120, 500, 0], [1090, 500, 40], [1000, 500, 0]]});
    recess(&mut session, first, seat("start", 1000.0, 90.0));
    recess(&mut session, second, corners);
    recess(&mut session, turned, seat("end", 1000.0, 90.0));
    recess(&mut session, other, seat("start", 1000.0, 60.0));
    session.wait_idle();
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let views = session.elements();
    let number = |id| views.iter().find(|view| view.id == id).unwrap().part_number;
    assert_eq!([number(second), number(turned)], [number(first); 2]);
    assert_ne!(number(other), number(first));

    // The format has a processing for a step and one for a birdsmouth.
    recess(
        &mut session,
        other,
        json!({"side": "top", "end": "end", "length": 100.0, "depth": 50.0}),
    );
    session.wait_idle();
    let given = json!({"path": path, "elements": [other]});
    let outcome = run(&mut session, "file.export_btlx", given);
    let text = std::fs::read_to_string(&path).unwrap();
    for kind in ["<Lap ", "<BirdsMouth "] {
        assert_eq!(text.matches(kind).count(), 1, "{text}");
    }
    assert_eq!(outcome.notes, []);
}

/// One chamfer; tells its joint.
fn chamfer(session: &mut Session, element: u64, mut values: Value) -> u64 {
    values["elements"] = json!([element]);
    let outcome = run(session, "joint.chamfer", values);
    outcome.value["joints"][0].as_u64().unwrap()
}

#[test]
fn a_chamfer_takes_what_was_derived_by_hand_and_tells_its_measures() {
    let degrees = f64::to_radians;
    // What is given, how many chamfers it makes, the volume that goes with all of them, and two of the new corners.
    let cases = [
        (
            json!({"edges": "top_front"}),
            1,
            10.0 * 10.0 / 2.0 * 3000.0,
            [[0, 10, 200], [3000, 0, 190]],
        ),
        (
            json!({}),
            4,
            4.0 * 10.0 * 10.0 / 2.0 * 3000.0,
            [[0, 70, 0], [3000, 80, 10]],
        ),
        (
            json!({"edges": "back", "size": 20}),
            2,
            2.0 * 20.0 * 20.0 / 2.0 * 3000.0,
            [[0, 60, 200], [0, 80, 20]],
        ),
        // 30 across the underside, 40 up the side.
        (
            json!({"edges": "bottom_back", "size": 30, "angle": (4.0_f64 / 3.0).atan()}),
            1,
            30.0 * 40.0 / 2.0 * 3000.0,
            [[0, 50, 0], [0, 80, 40]],
        ),
        (
            json!({"edges": "bottom_front", "angle": degrees(45.0), "from_start": 500, "from_end": 300}),
            1,
            10.0 * 10.0 / 2.0 * 2200.0,
            [[500, 10, 0], [2700, 0, 10]],
        ),
    ];
    for (given, count, gone, places) in cases {
        let (mut session, id) = with_beam();
        let joint = chamfer(&mut session, id, given.clone());
        assert_eq!(session.joints().len(), count, "{given}");
        let (volume, corners) = wood(&mut session, id);
        assert!(
            (BEAM - volume - gone).abs() < 0.5,
            "{given}: {}",
            BEAM - volume
        );
        for place in places {
            assert!(corners.contains(&place.map(|at| at * 100)), "{given}");
        }
        let shown = joint_params(&session, joint);
        let mut told = given.clone();
        if count > 1 {
            told.as_object_mut().unwrap().remove("edges");
        }
        assert!(are_in(&told, &shown), "{given} became {shown}");
        // Given back it is the same chamfer, and one step back all of them are gone.
        let same = json!({"joint": joint, "params": shown});
        assert!(run(&mut session, "joint.edit", same).changed.is_empty());
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(session.joints().len(), 0, "{given}");
    }
}

#[test]
fn a_chamfer_keeps_its_measures_when_the_timber_changes() {
    let given = json!({"edges": "top_back", "size": 12.0, "from_start": 200.0, "from_end": 100.0});
    // What is done, and what the timber measures then.
    let steps = [
        (
            "modify.length",
            json!({"end": "end", "by": 500}),
            [3500.0, 80.0, 200.0],
        ),
        (
            "modify.length",
            json!({"end": "start", "by": -300}),
            [3200.0, 80.0, 200.0],
        ),
        (
            "modify.section",
            json!({"width": 140, "height": 120}),
            [3200.0, 140.0, 120.0],
        ),
        (
            "modify.section",
            json!({"height": 240, "keep": "top"}),
            [3200.0, 140.0, 240.0],
        ),
        (
            "modify.move",
            json!({"by": [50, 60, 70]}),
            [3200.0, 140.0, 240.0],
        ),
    ];
    let (mut session, id) = with_beam();
    let joint = chamfer(&mut session, id, given.clone());
    for (command, mut change, [length, width, height]) in steps {
        change["elements"] = json!([id]);
        run(&mut session, command, change.clone());
        let shown = joint_params(&session, joint);
        assert!(are_in(&given, &shown), "{change}: {shown}");
        let wanted = length * width * height - 12.0 * 12.0 / 2.0 * (length - 300.0);
        let (volume, _) = wood(&mut session, id);
        assert!((volume - wanted).abs() < 0.5, "{change}: {volume}");
    }

    // Cut in two and put together again, the same wood is gone, and the pieces have no stop where they were cut.
    let before = wood(&mut session, id);
    let split = json!({"elements": [id], "point": [1500, 0, 0], "normal": [1, 0, 0]});
    let outcome = run(&mut session, "modify.split", split);
    let second = outcome.value["pieces"][0][1].as_u64().unwrap();
    let sum = wood(&mut session, id).0 + wood(&mut session, second).0;
    assert!((sum - before.0).abs() < 0.5);
    let ends = |element: u64| {
        let joints = session.joints();
        let own = joints
            .iter()
            .find(|j| j.params["elements"] == json!([element]));
        let params = &own.unwrap().params;
        [&params["from_start"], &params["from_end"]].map(|v| v.as_f64().unwrap().round())
    };
    assert_eq!([ends(id), ends(second)], [[200.0, 0.0], [0.0, 100.0]]);
}

#[test]
fn a_chamfer_that_makes_no_sense_is_refused() {
    let (mut session, id) = with_beam();
    let round = json!({"start": [0, 900, 0], "end": [3000, 900, 0], "diameter": 100});
    let round = run(&mut session, "beam.round", round);
    let ObjectRef::Element(round) = round.created[0] else {
        panic!("{round:?}");
    };
    let joint = chamfer(&mut session, id, json!({"edges": "top_front"}));
    let before = fingerprint(&session);
    for (command, case) in [
        // No edge, more than the timber is wide, more than it is high, and nothing left between the ends.
        ("joint.chamfer", json!({"elements": [round]})),
        ("joint.chamfer", json!({"elements": [id], "size": 81})),
        (
            "joint.chamfer",
            json!({"elements": [id], "size": 75, "angle": 1.3}),
        ),
        ("joint.chamfer", json!({"elements": [id], "angle": 1.55})),
        (
            "joint.chamfer",
            json!({"elements": [id], "from_start": 2000, "from_end": 1000}),
        ),
        // One of two timbers can have none: neither gets one.
        ("joint.chamfer", json!({"elements": [id, round]})),
        // One chamfer has one edge.
        (
            "joint.edit",
            json!({"joint": joint, "params": {"edges": "top"}}),
        ),
    ] {
        run_err(&mut session, command, case);
        assert_eq!(fingerprint(&session), before);
    }
    let edit = json!({"joint": joint, "params": {"edges": "bottom_back", "size": 20}});
    run(&mut session, "joint.edit", edit);
    assert!((BEAM - wood(&mut session, id).0 - 600_000.0).abs() < 0.5);
}

/// 120 along the underside and 80 up the end face take, over the width of 80, a share of that box. A curve goes in strokes
/// 0.1 mm from it at most, and none of them is longer than 200.
#[test]
fn a_head_takes_what_was_derived_by_hand() {
    let quarter = std::f64::consts::FRAC_PI_4;
    for (shape, share, miss) in [
        ("slope", 0.5, 1e-3),
        ("step", 1.0, 1e-3),
        ("cove", quarter, 0.1 * 200.0 * 80.0),
        ("round", 1.0 - quarter, 0.1 * 200.0 * 80.0),
        ("ogee", 0.5, 0.1 * 200.0 * 80.0),
    ] {
        let (mut session, id) = with_beam();
        let values = json!({"elements": [id], "shape": shape, "length": 120.0, "depth": 80.0});
        let made = run(&mut session, "joint.head", values);
        // The beam lies level, so both of its ends get one.
        let joints = made.value["joints"].as_array().unwrap();
        let ends: Vec<Value> = joints
            .iter()
            .map(|joint| joint_params(&session, joint.as_u64().unwrap()))
            .map(|shown| shown["end"].clone())
            .collect();
        assert_eq!(ends, [json!("start"), json!("end")]);
        let (volume, corners) = wood(&mut session, id);
        let gone = 2.0 * share * 120.0 * 80.0 * 80.0;
        assert!(
            (BEAM - volume - gone).abs() <= 2.0 * miss,
            "{shape}: {}",
            BEAM - volume
        );
        for corner in [[120, 0, 0], [0, 80, 80], [2880, 0, 0], [3000, 0, 80]] {
            assert!(
                corners.contains(&corner.map(|v: i64| v * 100)),
                "{shape}: {corner:?}"
            );
        }
    }
}

#[test]
fn a_head_follows_its_timber_and_takes_other_values() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    let (mut session, id) = with_beam();
    let values = json!({"elements": [id], "shape": "step", "length": 120.0, "depth": 80.0,
        "end": "end", "side": "back"});
    // The width of 80 has no room for a head as high as that.
    run_err(&mut session, "joint.head", values.clone());
    let mut fits = values;
    fits["depth"] = json!(30.0);
    let made = run(&mut session, "joint.head", fits);
    let joint = made.value["joints"][0].as_u64().unwrap();
    run(
        &mut session,
        "modify.length",
        json!({"elements": [id], "length": 2500.0, "end": "end"}),
    );
    let (volume, corners) = wood(&mut session, id);
    assert!((80.0 * 200.0 * 2500.0 - volume - 120.0 * 30.0 * 200.0).abs() < 1e-3);
    assert!(corners.contains(&[238_000, 5_000, 0]), "{corners:?}");

    let change = json!({"shape": "slope", "side": "top", "end": "start", "depth": 60.0});
    run(
        &mut session,
        "joint.edit",
        json!({"joint": joint, "params": change}),
    );
    let shown = json!({"elements": [id], "shape": "slope", "length": 120.0, "depth": 60.0,
        "end": "start", "side": "top"});
    assert!(are_in(&shown, &joint_params(&session, joint)));
    let is = wood(&mut session, id);
    assert!((80.0 * 200.0 * 2500.0 - is.0 - 0.5 * 120.0 * 60.0 * 80.0).abs() < 1e-3);
    assert!(is.1.contains(&[0, 0, 14_000]));

    // The program before this one knew version 5.
    run(&mut session, "file.save", json!({"path": path}));
    assert!(Format::new(&[Ok, Ok, Ok, Ok]).load::<Value>(&path).is_err());
    let mut other = Session::new(Arc::new(KernelGeometry));
    run(&mut other, "file.open", json!({"path": path}));
    assert!(are_in(&shown, &joint_params(&other, joint)));
    assert_eq!(wood(&mut other, id), is);

    // It stays with the piece that has its end, mirrored on the side where it is.
    let split = json!({"elements": [id], "point": [1000, 0, 0], "normal": [1, 0, 0]});
    run(&mut other, "modify.split", split);
    let (volume, _) = wood(&mut other, id);
    let whole = volume + 0.5 * 120.0 * 60.0 * 80.0;
    assert!((whole / (80.0 * 200.0) - 1000.0).abs() < 10.0, "{whole}");
}

/// How far any two corners of a part are from each other: the same wherever it lies, for its image too.
fn between_corners(session: &mut Session, id: u64) -> Vec<f64> {
    let (_, corners) = wood(session, id);
    let at = |corner: &[i64; 3]| DVec3::from(corner.map(|value| value as f64 / 100.0));
    let all: Vec<DVec3> = corners.iter().map(at).collect();
    let pairs = all.iter().enumerate();
    let mut far: Vec<f64> = pairs
        .flat_map(|(n, a)| all[..n].iter().map(|b| a.distance(*b)))
        .collect();
    far.sort_by(f64::total_cmp);
    far
}

/// A rafter of 148 x 206 rises by 3 on 4 over 1600 and is cut plumb at its foot, which takes 206 x 3/4 / 2 off its length.
/// 100 along the underside and 72 up that cut stand at an angle whose sine is 4/5.
#[test]
fn a_head_keeps_its_shape_when_the_finished_timber_is_tilted() {
    let whole = 148.0 * 206.0 * (1600.0 - 206.0 * 0.75 / 2.0);
    let by_hand = whole - 0.5 * 100.0 * 72.0 * 0.8 * 148.0;
    let slope = 0.75_f64.atan();
    let turn =
        |about: &str, angle: f64| json!({"centre": [0, 0, 0], "about": about, "angle": angle});
    // The other timber falls by 1 on 2 and leans, the first one lies level.
    let transfer = json!({"from": 2, "to": [3]});
    let foot = json!({"point": [0, 0, 0], "face": [1, 0, 0]});
    let foot = ("modify.reach", foot);
    let head = json!({"shape": "slope", "length": 100, "depth": 72});
    let head = ("joint.head", head);
    let plane = |normal: [f64; 3]| {
        let plane = json!({"point": [0, 0, 0], "normal": normal, "keep": [500, 0, 500]});
        ("joint.plane_cut", plane)
    };
    // Both go through the lower corner, and the slanting one leaves the wood that the plumb one takes.
    let (plumb, slanting) = (plane([-1.0, 0.0, 0.0]), plane([-0.94735, 0.0, -0.3202]));
    let one = || vec![foot.clone(), head.clone()];
    for (made, command, mut given) in [
        (one(), "modify.rotate", turn("y", 0.4)),
        (one(), "modify.rotate", turn("y", slope)),
        (one(), "modify.rotate", turn("x", 0.7)),
        (
            vec![slanting.clone(), plumb.clone(), head.clone()],
            "modify.rotate",
            turn("y", 0.4),
        ),
        (
            vec![plumb, head.clone(), slanting],
            "modify.rotate",
            turn("y", 0.4),
        ),
        (
            one(),
            "modify.mirror",
            json!({"point": [0, 0, 0], "normal": [0, 3, 4]}),
        ),
        (
            one(),
            "modify.mirror",
            json!({"point": [0, 0, 0], "normal": [1, 2, 3], "copy": true}),
        ),
        (one(), "modify.transfer", transfer),
    ] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let id = beam(&mut session, [0.0; 3], [1280.0, 0.0, 960.0], 148.0, 206.0);
        beam(
            &mut session,
            [0.0, 500.0, 0.0],
            [3000.0, 500.0, 0.0],
            80.0,
            200.0,
        );
        beam(
            &mut session,
            [5000.0, 0.0, 0.0],
            [7000.0, 900.0, -1000.0],
            80.0,
            200.0,
        );
        for (step, mut params) in made {
            params["elements"] = json!([id]);
            run(&mut session, step, params);
        }
        assert_volume(&mut session, id, by_hand);
        let shape = between_corners(&mut session, id);

        given["elements"] = json!([id]);
        run(&mut session, command, given.clone());
        let newest = session.elements().iter().map(|e| e.id).max().unwrap();
        let moved = if newest == 3 { id } else { newest };
        assert_volume(&mut session, moved, by_hand);
        let now = between_corners(&mut session, moved);
        assert_eq!(now.len(), shape.len(), "{command} {given}");
        for (was, is) in shape.iter().zip(&now) {
            assert!((was - is).abs() < 0.05, "{command} {given}: {was}, {is}");
        }
    }

    // Without its plumb cut a head at the top stays plumb, whatever else cuts the end: here level at 30, which takes 37.5 by
    // 50 at the lower corner. The head takes its slope and, 72 deep, what is beyond the plumb line through the lower corner.
    let mut session = Session::new(Arc::new(KernelGeometry));
    let id = beam(&mut session, [0.0; 3], [1280.0, 0.0, 960.0], 148.0, 206.0);
    let level = json!({"point": [0, 0, 30], "normal": [0, 0, -1], "keep": [500, 0, 500]});
    let top = json!({"side": "top", "shape": "slope", "length": 100, "depth": 72});
    let mut cut = 0;
    for (step, mut params) in [
        ("joint.plane_cut", plane([-1.0, 0.0, 0.0]).1),
        ("joint.plane_cut", level),
        ("joint.head", top),
    ] {
        params["elements"] = json!([id]);
        let made = run(&mut session, step, params);
        if cut == 0 {
            cut = made.value["joints"][0].as_u64().unwrap();
        }
    }
    run(&mut session, "joint.delete", json!({"joint": cut}));
    let beyond = 72.0 * 0.8 * f64::midpoint(206.0 * 0.75, (206.0 - 72.0 * 0.8) * 0.75);
    let off = 37.5 * 50.0 / 2.0 + 100.0 * 72.0 * 0.8 / 2.0 + beyond;
    assert_volume(&mut session, id, 148.0 * (206.0 * 1600.0 - off));
}

/// Another pitch or another cut at the eaves makes the end anew and the head with it: like one that is made there then.
#[test]
fn a_head_of_a_rafter_is_cut_anew_with_its_roof() {
    let house = |(pitch, cut): (f64, &str), side: &str| {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let outline = [[0.0, 0.0], [4000.0, 0.0], [4000.0, 3000.0], [0.0, 3000.0]];
        walls_along(&mut session, &outline, 175.0, &json!({}));
        run(&mut session, "roof.create", json!({"pitch": pitch}));
        run(&mut session, "roof.frame", json!({"eaves_cut": cut}));
        let rafter = session
            .elements()
            .iter()
            .find(|e| e.name == "Sparren")
            .unwrap()
            .id;
        let head = json!({"elements": [rafter], "side": side, "shape": "step", "length": 150, "depth": 60});
        run(&mut session, "joint.head", head);
        (session, rafter)
    };
    let pitch = |pitch: f64| ("roof.edit", json!({"pitch": pitch}));
    let cut = |cut: &str| ("roof.frame", json!({"eaves_cut": cut}));
    for (side, was, (command, params), is) in [
        ("bottom", (0.9, "plumb"), pitch(0.5), (0.5, "plumb")),
        ("top", (0.7, "plumb"), cut("level"), (0.7, "level")),
        ("top", (0.7, "level"), cut("plumb"), (0.7, "plumb")),
    ] {
        let (mut fresh, rafter) = house(is, side);
        let expected = wood(&mut fresh, rafter);
        let (mut session, rafter) = house(was, side);
        run(&mut session, command, params);
        let found = wood(&mut session, rafter);
        assert!(
            (found.0 - expected.0).abs() < 1.0,
            "{was:?} {is:?}: {} {}",
            found.0,
            expected.0
        );
        assert_eq!(found.1, expected.1, "{was:?} {is:?}");
    }
}

/// A timber of 80 that rises 1 on 1 is cut level at its foot. From where the cut meets its lower side a step goes 100 back and 40
/// up. The cut leans outwards by as much as it rises, so 40 * 40 / 2 of wood in front of that goes too, whatever the height of
/// the timber is.
#[test]
fn a_head_at_a_level_foot_keeps_its_length_when_the_timber_gets_other_measures() {
    let step = 80.0 * (100.0 * 40.0 + 40.0 * 40.0 / 2.0);
    let section = |height: f64| ("modify.section", json!({"height": height}));
    let turn = |angle: f64| {
        let turn = json!({"about": "y", "angle": angle, "centre": [0, 0, 0]});
        ("modify.rotate", turn)
    };
    for steps in [
        vec![section(240.0)],
        vec![section(140.0)],
        vec![("modify.section", json!({"height": 240, "keep": "top"}))],
        vec![section(300.0), section(180.0)],
        vec![("modify.length", json!({"by": 300, "end": "end"}))],
        vec![("modify.stretch", json!({"change": 300, "end": "end"}))],
        vec![turn(0.4)],
        vec![turn(0.4), section(240.0)],
        vec![
            (
                "modify.mirror",
                json!({"point": [0, 0, 0], "normal": [1, 0, 0]}),
            ),
            section(240.0),
        ],
        // The cut at the foot is plumb now, but was not when the head was made.
        vec![turn(FRAC_PI_2), section(240.0)],
        vec![turn(FRAC_PI_2), section(140.0)],
        vec![
            (
                "modify.mirror",
                json!({"point": [0, 0, 0], "normal": [1, 0, -1]}),
            ),
            section(240.0),
        ],
    ] {
        // The timber with the head and the same one without.
        let [with, without] = [true, false].map(|has_head| {
            let mut session = Session::new(Arc::new(KernelGeometry));
            let id = beam(&mut session, [0.0; 3], [2000.0, 0.0, 2000.0], 80.0, 200.0);
            let foot = json!({"point": [0, 0, 0], "face": [0, 0, 1]});
            let head = json!({"end": "start", "shape": "step", "length": 100, "depth": 40});
            let head = has_head.then_some(("joint.head", head));
            let made = [("modify.reach", foot)].into_iter().chain(head);
            for (command, mut params) in made.chain(steps.clone()) {
                params["elements"] = json!([id]);
                run(&mut session, command, params);
            }
            wood(&mut session, id).0
        });
        let gone = without - with;
        assert!((gone - step).abs() < 1.0, "{steps:?}: {gone}, {step}");
    }
}

/// The same timber with a foot that is cut plumb and level. It is all the same whether it is turned before or after it gets
/// another height, although its cuts are neither plumb nor level once it is turned.
#[test]
fn a_head_stays_at_its_cut_whether_the_timber_is_turned_before_or_after() {
    let turn = json!({"about": "y", "angle": 0.26, "centre": [0, 0, 0]});
    for (height, keep) in [(240, "bottom"), (240, "top"), (140, "bottom"), (140, "top")] {
        let section = json!({"height": height, "keep": keep});
        let steps = [("modify.rotate", &turn), ("modify.section", &section)];
        let [first, last] = [[steps[0], steps[1]], [steps[1], steps[0]]].map(|steps| {
            let mut session = Session::new(Arc::new(KernelGeometry));
            let id = beam(&mut session, [0.0; 3], [2000.0, 0.0, 2000.0], 80.0, 200.0);
            let head = json!({"end": "start", "shape": "step", "length": 100, "depth": 40});
            let made = [
                (
                    "joint.plane_cut",
                    json!({"point": [90, 0, 0], "normal": [-1, 0, 0], "keep": [900, 0, 900]}),
                ),
                (
                    "joint.plane_cut",
                    json!({"point": [0, 0, 20], "normal": [0, 0, -1], "keep": [900, 0, 900]}),
                ),
                ("joint.head", head),
            ];
            let steps = steps.map(|(command, params)| (command, params.clone()));
            for (command, mut params) in made.into_iter().chain(steps) {
                params["elements"] = json!([id]);
                run(&mut session, command, params);
            }
            wood(&mut session, id).0
        });
        assert!(
            (first - last).abs() < 1.0,
            "{height} {keep}: {first}, {last}"
        );
    }
}

#[test]
fn a_head_that_makes_no_sense_is_refused() {
    let (mut session, id) = with_beam();
    run(
        &mut session,
        "joint.head",
        json!({"elements": [id], "end": "end"}),
    );
    let before = fingerprint(&session);
    for mut case in [
        // One is there already; `free` means both ends here.
        json!({"end": "end"}),
        json!({}),
        json!({"end": "start", "length": 3000}),
        json!({"end": "start", "depth": 200}),
        json!({"end": "start", "length": 0}),
        json!({"end": "start", "depth": -10}),
    ] {
        case["elements"] = json!([id]);
        run_err(&mut session, "joint.head", case);
        assert_eq!(fingerprint(&session), before);
    }
}

/// Straight lines have a processing in BTLx; a curve is named as left out instead of being written as something else.
#[test]
fn a_profile_goes_to_the_machine_or_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let head = |shape| json!({"shape": shape, "length": 120.0, "depth": 80.0});
    let edge = |shape, size| json!({"shape": shape, "size": size});
    for (command, values, is_written) in [
        ("joint.head", head("slope"), true),
        ("joint.head", head("step"), true),
        ("joint.head", head("ogee"), false),
        ("joint.edge_profile", edge("step", 20.0), true),
        // So small that its strokes would do as pockets, and large.
        ("joint.edge_profile", edge("round", 5.0), false),
        ("joint.edge_profile", edge("round", 40.0), false),
    ] {
        let (mut session, id) = with_beam();
        let case = format!("{command} {values}");
        let (shape, size) = (values["shape"].as_str().unwrap(), &values["size"]);
        let path = dir.path().join(format!("{command} {shape} {size}.btlx"));
        let mut values = values;
        values["elements"] = json!([id]);
        run(&mut session, command, values);
        let done = run(&mut session, "file.export_btlx", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        let is_name = |note: &str| note.starts_with("Head, ") || note.starts_with("Edge profile, ");
        let named = done.notes.iter().any(|note| is_name(&note.en));
        assert_eq!(named, !is_written, "{case}: {:?}", done.notes);
        assert_eq!(text.contains("<StartX>"), is_written, "{case}: {text}");
    }
}

/// The joints of a call and the wood that went with them.
fn profiled(session: &mut Session, element: u64, mut values: Value) -> (Vec<u64>, f64) {
    let before = wood(session, element).0;
    values["elements"] = json!([element]);
    let made = run(session, "joint.edge_profile", values);
    let joints = made.value["joints"].as_array().unwrap();
    let joints = joints.iter().map(|joint| joint.as_u64().unwrap()).collect();
    (joints, before - wood(session, element).0)
}

#[test]
fn an_edge_profile_takes_what_was_derived_by_hand_and_tells_its_measures() {
    // A quarter of a circle has pi / 4 of the square round it, of an ellipse as much of the rectangle.
    let quarter = std::f64::consts::FRAC_PI_4;
    let cases = [
        (
            json!({"edges": "top_front", "shape": "round", "size": 20.0}),
            1,
            (1.0 - quarter) * 20.0 * 20.0 * 3000.0,
            [[0, 20, 200], [3000, 0, 180]],
        ),
        (
            json!({}),
            4,
            4.0 * (1.0 - quarter) * 10.0 * 10.0 * 3000.0,
            [[0, 70, 0], [3000, 80, 190]],
        ),
        (
            json!({"edges": "bottom_back", "shape": "cove", "size": 30.0, "depth": 15.0}),
            1,
            quarter * 30.0 * 15.0 * 3000.0,
            [[0, 50, 0], [3000, 80, 15]],
        ),
        (
            json!({"edges": "front", "shape": "ogee", "size": 24.0}),
            2,
            2.0 * 0.5 * 24.0 * 24.0 * 3000.0,
            [[0, 24, 200], [0, 0, 24]],
        ),
        (
            json!({"edges": "bottom_front", "shape": "step", "size": 20.0, "depth": 10.0,
                "from_start": 500.0, "from_end": 300.0}),
            1,
            20.0 * 10.0 * 2200.0,
            [[500, 20, 10], [2700, 0, 10]],
        ),
        // Both roundings of the underside meet in its middle.
        (
            json!({"edges": "bottom", "size": 40.0}),
            2,
            2.0 * (1.0 - quarter) * 40.0 * 40.0 * 3000.0,
            [[0, 40, 0], [3000, 80, 40]],
        ),
    ];
    for (given, count, wanted, places) in cases {
        let (mut session, id) = with_beam();
        let (joints, gone) = profiled(&mut session, id, given.clone());
        assert_eq!(joints.len(), count, "{given}");
        assert!((gone - wanted).abs() < 0.5, "{given}: {gone}, not {wanted}");
        let corners = wood(&mut session, id).1;
        for place in places {
            assert!(corners.contains(&place.map(|at| at * 100)), "{given}");
        }
        let shown = joint_params(&session, joints[0]);
        let mut told = given.clone();
        if count > 1 {
            told.as_object_mut().unwrap().remove("edges");
        }
        assert!(are_in(&told, &shown), "{given} became {shown}");
    }
}

#[test]
fn an_edge_profile_goes_along_with_its_timber() {
    let (mut session, id) = with_beam();
    let given = json!({"edges": "top_front", "shape": "step", "size": 10.0, "depth": 20.0,
        "from_start": 200.0, "from_end": 100.0});
    let (joints, _) = profiled(&mut session, id, given.clone());
    let on = |session: &Session, element: u64| {
        let all = session.joints();
        let own = all.iter().filter(|joint| joint.elements == [element]);
        own.map(|joint| joint_params(session, joint.id))
            .collect::<Vec<Value>>()
    };
    let longer = json!({"elements": [id], "end": "end", "by": 500});
    run(&mut session, "modify.length", longer);
    let thicker = json!({"elements": [id], "width": 140, "height": 120});
    run(&mut session, "modify.section", thicker);
    assert!(are_in(&given, &joint_params(&session, joints[0])));
    let whole = wood(&mut session, id);
    let gone = 140.0 * 120.0 * 3500.0 - whole.0;
    assert!((gone - 10.0 * 20.0 * 3200.0).abs() < 0.5, "{gone}");

    // Cut in two there is no stop at the cut, and put together it is one again.
    let split = json!({"elements": [id], "point": [1500, 0, 0], "normal": [1, 0, 0]});
    let outcome = run(&mut session, "modify.split", split);
    let second = outcome.value["pieces"][0][1].as_u64().unwrap();
    for (element, stops) in [(id, [200.0, 0.0]), (second, [0.0, 100.0])] {
        let shown = on(&session, element);
        assert_eq!(shown.len(), 1, "{shown:?}");
        let stops = json!({"from_start": stops[0], "from_end": stops[1]});
        assert!(are_in(&stops, &shown[0]), "{shown:?}");
    }
    run(
        &mut session,
        "modify.merge",
        json!({"elements": [id, second]}),
    );
    let shown = on(&session, id);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(are_in(&given, &shown[0]), "{shown:?}");
    assert_eq!(wood(&mut session, id), whole);

    // A mirror in the middle of the timber puts it on the other side.
    let middle = (whole.1.iter().map(|at| at[1]).min().unwrap()
        + whole.1.iter().map(|at| at[1]).max().unwrap())
        / 2;
    let mirror =
        json!({"elements": [id], "point": [0, middle as f64 / 100.0, 0], "normal": [0, 1, 0]});
    run(&mut session, "modify.mirror", mirror);
    let mut mirrored: Vec<[i64; 3]> = whole
        .1
        .iter()
        .map(|at| [at[0], 2 * middle - at[1], at[2]])
        .collect();
    mirrored.sort_unstable();
    let mut is: Vec<[i64; 3]> = wood(&mut session, id).1.into_iter().collect();
    is.sort_unstable();
    assert_eq!(is, mirrored);
}

#[test]
fn an_edge_profile_that_makes_no_sense_is_refused() {
    let (mut session, id) = with_beam();
    let round = json!({"start": [0, 900, 0], "end": [3000, 900, 0], "diameter": 100});
    let round = run(&mut session, "beam.round", round);
    let ObjectRef::Element(round) = round.created[0] else {
        panic!("{round:?}");
    };
    let (joints, _) = profiled(&mut session, id, json!({"edges": "top_front"}));
    let before = fingerprint(&session);
    for (command, case) in [
        // No edge, as wide as the timber, as high as it, and nothing left between the ends.
        ("joint.edge_profile", json!({"elements": [round]})),
        ("joint.edge_profile", json!({"elements": [id], "size": 80})),
        (
            "joint.edge_profile",
            json!({"elements": [id], "size": 20, "depth": 200}),
        ),
        (
            "joint.edge_profile",
            json!({"elements": [id], "from_start": 2000, "from_end": 1000}),
        ),
        // One profile has one edge.
        (
            "joint.edit",
            json!({"joint": joints[0], "params": {"edges": "top"}}),
        ),
    ] {
        run_err(&mut session, command, case);
        assert_eq!(fingerprint(&session), before);
    }
}

#[test]
fn an_edge_profile_goes_with_the_saw_or_is_whole_again() {
    // The saw takes 1300 to 1700, and all of the profile lies in it.
    let (mut session, id) = with_beam();
    let given = json!({"edges": "top_front", "from_start": 1400, "from_end": 1400});
    profiled(&mut session, id, given);
    let split = json!({"elements": [id], "point": [1500, 0, 0], "normal": [1, 0, 0], "gap": 400});
    let done = run(&mut session, "modify.split", split);
    assert_eq!(session.joints().len(), 0);
    let gone = done.notes.iter();
    let gone = gone.filter(|note| note.de.contains("ist entfallen"));
    assert_eq!(gone.count(), 1, "{:?}", done.notes);

    // On beams that lie askew the pieces add up to a hair more or less than the whole.
    for k in [2.0_f64, 13.0, 21.0] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let (sin, cos) = (k * 0.097).sin_cos();
        let way = [cos, sin].map(|part| part * (2000.0 + 13.37 * k));
        let at = |t: f64| [11.3 + way[0] * t, 7.7 + way[1] * t, 3.1 + 300.0 * t];
        let id = beam(&mut session, at(0.0), at(1.0), 80.0, 200.0);
        let (_, gone) = profiled(&mut session, id, json!({"edges": "top_front"}));
        let split =
            json!({"elements": [id], "point": at(0.3137), "normal": [way[0], way[1], 300.0]});
        let outcome = run(&mut session, "modify.split", split);
        let second = outcome.value["pieces"][0][1].as_u64().unwrap();
        let whole = json!({"elements": [id, second]});
        run(&mut session, "modify.merge", whole);
        assert_eq!(session.joints().len(), 1, "{k}");
        let length = way[0].hypot(way[1]).hypot(300.0);
        let left = 80.0 * 200.0 * length - wood(&mut session, id).0;
        assert!((left - gone).abs() < 0.5, "{k}: {left}, not {gone}");
    }
}

/// The strokes of a curve are no places that somebody measures; where it begins and ends is.
#[test]
fn a_profile_is_dimensioned_where_it_begins_and_ends() {
    let dir = tempfile::tempdir().unwrap();
    for (command, given, wanted) in [
        (
            "joint.edge_profile",
            json!({"edges": "top_front", "size": 40.0, "from_start": 400.0}),
            ["40", "160", "400"],
        ),
        // An ellipse, whose strokes differ in length.
        (
            "joint.edge_profile",
            json!({"edges": "top_front", "shape": "cove", "size": 30.0, "depth": 60.0}),
            ["30", "140", "3000"],
        ),
        (
            "joint.head",
            json!({"length": 160.0, "depth": 100.0}),
            ["100", "160", "2840"],
        ),
    ] {
        let (mut session, id) = with_beam();
        let mut values = given.clone();
        values["elements"] = json!([id]);
        run(&mut session, command, values);
        let path = dir.path().join(format!("{}.svg", wanted[0]));
        let sheet = json!({"path": path, "elements": [id]});
        let done = run(&mut session, "sheet.part", sheet);
        assert_eq!(done.value["omitted"], 0, "{given}: {:?}", done.notes);
        let text = std::fs::read_to_string(&path).unwrap();
        for place in wanted {
            assert!(
                text.contains(&format!(">{place}</text>")),
                "{given}: {place}"
            );
        }
    }
}
