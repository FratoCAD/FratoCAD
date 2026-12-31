//! Cutting through along a timber and through a panel, on the real kernel.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::f64::consts::PI;
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

/// The numbers of the pieces of the only element that was cut.
fn cut(session: &mut Session, id: u64, plane: Value) -> (Outcome, Vec<u64>) {
    let mut params = plane;
    params["elements"] = json!([id]);
    let outcome = run(session, "modify.split", params);
    let pieces = serde_json::from_value(outcome.value["pieces"][0].clone()).unwrap();
    (outcome, pieces)
}

/// The timbers, their places and their joints.
fn drawing(session: &mut Session) -> String {
    session.wait_idle();
    let scene = session.scene();
    let places: Vec<_> = scene
        .items
        .iter()
        .map(|item| (item.id, item.frame))
        .collect();
    format!("{:?} {places:?} {:?}", drawn(session), session.joints())
}

/// Length, width, height and volume.
fn measures(session: &mut Session, id: u64) -> [f64; 4] {
    let volume = volume(session, id);
    let elements = session.elements();
    let own = elements.iter().find(|own| own.id == id).unwrap();
    [own.length, own.width, own.height, volume]
}

fn assert_measures(session: &mut Session, id: u64, by_hand: [f64; 4], what: &str) {
    let found = measures(session, id);
    let same = found.iter().zip(by_hand);
    let same = same.zip([1e-6, 1e-6, 1e-6, 1.0]);
    assert!(
        same.clone().all(|((a, b), play)| (a - b).abs() < play),
        "{what}, #{id}: {found:?}, by hand {by_hand:?}"
    );
}

fn plane_cuts(session: &Session) -> usize {
    let joints = session.joints();
    let own = joints.iter();
    own.filter(|joint| joint.edit_command == "joint.plane_cut")
        .count()
}

/// 4000 x 100 x 200 from the origin.
fn timber(session: &mut Session) -> u64 {
    beam(session, [0.0; 3], [4000.0, 0.0, 0.0], 100.0, 200.0)
}

#[test]
fn a_timber_cut_along_gives_two_with_the_smallest_blanks() {
    type Case = (&'static str, Value, usize, [[f64; 4]; 2]);
    let cases: [Case; 6] = [
        // 40 and 60 of the 100.
        (
            "parallel",
            json!({"point": [900, 40, 0], "normal": [0, 1, 0]}),
            0,
            [[4000.0, 40.0, 200.0, 32e6], [4000.0, 60.0, 200.0, 48e6]],
        ),
        // The slab lies half on either side: 200 - 4 = 98 + 98.
        (
            "lying, with a gap",
            json!({"point": [0, 0, 100], "normal": [0, 0, -1], "gap": 4}),
            0,
            [[4000.0, 100.0, 98.0, 39.2e6], [4000.0, 100.0, 98.0, 39.2e6]],
        ),
        // y + z = 150 leaves of the section below it 100 * 50 + 100 * 100 / 2, half of it, in 100 x 150. The other
        // half begins at z = 50.
        (
            "askew to the faces",
            json!({"point": [0, 100, 50], "normal": [0, 1, 1]}),
            2,
            [[4000.0, 100.0, 150.0, 40e6], [4000.0, 100.0, 150.0, 40e6]],
        ),
        // From y = 20 at the start to 60 at the end, 40 in the middle.
        (
            "tapering",
            json!({"point": [0, 20, 0], "normal": [-40, 4000, 0]}),
            2,
            [[4000.0, 60.0, 200.0, 32e6], [4000.0, 80.0, 200.0, 48e6]],
        ),
        // From y = 50 at the start to 100 at 2000: a wedge of 2000 * 50 / 2 * 200 comes off.
        (
            "running out at a side",
            json!({"point": [0, 50, 0], "normal": [-50, 2000, 0]}),
            2,
            [[4000.0, 100.0, 200.0, 70e6], [2000.0, 50.0, 200.0, 10e6]],
        ),
        // Corner to corner, each a wedge of half of it.
        (
            "corner to corner",
            json!({"point": [0, 0, 0], "normal": [-100, 4000, 0]}),
            2,
            [[4000.0, 100.0, 200.0, 40e6], [4000.0, 100.0, 200.0, 40e6]],
        ),
    ];
    for (name, plane, cuts, by_hand) in cases {
        let mut session = real();
        let id = timber(&mut session);
        let before = drawing(&mut session);
        let (_, pieces) = cut(&mut session, id, plane);
        assert_eq!((pieces.len(), pieces[0]), (2, id), "{name}");
        for (piece, by_hand) in pieces.into_iter().zip(by_hand) {
            assert_measures(&mut session, piece, by_hand, name);
        }
        assert_eq!(plane_cuts(&session), cuts, "{name}");
        assert_eq!(session.joints().len(), cuts, "{name}");
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(drawing(&mut session), before, "{name}");
    }
}

#[test]
fn a_panel_is_cut_along_a_line_or_into_thinner_ones() {
    // 2000 x 1000 x 20 with a hole of 400 x 400 in its middle: 40e6 - 3.2e6.
    let holed = json!({
        "points": [[0, 0, 0], [2000, 0, 0], [2000, 1000, 0], [0, 1000, 0]],
        "holes": [[[800, 300, 0], [1200, 300, 0], [1200, 700, 0], [800, 700, 0]]],
        "thickness": 20,
    });
    // Two legs of 200 x 400 on a foot of 600 x 200.
    let fork = json!({
        "points": [[0, 0, 0], [600, 0, 0], [600, 600, 0], [400, 600, 0], [400, 200, 0], [200, 200, 0],
            [200, 600, 0], [0, 600, 0]],
        "thickness": 20,
    });
    type Case<'a> = (&'static str, &'a Value, Value, usize, Vec<[f64; 4]>);
    let cases: [Case<'_>; 6] = [
        (
            "beside the hole",
            &holed,
            json!({"point": [500, 0, 0], "normal": [1, 0, 0], "gap": 10}),
            0,
            vec![
                [495.0, 1000.0, 20.0, 9.9e6],
                [1495.0, 1000.0, 20.0, 29.9e6 - 3.2e6],
            ],
        ),
        (
            "through the hole",
            &holed,
            json!({"point": [1000, 0, 0], "normal": [1, 0, 0]}),
            0,
            vec![[1000.0, 1000.0, 20.0, 18.4e6]; 2],
        ),
        // x - y = 500 goes through the middle, from 500 to 1500, and leaves the same on both sides.
        (
            "at 45 degrees through the middle",
            &holed,
            json!({"point": [500, 0, 0], "normal": [1, -1, 0]}),
            0,
            vec![[1500.0, 1000.0, 20.0, 18.4e6]; 2],
        ),
        (
            "into two thinner ones",
            &holed,
            json!({"point": [0, 0, 8], "normal": [0, 0, 1]}),
            0,
            vec![
                [2000.0, 1000.0, 8.0, 0.4 * 36.8e6],
                [2000.0, 1000.0, 12.0, 0.6 * 36.8e6],
            ],
        ),
        // x + z = 500: 500 long below and 480 above, 490 in the middle.
        (
            "with a bevel",
            &holed,
            json!({"point": [500, 0, 0], "normal": [1, 0, 1]}),
            2,
            vec![
                [500.0, 1000.0, 20.0, 9.8e6],
                [1520.0, 1000.0, 20.0, 30.2e6 - 3.2e6],
            ],
        ),
        (
            "across two legs",
            &fork,
            json!({"point": [0, 300, 0], "normal": [0, 1, 0]}),
            0,
            vec![
                [600.0, 300.0, 20.0, 3.2e6],
                [200.0, 300.0, 20.0, 1.2e6],
                [200.0, 300.0, 20.0, 1.2e6],
            ],
        ),
    ];
    for (name, panel, plane, cuts, by_hand) in cases {
        let mut session = real();
        let id = made(
            &run(&mut session, "panel.outline", panel.clone()),
            "element",
        );
        let before = drawing(&mut session);
        let (_, pieces) = cut(&mut session, id, plane);
        assert_eq!((pieces.len(), pieces[0]), (by_hand.len(), id), "{name}");
        for (piece, by_hand) in pieces.into_iter().zip(by_hand) {
            assert_measures(&mut session, piece, by_hand, name);
        }
        assert_eq!(session.joints().len(), cuts, "{name}");
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(drawing(&mut session), before, "{name}");
    }
}

#[test]
fn a_blank_is_no_larger_than_what_was_left_there() {
    // Between y = 40 and 80 a gap; the prong before it ends at y = 60, the one behind it at 100.
    let fork = json!({
        "points": [[0, 0, 0], [120, 0, 0], [120, 100, 0], [80, 100, 0], [80, 20, 0], [40, 20, 0], [40, 60, 0], [0, 60, 0]],
        "thickness": 20,
    });
    type Case<'a> = (&'static str, Option<&'a Value>, Vec<Value>, Vec<[f64; 4]>);
    let cases: [Case<'_>; 5] = [
        // Below y = 20 + 0.04 x the plane x = 250 + 1.25 z leaves 20 L + 0.02 L^2 of each height, L from 250 to 500: in the
        // mean 20 * 375 + 0.02 * 437500 / 3, times 200. The piece at the start is the first, though the plane leans more
        // than it stands.
        (
            "a wedge, then across and steep",
            None,
            vec![
                json!({"point": [0, 20, 0], "normal": [-0.04, 1, 0]}),
                json!({"point": [250, 0, 0], "normal": [1, 0, -1.25]}),
            ],
            vec![
                [500.0, 40.0, 200.0, 6.25e6 / 3.0],
                [750.0, 60.0, 200.0, 8e6 - 6.25e6 / 3.0],
            ],
        ),
        // y = 50 + 0.1 x runs out at 500 and takes 500 * 50 / 2 * 200 of 20e6. Up to 250 it leaves 75 of the width at
        // most and 62.5 in the mean; the rest has a corner of the whole section.
        (
            "a wedge, then across",
            None,
            vec![
                json!({"point": [0, 50, 0], "normal": [-0.1, 1, 0]}),
                json!({"point": [250, 0, 0], "normal": [1, 0, 0]}),
            ],
            vec![
                [250.0, 75.0, 200.0, 3.125e6],
                [750.0, 100.0, 200.0, 17.5e6 - 3.125e6],
            ],
        ),
        // y = 20 + 0.04 x leaves 40 of the width in the mean, 8e6. Above y = 30 that is a wedge that begins at 250 and
        // is 30 wide at the end: 750 * 30 / 2 * 200.
        (
            "a wedge, then parallel",
            None,
            vec![
                json!({"point": [0, 20, 0], "normal": [-0.04, 1, 0]}),
                json!({"point": [0, 30, 0], "normal": [0, 1, 0]}),
            ],
            vec![[1000.0, 30.0, 200.0, 5.75e6], [750.0, 30.0, 200.0, 2.25e6]],
        ),
        // Below y + z = 100 lies a triangle of 100 x 100, above z = 60 of it one of 40 x 40.
        (
            "askew, then parallel",
            None,
            vec![
                json!({"point": [0, 100, 0], "normal": [0, 1, 1]}),
                json!({"point": [0, 0, 60], "normal": [0, 0, 1]}),
            ],
            vec![[1000.0, 100.0, 60.0, 4.2e6], [1000.0, 40.0, 40.0, 0.8e6]],
        ),
        // y + z = 70 takes from the near prong a triangle of 10 x 10, from the far one 20 x 20 / 2 and 30 x 20, both 40
        // long. The outline has 2400 + 1600 + 3200.
        (
            "a bevel on prongs of two lengths",
            Some(&fork),
            vec![json!({"point": [0, 70, 0], "normal": [0, 1, 1]})],
            vec![
                [120.0, 70.0, 20.0, 144_000.0 - 34_000.0],
                [40.0, 50.0, 20.0, 32_000.0],
                [40.0, 10.0, 10.0, 2000.0],
            ],
        ),
    ];
    for (name, panel, planes, by_hand) in cases {
        let mut session = real();
        let id = if let Some(panel) = panel {
            let made_of = run(&mut session, "panel.outline", panel.clone());
            made(&made_of, "element")
        } else {
            beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 200.0)
        };
        let mut pieces = Vec::new();
        for plane in planes {
            pieces = cut(&mut session, id, plane).1;
        }
        assert_eq!(pieces.len(), by_hand.len(), "{name}");
        for (piece, by_hand) in pieces.into_iter().zip(by_hand) {
            assert_measures(&mut session, piece, by_hand, name);
        }
    }
}

