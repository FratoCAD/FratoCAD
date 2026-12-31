//! The session on the real kernel. Needs a long build.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

#[path = "kernel/angles.rs"]
mod angles;
mod common;
#[path = "kernel/crossings.rs"]
mod crossings;
#[path = "kernel/files.rs"]
mod files;
#[path = "kernel/laps.rs"]
mod laps;
#[path = "kernel/part_sheets.rs"]
mod part_sheets;
#[path = "kernel/pegs.rs"]
mod pegs;
#[path = "kernel/plan_points.rs"]
mod plan_points;
#[path = "kernel/rebates.rs"]
mod rebates;
#[path = "kernel/seats.rs"]
mod seats;
#[path = "kernel/slotted_holes.rs"]
mod slotted_holes;
#[path = "kernel/split.rs"]
mod split;
#[path = "kernel/tenons.rs"]
mod tenons;
#[path = "kernel/tongues.rs"]
mod tongues;
#[path = "kernel/trimming.rs"]
mod trimming;

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, Message};
use frato_geom::{Aabb, DVec2, DVec3, Frame};
use frato_io_native::Format;
use frato_session::{Hardware, KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

/// Whether a program that knows files up to version 5 opens the drawing. What it would leave out unseen it has to refuse.
fn opens_in_version_5(session: &mut Session) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("older.frato");
    run(session, "file.save", json!({"path": path}));
    // 0.6.0 reads version 6, and nothing here is newer than that.
    let version_6 = Format::new(&[Ok, Ok, Ok, Ok, Ok]);
    assert!(version_6.load::<Value>(&path).is_ok());
    Format::new(&[Ok, Ok, Ok, Ok]).load::<Value>(&path).is_ok()
}

/// The volumes of all parts of that width.
fn volumes_of(session: &Session, width: f64) -> Vec<f64> {
    // The list shows each volume in m3; one row per different part.
    let table = session.list("production", None).unwrap();
    let ix = |k: &str| table.columns.iter().position(|c| c.key == k).unwrap();
    table
        .rows
        .iter()
        .filter(|r| matches!(r.cells[ix("width")], Cell::Number { value, .. } if value == width))
        .map(|row| match row.cells[ix("volume_each")] {
            Cell::Number { value, .. } => value * 1e9,
            _ => panic!(),
        })
        .collect()
}

fn volume_of(session: &Session, width: f64) -> f64 {
    volumes_of(session, width)[0]
}

#[test]
fn steel_beams_have_the_volumes_of_their_sections_and_take_cuts() {
    // By hand in `docs/specs/steel-beams.md`, 5; each 1000 long.
    let sections = [
        ("IPE 200", 1700.0 + 183.0 * 5.6 + (4.0 - PI) * 144.0),
        ("UPE 200", 1760.0 + 1068.0 + (2.0 - PI / 2.0) * 169.0),
        ("L 80x8", 1216.0),
        ("CHS 114.3x5", PI * (57.15 * 57.15 - 52.15 * 52.15)),
        ("SHS 100x5", 1900.0 - (4.0 - PI) * 75.0),
    ];
    let mut session = real();
    for (row, (profile, area)) in sections.into_iter().enumerate() {
        let y = 500.0 * row as f64;
        let beam = json!({"start": [0, y, 0], "end": [1000, y, 0], "profile": profile});
        let id = made(&run(&mut session, "beam.steel", beam), "element");
        assert_volume(&mut session, id, area * 1000.0);
        // Longer by 200, and 300 of that cut off square.
        run(
            &mut session,
            "modify.length",
            json!({"elements": [id], "by": 200, "end": "end"}),
        );
        run(
            &mut session,
            "joint.plane_cut",
            json!({"elements": [id], "point": [900, y, 0], "normal": [1, 0, 0], "keep": [0, y, 0]}),
        );
        assert_volume(&mut session, id, area * 900.0);
        if profile == "IPE 200" {
            // Moving the cut to 1100 takes 200, although the blank already goes to 1200.
            let goal = json!({"elements":[id],"way":"length","to":[1100,y,0]});
            let out = run(&mut session, "modify.stretch", goal);
            assert_volume(&mut session, id, area * 1100.0);
            assert!(
                out.notes
                    .iter()
                    .any(|n| n.en.contains("1100.0 (was 900.0)")),
                "{out:?}"
            );
            run(
                &mut session,
                "modify.stretch",
                json!({"elements":[id], "measure":1000}),
            );
            assert_volume(&mut session, id, area * 1000.0);
        }
    }
}

#[test]
fn aligning_a_spliced_end_reports_the_part_that_misses() {
    for degrees in [0_f64, 23.0] {
        let mut session = real();
        let a = beam(&mut session, [0.0; 3], [1310.0, 0.0, 0.0], 126.0, 206.0);
        let b = beam(
            &mut session,
            [1310.0, 0.0, 0.0],
            [3030.0, 0.0, 0.0],
            126.0,
            206.0,
        );
        let splice = json!({"first":a,"second":b,"kind":"hooked_scarf","length":380,"step":32,"wedge":18,"face_clearance":3});
        run(&mut session, "joint.splice", splice);
        if degrees != 0.0 {
            let turn =
                json!({"elements":[a,b],"angle":degrees.to_radians(),"about":"z","centre":[0,0,0]});
            run(&mut session, "modify.rotate", turn);
        }
        let align = json!({"elements":[a,b],"side":"right","at":[3000,0,0],"distance":11});
        let out = run(&mut session, "modify.align", align);
        let message = out
            .notes
            .iter()
            .find(|m| m.en.contains("alignment target"))
            .unwrap();
        assert!(
            message.en.contains("#1") && !message.en.contains("#2"),
            "{message:?}"
        );
        if degrees == 0.0 {
            // The splice takes half the difference between the two moves: 3011 - (3030 - 1500)/2.
            assert_eq!(tongues::reach(&mut session, a)[1][0], 2246.0);
            assert_eq!(tongues::reach(&mut session, b)[1][0], 3011.0);
        }
    }
}

#[test]
fn plain_parts_have_the_volumes_of_their_dimensions() {
    let mut session = real();
    beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "beam.round",
        json!({"start": [0, 1000, 0], "end": [2000, 1000, 0], "diameter": 160}),
    );
    run(
        &mut session,
        "panel.create",
        json!({"origin": [0, 3000, 0], "length": 2000, "width": 1000}),
    );
    session.wait_idle();
    assert!((volume_of(&session, 80.0) - 48_000_000.0).abs() < 1.0);
    let round = std::f64::consts::PI * 80.0 * 80.0 * 2000.0;
    assert!((volume_of(&session, 160.0) - round).abs() / round < 1e-6);
    assert!((volume_of(&session, 1000.0) - 36_000_000.0).abs() < 1.0);
    // All six sides of the beam: 2 * (0.08 * 0.2 + 3 * 0.08 + 3 * 0.2) = 1.712 m2.
    let list = json!({"name": "F", "columns": "surface; width", "sort": "width"});
    run(&mut session, "list.layout", list);
    let list = session.list("own:F", None).unwrap();
    assert!(
        matches!(list.rows[0].cells[0], Cell::Number { value, .. } if (value - 1.712).abs() < 1e-6),
        "{:?}",
        list.rows[0]
    );
    assert!(session.evaluation_notes().is_empty());
}

/// The volume of the post by hand, and all volumes the same in the list, the picture and the STEP file.
#[test]
fn the_gable_truss_has_the_same_volumes_in_the_list_the_picture_and_the_step_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    build_truss(&mut session);
    session.wait_idle();
    assert_eq!(session.evaluation_notes(), vec![]);
    assert!(session.joints().iter().all(|j| j.issue.is_none()));
    // The volumes in the list, one entry per element.
    let table = session.list("production", None).unwrap();
    let ix = |k: &str| table.columns.iter().position(|c| c.key == k).unwrap();
    let mut listed = Vec::new();
    for row in &table.rows {
        if let (Cell::Number { value, .. }, Cell::Integer(q)) =
            (&row.cells[ix("volume_each")], &row.cells[ix("count")])
        {
            listed.extend((0..*q).map(|_| value * 1e9));
        }
    }
    assert_eq!(listed.len(), 4);
    // The post: 100 x 100 x 1500, plus a tenon of 40 x 60 x 60 that reaches into the tie, less
    // the 20 mm peg hole, which meets the post only in the 60 mm width of the tenon.
    let peg = std::f64::consts::PI * 10.0 * 10.0 * 60.0;
    let post = 100.0 * 100.0 * 1500.0 + 40.0 * 60.0 * 60.0 - peg;
    let near = |a: f64, b: f64, share: f64| (a - b).abs() / b < share;
    assert!(
        listed.iter().any(|v| near(*v, post, 1e-6)),
        "post {post} in {listed:?}"
    );

    let scene = session.scene();
    assert!(scene.items.iter().all(|item| !item.stale));
    let items = scene.items.iter();
    let mut drawn: Vec<f64> = items.map(|item| item.mesh.enclosed_volume()).collect();
    let path = dir.path().join("truss.step");
    run(&mut session, "file.export_step", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    let back = frato_kernel::from_step(&text).unwrap();
    for (_, solid) in &back {
        solid.check().unwrap();
    }
    let mut read: Vec<f64> = back.iter().map(|(_, s)| s.volume().unwrap()).collect();
    listed.sort_by(f64::total_cmp);
    // The picture has flat sides around the peg holes, a small part of the wood.
    for (what, volumes, share) in [("picture", &mut drawn, 1e-4), ("STEP", &mut read, 1e-6)] {
        volumes.sort_by(f64::total_cmp);
        assert_eq!(volumes.len(), listed.len(), "{what}");
        for (a, b) in volumes.iter().zip(&listed) {
            assert!(near(*a, *b, share), "{what}: {volumes:?} {listed:?}");
        }
    }
}

#[test]
fn a_mitre_leaves_its_gap() {
    let mut session = real();
    // The corner of a frame, 100 wide and 120 high: the first lies at y from 0 to 100, the second at x from 900 to 1000. The
    // cut goes from the outer corner 1000, 0 to the inner one 900, 100, so on the average the first is 950 long and the second
    // begins at 50. A gap takes half of its measure from each, square to the cut and so by sqrt 2 more along the timber.
    let first = beam(&mut session, [0.0; 3], [900.0, 0.0, 0.0], 100.0, 120.0);
    let second = beam(
        &mut session,
        [1000.0, 60.0, 0.0],
        [1000.0, 800.0, 0.0],
        100.0,
        120.0,
    );
    let mut made_of = json!({"first": first, "second": second, "gap": 101});
    let why = run_err(&mut session, "joint.ridge", made_of.clone()).to_string();
    assert!(why.contains("allowed range 0 to 100"), "{why}");
    made_of["gap"] = json!(10);
    let joint = made(&run(&mut session, "joint.ridge", made_of), "joint");
    for gap in [10.0, 0.0] {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": joint, "params": {"gap": gap}}),
        );
        for (id, length) in [(first, 950.0), (second, 750.0)] {
            let along = length - gap / 2.0 * 2f64.sqrt();
            assert_volume(&mut session, id, 100.0 * 120.0 * along);
        }
        assert_eq!(opens_in_version_5(&mut session), gap == 0.0);
    }
}

