//! Overlaps, doubles and parts inside others, with volumes derived by hand, on the real kernel.
//! Needs a long build.
//!
//! The timing for 2000 parts is an ignored test: run it in release,
//! `cargo test -p frato-session --release --test clashes -- --ignored --nocapture`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;
use std::time::Instant;

use common::*;
use frato_command::{CommandHost, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn check(session: &mut Session, params: Value) -> Outcome {
    session.wait_idle();
    run(session, "model.check", params)
}

/// The findings of one kind.
fn of_kind(outcome: &Outcome, kind: &str) -> Vec<Value> {
    outcome.value["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == kind)
        .cloned()
        .collect()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

/// A beam 100 x 100 along X from (0, y, z), 1000 long.
fn square(session: &mut Session, y: f64, z: f64) -> u64 {
    beam(session, [0.0, y, z], [1000.0, y, z], 100.0, 100.0)
}

/// What is worked out beside the window is the answer of the command, and always that of the drawing as it is.
/// The second beam is moved along the first, so that 60 of its 100 mm still lie in it, or none.
#[test]
fn a_check_beside_the_caller_never_answers_for_an_older_drawing() {
    let through = |session: &mut Session, params: &Value| {
        let start = Instant::now();
        while session.prepare("model.check", params) {
            assert!(start.elapsed().as_secs() < 60, "the check does not end");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    let whole = json!({});
    let only = json!({"find": ["overlap"]});
    // How the drawing is changed, whether the first check has ended by then, whether a new one is asked for
    // before the command, and with what.
    for (by, ends, again, params) in [
        (None, true, false, &whole),
        (Some(40.0), false, true, &whole),
        (Some(40.0), true, true, &whole),
        (Some(40.0), true, false, &whole),
        (Some(100.0), false, false, &whole),
        (None, true, false, &only),
    ] {
        let [mut beside, mut waits] = [real(), real()];
        let ids = [&mut beside, &mut waits].map(|session| {
            square(session, 0.0, 0.0);
            square(session, 0.0, 20.0)
        });
        if ends {
            through(&mut beside, &whole);
        } else {
            beside.wait_idle();
            beside.prepare("model.check", &whole);
        }
        if let Some(by) = by {
            for (session, id) in [&mut beside, &mut waits].into_iter().zip(ids) {
                let params = json!({"elements": [id], "by": [0.0, by, 0.0]});
                run(session, "modify.move", params);
            }
        }
        if again {
            through(&mut beside, params);
        }
        let case = format!("{by:?} {ends} {again} {params}");
        let found = run(&mut beside, "model.check", params.clone());
        let expected = check(&mut waits, params.clone());
        assert_eq!(
            found.value["findings"], expected.value["findings"],
            "{case}"
        );
        assert_eq!(found.notes, expected.notes, "{case}");
        // Along the whole metre 80 mm of height are common, and of the width what the move has left.
        let volume = 1000.0 * 80.0 * (100.0 - by.unwrap_or(0.0));
        let overlaps = of_kind(&found, "overlap");
        let volumes: Vec<f64> = overlaps.iter().map(|one| number(&one["volume"])).collect();
        match volumes[..] {
            [one] => assert!((one - volume).abs() < 1.0, "{case}: {one}"),
            _ => assert!(volumes.is_empty() && volume == 0.0, "{case}: {volumes:?}"),
        }
        // The command took over what was done beside it: it asked the kernel itself, had it not been known.
        if by.is_none() && params == &whole {
            assert_eq!(found.value["kernel_calls"], 1);
        }
    }
}

/// A check that is stopped leaves nothing behind: the next one asks the kernel itself and finds the same.
#[test]
fn a_stopped_check_is_made_anew() {
    let mut session = real();
    square(&mut session, 0.0, 0.0);
    square(&mut session, 0.0, 20.0);
    session.wait_idle();
    assert!(session.prepare("model.check", &json!({})));
    session.stop_preparing();
    let found = run(&mut session, "model.check", json!({}));
    assert_eq!(found.value["complete"], true);
    assert_eq!(of_kind(&found, "overlap").len(), 1, "{:?}", found.value);
}

/// Wood that came to a bolt or a peg after it was set has no hole for it. The check says so, and the command that it
/// names bores it.
#[test]
fn wood_that_came_after_a_bolt_is_told() {
    let sill = |session: &mut Session| beam(session, [0.0; 3], [2600.0, 0.0, 0.0], 120.0, 200.0);
    let post = |session: &mut Session| {
        let post = json!({"start": [1050, 20, 200], "end": [1050, 20, 1700], "width": 80,
            "height": 100, "up": [-1, 0, 0]});
        run(session, "beam.create", post).value["element"]
            .as_u64()
            .unwrap()
    };
    let bolt = |session: &mut Session, more: Value| {
        let mut bolt = json!({"direction": [0, 1, 0], "diameter": 12});
        bolt.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        run(session, "fastener.create", bolt).value["joint"]
            .as_u64()
            .unwrap()
    };
    let tenon = |session: &mut Session, host: u64, guest: u64, length: f64| {
        let tenon =
            json!({"guest": guest, "host": host, "length": length, "width": 60, "thickness": 30});
        run(session, "joint.tenon", tenon);
    };
    let peg = |z: f64| json!({"start": [1000, -30, z], "kind": "dowel"});
    // Each builds its drawing and gives the joint of the bolt and the timbers without a hole.
    type Build<'a> = &'a dyn Fn(&mut Session) -> (u64, Vec<u64>);
    let cases: [(&str, Build<'_>, &str); 10] = [
        // The tenon reaches down to 140, the peg goes through it at 170.
        (
            "the tenon came later",
            &|s| {
                let (sill, post) = (sill(s), post(s));
                let peg = bolt(s, peg(170.0));
                tenon(s, sill, post, 60.0);
                (peg, vec![post])
            },
            "kind=dowel",
        ),
        (
            "the tenon first",
            &|s| {
                let (sill, post) = (sill(s), post(s));
                tenon(s, sill, post, 60.0);
                (bolt(s, peg(170.0)), vec![])
            },
            "",
        ),
        // Below a tenon that ends 4 above it.
        (
            "the tenon ends above",
            &|s| {
                let (sill, post) = (sill(s), post(s));
                let peg = bolt(s, peg(130.0));
                tenon(s, sill, post, 60.0);
                (peg, vec![])
            },
            "",
        ),
        (
            "a timber beside it",
            &|s| {
                sill(s);
                let bolt = bolt(s, json!({"start": [700, -30, 100]}));
                (
                    bolt,
                    vec![beam(
                        s,
                        [0.0, 120.0, 0.0],
                        [2600.0, 120.0, 0.0],
                        60.0,
                        200.0,
                    )],
                )
            },
            "kind=bolt",
        ),
        (
            "the timber first",
            &|s| {
                sill(s);
                beam(s, [0.0, 120.0, 0.0], [2600.0, 120.0, 0.0], 60.0, 200.0);
                (bolt(s, json!({"start": [700, -30, 100]})), vec![])
            },
            "",
        ),
        // Chosen beforehand, the bolt does not look for others by itself.
        (
            "only the chosen one",
            &|s| {
                let sill = sill(s);
                run(
                    s,
                    "edit.select",
                    json!({"elements": [sill], "mode": "replace"}),
                );
                let bolt = bolt(s, json!({"start": [700, -30, 100], "only_selected": true}));
                (
                    bolt,
                    vec![beam(
                        s,
                        [0.0, 120.0, 0.0],
                        [2600.0, 120.0, 0.0],
                        60.0,
                        200.0,
                    )],
                )
            },
            "only_selected=no",
        ),
        // A board that ends 5 beside the axis meets shank and nut, but no search along the axis finds it.
        (
            "beside the axis",
            &|s| {
                sill(s);
                let bolt = bolt(s, json!({"start": [700, -30, 100]}));
                (
                    bolt,
                    vec![beam(
                        s,
                        [705.0, 120.0, 0.0],
                        [2600.0, 120.0, 0.0],
                        60.0,
                        200.0,
                    )],
                )
            },
            "",
        ),
        // Of a field of four the upper two would go through the rail, whose underside is at 3700. The one that stands in it
        // is at 3680: its washer reaches up into the rail, and no command bores that.
        (
            "the lower row of a field",
            &|s| {
                let post = json!({"start": [-100, 0, 0], "end": [-100, 0, 5000], "width": 120,
                    "height": 200, "up": [1, 0, 0]});
                run(s, "beam.create", post);
                let field = json!({"start": [-50, -260, 3780], "diameter": 16, "along": [1, 0, 0],
                    "count": 2, "spacing": 100, "rows": 2, "row_spacing": 100});
                let rail = |s: &mut Session, y: f64| {
                    beam(s, [-1000.0, y, 3700.0], [1000.0, y, 3700.0], 80.0, 280.0)
                };
                rail(s, -200.0);
                let far = rail(s, 0.0);
                let bolts = bolt(s, field);
                (bolts, vec![far - 1, far])
            },
            "",
        ),
        // One plate for both beams, and a post in the gap between them.
        (
            "a post in a plate",
            &|s| {
                beam(s, [0.0; 3], [1000.0, 0.0, 0.0], 120.0, 200.0);
                beam(s, [1100.0, 0.0, 0.0], [2100.0, 0.0, 0.0], 120.0, 200.0);
                let post = json!({"start": [1000, 120, -500], "end": [1000, 120, 700], "width": 120,
                    "height": 100, "up": [1, 0, 0]});
                let post = run(s, "beam.create", post).value["element"].as_u64();
                let plate = json!({"start": [900, -200, 100], "along": [1, 0, 0], "count": 2,
                    "spacing": 300, "plate": 8, "plate_width": 100, "plate_depth": 150});
                (bolt(s, plate), vec![post.unwrap()])
            },
            "",
        ),
        // A thin screw goes in without a hole.
        (
            "a screw",
            &|s| {
                sill(s);
                let screw = json!({"start": [700, -30, 100], "kind": "screw", "diameter": 5, "length": 140});
                let screw = bolt(s, screw);
                beam(s, [0.0, 120.0, 0.0], [2600.0, 120.0, 0.0], 60.0, 200.0);
                (screw, vec![])
            },
            "",
        ),
    ];
    for (case, build, mends) in cases {
        let mut session = real();
        let (joint, bare) = build(&mut session);
        let look = json!({"find": ["joint", "overlap"]});
        let mut found = of_kind(&check(&mut session, look.clone()), "joint");
        // That the screw stands out is a hint.
        found.retain(|one| one["severity"] == "warning");
        let told: Vec<(Option<u64>, u64)> = found
            .iter()
            .map(|one| (one["joint"].as_u64(), one["elements"][0].as_u64().unwrap()))
            .collect();
        let wanted: Vec<(Option<u64>, u64)> = bare.iter().map(|id| (Some(joint), *id)).collect();
        assert_eq!(told, wanted, "{case}: {found:?}");
        let Some((id, one)) = bare.first().zip(found.first()) else {
            continue;
        };
        let (de, en) = (
            one["text"]["de"].as_str().unwrap(),
            one["text"]["en"].as_str().unwrap(),
        );
        assert!(
            de.contains(&format!("#{joint}")) && de.contains(&format!("#{id}")),
            "{de}"
        );
        assert_eq!(
            de.contains("dort fehlt das Loch"),
            !mends.is_empty(),
            "{case}: {de}"
        );
        let Some((name, value)) = mends.split_once('=') else {
            continue;
        };
        if name == "only_selected" {
            assert!(
                en.contains("“Only through the selected timbers” to No"),
                "{case}: {en}"
            );
            assert!(
                de.contains("„Nur durch die ausgewählten Hölzer“ auf Nein"),
                "{case}: {de}"
            );
        } else {
            assert!(
                en.contains(&format!("change {joint} {mends}")),
                "{case}: {en}"
            );
        }
        let value = if value == "no" {
            json!(false)
        } else {
            json!(value)
        };
        run(
            &mut session,
            "joint.edit",
            json!({"joint": joint, "params": {name: value}}),
        );
        let left = check(&mut session, look);
        assert_eq!(left.value["findings"], json!([]), "{case}");
    }
}

#[test]
fn crossing_beams_share_a_block() {
    let mut session = real();
    // Across the other one from x = 420 to 500 and 40 higher: 80 x 100 x 60 are common.
    let across = beam(
        &mut session,
        [500.0, -450.0, 40.0],
        [500.0, 550.0, 40.0],
        80.0,
        100.0,
    );
    let along = square(&mut session, 0.0, 0.0);
    let found = check(&mut session, json!({"find": ["overlap"]}));
    let overlaps = of_kind(&found, "overlap");
    assert_eq!(overlaps.len(), 1, "{:?}", found.value);
    let one = &overlaps[0];
    assert_eq!(one["elements"], json!([across, along]));
    assert_eq!(one["severity"], "error");
    // Derived from the sections, not from the solid. The size is told along the first beam, across and up,
    // the place in the world.
    assert!((number(&one["volume"]) - 480_000.0).abs() < 1.0, "{one}");
    let by_hand = [(100.0, 460.0), (80.0, 50.0), (60.0, 70.0)];
    for (axis, (size, place)) in by_hand.into_iter().enumerate() {
        assert!((number(&one["size"][axis]) - size).abs() < 1e-3, "{one}");
        assert!((number(&one["place"][axis]) - place).abs() < 1e-3, "{one}");
    }
    assert!(one["text"]["en"].as_str().unwrap().contains("overlap"));
    assert!(
        one["text"]["de"]
            .as_str()
            .unwrap()
            .contains("überschneiden")
    );
    // Not asked for, not looked for.
    let other = check(&mut session, json!({"find": ["double"]}));
    assert!(of_kind(&other, "overlap").is_empty());
}

/// Three joists of 80 stand 60 deep in the bearer below, which is 300 wide, and a post stands in it with a tenon that fits without
/// play. On the coordinates of a survey the check finds the same.
#[test]
fn the_check_finds_the_same_far_out() {
    for (degrees, away) in [(0.0_f64, 0.0), (37.0, 400_000.0), (23.0, 1_000_000.0)] {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let mut session = real();
        let mut timber = |from: [f64; 3], to: [f64; 3], width: f64| {
            let place =
                |[x, y, z]: [f64; 3]| [cos * x - sin * y + away, sin * x + cos * y - away, z];
            beam(&mut session, place(from), place(to), width, 100.0)
        };
        let bearer = timber([0.0, -150.0, 0.0], [3000.0, -150.0, 0.0], 300.0);
        let joists =
            [500.0, 1100.0, 1700.0].map(|x| timber([x, -450.0, 40.0], [x, 550.0, 40.0], 80.0));
        let post = timber([2500.0, 0.0, 100.0], [2500.0, 0.0, 1500.0], 100.0);
        run(
            &mut session,
            "joint.tenon",
            json!({"guest": post, "host": bearer, "width": 40.0, "length": 60.0, "play": 0.0}),
        );
        let what = format!("{degrees}, {away}");
        let found = check(&mut session, json!({}));
        assert_eq!(found.value["complete"], json!(true), "{what}");
        for kind in ["double", "inside", "build", "joint", "unchecked"] {
            assert!(
                of_kind(&found, kind).is_empty(),
                "{what}: {:?}",
                found.value
            );
        }
        let overlaps = of_kind(&found, "overlap");
        let pairs: Vec<_> = overlaps.iter().map(|one| one["elements"].clone()).collect();
        assert_eq!(pairs, joists.map(|joist| json!([bearer, joist])), "{what}");
        for one in &overlaps {
            let volume = number(&one["volume"]);
            assert!(
                (volume / 1_440_000.0 - 1.0).abs() < 1e-6,
                "{what}: {volume}"
            );
        }
    }
}

/// A round timber of 160 about the X axis between four square ones along it, each 1 deep in its curve. A segment of that
/// height has the area r² acos((r - 1) / r) - (r - 1) root(2 r - 1).
#[test]
fn a_round_timber_reaches_as_far_as_its_curve() {
    let mut session = real();
    let round = json!({"start": [0, -80, -80], "end": [1000, -80, -80], "diameter": 160});
    let round = made(&run(&mut session, "beam.round", round), "element");
    for [y, z] in [
        [79.0, -50.0],
        [-179.0, -50.0],
        [-50.0, 79.0],
        [-50.0, -179.0],
    ] {
        square(&mut session, y, z);
    }
    let found = check(&mut session, json!({"find": ["overlap"]}));
    let overlaps = of_kind(&found, "overlap");
    assert_eq!(overlaps.len(), 4, "{:?}", found.value);
    let segment = 6400.0 * (79.0_f64 / 80.0).acos() - 79.0 * 159.0_f64.sqrt();
    for one in overlaps {
        assert_eq!(one["elements"][0], json!(round));
        assert!(
            (number(&one["volume"]) - 1000.0 * segment).abs() < 1.0,
            "{one}"
        );
    }
}

#[test]
fn a_part_inside_another_is_told_apart_from_an_overlap() {
    let mut session = real();
    let host = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 120.0, 200.0);
    // A tenon without its mortise: 60 long, 40 wide, 60 high, entirely inside the host:
    // 60 x 40 x 60 = 144 000 mm3.
    let tenon = beam(
        &mut session,
        [900.0, 30.0, 70.0],
        [960.0, 30.0, 70.0],
        40.0,
        60.0,
    );
    let found = check(&mut session, json!({}));
    assert!(of_kind(&found, "overlap").is_empty());
    let inside = of_kind(&found, "inside");
    assert_eq!(inside.len(), 1, "{:?}", found.value);
    assert_eq!(inside[0]["elements"], json!([tenon, host]));
    assert!((number(&inside[0]["volume"]) - 144_000.0).abs() < 0.5);
}

#[test]
fn touching_and_exactly_fitting_parts_are_no_overlap() {
    let mut session = real();
    let tie = beam(
        &mut session,
        [-3000.0, -150.0, 0.0],
        [3000.0, -150.0, 0.0],
        300.0,
        200.0,
    );
    let post = beam(
        &mut session,
        [0.0, 0.0, 200.0],
        [0.0, 0.0, 1700.0],
        100.0,
        100.0,
    );
    // The post stands on the tie and touches it along a face.
    let standing = check(&mut session, json!({}));
    assert!(
        of_kind(&standing, "overlap").is_empty(),
        "{:?}",
        standing.value
    );
    assert_eq!(standing.value["compared"], 0, "their boxes only touch");
    // With a tenon that fits its mortise without play, the post reaches 60 mm into the tie, and
    // the two bodies share every face of the tenon and still no volume.
    run(
        &mut session,
        "joint.tenon",
        json!({"guest": post, "host": tie, "width": 60.0, "length": 60.0, "play": 0.0}),
    );
    let fitted = check(&mut session, json!({}));
    for kind in ["overlap", "double", "inside", "build", "joint", "unchecked"] {
        assert!(
            of_kind(&fitted, kind).is_empty(),
            "{kind}: {:?}",
            fitted.value
        );
    }
    assert_eq!(fitted.value["complete"], json!(true));
    // Both finished boundaries suffice. Their rounding allowance does not prove a zero
    // limit, so asking again without the allowance must reach the ordinary intersection.
    assert!(fitted.value["compared"].as_u64().unwrap() >= 1);
    assert_eq!(fitted.value["kernel_calls"], 0);
    let strict = check(&mut session, json!({"limit": 0.0}));
    assert_eq!(strict.value["kernel_calls"], 1);
    assert!(of_kind(&strict, "overlap").is_empty());

    // At 30 mm below the shoulder the hole passes through both cheeks and the tenon.
    // Even putting all three plugs back cannot give the two timbers any common wood.
    let hole = json!({"elements": [tie, post], "start": [-3100, 50, 170],
        "direction": [1, 0, 0], "diameter": 16});
    run(&mut session, "joint.drill", hole);
    let drilled = check(&mut session, json!({}));
    assert_eq!(drilled.value["findings"], fitted.value["findings"]);
    assert_eq!(drilled.value["kernel_calls"], 0);
}

/// A separate tenon in a mortise cut by hand. Neither the old fit nor a check with a larger
/// volume limit settles the question after a move, a turn or a change of limit.
#[test]
fn a_tenon_against_the_bottom_or_the_cheek_of_its_mortise() {
    let mut s = real();
    let host = beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 100.0);
    let pocket =
        json!({"side": "top", "at": 470, "length": 60, "depth": 60, "from": 30, "breadth": 40});
    recess(&mut s, host, pocket);
    let guest = beam(
        &mut s,
        [470.0, 30.0, 40.0],
        [530.0, 30.0, 40.0],
        40.0,
        260.0,
    );
    let ask = |s: &mut Session, limit: f64| {
        let answer = check(
            s,
            json!({"elements": [guest], "find": ["overlap"], "limit": limit}),
        );
        assert_eq!(answer.value["complete"], true);
        of_kind(&answer, "overlap")
    };
    let turn = |axis: &str| json!({"elements": [guest], "centre": [500, 50, 40], "about": axis, "angle": 0.004});
    // At a tilt a, the section of half-width r cuts a triangle under the bottom
    // and a trapezoid along the cheek. Their total area is (r² + 60²) tan(a) / 2
    // + 60 r (1/cos(a) - 1). Multiply by 60 for r = 20, by 40 for r = 30.
    let shift = |by: [i32; 3]| json!({"elements": [guest], "by": by});
    for (command, params, volume) in [
        // A millimetre across the 60 x 40 bottom or the 60 x 40 end.
        ("modify.move", shift([0, 0, -1]), 2400.0),
        ("modify.move", shift([1, 0, 0]), 2400.0),
        ("modify.rotate", turn("x"), 480.578_564),
        ("modify.rotate", turn("y"), 360.577_924),
    ] {
        assert!(ask(&mut s, 1.0).is_empty());
        run(&mut s, command, params);
        assert!(ask(&mut s, volume + 1.0).is_empty());
        let hits = ask(&mut s, 1.0);
        assert_eq!(hits.len(), 1, "{command}: expected {volume} mm³");
        assert_eq!(hits[0]["elements"], json!([host, guest]));
        assert!((number(&hits[0]["volume"]) - volume).abs() < 1e-5);
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn a_pocket_in_the_floor_of_a_blind_bore_needs_the_intersection() {
    let mut s = real();
    let host = square(&mut s, 0.0, 0.0);
    let pocket =
        json!({"side": "top", "at": 480, "length": 40, "depth": 80, "from": 30, "breadth": 40});
    recess(&mut s, host, pocket);
    let block = beam(&mut s, [480.0, 30.0, 20.0], [520.0, 30.0, 20.0], 40.0, 16.0);
    // The cross bore joins both parts. Its round openings can safely be filled.
    let cross = json!({"elements": [host, block], "start": [500, -10, 28],
        "direction": [0, 1, 0], "diameter": 6});
    run(&mut s, "joint.drill", cross);
    let ask = |s: &mut Session| check(s, json!({"find": ["overlap"], "limit": 1.0}));
    let fit = ask(&mut s);
    assert_eq!(fit.value["kernel_calls"], 0);
    assert!(of_kind(&fit, "overlap").is_empty());

    // The block ends at z=36, below the new floor at z=40. Omitting its circular
    // rim would leave only the pocket's inner contour on that face.
    let blind = json!({"elements": [host], "start": [500, 50, 100],
        "direction": [0, 0, -1], "diameter": 60, "depth": 60});
    run(&mut s, "joint.drill", blind);
    let fit = ask(&mut s);
    assert_eq!(fit.value["kernel_calls"], 1);
    assert_eq!(fit.value["complete"], true);
    assert!(of_kind(&fit, "overlap").is_empty());

    run(
        &mut s,
        "modify.move",
        json!({"elements": [block], "by": [0, 0, -1]}),
    );
    let hits = of_kind(&ask(&mut s), "overlap");
    assert_eq!(hits.len(), 1);
    // The entire 40 x 40 bottom is now 1 mm in the wood.
    assert!((number(&hits[0]["volume"]) - 1600.0).abs() < 1e-5);
}

/// A length typed rounded leaves timbers a hair in each other. What no saw can cut is counted and not listed, whichever
/// way the timbers lie; what is deeper is found however thin it is.
#[test]
fn an_overlap_that_nobody_can_saw_is_only_counted() {
    let upper = |s: &mut Session, is_log: bool, y: f64, z: f64| {
        let round = json!({"start": [0, y, z], "end": [1000, y, z], "diameter": 200});
        if is_log {
            made(&run(s, "beam.round", round), "element")
        } else {
            square(s, y, z)
        }
    };
    let (post, log) = (false, true);
    let cases = [
        // On top of the lower one, 0.04, 0.05 or 0.06 deep: 1000 x 100 x 0.05 or 0.06.
        (post, 0.0, 99.96, None),
        (post, 0.0, 99.95, Some(5000.0)),
        (post, 0.0, 99.94, Some(6000.0)),
        // Only along an edge: 1000 x 0.04 x 0.04 or 1000 x 0.2 x 0.2.
        (post, 99.96, 99.96, None),
        (post, 99.8, 99.8, Some(40.0)),
        // A log of 200 lying on it, its curve 0.04 or 0.5 deep in the flat side. A segment as low as that has two thirds
        // of its chord times its height: 2/3 x 2 x root(2 x 100 x 0.5) x 0.5 = 6.667.
        (log, -50.0, 99.96, None),
        (log, -50.0, 99.5, Some(6667.0)),
    ];
    for (is_log, y, z, volume) in cases {
        for turned in [0.0, 23.0_f64] {
            let mut s = real();
            let ids = [square(&mut s, 0.0, 0.0), upper(&mut s, is_log, y, z)];
            // About an axis that is none of theirs, so that nothing lies along the axes of the world or of a timber.
            let turn = json!({"elements": ids, "centre": [300, 0, 0], "axis": [1, 2, 3], "angle": turned.to_radians()});
            run(&mut s, "modify.rotate", turn);
            let found = check(&mut s, json!({"find": ["overlap"]}));
            let volumes: Vec<f64> = of_kind(&found, "overlap")
                .iter()
                .map(|one| number(&one["volume"]))
                .collect();
            let what = format!("{y} {z} {turned}: {:?}", found.value);
            match volume {
                None => {
                    assert!(volumes.is_empty(), "{what}");
                    assert_eq!(found.value["shallow"], 1, "{what}");
                    let said = "1 Überschneidung unter 0,05 mm ist nicht aufgeführt";
                    assert!(found.notes[1].de.starts_with(said), "{:?}", found.notes);
                }
                Some(volume) => {
                    assert_eq!(volumes.len(), 1, "{what}");
                    assert!((volumes[0] / volume - 1.0).abs() < 0.002, "{what}");
                    assert_eq!(found.value["shallow"], 0, "{what}");
                }
            }
        }
    }

    // Somebody who wants to hear of large ones only says so: 6000 mm3 are found, but not with a limit of 7000.
    let mut s = real();
    square(&mut s, 0.0, 0.0);
    square(&mut s, 0.0, 99.94);
    let lenient = check(&mut s, json!({"find": ["overlap"], "limit": 7000}));
    assert!(of_kind(&lenient, "overlap").is_empty());
    assert_eq!(lenient.value["shallow"], 0);
}

#[test]
fn doubles_are_found_even_when_one_is_drawn_the_other_way_round() {
    let mut session = real();
    let first = square(&mut session, 0.0, 0.0);
    let copy = square(&mut session, 0.0, 0.0);
    // The same beam drawn from its end to its start: other frame, same body.
    let reversed = beam(
        &mut session,
        [1000.0, 100.0, 0.0],
        [0.0, 100.0, 0.0],
        100.0,
        100.0,
    );
    let found = check(&mut session, json!({}));
    assert!(of_kind(&found, "overlap").is_empty(), "{:?}", found.value);
    let doubles: Vec<Value> = of_kind(&found, "double");
    let pairs: Vec<Value> = doubles.iter().map(|d| d["elements"].clone()).collect();
    assert_eq!(
        pairs,
        [
            json!([first, copy]),
            json!([first, reversed]),
            json!([copy, reversed])
        ]
    );
}

/// A hall of `frames` frames in a row: a tie of 6000 with four posts on it, each with a tenon.
/// With 400 frames these are 2000 parts, of which only the joints touch. With `vary`, every
/// frame stands a hundredth of a millimetre differently, so that no two joints look alike.
fn hall(session: &mut Session, frames: u32, vary: bool) {
    for frame in 0..frames {
        let y = f64::from(frame) * 1000.0;
        let shift = if vary { 0.01 * f64::from(frame) } else { 0.0 };
        let tie = beam(
            session,
            [-3000.0, y - 150.0, 0.0],
            [3000.0, y - 150.0, 0.0],
            300.0,
            200.0,
        );
        for x in [-2000.0, -1000.0, 1000.0, 2000.0] {
            let x = x + shift;
            let post = beam(session, [x, y, 200.0], [x, y, 1700.0], 100.0, 100.0);
            run(
                session,
                "joint.tenon",
                json!({"guest": post, "host": tie, "width": 60.0, "length": 60.0, "play": 1.0}),
            );
        }
    }
}

/// What a check asked the kernel is known in the next one, but never hides what has changed since.
#[test]
fn a_second_check_asks_only_about_what_changed() {
    let mut session = real();
    let across = beam(
        &mut session,
        [500.0, -500.0, 40.0],
        [500.0, 500.0, 40.0],
        80.0,
        100.0,
    );
    square(&mut session, 0.0, 0.0);
    let other = square(&mut session, 300.0, 0.0);
    let volumes = |found: &Outcome| -> Vec<f64> {
        let overlaps = of_kind(found, "overlap");
        overlaps.iter().map(|f| number(&f["volume"])).collect()
    };
    let ask = json!({"find": ["overlap"]});
    let first = check(&mut session, ask.clone());
    let same = check(&mut session, ask.clone());
    // Both lie in the same way across the first, and far from its ends.
    assert_eq!(first.value["kernel_calls"], 1);
    assert_eq!(same.value["kernel_calls"], 0);
    assert_eq!(first.value["findings"], same.value["findings"]);
    // (what is done, the calls it needs, the volumes in common)
    let higher = json!({"elements": [across], "by": [0, 0, 20]});
    let aside = json!({"elements": [other], "by": [0, 50, 0]});
    let cases = [
        // 80 x 100 x 40 with each instead of 60 high.
        ("modify.move", higher, 1, vec![320_000.0; 2]),
        ("edit.undo", json!({}), 1, vec![480_000.0; 2]),
        ("modify.move", aside, 1, vec![480_000.0; 2]),
    ];
    for (id, params, calls, by_hand) in cases {
        run(&mut session, id, params);
        let found = check(&mut session, ask.clone());
        assert_eq!(found.value["kernel_calls"], calls, "{id}");
        let volumes = volumes(&found);
        assert_eq!(volumes.len(), by_hand.len(), "{id}");
        for (volume, by_hand) in volumes.iter().zip(by_hand) {
            assert!((volume - by_hand).abs() < 1.0, "{id}: {volume}");
        }
    }
}

/// A purlin of 100 x 100 under eight rafters 80 wide that reach 20 into it. Under five of them it is notched, so the
/// kernel is asked about one rafter in a notch and about one without, and not again for every place along the purlin.
/// The other three each share 80 x 100 x 20 with it, 10 under its top and at their own place.
#[test]
fn rafters_that_lie_alike_on_a_long_purlin_are_one_question() {
    let mut session = real();
    let purlin = beam(&mut session, [0.0; 3], [6000.0, 0.0, 0.0], 100.0, 100.0);
    let along: Vec<f64> = (1..=8).map(|n| 600.0 * f64::from(n)).collect();
    let rafters: Vec<u64> = (along.iter())
        .map(|x| {
            let (from, to) = ([*x, -500.0, 80.0], [*x, 600.0, 80.0]);
            beam(&mut session, from, to, 80.0, 100.0)
        })
        .collect();
    let notch = json!({"hosts": [purlin], "guests": rafters[..5], "clearance": 0});
    run(&mut session, "joint.notch", notch);
    let found = check(&mut session, json!({"find": ["overlap"]}));
    let overlaps = of_kind(&found, "overlap");
    let mut places: Vec<f64> = Vec::new();
    for overlap in &overlaps {
        assert!((number(&overlap["volume"]) - 160_000.0).abs() < 0.1);
        let place = [0, 1, 2].map(|axis| number(&overlap["place"][axis]));
        assert!((place[1] - 50.0).abs() < 1e-6 && (place[2] - 90.0).abs() < 1e-6);
        places.push(place[0].round());
    }
    places.sort_by(f64::total_cmp);
    let expected: Vec<f64> = along[5..].iter().map(|x| x - 40.0).collect();
    assert_eq!(places, expected);
    assert_eq!(found.value["compared"], 8);
    assert_eq!(found.value["kernel_calls"], 2);
}

/// A timber of 50 x 100 under two of 20 x 100 that reach down into it by so little that one lies just over the limit and
/// the other just under it: 20 x 50 = 1000 mm2 times the depth. Which one was made first does not matter, nor what an
/// earlier check asked.
#[test]
fn of_two_that_lie_almost_alike_only_the_one_over_the_limit_counts() {
    let ask = |limit: f64| json!({"find": ["overlap"], "limit": limit});
    // Limit, and the depth of the one above it and of the one below.
    for (limit, over, under) in [
        (200.0, 0.200_2, 0.199_8),
        // Both are the same to a hundred-thousandth of a micrometre.
        (200.0, 0.200_000_001, 0.199_999_999),
        // Here the depth decides: what is less than 0.05 deep, but for a rounding of 0.000001, is no overlap.
        (1.0, 0.049_999_001, 0.049_998_999),
    ] {
        for (over_first, earlier) in [
            (true, None),
            (false, None),
            (true, Some(0.5)),
            (false, Some(0.5)),
        ] {
            let case = format!("{limit} {over} {over_first} {earlier:?}");
            let mut session = real();
            beam(&mut session, [0.0; 3], [6000.0, 0.0, 0.0], 50.0, 100.0);
            let mut across = |x: f64, deep: f64| {
                let z = 100.0 - deep;
                beam(&mut session, [x, -100.0, z], [x, 150.0, z], 20.0, 100.0)
            };
            let counted = if over_first {
                let counted = across(600.0, over);
                across(1200.0, under);
                counted
            } else {
                across(600.0, under);
                across(1200.0, over)
            };
            if let Some(share) = earlier {
                check(&mut session, ask(limit * share));
            }
            let whole = check(&mut session, ask(limit));
            let mut only = ask(limit);
            only["elements"] = json!([counted]);
            for found in [whole, check(&mut session, only)] {
                let overlaps = of_kind(&found, "overlap");
                assert_eq!(overlaps.len(), 1, "{case}: {overlaps:?}");
                assert_eq!(overlaps[0]["elements"][1], counted, "{case}");
                let volume = number(&overlaps[0]["volume"]);
                assert!(
                    (volume / (1000.0 * over) - 1.0).abs() < 1e-6,
                    "{case}: {volume}"
                );
            }
        }
    }
}

/// A turn that is too small to be seen moves the far end of a long timber into its neighbour.
#[test]
fn a_second_check_notices_the_smallest_turn() {
    let mut session = real();
    // From x = 11900 to 12000, and from y = 0 and z = 0 to 100 up.
    let start = [12_000.0, 0.0, 0.0];
    beam(&mut session, start, [12_000.0, 1000.0, 0.0], 100.0, 100.0);
    // Up to y = 0.0002 and from z = 90 up: 100 x 10 x 0.0002 = 0.2 mm3 are common, less than what counts.
    let start = [0.0, -99.9998, 90.0];
    let end = [12_000.0, -99.9998, 90.0];
    let long = beam(&mut session, start, end, 100.0, 100.0);
    let ask = json!({"find": ["overlap"]});
    let first = check(&mut session, ask.clone());
    assert_eq!(first.value["kernel_calls"], 1);
    assert_eq!(of_kind(&first, "overlap").len(), 0);
    let turn = json!({"elements": [long], "centre": start, "axis": [0, 0, 1],
        "angle": 0.0004_f64.to_radians()});
    run(&mut session, "modify.rotate", turn);
    let found = of_kind(&check(&mut session, ask), "overlap");
    assert_eq!(found.len(), 1);
    // 11950 x 6.9813e-6 = 0.0834 further in the middle of the 100: 1000 x 0.0836 = 83.6 mm3.
    let volume = number(&found[0]["volume"]);
    assert!((volume - 83.6).abs() < 0.5, "{volume}");
}

/// Times `model.check` on a hall of 2000 parts.
fn time_hall(vary: bool) -> f64 {
    let mut session = real();
    hall(&mut session, 400, vary);
    session.wait_idle();
    assert_eq!(session.elements().len(), 2000);
    let start = Instant::now();
    let found = run(&mut session, "model.check", json!({}));
    let seconds = start.elapsed().as_secs_f64();
    eprintln!(
        "model.check on 2000 parts (vary {vary}): {seconds:.2} s, {} pairs compared with {} kernel calls, complete {}, findings {}",
        found.value["compared"],
        found.value["kernel_calls"],
        found.value["complete"],
        found.value["findings"].as_array().unwrap().len()
    );
    assert!(of_kind(&found, "overlap").is_empty());
    seconds
}

#[test]
#[ignore = "timing run, for release builds"]
fn two_thousand_parts_in_a_hall() {
    // Equal frames, as in a real hall: pairs that look alike share one kernel call.
    let seconds = time_hall(false);
    assert!(seconds < 2.0, "{seconds}");
    // No two joints alike: one kernel call for each of the 1600 pairs. Only measured.
    time_hall(true);
}

/// The rooms are drawn along their inner faces, with walls of 15 + 160 + 15 + 40. Nothing in the untouched house lies in
/// anything else, on the walls or between them. Between them a joist goes from inner face to inner face, on them up to the
/// outer face of the studs, 175 behind the room.
#[test]
fn a_house_with_a_floor_has_no_clashes() {
    let rectangle = [[0.0, 0.0], [6000.0, 0.0], [6000.0, 5000.0], [0.0, 5000.0]];
    let angular = [
        [0.0, 0.0],
        [7000.0, 0.0],
        [7000.0, 4000.0],
        [4000.0, 4000.0],
        [4000.0, 7000.0],
        [0.0, 7000.0],
    ];
    for (outline, edge, begin) in [
        (&rectangle[..], "inside", 0.0),
        (&rectangle, "outside", -175.0),
        (&angular, "inside", 0.0),
    ] {
        let mut session = real();
        walls_along(&mut session, outline, 0.0, &json!({}));
        run(
            &mut session,
            "floor.create",
            json!({"edge": edge, "along": [0, 1, 0]}),
        );
        let found = check(
            &mut session,
            json!({"find": ["overlap", "inside", "double"]}),
        );
        assert_eq!(found.value["findings"], json!([]), "{outline:?} {edge}");
        let all = session.elements().into_iter();
        let joists = all.filter(|element| element.name == "Deckenbalken");
        let begins: Vec<f64> = joists
            .map(|joist| session.place(joist.id).unwrap().low[1])
            .collect();
        let is_there = |y: &f64| (y - begin).abs() < 1e-6;
        assert!(
            begins.len() > 8 && begins.iter().all(is_there),
            "{begins:?}"
        );
    }
}

/// Wall 1 is 230 thick (15 + 160 + 55), from y = 0 to -230, with a door from 3500 to 4510. What stands in the door or
/// nearer than 100 before it is an error that says how much of the width it covers and which way it has to go.
#[test]
fn what_stands_in_an_opening_is_an_error() {
    let layers = "panel 15 OSB; studs 160; panel 60 Wood fibre";
    let wall = |start: [i32; 2], end: [i32; 2], layers: &str| {
        let line =
            json!({"start": [start[0], start[1], 0], "end": [end[0], end[1], 0], "height": 2600});
        let mut wall = line.as_object().unwrap().clone();
        wall.extend([
            ("layers".to_owned(), json!(layers)),
            ("side".to_owned(), json!("right")),
        ]);
        ("wall.create", Value::Object(wall))
    };
    let post = |x: i32, y: i32, width: i32, high: i32| {
        let post = json!({"start": [x, y, 0], "end": [x, y, high], "up": [0, 1, 0], "width": width, "height": width});
        ("beam.create", post)
    };
    let thin = "panel 12.5 GKF; studs 75; panel 12.5 GKF";
    let own_door = |position: i32| {
        let door =
            json!({"wall": 2, "kind": "door", "position": position, "width": 1010, "height": 2100});
        ("wall.opening", door)
    };
    let window = json!({"wall": 1, "position": 6000, "width": 1000, "height": 1000, "sill": 900});
    let stair = json!({"start": [4000, 50, 0], "to": [4000, 3800, 0], "height": 2700, "width": 1000, "railing": "both"});
    // What stands there, and the German sentence without the last one, or nothing.
    let cases = [
        // Across from outside: 4000..4235 of 3500..4510, so 4235 - 3500 = 735 to the start and 4510 - 4000 = 510 to the end.
        (
            vec![wall([4000, -4000], [4000, -235], layers)],
            Some(
                "Wand 2 steht direkt vor Öffnung 1 von Wand 1 und verdeckt 235 von 1010 der Breite, von 4000 bis 4235 ab dem Anfang der Wand. Damit die Öffnung frei ist: 510 zum Ende von Wand 1 hin oder 100 von Wand 1 weg rücken.",
            ),
        ),
        (
            vec![wall([4000, -4000], [4000, -295], layers)],
            Some(
                "Wand 2 steht 60 vor Öffnung 1 von Wand 1 und verdeckt 235 von 1010 der Breite, von 4000 bis 4235 ab dem Anfang der Wand. Damit die Öffnung frei ist: 510 zum Ende von Wand 1 hin oder 40 von Wand 1 weg rücken.",
            ),
        ),
        (vec![wall([4000, -4000], [4000, -335], layers)], None),
        // Drawn up to the line of wall 1, 235 behind its outer face: it is built up to that face until its line is away from it.
        (
            vec![wall([4000, -4000], [4000, 0], layers)],
            Some(
                "Wand 2 steht direkt vor Öffnung 1 von Wand 1 und verdeckt 235 von 1010 der Breite, von 4000 bis 4235 ab dem Anfang der Wand. Damit die Öffnung frei ist: 510 zum Ende von Wand 1 hin oder 335 von Wand 1 weg rücken.",
            ),
        ),
        // From the other side it lies on the other side of its line: 3900..4000.
        (
            vec![wall([4000, 4000], [4000, 30], thin)],
            Some(
                "Wand 2 steht 30 vor Öffnung 1 von Wand 1 und verdeckt 100 von 1010 der Breite, von 3900 bis 4000 ab dem Anfang der Wand. Damit die Öffnung frei ist: 500 zum Anfang von Wand 1 hin oder 70 von Wand 1 weg rücken.",
            ),
        ),
        // Beside the door, and reaching into it by 30.
        (vec![wall([4510, -4000], [4510, -235], layers)], None),
        (
            vec![wall([4480, -4000], [4480, -235], layers)],
            Some(
                "Wand 2 steht direkt vor Öffnung 1 von Wand 1 und verdeckt 30 von 1010 der Breite, von 4480 bis 4510 ab dem Anfang der Wand. Damit die Öffnung frei ist: 30 zum Ende von Wand 1 hin oder 100 von Wand 1 weg rücken.",
            ),
        ),
        // Along the wall, with its near side 60 or 100 before it.
        (
            vec![wall([0, 160], [10000, 160], thin)],
            Some(
                "Wand 2 steht 60 vor Öffnung 1 von Wand 1 und verdeckt 1010 von 1010 der Breite, von 3500 bis 4510 ab dem Anfang der Wand. Damit die Öffnung frei ist: 40 von Wand 1 weg rücken.",
            ),
        ),
        (vec![wall([0, 200], [10000, 200], thin)], None),
        // An inner shell with a door of its own, in the same place or 300 beside it.
        (
            vec![wall([0, 160], [10000, 160], thin), own_door(3490)],
            None,
        ),
        (
            vec![wall([0, 160], [10000, 160], thin), own_door(3800)],
            Some(
                "Wand 2 steht 60 vor Öffnung 1 von Wand 1 und verdeckt 300 von 1010 der Breite, von 3500 bis 3800 ab dem Anfang der Wand. Damit die Öffnung frei ist: 40 von Wand 1 weg rücken.",
            ),
        ),
        // A post of its own in the middle, or 50 before the wall; a lining at the edge, a sill to step over, one beside.
        (
            vec![post(4000, -150, 100, 2100)],
            Some(
                "steht in Öffnung 1 von Wand 1 und verdeckt 100 von 1010 der Breite, von 4000 bis 4100 ab dem Anfang der Wand. Damit die Öffnung frei ist: 510 zum Ende von Wand 1 hin oder 250 von Wand 1 weg rücken.",
            ),
        ),
        (
            vec![post(4000, 50, 100, 2100)],
            Some("steht 50 vor Öffnung 1 von Wand 1"),
        ),
        (vec![post(3500, -100, 60, 2100)], None),
        (vec![post(4000, -100, 100, 40)], None),
        (vec![post(3400, 30, 100, 2100)], None),
        // What an opening brings along or leads to.
        (vec![("stair.create", stair)], None),
        (vec![("wall.opening", window)], None),
    ];
    // Whether the first opening is free after the thing has gone each of the ways that the sentence names.
    let is_true = |s: &mut Session, said: &str, thing: &(&str, Value), angle: f64| {
        let parts: Vec<u64> = if thing.0 == "wall.create" {
            let mut all = s.constructions().into_iter().filter(|c| c.kind == "walls");
            let walls = all.find_map(|c| {
                let mut walls = c.params["walls"].as_array().unwrap().iter();
                walls.find(|wall| wall["id"] == 2).cloned()
            });
            serde_json::from_value(walls.unwrap()["elements"].clone()).unwrap()
        } else {
            s.elements()
                .iter()
                .map(|e| e.id)
                .max()
                .into_iter()
                .collect()
        };
        let (_, ways) = said.split_once("frei ist: ").unwrap();
        let ways = ways.split_once(" rücken.").unwrap().0.split(" oder ");
        let (sin, cos) = angle.to_radians().sin_cos();
        ways.into_iter().all(|way| {
            let far = way.split(' ').next().unwrap().replace(',', ".");
            let far: f64 = far.parse().unwrap();
            let goes = if way.contains("zum Ende") {
                vec![[far, 0.0]]
            } else if way.contains("zum Anfang") {
                vec![[-far, 0.0]]
            } else {
                vec![[0.0, -far], [0.0, far]]
            };
            goes.into_iter().any(|[x, y]| {
                let by = [x * cos - y * sin, x * sin + y * cos, 0.0];
                run(s, "modify.move", json!({"elements": parts, "by": by}));
                let found = check(s, json!({"find": ["opening"]}));
                run(s, "edit.undo", json!({}));
                let found = of_kind(&found, "opening");
                !found
                    .iter()
                    .any(|own| own["text"]["de"].as_str().unwrap().contains("Öffnung 1 "))
            })
        })
    };
    let mut wrong = Vec::new();
    for (more, wanted) in cases {
        for angle in [0.0, 23.0] {
            let mut s = real();
            let door =
                json!({"wall": 1, "kind": "door", "position": 3500, "width": 1010, "height": 2100});
            let first = [wall([0, 0], [10000, 0], layers), ("wall.opening", door)];
            for (id, params) in first.into_iter().chain(more.clone()) {
                run(&mut s, id, turned(params, angle));
            }
            let found = check(&mut s, json!({"find": ["opening"]}));
            let said: Vec<String> = of_kind(&found, "opening")
                .iter()
                .map(|own| {
                    assert_eq!(own["severity"], "error");
                    own["text"]["de"].as_str().unwrap().to_owned()
                })
                .collect();
            let fits = match (wanted, said.as_slice()) {
                (None, []) => true,
                // Two walls along each other stand each before the door of the other.
                (Some(wanted), _) => {
                    let of_first = said.iter().filter(|said| said.contains("Öffnung 1 "));
                    let of_first: Vec<&String> = of_first.collect();
                    matches!(of_first.as_slice(), [said] if said.contains(wanted) && is_true(&mut s, said, &more[0], angle))
                }
                _ => false,
            };
            if !fits {
                wrong.push(format!(
                    "{angle}: {more:?}\nwanted {wanted:?}\nfound {said:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

/// A floor goes by the face of the wall at which its edge lies. The walls are 10000 x 8000, the studs of 160 become 200 or, inside, those of
/// 100 become 160.
/// - It lies between walls of 5000: 0..10000. The studs grow outwards from 15, so it stays.
/// - Two floors meet over the inner wall, at 5065 on studs from 5015 to 5115. Thicker, the wall still carries both. Moved by 60, it
///   takes both along.
///
/// What stays where it belongs is not told, and nothing runs into anything.
#[test]
fn a_floor_goes_by_the_face_of_the_wall_at_which_it_lies() {
    let layers = |studs: u32| json!(format!("panel 15 OSB; studs {studs}; panel 60 Wood fibre"));
    let inner = |studs: u32| json!(format!("panel 15 OSB; studs {studs}; panel 15 OSB"));
    let walls = |high: u32| {
        let mut s = real();
        let corners = [[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]];
        for k in 0..4 {
            let wall = json!({"start": corners[k], "end": corners[(k + 1) % 4], "height": high, "layers": layers(160)});
            run(&mut s, "wall.create", wall);
        }
        s
    };
    let mut between = walls(5000);
    let outer: Vec<u64> = between.elements().iter().map(|e| e.id).collect();
    let floor = json!({"edge": "inside", "elements": outer, "height": 2600});
    run(&mut between, "floor.create", floor);
    let mut meeting = walls(2600);
    let wall = json!({"start": [5000, 0, 0], "end": [5000, 8000, 0], "height": 2600, "layers": inner(100)});
    run(&mut meeting, "wall.create", wall);
    for [from, to] in [[-175, 5065], [5065, 10_175]] {
        let outline = [
            [from, -175, 0],
            [to, -175, 0],
            [to, 8175, 0],
            [from, 8175, 0],
        ];
        run(
            &mut meeting,
            "floor.create",
            json!({"outline": outline, "height": 2600}),
        );
    }

    let moved = json!({"wall": 5, "start": [5060, 0, 0], "end": [5060, 8000, 0]});
    let cases = [
        (
            0,
            json!({"elements": outer, "layers": layers(200)}),
            vec![[0.0, 10_000.0]],
        ),
        (
            1,
            json!({"wall": 5, "layers": inner(160)}),
            vec![[-175.0, 5065.0], [5065.0, 10_175.0]],
        ),
        (1, moved, vec![[-175.0, 5125.0], [5125.0, 10_175.0]]),
    ];
    let mut houses = [between, meeting];
    for (house, mut change, wanted) in cases {
        let s = &mut houses[house];
        let is_moved = !change["start"].is_null();
        for take in [true, false] {
            change["take_along"] = json!(take);
            let outcome = run(s, "wall.edit", change.clone());
            let told = outcome.notes.iter().map(|note| &note.de);
            let mut told = told
                .filter(|note| note.contains("Mitgenommen") || note.contains("bleibt, wo es war"));
            assert_eq!(told.next().is_some(), is_moved, "{change}: {outcome:?}");
            let outcome = run(s, "house.settle", json!({}));
            let is_right = outcome
                .notes
                .iter()
                .any(|note| note.de.contains("Nichts geändert"));
            assert_eq!(is_right, take || !is_moved, "{change}: {outcome:?}");
            let floors = s.constructions().into_iter().filter(|c| c.kind == "floor");
            let floors = floors.map(|floor| {
                let corners: Vec<[f64; 2]> =
                    serde_json::from_value(floor.params["corners"].clone()).unwrap();
                let across = corners.iter().map(|corner| corner[0]);
                [
                    across.clone().fold(f64::MAX, f64::min),
                    across.fold(f64::MIN, f64::max),
                ]
            });
            assert_eq!(floors.collect::<Vec<_>>(), wanted, "{change}");
            let found = check(s, json!({"find": ["overlap"]}));
            assert_eq!(of_kind(&found, "overlap"), Vec::<Value>::new(), "{change}");
            for _ in 0..if is_right { 1 } else { 2 } {
                run(s, "edit.undo", json!({}));
            }
        }
    }
}

/// What is drawn, turned about the origin.
fn turned(mut params: Value, degrees: f64) -> Value {
    let (sin, cos) = degrees.to_radians().sin_cos();
    for key in ["start", "end", "to", "up"] {
        if let Some([x, y, z]) = params.get(key).and_then(Value::as_array).map(Vec::as_slice) {
            let [x, y, z] = [x, y, z].map(number);
            params[key] = json!([x * cos - y * sin, x * sin + y * cos, z]);
        }
    }
    params
}
