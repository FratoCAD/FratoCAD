//! Where bores are after changes: worked out from their timbers as they are now, whatever happened in between.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::CommandHost;
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

type Bore = ([f64; 3], [f64; 3], Option<f64>);
/// A command and where the bore begins after it.
type Step = (&'static str, Value, [f64; 3]);

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const ALONG: [f64; 3] = [1.0, 0.0, 0.0];

fn drill(session: &mut Session, elements: &[u64], (start, direction, depth): Bore) -> u64 {
    let mut bore =
        json!({"elements": elements, "start": start, "direction": direction, "diameter": 20});
    if let Some(depth) = depth {
        bore["depth"] = json!(depth);
    }
    made(&run(session, "joint.drill", bore), "joint")
}

/// Where a bore begins, its direction and its depth.
fn place(session: &Session, bore: u64) -> Bore {
    let params = joint_params(session, bore);
    let read = |key: &str| serde_json::from_value(params[key].clone()).unwrap();
    (read("start"), read("direction"), params["depth"].as_f64())
}

fn is_near(a: Bore, b: Bore) -> bool {
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
    near(a.0, b.0) && near(a.1, b.1) && a.2 == b.2
}

fn issue(session: &mut Session, bore: u64) -> Option<String> {
    session.wait_idle();
    let joints = session.joints();
    let bore = joints.iter().find(|joint| joint.id == bore).unwrap();
    bore.issue.as_ref().map(|issue| issue.de.clone())
}

/// A round timber or a square one of this thickness along X, with y and z from 0.
fn timber(session: &mut Session, length: f64, thick: f64, is_round: bool) -> u64 {
    let end = [length, 0.0, 0.0];
    if is_round {
        let round = json!({"start": [0, 0, 0], "end": end, "diameter": thick});
        made(&run(session, "beam.round", round), "element")
    } else {
        beam(session, [0.0; 3], end, thick, thick)
    }
}

/// Runs the commands one after the other, in which "J" is the joint that the last `joint.` command made, and
/// says where the bore begins after each.
fn follow(session: &mut Session, bore: u64, steps: &[Step]) {
    let drilled = place(session, bore);
    let mut joint = 0;
    for (n, (command, params, start)) in steps.iter().enumerate() {
        let text = params.to_string().replace("\"J\"", &joint.to_string());
        let outcome = run(session, command, serde_json::from_str(&text).unwrap());
        if let Some(made) = outcome.value["joint"].as_u64() {
            joint = made;
        }
        let is = place(session, bore);
        let should = (*start, drilled.1, drilled.2);
        assert!(
            is_near(is, should),
            "{n} {command} {params}: {is:?}, not {start:?}"
        );
    }
}

/// Changes that interlock. The wood stays where it is, so a bore only goes square to the side where it begins. The timber
/// is 1000 long; without another word its section changes about the axis.
#[test]
fn a_bore_stays_in_the_wood_and_finds_its_face_again() {
    let length = |by: f64| json!({"elements": [1], "end": "end", "by": by});
    let height = |height: f64| json!({"elements": [1], "height": height});
    let diameter = |diameter: f64| json!({"elements": [1], "diameter": diameter});
    let kept = |measure: &str, value: f64, side: &str| json!({"elements": [1], measure: value, "keep": side});
    let blind = Some(60.0);
    let cases: [(f64, bool, Bore, Vec<Step>); 6] = [
        // 800 from the start, where the timber ends at 700 for a while; the top at 60 + 80.
        (
            120.0,
            false,
            ([800.0, 60.0, 120.0], DOWN, blind),
            vec![
                ("modify.length", length(-300.0), [800.0, 60.0, 120.0]),
                ("modify.section", height(160.0), [800.0, 60.0, 140.0]),
                ("modify.length", length(300.0), [800.0, 60.0, 140.0]),
                ("modify.length", length(-300.0), [800.0, 60.0, 140.0]),
                ("modify.section", height(120.0), [800.0, 60.0, 120.0]),
                ("modify.length", length(300.0), [800.0, 60.0, 120.0]),
            ],
        ),
        // 30 from the right edge, whichever side is kept. The top goes up only if the underside is kept.
        (
            120.0,
            false,
            ([500.0, 30.0, 120.0], DOWN, blind),
            vec![
                (
                    "modify.section",
                    kept("width", 200.0, "right"),
                    [500.0, 30.0, 120.0],
                ),
                (
                    "modify.section",
                    kept("height", 160.0, "bottom"),
                    [500.0, 30.0, 160.0],
                ),
                (
                    "modify.section",
                    kept("width", 120.0, "right"),
                    [500.0, 30.0, 160.0],
                ),
                (
                    "modify.section",
                    kept("width", 200.0, "left"),
                    [500.0, 30.0, 160.0],
                ),
                (
                    "modify.section",
                    kept("height", 120.0, "bottom"),
                    [500.0, 30.0, 120.0],
                ),
                (
                    "modify.section",
                    kept("height", 160.0, "top"),
                    [500.0, 30.0, 120.0],
                ),
            ],
        ),
        // A slanting one goes straight up with the top, not along itself.
        (
            120.0,
            false,
            ([500.0, 60.0, 120.0], [0.6, 0.0, -0.8], blind),
            vec![
                (
                    "modify.section",
                    kept("height", 160.0, "bottom"),
                    [500.0, 60.0, 160.0],
                ),
                (
                    "modify.section",
                    kept("height", 120.0, "bottom"),
                    [500.0, 60.0, 120.0],
                ),
            ],
        ),
        // One that begins at an end goes with it, and stays where it is across.
        (
            120.0,
            false,
            ([1000.0, 30.0, 40.0], [-0.8, 0.6, 0.0], blind),
            vec![
                ("modify.length", length(-300.0), [700.0, 30.0, 40.0]),
                (
                    "modify.section",
                    kept("width", 200.0, "left"),
                    [700.0, 30.0, 40.0],
                ),
                (
                    "modify.section",
                    kept("height", 160.0, "bottom"),
                    [700.0, 30.0, 40.0],
                ),
                ("modify.length", length(300.0), [1000.0, 30.0, 40.0]),
            ],
        ),
        // The slope takes the upper part of the bore, then all of it. The top stays where it is.
        (
            120.0,
            false,
            ([30.0, 60.0, 120.0], DOWN, blind),
            vec![
                (
                    "joint.end_cut",
                    json!({"element": 1, "end": "start", "tilt": 0.3}),
                    [30.0, 60.0, 120.0],
                ),
                (
                    "joint.edit",
                    json!({"joint": "J", "params": {"turn": 0.5}}),
                    [30.0, 60.0, 120.0],
                ),
                ("joint.delete", json!({"joint": "J"}), [30.0, 60.0, 120.0]),
            ],
        ),
        // 30 beside the axis, where 50 has no wood: 50 + sqrt(50^2 - 30^2) and 50 + sqrt(70^2 - 30^2).
        (
            100.0,
            true,
            ([500.0, 80.0, 90.0], DOWN, blind),
            vec![
                (
                    "modify.section",
                    diameter(140.0),
                    [500.0, 80.0, 113.245_553],
                ),
                ("modify.section", diameter(50.0), [500.0, 80.0, 90.0]),
                ("modify.section", diameter(100.0), [500.0, 80.0, 90.0]),
            ],
        ),
    ];
    for (thick, is_round, bore, steps) in cases {
        let (mut session, _) = Fake::session();
        assert_eq!(timber(&mut session, 1000.0, thick, is_round), 1);
        let bore = drill(&mut session, &[1], bore);
        follow(&mut session, bore, &steps);
    }
}

/// Sawing a timber shorter or making it longer moves no bore in it: not one of a row across its middle, none that goes
/// through a joist as well, and none out of the ground of a recess.
#[test]
fn a_row_of_bores_stays_where_it_was_drilled() {
    let up = [0.0, 0.0, 1.0];
    for by in [-500, 300, -200] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        let beam_2000 = beam(s, [0.0, 3000.0, 0.0], [2000.0, 3000.0, 0.0], 120.0, 160.0);
        let sill = beam(s, [0.0; 3], [4000.0, 0.0, 0.0], 120.0, 160.0);
        let ends = [[1500.0, -500.0, 160.0], [1500.0, 500.0, 160.0]];
        let joist = beam(s, ends[0], ends[1], 100.0, 100.0);
        let recess =
            json!({"elements": [sill], "side": "bottom", "at": 1650, "length": 100, "depth": 40});
        run(s, "joint.recess", recess);
        let mut bores = Vec::new();
        for x in [900.0, 1100.0] {
            bores.push(drill(
                s,
                &[beam_2000],
                ([x, 3060.0, 160.0], DOWN, Some(60.0)),
            ));
        }
        for x in [1800.0, 1900.0, 2000.0, 2100.0, 2200.0] {
            bores.push(drill(s, &[sill], ([x, 60.0, 160.0], DOWN, Some(60.0))));
        }
        bores.push(drill(s, &[sill, joist], ([1430.0, 60.0, 0.0], up, None)));
        bores.push(drill(s, &[sill], ([1700.0, 60.0, 40.0], up, Some(50.0))));
        let places = |s: &Session| bores.iter().map(|bore| place(s, *bore)).collect::<Vec<_>>();
        s.wait_idle();
        let (was, bored) = (places(s), wood(s, joist).0);
        let longer = json!({"elements": [beam_2000, sill], "end": "start", "by": by});
        run(s, "modify.length", longer);
        for (is, was) in places(s).into_iter().zip(was) {
            assert!(is_near(is, was), "{by}: {is:?}, not {was:?}");
        }
        for bore in &bores {
            assert_eq!(issue(s, *bore), None, "{by}");
        }
        assert!((wood(s, joist).0 - bored).abs() < 1.0, "{by}");
    }
}

