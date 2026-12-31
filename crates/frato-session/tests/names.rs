#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::path::Path;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, Language, ListView};
use frato_io_native::{Format, Package};
use frato_session::Session;
use serde_json::{Value, json};

/// A beam 80 x 200 of this length and name, in a row of its own.
fn part(session: &mut Session, name: &str, length: f64) -> u64 {
    let y = 500.0 * session.elements().len() as f64;
    let id = beam(session, [0.0, y, 0.0], [length, y, 0.0], 80.0, 200.0);
    run(
        session,
        "edit.attributes",
        json!({"elements": [id], "name": name}),
    );
    id
}

fn value_of(session: &Session, id: u64, key: &str) -> Option<String> {
    let element = session.elements().into_iter().find(|own| own.id == id);
    element.unwrap().user.get(key).cloned()
}

/// What the cutting plan cuts: name and length of each piece, in order.
fn cut(session: &mut Session, dir: &Path) -> Vec<(String, i64)> {
    let params = json!({"stock": "13000", "kerf": 5, "trim": 0, "path": dir.join("cut.csv")});
    let outcome = run(session, "list.cutting", params);
    let mut pieces = Vec::new();
    for group in outcome.value["groups"].as_array().unwrap() {
        for bar in group["bars"].as_array().unwrap() {
            for piece in bar["pieces"].as_array().unwrap() {
                let name = piece["name"].as_str().unwrap().to_owned();
                pieces.push((name, piece["length"].as_f64().unwrap().round() as i64));
            }
        }
    }
    pieces.sort();
    pieces
}

fn lengths(table: &ListView) -> Vec<i64> {
    let at = table
        .columns
        .iter()
        .position(|c| c.key == "length")
        .unwrap();
    let mut all: Vec<i64> = (table.rows.iter())
        .map(|row| match &row.cells[at] {
            Cell::Number { value, .. } => value.round() as i64,
            Cell::Integer(value) => *value,
            other => panic!("{other:?}"),
        })
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn list_text(session: &mut Session, dir: &Path, layout: &str, language: &str) -> String {
    let path = dir.join(format!("{layout}-{language}.csv"));
    let params = json!({"path": path, "layout": layout, "language": language});
    run(session, "list.export", params);
    std::fs::read_to_string(path).unwrap()
}

fn expected(list: &[(&str, i64)]) -> Vec<(String, i64)> {
    list.iter().map(|(n, l)| ((*n).to_owned(), *l)).collect()
}

#[test]
fn the_name_sets_the_oversize_an_exact_name_beats_a_pattern_and_a_part_beats_both() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    part(&mut s, "Sparren", 4650.0);
    part(&mut s, "Sparren", 4651.0);
    part(&mut s, "Sparrenkopf", 4650.0);
    part(&mut s, "Pfette", 3000.0);
    let zange = part(&mut s, "Zange", 2000.0);
    let plain = expected(&[
        ("Pfette", 3000),
        ("Sparren", 4650),
        ("Sparren", 4651),
        ("Sparrenkopf", 4650),
        ("Zange", 2000),
    ]);
    assert_eq!(cut(&mut s, dir.path()), plain, "no table, no oversize");
    assert!(s.names().iter().all(|row| row.built_in), "empty by default");

    // The exact name: 4650 + 50 = 4700, a multiple of 100; 4651 + 50 = 4701 rounds up to 4800.
    // The pattern: 4650 + 10 = 4660, nothing to round. A row of the pattern "Zange*": 2000 + 100.
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Sparren", "add_length": 50, "round_to": 100}),
    );
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Spar*", "add_length": 10}),
    );
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Zange*", "add_length": 100}),
    );
    let with_rows = expected(&[
        ("Pfette", 3000),
        ("Sparren", 4700),
        ("Sparren", 4800),
        ("Sparrenkopf", 4660),
        ("Zange", 2100),
    ]);
    assert_eq!(cut(&mut s, dir.path()), with_rows);

    // A part with its own oversize ignores the rows: 2000 + 20.
    run(
        &mut s,
        "name.oversize",
        json!({"elements": [zange], "add_length": 20}),
    );
    let mut own = with_rows.clone();
    own[4].1 = 2020;
    assert_eq!(cut(&mut s, dir.path()), own);
    run(
        &mut s,
        "name.oversize",
        json!({"elements": [zange], "clear": true}),
    );
    assert_eq!(cut(&mut s, dir.path()), with_rows);

    // The production list keeps the finished sizes; the order list has the others.
    // (Sparren and Sparrenkopf of 4650 are equal parts, one row.)
    assert_eq!(
        lengths(&s.list("production", None).unwrap()),
        [2000, 3000, 4650, 4651]
    );
    let production = list_text(&mut s, dir.path(), "production", "en");
    let order = list_text(&mut s, dir.path(), "order", "en");
    // (With one decimal; the volume 0.048000 of the 3000 long Pfette has "4800" in it.)
    assert!(!production.contains("4700.0") && !production.contains("4800.0"));
    assert!(
        production.contains("4650.0") && production.contains("4651.0"),
        "{production}"
    );
    assert!(
        order.contains("4700.0") && order.contains("4800.0"),
        "{order}"
    );

    // Without the exact row the pattern counts: 4650 + 10, 4651 + 10.
    run(&mut s, "name.delete", json!({"pattern": "sparren"}));
    let mut pattern_only = with_rows.clone();
    pattern_only[1].1 = 4660;
    pattern_only[2].1 = 4661;
    assert_eq!(cut(&mut s, dir.path()), pattern_only);
    // Nothing is stored in the parts, so undo of the rows is all it takes to go back.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(cut(&mut s, dir.path()), with_rows);

    // A row that is not there, and a row that is built in, are refused and change nothing.
    for pattern in ["Nothing", "*sparren*"] {
        let before = fingerprint(&s);
        assert!(matches!(
            run_err(&mut s, "name.delete", json!({"pattern": pattern})),
            CommandError::Refused(_)
        ));
        assert_eq!(before, fingerprint(&s));
    }
}