#[test]
fn framing_joints_have_the_volumes_derived_by_hand() {
    // Each joint takes its volume from the one beam and gives it to the other, whose length was
    // drawn up to the face.
    let expect = |session: &mut Session, name: &str, volumes: &[(f64, f64)]| {
        session.wait_idle();
        assert_eq!(session.evaluation_notes(), vec![], "{name}");
        for (width, volume) in volumes {
            let found = volumes_of(session, *width);
            assert!(
                !found.is_empty() && found.iter().all(|v| (v - volume).abs() < 1.0),
                "{name}: {width} wide has {found:?}, not {volume}"
            );
        }
    };
    let mut session = real();
    let beams = framing_beams(&mut session);
    let step = made(
        &run(
            &mut session,
            "joint.step",
            json!({"guest": beams.strut, "host": beams.sill}),
        ),
        "joint",
    );
    // The strut covers 160 * sqrt 2 of the sill. Toe, 40 deep: a triangle over all of it. Heel, 40
    // deep at 45 degrees: 40^2. Double: a heel of 50 with 50^2, which takes 100 of the cover, and
    // the triangle of the toe over the rest.
    let cover = 160.0 * std::f64::consts::SQRT_2;
    let areas = [
        ("toe", 40.0 * cover / 2.0),
        ("heel", 1600.0),
        ("double", 2500.0 + 40.0 * (cover - 100.0) / 2.0),
    ];
    for (kind, area) in areas {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": step, "params": {"kind": kind}}),
        );
        let (sill, strut) = (72_000_000.0 - 100.0 * area, 16_000_000.0 + 100.0 * area);
        expect(&mut session, kind, &[(120.0, sill), (100.0, strut)]);
    }

    // The joist, 80 x 160: a dovetail 30 long, 50 wide at the tip (70 percent, in whole tens), 120
    // high; the neck is 60 * tan 15 narrower. It takes the clearance of 2 out of the sill alone.
    run(&mut session, "joint.delete", json!({"joint": step}));
    let dovetail = made(
        &run(
            &mut session,
            "joint.dovetail",
            json!({"guest": beams.joist, "host": beams.sill}),
        ),
        "joint",
    );
    let (tan, cos) = (15.0_f64.to_radians().tan(), 15.0_f64.to_radians().cos());
    let neck = 50.0 - 60.0 * tan;
    let plan = 30.0 * (neck + 50.0) / 2.0;
    let roomy = 32.0 * (neck + 4.0 / cos + 32.0 * tan);
    let joist = 80.0 * 160.0 * 1000.0 + 120.0 * plan;
    for (clearance, pocket) in [(0, plan), (2, roomy)] {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": dovetail, "params": {"clearance": clearance}}),
        );
        let sill = 72_000_000.0 - 120.0 * pocket;
        expect(&mut session, "dovetail", &[(120.0, sill), (80.0, joist)]);
    }

    // Two beams of 60 x 240 x 1000 in line: whatever the length, each grows by half of it and loses
    // half the height on all of it. A clearance of 3 takes a slice off each, as high as the tip of
    // the other one: half the height, a sixth of it, or half of the height and the hook.
    let [first, second] = beams_in_line(&mut session, 9000.0);
    let splice = made(
        &run(
            &mut session,
            "joint.splice",
            json!({"first": first, "second": second, "clearance": 3}),
        ),
        "joint",
    );
    for (kind, tip) in [("half_lap", 120.0), ("scarf", 40.0), ("hooked", 140.0)] {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": splice, "params": {"kind": kind}}),
        );
        let each = 60.0 * 240.0 * 1000.0 - 3.0 * 60.0 * tip;
        expect(&mut session, kind, &[(60.0, each)]);
    }

    // With 4 between the faces each gives 2 more over the 480 of the joint, and over the clearance. Blunt ends and hooks are 50
    // high now, and wedges of 20 take 50 of the height over another 10 from each. The program before this one, which read
    // version 5, knows none of this and has to be told by the version of the file.
    run(
        &mut session,
        "assembly.create",
        json!({"elements": [first]}),
    );
    assert!(opens_in_version_5(&mut session));
    // That version would open a drawing with one of these without a word, and lose it when it is saved.
    let measured = json!({"points": [[0, 0, 0], [1000, 0, 0]], "through": [0, 500, 0]});
    for (command, params) in [
        ("aid.dimension", measured),
        ("assembly.number", json!({"prefix": "B"})),
        ("field.set", json!({"key": "Etikett", "fill": "{name}"})),
    ] {
        run(&mut session, command, params);
        assert!(!opens_in_version_5(&mut session), "{command}");
        run(&mut session, "edit.undo", json!({}));
    }
    for (kind, tip, hook) in [
        ("half_lap", 120.0, None),
        ("scarf", 50.0, Some(0.0)),
        ("hooked", 145.0, Some(500.0)),
        ("hooked_scarf", 50.0, Some(500.0)),
    ] {
        let mut params = json!({"kind": kind, "face_clearance": 4});
        if let Some(hook) = hook {
            params["step"] = json!(50);
            params["wedge"] = json!(hook / 25.0);
        }
        let edited = json!({"joint": splice, "params": params});
        run(&mut session, "joint.edit", edited);
        let lost = 3.0 * (tip + 2.0) + 2.0 * 480.0 + hook.unwrap_or(0.0);
        let each = 60.0 * (240.0 * 1000.0 - lost);
        expect(&mut session, kind, &[(60.0, each)]);
        assert!(!opens_in_version_5(&mut session), "{kind}");
    }
    // What the next kind does not have goes with the old one; what it cannot have is refused.
    let straight = json!({"joint": splice, "params": {"kind": "half_lap", "face_clearance": 0}});
    run(&mut session, "joint.edit", straight);
    let each = 60.0 * (240.0 * 1000.0 - 3.0 * 120.0);
    expect(&mut session, "straight again", &[(60.0, each)]);
    for (params, says) in [
        (json!({"wedge": 20}), "wedges sit at a hook"),
        (json!({"step": 20}), "no blunt ends"),
        (
            json!({"kind": "hooked", "wedge": 90, "length": 90}),
            "shorter than the splice",
        ),
    ] {
        let edited = json!({"joint": splice, "params": params});
        let refused = format!("{:?}", run_err(&mut session, "joint.edit", edited));
        assert!(refused.contains(says), "{params}: {refused}");
    }
    // No slope is left between ends of half the height, and no hook where the room between the faces is as high.
    for (params, says) in [
        (json!({"kind": "scarf", "step": 120}), "must stay below 120"),
        (
            json!({"kind": "hooked", "step": 20, "face_clearance": 20}),
            "must stay below 20",
        ),
        // Below this hook are 20, and the room takes 25 of them: the end would fall off.
        (
            json!({"kind": "hooked", "step": 200, "face_clearance": 50}),
            "must stay below 240",
        ),
    ] {
        let mut asked = json!({"first": first, "second": second});
        asked
            .as_object_mut()
            .unwrap()
            .extend(params.as_object().unwrap().clone());
        let refused = format!("{:?}", run_err(&mut session, "joint.splice", asked));
        assert!(refused.contains(says), "{params}: {refused}");
    }

    // Two crossing beams, 70 and 90 by 200, a quarter out of the first. A clearance of 8 makes the
    // depth to share 208 and each notch 16 wider than the other beam.
    let first = [[0.0, 12_000.0, 0.0], [1000.0, 12_000.0, 0.0]];
    let first = beam(&mut session, first[0], first[1], 70.0, 200.0);
    let second = [[500.0, 11_500.0, 0.0], [500.0, 12_500.0, 0.0]];
    let second = beam(&mut session, second[0], second[1], 90.0, 200.0);
    run(
        &mut session,
        "joint.half_lap",
        json!({"first": first, "second": second, "ratio": 0.25, "clearance": 8}),
    );
    let first = 70.0 * (200.0 * 1000.0 - 106.0 * 52.0);
    let second = 90.0 * (200.0 * 1000.0 - 86.0 * 156.0);
    expect(&mut session, "half lap", &[(70.0, first), (90.0, second)]);
}

/// A shed roof of 5 degrees, 80 x 200 over two purlins 140 x 240 whose outer sides are 3000 apart. The
/// rafter goes on by 500 below and by 860 above, and is let in 52.25 deep, plumb, at the outer sides. So
/// each notch is 140 wide and in the middle 52.25 - 70 x tan 5 deep.
#[test]
fn a_flat_rafter_is_notched_only_over_its_purlins() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let (sin, cos) = 5.0_f64.to_radians().sin_cos();
    let rise = sin / cos;
    // The underside of the rafter; the top of a purlin lies 52.25 above it at its outer side.
    let under = |x: f64| x * rise - 52.25;
    let ends = [-500.0, 4000.0].map(|x| [x, -40.0, under(x)]);
    let rafter = beam(&mut session, ends[0], ends[1], 80.0, 200.0);
    let mut all = vec![rafter];
    for x in [0.0, 3000.0] {
        let side = [-1000.0, 1000.0].map(|y| [x + 140.0, y, x * rise - 240.0]);
        let purlin = beam(&mut session, side[0], side[1], 140.0, 240.0);
        run(
            &mut session,
            "joint.birdsmouth",
            json!({"rafter": rafter, "purlin": purlin, "depth": 60}),
        );
        all.push(purlin);
    }
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": all, "name": "Pultdach", "material": "KVH"}),
    );
    let (volume, corners) = wood(&mut session, rafter);
    let notch = 80.0 * 140.0 * (52.25 - 70.0 * rise);
    let by_hand = 80.0 * 200.0 * 4500.0 / cos - 2.0 * notch;
    assert!(
        (volume - by_hand).abs() < 1.0,
        "{volume}, by hand {by_hand}"
    );
    // The second shoulder over the upper purlin, and behind it the rafter as high as it was drawn.
    for (x, z) in [
        (3140.0, 3000.0 * rise),
        (3140.0, under(3140.0)),
        (4000.0, under(4000.0)),
        (4000.0 - 200.0 * sin, under(4000.0) + 200.0 * cos),
    ] {
        let place = [x, 40.0, z].map(|at| (at * 100.0).round() as i64);
        let is_there = |corner: &[i64; 3]| (0..3).all(|k| (corner[k] - place[k]).abs() <= 1);
        assert!(corners.iter().any(is_there), "{place:?} in {corners:?}");
    }
    let check = run(&mut session, "model.check", json!({}));
    assert_eq!(check.value["findings"], json!([]));

    // Along the rafter a place at x on its underside is (x + 500) / cos 5 from the foot, and what lies
    // plumb above it by h is h x sin 5 further on. The sheet has both shoulders of both notches.
    let path = dir.path().join("rafter.svg");
    let print = json!({"elements": [rafter], "path": path, "language": "en"});
    run(&mut session, "sheet.part", print);
    let sheet = std::fs::read_to_string(&path).unwrap();
    for (x, h) in [(0.0, 52.25), (140.0, 52.25 - 140.0 * rise)] {
        for x in [x, x + 3000.0] {
            let along = (x + 500.0) / cos;
            for at in [along, along + h * sin] {
                assert!(sheet.contains(&format!(">{at:.1}<")), "{at:.1} in {sheet}");
            }
        }
    }
}

/// A post with two braces, pegged like it, under the high purlin of a shed roof. The lower purlin has its top at
/// 2490 and is as wide as the high one, 5500 before it, so from 5 to 8 degrees that goes up by 5500 x (tan 8 -
/// tan 5) = 291.8. The braces stay the same timbers with the same holes, only higher; so does the head of the
/// post, whose foot stays.
#[test]
fn braces_go_up_with_the_purlin_of_a_roof_and_keep_their_leg() {
    let mut session = real();
    let rise = |degrees: f64| 5500.0 * degrees.to_radians().tan();
    let outline = [[0, 0, 0], [7200, 0, 0], [7200, 5640, 0], [0, 5640, 0]];
    run(
        &mut session,
        "roof.create",
        json!({"outline": outline, "shape": "shed", "pitch": 5_f64.to_radians(), "height": 2490,
            "verge": 0, "plate_width": 140, "ridge_width": 140, "ridge_height": 240}),
    );
    let under = 2490.0 + rise(5.0) - 240.0;
    let elements = session.elements();
    let purlin = elements.iter().find(|e| e.name == "Firstpfette").unwrap();
    let foot = [2930.0, 5500.0, 0.0];
    let post = beam(&mut session, foot, [2930.0, 5500.0, under], 140.0, 140.0);
    let pair = [post, purlin.id];
    run(
        &mut session,
        "joint.tenon",
        json!({"guest": post, "host": purlin.id}),
    );
    let braces = json!({"elements": pair, "leg": 600});
    let braces = run(&mut session, "joint.brace", braces);
    let braces: Vec<u64> = serde_json::from_value(braces.value["elements"].clone()).unwrap();
    // The axis of a brace goes into the purlin 600 - 50 x sqrt 2 from the side of the post.
    let head = 70.0 + 600.0 - 50.0 * 2.0_f64.sqrt() + 40.0;
    for x in [3000.0 - head, 3000.0, 3000.0 + head] {
        let ends = [5500.0, 5640.0].map(|y| [x, y, under + 40.0]);
        let peg = json!({"kind": "dowel", "diameter": 16, "start": ends[0], "end": ends[1]});
        run(&mut session, "fastener.create", peg);
    }
    let tops = |session: &mut Session, id: u64, above: f64| {
        let (volume, corners) = wood(session, id);
        let above = (above * 100.0).round() as i64;
        let tops: Vec<[i64; 3]> = corners.into_iter().filter(|at| at[2] > above).collect();
        (volume, tops)
    };
    let was: Vec<_> = braces
        .iter()
        .map(|id| tops(&mut session, *id, 0.0))
        .collect();
    let head_was = tops(&mut session, post, 1000.0);

    let steeper = json!({"pitch": 8_f64.to_radians()});
    let out = run(&mut session, "roof.edit", steeper);
    let by = rise(8.0) - rise(5.0);
    let is_higher = |was: &[[i64; 3]], is: &[[i64; 3]]| {
        let up = (by * 100.0).round() as i64;
        assert!(was.len() > 8);
        let same = |a: &[i64; 3], b: &[i64; 3]| {
            let lifted = [a[0], a[1], a[2] + up];
            (0..3).all(|k| (lifted[k] - b[k]).abs() <= 2)
        };
        was.iter().all(|a| is.iter().any(|b| same(a, b)))
    };
    for (id, (volume, corners)) in braces.iter().zip(was) {
        let (now, is) = tops(&mut session, *id, 0.0);
        assert!((now - volume).abs() < 1.0, "{now} was {volume}");
        assert!(is_higher(&corners, &is), "{corners:?} to {is:?}");
        let told = format!("#{id} Kopfband");
        assert!(out.notes.iter().any(|n| n.de.contains(&told)), "{out:?}");
    }
    let (volume, corners) = tops(&mut session, post, 1000.0);
    assert!((volume - head_was.0 - 140.0 * 140.0 * by).abs() < 1.0);
    assert!(is_higher(&head_was.1, &corners), "{corners:?}");
}