/// A beam of 2000 that was shortened, split, made longer in one piece and welded is as before, and so is its bore,
/// whichever piece had the end from which it is counted.
#[test]
fn split_and_weld_leave_no_trace_in_a_bore() {
    let length = |id: u64, end: &str, by: i32| {
        let params = json!({"elements": [id], "end": end, "by": by});
        ("modify.length", params)
    };
    let split = |x: i32| {
        let params = json!({"elements": [1], "point": [x, 0, 0], "normal": [1, 0, 0]});
        ("modify.split", params)
    };
    let weld = || ("modify.merge", json!({"elements": [1, 2]}));
    let cases = [
        (
            1300.0,
            vec![
                length(1, "end", -100),
                split(1600),
                length(2, "end", 100),
                weld(),
            ],
        ),
        (
            800.0,
            vec![
                split(400),
                length(1, "start", -100),
                weld(),
                length(1, "start", 100),
            ],
        ),
    ];
    for (x, steps) in cases {
        let mut session = Session::new(Arc::new(KernelGeometry));
        timber(&mut session, 2000.0, 120.0, false);
        let at = [x, 60.0, 120.0];
        let bore = drill(&mut session, &[1], (at, DOWN, Some(60.0)));
        let steps: Vec<Step> = steps
            .into_iter()
            .map(|(id, params)| (id, params, at))
            .collect();
        follow(&mut session, bore, &steps);
    }
}

