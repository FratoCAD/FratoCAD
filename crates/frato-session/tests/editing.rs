#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost, ObjectRef, ParamKind};
use frato_session::Session;
use serde_json::{Value, json};

fn element(session: &Session, id: u64) -> frato_command::ElementView {
    session.elements().into_iter().find(|e| e.id == id).unwrap()
}

#[test]
fn elements_fall_back_to_the_selection() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    // A joint takes two.
    assert!(session.available("joint.trim").is_err());
    let b = beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        80.0,
        200.0,
    );
    assert!(session.available("joint.trim").is_ok());
    let c = beam(
        &mut session,
        [0.0, 1000.0, 0.0],
        [1000.0, 1000.0, 0.0],
        80.0,
        200.0,
    );
    // Nothing selected: the command is unavailable, and refuses to run.
    assert!(matches!(
        session.available("modify.move"),
        Err(CommandError::NotAvailable(_))
    ));
    assert!(matches!(
        run_err(&mut session, "modify.move", json!({"by": [0, 0, 100]})),
        CommandError::NotAvailable(_)
    ));
    run(&mut session, "edit.select", json!({"elements": [a, b]}));
    assert!(session.available("modify.move").is_ok());
    let moved = run(&mut session, "modify.move", json!({"by": [0, 0, 100]}));
    assert_eq!(
        moved.changed,
        vec![ObjectRef::Element(a), ObjectRef::Element(b)]
    );
    fn z(session: &mut Session, id: u64) -> Option<f64> {
        session
            .scene()
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.frame.origin().z)
    }
    session.wait_idle();
    assert_eq!(z(&mut session, a), Some(100.0));
    assert_eq!(z(&mut session, b), Some(100.0));
    assert_eq!(z(&mut session, c), Some(0.0));

    // Named elements win over the selection.
    run(
        &mut session,
        "modify.move",
        json!({"elements": [c], "by": [0, 0, 5]}),
    );
    assert_eq!(z(&mut session, c), Some(5.0));
    assert_eq!(z(&mut session, a), Some(100.0));

    // Select modes.
    run(
        &mut session,
        "edit.select",
        json!({"elements": [c], "mode": "add"}),
    );
    assert_eq!(session.selection(), vec![a, b, c]);
    run(
        &mut session,
        "edit.select",
        json!({"elements": [a], "mode": "remove"}),
    );
    assert_eq!(session.selection(), vec![b, c]);
    run(&mut session, "edit.select", json!({"mode": "all"}));
    assert_eq!(session.selection(), vec![a, b, c]);
    run(&mut session, "edit.select", json!({"mode": "none"}));
    assert!(session.selection().is_empty());
    run(&mut session, "edit.select", json!({"elements": [b]}));
    assert_eq!(session.selection(), vec![b]);
    // Selecting is not an undo step.
    assert_eq!(session.document().undo.unwrap().de, "Verschieben");

    // Delete takes the selection, and the selection is cleaned.
    let gone = run(&mut session, "edit.delete", json!({}));
    assert_eq!(gone.removed, vec![ObjectRef::Element(b)]);
    assert!(session.selection().is_empty());
    assert_eq!(session.elements().len(), 2);
}

/// A part of the name in any letter case, among all or among those that were named; what is selected already is no limit.
#[test]
fn parts_are_selected_by_name() {
    let (mut session, _) = Fake::session();
    let mut ids = Vec::new();
    for name in ["Firstpfette", "Fußpfette", "Sparren"] {
        let y = ids.len() as f64 * 500.0;
        let id = beam(&mut session, [0.0, y, 0.0], [1000.0, y, 0.0], 80.0, 200.0);
        run(
            &mut session,
            "edit.attributes",
            json!({"elements": [id], "name": name}),
        );
        ids.push(id);
    }
    let (ridge, plate, rafter) = (ids[0], ids[1], ids[2]);
    for (id, storey) in [(ridge, "DG"), (plate, "DG"), (rafter, "EG")] {
        let storey = json!({"elements": [id], "name": storey});
        run(&mut session, "storey.name", storey);
    }
    // A storey counts with every way of selecting.
    let of_storey = json!({"mode": "all", "storey": "DG"});
    run(&mut session, "edit.select", of_storey);
    assert_eq!(session.selection(), vec![ridge, plate]);
    for mode in ["none", "last"] {
        let params = json!({"mode": mode, "storey": "DG"});
        run_err(&mut session, "edit.select", params);
    }
    run(&mut session, "edit.select", json!({"elements": [rafter]}));
    for (params, chosen, count) in [
        (json!({"name": "firstpf"}), vec![ridge], "1 Teil "),
        (json!({"name": "PFETTE"}), vec![ridge, plate], "2 Teile "),
        // Capitals have no `ß`, and not everybody has the key.
        (json!({"name": "FUSSPF"}), vec![plate], "1 Teil "),
        (json!({"name": "fußp"}), vec![plate], "1 Teil "),
        (
            json!({"name": "pfette", "elements": [plate, rafter]}),
            vec![plate],
            "1 Teil ",
        ),
        (
            json!({"name": "Sparren", "mode": "add"}),
            vec![plate, rafter],
            "1 Teil ",
        ),
        (
            json!({"name": "pfette", "mode": "add"}),
            vec![ridge, plate, rafter],
            "1 Teil ",
        ),
        (
            json!({"name": "Sparren", "mode": "remove"}),
            vec![ridge, plate],
            "1 Teil ",
        ),
        (
            json!({"name": "Sparren", "mode": "remove"}),
            vec![ridge, plate],
            "0 Teile ",
        ),
        (
            json!({"name": "pfette", "mode": "all"}),
            vec![ridge, plate],
            "2 Teile ",
        ),
    ] {
        let outcome = run(&mut session, "edit.select", params.clone());
        assert_eq!(session.selection(), chosen, "{params}");
        assert!(outcome.notes[0].de.starts_with(count), "{params}");
    }
    let error = run_err(&mut session, "edit.select", json!({"name": "Gaube"}));
    assert!(matches!(error, CommandError::BadParameter { ref name, .. } if name == "name"));
    assert_eq!(session.selection(), vec![ridge, plate]);
}

#[test]
fn the_selection_is_cleaned_after_undo_and_redo_but_is_not_undone() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let b = beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        80.0,
        200.0,
    );
    run(&mut session, "edit.select", json!({"mode": "all"}));
    // Undo makes b vanish: it leaves the selection.
    let undone = run(&mut session, "edit.undo", json!({}));
    assert_eq!(undone.removed, vec![ObjectRef::Element(b)]);
    assert_eq!(session.selection(), vec![a]);
    assert!(element(&session, a).selected);
    // Redo brings it back, unselected.
    let redone = run(&mut session, "edit.redo", json!({}));
    assert_eq!(redone.created, vec![ObjectRef::Element(b)]);
    assert_eq!(session.selection(), vec![a]);
    assert!(!element(&session, b).selected);
    // Deleting a selected element, then undoing, does not select it again.
    run(&mut session, "edit.select", json!({"elements": [b]}));
    run(&mut session, "edit.delete", json!({}));
    run(&mut session, "edit.undo", json!({}));
    assert!(session.selection().is_empty());
    assert_eq!(session.elements().len(), 2);
}

