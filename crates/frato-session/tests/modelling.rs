#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;

use common::*;
use frato_command::{Cell, CommandError, CommandHost};
use frato_geom::DVec3;
use frato_io_native::Format;
use frato_session::Session;
use serde_json::{Value, json};

/// The world positions of the elements' frame origins, by id.
fn origins(session: &mut Session) -> Vec<(u64, [f64; 3])> {
    session.wait_idle();
    session
        .scene()
        .items
        .iter()
        .map(|i| {
            let o = i.frame.origin();
            (i.id, [o.x, o.y, o.z])
        })
        .collect()
}

fn bad_name(error: CommandError) -> String {
    match error {
        CommandError::BadParameter { name, .. } => name,
        other => panic!("{other:?}"),
    }
}

/// A beam of the same section and length at the same place is made as asked, and the answer says that
/// one is there already; a beam that differs in any of the three is made without a word.
#[test]
fn an_equal_beam_at_the_same_place_is_made_and_told() {
    let (mut session, _) = Fake::session();
    let make = |session: &mut Session, end: f64, height: f64| {
        let line = json!({"start": [0, 0, 0], "end": [end, 0, 0], "width": 120, "height": height});
        run(session, "beam.create", line)
    };
    // (end, height, is the first beam's twin)
    for (end, height, twin) in [
        (3000.0, 200.0, false),
        (3000.0, 200.0, true),
        (3000.0, 240.0, false),
        (3500.0, 200.0, false),
    ] {
        let out = make(&mut session, end, height);
        let told = out
            .notes
            .iter()
            .any(|note| note.de.contains("jetzt liegen zwei da"));
        assert_eq!(told, twin, "{end} x {height}");
    }
    assert_eq!(origins(&mut session).len(), 4);
}

/// The beam lies from the origin along X, 1000 long, 80 wide and 200 high: the middle of its box is at
/// 500, 40, 100. Where the copies begin is turned or moved by hand.
#[test]
fn moving_copying_and_turning_are_told_by_direction_by_points_or_by_axis() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let half = 100.0 * std::f64::consts::FRAC_1_SQRT_2;
    let origin = [0.0; 3];
    for (command, params, expected) in [
        (
            "modify.move",
            json!({"along": "z", "distance": -20}),
            vec![[0.0, 0.0, -20.0]],
        ),
        (
            "modify.move",
            json!({"way": "points", "from": [100, 100, 0], "to": [400, 100, 50]}),
            vec![[300.0, 0.0, 50.0]],
        ),
        (
            "modify.copy",
            json!({"along": "y", "distance": -300, "count": 2}),
            vec![origin, [0.0, -300.0, 0.0], [0.0, -600.0, 0.0]],
        ),
        (
            "modify.copy",
            json!({"from": [0, 0, 0], "to": [0, 500, 0]}),
            vec![origin, [0.0, 500.0, 0.0]],
        ),
        // 500 long, 3 in X to 4 in Z; what is left before the target is a tenth of it.
        (
            "modify.move",
            json!({"from": [0, 0, 0], "to": [300, 0, 400], "stop_short": 50}),
            vec![[270.0, 0.0, 360.0]],
        ),
        // Back along X by 300 without the last 100, each time.
        (
            "modify.copy",
            json!({"along": "x", "from": [400, 0, 0], "to": [100, 70, 0], "stop_short": 100, "count": 2}),
            vec![origin, [-200.0, 0.0, 0.0], [-400.0, 0.0, 0.0]],
        ),
        // Nearer to the target than that already, so it goes away from it.
        (
            "modify.move",
            json!({"from": [0, 0, 0], "to": [0, 30, 0], "stop_short": 50}),
            vec![[0.0, -20.0, 0.0]],
        ),
        (
            "modify.copy",
            json!({"by": [1, 2, 3]}),
            vec![origin, [1.0, 2.0, 3.0]],
        ),
        // From the middle the beginning lies at -500, -40, then at 40, -500, then at 500, 40.
        (
            "modify.copy",
            json!({"way": "turn", "angle": quarter, "count": 2}),
            vec![origin, [540.0, -460.0, 0.0], [1000.0, 80.0, 0.0]],
        ),
        // The line stands at 0, 1000; from there the beginning lies at 0, -1000, then at 1000, 0.
        (
            "modify.copy",
            json!({"about": "points", "from": [0, 1000, 0], "to": [0, 1000, 500],
            "angle": quarter}),
            vec![origin, [1000.0, 1000.0, 0.0]],
        ),
        // Seen against X, straight down turns towards +Y.
        (
            "modify.rotate",
            json!({"about": "x", "centre": [0, 0, 100], "angle": quarter}),
            vec![[0.0, 100.0, 100.0]],
        ),
        (
            "modify.rotate",
            json!({"axis": [0, 0, -2], "centre": [0, 1000, 0], "angle": quarter}),
            vec![[-1000.0, 1000.0, 0.0]],
        ),
        // From one direction to another: the beginning lies 1000 before the point in X, then in Y.
        (
            "modify.rotate",
            json!({"centre": [1000, 0, 0], "facing": origin, "towards": [1000, -700, 0]}),
            vec![[1000.0, -1000.0, 0.0]],
        ),
        // It lies 300 before the point in X and 400 in Y, so 500 away. Laid along an axis it goes to the nearer end of it,
        // and how high the points are does not count.
        (
            "modify.rotate",
            json!({"centre": [300, 400], "facing": [0, 0, 900], "onto": "x"}),
            vec![[-200.0, 400.0, 0.0]],
        ),
        (
            "modify.rotate",
            json!({"centre": [300, 400], "facing": [0, 0], "onto": "y"}),
            vec![[300.0, -100.0, 0.0]],
        ),
        // About X, from straight down to half way up on the side of Y.
        (
            "modify.copy",
            json!({"about": "x", "centre": [0, 0, 100], "facing": origin, "towards": [0, 50, 150]}),
            vec![origin, [0.0, half, 100.0 + half]],
        ),
    ] {
        let (mut session, _) = Fake::session();
        beam(&mut session, origin, [1000.0, 0.0, 0.0], 80.0, 200.0);
        run(&mut session, "edit.select", json!({"mode": "all"}));
        let outcome = run(&mut session, command, params.clone());
        if params["onto"] == "x" {
            // From (-300, -400) to -X.
            assert!(outcome.notes[0].de.ends_with("53,1° gedreht."));
        }
        let found = origins(&mut session);
        assert_eq!(found.len(), expected.len(), "{params}");
        for ((_, found), expected) in found.iter().zip(&expected) {
            let off = found.iter().zip(expected).map(|(a, b)| (a - b).abs());
            assert!(off.fold(0.0, f64::max) < 1e-9, "{params}: {found:?}");
        }
    }

    // Which value is named in the refusal.
    let (mut session, _) = Fake::session();
    beam(&mut session, origin, [1000.0, 0.0, 0.0], 80.0, 200.0);
    run(&mut session, "edit.select", json!({"mode": "all"}));
    for (command, params, key) in [
        ("modify.move", json!({}), "along"),
        ("modify.move", json!({"along": "x"}), "distance"),
        (
            "modify.move",
            json!({"by": [1, 0, 0], "from": [0, 0, 0], "to": [1, 0, 0]}),
            "from",
        ),
        ("modify.move", json!({"from": [0, 0, 0]}), "to"),
        (
            "modify.move",
            json!({"way": "points", "along": "x", "distance": 5}),
            "along",
        ),
        (
            "modify.copy",
            json!({"way": "distance", "along": "x", "distance": 5, "angle": 1}),
            "angle",
        ),
        (
            "modify.copy",
            json!({"along": "x", "distance": 0}),
            "distance",
        ),
        ("modify.copy", json!({"way": "turn"}), "angle"),
        ("modify.rotate", json!({"facing": [9, 0, 0]}), "towards"),
        ("modify.rotate", json!({"onto": "x"}), "facing"),
        (
            "modify.rotate",
            json!({"facing": [9, 0, 0], "onto": "x", "angle": 1}),
            "angle",
        ),
        // Along the axis of the turn there is no direction.
        (
            "modify.rotate",
            json!({"centre": origin, "facing": [0, 0, 9], "onto": "x"}),
            "facing",
        ),
        (
            "modify.rotate",
            json!({"centre": origin, "facing": [9, 0, 0], "onto": "z"}),
            "onto",
        ),
        (
            "modify.copy",
            json!({"centre": origin, "facing": [9, 0, 0], "towards": [5, 0, 0]}),
            "towards",
        ),
        (
            "modify.rotate",
            json!({"about": "x", "axis": [0, 0, 1], "angle": 1}),
            "axis",
        ),
        (
            "modify.rotate",
            json!({"about": "points", "from": [1, 1, 1], "to": [1, 1, 1], "angle": 1}),
            "to",
        ),
        (
            "modify.move",
            json!({"along": "x", "distance": 5, "from": [0, 0, 0], "to": [1, 0, 0]}),
            "from",
        ),
        // A distance has no target, and a target square to the direction no side to stop on.
        (
            "modify.move",
            json!({"along": "x", "distance": 5, "stop_short": 1}),
            "stop_short",
        ),
        (
            "modify.move",
            json!({"by": [5, 0, 0], "stop_short": 1}),
            "stop_short",
        ),
        (
            "modify.copy",
            json!({"about": "z", "angle": 1, "stop_short": 1}),
            "stop_short",
        ),
        (
            "modify.move",
            json!({"along": "x", "from": [0, 0, 0], "to": [0, 9, 0], "stop_short": 1}),
            "to",
        ),
        ("modify.divide", json!({"parts": 2}), "along"),
        (
            "modify.divide",
            json!({"along": "l", "distance": 0, "parts": 2}),
            "distance",
        ),
        ("modify.mirror", json!({"point": [0, 0, 0]}), "normal"),
        ("modify.mirror", json!({"along": "l"}), "distance"),
        (
            "modify.mirror",
            json!({"along": "l", "distance": 5, "point": [0, 0, 0]}),
            "point",
        ),
        (
            "modify.mirror",
            json!({"along": "l", "point": [0, 0, 0], "normal": [1, 0, 0]}),
            "normal",
        ),
        // The fourth quarter turn is the original again, and so is the first whole one.
        (
            "modify.copy",
            json!({"about": "z", "angle": quarter, "count": 5}),
            "count",
        ),
        (
            "modify.copy",
            json!({"about": "z", "angle": -4.0 * quarter}),
            "angle",
        ),
    ] {
        let before = fingerprint(&session);
        let error = run_err(&mut session, command, params.clone());
        assert_eq!(bad_name(error), key, "{params}");
        assert_eq!(before, fingerprint(&session));
    }
}