/// A prong of 2 mm is cut off 0.1 below its end. That is no part, and it is told.
#[test]
fn a_rest_too_small_for_a_part_is_told() {
    let mut session = real();
    let panel = json!({
        "points": [[0, 0, 0], [100, 0, 0], [100, 100, 0], [98, 100, 0], [98, 40, 0], [40, 40, 0], [40, 100, 0], [0, 100, 0]],
        "thickness": 30,
    });
    let id = made(&run(&mut session, "panel.outline", panel), "element");
    let plane = json!({"point": [0, 99.9, 0], "normal": [0, 1, 0]});
    let (outcome, pieces) = cut(&mut session, id, plane);
    assert_eq!(pieces.len(), 2);
    let told = |note: &frato_command::Message| note.de.contains("2 x 0,1 x 30 mm");
    assert!(outcome.notes.iter().any(told), "{:?}", outcome.notes);
}

/// The timber with a tenon of 40 x 80 across its whole height, in the middle of its width, into a post at its start; with
/// a bore of 20 right across at 2000 and a notch of 100 x 30 out of its top at 3000; and the post.
fn joined(session: &mut Session) -> (u64, u64) {
    let id = timber(session);
    let post = beam(session, [0.0, -500.0, 0.0], [0.0, 500.0, 0.0], 120.0, 200.0);
    run(session, "joint.tenon", json!({"guest": id, "host": post}));
    run(
        session,
        "joint.drill",
        json!({"elements": [id], "start": [2000, 0, 100], "direction": [0, 1, 0], "diameter": 20}),
    );
    recess(
        session,
        id,
        json!({"side": "top", "end": "start", "at": 3000, "length": 100, "depth": 30}),
    );
    (id, post)
}

/// A notch without play in `host` where `guest` lies.
fn notch(session: &mut Session, host: u64, guest: u64) {
    let notch = json!({"hosts": [host], "guests": [guest], "clearance": 0});
    run(session, "joint.notch", notch);
}

fn switch_off(session: &mut Session, joint: u64) {
    let off = json!({"joint": joint, "enabled": false});
    run(session, "joint.edit", off);
}

/// The numbers of the joints of a kind and what they are on.
fn joints_of(session: &Session, kind: &str) -> Vec<(u64, Vec<u64>)> {
    let joints = session.joints().into_iter();
    let own = joints.filter(|joint| joint.edit_command == kind);
    own.map(|joint| (joint.id, joint.elements)).collect()
}