/// Timbers 100 x 100 x 4000. Two of them have a notch of 100 right through at 1000: 1000 and 2900 stay. In a
/// third two notches meet that go half through, from below and from above: neither does it alone. A fourth
/// is notched half through only, and so are the first and the third at another place: those joints are not named.
#[test]
fn a_timber_that_its_joints_cut_apart_is_found_with_them() {
    let mut session = real();
    let notched = |session: &mut Session, y: f64, x: f64, z: [f64; 2]| {
        let host = [[0.0, y, 0.0], [4000.0, y, 0.0]];
        let there = session.elements();
        let host = match there.iter().find(|e| e.name == format!("{y}")) {
            Some(there) => there.id,
            None => {
                let host = beam(session, host[0], host[1], 100.0, 100.0);
                let name = json!({"elements": [host], "name": format!("{y}")});
                run(session, "edit.attributes", name);
                host
            }
        };
        let guest = [[x + 100.0, y - 300.0, z[0]], [x + 100.0, y + 300.0, z[0]]];
        let guest = beam(session, guest[0], guest[1], 100.0, z[1] - z[0]);
        let notch = json!({"hosts": [host], "guests": [guest], "clearance": 0});
        run(session, "joint.notch", notch);
        (host, session.joints().last().unwrap().id)
    };
    let one = notched(&mut session, 0.0, 1000.0, [-50.0, 150.0]);
    let two = notched(&mut session, 1000.0, 1000.0, [-50.0, 150.0]);
    let below = notched(&mut session, 2000.0, 2000.0, [-50.0, 50.0]);
    let above = notched(&mut session, 2000.0, 2000.0, [50.0, 150.0]);
    for y in [0.0, 2000.0] {
        notched(&mut session, y, 3000.0, [-50.0, 50.0]);
    }
    notched(&mut session, 3000.0, 1000.0, [50.0, 150.0]);

    let check = run(&mut session, "model.check", json!({"find": ["apart"]}));
    let found = check.value["findings"].as_array().unwrap();
    let told: Vec<_> = found
        .iter()
        .map(|f| (f["elements"][0].as_u64().unwrap(), &f["text"]["de"]))
        .collect();
    let by_one = |(host, joint): (u64, u64), y: u32| {
        (
            host,
            format!(
                "Holz #{host} {y} wird in 2 Stücke zerschnitten, 1000 und 2900 mm lang. Das macht Verbindung #{joint} (Ausklinkung)."
            ),
        )
    };
    let both = format!(
        "Holz #{} 2000 wird in 2 Stücke zerschnitten, 2000 und 1900 mm lang. Das machen die Verbindungen #{} (Ausklinkung) und #{} (Ausklinkung).",
        below.0, below.1, above.1
    );
    let expected = [by_one(one, 0), by_one(two, 1000), (below.0, both)];
    let expected: Vec<_> = expected
        .iter()
        .map(|(host, text)| (*host, json!(text)))
        .collect();
    let told: Vec<_> = told
        .into_iter()
        .map(|(host, text)| (host, text.clone()))
        .collect();
    assert_eq!(told, expected);
    // In the middle of the gap.
    assert_eq!(found[0]["place"], json!([1050.0, 50.0, 50.0]));
}

#[test]
fn plane_cut_and_notch_remove_the_volumes_derived_by_hand() {
    let mut session = real();
    // A 200 x 200 x 2000 host crossed by a 50 x 50 guest, wholly inside its height: the notch
    // takes 50 x 50 x 200.
    let host = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 200.0, 200.0);
    let guest = beam(
        &mut session,
        [1000.0, -500.0, 75.0],
        [1000.0, 500.0, 75.0],
        50.0,
        50.0,
    );
    // A 100 x 100 x 1000 beam cut off at x = 600 keeping x = 0: 100 x 100 x 600.
    let long = beam(
        &mut session,
        [0.0, 3000.0, 0.0],
        [1000.0, 3000.0, 0.0],
        100.0,
        100.0,
    );
    run(
        &mut session,
        "joint.plane_cut",
        json!({"elements": [long], "point": [600, 3000, 0], "normal": [1, 0, 0],
            "keep": [0, 3000, 0]}),
    );
    run(
        &mut session,
        "joint.notch",
        json!({"hosts": [host], "guests": [guest], "clearance": 0}),
    );
    session.wait_idle();
    assert!((volume_of(&session, 100.0) - 6_000_000.0).abs() < 1.0);
    assert!((volume_of(&session, 200.0) - 79_500_000.0).abs() < 1.0);
    // The guest is unchanged: only the host takes its shape.
    assert!((volume_of(&session, 50.0) - 2_500_000.0).abs() < 1.0);

    // 5 mm of clearance on every side: 60 x 60 x 200.
    let id = session
        .joints()
        .iter()
        .find(|j| j.edit_command == "joint.notch")
        .unwrap()
        .id;
    run(
        &mut session,
        "joint.edit",
        json!({"joint": id, "params": {"clearance": 5}}),
    );
    session.wait_idle();
    let with_clearance = volume_of(&session, 200.0);
    assert!(
        (with_clearance - 79_280_000.0).abs() < 1.0,
        "{with_clearance}"
    );
    assert!(session.evaluation_notes().is_empty());
}

/// The volume of one part, from the list.
/// Cut at 45 degrees where its axis is 3900.043 along; 200 high, it goes on for 100 more on one side. The lists
/// round 4000.043 up. A length reckoned from the exact one is met: 2500 on the solid.
#[test]
fn the_finished_length_is_there_without_the_rounding_of_the_lists() {
    let mut session = real();
    let id = beam(&mut session, [0.0; 3], [5000.0, 0.0, 0.0], 100.0, 200.0);
    let cut = json!({"elements": [id], "point": [3900.043, 0, 100], "normal": [1, 0, 1], "keep": [0, 0, 0]});
    run(&mut session, "joint.plane_cut", cut);
    session.wait_idle();
    let length = session.finished_length(id).unwrap();
    assert!((length - 4000.043).abs() < 1e-3, "{length}");
    assert_eq!(session.elements()[0].cut_length, Some(4000.1));
    let change = json!({"elements": [id], "end": "end", "by": 2500.0 - length});
    run(&mut session, "modify.length", change);
    assert_eq!(session.finished_length(id), None, "not worked out yet");
    session.wait_idle();
    let length = session.finished_length(id).unwrap();
    assert!((length - 2500.0).abs() < 1e-3, "{length}");
    assert_eq!(session.finished_length(99), None);

    // Drawn 2880 long, with a tenon of 60 at the end, and cut off at 400: from 400 to 2940 it is shorter than drawn, and
    // the tenon stands out all the same.
    let ends = [[0.0, 2000.0, 0.0], [2880.0, 2000.0, 0.0]];
    let rail = beam(&mut session, ends[0], ends[1], 100.0, 200.0);
    let ends = [[3080.0, 1000.0, 0.0], [3080.0, 3000.0, 0.0]];
    let header = beam(&mut session, ends[0], ends[1], 200.0, 200.0);
    let hung = json!({"guest": rail, "host": header, "length": 60});
    run(&mut session, "joint.tenon", hung);
    let cut = json!({"elements": [rail], "point": [400, 2000, 0], "normal": [1, 0, 0], "keep": [1000, 2000, 0]});
    run(&mut session, "joint.plane_cut", cut);
    session.wait_idle();
    let (from, to) = session.reaches(rail).unwrap();
    assert!(
        (from - 400.0).abs() < 1e-3 && (to - 2940.0).abs() < 1e-3,
        "{from} {to}"
    );
}

/// The length of the finished timber, measured along its axis, is what is bought, sawn and drawn, and stands in
/// the BTLx file.
#[test]
fn lists_orders_and_sheets_have_the_length_of_the_finished_part() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    // All 100 x 200 and drawn 5000 long. One is cut square at 4000. One is cut at 45 degrees where its axis is
    // 4000 along: 200 high, it goes on for 100 more on one side. One is hung into a header with a tenon of 60.
    let mut row = |y: f64, name: &str| {
        let id = beam(&mut session, [0.0, y, 0.0], [5000.0, y, 0.0], 100.0, 200.0);
        run(
            &mut session,
            "edit.attributes",
            json!({"elements": [id], "name": name, "material": "C24"}),
        );
        id
    };
    let [square, slanted, tenon] =
        [(0.0, "Gerade"), (1000.0, "Schräg"), (2000.0, "Zapfen")].map(|(y, name)| row(y, name));
    for (id, y, normal) in [(square, 0.0, [1, 0, 0]), (slanted, 1000.0, [1, 0, 1])] {
        let cut =
            json!({"elements": [id], "point": [4000, y, 100], "normal": normal, "keep": [0, y, 0]});
        run(&mut session, "joint.plane_cut", cut);
    }
    let post = [[5200.0, 1000.0, 0.0], [5200.0, 3000.0, 0.0]];
    let post = beam(&mut session, post[0], post[1], 200.0, 200.0);
    let hung = json!({"guest": tenon, "host": post, "length": 60});
    run(&mut session, "joint.tenon", hung);
    session.wait_idle();
    assert_eq!(session.evaluation_notes(), vec![]);

    let by_hand = [(square, 4000.0), (slanted, 4100.0), (tenon, 5060.0)];
    for (list, key) in [("production", "length"), ("order", "order_length")] {
        let table = session.list(list, None).unwrap();
        let at = table.columns.iter().position(|c| c.key == key).unwrap();
        for (id, length) in by_hand {
            let row = table.rows.iter().find(|row| row.elements.contains(&id));
            let Cell::Number { value, .. } = row.unwrap().cells[at] else {
                panic!("{list}: {row:?}");
            };
            assert!((value - length).abs() < 1e-3, "{list}, #{id}: {value}");
        }
    }
    let plan = json!({"stock": "6000", "path": dir.path().join("plan.csv")});
    let plan = run(&mut session, "list.cutting", plan);
    let mut sawn = Vec::new();
    for group in plan.value["groups"].as_array().unwrap() {
        for bar in group["bars"].as_array().unwrap() {
            for piece in bar["pieces"].as_array().unwrap() {
                sawn.push(piece["length"].as_f64().unwrap().round());
            }
        }
    }
    sawn.sort_by(f64::total_cmp);
    assert_eq!(sawn, [2000.0, 4000.0, 4100.0, 5060.0]);

    for (id, length) in by_hand {
        let view = session
            .elements()
            .into_iter()
            .find(|view| view.id == id)
            .unwrap();
        assert_eq!(view.length, 5000.0);
        assert!(
            (view.cut_length.unwrap() - length).abs() < 1e-3,
            "#{id}: {view:?}"
        );
        let path = dir.path().join("sheet.svg");
        run(
            &mut session,
            "sheet.part",
            json!({"elements": [id], "path": path}),
        );
        let sheet = std::fs::read_to_string(&path).unwrap();
        assert!(
            sheet.contains(&format!(">{length:.0}</text>")),
            "#{id}: {length}"
        );
        // The shoulder of the tenon is at 5000; on the others nothing is there any more.
        let is_raw = sheet.contains(">5000</text>");
        assert_eq!(is_raw, id == tenon, "#{id} is drawn with its raw length");
        let path = dir.path().join("part.btlx");
        run(
            &mut session,
            "file.export_btlx",
            json!({"elements": [id], "path": path}),
        );
        let file = std::fs::read_to_string(&path).unwrap();
        let part = file.lines().find(|line| line.contains("<Part ")).unwrap();
        assert!(part.contains(&format!(" Length=\"{length:.0}\"")), "{part}");
    }

    // What is bought: one drawn 4000 long is the same as the one that was cut there.
    let plain = beam(
        &mut session,
        [0.0, 5000.0, 0.0],
        [4000.0, 5000.0, 0.0],
        100.0,
        200.0,
    );
    let alike = json!({"elements": [plain], "name": "Gerade", "material": "C24"});
    run(&mut session, "edit.attributes", alike);
    run(&mut session, "list.number", json!({"purpose": "order"}));
    let order = |id: u64| {
        session
            .elements()
            .into_iter()
            .find(|view| view.id == id)
            .unwrap()
            .order_number
    };
    assert!(order(plain).is_some() && order(plain) == order(square));

    // Five that are drawn unequally long and end alike are one part in the file: 900 long, whatever is cut off.
    let mut alike = Vec::new();
    for y in [6000.0, 7000.0, 8000.0, 9000.0, 10_000.0] {
        let end = [y / 5.0, y, 0.0];
        let id = beam(&mut session, [0.0, y, 0.0], end, 100.0, 200.0);
        let cut =
            json!({"elements": [id], "point": [900, y, 0], "normal": [1, 0, 0], "keep": [0, y, 0]});
        run(&mut session, "joint.plane_cut", cut);
        alike.push(id);
    }
    let named = json!({"elements": alike, "name": "Sparren"});
    run(&mut session, "edit.attributes", named);
    let path = dir.path().join("alike.btlx");
    let file = json!({"elements": alike, "path": path});
    run(&mut session, "file.export_btlx", file);
    let file = std::fs::read_to_string(&path).unwrap();
    let parts: Vec<&str> = file
        .lines()
        .filter(|line| line.contains("<Part "))
        .collect();
    let is_one = matches!(parts[..], [part] if part.contains("Count=\"5\" Length=\"900\""));
    assert!(is_one, "{parts:?}");
    let [a, b, ..] = alike[..] else { panic!() };

    // The window shows three notes. A cut that the file cannot say (nearly along the timber) comes first, before what
    // is left out on purpose.
    let along =
        json!({"elements": [a], "point": [0, 0, 60], "normal": [0.0005, 0, 1], "keep": [0, 0, 0]});
    run(&mut session, "joint.plane_cut", along);
    let sill = json!({"elements": [b], "material": "Aluminium"});
    run(&mut session, "edit.attributes", sill);
    let file = json!({"elements": [a, b], "path": dir.path().join("less.btlx")});
    let notes = run(&mut session, "file.export_btlx", file).notes;
    let order = ["1 note", "Plane cut, 1 time", "1 × Aluminium"];
    for (at, words) in order.into_iter().enumerate() {
        assert!(notes[at].en.contains(words), "{words}: {notes:?}");
    }
}