/// The cleat begins 300 behind the start of the first beam, 700 before its end and 200 before its middle, on the
/// side at 80 and 50 above the bottom. The second beam is 2000 long and runs along Y, so its width goes to -X from
/// 5000, and that side is at 4920. The third one runs as the first one does, 1000 higher.
#[test]
fn what_lies_at_one_element_is_copied_to_others_in_the_same_place() {
    let (mut s, _) = Fake::session();
    let first = beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let across = beam(
        &mut s,
        [5000.0, 1000.0, 0.0],
        [5000.0, 3000.0, 0.0],
        80.0,
        200.0,
    );
    let above = beam(
        &mut s,
        [0.0, 5000.0, 1000.0],
        [2000.0, 5000.0, 1000.0],
        80.0,
        200.0,
    );
    let cleat = beam(&mut s, [300.0, 80.0, 50.0], [500.0, 80.0, 50.0], 40.0, 60.0);
    let bolt = json!({"start": [400, 0, 80], "end": [400, 120, 80], "diameter": 12});
    run(&mut s, "fastener.create", bolt);
    // All of them are chosen: what gives and what gets the place is no copy.
    let call =
        json!({"elements": [first, across, cleat], "from": first, "to": [across, above, first]});
    let state = |s: &Session| (drawn(s), s.joints());
    let before = state(&s);
    for (end, y, x) in [
        ("start", 1300.0, 300.0),
        ("middle", 1800.0, 800.0),
        ("end", 2300.0, 1300.0),
    ] {
        let mut call = call.clone();
        call["end"] = json!(end);
        let outcome = run(&mut s, "modify.transfer", call);
        let copies: [u64; 2] = serde_json::from_value(outcome.value["elements"].clone()).unwrap();
        let expected = [
            ([4880.0, y, 50.0], [4920.0, y + 200.0, 110.0]),
            ([x, 5080.0, 1050.0], [x + 200.0, 5120.0, 1110.0]),
        ];
        for (copy, (low, high)) in copies.into_iter().zip(expected) {
            let place = s.place(copy).unwrap();
            for n in 0..3 {
                assert!((place.low[n] - low[n]).abs() < 1e-6, "{end}: {place:?}");
                assert!((place.high[n] - high[n]).abs() < 1e-6, "{end}: {place:?}");
            }
        }
        // Each copy has a bolt to the beam at which it lies.
        let joints: Vec<Vec<u64>> = s.joints().into_iter().map(|own| own.elements).collect();
        assert_eq!(
            joints[1..],
            [[across, copies[0]], [above, copies[1]]],
            "{end}"
        );
        run(&mut s, "edit.undo", json!({}));
        // All of it was one step.
        assert_eq!(before, state(&s));
    }

    let before = fingerprint(&s);
    for call in [
        json!({"elements": [cleat], "from": first, "to": [first]}),
        json!({"elements": [first, across], "from": first, "to": [across]}),
    ] {
        run_err(&mut s, "modify.transfer", call);
        assert_eq!(before, fingerprint(&s));
    }
}

/// The timber goes from 0 to 200, 300, 600, so it is 700 long and no axis of the drawing is one of its own. Its
/// width lies level and square to that, and its height square to both.
#[test]
fn the_length_width_and_height_of_a_part_are_directions_in_every_command() {
    let root = 13.0_f64.sqrt();
    let axes = [
        ("l", "Länge", 700.0, [2.0 / 7.0, 3.0 / 7.0, 6.0 / 7.0]),
        ("w", "Breite", 80.0, [-3.0 / root, 2.0 / root, 0.0]),
        (
            "h",
            "Höhe",
            200.0,
            [-12.0, -18.0, 13.0].map(|own| own / (7.0 * root)),
        ),
    ];
    for (letter, called, size, unit) in axes {
        // How far the middles of the parts lie from where it was, along the direction. A point counts by its part
        // along it: 100 along X is 100 times the first number.
        let cases = [
            ("modify.move", json!({"distance": -70}), vec![-70.0]),
            (
                "modify.move",
                json!({"from": [0, 50, 9], "to": [100, 50, 9]}),
                vec![100.0 * unit[0]],
            ),
            (
                "modify.copy",
                json!({"distance": 50, "count": 2}),
                vec![0.0, 50.0, 100.0],
            ),
            (
                "modify.stretch",
                json!({"way": "side", "distance": 30}),
                vec![30.0],
            ),
            // One half of it on each side of the gap.
            (
                "modify.mirror",
                json!({"distance": 60}),
                vec![0.0, size + 60.0],
            ),
            // It begins at this point, and so does its image.
            (
                "modify.mirror",
                json!({"point": [0, 0, 0]}),
                vec![0.0, -size],
            ),
            (
                "modify.divide",
                json!({"distance": 90, "parts": 3}),
                vec![0.0, 30.0, 60.0],
            ),
            (
                "modify.divide",
                json!({"from": [0, 0, 0], "to": [90, 0, 0], "parts": 1, "last": true}),
                vec![0.0, 90.0 * unit[0]],
            ),
        ];
        for (command, mut params, expected) in cases {
            let (mut session, _) = Fake::session();
            let askew = beam(&mut session, [0.0; 3], [200.0, 300.0, 600.0], 80.0, 200.0);
            params["elements"] = json!([askew]);
            params["along"] = json!(letter);
            let middle = |session: &Session, id: u64| {
                let place = session.place(id).unwrap();
                [0, 1, 2].map(|n| (place.low[n] + place.high[n]) / 2.0)
            };
            let before = middle(&session, askew);
            let outcome = run(&mut session, command, params.clone());
            let note = outcome.notes.last().unwrap();
            assert!(
                note.de.contains(called) && note.de.contains("#1"),
                "{note:?}"
            );
            let ids: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
            assert_eq!(ids.len(), expected.len(), "{command} {params}");
            for (id, far) in ids.into_iter().zip(expected) {
                let after = middle(&session, id);
                for n in 0..3 {
                    let off = after[n] - before[n] - far * unit[n];
                    assert!(off.abs() < 1e-6, "{command} {params}: {after:?}");
                }
            }
        }
    }

    // The part that is named counts and not the one that moves; without a name it is the first one chosen.
    for (more, expected) in [
        (json!({}), [0.0, 0.0, 70.0]),
        (json!({"axes_of": 1}), [20.0, 30.0, 60.0]),
    ] {
        let (mut session, _) = Fake::session();
        beam(&mut session, [0.0; 3], [200.0, 300.0, 600.0], 80.0, 200.0);
        let post = beam(&mut session, [0.0; 3], [0.0, 0.0, 500.0], 80.0, 200.0);
        let mut params = json!({"elements": [post, 1], "along": "l", "distance": 70});
        params
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let before = session.place(post).unwrap().low;
        run(&mut session, "modify.move", params);
        let after = session.place(post).unwrap().low;
        for n in 0..3 {
            assert!(
                (after[n] - before[n] - expected[n]).abs() < 1e-6,
                "{after:?}"
            );
        }
    }
}

