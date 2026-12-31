#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost, ElementView, Outcome};
use frato_geom::Aabb;
use frato_io_native::{Format, Package};
use frato_session::{SceneItem, Session};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// A dropped recipe leaves all the solids in the drawing. Check both the lists and a real edit.
#[cfg(feature = "kernel")]
#[test]
fn every_construction_still_edits_after_opening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("construction.frato");
    let session = || Session::new(std::sync::Arc::new(frato_session::KernelGeometry));
    let outline = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    let wall = json!({"start":[6000,200,300],"end":[0,200,300],"side":"right",
        "height":6000,"build_up":"frame"});
    let timberwall = |posts: &str| {
        json!({"points":[[0,0,0],[1800,0,0]],"posts":posts,
        "braces":"none","longest":5000,"infill":"Lehmstein","infill_thickness":100})
    };
    for (kind, create, edit) in [
        ("timberwall", timberwall("800"), json!({"height":2600})),
        ("timberwall", timberwall("none"), json!({"height":2600})),
        ("wall", wall.clone(), json!({"wall":1,"height":5800})),
        (
            "roof",
            json!({"outline":outline,"height":2500,"pitch":1.2,"spacing":1000}),
            json!({"overhang":650}),
        ),
        (
            "floor",
            json!({"outline":outline,"height":2500,"spacing":700}),
            json!({"height":2600}),
        ),
        (
            "stair",
            json!({"start":[0,0,100],"to":[5,0,100],"height":2700,"steps":16,
            "form":"half_landing","first":8,"gap":400,"turn":"right","railing":"both"}),
            json!({"width":900}),
        ),
        (
            "canopy",
            json!({"wall":1,"length":4000,"at_house":5340,"overhang":500,
            "leg":0,"posts":3,"fixing":"bolt","diameter":12}),
            json!({"posts":4}),
        ),
        (
            "railing",
            json!({"stair":1,"posts":1,"inset":15,"post":80,"rail_width":60,"lower_width":80}),
            json!({"baluster_gap":80}),
        ),
        (
            "windows",
            json!({"wall":1,"position":1500,"depth":80}),
            json!({"leaves":2}),
        ),
    ] {
        let mut original = session();
        match kind {
            "canopy" | "windows" => {
                run(&mut original, "wall.create", wall.clone());
            }
            "railing" => {
                let floor = json!({"outline": [[0,0,0],[4000,0,0],[4000,6000,0],[0,6000,0]],
                    "height":2500,"measure":"bottom"});
                run(&mut original, "floor.create", floor);
                let stair = json!({"start":[2000,1000,0],"to":[2000,5000,0],"height":2762,"railing":"both"});
                run(&mut original, "stair.create", stair);
                let opening = json!({"from":[1495,1448],"to":[2505,4725],"floor":1});
                run(&mut original, "floor.opening", opening);
            }
            _ => {}
        }
        run(&mut original, &format!("{kind}.create"), create);
        if kind == "stair" {
            run(
                &mut original,
                "stair.parts",
                json!({"string_width":320,"post_above":1000}),
            );
        }
        if kind == "roof" {
            run(
                &mut original,
                "roof.edit",
                json!({"break_height":2000,"break_pitch":0.5}),
            );
        }
        if kind == "floor" {
            run(
                &mut original,
                "floor.girder",
                json!({"from":[3000,2000,0],"foot":100}),
            );
        }
        if matches!(kind, "wall" | "roof" | "floor") {
            let mut values = json!({(kind):1,"u_value":"1.4","mass":"500"});
            if kind != "roof" {
                values["neighbour"] = json!("ground");
            }
            run(&mut original, "envelope.set", values);
        }
        run(&mut original, "file.save", json!({"path":path}));
        let mut opened = session();
        let result = run(&mut opened, "file.open", json!({"path":path}));
        assert_eq!(result.notes, [], "{kind}");
        assert_eq!(
            opened.list("production", None).unwrap(),
            original.list("production", None).unwrap(),
            "{kind}"
        );
        assert_eq!(
            run(&mut opened, "list.hardware", json!({})).value,
            run(&mut original, "list.hardware", json!({})).value,
            "{kind}"
        );
        run(&mut opened, &format!("{kind}.edit"), edit);

        if kind == "timberwall" {
            let format = newest();
            let mut package = format.load::<Value>(&path).unwrap().package;
            let posts = &mut package.document["constructions"][0]["recipe"]["posts"];
            let positions = posts.as_object_mut().unwrap().remove("1").unwrap();
            posts["wrong"] = positions;
            let bad = dir.path().join("bad.frato");
            format.save(&bad, &package).unwrap();
            let mut damaged = session();
            let result = run(&mut damaged, "file.open", json!({"path":bad}));
            assert!(!result.notes.is_empty() && damaged.constructions().is_empty());
        }
    }
}

#[test]
fn save_and_open_give_identical_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = Fake::session();
    build_truss(&mut a);
    run(&mut a, "list.number", json!({}));
    run(&mut a, "edit.select", json!({"mode": "all"}));
    run(
        &mut a,
        "edit.show",
        json!({"elements": [4], "mode": "hide"}),
    );
    assert!(a.document().modified);
    let first = dir.path().join("truss.frato");
    run(&mut a, "file.save", json!({"path": first}));
    assert!(!a.document().modified);
    assert_eq!(a.document().path.as_deref(), Some(first.as_path()));

    let (mut b, _) = Fake::session();
    run(&mut b, "file.open", json!({"path": first}));
    assert!(!b.document().modified);
    assert_eq!(b.elements().len(), 4);
    assert_eq!(b.joints().len(), 5);
    // The selection is not in the file; what is hidden and the part numbers are.
    assert!(b.selection().is_empty());
    for element in b.elements() {
        assert_eq!(element.visible, element.id != 4);
        assert!(!element.selected && element.part_number.is_some());
    }
    let second = dir.path().join("again.frato");
    run(&mut b, "file.save", json!({"path": second}));
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap()
    );

    // Saving without a name goes to the file that was named last, and to no other.
    let before = std::fs::read(&first).unwrap();
    run(
        &mut b,
        "edit.attributes",
        json!({"elements": [1], "name": "x"}),
    );
    run(&mut b, "file.save", json!({}));
    assert_eq!(std::fs::read(&first).unwrap(), before);
    assert_ne!(std::fs::read(&second).unwrap(), before);
    b.wait_idle();
    assert!(b.joints().iter().all(|j| j.issue.is_none()));
}

