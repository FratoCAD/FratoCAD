#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
//! The list of materials in the drawing: rows, weights, files, the profile and what a saved drawing keeps.

mod common;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, CuttingChoice, Language};
use frato_session::{Kind, Material, Session};
use serde_json::{Value, json};

/// A beam 80 x 200 x 1000 mm = 0.016 m3 of this material.
fn part(session: &mut Session, material: &str) -> u64 {
    let y = 500.0 * session.elements().len() as f64;
    let id = beam(session, [0.0, y, 0.0], [1000.0, y, 0.0], 80.0, 200.0);
    let params = json!({"elements": [id], "material": material});
    run(session, "edit.attributes", params);
    id
}

/// The weight of one piece, one value per row of the production list.
fn weights(session: &mut Session) -> Vec<f64> {
    let table = session.list("production", None).unwrap();
    let at = table
        .columns
        .iter()
        .position(|c| c.key == "weight_each")
        .unwrap();
    let cell = |row: &frato_command::ListRow| match row.cells[at] {
        Cell::Number { value, .. } => value,
        Cell::Integer(value) => value as f64,
        _ => f64::NAN,
    };
    table.rows.iter().map(cell).collect()
}

fn rows(session: &mut Session, all: bool) -> Vec<Value> {
    let listed = run(session, "material.list", json!({ "shipped": all }));
    listed.value["rows"].as_array().unwrap().clone()
}

fn row_of(rows: &[Value], name: &str) -> Value {
    rows.iter()
        .find(|r| r["name"] == name)
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn a_row_of_the_drawing_sets_the_weight_and_undo_takes_it_back() {
    let (mut s, _) = Fake::session();
    part(&mut s, "C24");
    // 0.016 m3 * 420 kg/m3 = 6.72 kg.
    assert!((weights(&mut s)[0] - 6.72).abs() < 1e-9);
    // The same name with a density of the drawing: 0.016 * 450 = 7.2 kg; the other fields stay.
    run(
        &mut s,
        "material.set",
        json!({"name": "C24", "density": 450}),
    );
    assert!((weights(&mut s)[0] - 7.2).abs() < 1e-9);
    let listed = rows(&mut s, false);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["layer"], "drawing");
    assert_eq!(listed[0]["class"], "C24");
    run(&mut s, "edit.undo", json!({}));
    assert!((weights(&mut s)[0] - 6.72).abs() < 1e-9);
    // A new row needs a density; a bad one is refused and nothing changes.
    for params in [
        json!({"name": "Nothing"}),
        json!({"name": "Bad", "density": -5}),
        json!({"name": "Bad", "density": 5, "sections": "60-120"}),
        json!({"name": "Bad", "density": 5, "price": 3}),
        json!({"name": "C24", "lambda": -0.1}),
        json!({"name": "C24", "heat_capacity": 20_000}),
        json!({"name": "C24", "mu": "20/50/70"}),
        json!({"name": "C24", "sd": "dicht"}),
    ] {
        let before = fingerprint(&s);
        run_err(&mut s, "material.set", params);
        assert_eq!(before, fingerprint(&s));
    }
}

#[test]
fn a_new_row_begins_with_the_grain_of_its_kind() {
    let (mut s, _) = Fake::session();
    let mut set = |params: Value| {
        run(&mut s, "material.set", params.clone());
        row_of(&rows(&mut s, false), params["name"].as_str().unwrap())["grain"].clone()
    };
    let new = |kind: &str| json!({"name": format!("Neu {kind}"), "density": 900, "kind": kind});
    for (kind, grain) in [
        ("solid", "timber"),
        ("glued", "glued"),
        ("steel", "plain"),
        ("covering", "plain"),
        ("membrane", "plain"),
        ("glass", "plain"),
        ("mineral", "board"),
        ("insulation", "board"),
    ] {
        assert_eq!(set(new(kind)), grain, "{kind}");
    }
    // What is said counts, and a row that is there keeps its grain with another kind.
    let said = json!({"name": "Sichtputz", "density": 1500, "kind": "mineral", "grain": "planks"});
    assert_eq!(set(said), "planks");
    assert_eq!(
        set(json!({"name": "Sichtputz", "kind": "gypsum"})),
        "planks"
    );
}

