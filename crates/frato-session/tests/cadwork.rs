//! A cadwork file made by hand, opened and worked on with the real kernel.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;
mod made3d;

use std::f64::consts::PI;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, ElementKind, ListRow};
use frato_geom::{Aabb, DVec3};
use frato_io_native::Format;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// 200 x 100 x 50 and a hole of 20 in diameter through the 50.
const BLOCK: f64 = 1_000_000.0;
const DRILLED: f64 = BLOCK - PI * 5000.0;

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn opened(folder: &tempfile::TempDir) -> Session {
    let mut session = real();
    let path = made3d::write(folder.path());
    run(&mut session, "file.open", json!({"path": path}));
    session
}

/// Quantity, volume each in mm3 and mass each in kg of every row of the part list.
fn rows(session: &Session) -> Vec<(i64, f64, f64)> {
    let table = session.list("production", None).unwrap();
    let place = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
    let number = |cell: &Cell| match cell {
        Cell::Number { value, .. } => *value,
        other => panic!("{other:?}"),
    };
    let row = |row: &ListRow| {
        let Cell::Integer(quantity) = row.cells[place("count")] else {
            panic!("{row:?}");
        };
        let volume = number(&row.cells[place("volume_each")]) * 1e9;
        (quantity, volume, number(&row.cells[place("weight_each")]))
    };
    table.rows.iter().map(row).collect()
}

/// Whether the list has a row of that many parts with that volume, to the cubic centimetre.
fn lists(session: &Session, quantity: i64, volume: f64) -> bool {
    let rows = rows(session);
    let found = rows
        .iter()
        .any(|row| row.0 == quantity && (row.1 - volume).abs() < 1000.0);
    if !found {
        eprintln!("{quantity} x {volume} not in {rows:?}");
    }
    found
}