#[test]
fn unsaved_changes_need_the_discard_flag() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    // A fresh session has nothing to lose.
    run(&mut session, "file.new", json!({}));
    beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let before = fingerprint(&session);
    assert!(matches!(
        run_err(&mut session, "file.new", json!({})),
        CommandError::NotAvailable(_)
    ));
    assert!(matches!(
        run_err(
            &mut session,
            "file.open",
            json!({"path": dir.path().join("x.frato")})
        ),
        CommandError::NotAvailable(_)
    ));
    assert!(matches!(
        run_err(&mut session, "file.new", json!({"discard": false})),
        CommandError::NotAvailable(_)
    ));
    assert_eq!(before, fingerprint(&session));
    // Saved, it may go.
    let path = dir.path().join("one.frato");
    run(&mut session, "file.save", json!({"path": path}));
    run(&mut session, "file.new", json!({}));
    assert!(session.elements().is_empty());
    assert!(session.document().path.is_none());
    // Opening over changes needs the flag; a flag of the wrong type is a bad parameter.
    beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    assert!(matches!(
        run_err(
            &mut session,
            "file.open",
            json!({"path": path, "discard": "yes"})
        ),
        CommandError::BadParameter { .. }
    ));
    run(
        &mut session,
        "file.open",
        json!({"path": path, "discard": true}),
    );
    assert_eq!(session.elements().len(), 1);
    // Undoing back to the saved state is not a change; editing again is.
    assert!(!session.document().modified);
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [1], "name": "x"}),
    );
    assert!(session.document().modified);
    run(&mut session, "edit.undo", json!({}));
    assert!(!session.document().modified);
    // Open starts a new history.
    assert!(session.document().undo.is_none());
}

#[test]
fn entries_and_keys_this_version_does_not_know_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let plain = dir.path().join("plain.frato");
    run(&mut session, "file.save", json!({"path": plain}));

    let format = Format::new(&[]);
    let loaded = format.load::<Value>(&plain).unwrap();
    let mut package = Package::new(loaded.package.document);
    package.document["future_setting"] = json!({"a": [1, 2, 3]});
    package
        .extras
        .insert("attachments/note.txt".into(), b"keep me".to_vec());
    // A preset for a command of a later version, and one with a value that was tampered with.
    let presets = json!({
        "joint.future": {"x": {"size": 3}},
        "beam.create": {"good": {"width": 120}, "bad": {"width": "wide"}, "odd": {"start": [0, 0, 0]}},
    });
    package.document["presets"] = presets.clone();
    let foreign = dir.path().join("foreign.frato");
    format.save(&foreign, &package).unwrap();

    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": foreign}));
    run(
        &mut other,
        "edit.attributes",
        json!({"elements": [1], "name": "Neu"}),
    );
    for (preset, works) in [("good", true), ("bad", false), ("odd", false)] {
        let beam = json!({"start": [0, 900, 0], "end": [1000, 900, 0], "preset": preset});
        match other.execute("beam.create", &beam) {
            Ok(_) => assert!(works, "{preset}"),
            Err(CommandError::BadParameter { name, .. }) => {
                assert_eq!((name.as_str(), works), ("preset", false), "{preset}");
            }
            Err(error) => panic!("{preset}: {error:?}"),
        }
    }
    let out = dir.path().join("out.frato");
    run(&mut other, "file.save", json!({"path": out}));
    let back = format.load::<Value>(&out).unwrap();
    assert_eq!(
        back.package.document["future_setting"],
        json!({"a": [1, 2, 3]})
    );
    assert_eq!(back.package.document["presets"], presets);
    assert_eq!(
        back.package
            .extras
            .get("attachments/note.txt")
            .map(Vec::as_slice),
        Some(&b"keep me"[..])
    );
    assert_eq!(
        back.package.document["model"]["elements"][0][1]["attributes"]["name"],
        "Neu"
    );
    // New and open forget them, as a new drawing should.
    run(&mut other, "file.new", json!({}));
    run(
        &mut other,
        "file.save",
        json!({"path": dir.path().join("fresh.frato")}),
    );
    let fresh = format
        .load::<Value>(&dir.path().join("fresh.frato"))
        .unwrap();
    assert!(fresh.package.extras.is_empty());
    assert!(fresh.package.document.get("future_setting").is_none());
    assert!(fresh.package.document.get("presets").is_none());
}

#[test]
fn damaged_and_missing_files_are_refused_and_change_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let before = fingerprint(&session);
    let missing = dir.path().join("missing.frato");
    assert!(matches!(
        run_err(&mut session, "file.open", json!({"path": missing})),
        CommandError::Refused(_)
    ));
    let junk = dir.path().join("junk.frato");
    std::fs::write(&junk, b"this is not a zip").unwrap();
    match run_err(&mut session, "file.open", json!({"path": junk})) {
        CommandError::Refused(message) => assert!(!message.de.is_empty()),
        other => panic!("{other:?}"),
    }
    // A well-formed archive whose model refers to a missing element.
    let format = Format::new(&[]);
    let good = dir.path().join("good.frato");
    let (mut maker, _) = Fake::session();
    beam(&mut maker, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    run(&mut maker, "file.save", json!({"path": good}));
    let mut document = format.load::<Value>(&good).unwrap().package.document;
    document["model"]["joints"] = json!([{"id": 1, "enabled": true,
        "params": {"trim": {"guest": 1, "guest_end": "end", "host": 77, "host_face": "y_min"}}}]);
    document["model"]["next_joint"] = json!(5);
    let bad = dir.path().join("bad.frato");
    format.save(&bad, &Package::new(document)).unwrap();
    assert!(matches!(
        run_err(&mut session, "file.open", json!({"path": bad})),
        CommandError::Refused(_)
    ));
    assert_eq!(before, fingerprint(&session));
    // A drawing that never had a file needs a name to be saved.
    match run_err(&mut session, "file.save", json!({})) {
        CommandError::NotAvailable(_) => {}
        other => panic!("{other:?}"),
    }
}

/// A band of 100 000 corners that winds round the middle takes more work than all outlines of a file may. It
/// does not keep the drawing shut, and the part is named. An outline that is known to be wrong still does.
#[test]
fn an_outline_too_large_to_check_opens_and_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (mut maker, _) = Fake::session();
    for (at, name) in [(0.0, "Platte"), (5000.0, "Rost")] {
        let panel = json!({"origin": [0, at, 0], "length": 1000, "width": 500, "name": name});
        run(&mut maker, "panel.create", panel);
    }
    let good = dir.path().join("good.frato");
    run(&mut maker, "file.save", json!({"path": good}));
    let format = Format::new(&[]);
    let document = format.load::<Value>(&good).unwrap().package.document;
    let corner = |step: u32, out: f64| {
        let (sin, cos) = (std::f64::consts::TAU / 12.0 * f64::from(step)).sin_cos();
        let radius = 1000.0 + 0.001 * f64::from(step) + out;
        [radius * cos, radius * sin]
    };
    let there = (0..50_000).map(|step| corner(step, 0.0));
    let back = (0..50_000).rev().map(|step| corner(step, 0.005));
    let spiral: Vec<[f64; 2]> = there.chain(back).collect();
    // Its sides cross in the middle, and it still has an area.
    let crossed = json!([[0, 0], [100, 100], [100, 0], [0, 200]]);
    let open = |outline: Value| {
        let mut document = document.clone();
        document["model"]["elements"][1][1]["kind"]["panel"]["outline"]["outer"] = outline;
        let path = dir.path().join("changed.frato");
        format.save(&path, &Package::new(document)).unwrap();
        let (mut session, _) = Fake::session();
        let opened = session.execute("file.open", &json!({"path": path}));
        opened.map(|outcome| (outcome, session.elements().len()))
    };
    let (outcome, count) = open(json!(spiral)).unwrap();
    assert_eq!(count, 2);
    let [note] = outcome.notes.as_slice() else {
        panic!("{:?}", outcome.notes)
    };
    assert!(
        note.de.contains("#2 Rost.") && !note.de.contains("Platte"),
        "{note:?}"
    );
    assert!(matches!(open(crossed), Err(CommandError::Refused(_))));
}

