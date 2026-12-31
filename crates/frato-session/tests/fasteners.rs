//! Fasteners through the commands. Holes and lengths are derived in `frato-timber`, volumes are
//! checked on the real kernel in `kernel.rs`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, JointView, Language, Message};
use frato_geom::DVec3;
use frato_io_native::{Format, Package};
use frato_session::{FastenerItem, Hardware, KernelGeometry, Session};
use serde_json::{Value, json};

/// Beams of 2000 along X and 100 wide on top of each other, the first one at the top, whose top is
/// at z = 0. All of them start at y.
fn stack(session: &mut Session, y: f64, thicknesses: &[f64]) -> Vec<u64> {
    let mut top = 0.0;
    let each = thicknesses.iter().map(|thickness| {
        top -= thickness;
        beam(session, [0.0, y, top], [2000.0, y, top], 100.0, *thickness)
    });
    each.collect()
}

fn joint(session: &Session, id: u64) -> JointView {
    let mut joints = session.joints().into_iter();
    joints.find(|joint| joint.id == id).unwrap()
}

#[test]
fn a_slot_is_checked_at_both_round_ends_only_in_the_slotted_timber() {
    // At either end 100 - (198 - 16)/2 - 8 = 1 mm. The second timber has a round hole.
    for (x, y, along, length, warning) in [
        (300, 100, [0, 1, 0], 198, Some("1 mm of wood")),
        (300, 100, [0, -1, 0], 198, Some("1 mm of wood")),
        (300, 100, [1, 0, 0], 198, None),
        (300, 100, [0, 1, 0], 168, None),
        // The end axes are already 7 and 12 mm outside the timber.
        (300, 60, [0, 1, 0], 150, Some("comes out of the side")),
        (40, 100, [1, 0, 0], 120, Some("comes out of the end")),
    ] {
        let (mut s, _) = Fake::session();
        for z in [100., 0.] {
            beam(&mut s, [0., 0., z], [1500., 0., z], 200., 100.);
        }
        run(
            &mut s,
            "fastener.create",
            json!({"start":[x,y,200],"end":[x,y,0],
            "kind":"bore","diameter":16,"slot_length":length,"slot_along":along,"slot_in":"head"}),
        );
        let check = run(&mut s, "model.check", json!({"find":["joint"]}));
        let found: Vec<_> = check.value["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["severity"] == "warning")
            .collect();
        assert_eq!(
            found.len(),
            usize::from(warning.is_some()),
            "{along:?} {length}: {found:?}"
        );
        if let Some(text) = warning {
            let finding = found[0];
            assert_eq!(finding["elements"][0], 1);
            assert!(
                finding["text"]["en"].as_str().unwrap().contains(text),
                "{finding}"
            );
        }
    }
}

#[test]
fn steep_edges_leave_room_for_crowns_but_a_staggered_pair_keeps_both_rows() {
    for (angle, length, crown, n, edge) in [
        (70_f64, 4000, 11, 1, 150),
        (75., 4000, 11, 1, 150),
        (0., 2500, 27, 2, 50),
    ] {
        let (mut s, _) = Fake::session();
        run(
            &mut s,
            "wall.create",
            json!({"start":[0,0,0],"end":[length,0,0],"height":2500,
            "layers":"panel 15 OSB; studs 160"}),
        );
        if angle > 0. {
            let peak = (1200. + 2000. * angle.to_radians().tan()).round();
            run(
                &mut s,
                "wall.edit",
                json!({"wall":1,"heights":format!("0 1200; 2000 {peak}; 4000 1200")}),
            );
        }
        let elements: Vec<_> = s.elements().iter().map(|e| e.id).collect();
        run(
            &mut s,
            "sheathing.fasten",
            json!({"elements":elements,"kind":"staple","rows":n,"crown":crown,"edge":edge}),
        );
        // Distinct rows used to come within hypot(0.713, 8.631) = 8.66 and 5.77,
        // both less than the 11 mm crown. Include the last place and singles.
        let rows = s.sheathing_rows(&[]);
        if n == 2 {
            // 2460 / 50 gives 50 intervals of 49.2 on the joint. The second row
            // has all 50 places even though hypot(24.6, 10) < 27 on both sheets.
            assert_eq!(
                rows.iter()
                    .filter(|r| r.count == 50 && r.key.contains("/row-2"))
                    .count(),
                2
            );
            assert_eq!(rows.iter().map(|r| r.count).sum::<u32>(), 620);
            continue;
        }
        let mut places = Vec::new();
        for row in rows.iter() {
            let step = (row.to - row.from).normalize_or_zero() * row.spacing;
            for i in 0..row.count {
                let at = row.from + step * f64::from(i);
                for &(sheet, other, key) in &places {
                    if sheet == row.sheet && key != row.key {
                        assert!(
                            at.distance(other) >= 11. - 1e-6,
                            "{angle}°: {key} {other:?} {row:?}"
                        );
                    }
                }
                places.push((row.sheet, at, row.key.as_str()));
            }
        }
        assert!(!places.is_empty());
    }
}

#[test]
fn a_listed_bolt_reaches_the_tread_after_changing_the_number_of_steps() {
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "stair.create",
        json!({"start":[0,0,0],"to":[4000,0,2800],"height":2800,"strings":"cut"}),
    );
    let elements: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    run(
        &mut s,
        "fastener.crossings",
        json!({"elements":elements,"kind":"bolt","diameter":8,"head_depth":22}),
    );
    run(&mut s, "stair.edit", json!({"steps":15}));
    let listed = joint(&s, 70);
    // Last tread: 45 below the landing at 2800. The shaft continues into the string.
    let start = &listed.params["start"];
    let end = &listed.params["end"];
    assert!(
        (start[2].as_f64().unwrap() - 2800.).abs() < 1e-6,
        "{listed:?}"
    );
    assert!(end[2].as_f64().unwrap() < 2755.);
    for (field, point, fixed) in [("end", end, "start"), ("start", start, "end")] {
        let mut lower = point.clone();
        lower[2] = json!(point[2].as_f64().unwrap() - 1.);
        run(
            &mut s,
            "joint.edit",
            json!({"joint":70,"params":{(field):lower}}),
        );
        let edited = joint(&s, 70);
        assert!(
            (edited.params[fixed][2].as_f64().unwrap() - listed.params[fixed][2].as_f64().unwrap())
                .abs()
                < 1e-6,
            "{edited:?}"
        );
        // The 30 mm countersink belongs to the tread, never the string.
        let model = saved_wood(&mut s);
        for id in [18, 1] {
            let part = model.part(frato_timber::ElementId(id)).unwrap();
            let sink = part.cuts.iter().any(|c| {
                c.joint.0 == 70
                    && matches!(c.cut,
                    frato_geom::Cut::Remove(frato_geom::Shape::Cylinder { radius, .. })
                    if (radius - 15.).abs() < 1e-6)
            });
            assert_eq!(sink, id == 18, "{field} #{id}");
        }
        run(&mut s, "edit.undo", json!({}));
    }
    let replay = run(
        &mut s,
        "fastener.create",
        json!({"start":start,"end":end,"kind":"bolt","diameter":8}),
    );
    assert_eq!(replay.value["elements"], json!([18, 1]));
}

