#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
//! What the program around the session needs for templates, copies and the stock of the cutting plan.

mod common;

use common::*;
use frato_command::CommandHost;
use serde_json::json;

#[test]
fn a_new_drawing_starts_from_the_template_and_never_saves_over_it() {
    let dir = tempfile::tempdir().unwrap();
    let template = dir.path().join("Vorlage.frato");
    let (mut maker, _) = Fake::session();
    beam(&mut maker, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    run(&mut maker, "file.save", json!({"path": template}));
    let before = std::fs::read(&template).unwrap();

    let (mut session, _) = Fake::session();
    session.set_template(Some(template.clone()));
    let outcome = run(&mut session, "file.new", json!({}));
    assert_eq!(session.elements().len(), 1, "the template's beam is there");
    assert!(outcome.notes.is_empty());
    assert!(session.document().path.is_none());
    assert!(!session.document().modified);
    // Saving has to ask for a name: the template is not the file of this drawing.
    assert!(matches!(
        run_err(&mut session, "file.save", json!({})),
        frato_command::CommandError::NotAvailable(_)
    ));
    assert_eq!(std::fs::read(&template).unwrap(), before);

    // A template that cannot be read gives an empty drawing and says so.
    std::fs::write(&template, b"junk").unwrap();
    let outcome = run(&mut session, "file.new", json!({"discard": true}));
    assert!(session.elements().is_empty());
    assert!(outcome.notes[0].de.contains("Vorlage"));
}

#[test]
fn a_copy_comes_back_unsaved_under_the_name_of_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 80.0, 200.0);
    let a = dir.path().join("A");
    let b = dir.path().join("B");
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let original = a.join("Dach.frato");
    run(&mut session, "file.save", json!({"path": original}));
    beam(
        &mut session,
        [0.0, 500.0, 0.0],
        [1000.0, 500.0, 0.0],
        80.0,
        200.0,
    );
    for folder in [&a, &b] {
        run(
            &mut session,
            "list.export",
            json!({"path":folder.join("out.csv")}),
        );
    }
    let copy = dir.path().join("copy.frato");
    session.copy_job().write(&copy).unwrap();
    // Writing the copy changes nothing about the drawing.
    assert!(session.document().modified);
    assert_eq!(session.document().path.as_deref(), Some(original.as_path()));

    let (mut again, _) = Fake::session();
    again.restore_copy(&copy, Some(original.clone())).unwrap();
    assert_eq!(again.elements().len(), 2);
    assert!(
        again.document().modified,
        "the changes are still to be saved"
    );
    assert_eq!(again.document().path.as_deref(), Some(original.as_path()));
    // Work that would be lost is not replaced.
    assert!(again.restore_copy(&copy, None).is_err());
    let rows = again.exports();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.stale && !row.permitted));
    run(
        &mut again,
        "list.export",
        json!({"path":a.join("out.csv"), "language":"en"}),
    );
    assert_eq!(again.exports().len(), 2);
    assert_eq!(again.exports()[0].number, rows[0].number);
    assert_eq!(again.exports()[0].values, json!({"language":"en"}));
    let saved = run(
        &mut again,
        "file.save",
        json!({"path":b.join("Dach.frato")}),
    );
    assert!(
        saved
            .notes
            .iter()
            .any(|note| note.en.contains("#1:") && note.en.contains("#2:"))
    );
    for (row, folder) in again.exports().iter().zip([a, b]) {
        assert!(std::path::Path::new(&row.file).is_absolute());
        assert_eq!(
            std::fs::canonicalize(&row.file).unwrap(),
            std::fs::canonicalize(folder.join("out.csv")).unwrap()
        );
        assert!(!row.permitted);
    }
}