#[test]
fn step_export_writes_every_element_placed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "name": "Pfosten"}),
    );
    beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        80.0,
        100.0,
    );
    let path = dir.path().join("out.step");
    run(&mut session, "file.export_step", json!({"path": path}));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("FAKE-STEP"));
    assert!(text.contains("Pfosten"));
    assert!(text.contains("E2"));
    let ok = |line: &str, volume: f64| {
        let n: f64 = line.rsplit(' ').next().unwrap().parse().unwrap();
        assert!((n - volume).abs() < 1e-6, "{line}");
    };
    ok(text.lines().nth(1).unwrap(), 1000.0 * 80.0 * 200.0);
    ok(text.lines().nth(2).unwrap(), 1000.0 * 80.0 * 100.0);

    // A bolt that the geometry cannot build does not cost the timbers.
    let bolt = json!({"start": [500, 0, 150], "direction": [0, 1, 0]});
    run(&mut session, "fastener.create", bolt);
    let outcome = run(&mut session, "file.export_step", json!({"path": path}));
    let notes: Vec<_> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    assert!(
        matches!(notes.as_slice(), [note] if note.contains("fehlen Bolzen, Schrauben oder Bleche: 1.")),
        "{notes:?}"
    );
    assert_eq!(text, std::fs::read_to_string(&path).unwrap());
}

#[test]
fn an_ifc_file_brings_the_drawing_back_as_beams_and_panels() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    build_truss(&mut session);
    run(
        &mut session,
        "panel.outline",
        json!({"points": [[0, 900, 0], [2000, 900, 0], [2000, 900, 1500], [0, 900, 1500]],
            "holes": [[[500, 900, 500], [900, 900, 500], [900, 900, 900]]], "thickness": 22,
            "name": "Giebelplatte", "material": "OSB/3"}),
    );
    let round = json!({"start": [0, 0, 0], "end": [0, 0, 700], "diameter": 90});
    run(&mut session, "beam.round", round);
    run(&mut session, "list.number", json!({}));
    let path = dir.path().join("dach.ifc");
    let mut export = || {
        run(&mut session, "file.export_ifc", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        let names = text.split('\'').filter(|word| word.len() == 22);
        names.map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(export(), export(), "other programs know the parts again");

    let (mut other, _) = Fake::session();
    let made = run(&mut other, "file.import_ifc", json!({"path": path}));
    assert_eq!((made.created.len(), made.changed.len()), (6, 0));
    let parts = |session: &mut Session| -> Vec<(ElementView, Aabb)> {
        session.wait_idle();
        let place = |item: &SceneItem| {
            let corners = item.mesh.positions.iter();
            Aabb::around(corners.map(|p| item.frame.point_to_world(*p))).unwrap()
        };
        let boxes: Vec<_> = session.scene().items.iter().map(place).collect();
        session.elements().into_iter().zip(boxes).collect()
    };
    let (before, after) = (parts(&mut session), parts(&mut other));
    assert_eq!((before.len(), after.len()), (6, 6));
    for ((a, a_box), (b, b_box)) in before.iter().zip(&after) {
        let words = |v: &ElementView| [v.name.clone(), v.material.clone(), v.group.clone()];
        assert_eq!((a.kind, words(a)), (b.kind, words(b)));
        assert_eq!(a.part_number, b.part_number, "{}", a.name);
        assert!((a_box.min - b_box.min).length() < 1e-3, "{}", a.name);
        assert!((a_box.max - b_box.max).length() < 1e-3, "{}", a.name);
    }
    run(&mut other, "edit.undo", json!({}));
    assert!(other.elements().is_empty(), "reading a file is one step");
}

#[test]
fn lists_say_when_the_numbers_of_the_state_are_ready() {
    let (mut session, _) = Fake::session();
    build_truss(&mut session);
    session.wait_idle();
    assert!(session.lists_ready());
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.move", json!({"by": [1.0, 0.0, 0.0]}));
    assert!(
        !session.lists_ready(),
        "a new state is not ready until polled"
    );
    session.wait_idle();
    assert!(session.lists_ready());
}

/// What is there, with its place.
fn state(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    let scene = session.scene();
    let frames: Vec<_> = scene.items.iter().map(|i| (i.id, i.frame)).collect();
    let drawing = (drawn(session), session.joints());
    (drawing, session.constructions(), frames)
}

/// The parts of the second construction, but not their numbers: sizes in tenths of a millimetre.
fn copy_of(session: &mut Session) -> (Vec<String>, usize) {
    session.wait_idle();
    let own = session.constructions().remove(1).elements;
    let scene = session.scene();
    let tenths = |v: f64| (v * 10.0).round() as i64;
    let mut parts = Vec::new();
    for e in session.elements().iter().filter(|e| own.contains(&e.id)) {
        let frame = scene.items.iter().find(|i| i.id == e.id).unwrap().frame;
        let place = [frame.origin(), frame.x() * 1e3, frame.y() * 1e3];
        let place = place.map(|v| v.to_array().map(tenths));
        let size = [e.length, e.width, e.height].map(tenths);
        parts.push(format!("{} {} {size:?} {place:?}", e.name, e.material));
    }
    parts.sort();
    let joints = session.joints().into_iter();
    let joints = joints.filter(|joint| joint.elements.iter().all(|id| own.contains(id)));
    (parts, joints.count())
}

/// A drawing whose roof or walls another version worked out: the parts are as they were made, but the construction of
/// this `kind` has the values that it has after `rules`, which stand for what this version does in another way. Gives
/// the drawing opened again, and the one in which the rules were changed.
fn aged(mut s: Session, kind: &str, rules: (&str, Value), folder: &Path) -> (Session, Session) {
    let (old, new) = (folder.join("old.frato"), folder.join("new.frato"));
    run(&mut s, "file.save", json!({"path": old}));
    run(&mut s, rules.0, rules.1);
    run(&mut s, "file.save", json!({"path": new}));
    let format = newest();
    let mut document = format.load::<Value>(&old).unwrap().package.document;
    let other = format.load::<Value>(&new).unwrap().package.document;
    let all = document["constructions"].as_array_mut().unwrap();
    for (own, other) in all
        .iter_mut()
        .zip(other["constructions"].as_array().unwrap())
    {
        if own["recipe"]["kind"] == kind {
            own["recipe"] = other["recipe"].clone();
        }
    }
    format.save(&old, &Package::new(document)).unwrap();
    (opened(&old), s)
}

fn opened(path: &Path) -> Session {
    let (mut session, _) = Fake::session();
    run(&mut session, "file.open", json!({"path": path}));
    session
}

/// Where everything is and how it is joined, whatever it is called.
fn places(session: &mut Session) -> impl PartialEq + std::fmt::Debug + use<> {
    session.wait_idle();
    let elements = session.elements().into_iter();
    let sizes: Vec<_> = elements
        .map(|e| (e.id, e.length, e.width, e.height))
        .collect();
    let scene = session.scene();
    let frames: Vec<_> = scene.items.iter().map(|i| (i.id, i.frame)).collect();
    let joints = session.joints().into_iter();
    let joints: Vec<_> = joints.map(|j| (j.id, j.params, j.elements)).collect();
    (sizes, frames, joints)
}

/// A lean-to 4000 deep with 20 degrees. The outer face of the middle purlin was made at 2400, as with 60 %, and
/// this version puts it at 2000: 400 aside and 400 tan 20 = 145.6 lower. New words leave the timbers where they are,
/// also after another way through a file. The first real change moves the purlin and says so, with the posts that
/// stay behind: one with a tenon, one that only stood there, but not the one beside it.
#[test]
fn an_old_roof_moves_only_when_it_changes_and_says_what_stays_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let outline = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    let shed = json!({"outline": outline, "shape": "shed", "pitch": 20_f64.to_radians(),
        "height": 2500, "high_overhang": 800});
    run(&mut s, "roof.create", shed);
    run(&mut s, "roof.frame", json!({"middle_purlins": "60%"}));
    let purlin = |s: &Session| {
        let mut all = s.elements().into_iter();
        let id = all.find(|e| e.name == "Mittelpfette").unwrap().id;
        let place = s.place(id).unwrap();
        (id, place.low)
    };
    let (carried, [_, y, under]) = purlin(&s);
    assert!((y - 2400.0).abs() < 1e-6, "{y}");
    let mut posts = Vec::new();
    for (x, y) in [(1000.0, 2400.0), (3000.0, 2400.0), (4000.0, 2700.0)] {
        let post = json!({"start": [x, y, 0], "end": [x, y, under], "width": 140, "height": 140,
            "up": [0, 1, 0], "name": "Pfosten"});
        posts.push(made(&run(&mut s, "beam.create", post), "element"));
    }
    let tenon = json!({"guest": posts[0], "host": carried, "thickness": 40, "width": 80, "length": 60, "tenon_direction": "axis"});
    run(&mut s, "joint.tenon", tenon);

    let (mut t, _) = aged(
        s,
        "roof",
        ("roof.frame", json!({"middle_purlins": "50%"})),
        dir.path(),
    );
    let before = places(&mut t);
    let is_said =
        |outcome: &Outcome, words: &str| outcome.notes.iter().any(|n| n.de.contains(words));
    let words = [
        ("roof.edit", json!({"name": "Anbau"})),
        ("roof.frame", json!({"material": "GL24h"})),
        ("roof.edit", json!({"language": "en"})),
        (
            "edit.attributes",
            json!({"elements": [carried], "colour": "#ff0000", "comment": "x"}),
        ),
    ];
    for (command, params) in words {
        let outcome = run(&mut t, command, params);
        assert!(!is_said(&outcome, "Version"), "{command}: {outcome:?}");
        assert_eq!(places(&mut t), before, "{command}");
    }
    let again = dir.path().join("again.frato");
    run(&mut t, "file.save", json!({"path": again}));
    let mut t = opened(&again);
    run(&mut t, "roof.edit", json!({"name": "Schuppen"}));
    assert_eq!(places(&mut t), before);
    let own = t.elements().into_iter().find(|e| e.id == carried).unwrap();
    let own = (own.name, own.group, own.material);
    let expected = ["Middle purlin", "Schuppen", "GL24h"].map(str::to_owned);
    assert_eq!(own, expected.clone().into());

    let outcome = run(&mut t, "roof.frame", json!({"spacing": 700}));
    let gone = format!("#{carried} Middle purlin (400 mm zur Seite, 145,6 mm nach unten)");
    assert!(is_said(&outcome, &gone), "{outcome:?}");
    let left = format!("darunter: #{} Pfosten, #{} Pfosten.", posts[0], posts[1]);
    assert!(is_said(&outcome, &left), "{outcome:?}");
    assert!((purlin_y(&t, carried) - 2000.0).abs() < 1e-6);
    // Now it is as this version makes it.
    let outcome = run(&mut t, "roof.frame", json!({"spacing": 650}));
    assert!(!is_said(&outcome, "anderen Version"), "{outcome:?}");
}