/// The length of the first fastener of a joint.
fn length_of(session: &Session, id: u64) -> f64 {
    let items = session.fasteners().unwrap();
    let item = items.iter().find(|item| item.joint == id).unwrap();
    match item.hardware {
        Hardware::Fastener { length, .. } => length,
        _ => panic!("{item:?}"),
    }
}

#[test]
fn a_bolt_meets_the_timbers_on_its_axis_and_every_value_can_be_changed() {
    let (mut session, _) = Fake::session();
    let ids = stack(&mut session, 0.0, &[60.0, 60.0, 60.0]);
    let made_bolt = run(
        &mut session,
        "fastener.create",
        json!({"start": [500, 50, 0], "end": [500, 50, -120], "diameter": 12}),
    );
    // 120 of wood, washers of 4, a nut of 10.8 and 1.75 for a turn of thread: 140.55.
    assert_eq!(made_bolt.value["elements"], json!(ids[..2]));
    assert_eq!(made_bolt.value["length"], json!(150.0));
    assert_eq!(made_bolt.notes, vec![]);
    let id = made(&made_bolt, "joint");

    run(
        &mut session,
        "edit.select",
        json!({"elements": ids[1..], "mode": "replace"}),
    );
    let (two, all) = (&ids[..2], &ids[..]);
    let cases = [
        (json!({"head_depth": 20}), two, 130.0),
        // 180 + 20.55.
        (json!({"head_depth": 0, "end": [500, 50, -180]}), all, 220.0),
        (json!({"kind": "dowel"}), all, 180.0),
        // One of 12 would need 72 of the last 60. One of 6 needs 120 + 36.
        (json!({"kind": "screw", "diameter": 6}), all, 160.0),
        (json!({"direction": [0, 0, -1], "length": 100}), two, 100.0),
        // From the second one on 60 + 36, with 114 of room.
        (
            json!({"length": null, "only_selected": true}),
            &ids[1..],
            100.0,
        ),
        (json!({"count": 3, "spacing": 200}), &ids[1..], 100.0),
        (
            json!({"only_selected": false, "kind": "bolt", "diameter": 12, "washers": "none"}),
            all,
            200.0,
        ),
    ];
    for (patch, elements, length) in cases {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": id, "params": patch}),
        );
        let view = joint(&session, id);
        assert_eq!(view.elements, elements, "{patch}");
        assert_eq!(length_of(&session, id), length, "{patch}");
        assert_eq!(view.issue, None, "{patch}");
        // All values as they are shown change nothing.
        let again = run(
            &mut session,
            "joint.edit",
            json!({"joint": id, "params": view.params}),
        );
        assert_eq!(again.changed, vec![], "{patch}");
        assert_eq!(joint(&session, id).params, view.params, "{patch}");
    }

    // A timber that was pushed under it is found when the start is given again, the same as before.
    let under = beam(
        &mut session,
        [0.0, 0.0, -240.0],
        [2000.0, 0.0, -240.0],
        100.0,
        60.0,
    );
    let again = json!({"joint": id, "params": {"start": [500, 50, 0]}});
    run(&mut session, "joint.edit", again);
    assert_eq!(joint(&session, id).elements, [all, &[under]].concat());
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.delete", json!({"elements": [under]}));

    // Typing passes through places where nothing is. The joint says so and keeps its timbers.
    let away = run(
        &mut session,
        "joint.edit",
        json!({"joint": id, "params": {"start": [500, 900, 0]}}),
    );
    assert_eq!(away.notes.len(), 1);
    session.wait_idle();
    let view = joint(&session, id);
    assert_eq!(
        (view.elements.as_slice(), view.issue),
        (all, Some(away.notes[0].clone()))
    );
    assert!(session.fasteners().unwrap().is_empty());
    let back = json!({"joint": id, "params": {"start": [500, 50, 0]}});
    run(&mut session, "joint.edit", back);
    assert_eq!(length_of(&session, id), 200.0);
}

/// A through hole in 60 of wood with its axis 1 mm inside the edge. The part inside is
/// half a circle plus two sectors of angle asin(1/r) and a triangle of height 1.
fn hole_at_edge(r: f64) -> f64 {
    let sector = std::f64::consts::FRAC_PI_2 + (1.0 / r).asin();
    60.0 * (r * r * sector + (r * r - 1.0).sqrt())
}

#[test]
fn a_screw_that_loses_its_grip_still_reports_the_gap() {
    // 10 + 160 - 120 = 50 into the second timber before it moves.
    for gap in [15, 90] {
        let (mut s, _) = Fake::session();
        let ids = stack(&mut s, 0., &[120., 200.]);
        run(&mut s, "edit.select", json!({"elements":ids}));
        let screw = json!({"only_selected":true,"start":[1000,50,0],
            "direction":[0,0,-1],"kind":"screw","length":160,"diameter":8,"head_depth":10});
        run(&mut s, "fastener.create", screw);
        let moved = run(
            &mut s,
            "modify.move",
            json!({"elements":[ids[1]],"by":[0,0,-gap]}),
        );
        let air = format!("{gap} mm of air between its timbers now");
        let check = run(&mut s, "model.check", json!({"find":["unfit"]}));
        assert!(
            check.value["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|finding| finding["text"]["en"]
                    .as_str()
                    .is_some_and(|text| text.contains(&air))),
            "{:?}",
            check.value
        );
        assert_eq!(
            moved
                .notes
                .iter()
                .any(|n| n.en.contains("more air than wood")),
            gap == 90
        );
    }
}

/// A row of three, 200 apart along X, through a timber 0..2000 long and 0..100 wide and one below it, 0..1000 and 40..140.
/// M16 needs 120 of wood, 10 for washers, 14.8 for the nut and 2 for thread: 150; with 60 of wood, 90.
#[test]
fn a_bolt_that_slips_off_a_timber_says_so() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    beam(
        &mut session,
        [0.0, 0.0, -60.0],
        [2000.0, 0.0, -60.0],
        100.0,
        60.0,
    );
    beam(
        &mut session,
        [0.0, 40.0, -120.0],
        [1000.0, 40.0, -120.0],
        100.0,
        60.0,
    );
    let bolts = json!({"start": [500, 70, 0], "direction": [0, 0, -1], "along": [1, 0, 0], "diameter": 16,
        "count": 3, "spacing": 200});
    let id = made(&run(&mut session, "fastener.create", bolts), "joint");
    let whole = Message::new(
        "No longer through #2: joint #1 (bolt). Length now 90 mm instead of 150 mm.",
        "Geht nicht mehr durch #2: Verbindung #1 (Bolzen). Länge jetzt 90 mm statt 150 mm.",
    );
    let one = Message::new(
        "No longer through #2: joint #1 (bolt, 1 of 3). Length now 90 mm instead of 150 mm.",
        "Geht nicht mehr durch #2: Verbindung #1 (Bolzen, 1 von 3). Länge jetzt 90 mm statt 150 mm.",
    );
    let cases = [
        ([550, 70], None),
        // The last one stands at 1100.
        ([700, 70], Some(one)),
        // It was beside before.
        ([650, 70], None),
        ([500, 70], None),
        // The lower timber starts at y=40. One mm inside: three partial bores of 17.
        // One mm outside: none, even though a circle of radius 8.5 still overlaps the edge.
        ([500, 41], None),
        ([500, 39], Some(whole)),
    ];
    for ([x, y], note) in cases {
        let patch = json!({"joint": id, "params": {"start": [x, y, 0]}});
        let told = run(&mut session, "joint.edit", patch).notes;
        assert_eq!(told, Vec::from_iter(note), "{x} {y}");
        if y <= 41 {
            let removed = if y == 41 {
                3.0 * hole_at_edge(8.5)
            } else {
                0.0
            };
            assert_volume(&mut session, 2, 1000.0 * 100.0 * 60.0 - removed);
            // At y=40 the first bore meets the edge at x=500 + sqrt(8.5² - 1²).
            let corners = wood(&mut session, 2).1;
            assert_eq!(corners.contains(&[50844, 4000, -12000]), y == 41);
        }
    }
    assert_eq!(length_of(&session, id), 90.0);
}

