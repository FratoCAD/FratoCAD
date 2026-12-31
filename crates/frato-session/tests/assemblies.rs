//! Assemblies, joined parts, saved views and construction aids through the public interface.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::f64::consts::{FRAC_PI_2, PI};

use common::*;
use frato_command::{Among, Cell, CommandError, CommandHost, ObjectRef, PartFilter};
use frato_geom::DVec3;
use frato_io_native::{Format, Package};
use frato_session::{AidKind, Session};
use serde_json::{Value, json};

fn ids(value: &Value) -> Vec<u64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .collect()
}

/// `(assembly, its elements)` in id order.
fn members(session: &Session) -> Vec<(u64, Vec<u64>)> {
    let all = session.assemblies();
    all.iter().map(|a| (a.id, a.elements.clone())).collect()
}

fn numbers(session: &Session) -> Vec<(u64, Option<u32>)> {
    let all = session.assemblies();
    all.iter().map(|a| (a.id, a.number)).collect()
}

fn origin(session: &mut Session, id: u64) -> DVec3 {
    session.wait_idle();
    let scene = session.scene();
    scene
        .items
        .iter()
        .find(|item| item.id == id)
        .unwrap()
        .frame
        .origin()
}

fn near(got: [f64; 3], want: [f64; 3]) {
    assert!(
        got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9),
        "{got:?} {want:?}"
    );
}

fn hidden(session: &Session) -> Vec<u64> {
    let all = session.elements();
    all.iter().filter(|e| !e.visible).map(|e| e.id).collect()
}

/// Three beams of 100 x 200 x 1000, the third far from the other two.
fn three(session: &mut Session) -> [u64; 3] {
    [
        beam(session, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 200.0),
        beam(
            session,
            [0.0, 500.0, 0.0],
            [1000.0, 500.0, 0.0],
            100.0,
            200.0,
        ),
        beam(
            session,
            [0.0, 5000.0, 0.0],
            [1000.0, 5000.0, 0.0],
            100.0,
            200.0,
        ),
    ]
}

#[test]
fn a_view_of_several_attributes_shows_what_fits_all_or_any_of_them() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    for (id, name, storey, material) in [
        (a, "Stud", "EG", "C24"),
        (b, "Stud", "OG", "GL24h"),
        (c, "Rail", "EG", "GL24h"),
    ] {
        let params = json!({"elements": [id], "name": name, "material": material});
        run(&mut s, "edit.attributes", params);
        run(
            &mut s,
            "storey.name",
            json!({"elements": [id], "name": storey}),
        );
    }
    // (by, text, what is hidden then)
    let cases = [
        ("all", "storey=EG; material=C24", vec![b, c]),
        ("all", " Geschoss = eg ;Name=RAIL; ", vec![a, b]),
        ("all", "storey=OG; material=C24", vec![a, b, c]),
        // An attribute that is named twice has one of the two values.
        ("all", "storey=EG; storey=OG; material=GL24h", vec![a]),
        ("any", "storey=OG; material=C24", vec![c]),
        ("any", "name=Rail", vec![a, b]),
    ];
    for (number, (by, text, _)) in cases.iter().enumerate() {
        let params = json!({"name": format!("V{number}"), "by": by, "text": text});
        run(&mut s, "view.save", params);
    }
    // Also after saving and opening, and kept with one word for each attribute.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v.frato");
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    let csv = dir.path().join("parts.csv");
    for (number, (by, text, gone)) in cases.iter().enumerate() {
        let name = format!("V{number}");
        run(&mut s, "view.restore", json!({"name": name}));
        assert_eq!(hidden(&s), *gone, "{by} {text}");
        run(
            &mut s,
            "list.export",
            json!({"path": csv, "parts": "visible"}),
        );
        let visible = std::fs::read(&csv).unwrap();
        run(&mut s, "edit.show", json!({"mode": "all"}));
        run(&mut s, "list.export", json!({"path": csv, "view": name}));
        assert_eq!(std::fs::read(&csv).unwrap(), visible, "{by} {text}");
    }
    assert_eq!(
        s.saved_views()[1].filter,
        Some(("all".into(), "storey=eg; name=RAIL".into()))
    );

    let many = "name=a;".repeat(21);
    for text in ["EG", "storey=", "colour=red", "storey=EG; C24", ";", &many] {
        let error = s.execute(
            "view.save",
            &json!({"name": "n", "by": "all", "text": text}),
        );
        assert!(
            matches!(&error, Err(CommandError::BadParameter { name, .. }) if name == "text"),
            "{text}: {error:?}"
        );
    }
}

#[test]
fn copies_mirror_images_and_deletions_follow_the_assembly_and_undo_with_it() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    let o = run(
        &mut s,
        "assembly.create",
        json!({"elements": [a, b], "name": "Rahmen"}),
    );
    assert_eq!(made(&o, "assembly"), 1);
    assert_eq!(members(&s), [(1, vec![a, b])]);

    // Two copies of the whole assembly: each gets an assembly of its own, with the name and no number.
    let o = run(
        &mut s,
        "modify.copy",
        json!({"elements": [a, b], "by": [0, 0, 3000], "count": 2}),
    );
    // The first copy of both elements, then the second.
    let e = ids(&o.value["elements"]);
    assert_eq!(e.len(), 4);
    assert_eq!(
        members(&s),
        [
            (1, vec![a, b]),
            (2, vec![e[0], e[1]]),
            (3, vec![e[2], e[3]])
        ]
    );
    assert!(s.assemblies().iter().all(|a| a.name == "Rahmen"));
    assert!(numbers(&s).iter().all(|(_, n)| n.is_none()));

    // A part of an assembly, or elements without one: no assembly comes with the copy.
    run(
        &mut s,
        "modify.copy",
        json!({"elements": [a], "by": [0, 0, 9000], "count": 1}),
    );
    run(
        &mut s,
        "modify.copy",
        json!({"elements": [c], "by": [0, 0, 9000], "count": 1}),
    );
    assert_eq!(s.assemblies().len(), 3);

    // Mirrored in place: nothing new. As a copy: the other hand is an assembly of its own.
    let plane = json!({"elements": [a, b], "point": [0, -1000, 0], "normal": [0, 1, 0]});
    let mut in_place = plane.clone();
    in_place["copy"] = json!(false);
    run(&mut s, "modify.mirror", in_place);
    assert_eq!(s.assemblies().len(), 3);
    let mut copy = plane;
    copy["copy"] = json!(true);
    let o = run(&mut s, "modify.mirror", copy);
    let images = ids(&o.value["elements"]);
    assert_eq!(s.assemblies().len(), 4);
    assert_eq!(members(&s).last().unwrap(), &(4, images));

    // Both pieces of a split part belong to it.
    let o = run(
        &mut s,
        "modify.split",
        json!({"elements": [b], "point": [400, 0, 0], "normal": [1, 0, 0]}),
    );
    let piece = o.value["pieces"][0][1].as_u64().unwrap();
    assert_eq!(members(&s)[0], (1, vec![a, b, piece]));
    run(&mut s, "edit.undo", json!({}));

    // Deleting shrinks it; the last one takes it away; undo brings both back.
    run(&mut s, "edit.delete", json!({"elements": [b]}));
    assert_eq!(members(&s)[0], (1, vec![a]));
    run(&mut s, "edit.delete", json!({"elements": [a]}));
    assert_eq!(members(&s)[0].0, 2);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(members(&s)[0], (1, vec![a]));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(members(&s)[0], (1, vec![a, b]));
    run(&mut s, "edit.redo", json!({}));
    run(&mut s, "edit.redo", json!({}));
    assert_eq!(members(&s)[0].0, 2);
}

/// Nineteen copies get the new recess as well as their eight tenons.
/// Only the bolts to timbers outside have no successors.
#[test]
fn making_twenty_frames_alike_names_only_the_missing_bolts() {
    for bolts in [0, 1, 12] {
        let (mut s, _) = Fake::session();
        let rail = beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
        let mut frame = vec![rail];
        for x in [0., 120., 240., 360., 600., 720., 840., 960.] {
            frame.push(beam(&mut s, [x, 0., 200.], [x, 0., 900.], 80., 80.));
        }
        run(
            &mut s,
            "assembly.create",
            json!({"elements": frame, "name": "Rahmen"}),
        );
        for post in &frame[1..] {
            run(&mut s, "joint.tenon", json!({"guest":post, "host":rail}));
        }
        let copy = json!({"elements": frame, "by":[0,3000,0], "count":19});
        run(&mut s, "modify.copy", copy);
        let mut lost = Vec::new();
        for n in 1..=bolts {
            let y = f64::from(n * 3000);
            beam(&mut s, [300., y + 80., 50.], [500., y + 80., 50.], 40., 60.);
            let bolt = json!({"start":[400,y,80], "end":[400,y+120.,80], "diameter":12});
            lost.push(made(&run(&mut s, "fastener.create", bolt), "joint"));
        }
        recess(
            &mut s,
            rail,
            json!({"side":"bottom","at":500,"length":60,"depth":12}),
        );
        assert_eq!(s.joints().len(), 161 + lost.len());
        for expected in [lost.as_slice(), &[]] {
            let out = run(&mut s, "assembly.alike", json!({"from":rail}));
            assert_eq!(s.joints().len(), 180);
            let alarms: Vec<_> = out
                .notes
                .iter()
                .filter(|n| n.en.starts_with("Work by hand"))
                .collect();
            assert_eq!(
                alarms.len(),
                usize::from(!expected.is_empty()),
                "{alarms:?}"
            );
            if let Some(alarm) = alarms.first() {
                assert_eq!(
                    alarm.en.matches(" (").count(),
                    expected.len().min(10),
                    "{alarm:?}"
                );
                for (i, id) in expected.iter().enumerate() {
                    let mark = format!("#{id} (");
                    assert_eq!(alarm.en.contains(&mark), i < 10, "{alarm:?}");
                    if expected.len() > 10 {
                        assert_eq!(
                            out.details.iter().filter(|n| n.en.contains(&mark)).count(),
                            1
                        );
                    }
                }
                if expected.len() > 10 {
                    assert!(alarm.en.ends_with("and 2 more."));
                    assert!(alarm.de.ends_with("und 2 weitere."));
                }
            }
        }
    }
}

/// A frame is there three times, once turned, each with its own group. The first one gets another post and a bolt.
#[test]
fn assemblies_become_like_the_one_that_was_changed() {
    let (mut s, _) = Fake::session();
    let rail = beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let post = beam(&mut s, [0.0, 0.0, 200.0], [0.0, 0.0, 900.0], 80.0, 80.0);
    let named = |id: u64, name: &str| json!({"elements": [id], "name": name, "group": "B1"});
    run(&mut s, "edit.attributes", named(rail, "Riegel"));
    run(&mut s, "edit.attributes", named(post, "Stiel"));
    let own = json!({"elements": [rail, post], "name": "Rahmen"});
    run(&mut s, "assembly.create", own);
    let copy = json!({"elements": [rail, post], "by": [0, 3000, 0], "count": 2});
    let copies = ids(&run(&mut s, "modify.copy", copy).value["elements"]);
    for (rail, post, group) in [(copies[0], copies[1], "B2"), (copies[2], copies[3], "B3")] {
        let group = json!({"elements": [rail, post], "group": group});
        run(&mut s, "edit.attributes", group);
    }
    // The third one goes along Y from (0, 6000, 0).
    let turn =
        json!({"elements": copies[2..], "about": "z", "centre": [0, 6000, 0], "angle": FRAC_PI_2});
    run(&mut s, "modify.rotate", turn);
    run(&mut s, "assembly.edit", json!({"assembly": 2, "number": 7}));

    let more = beam(&mut s, [600.0, 0.0, 200.0], [600.0, 0.0, 900.0], 80.0, 80.0);
    run(&mut s, "edit.attributes", named(more, "Stiel"));
    run(
        &mut s,
        "assembly.add",
        json!({"assembly": 1, "elements": [more]}),
    );
    // One of the others is bolted to a timber outside, which the first one is not.
    beam(
        &mut s,
        [300.0, 3080.0, 50.0],
        [500.0, 3080.0, 50.0],
        40.0,
        60.0,
    );
    let bolt = json!({"start": [400, 3000, 80], "end": [400, 3120, 80], "diameter": 12});
    run(&mut s, "fastener.create", bolt);

    let before = (members(&s), s.joints());
    let outcome = run(&mut s, "assembly.alike", json!({"from": rail}));
    assert_eq!(outcome.value["assemblies"], json!([2, 3]));
    let new = ids(&outcome.value["elements"]);
    let expected = [
        (1, vec![rail, post, more]),
        (2, new[..3].to_vec()),
        (3, new[3..].to_vec()),
    ];
    assert_eq!(members(&s), expected);
    assert_eq!(numbers(&s)[1], (2, Some(7)), "what is its own stays");
    let views = s.elements();
    let group = |id: u64| views.iter().find(|e| e.id == id).unwrap().group.clone();
    assert_eq!([group(new[2]), group(new[5])], ["B2", "B3"]);
    near(origin(&mut s, new[2]).into(), [600.0, 3000.0, 200.0]);
    near(origin(&mut s, new[5]).into(), [0.0, 6600.0, 200.0]);
    assert_eq!(s.elements().len(), 10, "the old ones are gone");
    let lost = &outcome.notes.last().unwrap().de;
    assert!(lost.starts_with("1 Verbindung"), "{lost}");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((members(&s), s.joints()), before);

    // The post is there twice now, and in another assembly it is at the other end of the rail.
    let [from, to] = [0.0, 1000.0].map(|x| [x, 12_000.0, 0.0]);
    let other = beam(&mut s, from, to, 80.0, 200.0);
    let [from, to] = [200.0, 900.0].map(|z| [900.0, 12_000.0, z]);
    let end = beam(&mut s, from, to, 80.0, 80.0);
    run(&mut s, "assembly.create", json!({"elements": [other, end]}));
    let loose = beam(
        &mut s,
        [0.0, 9000.0, 0.0],
        [1000.0, 9000.0, 0.0],
        80.0,
        200.0,
    );
    let state = fingerprint(&s);
    for hostile in [
        json!({"from": post}),
        json!({"from": rail, "to": [other]}),
        json!({"from": rail, "to": [post]}),
        json!({"from": rail, "to": [copies[0], copies[1]]}),
        json!({"from": rail, "to": [loose]}),
        json!({"from": loose}),
    ] {
        run_err(&mut s, "assembly.alike", hostile.clone());
        assert_eq!(state, fingerprint(&s), "{hostile}");
    }
}