/// At 23 degrees version 0.7.0 lost the last grid place on both sides: 4440 to 4600 is just two rafter widths.
/// The same 17 timbers can also be the result of taking two out by hand.
#[test]
fn rafters_missing_from_an_older_roof_are_named_when_they_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roof.frato");
    let (mut s, _) = Fake::session();
    let (sin, cos) = 23_f64.to_radians().sin_cos();
    let outline = [(0., 0.), (4240., 0.), (4240., 2200.), (0., 2200.)]
        .map(|(x, y)| [80000. + x * cos - y * sin, -80000. + x * sin + y * cos, 0.]);
    let roof =
        json!({"outline": outline, "height": 2700, "pitch": 35_f64.to_radians(), "verge": 400});
    run(&mut s, "roof.create", roof);
    run(
        &mut s,
        "roof.frame",
        json!({"spacing": 800, "spacing_from": "left"}),
    );
    assert_eq!(s.elements().len(), 19);
    let format = newest();
    let save = |s: &mut Session| {
        run(s, "file.save", json!({"path": path}));
        format.load::<Value>(&path).unwrap().package.document
    };
    let parts = &save(&mut s)["constructions"][0]["made"]["parts"];
    let lost = [1, 3].map(|side| parts[format!("r1/s{side}/rafter/1.6")].as_u64().unwrap());
    run(&mut s, "edit.delete", json!({"elements": lost}));
    let ids: Vec<_> = s.elements().into_iter().map(|e| e.id).collect();
    assert_eq!(ids.len(), 17);
    let deleted = save(&mut s);
    let mut old = deleted.clone();
    let made = old["constructions"][0]["made"].as_object_mut().unwrap();
    made.remove("deleted");
    made.remove("deleted_joints");

    let by = json!({"elements": ids, "by": [8000, 0, 0]});
    for (command, args, drawing, total, added) in [
        ("roof.edit", json!({"overhang": 510}), &old, 19, 2),
        ("modify.move", by.clone(), &old, 19, 2),
        ("modify.copy", by.clone(), &old, 36, 2),
        ("modify.move", by.clone(), &deleted, 17, 0),
        ("modify.copy", by, &deleted, 34, 0),
    ] {
        format.save(&path, &Package::new(drawing.clone())).unwrap();
        let mut t = opened(&path);
        let before = places(&mut t);
        assert_eq!(t.elements().len(), 17);
        for (word, args) in [
            ("roof.edit", json!({"name": "Haus"})),
            ("roof.frame", json!({"material": "GL24h"})),
        ] {
            let done = run(&mut t, word, args);
            assert!(
                !done.notes.iter().any(|note| note.de.contains("Version")),
                "{done:?}"
            );
            assert_eq!(places(&mut t), before);
        }
        save(&mut t);
        let mut t = opened(&path);
        let done = run(&mut t, command, args);
        let all = t.elements();
        assert_eq!(all.len(), total, "{command}: {done:?}");
        let notes: Vec<_> = done
            .notes
            .iter()
            .filter(|n| n.de.contains("anderen Version"))
            .collect();
        assert_eq!(notes.len(), usize::from(added > 0), "{command}: {done:?}");
        if let Some(note) = notes.first() {
            let new = all
                .iter()
                .filter(|e| !ids.contains(&e.id) && e.name == "Sparren");
            let named = new.filter(|e| {
                let name = format!("#{} Sparren", e.id);
                note.en.contains(&name) && note.de.contains(&name)
            });
            assert_eq!(named.count(), added, "{command}: {note:?}");
        }
    }
}