#[test]
fn what_cannot_be_meant_is_refused_with_a_reason() {
    let (mut session, _) = Fake::session();
    stack(&mut session, 0.0, &[60.0, 60.0]);
    let before = fingerprint(&session);
    let with = |more: Value| {
        let mut params = json!({"start": [500, 50, 0], "direction": [0, 0, -1]});
        for (key, value) in more.as_object().unwrap() {
            params[key] = value.clone();
        }
        params
    };
    let kind = |error: &CommandError| match error {
        CommandError::BadParameter { name, .. } => name.clone(),
        CommandError::Refused(_) => "refused".to_owned(),
        CommandError::NotAvailable(_) => "not available".to_owned(),
        CommandError::Unknown(_) => "unknown".to_owned(),
    };
    for (params, expected) in [
        (json!({"start": [500, 50, 0]}), "end"),
        (json!({"start": [0, 0, 0], "end": [0, 0, 0]}), "end"),
        (with(json!({"end": [500, 50, -10]})), "direction"),
        (with(json!({"plate_width": 100})), "plate"),
        (with(json!({"only_selected": true})), "not available"),
        (with(json!({"start": [500, 500, 0]})), "refused"),
        (with(json!({"count": 9, "spacing": 500})), "refused"),
        (with(json!({"count": 600})), "refused"),
        (with(json!({"count": 2, "along": [0, 0, 1]})), "refused"),
        (with(json!({"head_depth": 80, "nut_depth": 60})), "refused"),
        (
            with(json!({"head_depth": 10, "head_diameter": 20})),
            "refused",
        ),
    ] {
        let error = run_err(&mut session, "fastener.create", params.clone());
        assert_eq!(kind(&error), expected, "{params}: {error:?}");
    }
    assert_eq!(before, fingerprint(&session));
    let list = run(&mut session, "list.hardware", json!({}));
    assert_eq!((list.value, list.notes.len()), (json!({"hardware": []}), 1));
}

#[test]
fn a_preset_holds_a_whole_kind_of_bolt() {
    let (mut session, _) = Fake::session();
    stack(&mut session, 0.0, &[60.0, 60.0]);
    let sunk = json!({"diameter": 12, "head_depth": 15, "nut_depth": 15, "count": 2,
        "spacing": 300, "washers": "both"});
    run(
        &mut session,
        "preset.save",
        json!({"kind": "fastener.create", "name": "sunk", "params": sunk}),
    );
    let outcome = run(
        &mut session,
        "fastener.create",
        json!({"start": [500, 50, 0], "direction": [0, 0, -1], "count": 3, "preset": "sunk"}),
    );
    // 120 - 2 * 15 + 20.55 = 110.55. What is given goes before the preset.
    assert_eq!(outcome.value["length"], json!(120.0));
    let params = joint(&session, made(&outcome, "joint")).params;
    assert_eq!(
        (&params["count"], &params["spacing"]),
        (&json!(3), &json!(300.0))
    );
}

/// The area of the regular polygon that is drawn for a circle.
fn round(diameter: f64) -> f64 {
    let step = std::f64::consts::TAU / 24.0;
    12.0 * step.sin() * diameter * diameter / 4.0
}

fn hexagon(flats: f64) -> f64 {
    flats * flats * 3.0_f64.sqrt() / 2.0
}

#[test]
fn fasteners_are_drawn_where_they_are_with_one_mesh_for_equal_ones() {
    let (mut session, _) = Fake::session();
    let ids = stack(&mut session, 0.0, &[60.0, 60.0]);
    let mut set = |more: Value| {
        let mut params = json!({"start": [500, 50, 0], "direction": [0, 0, -1]});
        for (key, value) in more.as_object().unwrap() {
            params[key] = value.clone();
        }
        made(&run(&mut session, "fastener.create", params), "joint")
    };
    let bolts = set(json!({"diameter": 12, "count": 3, "spacing": 100}));
    let rod = set(json!({"kind": "rod", "start": [900, 50, 0]}));
    let screw = set(json!({"kind": "screw", "start": [1000, 50, 0]}));
    let plate = set(json!({"kind": "dowel", "start": [100, 50, 0], "plate": 8}));
    let bore = set(json!({"kind": "bore", "start": [1100, 50, 0]}));
    session.wait_idle();
    let scene = session.scene();
    let of = |id: u64| {
        let items = scene.fasteners.iter().filter(|item| item.joint == id);
        items.collect::<Vec<&FastenerItem>>()
    };
    let close =
        |a: f64, b: f64, name: &str| assert!((a - b).abs() < 1e-6 * b.abs(), "{name}: {a} {b}");

    let three = of(bolts);
    assert_eq!(three.len(), 3);
    assert!(
        three
            .iter()
            .all(|item| Arc::ptr_eq(&item.mesh, &three[0].mesh))
    );
    // Head and washer lie on the wood: the shank starts 4 above it and points down.
    assert_eq!(three[1].frame.origin(), DVec3::new(600.0, 50.0, 4.0));
    assert_eq!(three[1].frame.z(), DVec3::NEG_Z);
    assert_eq!(three[1].elements, ids);
    let volume = round(12.0) * 150.0 + 2.0 * round(44.0) * 4.0 + hexagon(18.0) * (7.5 + 10.8);
    close(three[0].mesh.enclosed_volume(), volume, "bolt");
    // A nut of 14.8 and a washer of 5 on both sides.
    let volume = round(16.0) * 170.0 + 2.0 * (round(56.0) * 5.0 + hexagon(24.0) * 14.8);
    close(of(rod)[0].mesh.enclosed_volume(), volume, "rod");
    // 60 + 48, rounded up to 110, of which the last 8 are a cone.
    let volume = round(8.0) * (102.0 + 8.0 / 3.0) + hexagon(13.0) * 5.5;
    close(of(screw)[0].mesh.enclosed_volume(), volume, "screw");
    for (item, low, high) in [
        (three[0], -7.5, 150.0),
        (of(rod)[0], 0.0, 170.0),
        (of(screw)[0], -5.5, 110.0),
    ] {
        let bounds = item.mesh.bounds().unwrap();
        assert_eq!((bounds.min.z, bounds.max.z), (low, high), "{item:?}");
        assert_eq!(item.mesh.triangles.len(), item.mesh.triangle_faces.len());
    }
    let sizes: Vec<_> = of(plate).iter().map(|item| item.hardware.clone()).collect();
    // In the joint between the two: two diameters to every side of the pin, 48, in whole centimetres.
    let steel = Hardware::Plate {
        depth: 50.0,
        width: 50.0,
        thickness: 8.0,
    };
    assert_eq!((sizes.len(), &sizes[1]), (2, &steel));
    close(
        of(plate)[1].mesh.enclosed_volume(),
        50.0 * 50.0 * 8.0,
        "plate",
    );
    assert!(of(bore).is_empty());

    // Moved along, a bolt keeps its mesh; it is hidden with the last of its timbers.
    let old = Arc::clone(&three[0].mesh);
    run(
        &mut session,
        "modify.move",
        json!({"elements": ids, "by": [0, 0, 100]}),
    );
    session.wait_idle();
    let scene = session.scene();
    let moved = scene.fasteners.iter().find(|item| item.joint == bolts);
    let moved = moved.unwrap();
    assert!(Arc::ptr_eq(&moved.mesh, &old));
    assert_eq!(moved.frame.origin().z, 104.0);
    for (hidden, shown) in [(ids[0], 7), (ids[1], 0)] {
        run(
            &mut session,
            "edit.show",
            json!({"elements": [hidden], "mode": "hide"}),
        );
        assert_eq!(session.scene().fasteners.len(), shown);
    }
    assert_eq!(session.fasteners().unwrap().len(), 7);
}