/// Whoever orders a timber by the hardware list gets the one that stood in the timber list before it was marked as bought.
#[test]
fn a_bought_timber_is_ordered_as_long_as_the_timber_list_had_it() {
    let mut session = real();
    // A post of 2100 up to its shoulder, with a tenon of 60 behind it: 2160. The side of the sill is at 2100.
    let post = beam(&mut session, [0.0; 3], [2100.0, 0.0, 0.0], 120.0, 120.0);
    let sill = [[2300.0, -500.0, 0.0], [2300.0, 500.0, 0.0]];
    let sill = beam(&mut session, sill[0], sill[1], 200.0, 200.0);
    let tenon = json!({"guest": post, "host": sill, "length": 60});
    run(&mut session, "joint.tenon", tenon);
    // A rafter at 45 degrees, 200 high and drawn 3000 long, ends plumb at the side of a purlin. Its lower edge meets that
    // side 2950 from the foot and the upper one, 200 x tan 45 later, at 3150: 150 beyond the drawn end.
    let slope = |along: f64| along * std::f64::consts::FRAC_1_SQRT_2;
    let side = slope(2950.0);
    let up = [slope(3000.0), 3000.0, slope(3000.0)];
    let rafter = beam(&mut session, [0.0, 3000.0, 0.0], up, 100.0, 200.0);
    let purlin = [2500.0, 3500.0].map(|y| [side + 200.0, y, 2000.0]);
    let purlin = beam(&mut session, purlin[0], purlin[1], 200.0, 400.0);
    let flush = json!({"guest": rafter, "host": purlin});
    run(&mut session, "joint.trim", flush);
    let plain = [[0.0, 6000.0, 0.0], [2500.0, 6000.0, 0.0]];
    let plain = beam(&mut session, plain[0], plain[1], 80.0, 160.0);
    // A panel has no length to saw and keeps the size of its outline.
    let panel = json!({"origin": [0, 8000, 0], "length": 2500, "width": 1250, "thickness": 22});
    let panel = made(&run(&mut session, "panel.create", panel), "element");
    session.wait_idle();
    assert_eq!(session.evaluation_notes(), vec![]);

    let by_hand = [
        (post, [2160.0, 120.0, 120.0]),
        (rafter, [3150.0, 100.0, 200.0]),
        (plain, [2500.0, 80.0, 160.0]),
        (panel, [2500.0, 1250.0, 22.0]),
    ];
    let table = session.list("production", None).unwrap();
    let at = table
        .columns
        .iter()
        .position(|c| c.key == "length")
        .unwrap();
    for (id, size) in by_hand.iter().filter(|(id, _)| *id != panel) {
        let row = table.rows.iter().find(|row| row.elements.contains(id));
        let Cell::Number { value, .. } = row.unwrap().cells[at] else {
            panic!("{row:?}");
        };
        assert!((value - size[0]).abs() < 1e-3, "#{id}: {value}");
    }
    let bought = json!({"elements": by_hand.map(|(id, _)| id), "bought": true});
    run(&mut session, "edit.attributes", bought);
    let list = run(&mut session, "list.hardware", json!({}));
    let rows = list.value["hardware"].as_array().unwrap();
    for (id, size) in by_hand {
        let row = rows.iter().find(|row| row["element"] == id).unwrap();
        assert_eq!(row["size"], json!(size), "#{id}");
    }
}

/// Kept below 400 and kept above 600: each cut is possible, both leave nothing.
#[test]
fn a_part_without_a_solid_is_named_when_a_list_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let id = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 100.0);
    for (at, keep) in [(400, 0), (600, 1000)] {
        let cut = json!({"elements": [id], "point": [at, 0, 0], "normal": [1, 0, 0], "keep": [keep, 0, 0]});
        run(&mut session, "joint.plane_cut", cut);
    }
    let list = json!({"path": dir.path().join("list.csv")});
    let written = run(&mut session, "list.export", list);
    let named = format!("Von #{id} gibt es keinen Körper.");
    assert!(
        written.notes.iter().any(|note| note.de.starts_with(&named)),
        "{:?}",
        written.notes
    );
    // Nobody saws it: the plan has the other one only, and says why.
    beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [700.0, 500.0, 0.0],
        100.0,
        100.0,
    );
    let path = dir.path().join("plan.csv");
    let plan = run(
        &mut session,
        "list.cutting",
        json!({"stock": "2000", "path": path, "language": "de"}),
    );
    let bars = plan.value["groups"][0]["bars"].as_array().unwrap();
    assert_eq!(bars.len(), 1);
    let sawn = bars[0]["pieces"].as_array().unwrap();
    assert_eq!((sawn.len(), sawn[0]["length"].as_f64()), (1, Some(700.0)));
    let named = format!("Nicht im Zuschnittplan: #{id}");
    assert!(
        plan.notes.iter().any(|note| note.de.contains(&named)),
        "{:?}",
        plan.notes
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("kein Körper: #{id}")), "{text}");

    // The window has the same notes as the file, and one more about the numbers that it proposes in brackets.
    let list = json!({"path": dir.path().join("list.csv")});
    let written = run(&mut session, "list.export", list);
    let shown = session.list("production", None).unwrap();
    let (more, same) = shown.notes.split_last().unwrap();
    assert_eq!(same, written.notes);
    assert!(more.de.contains("in Klammern"));
}

/// A bevel of 20 x 20 along the lower edge of a beam 100 wide and 200 high that is drawn by its corner at this y,
/// z = 0, and goes on from there to larger y and z.
fn bevel(session: &mut Session, id: u64, y: f64) {
    let plane = json!({"elements": [id], "point": [0, y + 100.0, 20], "normal": [0, 1, -1],
        "keep": [0, y, 100]});
    run(session, "joint.plane_cut", plane);
}

/// A joint that works on both pieces of a split beam goes on cutting both, and welding them gives the beam back.
#[test]
fn a_split_takes_no_cut_away_and_welding_gives_the_beam_back() {
    let mut session = real();
    // 6000 x 100 x 200: 120 000 000. One notch joint for two guests 80 wide that are let in by 40 at 500 and
    // 4500: 80 * 40 * 100 = 320 000 each. A bevel along the beam: 20 * 20 / 2 = 200 for every mm. A bore of 20
    // from the start along the axis, 4000 deep: 100 pi for every mm.
    let host = beam(&mut session, [0.0; 3], [6000.0, 0.0, 0.0], 100.0, 200.0);
    // One that runs along Y is drawn by its corner at the largest x.
    let guest = |x: f64| [[x + 40.0, -500.0, 160.0], [x + 40.0, 500.0, 160.0]];
    let guests = [500.0, 4500.0].map(|x| {
        let [from, to] = guest(x);
        beam(&mut session, from, to, 80.0, 40.0)
    });
    run(
        &mut session,
        "joint.notch",
        json!({"hosts": [host], "guests": guests}),
    );
    bevel(&mut session, host, 0.0);
    run(
        &mut session,
        "joint.drill",
        json!({"elements": [host], "start": [0, 50, 100], "direction": [1, 0, 0], "diameter": 20, "depth": 4000}),
    );
    // Another one is halved with a beam of its section that crosses at 3000: 100 * 100 * 100 from each. A hole
    // of 20 stands 5 beside the split at 3000 - 100: it only grazes the second piece of a third one.
    let halved = beam(
        &mut session,
        [0.0, 3000.0, 0.0],
        [6000.0, 3000.0, 0.0],
        100.0,
        200.0,
    );
    let cross = beam(
        &mut session,
        [3050.0, 2500.0, 0.0],
        [3050.0, 3500.0, 0.0],
        100.0,
        200.0,
    );
    run(
        &mut session,
        "joint.half_lap",
        json!({"first": halved, "second": cross}),
    );
    let grazed = beam(
        &mut session,
        [0.0, 6000.0, 0.0],
        [6000.0, 6000.0, 0.0],
        100.0,
        200.0,
    );
    run(
        &mut session,
        "joint.drill",
        json!({"elements": [grazed], "start": [2995, 6050, 200], "direction": [0, 0, -1], "diameter": 20}),
    );
    let bore = std::f64::consts::PI * 100.0;
    let whole = 120_000_000.0 - 2.0 * 320_000.0 - 6000.0 * 200.0 - 4000.0 * bore;
    assert_volume(&mut session, host, whole);
    assert_volume(&mut session, halved, 119_000_000.0);
    let joints = session.joints().len();

    let split =
        json!({"elements": [host, halved, grazed], "point": [3000, 0, 0], "normal": [1, 0, 0]});
    let split = run(&mut session, "modify.split", split);
    let second = |at: usize| split.value["pieces"][at][1].as_u64().unwrap();
    let (rest, other) = (second(0), second(1));
    let piece = 60_000_000.0 - 320_000.0 - 600_000.0;
    assert_volume(&mut session, host, piece - 3000.0 * bore);
    assert_volume(&mut session, rest, piece - 1000.0 * bore);
    for id in [halved, other] {
        assert_volume(&mut session, id, 59_500_000.0);
    }
    assert_volume(&mut session, cross, 19_000_000.0);
    assert!(session.joints().iter().all(|joint| joint.issue.is_none()));
    // What cannot be shared is named, with the piece that lacks it.
    let lost = format!("reichte auch in #{}", second(2));
    let lost = split.notes.iter().filter(|note| note.de.contains(&lost));
    assert_eq!(lost.count(), 1, "{:?}", split.notes);

    for pair in [[host, rest], [halved, other]] {
        run(&mut session, "modify.merge", json!({"elements": pair}));
    }
    assert_volume(&mut session, host, whole);
    assert_volume(&mut session, halved, 119_000_000.0);
    assert_volume(&mut session, cross, 19_000_000.0);
    assert_eq!(session.joints().len(), joints);
}

/// Two beams of 3000 in one line, only the first with a bevel and with a notch for a guest that lies over both
/// of them. Welded, the bevel ends where it ended. The notch follows its guest into the second beam, and
/// the program says so.
#[test]
fn a_cut_of_one_beam_does_not_grow_unseen_when_it_is_welded_to_another() {
    let mut session = real();
    let first = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 100.0, 200.0);
    let next = beam(
        &mut session,
        [3000.0, 0.0, 0.0],
        [6000.0, 0.0, 0.0],
        100.0,
        200.0,
    );
    bevel(&mut session, first, 0.0);
    // 80 wide over the joint, let in by 40: half of 80 * 40 * 100 from the first.
    let guest = [[3040.0, -500.0, 160.0], [3040.0, 500.0, 160.0]];
    let guest = beam(&mut session, guest[0], guest[1], 80.0, 40.0);
    run(
        &mut session,
        "joint.notch",
        json!({"hosts": [first], "guests": [guest]}),
    );
    assert_volume(&mut session, first, 60_000_000.0 - 600_000.0 - 160_000.0);

    let merged = run(
        &mut session,
        "modify.merge",
        json!({"elements": [first, next]}),
    );
    assert_volume(&mut session, first, 120_000_000.0 - 600_000.0 - 320_000.0);
    let said = |text: &str| merged.notes.iter().any(|note| note.de.contains(text));
    assert!(
        said(&format!("sie endet, wo #{first}")),
        "{:?}",
        merged.notes
    );
    assert!(said(&format!("wo #{next}")), "{:?}", merged.notes);
}