/// Drawings that version 0.2.0 saved. The finished parts are compared, not their axes: whoever saws the timbers again
/// has to know of another length or another cut as well. What the change itself makes of the others is not named.
///
/// The hip over a skew outline ended #3 at 6384.330, this version ends it at 6386.657 as its mirror image #2: 2.3 longer.
/// An overhang of 600 instead of 500 makes every rafter longer, too, and no other one is named for that.
/// The ridge of 35 and 40 degrees had a mitre, which leans by 2.5 degrees over the flatter side, and a plumb cut: that took
/// a wedge of 200 / cos 35 sin 2.5 = 10.6 from the lower edge of its twelve rafters, which are as long as they were.
#[test]
fn a_drawing_of_0_2_0_names_what_is_sawn_in_another_way() {
    let cases = [
        (
            "hip",
            "roof.edit",
            json!({"roof": 1, "verge": 477}),
            "anders: #3 Gratsparren (2,3 mm länger).",
        ),
        (
            "hip",
            "roof.edit",
            json!({"roof": 1, "overhang": 600}),
            "anders: #3 Gratsparren (2,3 mm länger).",
        ),
        (
            "ridge",
            "roof.edit",
            json!({"roof": 1, "verge": 477}),
            "#9 Sparren (anders geschnitten), #10 Sparren (anders geschnitten), 2 weitere.",
        ),
    ];
    for (name, command, params, named) in cases {
        let file = format!("tests/made_frato/{name}_0_2_0.frato");
        let mut s = opened(&Path::new(env!("CARGO_MANIFEST_DIR")).join(file));
        let before = places(&mut s);
        run(&mut s, "roof.edit", json!({"roof": 1, "name": "Haupthaus"}));
        assert_eq!(places(&mut s), before, "{name}");
        let outcome = run(&mut s, command, params);
        let notes = outcome
            .notes
            .iter()
            .filter(|n| n.de.contains("anderen Version"));
        let notes: Vec<&str> = notes.map(|note| note.de.as_str()).collect();
        assert!(
            matches!(notes[..], [note] if note.ends_with(named)),
            "{name}: {notes:?}"
        );
        // They are as this version makes them now.
        let outcome = run(&mut s, "roof.edit", json!({"roof": 1, "overhang": 550}));
        assert!(
            !outcome.notes.iter().any(|n| n.de.contains("Version")),
            "{outcome:?}"
        );
    }
}

/// A stair of 0.2.0 with a remark on riser 9 (#32), which this version puts 10 lower, and something on three strings that a
/// straight stair does not have. A file of 0.2.0 does not say that a remark is by hand.
#[test]
fn what_is_written_on_a_part_of_0_2_0_stays_or_is_named() {
    let file = "tests/made_frato/remarks_0_2_0.frato";
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
    let dir = tempfile::tempdir().unwrap();
    let remarks = |s: &Session| -> Vec<(u64, String)> {
        let parts = s.elements().into_iter().filter(|e| !e.comment.is_empty());
        parts.map(|e| (e.id, e.comment)).collect()
    };
    let on = |id: u64, text: &str| (id, text.to_owned());
    let wider = ("stair.edit", json!({"stair": 1, "width": 901}));
    let all: Vec<u64> = (1..=38).collect();
    let ways = [
        ("a value", vec![wider.clone()]),
        ("saved between", vec![("save", json!({})), wider]),
        (
            "rules",
            vec![(
                "construction.reset",
                json!({"construction": 1, "rules": true}),
            )],
        ),
        (
            "moved",
            vec![("modify.move", json!({"elements": all, "by": [100, 0, 0]}))],
        ),
    ];
    for (way, steps) in ways {
        let mut s = opened(&file);
        for (command, params) in steps {
            if command == "save" {
                let path = dir.path().join("between.frato");
                run(&mut s, "file.save", json!({"path": path}));
                s = opened(&path);
            } else {
                run(&mut s, command, params);
            }
        }
        assert_eq!(remarks(&s), [on(2, "Astloch"), on(32, "Muster")], "{way}");
    }

    let mut s = opened(&file);
    run(
        &mut s,
        "modify.copy",
        json!({"elements": all, "by": [0, 9000, 0]}),
    );
    let copied = remarks(&s).into_iter().filter(|(id, _)| *id > 38);
    let copied: Vec<String> = copied.map(|(_, text)| text).collect();
    assert_eq!(copied, ["Astloch", "Muster"]);

    let mut s = opened(&file);
    let done = run(
        &mut s,
        "stair.edit",
        json!({"stair": 1, "form": "straight"}),
    );
    let gone = "Von Hand geändert, aber nicht mehr nötig und entfernt: #2 Wange links (Bemerkung „Astloch“), \
        #5 Wange rechts (Nummer von Hand: 777), #3 Wange links (Lager „Regal 4“)";
    assert!(done.notes.iter().any(|note| note.de == gone), "{done:?}");
    assert_eq!(remarks(&s), [on(32, "Muster")]);

    // Eight fields with 70 letters are named with 60 each, almost 600 letters for a part. After three of them 1500 are
    // reached, and the other 35 of 38 are counted.
    let mut s = opened(&file);
    for n in 1..=8 {
        let (key, title) = (format!("f{n}"), format!("Feld {n}"));
        run(
            &mut s,
            "field.set",
            json!({"key": key, "title_en": title, "title_de": title}),
        );
        let value = json!({"elements": all, "key": key, "value": "x".repeat(70)});
        run(&mut s, "field.value", value);
    }
    let done = run(&mut s, "stair.delete", json!({"stair": 1}));
    let mut notes = done.notes.iter().map(|note| note.de.as_str());
    let begins = "Von Hand geändert und mit gelöscht: #";
    let note = notes.find(|note| note.starts_with(begins)).unwrap();
    let short = format!("„{}…“", "x".repeat(60));
    assert_eq!(note.matches(&short).count(), 3 * 8, "{note}");
    assert!(note.ends_with(", 35 weitere"), "{note}");
}

