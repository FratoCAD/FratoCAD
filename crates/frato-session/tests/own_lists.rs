#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
//! Lists of one's own: made by commands, written with `list.export`, handed on as files.

mod common;

use std::collections::BTreeSet;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, ListView, PartFilter};
use frato_session::Session;
use serde_json::{Value, json};

/// Two rafters of 2 m, a purlin of 3 m and a post of 1 m in another group, all 100 x 200 of C24:
/// 0.02 m2 * 420 kg/m3 = 8.4 kg for each metre.
fn drawing() -> Session {
    let (mut s, _) = Fake::session();
    let mut at = 0.0;
    for (name, group, length) in [
        ("Sparren", "Dach", 2000.0),
        ("Sparren", "Dach", 2000.0),
        ("Pfette", "Dach", 3000.0),
        ("Pfosten", "Wand", 1000.0),
    ] {
        at += 500.0;
        let id = beam(&mut s, [0.0, at, 0.0], [length, at, 0.0], 100.0, 200.0);
        let values = json!({"elements": [id], "name": name, "group": group, "material": "C24"});
        run(&mut s, "edit.attributes", values);
    }
    s
}

fn shown(list: &ListView) -> Vec<Vec<String>> {
    let text = |cell: &Cell| match cell {
        Cell::Empty => String::new(),
        Cell::Text(text) => text.clone(),
        Cell::Integer(value) => value.to_string(),
        Cell::Number { value, decimals } => format!("{value:.*}", usize::from(*decimals)),
    };
    let row = |cells: &[Cell]| cells.iter().map(text).collect::<Vec<_>>();
    let mut rows: Vec<Vec<String>> = list.rows.iter().map(|r| row(&r.cells)).collect();
    if !list.totals.is_empty() {
        rows.push(row(&list.totals));
    }
    rows
}

fn load(s: &mut Session) {
    let list = json!({"name": "Ladeliste", "columns": "Anzahl; Name; Länge:m:2:Länge fertig; weight::1",
        "sort": "Gewicht ab", "only_groups": "Dach", "total": true, "merge": true});
    run(s, "list.layout", list);
}

#[test]
fn a_list_of_ones_own_shows_what_was_chosen() {
    let mut s = drawing();
    load(&mut s);
    let list = s.list("own:Ladeliste", None).unwrap();
    // Two rafters of 2 m weigh 2 * 2 * 8.4 = 33.6 kg, the purlin 3 * 8.4 = 25.2; the post is in another group.
    assert_eq!(
        shown(&list),
        [
            ["2", "Sparren", "2.00", "33.6"],
            ["1", "Pfette", "3.00", "25.2"],
            ["3", "Σ", "", "58.8"]
        ]
    );
    assert_eq!(list.columns[2].label.de, "Länge fertig");
    // What is not named stays; the group of the command narrows the list further.
    let more = json!({"name": "ladeliste", "merge": false, "total": false, "subtotals": "Name",
        "columns": "count; name", "new_name": "Fuhre"});
    run(&mut s, "list.layout", more);
    assert!(s.lists().iter().any(|list| list.title.de == "Fuhre"));
    let rows = shown(&s.list("own:Fuhre", Some("D*")).unwrap());
    let expected = [
        ["1", "Pfette"],
        ["1", "Σ Pfette"],
        ["1", "Sparren"],
        ["1", "Sparren"],
        ["2", "Σ Sparren"],
    ];
    assert_eq!(rows, expected);
    assert!(s.list("own:Fuhre", Some("Wand")).unwrap().rows.is_empty());
    // Only sheets: there are none here. All kinds are as good as no choice.
    for (kinds, count) in [
        (json!(["panel"]), 0),
        (json!(["rect", "round", "panel"]), 5),
    ] {
        let only = json!({"name": "Fuhre", "only_sections": kinds});
        run(&mut s, "list.layout", only);
        assert_eq!(s.list("own:Fuhre", None).unwrap().rows.len(), count);
    }
    // A name that is kept out of the delivered list is kept out of the one that began with it.
    run(
        &mut s,
        "name.set",
        json!({"pattern": "Pfette", "lists": ["order"]}),
    );
    assert_eq!(s.list("own:Fuhre", None).unwrap().rows.len(), 3);
    // The answer for people names what there is.
    let said = run(&mut s, "list.layouts", json!({})).notes;
    assert!(said[0].de.contains("Fuhre") && said[1].de.contains("Laufmeter"));
    run(&mut s, "list.layout_delete", json!({"name": "Fuhre"}));
    assert!(s.lists().iter().all(|list| list.title.de != "Fuhre"));
}