// 60 x 160 x 3000 of C24 are 0.0288 m3 x 420 = 12.096 kg. The same of Eibe, which no list of materials has, weighs nobody
// knows what, until somebody enters 640: 18.432 kg, 30.528 for both.
#[test]
fn a_part_of_unknown_density_has_no_weight_until_it_is_entered() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("l.csv");
    let (mut s, _) = Fake::session();
    for (y, material) in [(0.0, "C24"), (500.0, "Eibe")] {
        let id = beam(&mut s, [0.0, y, 0.0], [3000.0, y, 0.0], 60.0, 160.0);
        let params = json!({"elements": [id], "material": material});
        run(&mut s, "edit.attributes", params);
    }
    let entered = json!({"name": "Eibe", "density": 640});
    let steps = [
        (None, None, 12.096),
        (Some(("material.set", entered)), Some(18.432), 30.528),
        (Some(("edit.undo", json!({}))), None, 12.096),
    ];
    let is = |cell: &Cell, wanted: Option<f64>| match (cell, wanted) {
        (Cell::Number { value, .. }, Some(wanted)) => (value - wanted).abs() < 1e-9,
        (Cell::Empty, None) => true,
        _ => false,
    };
    for (step, of_yew, of_both) in steps {
        if let Some((id, params)) = step {
            run(&mut s, id, params);
        }
        for (layout, key) in [("production", "weight_each"), ("material", "weight")] {
            let table = s.list(layout, None).unwrap();
            let place = |key: &str| table.columns.iter().position(|c| c.key == key).unwrap();
            let is_yew = |cell: &Cell| matches!(cell, Cell::Text(own) if own == "Eibe");
            let mut rows = table.rows.iter();
            let yew = rows.find(|row| row.cells.iter().any(is_yew)).unwrap();
            assert!(is(&yew.cells[place(key)], of_yew), "{layout}: {yew:?}");
            let total = &table.totals[place("weight")];
            let is_said =
                matches!(total, Cell::Text(own) if own.ends_with(" 12.1") || own == "mind. 12,1");
            let is_right = is_said == of_yew.is_none() && (is_said || is(total, Some(of_both)));
            assert!(is_right, "{layout}: {total:?}");
            // The file says it below the smaller sum, once, and so does the answer.
            let export = json!({"path": path, "layout": layout, "language": "en"});
            let outcome = run(&mut s, "list.export", export);
            let file = std::fs::read_to_string(&path).unwrap();
            let said = "Without the weight of 1 part. The density is not known of: Eibe. Enter the density, with the number in \
                        kg/m³ at the end: `materialrow Eibe density=`";
            let count = usize::from(of_yew.is_none());
            let answers = outcome.notes.iter().filter(|note| note.en == said);
            assert_eq!(
                (file.matches(said).count(), answers.count()),
                (count, count),
                "{layout}: {file}"
            );
        }
    }
    // Nothing is known of this one: no total, and never 0.
    let (mut s, _) = Fake::session();
    part(&mut s, "Eibe");
    let table = s.list("production", None).unwrap();
    let at = table
        .columns
        .iter()
        .position(|c| c.key == "weight")
        .unwrap();
    assert!(is(&table.totals[at], None), "{:?}", table.totals);
}

/// The line for parts without a material names these and no others, the button chooses them, and with it all have a weight.
/// Of two unknown materials each has its line.
#[test]
fn a_part_without_a_material_gets_one_by_the_line_that_is_offered() {
    let (mut s, _) = Fake::session();
    let ids: Vec<u64> = (0..5)
        .map(|at| {
            let y = f64::from(at) * 500.0;
            beam(&mut s, [0.0, y, 0.0], [3000.0, y, 0.0], 60.0, 160.0)
        })
        .collect();
    let set = |s: &mut Session, ids: &[u64], material: &str| {
        let params = json!({"elements": ids, "material": material});
        run(s, "edit.attributes", params);
    };
    set(&mut s, &ids, "");
    set(&mut s, &ids[2..3], "C24");
    let remark = |s: &Session| {
        let mut notes = s.list("production", None).unwrap().notes.into_iter();
        notes.find(|own| own.en.starts_with("Without the weight"))
    };
    let note = remark(&s).unwrap();
    let line = format!(
        "„attribute #{}-{},#{}-{} material=C24“",
        ids[0], ids[1], ids[3], ids[4]
    );
    assert!(note.de.contains(&line), "{note:?}");
    let next = note.next.unwrap();
    run(&mut s, next.id, Value::Object(next.params));
    let chosen = [ids[0], ids[1], ids[3], ids[4]];
    assert_eq!(s.selection(), chosen);
    set(&mut s, &chosen, "C24");
    assert_eq!(remark(&s), None);

    set(&mut s, &ids[..1], "Eibe");
    set(&mut s, &ids[1..2], "Zirbe");
    let note = remark(&s).unwrap();
    let lines = "`materialrow Eibe density=`, `materialrow Zirbe density=`";
    assert!(note.en.contains(lines), "{note:?}");
    assert_eq!(note.next.unwrap().id, "material.list");
}