/// A wall that is copied by turning is a wall again as long as it stands.
#[test]
fn a_wall_that_was_copied_by_turning_is_another_wall() {
    let (mut session, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [3000, 0, 0], "height": 2500});
    run(&mut session, "wall.create", wall);
    run(&mut session, "edit.select", json!({"mode": "all"}));
    let turn = json!({"about": "z", "centre": [0, 0, 0], "angle": std::f64::consts::FRAC_PI_2,
        "count": 2});
    run(&mut session, "modify.copy", turn);
    let higher = json!({"wall": 2, "height": 3000});
    run(&mut session, "wall.edit", higher);
    let higher = json!({"wall": 3, "height": 3000});
    run(&mut session, "wall.edit", higher);
    session.wait_idle();
    // The first copy runs along Y now and the second back along X, and their top plates went up with the new height.
    type Turned = fn([f64; 3]) -> [f64; 2];
    let ways: [(&str, Turned); 2] = [
        ("Wand 2", |[x, y, _]| [y, x]),
        ("Wand 3", |[x, y, _]| [-x, y]),
    ];
    for (name, along_and_across) in ways {
        let own = session.elements().into_iter();
        let own = own.filter(|own| own.group == name).map(|own| own.id);
        let own: Vec<u64> = own.collect();
        let scene = session.scene();
        let items = scene.items.iter().filter(|item| own.contains(&item.id));
        let corners: Vec<[f64; 3]> = items.map(|item| item.frame.origin().to_array()).collect();
        let places = corners.iter().map(|corner| along_and_across(*corner));
        let places: Vec<[f64; 2]> = places.collect();
        let is_in_line = |[along, across]: &[f64; 2]| across.abs() < 250.0 && *along > -1.0;
        assert!(
            !places.is_empty() && places.iter().all(is_in_line),
            "{name}"
        );
        assert!(places.iter().any(|[along, _]| *along > 2500.0), "{name}");
        assert!(corners.iter().any(|[_, _, z]| *z > 2800.0), "{name}");
    }

    // Turned by nothing a wall stays one, also about an axis that would lay it down.
    run(&mut session, "edit.select", json!({"mode": "all"}));
    let before = (fingerprint(&session), session.constructions());
    for angle in [0.0, std::f64::consts::TAU] {
        let nothing = json!({"about": "x", "angle": angle});
        let outcome = run(&mut session, "modify.rotate", nothing);
        assert!(outcome.notes[0].de.starts_with("Nichts geändert"));
    }
    assert_eq!(before, (fingerprint(&session), session.constructions()));

    // Turned about an axis that leans it is no wall any more, and that is said.
    run(&mut session, "edit.select", json!({"mode": "all"}));
    let tilt = json!({"axis": [1, 0, 1], "angle": std::f64::consts::FRAC_PI_2});
    let outcome = run(&mut session, "modify.copy", tilt);
    assert!(
        outcome
            .notes
            .iter()
            .any(|note| note.de.contains("gekippte Kopie einer Wand"))
    );
    assert!(session.elements().iter().all(|own| own.group != "Wand 4"));
}

#[test]
fn divide_copies_at_equal_steps_along_the_stretch() {
    // A stretch of 1000 mm along X; the element stands at x = 0. Expected x of the copies by hand.
    let cases: [(Value, Option<Vec<f64>>); 8] = [
        (json!({"parts": 4}), Some(vec![250.0, 500.0, 750.0])),
        (
            json!({"parts": 4, "last": true}),
            Some(vec![250.0, 500.0, 750.0, 1000.0]),
        ),
        (json!({"parts": 1, "last": true}), Some(vec![1000.0])),
        (json!({"spacing": 300.0}), Some(vec![300.0, 600.0, 900.0])),
        (json!({"spacing": 250.0}), Some(vec![250.0, 500.0, 750.0])),
        (
            json!({"spacing": 250.0, "last": true}),
            Some(vec![250.0, 500.0, 750.0, 1000.0]),
        ),
        (json!({"spacing": 2000.0}), None),
        (json!({"parts": 1}), None),
    ];
    for (params, expected) in cases {
        let (mut session, _) = Fake::session();
        let a = beam(&mut session, [0.0; 3], [100.0, 0.0, 0.0], 80.0, 200.0);
        let mut call = json!({"elements": [a], "from": [0, 0, 0], "to": [1000, 0, 0]});
        call.as_object_mut()
            .unwrap()
            .extend(params.as_object().unwrap().clone());
        match expected {
            Some(xs) => {
                run(&mut session, "modify.divide", call);
                let mut found: Vec<f64> = origins(&mut session).iter().map(|o| o.1[0]).collect();
                found.sort_by(f64::total_cmp);
                let mut want = vec![0.0];
                want.extend(xs);
                assert_eq!(found, want, "{params}");
                assert_eq!(session.document().undo.unwrap().de, "Verteilen");
            }
            None => {
                let before = fingerprint(&session);
                run_err(&mut session, "modify.divide", call);
                assert_eq!(before, fingerprint(&session), "{params}");
            }
        }
    }
    // `parts` and `spacing` together, or neither, say which to give.
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [100.0, 0.0, 0.0], 80.0, 200.0);
    for params in [json!({}), json!({"parts": 2, "spacing": 100})] {
        let mut call = json!({"elements": [a], "from": [0, 0, 0], "to": [1000, 0, 0]});
        call.as_object_mut()
            .unwrap()
            .extend(params.as_object().unwrap().clone());
        assert_eq!(
            bad_name(run_err(&mut session, "modify.divide", call)),
            "parts"
        );
    }
}

#[test]
fn like_takes_what_is_not_given_and_only_from_the_right_kind() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 60.0, 140.0);
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "name": "Sparren", "material": "C24"}),
    );
    let panel = made(
        &run(
            &mut session,
            "panel.create",
            json!({"origin": [0, 5000, 0], "length": 2000, "width": 1000,
            "thickness": 24, "name": "Schalung", "material": "OSB"}),
        ),
        "element",
    );
    let view = |s: &Session, id: u64| s.elements().into_iter().find(|e| e.id == id).unwrap();
    // The beam keeps section, name and material; what is given wins.
    let b = made(
        &run(
            &mut session,
            "beam.create",
            json!({"start": [0, 500, 0], "end": [2000, 500, 0], "like": a}),
        ),
        "element",
    );
    let v = view(&session, b);
    assert_eq!((v.width, v.height, v.length), (60.0, 140.0, 2000.0));
    assert_eq!((v.name.as_str(), v.material.as_str()), ("Sparren", "C24"));
    let c = made(
        &run(
            &mut session,
            "beam.create",
            json!({"start": [0, 900, 0], "end": [500, 900, 0],
        "like": a, "height": 100, "material": "GL24h"}),
        ),
        "element",
    );
    let v = view(&session, c);
    assert_eq!(
        (v.width, v.height, v.material.as_str()),
        (60.0, 100.0, "GL24h")
    );
    // The panel keeps thickness, size, name and material.
    let p = made(
        &run(
            &mut session,
            "panel.create",
            json!({"origin": [0, 7000, 0], "like": panel}),
        ),
        "element",
    );
    let v = view(&session, p);
    assert_eq!((v.length, v.width, v.height), (2000.0, 1000.0, 24.0));
    assert_eq!((v.name.as_str(), v.material.as_str()), ("Schalung", "OSB"));
    // A panel without length and without a model to take it from.
    assert_eq!(
        bad_name(run_err(
            &mut session,
            "panel.create",
            json!({"origin": [0, 0, 0]})
        )),
        "length"
    );
    // The wrong kind of model.
    assert_eq!(
        bad_name(run_err(
            &mut session,
            "beam.create",
            json!({"start": [0, 0, 0], "end": [1, 0, 0], "like": panel})
        )),
        "like"
    );
    assert_eq!(
        bad_name(run_err(
            &mut session,
            "panel.create",
            json!({"origin": [0, 0, 0], "like": a})
        )),
        "like"
    );
}