/// Whatever command takes a bore out of one of its timbers says so once, and not again after the next one.
#[test]
fn a_bore_that_loses_a_timber_is_named() {
    let sill = |by: i32| {
        (
            "modify.length",
            json!({"elements": [1], "end": "start", "by": by}),
        )
    };
    let joist = |by: i32| ("modify.move", json!({"elements": [2], "by": [by, 0, 0]}));
    let narrow = |width: i32| ("modify.section", json!({"elements": [2], "width": width}));
    let edit = |x: i32| {
        (
            "joint.edit",
            json!({"joint": 1, "params": {"start": [x, 60, 0]}}),
        )
    };
    for (gone, back) in [
        (edit(1600), edit(1430)),
        (sill(-1450), sill(1450)),
        (joist(100), joist(-100)),
        (narrow(40), narrow(100)),
    ] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        beam(s, [0.0; 3], [4000.0, 0.0, 0.0], 120.0, 160.0);
        beam(
            s,
            [1500.0, -500.0, 160.0],
            [1500.0, 500.0, 160.0],
            100.0,
            100.0,
        );
        let through = ([1430.0, 60.0, 0.0], [0.0, 0.0, 1.0], None);
        // The joist reaches from 1450 to 1550, and to 1400 when it is moved here.
        run(
            s,
            "modify.move",
            json!({"elements": [2], "by": [-50, 0, 0]}),
        );
        let bore = drill(s, &[1, 2], through);
        let mut told = |(command, params): &(&str, Value)| {
            let notes = run(s, command, params.clone()).notes;
            let said = notes.iter().filter(|note| {
                note.de.contains("passt nicht mehr")
                    || note.de.contains("nicht mehr durch alle ihre")
            });
            said.count()
        };
        let other = (
            "edit.attributes",
            json!({"elements": [1], "name": "Schwelle"}),
        );
        assert_eq!(
            [told(&gone), told(&other), told(&back)],
            [1, 0, 0],
            "{gone:?}"
        );
        assert_eq!(issue(s, bore), None, "{gone:?}");
    }
}

/// The bore begins on top of the second timber, 60 to 200 high, and goes on into the first, 0 to 160 high. With 60
/// about its axis the second one is as high as the first, which is then mirrored onto itself.
#[test]
fn a_bore_stays_with_its_timber_when_the_other_one_is_mirrored() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let s = &mut session;
    beam(s, [0.0; 3], [2000.0, 0.0, 0.0], 120.0, 160.0);
    beam(s, [900.0, -600.0, 60.0], [900.0, 600.0, 60.0], 100.0, 140.0);
    let at = |z: f64| [900.0, 60.0, z];
    let bore = drill(s, &[1, 2], (at(200.0), DOWN, Some(300.0)));
    let height = |height: i32| json!({"elements": [2], "height": height});
    let mirror = json!({"elements": [1], "point": [0, 60, 0], "normal": [0, 1, 0]});
    let steps = [
        ("modify.section", height(60), at(160.0)),
        ("modify.mirror", mirror, at(160.0)),
        ("modify.section", height(140), at(200.0)),
    ];
    follow(s, bore, &steps);
}

/// While its timber has no wood there, a bore takes nothing, also from the timber behind, and says so.
#[test]
fn a_bore_without_wood_waits_for_it() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let upper = beam(
        &mut session,
        [0.0, 0.0, 120.0],
        [1000.0, 0.0, 120.0],
        120.0,
        120.0,
    );
    let lower = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 120.0, 120.0);
    let bore = drill(
        &mut session,
        &[upper, lower],
        ([300.0, 60.0, 240.0], DOWN, None),
    );
    let full = 1000.0 * 120.0 * 120.0;
    let is_whole = |session: &mut Session| {
        session.wait_idle();
        (wood(session, lower).0 - full).abs() < 1.0
    };
    assert_eq!(
        (issue(&mut session, bore), is_whole(&mut session)),
        (None, false)
    );
    for (by, has_wood) in [(-800, false), (800, true)] {
        let by = json!({"elements": [upper], "end": "end", "by": by});
        run(&mut session, "modify.length", by);
        assert_eq!(issue(&mut session, bore).is_none(), has_wood);
        assert_eq!(is_whole(&mut session), !has_wood);
    }
}

/// A bore that is suspended while the start of its timber moves by 100 is where it belongs when it is active again.
#[test]
fn a_suspended_bore_follows_like_any_other() {
    let start = |by: f64| json!({"elements": [1], "end": "start", "by": by});
    let (at, out) = ([0.0, 60.0, 60.0], [-100.0, 60.0, 60.0]);
    let (mut session, _) = Fake::session();
    timber(&mut session, 1000.0, 120.0, false);
    let bore = drill(&mut session, &[1], (at, ALONG, Some(60.0)));
    let active = |enabled: bool| json!({"joint": bore, "enabled": enabled});
    let steps = [
        ("joint.edit", active(false), at),
        ("modify.length", start(100.0), out),
        ("joint.edit", active(true), out),
        ("joint.edit", active(false), out),
        ("modify.length", start(-100.0), at),
        ("joint.edit", active(true), at),
    ];
    follow(&mut session, bore, &steps);
}

/// Two flush timbers of 120 with a half lap. The second one is on top where they cross, so the bore belongs to it,
/// whichever is named first. With 160 about its axis its top is at 140.
#[test]
fn a_bore_at_a_lap_belongs_to_the_timber_on_top() {
    for is_first in [true, false] {
        let (mut session, _) = Fake::session();
        let first = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 120.0, 120.0);
        let ends = [[1060.0, -1000.0, 0.0], [1060.0, 1000.0, 0.0]];
        let second = beam(&mut session, ends[0], ends[1], 120.0, 120.0);
        run(
            &mut session,
            "joint.half_lap",
            json!({"first": first, "second": second}),
        );
        let both = if is_first {
            [first, second]
        } else {
            [second, first]
        };
        let bore = drill(&mut session, &both, ([1000.0, 60.0, 120.0], DOWN, None));
        for (id, z) in [(first, 120.0), (second, 140.0)] {
            let high = json!({"elements": [id], "height": 160});
            run(&mut session, "modify.section", high);
            assert_eq!(place(&session, bore).0, [1000.0, 60.0, z], "{is_first}");
        }
    }
}