#[test]
fn the_table_goes_through_a_file_in_both_languages() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = Fake::session();
    run(
        &mut a,
        "material.set",
        json!({"name": "Eibe", "density": 650.5, "kind": "solid", "sections": "60x120 80x160",
        "stock_lengths": "4000 5000", "price": 99.5, "unit": "m3", "colour": "#aa5500", "grain": "timber",
        "lambda": 0.13, "mu": "50/20", "heat_capacity": 1600, "sd": "5"}),
    );
    for (language, density, separator) in [("de", "650,5", ";"), ("en", "650.5", ",")] {
        let path = dir.path().join(format!("m-{language}.csv"));
        run(
            &mut a,
            "file.export_materials",
            json!({"path": path, "language": language}),
        );
        let text = std::fs::read_to_string(&path).unwrap();
        // Our own row, then the shipped ones.
        let line = text.lines().find(|l| l.contains("Eibe")).unwrap();
        assert!(line.contains(density) && line.contains(separator), "{line}");
        let (mut b, _) = Fake::session();
        run(&mut b, "file.import_materials", json!({"path": path}));
        let eibe = row_of(&rows(&mut b, false), "Eibe");
        assert_eq!(eibe["density"], 650.5, "{language}");
        assert_eq!(eibe["sections"], json!([[60.0, 120.0], [80.0, 160.0]]));
        assert_eq!(eibe["price"], 99.5);
        assert_eq!(eibe["unit"], "m3");
        assert_eq!(eibe["colour"], "#aa5500");
        assert_eq!(
            (&eibe["lambda"], &eibe["mu"]),
            (&json!(0.13), &json!([20.0, 50.0]))
        );
        assert_eq!(
            (&eibe["heat_capacity"], &eibe["sd"]),
            (&json!(1600.0), &json!([5.0, 5.0]))
        );
        // Whoever does not know a value any more takes it away.
        let gone = json!({"name": "Eibe", "lambda": 0, "mu": "", "heat_capacity": 0});
        run(&mut b, "material.set", gone);
        let eibe = row_of(&rows(&mut b, false), "Eibe");
        assert_eq!(eibe["lambda"], Value::Null);
        assert_eq!(
            (&eibe["mu"], &eibe["heat_capacity"]),
            (&Value::Null, &Value::Null)
        );
        // The shipped rows are known already and do not become rows of this drawing.
        assert_eq!(rows(&mut b, false).len(), 1);
    }
    // A shipped value that somebody took away is gone everywhere, also after saving.
    let gone = json!({"name": "C24", "lambda": 0, "mu": ""});
    run(&mut a, "material.set", gone);
    run(
        &mut a,
        "wall.create",
        json!({"start": [0, 0, 0], "end": [5000, 0, 0], "height": 2500,
        "layers": "ständer 160 C24 + Zellulose"}),
    );
    let file = dir.path().join("gone.frato");
    run(&mut a, "file.save", json!({"path": file}));
    let (mut again, _) = Fake::session();
    run(&mut again, "file.open", json!({"path": file}));
    for s in [&mut a, &mut again] {
        let row = row_of(&rows(s, false), "C24");
        assert_eq!((&row["lambda"], &row["mu"]), (&Value::Null, &Value::Null));
        let wall = run(s, "list.u_value", json!({})).value["constructions"][0].clone();
        assert_eq!(wall["missing_lambda"], json!(["C24"]));
    }
    // One bad line stops the file with its number and changes nothing.
    let bad = dir.path().join("bad.csv");
    std::fs::write(&bad, "Name (en);Rohdichte\r\nA;400\r\nB;minus\r\n").unwrap();
    let (mut c, _) = Fake::session();
    let before = fingerprint(&c);
    let error = run_err(&mut c, "file.import_materials", json!({"path": bad}));
    assert!(format!("{error:?}").contains("Line 3"), "{error:?}");
    assert_eq!(before, fingerprint(&c));
}