/// The third point only says where the side across runs, so none of these lies at a corner.
#[test]
fn a_panel_by_three_points_lies_stands_or_leans() {
    let (mut session, _) = Fake::session();
    // (points, length and width, where the frame begins, its X, Y and Z)
    for (points, measures, frame) in [
        // 600 back and 800 up is 1000; it grows square to that, up and to the front.
        (
            [[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], [300.0, 600.0, 800.0]],
            (2000.0, 1000.0),
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.6, 0.8],
                [0.0, -0.8, 0.6],
            ],
        ),
        // Upright along Y, and the third point below: it grows towards +X and begins at the lower corner.
        (
            [[0.0, 0.0, 1000.0], [0.0, 2000.0, 1000.0], [0.0, 500.0, 0.0]],
            (2000.0, 1000.0),
            [
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0],
            ],
        ),
        // Level, and clockwise seen from above: it grows upwards all the same.
        (
            [[0.0, 0.0, 0.0], [0.0, 1000.0, 0.0], [400.0, 300.0, 0.0]],
            (1000.0, 400.0),
            [
                [400.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [-1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
        ),
    ] {
        let [first, second, third] = points;
        let params = json!({"first": first, "second": second, "third": third});
        let id = made(&run(&mut session, "panel.rectangle", params), "element");
        let view = session.elements().into_iter().find(|e| e.id == id).unwrap();
        let off = (view.length - measures.0).abs() + (view.width - measures.1).abs();
        assert!(off < 1e-9, "{points:?}: {} x {}", view.length, view.width);
        session.wait_idle();
        let scene = session.scene();
        let found = scene.items.iter().find(|item| item.id == id).unwrap().frame;
        let found = [found.origin(), found.x(), found.y(), found.z()];
        for (found, expected) in found.into_iter().zip(frame) {
            let expected = frato_geom::DVec3::from_array(expected);
            assert!(found.distance(expected) < 1e-9, "{points:?}: {found}");
        }
    }
    for (second, third, key) in [
        ([0, 0, 0], [0, 9, 0], "second"),
        ([9, 0, 0], [500, 0, 0], "third"),
    ] {
        let params = json!({"first": [0, 0, 0], "second": second, "third": third});
        let error = run_err(&mut session, "panel.rectangle", params);
        assert_eq!(bad_name(error), key);
    }
}

#[test]
fn a_panel_by_outline_has_the_area_of_its_outline_less_the_holes() {
    let (mut session, _) = Fake::session();
    // An L, given clockwise seen from above, with a square hole of 200: 3 000 000 - 40 000 mm2.
    let l: Vec<[f64; 3]> = vec![
        [0.0, 0.0, 0.0],
        [0.0, 2000.0, 0.0],
        [1000.0, 2000.0, 0.0],
        [1000.0, 1000.0, 0.0],
        [2000.0, 1000.0, 0.0],
        [2000.0, 0.0, 0.0],
    ];
    let hole = vec![
        [100.0, 100.0, 0.0],
        [300.0, 100.0, 0.0],
        [300.0, 300.0, 0.0],
        [100.0, 300.0, 0.0],
    ];
    let id = made(
        &run(
            &mut session,
            "panel.outline",
            json!({"points": l, "holes": [hole], "thickness": 18,
            "material": "C24", "name": "L"}),
        ),
        "element",
    );
    session.wait_idle();
    let item = session
        .scene()
        .items
        .iter()
        .find(|i| i.id == id)
        .unwrap()
        .clone();
    assert!(
        (item.frame.z() - frato_geom::DVec3::Z).length() < 1e-12,
        "grows upwards"
    );
    let table = session.list("production", None).unwrap();
    let volume = table
        .columns
        .iter()
        .position(|c| c.key == "volume")
        .unwrap();
    match table.rows[0].cells[volume] {
        Cell::Number { value, .. } => {
            assert!((value - 2_960_000.0 * 18.0 * 1e-9).abs() < 1e-12, "{value}")
        }
        ref other => panic!("{other:?}"),
    }
    // An upright outline in the XZ plane keeps its points.
    let wall = vec![
        [0.0, 0.0, 0.0],
        [3000.0, 0.0, 0.0],
        [3000.0, 0.0, 2500.0],
        [0.0, 0.0, 2500.0],
    ];
    let w = made(
        &run(&mut session, "panel.outline", json!({"points": wall})),
        "element",
    );
    let v = session.elements().into_iter().find(|e| e.id == w).unwrap();
    assert_eq!((v.length, v.width), (3000.0, 2500.0));
    // Refusals: not one plane, one line, a hole outside, too few points.
    let cases = [
        json!({"points": [[0, 0, 0], [100, 0, 0], [100, 100, 50], [0, 100, 0]]}),
        json!({"points": [[0, 0, 0], [100, 0, 0], [200, 0, 0]]}),
        json!({"points": [[0, 0, 0], [100, 0, 0]]}),
        json!({"points": [[0, 0, 0], [100, 0, 0], [100, 100, 0]], "holes": [[[500, 500, 0], [600, 500, 0], [600, 600, 0]]]}),
    ];
    for params in cases {
        let before = fingerprint(&session);
        run_err(&mut session, "panel.outline", params.clone());
        assert_eq!(before, fingerprint(&session), "{params}");
    }
}

#[test]
fn touching_depends_on_the_panel_outline_not_its_starting_corner() {
    // Both traversals cover Y = -500..0 up to Z = 18. Only the strip at -500 rests on top.
    for (y, other) in [(0, -500), (-500, 0)] {
        let (mut s, _) = Fake::session();
        let points = [[0, y, 0], [1000, y, 0], [1000, other, 0], [0, other, 0]];
        run(
            &mut s,
            "panel.outline",
            json!({"points":points, "thickness":18}),
        );
        for at in [-500, 400] {
            let strip = json!({"origin":[100,at,18], "length":800, "width":100, "thickness":18});
            run(&mut s, "panel.create", strip);
        }
        run(&mut s, "edit.select", json!({"mode":"none"}));
        run(
            &mut s,
            "edit.select_like",
            json!({"elements":[1], "by":["touching"]}),
        );
        assert_eq!(s.selection(), [1, 2]);
    }
}

#[test]
fn select_like_adds_what_matches_in_every_given_respect() {
    let (mut session, _) = Fake::session();
    let mk = |s: &mut Session, y: f64, len: f64, h: f64, material: &str, name: &str| {
        let id = beam(s, [0.0, y, 0.0], [len, y, 0.0], 80.0, h);
        run(
            s,
            "edit.attributes",
            json!({"elements": [id], "material": material, "name": name}),
        );
        id
    };
    let a = mk(&mut session, 0.0, 3000.0, 200.0, "C24", "Pfosten");
    let b = mk(&mut session, 500.0, 3000.0, 200.0, "C24", "Riegel");
    let long = mk(&mut session, 1000.0, 4000.0, 200.0, "C24", "Pfosten");
    let gl = mk(&mut session, 1500.0, 3000.0, 200.0, "GL24h", "Pfosten");
    let thin = mk(&mut session, 2000.0, 3000.0, 100.0, "C24", "Pfosten");
    let panel = made(
        &run(
            &mut session,
            "panel.create",
            json!({"origin": [0, 9000, 0], "length": 3000, "width": 80, "thickness": 200, "material": "C24"}),
        ),
        "element",
    );
    run(
        &mut session,
        "joint.end_cut",
        json!({"element": a, "end": "end", "tilt": 0.3}),
    );
    run(
        &mut session,
        "joint.end_cut",
        json!({"element": b, "end": "end", "tilt": 0.3}),
    );
    // A sill of another width with a post on it: one has the mortise, the other the tenon.
    let sill = beam(
        &mut session,
        [0.0, 2500.0, 0.0],
        [5000.0, 2500.0, 0.0],
        120.0,
        200.0,
    );
    let post = [[1000.0, 2520.0, 200.0], [1000.0, 2520.0, 2700.0]];
    let post = beam(&mut session, post[0], post[1], 90.0, 90.0);
    // The diameter is the post's width and height, but not its square section.
    let round = json!({"start":[0,4000,0], "end":[2300,4000,0], "diameter":90});
    let round = made(&run(&mut session, "beam.round", round), "element");
    for (command, params) in [
        (
            "edit.attributes",
            json!({"elements": [a, long], "subgroup": "Nord"}),
        ),
        (
            "edit.attributes",
            json!({"elements": [a, gl], "comment": "sichtbar"}),
        ),
        ("joint.tenon", json!({"guest": post, "host": sill})),
        ("assembly.create", json!({"elements": [a, thin, sill]})),
        ("field.set", json!({"key": "Los"})),
        ("field.set", json!({"key": "Etikett", "fill": "{name}"})),
        (
            "field.value",
            json!({"elements": [a, thin], "key": "Los", "value": "2"}),
        ),
        (
            "field.value",
            json!({"elements": [b], "key": "Los", "value": "3"}),
        ),
    ] {
        run(&mut session, command, params);
    }
    let cases = [
        (json!({}), vec![a, b]),
        (json!({"by": ["section"]}), vec![a, b, long, gl, panel]),
        (json!({"elements":[round], "by":["section"]}), vec![round]),
        (
            json!({"elements":[round], "by":["width","height"]}),
            vec![post, round],
        ),
        (json!({"by": ["kind", "section"]}), vec![a, b, long, gl]),
        (json!({"by": ["name", "material"]}), vec![a, long, thin]),
        (
            json!({"by": ["length", "material", "kind"]}),
            vec![a, b, thin],
        ),
        (json!({"by": ["equal_part", "name"]}), vec![a]),
        (json!({"by": ["touching"]}), vec![a]),
        (json!({"by": ["subgroup"]}), vec![a, long]),
        (json!({"by": ["comment"]}), vec![a, gl]),
        (json!({"by": ["width"]}), vec![a, b, long, gl, thin, panel]),
        (json!({"by": ["height"]}), vec![a, b, long, gl, panel, sill]),
        (json!({"by": ["joints"]}), vec![a, b]),
        (json!({"elements": [post], "by": ["joints"]}), vec![post]),
        (json!({"by": ["assembly"]}), vec![a, thin, sill]),
        // What is in no assembly is not together.
        (json!({"elements": [b], "by": ["assembly"]}), vec![b]),
        (json!({"field": "Los"}), vec![a, thin]),
        (json!({"field": "Los", "by": ["height"]}), vec![a]),
        (json!({"field": "Etikett"}), vec![a, long, gl, thin]),
    ];
    for (params, expected) in cases {
        run(&mut session, "edit.select", json!({"mode": "none"}));
        let mut call = json!({"elements": [a]});
        call.as_object_mut()
            .unwrap()
            .extend(params.as_object().unwrap().clone());
        run(&mut session, "edit.select_like", call);
        let mut want = expected.clone();
        want.sort_unstable();
        assert_eq!(session.selection(), want, "{params}");
    }
    run_err(
        &mut session,
        "edit.select_like",
        json!({"elements": [a], "field": "Losnummer"}),
    );
    // It adds to the selection and does not remove from it; the model is untouched.
    run(&mut session, "edit.select", json!({"elements": [thin]}));
    let steps = session.document().undo;
    run(
        &mut session,
        "edit.select_like",
        json!({"elements": [a], "by": ["kind", "section", "length", "material", "name"]}),
    );
    assert_eq!(session.selection(), vec![a, thin]);
    assert_eq!(session.document().undo, steps);
}

fn lengths(session: &Session) -> Vec<(u64, f64)> {
    session
        .elements()
        .iter()
        .map(|e| (e.id, (e.length * 10.0).round() / 10.0))
        .collect()
}

#[test]
fn split_cuts_at_the_plane_with_a_gap_or_slant_and_each_joint_goes_to_its_piece() {
    // A beam 3000 long, 80 wide, 200 high, with an end cut at each end.
    let make = || {
        let (mut session, _) = Fake::session();
        let a = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
        for end in ["start", "end"] {
            run(
                &mut session,
                "joint.end_cut",
                json!({"element": a, "end": end, "tilt": 0.3}),
            );
        }
        (session, a)
    };
    // (plane normal, gap, first piece, second piece's start and length, plane cuts made)
    let cases = [
        (json!([1, 0, 0]), 0.0, 1000.0, (1000.0, 2000.0), 0),
        (json!([-1, 0, 0]), 20.0, 990.0, (1010.0, 1990.0), 0),
        // x + z = 1000 over a section 200 high: the pieces overlap by the 200 of the slant.
        (json!([1, 0, 1]), 0.0, 1200.0, (1000.0, 2000.0), 2),
    ];
    for (normal, gap, first, (start, second), cuts) in cases {
        let (mut session, a) = make();
        let outcome = run(
            &mut session,
            "modify.split",
            json!({"elements": [a], "point": [1000, 0, 0], "normal": normal, "gap": gap}),
        );
        let pieces = outcome.value["pieces"][0].as_array().unwrap().clone();
        let b = pieces[1].as_u64().unwrap();
        let found = lengths(&session);
        let first_length = found.iter().find(|(id, _)| *id == a).unwrap().1;
        let second_length = found.iter().find(|(id, _)| *id == b).unwrap().1;
        if cuts == 0 {
            assert_eq!((first_length, second_length), (first, second), "{normal}");
            assert_eq!(origins(&mut session)[1].1[0], start);
        } else {
            // Slanted at 45 degrees over a section 200 high: the blanks overlap by 200 and the
            // plane cuts take the overlap away again.
            assert_eq!(first_length + second_length, 3000.0 + 200.0, "{normal}");
        }
        let joints = session.joints();
        assert_eq!(
            joints
                .iter()
                .filter(|j| j.edit_command == "joint.plane_cut")
                .count(),
            cuts
        );
        // The end cut at the start stays on the first piece, the one at the end moves.
        let end_cuts: Vec<(&str, u64)> = joints
            .iter()
            .filter(|j| j.edit_command == "joint.end_cut")
            .map(|j| (j.params["end"].as_str().unwrap(), j.elements[0]))
            .collect();
        assert!(end_cuts.contains(&("start", a)), "{end_cuts:?}");
        assert!(end_cuts.contains(&("end", b)), "{end_cuts:?}");
        let count = outcome.notes.len();
        assert_eq!(count, 3, "one note for each joint, one for the two timbers");
        // One step undoes all of it.
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(session.elements().len(), 1);
        assert_eq!(session.joints().len(), 2);
    }
}

#[test]
fn split_and_merge_refuse_what_they_cannot_do() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    let panel = made(
        &run(
            &mut session,
            "panel.create",
            json!({"origin": [0, 5000, 0], "length": 1000, "width": 1000}),
        ),
        "element",
    );
    let other_section = beam(
        &mut session,
        [3000.0, 0.0, 0.0],
        [4000.0, 0.0, 0.0],
        100.0,
        200.0,
    );
    let apart = beam(
        &mut session,
        [4100.0, 0.0, 0.0],
        [5000.0, 0.0, 0.0],
        100.0,
        200.0,
    );
    let beside = beam(
        &mut session,
        [3000.0, 500.0, 0.0],
        [4000.0, 500.0, 0.0],
        80.0,
        200.0,
    );
    let overlapping = beam(
        &mut session,
        [2900.0, 0.0, 0.0],
        [3500.0, 0.0, 0.0],
        80.0,
        200.0,
    );
    let before = fingerprint(&session);
    let splits = [
        // Along a side of the beam, beyond its end, and along an edge of a panel.
        json!({"elements": [a], "point": [1000, 0, 0], "normal": [0, 1, 0]}),
        json!({"elements": [a], "point": [5000, 0, 0], "normal": [1, 0, 0]}),
        json!({"elements": [panel], "point": [0, 5000, 0], "normal": [1, 0, 0]}),
    ];
    for params in splits {
        assert!(
            matches!(
                session.execute("modify.split", &params),
                Err(CommandError::Refused(_))
            ),
            "{params}"
        );
    }
    let merges = [
        json!({"elements": [a]}),
        json!({"elements": [a, panel]}),
        json!({"elements": [a, other_section]}),
        json!({"elements": [a, beside]}),
        json!({"elements": [other_section, apart]}),
        json!({"elements": [a, overlapping]}),
    ];
    for params in merges {
        assert!(
            matches!(
                session.execute("modify.merge", &params),
                Err(CommandError::Refused(_))
            ),
            "{params}"
        );
    }
    assert_eq!(before, fingerprint(&session));
}