/// A split only takes the saw cut away. All beams are 100 x 200, so 1 mm of the length is 20 000. What
/// was cut off before does not come back as a timber, and no other timber gets wood back.
#[test]
fn a_split_leaves_no_timber_more_wood_than_it_had() {
    let along = |x: f64| json!([x, 0, 0]);
    let end =
        |x: f64, keep: f64| json!({"point": along(x), "normal": [1, 0, 0], "keep": along(keep)});
    let square = json!([1, 0, 0]);
    let slanted = json!([1, 0, 1]);
    let sqrt2 = 2.0_f64.sqrt();
    // The plane cuts, whether a block takes everything from 3000 on, whether another beam is halved with it at
    // 4000, the normal of the split at 3000, the gap, then by hand: the pieces, and what the saw takes.
    let refused = None;
    let cases = [
        (
            "whole",
            vec![],
            false,
            false,
            &square,
            10.0,
            Some((2, 200_000.0)),
        ),
        (
            "whole, slanted",
            vec![],
            false,
            false,
            &slanted,
            10.0,
            Some((2, 200_000.0 * sqrt2)),
        ),
        // The plane is where the beam ends already: 5 of the 10 are in front of it.
        (
            "rear cut off",
            vec![end(3000.0, 0.0)],
            false,
            false,
            &square,
            10.0,
            Some((1, 100_000.0)),
        ),
        (
            "front cut off",
            vec![end(3000.0, 6000.0)],
            false,
            false,
            &square,
            10.0,
            Some((1, 100_000.0)),
        ),
        (
            "front cut off, slanted",
            vec![json!({"point": along(3000.0), "normal": slanted, "keep": along(6000.0)})],
            false,
            false,
            &slanted,
            10.0,
            Some((1, 100_000.0 * sqrt2)),
        ),
        (
            "nothing to saw",
            vec![end(3000.0, 0.0)],
            false,
            false,
            &square,
            0.0,
            refused,
        ),
        (
            "in the offcut",
            vec![end(2900.0, 0.0)],
            false,
            false,
            &square,
            10.0,
            refused,
        ),
        (
            "20 left",
            vec![end(3010.0, 0.0), end(2990.0, 6000.0)],
            false,
            false,
            &square,
            30.0,
            refused,
        ),
        (
            "both cut",
            vec![end(5000.0, 0.0), end(1000.0, 6000.0)],
            false,
            false,
            &square,
            10.0,
            Some((2, 200_000.0)),
        ),
        (
            "rear taken by a block",
            vec![],
            true,
            false,
            &square,
            10.0,
            Some((1, 100_000.0)),
        ),
        (
            "a neighbour in the offcut",
            vec![end(3000.0, 0.0)],
            false,
            true,
            &square,
            10.0,
            Some((1, 100_000.0)),
        ),
    ];
    for (name, cuts, block, neighbour, normal, gap, by_hand) in cases {
        let mut session = real();
        let id = beam(&mut session, [0.0; 3], [6000.0, 0.0, 0.0], 100.0, 200.0);
        // Along Y, drawn by its corner at the largest x.
        let other = neighbour.then(|| {
            let line = [[4100.0, -500.0, 0.0], [4100.0, 500.0, 0.0]];
            let other = beam(&mut session, line[0], line[1], 100.0, 200.0);
            run(
                &mut session,
                "joint.half_lap",
                json!({"first": id, "second": other}),
            );
            other
        });
        for mut cut in cuts {
            cut["elements"] = json!([id]);
            run(&mut session, "joint.plane_cut", cut);
        }
        if block {
            let block = beam(
                &mut session,
                [3000.0, -50.0, -50.0],
                [6100.0, -50.0, -50.0],
                200.0,
                300.0,
            );
            let notch = json!({"hosts": [id], "guests": [block], "clearance": 0});
            run(&mut session, "joint.notch", notch);
        }
        let before = volume(&mut session, id);
        let halved = other.map(|other| volume(&mut session, other));
        let split = json!({"elements": [id], "point": along(3000.0), "normal": normal, "gap": gap});
        let Some((count, saw)) = by_hand else {
            let was = fingerprint(&session);
            let why = run_err(&mut session, "modify.split", split).to_string();
            assert!(why.contains("nothing"), "{name}: {why}");
            assert_eq!(fingerprint(&session), was, "{name}");
            continue;
        };
        let split = run(&mut session, "modify.split", split);
        let pieces = split.value["pieces"][0].as_array().unwrap();
        let pieces: Vec<u64> = pieces.iter().map(|id| id.as_u64().unwrap()).collect();
        assert_eq!((pieces.len(), pieces[0]), (count, id), "{name}");
        let after: f64 = pieces.iter().map(|id| volume(&mut session, *id)).sum();
        assert!(
            (before - saw - after).abs() < 1.0,
            "{name}: {before} - {saw}, not {after}"
        );
        // What is left did not move: behind a square front it begins 5 further on.
        let place = session.place(id).unwrap();
        let ends = (place.low[0].round(), place.high[0].round());
        match name {
            "front cut off" => assert_eq!(ends, (3005.0, 6000.0)),
            "rear cut off" => assert_eq!(ends, (0.0, 2995.0)),
            "front cut off, slanted" => assert_eq!(ends.1, 6000.0),
            _ => {}
        }
        let gone = split
            .notes
            .iter()
            .any(|note| note.de.contains("nichts mehr übrig"));
        assert_eq!(gone, count == 1, "{name}: {:?}", split.notes);
        let halved_now = other.map(|other| volume(&mut session, other));
        for (was, now) in halved.iter().zip(&halved_now) {
            assert!(
                (was - now).abs() < 1.0,
                "{name}: the neighbour had {was} and has {now}"
            );
        }
        assert_eq!(
            session.elements().len(),
            count + usize::from(block) + usize::from(neighbour),
            "{name}"
        );
    }
}

/// Two beams of 3000 x 100 x 200 in one line, bored before they are welded. A bore keeps its extent, or a note
/// names it.
#[test]
fn a_bore_keeps_its_extent_when_beams_are_welded() {
    let hole =
        |diameter: f64, length: f64| std::f64::consts::PI / 4.0 * diameter * diameter * length;
    let bore = |x: f64, direction: [i32; 3], diameter: f64, depth: Option<f64>| {
        let mut bore = json!({"start": [x, 50, 100], "direction": direction, "diameter": diameter});
        if let Some(depth) = depth {
            bore["depth"] = json!(depth);
        }
        bore
    };
    let (on, back) = ([1, 0, 0], [-1, 0, 0]);
    // The bores of the first and of the second beam, and what they take from both together.
    let cases = [
        // 40 wide from the outer end, longer than its beam; 20 wide goes on from the seam.
        (
            vec![bore(0.0, on, 40.0, Some(5000.0))],
            vec![bore(3000.0, on, 20.0, Some(2500.0))],
            hole(40.0, 3000.0) + hole(20.0, 2500.0),
        ),
        // Through one of them, from the seam into one of them, and one that is the same in both.
        (vec![bore(0.0, on, 40.0, None)], vec![], hole(40.0, 3000.0)),
        (
            vec![],
            vec![bore(3000.0, on, 20.0, None)],
            hole(20.0, 3000.0),
        ),
        (
            vec![bore(3000.0, back, 20.0, Some(1000.0))],
            vec![],
            hole(20.0, 1000.0),
        ),
        (
            vec![],
            vec![bore(3000.0, on, 20.0, Some(1000.0))],
            hole(20.0, 1000.0),
        ),
        (
            vec![bore(0.0, on, 40.0, None)],
            vec![bore(0.0, on, 40.0, None)],
            hole(40.0, 6000.0),
        ),
    ];
    for (first_bores, next_bores, taken) in cases {
        let mut session = real();
        let first = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 100.0, 200.0);
        let next = beam(
            &mut session,
            [3000.0, 0.0, 0.0],
            [6000.0, 0.0, 0.0],
            100.0,
            200.0,
        );
        let what = format!("{first_bores:?} {next_bores:?}");
        for (id, bores) in [(first, first_bores), (next, next_bores)] {
            for mut bore in bores {
                bore["elements"] = json!([id]);
                run(&mut session, "joint.drill", bore);
            }
        }
        let both = volume(&mut session, first) + volume(&mut session, next);
        assert!(
            (both - (120_000_000.0 - taken)).abs() < 1.0,
            "{what}: {both}"
        );
        let merged = run(
            &mut session,
            "modify.merge",
            json!({"elements": [first, next]}),
        );
        let one = volume(&mut session, first);
        assert!(
            (one - both).abs() < 1.0,
            "{what}: {one} instead of {both}, {:?}",
            merged.notes
        );
    }

    // Slanting out of the end of the first beam, it goes on in the second one: that cannot be told by a depth.
    let mut session = real();
    let first = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 100.0, 200.0);
    let next = beam(
        &mut session,
        [3000.0, 0.0, 0.0],
        [6000.0, 0.0, 0.0],
        100.0,
        200.0,
    );
    let slanting = json!({"elements": [first], "start": [2950, 50, 200], "direction": [1, 0, -1], "diameter": 20});
    run(&mut session, "joint.drill", slanting);
    let merged = run(
        &mut session,
        "modify.merge",
        json!({"elements": [first, next]}),
    );
    let spread = format!("wo #{next} war");
    assert!(
        merged.notes.iter().any(|note| note.de.contains(&spread)),
        "{:?}",
        merged.notes
    );
}

/// A split through the start opens the whole mouth. Seven mm before it,
/// only the rim grazes the first piece, which loses that cut.
#[test]
fn a_bore_that_changes_in_a_split_beam_is_named() {
    // At 45 degrees the strip at offset u in the disk reaches u-d along
    // the drill into the first piece, d = sqrt(2) times the gap in X.
    // Integrate 2 (u-d) sqrt(400-u²) from d to 20 for that wedge.
    let d = 7. * 2_f64.sqrt();
    let h = (400. - d * d).sqrt();
    let wedge = 2. * h.powi(3) / 3. - d * (400. * (d / 20.).acos() - d * h);
    let full = 400. * std::f64::consts::PI * 100.;
    for (at, left, right) in [(3003., 0., full - wedge), (3010., 2. * 8000. / 3., full)] {
        let mut session = real();
        let id = beam(&mut session, [0.0; 3], [6000.0, 0.0, 0.0], 100.0, 200.0);
        let blind = json!({"elements": [id], "start": [3010, 50, 150], "direction": [1, 0, -1], "diameter": 40, "depth": 100});
        run(&mut session, "joint.drill", blind);
        let before = volume(&mut session, id);
        let split = json!({"elements": [id], "point": [at, 0, 0], "normal": [1, 0, 0]});
        let split = run(&mut session, "modify.split", split);
        let new = split.value["pieces"][0][1].as_u64().unwrap();
        assert!((120_000_000. - before - full).abs() < 1.);
        for (piece, length, cut) in [(id, at, left), (new, 6000. - at, right)] {
            let taken = length * 20000. - volume(&mut session, piece);
            assert!((taken - cut).abs() < 1., "{at}, #{piece}: {taken} vs {cut}");
        }
        let named = split.notes.iter().any(|note| {
            if left == 0. {
                note.de.contains(&format!("in #{id}")) && note.de.contains("fehlt dieser Schnitt")
            } else {
                note.de.contains(&format!("in #{new}")) && note.de.contains("mehr Holz weg")
            }
        });
        assert!(named, "{at}: {:?}", split.notes);
    }
}

