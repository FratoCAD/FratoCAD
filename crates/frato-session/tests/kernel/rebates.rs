//! Rebates between panels: how far each goes afterwards, how much wood it has, and that nothing overlaps.

use std::f64::consts::PI;

use frato_session::Session;
use serde_json::{Value, json};

use super::common::*;
use super::real;
use super::tongues::{panel, reach};

fn overlaps(session: &mut Session) -> Vec<Value> {
    let found = run(session, "model.check", json!({"find": ["overlap"]}));
    found.value["findings"].as_array().unwrap().clone()
}

/// Two panels of 2000 x 1000 x 100 side by side at y = 1000.
#[test]
fn both_panels_grow_and_lose_a_part_of_their_thickness() {
    type Case = (Value, f64, [f64; 2], [f64; 2]);
    // To where the first one goes and from where the second one, and the area of both seen from the side.
    let cases: [Case; 7] = [
        (
            json!({}),
            0.0,
            [1025.0, 975.0],
            [97_500.0 + 2500.0, 97_500.0 + 2500.0],
        ),
        // The upper part is 30 thick, the lower one 70.
        (
            json!({"depth": 30}),
            0.0,
            [1025.0, 975.0],
            [97_500.0 + 1500.0, 97_500.0 + 3500.0],
        ),
        (
            json!({"depth": 30, "swap": true}),
            0.0,
            [1025.0, 975.0],
            [97_500.0 + 3500.0, 97_500.0 + 1500.0],
        ),
        // 2 less at full thickness, then 52 at 40 and at 100 - 40 - 4.
        (
            json!({"depth": 40, "clearance": 2, "base": 4}),
            0.0,
            [1025.0, 975.0],
            [97_300.0 + 2080.0, 97_300.0 + 2912.0],
        ),
        (
            json!({"shift": 10}),
            0.0,
            [1035.0, 985.0],
            [98_500.0 + 2500.0, 96_500.0 + 2500.0],
        ),
        (
            json!({"shift": 10, "swap": true}),
            0.0,
            [1015.0, 965.0],
            [96_500.0 + 2500.0, 98_500.0 + 2500.0],
        ),
        // The middle of the gap is at 1002, the second panel ends at 2004.
        (
            json!({"base": 0}),
            4.0,
            [1027.0, 977.0],
            [97_700.0 + 2500.0, 97_700.0 + 2500.0],
        ),
    ];
    for (given, gap, ends, areas) in cases {
        for is_turned in [false, true] {
            let mut session = real();
            let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
            let second = panel(&mut session, [0.0, 1000.0 + gap, 0.0], 2000.0, 1000.0);
            // One with its other side up is the same panel.
            let (turned, y) = if is_turned {
                (first, 500.0)
            } else {
                (second, 1500.0 + gap)
            };
            let turn =
                json!({"elements": [turned], "about": "x", "centre": [1000, y, 50], "angle": PI});
            run(&mut session, "modify.rotate", turn);
            let mut asked = given.clone();
            asked["elements"] = json!([first, second]);
            run(&mut session, "joint.rebate", asked);
            for (id, area) in [first, second].into_iter().zip(areas) {
                assert_volume(&mut session, id, area * 2000.0);
            }
            assert_eq!(
                reach(&mut session, first),
                [[0.0; 3], [2000.0, ends[0], 100.0]],
                "{given}"
            );
            let far = [2000.0, 2000.0 + gap, 100.0];
            assert_eq!(
                reach(&mut session, second),
                [[0.0, ends[1], 0.0], far],
                "{given}"
            );
            assert_eq!(overlaps(&mut session), Vec::<Value>::new(), "{given}");
            run(&mut session, "edit.undo", json!({}));
            assert_volume(&mut session, first, 2e8);
        }
    }
}

/// The seam reaches the closing corner of the second outline, even after a turn.
#[test]
fn a_rebate_at_the_closing_corner_survives_rotation() {
    for degrees in [0_f64, 23.0, 30.0, 65.0, 90.0] {
        let mut session = real();
        let a = panel(&mut session, [0.0; 3], 650.0, 512.0);
        let b = panel(&mut session, [650.0, 0.0, 0.0], 750.0, 512.0);
        if degrees != 0.0 {
            let turn = json!({"elements": [b, a], "angle": degrees.to_radians(), "about": "z", "centre": [0, 0, 0]});
            run(&mut session, "modify.rotate", turn);
        }
        let ask = json!({"elements": [b, a], "width": 40, "depth": 24});
        run(&mut session, "joint.rebate", ask);
        // 20 added to each blank. The first of the pair keeps 24 in the overlap.
        assert_volume(&mut session, b, 512.0 * (73000.0 + 40.0 * 24.0));
        assert_volume(&mut session, a, 512.0 * (63000.0 + 40.0 * 76.0));
    }
}