#[test]
fn nested_assemblies_are_selected_level_by_level_and_refuse_what_cannot_be_right() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    run(&mut s, "assembly.create", json!({"elements": [a, b]}));
    run(&mut s, "assembly.create", json!({"elements": [c]}));
    // A whole assembly among the elements becomes a part of the new one.
    run(&mut s, "assembly.create", json!({"elements": [a, b, c]}));
    let all = s.assemblies();
    assert_eq!(all[2].children, [1, 2]);
    assert_eq!(all[0].parent, Some(3));
    // One member selects its assembly; the next call, the one above it.
    run(
        &mut s,
        "edit.select",
        json!({"elements": [a], "mode": "replace"}),
    );
    run(&mut s, "assembly.select", json!({}));
    assert_eq!(s.selection(), [a, b]);
    run(&mut s, "assembly.select", json!({}));
    assert_eq!(s.selection(), [a, b, c]);
    // Dissolving the outer one gives the others back as they were.
    run(&mut s, "assembly.dissolve", json!({"assembly": 3}));
    assert_eq!(members(&s), [(1, vec![a, b]), (2, vec![c])]);

    // Table: command, parameters, the key of the bad parameter or none for a refusal.
    let before = (fingerprint(&s), members(&s));
    let cases: [(&str, Value, Option<&str>); 6] = [
        ("assembly.create", json!({"elements": [a]}), None),
        (
            "assembly.add",
            json!({"assembly": 2, "elements": [a]}),
            None,
        ),
        (
            "assembly.add",
            json!({"assembly": 9, "elements": [c]}),
            None,
        ),
        ("assembly.edit", json!({"assembly": 1}), Some("name")),
        (
            "assembly.remove",
            json!({"elements": [999]}),
            Some("elements"),
        ),
        ("assembly.dissolve", json!({"assembly": 7}), None),
    ];
    for (id, params, key) in cases {
        match (s.execute(id, &params), key) {
            (Err(CommandError::Refused(_)), None) => {}
            (Err(CommandError::BadParameter { name, .. }), Some(key)) => assert_eq!(name, key),
            (other, _) => panic!("{id} {params}: {other:?}"),
        }
        assert_eq!(before, (fingerprint(&s), members(&s)), "{id} {params}");
    }
}

#[test]
fn many_assemblies_come_in_one_go_by_a_text_or_by_what_touches() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    for (id, group, subgroup) in [
        (a, "Bund 1", "links"),
        (b, "bund 1 ", ""),
        (c, "Bund 2", ""),
    ] {
        let params = json!({"elements": [id], "group": group, "subgroup": subgroup});
        run(&mut s, "edit.attributes", params);
    }
    // A brace at 45 degrees and one beside it, 40 apart square to them: around both in the world the boxes overlap.
    // The third stands on the foot of the first.
    let rise = 40.0 * 2f64.sqrt() + 100.0 * 2f64.sqrt();
    let slope = |s: &mut Session, z: f64| {
        beam(
            s,
            [9000.0, 0.0, z],
            [10_000.0, 0.0, z + 1000.0],
            100.0,
            100.0,
        )
    };
    let (low, high) = (slope(&mut s, 0.0), slope(&mut s, rise));
    let post = beam(
        &mut s,
        [8800.0, 0.0, -500.0],
        [10_500.0, 0.0, -500.0],
        100.0,
        500.0,
    );
    // Two with 60 of air between them, and a bolt through both.
    let first = beam(
        &mut s,
        [0.0, 9000.0, 0.0],
        [1000.0, 9000.0, 0.0],
        60.0,
        200.0,
    );
    let second = beam(
        &mut s,
        [0.0, 9120.0, 0.0],
        [1000.0, 9120.0, 0.0],
        60.0,
        200.0,
    );
    let bolt = json!({"start": [500, 8900, 100], "end": [500, 9300, 100], "diameter": 12});
    run(&mut s, "fastener.create", bolt);
    let all = [a, b, c, low, high, post, first, second];
    let call = |by: &str| json!({"elements": all, "by": by});
    let names = |s: &Session| -> Vec<(String, Vec<u64>)> {
        let all = s.assemblies();
        all.iter()
            .map(|own| (own.name.clone(), own.elements.clone()))
            .collect()
    };
    let named = |name: &str, ids: &[u64]| (name.to_owned(), ids.to_vec());

    let outcome = run(&mut s, "assembly.create_by", call("group"));
    assert_eq!(outcome.value, json!({"assemblies": [1, 2], "left_out": 5}));
    assert_eq!(names(&s), [named("Bund 1", &[a, b]), named("Bund 2", &[c])]);
    // Again: they are there already, and that is no step.
    let outcome = run(&mut s, "assembly.create_by", call("group"));
    assert_eq!(outcome.value, json!({"assemblies": [], "left_out": 5}));
    // The only one with a subgroup is half of an assembly, so nothing is made.
    run_err(&mut s, "assembly.create_by", call("subgroup"));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(names(&s), []);
    run(&mut s, "assembly.create_by", call("subgroup"));
    assert_eq!(names(&s), [named("Bund 1 / links", &[a])]);
    run(&mut s, "edit.undo", json!({}));

    let mut contact = call("contact");
    contact["name"] = json!("Paar");
    let outcome = run(&mut s, "assembly.create_by", contact);
    assert_eq!(outcome.value["left_out"], 4);
    assert_eq!(
        names(&s),
        [
            named("Paar 1", &[low, post]),
            named("Paar 2", &[first, second])
        ]
    );
    // Nobody has a storey.
    run_err(&mut s, "assembly.create_by", call("storey"));
}

#[test]
fn nesting_stops_at_four_levels() {
    let (mut s, _) = Fake::session();
    let e: Vec<u64> = (0..5)
        .map(|i| {
            beam(
                &mut s,
                [0.0, 500.0 * f64::from(i), 0.0],
                [1000.0, 500.0 * f64::from(i), 0.0],
                100.0,
                200.0,
            )
        })
        .collect();
    // Each one holds the one before it and a beam more.
    for n in 1..=4 {
        run(&mut s, "assembly.create", json!({"elements": &e[..n]}));
    }
    assert!(matches!(
        run_err(&mut s, "assembly.create", json!({"elements": e})),
        CommandError::Refused(_)
    ));
    assert_eq!(s.assemblies().len(), 4);
}

#[test]
fn equal_assemblies_get_one_number_and_nearly_equal_ones_do_not() {
    let (mut s, _) = Fake::session();
    let p1 = beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 200.0);
    let p2 = beam(
        &mut s,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        100.0,
        200.0,
    );
    run(&mut s, "assembly.create", json!({"elements": [p1, p2]}));
    // The same parts 3000, 6000, 9000 and 12000 above.
    let mut second = Vec::new();
    for dz in [3000, 6000, 9000, 12000] {
        let o = run(
            &mut s,
            "modify.copy",
            json!({"elements": [p1, p2], "by": [0, 0, dz], "count": 1}),
        );
        second.push(ids(&o.value["elements"])[1]);
    }
    // Assembly 3: one beam 5 mm off. 4: one beam 10 mm longer. 5: one 0.001 mm off, which is
    // below the hundredth of a millimetre that counts.
    run(
        &mut s,
        "modify.move",
        json!({"elements": [second[1]], "by": [0, 5, 0]}),
    );
    run(
        &mut s,
        "modify.length",
        json!({"elements": [second[2]], "end": "end", "by": 10}),
    );
    run(
        &mut s,
        "modify.move",
        json!({"elements": [second[3]], "by": [0, 0.001, 0]}),
    );
    // Assembly 2 stands somewhere else altogether.
    let moved = [second[0] - 1, second[0]];
    run(
        &mut s,
        "modify.move",
        json!({"elements": moved, "by": [777, 0, 0]}),
    );
    // It is also turned upon the plan, and laid over by a third of a right angle.
    for (axis, angle) in [([0, 0, 1], FRAC_PI_2), ([1, 0, 0], PI / 6.0)] {
        let turn = json!({"elements": moved, "centre": [0, 0, 0], "axis": axis, "angle": angle});
        run(&mut s, "modify.rotate", turn);
    }

    // Groups by first appearance: {1, 2, 5} = 1, {3} = 2, {4} = 3.
    let expected = [(1, 1), (2, 1), (3, 2), (4, 3), (5, 1)].map(|(id, n)| (id, Some(n)));
    run(&mut s, "assembly.number", json!({}));
    assert_eq!(numbers(&s), expected);
    // Numbers that are still right stay; a number that two kinds claim goes to the first.
    run(&mut s, "assembly.number", json!({}));
    assert_eq!(numbers(&s), expected);
    run(&mut s, "assembly.edit", json!({"assembly": 4, "number": 2}));
    run(&mut s, "assembly.number", json!({}));
    assert_eq!(numbers(&s), expected);
    // From another start, nothing below it stays. What was known by another number is told, each change once.
    let done = run(&mut s, "assembly.number", json!({"start": 10}));
    let told =
        "Baugruppen haben jetzt andere Nummern: 10 (vorher 1), 11 (vorher 2), 12 (vorher 3).";
    assert_eq!(done.notes.len(), 1);
    assert_eq!(done.notes[0].de, told);
    let tens = [(1, 10), (2, 10), (3, 11), (4, 12), (5, 10)].map(|(id, n)| (id, Some(n)));
    assert_eq!(numbers(&s), tens);
}

/// Three timbers of 1000, 800 and 600, the second beside the first and the third above it. In a mirror the second is on
/// the other side, and no turn brings it back.
#[test]
fn a_mirror_image_has_a_number_of_its_own() {
    let (mut s, _) = Fake::session();
    let all = [(1000.0, 0.0, 0.0), (800.0, 500.0, 0.0), (600.0, 0.0, 500.0)];
    let all = all.map(|(long, y, z)| beam(&mut s, [0.0, y, z], [long, y, z], 100.0, 200.0));
    run(&mut s, "assembly.create", json!({"elements": all}));
    let mirror =
        json!({"elements": all, "point": [0, -1000, 0], "normal": [0, 1, 0], "copy": true});
    run(&mut s, "modify.mirror", mirror);
    run(&mut s, "assembly.number", json!({}));
    assert_eq!(numbers(&s), [(1, Some(1)), (2, Some(2))]);
}

/// A sill of 2000 with a post of 1000 at 500 from its start, which has a bore across it 300 above its foot and a slanting
/// head that falls towards the short side. The solids count, not the way in which they were drawn: from the other end the
/// post has its bore 700 from its start. What lies or is cut otherwise is another assembly, also if its parts are the same.
#[test]
fn assemblies_are_equal_whichever_end_their_timbers_were_drawn_from() {
    let build = |s: &mut Session, at: f64, drawn: &Value| {
        let is = |name: &str| drawn.get(name).is_some();
        let by = |name: &str, usual: f64| drawn.get(name).map_or(usual, |v| v.as_f64().unwrap());
        let line = |s: &mut Session, [from, to]: [[f64; 3]; 2], is_back: bool| {
            let (from, to) = if is_back { (to, from) } else { (from, to) };
            beam(s, from, to, 100.0, 200.0)
        };
        // A timber lies on the left of the line it is drawn on: 50 beside it is its middle.
        let beside = |is_back: bool| if is_back { 50.0 } else { -50.0 };
        let y = at + beside(is("sill_back"));
        let sill = line(s, [[0.0, y, 0.0], [2000.0, y, 0.0]], is("sill_back"));
        let x = by("post", 500.0);
        let [side, front] = [x + beside(is("post_back")), at - 100.0];
        let post = line(
            s,
            [[side, front, 200.0], [side, front, 1200.0]],
            is("post_back"),
        );
        let bore = json!({"start": [x, at - 200.0, by("bore", 500.0)], "direction": [0, 1, 0], "kind": "bore",
            "diameter": 20, "only_selected": true});
        run(s, "edit.select", json!({"elements": [post]}));
        run(s, "fastener.create", bore);
        // Off the head, 1 on 2.
        let cut = json!({"elements": [post], "point": [x, at, 1100.0], "normal": [by("head", -1.0), 0, 2],
            "keep": [x, at, 200.0]});
        run(s, "joint.plane_cut", cut);
        run(s, "assembly.create", json!({"elements": [sill, post]}));
    };
    for (drawn, is_same) in [
        (json!({"post_back": 1}), true),
        (json!({"sill_back": 1}), true),
        (json!({"post_back": 1, "sill_back": 1}), true),
        // The same parts, but the post stands 5 beside its place.
        (json!({"post_back": 1, "post": 505}), false),
        (json!({"post_back": 1, "bore": 502}), false),
        // It falls towards the long side: the same workpiece, turned by 180 degrees on the sill.
        (json!({"head": 1}), false),
        (json!({"post_back": 1, "head": 1}), false),
    ] {
        let (mut s, _) = Fake::session();
        build(&mut s, 0.0, &json!({}));
        build(&mut s, 3000.0, &drawn);
        run(&mut s, "assembly.number", json!({}));
        let own = numbers(&s);
        assert_eq!(own[0].1 == own[1].1, is_same, "{drawn}: {own:?}");

        // The check has the same rule.
        for (number, is_right) in [(1, is_same), (2, !is_same)] {
            run(
                &mut s,
                "assembly.edit",
                json!({"assembly": 2, "number": number}),
            );
            let answer = run(&mut s, "list.check", json!({"purpose": "assembly"})).value;
            assert_eq!(answer["ok"], json!(is_right), "{drawn} {number}: {answer}");
        }
        // Mirrored it goes back onto itself, as each of its timbers is as wide on both sides of the middle.
        let first = members(&s)[0].1.clone();
        let mirror =
            json!({"elements": first, "point": [0, 0, 5000], "normal": [0, 0, 1], "copy": true});
        run(&mut s, "modify.mirror", mirror);
        run(&mut s, "assembly.number", json!({}));
        let own = numbers(&s);
        assert_eq!(own[0].1, own[2].1, "{drawn}: {own:?}");
    }
}