#[test]
fn fasteners_take_away_what_their_holes_and_countersinks_hold() {
    use std::f64::consts::PI;
    let hole = |diameter: f64, length: f64| PI / 4.0 * diameter * diameter * length;
    // On top of each other: 100 wide and 80 high, then 120 wide and 100 high, from z = 0 down.
    let blanks = [100.0 * 80.0 * 1000.0, 120.0 * 100.0 * 1000.0];
    let down = [0.0, 0.0, -1.0];
    let slot = 250.0 * 100.0 * 10.0;
    let cases = [
        // Through holes of 17, countersinks of 60 for the washers of 56.
        (
            json!({"head_depth": 20, "nut_depth": 25, "direction": down}),
            [
                hole(17.0, 80.0) + hole(60.0, 20.0) - hole(17.0, 20.0),
                hole(17.0, 100.0) + hole(60.0, 25.0) - hole(17.0, 25.0),
            ],
        ),
        // A row of three, 45 degrees off the wood: each hole is longer by the root of 2.
        (
            json!({"count": 3, "spacing": 100, "direction": [1, 0, -1]}),
            [
                3.0 * hole(17.0, 80.0 * 2.0_f64.sqrt()),
                3.0 * hole(17.0, 100.0 * 2.0_f64.sqrt()),
            ],
        ),
        // A screw of 10 with a washer of 3 needs 143 and gets 150: 147 in the wood, 67 with a thread
        // that needs 7.
        (
            json!({"kind": "screw", "diameter": 10, "washers": "head", "direction": down}),
            [hole(10.0, 80.0), hole(7.0, 67.0)],
        ),
        // A blind bore of 130.
        (
            json!({"kind": "bore", "length": 130, "diameter": 20, "direction": down}),
            [hole(20.0, 80.0), hole(20.0, 50.0)],
        ),
        // Dowels with a plate in the upper timber, 250 deep from its end, which they cross.
        (
            json!({"kind": "dowel", "start": [100, 50, 0], "count": 3, "spacing": 60, "plate": 10,
                "plate_at": 40, "direction": down}),
            [slot + 3.0 * hole(12.0, 70.0), 3.0 * hole(12.0, 100.0)],
        ),
    ];
    for (mut params, removed) in cases {
        let mut session = real();
        beam(
            &mut session,
            [0.0, 0.0, -80.0],
            [1000.0, 0.0, -80.0],
            100.0,
            80.0,
        );
        beam(
            &mut session,
            [0.0, 0.0, -180.0],
            [1000.0, 0.0, -180.0],
            120.0,
            100.0,
        );
        if params.get("start").is_none() {
            params["start"] = json!([400, 50, 0]);
        }
        run(&mut session, "fastener.create", params.clone());
        session.wait_idle();
        assert_eq!(session.evaluation_notes(), vec![], "{params}");
        for ((width, blank), removed) in [100.0, 120.0].into_iter().zip(blanks).zip(removed) {
            let taken = blank - volume_of(&session, width);
            assert!(
                (taken - removed).abs() < 1e-6 * blank,
                "{params}: {width} wide lost {taken} instead of {removed}"
            );
        }
    }
}