/// Up to 0.4.0 a remark said which joists need hangers. When the floor changes the steel comes and the remark goes, but
/// not what somebody wrote. Which remarks the recipe wrote, a file of 0.2.0 does not say.
#[test]
fn an_older_floor_gets_its_hangers_and_a_remark_by_hand_stays() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    let (mut s, _) = Fake::session();
    let outline = json!([
        [0, 0, 2500],
        [8000, 0, 2500],
        [8000, 5000, 2500],
        [0, 5000, 2500]
    ]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    let stairs = json!({"from": [3000, 1000, 0], "to": [4000, 4000, 0]});
    run(&mut s, "floor.opening", stairs);
    run(&mut s, "file.save", json!({"path": path}));

    let format = newest();
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    document["constructions"][0]["recipe"]
        .as_object_mut()
        .unwrap()
        .remove("trimmer_joint");
    let mut hung: BTreeMap<u64, usize> = BTreeMap::new();
    for joint in document["model"]["joints"].as_array().unwrap() {
        *hung
            .entry(joint["params"]["hanger"]["guest"].as_u64().unwrap())
            .or_default() += 1;
    }
    assert_eq!(hung.values().sum::<usize>(), 8);
    let by_hand = *hung.keys().next().unwrap();
    document["model"]["joints"] = json!([]);
    let own = document["constructions"][0].as_object_mut().unwrap();
    assert!(
        own["made"]
            .as_object_mut()
            .unwrap()
            .remove("joints")
            .is_some()
    );
    let mut parts = json!({});
    let made = document["constructions"][0]["made"]["parts"].clone();
    for pair in document["model"]["elements"].as_array_mut().unwrap() {
        let id = pair[0].as_u64().unwrap();
        let Some(count) = hung.get(&id) else { continue };
        let element = &mut pair[1];
        let remark = match count {
            1 => "1 Balkenschuh 80 × 240",
            _ => "2 Balkenschuhe 80 × 240",
        };
        element["attributes"]["comment"] = json!(remark);
        if id == by_hand {
            let mut keys = made.as_object().unwrap().iter();
            let (key, _) = keys.find(|(_, own)| **own == json!(id)).unwrap();
            parts[key] = element.clone();
            element["attributes"]["comment"] = json!("Sichtholz");
        }
    }

    let remarks = |s: &Session| {
        let mut all: Vec<String> = s.elements().into_iter().map(|e| e.comment).collect();
        all.retain(|text| !text.is_empty());
        all
    };
    // As 0.4.0 wrote it, as 0.2.0 did, and as a damaged file can have it: remarks are noted, but not for which parts.
    let notes = [
        json!({"remarks": true, "parts": parts}),
        json!({}),
        json!({"remarks": true}),
        json!({"remarks": true, "parts": [1, 2]}),
        json!({"remarks": null, "parts": {}}),
    ];
    for note in notes {
        let mut document = document.clone();
        document["constructions"][0]["by_hand"] = note.clone();
        newest().save(&path, &Package::new(document)).unwrap();
        let mut t = opened(&path);
        // Opened and called something else it stays as it was.
        run(&mut t, "floor.edit", json!({"floor": 1, "name": "Neu"}));
        assert_eq!(
            (remarks(&t).len(), t.joints().len()),
            (hung.len(), 0),
            "{note}"
        );
        let done = run(&mut t, "floor.edit", json!({"floor": 1, "height": 2700}));
        assert_eq!(remarks(&t), ["Sichtholz"], "{note}: {done:?}");
        assert_eq!(t.joints().len(), 8, "{note}");
    }
}

/// What only this version makes is named too, whether the other parts are as they were (a nogging between studs) or not (a
/// second plate, under which the studs are shorter). The next change has nothing to say about it.
#[test]
fn parts_that_the_older_version_did_not_make_are_named() {
    let cases = [
        (
            json!({"noggings": "1200"}),
            "nicht gemacht hat",
            "deshalb neu",
        ),
        (
            json!({"top_plates": 2}),
            "geschnitten hat",
            "Neu aus demselben Grund",
        ),
    ];
    for (rules, before, says) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (mut s, _) = Fake::session();
        let wall = json!({"start": [0, 0, 0], "end": [2000, 0, 0], "layers": "ständer 160 C24"});
        run(&mut s, "wall.create", wall);
        run(&mut s, "wall.frame", json!({"top_plates": 1}));
        let (mut t, _) = aged(s, "walls", ("wall.frame", rules), dir.path());
        let known: Vec<u64> = t.elements().into_iter().map(|own| own.id).collect();
        let done = run(&mut t, "wall.edit", json!({"wall": 1, "height": 2700}));
        let new = t.elements().into_iter();
        let new = new.filter(|own| !known.contains(&own.id));
        let new: Vec<String> = new.map(|own| format!("#{} {}", own.id, own.name)).collect();
        assert!(!new.is_empty());
        let ends = format!("{says}: {}.", new.join(", "));
        let notes = done.notes.iter().map(|note| note.de.as_str());
        let mut notes = notes.filter(|note| note.contains("anderen Version"));
        let note = notes.next().unwrap();
        assert!(note.contains(before) && note.ends_with(&ends), "{note}");
        let done = run(&mut t, "wall.edit", json!({"wall": 1, "height": 2800}));
        assert!(
            !done.notes.iter().any(|own| own.de.contains("Version")),
            "{done:?}"
        );
    }
}

fn purlin_y(session: &Session, id: u64) -> f64 {
    session.place(id).unwrap().low[1]
}

/// Walls up to an old roof: with other words both stay as they are, though this version makes the ridge purlin
/// lower. When one of the walls changes, the roof and the wall at its other end are worked out anew too: all of it
/// is what it is in the drawing that had these rules, and the note names what it makes of the walls, too.
#[test]
fn an_old_roof_and_the_walls_that_end_at_it_stay_together() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let corners = [
        [0, 0, 0],
        [8000, 0, 0],
        [8000, 6000, 0],
        [0, 6000, 0],
        [0, 0, 0],
    ];
    for ends in corners.windows(2) {
        let wall = json!({"start": ends[0], "end": ends[1], "build_up": "frame", "side": "left"});
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "roof.create", json!({"pitch": 0.7}));
    let (mut t, mut s) = aged(
        s,
        "roof",
        ("roof.frame", json!({"ridge_height": 200})),
        dir.path(),
    );
    let before = places(&mut t);
    assert_ne!(before, places(&mut s));
    for (command, params) in [
        ("roof.edit", json!({"name": "Haupthaus"})),
        ("wall.edit", json!({"wall": 2, "name": "Giebel"})),
    ] {
        run(&mut t, command, params);
        assert_eq!(places(&mut t), before, "{command}");
    }
    let height = json!({"wall": 2, "height": 2400});
    run(&mut s, "wall.edit", height.clone());
    let outcome = run(&mut t, "wall.edit", height);
    assert_eq!(places(&mut t), places(&mut s));
    // The purlin is 200 high instead of 240, so the post under each of its ends is 40 longer.
    let notes = outcome.notes.iter();
    let posts = notes.map(|note| note.de.matches("Pfosten (40 mm länger)").count());
    assert_eq!(posts.sum::<usize>(), 2, "{outcome:?}");
}