#[test]
fn the_name_decides_role_lists_and_ifc_class_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let lehre = part(&mut s, "Hilfslehre", 1000.0);
    let sparren = part(&mut s, "Sparren", 3000.0);
    // Rows of the list, parts that the check looks at and parts in a BTLx file: all agree.
    let two = |s: &mut Session| {
        let rows = s.list("production", None).unwrap().rows.len();
        let checked = run(s, "model.check", json!({})).value["checked"].clone();
        assert_eq!(checked, json!(rows));
        let path = dir.path().join("t.btlx");
        run(s, "file.export_btlx", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("<Part ").count(), rows);
        rows
    };
    assert_eq!(two(&mut s), 2);

    // Role: the name makes the part auxiliary, and a new name gives it back.
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Hilfs*", "role": "auxiliary"}),
    );
    assert_eq!(two(&mut s), 1);
    assert!(s.elements().iter().any(|e| e.id == lehre && e.auxiliary));
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [lehre], "name": "Lehre"}),
    );
    assert_eq!(two(&mut s), 2);
    // What somebody says by hand of a part goes before its name, both ways.
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [lehre], "name": "Rahmen", "auxiliary": true}),
    );
    assert_eq!(two(&mut s), 1);
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Rahmen", "role": "production"}),
    );
    assert_eq!(two(&mut s), 1);
    let sort = json!({"pattern": "Rahmen", "role": "auxiliary"});
    run(&mut s, "name.set", sort);
    let by_hand = json!({"elements": [lehre], "auxiliary": false});
    run(&mut s, "edit.attributes", by_hand);
    assert_eq!(two(&mut s), 2);

    // Lists: a name that is bought but not listed for production.
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Sparren", "lists": ["order"]}),
    );
    assert!(!list_text(&mut s, dir.path(), "production", "en").contains("Sparren"));
    let bought = |s: &mut Session| {
        let pieces = cut(s, dir.path());
        pieces.iter().any(|(name, _)| name == "Sparren")
    };
    assert!(!bought(&mut s), "not in the cutting plan either");
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Sparren", "lists": ["production", "cutting"]}),
    );
    assert!(list_text(&mut s, dir.path(), "production", "en").contains("Sparren"));
    assert!(bought(&mut s));
    run(&mut s, "name.delete", json!({"pattern": "Sparren"}));
    run(&mut s, "edit.delete", json!({"elements": [sparren]}));

    // IFC: (name of the level bar, row for "Sparren", class written). The direction
    // alone would say beam for each of them; the built-in words say member and column.
    let bar = lehre;
    let cases = [
        ("Sparren", None, "IFCMEMBER"),
        ("Stütze", None, "IFCCOLUMN"),
        ("Pfette", None, "IFCBEAM"),
        ("Kantholz", None, "IFCBEAM"),
        ("Sparren", Some("beam"), "IFCBEAM"),
        ("Sparren", Some("auto"), "IFCBEAM"),
        ("Sparren", Some("covering"), "IFCCOVERING"),
        ("Sparren", Some("plate"), "IFCPLATE"),
    ];
    for (name, row, entity) in cases {
        if let Some(ifc) = row {
            run(
                &mut s,
                "name.set",
                json!({"pattern": "Sparren", "ifc": ifc}),
            );
        }
        run(
            &mut s,
            "edit.attributes",
            json!({"elements": [bar], "name": name, "auxiliary": false}),
        );
        let path = dir.path().join("t.ifc");
        run(&mut s, "file.export_ifc", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        let found: Vec<_> = ["BEAM", "COLUMN", "MEMBER", "PLATE", "COVERING"]
            .into_iter()
            .filter(|class| text.contains(&format!("=IFC{class}('")))
            .collect();
        assert_eq!(found, [&entity[3..]], "{name} {row:?}");
    }
}