#[test]
fn what_a_timber_has_goes_with_the_pieces_it_sits_on() {
    let bore = 100.0 * PI;
    // The tenon is 140 high and 80 long, from 30 to 70 of the width. The notch takes 3000, the bore 314 of every mm of it.
    // The mortise takes all of the tenon, 448000, from the 120 x 200 x 1000 of the post, from x = 0 to -80.
    let part =
        |width: f64, tenon: f64| width * 800_000.0 + tenon * 140.0 * 80.0 - width * (bore + 3000.0);
    // (which one is cut, the plane, the pieces by hand, how many there are of tenon, bore and notch joints)
    let cases = [
        // Neither half has the tenon in its middle: both keep their share as cuts of their own, 3 each around it,
        // and the post keeps its mortise.
        (
            true,
            ([0.0, 40.0, 0.0], [0.0, 1.0, 0.0]),
            [
                [4080.0, 40.0, 200.0, part(40.0, 10.0)],
                [4080.0, 60.0, 200.0, part(60.0, 30.0)],
            ],
            [0, 1, 2 + 3 + 3 + 1],
        ),
        // The mortise ends 20 before this plane, and it is still that of the tenon.
        (
            false,
            ([-100.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            [
                [1000.0, 100.0, 200.0, 20e6 - 448_000.0],
                [1000.0, 20.0, 200.0, 4e6],
            ],
            [1, 1, 1],
        ),
        // It goes on for 30 in the second piece, which has that as a notch.
        (
            false,
            ([-50.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            [
                [1000.0, 50.0, 200.0, 10e6 - 280_000.0],
                [1000.0, 70.0, 200.0, 14e6 - 168_000.0],
            ],
            [1, 1, 2],
        ),
    ];
    for (is_guest, (point, normal), by_hand, joints) in cases {
        let mut session = real();
        let (id, post) = joined(&mut session);
        let before = drawing(&mut session);
        assert_volume(&mut session, id, part(100.0, 40.0));
        let (own, other) = if is_guest { (id, post) } else { (post, id) };
        let had = volume(&mut session, other);
        let plane = json!({"point": point, "normal": normal});
        let (outcome, pieces) = cut(&mut session, own, plane);
        let what = format!("{point:?} {:?}", outcome.notes);
        for (piece, by_hand) in pieces.into_iter().zip(by_hand) {
            assert_measures(&mut session, piece, by_hand, &what);
        }
        assert_volume(&mut session, other, had);
        assert!(session.joints().iter().all(|joint| joint.issue.is_none()));
        let kinds = ["joint.tenon", "joint.drill", "joint.recess"];
        let found = kinds.map(|kind| joints_of(&session, kind).len());
        assert_eq!(found, joints, "{what}");
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(drawing(&mut session), before);
    }
}

/// The other timber and the lengths stay as they were: with a tenon that is switched off, and where the timber that was
/// cut is what a notch is made by. A notch by a round one cannot be kept, but here nothing would have to be.
#[test]
fn what_is_not_cut_stays_as_it_is() {
    // The round one of 80 lies 10 out of the top of the other: that is how much of its section makes the notch.
    let segment = 1600.0 * (PI - 0.25_f64.acos()) + 10.0 * 1500.0_f64.sqrt();
    let half = 495.0 * PI * 1600.0;
    // (what is done with it, the plane, the other timber, the pieces, all by hand)
    let cases = [
        (
            "tenon",
            json!({"point": [0, 40, 0], "normal": [0, 1, 0]}),
            120.0 * 200.0 * 1000.0,
            [[4000.0, 40.0, 200.0, 32e6], [4000.0, 60.0, 200.0, 48e6]],
        ),
        // The gap of 10 would leave a ridge of 200 x 10 x 60 in the notch.
        (
            "notch",
            json!({"point": [0, 50, 0], "normal": [0, 1, 0], "gap": 10}),
            200.0 * 300.0 * 100.0 - 200.0 * 100.0 * 60.0,
            [[1000.0, 45.0, 60.0, 2.7e6]; 2],
        ),
        // Across in the middle of the notch it would be one of 10 x 100 x 60.
        (
            "notch",
            json!({"point": [500, 0, 0], "normal": [1, 0, 0], "gap": 10}),
            200.0 * 300.0 * 100.0 - 200.0 * 100.0 * 60.0,
            [[495.0, 100.0, 60.0, 2.97e6]; 2],
        ),
        // The gap from 495 to 505 lies where a recess of 140 x 20 x 95 has taken all of the notch, from 490 to 510.
        (
            "round notch",
            json!({"point": [500, 0, 0], "normal": [1, 0, 0], "gap": 10}),
            200.0 * 300.0 * 100.0 - 140.0 * 20.0 * 95.0 - 180.0 * segment,
            [[495.0, 80.0, 80.0, half]; 2],
        ),
    ];
    for (kind, plane, other_by_hand, by_hand) in cases {
        let mut session = real();
        let (id, other) = if kind == "tenon" {
            let id = timber(&mut session);
            let post = beam(
                &mut session,
                [0.0, -500.0, 0.0],
                [0.0, 500.0, 0.0],
                120.0,
                200.0,
            );
            let tenon = json!({"guest": id, "host": post});
            let tenon = made(&run(&mut session, "joint.tenon", tenon), "joint");
            switch_off(&mut session, tenon);
            (id, post)
        } else {
            let is_round = kind == "round notch";
            let id = if is_round {
                let round = json!({"start": [0, 50, 50], "end": [1000, 50, 50], "diameter": 80});
                made(&run(&mut session, "beam.round", round), "element")
            } else {
                beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 60.0)
            };
            let host = beam(
                &mut session,
                [600.0, -100.0, 0.0],
                [600.0, 200.0, 0.0],
                200.0,
                100.0,
            );
            notch(&mut session, host, id);
            if is_round {
                let over = json!({"side": "top", "at": 100, "length": 140, "depth": 95, "from": 90, "breadth": 20});
                recess(&mut session, host, over);
            }
            (id, host)
        };
        assert_volume(&mut session, other, other_by_hand);
        let (_, pieces) = cut(&mut session, id, plane);
        for (piece, by_hand) in pieces.into_iter().zip(by_hand) {
            assert_measures(&mut session, piece, by_hand, "not cut");
        }
        assert_volume(&mut session, other, other_by_hand);
    }
}

/// Plane cuts made a timber of 2000 smaller before it is cut across. With smaller blanks the tenon at its start would have to be
/// taken apart, the notch that it makes in a third timber would grow, and the lap beside the cut would be at one piece only. So
/// the pieces keep the longer blanks, and all of that stays.
#[test]
fn joints_of_a_timber_cut_across_stay_where_they_are() {
    let mut session = real();
    let id = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 200.0);
    let post = beam(
        &mut session,
        [0.0, -500.0, 0.0],
        [0.0, 500.0, 0.0],
        120.0,
        200.0,
    );
    // From 70 at the start to 110 at the end.
    let slant = json!({"point": [0, 70, 0], "normal": [-0.02, 1, 0]});
    cut(&mut session, id, slant);
    run(
        &mut session,
        "joint.tenon",
        json!({"guest": id, "host": post}),
    );
    let had = [id, post].map(|id| volume(&mut session, id));
    let half = json!({"point": [1000, 0, 0], "normal": [1, 0, 0]});
    let (_, pieces) = cut(&mut session, id, half);
    assert_eq!(joints_of(&session, "joint.tenon").len(), 1);
    // From 1000 to 1500 it is 95 wide in the mean, then 100.
    let far = 500.0 * 95.0 * 200.0 + 500.0 * 100.0 * 200.0;
    assert_measures(&mut session, pieces[1], [1000.0, 100.0, 200.0, far], "far");
    assert_volume(&mut session, id, had[0] - far);
    assert_volume(&mut session, post, had[1]);

    let mut session = real();
    let id = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 200.0);
    let post = beam(
        &mut session,
        [0.0, -50.0, 0.0],
        [0.0, 70.0, 0.0],
        120.0,
        200.0,
    );
    let third = beam(
        &mut session,
        [-160.0, 70.0, 0.0],
        [100.0, 70.0, 0.0],
        60.0,
        40.0,
    );
    let tenon = json!({"guest": id, "host": post});
    run(&mut session, "joint.tenon", tenon);
    notch(&mut session, third, id);
    let slant =
        json!({"elements": [id], "point": [0, 80, 0], "normal": [-0.015, 1, 0], "keep": [0, 0, 0]});
    run(&mut session, "joint.plane_cut", slant);
    assert_volume(&mut session, third, 504_000.0);
    cut(
        &mut session,
        id,
        json!({"point": [500, 0, 0], "normal": [1, 0, 0]}),
    );
    assert_volume(&mut session, third, 504_000.0);

    let mut session = real();
    let id = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 200.0);
    let cross = beam(
        &mut session,
        [1110.0, -500.0, 150.0],
        [1110.0, 500.0, 150.0],
        100.0,
        100.0,
    );
    let lap = json!({"first": id, "second": cross});
    run(&mut session, "joint.half_lap", lap);
    let end =
        json!({"elements": [id], "point": [1800, 0, 0], "normal": [1, 0, 0], "keep": [0, 0, 0]});
    run(&mut session, "joint.plane_cut", end);
    let (outcome, pieces) = cut(
        &mut session,
        id,
        json!({"point": [1000, 0, 0], "normal": [1, 0, 0]}),
    );
    let laps = joints_of(&session, "joint.half_lap");
    assert_eq!(laps.len(), 1);
    let mut at = laps[0].1.clone();
    at.sort_unstable();
    assert_eq!(at, [id, cross, pieces[1]]);
    let longer = format!(
        "#{} is 800 mm long in the lists, but its blank in a BTLx file is 1000 mm",
        pieces[1]
    );
    assert!(
        outcome.notes.iter().any(|note| note.en.ends_with(&longer)),
        "{:?}",
        outcome.notes
    );
    // The timbers share 100 x 100 x 50, each loses half of it: the first piece now, as the lap follows over the cut.
    let had = [id, cross].map(|id| volume(&mut session, id));
    let across = json!({"elements": [cross], "by": [-250, 0, 0]});
    run(&mut session, "modify.move", across);
    assert_volume(&mut session, id, had[0] - 250_000.0);
    assert_volume(&mut session, cross, had[1]);
}