/// Insulation of 300 between joists of 240, which no edit takes any more: said once when the file is opened, and by the
/// check. With 240 there is nothing to say.
#[test]
fn an_older_floor_with_more_between_its_joists_than_goes_in_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    let (mut s, _) = Fake::session();
    let outline = json!([
        [0, 0, 2500],
        [4000, 0, 2500],
        [4000, 3000, 2500],
        [0, 3000, 2500]
    ]);
    run(
        &mut s,
        "floor.create",
        json!({"outline": outline, "joist_height": 240}),
    );
    let between = json!({"floor": 1, "between": "insulation 240 Mineral wool 035"});
    run(&mut s, "floor.frame", between);
    run(&mut s, "file.save", json!({"path": path}));
    for (thickness, words) in [(240.0, ""), (300.0, "300 mm"), (240.25, "240,25 mm")] {
        let count = usize::from(!words.is_empty());
        let mut document = newest().load::<Value>(&path).unwrap().package.document;
        document["constructions"][0]["recipe"]["between"][0]["thickness"] = json!(thickness);
        newest().save(&path, &Package::new(document)).unwrap();
        let (mut s, _) = Fake::session();
        let done = run(&mut s, "file.open", json!({"path": path}));
        let words = format!("{words} hoch, die Balken nur 240 mm");
        let said = done.notes.iter().filter(|note| note.de.contains(&words));
        assert_eq!(said.count(), count, "{done:?}");
        // A check of other parts says nothing of the floor.
        let own: Vec<u64> = s.elements().into_iter().map(|own| own.id).collect();
        let post =
            json!({"start": [9000, 0, 0], "end": [9000, 0, 2500], "width": 80, "height": 80});
        let post = [made(&run(&mut s, "beam.create", post), "element")];
        for (scope, count) in [
            (json!({}), count),
            (json!({"elements": own}), count),
            (json!({"elements": post}), 0),
        ] {
            let check = run(&mut s, "model.check", scope);
            let findings = check.value["findings"].as_array().unwrap().iter();
            let said = findings.filter(|own| own.to_string().contains(&words));
            assert_eq!(said.count(), count, "{check:?}");
        }
    }
}

/// Six walls in a row, made with two top plates, where this version puts one: every part but the bottom plate is
/// another one. A new name, a remark on a window and a value that was there already work nothing out anew. When the
/// second wall gets higher, it is made anew with the two whose corners it touches, and the note counts their parts.
/// The other three stay.
#[test]
fn old_walls_are_worked_out_anew_only_where_one_changes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let corners = [
        [0, 0, 0],
        [6000, 0, 0],
        [6000, 4000, 0],
        [12_000, 4000, 0],
        [12_000, 8000, 0],
        [18_000, 8000, 0],
        [18_000, 12_000, 0],
    ];
    for ends in corners.windows(2) {
        let wall = json!({"start": ends[0], "end": ends[1], "build_up": "frame", "side": "left"});
        run(&mut s, "wall.create", wall);
    }
    let window = json!({"at": [9000, 4000, 1500], "width": 1000, "height": 1000});
    run(&mut s, "windows.create", window);
    let rules = ("wall.frame", json!({"top_plates": 1}));
    let (mut t, mut s) = aged(s, "walls", rules, dir.path());
    let before = places(&mut t);
    assert_ne!(before, places(&mut s));
    for (command, params) in [
        ("wall.edit", json!({"wall": 5, "name": "Giebel"})),
        ("windows.edit", json!({"remark": "Milchglas"})),
        ("wall.frame", json!({"wall": 4, "spacing": 625})),
    ] {
        let outcome = run(&mut t, command, params);
        assert!(!says_version(&outcome), "{command}: {outcome:?}");
        assert_eq!(places(&mut t), before, "{command}");
    }

    let of = |session: &mut Session, meant: std::ops::RangeInclusive<u32>| {
        session.wait_idle();
        let parts = session.elements().into_iter();
        let parts = parts.filter(|e| meant.clone().any(|n| e.group == format!("Wand {n}")));
        let parts = parts.map(|e| (e.id, e.length, session.place(e.id).unwrap().low));
        parts.collect::<Vec<_>>()
    };
    let (own, rest) = (of(&mut t, 1..=3), of(&mut t, 4..=6));
    let counts = [1, 2].map(|n| of(&mut t, n..=n).len() - 1);
    assert!(own.len() > 20 && rest.len() > 10);
    let mut said = Vec::new();
    for session in [&mut s, &mut t] {
        let higher = json!({"wall": 2, "height": 2800});
        said = run(session, "wall.edit", higher).notes;
    }
    assert_eq!(of(&mut t, 1..=3), of(&mut s, 1..=3));
    assert_eq!(of(&mut t, 4..=6), rest);
    // The third wall has the window, around which some timbers are the same.
    let [a, b] = counts;
    let expected = format!("Wand 1 ({a} Teile), Wand 2 ({b} Teile), Wand 3 (");
    assert!(
        said.iter()
            .any(|note| note.de.contains(&expected) && !note.de.contains("Wand 4")),
        "{expected}: {said:?}"
    );
    // They are as old as before after a way through a file, and follow when their turn comes.
    let again = dir.path().join("again.frato");
    run(&mut t, "file.save", json!({"path": again}));
    let mut t = opened(&again);
    assert_eq!(of(&mut t, 4..=6), rest);
    for session in [&mut s, &mut t] {
        run(session, "wall.edit", json!({"wall": 5, "height": 2800}));
    }
    assert_eq!(of(&mut t, 1..=4), of(&mut s, 1..=4));
}

/// In the old drawing the third wall ran through over the second one, and by the rules of today it is the other way
/// round, at both ends of the second. The first wall changes, and the second one goes along: then the third would lie in
/// it, and goes along too.
#[test]
fn an_old_wall_that_would_clash_goes_along() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    for ends in [
        [[0, 0, 0], [6000, 0, 0]],
        [[6000, 0, 0], [6000, 4000, 0]],
        [[6000, 4000, 0], [0, 4000, 0]],
        [[0, 4000, 0], [0, 200, 0]],
    ] {
        let wall = json!({"start": ends[0], "end": ends[1], "build_up": "frame", "side": "right"});
        run(&mut s, "wall.create", wall);
    }
    run(
        &mut s,
        "wall.edit",
        json!({"wall": 3, "runs_through": true}),
    );
    let rules = ("wall.edit", json!({"wall": 2, "runs_through": true}));
    let (mut t, mut s) = aged(s, "walls", rules, dir.path());
    assert_ne!(places(&mut t), places(&mut s));
    let higher = json!({"wall": 1, "height": 2800});
    let said = run(&mut t, "wall.edit", higher.clone()).notes;
    run(&mut s, "wall.edit", higher);
    assert_eq!(places(&mut t), places(&mut s));
    let named = |wall: &str| {
        said.iter()
            .any(|note| note.de.contains(wall) && note.de.contains("heutigen Regeln"))
    };
    assert_eq!(
        ["Wand 1 (", "Wand 2 (", "Wand 3 (", "Wand 4 ("].map(named),
        [true, true, true, false],
        "{said:?}"
    );
}

fn says_version(outcome: &Outcome) -> bool {
    let mut notes = outcome.notes.iter();
    notes.any(|note| note.de.contains("anderen Version"))
}