#[test]
fn a_saved_drawing_keeps_the_rows_it_uses_but_not_the_price_of_the_profile() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("d.frato");
    let profile = |price: Option<f64>| Material {
        name: "Eibe".into(),
        density: 700.0,
        price: price.map(|amount| frato_session::Price {
            amount,
            unit: frato_session::Unit::CubicMetre,
        }),
        ..Material::default()
    };
    let (mut a, _) = Fake::session();
    a.set_profile_materials(vec![profile(Some(80.0))]);
    part(&mut a, "Eibe");
    part(&mut a, "C24");
    // 0.016 * 700 = 11.2 kg, and C24 6.72.
    assert_eq!(
        weights(&mut a)
            .iter()
            .map(|w| w.round() as i64)
            .collect::<Vec<_>>(),
        [11, 7]
    );
    run(&mut a, "file.save", json!({"path": file}));
    // Another machine: no profile at all. The weight is the same, the price is gone.
    let (mut b, _) = Fake::session();
    run(&mut b, "file.open", json!({"path": file}));
    assert!((weights(&mut b)[0] - 11.2).abs() < 1e-9);
    let kept = rows(&mut b, false);
    let eibe = row_of(&kept, "Eibe");
    assert_eq!(
        (eibe["layer"].as_str(), eibe["price"].is_null()),
        (Some("drawing"), true)
    );
    assert!(
        row_of(&kept, "C24").is_null(),
        "a shipped row is not copied"
    );
    // A price set in the drawing itself is kept.
    run(
        &mut a,
        "material.set",
        json!({"name": "Eibe", "price": 5, "unit": "m"}),
    );
    run(&mut a, "file.save", json!({"path": file}));
    let (mut c, _) = Fake::session();
    run(&mut c, "file.open", json!({"path": file}));
    assert_eq!(row_of(&rows(&mut c, false), "Eibe")["price"], 5.0);
}

/// Version 8 leaves out a row of a kind that it does not know, and weighs with its own density.
#[test]
fn the_version_of_a_file_counts_the_rows_that_it_takes_from_the_profile() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, used, version) in [
        (Kind::Mineral, true, 1),
        (Kind::Concrete, false, 1),
        (Kind::Concrete, true, 9),
    ] {
        let (mut s, _) = Fake::session();
        s.set_profile_materials(vec![Material {
            name: "Concrete".into(),
            density: 2800.0,
            kind,
            ..Material::default()
        }]);
        part(&mut s, if used { "Concrete" } else { "C24" });
        let [saved, copy] = ["saved.frato", "copy.frato"].map(|name| dir.path().join(name));
        run(&mut s, "file.save", json!({"path": saved}));
        s.copy_job().write(&copy).unwrap();
        for path in [saved, copy] {
            let loaded = newest().load::<Value>(&path).unwrap();
            assert_eq!(loaded.source_version, version, "{kind:?} {path:?}");
            let (mut away, _) = Fake::session();
            run(&mut away, "file.open", json!({"path": path}));
            // 0.016 * 2800, or 0.016 * 420.
            let expected = if used { 44.8 } else { 6.72 };
            assert!((weights(&mut away)[0] - expected).abs() < 1e-9);
        }
    }
}