/// The side of a timber across the start is at x = 100. Cut there, the bore begins at 100; with a tenon of 40 it
/// begins at its tip, at 60. With 160 instead of 120 about its axis at x = 40 the other timber ends at 120, with 80
/// at 80. A slanting cut turns about an edge of the end, 60 above or below the bore: 60 tan 0.3 = 18.560175.
#[test]
fn a_bore_begins_at_the_end_whatever_joint_shapes_it() {
    let (mut session, _) = Fake::session();
    timber(&mut session, 1000.0, 120.0, false);
    beam(
        &mut session,
        [100.0, -500.0, 0.0],
        [100.0, 500.0, 0.0],
        120.0,
        120.0,
    );
    let trim = made(
        &run(&mut session, "joint.trim", json!({"guest": 1, "host": 2})),
        "joint",
    );
    let at = |x: f64| [x, 60.0, 60.0];
    let bore = drill(&mut session, &[1], (at(100.0), ALONG, Some(60.0)));
    let tenon = json!({"guest": 1, "host": 2, "thickness": 40, "width": 80, "length": 40});
    let wide = |width: f64| json!({"elements": [2], "width": width});
    let steps = [
        ("modify.section", wide(80.0), at(80.0)),
        ("modify.section", wide(160.0), at(120.0)),
        ("modify.section", wide(120.0), at(100.0)),
        ("joint.delete", json!({"joint": trim}), at(0.0)),
        (
            "joint.end_cut",
            json!({"element": 1, "end": "start", "tilt": 0.3}),
            at(18.560_175),
        ),
        ("joint.delete", json!({"joint": "J"}), at(0.0)),
        ("joint.tenon", tenon, at(60.0)),
        ("modify.section", wide(160.0), at(80.0)),
        ("modify.section", wide(120.0), at(60.0)),
        ("joint.delete", json!({"joint": "J"}), at(0.0)),
    ];
    follow(&mut session, bore, &steps);
}

/// A brace 160 x 140 leans at 45 degrees on a post, from 1400 to 1598 on its side at x = 160. It is split square to its axis
/// through the plane x + z = 1660, so that the post cuts off both pieces: the upper one above 1500. A bore along it begins
/// there at 1550. When the post moves by 20 towards the brace it begins 20 further on, also upwards.
#[test]
fn a_bore_at_the_end_of_a_split_timber_goes_with_that_end() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let post = beam(s, [0.0; 3], [0.0, 0.0, 3000.0], 160.0, 160.0);
    let brace = beam(s, [160.0, 0.0, 1400.0], [1160.0, 0.0, 2400.0], 160.0, 140.0);
    run(s, "joint.trim", json!({"guest": brace, "host": post}));
    let across = json!({"elements": [brace], "point": [210, 0, 1450], "normal": [1, 0, 1]});
    let pieces = run(s, "modify.split", across).value["pieces"][0].clone();
    let pieces: Vec<u64> = serde_json::from_value(pieces).unwrap();
    let up = std::f64::consts::FRAC_1_SQRT_2;
    let bore = ([160.0, 80.0, 1550.0], [up, 0.0, up], Some(60.0));
    let bore = drill(s, &pieces[1..], bore);
    let by = json!({"elements": [post], "by": [20, 0, 0]});
    follow(s, bore, &[("modify.move", by, [180.0, 80.0, 1570.0])]);
}

/// Numbers that look random and are the same every time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % count as u64).unwrap()
    }
}