#[test]
fn merge_undoes_a_split_and_drops_joints_that_end_up_inside() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "joint.end_cut",
        json!({"element": a, "end": "end", "tilt": 0.3}),
    );
    let split = run(
        &mut session,
        "modify.split",
        json!({"elements": [a], "point": [1000, 0, 0], "normal": [1, 0, 1]}),
    );
    let b = split.value["pieces"][0][1].as_u64().unwrap();
    assert_eq!(session.joints().len(), 3);
    let merged = run(&mut session, "modify.merge", json!({"elements": [b, a]}));
    assert_eq!(made(&merged, "element"), a);
    // The two plane cuts sat on the new join and are gone; the end cut moved back to the whole.
    let joints = session.joints();
    assert_eq!(joints.len(), 1);
    assert_eq!(joints[0].elements, vec![a]);
    assert_eq!(merged.notes.len(), 2);
    assert_eq!(lengths(&session), vec![(a, 3000.0)]);
}

/// Three beams of 1000 in a row become one, which keeps the first colour along it. Only colours that differ
/// are worth a note.
#[test]
fn a_colour_survives_the_welding_and_a_note_says_if_another_is_lost() {
    for (colours, kept, notes) in [
        (["", "", "#1f5fc4"], "#1f5fc4", 0),
        (["#d32f2f", "", "#d32f2f"], "#d32f2f", 0),
        (["", "#d32f2f", "#1f5fc4"], "#d32f2f", 1),
    ] {
        let (mut session, _) = Fake::session();
        let mut ids = Vec::new();
        for (colour, x) in colours.into_iter().zip([0.0, 1000.0, 2000.0]) {
            let id = beam(
                &mut session,
                [x, 0.0, 0.0],
                [x + 1000.0, 0.0, 0.0],
                80.0,
                200.0,
            );
            let given = json!({"elements": [id], "colour": colour});
            run(&mut session, "edit.attributes", given);
            ids.push(id);
        }
        // Chosen the other way round: the place along the beam counts.
        ids.reverse();
        let merged = run(&mut session, "modify.merge", json!({"elements": ids}));
        let elements = session.elements();
        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].colour, kept);
        assert_eq!(merged.notes.len(), notes, "{:?}", merged.notes);
    }
}

#[test]
fn framed_joints_follow_their_piece_through_split_and_merge() {
    // On the sill, 0 to 3000: a joist at 500, a strut at 1500 and a second sill at the end.
    let (mut session, _) = Fake::session();
    let framing = framing_beams(&mut session);
    let next = [[3000.0, 0.0, 0.0], [4000.0, 0.0, 0.0]];
    let next = beam(&mut session, next[0], next[1], 120.0, 200.0);
    for (command, params) in [
        (
            "joint.dovetail",
            json!({"guest": framing.joist, "host": framing.sill}),
        ),
        (
            "joint.step",
            json!({"guest": framing.strut, "host": framing.sill}),
        ),
        (
            "joint.splice",
            json!({"first": framing.sill, "second": next}),
        ),
    ] {
        run(&mut session, command, params);
    }
    let elements =
        |s: &Session| -> Vec<Vec<u64>> { s.joints().iter().map(|j| j.elements.clone()).collect() };
    let whole = elements(&session);
    let split = run(
        &mut session,
        "modify.split",
        json!({"elements": [framing.sill], "point": [1000, 0, 0], "normal": [1, 0, 0]}),
    );
    let rest = split.value["pieces"][0][1].as_u64().unwrap();
    assert_eq!(
        elements(&session),
        [
            vec![framing.joist, framing.sill],
            vec![framing.strut, rest],
            vec![rest, next],
        ]
    );
    let pieces = json!({"elements": [framing.sill, rest]});
    run(&mut session, "modify.merge", pieces);
    assert_eq!(elements(&session), whole);
    // One sill in place of two needs no splice.
    let both = json!({"elements": [framing.sill, next]});
    run(&mut session, "modify.merge", both);
    assert_eq!(elements(&session), whole[..2]);
}