#[test]
fn elements_are_shown_and_hidden_by_a_value_of_theirs() {
    let (mut session, _) = Fake::session();
    let mut post = |y: f64, material: &str, storey: &str| {
        let id = beam(&mut session, [0.0, y, 0.0], [1000.0, y, 0.0], 80.0, 200.0);
        let material = json!({"elements": [id], "material": material});
        run(&mut session, "edit.attributes", material);
        let storey = json!({"elements": [id], "name": storey});
        run(&mut session, "storey.name", storey);
        id
    };
    let [a, b, c] = [
        post(0.0, "C24", "EG"),
        post(500.0, "GL24h", "EG"),
        post(900.0, "", "OG"),
    ];
    let end = json!({"start": [0, 2000, 0], "end": [1000, 2000, 0], "diameter": 100});
    let round = run(&mut session, "beam.round", end);
    let [ObjectRef::Element(d)] = round.created[..] else {
        panic!("{round:?}");
    };
    let frame = json!({"elements": [a, d], "name": "Rahmen"});
    run(&mut session, "assembly.create", frame);
    // One after the other, each from what the one before has left.
    for (params, expected) in [
        (json!({"by": "material", "value": " c24 "}), vec![a]),
        (
            json!({"by": "material", "value": "", "mode": "show"}),
            vec![a, c, d],
        ),
        (
            json!({"by": "kind", "value": "Rundholz", "mode": "hide"}),
            vec![a, c],
        ),
        (json!({"by": "assembly", "value": ""}), vec![b, c]),
        (json!({"by": "assembly", "value": "Rahmen"}), vec![a, d]),
        (
            json!({"by": "kind", "value": "beam", "storey": "EG"}),
            vec![a, b],
        ),
        (json!({"elements": [c], "mode": "show"}), vec![a, b, c]),
    ] {
        run(&mut session, "edit.show", params.clone());
        let shown = session.elements().into_iter().filter(|e| e.visible);
        let shown: Vec<u64> = shown.map(|e| e.id).collect();
        assert_eq!(shown, expected, "{params}");
    }
    for (params, wrong) in [
        (json!({"by": "material"}), "value"),
        (json!({"value": "C24"}), "by"),
        (json!({"by": "material", "value": "Eiche"}), "value"),
        (
            json!({"by": "material", "value": "C24", "storey": "OG"}),
            "value",
        ),
    ] {
        let error = run_err(&mut session, "edit.show", params.clone());
        let is_named = matches!(&error, CommandError::BadParameter { name, .. } if name == wrong);
        assert!(is_named, "{params}: {error:?}");
    }
}

#[test]
fn hiding_is_a_view_with_its_own_back_and_forward() {
    let (mut session, _) = Fake::session();
    let ids: Vec<u64> = (0..3)
        .map(|i| {
            let y = f64::from(i) * 500.0;
            beam(&mut session, [0.0, y, 0.0], [1000.0, y, 0.0], 80.0, 200.0)
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let undo = session.document().undo;
    let visible = |s: &Session| -> Vec<u64> {
        let shown = s.elements().into_iter().filter(|e| e.visible);
        shown.map(|e| e.id).collect()
    };
    let show = |s: &mut Session, mode: &str| run(s, "edit.show", json!({"mode": mode}));

    let hide = json!({"elements": [ids[0]], "mode": "hide"});
    run(&mut session, "edit.show", hide);
    let only = json!({"elements": [ids[1]], "mode": "isolate"});
    run(&mut session, "edit.show", only);
    assert_eq!(visible(&session), [ids[1]]);
    // Nothing is selected: showing everything and going back must work all the same.
    show(&mut session, "all");
    assert_eq!(visible(&session), ids);
    show(&mut session, "back");
    show(&mut session, "back");
    assert_eq!(visible(&session), ids[1..]);
    show(&mut session, "forward");
    assert_eq!(visible(&session), [ids[1]]);
    for mode in ["hide", "isolate"] {
        let error = run_err(&mut session, "edit.show", json!({"mode": mode}));
        assert!(matches!(error, CommandError::NotAvailable(_)));
    }
    // The drawing has not changed.
    assert!(!session.document().modified);
    assert_eq!(session.document().undo, undo);

    // An element that takes over the id of a hidden one is visible.
    run(
        &mut session,
        "edit.show",
        json!({"elements": [ids[2]], "mode": "hide"}),
    );
    run(&mut session, "edit.undo", json!({}));
    let again = beam(&mut session, [0.0; 3], [900.0, 0.0, 0.0], 80.0, 200.0);
    assert_eq!(again, ids[2]);
    assert!(element(&session, again).visible);
}

#[test]
fn one_command_is_one_undo_step_with_a_readable_name() {
    let (mut session, _) = Fake::session();
    assert!(session.document().undo.is_none());
    let a = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let name = |s: &Session| s.document().undo.map(|m| (m.en, m.de));
    assert_eq!(
        name(&session),
        Some(("Create beam".into(), "Balken anlegen".into()))
    );
    run(
        &mut session,
        "modify.copy",
        json!({"elements": [a], "by": [0, 300, 0], "count": 4}),
    );
    assert_eq!(name(&session), Some(("Copy".into(), "Kopieren".into())));
    assert_eq!(session.elements().len(), 5);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(session.elements().len(), 1, "four copies are one step");
    assert_eq!(session.document().redo.unwrap().en, "Copy");
    run(&mut session, "edit.undo", json!({}));
    assert!(session.elements().is_empty());
    assert!(matches!(
        run_err(&mut session, "edit.undo", json!({})),
        CommandError::NotAvailable(_)
    ));
    assert!(session.available("edit.undo").is_err());
    assert!(session.available("edit.redo").is_ok());
    // A new change ends the redo line.
    beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    assert!(session.available("edit.redo").is_err());
}

#[test]
fn typing_in_one_field_is_one_undo_step() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let b = beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        80.0,
        200.0,
    );
    for text in ["C", "C2", "C24"] {
        run(
            &mut session,
            "edit.attributes",
            json!({"elements": [a], "material": text}),
        );
    }
    assert_eq!(session.document().undo.unwrap().de, "Material ändern");
    assert_eq!(element(&session, a).material, "C24");
    // Another field, or another element, starts a new step.
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "comment": "x"}),
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [b], "comment": "x"}),
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [b], "comment": "xy"}),
    );
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(element(&session, b).comment, "");
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(element(&session, a).comment, "");
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(
        element(&session, a).material,
        "",
        "C, C2 and C24 went together"
    );
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(session.elements().len(), 1);
    // The merge does not reach over an undo.
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "name": "A"}),
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "name": "AB"}),
    );
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(element(&session, a).name, "");
    // Several fields at once are named plainly.
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "name": "A", "group": "G"}),
    );
    assert_eq!(session.document().undo.unwrap().de, "Attribute ändern");
    // Saving ends a merge: what was saved cannot change afterwards.
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "material": "C"}),
    );
    let dir = tempfile::tempdir().unwrap();
    run(
        &mut session,
        "file.save",
        json!({"path": dir.path().join("a.frato")}),
    );
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [a], "material": "C2"}),
    );
    assert!(session.document().modified);
    run(&mut session, "edit.undo", json!({}));
    assert!(!session.document().modified);
    assert_eq!(element(&session, a).material, "C");
}