/// A formula is typed with the headings of the fields, also with one that has a stroke in it and with the title of an own
/// field, and kept with their keys.
#[test]
fn a_column_is_worked_out_from_others() {
    let mut s = drawing();
    let hours = json!({"key": "std", "title_de": "Stunden je Stück", "kind": "number"});
    run(&mut s, "field.set", hours);
    let posts = json!({"elements": [1, 2], "key": "std", "value": "0,25"});
    run(&mut s, "field.value", posts);
    let list = json!({"name": "Kalkulation", "merge": true, "total": true, "sort": "Name",
        "columns": "Name; =Gewicht/Laufmeter::1:kg je Meter; =2*Bestell-Laufmeter; =Stunden je Stück * Anzahl"});
    run(&mut s, "list.layout", list);
    let view = s.list("own:Kalkulation", None).unwrap();
    // 8.4 kg on each metre; twice 3, 1 and 2 * 2 metres; a quarter of an hour for each rafter.
    assert_eq!(
        shown(&view),
        [
            ["Pfette", "8.4", "6.00", ""],
            ["Pfosten", "8.4", "2.00", ""],
            ["Sparren", "8.4", "8.00", "0.50"],
            ["Σ", "", "16.00", "0.50"],
        ]
    );
    let labels: Vec<&str> = view.columns.iter().map(|c| c.label.de.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Name",
            "kg je Meter",
            "2 * Bestell-Laufmeter",
            "Stunden je Stück * Anzahl"
        ]
    );
    let kept = s.layouts().into_iter().find(|list| list.is_own).unwrap();
    let kept: Vec<String> = kept.columns.into_iter().map(|c| c.field).collect();
    assert_eq!(
        kept,
        [
            "name",
            "=weight/running_metres",
            "=2*order_running_metres",
            "=[attr:std]*count"
        ]
    );
    // What cannot be read is told from where on, and the list stays.
    for (columns, rest) in [("=Anzahl*Name", "Name"), ("=(Länge+2", "")] {
        let wrong = json!({"name": "Kalkulation", "columns": columns});
        let error = run_err(&mut s, "list.layout", wrong);
        let CommandError::BadParameter { message, .. } = error else {
            panic!("{columns}: {error:?}");
        };
        assert!(
            message.de.contains(&format!("ab „{rest}“")),
            "{}",
            message.de
        );
    }
    let groups = json!({"name": "Kalkulation", "subtotals": "=Anzahl*2"});
    let error = run_err(&mut s, "list.layout", groups);
    assert!(
        matches!(&error, CommandError::BadParameter { name, .. } if name == "subtotals"),
        "{error:?}"
    );
    assert_eq!(shown(&s.list("own:Kalkulation", None).unwrap()).len(), 4);
}