/// What the settings say counts for a plan that is not told it, and the answer says so; what is typed goes before.
#[test]
fn saw_cut_trims_and_boards_of_the_settings_count_for_a_plain_command() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    for y in [0.0, 500.0, 1000.0] {
        beam(&mut s, [0.0, y, 0.0], [3000.0, y, 0.0], 80.0, 200.0);
        let panel = json!({"origin": [0, y, 3000], "length": 900, "width": 400, "thickness": 22,
            "material": "OSB/3"});
        run(&mut s, "panel.create", panel);
    }
    let bars = CuttingChoice {
        stock: Some("13000".to_owned()),
        kerf: Some(25.0),
        trim: Some(100.0),
        ..CuttingChoice::default()
    };
    let boards = CuttingChoice {
        boards: true,
        stock: Some("3000x1500".to_owned()),
        kerf: Some(-5.0),
        ..CuttingChoice::default()
    };
    assert!(s.set_usual_cutting(bars.clone()).is_empty());
    let wrong = s.set_usual_cutting(boards);
    assert_eq!(wrong.len(), 1, "the sizes count, the saw cut cannot be");
    assert_eq!(wrong[0].0, "kerf");

    let rest = |s: &mut Session, extra: Value| {
        let mut params = json!({"path": dir.path().join("c.csv")});
        let more = extra.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        let outcome = run(s, "list.cutting", params);
        let rest = &outcome.value["groups"][0]["bars"][0]["offcut"];
        (rest.as_f64().unwrap(), notes(&outcome))
    };
    // 13000 - 2 x 100 - 3 x 3000 - 2 x 25.
    let (left, said) = rest(&mut s, json!({}));
    assert_eq!(left, 3750.0);
    let from = "Sägeschnitt 25 mm, Besäumen vorn und hinten 100 mm (Einstellungen)";
    assert!(said.contains(from), "{said}");
    // Whoever types the start means both ends: 13000 - 2 x 20 - 9000 - 2 x 25, whatever the settings say of the end.
    s.set_usual_cutting(CuttingChoice {
        trim_end: Some(300.0),
        ..bars
    });
    assert_eq!(rest(&mut s, json!({"trim": 20})).0, 3910.0);
    // 13000 - 100 - 300 - 9000, and nothing of the saw cut is from the settings.
    let (left, said) = rest(&mut s, json!({"kerf": 0}));
    assert_eq!(left, 3600.0);
    assert!(said.contains("Besäumen hinten 300 mm") && !said.contains("Sägeschnitt"));

    let mut board = |extra: Value| {
        let mut params = json!({"path": dir.path().join("b.csv")});
        let more = extra.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        notes(&run(&mut s, "list.boards", params))
    };
    let said = board(json!({}));
    assert!(said.contains("3000 × 1500 (Einstellungen)"), "{said}");
    let said = board(json!({"stock": "2000x1000"}));
    assert!(said.contains("2000 × 1000 (eingetippt)"), "{said}");
}

#[test]
fn what_cannot_be_in_a_plan_is_refused_with_its_own_reason() {
    let (s, _) = Fake::session();
    let many = |count: usize| vec!["6000"; count].join(" ");
    for (command, name, value, reason) in [
        ("list.cutting", "kerf", json!(-5.0), Some("nicht negativ")),
        (
            "list.cutting",
            "trim",
            json!(99_999_999.0),
            Some("höchstens"),
        ),
        ("list.cutting", "kerf", json!(31), Some("Üblich sind")),
        ("list.cutting", "kerf", json!(30.01), Some("30,01 mm")),
        ("list.cutting", "kerf", json!(30), None),
        ("list.boards", "kerf", json!(5000), Some("Üblich sind")),
        ("list.cutting", "stock", json!("lang"), Some("keine Länge")),
        (
            "list.cutting",
            "stock",
            json!(many(60)),
            Some("Höchstens 50 Längen"),
        ),
        ("list.cutting", "stock", json!(many(50)), None),
        ("list.boards", "stock", json!("abc"), Some("kein Format")),
        ("list.boards", "stock", json!("-3x5"), Some("kein Format")),
        ("list.boards", "stock", json!("5x2800x1250"), None),
    ] {
        let choice = CuttingChoice::only(command, name, &value).unwrap();
        let wrong = s.check_cutting(&choice);
        let said = wrong
            .first()
            .map(|(own, reason)| (*own, reason.de.as_str()));
        match (said, reason) {
            (None, None) => {}
            (Some((own, said)), Some(reason)) => {
                assert!(own == name && said.contains(reason), "{value}: {said}");
            }
            (said, _) => panic!("{command} {name} {value}: {said:?}"),
        }
    }
}