#[test]
fn a_command_that_fails_changes_nothing() {
    let (mut session, _) = Fake::session();
    let a = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let b = beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        80.0,
        200.0,
    );
    run(&mut session, "edit.select", json!({"elements": [a]}));
    let before = fingerprint(&session);
    // Parallel beams cannot be half-lapped; the model says why.
    let error = run_err(
        &mut session,
        "joint.half_lap",
        json!({"first": a, "second": b}),
    );
    match error {
        CommandError::Refused(message) => {
            assert!(message.en.contains("parallel"), "{}", message.en);
            assert!(message.de.contains("parallel"), "{}", message.de);
        }
        other => panic!("{other:?}"),
    }
    // A change that would shorten a beam to nothing.
    assert!(matches!(
        run_err(
            &mut session,
            "modify.length",
            json!({"elements": [a], "end": "end", "by": -1000.0})
        ),
        CommandError::Refused(_)
    ));
    // A beam of zero length.
    assert!(matches!(
        run_err(
            &mut session,
            "beam.create",
            json!({"start": [1, 1, 1], "end": [1, 1, 1]})
        ),
        CommandError::BadParameter { .. }
    ));
    assert_eq!(before, fingerprint(&session));
    // A panel has no length to change.
    let panel = made(
        &run(
            &mut session,
            "panel.create",
            json!({"origin": [0, 0, 0], "length": 100, "width": 100}),
        ),
        "element",
    );
    let before_panel = fingerprint(&session);
    assert!(matches!(
        run_err(
            &mut session,
            "modify.length",
            json!({"elements": [a, panel], "end": "end", "by": 10.0})
        ),
        CommandError::Refused(_)
    ));
    assert_eq!(
        before_panel,
        fingerprint(&session),
        "a beam before the panel stayed as it was"
    );
}

#[test]
fn deleting_an_element_says_which_joints_went_with_it() {
    let (mut session, _) = Fake::session();
    let truss = build_truss(&mut session);
    let outcome = run(
        &mut session,
        "edit.delete",
        json!({"elements": [truss.tie]}),
    );
    // Both birdsmouths, the tenon and its peg are joints with the tie. The ridge is not.
    let gone = [0, 1, 3, 4].map(|joint| truss.joints[joint]);
    let removed: Vec<ObjectRef> = outcome.removed[1..].to_vec();
    assert_eq!(removed, gone.map(ObjectRef::Joint));
    assert_eq!(outcome.notes.len(), 4);
    assert!(outcome.notes[0].de.contains("entfallen"));
    // The tenon says that the post lost it as well.
    let loss = format!("fehlen jetzt in #{}.", truss.post);
    let says_loss = outcome.notes.iter().filter(|note| note.de.contains(&loss));
    assert_eq!(says_loss.count(), 2, "{:?}", outcome.notes);
    // Undo brings the tie and the joints back as they were.
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(session.joints().len(), 5);
}

/// Fasteners and recesses go the same way in `fasteners.rs` and `recesses.rs`.
#[test]
fn view_and_edit_of_every_joint_are_inverse() {
    let (mut session, _) = Fake::session();
    build_truss(&mut session);
    // The kinds the truss does not have.
    let l1 = beam(
        &mut session,
        [0.0, 3000.0, 0.0],
        [2000.0, 3000.0, 0.0],
        100.0,
        100.0,
    );
    let l2 = beam(
        &mut session,
        [1050.0, 2500.0, 50.0],
        [1050.0, 3500.0, 50.0],
        100.0,
        100.0,
    );
    run(
        &mut session,
        "joint.half_lap",
        json!({"first": l1, "second": l2, "ratio": 0.4, "clearance": 2}),
    );
    let cut_beam = beam(
        &mut session,
        [0.0, 5000.0, 0.0],
        [2000.0, 5000.0, 0.0],
        100.0,
        100.0,
    );
    run(
        &mut session,
        "joint.end_cut",
        json!({"element": cut_beam, "end": "end", "tilt": 0.5, "turn": 0.1}),
    );
    let guest = beam(
        &mut session,
        [0.0, 7000.0, 0.0],
        [950.0, 7000.0, 0.0],
        100.0,
        100.0,
    );
    let host = beam(
        &mut session,
        [1000.0, 6500.0, 0.0],
        [1000.0, 8500.0, 0.0],
        100.0,
        100.0,
    );
    run(
        &mut session,
        "joint.trim",
        json!({"guest": guest, "host": host}),
    );
    run(
        &mut session,
        "joint.plane_cut",
        json!({"elements": [cut_beam], "point": [1500, 5000, 0], "normal": [1, 0, 0],
            "keep": [0, 5000, 0]}),
    );
    // Clear of the rest: the framed beams, 20 m up.
    let framing = framing_beams(&mut session);
    let framed = [framing.sill, framing.strut, framing.joist];
    run(
        &mut session,
        "modify.move",
        json!({"elements": framed, "by": [0, 0, 20_000]}),
    );
    run(
        &mut session,
        "joint.step",
        json!({"guest": framing.strut, "host": framing.sill, "kind": "double", "heel_depth": 45,
            "gap": 2, "full_width": true}),
    );
    run(
        &mut session,
        "joint.dovetail",
        json!({"guest": framing.joist, "host": framing.sill, "length": 28, "width": 60,
            "height": 100, "flank": 0.2, "clearance": 1}),
    );
    let [first, second] = beams_in_line(&mut session, 9000.0);
    run(
        &mut session,
        "joint.splice",
        json!({"first": first, "second": second, "kind": "scarf", "length": 300, "clearance": 3}),
    );
    let along = beam(
        &mut session,
        [0.0, 7000.0, 0.0],
        [2000.0, 7000.0, 0.0],
        80.0,
        160.0,
    );
    let across = beam(
        &mut session,
        [2000.0, 7000.0, 0.0],
        [2000.0, 9000.0, 0.0],
        80.0,
        160.0,
    );
    run(
        &mut session,
        "joint.bridle",
        json!({"first": along, "second": across, "thickness": 60, "clearance": 1}),
    );
    run(
        &mut session,
        "joint.notch",
        json!({"hosts": [host], "guests": [guest], "clearance": 10}),
    );
    session.wait_idle();
    let joints = session.joints();
    assert_eq!(joints.len(), 14);
    let mut commands: Vec<&str> = joints.iter().map(|j| j.edit_command).collect();
    commands.sort_unstable();
    commands.dedup();
    assert_eq!(
        commands,
        vec![
            "joint.birdsmouth",
            "joint.bridle",
            "joint.dovetail",
            "joint.drill",
            "joint.end_cut",
            "joint.half_lap",
            "joint.notch",
            "joint.plane_cut",
            "joint.ridge",
            "joint.splice",
            "joint.step",
            "joint.tenon",
            "joint.trim"
        ]
    );
    let steps = session.document().revision;
    for joint in &joints {
        // The view only uses keys the joint's own command has.
        let spec = session
            .specs()
            .iter()
            .find(|s| s.id == joint.edit_command)
            .unwrap();
        for key in joint.params.as_object().unwrap().keys() {
            assert!(
                spec.params.iter().any(|p| p.name == key),
                "{} {key}",
                joint.edit_command
            );
        }
        // Giving the view back changes nothing.
        let outcome = run(
            &mut session,
            "joint.edit",
            json!({"joint": joint.id, "params": joint.params}),
        );
        assert!(
            outcome.changed.is_empty(),
            "{}: {:?}",
            joint.edit_command,
            outcome.changed
        );
        assert_eq!(session.document().revision, steps, "{}", joint.edit_command);
    }
    assert_eq!(session.joints().len(), 14);
    // And the joint the view names is the one the command made: same values after the round trip.
    let again = session.joints();
    for (a, b) in joints.iter().zip(&again) {
        assert_eq!(a.params, b.params);
    }
}