/// The drawing of the chains: a timber of 2000 x 120 x 120 along X, of which there are two pieces while it is split.
struct Chain {
    session: Session,
    pieces: Vec<u64>,
    /// What the changes made that have to be taken away again, by the number of the change.
    made: std::collections::BTreeMap<usize, u64>,
    beside: u64,
    across: u64,
    trim: u64,
    slope: u64,
    bores: Vec<u64>,
    /// What stays when the height and the width change.
    keep: [&'static str; 2],
}

impl Chain {
    fn new(is_round: bool, keep: [&'static str; 2]) -> Self {
        // Whether something is left of a piece only the real geometry knows.
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        let id = timber(s, 2000.0, 120.0, is_round);
        let cut = json!({"element": id, "end": "end", "tilt": 0.2});
        let slope = made(&run(s, "joint.end_cut", cut), "joint");
        let (mut beside, mut across, mut trim) = (0, 0, 0);
        if !is_round {
            // Its side is at x = 60.
            beside = beam(s, [60.0, -500.0, 0.0], [60.0, 500.0, 0.0], 120.0, 120.0);
            let pair = json!({"guest": id, "host": beside});
            trim = made(&run(s, "joint.trim", pair), "joint");
            across = beam(s, [760.0, -500.0, 0.0], [760.0, 500.0, 0.0], 120.0, 120.0);
            run(s, "joint.half_lap", json!({"first": id, "second": across}));
        }
        let begin = if is_round { 0.0 } else { 60.0 };
        // On top near either end, 40 beside the axis on a round one; along the timber from its start; slanting
        // from above; out of the middle of the wood; right through.
        let top = |y: f64| {
            if is_round {
                60.0 + (3600.0 - (y - 60.0) * (y - 60.0)).sqrt()
            } else {
                120.0
            }
        };
        let bores = [
            ([300.0, 100.0, top(100.0)], DOWN, Some(60.0)),
            ([1700.0, 100.0, top(100.0)], DOWN, Some(30.0)),
            ([begin, 60.0, 60.0], ALONG, Some(200.0)),
            ([1480.0, 60.0, 120.0], [0.6, 0.0, -0.8], Some(90.0)),
            ([700.0, 70.0, 50.0], DOWN, Some(30.0)),
            ([1500.0, 60.0, 120.0], DOWN, None),
            // On either side of the middle, where the beam is split.
            ([950.0, 60.0, 120.0], DOWN, Some(60.0)),
            ([1050.0, 60.0, 120.0], DOWN, Some(60.0)),
        ];
        let bores = bores.map(|bore| drill(s, &[id], bore)).to_vec();
        Self {
            session,
            pieces: vec![id],
            made: std::collections::BTreeMap::new(),
            beside,
            across,
            trim,
            slope,
            bores,
            keep,
        }
    }

    /// Makes one of the changes, or takes it back.
    fn change(&mut self, which: usize, is_back: bool, is_round: bool) {
        let (first, last) = (self.pieces[0], *self.pieces.last().unwrap());
        let pick = |there: f64, back: f64| if is_back { back } else { there };
        let known = self.made.get(&which).copied().unwrap_or_default();
        let (command, params) = match which {
            // Shorter than some of the bores need it.
            0 => (
                "modify.length",
                json!({"elements": [last], "end": "end", "by": pick(-450.0, 450.0)}),
            ),
            1 => (
                "modify.length",
                json!({"elements": [last], "end": "end", "by": pick(170.0, -170.0)}),
            ),
            2 => (
                "modify.length",
                json!({"elements": [first], "end": "start", "by": pick(-240.0, 240.0)}),
            ),
            3 if is_round => (
                "modify.section",
                json!({"elements": self.pieces, "diameter": pick(70.0, 120.0)}),
            ),
            3 => (
                "modify.section",
                json!({"elements": self.pieces, "height": pick(50.0, 120.0), "keep": self.keep[0]}),
            ),
            4 if is_back => ("joint.delete", json!({"joint": known})),
            4 => {
                let recess = json!({"elements": [first], "side": "top", "at": 200, "length": 200, "depth": 40});
                ("joint.recess", recess)
            }
            5 => (
                "joint.edit",
                json!({"joint": self.slope, "params": {"tilt": pick(0.9, 0.2)}}),
            ),
            6 => (
                "joint.edit",
                json!({"joint": self.bores[0], "enabled": is_back}),
            ),
            7 => (
                "joint.edit",
                json!({"joint": self.bores[2], "enabled": is_back}),
            ),
            8 if is_back => ("modify.merge", json!({"elements": self.pieces})),
            8 => (
                "modify.split",
                json!({"elements": [first], "point": [1000, 0, 0], "normal": [1, 0, 0]}),
            ),
            9 if is_back => ("joint.delete", json!({"joint": known})),
            9 => (
                "joint.end_cut",
                json!({"element": first, "end": "start", "tilt": 0.7}),
            ),
            // From here on only with other timbers.
            10 => (
                "modify.move",
                json!({"elements": [self.beside], "by": [pick(-45.0, 45.0), 0, 0]}),
            ),
            11 => (
                "modify.section",
                json!({"elements": [self.beside], "width": pick(200.0, 120.0)}),
            ),
            12 => (
                "joint.edit",
                json!({"joint": self.trim, "enabled": is_back}),
            ),
            13 => (
                "modify.move",
                json!({"elements": [self.across], "by": [pick(-400.0, 400.0), 0, 0]}),
            ),
            _ => (
                "modify.section",
                json!({"elements": self.pieces, "width": pick(150.0, 120.0), "keep": self.keep[1]}),
            ),
        };
        let outcome = run(&mut self.session, command, params);
        match which {
            4 if !is_back => {
                let recess = outcome.value["joints"][0].as_u64().unwrap();
                self.made.insert(which, recess);
            }
            9 if !is_back => {
                self.made.insert(which, made(&outcome, "joint"));
            }
            8 if is_back => {
                self.pieces.truncate(1);
            }
            8 => {
                self.pieces = serde_json::from_value(outcome.value["pieces"][0].clone()).unwrap();
                assert_eq!(self.pieces.len(), 2);
            }
            _ => {}
        }
    }

    fn places(&mut self) -> Vec<(Bore, Option<String>)> {
        let bores = self.bores.clone();
        let each = bores
            .into_iter()
            .map(|bore| (place(&self.session, bore), issue(&mut self.session, bore)));
        each.collect()
    }
}

/// Sixteen chains of five to eight different changes, all taken back in another order. Four more are in `roofs.rs`.
/// The height changes about the axis, with the top or with the underside kept, the width about the axis or with one side.
#[test]
fn a_chain_of_changes_taken_back_in_any_order_leaves_every_bore_as_it_was() {
    let mut used = std::collections::BTreeSet::new();
    for seed in 1..=8 {
        let is_round = seed % 4 == 0;
        let mut dice = Dice(seed);
        let keep = match seed % 3 {
            0 => ["axis", "axis"],
            1 => ["top", "left"],
            _ => ["bottom", "right"],
        };
        let mut chain = Chain::new(is_round, keep);
        let was = chain.places();
        let mut open: Vec<usize> = (0..if is_round { 10 } else { 15 }).collect();
        let count = 5 + dice.below(4);
        let mut there = Vec::new();
        for _ in 0..count {
            there.push(open.swap_remove(dice.below(open.len())));
        }
        for which in &there {
            chain.change(*which, false, is_round);
        }
        used.extend(there.iter().copied());
        let mut left = there.clone();
        let mut back = Vec::new();
        while !left.is_empty() {
            back.push(left.swap_remove(dice.below(left.len())));
        }
        for which in &back {
            chain.change(*which, true, is_round);
        }
        let is = chain.places();
        for ((was, issue), (is, now)) in was.iter().zip(&is) {
            let what = format!("chain {seed}, {there:?} and back {back:?}");
            assert!(is_near(*was, *is), "{what}: {is:?}, not {was:?}");
            assert_eq!(issue, now, "{what}");
        }
    }
    assert_eq!(
        used.len(),
        15,
        "every change is in one of the chains: {used:?}"
    );
}

/// Drawings from before bores had an anchor: it is made on opening, and not one of them moves. Afterwards they
/// go along like new ones. The place in the world stays in the file for older programs.
#[test]
fn bores_of_older_drawings_stay_where_they_are_and_go_along_from_then_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    let mut chain = Chain::new(false, ["axis", "axis"]);
    // Half a millimetre above the top, and 5 above it, which is no face.
    for z in [120.5, 125.0] {
        let bore = drill(
            &mut chain.session,
            &[1],
            ([900.0, 30.0, z], DOWN, Some(60.0)),
        );
        chain.bores.push(bore);
    }
    let was: Vec<Bore> = chain.places().into_iter().map(|(place, _)| place).collect();
    run(&mut chain.session, "file.save", json!({"path": path}));
    let format = Format::new(&[]);
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    let mut found = Vec::new();
    for joint in document["model"]["joints"].as_array_mut().unwrap() {
        if let Some(bore) = joint["params"].get_mut("drilling") {
            assert!(bore.as_object_mut().unwrap().remove("anchor").is_some());
            found.push(serde_json::from_value::<[f64; 3]>(bore["origin"].clone()).unwrap());
        }
    }
    assert_eq!(found, was.iter().map(|bore| bore.0).collect::<Vec<_>>());
    format.save(&path, &Package::new(document.clone())).unwrap();