/// A whole truss is cut along by one upright plane, 10 beside its middle. The rafters reach from -40 to 40, and
/// birdsmouth and ridge are the same all through their thickness: the pieces have 50 and 30 of the 80.
#[test]
fn a_truss_is_cut_along_as_a_whole() {
    let mut session = real();
    let truss = build_truss(&mut session);
    let ids = [truss.tie, truss.left, truss.right, truss.post];
    let binder = json!({"name": "Binder", "elements": ids});
    run(&mut session, "assembly.create", binder);
    let had: Vec<f64> = ids.iter().map(|id| volume(&mut session, *id)).collect();
    let before = drawing(&mut session);
    let plane = json!({"elements": ids, "point": [0, 10, 0], "normal": [0, 1, 0]});
    let outcome = run(&mut session, "modify.split", plane);
    let pieces: Vec<[u64; 2]> = serde_json::from_value(outcome.value["pieces"].clone()).unwrap();
    for (halves, had) in pieces.iter().zip(&had) {
        let now: f64 = halves.iter().map(|id| volume(&mut session, *id)).sum();
        assert!((now - had).abs() < 1.0, "{halves:?}: {had} -> {now}");
    }
    assert_volume(&mut session, pieces[1][0], had[1] * 50.0 / 80.0);
    assert_volume(&mut session, pieces[2][0], had[2] * 30.0 / 80.0);
    assert!(session.joints().iter().all(|joint| joint.issue.is_none()));
    let mut members = pieces.concat();
    members.sort_unstable();
    assert_eq!(session.assemblies()[0].elements, members);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(drawing(&mut session), before);
}

#[test]
fn what_cannot_be_cut_says_why_and_what_helps() {
    let mut session = real();
    let round = json!({"start": [0, 1000, 0], "end": [2000, 1000, 0], "diameter": 160});
    let round = made(&run(&mut session, "beam.round", round), "element");
    let notched = timber(&mut session);
    recess(
        &mut session,
        notched,
        json!({"side": "front", "end": "start", "at": 1000, "length": 100, "depth": 60}),
    );
    // Two of them, one above the other, leave nothing of the first 60 between them.
    let twice = beam(
        &mut session,
        [0.0, 5000.0, 0.0],
        [1000.0, 5000.0, 0.0],
        100.0,
        200.0,
    );
    for from in [0, 100] {
        let half = json!({"side": "front", "end": "start", "at": 400, "length": 100, "depth": 60, "from": from, "breadth": 100});
        recess(&mut session, twice, half);
    }
    // 100 long gone of the first 60 of its width, all through its height.
    let passed = beam(
        &mut session,
        [0.0, 3000.0, 0.0],
        [1000.0, 3000.0, 0.0],
        100.0,
        200.0,
    );
    let through = beam(
        &mut session,
        [400.0, 3000.0, 0.0],
        [500.0, 3000.0, 0.0],
        60.0,
        200.0,
    );
    notch(&mut session, passed, through);
    let bored = beam(
        &mut session,
        [0.0, 4000.0, 0.0],
        [1000.0, 4000.0, 0.0],
        100.0,
        200.0,
    );
    let bore = json!({"elements": [bored], "start": [500, 4050, 0], "direction": [0, 0, 1], "diameter": 20});
    run(&mut session, "joint.drill", bore);
    // Two of them meet in the middle of its width: a slot from 400 to 900, and the timber begins at 450.
    let slotted = beam(
        &mut session,
        [0.0, 6000.0, 0.0],
        [1000.0, 6000.0, 0.0],
        100.0,
        200.0,
    );
    for side in ["front", "back"] {
        let half =
            json!({"side": side, "at": 400, "length": 500, "depth": 50, "from": 80, "breadth": 40});
        recess(&mut session, slotted, half);
    }
    let end = json!({"elements": [slotted], "point": [450, 0, 0], "normal": [1, 0, 0], "keep": [900, 6050, 100]});
    run(&mut session, "joint.plane_cut", end);
    let before = drawing(&mut session);
    let cases = [
        (passed, [0.0, 3050.0, 0.0], "zuerst quer"),
        (twice, [0.0, 5050.0, 0.0], "zuerst quer"),
        (
            bored,
            [0.0, 4050.0, 0.0],
            "Verschiebe den Schnitt oder die Bohrung",
        ),
        (round, [0.0, 1080.0, 0.0], "„kappen“"),
        // The notch is 60 deep and would go right through the first 50.
        (notched, [0.0, 50.0, 0.0], "zuerst quer"),
        (notched, [0.0, 100.0, 0.0], "schneidet das Holz nicht"),
        // Across: from 450 to 598 there is only what is over and under the slot.
        (slotted, [600.0, 0.0, 0.0], "Verschiebe den Schnitt, oder"),
    ];
    for (id, point, says) in cases {
        let normal = if id == slotted { [1, 0, 0] } else { [0, 1, 0] };
        let plane = json!({"elements": [id], "point": point, "normal": normal, "gap": 4});
        match run_err(&mut session, "modify.split", plane) {
            CommandError::Refused(why) => assert!(why.de.contains(says), "{}", why.de),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(drawing(&mut session), before);
}

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    /// Between two numbers.
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let share = (self.0 >> 40) as f64 / f64::from(1 << 24);
        low + (high - low) * share
    }

    fn below(&mut self, count: u32) -> u32 {
        (self.between(0.0, f64::from(count)) as u32).min(count - 1)
    }

    /// A point within a timber of this size and the normal of a plane through it.
    fn plane(&mut self, size: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let point = size.map(|size| self.between(1.0, size - 1.0).round());
        let [a, b, c] = [0; 3].map(|_| self.between(-1.0, 1.0));
        let normal = match self.below(5) {
            // Any, along the timber, hardly askew to it, and square to one of the axes.
            0 => [a, b, c],
            1 => [0.0, b, c],
            2 => [a / 40.0, b, 0.0],
            3 => [0.0, 0.0, 1.0],
            _ => [0.0, 1.0, 0.0],
        };
        (point, normal)
    }
}

/// How many planes are tried.
const PLANES: u32 = 12;

/// Whatever the plane: together the pieces have the wood of the whole, all other timbers keep theirs, no joint
/// complains, and one step back gives the same drawing. A refusal changes nothing.
fn any_plane_keeps_the_wood(share: Share) {
    for round in share.of(0..PLANES) {
        let mut dice = Dice(u64::from(round) + 7);
        dice.below(2);
        let mut session = real();
        let is_panel = round % 5 == 3;
        let (id, size) = if is_panel {
            let holed = json!({
                "points": [[0, 0, 0], [2000, 0, 0], [2000, 1000, 0], [900, 600, 0], [0, 1000, 0]],
                "holes": [[[800, 200, 0], [1200, 300, 0], [900, 500, 0]]],
                "thickness": 60,
            });
            let id = made(&run(&mut session, "panel.outline", holed), "element");
            (id, [2000.0, 1000.0, 60.0])
        } else {
            let (id, _) = joined(&mut session);
            // One of 100 x 100 crosses it at 1000, and it has a slanting end.
            let start = [1050.0, -500.0, 150.0];
            let cross = beam(&mut session, start, [1050.0, 500.0, 150.0], 100.0, 100.0);
            let lap = json!({"first": id, "second": cross});
            run(&mut session, "joint.half_lap", lap);
            let end = json!({"element": id, "end": "end", "tilt": 0.3});
            run(&mut session, "joint.end_cut", end);
            (id, [4000.0, 100.0, 200.0])
        };
        let (point, normal) = dice.plane(size);
        let plane = json!({"elements": [id], "point": point, "normal": normal});
        let what = format!("round {round}: {plane}");
        let ids: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        let had: Vec<f64> = ids.iter().map(|id| volume(&mut session, *id)).collect();
        let before = drawing(&mut session);
        match session.execute("modify.split", &plane) {
            Ok(outcome) => {
                let pieces: Vec<u64> =
                    serde_json::from_value(outcome.value["pieces"][0].clone()).unwrap();
                for (other, had) in ids.iter().zip(&had) {
                    let own = if *other == id { &pieces[..] } else { &[*other] };
                    let now: f64 = own.iter().map(|id| volume(&mut session, *id)).sum();
                    // Where only the edge of the bore of 20 is in a piece, it does not have that, and a note says so.
                    // It is less than half of the bore.
                    let mut notes = outcome.notes.iter();
                    let lacks = notes.any(|note| note.de.contains("dort fehlt dieser Schnitt"));
                    let most = if lacks { 50.0 * PI * 100.0 } else { 0.0 };
                    assert!(
                        now - had > -5.0 && now - had < most + 5.0,
                        "{what}: #{other} {had} -> {now}, {:?}",
                        outcome.notes
                    );
                }
                for joint in session.joints() {
                    assert_eq!(joint.issue, None, "{what}: {joint:?}");
                }
                run(&mut session, "edit.undo", json!({}));
            }
            // A deep cut would go right through one of the pieces, the plane touches a corner of the opening, or it
            // takes a loose wedge off beside the lap (round 1: 85 x 36 x 40 of the upper edge).
            Err(CommandError::Refused(why)) => {
                let has_help = [
                    "zuerst quer",
                    "verschiebe sie ein wenig",
                    "Stücke fiele auseinander",
                ];
                let helps = has_help.iter().any(|help| why.de.contains(help));
                assert!(helps, "{what}: {why:?}");
            }
            Err(other) => panic!("{what}: {other:?}"),
        }
        assert_eq!(drawing(&mut session), before, "{what}");
    }
}