#[test]
fn joint_edit_changes_some_values_and_merges_while_typing() {
    let (mut session, _) = Fake::session();
    let truss = build_truss(&mut session);
    let tenon = truss.joints[3];
    let params = |s: &Session| {
        s.joints()
            .into_iter()
            .find(|j| j.id == tenon)
            .unwrap()
            .params
    };
    assert_eq!(params(&session)["thickness"], 40.0);
    for thickness in [3.0, 30.0, 32.0] {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": tenon, "params": {"thickness": thickness}}),
        );
    }
    assert_eq!(params(&session)["thickness"], 32.0);
    assert_eq!(params(&session)["length"], 60.0, "other values stay");
    assert_eq!(session.document().undo.unwrap().de, "Verbindung ändern");
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(params(&session)["thickness"], 40.0, "typing was one step");
    // Another field is a step of its own.
    run(
        &mut session,
        "joint.edit",
        json!({"joint": tenon, "params": {"length": 70.0}}),
    );
    run(
        &mut session,
        "joint.edit",
        json!({"joint": tenon, "params": {"play": 2.0}}),
    );
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(params(&session)["play"], 1.0);
    assert_eq!(params(&session)["length"], 70.0);

    // Editing a plane cut with end-cut angles explains why it cannot be done and what can.
    let beam = beam(
        &mut session,
        [0.0, 2000.0, 0.0],
        [2000.0, 2000.0, 0.0],
        100.0,
        100.0,
    );
    let cut = run(
        &mut session,
        "joint.plane_cut",
        json!({"elements": [beam], "point": [1800, 2000, 0], "normal": [1, 0, 0], "keep": [1000, 2000, 0]}),
    )
    .value["joints"][0]
        .as_u64()
        .unwrap();
    for key in ["tilt", "turn"] {
        let error = run_err(
            &mut session,
            "joint.edit",
            json!({"joint": cut, "params": {key: 0.3}}),
        );
        let CommandError::BadParameter { message, .. } = error else {
            panic!("{key}: {error:?}");
        };
        assert!(
            message.en.contains("plane cut") && message.en.contains("end cut"),
            "{message:?}"
        );
        assert!(
            message.de.contains("Kappschnitt") && message.de.contains("Stirnschnitt"),
            "{message:?}"
        );
    }

    // A birdsmouth depth limit can be given and taken away again.
    let birds = truss.joints[0];
    let depth = |s: &Session| {
        s.joints()
            .into_iter()
            .find(|j| j.id == birds)
            .unwrap()
            .params
            .get("depth")
            .cloned()
    };
    assert_eq!(depth(&session), Some(json!(60.0)));
    run(
        &mut session,
        "joint.edit",
        json!({"joint": birds, "params": {"depth": null}}),
    );
    assert_eq!(depth(&session), None);
    run(
        &mut session,
        "joint.edit",
        json!({"joint": birds, "params": {"depth": 80.0}}),
    );
    assert_eq!(depth(&session), Some(json!(80.0)));

    // Another kind of step keeps the other values; a depth taken away is worked out again: a fifth
    // of the sill's 200.
    let framing = framing_beams(&mut session);
    let made_step = run(
        &mut session,
        "joint.step",
        json!({"guest": framing.strut, "host": framing.sill, "depth": 30, "gap": 1}),
    );
    let step = made(&made_step, "joint");
    let of_step = |s: &Session, key: &str| {
        let joint = s.joints().into_iter().find(|j| j.id == step).unwrap();
        joint.params[key].clone()
    };
    for (patch, depth) in [
        (json!({"kind": "heel"}), 30.0),
        (json!({"depth": null}), 40.0),
    ] {
        run(
            &mut session,
            "joint.edit",
            json!({"joint": step, "params": patch}),
        );
        assert_eq!(of_step(&session, "kind"), "heel");
        assert_eq!(of_step(&session, "depth"), depth);
        assert_eq!(of_step(&session, "gap"), 1.0);
    }

    // Values that leave a joint without effect are allowed, with a note.
    let outcome = run(
        &mut session,
        "joint.edit",
        json!({"joint": birds, "params": {"depth": 5.0}}),
    );
    assert!(!outcome.notes.is_empty());
    assert!(outcome.notes[0].en.contains("deep"));
    session.wait_idle();
    assert!(
        session
            .joints()
            .iter()
            .find(|j| j.id == birds)
            .unwrap()
            .issue
            .is_some()
    );

    // Wrong names and wrong values are refused with the name of the key.
    for (bad, expected) in [
        (json!({"nonsense": 1}), "params.nonsense"),
        (json!({"thickness": "thick"}), "params.thickness"),
        (json!({"guest": 999}), "params.guest"),
        (json!({"thickness": -1}), "params.thickness"),
    ] {
        let before = fingerprint(&session);
        match run_err(
            &mut session,
            "joint.edit",
            json!({"joint": tenon, "params": bad}),
        ) {
            CommandError::BadParameter { name, .. } => assert_eq!(name, expected),
            other => panic!("{other:?}"),
        }
        assert_eq!(before, fingerprint(&session));
    }
    // Another guest makes the model look for a new end and face.
    let before = fingerprint(&session);
    let error = run_err(
        &mut session,
        "joint.edit",
        json!({"joint": tenon, "params": {"guest": truss.left}}),
    );
    assert!(matches!(error, CommandError::Refused(_)), "{error:?}");
    assert_eq!(before, fingerprint(&session));
    // Release.
    let before_joints = session.joints().len();
    run(&mut session, "joint.delete", json!({"joint": tenon}));
    assert_eq!(session.joints().len(), before_joints - 1);
    assert!(matches!(
        run_err(&mut session, "joint.delete", json!({"joint": tenon})),
        CommandError::BadParameter { .. }
    ));
}

