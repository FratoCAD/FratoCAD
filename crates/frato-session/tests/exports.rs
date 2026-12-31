#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
mod common;

use common::{Fake, beam, newest, run, run_err};
use frato_command::CommandHost;
use frato_session::ExportStore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Mutex;

#[derive(Default)]
struct OneDrawing(Mutex<Option<Value>>);

impl ExportStore for OneDrawing {
    fn get(&self, _: &Path) -> Option<Value> {
        self.0.lock().unwrap().clone()
    }
    fn replace(&self, _: &Path, _: Option<&Value>, value: Value) -> bool {
        *self.0.lock().unwrap() = Some(value);
        true
    }
}

// Losing the implicit selection would export every part next time. History ids
// must not survive the archive, but the distinction between old and current must.
#[test]
fn the_selected_btlx_and_the_current_list_survive_a_save() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (mut s, _) = Fake::session();
    s.set_export_store(Box::<OneDrawing>::default(), true);
    let id = beam(&mut s, [0.; 3], [1000., 0., 0.], 80., 120.);
    beam(&mut s, [0., 300., 0.], [1200., 300., 0.], 80., 120.);
    run(&mut s, "edit.select", json!({"elements":[id]}));
    let target = root.join("parts.btlx");
    run(&mut s, "file.export_btlx", json!({"path":target}));
    assert!(Path::new(&s.exports()[0].file).is_absolute());
    run(
        &mut s,
        "edit.attributes",
        json!({"elements":[id],"name":"Rafter"}),
    );
    assert!(s.exports()[0].stale);
    run(&mut s, "edit.undo", json!({}));
    assert!(!s.exports()[0].stale && s.document().redo.is_some());
    run(&mut s, "edit.redo", json!({}));
    let list = root.join("parts.csv");
    run(&mut s, "list.export", json!({"path":list}));
    let number = s.exports()[1].number;
    run(&mut s, "list.export", json!({"path":list,"language":"en"}));
    let drawing = root.join("roof.frato");
    run(&mut s, "file.save", json!({"path":drawing}));
    let loaded = newest().load::<Value>(&drawing).unwrap();
    assert_eq!(loaded.source_version, 1);
    let stored = &loaded.package.document["exports"];
    assert_eq!(stored[0]["stale"], true);
    assert_eq!(stored[1]["stale"], false);
    assert!(!stored.to_string().contains("permit"));
    run(&mut s, "file.open", json!({"path":drawing}));
    let rows = s.exports();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].stale && rows[0].permitted && rows[0].file == "parts.btlx");
    assert_eq!(rows[0].values, json!({"elements":[id]}));
    assert!(
        !rows[1].stale && rows[1].number == number && rows[1].values == json!({"language":"en"})
    );
    assert!(s.forget_export(number).unwrap());
    run(&mut s, "list.export", json!({"path":list}));
    assert_ne!(s.exports()[1].number, number);
    assert!(!s.document().modified);
}

#[test]
fn save_as_keeps_colliding_outputs_at_their_original_files() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("A"), dir.path().join("B"));
    for folder in [&a, &b] {
        std::fs::create_dir(folder).unwrap();
    }
    let (mut s, _) = Fake::session();
    beam(&mut s, [0.; 3], [1000., 0., 0.], 80., 120.);
    run(&mut s, "file.save", json!({"path":a.join("house.frato")}));
    // Only the first two names collide on moving. Case alone replaces
    // a row, but Windows does not fold ß to SS, ı to I or ſ to S.
    for file in [
        a.join("out.csv"),
        b.join("out.csv"),
        a.join("Straße.csv"),
        a.join("Strasse.csv"),
        a.join("birk.csv"),
        a.join("bırk.csv"),
        a.join("straſe.csv"),
        a.join("strase.csv"),
        a.join("BIRK.CSV"),
    ] {
        run(&mut s, "list.export", json!({"path":file}));
    }
    // A second name in A rechecks the stamps on both actual files.
    run(&mut s, "file.save", json!({"path":a.join("other.frato")}));
    assert!(s.exports().iter().skip(2).all(|row| row.permitted));
    let save = json!({"path":b.join("house.frato")});
    let saved = run(&mut s, "file.save", save.clone());
    assert!(
        saved
            .notes
            .iter()
            .any(|note| note.en.contains("#1:") && note.en.contains("#2:"))
    );
    run(&mut s, "file.open", save);
    let rows = s.exports();
    assert_eq!(rows.len(), 8);
    for (row, folder) in rows.iter().zip([&a, &b]) {
        assert!(Path::new(&row.file).is_absolute());
        assert_eq!(
            std::fs::canonicalize(&row.file).unwrap(),
            std::fs::canonicalize(folder.join("out.csv")).unwrap()
        );
    }
    assert_eq!(
        (rows[2].file.as_str(), rows[3].file.as_str()),
        ("Straße.csv", "Strasse.csv")
    );
    run(
        &mut s,
        "list.export",
        json!({"path":b.join("out.csv"),"language":"en"}),
    );
    assert_eq!(s.exports().len(), 8);
    assert_eq!(s.exports()[1].values, json!({"language":"en"}));
}