/// The board is 1000 by 600 and 18 thick, so its width is 600 and its height 18.
#[test]
fn a_field_fills_itself_from_what_is_known_of_the_part() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let post = part(&mut s, "Pfosten", 3000.0);
    let board = json!({"origin": [0, 900, 0], "length": 1000, "width": 600, "thickness": 18});
    let board = made(&run(&mut s, "panel.create", board), "element");
    let set = |s: &mut Session, id: u64, params: Value| {
        let mut params = params;
        params["elements"] = json!([id]);
        run(s, "edit.attributes", params);
    };
    set(&mut s, post, json!({"material": "KVH", "comment": "x"}));
    set(&mut s, board, json!({"name": "", "material": ""}));
    run(&mut s, "field.set", json!({"key": "Los"}));
    let value = |id: u64| json!({"elements": [id], "key": "Los", "value": "7"});
    run(&mut s, "field.value", value(post));
    // German words, own fields, what nobody said leaves no gap; none at all is no value.
    for (fill, of_post, of_board) in [
        (
            "{Material}  {breite}x{Höhe}",
            Some("KVH 80x200"),
            Some("600x18"),
        ),
        ("Los {Los} / {name}", Some("Los 7 / Pfosten"), None),
        ("{group}-{nummer}", None, None),
    ] {
        run(&mut s, "field.set", json!({"key": "Etikett", "fill": fill}));
        assert_eq!(value_of(&s, post, "Etikett").as_deref(), of_post, "{fill}");
        assert_eq!(
            value_of(&s, board, "Etikett").as_deref(),
            of_board,
            "{fill}"
        );
    }
    run(&mut s, "list.number", json!({}));
    let number = s.elements().into_iter().find(|own| own.id == post);
    let number = number.unwrap().part_number.unwrap();
    assert_eq!(value_of(&s, post, "Etikett"), Some(format!("-{number}")));

    // It follows the part at once, stands in the list and in both files, and is there again after opening.
    run(
        &mut s,
        "field.set",
        json!({"key": "Etikett", "fill": "{material} {width}x{height}"}),
    );
    set(&mut s, post, json!({"material": "BSH"}));
    let list = list_text(&mut s, dir.path(), "production", "en");
    assert!(list.contains("BSH 80x200"), "{list}");
    for (command, name) in [("file.export_ifc", "a.ifc"), ("file.export_btlx", "a.btlx")] {
        let path = dir.path().join(name);
        run(&mut s, command, json!({"path": path}));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains("BSH 80x200"), "{command}");
    }
    let path = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": path}));
    assert_eq!(
        value_of(&again, post, "Etikett").as_deref(),
        Some("BSH 80x200")
    );

    // Nobody writes into it, and it fills no other one, by whatever way round.
    let typed = json!({"elements": [post], "key": "Etikett", "value": "x"});
    run_err(&mut s, "field.value", typed);
    for params in [
        json!({"key": "Los", "fill": "{Etikett}"}),
        json!({"key": "Neu", "fill": "{Neu}"}),
        json!({"key": "Neu", "fill": "{Farbton}"}),
        json!({"key": "Neu", "fill": "{name"}),
        json!({"key": "Neu", "fill": "name}"}),
        json!({"key": "Neu", "fill": "nur Text"}),
        json!({"key": "Neu", "fill": "{name}", "values": "a; b"}),
    ] {
        run_err(&mut s, "field.set", params);
    }
    run(&mut s, "field.set", json!({"key": "Kurz", "fill": "{Los}"}));
    run_err(&mut s, "field.set", json!({"key": "Los", "fill": "{name}"}));
}

/// The post runs from 0 to 3000 at y = 0, 80 wide and 200 high from there on, so its middle is at 1500, 40, 100.
#[test]
fn visible_parts_are_labelled_in_the_view_with_what_is_known_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let post = part(&mut s, "Pfosten", 3000.0);
    let rail = part(&mut s, "Riegel", 2000.0);
    let labels = |s: &mut Session| {
        s.wait_idle();
        let labels = s.scene().labels.clone().into_iter();
        labels
            .map(|own| (own.element, own.text))
            .collect::<Vec<_>>()
    };
    let both = [
        (post, "Pfosten 80".to_owned()),
        (rail, "Riegel 80".to_owned()),
    ];
    assert!(labels(&mut s).is_empty());
    run(
        &mut s,
        "field.set",
        json!({"key": "Kurz", "fill": "{name} {breite}"}),
    );
    run(&mut s, "view.labels", json!({"text": "{Kurz}"}));
    assert_eq!(labels(&mut s), both);
    let place = s.scene().labels[0].clone();
    assert_eq!(place.place.to_array(), [1500.0, 40.0, 100.0]);
    let reach = place.reach.map(|side| side.length());
    assert_eq!(reach, [1500.0, 40.0, 100.0]);

    // Saved with the drawing.
    let path = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": path}));
    assert_eq!(labels(&mut again), both);

    run(
        &mut s,
        "edit.show",
        json!({"mode": "hide", "elements": [post]}),
    );
    assert_eq!(labels(&mut s), both[1..]);
    run(&mut s, "edit.show", json!({"mode": "all"}));
    // The view leaves out the labels of what is not selected, so the scene has them all.
    let call = json!({"text": "{Kurz}", "selected": true});
    run(&mut s, "view.labels", call);
    assert_eq!(labels(&mut s), both);
    assert!(s.scene().labels.iter().all(|own| own.only_selected));
    run(&mut s, "view.labels", json!({}));
    assert!(labels(&mut s).is_empty());
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(labels(&mut s), both);
}