#[test]
fn a_joint_is_switched_off_and_on_without_losing_its_values() {
    let (mut session, _) = Fake::session();
    let tenon = build_truss(&mut session).joints[3];
    let view = |s: &Session| s.joints().into_iter().find(|j| j.id == tenon).unwrap();
    let before = view(&session);
    let switch = |s: &mut Session, on: bool| {
        run(s, "joint.edit", json!({"joint": tenon, "enabled": on}));
    };
    switch(&mut session, false);
    assert!(!view(&session).enabled);
    assert_eq!(view(&session).params, before.params);
    switch(&mut session, true);
    assert!(view(&session).enabled);
    run(&mut session, "edit.undo", json!({}));
    assert!(!view(&session).enabled, "each switch is a step of its own");

    let error = run_err(&mut session, "joint.edit", json!({"joint": tenon}));
    assert!(matches!(error, CommandError::BadParameter { .. }));
}

#[test]
fn creation_commands_build_what_they_say() {
    let (mut session, _) = Fake::session();
    // Up defaults to the world's Z; a beam along Y keeps its height upwards.
    let a = beam(&mut session, [0.0; 3], [0.0, 2000.0, 0.0], 100.0, 300.0);
    // A vertical beam gets a usable frame too.
    let post = beam(
        &mut session,
        [100.0, 100.0, 0.0],
        [100.0, 100.0, 2400.0],
        100.0,
        100.0,
    );
    // An explicit up direction turns the section.
    let tilted = made(
        &run(
            &mut session,
            "beam.create",
            json!({"start": [0, 0, 0], "end": [1000, 0, 0], "up": [0, 1, 0]}),
        ),
        "element",
    );
    session.wait_idle();
    let scene = session.scene();
    let frame = |id: u64| scene.items.iter().find(|i| i.id == id).unwrap().frame;
    assert!((frame(a).z() - frato_geom::DVec3::Z).length() < 1e-12);
    assert!((frame(post).x() - frato_geom::DVec3::Z).length() < 1e-12);
    assert!((frame(tilted).z() - frato_geom::DVec3::Y).length() < 1e-12);
    // Defaults of the spec.
    let view = element(&session, tilted);
    assert_eq!(
        (view.width, view.height, view.length),
        (80.0, 200.0, 1000.0)
    );
    // Up along the beam is refused.
    assert!(matches!(
        run_err(&mut session, "beam.create", json!({"start": [0, 0, 0], "end": [1000, 0, 0], "up": [1, 0, 0]})),
        CommandError::BadParameter { name, .. } if name == "up"
    ));
    // Rotating: a quarter turn of the beam along Y about Z lays it along -X.
    run(
        &mut session,
        "modify.rotate",
        json!({"elements": [a], "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": std::f64::consts::FRAC_PI_2}),
    );
    let rotated = session.scene();
    let x = rotated.items.iter().find(|i| i.id == a).unwrap().frame.x();
    assert!((x - frato_geom::DVec3::NEG_X).length() < 1e-12, "{x:?}");
}

#[test]
fn presets_give_the_values_that_are_not_named() {
    let (mut session, _) = Fake::session();
    let t = truss_beams(&mut session);
    // Every command that takes a preset can have one, and no other.
    let specs = session.specs().to_vec();
    let find = |id: &str| *specs.iter().find(|s| s.id == id).unwrap();
    for id in ["preset.save", "preset.delete"] {
        let ParamKind::Choice(kinds) = find(id).params[0].kind else {
            panic!("{id}");
        };
        let kinds: Vec<&str> = kinds.iter().map(|k| k.key).collect();
        let takers = specs
            .iter()
            .filter(|s| s.params.iter().any(|p| p.name == "preset"));
        let takers: Vec<&str> = takers.map(|s| s.id).collect();
        let sorted = |mut list: Vec<&'static str>| {
            list.sort_unstable();
            list
        };
        assert_eq!(sorted(kinds), sorted(takers), "{id}");
    }

    let save = |s: &mut Session, kind: &str, params: serde_json::Value| {
        let preset = json!({"kind": kind, "name": " Firma ", "params": params});
        run(s, "preset.save", preset)
    };
    let saved = save(
        &mut session,
        "joint.tenon",
        json!({"thickness": 30, "length": 50, "width": null}),
    );
    assert_eq!(saved.value, json!({"presets": ["Firma"]}));

    // Given wins over the preset, the preset over the default.
    let tenon = made(
        &run(
            &mut session,
            "joint.tenon",
            json!({"guest": t.post, "host": t.tie, "preset": "Firma", "length": 60}),
        ),
        "joint",
    );
    let values = |s: &Session| {
        let joint = s.joints().into_iter().find(|j| j.id == tenon).unwrap();
        ["thickness", "length", "play"].map(|key| joint.params[key].as_f64().unwrap())
    };
    assert_eq!(values(&session), [30.0, 60.0, 0.0]);
    // The preset also wins over the element the beam is made like.
    save(
        &mut session,
        "beam.create",
        json!({"width": 100, "material": "KVH"}),
    );
    let beam = made(
        &run(
            &mut session,
            "beam.create",
            json!({"start": [0, 0, 9000], "end": [500, 0, 9000], "like": t.left, "preset": "Firma"}),
        ),
        "element",
    );
    let beam = element(&session, beam);
    assert_eq!((beam.width, beam.height), (100.0, 180.0));
    assert_eq!(beam.material, "KVH");

    // A joint can take it later; a new version of the preset leaves the joint alone, and undo
    // brings the old version back.
    let edit = |s: &mut Session, params: serde_json::Value| {
        run(s, "joint.edit", json!({"joint": tenon, "params": params}));
    };
    edit(&mut session, json!({"preset": "Firma", "thickness": 35}));
    assert_eq!(values(&session), [35.0, 50.0, 0.0]);
    let replaced = save(&mut session, "joint.tenon", json!({"play": 2}));
    assert_eq!(replaced.notes.len(), 1);
    assert_eq!(values(&session), [35.0, 50.0, 0.0]);
    run(&mut session, "edit.undo", json!({}));
    edit(&mut session, json!({"preset": "Firma"}));
    assert_eq!(values(&session), [30.0, 50.0, 0.0]);

    let left = run(
        &mut session,
        "preset.delete",
        json!({"kind": "joint.tenon", "name": "Firma"}),
    );
    assert_eq!(left.value, json!({"presets": []}));
    assert_eq!(values(&session), [30.0, 50.0, 0.0]);

    // What cannot be kept or is not there.
    let keep =
        |params: serde_json::Value| json!({"kind": "joint.tenon", "name": "x", "params": params});
    let gone = json!({"guest": t.post, "host": t.tie, "preset": "Firma"});
    let cases = [
        (
            "preset.save",
            keep(json!({"guest": t.post})),
            "params.guest",
        ),
        (
            "preset.save",
            keep(json!({"existing": "change"})),
            "params.existing",
        ),
        // Whose end a notch goes with is a matter of the one notch.
        (
            "preset.save",
            json!({"kind": "joint.recess", "name": "x", "params": {"depth": 15, "tied": "end"}}),
            "params.tied",
        ),
        ("preset.save", keep(json!({"depth": 5})), "params.depth"),
        ("preset.save", keep(json!({"play": -1})), "params.play"),
        ("preset.save", keep(json!({"play": null})), "params"),
        (
            "preset.save",
            json!({"kind": "joint.tenon", "name": " ", "params": {"play": 1}}),
            "name",
        ),
        ("joint.tenon", gone, "preset"),
        (
            "preset.delete",
            json!({"kind": "joint.tenon", "name": "Firma"}),
            "name",
        ),
    ];
    for (id, params, key) in cases {
        let before = fingerprint(&session);
        match run_err(&mut session, id, params.clone()) {
            CommandError::BadParameter { name, .. } => assert_eq!(name, key, "{id} {params}"),
            other => panic!("{id} {params}: {other:?}"),
        }
        assert_eq!(before, fingerprint(&session), "{id} {params}");
    }
}