/// A square panel of 1000 lies on a sill. Half a turn leaves its main direction as it is, a quarter lays it across. The
/// same with a bore 100 from two edges, which lies at the same place of the sill however the panel was drawn.
#[test]
fn a_square_panel_turned_by_a_quarter_makes_another_assembly() {
    for (axis, angle, is_same) in [
        ([0, 0, 1], PI, true),
        ([1, 0, 0], PI, true),
        ([0, 0, 1], FRAC_PI_2, false),
        ([0, 0, 1], -FRAC_PI_2, false),
        // Turned over about the line from corner to corner.
        ([1, 1, 0], PI, false),
    ] {
        for is_bored in [false, true] {
            let (mut s, _) = Fake::session();
            for (at, turn) in [(0.0, 0.0), (3000.0, angle)] {
                let sill = beam(&mut s, [0.0, at, 0.0], [2000.0, at, 0.0], 100.0, 200.0);
                let panel =
                    json!({"origin": [0, at, 200], "length": 1000, "width": 1000, "thickness": 22});
                let panel = made(&run(&mut s, "panel.create", panel), "element");
                let turn = json!({"elements": [panel], "centre": [500, at + 500.0, 211], "axis": axis, "angle": turn});
                run(&mut s, "modify.rotate", turn);
                if is_bored {
                    run(&mut s, "edit.select", json!({"elements": [panel]}));
                    let bore = json!({"start": [100, at + 100.0, 300], "direction": [0, 0, -1], "kind": "bore",
                        "diameter": 20, "only_selected": true});
                    run(&mut s, "fastener.create", bore);
                }
                run(
                    &mut s,
                    "assembly.create",
                    json!({"elements": [sill, panel]}),
                );
            }
            run(&mut s, "assembly.number", json!({}));
            let own = numbers(&s);
            assert_eq!(
                own[0].1 == own[1].1,
                is_same,
                "{axis:?} {angle} {is_bored}: {own:?}"
            );
        }
    }
}

/// Five trusses with birdsmouths, a ridge, a tenon and a bore, one of them turned by 23 degrees one moved by odd
/// measures: the same workpieces in the same places. Then the tenon of the first is 5 mm longer, with all timbers where
/// they were. All timbers have their middle in one plane, so in a mirror it is the same truss, seen from behind.
#[test]
fn trusses_with_joints_are_equal_wherever_and_however_they_stand() {
    let (mut s, _) = Fake::session();
    let truss = build_truss(&mut s);
    let parts = [truss.tie, truss.left, truss.right, truss.post];
    run(&mut s, "assembly.create", json!({"elements": parts}));
    let mut copies = Vec::new();
    for y in [2000, 4000, 6000, 8000, 10_000] {
        let copy = json!({"elements": parts, "by": [0, y, 0], "count": 1});
        let copy = run(&mut s, "modify.copy", copy);
        copies.push(ids(&copy.value["elements"]));
    }
    let angle = 23_f64.to_radians();
    let turn =
        json!({"elements": copies[0], "centre": [700, 0, 0], "axis": [0, 0, 1], "angle": angle});
    run(&mut s, "modify.rotate", turn);
    let away = json!({"elements": copies[1], "by": [1234.5, 777.7, 0.3]});
    run(&mut s, "modify.move", away);
    run(&mut s, "assembly.number", json!({}));
    let numbered =
        |s: &Session| -> Vec<u32> { numbers(s).into_iter().map(|own| own.1.unwrap()).collect() };
    assert_eq!(numbered(&s), [1; 6]);

    let longer = json!({"joint": truss.joints[3], "params": {"length": 65.0}});
    run(&mut s, "joint.edit", longer);
    let mirror =
        json!({"elements": parts, "point": [9000, 0, 0], "normal": [1, 0, 0], "copy": true});
    run(&mut s, "modify.mirror", mirror);
    run(&mut s, "assembly.number", json!({}));
    // The mirror image is the same thing as the first. That has no number yet, so 1 stays with the five that all have it.
    assert_eq!(numbered(&s), [2, 1, 1, 1, 1, 1, 2]);
    let check = json!({"purpose": "assembly"});
    assert_eq!(
        run(&mut s, "list.check", check.clone()).value["ok"],
        json!(true)
    );

    // What numbers a drawing has stay, and the check says so if equal ones have different ones.
    run(&mut s, "assembly.edit", json!({"assembly": 2, "number": 7}));
    let answer = run(&mut s, "list.check", check).value;
    let groups = answer["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1, "{answer}");
    assert_eq!(groups[0]["kind"], "equal_numbers_differ");
    assert_eq!(groups[0]["numbers"], json!(["1", "7"]));
}

/// Trusses: two alike and a longer one. Beside them two walls, one of them made like the first truss.
#[test]
fn each_text_before_the_numbers_has_a_row_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let all = [
        ("Truss1", 1000.0),
        ("Truss2", 1000.0),
        ("Truss3", 2000.0),
        ("Wall1", 1000.0),
        ("Wall2", 3000.0),
    ];
    for (at, (name, length)) in all.into_iter().enumerate() {
        let y = 1000.0 * at as f64;
        let own = beam(&mut s, [0.0, y, 0.0], [length, y, 0.0], 100.0, 200.0);
        run(
            &mut s,
            "assembly.create",
            json!({"elements": [own], "name": name}),
        );
    }
    let labels = |s: &Session| -> Vec<String> {
        let all = s.assemblies();
        all.iter().map(|own| own.label()).collect()
    };
    let trusses = json!({"name": "truss*", "prefix": "B", "start": 101});
    run(&mut s, "assembly.number", trusses);
    assert_eq!(labels(&s), ["B101", "B101", "B102", "", ""]);
    // The others count from 1, and the trusses keep what they have.
    run(&mut s, "assembly.number", json!({"name": "Wall*"}));
    assert_eq!(labels(&s), ["B101", "B101", "B102", "1", "2"]);
    // What is left out keeps its number, and nobody else gets it. A number that is still right stays.
    run(
        &mut s,
        "assembly.edit",
        json!({"assembly": 3, "number": 1, "prefix": ""}),
    );
    run(
        &mut s,
        "assembly.number",
        json!({"name": "Wall*", "start": 1}),
    );
    assert_eq!(labels(&s), ["B101", "B101", "1", "3", "2"]);
    run(
        &mut s,
        "assembly.edit",
        json!({"assembly": 3, "prefix": " T-"}),
    );
    assert_eq!(labels(&s)[2], "T-1");
    // All of them at once: each stays in its row.
    run(&mut s, "assembly.number", json!({}));
    assert_eq!(labels(&s), ["B101", "B101", "T-1", "3", "2"]);

    // It is in the list, in the filter of a view and in the file, and goes along with a copy.
    s.wait_idle();
    let table = s.assembly_list().unwrap();
    let first: Vec<&Cell> = table.rows.iter().map(|row| &row[0]).collect();
    assert_eq!(first[0], &Cell::Text("B101".into()));
    assert_eq!(first[3], &Cell::Integer(3));
    let view = json!({"name": "V", "by": "assembly", "text": "b101"});
    run(&mut s, "view.save", view);
    run(&mut s, "view.restore", json!({"name": "V"}));
    let hidden = |s: &Session| {
        let all = s.elements();
        all.iter().filter(|own| !own.visible).count()
    };
    assert_eq!(hidden(&s), 3);
    let path = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": path}));
    assert_eq!(labels(&again), labels(&s));
    let own = again.assemblies()[0].elements.clone();
    let copy = json!({"elements": own, "by": [0, 0, 3000], "count": 1});
    run(&mut again, "modify.copy", copy);
    let copy = again.assemblies().pop().unwrap();
    assert_eq!((copy.prefix.as_str(), copy.number), ("B", None));

    let state = fingerprint(&s);
    for bad in ["B1", "12345678901"] {
        let wrong = json!({"prefix": bad});
        run_err(&mut s, "assembly.number", wrong);
    }
    run_err(&mut s, "assembly.number", json!({"name": "Roof"}));
    assert_eq!(state, fingerprint(&s));
}

#[test]
fn joined_parts_move_copy_and_are_selected_together_until_the_switch_is_off() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    assert!(s.join_mode());
    let at = |s: &mut Session| [a, b, c].map(|id| origin(s, id).z);
    let start = at(&mut s);
    run(&mut s, "edit.join", json!({"elements": [a, b]}));
    // Moving one moves the other, selecting one selects the other.
    run(
        &mut s,
        "modify.move",
        json!({"elements": [a], "by": [0, 0, 100]}),
    );
    near(at(&mut s), [start[0] + 100.0, start[1] + 100.0, start[2]]);
    run(
        &mut s,
        "edit.select",
        json!({"elements": [b], "mode": "replace"}),
    );
    assert_eq!(s.selection(), [a, b]);
    // Copied together, the copy is joined again.
    let o = run(
        &mut s,
        "modify.copy",
        json!({"elements": [a], "by": [0, 0, 3000], "count": 1}),
    );
    assert_eq!(ids(&o.value["elements"]).len(), 2);
    assert_eq!(s.assemblies().iter().filter(|x| x.joined).count(), 2);
    // With the switch off, one member is one element.
    let o = run(&mut s, "edit.join_mode", json!({"on": false}));
    assert_eq!(o.value, json!({"on": false}));
    assert!(!s.join_mode());
    run(
        &mut s,
        "modify.move",
        json!({"elements": [a], "by": [0, 0, 50]}),
    );
    near(at(&mut s), [start[0] + 150.0, start[1] + 100.0, start[2]]);
    run(
        &mut s,
        "edit.select",
        json!({"elements": [b], "mode": "replace"}),
    );
    assert_eq!(s.selection(), [b]);
    run(&mut s, "edit.join_mode", json!({"on": true}));
    // A joined group without a name is gone when separated; one with a name stays an assembly.
    run(&mut s, "edit.separate", json!({"elements": [a]}));
    assert_eq!(s.assemblies().len(), 1);
    run(
        &mut s,
        "assembly.create",
        json!({"elements": [a, b], "name": "X", "joined": true}),
    );
    run(&mut s, "edit.separate", json!({"elements": [a]}));
    let kept = s.assemblies();
    assert_eq!(
        (kept.len(), kept[0].name.as_str(), kept[0].joined),
        (2, "X", false)
    );
    run(
        &mut s,
        "modify.move",
        json!({"elements": [a], "by": [0, 0, 1]}),
    );
    near(at(&mut s), [start[0] + 151.0, start[1] + 100.0, start[2]]);
    // Joining what is not joined is refused.
    assert!(matches!(
        run_err(&mut s, "edit.separate", json!({"elements": [c]})),
        CommandError::Refused(_)
    ));
}

#[test]
fn a_visible_list_follows_guests_back_and_forward() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    for (name, elements) in [("A", vec![a]), ("B", vec![b, c])] {
        run(
            &mut s,
            "edit.show",
            json!({"mode": "isolate", "elements": elements}),
        );
        run(&mut s, "view.save", json!({"name": name}));
    }
    run(&mut s, "edit.show", json!({"mode": "all"}));
    run(&mut s, "edit.select", json!({"elements": [b]}));
    // B brings its own b into the bill, not just the previously hidden c.
    for (command, params, wanted) in [
        (
            "view.restore",
            json!({"name": "A", "keep": "chosen"}),
            vec![a],
        ),
        (
            "view.restore",
            json!({"name": "B", "mode": "add"}),
            vec![a, b, c],
        ),
        ("edit.show", json!({"mode": "back"}), vec![a]),
        ("edit.show", json!({"mode": "forward"}), vec![a, b, c]),
    ] {
        run(&mut s, command, params);
        let filter = PartFilter {
            among: Among::Visible,
            ..PartFilter::default()
        };
        let rows = s.list_of("production", filter).unwrap().rows;
        let mut parts: Vec<_> = rows.into_iter().flat_map(|row| row.elements).collect();
        parts.sort_unstable();
        assert_eq!(parts, wanted);
    }
}

#[test]
fn chosen_parts_stay_visible_in_another_view_only_if_that_is_said() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    let only = |s: &mut Session, part: u64, name: &str| {
        run(
            s,
            "edit.show",
            json!({"elements": [part], "mode": "isolate"}),
        );
        run(s, "view.save", json!({"name": name}));
    };
    only(&mut s, b, "B");
    only(&mut s, a, "A");
    run(&mut s, "edit.select", json!({"elements": [a, c]}));
    // `a` is chosen and visible, `c` is chosen and hidden: only what one sees can stay.
    let o = run(
        &mut s,
        "view.restore",
        json!({"name": "B", "keep": "chosen"}),
    );
    assert_eq!(hidden(&s), [c]);
    assert_eq!(o.notes[0].de, "1 gewähltes Teil bleibt eingeblendet.");
    let still = s.elements().into_iter().filter(|own| own.selected);
    assert_eq!(still.map(|own| own.id).collect::<Vec<_>>(), [a, c]);
    // The view itself, its lists and those of what is visible do not know about that, whatever is chosen later; nor does
    // the file.
    run(&mut s, "edit.select", json!({"mode": "none"}));
    let listed = |s: &Session, view: Option<&str>, among: Among| {
        let filter = PartFilter {
            view,
            among,
            ..PartFilter::default()
        };
        let rows = s.list_of("production", filter).unwrap().rows.into_iter();
        rows.flat_map(|row| row.elements).collect::<Vec<_>>()
    };
    assert_eq!(listed(&s, Some("B"), Among::All), [b]);
    assert_eq!(listed(&s, None, Among::Visible), [b]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kept.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut opened, _) = Fake::session();
    run(&mut opened, "file.open", json!({"path": path}));
    assert_eq!(hidden(&opened), [a, c]);
    assert_eq!(hidden(&s), [c]);

    // Nothing moves on screen, but the list must refresh each time a becomes a guest or belongs again.
    run(&mut s, "edit.select", json!({"elements": [a]}));
    let kept = json!({"name": "B", "keep": "chosen"});
    for (command, params, changes) in [
        ("edit.show", json!({"mode": "show"}), true),
        ("view.restore", kept.clone(), true),
        ("view.restore", kept, false),
        ("edit.show", json!({"mode": "back"}), true),
        ("edit.show", json!({"mode": "forward"}), true),
    ] {
        let before = s.document();
        let outcome = run(&mut s, command, params);
        let after = s.document();
        let expected = changes.then_some(ObjectRef::Element(a));
        assert_eq!(outcome.changed, expected.as_slice(), "{command}");
        assert_eq!(after.revision, before.revision + u64::from(changes));
        assert_eq!(after.content != before.content, changes);
        assert_eq!((after.undo, after.state), (before.undo, before.state));
        assert!(!after.modified);
    }

    // Kept under its name now, the view has a part more, and that is said.
    let o = run(&mut s, "view.save", json!({"name": "b"}));
    let told = "B zeigt jetzt auch ein Teil, das nicht dazugehörte.";
    assert_eq!(o.notes[0].de, told);
    let mut both = listed(&s, None, Among::Visible);
    both.sort_unstable();
    assert_eq!(both, [a, b]);
    // The other way round as well: `b` falls out.
    run(&mut s, "edit.show", json!({"elements": [b]}));
    let o = run(&mut s, "view.save", json!({"name": "B"}));
    let told = "b zeigt ein Teil nicht mehr, das dazugehörte.";
    assert_eq!(o.notes[0].de, told);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    let o = run(&mut s, "view.restore", json!({"name": "B"}));
    assert_eq!((hidden(&s), o.notes.len()), (vec![a, c], 0));

    // Another name, in the same place; not that of another view.
    run(&mut s, "view.rename", json!({"name": "b", "to": " Mitte "}));
    let names = |s: &Session| {
        let views = s.saved_views().into_iter();
        views.map(|view| view.name).collect::<Vec<_>>()
    };
    assert_eq!(names(&s), ["Mitte", "A"]);
    let reason = run_err(&mut s, "view.rename", json!({"name": "Mitte", "to": "a"}));
    assert!(matches!(reason, CommandError::Refused(_)), "{reason:?}");
    assert_eq!(names(&s), ["Mitte", "A"]);
}