#[test]
fn names_and_own_fields_go_to_another_drawing_through_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("namen.json");
    let (mut a, _) = Fake::session();
    let nothing = run_err(&mut a, "file.export_names", json!({"path": path}));
    assert!(format!("{nothing:?}").contains("keine eigenen Namen"));
    run(
        &mut a,
        "name.set",
        json!({"pattern": "Sparren", "add_length": 50}),
    );
    run(
        &mut a,
        "name.set",
        json!({"pattern": "Hilf*", "role": "auxiliary"}),
    );
    run(
        &mut a,
        "field.set",
        json!({"key": "Los", "title_de": "Lieferlos", "values": "1; 2"}),
    );
    run(
        &mut a,
        "field.set",
        json!({"key": "Schild", "fill": "{name} Los {Los}"}),
    );
    run(&mut a, "file.export_names", json!({"path": path}));

    // The same name in other letters, a row that only this drawing has, and a field.
    let (mut b, _) = Fake::session();
    let rafter = part(&mut b, "Sparren", 4000.0);
    run(
        &mut b,
        "name.set",
        json!({"pattern": "Zange", "add_length": 10}),
    );
    run(
        &mut b,
        "name.set",
        json!({"pattern": "sparren", "add_length": 20}),
    );
    run(&mut b, "field.set", json!({"key": "Los"}));
    run(
        &mut b,
        "field.value",
        json!({"elements": [rafter], "key": "Los", "value": "7"}),
    );
    let rows = |s: &Session| {
        let own = s.names().into_iter().filter(|row| !row.built_in);
        own.map(|row| (row.pattern, row.add[0])).collect::<Vec<_>>()
    };
    let before = rows(&b);
    let read = run(&mut b, "file.import_names", json!({"path": path}));
    let expected = [("Zange", 10.0), ("Sparren", 50.0), ("Hilf*", 0.0)];
    assert_eq!(rows(&b), expected.map(|(name, add)| (name.to_owned(), add)));
    let field = b.fields().remove(0);
    assert_eq!(
        (field.title.de.as_str(), field.allowed.len()),
        ("Lieferlos", 2)
    );
    assert_eq!(field.used, ["7"], "the values on the parts stay");
    // The exported rule reads the name and the typed lot of the receiving part.
    assert_eq!(
        value_of(&b, rafter, "Schild").as_deref(),
        Some("Sparren Los 7")
    );
    let reread = dir.path().join("reread.json");
    run(&mut b, "file.export_names", json!({"path": reread}));
    let fields = |path: &Path| {
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["fields"].clone()
    };
    assert_eq!(fields(&path), fields(&reread));
    let said = &read.notes.last().unwrap().de;
    assert!(said.ends_with("ersetzt: sparren, Los"), "{said}");
    run(&mut b, "edit.undo", json!({}));
    assert_eq!(rows(&b), before);
    assert_eq!(value_of(&b, rafter, "Schild"), None);

    // What cannot be used is left out and counted; a file without anything of use changes nothing.
    let file =
        |version: u32, rows: Value| json!({"fratocad_names": version, "rows": rows}).to_string();
    let good = json!({"pattern": "Rofen"});
    let mixed = json!([good, {"pattern": " "}, 5, {"pattern": "ROFEN"}]);
    std::fs::write(&path, file(1, mixed)).unwrap();
    let read = run(&mut b, "file.import_names", json!({"path": path}));
    assert!(read.notes[1].de.ends_with("doppelt: 3"), "{:?}", read.notes);
    let before = rows(&b);
    assert_eq!(before.len(), 3);
    let many = (0..500).map(|at| json!({"pattern": format!("N{at}")}));
    let bad_fill = json!({
        "fratocad_names": 1,
        "rows": [{"pattern": "Other"}],
        "fields": [{
            "key": "auto_label", "kind": "text", "title_de": "Schild", "title_en": "Label",
            "fill": "{no_such_tok}"
        }],
    });
    for (hostile, message) in [
        (file(1, json!([5])), None),
        (file(1, json!({"a": 1})), None),
        (file(2, json!([good])), None),
        (file(1, many.collect()), None),
        (json!({"rows": [good]}).to_string(), None),
        (bad_fill.to_string(), Some(["auto_label", "no_such_tok"])),
        ("x".to_owned(), None),
    ] {
        std::fs::write(&path, &hostile).unwrap();
        let error = run_err(&mut b, "file.import_names", json!({"path": path}));
        if let Some(words) = message {
            let said = error.to_string();
            assert!(words.iter().all(|word| said.contains(word)), "{said}");
        }
        assert_eq!(rows(&b), before, "{hostile:.80}");
        assert_eq!(value_of(&b, rafter, "auto_label"), None);
    }
    // The last one is no file of names, so it is not written over either.
    run_err(&mut b, "file.export_names", json!({"path": path}));
    assert_eq!(std::fs::read(&path).unwrap(), b"x");
}

#[test]
fn own_fields_have_titles_choices_and_columns() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let a = part(&mut s, "Pfosten", 3000.0);
    let b = part(&mut s, "Pfosten", 2500.0);
    assert!(s.fields().is_empty());
    run(
        &mut s,
        "field.set",
        json!({"key": "Lieferant", "title_en": "Supplier", "title_de": "Händler",
            "values": "Meier; Schulz; Meier"}),
    );
    // Only the values of the list, in the drawing as typed.
    for (value, fine) in [("Meier", true), ("Müller", false), ("", true)] {
        let params = json!({"elements": [a], "key": "Lieferant", "value": value});
        if fine {
            run(&mut s, "field.value", params);
        } else {
            assert!(matches!(
                run_err(&mut s, "field.value", params),
                CommandError::BadParameter { .. }
            ));
        }
    }
    run(
        &mut s,
        "field.value",
        json!({"elements": [a, b], "key": "Lieferant", "value": "Schulz"}),
    );
    let field = s.fields().remove(0);
    assert_eq!((field.title.de.as_str(), field.kind), ("Händler", "text"));
    assert_eq!(field.allowed, ["Meier", "Schulz"]);
    assert_eq!(field.used, ["Schulz"]);

    // A number field takes numbers, with a comma or a point; a field that is not made is refused.
    run(
        &mut s,
        "field.set",
        json!({"key": "Last", "kind": "number"}),
    );
    for (value, fine) in [("12,5", true), ("viel", false), ("1e3", false)] {
        let params = json!({"elements": [a], "key": "Last", "value": value});
        assert_eq!(s.execute("field.value", &params).is_ok(), fine, "{value}");
    }
    assert!(
        s.execute(
            "field.value",
            &json!({"elements": [a], "key": "X", "value": "1"})
        )
        .is_err()
    );
    assert_eq!(
        s.fields()[1].used,
        ["12,5"],
        "the values in use are offered"
    );

    // The lists get a column per field, titled in the language of the list.
    let english = list_text(&mut s, dir.path(), "production", "en");
    let german = list_text(&mut s, dir.path(), "production", "de");
    assert!(
        english.lines().next().unwrap().contains("Supplier"),
        "{english}"
    );
    assert!(
        german.lines().next().unwrap().contains("Händler"),
        "{german}"
    );
    assert!(english.contains("Schulz"));
    let summary = list_text(&mut s, dir.path(), "material", "en");
    assert!(
        !summary.contains("Supplier"),
        "a summary has no such column"
    );

    // Deleting the field drops title and choices, not the values on the parts.
    run(&mut s, "field.delete", json!({"key": "Lieferant"}));
    assert_eq!(s.fields().len(), 1);
    assert_eq!(s.elements()[0].user["Lieferant"], "Schulz");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.fields().len(), 2);
}