#[test]
fn a_cadwork_file_becomes_a_drawing() {
    let dir = tempfile::tempdir().unwrap();
    let path = made3d::write(dir.path());
    let mut session = real();
    let outcome = run(&mut session, "file.open", json!({"path": path}));
    let kinds = [ElementKind::Beam, ElementKind::Body, ElementKind::Body];
    let views = session.elements();
    assert_eq!(views.len(), 7);
    for (view, (id, kind, visible, number)) in views.iter().zip([
        (1, kinds[0], true, None),
        (2, kinds[1], false, Some(7)),
        (3, kinds[2], true, Some(7)),
        // Its shape is missing, so it is the timber as the database gives it.
        (4, ElementKind::Beam, true, None),
        (5, ElementKind::Body, true, None),
        (6, ElementKind::Body, true, None),
        // The envelope of a wall with a part of its own.
        (7, ElementKind::Body, false, None),
    ]) {
        assert_eq!((view.id, view.kind, view.visible), (id, kind, visible));
        assert_eq!(view.part_number, number, "{id}");
        assert_eq!(
            (view.name.as_str(), view.material.as_str()),
            ("Klotz", "Fichte")
        );
        let size = [view.length, view.width, view.height];
        let [length, width, height] = size;
        match id {
            4 => assert_eq!(size, [3000.0, 80.0, 200.0]),
            // One corner sticks out of the timber, so the box around it counts.
            6 => assert_eq!(size, [201.0, 100.0, 50.0]),
            _ => assert_eq!((length, width, height), (200.0, 100.0, 50.0), "{id}"),
        }
    }
    let made = json!({"source": "cadwork 30.0", "beams": 2, "panels": 0, "bodies": 4,
        "surfaces": 1, "cut_beams": 0, "assemblies": 1, "hidden": 2, "fasteners": 0, "bores": 0});
    assert_eq!(outcome.value, made);
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    assert_eq!(
        notes,
        [
            "Aus cadwork 30.0: 2 Balken und 5 Körper.",
            "Ausgeblendet: 1 Bauteil wie in cadwork und 1 Hülle, Öffnung oder Hilfskörper; „Alles zeigen“ blendet alles ein.",
            "Fehlt oder ist unsicher: 1 offener Körper, 1 Bauteil ohne Form und 1 Linie; siehe Meldungen.",
        ]
    );
    let told = |words: &str| outcome.details.iter().any(|note| note.de.contains(words));
    assert!(
        told("ungeschnitten übernommen: 1."),
        "{:?}",
        outcome.details
    );

    // It is a new drawing without a file of its own.
    let document = session.document();
    assert!(document.modified && document.path.is_none());
    session.wait_idle();
    assert_eq!(session.scene().items.len(), 5);
    // Only the damaged body is worth a word. The open one is what it is.
    let notes = session.evaluation_notes();
    assert_eq!(notes.iter().map(|n| n.element).collect::<Vec<_>>(), [6]);

    // 550 kg/m3 from the file, not the 420 of our own table.
    assert!(lists(&session, 1, BLOCK));
    assert!(lists(&session, 2, DRILLED));
    let rows = rows(&session);
    let block = rows.iter().find(|row| row.1 == BLOCK).unwrap();
    assert!((block.2 - 0.55).abs() < 1e-9, "{rows:?}");
    run(&mut session, "list.number", json!({}));
    let numbers: Vec<_> = session.elements().iter().map(|e| e.part_number).collect();
    assert_eq!(numbers[1], numbers[2]);
    assert!(
        numbers[0] != numbers[1] && numbers[4] != numbers[0],
        "{numbers:?}"
    );

    // Read into a drawing it is one step, and the numbers there stay.
    let mut other = real();
    beam(
        &mut other,
        [0.0, 900.0, 0.0],
        [500.0, 900.0, 0.0],
        60.0,
        60.0,
    );
    run(&mut other, "list.number", json!({}));
    let outcome = run(&mut other, "file.import_cadwork", json!({"path": path}));
    assert_eq!((outcome.created.len(), outcome.changed.len()), (7, 0));
    assert_eq!(other.elements()[2].part_number, None);
    assert!(!other.elements()[2].visible);
    let hidden = |session: &Session| -> Vec<u64> {
        let all = session.elements().into_iter().filter(|e| !e.visible);
        all.map(|e| e.id).collect()
    };
    let covers = hidden(&other);
    for _ in 0..2 {
        run(&mut other, "edit.undo", json!({}));
        assert_eq!(other.elements().len(), 1);
        run(&mut other, "edit.redo", json!({}));
        assert_eq!(hidden(&other), covers);
    }
    // Something else in their place is nothing to hide, however often it comes back.
    run(&mut other, "edit.undo", json!({}));
    for y in [1000.0, 1200.0, 1400.0, 1600.0, 1800.0, 2000.0, 2200.0] {
        beam(&mut other, [0.0, y, 0.0], [500.0, y, 0.0], 60.0, 60.0);
        run(&mut other, "edit.undo", json!({}));
        run(&mut other, "edit.redo", json!({}));
    }
    assert_eq!(hidden(&other), [0; 0]);

    // A catalogue comes to the place that is asked for, without its numbers.
    let catalogue = dir.path().join("made.3dc");
    std::fs::copy(&path, &catalogue).unwrap();
    let mut shelf = real();
    run(
        &mut shelf,
        "file.import_cadwork",
        json!({"path": catalogue, "at": [1000, 0, 500]}),
    );
    let views = shelf.elements();
    assert!(views.iter().all(|view| view.part_number.is_none()));
    shelf.wait_idle();
    let start = shelf.scene().items[0].frame.origin();
    assert_eq!(start.to_array(), [1000.0, 0.0, 500.0]);

    // A damaged file changes nothing, whichever way it comes.
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.truncate(bytes.len() / 2);
    std::fs::write(&path, bytes).unwrap();
    let before = fingerprint(&other);
    for (command, params) in [
        ("file.import_cadwork", json!({"path": path})),
        ("file.open", json!({"path": path, "discard": true})),
    ] {
        let refused = run_err(&mut other, command, params);
        assert!(matches!(refused, CommandError::Refused(_)), "{refused:?}");
        assert_eq!(fingerprint(&other), before, "{command}");
    }
}