/// The first timber is drawn from 50 to 2000 and has a tenon of 80 at its start, so it is sawn to 2030 and lacks 570 to
/// 2600: it ends at 2570. The second one is 3000 long and loses 400. One step takes both back.
#[test]
fn timbers_of_different_length_get_the_same_one_in_one_step() {
    let (mut s, _) = Fake::session();
    let sill = ([50.0, -500.0, 0.0], [50.0, 500.0, 0.0]);
    let sill = beam(&mut s, sill.0, sill.1, 100.0, 200.0);
    let rail = beam(&mut s, [50.0, 0.0, 0.0], [2000.0, 0.0, 0.0], 100.0, 200.0);
    let other = ([0.0, 3000.0, 0.0], [3000.0, 3000.0, 0.0]);
    let other = beam(&mut s, other.0, other.1, 100.0, 200.0);
    let tenon = json!({"guest": rail, "host": sill, "length": 80});
    run(&mut s, "joint.tenon", tenon);
    let ends = |s: &Session| [rail, other].map(|id| s.place(id).unwrap().end[0]);
    let both = |more: Value| {
        let mut params = json!({"elements": [rail, other], "end": "end", "length": 2600});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        params
    };
    let error = run_err(&mut s, "modify.length", both(json!({"by": 10})));
    assert!(
        matches!(error, CommandError::BadParameter { ref name, .. } if name == "length"),
        "{error:?}"
    );
    run(&mut s, "modify.length", both(json!({})));
    assert_eq!(ends(&s), [2570.0, 2600.0]);
    let again = run(&mut s, "modify.length", both(json!({})));
    assert!(again.notes[0].en.contains("Nothing changed"), "{again:?}");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(ends(&s), [2000.0, 3000.0]);
}