/// A sill of 2000 from bars of 4000, 5000 and 6000.
#[test]
fn a_saw_that_cannot_be_writes_no_plan() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.csv");
    let (mut s, _) = Fake::session();
    beam(&mut s, [0.0; 3], [2000.0, 0.0, 0.0], 100.0, 100.0);
    let plan = |more: Value| {
        let mut params = json!({"path": file, "stock": "4000 5000 6000"});
        let more = more.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        params
    };
    for (more, value) in [
        (json!({"kerf": 5000}), "5000 mm"),
        // 3000 + 3000 leave nothing of 6000.
        (json!({"trim": 3000, "trim_end": 3000}), "3000 mm vorn"),
    ] {
        let CommandError::BadParameter {
            message: reason, ..
        } = run_err(&mut s, "list.cutting", plan(more))
        else {
            panic!("{value} is a value that is wrong");
        };
        assert!(reason.de.contains(value), "{}", reason.de);
        assert!(reason.de.contains("Üblich sind"), "{}", reason.de);
        assert!(!file.exists(), "{value}");
    }
    let outcome = run(&mut s, "list.cutting", plan(json!({})));
    let bars = &outcome.value["groups"][0]["bars"];
    assert_eq!(outcome.value["bars"], 1);
    assert_eq!(bars[0]["length"], 4000.0);
    assert!(file.exists());

    // Without a bar there is no waste, and the answer names the longest.
    let outcome = run(&mut s, "list.cutting", plan(json!({"stock": "1500"})));
    assert_eq!(outcome.value["waste_percent"], Value::Null);
    let said = notes(&outcome);
    assert!(said.contains("1 Teil hat keine Stange"), "{said}");
    assert!(said.contains("Das längste ist 2000 mm lang"), "{said}");
}

#[test]
fn what_somebody_set_for_the_stock_goes_before_what_ships() {
    let dir = tempfile::tempdir().unwrap();
    let (mut s, _) = Fake::session();
    let id = beam(&mut s, [0.0; 3], [6500.0, 0.0, 0.0], 80.0, 200.0);
    let of = |s: &mut Session, material: &str| {
        let values = json!({"elements": [id], "material": material});
        run(s, "edit.attributes", values);
    };
    // The length of the bar for this piece of 6500, and what is said about where the lengths are from.
    let bar = |s: &mut Session, extra: Value| {
        let mut params = json!({"kerf": 0, "trim": 0, "path": dir.path().join("c.csv")});
        let more = extra.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        let outcome = run(s, "list.cutting", params);
        let length = &outcome.value["groups"][0]["bars"][0]["length"];
        (length.as_f64(), notes(&outcome))
    };
    let is = |found: (Option<f64>, String), length: f64, from: &str| {
        assert_eq!(found.0, Some(length), "{from}");
        assert!(found.1.contains(from), "{from}: {}", found.1);
    };
    of(&mut s, "C24");
    is(
        bar(&mut s, json!({})),
        7000.0,
        "C24 5000 7000 8000 9000 10000 11000 13000 (mitgeliefert)",
    );
    let settings = |stock: Option<&str>| CuttingChoice {
        stock: stock.map(str::to_owned),
        ..CuttingChoice::default()
    };
    assert!(s.set_usual_cutting(settings(Some("2x6600"))).is_empty());
    is(bar(&mut s, json!({})), 6600.0, "C24 2x6600 (Einstellungen)");
    // A row that only has a price keeps the shipped lengths, and nobody set those.
    let price = json!({"name": "C24", "price": 400, "unit": "m3"});
    run(&mut s, "material.set", price);
    is(bar(&mut s, json!({})), 6600.0, "(Einstellungen)");
    let own = json!({"name": "C24", "stock_lengths": "7000"});
    run(&mut s, "material.set", own);
    is(
        bar(&mut s, json!({})),
        7000.0,
        "C24 7000 (eigene Materialzeile)",
    );
    let typed = bar(&mut s, json!({"stock": "9000"}));
    assert!(typed.0 == Some(9000.0) && !typed.1.contains("Lagerlängen"));
    // 6500 fit into 6600 with 60 off at the start and 40 at the end, and no more with 60 at both.
    let short = json!({"stock": "6600 9000", "trim": 60, "trim_end": 40});
    assert_eq!(bar(&mut s, short).0, Some(6600.0));
    let both = json!({"stock": "6600 9000", "trim": 60});
    assert_eq!(bar(&mut s, both).0, Some(9000.0));
    // Larch ships without lengths.
    of(&mut s, "Larch");
    is(
        bar(&mut s, json!({})),
        6600.0,
        "Lärche 2x6600 (Einstellungen)",
    );
    s.set_usual_cutting(settings(None));
    is(
        bar(&mut s, json!({})),
        13000.0,
        "Lärche 13000 (übliche Länge)",
    );
}

fn notes(outcome: &frato_command::Outcome) -> String {
    let notes = outcome.notes.iter().map(|note| note.de.as_str());
    notes.collect::<Vec<_>>().join("\n")
}