    // An anchor that no drawing can have is made anew as well, and that is told.
    let mut wrong = document.clone();
    let mut bores = wrong["model"]["joints"].as_array_mut().unwrap().iter_mut();
    let bore = bores
        .find_map(|joint| joint["params"].get_mut("drilling"))
        .unwrap();
    bore["anchor"] = json!({"element": 1, "mouth": {"face": "side", "inward": [0, 0, -1]}, "from": "start",
        "point": [300, 40, 60], "direction": [0, 0, -1e300]});
    let damaged = dir.path().join("damaged.frato");
    format.save(&damaged, &Package::new(wrong)).unwrap();
    let places = |session: &Session| {
        chain
            .bores
            .iter()
            .map(|bore| place(session, *bore))
            .collect::<Vec<_>>()
    };
    for (path, is_damaged) in [(path, false), (damaged, true)] {
        let (mut session, _) = Fake::session();
        let notes = run(&mut session, "file.open", json!({"path": path})).notes;
        let named = format!("bestimmt: #{}.", chain.bores[0]);
        let said = notes.iter().filter(|note| note.de.ends_with(&named));
        assert_eq!(said.count(), usize::from(is_damaged));
        assert_eq!(places(&session), was);
        // Something else is changed, then the height, so that the top is at 140.
        let name = json!({"elements": [1], "name": "Riegel"});
        run(&mut session, "edit.attributes", name);
        assert_eq!(places(&session), was);
        run(
            &mut session,
            "modify.section",
            json!({"elements": [1], "height": 160}),
        );
        let heights: Vec<f64> = places(&session).iter().map(|bore| bore.0[2]).collect();
        assert_eq!(
            heights,
            [
                140.0, 140.0, 60.0, 140.0, 50.0, 140.0, 140.0, 140.0, 140.5, 125.0
            ]
        );
    }
}

/// A row of 30 along a wall of 5000 with a window, once through every timber on its line and once through
/// chosen ones. Whatever changes the studs, those that stay keep the bore: 15² π x 60 = 42 412. New ones are told and
/// found by the check with the line that takes them in.
#[test]
fn a_row_along_a_wall_stays_in_the_studs_that_stay() {
    let hole = std::f64::consts::PI * 225.0 * 60.0;
    // The studs beside the window end at 2000: a row at 1950 must not go up with the end of the first stud.
    let moves: [(&str, Value, f64); 4] = [
        (
            "wall.opening",
            json!({"wall": 1, "opening": 1, "position": 2300}),
            400.0,
        ),
        (
            "wall.opening",
            json!({"wall": 1, "opening": 1, "width": 2100}),
            400.0,
        ),
        ("wall.frame", json!({"spacing": 500}), 400.0),
        ("wall.edit", json!({"wall": 1, "height": 2900}), 1950.0),
    ];
    for is_chosen in [false, true] {
        for (command, change, z) in &moves {
            let line = json!({"start": [-300, -60, z], "direction": [1, 0, 0], "diameter": 30});
            let mut session = Session::new(Arc::new(KernelGeometry));
            let s = &mut session;
            let wall = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "build_up": "frame"});
            run(s, "wall.create", wall);
            run(
                s,
                "wall.opening",
                json!({"wall": 1, "position": 1500, "width": 1000, "sill": 1000, "height": 1000}),
            );
            let row = |s: &Session, id: u64| -> Vec<u64> {
                let mut joints = s.joints().into_iter();
                let joint = joints.find(|joint| joint.id == id);
                joint.map(|joint| joint.elements).unwrap_or_default()
            };
            let mut through = line.clone();
            through["kind"] = json!("bore");
            let mut bore = made(&run(s, "fastener.create", through), "joint");
            let all = row(s, bore);
            let what = format!("{command} {change}, chosen: {is_chosen}");
            let check = |s: &mut Session| -> usize {
                let found = run(s, "model.check", json!({"find": ["joint"]}));
                found.value["findings"].as_array().unwrap().len()
            };
            if is_chosen {
                run(s, "joint.delete", json!({"joint": bore}));
                let mut chosen = line.clone();
                chosen["elements"] = json!(all);
                bore = made(&run(s, "joint.drill", chosen), "joint");
            }
            assert_eq!(check(s), 0, "{what}");
            let notes = run(s, command, change.clone()).notes;
            let there: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
            let stay: Vec<u64> = all
                .iter()
                .copied()
                .filter(|id| there.contains(id))
                .collect();
            let sorted = |mut ids: Vec<u64>| {
                ids.sort_unstable();
                ids
            };
            assert_eq!(sorted(row(s, bore)), sorted(stay.clone()), "{what}");
            assert!(stay.len() > 2, "{what}");
            for id in &stay {
                let stud = s.elements().into_iter().find(|e| e.id == *id).unwrap();
                let whole = stud.length * stud.width * stud.height;
                assert_volume(s, *id, whole - hole);
            }
            let told = notes
                .iter()
                .find(|note| note.de.contains("Neu auf der Linie"));
            let is_new = *command != "wall.edit";
            assert_eq!(told.is_some(), is_new, "{what}: {notes:?}");
            // Of one with chosen timbers nobody knows which were left out on purpose.
            assert_eq!(check(s), usize::from(is_new && !is_chosen), "{what}");
            // What the note says takes them in.
            let Some(told) = told else { continue };
            let quoted = told.en.split(['“', '”']).nth(1).unwrap();
            let (_, value) = quoted.split_once(&format!("change {bore} ")).unwrap();
            let new = value.strip_prefix("add=").unwrap();
            let new: Value = serde_json::from_str(&format!("[{new}]")).unwrap();
            run(s, "joint.edit", json!({"joint": bore, "add": new}));
            assert!(row(s, bore).len() > stay.len(), "{what}");
            assert_eq!(check(s), 0, "{what}");
        }
    }
}

/// A bore that misses one of its timbers says which.
#[test]
fn a_bore_beside_a_timber_names_it() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let s = &mut session;
    let ids = [0.0, 500.0].map(|x| beam(s, [x, 0.0, 0.0], [x, 0.0, 2000.0], 60.0, 160.0));
    let bore = |z: f64| json!({"elements": ids, "start": [-100, 0, z], "direction": [1, 0, 0], "diameter": 20});
    run(
        s,
        "modify.length",
        json!({"elements": [ids[1]], "end": "end", "by": -1000}),
    );
    let said = format!("{:?}", run_err(s, "joint.drill", bore(1500.0)));
    assert!(
        said.contains(&format!("Bohrung trifft #{}", ids[1])),
        "{said}"
    );
    run(s, "joint.drill", bore(500.0));
}

