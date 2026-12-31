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
use serde_json::json;

#[test]
fn moving_and_copying_cost_no_new_solid() {
    let (mut session, fake) = Fake::session();
    let a = beam(
        &mut session,
        [0.0, 0.0, 0.0],
        [3000.0, 0.0, 0.0],
        80.0,
        200.0,
    );
    session.wait_idle();
    assert_eq!(fake.count(), 1);

    run(
        &mut session,
        "modify.move",
        json!({"elements": [a], "by": [500.0, 20.0, 0.0]}),
    );
    session.wait_idle();
    assert_eq!(fake.count(), 1, "a move must not build again");

    run(
        &mut session,
        "modify.rotate",
        json!({"elements": [a], "centre": [0.0, 0.0, 0.0],
        "axis": [0.0, 0.0, 1.0], "angle": 0.7}),
    );
    session.wait_idle();
    assert_eq!(fake.count(), 1, "a rotation must not build again");

    let copies = run(
        &mut session,
        "modify.copy",
        json!({"elements": [a], "by": [0.0, 300.0, 0.0], "count": 5}),
    );
    session.wait_idle();
    assert_eq!(copies.created.len(), 5);
    assert_eq!(fake.count(), 1, "copies share the solid");

    // All six elements draw one mesh.
    let scene = session.scene();
    assert_eq!(scene.items.len(), 6);
    assert!(
        scene
            .items
            .windows(2)
            .all(|w| Arc::ptr_eq(&w[0].mesh, &w[1].mesh))
    );

    // A different length is a different part.
    run(
        &mut session,
        "modify.length",
        json!({"elements": [a], "end": "end", "by": 10.0}),
    );
    session.wait_idle();
    assert_eq!(fake.count(), 2);

    // Undo and redo find both solids in the cache.
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.redo", json!({}));
    run(&mut session, "edit.undo", json!({}));
    session.wait_idle();
    assert_eq!(fake.count(), 2);
}

#[test]
fn the_scene_is_cheap_and_has_a_revision() {
    let (mut session, _) = Fake::session();
    let a = beam(
        &mut session,
        [0.0, 0.0, 0.0],
        [3000.0, 0.0, 0.0],
        80.0,
        200.0,
    );
    session.wait_idle();
    let first = session.scene();
    let again = session.scene();
    assert!(Arc::ptr_eq(&first, &again));
    assert_eq!(first.revision, session.scene_revision());
    assert!(!session.poll(), "nothing arrived");

    run(&mut session, "edit.select", json!({"elements": [a]}));
    let selected = session.scene();
    assert!(selected.revision > first.revision);
    assert!(selected.items[0].selected);
    assert!(!first.items[0].selected, "old scenes stay as they were");

    run(
        &mut session,
        "edit.show",
        json!({"elements": [a], "mode": "hide"}),
    );
    assert!(session.scene().items.is_empty());
    run(&mut session, "edit.show", json!({"mode": "all"}));
    assert_eq!(session.scene().items.len(), 1);

    // The look follows the material of each: C24 is wood and OSB has strands, as the table says.
    let b = beam(&mut session, [0.0; 3], [0.0, 0.0, 900.0], 80.0, 200.0);
    for (element, material) in [(a, " c24 "), (b, "OSB/3")] {
        run(
            &mut session,
            "edit.attributes",
            json!({"elements": [element], "material": material}),
        );
    }
    session.wait_idle();
    let grains: Vec<frato_session::Grain> = (session.scene().items.iter())
        .map(|item| item.look.grain)
        .collect();
    assert_eq!(
        grains,
        [frato_session::Grain::Timber, frato_session::Grain::Strands]
    );
}