#[test]
fn mirror_makes_images_with_their_joints_or_turns_the_elements_in_place() {
    let build = || {
        let (mut session, _) = Fake::session();
        let a = beam(
            &mut session,
            [0.0, 0.0, 0.0],
            [2000.0, 0.0, 0.0],
            80.0,
            200.0,
        );
        let b = beam(
            &mut session,
            [1000.0, -500.0, 0.0],
            [1000.0, 500.0, 0.0],
            80.0,
            200.0,
        );
        run(
            &mut session,
            "joint.half_lap",
            json!({"first": a, "second": b, "ratio": 0.5}),
        );
        (session, a, b)
    };
    // As a copy about x = 3000: the beam from x 0..2000 comes to 4000..6000, the joint is copied.
    let (mut session, a, b) = build();
    let out = run(
        &mut session,
        "modify.mirror",
        json!({"elements": [a, b], "point": [3000, 0, 0], "normal": [1, 0, 0], "copy": true}),
    );
    let images: Vec<u64> = out.value["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect();
    assert_eq!(session.elements().len(), 4);
    let joints = session.joints();
    assert_eq!(joints.len(), 2);
    assert_eq!(joints[1].elements, images);
    session.wait_idle();
    let scene = session.scene();
    let image = scene.items.iter().find(|i| i.id == images[0]).unwrap();
    // The image starts at x = 6000 and runs back to 4000.
    assert_eq!(image.frame.origin().x, 6000.0);
    assert_eq!(image.frame.x().x, -1.0);

    // In place, with only one of the two selected: the joint stays, and a note says so if it does not
    // fit any more. About y = 0 the beam still crosses the other one, about x = 3000 it does not.
    for (point, normal, notes) in [([0, 0, 0], [0, 1, 0], 0), ([3000, 0, 0], [1, 0, 0], 1)] {
        let (mut session, a, _) = build();
        let out = run(
            &mut session,
            "modify.mirror",
            json!({"elements": [a], "point": point, "normal": normal}),
        );
        assert_eq!(out.notes.len(), notes, "{:?}", out.notes);
        assert_eq!(session.elements().len(), 2);
        assert_eq!(session.joints().len(), 1);
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(session.elements().len(), 2);
    }
}

/// Both work the same ends of the rafters, so the one made last stays alone. The program before this one, which read
/// version 5, does not know a bridle joint and has to be told by the version; without one it reads the drawing.
#[test]
fn a_bridle_joint_and_a_ridge_cut_take_the_place_of_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    let (mut session, _) = Fake::session();
    let t = truss_beams(&mut session);
    for (command, other_way, said) in [
        ("joint.ridge", false, None),
        ("joint.bridle", true, Some("Scherzapfen")),
        ("joint.ridge", true, Some("Gehrung")),
    ] {
        let mut pair = [t.left, t.right];
        if other_way {
            pair.reverse();
        }
        let params = json!({"first": pair[0], "second": pair[1]});
        let notes = run(&mut session, command, params).notes;
        let joints = session.joints();
        assert_eq!(joints.len(), 1, "{command}");
        assert_eq!(joints[0].edit_command, command);
        let told = said.is_none_or(|text| notes.iter().any(|note| note.de.contains(text)));
        assert!(told, "{command}: {notes:?}");
        run(&mut session, "file.save", json!({"path": path}));
        let before = Format::new(&[Ok, Ok, Ok, Ok]).load::<Value>(&path);
        assert_eq!(before.is_err(), command == "joint.bridle", "{command}");
    }
}

/// Joints found by contact are made only where they make sense for their kind, and the first note
/// counts what was made and what was left out, with an example.
#[test]
fn joints_by_contact_find_partners_and_roles_and_count_what_they_leave_out() {
    // (command, joints made, touching pairs left out). The tie of the truss is level and the rafters rise 30
    // degrees. Ridge: left with right makes one, and the tie has no end that rises. Birdsmouth: left and right
    // on the tie make two; one rafter on the other is refused, because a rafter is not level. Bridle joints: the
    // three timbers meet at their ends, at the ridge and at both feet.
    let cases = [
        ("joint.trim", 1, 0),
        ("joint.tenon", 1, 0),
        ("joint.step", 1, 0),
        ("joint.dovetail", 1, 0),
        ("joint.splice", 1, 0),
        ("joint.bridle", 3, 0),
        ("joint.ridge", 1, 2),
        ("joint.birdsmouth", 2, 1),
    ];
    for (command, count, left_out) in cases {
        for reversed in [false, true] {
            let (mut session, _) = Fake::session();
            let t = truss_beams(&mut session);
            let framing = framing_beams(&mut session);
            let in_line = beams_in_line(&mut session, 9000.0);
            // The timbers, and which of them are guest and host, whatever comes first.
            let (mut elements, roles) = match command {
                "joint.trim" | "joint.tenon" => (vec![t.tie, t.post], Some([t.post, t.tie])),
                "joint.step" => (
                    vec![framing.sill, framing.strut],
                    Some([framing.strut, framing.sill]),
                ),
                "joint.dovetail" => (
                    vec![framing.sill, framing.joist],
                    Some([framing.joist, framing.sill]),
                ),
                "joint.splice" => (in_line.to_vec(), None),
                _ => (vec![t.tie, t.left, t.right], None),
            };
            if reversed {
                elements.reverse();
            }
            let out = run(&mut session, command, json!({"elements": elements}));
            let joints = session.joints();
            assert!(joints.iter().all(|j| j.edit_command == command));
            assert_eq!(joints.len(), count, "{command} {reversed}");
            assert_eq!(out.value["joints"].as_array().unwrap().len(), count);
            assert_eq!(out.value["left_out"], left_out, "{command} {reversed}");
            if let Some([guest, host]) = roles {
                let params = &joints[0].params;
                assert_eq!(params["guest"], guest, "{command} {reversed}");
                assert_eq!(params["host"], host, "{command} {reversed}");
            }
            if command == "joint.birdsmouth" {
                assert!(joints.iter().all(|j| j.params["purlin"] == t.tie));
            }
            if left_out > 0 {
                let first = &out.notes[0];
                let made = first.en.starts_with(&format!("{count} joint"));
                let missing = first.en.contains(&format!("{left_out} touching pair"));
                assert!(made && missing, "{command}: {}", first.en);
                assert!(first.en.contains("for example"), "{command}: {}", first.en);
                assert!(first.de.contains("ausgelassen"), "{command}: {}", first.de);
                // A reason ends the note with one full stop, not two.
                let once = !first.de.contains("..") && !first.en.contains("..");
                assert!(once, "{command}: {}", first.de);
            }
            // One undo step takes back every joint.
            run(&mut session, "edit.undo", json!({}));
            assert!(session.joints().is_empty());
        }
    }

    // What is refused, and how.
    let (mut session, _) = Fake::session();
    let t = truss_beams(&mut session);
    let far = beam(
        &mut session,
        [0.0, 9000.0, 0.0],
        [1000.0, 9000.0, 0.0],
        80.0,
        80.0,
    );
    let before = fingerprint(&session);
    let bad_cases = [
        (json!({"guest": t.post}), "host"),
        (
            json!({"elements": [t.post, t.tie], "guest": t.post, "host": t.tie}),
            "elements",
        ),
        (json!({"elements": [t.post]}), "elements"),
    ];
    for (params, name) in bad_cases {
        assert_eq!(bad_name(run_err(&mut session, "joint.trim", params)), name);
    }
    // Nothing touches: no joint, no change.
    let error = run_err(
        &mut session,
        "joint.trim",
        json!({"elements": [t.tie, far]}),
    );
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
    assert_eq!(before, fingerprint(&session));
}