#[test]
fn saved_views_keep_what_is_hidden_or_a_filter_and_the_windows_own_value() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [a, b], "name": "Stud"}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [c], "name": "Rail", "material": "C24"}),
    );
    run(
        &mut s,
        "assembly.create",
        json!({"elements": [b, c], "name": "Wall"}),
    );
    let scene = json!({"camera": {"eye": [1, 2, 3]}, "mode": "shaded"});
    run(
        &mut s,
        "edit.show",
        json!({"elements": [a], "mode": "hide"}),
    );
    run(
        &mut s,
        "view.save",
        json!({"name": "Without a", "scene": scene}),
    );
    run(
        &mut s,
        "view.save",
        json!({"name": "Studs", "by": "name", "text": " stud "}),
    );
    run(
        &mut s,
        "view.save",
        json!({"name": "C24", "by": "material", "text": "c24"}),
    );
    run(
        &mut s,
        "view.save",
        json!({"name": "Wall", "by": "assembly", "text": "wall"}),
    );
    assert_eq!(s.saved_views().len(), 4);
    run(&mut s, "edit.show", json!({"mode": "all"}));
    let before = s.document();

    // Restoring changes what is hidden, gives the window's value back and is no step of undo.
    let o = run(&mut s, "view.restore", json!({"name": "without A"}));
    assert_eq!((&o.value["scene"], hidden(&s)), (&scene, vec![a]));
    for (name, gone) in [("Studs", vec![c]), ("C24", vec![a, b]), ("Wall", vec![a])] {
        let o = run(&mut s, "view.restore", json!({"name": name}));
        assert_eq!(o.value["scene"], Value::Null, "{name}");
        assert_eq!(hidden(&s), gone, "{name}");
    }
    let after = s.document();
    assert_eq!((before.undo, before.modified), (after.undo, after.modified));

    // Added to what is visible, with the camera left alone; or the camera and nothing else.
    run(&mut s, "view.restore", json!({"name": "Studs"}));
    let o = run(
        &mut s,
        "view.restore",
        json!({"name": "C24", "mode": "add"}),
    );
    assert_eq!((&o.value["scene"], hidden(&s)), (&Value::Null, vec![]));
    run(&mut s, "view.restore", json!({"name": "C24"}));
    let o = run(
        &mut s,
        "view.restore",
        json!({"name": "without a", "mode": "camera"}),
    );
    // The window takes less of the scene then.
    assert_eq!(o.value["mode"], "camera");
    assert_eq!((&o.value["scene"], hidden(&s)), (&scene, vec![a, b]));
    let camera = json!({"name": "C24", "mode": "camera"});
    let reason = run_err(&mut s, "view.restore", camera);
    assert!(matches!(reason, CommandError::Refused(_)), "{reason:?}");

    // A view of the same name is replaced; deleting and saving go away with undo.
    run(
        &mut s,
        "view.save",
        json!({"name": "wall", "by": "name", "text": "Rail"}),
    );
    assert_eq!(s.saved_views().len(), 4);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(
        s.saved_views()[3].filter,
        Some(("assembly".into(), "wall".into()))
    );
    run(&mut s, "view.delete", json!({"name": "Wall"}));
    assert_eq!(s.saved_views().len(), 3);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.saved_views().len(), 4);

    // A deleted element is no longer in a view of hidden ones.
    run(&mut s, "edit.show", json!({"mode": "all"}));
    run(
        &mut s,
        "edit.show",
        json!({"elements": [c], "mode": "hide"}),
    );
    run(&mut s, "view.save", json!({"name": "Hidden c"}));
    run(&mut s, "edit.delete", json!({"elements": [c]}));
    run(&mut s, "edit.show", json!({"mode": "all"}));
    run(&mut s, "view.restore", json!({"name": "Hidden c"}));
    assert!(hidden(&s).is_empty());

    // Refused, and the document stays as it is.
    let before = (fingerprint(&s), s.saved_views());
    let too_big = json!({"x": "y".repeat(70_000)});
    // The key of the bad parameter, or none for a refusal. A text without a filter is not looked at.
    let cases = [
        (
            "view.save",
            json!({"name": "n", "by": "name"}),
            Some("text"),
        ),
        (
            "view.save",
            json!({"name": "n", "scene": too_big}),
            Some("scene"),
        ),
        ("view.save", json!({"name": "   "}), Some("name")),
        ("view.restore", json!({"name": "nobody"}), None),
        ("view.delete", json!({"name": "nobody"}), None),
    ];
    for (id, params, key) in cases {
        match (s.execute(id, &params), key) {
            (Err(CommandError::Refused(_)), None) => {}
            (Err(CommandError::BadParameter { name, .. }), Some(key)) => {
                assert_eq!(name, key, "{id}");
            }
            (other, _) => panic!("{id}: {other:?}"),
        }
    }
    assert_eq!(before, (fingerprint(&s), s.saved_views()));
}

/// For each piece of a dimension the distance and the sum, to a tenth, and where its line begins.
fn pieces(session: &mut Session, id: u64) -> Vec<(Option<f64>, Option<f64>, [f64; 3])> {
    let scene = session.scene();
    let own = scene.dimensions.iter().filter(|own| own.id == id);
    let own = own.flat_map(|own| &own.pieces);
    let tenths = |value: f64| (value * 10.0).round() / 10.0 + 0.0;
    own.map(|piece| {
        let from = piece.line[0].to_array().map(tenths);
        (piece.distance.map(tenths), piece.sum.map(tenths), from)
    })
    .collect()
}

#[test]
fn a_dimension_goes_along_with_its_parts() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    // Along X from 0 to 1000, at y = 0, 500 and 5000.
    let [a, b, c] = three(&mut s);
    // The ends of all three, clicked in any order, and one of them twice.
    let points = [[0, 5000, 0], [0, 0, 0], [0, 500, 0], [0, 0, 0]];
    let o = run(
        &mut s,
        "aid.dimension",
        json!({"points": points, "through": [-800, 70, 0], "along": "y", "show": "both"}),
    );
    let chain = made(&o, "aid");
    let both = |distance, sum, from| (Some(distance), Some(sum), from);
    let first = [
        both(500.0, 500.0, [-800.0, 0.0, 0.0]),
        both(4500.0, 5000.0, [-800.0, 500.0, 0.0]),
    ];
    assert_eq!(pieces(&mut s, chain), first);
    // The real end is at 1000, not in the empty space beyond the beam.
    let o = run(
        &mut s,
        "aid.dimension",
        json!({"points": [[0, 0, 0], [1000, 0, 0]], "through": [300, -400, 0]}),
    );
    let length = made(&o, "aid");
    let each = |distance, from| vec![(Some(distance), None, from)];
    assert_eq!(pieces(&mut s, length), each(1000.0, [0.0, -400.0, 0.0]));

    // An end stays an end, and the line goes along: 100 to the side, 250 longer, all of it 3000 up.
    run(
        &mut s,
        "modify.move",
        json!({"elements": [b], "by": [0, 100, 0]}),
    );
    run(
        &mut s,
        "modify.length",
        json!({"elements": [a], "end": "end", "by": 250}),
    );
    run(
        &mut s,
        "modify.move",
        json!({"elements": [a, b, c], "by": [0, 0, 3000]}),
    );
    let raised = [
        both(600.0, 600.0, [-800.0, 0.0, 3000.0]),
        both(4400.0, 5000.0, [-800.0, 600.0, 3000.0]),
    ];
    assert_eq!(pieces(&mut s, chain), raised);
    assert_eq!(pieces(&mut s, length), each(1250.0, [0.0, -400.0, 3000.0]));

    // A quarter turn takes X to Y and Y to -X, for direction and line as well.
    let turn = json!({"elements": [a, b, c], "about": "z", "centre": [0, 0, 0],
        "angle": std::f64::consts::FRAC_PI_2});
    run(&mut s, "modify.rotate", turn);
    let turned = [
        both(600.0, 600.0, [0.0, -800.0, 3000.0]),
        both(4400.0, 5000.0, [-600.0, -800.0, 3000.0]),
    ];
    assert_eq!(pieces(&mut s, chain), turned);
    assert_eq!(pieces(&mut s, length), each(1250.0, [400.0, 0.0, 3000.0]));

    // Saved and opened it is the same.
    let path = dir.path().join("d.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut opened, _) = Fake::session();
    run(&mut opened, "file.open", json!({"path": path}));
    assert_eq!(pieces(&mut opened, chain), turned);

    // Seen only while all its parts are.
    run(
        &mut s,
        "edit.show",
        json!({"mode": "hide", "elements": [b]}),
    );
    let seen = |s: &mut Session| -> Vec<u64> {
        let scene = s.scene();
        scene.dimensions.iter().map(|own| own.id).collect()
    };
    assert_eq!(seen(&mut s), [length]);
    run(&mut s, "edit.show", json!({"mode": "all"}));

    // The first point was on the third beam. Without it the rest stays where it is, turned as it was.
    let gone = |o: &frato_command::Outcome| -> Vec<String> {
        let notes = o.notes.iter().map(|note| note.de.clone());
        notes.filter(|note| note.contains("Bemaßung")).collect()
    };
    let lost = run(&mut s, "edit.delete", json!({"elements": [c]}));
    assert_eq!(gone(&lost).len(), 1);
    assert_eq!(pieces(&mut s, chain), turned);
    run(&mut s, "edit.undo", json!({}));

    // The middle station stays, too. Removing all three at once takes both dimensions.
    run(&mut s, "edit.delete", json!({"elements": [b]}));
    assert_eq!(pieces(&mut s, chain), turned);
    run(&mut s, "aid.clear", json!({}));
    assert_eq!(seen(&mut s), [chain, length]);
    run(&mut s, "edit.undo", json!({}));
    let both = run(&mut s, "edit.delete", json!({"elements": [a,b,c]}));
    assert_eq!(gone(&both), ["2 Bemaßungen sind mit entfallen."]);
    assert!(s.aids().is_empty());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(seen(&mut s), [chain, length]);

    // Nothing to measure: all points at one height, or only one.
    for (points, along) in [
        (json!([[0, 0, 0], [900, 0, 0]]), "z"),
        (json!([[0, 0, 0]]), "straight"),
    ] {
        let params = json!({"points": points, "through": [0, 0, 0], "along": along});
        let reason = run_err(&mut s, "aid.dimension", params);
        assert!(matches!(reason, CommandError::Refused(_)), "{reason:?}");
    }
}

/// Distances in aid order. Compare the public scene after the edit, on disk and after undo.
fn measure_edit(
    s: &mut Session,
    command: &str,
    params: Value,
    before: &[f64],
    after: &[f64],
) -> frato_command::Outcome {
    let distances = |s: &mut Session| -> Vec<f64> {
        s.scene()
            .dimensions
            .iter()
            .flat_map(|d| &d.pieces)
            .map(|p| (p.distance.unwrap() * 1000.0).round() / 1000.0)
            .collect()
    };
    assert_eq!(distances(s), before);
    let out = run(s, command, params);
    assert_eq!(distances(s), after, "{command}: {out:?}");
    let dir = tempfile::tempdir().unwrap();
    let file = json!({"path":dir.path().join("measured.frato")});
    run(s, "file.save", file.clone());
    let (mut opened, _) = Fake::session();
    run(&mut opened, "file.open", file);
    assert_eq!(distances(&mut opened), after);
    run(s, "edit.undo", json!({}));
    assert_eq!(distances(s), before);
    out
}

