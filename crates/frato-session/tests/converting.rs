//! Parts that become another kind of part, on the real kernel: the wood stays where it is.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost};
use frato_geom::{DVec3, Frame};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn convert(session: &mut Session, id: u64, to: &str) -> Vec<String> {
    let done = run(
        session,
        "modify.convert",
        json!({"elements": [id], "to": to}),
    );
    done.notes.into_iter().map(|note| note.en).collect()
}

fn frame(session: &mut Session, id: u64) -> Frame {
    session.wait_idle();
    let scene = session.scene();
    scene.items.iter().find(|item| item.id == id).unwrap().frame
}

/// Length, width and height; of a panel the last is its thickness.
fn measures(session: &Session, id: u64) -> [f64; 3] {
    let elements = session.elements();
    let element = elements.iter().find(|e| e.id == id).unwrap();
    [element.length, element.width, element.height].map(|value| (value * 1e6).round() / 1e6)
}

fn assert_same_wood(was: &(f64, BTreeSet<[i64; 3]>), is: &(f64, BTreeSet<[i64; 3]>), what: &str) {
    assert!((was.0 - is.0).abs() < 1.0, "{what}: {} {}", was.0, is.0);
    let near = |a: &[i64; 3], b: &[i64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1);
    let all = |some: &BTreeSet<[i64; 3]>, of: &BTreeSet<[i64; 3]>| {
        some.iter().all(|a| of.iter().any(|b| near(a, b)))
    };
    assert!(all(&was.1, &is.1) && all(&is.1, &was.1), "{what}");
}

#[test]
fn a_timber_becomes_a_panel_of_the_same_wood_and_a_timber_again() {
    // The end, width and height, and what the panel measures.
    let cases = [
        // On edge, flat, sloping, and a post.
        ([3000.0, 0.0, 0.0], 60.0, 200.0, [3000.0, 200.0, 60.0]),
        ([3000.0, 0.0, 0.0], 200.0, 24.0, [3000.0, 200.0, 24.0]),
        ([2400.0, 0.0, 1800.0], 80.0, 180.0, [3000.0, 180.0, 80.0]),
        ([0.0, 0.0, 3000.0], 120.0, 200.0, [3000.0, 200.0, 120.0]),
    ];
    for (end, width, height, panel) in cases {
        let what = format!("{end:?} {width}x{height}");
        let mut session = real();
        let id = beam(&mut session, [0.0; 3], end, width, height);
        let drawn = frame(&mut session, id);
        let world = |x: f64, y: f64, z: f64| {
            let point = drawn.point_to_world(DVec3::new(x, y, z));
            json!(point.to_array())
        };
        let along = |x: f64, y: f64, z: f64| {
            let vector = drawn.vector_to_world(DVec3::new(x, y, z));
            json!(vector.to_array())
        };
        // A slanting cut near the end, a notch in the top and a slanting bore.
        let cut = json!({"elements": [id], "point": world(2800.0, 0.0, 0.0),
            "normal": along(1.0, 0.3, 0.2), "keep": world(100.0, 0.0, 0.0)});
        run(&mut session, "joint.plane_cut", cut);
        recess(
            &mut session,
            id,
            json!({"side": "top", "at": 700, "length": 90, "depth": 10}),
        );
        let bore = json!({"elements": [id], "start": world(1500.0, width / 2.0, height),
            "direction": along(0.2, 0.1, -1.0), "diameter": 16});
        run(&mut session, "joint.drill", bore);
        let was = wood(&mut session, id);

        assert_eq!(convert(&mut session, id, "panel"), Vec::<String>::new());
        assert_eq!(measures(&session, id), panel, "{what}");
        assert_same_wood(&was, &wood(&mut session, id), &what);

        assert_eq!(convert(&mut session, id, "beam"), Vec::<String>::new());
        assert_eq!(
            measures(&session, id),
            [3000.0, width, height],
            "{what} again"
        );
        assert_same_wood(&was, &wood(&mut session, id), &what);
        let again = frame(&mut session, id);
        assert!(again.origin().distance(drawn.origin()) < 1e-6, "{what}");
        assert!(again.x().distance(drawn.x()) < 1e-9, "{what}");
    }
}

#[test]
fn a_timber_runs_along_the_longer_side_of_its_panel() {
    let (s, c) = (PI / 6.0).sin_cos();
    let turned = |x: f64, y: f64| [x * c - y * s, x * s + y * c, 500.0];
    // The outline, the thickness, and the length, width and height of the timber.
    let cases = [
        (
            vec![
                [0.0; 3],
                [1000.0, 0.0, 0.0],
                [1000.0, 3000.0, 0.0],
                [0.0, 3000.0, 0.0],
            ],
            24.0,
            [3000.0, 1000.0, 24.0],
        ),
        // Standing: the height is what rises.
        (
            vec![
                [0.0; 3],
                [2500.0, 0.0, 0.0],
                [2500.0, 0.0, 240.0],
                [0.0, 0.0, 240.0],
            ],
            40.0,
            [2500.0, 40.0, 240.0],
        ),
        // Turned, and with a corner amid the long sides, so that the short edges are the longest ones.
        (
            vec![
                turned(0.0, 0.0),
                turned(300.0, 0.0),
                turned(600.0, 0.0),
                turned(600.0, 500.0),
                turned(300.0, 500.0),
                turned(0.0, 500.0),
            ],
            30.0,
            [600.0, 500.0, 30.0],
        ),
    ];
    for (points, thickness, timber) in cases {
        let mut session = real();
        let drawn = json!({"points": points, "thickness": thickness});
        let id = made(&run(&mut session, "panel.outline", drawn), "element");
        let was = frame(&mut session, id);
        let middle = |at: &Frame, [x, y, z]: [f64; 3]| at.point_to_world(DVec3::new(x, y, z) / 2.0);
        let corners = points.len() as f64;
        let on_it: DVec3 = points.iter().map(|p| DVec3::from(*p)).sum::<DVec3>() / corners;
        let should = on_it + was.z() * thickness / 2.0;
        convert(&mut session, id, "beam");
        assert_eq!(measures(&session, id), timber);
        let is = middle(&frame(&mut session, id), timber);
        assert!(is.distance(should) < 1e-6, "{timber:?}: {is} {should}");
        assert_volume(&mut session, id, timber.iter().product());
    }
}