/// The tool extends 1 past the edge and 2 past both ends. None of that is wood.
#[test]
fn editing_only_depth_leaves_the_rebate_shoulders_in_place() {
    for degrees in [0_f64, 29.0] {
        let mut session = real();
        let a = panel(&mut session, [0.0; 3], 1310.0, 491.0);
        let b = panel(&mut session, [0.0, 491.0, 0.0], 1310.0, 566.0);
        if degrees != 0.0 {
            run(
                &mut session,
                "modify.rotate",
                json!({"elements":[a,b],"about":"z","centre":[0,0,0],"angle":degrees.to_radians()}),
            );
        }
        let made = run(
            &mut session,
            "joint.rebate",
            json!({"elements":[a,b],"width":64,"depth":21,"clearance":2,"base":3,"shift":7}),
        );
        let joint = &made.value["joints"][1];
        for depth in [22, 24] {
            run(
                &mut session,
                "joint.edit",
                json!({"joint":joint,"params":{"depth":depth}}),
            );
            // B grows by 64/2 - 7 and loses the overlap plus clearance.
            assert_volume(
                &mut session,
                b,
                1310.0 * (59100.0 - 66.0 * f64::from(depth)),
            );
        }
    }
}

/// Where seams meet nothing is taken twice and nothing is left open: together the panels have as much wood as before.
#[test]
fn seams_that_meet_leave_neither_holes_nor_overlaps() {
    // Corner, length and width of each panel.
    type Panels<'a> = &'a [([f64; 2], f64, f64)];
    let layouts: [Panels<'_>; 3] = [
        // Four around a corner.
        &[
            ([0.0, 0.0], 2000.0, 1000.0),
            ([2000.0, 0.0], 2000.0, 1000.0),
            ([0.0, 1000.0], 2000.0, 1000.0),
            ([2000.0, 1000.0], 2000.0, 1000.0),
        ],
        // A long one, and two that meet at its side.
        &[
            ([0.0, 0.0], 4000.0, 1000.0),
            ([0.0, 1000.0], 1500.0, 1200.0),
            ([1500.0, 1000.0], 2500.0, 1200.0),
        ],
        // The last one reaches beyond the first one.
        &[
            ([0.0, 0.0], 2000.0, 1000.0),
            ([1000.0, 1000.0], 2000.0, 1000.0),
        ],
    ];
    for (at, layout) in layouts.into_iter().enumerate() {
        for more in [json!({}), json!({"swap": true, "shift": 7, "depth": 20})] {
            let mut session = real();
            let ids: Vec<u64> = layout
                .iter()
                .map(|([x, y], length, width)| panel(&mut session, [*x, *y, 0.0], *length, *width))
                .collect();
            // Standing askew, so that no axis of the world helps.
            let turn = json!({"elements": ids, "about": "x", "centre": [0, 0, 0], "angle": 1.1});
            run(&mut session, "modify.rotate", turn);
            let mut asked = more.clone();
            asked["elements"] = json!(ids);
            run(&mut session, "joint.rebate", asked);
            let whole: f64 = ids.iter().map(|id| wood(&mut session, *id).0).sum();
            let areas = layout.iter().map(|(_, length, width)| length * width);
            let by_hand = areas.sum::<f64>() * 100.0;
            assert!((whole - by_hand).abs() < 1.0, "{at} {more}: {whole}");
            assert_eq!(overlaps(&mut session), Vec::<Value>::new(), "{at} {more}");
        }
    }
}