#[test]
fn dimensions_across_a_changed_section() {
    // At 625 pitch the clear gap is 625 - 60 = 565. Adding 20 takes
    // 10 from that gap about the axis, 20 if the low side stays still.
    // The points 7 from either side keep those 7, not a share of 80.
    let width = json!({"elements":[1],"width":80});
    let mid = json!([[1000, 0, 0], [1000, 60, 0]]);
    let height = json!([[1000, 30, 0], [1000, 30, 160]]);
    let gap = json!([[1000, 0, 80], [1000, 60, 80], [1000, 625, 80]]);
    // The bolt, bore and end cuts are clear of x = 400. Neither they nor
    // the bevels at the edges change the full height at mid-width.
    let taller = |case| {
        (
            case,
            json!([[400, 30, 0], [400, 30, 160]]),
            "modify.section",
            json!({"elements":[1],"height":200}),
            vec![160.],
            vec![200.],
        )
    };
    let steel = |case, points, from| {
        (
            case,
            points,
            "modify.profile",
            json!({"elements":[1],"profile":"HE 160 B"}),
            vec![from],
            vec![160.],
        )
    };
    for (case, points, command, mut args, before, after) in [
        (
            "width",
            mid.clone(),
            "modify.section",
            width.clone(),
            vec![60.],
            vec![80.],
        ),
        (
            "corners",
            json!([[0, 0, 0], [0, 60, 0]]),
            "modify.section",
            width.clone(),
            vec![60.],
            vec![80.],
        ),
        (
            "end",
            json!([[0, 0, 80], [0, 30, 80], [0, 60, 80]]),
            "modify.section",
            width.clone(),
            vec![30., 30.],
            vec![40., 40.],
        ),
        (
            "height",
            height,
            "modify.section",
            json!({"elements":[1],"height":200}),
            vec![160.],
            vec![200.],
        ),
        (
            "both",
            json!([[1000, 0, 0], [1000, 60, 160]]),
            "modify.section",
            json!({"elements":[1],"width":80,"height":200}),
            vec![60_f64.hypot(160.)],
            vec![80_f64.hypot(200.)],
        ),
        (
            "axis",
            json!([[1000, 7, 80], [1000, 30, 80], [1000, 53, 80]]),
            "modify.section",
            width.clone(),
            vec![23., 23.],
            vec![33., 33.],
        ),
        (
            "gap",
            gap.clone(),
            "modify.section",
            width.clone(),
            vec![60., 565.],
            vec![80., 555.],
        ),
        (
            "one side",
            gap,
            "modify.section",
            json!({"elements":[1],"width":80,"keep":"right"}),
            vec![60., 565.],
            vec![80., 545.],
        ),
        // The plane at 40 stays fixed. The opposite face goes from 0 to -10,
        // so the middle of the finished face goes from 20 to 15, not to 10.
        (
            "trim",
            json!([[1000, 0, 80], [1000, 20, 80], [1000, 40, 80]]),
            "modify.section",
            width.clone(),
            vec![20., 20.],
            vec![25., 25.],
        ),
        // The plane x + z/2 = 1800 gives runs of 80 and 100 along X.
        (
            "mitre width",
            json!([[1800, 0, 0], [1800, 60, 0]]),
            "modify.section",
            width.clone(),
            vec![60.],
            vec![80.],
        ),
        (
            "mitre face",
            json!([[1800, 0, 0], [1720, 0, 160]]),
            "modify.section",
            json!({"elements":[1],"height":200}),
            vec![80_f64.hypot(160.)],
            vec![100_f64.hypot(200.)],
        ),
        (
            "chamfer",
            json!([[400, 0, 80], [400, 60, 80]]),
            "modify.section",
            width.clone(),
            vec![60.],
            vec![80.],
        ),
        (
            "drill",
            json!([[400, 0, 80], [400, 60, 80]]),
            "modify.section",
            json!({"elements":[1],"width":80,"keep":"left"}),
            vec![60.],
            vec![80.],
        ),
        taller("chamfer height"),
        taller("clicked chamfer"),
        taller("top chamfer"),
        // Beyond x = 1800 even the bottom of the mitre is air.
        (
            "air",
            json!([[1900, 0, 0], [1900, 60, 0]]),
            "modify.section",
            width.clone(),
            vec![60.],
            vec![60.],
        ),
        taller("bolt"),
        taller("splice"),
        taller("end cut"),
        ("turned", mid, "modify.section", width, vec![60.], vec![80.]),
        (
            "wall",
            json!([[595, -80, 1200], [655, -80, 1200]]),
            "wall.frame",
            json!({"wall":1,"stud_width":80}),
            vec![60.],
            vec![80.],
        ),
        (
            "roof",
            Value::Null,
            "roof.frame",
            json!({"roof":1,"rafter_height":200}),
            vec![160.],
            vec![200.],
        ),
        (
            "rafter",
            Value::Null,
            "modify.section",
            json!({"height":200}),
            vec![160.],
            vec![200.],
        ),
        (
            "foot",
            Value::Null,
            "modify.section",
            json!({"width":100}),
            vec![80.],
            vec![100.],
        ),
        (
            "ridge",
            Value::Null,
            "modify.section",
            json!({"width":100}),
            vec![80.],
            vec![100.],
        ),
        // At the plumb foot the upper point of the blank is in air.
        // Rebuilding leaves both points where they were and reports the loss.
        (
            "lost foot",
            Value::Null,
            "roof.frame",
            json!({"roof":1,"rafter_height":200}),
            vec![160.],
            vec![160.],
        ),
        steel("steel", json!([[1000, 50, 0], [1000, 50, 200]]), 200.),
        steel(
            "steel end width",
            json!([[2000, 0, 200], [2000, 100, 200]]),
            100.,
        ),
        steel(
            "steel end height",
            json!([[2000, 0, 0], [2000, 0, 200]]),
            200.,
        ),
        // At half width (114.3 / 2) the height is the outside diameter.
        (
            "pipe",
            json!([[1000, 57.15, 0], [1000, 57.15, 114.3]]),
            "modify.profile",
            json!({"elements":[1],"profile":"CHS 88.9x5"}),
            vec![114.3],
            vec![88.9],
        ),
        (
            "clicked tube",
            json!([[1000, 40, 0], [1000, 40, 120]]),
            "modify.profile",
            json!({"elements":[1],"profile":"RHS 160x80x5"}),
            vec![120.],
            vec![160.],
        ),
        (
            "tube",
            json!([[1000, 40, 0], [1000, 40, 120]]),
            "modify.profile",
            json!({"elements":[1],"profile":"RHS 160x80x5"}),
            vec![120.],
            vec![160.],
        ),
    ] {
        let (mut s, _) = Fake::session();
        let mut points = points;
        let mut rafter = None;
        let mut through = json!([-500, -500, -500]);
        match case {
            "wall" => {
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":[0,0,0],"end":[3000,0,0],"height":2500,"layers":"stud 160"}),
                );
                run(&mut s, "wall.frame", json!({"spacing":625,"stud_width":60}));
            }
            "roof" | "rafter" | "foot" | "ridge" | "lost foot" => {
                run(
                    &mut s,
                    "roof.create",
                    json!({"outline":[[0,0,2600],[8000,0,2600],[8000,5000,2600],[0,5000,2600]],
                    "pitch":0.75_f64.atan(),"measure":"rafter","rafter_height":160,"rafter_width":80,"overhang":500}),
                );
                // An interior rafter, with plumb cuts at both ends.
                let id = s
                    .elements()
                    .into_iter()
                    .filter(|e| e.name == "Sparren")
                    .nth(2)
                    .unwrap()
                    .id;
                rafter = Some(id);
                let place = s.place(id).unwrap();
                let (x, z) = (DVec3::from(place.axis), DVec3::from(place.up));
                let (start, y) = (DVec3::from(place.start), z.cross(x));
                let base = start + 1500. * x + 40. * y;
                let ridge = DVec3::from(place.end) + 160. * z;
                points = match case {
                    "foot" => json!([start, start + 80. * y]),
                    "ridge" => json!([ridge, ridge + 80. * y]),
                    "lost foot" => json!([start, start + 160. * z]),
                    _ => json!([base, base + 160. * z]),
                };
                if command == "modify.section" {
                    args["elements"] = json!([id]);
                }
                through = json!(base - 200. * x + 80. * z);
                if matches!(case, "foot" | "ridge") {
                    let end = if case == "ridge" {
                        ridge - 150. * x
                    } else {
                        start + 150. * x
                    };
                    through = json!(end - 200. * y);
                }
            }
            "steel" | "steel end width" | "steel end height" | "tube" | "clicked tube" | "pipe" => {
                let profile = match case {
                    "tube" | "clicked tube" => "RHS 120x80x5",
                    "pipe" => "CHS 114.3x5",
                    _ => "IPE 200",
                };
                run(
                    &mut s,
                    "beam.steel",
                    json!({"start":[0,0,0],"end":[2000,0,0],"profile":profile}),
                );
            }
            _ => {
                beam(&mut s, [0.; 3], [2000., 0., 0.], 60., 160.);
                match case {
                    "bolt" => {
                        beam(&mut s, [0., 60., 0.], [2000., 60., 0.], 60., 160.);
                        run(
                            &mut s,
                            "fastener.create",
                            json!({"start":[1000,-10,80],"end":[1000,300,80],"kind":"bolt","diameter":16}),
                        );
                    }
                    "splice" => {
                        beam(&mut s, [2000., 0., 0.], [4000., 0., 0.], 60., 160.);
                        run(
                            &mut s,
                            "joint.splice",
                            json!({"first":1,"second":2,"kind":"half_lap"}),
                        );
                    }
                    "drill" => {
                        run(
                            &mut s,
                            "joint.drill",
                            json!({"elements":[1],"start":[1000,-5,80],"direction":[0,1,0],"diameter":20}),
                        );
                    }
                    "end cut" => {
                        run(
                            &mut s,
                            "joint.end_cut",
                            json!({"element":1,"end":"end","tilt":30_f64.to_radians()}),
                        );
                    }
                    "chamfer" | "chamfer height" | "clicked chamfer" => {
                        run(&mut s, "joint.chamfer", json!({"elements":[1]}));
                    }
                    "top chamfer" => {
                        run(
                            &mut s,
                            "joint.chamfer",
                            json!({"elements":[1],"edges":"top"}),
                        );
                    }
                    "mitre width" | "mitre face" | "air" => {
                        run(
                            &mut s,
                            "joint.plane_cut",
                            json!({"elements":[1],"point":[1800,0,0],"normal":[1,0,0.5],"keep":[0,0,0]}),
                        );
                        through = json!([1950, 0, 60]);
                    }
                    "gap" | "one side" | "turned" => {
                        beam(&mut s, [0., 625., 0.], [2000., 625., 0.], 60., 160.);
                    }
                    "trim" => {
                        run(
                            &mut s,
                            "joint.plane_cut",
                            json!({"elements":[1],"point":[0,40,0],"normal":[0,1,0],"keep":[0,0,0]}),
                        );
                    }
                    _ => {}
                }
            }
        }
        run(
            &mut s,
            "aid.dimension",
            json!({"points":points,"through":[-500,-500,-500]}),
        );
        // The same points on paper. Read the actual labels, not the
        // numbers saved at the last drawing command. Use the part sheet
        // for the rafter: in a house elevation the roof layers take priority.
        let view = match case {
            "width" | "gap" | "one side" | "corners" | "mitre width" | "steel end width"
            | "drill" | "chamfer" | "air" => Some("top"),
            "wall" | "height" | "mitre face" | "steel end height" | "tube" | "top chamfer"
            | "bolt" | "splice" | "end cut" | "chamfer height" | "clicked chamfer"
            | "clicked tube" | "pipe" => Some("front"),
            "roof" | "rafter" => Some("side-1"),
            "foot" | "ridge" => Some("side-2"),
            _ => None,
        };
        if let Some(view) = view {
            let plan = match rafter {
                Some(id) => json!({"parts":[id],"paper":"a2"}),
                None => json!({"views":[view]}),
            };
            run(&mut s, "drawing.new", plan);
            if rafter.is_some() {
                // A larger scale breaks the view at the station we measure.
                run(&mut s, "drawing.edit", json!({"drawing":1,"scale":20}));
            }
            // DrawnView::to_world returns the plane through the origin:
            // a click in front view gives Y = 0, not the depth of the material.
            let picked = match case {
                "clicked chamfer" => json!([[400, 0, 0], [400, 0, 160]]),
                "clicked tube" => json!([[1000, 0, 0], [1000, 0, 120]]),
                "pipe" => json!([[1000, 0, 0], [1000, 0, 114.3]]),
                _ => points,
            };
            run(
                &mut s,
                "drawing.dimension",
                json!({"view":view,"points":picked,"along":"straight","through":through}),
            );
        }
        if case == "turned" {
            run(
                &mut s,
                "modify.rotate",
                json!({"elements":[1,2],"about":"z","centre":[0,0,0],"angle":23_f64.to_radians()}),
            );
        }
        let check = |s: &mut Session, want: &[f64]| {
            let scene = s.scene();
            let distances: Vec<_> = scene
                .dimensions
                .iter()
                .flat_map(|d| &d.pieces)
                .map(|p| p.distance.unwrap())
                .collect();
            assert_eq!(distances.len(), want.len(), "{case}: {distances:?}");
            for (got, expected) in distances.iter().zip(want) {
                assert!(
                    (got - expected).abs() < 1e-6,
                    "{case}: {got} instead of {expected}"
                );
            }
            if view.is_some() {
                let out = run(s, "drawing.things", json!({"drawing":1,"find":"own/1"}));
                let rows = out.value["things"].as_array().unwrap();
                let mut labels: Vec<_> = rows
                    .iter()
                    .filter_map(|row| row["text"].as_str())
                    .filter(|t| !t.is_empty())
                    .collect();
                let mut expected: Vec<_> = want
                    .iter()
                    .map(|n| format!("{n:.1}").trim_end_matches(".0").replace('.', ","))
                    .collect();
                labels.sort_unstable();
                expected.sort_unstable();
                assert_eq!(labels, expected, "plan: {case}");
            }
        };
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"path":dir.path().join("section.frato")});
        check(&mut s, &before);
        let out = run(&mut s, command, args);
        assert_eq!(
            out.notes.iter().any(|n| n.en.contains("lost its hold")),
            case == "lost foot",
            "{case}: {out:?}"
        );
        assert!(
            !out.notes.iter().any(|n| n.en.contains("own/1")),
            "{case}: {out:?}"
        );
        check(&mut s, &after);
        run(&mut s, "edit.undo", json!({}));
        check(&mut s, &before);
        run(&mut s, "edit.redo", json!({}));
        check(&mut s, &after);
        run(&mut s, "file.save", file.clone());
        let (mut opened, _) = Fake::session();
        run(&mut opened, "file.open", file);
        check(&mut opened, &after);
        if case == "width" {
            run(
                &mut opened,
                "modify.section",
                json!({"elements":[1],"width":60}),
            );
            check(&mut opened, &before);
        }
    }
}