/// The window asks for less after a mere choice, so nothing else may pass for one.
#[test]
fn document_and_scene_tell_a_choice_from_everything_else() {
    let (mut session, _) = Fake::session();
    let [a, b] = [0.0, 1000.0].map(|y| {
        let (start, end) = ([0.0, y, 0.0], [3000.0, y, 0.0]);
        beam(&mut session, start, end, 80.0, 200.0)
    });
    run(
        &mut session,
        "assembly.create",
        json!({"elements": [a, b], "name": "Pair"}),
    );
    session.wait_idle();
    for (id, params, is_choice) in [
        ("edit.select", json!({"elements": [b]}), true),
        ("edit.select", json!({"elements": [a], "mode": "add"}), true),
        // The same two in another order.
        ("edit.select", json!({"elements": [a, b]}), true),
        ("edit.select", json!({"elements": [a]}), true),
        ("edit.select_like", json!({}), true),
        ("edit.select", json!({"elements": [a]}), true),
        ("assembly.select", json!({}), true),
        ("edit.show", json!({"elements": [b], "mode": "hide"}), false),
        (
            "modify.move",
            json!({"elements": [a], "by": [0, 0, 5]}),
            false,
        ),
        ("edit.delete", json!({"elements": [a, b]}), false),
        ("edit.undo", json!({}), false),
    ] {
        let (before, drawn) = (session.document(), session.scene().content);
        run(&mut session, id, params.clone());
        let after = session.document();
        assert!(after.revision > before.revision, "{id} {params}");
        let is_same = after.content == before.content;
        assert_eq!(is_same, is_choice, "{id} {params}");
        // The scene marks the chosen ones, whether it was made anew or not.
        let scene = session.scene();
        assert_eq!(scene.content == drawn, is_choice, "{id} {params}: scene");
        let marked = scene.items.iter().filter(|item| item.selected);
        let mut chosen = session.selection();
        chosen.retain(|id| scene.items.iter().any(|item| item.id == *id));
        assert!(
            marked.map(|item| item.id).eq(chosen),
            "{id} {params}: marks"
        );
        session.wait_idle();
    }
    // Lengths and volumes come later than the command, and no revision says so.
    let params = json!({"elements": [a], "end": "end", "by": 10.0});
    run(&mut session, "modify.length", params);
    let before = session.document();
    session.wait_idle();
    let after = session.document();
    assert!(after.content > before.content && after.revision == before.revision);
}