/// A place of two numbers says where in plan, and what is there keeps the height it has. Three numbers mean
/// what they say, height 0 as well.
#[test]
fn a_place_without_a_height_lets_nothing_fall() {
    let (mut s, _) = Fake::session();
    let start = |s: &Session, id: u64| s.place(id).unwrap().start;
    let high = beam(
        &mut s,
        [0.0, 0.0, 2500.0],
        [2000.0, 0.0, 2500.0],
        100.0,
        200.0,
    );

    let way = json!({"elements": [high], "from": [0, 0, 2500], "to": [1000, 0]});
    run(&mut s, "modify.move", way);
    assert_eq!(start(&s, high), [1000.0, 0.0, 2500.0]);
    // The same if only the first one has none.
    let back = json!({"elements": [high], "from": [1000, 0], "to": [500, 0, 2500]});
    run(&mut s, "modify.move", back);
    assert_eq!(start(&s, high), [500.0, 0.0, 2500.0]);
    run(&mut s, "edit.undo", json!({}));
    let way = json!({"elements": [high], "from": [0, 0, 2500], "to": [0, 0, 0]});
    run(&mut s, "modify.move", way);
    assert_eq!(start(&s, high), [1000.0, 0.0, 0.0]);
    run(&mut s, "edit.undo", json!({}));

    // Half a turn about X through y = 0, as high as its middle at 2600: from 2500 to 2700, the other way up.
    let half =
        json!({"elements": [high], "about": "x", "angle": std::f64::consts::PI, "centre": [0, 0]});
    run(&mut s, "modify.rotate", half);
    let turned = start(&s, high);
    assert!((turned[2] - 2700.0).abs() < 1e-9, "{turned:?}");
    run(&mut s, "edit.undo", json!({}));

    // The same axis by two points, of which one says how high it lies.
    for (from, to) in [
        (json!([0, 0]), json!([500, 0, 2600])),
        (json!([0, 0, 2600]), json!([500, 0])),
    ] {
        let half = json!({"elements": [high], "about": "points", "angle": std::f64::consts::PI,
            "from": from, "to": to});
        run(&mut s, "modify.rotate", half);
        let turned = start(&s, high);
        assert!((turned[2] - 2700.0).abs() < 1e-9, "{turned:?}");
        run(&mut s, "edit.undo", json!({}));
    }

    // A rafter at 45 degrees from (0, 1000) goes on until it passes over x = 3000, at 4000.
    let rafter = beam(
        &mut s,
        [0.0, 0.0, 1000.0],
        [2000.0, 0.0, 3000.0],
        100.0,
        200.0,
    );
    let longer = json!({"elements": [rafter], "end": "end", "to": [3000, 0]});
    run(&mut s, "modify.length", longer);
    let end = s.place(rafter).unwrap().end;
    let off = (end[0] - 3000.0).abs() + (end[2] - 4000.0).abs();
    assert!(off < 1e-6, "{end:?}");
    // A post passes over no other place.
    let post = beam(&mut s, [0.0, 0.0, 0.0], [0.0, 0.0, 2500.0], 100.0, 100.0);
    let longer = json!({"elements": [post], "end": "end", "to": [3000, 0]});
    let refused = run_err(&mut s, "modify.length", longer);
    assert!(
        matches!(refused, CommandError::BadParameter { ref name, .. } if name == "to"),
        "{refused:?}"
    );

    // A bolt ends as high as it begins.
    let bolt = json!({"start": [1500, -50, 2600], "end": [1500, 150], "diameter": 12});
    let bolt = made(&run(&mut s, "fastener.create", bolt), "joint");
    let joints = s.joints();
    let bolt = joints.iter().find(|own| own.id == bolt).unwrap();
    assert_eq!(bolt.params["end"], json!([1500.0, 150.0, 2600.0]));
    run(&mut s, "edit.undo", json!({}));

    // Bolt and bore through the beam at 2500, moved along it.
    for (command, to) in [
        ("joint.drill", json!({"diameter": 14})),
        (
            "fastener.create",
            json!({"end": [1500, 100, 2600], "diameter": 12}),
        ),
    ] {
        let mut params = json!({"start": [1500, 0, 2600], "direction": [0, 1, 0]});
        let more = to.as_object().unwrap().clone();
        let params = params.as_object_mut().unwrap();
        if more.contains_key("end") {
            params.remove("direction");
        } else {
            params.insert("elements".into(), json!([high]));
        }
        params.extend(more);
        let joint = made(&run(&mut s, command, json!(params)), "joint");
        let mut change = json!({"start": [1800, 0]});
        if command == "fastener.create" {
            change["end"] = json!([1800, 100]);
        }
        run(
            &mut s,
            "joint.edit",
            json!({"joint": joint, "params": change}),
        );
        let joints = s.joints();
        let joint = joints.iter().find(|own| own.id == joint).unwrap();
        assert_eq!(
            joint.params["start"],
            json!([1800.0, 0.0, 2600.0]),
            "{command}"
        );
        if command == "fastener.create" {
            assert_eq!(joint.params["end"], json!([1800.0, 100.0, 2600.0]));
        }
    }

    // The window of the upper storey stays there, although a wall stands below.
    for base in [0, 2800] {
        let wall = json!({"start": [0, 5000, base], "end": [6000, 5000, base], "height": 2600});
        run(&mut s, "wall.create", wall);
    }
    let window = json!({"wall": 2, "position": 1000, "width": 1200, "height": 1200});
    let window = made(&run(&mut s, "wall.opening", window), "opening");
    let moved = json!({"opening": window, "at": [3000, 5000]});
    let moved = run(&mut s, "wall.opening", moved);
    assert_eq!(moved.value["wall"], json!(2));
    // So does the joint between two of its elements.
    let joint = json!({"wall": 2, "position": 2000});
    let joint = made(&run(&mut s, "wall.joint", joint), "joint");
    let moved = json!({"joint": joint, "at": [2500, 5000]});
    let moved = run(&mut s, "wall.joint", moved);
    assert_eq!(moved.value["walls"], json!([2]));

    // What is made has no height yet and needs one.
    let refused = run_err(
        &mut s,
        "beam.create",
        json!({"start": [0, 0], "end": [0, 0, 1000]}),
    );
    assert!(
        matches!(refused, CommandError::BadParameter { ref name, .. } if name == "start"),
        "{refused:?}"
    );
}

#[test]
fn yellow_timbers_in_two_widths_and_a_steel_profile() {
    let (mut s, _) = Fake::session();
    // In order: the four wanted timbers, wrong width, wrong colour, wrong floor.
    for (i, (w, h)) in [
        (60, 160),
        (60, 120),
        (160, 160),
        (160, 200),
        (80, 160),
        (60, 160),
        (60, 160),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 300 * i;
        let colour = if i == 5 { "red" } else { "yellow" };
        run(
            &mut s,
            "beam.create",
            json!({"start":[0,y,0],"end":[3000,y,0],"width":w,"height":h,"colour":colour}),
        );
    }
    // Only the first steel beam has both the right profile and the right floor.
    for (y, profile) in [(2100, "IPE 200"), (2400, "IPE 160"), (2700, "IPE 200")] {
        run(
            &mut s,
            "beam.steel",
            json!({"start":[0,y,0],"end":[3000,y,0],"profile":profile,"colour":"grey"}),
        );
    }
    run(
        &mut s,
        "storey.name",
        json!({"elements":[1,2,3,4,5,6,10],"name":"EG"}),
    );
    run(
        &mut s,
        "storey.name",
        json!({"elements":[7,8,9],"name":"1. OG"}),
    );
    let timber = |w| json!({"how":"add","where":{"kind":["timber"],"colour":["yellow"],"width":[w],"storey":["EG"]}});
    let steel =
        json!({"how":"add","where":{"kind":["steel"],"section":["IPE 200"],"storey":["1. OG"]}});
    let high =
        json!({"how":"narrow","where":{"kind":["timber"],"colour":["yellow"],"height":[160]}});
    let remove = json!({"how":"remove","where":{"kind":["timber"],"width":[60]}});
    let mut items = Vec::new();
    for (item, ids) in [
        (timber(60), vec![1, 2]),
        (steel, vec![1, 2, 8]),
        (timber(160), vec![1, 2, 3, 4, 8]),
        // Only 1 and 3 of the four are 160 high. Steel is not narrowed.
        (high, vec![1, 3, 8]),
        (remove, vec![3, 8]),
    ] {
        items.push(item);
        let before = s.chosen();
        let rounds = json!({"items":items});
        let p = s.selection_preview(&rounds, "width");
        assert_eq!(p.refusal, None);
        assert_eq!(p.selected, ids);
        assert_eq!(s.chosen(), before);
        let outcome = run(&mut s, "edit.select", json!({"rounds":rounds}));
        assert_eq!(outcome.value, json!({"selected":ids.len()}));
        assert_eq!(s.chosen(), ids);
    }
    items.truncate(3);
    items.push(json!({"how":"narrow","where":{"height":[160]}}));
    // With no kind, 200 high steel also goes. An empty next round contributes nothing.
    items.push(json!({"how":"add","where":{}}));
    let p = s.selection_preview(&json!({"items":items}), "kind");
    assert_eq!(p.selected, [1, 3]);
    assert_eq!(p.values.iter().map(|v| v.count).collect::<Vec<_>>(), [7, 3]);

    for (widths, yellow) in [(json!([60]), 2), (json!([60, 160]), 4)] {
        let mut draft = json!({"items":[timber(60)]});
        draft["items"][0]["where"]["width"] = widths;
        let w = s.selection_preview(&draft, "width");
        // Without width, 1..5 qualify; the two steel sizes stay listed at zero.
        let counts: Vec<_> = w
            .values
            .iter()
            .map(|r| (r.key.as_f64().unwrap(), r.count))
            .collect();
        assert_eq!(counts, [(60., 2), (80., 1), (82., 0), (100., 0), (160., 2)]);
        let c = s.selection_preview(&draft, "colour");
        for (word, count) in [("yellow", yellow), ("red", 1)] {
            let rgb = frato_command::colour::read(word).unwrap();
            assert_eq!(
                c.values.iter().find(|r| r.colour == rgb).unwrap().count,
                count
            );
        }
    }
    run(
        &mut s,
        "edit.select",
        json!({"filter":"art=Holz;farbe=gelb;geschoss=EG;breite=6cm;width=160"}),
    );
    run(
        &mut s,
        "edit.select",
        json!({"filter":"art=Stahl;profil=IPE 200;geschoss=1. OG","mode":"add"}),
    );
    run(
        &mut s,
        "edit.select",
        json!({"filter":"Art=Holz;Dicke=160","mode":"narrow"}),
    );
    assert_eq!(s.chosen(), [1, 3, 8]);
    run(&mut s, "edit.select", json!({"mode":"last"}));
    assert_eq!(s.chosen(), [1, 2, 3, 4, 8]);
}