#[test]
fn a_rounded_end_keeps_its_offset() {
    // At 23 degrees the published hundredths give hypot(2761.51,1172.19)
    // = 2999.99448. Lengthening adds 500, not the missing hundredths.
    let a = 23_f64.to_radians();
    for (x, y, length) in [(2761.51, 1172.19, 2999.994), (2999.25, 0., 2999.25)] {
        let (mut s, _) = Fake::session();
        let angle = if y == 0. { 0. } else { a };
        let b = beam(
            &mut s,
            [0.; 3],
            [3000. * angle.cos(), 3000. * angle.sin(), 0.],
            100.,
            200.,
        );
        run(
            &mut s,
            "aid.dimension",
            json!({"points":[[0,0,0],[x,y,0]],"through":[0,-500,0]}),
        );
        measure_edit(
            &mut s,
            "modify.length",
            json!({"elements":[b],"length":3500,"end":"end"}),
            &[length],
            &[length + 500.],
        );
    }
}

#[test]
fn dividing_or_joining_keeps_the_old_stations() {
    // Split at 1500, divide the remaining 1500 at 2250, or weld over
    // the 2000 mark. The old far end and the weld still have wood there.
    for command in ["modify.split", "modify.cut_up", "modify.merge"] {
        let (mut s, _) = Fake::session();
        let (points, params, gaps) = match command {
            "modify.split" => {
                let b = beam(&mut s, [0.; 3], [4000., 0., 0.], 100., 200.);
                (
                    vec![0, 4000],
                    json!({"elements":[b],"point":[1500,0,0],"normal":[1,0,0]}),
                    vec![4000.],
                )
            }
            "modify.cut_up" => {
                let b = beam(&mut s, [0.; 3], [3000., 0., 0.], 100., 200.);
                run(
                    &mut s,
                    "joint.plane_cut",
                    json!({"elements":[b],"point":[1500,0,0],"normal":[-1,0,0],"keep":[3000,0,0]}),
                );
                (
                    vec![1500, 3000],
                    json!({"elements":[b],"parts":2}),
                    vec![1500.],
                )
            }
            _ => {
                let a = beam(&mut s, [0.; 3], [2000., 0., 0.], 100., 200.);
                let b = beam(&mut s, [2000., 0., 0.], [5000., 0., 0.], 100., 200.);
                (
                    vec![0, 2000, 5000],
                    json!({"elements":[a,b]}),
                    vec![2000., 3000.],
                )
            }
        };
        let points: Vec<_> = points.into_iter().map(|x| [x, 0, 0]).collect();
        run(
            &mut s,
            "aid.dimension",
            json!({"points":points,"through":[0,-500,0]}),
        );
        let out = measure_edit(&mut s, command, params, &gaps, &gaps);
        assert!(out.notes.iter().any(|n| n.en.contains("stayed in place")));
    }
    // A metre-wide door two metres from either end divides the sill in two.
    for remove in [false, true] {
        let (mut s, _) = Fake::session();
        let wall = made(
            &run(
                &mut s,
                "wall.create",
                json!({"start":[0,0,0],"end":[5000,0,0],"height":2500}),
            ),
            "wall",
        );
        let door = json!({"wall":wall,"kind":"door","position":2000,"width":1000,"height":2000});
        let (points, params, gaps) = if remove {
            let opening = made(&run(&mut s, "wall.opening", door), "opening");
            (
                vec![0, 2000, 3000, 5000],
                json!({"opening":opening,"remove":true}),
                vec![2000., 1000., 2000.],
            )
        } else {
            (vec![0, 5000], door, vec![5000.])
        };
        let points: Vec<_> = points
            .into_iter()
            .map(|x| [x, -175, if remove { 60 } else { 0 }])
            .collect();
        run(
            &mut s,
            "aid.dimension",
            json!({"points":points,"through":[0,-500,0],"along":"x"}),
        );
        let out = measure_edit(&mut s, "wall.opening", params, &gaps, &gaps);
        assert!(out.notes.iter().any(|n| n.en.contains("stayed in place")));
    }
}

#[test]
fn free_stations_keep_a_chain_and_hidden_parts_cannot_take_it() {
    // Deleting the only post cannot remove the two free grid stations.
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "aid.grid",
        json!({"x_distances":"7000;4000","y_distances":"3000"}),
    );
    let post = beam(&mut s, [7000., 0., 0.], [7000., 0., 2500.], 100., 100.);
    run(
        &mut s,
        "aid.dimension",
        json!({"points":[[0,0,0],[7000,0,0],[11000,0,0]],"through":[0,-500,0],"along":"x"}),
    );
    let gaps = [7000., 4000.];
    let out = measure_edit(
        &mut s,
        "edit.delete",
        json!({"elements":[post]}),
        &gaps,
        &gaps,
    );
    assert_eq!(
        out.notes
            .iter()
            .filter(|n| n.en.contains("stayed in place"))
            .count(),
        1
    );
    // The second beam meets the first at 1000. Only a visible one takes
    // the joint station with it by 250, shortening the second gap by 250.
    for hidden in [false, true] {
        let (mut s, _) = Fake::session();
        let a = beam(&mut s, [0.; 3], [1000., 0., 0.], 100., 100.);
        let b = beam(&mut s, [1000., 0., 0.], [2000., 0., 0.], 100., 100.);
        beam(&mut s, [3000., 0., 0.], [4000., 0., 0.], 100., 100.);
        run(
            &mut s,
            "aid.dimension",
            json!({"points":[[0,0,0],[1000,0,0],[4000,0,0]],"through":[0,-500,0],"along":"x"}),
        );
        if hidden {
            run(&mut s, "edit.show", json!({"mode":"hide","elements":[b]}));
        }
        let gaps = [1000., 3000.];
        measure_edit(&mut s, "edit.delete", json!({"elements":[a]}), &gaps, &gaps);
        run(&mut s, "edit.redo", json!({}));
        run(&mut s, "edit.show", json!({"mode":"all"}));
        measure_edit(
            &mut s,
            "modify.move",
            json!({"elements":[b],"by":[250,0,0]}),
            &gaps,
            if hidden { &gaps } else { &[1250., 2750.] },
        );
    }
}

#[test]
fn stations_on_grid_material_and_empty_space() {
    // At 7000 the sheet has 800 behind and 500 ahead. Shortening it at the
    // far end must not subtract 200 from the first span and add it to the second.
    let chain = [7000.0, 4000.0];
    for grid in [false, true] {
        let (mut s, _) = Fake::session();
        if grid {
            run(
                &mut s,
                "aid.grid",
                json!({"x_distances":"7000;4000","y_distances":"3000"}),
            );
        }
        let sheet = run(
            &mut s,
            "panel.create",
            json!({"origin":[6200,-50,0],"length":1300,"width":100,"thickness":18}),
        );
        let id = made(&sheet, "element");
        let o = run(
            &mut s,
            "aid.dimension",
            json!({"points":[[0,0,0],[7000,0,0],[11000,0,0]],"along":"x","through":[0,-500,0]}),
        );
        assert_eq!(
            o.notes
                .iter()
                .any(|n| n.de.contains("Punkt 2") && n.en.contains("grid")),
            grid
        );
        measure_edit(
            &mut s,
            "modify.stretch",
            json!({"elements":[id],"way":"length","end":"end","change":-200}),
            &chain,
            &chain,
        );
        let moved = [7200.0, 3800.0];
        measure_edit(
            &mut s,
            "modify.move",
            json!({"elements":[id],"by":[200,0,0]}),
            &chain,
            if grid { &chain } else { &moved },
        );
    }
    // A hole at 500, and 900/90 beyond the diagonal of the triangle, are both empty.
    let (mut s, _) = Fake::session();
    let panel = run(
        &mut s,
        "panel.outline",
        json!({"points":[[0,0,0],[1000,0,0],[0,100,0]],"thickness":18,
        "holes":[[[450,10,0],[550,10,0],[550,30,0],[450,30,0]]]}),
    );
    let id = made(&panel, "element");
    run(
        &mut s,
        "aid.dimension",
        json!({"points":[[0,0,0],[500,20,0],[900,90,0]],"through":[0,-300,0],"along":"x"}),
    );
    // Only the corner moves from 0 to 100. The two gaps are 500-100 and 900-500.
    measure_edit(
        &mut s,
        "modify.move",
        json!({"elements":[id],"by":[100,0,0]}),
        &[500., 400.],
        &[400., 400.],
    );
}

#[test]
fn real_ends_outweigh_the_grid_and_missing_ends_leave_the_station() {
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "aid.grid",
        json!({"x_distances":"7000;4000","y_distances":"3000"}),
    );
    let posts = [0, 7000, 11000].map(|x| {
        let post = run(
            &mut s,
            "beam.create",
            json!({"start":[x,0,0],"end":[x,0,1000],"width":120,"height":120,"up":[0,1,0]}),
        );
        made(&post, "element")
    });
    let measured = run(
        &mut s,
        "aid.dimension",
        json!({"points":[[0,0,0],[7000,0,0],[11000,0,0]],"through":[0,-500,0],"along":"x"}),
    );
    let middle = posts[1];
    assert!(
        measured
            .notes
            .iter()
            .any(|n| n.de.contains("Punkt 2") && n.en.contains(&format!("#{middle}")))
    );
    // The same post shifts the middle point by 200. Its deletion must not give a single 11000.
    let chain = [7000., 4000.];
    measure_edit(
        &mut s,
        "modify.move",
        json!({"elements":[middle],"by":[200,0,0]}),
        &chain,
        &[7200., 3800.],
    );
    let deleted = measure_edit(
        &mut s,
        "edit.delete",
        json!({"elements":[middle]}),
        &chain,
        &chain,
    );
    let number = made(&measured, "aid");
    assert_eq!(
        deleted
            .notes
            .iter()
            .filter(|n| n.de.contains(&format!("Bemaßung #{number}")))
            .count(),
        1
    );

    // A tenon adds 100 to the 1000 post. Stretch the head by 250 with its tie:
    // 1000+100+250 = 1350. Without a tenon the air at 1100 stays at 1100.
    for joint in [false, true] {
        let (mut s, _) = Fake::session();
        let post = run(
            &mut s,
            "beam.create",
            json!({"start":[0,0,0],"end":[0,0,1000],"width":120,"height":120,"up":[0,1,0]}),
        );
        if joint {
            let tie = beam(&mut s, [-200., 0., 1000.], [1200., 0., 1000.], 120., 200.);
            run(
                &mut s,
                "joint.tenon",
                json!({"guest":made(&post,"element"),"host":tie,"thickness":40,"width":80,"length":100}),
            );
            run(&mut s, "edit.show", json!({"mode":"hide","elements":[tie]}));
        }
        run(
            &mut s,
            "aid.dimension",
            json!({"points":[[60,60,0],[60,60,1100]],"through":[-300,0,0],"along":"z"}),
        );
        let up = json!({"corner":[-300,-100,800],"opposite":[1300,300,1500],"by":[0,0,250]});
        measure_edit(
            &mut s,
            "modify.stretch",
            up,
            &[1100.],
            &[if joint { 1350. } else { 1100. }],
        );
    }
}

#[test]
fn wall_rework_changes_both_the_sheet_origin_and_the_stud_station() {
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "wall.create",
        json!({"start":[0,0,0],"end":[3000,0,0],"layers":"panel 15; stud 160"}),
    );
    run(&mut s, "wall.frame", json!({"spacing":625,"stud_width":60}));
    // Stud centres at 625 and 500 each less half a stud (30). The first end
    // stud stays at zero. Sheet two spans 1250..2500, then 1000..2000.
    for (x, y, z) in [(595, -175, 60), (1700, 0, 1000)] {
        run(
            &mut s,
            "aid.dimension",
            json!({"points":[[0,y,z],[x,y,z]],"through":[0,-500,0],"along":"x"}),
        );
    }
    let gaps = [595., 1700.];
    let out = measure_edit(&mut s, "wall.frame", json!({"spacing":500}), &gaps, &gaps);
    assert_eq!(
        out.notes
            .iter()
            .filter(|n| n.de.contains("Bemaßung #"))
            .count(),
        2
    );
}