#[test]
fn a_new_element_appears_when_its_mesh_is_ready_and_poll_says_so() {
    let (mut session, _) = Fake::session();
    beam(
        &mut session,
        [0.0, 0.0, 0.0],
        [3000.0, 0.0, 0.0],
        80.0,
        200.0,
    );
    let mut changed = false;
    for _ in 0..2000 {
        changed |= session.poll();
        if !session.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    changed |= session.poll();
    assert!(changed);
    assert_eq!(session.scene().items.len(), 1);
    assert_eq!(session.scene().pending, 0);
}

/// A panel like a U, so that filling it as if it bulged nowhere would cover the gap.
#[test]
fn until_its_solid_is_there_an_element_is_drawn_without_its_cuts() {
    let (mut session, fake) = Fake::session();
    let held = fake.gate.lock().unwrap();
    let points = json!([
        [0, 0, 0],
        [600, 0, 0],
        [600, 400, 0],
        [400, 400, 0],
        [400, 100, 0],
        [200, 100, 0],
        [200, 400, 0],
        [0, 400, 0]
    ]);
    // The second one is found over a way that leads past the first.
    let holes = json!([
        [[50, 200, 0], [150, 200, 0], [150, 300, 0], [50, 300, 0]],
        [[50, 50, 0], [150, 50, 0], [150, 150, 0], [50, 150, 0]]
    ]);
    let params = json!({"points": points, "holes": holes, "thickness": 18});
    let panel = made(&run(&mut session, "panel.outline", params), "element");
    for _ in 0..2000 {
        session.poll();
        if session.progress().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    run(&mut session, "edit.select", json!({"elements": [panel]}));
    let scene = session.scene();
    assert_eq!(session.progress(), Some((0, 1)));
    assert!(scene.items.is_empty() && scene.pending == 1);
    assert!(scene.blanks[0].selected && scene.blanks[0].id == panel);
    let mesh = &scene.blanks[0].mesh;
    let area = mesh.triangles.iter().map(|corners| {
        let [a, b, c] = corners.map(|index| mesh.positions[index as usize]);
        (b - a).cross(c - a).length() / 2.0
    });
    // Two faces of 600 by 400 less 200 by 300 and two holes of 100 by 100, 2600 mm around them and 800 in the holes.
    let expected = 2.0 * 160_000.0 + 3_400.0 * 18.0;
    assert!((area.sum::<f64>() - expected).abs() < 1e-6);
    assert!((mesh.enclosed_volume() - 160_000.0 * 18.0).abs() < 1e-6);

    drop(held);
    session.wait_idle();
    let scene = session.scene();
    assert!(scene.blanks.is_empty() && scene.items.len() == 1 && scene.pending == 0);
    assert_eq!(session.progress(), None);
}

#[test]
fn a_list_that_waits_for_the_solids_does_not_keep_them_to_itself() {
    // Two of the many that wait: a list, and a check. Neither changes the drawing.
    for what in ["production", "model.check"] {
        let (mut session, _) = Fake::session();
        for y in [0.0, 1000.0] {
            let (start, end) = ([0.0, y, 0.0], [3000.0, y, 0.0]);
            beam(&mut session, start, end, 80.0, 200.0);
        }
        // The window draws once before anything is built.
        assert!(session.scene().items.is_empty(), "{what}");
        if what == "production" {
            session.list(what, None).unwrap();
        } else {
            run(&mut session, what, json!({}));
        }
        assert!(session.busy(), "{what}: the window has to look once more");
        assert!(session.poll(), "{what}: nobody was told");
        assert_eq!(session.scene().items.len(), 2, "{what}");
        assert!(!session.busy() && !session.poll(), "{what}: told twice");
    }
}

#[test]
fn a_failed_evaluation_keeps_the_last_mesh_and_names_the_joint() {
    use std::sync::atomic::Ordering;
    let (mut session, fake) = Fake::session();
    let guest = beam(
        &mut session,
        [0.0, 0.0, 0.0],
        [950.0, 0.0, 0.0],
        100.0,
        100.0,
    );
    let host = beam(
        &mut session,
        [1000.0, -500.0, 0.0],
        [1000.0, 1500.0, 0.0],
        100.0,
        100.0,
    );
    let joint = made(
        &run(
            &mut session,
            "joint.trim",
            json!({"guest": guest, "host": host}),
        ),
        "joint",
    );
    session.wait_idle();
    let good = session.scene();
    let good_mesh = good
        .items
        .iter()
        .find(|i| i.id == guest)
        .unwrap()
        .mesh
        .clone();
    assert!(session.evaluation_notes().is_empty());

    fake.fail_cuts.store(true, Ordering::SeqCst);
    run(
        &mut session,
        "modify.length",
        json!({"elements": [guest], "end": "start", "by": 100.0}),
    );
    session.wait_idle();
    let notes = session.evaluation_notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].joint, Some(joint));
    assert!(
        notes[0].message.en.contains(&format!("Joint #{joint} ")),
        "{}",
        notes[0].message.en
    );
    assert!(
        notes[0]
            .message
            .de
            .contains(&format!("Verbindung #{joint} "))
    );
    let view = session
        .joints()
        .into_iter()
        .find(|j| j.id == joint)
        .unwrap();
    assert!(view.issue.is_some(), "the joint view carries the note too");

    let scene = session.scene();
    let item = scene.items.iter().find(|i| i.id == guest).unwrap();
    assert!(item.stale);
    assert!(
        Arc::ptr_eq(&item.mesh, &good_mesh),
        "the last good mesh stays"
    );

    // Once it builds again, the note goes.
    fake.fail_cuts.store(false, Ordering::SeqCst);
    run(
        &mut session,
        "modify.length",
        json!({"elements": [guest], "end": "start", "by": 20.0}),
    );
    session.wait_idle();
    assert!(session.evaluation_notes().is_empty());
    assert!(
        !session
            .scene()
            .items
            .iter()
            .find(|i| i.id == guest)
            .unwrap()
            .stale
    );
}