// The wall of 6000 in elements of up to 4000 has two, and the post stands in none.
#[test]
fn a_list_says_in_which_element_a_part_is() {
    let (mut s, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [6000, 0, 0]});
    run(&mut s, "wall.create", wall);
    run(&mut s, "wall.divide", json!({"longest": 4000}));
    beam(
        &mut s,
        [0.0, 9000.0, 0.0],
        [0.0, 9000.0, 2000.0],
        60.0,
        60.0,
    );
    let list = json!({"name": "Element", "columns": "element_number; element; Anzahl",
        "sort": "Elementnr.", "merge": true});
    run(&mut s, "list.layout", list);
    let rows = shown(&s.list("own:Element", None).unwrap());
    // The last row is the total.
    let homes: BTreeSet<[&str; 2]> = rows[..rows.len() - 1]
        .iter()
        .map(|row| [row[0].as_str(), row[1].as_str()])
        .collect();
    assert_eq!(
        homes,
        BTreeSet::from([["", ""], ["1", "Wand 1 / 1"], ["2", "Wand 1 / 2"]])
    );
    // By elements, the delivered list has the same parts in three stretches with their sums; the post is the only
    // part without an element.
    let count = |number: &str| -> u32 {
        let own = rows[..rows.len() - 1].iter().filter(|row| row[0] == number);
        own.map(|row| row[2].parse::<u32>().unwrap()).sum()
    };
    let only = PartFilter {
        by_element: true,
        ..PartFilter::default()
    };
    for id in ["production", "own:Element"] {
        let list = s.list_of(id, only).unwrap();
        let place = |key: &str| list.columns.iter().position(|column| column.key == key);
        let (name, sum) = (place("element").unwrap(), place("count").unwrap());
        let label = usize::min(name, place("element_number").unwrap());
        let sums = list.rows.iter().zip(shown(&list));
        let sums = sums.filter(|(row, _)| row.is_subtotal);
        let sums: BTreeSet<(String, String)> = sums
            .map(|(_, row)| (row[label].clone(), row[sum].clone()))
            .collect();
        let expected = [
            ("Σ 1 Wand 1 / 1", count("1")),
            ("Σ 2 Wand 1 / 2", count("2")),
            ("Σ ohne Element", 1),
        ];
        let expected = expected.map(|(name, count)| (name.to_owned(), count.to_string()));
        assert_eq!(sums, BTreeSet::from(expected), "{id}");
    }
}

/// The parts of each truss together with their sums: 2 before 10, a truss inside a house by itself, and what is only
/// joined without one.
#[test]
fn a_list_puts_the_parts_of_each_assembly_together() {
    let mut s = drawing();
    let ids: Vec<u64> = s.elements().iter().map(|element| element.id).collect();
    let [first, second, purlin, post] = ids[..] else {
        panic!("{ids:?}");
    };
    let more = beam(&mut s, [0.0, 9000.0, 0.0], [500.0, 9000.0, 0.0], 60.0, 60.0);
    run(&mut s, "edit.join", json!({"elements": [post, more]}));
    for (elements, name, number) in [
        (vec![first, purlin], "Binder", 10),
        (vec![second], "Binder", 2),
    ] {
        let outcome = run(
            &mut s,
            "assembly.create",
            json!({"elements": elements, "name": name}),
        );
        let id = made(&outcome, "assembly");
        run(
            &mut s,
            "assembly.edit",
            json!({"assembly": id, "number": number, "prefix": "B"}),
        );
    }
    run(
        &mut s,
        "assembly.create",
        json!({"elements": [first, purlin, second], "name": "Haus"}),
    );
    let only = PartFilter {
        by_assembly: true,
        ..PartFilter::default()
    };
    let list = s.list_of("production", only).unwrap();
    let place = |key: &str| list.columns.iter().position(|column| column.key == key);
    let (name, count) = (place("assembly").unwrap(), place("count").unwrap());
    let sums = list.rows.iter().zip(shown(&list));
    let sums: Vec<(String, String)> = sums
        .filter(|(row, _)| row.is_subtotal)
        .map(|(_, cells)| (cells[name].clone(), cells[count].clone()))
        .collect();
    let expected = [
        ("Σ B2 Binder", "1"),
        ("Σ B10 Binder", "2"),
        ("Σ ohne Baugruppe", "2"),
    ];
    let expected = expected.map(|(name, count)| (name.to_owned(), count.to_owned()));
    assert_eq!(sums, expected);
}