/// B and C meet at x=650. With A second it would grow 12 on one side and 28 on the other.
#[test]
fn different_shifts_on_one_continuous_edge_are_refused_before_cutting() {
    for degrees in [0_f64, 30.0, 65.0] {
        let mut session = real();
        let a = panel(&mut session, [0.0; 3], 1400.0, 512.0);
        let b = panel(&mut session, [0.0, 512.0, 0.0], 650.0, 437.0);
        let c = panel(&mut session, [650.0, 512.0, 0.0], 750.0, 437.0);
        if degrees != 0.0 {
            let turn = json!({"elements": [a,b,c], "angle": degrees.to_radians(), "about": "z", "centre": [0,0,0]});
            run(&mut session, "modify.rotate", turn);
        }
        let before = fingerprint(&session);
        for ids in [[b, a, c], [c, a, b]] {
            let ask = json!({"elements": ids, "width": 40, "depth": 24, "shift": 8});
            let error = run_err(&mut session, "joint.rebate", ask);
            assert!(error.to_string().contains("different shifts"), "{error}");
            assert_eq!(fingerprint(&session), before);
        }
    }
}

#[test]
fn a_rebate_that_leaves_nothing_of_a_panel_is_refused() {
    let mut session = real();
    let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
    let second = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
    let higher = panel(&mut session, [0.0, -1000.0, 100.0], 2000.0, 1000.0);
    let narrow = panel(&mut session, [2000.0, 0.0, 0.0], 25.0, 1000.0);
    let cases = [
        ([first, higher], json!({}), "side by side"),
        ([first, narrow], json!({}), "right through"),
        (
            [first, second],
            json!({"depth": 100}),
            "nothing would be left",
        ),
        (
            [first, second],
            json!({"depth": 60, "base": 40}),
            "nothing would be left",
        ),
        ([first, second], json!({"shift": 26}), "at most half"),
        ([first, second], json!({"width": 2000}), "right through"),
    ];
    let before = fingerprint(&session);
    for (elements, mut given, why) in cases {
        given["elements"] = json!(elements);
        let error = run_err(&mut session, "joint.rebate", given.clone()).to_string();
        assert!(error.contains(why), "{given}: {error}");
        assert_eq!(fingerprint(&session), before, "{given}");
    }
}

/// Four panels, with tongues in the seams along X that go through to the seams along Y. The overlap there reaches 25 to
/// either side.
#[test]
fn a_rebate_names_all_tongues_in_its_way_and_what_helps() {
    for inset in [0, 25] {
        let mut session = real();
        let mut panels = Vec::new();
        for x in [0.0, 2000.0] {
            panels.push(panel(&mut session, [x, 0.0, 0.0], 2000.0, 1000.0));
            panels.push(panel(&mut session, [x, 1000.0, 0.0], 2000.0, 1000.0));
        }
        for pair in panels.chunks(2) {
            let given = json!({"elements": pair, "inset": inset});
            run(&mut session, "joint.tongue", given);
        }
        let all = json!({"elements": panels});
        if inset == 0 {
            let why = run_err(&mut session, "joint.rebate", all).to_string();
            for part in [
                "joint #1 is there already",
                "joint #2 is there already",
                "Delete the tongue in this seam first",
                "joints #1, #2 are there already",
                "an `inset` of at least 25 mm",
            ] {
                assert!(why.contains(part), "{part}: {why}");
            }
        } else {
            let made = run(&mut session, "joint.rebate", all);
            assert_eq!(made.value["joints"].as_array().unwrap().len(), 4);
            assert_eq!(overlaps(&mut session), Vec::<Value>::new());
        }
    }
}

/// A joist that is let 20 into the lower side takes that from the lower panel, whichever of both came first.
#[test]
fn a_rebate_goes_over_a_joist_that_is_let_in_from_below() {
    let mut volumes = Vec::new();
    for is_joist_first in [true, false] {
        let mut session = real();
        let first = panel(&mut session, [0.0; 3], 2000.0, 1000.0);
        let second = panel(&mut session, [0.0, 1000.0, 0.0], 2000.0, 1000.0);
        let joist = beam(
            &mut session,
            [0.0, 950.0, -180.0],
            [2000.0, 950.0, -180.0],
            100.0,
            200.0,
        );
        let notch = json!({"hosts": [first, second], "guests": [joist]});
        let mut steps = vec![
            ("joint.notch", notch),
            ("joint.rebate", json!({"elements": [first, second]})),
        ];
        if !is_joist_first {
            steps.reverse();
        }
        for (id, given) in steps {
            run(&mut session, id, given);
        }
        assert_eq!(overlaps(&mut session), Vec::<Value>::new());
        volumes.push([first, second].map(|id| volume(&mut session, id).round()));
    }
    assert_eq!(volumes[0], volumes[1]);
}