#[test]
fn timbers_with_equal_holes_have_one_number_and_with_others_not() {
    let (mut session, _) = Fake::session();
    let mut pairs = Vec::new();
    let mut joints = Vec::new();
    for y in [0.0, 1000.0] {
        pairs.extend(stack(&mut session, y, &[60.0, 60.0]));
        let bolt = json!({"start": [500, y + 50.0, 0], "direction": [0, 0, -1]});
        let outcome = run(&mut session, "fastener.create", bolt);
        joints.push(made(&outcome, "joint"));
    }
    let numbers = |session: &mut Session| {
        run(session, "list.number", json!({"keep": false}));
        let all = session.elements();
        let of = |id: &u64| {
            all.iter()
                .find(|e| e.id == *id)
                .unwrap()
                .part_number
                .unwrap()
        };
        pairs.iter().map(of).collect::<Vec<u32>>()
    };
    assert_eq!(numbers(&mut session), [1, 1, 1, 1]);
    let edit = |session: &mut Session, params: Value| {
        let params = json!({"joint": joints[1], "params": params});
        run(session, "joint.edit", params);
    };
    edit(&mut session, json!({"hole": 18}));
    let [a, b, c, d] = numbers(&mut session)[..] else {
        panic!()
    };
    assert!(a == b && c == d && a != c, "{a} {b} {c} {d}");
    // Only the upper one has a countersink.
    edit(&mut session, json!({"hole": null, "head_depth": 15}));
    let [a, b, c, d] = numbers(&mut session)[..] else {
        panic!()
    };
    assert!(a == b && a == d && a != c, "{a} {b} {c} {d}");
    // The lower ones are notched for a post each. For whom a cut is made is no difference.
    for (at, y) in [(1, 50.0), (3, 1050.0)] {
        let post = beam(
            &mut session,
            [800.0, y, -2000.0],
            [800.0, y, -90.0],
            40.0,
            40.0,
        );
        let notch = json!({"hosts": [pairs[at]], "guests": [post]});
        run(&mut session, "joint.notch", notch);
    }
    let [a, b, _, d] = numbers(&mut session)[..] else {
        panic!()
    };
    assert!(b == d && a != b, "{a} {b} {d}");
}

#[test]
fn the_hardware_list_counts_every_piece_and_survives_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    stack(&mut session, 0.0, &[60.0, 60.0, 60.0]);
    let aids = stack(&mut session, 1000.0, &[60.0, 60.0]);
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": aids, "auxiliary": true}),
    );
    for (x, more) in [
        (
            300,
            json!({"end": [300, 50, -120], "diameter": 12, "count": 2, "rows": 2,
            "spacing": 100, "row_spacing": 40, "start": [300, 70, 0]}),
        ),
        (700, json!({"diameter": 12})),
        (
            800,
            json!({"kind": "rod", "count": 2, "end": [800, 50, -120]}),
        ),
        (
            1000,
            json!({"kind": "screw", "count": 3, "end": [1000, 50, -120], "washers": "head"}),
        ),
        (1700, json!({"kind": "dowel", "plate": 10})),
        (1300, json!({"kind": "bore"})),
        (400, json!({"start": [400, 1050, 0]})),
    ] {
        let mut params = json!({"start": [x, 50, 0], "direction": [0, 0, -1]});
        for (key, value) in more.as_object().unwrap() {
            params[key] = value.clone();
        }
        if params.get("end").is_some() {
            params["end"][1] = params["start"][1].clone();
            params.as_object_mut().unwrap().remove("direction");
        }
        run(&mut session, "fastener.create", params);
    }
    let path = dir.path().join("eisen.csv");
    let outcome = run(&mut session, "list.hardware", json!({"path": path}));
    // Four bolts and the one through all three have a nut and two washers each, both rods two and
    // two. The bore is no steel, and the bolt through the aids is not built. 330 x 100 x 10 at 7850 kg/m3 are 2.59 kg.
    let csv = std::fs::read_to_string(&path).unwrap();
    let expected = [
        "\u{feff}Anzahl;Artikel;Durchmesser;Länge [mm];Maße [mm];Gewicht je Stück [kg];Gewicht [kg]",
        "4;Bolzen;M12;150;;;",
        "1;Bolzen;M12;220;;;",
        "3;Holzschraube;8;110;;;",
        "1;Stabdübel;12;180;;;",
        "2;Gewindestange;M16;170;;;",
        "5;Mutter;M12;;;;",
        "4;Mutter;M16;;;;",
        "3;Unterlegscheibe;8;;28 x 3;;",
        "10;Unterlegscheibe;M12;;44 x 4;;",
        "4;Unterlegscheibe;M16;;56 x 5;;",
        "1;Stahlblech;;;330 x 100 x 10;2,59;2,59",
    ];
    assert_eq!(csv.lines().collect::<Vec<_>>(), expected);
    assert_eq!(outcome.value["hardware"].as_array().unwrap().len(), 11);
    assert_eq!(outcome.value["hardware"][0]["quantity"], json!(4));
    // On a plan they are called the same, not by the box around them.
    let path = dir.path().join("plan.svg");
    let plan = run(&mut session, "sheet.plan", json!({"path": path}));
    let svg = std::fs::read_to_string(plan.value["files"][0].as_str().unwrap()).unwrap();
    for text in [
        ">Bolzen<",
        ">M12 × 150<",
        ">Holzschraube<",
        ">8 × 110<",
        ">330 × 100 × 10<",
    ] {
        assert!(svg.contains(text), "{text}");
    }
    let path = dir.path().join("eisen.xlsx");
    run(&mut session, "list.hardware", json!({"path": path}));
    assert!(std::fs::read(&path).unwrap().starts_with(b"PK"));

    let file = dir.path().join("x.frato");
    run(&mut session, "file.save", json!({"path": file}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": file}));
    let english = |session: &Session| session.hardware_list(Language::English).unwrap();
    assert_eq!(english(&again), english(&session));
    assert!(matches!(&english(&again).rows[0][1], Cell::Text(text) if text == "Bolt"));
    let described = |session: &Session| {
        let all = session.joints().into_iter();
        all.map(|j| (j.elements, j.params)).collect::<Vec<_>>()
    };
    assert_eq!(described(&again), described(&session));
}

#[test]
fn bought_parts_have_a_hardware_row_but_auxiliary_helpers_and_infill_do_not() {
    let (mut session, _) = Fake::session();
    let part = beam(&mut session, [0., 0., 0.], [0., 750., 0.], 80., 40.);
    let aid = beam(&mut session, [100., 0., 0.], [100., 750., 0.], 80., 40.);
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [part], "auxiliary": true, "bought": true, "name": "Post foot"}),
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [aid], "auxiliary": true}),
    );
    // Keep this a version 7 drawing with no hardware besides the bought part.
    run(
        &mut session,
        "timberwall.create",
        json!({"points": [[0., 2000., 0.], [4000., 2000., 0.]], "infill": "Lehmstein", "pins": 0}),
    );
    let has_infill = |session: &Session| {
        session
            .elements()
            .iter()
            .any(|own| own.name == "Ausfachung")
    };
    assert!(has_infill(&session));

    let check = |session: &mut Session| {
        // The purchased part runs 750 along model Y; its own axes give 750 × 80 × 40.
        let list = run(session, "list.hardware", json!({}));
        assert!(list.notes.is_empty());
        assert_eq!(
            list.value["hardware"],
            json!([{"quantity": 1, "article": "Post foot", "diameter": null,
                "length": null, "size": [750., 80., 40.], "element": part}])
        );
        let table = session.hardware_list(Language::English).unwrap();
        assert_eq!(
            table.rows,
            vec![vec![
                Cell::Integer(1),
                Cell::Text("Post foot".to_owned()),
                Cell::Empty,
                Cell::Empty,
                Cell::Text("750 x 80 x 40".to_owned()),
                Cell::Text(format!("#{part}")),
            ]]
        );
    };
    check(&mut session);
    // An existing v7 drawing already contains bought marks on these generated panels.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("infill.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let (mut reopened, _) = Fake::session();
    run(&mut reopened, "file.open", json!({"path": path}));
    assert!(has_infill(&reopened));
    check(&mut reopened);
}