// Another version of the program may give other parts for the same values. Such a file is made here: its
// parts were worked out with the old rules, and then it gets the values of a drawing in which the rules
// were changed. Opening it changes nothing. After the next change the parts are what they are in the
// drawing that had these rules before: those that nobody touched follow, those that only the old rules
// make go, and what was done by hand stays: a material, a place, a length, a joint, a part deleted.
#[test]
fn parts_of_another_version_follow_unless_they_were_changed_by_hand() {
    let outline = json!([
        [0, 0, 2600],
        [6000, 0, 2600],
        [6000, 5000, 2600],
        [0, 5000, 2600]
    ]);
    // What makes it, the parts to work on, what the new rules do without, the new rules, the change.
    type Step = (&'static str, Value);
    let cases: [([Step; 2], &str, &str, Step, Step); 3] = [
        (
            [
                (
                    "wall.create",
                    json!({"start": [0, 0, 0], "end": [4000, 3000, 0]}),
                ),
                ("wall.opening", json!({"at": [2000, 1500, 0]})),
            ],
            "Ständer",
            "Rähm",
            (
                "wall.frame",
                json!({"wall": 1, "top_plates": 1, "stud_width": 80}),
            ),
            ("wall.edit", json!({"wall": 1, "height": 2700})),
        ),
        (
            [
                ("roof.create", json!({"outline": outline, "pitch": 0.7})),
                ("roof.frame", json!({"middle_purlins": "50%"})),
            ],
            "Sparren",
            "Mittelpfette",
            (
                "roof.frame",
                json!({"middle_purlins": "", "rafter_height": 180, "birdsmouth": 30}),
            ),
            ("roof.edit", json!({"pitch": 0.8})),
        ),
        (
            [
                ("floor.create", json!({"outline": outline})),
                ("floor.opening", json!({"at": [3500, 2500, 0]})),
            ],
            "Deckenbalken",
            "Beplankung oben",
            (
                "floor.frame",
                json!({"above": "ohne", "joist_width": 100, "header_width": 90}),
            ),
            ("floor.frame", json!({"joist_height": 200})),
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let save = |session: &mut Session, path: &Path| {
        run(session, "file.save", json!({"path": path}));
    };
    let open = |path: &Path| {
        let (mut session, _) = Fake::session();
        let outcome = run(&mut session, "file.open", json!({"path": path}));
        assert!(outcome.notes.is_empty(), "{outcome:?}");
        session
    };
    let format = newest();
    let read = |path: &Path| format.load::<Value>(path).unwrap().package.document;
    let write = |path: &Path, document: &Value| {
        format.save(path, &Package::new(document.clone())).unwrap();
    };
    for (make, name, goes, rules, change) in cases {
        let (mut s, _) = Fake::session();
        let to = |session: &mut Session, step: &Step| {
            run(session, step.0, step.1.clone());
        };
        make.iter().for_each(|step| to(&mut s, step));
        let (untouched, old) = (path("untouched.frato"), path("old.frato"));
        save(&mut s, &untouched);
        let mut noted = read(&untouched)["constructions"][0]["by_hand"].clone();
        // The elements are always there.
        assert!(noted["elements"].is_array(), "{name}");
        noted.as_object_mut().unwrap().remove("elements");
        assert_eq!(noted, json!({}), "{name}");

        let called = |name: &str| -> Vec<u64> {
            let all = s.elements().into_iter().filter(|e| e.name == name);
            all.map(|e| e.id).collect()
        };
        let parts = called(name);
        let lost = *called(goes).last().unwrap();
        let by_hand = [
            ("edit.attributes", json!({"material": "GL24h"})),
            ("modify.move", json!({"by": [40, 0, 0]})),
            ("modify.length", json!({"by": -100, "end": "end"})),
            ("edit.delete", json!({})),
            ("edit.attributes", json!({"material": "Eiche"})),
        ];
        let touched = parts[1..5].iter().chain([&lost]);
        for ((command, mut params), part) in by_hand.into_iter().zip(touched) {
            params["elements"] = json!([part]);
            run(&mut s, command, params);
        }
        let mut seats = s.joints().into_iter();
        let seat = seats.rfind(|joint| joint.edit_command == "joint.birdsmouth");
        if let Some(joint) = &seat {
            let deeper = json!({"joint": joint.id, "params": {"depth": 45}});
            run(&mut s, "joint.edit", deeper);
        }
        save(&mut s, &old);
        let mut document = read(&old);
        let noted = document["constructions"][0]["by_hand"].clone();
        assert_eq!(noted["parts"].as_object().unwrap().len(), 4, "{name}");
        let joints = noted["joints"].as_object().map_or(0, |list| list.len());
        assert_eq!(joints, seat.iter().count(), "{name}");

        let before = drawn(&s);
        to(&mut s, &rules);
        let new = path("new.frato");
        save(&mut s, &new);
        document["constructions"][0]["recipe"] = read(&new)["constructions"][0]["recipe"].clone();
        write(&old, &document);

        // Opened, saved and opened again. One step back and it is as old as before.
        let mut t = open(&old);
        assert_eq!(drawn(&t), before, "{name}");
        save(&mut t, &old);
        let mut t = open(&old);
        to(&mut s, &change);
        let size = |session: &Session| {
            let mut all = session.elements().into_iter();
            let part = all.find(|e| e.id == parts[0]).unwrap();
            (part.width, part.height)
        };
        let (old_size, new_size) = (size(&t), size(&s));
        assert_ne!(old_size, new_size, "{name}");
        for undo in [false, true] {
            if undo {
                run(&mut t, "edit.undo", json!({}));
            }
            let outcome = run(&mut t, change.0, change.1.clone());
            let gone = format!("nicht mehr nötig und entfernt: #{lost} {goes}");
            let notes = &outcome.notes;
            assert!(notes.iter().any(|n| n.de.contains(&gone)), "{notes:?}");
            assert_eq!(state(&mut t), state(&mut s), "{name}");
        }

        // A new name alone moves nothing, what was done by hand included, and is no reason to forget what the old
        // version made.
        let mut t = open(&old);
        let there = places(&mut t);
        let rename = change.0.replace("frame", "edit");
        let number = rename.split('.').next().unwrap();
        run(&mut t, &rename, json!({number: 1, "name": "Neu"}));
        assert_eq!(places(&mut t), there, "{name}");
        let named = path("named.frato");
        save(&mut t, &named);
        let (mut t, _) = Fake::session();
        run(&mut t, "file.open", json!({"path": named}));
        to(&mut t, &change);
        assert_eq!(places(&mut t), places(&mut s), "{name}");

        // A copy is made as the program makes it today.
        run(&mut s, "edit.undo", json!({}));
        let mut t = open(&old);
        for session in [&mut s, &mut t] {
            let all = session.constructions().remove(0).elements;
            let far = json!({"elements": all, "by": [0, 20_000, 0]});
            run(session, "modify.copy", far);
        }
        assert_eq!(copy_of(&mut t), copy_of(&mut s), "{name}");

        // Without the note, as in the first files, every part that differs counts as changed by hand. One
        // that cannot be read says so of its part alone.
        let key = noted["parts"].as_object().unwrap().keys().next().unwrap();
        let mut far = noted["parts"][key].clone();
        far["frame"]["origin"] = json!([1.7e308, 1.7e308, 0]);
        for (note, size_then) in [
            (json!(null), old_size),
            (json!("x"), old_size),
            (json!({"parts": 5, "joints": [1]}), new_size),
            (json!({"parts": {key: 5}, "joints": {"x": {}}}), new_size),
            (json!({"parts": {key: far}}), new_size),
        ] {
            document["constructions"][0]["by_hand"] = note.clone();
            write(&old, &document);
            let mut t = opened(&old);
            to(&mut t, &change);
            assert_eq!(size(&t), size_then, "{name}: {note}");
        }
    }
}