#[test]
fn joints_that_need_a_timber_go_with_a_note_and_what_cannot_become_one_is_refused() {
    let mut session = real();
    let post = beam(&mut session, [0.0; 3], [0.0, 0.0, 2500.0], 120.0, 120.0);
    let tie = [[-1000.0, 0.0, 2500.0], [1000.0, 0.0, 2500.0]];
    let tie = beam(&mut session, tie[0], tie[1], 120.0, 200.0);
    let tenon = json!({"guest": post, "host": tie});
    let tenon = made(&run(&mut session, "joint.tenon", tenon), "joint");
    let round = json!({"start": [0, 3000, 0], "end": [2000, 3000, 0], "diameter": 40});
    let round = made(&run(&mut session, "beam.round", round), "element");
    let corners = json!([
        [0, 5000, 0],
        [900, 5000, 0],
        [900, 5400, 0],
        [400, 5400, 0],
        [400, 5900, 0],
        [0, 5900, 0]
    ]);
    let angle = json!({"points": corners});
    let angle = made(&run(&mut session, "panel.outline", angle), "element");
    let before = fingerprint(&session);
    for (id, to) in [(round, "panel"), (angle, "beam"), (post, "bore")] {
        let params = json!({"elements": [id], "to": to});
        let error = run_err(&mut session, "modify.convert", params);
        assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
        assert_eq!(fingerprint(&session), before);
    }
    let notes = convert(&mut session, post, "panel");
    assert!(
        !notes.iter().any(|n| n.starts_with("Work by hand is gone")),
        "{notes:?}"
    );
    let gone = format!("Joint #{tenon} went");
    assert!(notes.iter().any(|note| note.contains(&gone)), "{notes:?}");
    assert!(session.joints().is_empty());
    // Without its tenon the post is as long as it was drawn, and the tie has no hole.
    assert_volume(&mut session, post, 120.0 * 120.0 * 2500.0);
    assert_volume(&mut session, tie, 120.0 * 200.0 * 2000.0);
}

#[test]
fn a_round_timber_becomes_a_bore_as_deep_as_it_reached() {
    const WHOLE: f64 = 120.0 * 200.0 * 2000.0;
    // From where to where it stands, whether the timbers have a hole for it already, how many bores
    // it becomes, and how deep they are in the lower and in the upper timber.
    let cases = [
        (-50.0, 450.0, true, 1, [200.0, 200.0]),
        (-50.0, 300.0, false, 1, [200.0, 100.0]),
        (100.0, 450.0, false, 1, [100.0, 200.0]),
        // A dowel between them.
        (120.0, 290.0, false, 2, [80.0, 90.0]),
    ];
    let stand = |session: &mut Session, y: f64, from: f64, to: f64| {
        let round =
            json!({"start": [980, y - 20.0, from], "end": [980, y - 20.0, to], "diameter": 40});
        made(&run(session, "beam.round", round), "element")
    };
    let mut session = real();
    let [lower, upper] =
        [0.0, 200.0].map(|z| beam(&mut session, [0.0, 0.0, z], [2000.0, 0.0, z], 120.0, 200.0));
    for (from, to, has_hole, count, depths) in cases {
        let round = stand(&mut session, 60.0, from, to);
        if has_hole {
            let hole = json!({"hosts": [lower, upper], "guests": [round], "clearance": 2});
            run(&mut session, "joint.notch", hole);
        }
        let done = run(
            &mut session,
            "modify.convert",
            json!({"elements": [round], "to": "bore"}),
        );
        let joints: Vec<Value> = done.value["joints"].as_array().unwrap().clone();
        assert_eq!(joints.len(), count, "{from} to {to}");
        assert_eq!(session.joints().len(), count);
        assert!(session.elements().iter().all(|e| e.id != round));
        for (id, depth) in [lower, upper].into_iter().zip(depths) {
            assert_volume(&mut session, id, WHOLE - PI * 400.0 * depth);
        }
        for joint in joints {
            run(&mut session, "joint.delete", json!({ "joint": joint }));
        }
    }
    // Within one timber, and beside both.
    for (y, from, to) in [(60.0, 50.0, 150.0), (1000.0, 0.0, 400.0)] {
        let round = stand(&mut session, y, from, to);
        let before = fingerprint(&session);
        let params = json!({"elements": [round], "to": "bore"});
        let error = run_err(&mut session, "modify.convert", params);
        assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
        assert_eq!(fingerprint(&session), before);
    }
}