#[test]
fn the_table_travels_with_the_drawing_and_an_old_file_behaves_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let (mut old, _) = Fake::session();
    part(&mut old, "Sparren", 4651.0);
    let path = dir.path().join("alt.frato");
    run(&mut old, "file.save", json!({"path": path}));

    let (mut s, _) = Fake::session();
    run(&mut s, "file.open", json!({"path": path}));
    assert!(s.names().iter().all(|row| row.built_in) && s.fields().is_empty());
    assert_eq!(cut(&mut s, dir.path()), expected(&[("Sparren", 4651)]));

    let id = s.elements()[0].id;
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Sparren", "role": "production",
        "ifc": "member", "lists": ["order", "cutting"], "colour": "#A0522D",
        "add_length": 50, "add_width": 4, "add_height": 6, "round_to": 100}),
    );
    run(
        &mut s,
        "name.oversize",
        json!({"elements": [id], "add_length": 70}),
    );
    run(
        &mut s,
        "field.set",
        json!({"key": "Lieferant", "values": "A;B"}),
    );
    let (names, fields) = (s.names(), s.fields());
    let own = names.iter().find(|row| !row.built_in).unwrap();
    assert_eq!(
        (own.add, own.round_to, own.colour.as_deref()),
        ([50.0, 4.0, 6.0], 100.0, Some("#a0522d"))
    );
    let new_path = dir.path().join("neu.frato");
    run(&mut s, "file.save", json!({"path": new_path}));

    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": new_path}));
    assert_eq!((t.names(), t.fields()), (names, fields));
    // 4651 + 70 of the part itself.
    assert_eq!(cut(&mut t, dir.path()), expected(&[("Sparren", 4721)]));
    // Deleting the part forgets its oversize; undo brings both back.
    let gone = t.elements()[0].id;
    run(&mut t, "edit.delete", json!({"elements": [gone]}));
    run(&mut t, "edit.undo", json!({}));
    assert_eq!(cut(&mut t, dir.path()), expected(&[("Sparren", 4721)]));
}

/// A drawing has the names of the window, whatever it was begun with, until they are on paper.
#[test]
fn a_drawing_has_one_language_of_names_and_that_is_the_one_of_the_window() {
    let (mut s, _) = Fake::session();
    let names = |s: &Session| -> Vec<String> {
        let elements = s.elements().into_iter();
        let mut all: Vec<_> = elements
            .flat_map(|element| [element.name, element.group, element.material])
            .collect();
        // The layers as they are typed, also those that make no parts.
        for own in s.constructions() {
            let wall = &own.params["walls"][0]["build_up"];
            let layers = ["layers_above", "layers_between", "layers_below"];
            for text in layers
                .map(|name| &own.params[name])
                .into_iter()
                .chain([wall])
            {
                let text = text.as_str().unwrap_or_default();
                all.extend(text.split("; ").map(str::to_owned));
            }
        }
        all
    };
    let has = |s: &Session, name: &str| names(s).iter().any(|own| own == name);
    let is_german = |s: &Session| {
        // "folie 2" is in the floor, and "folie 1" in the roof.
        let words = [
            ("Stud", "Ständer"),
            ("Bottom plate", "Schwelle"),
            ("Rafter", "Sparren"),
            ("Wall 1", "Wand 1"),
            ("Roof 1", "Dach 1"),
            ("Gypsum board", "Gipsplatte"),
            ("insulation 200 Mineral wool", "dämmung 200 Mineralwolle"),
            ("membrane 1 Vapour brake", "folie 1 Dampfbremse"),
            ("membrane 1 Underlay membrane", "folie 1 Unterdeckbahn"),
            (
                "studs 160 C24 + Mineral wool 035",
                "ständer 160 C24 + Mineralwolle 035",
            ),
            (
                "insulation 100 Mineral wool 035",
                "dämmung 100 Mineralwolle 035",
            ),
            ("membrane 2", "folie 2"),
        ];
        let found = words.map(|(_, de)| has(s, de));
        assert_eq!(found, [found[0]; 12], "{:?}", names(s));
        assert_eq!(words.map(|(en, _)| has(s, en)), [!found[0]; 12]);
        found[0]
    };
    let opening =
        |at: f64| json!({"wall": 1, "position": at, "width": 600, "height": 800, "sill": 900});
    let said = |notes: &[frato_command::Message], words: &str| {
        notes.iter().filter(|note| note.de.contains(words)).count()
    };

    s.speak(Language::English);
    let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0], "height": 2500});
    run(&mut s, "wall.create", wall);
    let corners = [
        [0, 9000, 0],
        [6000, 9000, 0],
        [6000, 13000, 0],
        [0, 13000, 0],
    ];
    run(
        &mut s,
        "roof.create",
        json!({"outline": corners, "height": 2500}),
    );
    run(&mut s, "roof.layers", json!({"build_up": "insulated"}));
    let floor = [
        [9000, 0, 0],
        [13000, 0, 0],
        [13000, 3000, 0],
        [9000, 3000, 0],
    ];
    let floor = json!({"outline": floor, "height": 2500});
    run(&mut s, "floor.create", floor);
    let below = json!({"below": "membrane 2; panel 12.5 Gypsum board",
        "between": "insulation 100 Mineral wool 035"});
    run(&mut s, "floor.frame", below);
    assert!(!is_german(&s));
    let own = s
        .elements()
        .into_iter()
        .find(|e| e.name == "Stud")
        .unwrap()
        .id;
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [own], "name": "Mine"}),
    );
    run(
        &mut s,
        "name.set",
        json!({"pattern": "St*d", "lists": ["order"]}),
    );

    // Switching alone changes nothing, and neither does moving.
    s.speak(Language::German);
    run(
        &mut s,
        "modify.move",
        json!({"elements": [own], "by": [0, 0, 10]}),
    );
    assert!(!is_german(&s));
    // The next change of a wall takes the roof along. The row of the table goes on counting.
    let outcome = run(&mut s, "wall.opening", opening(1000.0));
    assert!(is_german(&s) && has(&s, "Mine"));
    assert_eq!(
        said(&outcome.notes, "jetzt deutsche Namen"),
        1,
        "{:?}",
        outcome.notes
    );
    let row = s.names().into_iter().find(|row| row.pattern == "Ständer");
    assert_eq!(row.unwrap().lists, Some(vec!["order".to_owned()]));
    run(&mut s, "edit.undo", json!({}));
    assert!(!is_german(&s));
    run(&mut s, "edit.redo", json!({}));

    // Numbers stand on paper in the workshop: the names stay, new ones are like them, and that is said
    // once, with the line that changes them.
    run(&mut s, "list.number", json!({}));
    s.speak(Language::English);
    let outcome = run(&mut s, "wall.opening", opening(2500.0));
    assert!(is_german(&s));
    assert_eq!(said(&outcome.notes, "wanddaten 1 sprache=englisch"), 1);
    let outcome = run(&mut s, "wall.opening", opening(4000.0));
    assert_eq!(said(&outcome.notes, "sprache=englisch"), 0);
    run(&mut s, "wall.edit", json!({"wall": 1, "language": "en"}));
    assert!(!is_german(&s));
}