shares!(any_plane_keeps_the_wood: planes_a planes_b planes_c planes_d planes_e planes_f);

/// How many planes are tried with one thing at the timber or the panel.
const SINGLES: u32 = 24;
/// How many more go across a timber, every other one after a cut askew along it.
const ACROSS: u32 = 24;

/// What two plane cuts leave of the whole on either side of the gap is what the pieces have together. All others keep
/// their wood, and the blanks are the boxes around what is left.
fn pieces_are_what_plane_cuts_leave(share: Share) {
    for round in share.of(0..SINGLES + ACROSS) {
        let mut dice = Dice(u64::from(round) + 1000);
        dice.below(2);
        let mut session = real();
        let goes_across = round >= SINGLES;
        let is_panel = !goes_across && round % 2 == 1;
        let size = if is_panel {
            [1500.0, 1000.0, 60.0]
        } else {
            [2000.0, 100.0, 200.0]
        };
        let mut id = if is_panel {
            let fork = json!({
                "points": [[0, 0, 0], [1500, 0, 0], [1500, 1000, 0], [900, 1000, 0], [900, 300, 0], [500, 300, 0],
                    [500, 700, 0], [0, 700, 0]],
                "thickness": 60,
            });
            made(&run(&mut session, "panel.outline", fork), "element")
        } else {
            beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 200.0)
        };
        let kind = (round / 2) % 6;
        let has_notch = matches!(kind, 2 | 3);
        if goes_across && round % 2 == 1 {
            let askew = json!({"elements": [id], "point": [1000, dice.between(20.0, 80.0), 100],
                "normal": [dice.between(-0.05, 0.05), 1.0, dice.between(-0.5, 0.5)]});
            let outcome = run(&mut session, "modify.split", askew);
            id = outcome.value["pieces"][0][dice.below(2) as usize]
                .as_u64()
                .unwrap();
        }
        match kind {
            // Only a beam can have a tenon.
            0 | 1 if is_panel => {}
            0 | 1 => {
                let post = beam(
                    &mut session,
                    [0.0, -500.0, 0.0],
                    [0.0, 500.0, 0.0],
                    120.0,
                    200.0,
                );
                let tenon = json!({"guest": id, "host": post});
                let tenon = made(&run(&mut session, "joint.tenon", tenon), "joint");
                if kind == 1 {
                    switch_off(&mut session, tenon);
                }
            }
            2 | 3 => {
                let z = size[2] - 30.0;
                let cross = beam(
                    &mut session,
                    [1200.0, -200.0, z],
                    [1200.0, 1200.0, z],
                    100.0,
                    90.0,
                );
                let (host, guest) = if kind == 2 { (id, cross) } else { (cross, id) };
                notch(&mut session, host, guest);
            }
            4 => {
                let bore = json!({"elements": [id], "start": [1000, 40, 0], "direction": [0, 0, 1], "diameter": 20});
                // The cut before may have taken the wood there.
                if session.execute("joint.drill", &bore).is_err() {
                    continue;
                }
            }
            _ => {
                let (point, normal) = dice.plane(size);
                let first = json!({"elements": [id], "point": point, "normal": normal, "gap": 4});
                let Ok(outcome) = session.execute("modify.split", &first) else {
                    continue;
                };
                let pieces = outcome.value["pieces"][0].as_array().unwrap();
                id = pieces[dice.below(pieces.len() as u32) as usize]
                    .as_u64()
                    .unwrap();
            }
        }
        let (point, normal) = if goes_across {
            // Every other one near the notch or the bore.
            let x =
                [dice.between(100.0, 1900.0), dice.between(900.0, 1300.0)][dice.below(2) as usize];
            let lean = [0.0, dice.between(-0.6, 0.6)][dice.below(2) as usize];
            let point = [x.round(), 50.0, 100.0];
            (point, [1.0, lean, dice.between(-0.6, 0.6) * lean.signum()])
        } else {
            dice.plane(size)
        };
        let gap = [0.0, 4.0, 12.0][dice.below(3) as usize];
        let what =
            format!("round {round}, kind {kind}, panel {is_panel}: {point:?} {normal:?} {gap}");
        let others: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        let others: Vec<u64> = others.into_iter().filter(|other| *other != id).collect();
        let had: Vec<f64> = others.iter().map(|id| volume(&mut session, *id)).collect();
        // By two plane cuts on the whole.
        let length = normal.iter().map(|n| n * n).sum::<f64>().sqrt();
        let mut left = 0.0;
        for side in [-1.0, 1.0] {
            let at = |by: f64| -> Vec<f64> {
                let axes = point.iter().zip(normal);
                axes.map(|(p, n)| p + n / length * side * by).collect()
            };
            let half = json!({"elements": [id], "point": at(gap / 2.0), "normal": normal, "keep": at(gap / 2.0 + 10.0)});
            if session.execute("joint.plane_cut", &half).is_ok() {
                session.wait_idle();
                // Without an issue some wood is left there.
                if session.joints().last().unwrap().issue.is_none() {
                    left += volume(&mut session, id);
                }
                run(&mut session, "edit.undo", json!({}));
            }
        }
        let plane = json!({"elements": [id], "point": point, "normal": normal, "gap": gap});
        let outcome = match session.execute("modify.split", &plane) {
            Ok(outcome) => outcome,
            Err(CommandError::Refused(why)) => {
                let reasons = [
                    "zuerst quer",
                    "nicht auf die Stücke verteilen",
                    "schneidet das Holz nicht",
                ];
                let is_told = reasons.iter().any(|reason| why.de.contains(reason));
                assert!(is_told, "{what}: {why:?}");
                continue;
            }
            Err(other) => panic!("{what}: {other:?}"),
        };
        let pieces: Vec<u64> = serde_json::from_value(outcome.value["pieces"][0].clone()).unwrap();
        let now: f64 = pieces.iter().map(|id| volume(&mut session, *id)).sum();
        let mut notes = outcome.notes.iter();
        let lacks = notes.any(|note| note.de.contains("dort fehlt dieser Schnitt"));
        let most = if lacks { 50.0 * PI * size[2] } else { 0.0 };
        assert!(
            now - left > -5.0 && now - left < most + 5.0,
            "{what}: {left} -> {now}, {:?}",
            outcome.notes
        );
        for (other, had) in others.iter().zip(had) {
            let now = volume(&mut session, *other);
            assert!(
                (now - had).abs() < 5.0,
                "{what}: #{other} {had} -> {now}, {:?}",
                outcome.notes
            );
        }
        for joint in session.joints() {
            assert_eq!(joint.issue, None, "{what}: {joint:?}");
        }
        for piece in pieces {
            let blank = measures(&mut session, piece);
            session.wait_idle();
            let scene = session.scene();
            let item = scene.items.iter().find(|item| item.id == piece).unwrap();
            let around = item.mesh.bounds().unwrap();
            for (axis, (blank, body)) in blank
                .into_iter()
                .zip((around.max - around.min).to_array())
                .enumerate()
            {
                // The blank has to hold the tenon too, which is longer than the drawn timber. A notch may take the edge of a
                // thin piece.
                let is_longer = kind == 0 && !is_panel && axis == 0;
                // Where the axis of a bore lay in what the cut before took, the pieces keep the whole section.
                let is_open = has_notch || kind == 0 || (goes_across && kind == 4);
                let is_right =
                    (blank - body).abs() < 0.01 || (is_open && blank > body) || is_longer;
                assert!(is_right, "{what}: #{piece} axis {axis} {blank} for {body}");
            }
        }
    }
}

shares!(pieces_are_what_plane_cuts_leave: singles_a singles_b singles_c singles_d singles_e singles_f);