#[test]
fn visible_seeds_and_joined_companions_are_different() {
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "name.set",
        json!({"pattern":"First","colour":"yellow"}),
    );
    run(&mut s, "field.set", json!({"key":"Tag","fill":"{name}"}));
    for (i, (w, name)) in [(60.04, "First"), (60.06, "Second")]
        .into_iter()
        .enumerate()
    {
        let y = 300 * i;
        let mut args = json!({"start":[0,y,0],"end":[1000,y,0],"width":w,"height":160,"name":name});
        if i == 1 {
            args["colour"] = json!("yellow")
        }
        run(&mut s, "beam.create", args);
    }
    let blank = json!({"items":[{"how":"add","where":{}}]});
    let bins = s.selection_preview(&blank, "width");
    assert_eq!(
        bins.values
            .iter()
            .map(|r| r.key.clone())
            .collect::<Vec<_>>(),
        [json!(60.0), json!(60.1)]
    );
    for (filter, want) in [
        ("farbe=gelb", vec![1, 2]),
        ("FeLd.'Tag'=first", vec![1]),
        ("width=60.06", vec![2]),
        ("width=60.04..60.06", vec![1, 2]),
        ("width=60..60", vec![1]),
        ("width=60.1..60.1", vec![2]),
    ] {
        run(&mut s, "edit.select", json!({"filter":filter}));
        assert_eq!(s.chosen(), want);
    }
    run(&mut s, "edit.join", json!({"elements":[1,2]}));
    run(&mut s, "edit.join_mode", json!({"on":false}));
    run(&mut s, "edit.show", json!({"mode":"hide","elements":[2]}));
    let draft = json!({"items":[{"how":"add","where":{"name":["First"]}}]});
    for (on, ids) in [(false, vec![1]), (true, vec![1, 2])] {
        run(&mut s, "edit.join_mode", json!({"on":on}));
        let p = s.selection_preview(&draft, "name");
        assert_eq!(p.values.len(), 1);
        assert_eq!(p.values[0].count, 1);
        assert_eq!(p.selected, ids);
        let outcome = run(&mut s, "edit.select", json!({"filter":"name=First"}));
        assert_eq!(s.chosen(), ids);
        assert_eq!(
            outcome
                .notes
                .iter()
                .any(|m| m.en.contains("1 of the selected parts is hidden")
                    && m.de.contains("1 ausgeblendet")),
            on
        );
        run_err(&mut s, "edit.select", json!({"filter":"name=Second"}));
    }
    run(&mut s, "edit.join_mode", json!({"on":false}));
    run(&mut s, "edit.select", json!({"elements":[2]}));
    run(&mut s, "edit.join_mode", json!({"on":true}));
    run(
        &mut s,
        "edit.select",
        json!({"filter":"name=First","mode":"narrow"}),
    );
    assert_eq!(s.chosen(), [2]); // Never grow a partial selection.
    run(
        &mut s,
        "edit.select",
        json!({"filter":"name=First","mode":"remove"}),
    );
    assert!(s.chosen().is_empty());
}

#[test]
fn a_half_tenth_goes_into_the_same_bin_in_every_unit() {
    let (mut s, _) = Fake::session();
    for (y, width) in [(0., 80.), (300., 79.9)] {
        beam(&mut s, [0., y, 0.], [1000., y, 0.], width, 100.);
    }
    // Halfway between 79.9 and 80.0 mm rounds up, for exact terms and both inclusive bounds.
    for size in ["79.95mm", "7.995cm", "0.07995m"] {
        for filter in [format!("width={size}"), format!("width={size}..{size}")] {
            run(&mut s, "edit.select", json!({"filter":filter}));
            assert_eq!(s.chosen(), [1], "{filter}");
        }
    }
}

#[test]
fn a_listed_length_is_an_inclusive_bound_in_every_direction() {
    let (mut s, _) = Fake::session();
    // Rotating a 3000 mm vector changes neither its length nor the set at either end of the range.
    for step in 1..=12 {
        let (sin, cos) = (7.0_f64 * f64::from(step)).to_radians().sin_cos();
        beam(&mut s, [0.; 3], [3000. * cos, 3000. * sin, 0.], 60., 160.);
    }
    let all: Vec<u64> = (1..=12).collect();
    for filter in ["länge=3000..3500", "length=2500..3000"] {
        run(&mut s, "edit.select", json!({"filter":filter}));
        assert_eq!(s.chosen(), all);
    }
    let rounds = json!({"items":[{"how":"add","where":{"length":[{"min":3000,"max":3000}]}}]});
    let p = s.selection_preview(&rounds, "width");
    assert_eq!(p.selected, all);
    assert_eq!(p.values[0].count, 12);
    run(&mut s, "edit.select", json!({"rounds":rounds}));
    assert_eq!(s.chosen(), all);
}

#[test]
fn bought_parts_do_not_count_as_auxiliary_timbers_in_the_filter() {
    let (mut s, _) = Fake::session();
    for y in [0., 300., 600.] {
        beam(&mut s, [0., y, 0.], [1000., y, 0.], 60., 160.);
    }
    // Both get the auxiliary role in the model, but only #1 is an auxiliary timber.
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[1],"auxiliary":true}),
    );
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[2],"bought":true}),
    );
    for (filter, want) in [
        ("hilfsholz=ja", vec![1]),
        ("bought=yes", vec![2]),
        ("auxiliary=no;bought=no", vec![3]),
    ] {
        run(&mut s, "edit.select", json!({"filter":filter}));
        assert_eq!(s.chosen(), want);
    }
}