/// Whoever reads that two timbers do not meet wants to know by how much.
#[test]
fn timbers_that_do_not_meet_are_told_with_their_distance() {
    let (mut session, _) = Fake::session();
    // A purlin of 100 x 200 from x = 0 on, y = 0 to 100 and z = 0 to 200.
    let purlin = beam(&mut session, [0.0; 3], [5000.0, 0.0, 0.0], 100.0, 200.0);
    let level = |session: &mut Session, x: f64, y: f64, z: f64| {
        beam(session, [x, y, z], [x, y + 2000.0, z], 80.0, 160.0)
    };
    // One that ends 1500 before the purlin; one whose nearest corner is 300 beside its end and 400
    // behind it: 500. And a rafter that rises 3 in 4 towards y, 80 above the purlin at its near edge
    // (y = 0), that is 80 * 4/5 = 64 square to it.
    let before = beam(
        &mut session,
        [2000.0, -3500.0, 0.0],
        [2000.0, -1500.0, 0.0],
        80.0,
        160.0,
    );
    let aside = level(&mut session, -300.0, 500.0, 0.0);
    let rafter = beam(
        &mut session,
        [1000.0, -400.0, -20.0],
        [1000.0, 2800.0, 2380.0],
        80.0,
        160.0,
    );
    for (command, params, distance) in [
        (
            "joint.half_lap",
            json!({"first": before, "second": purlin}),
            "1500",
        ),
        (
            "joint.half_lap",
            json!({"first": aside, "second": purlin}),
            "500",
        ),
        (
            "joint.birdsmouth",
            json!({"rafter": rafter, "purlin": purlin}),
            "64",
        ),
    ] {
        let CommandError::Refused(why) = run_err(&mut session, command, params) else {
            panic!("{command}");
        };
        let expected = format!("Die Hölzer treffen sich nicht, dazwischen sind {distance} mm.");
        assert_eq!(why.de, expected, "{command}");
    }

    // A post on the purlin meets it, but only the post has an end there. Named second it is told to be named first, with
    // the values that were given.
    let post = beam(
        &mut session,
        [2500.0, 0.0, 200.0],
        [2500.0, 0.0, 1200.0],
        100.0,
        100.0,
    );
    let turned =
        json!({"guest": purlin, "host": post, "length": 60, "play": 0.5, "shape": "round"});
    let refused = run_err(&mut session, "joint.tenon", turned.clone());
    let CommandError::Refused(why) = refused else {
        panic!("the purlin has no end at the post");
    };
    let line = format!("„zapfen #{post} #{purlin} zapfenlänge=60 spiel=0,5 kanten=rund“");
    assert!(why.de.ends_with(&line), "{}", why.de);
    let next = why.next.unwrap();
    assert_eq!(next.params["length"], 60.0);
    run(&mut session, next.id, next.params.into());
    let again = json!({"guest": post, "host": purlin});
    let CommandError::Refused(why) = run_err(&mut session, "joint.tenon", again) else {
        panic!("the tenon is there");
    };
    assert!(why.de.contains("schon dieselbe Verbindung"), "{}", why.de);
    // Then the other way round is no advice any more.
    let CommandError::Refused(why) = run_err(&mut session, "joint.tenon", turned) else {
        panic!("the purlin has no end at the post");
    };
    assert!(why.de.contains("ist dieser Zapfen schon"), "{}", why.de);
    assert!(why.next.is_none());
}

/// A joint of two timbers that only touch would cut nothing. It is refused with the reason, and the line in the text puts
/// the rafter on its purlin.
#[test]
fn a_joint_that_would_cut_nothing_is_refused() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    // A purlin of 100 x 200 from x = 0 to 5000, y = 0 to 100 and z = 0 to 200. A rafter that rises 3 in 4 towards y with its
    // lower side at 150 over the near edge is notched 50 there. It lies from x - 80 to x.
    let purlin = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 100.0, 200.0);
    let rafter_at = |s: &mut Session, x: f64| {
        let (from, to) = ([x, -400.0, -150.0], [x, 2800.0, 2250.0]);
        beam(s, from, to, 80.0, 160.0)
    };
    for (x, gap, by) in [
        (0.0, None, 80.0),
        (5080.0, None, -80.0),
        // From 5030 to 5110.
        (5110.0, Some("30"), -110.0),
        // 1 mm lies on it, or as much as a saw can cut, or less than that.
        (1.0, None, 0.0),
        (0.05, None, 0.0),
        (0.04, None, 79.96),
    ] {
        let rafter = rafter_at(s, x);
        let seat = json!({"rafter": rafter, "purlin": purlin});
        if by != 0.0 {
            let before = fingerprint(s);
            let CommandError::Refused(why) = run_err(s, "joint.birdsmouth", seat.clone()) else {
                panic!("{x}");
            };
            assert_eq!(fingerprint(s), before);
            let there = gap.map_or("Die Hölzer berühren sich nur".to_owned(), |gap| {
                format!("Zwischen den Hölzern sind {gap} mm")
            });
            let way = by.to_string().replace('.', ",");
            let expected = format!(
                "{there}, von #{rafter} liegen 0 von 80 mm auf #{purlin}. „schieben #{rafter} x {way}“ schiebt es darüber."
            );
            assert_eq!(why.de, expected);
            let over = json!({"elements": [rafter], "by": [by, 0, 0]});
            run(s, "modify.move", over);
        }
        run(s, "joint.birdsmouth", seat);
    }
    // One lies on the purlin and one ends at its side.
    let above = beam(
        s,
        [2000.0, -500.0, 200.0],
        [2000.0, 900.0, 200.0],
        80.0,
        160.0,
    );
    let beside = beam(s, [3000.0, 100.0, 0.0], [3000.0, 900.0, 0.0], 80.0, 160.0);
    for (command, args) in [
        ("joint.notch", json!({"hosts": [purlin], "guests": [above]})),
        (
            "joint.notch",
            json!({"hosts": [purlin], "guests": [beside]}),
        ),
        ("joint.half_lap", json!({"first": purlin, "second": beside})),
    ] {
        let CommandError::Refused(why) = run_err(s, command, args) else {
            panic!("{command}");
        };
        let expected = "Die Hölzer berühren sich nur, die Verbindung würde kein Holz wegnehmen.";
        assert_eq!(why.de, expected, "{command}");
    }

    // Sawn off at 200 the purlin begins 100 beside the rafter from 20 to 100. Coupled to it the rafter takes the purlin
    // along, so no move is offered.
    for is_coupled in [false, true] {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        let purlin = beam(s, [0.0; 3], [5000.0, 0.0, 0.0], 100.0, 200.0);
        let rafter = rafter_at(s, 100.0);
        let cut = json!({"elements": [purlin], "point": [200, 0, 0], "normal": [1, 0, 0], "keep": [5000, 0, 0]});
        run(s, "joint.plane_cut", cut);
        let mut expected = format!(
            "Zwischen den Hölzern sind 100 mm, von #{rafter} liegen 0 von 80 mm auf #{purlin}."
        );
        if is_coupled {
            run(s, "edit.join", json!({"elements": [purlin, rafter]}));
        } else {
            expected += &format!(" „schieben #{rafter} x 180“ schiebt es darüber.");
        }
        let seat = json!({"rafter": rafter, "purlin": purlin});
        let CommandError::Refused(why) = run_err(s, "joint.birdsmouth", seat.clone()) else {
            panic!("{is_coupled}");
        };
        assert_eq!(why.de, expected);
        if !is_coupled {
            run(
                s,
                "modify.move",
                json!({"elements": [rafter], "by": [180, 0, 0]}),
            );
            run(s, "joint.birdsmouth", seat);
        }
    }
}

/// The program before, which read version 5, would drop both values without a word and give the timbers another shape,
/// so the version has to tell it. Once they are taken away it reads the drawing.
#[test]
fn a_lap_with_values_that_older_programs_do_not_know_says_so_in_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    let (mut session, _) = Fake::session();
    let rail = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 200.0);
    let post = [[600.0, 60.0, 0.0], [600.0, 1000.0, 0.0]];
    let post = beam(&mut session, post[0], post[1], 120.0, 200.0);
    let lap = json!({"first": rail, "second": post});
    run(&mut session, "joint.half_lap", lap);
    let joint = session.joints()[0].id;
    for (values, is_known) in [
        (json!({"back_cut": 0}), false),
        (json!({"back_cut": null, "side_clearance": 2}), false),
        (json!({"side_clearance": null}), true),
    ] {
        let change = json!({"joint": joint, "params": values});
        run(&mut session, "joint.edit", change);
        run(&mut session, "file.save", json!({"path": path}));
        let before = Format::new(&[Ok, Ok, Ok, Ok]).load::<Value>(&path);
        assert_eq!(before.is_ok(), is_known, "{values}");
    }
}

/// The same joint at the same place is refused, and a joint at another end is allowed. A copy
/// without a distance is refused. A length change of zero says that nothing changed and leaves
/// no undo step.
#[test]
fn doubled_joints_and_changes_that_do_nothing_are_told() {
    let (mut session, _) = Fake::session();
    let t = truss_beams(&mut session);
    let cut = |end: &str| json!({"element": t.post, "end": end, "tilt": 0.2, "turn": 0.1});
    run(&mut session, "joint.end_cut", cut("start"));
    let before = fingerprint(&session);
    let error = run_err(&mut session, "joint.end_cut", cut("start"));
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
    assert_eq!(before, fingerprint(&session));
    run(&mut session, "joint.end_cut", cut("end"));
    assert_eq!(session.joints().len(), 2);

    let before = fingerprint(&session);
    let copy = json!({"elements": [t.post], "by": [0, 0, 0], "count": 2});
    assert_eq!(bad_name(run_err(&mut session, "modify.copy", copy)), "by");
    let out = run(
        &mut session,
        "modify.length",
        json!({"elements": [t.post], "end": "end", "by": 0}),
    );
    assert_eq!(out.notes.len(), 1);
    assert_eq!(before, fingerprint(&session));
}