#[test]
fn a_body_is_worked_on_like_timber() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = opened(&dir);
    run(
        &mut session,
        "edit.delete",
        json!({"elements": [1, 2, 4, 5, 6, 7]}),
    );
    let body = 3;
    // Cut off at X = 100, through the middle of the hole.
    let cut = json!({"elements": [body], "point": [100, 0, 0], "normal": [1, 0, 0],
        "keep": [0, 0, 0]});
    run(&mut session, "joint.plane_cut", cut);
    session.wait_idle();
    assert!(lists(&session, 1, DRILLED / 2.0));
    // A bore of 10 from one side to the other at X = 50.
    let bore = json!({"elements": [body], "start": [50, -10, 25], "direction": [0, 1, 0],
        "diameter": 10});
    run(&mut session, "joint.drill", bore);
    session.wait_idle();
    let left = DRILLED / 2.0 - PI * 25.0 * 100.0;
    assert!(lists(&session, 1, left));

    // Turned, moved and mirrored it is the same amount of wood. The mirror image is no copy.
    run(
        &mut session,
        "modify.rotate",
        json!({"elements": [body], "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": 0.7}),
    );
    run(
        &mut session,
        "modify.mirror",
        json!({"elements": [body], "point": [0, 500, 0], "normal": [0, 1, 0], "copy": true}),
    );
    session.wait_idle();
    assert_eq!(session.evaluation_notes(), vec![]);
    assert_eq!(session.elements().len(), 2);
    let whole: f64 = rows(&session).iter().map(|row| row.0 as f64 * row.1).sum();
    assert!((whole - 2.0 * left).abs() < 2000.0, "{whole}");
    let scene = session.scene();
    for item in &scene.items {
        let shown = item.mesh.enclosed_volume();
        assert!((shown / left - 1.0).abs() < 0.01, "{shown}");
    }

    // Its shape is given: it does not get longer, and does not come apart.
    let longer = json!({"elements": [body], "end": "end", "by": 10});
    let refused = run_err(&mut session, "modify.length", longer);
    assert!(matches!(refused, CommandError::Refused(_)), "{refused:?}");
    // What encloses nothing cannot be cut.
    let mut session = opened(&dir);
    let cut = json!({"elements": [5], "point": [100, 0, 0], "normal": [1, 0, 0],
        "keep": [0, 0, 0]});
    let refused = run_err(&mut session, "joint.plane_cut", cut);
    assert!(matches!(refused, CommandError::Refused(_)), "{refused:?}");
}

