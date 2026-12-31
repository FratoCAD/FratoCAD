#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use common::*;
use frato_command::{CommandError, CommandHost};
use frato_session::Session;
use serde_json::json;

#[test]
fn changing_the_tie_length_makes_the_joints_follow() {
    let (mut session, fake) = Fake::session();
    let truss = build_truss(&mut session);
    session.wait_idle();
    // Built from commands alone, the truss fits: five joints, no issue, every part built.
    assert_eq!(session.joints().len(), 5);
    assert!(session.joints().iter().all(|j| j.issue.is_none()));
    assert!(session.evaluation_notes().is_empty());
    assert_eq!(session.scene().items.len(), 4);
    let tie_volume = |session: &Session| {
        let table = session.list("production", None).unwrap();
        let ix = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
        // Largest section is the tie: 120 x 200.
        let row = table
            .rows
            .iter()
            .find(|r| matches!(r.cells[ix("width")], frato_command::Cell::Number { value, .. } if value == 120.0))
            .unwrap();
        match row.cells[ix("volume")] {
            frato_command::Cell::Number { value, .. } => value,
            _ => panic!(),
        }
    };
    let before = tie_volume(&session);
    let evaluated = fake.count();
    // The tie grows at the end where the right rafter sits; the heel plane of that joint moves
    // with it, so the joint is evaluated again and reports whether it still meets.
    run(
        &mut session,
        "modify.length",
        json!({"elements": [truss.tie], "end": "end", "by": 100.0}),
    );
    session.wait_idle();
    let after = tie_volume(&session);
    // 100 mm more of a 120 x 200 section, in m3.
    assert!(
        ((after - before) - 100.0 * 120.0 * 200.0 * 1e-9).abs() < 1e-12,
        "{before} {after}"
    );
    assert!(fake.count() > evaluated);
    // The joints are still there and still name the same elements.
    let joints = session.joints();
    // The right heel sits on the end face of the tie. It moved 100 mm out with it, so the notch
    // is deeper than the 60 mm allowed: the joint followed and says so, in both languages.
    let issue_of = |id: u64| joints.iter().find(|j| j.id == id).unwrap().issue.clone();
    assert!(issue_of(truss.joints[0]).is_none());
    let issue = issue_of(truss.joints[1]).expect("the right birdsmouth no longer fits");
    assert!(
        issue.en.contains("deep") && issue.en.contains("60.0"),
        "{}",
        issue.en
    );
    assert!(issue.de.contains("tief"), "{}", issue.de);
    // Undone, the joint fits again.
    run(&mut session, "edit.undo", json!({}));
    session.wait_idle();
    assert!(session.joints().iter().all(|j| j.issue.is_none()));
    run(&mut session, "edit.redo", json!({}));
    // Lengthening at the start moves the origin back and keeps the far end where it is.
    let first = session
        .elements()
        .into_iter()
        .find(|e| e.id == truss.tie)
        .unwrap();
    run(
        &mut session,
        "modify.length",
        json!({"elements": [truss.tie], "end": "start", "by": 50.0}),
    );
    let second = session
        .elements()
        .into_iter()
        .find(|e| e.id == truss.tie)
        .unwrap();
    assert_eq!(second.length, first.length + 50.0);
    let scene = session.scene();
    let item = scene.items.iter().find(|i| i.id == truss.tie).unwrap();
    assert_eq!(item.frame.origin().x, -3050.0);
}

#[test]
fn undo_everything_and_redo_everything_gives_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    build_truss(&mut session);
    run(&mut session, "list.number", json!({}));
    run(
        &mut session,
        "edit.attributes",
        json!({"elements": [1], "name": "Zugband", "material": "C24"}),
    );
    let a = dir.path().join("a.frato");
    run(&mut session, "file.save", json!({"path": a}));
    let bytes_a = std::fs::read(&a).unwrap();

    let mut undone = 0;
    loop {
        match session.execute("edit.undo", &json!({})) {
            Ok(_) => undone += 1,
            Err(CommandError::NotAvailable(_)) => break,
            Err(other) => panic!("{other:?}"),
        }
    }
    assert!(undone >= 10, "{undone}");
    assert!(session.elements().is_empty());
    assert!(session.joints().is_empty());
    assert!(session.document().redo.is_some());
    // The empty model, saved, is not the truss.
    let empty = dir.path().join("empty.frato");
    run(&mut session, "file.save", json!({"path": empty}));
    assert_ne!(std::fs::read(&empty).unwrap(), bytes_a);

    let mut redone = 0;
    while session.execute("edit.redo", &json!({})).is_ok() {
        redone += 1;
    }
    assert_eq!(redone, undone);
    let b = dir.path().join("b.frato");
    run(&mut session, "file.save", json!({"path": b}));
    assert_eq!(std::fs::read(&b).unwrap(), bytes_a);
    // And the model after redo evaluates like the first time.
    session.wait_idle();
    assert!(session.joints().iter().all(|j| j.issue.is_none()));
}