/// Two columns of one field are set each for itself, and a price column that falls away does not shift what is chosen.
#[test]
fn columns_of_the_same_field_are_told_apart() {
    let mut s = drawing();
    let list = json!({"name": "L", "columns": "price; length:mm:1:Länge mm; length:m:2:Länge m; weight::2",
        "sort": "length"});
    run(&mut s, "list.layout", list);
    let view = s.list("own:L", None).unwrap();
    let columns: Vec<_> = view
        .columns
        .iter()
        .map(|c| (c.key.as_str(), c.has_own_decimals))
        .collect();
    assert_eq!(
        columns,
        [("length", true), ("length#2", true), ("weight", true)]
    );
    // The post of 1 m weighs 8.4 kg.
    assert_eq!(shown(&view)[0], ["1000.0", "1.00", "8.40"]);
    // What a newer version put into the second column goes with it.
    let mut own = s.profile_layouts().to_vec();
    own[0].columns[2].extra.insert("shine".into(), json!(3));
    s.set_profile_layouts(own);
    let swapped = json!({"name": "L", "columns": "length:m:3:Länge m; length:mm:1:Länge mm"});
    run(&mut s, "list.layout", swapped);
    let columns = &s.profile_layouts()[0].columns;
    assert_eq!(columns[0].extra["shine"], 3);
    assert!(columns[1].extra.is_empty());
}

/// Another machine does not have the list: the delivered one is made, and a note says so.
#[test]
fn a_list_that_is_not_here_is_replaced_by_the_delivered_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = drawing();
    let [own, plain] = ["own.csv", "plain.csv"].map(|name| dir.path().join(name));
    let missing = json!({"own": "Ladeliste", "layout": "order", "path": own});
    let outcome = run(&mut s, "list.export", missing);
    let said = &outcome.notes[0].de;
    assert!(
        said.contains("Ladeliste") && said.contains("Bestellliste"),
        "{said}"
    );
    run(
        &mut s,
        "list.export",
        json!({"layout": "order", "path": plain}),
    );
    let read = |path| std::fs::read_to_string(path).unwrap();
    assert_eq!(read(&own), read(&plain));
    let view = s.list("own:Ladeliste", None).unwrap();
    assert!(view.notes[0].de.contains("Ladeliste"));
    load(&mut s);
    run(
        &mut s,
        "list.export",
        json!({"own": "ladeliste", "path": own}),
    );
    let text = read(&own);
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    assert_eq!(
        lines.next(),
        Some("Anzahl;Name;Länge fertig [m];Gewicht [kg]")
    );
    assert_eq!(lines.next(), Some("2;Sparren;2,00;33,6"));
}