/// Two mirrored rafters at 60 degrees and a collar tie between them, 100 wide as they are. Both sides of a rafter
/// look up alike, so nothing but the tie says where it is put in: at both ends from the same side.
#[test]
fn a_dovetailed_timber_is_put_in_from_one_side_at_both_ends() {
    let (mut s, _) = Fake::session();
    let end = [100.0, 3000.0, 3000.0 * 60.0_f64.to_radians().tan()];
    let left = beam(&mut s, [100.0, 0.0, 0.0], end, 100.0, 180.0);
    let mirror =
        json!({"elements": [left], "point": [0, 3000, 0], "normal": [0, 1, 0], "copy": true});
    let right = run(&mut s, "modify.mirror", mirror);
    let right = right.value["elements"][0].as_u64().unwrap();
    run(
        &mut s,
        "joint.ridge",
        json!({"first": left, "second": right}),
    );
    let tie = [[100.0, 1500.0, 2598.0], [100.0, 4500.0, 2598.0]];
    let tie = beam(&mut s, tie[0], tie[1], 100.0, 160.0);
    let hang = |s: &mut Session, host: u64, entry: Value| {
        let mut params = json!({"guest": tie, "host": host, "width": 60});
        if !entry.is_null() {
            params["entry"] = entry;
        }
        made(&run(s, "joint.dovetail", params), "joint")
    };
    let entries = |s: &Session| -> Vec<Value> {
        let own = s.joints().into_iter();
        let own = own.filter(|joint| joint.label.en == "Dovetail");
        own.map(|joint| joint.params["entry"].clone()).collect()
    };
    // The first one by itself or by hand, and what the second one does then.
    for (first, both) in [
        (json!(null), "front"),
        (json!("back"), "back"),
        (json!("front"), "front"),
    ] {
        for hosts in [[left, right], [right, left]] {
            hang(&mut s, hosts[0], first.clone());
            hang(&mut s, hosts[1], json!(null));
            assert_eq!(entries(&s), [both, both], "{first}");
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.undo", json!({}));
        }
    }
    // Turned later on, both ends turn, as nobody could put the timber in otherwise. Given for each when they are made,
    // they are what somebody wants, and each stays as it is.
    for (first, second, both) in [
        (json!(null), json!(null), ["back", "back"]),
        (json!("front"), json!("back"), ["back", "back"]),
        (json!("back"), json!("front"), ["front", "front"]),
    ] {
        let one = hang(&mut s, left, first.clone());
        hang(&mut s, right, second.clone());
        let turned = json!({"joint": one, "params": {"entry": both[0]}});
        let outcome = run(&mut s, "joint.edit", turned);
        assert_eq!(entries(&s), both, "{first}, {second}");
        let said = outcome
            .notes
            .iter()
            .any(|note| note.de.contains("anderen Ende"));
        assert_eq!(said, first.is_null(), "{:?}", outcome.notes);
        for _ in 0..3 {
            run(&mut s, "edit.undo", json!({}));
        }
    }
    // Turned by hand later on, and nothing else changes.
    let joint = hang(&mut s, left, json!(null));
    let turned = json!({"joint": joint, "params": {"entry": "back"}});
    run(&mut s, "joint.edit", turned);
    assert_eq!(entries(&s), ["back"]);
    let longer = json!({"joint": joint, "params": {"length": 35}});
    run(&mut s, "joint.edit", longer);
    assert_eq!(entries(&s), ["back"]);
    // The upper side of the tie looks along the rafter; nothing goes in from there.
    let top = json!({"guest": tie, "host": right, "width": 60, "entry": "top"});
    let refused = run_err(&mut s, "joint.dovetail", top).to_string();
    assert!(
        refused.contains("cannot be put in from this side"),
        "{refused}"
    );
}

/// The refusal of a dovetail that is too wide for its slant names one that works.
#[test]
fn a_dovetail_that_is_too_wide_says_which_one_fits() {
    let (mut s, _) = Fake::session();
    let rafter = beam(
        &mut s,
        [130.0, -500.0, 2830.0],
        [130.0, 4000.0, 7330.0],
        100.0,
        180.0,
    );
    let tie = beam(
        &mut s,
        [130.0, 2270.0, 5600.0],
        [130.0, 5730.0, 5600.0],
        100.0,
        160.0,
    );
    let pair = json!({"guest": tie, "host": rafter});
    let CommandError::Refused(why) = run_err(&mut s, "joint.dovetail", pair) else {
        panic!("not refused");
    };
    let said = |key: &str| -> f64 {
        let (_, rest) = why.de.split_once(key).unwrap();
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().unwrap()
    };
    let fits =
        json!({"guest": tie, "host": rafter, "width": said("breite="), "length": said("länge=")});
    run(&mut s, "joint.dovetail", fits);
}

/// Where these elements start, in this order.
fn places(session: &mut Session, ids: &[u64]) -> Vec<DVec3> {
    let all: BTreeMap<u64, [f64; 3]> = origins(session).into_iter().collect();
    ids.iter().map(|id| DVec3::from(all[id])).collect()
}

#[test]
fn parts_are_aligned_with_a_side_of_another_one_or_with_a_point() {
    let (mut session, _) = Fake::session();
    // From 0 to 5000 along X, 0 to 120 along Y, 0 to 200 high.
    let sill = beam(&mut session, [0.0; 3], [5000.0, 0.0, 0.0], 120.0, 200.0);
    // Two of 80 x 100: 0 to 3000 long, 1000 to 1080 and 2000 to 2080 along Y, 500 to 600 and 800 to 900 high.
    let pair = [(1000.0, 500.0), (2000.0, 800.0)]
        .map(|(y, z)| beam(&mut session, [0.0, y, z], [3000.0, y, z], 80.0, 100.0));
    let sill_and = |more: Value| {
        let mut params = json!({"with": sill});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        params
    };
    // How far the first and the second go.
    let cases = [
        (sill_and(json!({})), DVec3::Z, [-400.0, -700.0]),
        (
            sill_and(json!({"distance": -20})),
            DVec3::Z,
            [-420.0, -720.0],
        ),
        (
            sill_and(json!({"side": "bottom", "distance": 10})),
            DVec3::Z,
            [-510.0, -810.0],
        ),
        (
            sill_and(json!({"place": "against"})),
            DVec3::Z,
            [-300.0, -600.0],
        ),
        (
            sill_and(json!({"side": "back"})),
            DVec3::Y,
            [-960.0, -1960.0],
        ),
        (
            sill_and(json!({"side": "front", "place": "against", "distance": 20})),
            DVec3::Y,
            [-1100.0, -2100.0],
        ),
        (
            sill_and(json!({"side": "middle_y"})),
            DVec3::Y,
            [-980.0, -1980.0],
        ),
        (
            json!({"side": "left", "at": [700, 0]}),
            DVec3::X,
            [700.0, 700.0],
        ),
        (
            json!({"side": "left", "at": [700, 0], "place": "against"}),
            DVec3::X,
            [-2300.0, -2300.0],
        ),
    ];
    let before = places(&mut session, &pair);
    for (mut params, way, by_hand) in cases {
        // The sill is chosen as well and stays.
        params["elements"] = json!([pair[0], sill, pair[1]]);
        if params.get("with").is_none() {
            params["elements"] = json!(pair);
        }
        run(&mut session, "modify.align", params.clone());
        let after = places(&mut session, &pair);
        for ((was, is), by) in before.iter().zip(&after).zip(by_hand) {
            assert!((*is - *was - way * by).length() < 1e-6, "{params}: {is}");
        }
        assert_eq!(places(&mut session, &[sill]), [DVec3::ZERO]);
        run(&mut session, "edit.undo", json!({}));
    }

    // What is joined goes as one: the higher one of the two reaches up to the sill.
    run(&mut session, "edit.join", json!({"elements": pair}));
    let top = json!({"elements": [pair[0]], "with": sill});
    run(&mut session, "modify.align", top.clone());
    let after = places(&mut session, &pair);
    for (was, is) in before.iter().zip(&after) {
        assert!((*is - *was + DVec3::Z * 700.0).length() < 1e-6, "{is}");
    }
    // Once more is no step.
    let steps = session.document().revision;
    run(&mut session, "modify.align", top);
    assert_eq!(session.document().revision, steps);

    for params in [
        json!({"elements": pair}),
        json!({"elements": pair, "with": sill, "at": [0, 0, 0]}),
        json!({"elements": pair, "side": "middle_x", "with": sill, "place": "against"}),
        json!({"elements": pair, "at": [0, 0]}),
        json!({"elements": [sill], "with": sill}),
    ] {
        run_err(&mut session, "modify.align", params);
    }
}

/// The studs, rails and boards of a wall lie at different places. Chosen as a whole, the wall goes as one and stays a wall.
#[test]
fn a_wall_that_is_aligned_stays_a_wall() {
    let (mut session, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0]});
    run(&mut session, "wall.create", wall);
    let parts: Vec<u64> = drawn(&session).iter().map(|part| part.id).collect();
    let before = places(&mut session, &parts);
    let left = json!({"elements": parts, "side": "left", "at": [-500, 0]});
    let out = run(&mut session, "modify.align", left);
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    let after = places(&mut session, &parts);
    let shift = after[0] - before[0];
    assert!(
        shift.x < -1.0 && shift.y == 0.0 && shift.z == 0.0,
        "{shift}"
    );
    for (was, is) in before.iter().zip(&after) {
        assert!((*is - *was - shift).length() < 1e-6);
    }
    assert_eq!(session.constructions().len(), 1);
}