/// A row takes in the timbers that are named and no other one on its line, whether its own were chosen or not.
#[test]
fn a_row_takes_in_the_timbers_that_are_named() {
    let hole = std::f64::consts::PI * 225.0 * 60.0;
    let whole = 60.0 * 160.0 * 2000.0;
    for is_chosen in [true, false] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        let at = |s: &mut Session, y: f64| beam(s, [0.0, y, 0.0], [2000.0, y, 0.0], 60.0, 160.0);
        let own = [0.0, 500.0].map(|y| at(s, y));
        run(s, "edit.select", json!({"elements": own}));
        let row = json!({"kind": "bore", "diameter": 30, "start": [1000, -100, 80], "direction": [0, 1, 0], "only_selected": is_chosen});
        let row = made(&run(s, "fastener.create", row), "joint");
        let [unnamed, named] = [1000.0, 1500.0].map(|y| at(s, y));
        let aside = beam(s, [0.0, 700.0, 900.0], [2000.0, 700.0, 900.0], 60.0, 160.0);
        run(s, "joint.edit", json!({"joint": row, "add": [named]}));
        let after = [own[0], own[1], named];
        assert_eq!(s.joints()[0].elements, after, "chosen: {is_chosen}");
        for id in after {
            assert_volume(s, id, whole - hole);
        }
        assert_volume(s, unnamed, whole);
        let said = run_err(s, "joint.edit", json!({"joint": row, "add": [aside]}));
        let said = format!("{said:?}");
        let why = format!("geht nicht durch #{aside}");
        assert!(said.contains(&why), "{said}");
        assert_eq!(s.joints()[0].elements, after, "chosen: {is_chosen}");
    }
}

/// Three beams side by side, 60, 60 and 140 thick, with something through them along Y from the first one on, and one of them
/// goes: what is missing from each of the others, by hand. Nothing may be deeper or wider than before.
#[test]
fn nothing_is_seated_anew_when_a_timber_goes() {
    let round = |diameter: f64| std::f64::consts::PI * diameter * diameter / 4.0;
    let at = |kind: &str, diameter: f64, more: Value| {
        let mut params = json!({"kind": kind, "diameter": diameter, "start": [300, -20, 100], "direction": [0, 1, 0]});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        params
    };
    // Its tip is 50 deep in the third one, in a hole of 5.5.
    let screw = at("screw", 8.0, json!({"length": 170}));
    let bolt = at("bolt", 16.0, json!({"head_depth": 20}));
    let bore = at("bore", 30.0, json!({"length": 150}));
    let drill = json!({"elements": [1, 2, 3], "start": [300, 0, 100], "direction": [0, 1, 0], "diameter": 30, "depth": 150});
    let gone = [0.0; 2];
    let cases = [
        ("fastener.create", &screw, 1, gone),
        ("fastener.create", &screw, 3, gone),
        (
            "fastener.create",
            &screw,
            2,
            [round(8.0) * 60.0, round(5.5) * 50.0],
        ),
        // The countersink goes with the first one.
        (
            "fastener.create",
            &bolt,
            1,
            [round(17.0) * 60.0, round(17.0) * 140.0],
        ),
        (
            "fastener.create",
            &bore,
            1,
            [round(30.0) * 60.0, round(30.0) * 30.0],
        ),
        (
            "joint.drill",
            &drill,
            1,
            [round(30.0) * 60.0, round(30.0) * 30.0],
        ),
    ];
    for (command, params, goes, missing) in cases {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        let ids = [(0.0, 60.0), (60.0, 60.0), (120.0, 140.0)]
            .map(|(y, wide)| beam(s, [0.0, y, 0.0], [1200.0, y, 0.0], wide, 200.0));
        assert_eq!(ids, [1, 2, 3]);
        run(s, command, params.clone());
        let notes = run(s, "edit.delete", json!({"elements": [goes]})).notes;
        let what = format!("{params} without #{goes}: {notes:?}");
        let is_gone = missing == gone;
        assert_eq!(s.joints().is_empty(), is_gone, "{what}");
        let is_told = notes.iter().any(|note| note.de.contains("fehlen jetzt in"));
        assert_eq!(is_told, is_gone, "{what}");
        let left = ids.into_iter().filter(|id| *id != goes);
        for (id, missing) in left.zip(missing) {
            let wide = if id == 3 { 140.0 } else { 60.0 };
            assert_volume(s, id, 1200.0 * wide * 200.0 - missing);
        }
    }
}

/// A sill with a post whose tenon goes into it, from 1020 to 1120 along the sill. A hole across the tenon goes with it, one that
/// runs beside it or upwards stays in the sill.
#[test]
fn only_a_hole_across_a_tenon_goes_with_it() {
    let cases = [
        ([-200, 1070, 110], [1, 0, 0], 0),
        ([-200, 1000, 110], [1, 0, 0], 1),
        ([-70, 1009, -20], [0, 0, 1], 1),
    ];
    for (start, direction, left) in cases {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        let sill = beam(s, [0.0; 3], [0.0, 2000.0, 0.0], 140.0, 140.0);
        let post = beam(
            s,
            [-140.0, 1000.0, 140.0],
            [-140.0, 1000.0, 1140.0],
            140.0,
            140.0,
        );
        let tenon = json!({"guest": post, "host": sill, "thickness": 40, "width": 100});
        run(s, "joint.tenon", tenon);
        let bore = json!({"elements": [sill, post], "start": start, "direction": direction, "diameter": 14});
        run(s, "joint.drill", bore);
        run(s, "edit.delete", json!({"elements": [post]}));
        assert_eq!(s.joints().len(), left, "{start:?}");
    }
    // A brace at 45 degrees over the sill from 802 to 1000. With a level mortise its tenon of 100 is 141.4 long at the shoulder, from
    // 830.3 to 971.7, and the hole at its toe goes across it.
    let mut session = Session::new(Arc::new(KernelGeometry));
    let s = &mut session;
    let sill = beam(s, [0.0; 3], [0.0, 2000.0, 0.0], 140.0, 140.0);
    let (from, to) = ([0.0, 1000.0, 140.0], [0.0, 2000.0, 1140.0]);
    let brace = beam(s, from, to, 140.0, 140.0);
    let tenon = json!({"guest": brace, "host": sill, "thickness": 40, "width": 100, "length": 50, "tenon_direction": "flat"});
    run(s, "joint.tenon", tenon);
    let bore = json!({"elements": [sill, brace], "start": [-200, 840, 110], "direction": [1, 0, 0], "diameter": 14});
    run(s, "joint.drill", bore);
    run(s, "edit.delete", json!({"elements": [brace]}));
    assert_eq!(s.joints().len(), 0);
}