#[test]
fn lists_go_to_a_colleague_and_hostile_files_do_not_come_in() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("listen.json");
    let mut a = drawing();
    load(&mut a);
    run(&mut a, "file.export_layouts", json!({"path": path}));
    // A newer version put something in that this one does not know. It stays, also when the list is changed.
    let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let columns = file["lists"][0]["columns"].as_array_mut().unwrap();
    columns.push(json!({"field": "from_the_future", "shine": 3}));
    std::fs::write(&path, file.to_string()).unwrap();
    let mut b = drawing();
    load(&mut b);
    let read = run(&mut b, "file.import_layouts", json!({"path": path}));
    assert_eq!(
        read.value["lists"],
        json!(["Ladeliste (2)"]),
        "an own list is not replaced"
    );
    let change = json!({"name": "Ladeliste (2)", "columns": "from_the_future; name"});
    run(&mut b, "list.layout", change);
    let change = &b.profile_layouts()[1];
    assert_eq!(change.columns[0].extra["shine"], 3);
    // The colleague's file once more brings nothing, also with the number behind the name.
    let read = json!({"fratocad_lists": 1, "lists": [{"name_de": "ladeliste (3)", "columns": [{"field": "name"}]},
        {"name_de": "Neu", "columns": [{"field": "name", "unit": null}]},
        {"name_de": "neu", "columns": [{"field": "count"}]}]});
    let twice = dir.path().join("twice.json");
    std::fs::write(&twice, read.to_string()).unwrap();
    for expected in [json!(["ladeliste (3)", "Neu", "neu (2)"]), json!([])] {
        let read = run(&mut b, "file.import_layouts", json!({"path": twice}));
        assert_eq!(read.value["lists"], expected);
    }
    for name in ["ladeliste (3)", "Neu", "neu (2)"] {
        run(&mut b, "list.layout_delete", json!({"name": name}));
    }
    run(&mut b, "file.export_layouts", json!({"path": path}));
    let read = run(&mut b, "file.import_layouts", json!({"path": path}));
    assert_eq!(
        (read.value["lists"].clone(), b.profile_layouts().len()),
        (json!([]), 2)
    );

    let long = "x".repeat(300);
    let list = |list: Value| json!({"fratocad_lists": 1, "lists": [list]}).to_string();
    let with = |column: Value| list(json!({"name_de": "A", "columns": [column]}));
    let many: Vec<Value> = (0..101).map(|_| json!({"field": "name"})).collect();
    let shares = format!("{}count", "share:".repeat(100_000));
    for hostile in [
        "[]".to_owned(),
        "[".repeat(100_000),
        json!({"fratocad_lists": 1, "lists": []}).to_string(),
        json!({"fratocad_lists": 0, "lists": [{"name_de": "A", "columns": [{"field": "name"}]}]})
            .to_string(),
        json!({"fratocad_lists": 2, "lists": [{"name_de": "A", "columns": [{"field": "name"}]}]})
            .to_string(),
        " ".repeat((1 << 20) + 1),
        with(json!({"field": "length", "unit": "kg"})),
        with(json!({"field": "length", "decimals": 200})),
        with(json!({"field": "name", "label_de": long})),
        with(json!({"field": "name", "label_de": "a\nb"})),
        with(json!({"field": shares})),
        with(json!({"field": "name", "width": -1})),
        list(json!({"name_de": "A", "columns": many})),
        list(json!({"name_de": long, "columns": [{"field": "name"}]})),
        list(json!({"name_de": "", "columns": [{"field": "name"}]})),
        list(json!({"name_de": "A", "columns": [{"field": "name"}], "filter": {"names": [long]}})),
        list(json!({"name_de": "A", "columns": [{"field": "name"}], "more": "y".repeat(70_000)})),
    ] {
        std::fs::write(&path, &hostile).unwrap();
        run_err(&mut b, "file.import_layouts", json!({"path": path}));
        let start: String = hostile.chars().take(80).collect();
        assert_eq!(b.profile_layouts().len(), 2, "{start}");
    }
}

#[test]
fn a_wrong_value_changes_no_list() {
    let mut s = drawing();
    load(&mut s);
    let before = s.profile_layouts().to_vec();
    for wrong in [
        json!({"columns": "Länge:kg"}),
        json!({"columns": "Länge:m:12"}),
        json!({"columns": "Dingsbums"}),
        json!({"columns": " ; "}),
        json!({"sort": "Dingsbums ab"}),
        json!({"subtotals": "name; group; material; storey; comment"}),
        json!({"new_name": "Bestellliste"}),
        json!({"new_name": "Element list"}),
        json!({"from": "gibt es nicht"}),
    ] {
        let mut params = json!({"name": "Ladeliste"});
        let more = wrong.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        run_err(&mut s, "list.layout", params);
        assert_eq!(s.profile_layouts(), before, "{wrong}");
    }
    // An agent uses the lists of the user and does not change them.
    s.allow_keeping_details(false);
    let error = run_err(&mut s, "list.layout_delete", json!({"name": "Ladeliste"}));
    let CommandError::Refused(why) = &error else {
        panic!("{error:?}");
    };
    assert!(why.de.contains("nur im geöffneten Programm"), "{why:?}");
    assert!(s.list("own:Ladeliste", None).is_ok());
}