/// One plate of 8 with two diameters, 24, around bolts of 12, and what each timber loses to it, measured in the solids. The bolts
/// get no holes here, so that only the slots count.
#[test]
fn one_plate_sits_in_all_timbers_and_takes_no_more_wood_than_its_own() {
    // Start, end, up, width and height.
    type Timber = ([f64; 3], [f64; 3], [f64; 3], f64, f64);
    // Name, timbers, the joint that they get, the bolts, the size of the plate, the area of each slot.
    type Case = (&'static str, Vec<Timber>, Value, Value, [f64; 2], Vec<f64>);
    let up = [0.0, 0.0, 1.0];
    let level = |from: f64, to: f64, height: f64| -> Timber {
        ([from, 0.0, 0.0], [to, 0.0, 0.0], up, 120.0, height)
    };
    // A post on z = 200, `wide` along X on both sides of x = 0 together.
    let post = |wide: f64| -> Timber {
        let x = wide / 2.0;
        (
            [x, 10.0, 200.0],
            [x, 10.0, 1500.0],
            [-1.0, 0.0, 0.0],
            100.0,
            wide,
        )
    };
    let eaves = -1000.0 * 30.0_f64.to_radians().tan();
    let half = 0.5_f64.sqrt();
    let two = |x: f64, z: f64, along: [f64; 3], spacing: f64| json!({"start": [x, -200, z], "along": along, "count": 2, "spacing": spacing});
    let cases: Vec<Case> = vec![
        // Bolts at z = 110 and 300: 190 + 48 = 238 long and 48 wide, so 240 x 50 from z = 85 to 325, 115 in the sill.
        (
            "post on a sill",
            vec![level(-1000.0, 1000.0, 200.0), post(100.0)],
            Value::Null,
            two(0.0, 110.0, up, 190.0),
            [240.0, 50.0],
            vec![115.0 * 50.0, 125.0 * 50.0],
        ),
        // The same with a post that ends 2 in the plate, which lies from y = 56 to 64.
        (
            "post a little in the plate",
            vec![
                level(-1000.0, 1000.0, 200.0),
                (
                    [50.0, 0.0, 200.0],
                    [50.0, 0.0, 1500.0],
                    [-1.0, 0.0, 0.0],
                    58.0,
                    100.0,
                ),
            ],
            Value::Null,
            two(0.0, 110.0, up, 190.0),
            [240.0, 50.0],
            vec![115.0 * 50.0, 125.0 * 50.0 * 2.0 / 8.0],
        ),
        // Rafters 300 high at 30 degrees, bolts 200 apart on a level through the middle of the ridge. Along a rafter that is
        // 200 cos 30 + 48 = 221.2, across it 200 sin 30 + 48 = 148. The plate lies in the wood, and the plumb cut
        // goes through its middle, so each rafter has half of it.
        (
            "ridge",
            vec![
                ([-1000.0, 0.0, eaves], [0.0; 3], up, 80.0, 300.0),
                ([0.0; 3], [1000.0, 0.0, eaves], up, 80.0, 300.0),
            ],
            json!(["joint.ridge", {"first": 1, "second": 2}]),
            two(
                -100.0,
                150.0 / 30.0_f64.to_radians().cos(),
                [1.0, 0.0, 0.0],
                200.0,
            ),
            [230.0, 150.0],
            vec![230.0 * 150.0 / 2.0; 2],
        ),
        // A rafter at 45 degrees on a tie 200 high. The bolts stand 200 apart on its axis, their middle where it meets the
        // top of the tie: 248 x 48, and half of it in each. The underside of the rafter begins at (0, 200), so
        // its axis, 90 above, meets that level at x = -90 / sin 45.
        (
            "foot of a truss",
            vec![
                level(-1000.0, 1000.0, 200.0),
                ([0.0, 20.0, 200.0], [1000.0, 20.0, 1200.0], up, 80.0, 180.0),
            ],
            json!(["joint.trim", {"guest": 2, "host": 1}]),
            two(
                -90.0 / half - 100.0 * half,
                200.0 - 100.0 * half,
                [half, 0.0, half],
                200.0,
            ),
            [250.0, 50.0],
            vec![250.0 * 50.0 / 2.0; 2],
        ),
        // Two beams end to end: from 150 before the joint to 150 behind it.
        (
            "butt joint",
            vec![level(-1000.0, 0.0, 200.0), level(0.0, 1000.0, 200.0)],
            Value::Null,
            {
                let mut bolts = two(-100.0, 100.0, [1.0, 0.0, 0.0], 200.0);
                (bolts["plate_depth"], bolts["plate_width"]) = (json!(150), json!(100));
                bolts
            },
            [300.0, 100.0],
            vec![150.0 * 100.0; 2],
        ),
        // One lies 1.5 higher, which nobody meant: the plate is as high as the beams, and no strip of wood stays beside it.
        (
            "butt joint with a hair of offset",
            vec![
                level(-1000.0, 0.0, 200.0),
                ([0.0, 0.0, 1.5], [1000.0, 0.0, 1.5], up, 120.0, 200.0),
            ],
            Value::Null,
            two(-100.0, 100.0, [1.0, 0.0, 0.0], 200.0),
            [260.0, 200.0],
            vec![130.0 * 200.0; 2],
        ),
        // One of them is only 160 high. 100 + 24 from the end is 130 in each, and 48 is 50.
        (
            "butt joint of unequal beams",
            vec![level(-1000.0, 0.0, 200.0), level(0.0, 1000.0, 160.0)],
            Value::Null,
            two(-100.0, 100.0, [1.0, 0.0, 0.0], 200.0),
            [260.0, 50.0],
            vec![130.0 * 50.0; 2],
        ),
        // Two sills meet below a post 300 wide, four bolts 200 x 190 apart, the second row below
        // the first: 248 and 238, so 250 x 240 from z = 85 to 325.
        (
            "three timbers",
            vec![
                level(-1000.0, 0.0, 200.0),
                level(0.0, 1000.0, 200.0),
                post(300.0),
            ],
            Value::Null,
            {
                let mut bolts = two(-100.0, 300.0, [1.0, 0.0, 0.0], 200.0);
                (bolts["rows"], bolts["row_spacing"]) = (json!(2), json!(190));
                bolts
            },
            [250.0, 240.0],
            vec![125.0 * 115.0, 125.0 * 115.0, 250.0 * 125.0],
        ),
        // Two beams lapped in their middle, the bolt upright and the plate in the lap: a pocket 4 deep in each, which nobody
        // sees from outside.
        (
            "half lap",
            vec![
                (
                    [-1000.0, -50.0, 0.0],
                    [1000.0, -50.0, 0.0],
                    up,
                    100.0,
                    100.0,
                ),
                ([50.0, -1000.0, 0.0], [50.0, 1000.0, 0.0], up, 100.0, 100.0),
            ],
            json!(["joint.half_lap", {"first": 1, "second": 2}]),
            json!({"start": [0, 0, 300], "direction": [0, 0, -1]}),
            [50.0, 50.0],
            vec![50.0 * 50.0 / 2.0; 2],
        ),
    ];
    for (name, timbers, joint, bolts, plate, slots) in cases {
        for turn in [0.0, 23.0_f64.to_radians()] {
            let turned = |[x, y, z]: [f64; 3]| {
                let (sin, cos) = turn.sin_cos();
                [x * cos - y * sin, x * sin + y * cos, z]
            };
            let vector = |value: &Value| {
                let number = |n: usize| value[n].as_f64().unwrap();
                json!(turned([number(0), number(1), number(2)]))
            };
            let mut session = real();
            let mut ids = Vec::new();
            for (start, end, up, width, height) in &timbers {
                let beam = json!({"start": turned(*start), "end": turned(*end), "up": turned(*up),
                    "width": width, "height": height});
                ids.push(made(&run(&mut session, "beam.create", beam), "element"));
            }
            if let Some(command) = joint[0].as_str() {
                run(&mut session, command, joint[1].clone());
            }
            let before: Vec<f64> = ids.iter().map(|id| volume(&mut session, *id)).collect();
            let mut params = bolts.clone();
            params["diameter"] = json!(12);
            params["plate"] = json!(8);
            params["hole"] = json!(0);
            if params.get("direction").is_none() {
                params["direction"] = json!([0, 1, 0]);
            }
            for key in ["start", "direction", "along"] {
                if params.get(key).is_some() {
                    params[key] = vector(&params[key]);
                }
            }
            let set = run(&mut session, "fastener.create", params);
            assert!(
                !format!("{:?}", set.notes).contains("plate"),
                "{name}: {:?}",
                set.notes
            );
            for ((id, before), slot) in ids.iter().zip(before).zip(&slots) {
                let lost = before - volume(&mut session, *id);
                assert!(
                    (lost - slot * 8.0).abs() < 1.0,
                    "{name}, {turn}: #{id} lost {lost}, not {}",
                    slot * 8.0
                );
            }
            let scene = session.scene();
            let mut steel = scene
                .fasteners
                .iter()
                .filter_map(|item| match item.hardware {
                    Hardware::Plate { depth, width, .. } => Some((depth, width)),
                    _ => None,
                });
            let (depth, width) = steel.next().unwrap();
            assert!(
                (depth - plate[0]).abs() < 1e-6 && (width - plate[1]).abs() < 1e-6,
                "{name}, {turn}: {depth} x {width}"
            );
            let check = run(&mut session, "model.check", json!({}));
            assert!(
                !check.value.to_string().contains("plate"),
                "{name}: {}",
                check.value
            );
        }
    }
}

/// A triangle that reaches from y = 0 to 500 turns about y = 250 if nobody says where, so half a turn leaves it
/// there. The rectangle along its first side reaches up to y = 1000, where there is no wood.
#[test]
fn the_middle_is_that_of_the_body_that_is_seen() {
    let mut session = real();
    let corners = json!({"points": [[0, 0, 0], [500, 500, 0], [-500, 500, 0]], "thickness": 20});
    run(&mut session, "panel.outline", corners);
    run(&mut session, "edit.select", json!({"mode": "all"}));
    let half = json!({"angle": std::f64::consts::PI});
    run(&mut session, "modify.rotate", half);
    session.wait_idle();
    let scene = session.scene();
    let item = &scene.items[0];
    let world = item.mesh.positions.iter();
    let around = Aabb::around(world.map(|at| item.frame.point_to_world(*at))).unwrap();
    let ends = [around.min.x, around.max.x, around.min.y, around.max.y];
    for (found, expected) in ends.into_iter().zip([-500.0, 500.0, 0.0, 500.0]) {
        assert!((found - expected).abs() < 1e-6, "{ends:?}");
    }
}

/// The clear distance to the image counts from the wood: the same triangle ends at y = 500, not where the rectangle
/// around it does. Zero lets both touch, and a minus sign is the other side.
#[test]
fn an_image_lies_as_far_away_as_it_was_told() {
    for (distance, expected) in [
        (100.0, [600.0, 1100.0]),
        (0.0, [500.0, 1000.0]),
        (-0.0, [-500.0, 0.0]),
        (-100.0, [-600.0, -100.0]),
    ] {
        let mut session = real();
        let corners =
            json!({"points": [[0, 0, 0], [500, 500, 0], [-500, 500, 0]], "thickness": 20});
        let original = made(&run(&mut session, "panel.outline", corners), "element");
        let away = json!({"elements": [original], "along": "y", "distance": distance});
        run(&mut session, "modify.mirror", away);
        session.wait_idle();
        let scene = session.scene();
        assert_eq!(scene.items.len(), 2);
        let image = scene.items.iter().find(|item| item.id != original).unwrap();
        let world = image.mesh.positions.iter();
        let around = Aabb::around(world.map(|at| image.frame.point_to_world(*at))).unwrap();
        for (found, expected) in [around.min.y, around.max.y].into_iter().zip(expected) {
            assert!((found - expected).abs() < 1e-6, "{distance}: {around:?}");
        }
    }
}

/// Stations in the original frame, measured on the finished body. Square cuts leave 1000.. or ..3000;
/// the mitre x + z = 3000 has its long tip at 3000 and its short one at 2800. In particular 1700 is
/// nearer to 3000 than to zero, but nearer to zero than to the drawn 4000.
#[test]
fn a_point_moves_the_nearer_finished_end_or_the_one_named() {
    let turn = 23_f64.to_radians();
    let tip = 0.75_f64.atan();
    let poses = [
        (0.0_f64, DVec3::Z, 0.0, DVec3::X),
        (0.0, DVec3::Z, turn, DVec3::new(turn.cos(), turn.sin(), 0.0)),
        (0.0, -DVec3::Y, tip, DVec3::new(0.8, 0.0, 0.6)),
        (80_000.0, -DVec3::Y, tip, DVec3::new(0.8, 0.0, 0.6)),
    ];
    for (offset, axis, angle, along) in poses {
        let origin = offset * DVec3::X;
        let up = DVec3::new(-along.z, 0.0, along.x.hypot(along.y));
        let at = |x: i32| origin + f64::from(x) * along;
        // First and last station before, mitre, target, optional choice, first and last station afterwards.
        let cases = [
            (0, 4000, false, 4500, json!({}), [0, 4500]),
            (1000, 4000, false, 500, json!({}), [500, 4000]),
            (1000, 4000, false, 2300, json!({}), [2300, 4000]),
            (0, 3000, false, 1700, json!({}), [0, 1700]),
            (0, 3000, false, 3500, json!({"end":"end"}), [0, 3500]),
            (0, 3000, false, 900, json!({"near":at(1700)}), [0, 900]),
            (1000, 3000, false, 1000, json!({}), [1000, 3000]),
            (1000, 3000, false, 1300, json!({}), [1300, 3000]),
            (1000, 3000, false, 2600, json!({}), [1000, 2600]),
            (0, 3000, true, 3500, json!({}), [0, 3500]),
            (0, 3000, true, 3000, json!({}), [0, 3000]),
            (0, 3000, true, 600, json!({}), [600, 3000]),
        ];
        for (low, high, mitre, target, choice, expected) in &cases {
            let s = &mut real();
            let id = beam(
                s,
                origin.to_array(),
                (origin + 4000.0 * DVec3::X).to_array(),
                100.0,
                200.0,
            );
            if angle != 0.0 {
                run(
                    s,
                    "modify.rotate",
                    json!({"elements":[id],"centre":origin,"axis":axis,"angle":angle}),
                );
            }
            for (x, normal) in [
                (*low, along),
                (*high, if *mitre { along + up } else { along }),
            ] {
                if x != 0 && x != 4000 {
                    run(
                        s,
                        "joint.plane_cut",
                        json!({"elements":[id], "point":at(x), "normal":normal, "keep":at(2000)}),
                    );
                }
            }
            for command in ["modify.stretch", "modify.length"] {
                let mut args = choice.clone();
                args["elements"] = json!([id]);
                args["to"] = json!(at(*target));
                if command == "modify.stretch" {
                    args["way"] = json!("length");
                }
                let before = fingerprint(s);
                let result = run(s, command, args.clone());
                let corners = wood(s, id).1;
                let local = corners
                    .iter()
                    .map(|p| DVec3::from_array(p.map(|x| x as f64 / 100.0)) - origin);
                let stations = local.clone().map(|p| p.dot(along));
                let ends = [
                    stations.clone().fold(f64::MAX, f64::min),
                    stations.fold(f64::MIN, f64::max),
                ];
                for (found, wanted) in ends.into_iter().zip(*expected) {
                    assert!(
                        (found - f64::from(wanted)).abs() < 0.01,
                        "{command} {args} {ends:?}, wanted {expected:?}"
                    );
                }
                if *mitre {
                    let top = local
                        .filter(|p| p.dot(up) > 199.99)
                        .map(|p| p.dot(along))
                        .fold(f64::MIN, f64::max);
                    assert!(
                        (top - f64::from(expected[1] - 200)).abs() < 0.01,
                        "{command} {args}: {top}"
                    );
                }
                if *expected == [*low, *high] {
                    assert!(
                        result.notes.iter().any(|n| n.en.contains("Nothing changed")
                            && n.de.contains("Nichts geändert"))
                    );
                    assert_eq!(fingerprint(s), before);
                } else {
                    run(s, "edit.undo", json!({}));
                }
            }
        }
    }
}

/// Starting further back moves the local origin. The hole, step, tenon and its mortise must not go with it.
#[test]
fn the_wood_at_the_other_end_of_a_cut_rail_stays_put() {
    let s = &mut real();
    let rail = beam(s, [0.0; 3], [2880.0, 0.0, 0.0], 100.0, 200.0);
    let header = beam(s, [3080.0, -500.0, 0.0], [3080.0, 500.0, 0.0], 200.0, 200.0);
    run(
        s,
        "joint.tenon",
        json!({"guest":rail, "host":header, "length":60}),
    );
    run(
        s,
        "joint.plane_cut",
        json!({"elements":[rail], "point":[400,0,0], "normal":[1,0,0], "keep":[1000,0,0]}),
    );
    run(
        s,
        "joint.drill",
        json!({"elements":[rail], "start":[2100,50,200], "direction":[0,0,-1], "diameter":16}),
    );
    recess(
        s,
        rail,
        json!({"side":"top", "at":2400, "length":100, "depth":40}),
    );
    let held = |s: &mut Session| {
        let mut corners = wood(s, rail).1;
        corners.retain(|p| p[0] > 200_000);
        // Drilled at 2100, the step at 2400..2500, tenon 60 beyond the shoulder at 2880.
        assert!(corners.iter().any(|p| (209_200..=210_800).contains(&p[0])));
        assert!(corners.contains(&[240_000, 0, 16_000]));
        assert!(corners.contains(&[250_000, 0, 16_000]));
        assert_eq!(corners.last().unwrap()[0], 294_000);
        (corners, wood(s, header).1)
    };
    let before = held(s);
    for command in ["modify.stretch", "modify.length"] {
        let mut args = json!({"elements":[rail],"to":[100,0,0],"end":"start"});
        if command == "modify.stretch" {
            args["way"] = json!("length");
        }
        run(s, command, args);
        assert_eq!(held(s), before);
        assert_eq!(wood(s, rail).1.first().unwrap()[0], 10_000);
        run(s, "edit.undo", json!({}));
    }
}

/// At 1700 the click is beyond the middle of 0..3000 but before the middle of 1000..2940.
/// Count the tenon of 60 beyond the shoulder at 2880. To get 3100 the second start goes to -160;
/// adding just 100 puts it at 900. All corners below are in hundredths of a millimetre.
#[test]
fn a_number_uses_the_same_finished_ends_as_a_point() {
    let s = &mut real();
    let first = beam(s, [0.0; 3], [4000.0, 0.0, 0.0], 100.0, 200.0);
    let second = beam(s, [0.0, 1000.0, 0.0], [2880.0, 1000.0, 0.0], 100.0, 200.0);
    let header = beam(s, [3080.0, 500.0, 0.0], [3080.0, 1500.0, 0.0], 200.0, 200.0);
    run(
        s,
        "joint.tenon",
        json!({"guest":second, "host":header, "length":60}),
    );
    for (id, x) in [(first, 3000), (second, 1000)] {
        run(
            s,
            "joint.plane_cut",
            json!({"elements":[id],"point":[x,0,0],"normal":[1,0,0],"keep":[2000,0,0]}),
        );
    }
    let ends = |s: &mut Session, id| {
        let corners = wood(s, id).1;
        [corners.first().unwrap()[0], corners.last().unwrap()[0]]
    };
    for (command, mut how, start) in [
        ("modify.length", json!({"by":100}), 90_000),
        ("modify.stretch", json!({"change":100}), 90_000),
        ("modify.length", json!({"length":3100}), -16_000),
        ("modify.stretch", json!({"measure":3100}), -16_000),
    ] {
        how["elements"] = json!([first, second]);
        how["near"] = json!([1700, 0, 0]);
        run(s, command, how.clone());
        assert_eq!(ends(s, first), [0, 310_000], "{command} {how}");
        assert_eq!(ends(s, second), [start, 294_000], "{command} {how}");
        run(s, "edit.undo", json!({}));
    }
}

/// Each timber is drawn 3000 long and cut or joined, and its end or start is to go so far that 2600 are sawn. A slanted cut
/// at 45 degrees through a round timber of 100 goes on for 50 beyond the axis. Where a joint says where the timber
/// stops, no drawn length helps: the command is refused, and names it.
#[test]
fn a_length_is_met_as_it_is_sawn_or_refused() {
    let square =
        |x: f64, keep: f64| json!({"point": [x, 0, 0], "normal": [1, 0, 0], "keep": [keep, 0, 0]});
    let slanted = json!({"point": [2500, 0, 50], "normal": [1, 0, 1], "keep": [0, 0, 0]});
    // Whether it is round, the cut, the end that moves, and from where to where it is drawn afterwards.
    let cases = [
        // Less than half is left, once at the start and once at the end.
        (false, square(1200.0, 0.0), "end", [0.0, 4400.0]),
        (false, square(1800.0, 3000.0), "start", [-1400.0, 3000.0]),
        (true, square(2500.0, 0.0), "end", [0.0, 3100.0]),
        (true, slanted, "end", [0.0, 3050.0]),
    ];
    for (is_round, mut cut, end, drawn) in cases {
        let mut session = real();
        let line = ([0.0; 3], [3000.0, 0.0, 0.0]);
        let id = if is_round {
            let round = json!({"start": line.0, "end": line.1, "diameter": 100});
            made(&run(&mut session, "beam.round", round), "element")
        } else {
            beam(&mut session, line.0, line.1, 100.0, 200.0)
        };
        let name = format!("{cut}, {end}");
        cut["elements"] = json!([id]);
        run(&mut session, "joint.plane_cut", cut);
        let goal = json!({"elements": [id], "end": end, "length": 2600});
        run(&mut session, "modify.length", goal.clone());
        session.wait_idle();
        let sawn = session.finished_length(id).unwrap();
        assert!((sawn - 2600.0).abs() < 0.01, "{name}: {sawn}");
        let place = session.place(id).unwrap();
        let ends = [place.start[0], place.end[0]];
        assert!(
            (ends[0] - drawn[0]).abs() < 0.01 && (ends[1] - drawn[1]).abs() < 0.01,
            "{name}: {ends:?}"
        );
        let again = run(&mut session, "modify.length", goal);
        assert!(again.notes[0].en.contains("Nothing changed"), "{again:?}");
    }

    // A rail from 0 to a post at x = 2000. Drawn 3500 long, its end would be too far off for the joint to hold it.
    let mut session = real();
    let post = ([2000.0, 0.0, -1000.0], [2000.0, 0.0, 1000.0]);
    let post = beam(&mut session, post.0, post.1, 160.0, 160.0);
    let [rail, other, loose] = [(0.0, 0.0), (0.0, 500.0), (900.0, 0.0)]
        .map(|(y, z)| beam(&mut session, [0.0, y, z], [2000.0, y, z], 100.0, 200.0));
    // Timbers #2 and #3 are held by joints #1 and #2 respectively. The loose one must not change.
    for id in [rail, other] {
        run(
            &mut session,
            "joint.trim",
            json!({"guest": id, "host": post}),
        );
    }
    for (command, mut goal) in [
        ("modify.length", json!({"length":1500})),
        ("modify.length", json!({"length":2600})),
        ("modify.length", json!({"length":3500})),
        ("modify.stretch", json!({"measure":2600})),
        ("modify.stretch", json!({"way":"length","to":[2600,0,0]})),
        ("modify.length", json!({"to":[2600,0,0]})),
    ] {
        goal["elements"] = json!([loose, rail, other]);
        goal["end"] = json!("end");
        let was = fingerprint(&session);
        let CommandError::Refused(why) = run_err(&mut session, command, goal.clone()) else {
            panic!("expected a refusal for {command} {goal}")
        };
        for (joint, timber) in [(1, 2), (2, 3)] {
            assert!(
                why.de
                    .contains(&format!("bestimmt Verbindung #{joint}, wo #{timber}")),
                "{goal}: {why:?}"
            );
            assert!(
                why.en
                    .contains(&format!("joint #{joint} says where #{timber} stops")),
                "{goal}: {why:?}"
            );
        }
        assert!(
            why.de.contains("übrigen Hölzer") && why.en.contains("other timbers"),
            "{why:?}"
        );
        assert_eq!(fingerprint(&session), was);
    }
    let further = json!({"elements": [rail], "end": "end", "by": 1500});
    let said = run(&mut session, "modify.length", further);
    assert!(
        said.notes
            .iter()
            .any(|note| note.en.contains("no longer fits")),
        "{said:?}"
    );
}

/// Two timbers of a joint, both split where it is. When one piece goes away, the joint is at the one that stayed.
///
/// A half lap of two timbers 160 x 160 of one height takes 80 of each. They are drawn by a corner: the first one covers
/// y from 0 to 160, the second one x from 1340 to 1500. The first is split at x = 1450, the second at y = 50. So of the
/// crossing 110 and 50 are in the pieces of the first, 50 and 110 in those of the second.
///
/// The lower edge of a rafter 80 wide rises at 45 degrees and is 50 below the upper edge of the purlin at its outer
/// side, x = -160: the notch is a triangle of 50 by 50 across the rafter, 100 000 mm3.
#[test]
fn a_joint_stays_with_the_pieces_that_stay() {
    let split = |session: &mut Session, id: u64, point: [f64; 3], normal: [f64; 3]| -> Vec<u64> {
        let plane = json!({"elements": [id], "point": point, "normal": normal});
        let made = run(session, "modify.split", plane);
        serde_json::from_value(made.value["pieces"][0].clone()).unwrap()
    };
    let sum = |session: &mut Session, ids: &[u64]| -> f64 {
        ids.iter().map(|id| volume(session, *id)).sum()
    };
    let whole = 160.0 * 160.0 * 3000.0;
    // Which timber is moved, which piece of it, and how much of the crossing stays.
    for (timber, piece, left) in [(1, 0, 110.0), (1, 1, 50.0), (0, 0, 50.0), (0, 1, 110.0)] {
        let mut session = real();
        let first = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 160.0, 160.0);
        let second = ([1500.0, -1500.0, 0.0], [1500.0, 1500.0, 0.0]);
        let second = beam(&mut session, second.0, second.1, 160.0, 160.0);
        let lap = json!({"first": first, "second": second});
        run(&mut session, "joint.half_lap", lap);
        let pieces = [
            split(&mut session, first, [1450.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            split(&mut session, second, [0.0, 50.0, 0.0], [0.0, 1.0, 0.0]),
        ];
        let away = json!({"elements": [pieces[timber][piece]], "by": [0, 0, 2000]});
        run(&mut session, "modify.move", away);
        for own in &pieces {
            let is = sum(&mut session, own);
            let by_hand = whole - 160.0 * left * 80.0;
            assert!(
                (is - by_hand).abs() < 1.0,
                "{timber} {piece}: {is}, {by_hand}"
            );
        }
    }

    // Which pieces of the purlin go 3000 along and 30 up, and whether the rafter keeps its notch.
    for (gone, is_notched) in [(vec![0], true), (vec![1], true), (vec![0, 1], false)] {
        let mut session = real();
        let purlin = ([0.0, -1500.0, 0.0], [0.0, 1500.0, 0.0]);
        let purlin = beam(&mut session, purlin.0, purlin.1, 160.0, 160.0);
        let rafter = ([-1000.0, 0.0, -730.0], [1500.0, 0.0, 1770.0]);
        let rafter = beam(&mut session, rafter.0, rafter.1, 80.0, 140.0);
        let uncut = volume(&mut session, rafter);
        run(
            &mut session,
            "joint.birdsmouth",
            json!({"rafter": rafter, "purlin": purlin}),
        );
        assert_volume(&mut session, rafter, uncut - 100_000.0);
        let pieces = split(&mut session, purlin, [0.0, 10.0, 0.0], [0.0, 1.0, 0.0]);
        let away: Vec<u64> = gone.iter().map(|at| pieces[*at]).collect();
        // The piece at the far side goes on along the purlin, the near one back.
        let way = if gone == [0] { -3000 } else { 3000 };
        let away = json!({"elements": away, "by": [0, way, 30]});
        run(&mut session, "modify.move", away);
        let notch = if is_notched { 100_000.0 } else { 0.0 };
        assert_volume(&mut session, rafter, uncut - notch);
        assert_eq!(session.joints()[0].issue.is_none(), is_notched, "{gone:?}");
    }
}

/// Three square posts under a face that falls by 500 for every 1000 along X, from 3000 at X = 0. A plane cuts a post to
/// its section times the height at its middle. Drawn upwards a post reaches from its X by its width, drawn downwards the
/// other way: the middles are at 50, 1060 and 1930, the heights 2975, 2470 and 2035. The first is too short, the second
/// too long, and the head of the third is its start.
#[test]
fn posts_end_at_a_face_and_are_cut_along_it() {
    let mut session = real();
    let mut post = |x: f64, from: f64, to: f64, width: f64| {
        beam(&mut session, [x, 0.0, from], [x, 0.0, to], width, width)
    };
    let posts = [
        post(0.0, 0.0, 2000.0, 100.0),
        post(1000.0, 0.0, 2800.0, 120.0),
        post(2000.0, 1500.0, 0.0, 140.0),
    ];
    let check = |session: &mut Session, heights: [f64; 3]| {
        session.wait_idle();
        for (width, height) in [100.0, 120.0, 140.0].into_iter().zip(heights) {
            let (is, expected) = (volume_of(session, width), width * width * height);
            assert!((is - expected).abs() < 1.0, "{width}: {is}, {expected}");
        }
    };
    let sloping = json!({"elements": posts, "face": [1, 0, 2], "point": [0, 0, 3000]});
    run(&mut session, "modify.reach", sloping.clone());
    check(&mut session, [2975.0, 2470.0, 2035.0]);
    // There already: said, and no step to undo.
    let before = fingerprint(&session);
    let again = run(&mut session, "modify.reach", sloping.clone());
    assert_eq!((again.notes.len(), fingerprint(&session)), (1, before));
    // The next face takes the place of the first one, whichever way it looks. A level one needs no cut at a post.
    run(
        &mut session,
        "joint.plane_cut",
        json!({"elements": [posts[0]], "point": [0, 0, 2900], "normal": [0, 0, 1], "keep": [0, 0, 0]}),
    );
    let level = json!({"elements": posts, "face": [0, 0, -1], "point": [500, 0, 2200]});
    run(&mut session, "modify.reach", level);
    check(&mut session, [2200.0; 3]);
    assert_eq!(session.joints().len(), 0);

    // One that cannot is named, and none of them changes: a plumb face, and a post whose head goes to its purlin.
    let refused = |session: &mut Session, params: serde_json::Value| {
        let before = fingerprint(session);
        let error = run_err(session, "modify.reach", params);
        assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
        assert_eq!(fingerprint(session), before);
    };
    let plumb = json!({"elements": posts, "face": [1, 0, 0], "point": [3000, 0, 0]});
    refused(&mut session, plumb);
    let ends = [[1140.0, -500.0, 2200.0], [1140.0, 500.0, 2200.0]];
    let purlin = beam(&mut session, ends[0], ends[1], 160.0, 200.0);
    let tenon = json!({"guest": posts[1], "host": purlin});
    run(&mut session, "joint.tenon", tenon);
    refused(&mut session, sloping);
}

#[test]
fn repair_and_undo_agree_with_a_cold_open() {
    let dir = tempfile::tempdir().unwrap();
    let file = json!({"path":dir.path().join("cuts.frato")});
    let mut hot = real();
    let id = beam(&mut hot, [0.; 3], [1000., 0., 0.], 100., 100.);
    let other = beam(&mut hot, [0., 500., 0.], [700., 500., 0.], 80., 120.);
    let host = beam(&mut hot, [600., 900., 0.], [600., 300., 0.], 100., 160.);
    run(&mut hot, "joint.trim", json!({"host":host,"guest":other}));
    // The guest ends on the near face at 600, then at 625 after the host moves.
    assert!((volume(&mut hot, other) - 600. * 80. * 120.).abs() < 0.1);
    for (x, keep) in [(400, 0), (600, 1000)] {
        run(
            &mut hot,
            "joint.plane_cut",
            json!({"elements":[id],"point":[x,0,0],"normal":[1,0,0],"keep":[keep,0,0]}),
        );
        hot.wait_idle();
    }
    let last = hot.joints().iter().map(|j| j.id).max().unwrap();
    run(
        &mut hot,
        "modify.move",
        json!({"elements":[host],"by":[25,0,0]}),
    );
    for (command, args, broken) in [
        ("joint.delete", json!({"joint":last}), false),
        ("edit.undo", json!({}), true),
        ("edit.redo", json!({}), false),
    ] {
        run(&mut hot, command, args);
        hot.wait_idle();
        run(&mut hot, "file.save", file.clone());
        let mut cold = real();
        run(&mut cold, "file.open", file.clone());
        cold.wait_idle();
        assert_eq!(!hot.evaluation_notes().is_empty(), broken);
        assert_eq!(hot.evaluation_notes(), cold.evaluation_notes());
        for list in ["production", "order"] {
            assert_eq!(
                hot.list(list, None).unwrap(),
                cold.list(list, None).unwrap()
            );
        }
        // Opposing cuts leave nothing, not the last good picture. The other beam always survives.
        assert!((volume_of(&hot, 80.) - 625. * 80. * 120.).abs() < 0.1);
        for part in [id, other, host] {
            if broken && part == id {
                let stale =
                    |s: &mut Session| s.scene().items.iter().find(|i| i.id == id).map(|i| i.stale);
                assert_eq!(stale(&mut hot), Some(true));
                assert_ne!(stale(&mut cold), Some(false));
                continue;
            }
            let body = |s: &mut Session| {
                let scene = s.scene();
                let item = scene.items.iter().find(|i| i.id == part).unwrap();
                assert!(!item.stale);
                (
                    item.frame,
                    item.mesh.enclosed_volume(),
                    item.mesh.positions.clone(),
                )
            };
            assert_eq!(body(&mut hot), body(&mut cold));
        }
        if !broken {
            // The first cut alone leaves 400 x 100 x 100.
            assert!((volume(&mut hot, id) - 4e6).abs() < 0.1);
        }
    }
}

#[test]
fn pitch_in_steps_keeps_the_same_side_of_the_seats() {
    let after = |steps: &[f64]| {
        let mut s = real();
        run(
            &mut s,
            "roof.create",
            json!({
                "outline":[[0,0,0],[7200,0,0],[7200,5640,0],[0,5640,0]],
                "shape":"shed","pitch":5_f64.to_radians(),"height":2490,"overhang":500,
                "verge":0,"plate_width":140,"ridge_width":140,"ridge_height":240
            }),
        );
        let rafter = s
            .elements()
            .iter()
            .find(|e| e.name == "Sparren")
            .unwrap()
            .id;
        for angle in steps {
            run(&mut s, "roof.edit", json!({"pitch":angle.to_radians()}));
        }
        let (_, corners) = wood(&mut s, rafter);
        // Both horizontal seats are underneath. Purlin tops are 5500 tan(8°) apart vertically.
        for y in [0., 5500.] {
            let z = 2490. + y * 8_f64.to_radians().tan();
            for edge in [y, y + 140.] {
                assert!(
                    corners
                        .iter()
                        .any(|p| (p[1] as f64 - edge * 100.).abs() < 2.
                            && (p[2] as f64 - z * 100.).abs() < 2.),
                    "{edge}, {z}: {corners:?}"
                );
            }
        }
        corners
    };
    assert_eq!(after(&[8.]), after(&[6., 7., 8.]));
}