/// A timber beside a row counts as bored only if the row fits through the hole that it has.
#[test]
fn a_hole_hides_a_timber_only_if_the_row_fits_through() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let s = &mut session;
    run(
        s,
        "wall.create",
        json!({"start": [0, 0, 0], "end": [5000, 0, 0], "build_up": "frame"}),
    );
    let row =
        json!({"kind": "bore", "start": [-300, -60, 400], "direction": [1, 0, 0], "diameter": 30});
    run(s, "fastener.create", row);
    run(s, "wall.frame", json!({"spacing": 500}));
    let check = |s: &mut Session| {
        let found = run(s, "model.check", json!({"find": ["joint"]})).value;
        found["findings"][0].clone()
    };
    // The new studs come first, and the place is in the middle of the first one, which is 60 wide.
    let found = check(s);
    let stud = found["elements"][0].clone();
    let x = found["place"][0].as_f64().unwrap() - 130.0;
    // From 100 in front of the stud: 25 into it, all through but thin, and all through.
    let bores = [
        (30, json!(125), false),
        (20, Value::Null, false),
        (30, Value::Null, true),
    ];
    for (diameter, depth, is_hidden) in bores {
        let mut bore = json!({"elements": [stud], "start": [x, -60, 400], "direction": [1, 0, 0], "diameter": diameter});
        if !depth.is_null() {
            bore["depth"] = depth.clone();
        }
        run(s, "joint.drill", bore);
        let found = check(s);
        let is_named = found["elements"].as_array().unwrap().contains(&stud);
        assert_eq!(is_named, !is_hidden, "{diameter}, {depth}: {found}");
        run(s, "edit.undo", json!({}));
    }
}

/// A timber-framed wall gets 100 higher, and its braces lean in another way. A row through its posts stays where it is. Its one
/// row of rails, with their middle at 1250, becomes two at 900 and 1700, and a row along them goes down with the first: that is told.
#[test]
fn a_row_in_a_timber_frame_keeps_its_height() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let s = &mut session;
    let wall = json!({"points": [[0, 0, 0], [5000, 0, 0]], "height": 2500});
    run(s, "timberwall.create", wall);
    let row = |z: f64, only: bool| json!({"kind": "bore", "start": [-200, 70, z], "direction": [1, 0, 0], "diameter": 30, "only_selected": only});
    let through = made(&run(s, "fastener.create", row(600.0, false)), "joint");
    let rails = s.elements().into_iter().filter(|e| e.name == "Riegel");
    let rails: Vec<u64> = rails.map(|e| e.id).collect();
    run(s, "edit.select", json!({"elements": rails}));
    let along = made(&run(s, "fastener.create", row(1250.0, true)), "joint");
    let params = json!({"elements": [rails[0]], "height": 2600});
    let notes = run(s, "timberwall.edit", params).notes;
    for (id, z) in [(through, 600.0), (along, 900.0)] {
        let is = joint_params(s, id)["start"][2].as_f64().unwrap();
        assert!((is - z).abs() < 1e-6, "{id}: {is}, {notes:?}");
    }
    let told = notes.iter().filter(|note| note.de.contains("mitgegangen"));
    let told: Vec<&str> = told.map(|note| note.de.as_str()).collect();
    let wanted = format!("Um 350 mm mit ihren Hölzern mitgegangen: Verbindung #{along} (Bohrung).");
    assert_eq!(told, [wanted]);
    // Longer, the frame loses a brace that the row went through.
    let params = json!({"elements": [rails[0]], "points": [[0, 0, 0], [6000, 0, 0]]});
    run(s, "timberwall.edit", params);
    let is = joint_params(s, through)["start"][2].as_f64().unwrap();
    assert!((is - 600.0).abs() < 1e-6, "{is}");
}

/// A screw through a rafter into the ridge purlin. The house gets 1000 less deep, so the ridge goes 500 to the front and
/// 500 x tan 30° = 288.675 down, more than the purlin is wide: the screw goes along as a bolt does.
#[test]
fn a_screw_at_a_crossing_goes_along_with_it() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let s = &mut session;
    let outline =
        |depth: f64| json!([[0, 0, 0], [10_000, 0, 0], [10_000, depth, 0], [0, depth, 0]]);
    let pitch = 30_f64.to_radians();
    let roof = json!({"outline": outline(8000.0), "height": 2500, "pitch": pitch, "verge": 400});
    run(s, "roof.create", roof);
    let mut screw = json!({"kind": "screw", "diameter": 8, "length": 280, "direction": [0, 0, -1]});
    screw["start"] = json!([-360, 3950, 6000]);
    let screw = made(&run(s, "fastener.create", screw), "joint");
    let notes = run(s, "roof.edit", json!({"outline": outline(7000.0)})).notes;
    assert_eq!(
        s.joints().iter().filter(|own| own.id == screw).count(),
        1,
        "{notes:?}"
    );
    let is = joint_params(s, screw)["start"].clone();
    let is: [f64; 3] = serde_json::from_value(is).unwrap();
    let wanted = [-360.0, 3450.0, 6000.0 - 500.0 * pitch.tan()];
    for (is, wanted) in is.into_iter().zip(wanted) {
        assert!((is - wanted).abs() < 1e-6, "{is}, {wanted}");
    }
}