#[test]
fn other_programs_get_the_bodies_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = opened(&dir);
    // The envelope of the wall, a second block, only comes along if it is asked for.
    let step = dir.path().join("a.step");
    let timber = 80.0 * 200.0 * 3000.0;
    for (auxiliary, expected) in [
        (false, &[DRILLED, DRILLED, BLOCK, timber][..]),
        (true, &[DRILLED, DRILLED, BLOCK, BLOCK, timber]),
    ] {
        let params = json!({"path": step, "auxiliary": auxiliary});
        let outcome = run(&mut session, "file.export_step", params);
        assert_eq!(outcome.notes.len(), 1, "two bodies are no solids");
        assert_eq!(outcome.details.len(), usize::from(!auxiliary));
        let back = frato_kernel::from_step(&std::fs::read_to_string(&step).unwrap()).unwrap();
        let mut volumes: Vec<f64> = back.iter().map(|(_, s)| s.volume().unwrap()).collect();
        volumes.sort_by(f64::total_cmp);
        assert_eq!(volumes.len(), expected.len());
        for (volume, expected) in volumes.iter().zip(expected) {
            assert!((volume / expected - 1.0).abs() < 1e-6, "{volumes:?}");
        }
    }

    // A machine cannot make them from what is known. On paper they are the timber they are cut from;
    // the open one and the damaged one have nothing to show.
    let btlx = dir.path().join("a.btlx");
    let outcome = run(&mut session, "file.export_btlx", json!({"path": btlx}));
    let left_out = outcome.value["left_out"].as_array().unwrap();
    let [bodies] = left_out.as_slice() else {
        panic!("one kind, one note: {left_out:?}");
    };
    assert!(bodies.as_str().unwrap().contains(", 4 times, "), "{bodies}");
    // Two beams written; the fourth omitted body is in the details beside the envelope count.
    assert_eq!(
        (outcome.value["parts"].as_u64(), outcome.details.len()),
        (Some(2), 2)
    );
    assert!(outcome.details.iter().any(|note| note.en.contains("#6")));
    let sheets = dir.path().join("a.pdf");
    let outcome = run(&mut session, "sheet.part", json!({"path": sheets}));
    let drawn = outcome.value["sheets"].as_array().unwrap();
    let drawn: Vec<_> = drawn.iter().map(|sheet| &sheet["elements"]).collect();
    assert_eq!(drawn, [&json!([2, 3]), &json!([1]), &json!([4])]);
    let without = outcome.notes.iter().filter(|n| n.en.contains("no sheet"));
    assert_eq!(without.count(), 2, "{:?}", outcome.notes);

    // IFC gets flat faces, which are read as bodies again. A hole is a polygon there, so a little
    // wood is left in it. The block and the beam come back as they are.
    let ifc = dir.path().join("a.ifc");
    run(&mut session, "file.export_ifc", json!({"path": ifc}));
    let mut again = real();
    let outcome = run(&mut again, "file.import_ifc", json!({"path": ifc}));
    assert_eq!(outcome.created.len(), 6);
    let all = json!({"path": dir.path().join("all.ifc"), "auxiliary": true});
    run(&mut session, "file.export_ifc", all.clone());
    let outcome = run(&mut real(), "file.import_ifc", json!({"path": all["path"]}));
    assert_eq!(outcome.created.len(), 7);
    // Where nothing else is left there is no file.
    let mut envelope = opened(&dir);
    run(
        &mut envelope,
        "edit.delete",
        json!({"elements": [1, 2, 3, 4, 5, 6]}),
    );
    for command in ["file.export_step", "file.export_ifc"] {
        let refused = run_err(
            &mut envelope,
            command,
            json!({"path": dir.path().join("no")}),
        );
        assert!(matches!(refused, CommandError::Refused(_)), "{refused:?}");
    }
    // The envelope is no part and stays out.
    let boxes = |session: &Session| -> Vec<(ElementKind, [f64; 3])> {
        let all = session.elements().into_iter().filter(|e| !e.auxiliary);
        all.map(|e| (e.kind, [e.length, e.width, e.height]))
            .collect()
    };
    assert_eq!(boxes(&again), boxes(&session));
    assert!(lists(&again, 1, BLOCK) && lists(&again, 1, 80.0 * 200.0 * 3000.0));
    let drilled = rows(&again).into_iter().find(|row| row.0 == 2).unwrap();
    assert!((drilled.1 / DRILLED - 1.0).abs() < 1e-3, "{drilled:?}");
}

#[test]
fn a_drawing_with_bodies_is_saved_so_that_an_older_program_refuses_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = opened(&dir);
    let path = dir.path().join("a.frato");
    run(&mut session, "file.save", json!({"path": path}));
    // The program before this one knew version 1 only.
    let older = Format::new(&[]).load::<Value>(&path).unwrap_err();
    assert!(
        older.message().de.contains("Formatversion 2"),
        "{}",
        older.message().de
    );

    let mut again = real();
    run(&mut again, "file.open", json!({"path": path}));
    assert_eq!(drawn(&again), drawn(&session));
    assert!(lists(&again, 2, DRILLED));
    let mass = |session: &Session| rows(session).iter().map(|row| row.2).sum::<f64>();
    assert_eq!(mass(&again), mass(&session));

    // Without its bodies it is a drawing that the older program reads.
    run(
        &mut again,
        "edit.delete",
        json!({"elements": [2, 3, 5, 6, 7]}),
    );
    run(&mut again, "file.save", json!({}));
    assert!(Format::new(&[]).load::<Value>(&path).is_ok());
}