/// Whatever has names on paper, what is new gets its names in the same language, also if it is of another kind.
#[test]
fn names_on_paper_decide_for_every_kind_of_construction() {
    let outline = |y: i32| {
        [
            [0, y, 0],
            [6000, y, 0],
            [6000, y + 4000, 0],
            [0, y + 4000, 0],
        ]
    };
    let kinds = [
        (
            "wall.create",
            json!({"start": [0, 0, 0], "end": [6000, 0, 0], "height": 2500}),
            ("Wall 1", "Wand 1"),
        ),
        (
            "roof.create",
            json!({"outline": outline(9000), "height": 2500}),
            ("Roof 1", "Dach 1"),
        ),
        (
            "floor.create",
            json!({"outline": outline(18000), "height": 2500}),
            ("Floor 1", "Decke 1"),
        ),
    ];
    for first in 0..kinds.len() {
        let (mut s, _) = Fake::session();
        s.speak(Language::English);
        run(&mut s, kinds[first].0, kinds[first].1.clone());
        run(&mut s, "list.number", json!({}));
        s.speak(Language::German);
        for (id, params, _) in kinds.iter().filter(|own| own.0 != kinds[first].0) {
            run(&mut s, id, params.clone());
        }
        let groups: Vec<String> = s.elements().into_iter().map(|own| own.group).collect();
        let has = |name: &str| groups.iter().any(|own| own == name);
        for (_, _, (en, de)) in &kinds {
            assert!(has(en) && !has(de), "{} first: {en}", kinds[first].0);
        }
    }
}

/// What the program ships as details has a name in each language, and a wall knows the one it was built
/// with.
#[test]
fn details_are_found_by_their_name_in_either_language() {
    let (mut s, _) = Fake::session();
    s.speak(Language::English);
    let group = s.detail_groups().remove(0);
    let window = |group: &frato_command::DetailGroupView| {
        let mut details = group.details.iter();
        details
            .find(|own| own.situation == "window")
            .unwrap()
            .name
            .clone()
    };
    let (en, de) = (window(&group).en, window(&group).de);
    assert_ne!(en, de);
    let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0], "height": 2500,
        "details": group.name.en});
    run(&mut s, "wall.create", wall);
    let mut opening = json!({"wall": 1, "position": 1000, "width": 600, "height": 800, "sill": 900,
        "detail": en});
    run(&mut s, "wall.opening", opening.clone());
    // The group of the drawing has English names; in a German window either name is right.
    s.speak(Language::German);
    for (position, name) in [(2500, &de), (4000, &en)] {
        opening["position"] = json!(position);
        opening["detail"] = json!(name);
        run(&mut s, "wall.opening", opening.clone());
    }
    let named = json!({"wall": 1, "details": group.name.de});
    run(&mut s, "wall.edit", named);
}