#[test]
fn an_output_cannot_replace_the_open_drawing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    beam(&mut s, [0.; 3], [1000., 0., 0.], 80., 120.);
    let path = dir.path().join("house.frato");
    run(&mut s, "file.save", json!({"path":path}));
    let before = std::fs::read(&path).unwrap();
    let error = run_err(
        &mut s,
        "file.export_ifc",
        json!({"path":dir.path().join("HOUSE.frato")}),
    );
    assert!(
        matches!(error, frato_command::CommandError::Refused(note) if note.en.contains("open drawing"))
    );
    assert_eq!(std::fs::read(path).unwrap(), before);
    assert!(s.exports().is_empty());
}

// A drawing cannot smuggle a path through parameters, assert local authority,
// or bypass the 200th slot with malformed rows. Future commands remain inert.
#[test]
fn foreign_rows_are_data_not_instructions() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let path = dir.path().join("foreign.frato");
    let plain = dir.path().join("plain.frato");
    run(&mut s, "file.save", json!({"path":plain}));
    let format = frato_io_native::Format::new(&[]);
    let mut package = format.load::<Value>(&plain).unwrap().package;
    let mut rows: Vec<_> = (1..=201)
        .map(|i| {
            json!({
                "number":i,"command":"list.export","values":{},"file":format!("out-{i}.csv"),
                "written":0,"stale":false
            })
        })
        .collect();
    rows[0]["command"] = json!("future.export");
    rows[1]["file"] = json!("//server/share/test.csv");
    rows[2]["values"] = json!({"path":"second.csv"});
    rows[3]["permit"] = json!(true);
    rows[4]["number"] = json!(1);
    rows[5]["values"] = json!({"name":"x".repeat(65536)});
    rows[6] = Value::Null;
    package.document["exports"] = json!(rows);
    format.save(&path, &package).unwrap();
    let opened = run(&mut s, "file.open", json!({"path":path}));
    assert!(
        opened
            .notes
            .iter()
            .any(|note| note.en.contains("Skipped 6"))
    );
    let rows = s.exports();
    assert_eq!(rows.len(), 195);
    assert!(
        rows.iter()
            .all(|row| row.stale && !row.permitted && row.number <= 200)
    );
    assert_eq!(rows[0].command, "future.export");
    assert_eq!(rows[1].file, "//server/share/test.csv");
    assert!(!dir.path().join("out-8.csv").exists());
    run(&mut s, "file.save", json!({}));
    let saved = format.load::<Value>(&path).unwrap().package.document;
    assert_eq!(saved["exports"][0]["command"], "future.export");
    s.set_template(Some(path));
    run(&mut s, "file.new", json!({}));
    assert!(s.exports().is_empty());
}

#[test]
fn a_list_goes_only_into_a_file_with_an_ending_of_a_list() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    beam(&mut s, [0.; 3], [1000., 0., 0.], 80., 120.);
    let outline = json!([[0, 0, 0], [6000, 0, 0], [6000, 5000, 0], [0, 5000, 0]]);
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"pitch":0.7,"height":2500}),
    );
    let wall = json!({"start":[0,0,0],"end":[6000,0,0],"height":2500,"build_up":"frame"});
    run(&mut s, "wall.create", wall);
    run(&mut s, "windows.create", json!({"wall":1,"position":1500}));
    let lists = "export cutting boards insulation hardware sheathing_fasteners element_screws \
                 assemblies roof windows u_value envelope energy";
    for id in lists.split_whitespace().map(|list| format!("list.{list}")) {
        for name in ["list.cmd", "list.csv.url", "list"] {
            let path = dir.path().join(name);
            let error = run_err(&mut s, &id, json!({"path":path})).to_string();
            assert!(error.contains(".xlsx, .csv, .pdf"), "{id} {name}: {error}");
            assert!(!path.exists(), "{id} {name}");
        }
    }
    let each = json!({"path":dir.path().join("list.txt"),"each":"storey"});
    run_err(&mut s, "list.export", each);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