#[test]
fn a_plan_has_places_for_the_bores_and_keeps_that_wish() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    stack(&mut session, 0.0, &[60.0, 60.0]);
    let row = json!({"start": [500, 30, 0], "direction": [0, 0, -1], "count": 2, "spacing": 1000,
        "diameter": 12});
    let bolts = made(&run(&mut session, "fastener.create", row), "joint");
    let plan = |session: &mut Session, name: &str, bores: bool| {
        let path = dir.path().join(format!("{name}.svg"));
        let ask = json!({"path": path, "name": name, "views": ["top"], "bores": bores});
        let made = run(session, "sheet.plan", ask);
        std::fs::read_to_string(made.value["files"][0].as_str().unwrap()).unwrap()
    };
    // The bolts stand 500 and 1500 from the left and 30 from the lower edge; 50 is the axis of the timbers. Both timbers have each hole, 1 wider than
    // the bolt.
    let without = plan(&mut session, "without", false);
    let with = plan(&mut session, "with", true);
    for text in [">2× Ø13<", ">500<", ">1500<", ">30<"] {
        assert!(with.contains(text) && !without.contains(text), "{text}");
    }
    let stale = |session: &mut Session| {
        run(session, "sheet.check", json!({})).value["plans_out_of_date"].clone()
    };
    assert_eq!(stale(&mut session), json!([]));
    let wider = json!({"joint": bolts, "params": {"diameter": 16}});
    run(&mut session, "joint.edit", wider);
    assert_eq!(stale(&mut session), json!(["with", "without"]));
}

/// What is left of a joint when its timbers are deleted one after the other: it goes on in the others at the same place, and
/// goes when nothing sensible is left. Four timbers of 60 lie on top of each other, the first one at the top; the notch is
/// in one that seven others lie across.
#[test]
fn a_joint_goes_on_in_the_timbers_that_are_left() {
    let down = json!([0, 0, -1]);
    let at = json!({"start": [500, 50, 10], "direction": down, "diameter": 12});
    let with = |kind: &str| {
        let mut at = at.clone();
        at["kind"] = json!(kind);
        ("fastener.create", at)
    };
    let drill = |ids: &[u64]| {
        let mut at = at.clone();
        at["elements"] = json!(ids);
        ("joint.drill", at)
    };
    // How many timbers have it after each step; the first one goes first, then the third, the second and the last.
    type Of<'a> = Box<dyn Fn(&[u64]) -> (&'static str, Value) + 'a>;
    let cases: [(Of, [usize; 3]); 3] = [
        (Box::new(|_| with("bolt")), [3, 2, 0]),
        (Box::new(|_| with("bore")), [3, 2, 1]),
        (Box::new(|ids| drill(ids)), [3, 2, 1]),
    ];
    for (of, left) in cases {
        let (mut session, _) = Fake::session();
        // Each begins 100 further back, so the same place is another one in the next frame.
        let ids = [1.0, 2.0, 3.0, 4.0].map(|n| {
            let (x, z) = (-100.0 * n, -60.0 * n);
            beam(&mut session, [x, 0.0, z], [2000.0, 0.0, z], 100.0, 60.0)
        });
        let (command, params) = of(&ids);
        let id = made(&run(&mut session, command, params), "joint");
        for (gone, left) in [ids[0], ids[2], ids[1]].into_iter().zip(left) {
            run(&mut session, "edit.delete", json!({"elements": [gone]}));
            let joints = session.joints();
            let found = joints.iter().find(|joint| joint.id == id);
            assert_eq!(
                found.map_or(0, |joint| joint.elements.len()),
                left,
                "{command}"
            );
            if let Some(joint) = found {
                assert_eq!(joint.issue, None, "{command}");
                let start = joint_params(&session, id)["start"].clone();
                let start: [f64; 3] = serde_json::from_value(start).unwrap();
                let off = DVec3::from(start) - DVec3::new(500.0, 50.0, start[2]);
                assert!(off.length() < 1e-6, "{command}: {start:?}");
            }
        }
    }

    let (mut session, _) = Fake::session();
    let host = beam(&mut session, [0.0; 3], [8000.0, 0.0, 0.0], 100.0, 100.0);
    let across: Vec<u64> = (1..=8)
        .map(|n| {
            let x = f64::from(n) * 900.0;
            beam(
                &mut session,
                [x, -500.0, 50.0],
                [x, 500.0, 50.0],
                60.0,
                100.0,
            )
        })
        .collect();
    let notch = json!({"hosts": [host], "guests": across});
    let id = made(&run(&mut session, "joint.notch", notch), "joint");
    run(
        &mut session,
        "edit.delete",
        json!({"elements": [across[0]]}),
    );
    assert_eq!(joint(&session, id).elements.len(), 8);
    // Without its host it goes. The host alone was cut, or all of them: only those that were are named.
    let told = run(&mut session, "edit.delete", json!({"elements": [host]}));
    assert!(session.joints().is_empty(), "{told:?}");
}