/// The colours are those of the palette: red d3 2f 2f, blue 1f 5f c4.
#[test]
fn a_part_has_its_own_colour_else_that_of_its_name_and_carries_it_everywhere() {
    const RED: [u8; 3] = [0xd3, 0x2f, 0x2f];
    const BLUE: [u8; 3] = [0x1f, 0x5f, 0xc4];
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let red = part(&mut s, "Sparren", 4000.0);
    let by_name = part(&mut s, "Sparren", 4000.0);
    let plain = part(&mut s, "Pfette", 3000.0);
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [red, by_name, plain], "material": "C24"}),
    );
    let give = |s: &mut Session, id: u64, colour: &str| {
        let params = json!({"elements": [id], "colour": colour});
        run(s, "edit.attributes", params);
    };
    let paints = |s: &mut Session| -> Vec<Option<[u8; 3]>> {
        s.wait_idle();
        s.scene().items.iter().map(|item| item.paint).collect()
    };
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Spar*", "colour": "blau"}),
    );
    give(&mut s, red, "Rot");
    assert_eq!(s.document().undo.unwrap().de, "Farbe ändern");
    assert_eq!(paints(&mut s), [Some(RED), Some(BLUE), None]);
    // The view of an element holds only what was given to the element itself.
    let own = |s: &Session| -> Vec<String> {
        let all = s.elements().into_iter();
        all.map(|element| element.colour).collect()
    };
    assert_eq!(own(&s), ["#d32f2f", "", ""]);

    // Something that is no colour changes nothing.
    let bad = json!({"elements": [red], "colour": "Fichte"});
    let refused = run_err(&mut s, "edit.attributes", bad);
    assert!(
        matches!(&refused, CommandError::BadParameter { name, .. } if name == "colour"),
        "{refused:?}"
    );
    assert_eq!(own(&s), ["#d32f2f", "", ""]);

    // Alike is what looks alike, wherever the colour comes from: the second part is blue by its name, the
    // third has the tone of softwood by its material.
    for (own, of, alike) in [
        ("rot", by_name, vec![by_name]),
        ("blau", by_name, vec![red, by_name]),
        ("#cc9e66", plain, vec![red, plain]),
    ] {
        give(&mut s, red, own);
        run(&mut s, "edit.select", json!({"elements": [of]}));
        let like = json!({"elements": [of], "by": ["colour"]});
        run(&mut s, "edit.select_like", like);
        assert_eq!(s.selection(), alike, "{own}");
    }
    give(&mut s, red, "rot");

    // A new beam made like the red one is red, too.
    let like = json!({"start": [0, 9000, 0], "end": [2000, 9000, 0], "like": red});
    let made = run(&mut s, "beam.create", like).value["element"].clone();
    let made = made.as_u64().unwrap();
    assert_eq!(own(&s), ["#d32f2f", "", "", "#d32f2f"]);

    // The list has the colour only if it is asked for, and then a row for each colour: the two rafters of
    // 4000 are one position beside the one of 2000, and one of them is red. A part that only has the colour of its material, here #cc9e66, has none in the
    // list.
    let list = |s: &mut Session, colour: bool| {
        let path = dir.path().join("liste.csv");
        let params = json!({"path": path, "colour": colour, "language": "de"});
        run(s, "list.export", params);
        let text = std::fs::read_to_string(path).unwrap();
        let words = ["Farbe", "Rot", "Blau", "#cc9e66", "Sparren"];
        words.map(|word| text.matches(word).count())
    };
    assert_eq!(list(&mut s, false), [0, 0, 0, 0, 2]);
    assert_eq!(list(&mut s, true), [1, 2, 1, 0, 3]);
    // A list has 100 columns at most; own fields leave room for the colour.
    for n in 0..100 {
        run(&mut s, "field.set", json!({"key": format!("F{n}")}));
    }
    assert_eq!(list(&mut s, true), [1, 2, 1, 0, 3]);

    // In an IFC file three bodies have a colour: two are red and one is blue. The colour of the material, which all
    // four share, is that of the material there too.
    let ifc = dir.path().join("a.ifc");
    run(&mut s, "file.export_ifc", json!({"path": ifc}));
    let text = std::fs::read_to_string(&ifc).unwrap();
    assert_eq!(text.matches("=IFCSTYLEDITEM(#").count(), 3);
    assert_eq!(text.matches("=IFCSTYLEDITEM($,").count(), 1);
    assert_eq!(text.matches("=IFCSURFACESTYLE(").count(), 3);
    // Read again they have them, but for what they show anyway by their name or, like the purlin now, by their
    // material.
    give(&mut s, plain, "#cc9e66");
    run(&mut s, "file.export_ifc", json!({"path": ifc}));
    run(&mut s, "edit.undo", json!({}));
    let text = std::fs::read_to_string(&ifc).unwrap();
    assert_eq!(text.matches("=IFCSTYLEDITEM(#").count(), 4);
    for (names, of_name) in [(false, "#1f5fc4"), (true, "")] {
        let (mut t, _) = Fake::session();
        if names {
            let row = json!({"pattern": "Spar*", "colour": "blau"});
            run(&mut t, "name.set", row);
        }
        run(&mut t, "file.import_ifc", json!({"path": ifc}));
        assert_eq!(own(&t), ["#d32f2f", of_name, "", "#d32f2f"]);
    }

    // `ohne` gives the part back to its name, and undo brings the red back.
    give(&mut s, red, "ohne");
    assert_eq!(paints(&mut s)[0], Some(BLUE));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.delete", json!({"elements": [made]}));

    // The file keeps it, and what is no colour in a file is none.
    let path = dir.path().join("a.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let format = Format::new(&[]);
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    let text = document.to_string();
    assert_eq!(text.matches("#d32f2f").count(), 1, "{text}");
    let (mut t, _) = Fake::session();
    run(&mut t, "file.open", json!({"path": path}));
    assert_eq!(own(&t), ["#d32f2f", "", ""]);
    for none in [json!("#d32f2"), json!(123), json!(["rot"]), Value::Null] {
        document = serde_json::from_str(&text.replace("\"#d32f2f\"", &none.to_string())).unwrap();
        format.save(&path, &Package::new(document)).unwrap();
        run(&mut t, "file.open", json!({"path": path}));
        assert_eq!(own(&t), ["", "", ""], "{none}");
    }
}