/// All lists together stay below what the settings and a file can hold, and no other file is written over.
#[test]
fn what_could_not_be_read_again_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("viele.json");
    let mut s = drawing();
    // Each has 50 KB that this version does not know, and ten of them are below 512 KiB.
    let file = |from: usize| {
        let list = |at: usize| json!({"name_de": format!("L{at}"), "columns": [{"field": "name"}], "x": "y".repeat(50_000)});
        let lists: Vec<Value> = (from..from + 8).map(list).collect();
        json!({"fratocad_lists": 1, "lists": lists}).to_string()
    };
    std::fs::write(&path, file(0)).unwrap();
    run(&mut s, "file.import_layouts", json!({"path": path}));
    std::fs::write(&path, file(8)).unwrap();
    let error = format!(
        "{:?}",
        run_err(&mut s, "file.import_layouts", json!({"path": path}))
    );
    assert!(error.contains("512 KiB"), "{error}");
    assert_eq!(s.profile_layouts().len(), 8);
    run(&mut s, "file.export_layouts", json!({"path": path}));
    run(&mut drawing(), "file.import_layouts", json!({"path": path}));

    run(
        &mut s,
        "preset.save",
        json!({"kind": "joint.tenon", "name": "Z", "params": {"play": 2}}),
    );
    let drawing = dir.path().join("haus.frato");
    run(&mut s, "file.save", json!({"path": drawing}));
    let other = dir.path().join("haus.json");
    std::fs::copy(&drawing, &other).unwrap();
    let table = dir.path().join("haus.csv");
    std::fs::write(&table, "Name;Anzahl\r\nA;1\r\n").unwrap();
    let lists = path;
    for (id, refused) in [
        ("file.export_layouts", vec![&drawing, &other]),
        ("file.export_presets", vec![&drawing, &other, &lists]),
        ("file.export_materials", vec![&drawing, &other, &table]),
    ] {
        for path in refused {
            let before = std::fs::read(path).unwrap();
            run_err(&mut s, id, json!({"path": path}));
            assert_eq!(std::fs::read(path).unwrap(), before, "{id} {path:?}");
        }
    }
    // An own export is written over.
    let own = dir.path().join("m.csv");
    for _ in 0..2 {
        run(&mut s, "file.export_materials", json!({"path": own}));
        run(&mut s, "file.export_layouts", json!({"path": lists}));
    }
    // A thousand presets can be read again, one more cannot.
    let values: Vec<(String, Value)> = (0..1000)
        .map(|at| (format!("P{at}"), json!({"play": 1})))
        .collect();
    let presets: serde_json::Map<String, Value> = values.into_iter().collect();
    let many = dir.path().join("vorgaben.json");
    let file = json!({"fratocad_presets": 1, "presets": {"joint.tenon": presets}});
    std::fs::write(&many, file.to_string()).unwrap();
    run(&mut s, "file.import_presets", json!({"path": many}));
    let error = format!(
        "{:?}",
        run_err(&mut s, "file.export_presets", json!({"path": many}))
    );
    assert!(error.contains("1000") && error.contains("1001"), "{error}");
}

#[test]
fn presets_go_to_another_drawing_through_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vorgaben.json");
    let mut a = drawing();
    let keep = |play: i32| json!({"kind": "joint.tenon", "name": "Z", "params": {"play": play}});
    run(&mut a, "preset.save", keep(2));
    run(&mut a, "file.export_presets", json!({"path": path}));
    let play = |s: &Session| s.presets()[0].params["play"].as_f64();
    let mut b = drawing();
    run(&mut b, "preset.save", keep(5));
    let read = run(&mut b, "file.import_presets", json!({"path": path}));
    assert_eq!(play(&b), Some(2.0));
    assert!(read.notes[1].de.contains("ersetzt: Z"), "{:?}", read.notes);
    run(&mut b, "edit.undo", json!({}));
    assert_eq!(play(&b), Some(5.0));

    let one = |kind: &str, name: &str, values: Value| json!({"fratocad_presets": 1, "presets": {kind: {name: values}}});
    // One for a command that only a newer version has is left out, and said.
    std::fs::write(&path, one("joint.magic", "M", json!({"a": 1})).to_string()).unwrap();
    let read = run(&mut b, "file.import_presets", json!({"path": path}));
    assert!(
        read.notes
            .iter()
            .any(|note| note.de.contains("neuere Version"))
    );
    for hostile in [
        one("joint.tenon", "Z", json!({"guest": 1})),
        one("joint.tenon", "Z", json!({"play": -1})),
        one("joint.tenon", "a\nb", json!({"play": 1})),
        one("joint.tenon", "Z", json!({})),
        json!({"presets": 5}),
        json!({"fratocad_presets": 0, "presets": {"joint.tenon": {"Z": {"play": 1}}}}),
    ] {
        std::fs::write(&path, hostile.to_string()).unwrap();
        run_err(&mut b, "file.import_presets", json!({"path": path}));
        assert_eq!((play(&b), b.presets().len()), (Some(5.0), 1), "{hostile}");
    }
}