#[test]
fn what_is_hidden_is_saved_and_no_change_to_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    let hidden = |session: &Session| -> Vec<u64> {
        let all = session.elements().into_iter().filter(|e| !e.visible);
        all.map(|e| e.id).collect()
    };
    let hide = |elements: &[u64]| ("edit.show", json!({"mode": "hide", "elements": elements}));
    let show = |mode: &str| ("edit.show", json!({"mode": mode}));
    // Number 2 is hidden in the cadwork file, 7 is the envelope of the wall.
    let cases = [
        ("as it came in", vec![], vec![2, 7]),
        ("one more", vec![hide(&[4])], vec![2, 4, 7]),
        ("one step back", vec![hide(&[4]), show("back")], vec![2, 7]),
        ("everything shown", vec![show("all")], vec![]),
        (
            "nothing to be seen",
            vec![hide(&[1, 2, 3, 4, 5, 6, 7])],
            vec![1, 2, 3, 4, 5, 6, 7],
        ),
        (
            "a hidden one deleted",
            vec![("edit.delete", json!({"elements": [2]}))],
            vec![7],
        ),
    ];
    for (name, steps, expected) in cases {
        let mut session = opened(&dir);
        for (command, params) in steps {
            run(&mut session, command, params);
        }
        run(&mut session, "file.save", json!({"path": path}));
        let mut again = real();
        run(&mut again, "file.open", json!({"path": path}));
        assert_eq!(hidden(&again), expected, "{name}");
        let views = drawn(&again);
        assert_eq!(views, drawn(&session), "{name}");
        let state = again.document();
        assert!(!state.modified && state.undo.is_none(), "{name}");

        // Hiding does not make the drawing unsaved, but goes along when it is saved again.
        for (command, params) in [show("all"), hide(&[3])] {
            run(&mut again, command, params);
        }
        assert!(!again.document().modified, "{name}");
        run(&mut again, "file.save", json!({}));
        run(&mut session, "file.open", json!({"path": path}));
        assert_eq!(hidden(&session), [3], "{name}");
    }

    // Numbers of parts that are not there, and what is no number, do no harm. A file of an older
    // program has no such entry at all.
    let format = Format::new(&[Ok]);
    let mut file = format.load::<Value>(&path).unwrap().package;
    for (entry, expected) in [
        (json!([999, -2, "x", 2.5, null, 4, 4]), vec![4]),
        (json!({"4": true}), vec![]),
        (Value::Null, vec![]),
    ] {
        let document = file.document.as_object_mut().unwrap();
        if entry.is_null() {
            document.remove("hidden");
        } else {
            document.insert("hidden".into(), entry.clone());
        }
        format.save(&path, &file).unwrap();
        let mut again = real();
        run(&mut again, "file.open", json!({"path": path}));
        assert_eq!(hidden(&again), expected, "{entry}");
    }
}

/// Two faces that cannot be drawn are one sentence about their part.
#[test]
fn a_surface_with_faces_that_are_not_drawn_says_so_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, fake) = Fake::session();
    fake.missing_faces.store(2, Ordering::SeqCst);
    run(
        &mut session,
        "file.open",
        json!({"path": made3d::write(dir.path())}),
    );
    session.wait_idle();
    let bodies = session.elements().into_iter();
    let bodies: Vec<u64> = bodies
        .filter(|e| e.kind == ElementKind::Body)
        .map(|e| e.id)
        .collect();
    let notes = session.evaluation_notes();
    assert_eq!(notes.iter().map(|n| n.element).collect::<Vec<_>>(), bodies);
    for note in notes {
        assert!(
            note.message.de.starts_with(&format!("#{}", note.element)),
            "{note:?}"
        );
        assert!(note.message.de.contains("2 von "), "{note:?}");
    }
}