/// The view takes a scene over only if its number has changed.
#[test]
fn a_row_of_the_profile_changes_the_look_of_parts_that_are_there() {
    let (mut s, _) = Fake::session();
    part(&mut s, "Eibe");
    s.wait_idle();
    let before = s.scene();
    s.set_profile_materials(vec![Material {
        name: "Eibe".into(),
        density: 640.0,
        colour: "#ff0000".into(),
        ..Material::default()
    }]);
    let after = s.scene();
    assert!(after.content > before.content && after.revision > before.revision);
    assert_eq!(after.items[0].look.colour, [1.0, 0.0, 0.0]);
}

/// Written out and read in again nothing changes: not the row whose name is another name of a shipped one, not a
/// changed shipped one, and not what only the profile has. A price that is given afterwards counts.
#[test]
fn a_file_that_is_read_in_unchanged_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("z.csv");
    let (mut s, _) = Fake::session();
    s.set_profile_materials(vec![Material {
        name: "Eibe".into(),
        density: 700.0,
        ..Material::default()
    }]);
    for (name, price) in [("C24", 400), ("Larch", 900)] {
        let row = json!({"name": name, "price": price, "unit": "m3"});
        run(&mut s, "material.set", row);
    }
    for language in ["de", "en"] {
        let before = (fingerprint(&s), rows(&mut s, true));
        let file = json!({"path": path, "language": language});
        run(&mut s, "file.export_materials", file);
        let read = run(&mut s, "file.import_materials", json!({"path": path}));
        assert_eq!((fingerprint(&s), rows(&mut s, true)), before, "{language}");
        assert!(!notes(&read).contains("gelesen."), "{}", notes(&read));
    }
    // 0.016 m3 of C24 at 410 are 6.56.
    part(&mut s, "C24");
    run(&mut s, "material.set", json!({"name": "C24", "price": 410}));
    let table = s.list("material", None).unwrap();
    let at = table.columns.iter().position(|c| c.key == "price").unwrap();
    assert!(
        matches!(table.rows[0].cells[at], Cell::Number { value, .. } if (value - 6.56).abs() < 1e-9)
    );
}

/// The drawing says that "Shop timber" is another name of its row, and that goes before the row of the profile.
#[test]
fn a_file_gives_every_name_the_row_that_counts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.csv");
    let (mut s, _) = Fake::session();
    let own = |name: &str, aliases: &[&str], amount: f64| Material {
        name: name.into(),
        density: 500.0,
        aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
        price: Some(frato_session::Price {
            amount,
            unit: frato_session::Unit::Piece,
        }),
        ..Material::default()
    };
    s.set_profile_materials(vec![
        own("Shop timber", &["Rest"], 10.0),
        own("Odd", &[], 1.0),
    ]);
    let job = json!({"name": "Job timber", "density": 500, "aliases": "Shop timber; Odd", "price": 20, "unit": "piece"});
    run(&mut s, "material.set", job);
    let said = notes(&run(&mut s, "file.export_materials", json!({"path": path})));
    assert!(said.contains("vorgeht: Odd"), "{said}");
    let (mut other, _) = Fake::session();
    run(&mut other, "file.import_materials", json!({"path": path}));
    for s in [&mut s, &mut other] {
        for (name, price) in [
            ("Shop timber", 20.0),
            ("Odd", 20.0),
            ("Rest", 10.0),
            ("Job timber", 20.0),
        ] {
            let id = part(s, name);
            let list = s.list("material", None).unwrap();
            let at = list.columns.iter().position(|c| c.key == "price").unwrap();
            let row = list.rows.iter().find(|row| row.elements == [id]).unwrap();
            let cell = &row.cells[at];
            assert!(
                matches!(cell, Cell::Number { value, .. } if *value == price),
                "{name}: {cell:?}"
            );
            run(s, "edit.delete", json!({"elements": [id]}));
        }
    }
    // As many as a drawing may hold can be written, and no more.
    let rows = |count: usize| {
        (0..count)
            .map(|at| own(&format!("M{at}"), &[], 1.0))
            .collect::<Vec<_>>()
    };
    let (mut full, _) = Fake::session();
    full.set_profile_materials(rows(1000));
    run(&mut full, "file.export_materials", json!({"path": path}));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.import_materials", json!({"path": path}));
    run(
        &mut full,
        "material.set",
        json!({"name": "Mehr", "density": 500}),
    );
    let error = format!(
        "{:?}",
        run_err(&mut full, "file.export_materials", json!({"path": path}))
    );
    assert!(error.contains("1001") && error.contains("1000"), "{error}");
}