/// Boards to order follow the material: its own sizes, the shipped ones, or none, which is said. Nobody finds out on the site.
#[test]
fn boards_to_order_have_the_sizes_of_their_material() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "material.set",
        json!({"name": "Klein", "density": 600, "sheets": "1000x500"}),
    );
    for (at, (material, length, width)) in [
        ("OSB/3", 1250, 1250),
        ("OSB/3", 1250, 1250),
        ("Klein", 1000, 500),
        ("Klein", 1200, 400),
        ("C24", 2000, 200),
        ("Aluminium", 2000, 200),
    ]
    .into_iter()
    .enumerate()
    {
        let panel = json!({"origin": [0, 3000 * at, 0], "length": length, "width": width,
            "thickness": 15, "material": material});
        run(&mut s, "panel.create", panel);
    }
    let strip = json!({"start": [0, 20000, 0], "end": [2000, 20000, 0], "width": 22, "height": 200,
        "material": "OSB/3"});
    run(&mut s, "beam.create", strip);
    let path = dir.path().join("b.csv");
    let done = run(&mut s, "list.boards", json!({"path": path}));
    // The halves of a board of 2500 are two boards, because the saw takes some of it.
    let small = json!([{"size": [2500.0, 1250.0], "count": 2}]);
    let own = json!([{"size": [1000.0, 500.0], "count": 1}]);
    let groups = done.value["groups"].as_array().unwrap();
    let order: Vec<&Value> = groups.iter().map(|group| &group["order"]).collect();
    assert_eq!(order, [&own, &small]);
    let less = &done.value["less_without_kerf"];
    assert_eq!(less.as_array().unwrap().len(), 1);
    assert_eq!(less[0]["order"][0]["count"], json!(1));
    for expected in [
        "3 Platten zu bestellen: 1 × Klein 15 mm (1000 × 500); 2 × OSB/3 15 mm (2500 × 1250)",
        "weniger reichen: 1 × OSB/3 15 mm (2500 × 1250).",
        "1 Zuschnitt hat keinen Platz",
        "1 × Klein 15 mm (bis 1200 × 400)",
        "Klein 1000 × 500 (eigene Materialzeile)",
        "1 Holz und 1 Brett in Längen (im Zuschnittplan für Stangen)",
        "Aluminium (1)",
        "1 Streifen aus Plattenmaterial ist als Balken gezeichnet",
    ] {
        let said = done.notes.iter().any(|note| note.de.contains(expected));
        assert!(said, "{expected}: {:#?}", done.notes);
    }
    // A size is taken as the notes write it. Of two boards one takes the piece of Klein that is too long for its own.
    let stock = "2 × 2500 × 1250 3000 x 1250";
    let done = run(&mut s, "list.boards", json!({"path": path, "stock": stock}));
    let sizes = "OSB/3 2 × (2500 × 1250), 3000 × 1250 (eingetippt)";
    let said = done.notes.iter().any(|note| note.de.contains(sizes));
    assert!(said, "{:#?}", done.notes);
    // Whoever puts the number of boards last hears about the size, not about a setting.
    for (stock, named) in [
        ("1x1", "1 × 1 mm"),
        ("2500x1250x3", "2500 boards of 1250 × 3 mm"),
    ] {
        let error = run_err(&mut s, "list.boards", json!({"path": path, "stock": stock}));
        assert!(error.to_string().contains(named), "{error}");
    }
}