/// Finished length and volume of each part, in the order of their numbers.
fn parts(session: &mut Session, outcome: &Outcome) -> Vec<Vec<[f64; 2]>> {
    let pieces: Vec<Vec<u64>> = serde_json::from_value(outcome.value["pieces"].clone()).unwrap();
    let of = |own: Vec<u64>| {
        let each = own.into_iter().map(|id| {
            let volume = volume(session, id);
            let length = session.finished_length(id).unwrap();
            [length.round(), (volume / 1e4).round() * 1e4]
        });
        each.collect()
    };
    pieces.into_iter().map(of).collect()
}

/// The section of 100 x 200 is 0.02 m2, so 1000 mm are 20e6 mm3. A splice makes each of two parts longer by half of its
/// length and takes half of the section over all of it, which leaves the volume as it was.
#[test]
fn a_timber_is_cut_into_several_parts_at_once() {
    let plain =
        |lengths: &[f64]| -> Vec<[f64; 2]> { lengths.iter().map(|mm| [*mm, mm * 2e4]).collect() };
    let stretch = json!([1000, 0, 0]);
    let cases: [(Value, usize, Vec<[f64; 2]>); 13] = [
        (json!({"parts": 4}), 0, plain(&[1000.0; 4])),
        (
            json!({"spacing": 1500}),
            0,
            plain(&[1500.0, 1500.0, 1000.0]),
        ),
        (json!({"spacing": 2000}), 0, plain(&[2000.0; 2])),
        // Half of the gap goes from either part.
        (json!({"parts": 2, "gap": 10}), 0, plain(&[1995.0; 2])),
        // The gaps lie between the parts: 1500 + 5 + 1500 + 5 leave 990, and (4000 - 3 x 8) / 4 is 994.
        (
            json!({"spacing": 1500, "gap": 5}),
            0,
            plain(&[1500.0, 1500.0, 990.0]),
        ),
        (json!({"parts": 4, "gap": 8}), 0, plain(&[994.0; 4])),
        // 1996 + 5 leave 1999: there is no room for another gap.
        (
            json!({"spacing": 1996, "gap": 5}),
            0,
            plain(&[1996.0, 1999.0]),
        ),
        // The cuts at both ends of the stretch take 5 to either side of them: 2000 - 5 - 5 - 10 are two parts of 990.
        (
            json!({"parts": 2, "gap": 10, "from": stretch, "to": [3000, 0, 0], "ends": true}),
            0,
            plain(&[995.0, 990.0, 990.0, 995.0]),
        ),
        (
            json!({"spacing": 700, "gap": 10, "from": stretch, "to": [3000, 0, 0], "ends": true}),
            0,
            // 1005 + 700 + 10 + 700 + 10 leaves 570 up to 2995.
            plain(&[995.0, 700.0, 700.0, 570.0, 995.0]),
        ),
        // The cut at the end begins at 2995. A second part would reach to 2991 and leave less than a gap, or to 2999: the
        // end stays where it was asked for.
        (
            json!({"spacing": 988, "gap": 10, "from": stretch, "to": [3000, 0, 0], "ends": true}),
            0,
            plain(&[995.0, 988.0, 992.0, 995.0]),
        ),
        (
            json!({"spacing": 992, "gap": 10, "from": stretch, "to": [3000, 0, 0], "ends": true}),
            0,
            plain(&[995.0, 992.0, 988.0, 995.0]),
        ),
        (
            json!({"parts": 4, "kind": "half_lap", "length": 400}),
            3,
            vec![[1200.0, 2e7], [1400.0, 2e7], [1400.0, 2e7], [1200.0, 2e7]],
        ),
        // From 1000 to 3000 in halves: a splice at 2000, and plain cuts at the ends of the stretch.
        (
            json!({"parts": 2, "from": stretch, "to": [3000, 0, 0], "ends": true, "kind": "scarf", "length": 300}),
            1,
            vec![[1000.0, 2e7], [1150.0, 2e7], [1150.0, 2e7], [1000.0, 2e7]],
        ),
    ];
    for (given, splices, by_hand) in cases {
        // The same one again: turned, drawn from the other end, and rising.
        let lines = [
            ([0.0; 3], [4000.0, 0.0, 0.0]),
            ([4000.0, 0.0, 0.0], [0.0; 3]),
            ([0.0; 3], [2400.0, 0.0, 3200.0]),
        ];
        for (at, (from, to)) in lines.into_iter().enumerate() {
            if at == 2 && given.get("from").is_some() {
                continue;
            }
            let mut session = real();
            let id = beam(&mut session, from, to, 100.0, 200.0);
            let before = drawing(&mut session);
            let mut params = given.clone();
            params["elements"] = json!([id]);
            let outcome = run(&mut session, "modify.cut_up", params);
            let mut found = parts(&mut session, &outcome).remove(0);
            let mut wanted = by_hand.clone();
            let sort = |parts: &mut Vec<[f64; 2]>| parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
            sort(&mut found);
            sort(&mut wanted);
            assert_eq!(found, wanted, "{given}, line {at}");
            assert_eq!(session.joints().len(), splices, "{given}, line {at}");
            assert_eq!(outcome.value["joints"].as_array().unwrap().len(), splices);
            // All of it is one step.
            run(&mut session, "edit.undo", json!({}));
            assert_eq!(drawing(&mut session), before, "{given}, line {at}");
        }
    }
}