/// What somebody types is read as in a file, and the answer says how.
#[test]
fn a_typed_price_has_the_marks_of_the_language() {
    let (mut s, _) = Fake::session();
    run(&mut s, "material.set", json!({"name": "T", "density": 500}));
    for (language, typed, price, open) in [
        (None, "1.250", 1.25, false),
        (Some(Language::German), "1.250", 1250.0, true),
        (Some(Language::German), "1.250,50", 1250.5, false),
        (Some(Language::German), "2,335", 2.335, false),
        (Some(Language::German), "0", 0.0, false),
        (Some(Language::English), "1.250", 1.25, false),
        (Some(Language::English), "1,250", 1250.0, true),
    ] {
        if let Some(language) = language {
            s.speak(language);
        }
        let set = json!({"name": "T", "price": typed, "unit": "m3", "stock_lengths": "5000"});
        let said = run(&mut s, "material.set", set).notes;
        assert_eq!(row_of(&rows(&mut s, false), "T")["price"], price, "{typed}");
        assert_eq!(
            said.iter().any(|note| note.en.contains("1250")),
            open,
            "{typed}: {said:?}"
        );
    }
    s.speak(Language::German);
    run(
        &mut s,
        "material.set",
        json!({"name": "T", "stock_lengths": "13.000 6,5"}),
    );
    assert_eq!(
        row_of(&rows(&mut s, false), "T")["stock"],
        json!([13000.0, 6.5])
    );
}

#[test]
fn a_file_says_what_was_read_and_what_is_doubtful_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.csv");
    let (mut s, _) = Fake::session();
    let mut read = |body: &str| {
        let text = format!("Name;Aliase;Rohdichte;Preis;Einheit\r\n{body}");
        std::fs::write(&path, text).unwrap();
        let outcome = run(&mut s, "file.import_materials", json!({"path": path}));
        (notes(&outcome), rows(&mut s, false))
    };
    let (said, _) = read("T1;;500;;\r\n");
    assert_eq!(said, "1 Material gelesen.");
    let (said, table) = read("T7;;500;;\r\nT8;;510;;\r\nt7;;600;;\r\n");
    assert!(
        said.contains("Die Zeilen 2 und 4 meinen dasselbe Material: t7. Es gilt Zeile 4."),
        "{said}"
    );
    assert_eq!(row_of(&table, "t7")["density"], 600.0);
    // The name of line 2 counts more than the other name in line 3.
    let (said, _) = read("U1;;500;;\r\nU2;U1;600;;\r\n");
    assert!(
        said.contains("Die Zeilen 2 und 3 meinen dasselbe Material: U1. Es gilt Zeile 2."),
        "{said}"
    );
    let (said, table) = read("T9;;500,5;1.250;m3\r\n");
    assert!(said.contains("Zeile 2: 1.250 ist 1250"), "{said}");
    assert_eq!(row_of(&table, "T9")["price"], 1250.0);
    // The last line counts also if it says what is known already.
    let (said, table) = read("T9;;700;5;m\r\nT9;;500,5;1250;m3\r\n");
    assert!(
        said.contains("Die Zeilen 2 und 3 meinen dasselbe Material: T9. Es gilt Zeile 3."),
        "{said}"
    );
    assert_eq!(row_of(&table, "T9")["density"], 500.5);
    let (said, table) = read("S1;;500;5;Sack\r\nS2;;500;5;qm\r\n");
    assert!(said.contains("Zeile 2: Sack"), "{said}");
    assert_eq!(
        (
            row_of(&table, "S1").is_null(),
            &row_of(&table, "S2")["unit"]
        ),
        (true, &json!("m2"))
    );
    // A file without prices takes none away.
    std::fs::write(&path, "Name;Rohdichte;Bestand\r\nS2;600;4\r\n").unwrap();
    let read = run(&mut s, "file.import_materials", json!({"path": path}));
    assert!(notes(&read).contains("Bestand"));
    let own = row_of(&rows(&mut s, false), "S2");
    assert_eq!(
        (&own["density"], &own["price"]),
        (&json!(600.0), &json!(5.0))
    );
    let missing = json!({"path": dir.path().join("fehlt.csv")});
    let error = format!("{:?}", run_err(&mut s, "file.import_materials", missing));
    assert!(
        error.contains("Es gibt sie nicht") && !error.contains("os error"),
        "{error}"
    );
}