/// Two posts of 100 by 100 with a bore along Y at 1000 and at 1400 of their height. A slanting timber beside them makes
/// a building of the frame, whose dimensions the plan chooses by the posts.
#[test]
fn a_loose_timber_beside_a_frame_takes_no_bore_off_its_plan() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = Session::new(Arc::new(KernelGeometry));
    for (x, z) in [(0.0, 1000), (3000.0, 1400)] {
        let post = beam(&mut session, [x, 0.0, 0.0], [x, 0.0, 2500.0], 100.0, 100.0);
        let bore = json!({"elements": [post], "start": [x, -200, z], "direction": [0, 1, 0], "diameter": 14});
        run(&mut session, "joint.drill", bore);
    }
    beam(
        &mut session,
        [0.0, 2000.0, 0.0],
        [0.0, 5000.0, 2000.0],
        80.0,
        160.0,
    );
    let plan = |session: &mut Session, views: Value| {
        let path = dir.path().join("p.svg");
        let ask = json!({"path": path, "views": views, "bores": true, "language": "de"});
        let made = run(session, "sheet.plan", ask);
        let svg = std::fs::read_to_string(made.value["files"][0].as_str().unwrap()).unwrap();
        let mut notes = made.notes.iter();
        let said = notes.find(|note| note.de.contains("nicht bemaßt"));
        (svg, said.map(|note| note.de.contains("ansichten=front")))
    };
    let (svg, is_said) = plan(&mut session, json!(["auto"]));
    for text in [">2× Ø14<", ">1000<", ">1400<"] {
        assert!(svg.contains(text), "{text}");
    }
    assert_eq!(is_said, None);
    // Nothing is measured there, and it says so: no dimensions at all, or the bores lie across.
    for view in ["isometric", "right"] {
        let (svg, is_said) = plan(&mut session, json!([view]));
        assert!(!svg.contains("Ø14<"), "{view}");
        assert_eq!(is_said, Some(true), "{view}");
    }
    // The front is no help for a blind bore from behind, only the back is.
    let mut session = Session::new(Arc::new(KernelGeometry));
    let post = beam(&mut session, [0.0; 3], [0.0, 0.0, 2500.0], 100.0, 100.0);
    let bore = json!({"elements": [post], "start": [0, 150, 1000], "direction": [0, -1, 0], "diameter": 14, "depth": 90});
    run(&mut session, "joint.drill", bore);
    for (view, said) in [("front", Some(false)), ("top", Some(false)), ("back", None)] {
        let (svg, is_said) = plan(&mut session, json!([view]));
        assert_eq!(
            (svg.contains("Ø14<"), is_said),
            (view == "back", said),
            "{view}"
        );
    }
}

#[test]
fn split_weld_and_longer_timbers_leave_the_fasteners_where_they_are() {
    let (mut session, _) = Fake::session();
    let ids = stack(&mut session, 0.0, &[60.0, 60.0]);
    let row = json!({"start": [500, 50, 0], "direction": [0, 0, -1], "count": 2, "spacing": 1000});
    let id = made(&run(&mut session, "fastener.create", row), "joint");
    let before = joint(&session, id);
    let mut check = |command: &str, params: Value, elements: &dyn Fn(&Value) -> Vec<u64>| {
        let outcome = run(&mut session, command, params);
        session.wait_idle();
        let view = joint(&session, id);
        assert_eq!(view.elements, elements(&outcome.value), "{command}");
        assert_eq!(view.params, before.params, "{command}");
        assert_eq!(view.issue, None, "{command}");
        assert_eq!(session.fasteners().unwrap().len(), 2, "{command}");
        let named = |note: &&Message| note.en.contains(&format!("Joint #{id} "));
        let notes = outcome.notes.iter().filter(named).count();
        (outcome.value, notes)
    };
    let plane = json!({"elements": [ids[0]], "point": [1000, 0, 0], "normal": [1, 0, 0]});
    let (split, notes) = check("modify.split", plane, &|value| {
        let new = value["pieces"][0][1].as_u64().unwrap();
        vec![ids[0], new, ids[1]]
    });
    assert_eq!(notes, 1);
    let pieces = json!({"elements": split["pieces"][0]});
    let (_, notes) = check("modify.merge", pieces, &|_| ids.clone());
    assert_eq!(notes, 1);
    let longer = json!({"elements": [ids[0]], "end": "start", "by": 300});
    check("modify.length", longer, &|_| ids.clone());

    // Two 60 plates plus six diameters in the stud: 156 rounds up to 160.
    // The saw at 1000 is 1340 below that tip, not a new joint for the screw.
    for length in [160, 200] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let wall = json!({"start":[0,0,0],"end":[6000,0,0],"build_up":"frame"});
        run(&mut s, "wall.create", wall);
        run(&mut s, "edit.select", json!({"elements":[2,3,5]}));
        let mut screw = json!({"kind":"screw","start":[5970,-80,2500],"direction":[0,0,-1],
            "diameter":6,"hole":5,"only_selected":true});
        if length == 200 {
            screw["length"] = json!(length);
        }
        let id = made(&run(&mut s, "fastener.create", screw), "joint");
        let split = json!({"elements":[5],"point":[0,0,1000],"normal":[0,0,1]});
        let cut = run(&mut s, "modify.split", split);
        let top = cut.value["pieces"][0][1].as_u64().unwrap();
        let view = joint(&s, id);
        assert!(view.elements.contains(&top) && !view.elements.contains(&5));
        assert_eq!(view.issue, None, "{cut:?}");
        assert_eq!(length_of(&s, id), f64::from(length));
        // The rim at the blind bottom is the lowest point of the bore. No bore below the saw.
        let rim = |s: &mut Session, piece| {
            wood(s, piece)
                .1
                .into_iter()
                .filter(|p| (p[0] - 597000).abs() <= 251 && (p[1] + 8000).abs() <= 251)
                .map(|p| p[2])
                .min()
        };
        assert_eq!(rim(&mut s, top), Some(i64::from(2500 - length) * 100));
        assert_eq!(rim(&mut s, 5), None);
        run(&mut s, "edit.delete", json!({"elements":[5]}));
        assert_eq!(length_of(&s, id), f64::from(length));
    }
}