#[test]
fn a_new_layout_is_not_a_move_of_the_whole_construction() {
    // Studs are 30 short of the 625 pitch marks. Only translating the whole
    // wall by 300 takes 1220 to 1520. The free ends at -1000 and 9000 stay.
    let (mut s, _) = Fake::session();
    let w = made(
        &run(
            &mut s,
            "wall.create",
            json!({"start":[0,0,0],"end":[5000,0,0],"height":2500}),
        ),
        "wall",
    );
    run(
        &mut s,
        "aid.dimension",
        json!({"points":[[-1000,-175,60],[1220,-175,60],[9000,-175,60]],"along":"x","through":[0,-500,0]}),
    );
    let gaps = [2220., 7780.];
    for (command, params, moved) in [
        ("wall.edit", json!({"wall":w,"start":[-600,0,0]}), false),
        ("wall.edit", json!({"wall":w,"start":[300,0,0]}), false),
        (
            "wall.edit",
            json!({"wall":w,"start":[5000,0,0],"end":[0,0,0]}),
            false,
        ),
        (
            "wall.edit",
            json!({"wall":w,"start":[300,0,0],"end":[5300,0,0]}),
            true,
        ),
        ("wall.frame", json!({"wall":w,"spacing":500}), false),
    ] {
        let out = measure_edit(
            &mut s,
            command,
            params,
            &gaps,
            if moved { &[2520., 7480.] } else { &gaps },
        );
        assert_eq!(
            out.notes.iter().any(|n| n.en.contains("stayed in place")),
            !moved
        );
    }
    // A longer wall: the last stud at 5000-60 has not moved; the sill has
    // grown by 600. Its corner at zero is shared with the first stud and
    // belongs to the sill (lower number), so the first gap grows to 1195.
    for (xs, z) in [
        (vec![0, 595, 1220, 4940], 60),
        (vec![4940, 9000], 60),
        (vec![0, 5000], 0),
    ] {
        let points: Vec<_> = xs.into_iter().map(|x| [x, -175, z]).collect();
        run(
            &mut s,
            "aid.dimension",
            json!({"points":points,"along":"x","through":[0,-800,0]}),
        );
    }
    let out = measure_edit(
        &mut s,
        "wall.edit",
        json!({"wall":w,"start":[-600,0,0]}),
        &[2220., 7780., 595., 625., 3720., 4060., 5000.],
        &[2220., 7780., 1195., 625., 3720., 4060., 5600.],
    );
    assert_eq!(
        out.notes
            .iter()
            .filter(|n| n.en.contains("stayed in place"))
            .count(),
        2
    );

    // Boards meet every 1250; joist corners at multiples of 625 less
    // 40; the two rounded ridge ends are 2850.91 - 1265.45 apart.
    // Counted from the other side 5000 = 8 * 625 gives the same places: the
    // joist or stud is still the measured one, and there is nothing to say.
    // 5000 - 700 n is 100 beside 700 n, and 5000 - 1500 n leaves out the
    // joist at 1400. Studs counted from 300 and rafters from the
    // right move too: the dimension stays where it was and says so.
    let outline = json!([
        [0, 0, 2500],
        [5000, 0, 2500],
        [5000, 4000, 2500],
        [0, 4000, 2500]
    ]);
    for (create, params, points, gaps, edits) in [
        (
            "wall.create",
            json!({"start":[0,0,0],"end":[5000,0,0],"height":2500,"layers":"panel 15; stud 160; panel 15"}),
            json!([
                [-1000, -15, 0],
                [1250, -15, 0],
                [2500, -15, 0],
                [9000, -15, 0]
            ]),
            vec![2250., 1250., 6500.],
            vec![
                ("wall.frame", json!({"sheet_width":1000}), true),
                ("wall.edit", json!({"wall":1,"start":[-600,0,0]}), true),
            ],
        ),
        (
            "wall.create",
            json!({"start":[0,0,0],"end":[5000,0,0],"height":2500}),
            json!([[0, -175, 60], [1220, -175, 60], [1845, -175, 60]]),
            vec![1220., 625.],
            vec![
                ("wall.frame", json!({"grid_from":"end"}), false),
                (
                    "wall.frame",
                    json!({"grid_from":"line","grid_line":300}),
                    true,
                ),
            ],
        ),
        (
            "floor.create",
            json!({"outline":outline,"height":2500,"spacing":625}),
            json!([[0, 0, 2500], [1210, 0, 2500], [2460, 0, 2500]]),
            vec![1210., 1250.],
            vec![
                ("floor.frame", json!({"spacing":500}), true),
                ("floor.frame", json!({"spacing_from":"end"}), false),
            ],
        ),
        (
            "floor.create",
            json!({"outline":outline,"height":2500,"spacing":700}),
            json!([[0, 0, 2500], [1360, 0, 2500], [2060, 0, 2500]]),
            vec![1360., 700.],
            vec![
                ("floor.frame", json!({"spacing_from":"end"}), true),
                (
                    "floor.frame",
                    json!({"spacing":1500,"spacing_from":"end"}),
                    true,
                ),
            ],
        ),
        (
            "roof.create",
            json!({"outline":[[0,0,2500],[8000,0,2500],[8000,6000,2500],[0,6000,2500]],"shape":"gable","pitch":40_f64.to_radians()}),
            json!([[1265.45, 3128.56, 5072.96], [2850.91, 3128.56, 5072.96]]),
            vec![1585.46],
            vec![
                ("roof.frame", json!({"spacing":600}), true),
                ("roof.frame", json!({"spacing_from":"right"}), true),
            ],
        ),
    ] {
        let (mut s, _) = Fake::session();
        run(&mut s, create, params);
        run(
            &mut s,
            "aid.dimension",
            json!({"points":points,"through":[0,-900,0],"along":"x"}),
        );
        for (command, params, said) in edits {
            let out = measure_edit(&mut s, command, params, &gaps, &gaps);
            assert_eq!(
                out.notes.iter().any(|n| n.en.contains("stayed in place")),
                said,
                "{command}: {out:?}"
            );
        }
    }
}

#[test]
fn a_mirrored_sheet_keeps_the_measured_face() {
    let (mut s, _) = Fake::session();
    let panel = run(
        &mut s,
        "panel.create",
        json!({"origin":[0,0,0],"length":1000,"width":100,"thickness":18}),
    );
    let id = made(&panel, "element");
    run(
        &mut s,
        "aid.dimension",
        json!({"points":[[0,0,-100],[1000,0,0]],"through":[-300,0,0],"along":"z"}),
    );
    run(
        &mut s,
        "aid.dimension",
        json!({"points":[[-2000,0,0],[1000,0,0]],"through":[0,-500,0],"along":"x"}),
    );
    // From -2000 to the corner: 3000 before, 1000 after reflection in x=0.
    // The corner stays at z=0. The thickness of 18 must not enter the gap.
    for copy in [true, false] {
        let mirror = json!({"elements":[id],"point":[0,0,0],"normal":[1,0,0],"copy":copy});
        measure_edit(
            &mut s,
            "modify.mirror",
            mirror,
            &[100., 3000.],
            &[100., if copy { 3000. } else { 1000. }],
        );
    }
}

#[test]
fn views_for_every_value_leave_those_that_are_there() {
    let (mut s, _) = Fake::session();
    let [a, b, c] = three(&mut s);
    for (element, values) in [
        (a, json!({"group": "Wall", "material": "C24"})),
        (b, json!({"group": " wall ", "material": "GL24h"})),
        (c, json!({"group": "Attic"})),
    ] {
        let mut params = values;
        params["elements"] = json!([element]);
        run(&mut s, "edit.attributes", params);
    }
    run(
        &mut s,
        "assembly.create",
        json!({"elements": [a, b], "name": "Frame"}),
    );
    // Shows the same as the one that would be made for C24, and stays.
    run(
        &mut s,
        "view.save",
        json!({"name": "c24", "by": "material", "text": "C24"}),
    );
    // Something else under the name of a group.
    run(&mut s, "view.save", json!({"name": "attic"}));

    // (by, the names of the new views, how many notes)
    let cases = [
        ("group", vec!["Wall"], 1),
        ("material", vec!["GL24h"], 0),
        ("assembly", vec!["Frame"], 0),
    ];
    for (by, names, notes) in cases {
        let o = run(&mut s, "view.save_each", json!({"by": by}));
        assert_eq!(o.value["views"], json!(names), "{by}");
        assert_eq!(o.notes.len(), notes, "{by}: {:?}", o.notes);
    }
    // Both spellings of the group are in its view.
    run(&mut s, "view.restore", json!({"name": "Wall"}));
    assert_eq!(hidden(&s), [c]);

    // Everything is there already, nothing has a storey: refused, and nothing changes.
    let before = (fingerprint(&s), s.saved_views());
    for by in ["group", "material", "storey"] {
        let reason = run_err(&mut s, "view.save_each", json!({"by": by}));
        assert!(matches!(reason, CommandError::Refused(_)), "{by}");
    }
    assert_eq!(before, (fingerprint(&s), s.saved_views()));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.saved_views().len(), 4);
}

#[test]
fn construction_aids_are_in_the_scene_and_never_in_lists() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    three(&mut s);
    let list_before = s.list("production", None).unwrap();
    run(
        &mut s,
        "aid.line",
        json!({"from": [0, 0, 0], "to": [1000, 0, 0], "endless": true}),
    );
    run(&mut s, "aid.point", json!({"at": [1, 2, 3]}));
    // Corner (0,0,0), next corner (1000,0,0), 500 across; up is Z, so across is Z x X = Y.
    run(
        &mut s,
        "aid.rectangle",
        json!({"origin": [0, 0, 0], "along": [1000, 0, 0], "width": 500}),
    );
    // Axes A to D at x = 0, 6000, 6000 + 4500, 6000 + 9000; 1 and 2 at y = 0 and 3000.
    let o = run(
        &mut s,
        "aid.grid",
        json!({"x_distances": "6000; 2*4500", "y_distances": "3000", "overhang": 500}),
    );
    assert_eq!(made(&o, "aid"), 4);

    let scene = s.scene();
    let line = &scene.aids[0];
    assert_eq!((line.kind, line.endless), (AidKind::Line, true));
    assert_eq!(scene.aids[1].points, [DVec3::new(1.0, 2.0, 3.0)]);
    assert_eq!(
        scene.aids[2].points,
        [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1000.0, 0.0, 0.0),
            DVec3::new(1000.0, 500.0, 0.0),
            DVec3::new(0.0, 500.0, 0.0)
        ]
    );
    let axes: Vec<_> = scene.aids[3..].iter().collect();
    let labels: Vec<_> = axes.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(labels, ["A", "B", "C", "D", "1", "2"]);
    assert!(
        axes.iter()
            .all(|x| x.id == 4 && x.kind == AidKind::GridAxis)
    );
    // A runs along Y from -500 to 3000 + 500; 2 along X from -500 to 15000 + 500.
    assert_eq!(
        axes[0].points,
        [DVec3::new(0.0, -500.0, 0.0), DVec3::new(0.0, 3500.0, 0.0)]
    );
    assert_eq!(axes[2].points[0].x, 10_500.0);
    assert_eq!(
        axes[5].points,
        [
            DVec3::new(-500.0, 3000.0, 0.0),
            DVec3::new(15_500.0, 3000.0, 0.0)
        ]
    );
    drop(scene);

    // Not elements, not in the part list.
    assert_eq!(s.elements().len(), 3);
    assert_eq!(s.list("production", None).unwrap(), list_before);
    let path = dir.path().join("p.csv");
    run(&mut s, "list.export", json!({"path": path}));
    assert!(!std::fs::read_to_string(&path).unwrap().contains("Hilf"));

    // Delete one, undo it, clear all, undo that.
    run(&mut s, "aid.delete", json!({"aid": 2}));
    assert_eq!(s.aids().iter().map(|x| x.id).collect::<Vec<_>>(), [1, 3, 4]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.aids().len(), 4);
    run(&mut s, "aid.clear", json!({}));
    assert!(s.aids().is_empty() && s.scene().aids.is_empty());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.aids().len(), 4);

    // The distances are checked, and the aids stay as they are.
    let before = (fingerprint(&s), s.aids());
    for text in ["abc", "0", "101*10", "", "1e9", "2*", "-5"] {
        let params = json!({"x_distances": text, "y_distances": "1000"});
        assert!(
            matches!(
                s.execute("aid.grid", &params),
                Err(CommandError::Refused(_))
            ),
            "{text}"
        );
        let params = json!({"x_distances": "1000", "y_distances": text});
        assert!(
            matches!(
                s.execute("aid.grid", &params),
                Err(CommandError::Refused(_))
            ),
            "{text}"
        );
    }
    assert_eq!(before, (fingerprint(&s), s.aids()));
}

#[test]
fn an_aid_becomes_beams_around_its_lines() {
    let (mut s, _) = Fake::session();
    let run_all = [
        (
            "aid.line",
            json!({"from": [0, 0, 0], "to": [4000, 0, 0], "endless": true}),
        ),
        (
            "aid.line",
            json!({"from": [100, 200, 0], "to": [100, 200, 3000]}),
        ),
        // Corners (0,0), (3000,0), (3000,2000), (0,2000) at a height of 500.
        (
            "aid.rectangle",
            json!({"origin": [0, 0, 500], "along": [3000, 0, 500], "width": 2000}),
        ),
        // Axes A, B, C at x = 0, 6000, 10500 and 1, 2 at y = 0, 3000, drawn 500 further.
        (
            "aid.grid",
            json!({"x_distances": "6000; 4500", "y_distances": "3000", "overhang": 500}),
        ),
        ("aid.point", json!({"at": [0, 0, 0]})),
    ];
    for (id, params) in run_all {
        run(&mut s, id, params);
    }
    // What is asked for, and the boxes in the world: a section of 80 x 200 around the line.
    let lying = |z: [i32; 2]| vec![([0, -40, z[0]], [4000, 40, z[1]])];
    let cases = [
        (json!({"aid": 1}), lying([-100, 100])),
        (json!({"aid": 1, "line": "top"}), lying([-200, 0])),
        (json!({"aid": 1, "line": "bottom"}), lying([0, 200])),
        // Up along Y lays the beam flat.
        (
            json!({"aid": 1, "up": [0, 1, 0]}),
            vec![([0, -100, -40], [4000, 100, 40])],
        ),
        // A post: its height side faces along Y.
        (json!({"aid": 2}), vec![([60, 100, 0], [140, 300, 3000])]),
        (
            json!({"aid": 3}),
            vec![
                ([0, -40, 400], [3000, 40, 600]),
                ([2960, 0, 400], [3040, 2000, 600]),
                ([0, 1960, 400], [3000, 2040, 600]),
                ([-40, 0, 400], [40, 2000, 600]),
            ],
        ),
        // Only as far as the outer axes across, each axis once.
        (
            json!({"aid": 4, "axes": "b - a, 2 B", "line": "top"}),
            vec![
                ([-40, 0, -200], [40, 3000, 0]),
                ([5960, 0, -200], [6040, 3000, 0]),
                ([0, 2960, -200], [10_500, 3040, 0]),
            ],
        ),
    ];
    for (params, want) in cases {
        let made = ids(&run(&mut s, "aid.timber", params.clone()).value["elements"]);
        assert_eq!(made.len(), want.len(), "{params}");
        for (id, (low, high)) in made.into_iter().zip(want) {
            let place = s.place(id).unwrap();
            near(place.low, low.map(f64::from));
            near(place.high, high.map(f64::from));
        }
        run(&mut s, "edit.undo", json!({}));
    }

    // The aid goes along if asked for, and one step back brings it again.
    let beam =
        ids(&run(&mut s, "aid.timber", json!({"aid": 2, "delete_aid": true})).value["elements"]);
    assert_eq!((beam.len(), s.elements().len(), s.aids().len()), (1, 1, 4));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((s.elements().len(), s.aids().len()), (0, 5));

    // A second one at the same place is told.
    let first = run(&mut s, "aid.timber", json!({"aid": 1}));
    let second = run(&mut s, "aid.timber", json!({"aid": 1}));
    assert_eq!((first.notes.len(), second.notes.len()), (0, 1));

    let before = (fingerprint(&s), s.aids());
    for (params, name) in [
        (json!({"aid": 5}), "aid"),
        (json!({"aid": 1, "axes": "A"}), "axes"),
        (json!({"aid": 1, "up": [1, 0, 0]}), "up"),
        (json!({"aid": 4}), "axes"),
        (json!({"aid": 4, "axes": "A-Z"}), "axes"),
        (json!({"aid": 4, "axes": " ; "}), "axes"),
    ] {
        match run_err(&mut s, "aid.timber", params.clone()) {
            CommandError::BadParameter { name: got, .. } => assert_eq!(got, name, "{params}"),
            other => panic!("{params}: {other:?}"),
        }
    }
    let gone = run_err(&mut s, "aid.timber", json!({"aid": 9}));
    assert!(matches!(gone, CommandError::Refused(_)), "{gone:?}");
    assert_eq!(before, (fingerprint(&s), s.aids()));
}