/// Body 3 is 200 along X, 100 along Y and 50 along Z. Turned by 30 degrees about Y it takes 200 cos 30 + 50 sin 30 = 198.205
/// along X and 200 sin 30 + 50 cos 30 = 143.301 along Z. A cut and a bore stay where they are, whatever its axes are.
#[test]
fn a_body_gets_length_width_and_height_by_a_rule() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = opened(&dir);
    for (id, params) in [
        ("edit.delete", json!({"elements": [2, 4, 5, 6, 7]})),
        ("modify.move", json!({"elements": [1], "by": [0, 900, 0]})),
        (
            "joint.recess",
            json!({"elements": [3], "side": "top", "at": 50, "length": 20, "depth": 10, "breadth": 30}),
        ),
        (
            "fastener.create",
            json!({"start": [130, 20, 60], "direction": [0, 0, -1], "diameter": 8}),
        ),
        (
            "joint.plane_cut",
            json!({"elements": [3], "point": [150, 0, 0], "normal": [1, 0, 0], "keep": [0, 0, 0]}),
        ),
        (
            "joint.drill",
            json!({"elements": [3], "start": [30, 0, 25], "direction": [0, 1, 0], "diameter": 10}),
        ),
    ] {
        run(&mut session, id, params);
    }
    let look = |session: &mut Session| {
        session.wait_idle();
        let scene = session.scene();
        let item = scene.items.iter().find(|item| item.id == 3).unwrap();
        let corners = item.mesh.positions.iter();
        let around = Aabb::around(corners.map(|corner| item.frame.point_to_world(*corner)));
        let around = around.unwrap();
        // The middle of the wood, so that a notch or a hole at another place shows.
        let (mut volume, mut moment) = (0.0, DVec3::ZERO);
        for corners in &item.mesh.triangles {
            let [a, b, c] = corners.map(|corner| {
                let corner = item.mesh.positions[corner as usize];
                item.frame.point_to_world(corner)
            });
            let part = a.cross(b).dot(c) / 6.0;
            volume += part;
            moment += (a + b + c) / 4.0 * part;
        }
        [around.min, around.max, moment / volume, DVec3::X * volume]
    };
    // The notch takes 20 x 30 x 10 and the bolt a hole of 8 at least, and all of them are in the wood.
    let first = look(&mut session)[3].x;
    let most = 750_000.0 - PI * 100.0 * 50.0 - 6000.0 - PI * 25.0 * 100.0;
    assert!(
        first < most - 2000.0 && first > most - 5000.0,
        "{first} {most}"
    );
    let mut before = look(&mut session);
    for (is_turned, rule, expected) in [
        (false, "length", [100.0, 200.0, 50.0]),
        (false, "shape", [200.0, 100.0, 50.0]),
        (false, "height", [200.0, 50.0, 100.0]),
        (false, "floor", [200.0, 100.0, 50.0]),
        (false, "wall", [200.0, 50.0, 100.0]),
        (true, "roof", [100.0, 200.0, 50.0]),
        (false, "floor", [100.0, 198.205, 143.301]),
        (false, "wall", [198.205, 143.301, 100.0]),
        (false, "shape", [200.0, 100.0, 50.0]),
    ] {
        if is_turned {
            let turn =
                json!({"elements": [3], "axis": [0, 1, 0], "centre": [0, 0, 0], "angle": PI / 6.0});
            run(&mut session, "modify.rotate", turn);
            before = look(&mut session);
        }
        // A timber among them stays as it is.
        let by_rule = json!({"elements": [1, 3], "rule": rule});
        let made = run(&mut session, "modify.axes", by_rule.clone());
        assert_eq!(made.value, json!({"elements": [3]}), "{rule}");
        let view = session
            .elements()
            .into_iter()
            .find(|own| own.id == 3)
            .unwrap();
        for (is, expected) in [view.length, view.width, view.height]
            .into_iter()
            .zip(expected)
        {
            assert!((is - expected).abs() < 1e-3, "{rule}: {view:?}");
        }
        let after = look(&mut session);
        for (was, is) in before.iter().zip(after) {
            assert!(was.distance(is) < 1e-2, "{rule}: {before:?} {after:?}");
        }
        // The rules that are no quarter turn have nothing left to do.
        if !matches!(rule, "length" | "height") {
            let state = fingerprint(&session);
            assert_eq!(run(&mut session, "modify.axes", by_rule).notes.len(), 1);
            assert_eq!(fingerprint(&session), state, "{rule}");
        }
    }

    // Askew in every direction it has no plumb face and no level edge. A cut that names an end of it would be at another end.
    let refused = |session: &mut Session, rule: &str| {
        let state = fingerprint(session);
        let error = run_err(
            session,
            "modify.axes",
            json!({"elements": [3], "rule": rule}),
        );
        assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
        assert_eq!(fingerprint(session), state);
    };
    let turn = json!({"elements": [3], "axis": [1, 0, 0], "centre": [0, 0, 0], "angle": 0.5});
    run(&mut session, "modify.rotate", turn);
    refused(&mut session, "wall");
    refused(&mut session, "floor");
    run(
        &mut session,
        "joint.end_cut",
        json!({"element": 3, "end": "start", "tilt": 0.2}),
    );
    refused(&mut session, "length");
}