/// The middle timber runs to x = 1000. The plate sits in it at depth 90 (60..120).
/// In the field, only the screws at 500 and 800 lose it; 1100 and 1400 have two timbers throughout.
#[test]
fn losing_a_plate_or_some_of_the_hold_of_a_field_is_told_once() {
    for plate in [true, false] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        stack(&mut session, 0.0, &[60.0]);
        let middle = beam(
            &mut session,
            [0.0, 0.0, -120.0],
            [1000.0, 0.0, -120.0],
            100.0,
            60.0,
        );
        beam(
            &mut session,
            [0.0, 0.0, -180.0],
            [1000.0, 0.0, -180.0],
            100.0,
            60.0,
        );
        let mut params = if plate {
            // Remove two timbers together. Only the second had a slot.
            beam(
                &mut session,
                [0.0, 0.0, -240.0],
                [1000.0, 0.0, -240.0],
                100.0,
                60.0,
            );
            run(
                &mut session,
                "edit.attributes",
                json!({"elements":[1], "name":"Deckholz"}),
            );
            json!({"plate": 8, "plate_at": 90, "diameter": 16})
        } else {
            beam(
                &mut session,
                [1000.0, 0.0, -180.0],
                [2000.0, 0.0, -180.0],
                100.0,
                120.0,
            );
            json!({"kind":"screw", "count":4, "spacing":300, "along":[1,0,0], "diameter":8})
        };
        params["start"] = json!([500, 50, 0]);
        params["direction"] = json!([0, 0, -1]);
        let id = made(&run(&mut session, "fastener.create", params), "joint");
        if !plate {
            // Moving the middle timber puts its end at 801, then 799. The screw at 500
            // keeps its full 8 mm bore; only the one at 800 crosses the edge.
            let one = 1000.0 * 100.0 * 60.0 - std::f64::consts::PI * 4.0 * 4.0 * 60.0;
            for (dx, extra) in [(-199, hole_at_edge(4.0)), (-2, 0.0)] {
                let shift = json!({"elements":[middle], "by":[dx,0,0]});
                let notes = run(&mut session, "modify.move", shift).notes;
                assert_volume(&mut session, middle, one - extra);
                // At the end face, y=50 + sqrt(4² - 1²) if the screw still bites.
                let corners = wood(&mut session, middle).1;
                let end = if dx == -199 { 80100 } else { 79900 };
                assert_eq!(corners.contains(&[end, 5387, -12000]), dx == -199);
                let lost = notes
                    .iter()
                    .filter(|n| n.en.contains("screw 2") && n.de.contains("Schraube 2"));
                assert_eq!(lost.count(), usize::from(dx == -2), "{notes:?}");
            }
            for _ in 0..2 {
                run(&mut session, "edit.undo", json!({}));
            }
            for (command, cut, end, screw) in [
                (
                    "modify.split",
                    json!({"elements":[middle],"point":[500,0,0],"normal":[1,0,0],"gap":40}),
                    480,
                    1,
                ),
                (
                    "modify.cut_up",
                    json!({"elements":[middle],"parts":2,"kind":"cut","gap":40}),
                    480,
                    1,
                ),
                (
                    "joint.plane_cut",
                    json!({"elements":[middle],"point":[700,0,0],"normal":[1,0,0],"keep":[0,0,0]}),
                    700,
                    2,
                ),
            ] {
                let notes = run(&mut session, command, cut).notes;
                let corners = wood(&mut session, middle).1;
                assert_eq!(
                    corners.iter().map(|p| p[0]).max(),
                    Some(end * 100),
                    "{command}"
                );
                let lost = notes
                    .iter()
                    .filter(|n| n.en.contains(&format!("screw {screw}")) && n.en.contains("#2"));
                assert_eq!(lost.count(), 1, "{command}: {notes:?}");
                run(&mut session, "edit.undo", json!({}));
            }
        }
        let gone = if plate {
            json!({"elements":[1,middle]})
        } else {
            json!({"elements":[middle]})
        };
        let notes = run(&mut session, "edit.delete", gone).notes;
        let (en, de) = if plate {
            ("steel plate", "Stahlblech")
        } else {
            ("screws 1, 2", "Schrauben 1, 2")
        };
        assert_eq!(notes.len(), 1, "{notes:?}");
        let note = &notes[0];
        assert!(note.en.contains(en) && note.de.contains(de), "{note:?}");
        assert!(note.en.contains("#2") && note.de.contains("#2"), "{note:?}");
        assert!(
            !note.en.contains("Deckholz") && !note.de.contains("Deckholz"),
            "{note:?}"
        );
        assert!(!joint(&session, id).elements.contains(&middle));
        assert_eq!(
            session
                .fasteners()
                .unwrap()
                .iter()
                .filter(|item| matches!(item.hardware, Hardware::Fastener { .. }))
                .count(),
            if plate { 1 } else { 4 }
        );
    }

    // The top plates take 120. With the new stud ending at 1580 (or 1080)
    // just the first two screws still hold it, the others only the batten.
    for (count, spacing, height) in [(4, 450, 1700), (10, 150, 1200)] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let wall = json!({"start":[0,0,0], "end":[5000,0,0], "height":2600,"build_up":"frame"});
        run(&mut session, "wall.create", wall);
        let batten = beam(
            &mut session,
            [1220.0, 0.0, 0.0],
            [1280.0, 0.0, 0.0],
            60.0,
            2400.0,
        );
        let field = json!({"kind":"screw","diameter":8,"start":[1250,60,800],"direction":[0,-1,0],
            "along":[0,0,1],"spacing":spacing,"count":count});
        let id = made(&run(&mut session, "fastener.create", field), "joint");
        let stud = joint(&session, id)
            .elements
            .into_iter()
            .find(|&n| n != batten)
            .unwrap();
        let notes = run(&mut session, "wall.edit", json!({"wall":1,"height":height})).notes;
        let corners = wood(&mut session, stud).1;
        assert_eq!(
            corners.iter().map(|p| p[2]).max(),
            Some((height - 120) * 100)
        );
        let lost: Vec<_> = notes
            .iter()
            .filter(|n| n.en.contains("3, 4") && n.en.contains(&format!("#{stud} ")))
            .collect();
        assert_eq!(lost.len(), 1, "{notes:?}");
        if count == 10 {
            for line in [&lost[0].en, &lost[0].de] {
                assert!(
                    line.contains('8') && line.contains("3, 4, 5, 6, 7") && !line.contains("7, 8"),
                    "{line}"
                );
            }
        }
    }
}

/// Depth and width of the only steel plate.
fn steel(session: &mut Session) -> (f64, f64) {
    session.wait_idle();
    let scene = session.scene();
    let mut plates = scene
        .fasteners
        .iter()
        .filter_map(|item| match item.hardware {
            Hardware::Plate { depth, width, .. } => Some((depth, width)),
            _ => None,
        });
    plates.next().unwrap()
}

/// A sill 120 x 200 with a post on it, and a bolt in each, 190 apart.
fn post_on_sill(session: &mut Session, y: f64, plate: &Value) -> Result<u64, CommandError> {
    beam(
        session,
        [-1000.0, 0.0, 0.0],
        [1000.0, 0.0, 0.0],
        120.0,
        200.0,
    );
    let post = json!({"start": [50, y, 200], "end": [50, y, 1500], "up": [-1, 0, 0], "width": 50, "height": 100});
    run(session, "beam.create", post);
    let mut bolts = json!({"start": [0, -200, 110], "direction": [0, 1, 0], "along": [0, 0, 1], "diameter": 12,
        "count": 2, "spacing": 190, "plate": 8});
    for (name, size) in plate.as_object().unwrap() {
        bolts[name] = size.clone();
    }
    let set = session.execute("fastener.create", &bolts)?;
    Ok(made(&set, "joint"))
}