#[test]
fn all_four_groups_are_saved_and_a_file_without_them_still_opens() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    // An older file: nothing of the new kind is written.
    let [a, b, c] = three(&mut s);
    let old = dir.path().join("old.frato");
    run(&mut s, "file.save", json!({"path": old}));
    let format = Format::new(&[]);
    let document = format.load::<Value>(&old).unwrap().package.document;
    for key in ["assemblies", "views", "aids"] {
        assert!(document.get(key).is_none(), "{key}");
    }
    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": old}));
    assert_eq!(t.elements().len(), 3);
    assert!(t.assemblies().is_empty() && t.saved_views().is_empty() && t.aids().is_empty());

    run(
        &mut s,
        "assembly.create",
        json!({"elements": [a, b], "name": "Rahmen", "comment": "k", "joined": true}),
    );
    run(&mut s, "assembly.number", json!({}));
    run(
        &mut s,
        "assembly.create",
        json!({"elements": [a, b, c], "name": "Haus"}),
    );
    run(
        &mut s,
        "edit.show",
        json!({"elements": [c], "mode": "hide"}),
    );
    run(
        &mut s,
        "view.save",
        json!({"name": "ohne c", "scene": {"k": [1, 2]}}),
    );
    run(
        &mut s,
        "view.save",
        json!({"name": "Rahmen", "by": "assembly", "text": "rahmen"}),
    );
    run(
        &mut s,
        "aid.line",
        json!({"from": [0, 0, 0], "to": [0, 0, 5], "endless": true}),
    );
    run(
        &mut s,
        "aid.grid",
        json!({"x_distances": "1000", "y_distances": "2000"}),
    );
    let first = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": first}));

    // No session identity in the file, even for two different kinds of saved view.
    let document = format.load::<Value>(&first).unwrap().package.document;
    assert_eq!(
        document["views"],
        json!([
            {"name":"ohne c", "shown":{"kind":"hidden","hidden":[c]}, "scene":{"k":[1,2]}},
            {"name":"Rahmen", "shown":{"kind":"filter","by":"assembly","text":"rahmen"}}
        ])
    );
    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": first}));
    assert_eq!(t.assemblies(), s.assemblies());
    assert_eq!(t.saved_views(), s.saved_views());
    assert!(!std::sync::Arc::ptr_eq(
        &t.saved_views()[0].identity,
        &s.saved_views()[0].identity
    ));
    assert_eq!(t.aids(), s.aids());
    assert_eq!(t.assemblies().len(), 2);
    let second = dir.path().join("b.frato");
    run(&mut t, "file.save", json!({"path": second}));
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap()
    );
    // The switch is no part of the file.
    run(&mut s, "edit.join_mode", json!({"on": false}));
    run(
        &mut s,
        "file.save",
        json!({"path": dir.path().join("c.frato")}),
    );
    let (mut u, _) = Fake::session();
    run(
        &mut u,
        "file.open",
        json!({"path": dir.path().join("c.frato")}),
    );
    assert!(u.join_mode());
}

#[test]
fn a_damaged_file_loses_what_cannot_be_right_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let five: Vec<u64> = (0..5)
        .map(|i| {
            beam(
                &mut s,
                [0.0, 500.0 * f64::from(i), 0.0],
                [1000.0, 500.0 * f64::from(i), 0.0],
                100.0,
                200.0,
            )
        })
        .collect();
    assert_eq!(five, [1, 2, 3, 4, 5]);
    let good = dir.path().join("good.frato");
    run(&mut s, "file.save", json!({"path": good}));
    let format = Format::new(&[]);
    let mut document = format.load::<Value>(&good).unwrap().package.document;
    document["assemblies"] = json!([
        {"id": 1, "name": "ok", "members": [1, 2, 999]},
        {"id": 2, "members": [2, 3]},
        {"id": 3, "members": [999]},
        {"id": 10, "members": [4], "children": [11]},
        {"id": 11, "members": [5], "children": [10]},
        {"id": 1, "name": "twice"},
        {"id": 0, "members": [1]},
        {"id": "x"},
        "junk"
    ]);
    document["views"] = json!([
        {"name": "ok", "shown": {"kind": "hidden", "hidden": [1, 999]}},
        {"name": "", "shown": {"kind": "hidden", "hidden": []}},
        {"name": "f", "shown": {"kind": "filter", "by": "bogus", "text": "x"}},
        {"name": "g", "shown": {"kind": "future", "x": 1}},
        {"name": "OK", "shown": {"kind": "hidden", "hidden": []}},
        {"name": "big", "shown": {"kind": "hidden", "hidden": []}, "scene": "z".repeat(70_000)},
        {"name": "flt", "shown": {"kind": "filter", "by": "name", "text": "Stud"}, "scene": {"cam": 1}}
    ]);
    document["aids"] = json!([
        {"id": 1, "shape": "point", "at": [1, 2, 3]},
        {"id": 1, "shape": "point", "at": [0, 0, 0]},
        {"id": 2, "shape": "point", "at": [1e300, 0, 0]},
        {"id": 3, "shape": "blob"},
        {"id": 0, "shape": "point", "at": [0, 0, 0]},
        {"id": 4, "shape": "line", "from": [0, 0, 0], "to": [1, 0, 0]}
    ]);
    document["names"] = json!({
        "rows": [
            {"pattern": "Stud", "colour": "red", "lists": ["order", "bogus"], "oversize": {"length": 5}},
            {"pattern": "stud", "role": "auxiliary"},
            {"pattern": "Rail", "oversize": {"length": -5}},
            {"pattern": "", "role": "auxiliary"},
            {"pattern": "Post", "role": "bogus"},
            "junk"
        ],
        "fields": [{"key": "a"}, 7],
        "parts": [{"element": 999, "oversize": {"length": 5}}, {"element": 1, "oversize": {"length": 1e300}}]
    });
    let bad = dir.path().join("bad.frato");
    format.save(&bad, &Package::new(document)).unwrap();

    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": bad}));
    // 1 keeps 1 and 2; 2 keeps 3 (2 is taken); 3 is empty. 10 and 11 hold each other: the link
    // that closes the loop goes, 11 stays inside 10.
    assert_eq!(
        members(&t),
        [(1, vec![1, 2]), (2, vec![3]), (10, vec![4]), (11, vec![5])]
    );
    let all = t.assemblies();
    // 10 is at the top, 11 inside it and holding nothing.
    assert_eq!(
        (
            all[2].parent,
            all[2].children.clone(),
            all[3].parent,
            all[3].children.clone()
        ),
        (None, vec![11], Some(10), vec![])
    );
    let views = t.saved_views();
    assert_eq!(
        views
            .iter()
            .map(|v| (v.name.as_str(), v.hidden.clone()))
            .collect::<Vec<_>>(),
        [("ok", Some(vec![1])), ("flt", None)]
    );
    assert_eq!(views[1].scene, json!({"cam": 1}));
    assert_eq!(t.aids().iter().map(|a| a.id).collect::<Vec<_>>(), [1, 4]);
    let names = t.names();
    let own: Vec<_> = names.iter().filter(|row| !row.built_in).collect();
    let [stud] = own[..] else { panic!("{own:?}") };
    assert_eq!((stud.pattern.as_str(), stud.role), ("Stud", None));
    assert_eq!((stud.colour.clone(), stud.add), (None, [5.0, 0.0, 0.0]));
    assert_eq!(stud.lists, Some(vec!["order".to_owned()]));
    assert!(t.fields().is_empty());
    // What was left is sound: it saves and opens again unchanged.
    let again = dir.path().join("again.frato");
    run(&mut t, "file.save", json!({"path": again}));
    let (mut u, _) = Fake::session();
    run(&mut u, "file.open", json!({"path": again}));
    assert_eq!(
        (u.assemblies(), u.saved_views(), u.aids(), u.names()),
        (t.assemblies(), t.saved_views(), t.aids(), t.names())
    );
}

#[test]
fn the_assembly_list_counts_parts_volume_and_weight_of_the_outer_assemblies_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let none = s.assembly_list().unwrap();
    assert!(none.rows.is_empty() && none.totals.is_empty(), "{none:?}");
    // 100 x 200 x 1000 = 20 000 000 mm3 = 0.02 m3; at 420 kg/m3 that is 8.4 kg.
    let p1 = beam(&mut s, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 200.0);
    let p2 = beam(
        &mut s,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        100.0,
        200.0,
    );
    // 80 x 80 x 1000 = 6 400 000 mm3 = 0.0064 m3, at 420 kg/m3 as well.
    let p3 = beam(&mut s, [0.0, 900.0, 0.0], [1000.0, 900.0, 0.0], 80.0, 80.0);
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [p1, p2], "name": "Stud", "material": "C24"}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [p3], "name": "Rail", "material": "Fir"}),
    );
    run(
        &mut s,
        "assembly.create",
        json!({"elements": [p1, p2], "name": "Wall"}),
    );
    run(
        &mut s,
        "assembly.create",
        json!({"elements": [p1, p2, p3], "name": "House"}),
    );
    s.wait_idle();
    let table = s.assembly_list().unwrap();
    let text = |row: usize, key: &str| {
        let at = table.columns.iter().position(|c| c.key == key).unwrap();
        table.rows[row][at].clone()
    };
    let number = |cell: Cell| match cell {
        Cell::Number { value, .. } => value,
        Cell::Integer(v) => v as f64,
        other => panic!("{other:?}"),
    };
    // House first, with Wall inside it.
    assert_eq!(table.rows.len(), 2);
    assert_eq!(text(0, "name"), Cell::Text("House".into()));
    assert_eq!(text(1, "name"), Cell::Text("Wall".into()));
    assert_eq!(text(0, "content"), Cell::Text("1x Rail; 2x Stud".into()));
    assert_eq!(number(text(0, "parts")), 3.0);
    assert!((number(text(0, "volume")) - 0.0464).abs() < 1e-12);
    // 0.0464 m3 * 420 kg/m3 = 19.488 kg: all three timbers.
    assert!((number(text(0, "weight")) - 19.488).abs() < 1e-9);
    assert_eq!(number(text(1, "parts")), 2.0);
    assert!((number(text(1, "volume")) - 0.04).abs() < 1e-12);
    assert!((number(text(1, "weight")) - 16.8).abs() < 1e-9);
    // The totals count the outer assembly only: 3 parts, 0.0464 m3.
    let at = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
    assert_eq!(number(table.totals[at("parts")].clone()), 3.0);
    assert!((number(table.totals[at("volume")].clone()) - 0.0464).abs() < 1e-12);
    let path = dir.path().join("assemblies.csv");
    run(&mut s, "list.assemblies", json!({"path": path}));
    let csv = std::fs::read_to_string(&path).unwrap();
    assert_eq!(csv.lines().count(), 4, "{csv}");
    assert!(csv.contains("Wall") && csv.contains("2x Stud"), "{csv}");
    let path = dir.path().join("assemblies.xlsx");
    run(&mut s, "list.assemblies", json!({"path": path}));
    assert!(std::fs::read(&path).unwrap().starts_with(b"PK"));
    // Both studs go. Only the rail remains in the outer assembly.
    let remove = json!({"elements": [p1, p2], "mark": "demolished"});
    run(&mut s, "building.mark", remove);
    let after = s.assembly_list().unwrap();
    assert_eq!(after.rows.len(), 1);
    assert!((number(after.totals[at("weight")].clone()) - 2.688).abs() < 1e-9);
}

#[test]
fn assembly_answers_report_loose_delivery_parts_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let [a, b, loose] = three(&mut s);
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[a,b,loose],"material":"C24"}),
    );
    run(&mut s, "assembly.create", json!({"elements":[a,b]}));
    let csv = json!({"path":dir.path().join("unnamed.csv")});
    let out = run(&mut s, "list.assemblies", csv);
    assert!(
        out.notes
            .iter()
            .any(|n| n.de.contains("1 Teil keiner Baugruppe"))
    );
    run(&mut s, "assembly.number", json!({}));
    let [old, gone, aid] = [1, 2, 3].map(|i| {
        let y = 6000.0 + f64::from(i) * 500.0;
        beam(&mut s, [0.0, y, 0.0], [1000.0, y, 0.0], 100.0, 200.0)
    });
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[old,gone,aid],"material":"C24"}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"elements":[old],"mark":"existing"}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"elements":[gone],"mark":"demolished"}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[aid],"auxiliary":true}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[loose],"bought":true}),
    );
    // Existing and bought go along, demolition and aids do not: 2 * 0.1 * 0.2 * 1 * 420 kg.
    for (command, args) in [
        ("list.check", json!({"purpose":"assembly"})),
        (
            "list.assemblies",
            json!({"path":dir.path().join("frames.csv")}),
        ),
        ("sheet.plans", json!({"path":dir.path().join("frames.pdf")})),
    ] {
        let out = run(&mut s, command, args);
        let notes: Vec<_> = out
            .notes
            .iter()
            .filter(|n| n.de.contains("keiner Baugruppe"))
            .collect();
        assert_eq!(notes.len(), 1, "{command}: {:?}", out.notes);
        assert!(
            notes[0].de.contains("2 Teile") && notes[0].de.contains("16,8 kg"),
            "{notes:?}"
        );
        assert!(
            notes[0].en.contains("2 parts") && notes[0].en.contains("16.8 kg"),
            "{notes:?}"
        );
    }
}