#[test]
fn cutting_into_parts_names_what_it_leaves_and_refuses_the_rest() {
    // At 400 the first metre splits into 400 + 600. On the longer stretch
    // 800 cuts its second piece, 1200 lies between the timbers. Section 100 x 200.
    for (command, angle, expected) in [
        ("modify.split", 0.0_f64, vec![[400., 8e6], [600., 12e6]]),
        (
            "modify.cut_up",
            23.0,
            vec![[400., 8e6], [400., 8e6], [200., 4e6]],
        ),
    ] {
        let mut session = real();
        let (s, c) = angle.to_radians().sin_cos();
        let at = |x: f64| [x * c, x * s, 0.0];
        let first = beam(&mut session, at(0.), at(1000.), 100., 200.);
        let second = beam(&mut session, at(1500.), at(2500.), 100., 200.);
        let before = drawing(&mut session);
        let params = |offset: f64| {
            let mut given = if command == "modify.split" {
                json!({"point": at(offset + 400.), "normal": at(1.)})
            } else {
                json!({"from": at(offset), "to": at(offset + 1600.), "parts": 4})
            };
            given["elements"] = json!([first, second]);
            given
        };
        let outcome = run(&mut session, command, params(0.));
        assert_eq!(outcome.value["pieces"][0][0], first);
        let found = parts(&mut session, &outcome);
        assert_eq!(found.as_slice(), std::slice::from_ref(&expected));
        if command == "modify.split" {
            // With zero gap the two finished faces meet at x=400 (hundredths of a mm).
            let next = outcome.value["pieces"][0][1].as_u64().unwrap();
            assert_eq!(wood(&mut session, first).1.last().unwrap()[0], 40000);
            assert_eq!(wood(&mut session, next).1.first().unwrap()[0], 40000);
        }
        assert_measures(&mut session, second, [1000., 100., 200., 20e6], command);
        let notes = &outcome.notes;
        assert!(
            notes
                .iter()
                .any(|n| n.en.starts_with(&format!("#{second}")) && n.en.contains("left alone"))
        );
        // The first one ends before 1200, so nothing was missed there.
        assert!(!notes.iter().any(|n| n.en.contains("not cut at every")));

        run(&mut session, "edit.undo", json!({}));
        assert_eq!(drawing(&mut session), before);
        let CommandError::Refused(why) = run_err(&mut session, command, params(3000.)) else {
            panic!("expected both timbers to be missed");
        };
        for name in [format!("#{first}"), format!("#{second}")] {
            assert!(why.en.contains(&name) && why.de.contains(&name), "{why:?}");
        }
        assert_eq!(drawing(&mut session), before);
        // Refusal must not have cleared redo.
        run(&mut session, "edit.redo", json!({}));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cuts.frato");
        run(&mut session, "file.save", json!({"path": path}));
        let mut opened = real();
        run(&mut opened, "file.open", json!({"path": path}));
        assert_eq!(parts(&mut opened, &outcome), [expected]);
    }

    // Three parts of 390 and two gaps of 10 make 1190; the cuts take 390 to 400 and 790 to 800. The timber
    // sawn off at 393 loses 7 more at its start, and no steel beam is cut: that is said once, not for each cut.
    let mut session = real();
    let across = |y: f64| [[0., y, 0.], [1190., y, 0.]];
    let [start, end] = across(0.);
    let steel = json!({"start": start, "end": end, "profile": "IPE 200"});
    let steel = made(&run(&mut session, "beam.steel", steel), "element");
    let late = beam(&mut session, [0., 500., 0.], [693., 500., 0.], 100., 200.);
    let cut = json!({"elements": [late], "point": [393, 0, 0], "normal": [1, 0, 0], "keep": [600, 500, 0]});
    run(&mut session, "joint.plane_cut", cut);
    let [start, end] = across(1000.);
    let whole = beam(&mut session, start, end, 100., 200.);
    let params = json!({"elements": [steel, late, whole], "from": [0, 0, 0], "to": [1190, 0, 0],
        "spacing": 390, "gap": 10});
    let outcome = run(&mut session, "modify.cut_up", params);
    assert_eq!(outcome.value["pieces"][0], json!([late]));
    assert_eq!(outcome.value["pieces"][1].as_array().unwrap().len(), 3);
    assert_measures(
        &mut session,
        late,
        [293., 100., 200., 5.86e6],
        "one end lost",
    );
    let left = |id: u64| {
        let mut notes = outcome.notes.iter();
        notes.find(|n| n.en.starts_with(&format!("#{id} was left alone")))
    };
    assert!(left(late).is_none(), "{:?}", outcome.notes);
    assert!(!left(steel).unwrap().en.contains("more like it"));

    let mut session = real();
    let id = timber(&mut session);
    let far = beam(
        &mut session,
        [0.0, 900.0, 0.0],
        [900.0, 900.0, 0.0],
        100.0,
        200.0,
    );
    let post = beam(
        &mut session,
        [2000.0, 500.0, 0.0],
        [2000.0, 500.0, 2000.0],
        100.0,
        100.0,
    );
    let before = drawing(&mut session);
    let cases = [
        (json!({"parts": 1}), "at least 2"),
        (json!({}), "either `parts` or `spacing`"),
        (
            json!({"parts": 2, "spacing": 900}),
            "either `parts` or `spacing`",
        ),
        (json!({"spacing": 1}), "more than 200 parts"),
        (json!({"spacing": 5000}), "it is only 4000 mm long"),
        (
            json!({"spacing": 3997, "gap": 5}),
            "only 3 mm would be left, no more than the gap of 5 mm",
        ),
        (
            json!({"parts": 4, "gap": 1400}),
            "leave nothing of the parts",
        ),
        (json!({"parts": 2, "kind": "scarf", "gap": 3}), "no gap"),
        (json!({"parts": 2, "length": 300}), "belongs to a splice"),
        (
            json!({"parts": 2, "ends": true}),
            "from one point to another",
        ),
        (json!({"parts": 2, "from": [0, 0, 0]}), "both points"),
        (
            json!({"parts": 2, "from": [0, 0, 0], "to": [0, 0, 0]}),
            "no length",
        ),
        // The parts are 400 long, half of the splice would be 500.
        (
            json!({"parts": 10, "kind": "half_lap", "length": 1000}),
            "a part is only 400 mm long",
        ),
        // Two parts of 1990, and 20 are left.
        (
            json!({"spacing": 1990, "kind": "half_lap", "length": 300}),
            "a part is only 20 mm long",
        ),
        // The stretch goes across the timber.
        (
            json!({"parts": 2, "kind": "scarf", "from": [2000, 0, 0], "to": [2000, 0, 200]}),
            "along the stretch",
        ),
    ];
    for (given, why) in cases {
        let mut params = given;
        params["elements"] = json!([id]);
        let error = run_err(&mut session, "modify.cut_up", params.clone());
        assert!(error.to_string().contains(why), "{params}: {error}");
        assert_eq!(drawing(&mut session), before, "{params}");
    }

    // The short one ends before the only division, the post stands across it.
    let given = json!({"elements": [id, far, post], "parts": 2, "kind": "scarf", "length": 300,
        "from": [0, 0, 0], "to": [4000, 0, 0]});
    let outcome = run(&mut session, "modify.cut_up", given);
    assert_eq!(parts(&mut session, &outcome), [vec![[2150.0, 4e7]; 2]]);
    let left = outcome
        .notes
        .iter()
        .filter(|note| note.en.contains("left alone"));
    assert_eq!(left.count(), 2, "{:?}", outcome.notes);
}

/// A timber of 4000 and a stretch on it. A cut or a part that falls away is told.
#[test]
fn a_division_that_falls_away_is_told() {
    let cases = [
        // 1496 + 5 + 1496 leave 3 of the 3000 up to the end of the timber.
        (
            json!({"spacing": 1496, "gap": 5, "to": [4000, 0, 0]}),
            2,
            Some("only 3 mm would be left"),
        ),
        // 1005 + 988 + 10 + 988 leave 4 up to 2995, where the cut at the end begins.
        (
            json!({"spacing": 988, "gap": 10, "ends": true, "to": [3000, 0, 0]}),
            4,
            Some("only 4 mm would be left"),
        ),
        // 1005 + 992 + 10 leave 988 up to there.
        (
            json!({"spacing": 992, "gap": 10, "ends": true, "to": [3000, 0, 0]}),
            4,
            None,
        ),
        // The timber goes on behind that stretch, so the cut is made.
        (
            json!({"spacing": 996, "gap": 5, "to": [3000, 0, 0]}),
            3,
            None,
        ),
        (
            json!({"spacing": 2500, "ends": true, "to": [3000, 0, 0]}),
            3,
            Some("between the cuts at both ends there are only 2000 mm"),
        ),
        (
            json!({"spacing": 2000, "ends": true, "to": [3000, 0, 0]}),
            3,
            None,
        ),
    ];
    for (mut given, count, why) in cases {
        let mut session = real();
        given["elements"] = json!([timber(&mut session)]);
        given["from"] = json!([1000, 0, 0]);
        let outcome = run(&mut session, "modify.cut_up", given.clone());
        assert_eq!(parts(&mut session, &outcome)[0].len(), count, "{given}");
        let notes: Vec<&str> = outcome.notes.iter().map(|note| note.en.as_str()).collect();
        let told = notes
            .iter()
            .any(|note| why.is_some_and(|why| note.contains(why)));
        assert_eq!(told, why.is_some(), "{given}: {notes:?}");
        assert!(why.is_some() || notes.is_empty(), "{given}: {notes:?}");
    }
}

/// The first cut goes through the middle of a post that is let into the timber, the others lie beyond it. Where its notch
/// is gets said once, and as it is in the end.
#[test]
fn a_joint_at_a_division_is_placed_once() {
    let mut session = real();
    let id = timber(&mut session);
    let post = beam(
        &mut session,
        [950.0, 0.0, 150.0],
        [950.0, 0.0, 2000.0],
        100.0,
        100.0,
    );
    let notch = json!({"hosts": [id], "guests": [post]});
    run(&mut session, "joint.notch", notch);
    let given = json!({"elements": [id], "parts": 4});
    let notes = run(&mut session, "modify.cut_up", given).notes;
    let of_joint = notes.iter().filter(|note| note.en.starts_with("Joint #1"));
    let told: Vec<&str> = of_joint.map(|note| note.en.as_str()).collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("belongs to both pieces"), "{told:?}");
}

/// Whether an element belongs to a wall, a floor or a roof.
fn is_part(session: &Session, id: u64) -> bool {
    let all = session.constructions();
    all.iter().any(|own| own.elements.contains(&id))
}

fn length_of(session: &Session, id: u64) -> f64 {
    let all = session.elements();
    all.iter().find(|own| own.id == id).unwrap().length
}

fn first_called(session: &Session, name: &str) -> u64 {
    let mut all = session.elements().into_iter();
    let found = all.find(|own| own.name == name && is_part(session, own.id));
    found.unwrap_or_else(|| panic!("no {name}")).id
}

/// Saws a timber across, square to its length and `at` from its start; the piece behind the kerf.
fn saw_off(session: &mut Session, id: u64, at: f64, gap: f64) -> u64 {
    let place = session.place(id).unwrap();
    let point: Vec<f64> = (0..3)
        .map(|i| place.start[i] + place.axis[i] * (at + gap / 2.0))
        .collect();
    let plane = json!({"point": point, "normal": place.axis, "gap": gap});
    cut(session, id, plane).1[1]
}