/// The colour of one stud is handwork: a wall that gets higher makes its other parts anew and leaves it.
#[test]
fn attributes_go_over_from_one_part_to_others_as_far_as_it_has_them_or_as_told() {
    let (mut s, _) = Fake::session();
    let from = part(&mut s, "Sparren", 4000.0);
    let to = part(&mut s, "Balken", 3000.0);
    let attributes = json!({"elements": [from], "material": "C24", "colour": "#a0522d", "comment": "oben", "section": "100x240"});
    run(&mut s, "edit.attributes", attributes);
    let attributes = json!({"elements": [to], "group": "Bund 1", "comment": "unten"});
    run(&mut s, "edit.attributes", attributes);
    let oversize = json!({"elements": [from], "add_length": 50});
    run(&mut s, "name.oversize", oversize);
    let panel = json!({"origin": [0, 9000, 0], "length": 1000, "width": 500, "thickness": 18, "name": "Platte"});
    let panel = made(&run(&mut s, "panel.create", panel), "element");
    let is = |s: &Session, id: u64| {
        let all = s.elements();
        let own = all.iter().find(|own| own.id == id).unwrap();
        let texts = [
            &own.name,
            &own.group,
            &own.material,
            &own.colour,
            &own.comment,
        ];
        (texts.map(String::clone), own.width, own.height)
    };
    let texts = |texts: [&str; 5]| texts.map(str::to_owned);

    // The group and the section stay: the one has none, and nobody asked for the other.
    let call = json!({"from": from, "elements": [from, to]});
    let outcome = run(&mut s, "edit.inherit", call.clone());
    assert_eq!(outcome.changed.len(), 1);
    let expected = texts(["Sparren", "Bund 1", "C24", "#a0522d", "unten"]);
    assert_eq!(is(&s, to), (expected, 80.0, 200.0));
    // Again it changes nothing, and that is no step.
    let step = s.document().undo;
    assert_eq!(run(&mut s, "edit.inherit", call).notes.len(), 1);
    assert_eq!(s.document().undo, step);

    // As told, with what is empty. The panel has no width and height to change, but takes the rest.
    let by = json!({"by": ["group", "comment", "section", "oversize"]});
    let preset = json!({"kind": "edit.inherit", "name": "Maße", "params": by});
    run(&mut s, "preset.save", preset);
    let call = json!({"from": from, "elements": [to, panel], "preset": "Maße"});
    let outcome = run(&mut s, "edit.inherit", call);
    assert!(
        outcome
            .notes
            .iter()
            .any(|note| note.en.contains("do not belong"))
    );
    let expected = texts(["Sparren", "", "C24", "#a0522d", "oben"]);
    assert_eq!(is(&s, to), (expected, 100.0, 240.0));
    assert_eq!(is(&s, panel).0, texts(["Platte", "", "", "", "oben"]));
    let dir = tempfile::tempdir().unwrap();
    let cut = cut(&mut s, dir.path());
    assert_eq!(cut, self::expected(&[("Sparren", 3050), ("Sparren", 4050)]));

    // One step back takes all of it away.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((is(&s, to).1, is(&s, panel).0[4].as_str()), (80.0, ""));

    // Nothing to hand on, nobody to take it, and a section that none can take.
    let bare = beam(&mut s, [0.0, 9e3, 0.0], [1e3, 9e3, 0.0], 80.0, 80.0);
    for call in [
        json!({"from": bare, "elements": [to]}),
        json!({"from": from, "elements": [from]}),
        json!({"from": from, "elements": [panel], "by": ["name", "section"]}),
    ] {
        let before = fingerprint(&s);
        run_err(&mut s, "edit.inherit", call);
        assert_eq!(fingerprint(&s), before);
    }
}

#[test]
fn a_colour_given_to_a_part_of_a_wall_stays_when_the_wall_is_made_again() {
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "wall.create",
        json!({"start": [0, 0, 0], "end": [3000, 0, 0], "height": 2500}),
    );
    let studs = |s: &Session| -> Vec<(u64, String, f64)> {
        let all = s.elements().into_iter();
        let studs = all.filter(|element| element.name == "Ständer");
        studs.map(|e| (e.id, e.colour, e.length)).collect()
    };
    let (id, _, length) = studs(&s)[1].clone();
    run(
        &mut s,
        "edit.attributes",
        json!({"elements": [id], "colour": "grün"}),
    );
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2700}));
    let after = studs(&s);
    let coloured: Vec<_> = after.iter().filter(|stud| !stud.1.is_empty()).collect();
    assert_eq!(coloured, [&(id, "#2e8b3d".to_owned(), length + 200.0)]);

    // A turned copy of the wall has it, too, also when the copy is made again, and so has a stud of another width.
    let all: Vec<u64> = s.elements().into_iter().map(|e| e.id).collect();
    let turned = json!({"elements": all, "way": "turn", "about": "z", "centre": [0, -9000, 0], "angle": 1.0});
    run(&mut s, "modify.copy", turned);
    run(&mut s, "wall.edit", json!({"wall": 2, "height": 2600}));
    let wider = json!({"elements": [id], "way": "width", "change": 20});
    run(&mut s, "modify.stretch", wider);
    let after = studs(&s);
    let coloured: Vec<_> = after.iter().filter(|stud| stud.1 == "#2e8b3d").collect();
    let lengths: Vec<f64> = coloured.iter().map(|stud| stud.2 - length).collect();
    assert_eq!(lengths, [200.0, 100.0]);
}