/// In a drawing from before there was one plate for all timbers the plate stays as it is until the joint is changed. Without
/// sizes it is 190 + 48 long and 48 wide then, in whole centimetres. With them, 300 wide and 130 deep in each timber, it is
/// 260 x 300 before and after.
#[test]
fn an_old_plate_stays_as_it_is_until_its_joint_is_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    let small = json!({"plate_depth": 130, "plate_width": 300});
    let needed = post_on_sill(&mut Fake::session().0, 35.0, &small).unwrap_err();
    assert!(format!("{needed:?}").contains("238 mm"), "{needed:?}");
    for (width, depth, lies, is_whole) in [
        (Value::Null, Value::Null, (240.0, 50.0), false),
        (json!(300), json!(130), (260.0, 300.0), true),
    ] {
        let (mut session, _) = Fake::session();
        let id = post_on_sill(&mut session, 35.0, &json!({"plate_depth": 240})).unwrap();
        run(&mut session, "file.save", json!({"path": path}));
        let format = Format::new(&[]);
        let mut document = format.load::<Value>(&path).unwrap().package.document;
        let bolt = &mut document["model"]["joints"][0]["params"]["fastener"];
        let plate = bolt["parts"]["plate"].as_object_mut().unwrap();
        assert_eq!(plate.remove("is_shared"), Some(json!(true)));
        plate.insert("width".to_owned(), width);
        plate.insert("depth".to_owned(), depth);
        format.save(&path, &Package::new(document)).unwrap();
        run(&mut session, "file.open", json!({"path": path}));
        let old = steel(&mut session);
        assert_eq!(old == lies, is_whole, "{old:?}");
        assert_eq!(joint(&session, id).issue.is_none(), is_whole);
        // To suspend it is no change.
        for enabled in [false, true] {
            run(
                &mut session,
                "joint.edit",
                json!({"joint": id, "enabled": enabled}),
            );
        }
        assert_eq!(steel(&mut session), old);
        run(
            &mut session,
            "joint.edit",
            json!({"joint": id, "params": {"washers": "both"}}),
        );
        assert_eq!(steel(&mut session), lies);
        assert_eq!(joint(&session, id).issue, None);
    }
}

/// The plate lies from y = 56 to 64 in the sill. A post that ends at 50 is beside it, drawn like that or moved there.
#[test]
fn a_bolt_that_goes_past_the_steel_is_told() {
    for (y, by) in [(0.0, None), (35.0, Some(-35.0))] {
        let (mut session, _) = Fake::session();
        let id = post_on_sill(&mut session, y, &json!({})).unwrap();
        if let Some(by) = by {
            assert_eq!(joint(&session, id).issue, None);
            let post = json!({"elements": [2], "by": [0, by, 0]});
            run(&mut session, "modify.move", post);
        }
        session.wait_idle();
        let issue = joint(&session, id).issue.unwrap();
        assert!(issue.en.contains("1 of 1 fasteners"), "{issue:?}");
        let check = run(&mut session, "model.check", json!({}));
        assert!(
            format!("{:?}", check.value).contains(&issue.en),
            "{check:?}"
        );
    }
}

/// Bolts 100 before and behind the joint of two beams 200 high need 130 in each, or have the 150 that are given. Half a degree or
/// 2 mm nobody draws on purpose. With more bend the plate is as small as the bolts allow, 248 x 48, but sizes that
/// are given still count from the end of each beam.
#[test]
fn a_hair_of_bend_does_not_change_the_plate_of_a_butt_joint() {
    let bent = |degrees: f64, by: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (from, to) = ([by, 0.0, 0.0], [by + 1000.0 * cos, 1000.0 * sin, 0.0]);
        ([-1000.0, 0.0, 0.0], [0.0, 0.0, 0.0], from, to)
    };
    let raised = |degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let to = [1000.0 * cos, 0.0, 1000.0 * sin];
        ([-1000.0, 0.0, 0.0], [0.0; 3], [0.0; 3], to)
    };
    let typed = |x: f64, y: f64| {
        (
            [0.0; 3],
            [921.0, 391.0, 0.0],
            [921.0, 391.0, 0.0],
            [x, y, 0.0],
        )
    };
    let straight = (260.0, 200.0);
    let cases = [
        (raised(0.0), straight),
        (raised(0.01), straight),
        (raised(0.1), straight),
        (raised(0.49), straight),
        (raised(1.0), (250.0, 50.0)),
        (bent(0.03, 0.0), straight),
        (bent(0.49, 0.0), straight),
        (bent(0.0, -0.2), straight),
        (bent(0.0, 1.9), straight),
        (typed(1841.0, 781.0), straight),
    ];
    for ((start, end, from, to), plain) in cases {
        let way = [end[0] - start[0], end[1] - start[1], 0.0];
        let long = f64::hypot(way[0], way[1]);
        let way = way.map(|part| part / long);
        for (sizes, plate) in [
            (json!({}), plain),
            (
                json!({"plate_depth": 150, "plate_width": 100}),
                (300.0, 100.0),
            ),
            (
                json!({"plate_depth": 260, "plate_width": 100}),
                (520.0, 100.0),
            ),
        ] {
            let (mut session, _) = Fake::session();
            beam(&mut session, start, end, 120.0, 200.0);
            beam(&mut session, from, to, 120.0, 200.0);
            let across = [-way[1], way[0], 0.0];
            let first = [0, 1].map(|n| end[n] - 100.0 * way[n] - 200.0 * across[n]);
            let mut bolts = json!({"start": [first[0], first[1], 100], "direction": across, "along": way,
                "diameter": 12, "count": 2, "spacing": 200, "plate": 8});
            for (name, size) in sizes.as_object().unwrap() {
                bolts[name] = size.clone();
            }
            let id = made(&run(&mut session, "fastener.create", bolts), "joint");
            let found = steel(&mut session);
            assert!(
                (found.0 - plate.0).abs() < 1e-6 && (found.1 - plate.1).abs() < 1e-6,
                "{from:?} to {to:?}, {sizes}: {found:?}"
            );
            assert_eq!(joint(&session, id).issue, None, "{to:?}, {sizes}");
        }
    }
}

/// A plate of 40 for a bolt of 12, which needs 48, was taken once. In such a drawing the bolt goes to other timbers
/// and takes in one that was pushed under them, and the plate stays named.
#[test]
fn a_fastener_whose_plate_is_too_small_can_still_be_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    let (mut session, _) = Fake::session();
    let first = stack(&mut session, 0.0, &[60.0, 60.0]);
    let mut second = stack(&mut session, 500.0, &[60.0, 60.0]);
    let bolt = json!({"start": [500, 50, 0], "end": [500, 50, -120], "diameter": 12, "plate": 8,
        "plate_at": 30, "plate_width": 48});
    let id = made(&run(&mut session, "fastener.create", bolt), "joint");
    run(&mut session, "file.save", json!({"path": path}));
    let format = Format::new(&[]);
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    let bolt = &mut document["model"]["joints"][0]["params"]["fastener"];
    assert_eq!(bolt["parts"]["plate"]["width"], json!(48.0));
    bolt["parts"]["plate"]["width"] = json!(40.0);
    format.save(&path, &Package::new(document)).unwrap();
    run(&mut session, "file.open", json!({"path": path}));
    assert_eq!(joint(&session, id).elements, first);

    for is_third in [false, true] {
        if is_third {
            let under = [[0.0, 500.0, -180.0], [2000.0, 500.0, -180.0]];
            second.push(beam(&mut session, under[0], under[1], 100.0, 60.0));
        }
        let there =
            json!({"joint": id, "params": {"start": [500, 550, 0], "end": [500, 550, -180]}});
        run(&mut session, "joint.edit", there);
        session.wait_idle();
        let bolt = joint(&session, id);
        assert_eq!(bolt.elements, second);
        let issue = bolt.issue.unwrap();
        assert!(issue.de.contains("48"), "{issue:?}");
    }
}