/// A gable roof of 8080 x 7200 with a pitch of 3 in 4. Its purlins are 8080 + 2 x 400 long.
fn gable(session: &mut Session) {
    let outline = [[0, 0, 0], [8080, 0, 0], [8080, 7200, 0], [0, 7200, 0]];
    let given = json!({"outline": outline, "height": 1000, "pitch": 0.75_f64.atan(), "shape": "gable",
        "overhang": 400, "verge": 400, "spacing": 800, "language": "en"});
    run(session, "roof.create", given);
}

/// The first 0.3 of a timber is sawn off with a kerf of 4 and deleted. What is left is the timber of the wall, floor
/// or roof from then on, 0.7 of the length less 4. That holds undone and done again, from a file, turned and when the
/// construction gets other values. It is as a timber cut to length by hand: it keeps this length, but one on a slope
/// follows at the far end, so the same is missing from its new length.
#[test]
fn what_is_left_of_a_sawn_part_takes_its_place() {
    let wall = || {
        (
            "wall.create",
            json!({"start": [0, 0, 0], "end": [6000, 0, 0], "build_up": "frame", "language": "en"}),
        )
    };
    let floor = json!({"outline": [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]], "height": 2500,
        "along": [0, 1, 0], "spacing": 500, "above": "none", "language": "en"});
    let stairs =
        json!({"floor": 1, "kind": "stairs", "at": [2500, 2000, 0], "width": 1000, "length": 2000});
    let floor = || {
        vec![
            ("floor.create", floor.clone()),
            ("floor.opening", stairs.clone()),
        ]
    };
    let roof = |more: Value| vec![("", Value::Null), ("roof.frame", more)];
    let ties = json!({"roof": 1, "collar_ties": true, "collar_height": 2620});
    let battens = json!({"roof": 1, "above": "counterbattens 40", "counter_width": 60});
    let braces =
        json!({"points": [[0, 0, 0], [4000, 0, 0]], "height": 2500, "pins": 0, "language": "en"});
    let higher = || ("wall.edit", json!({"wall": 1, "height": 2700}));
    let denser = || ("floor.frame", json!({"floor": 1, "spacing": 600}));
    let wider = || ("roof.edit", json!({"roof": 1, "verge": 500}));
    let steeper = || ("roof.edit", json!({"roof": 1, "pitch": 0.8}));
    let middle = || roof(json!({"roof": 1, "middle_purlins": "60%"}));
    type Step = (&'static str, Value);
    let cases: [(&str, Vec<Step>, Step, bool); 11] = [
        ("Stud", vec![wall()], higher(), false),
        ("Bottom plate", vec![wall()], higher(), false),
        ("Top plate", vec![wall()], higher(), false),
        ("Joist", floor(), denser(), false),
        ("Trimmer", floor(), denser(), false),
        ("Rafter", middle(), steeper(), true),
        ("Middle purlin", middle(), wider(), false),
        ("Ridge purlin", middle(), wider(), false),
        ("Collar tie", roof(ties), wider(), false),
        (
            "Counter battens",
            vec![("", Value::Null), ("roof.layers", battens)],
            steeper(),
            true,
        ),
        (
            "Brace",
            vec![("timberwall.create", braces)],
            ("timberwall.edit", json!({"timberwall": 1, "name": "Barn"})),
            false,
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    for (name, build, (command, values), is_sloping) in cases {
        let make = |session: &mut Session| {
            for (command, values) in &build {
                if command.is_empty() {
                    gable(session);
                } else {
                    run(session, command, values.clone());
                }
            }
        };
        let mut session = real();
        make(&mut session);
        let whole = first_called(&session, name);
        let length = length_of(&session, whole);
        let rest = saw_off(&mut session, whole, 0.3 * length, 4.0);
        assert!(!is_part(&session, rest), "{name}");
        run(&mut session, "edit.delete", json!({"elements": [whole]}));
        let holds = |session: &Session, length: f64, step: &str| {
            assert!(is_part(session, rest), "{name}, {step}");
            let found = length_of(session, rest);
            assert!(
                (found - length).abs() < 1e-3,
                "{name}, {step}: {found}, by hand {length}"
            );
        };
        let left = 0.7 * length - 4.0;
        holds(&session, left, "deleted");
        run(&mut session, "edit.undo", json!({}));
        assert!(
            is_part(&session, whole) && !is_part(&session, rest),
            "{name}"
        );
        run(&mut session, "edit.redo", json!({}));
        holds(&session, left, "again");
        let path = dir.path().join("rest.frato");
        run(&mut session, "file.save", json!({"path": path}));
        let mut session = real();
        run(&mut session, "file.open", json!({"path": path}));
        let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": 23_f64.to_radians()});
        run(&mut session, "modify.rotate", turn);
        holds(&session, left, "opened and turned");
        run(&mut session, command, values.clone());
        // What the recipe makes of the whole timber now.
        let new = if is_sloping {
            let mut other = real();
            make(&mut other);
            run(&mut other, command, values);
            length_of(&other, whole)
        } else {
            length
        };
        holds(&session, new - 0.3 * length - 4.0, "changed");
    }
}

/// The ridge purlin of 8880, from x = -400. Only what came from sawing it and goes on where the deleted piece ends gets
/// its place in the roof; the last column is who has it in the end.
#[test]
fn only_the_next_piece_of_the_same_timber_takes_its_place() {
    fn delete(session: &mut Session, ids: &[u64]) {
        run(session, "edit.delete", json!({"elements": ids}));
    }
    type Play = fn(&mut Session, u64) -> (u64, bool);
    let cases: [(&str, Play); 8] = [
        (
            "drawn in the same line with the same name",
            |session, whole| {
                let own = session.elements();
                let own = own.iter().find(|own| own.id == whole).unwrap();
                let (width, height, group) = (own.width, own.height, own.group.clone());
                let start = session.place(whole).unwrap().start;
                let shorter = json!({"elements": [whole], "end": "end", "by": -880});
                run(session, "modify.length", shorter);
                let at = |x: f64| [x, start[1], start[2]];
                let given = json!({"start": at(7600.0), "end": at(8480.0), "width": width, "height": height,
                "name": "Ridge purlin"});
                let beam = made(&run(session, "beam.create", given), "element");
                let group = json!({"elements": [beam], "group": group});
                run(session, "edit.attributes", group);
                delete(session, &[whole]);
                (beam, false)
            },
        ),
        ("two pieces deleted at once", |session, whole| {
            let last = saw_off(session, whole, 6000.0, 4.0);
            let second = saw_off(session, whole, 2000.0, 4.0);
            delete(session, &[second, whole]);
            (last, true)
        }),
        ("one after the other", |session, whole| {
            let last = saw_off(session, whole, 6000.0, 4.0);
            let second = saw_off(session, whole, 2000.0, 4.0);
            delete(session, &[whole]);
            assert!(is_part(session, second) && !is_part(session, last));
            delete(session, &[second]);
            (last, true)
        }),
        (
            "the piece that took its place sawn again",
            |session, whole| {
                let second = saw_off(session, whole, 2000.0, 0.0);
                delete(session, &[whole]);
                let last = saw_off(session, second, 2000.0, 0.0);
                assert!(!is_part(session, last));
                delete(session, &[second]);
                (last, true)
            },
        ),
        ("the piece between them is gone", |session, whole| {
            let second = saw_off(session, whole, 2000.0, 0.0);
            let last = saw_off(session, second, 2000.0, 0.0);
            delete(session, &[second]);
            delete(session, &[whole]);
            (last, false)
        }),
        ("moved aside by hand", |session, whole| {
            let second = saw_off(session, whole, 2000.0, 0.0);
            run(
                session,
                "modify.move",
                json!({"elements": [second], "by": [0, 30, 0]}),
            );
            delete(session, &[whole]);
            (second, false)
        }),
        ("all of the roof deleted but this", |session, whole| {
            let second = saw_off(session, whole, 2000.0, 0.0);
            let roof = session.constructions().remove(0).elements;
            delete(session, &roof);
            assert!(session.constructions().is_empty());
            (second, false)
        }),
        // A file does not say what was sawn.
        ("sawn, saved and opened", |session, whole| {
            let second = saw_off(session, whole, 2000.0, 0.0);
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("sawn.frato");
            run(session, "file.save", json!({"path": path}));
            *session = real();
            run(session, "file.open", json!({"path": path}));
            delete(session, &[whole]);
            (second, false)
        }),
    ];
    for (what, play) in cases {
        let mut session = real();
        gable(&mut session);
        let whole = first_called(&session, "Ridge purlin");
        assert!((length_of(&session, whole) - 8880.0).abs() < 1e-6);
        let (id, takes) = play(&mut session, whole);
        assert_eq!(is_part(&session, id), takes, "{what}");
    }
}
