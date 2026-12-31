//! Every element has one number, in the element list, on its sheet, on the plans, in the window and in its assembly, and it
//! keeps it. Every element has a sheet, and the check of the sheets names those without.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ObjectRef, Outcome};
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn sheets(session: &mut Session, by: &str) -> (Outcome, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sheets.svg");
    let ask = json!({"by": by, "path": path, "language": "de"});
    let done = run(session, "sheet.plans", ask);
    let files = done.value["files"].as_array().unwrap().iter();
    let files = files.map(|file| std::fs::read_to_string(file.as_str().unwrap()).unwrap());
    let files = files.collect();
    (done, files)
}

/// The number and the name of each sheet, once where a number has several one after the other.
fn on_sheets(done: &Outcome) -> Vec<(String, String)> {
    let plans = done.value["plans"].as_array().unwrap().iter();
    let mut all: Vec<(String, String)> = Vec::new();
    for plan in plans {
        let [number, name] = ["number", "name"].map(|key| plan[key].as_str().unwrap().to_owned());
        if all.last().is_none_or(|last| last.0 != number) {
            all.push((number, name));
        }
    }
    all
}

fn rows(session: &mut Session) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let list = json!({"path": dir.path().join("list.csv"), "layout": "elements", "language": "de"});
    let done = run(session, "list.export", list);
    done.value["elements"].as_array().unwrap().clone()
}

/// Every `element_number` that the window gets, wherever it stands.
fn collect(value: &Value, into: &mut BTreeSet<u64>) {
    match value {
        Value::Array(all) => all.iter().for_each(|own| collect(own, into)),
        Value::Object(all) => {
            into.extend(all.get("element_number").and_then(Value::as_u64));
            all.values().for_each(|own| collect(own, into));
        }
        _ => {}
    }
}

/// The numbers and names in the order of the list. On the sheets and in the window they are the same.
fn numbers(session: &mut Session) -> Vec<(u64, String)> {
    let listed = rows(session).into_iter();
    let listed = listed.map(|own| {
        let name = own["element"].as_str().unwrap().to_owned();
        (own["number"].as_u64().unwrap(), name)
    });
    let listed: Vec<(u64, String)> = listed.collect();
    let of_list: Vec<String> = listed.iter().map(|own| own.0.to_string()).collect();
    let printed = on_sheets(&sheets(session, "assembly").0);
    let printed: Vec<String> = printed.into_iter().map(|own| own.0).collect();
    assert_eq!(printed, of_list);
    let mut shown = BTreeSet::new();
    for construction in session.constructions() {
        collect(&construction.params, &mut shown);
    }
    assert_eq!(shown, listed.iter().map(|own| own.0).collect());
    listed
}

fn only(session: &mut Session) -> Vec<u64> {
    numbers(session).into_iter().map(|own| own.0).collect()
}

fn wall(session: &mut Session, y: i32) {
    let line = json!({"start": [0, y, 0], "end": [6000, y, 0]});
    run(session, "wall.create", line);
}

fn reopened(session: &mut Session, folder: &Path) -> Session {
    let path = folder.join("numbers.frato");
    run(session, "file.save", json!({"path": path}));
    let mut new = real();
    run(&mut new, "file.open", json!({"path": path}));
    new
}

// Walls of 6000 with elements of up to 4000 are two elements each. The order is that of the walls, all on one level.
#[test]
fn a_number_stays_with_its_element() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let s = &mut session;
    wall(s, 0);
    wall(s, 5000);
    assert_eq!(only(s), [1, 2]);
    // The first piece keeps the number of the wall, and the second gets the next one.
    let divide = json!({"wall": 1, "longest": 4000});
    run(s, "wall.divide", divide.clone());
    assert_eq!(only(s), [1, 3, 2]);
    wall(s, 10_000);
    assert_eq!(only(s), [1, 3, 2, 4]);
    // A joint by hand in place of the one that came by itself: the piece behind it is another one and takes the free 3.
    run(s, "wall.joint", json!({"wall": 1, "position": 2500}));
    assert_eq!(only(s), [1, 3, 2, 4]);
    let mut opened = reopened(s, dir.path());
    assert_eq!(numbers(&mut opened), numbers(s));
    // Whole again it is 1. The 3 does not come back, on paper it was another piece.
    run(s, "wall.divide", json!({"wall": 1, "remove": true}));
    assert_eq!(only(s), [1, 2, 4]);
    run(s, "wall.divide", divide);
    assert_eq!(only(s), [1, 5, 2, 4]);
    // Both changes, and the note of the print after each.
    for _ in 0..4 {
        run(s, "edit.undo", json!({}));
    }
    assert_eq!(only(s), [1, 3, 2, 4]);

    // By hand, on the assembly. What another one has is refused, and the next one counts on from the highest.
    let second = session.assemblies().into_iter();
    let second = second.filter(|own| own.name == "Wand 1 / 2");
    let second = second.map(|own| (own.id, own.number)).collect::<Vec<_>>();
    let [(id, Some(3))] = second[..] else {
        panic!("{second:?}");
    };
    let s = &mut session;
    let error = run_err(s, "assembly.edit", json!({"assembly": id, "number": 2}));
    assert!(error.to_string().contains("Wand 2"), "{error}");
    run(s, "assembly.edit", json!({"assembly": id, "number": 20}));
    assert_eq!(only(s), [1, 20, 2, 4]);
    wall(s, 15_000);
    assert_eq!(only(s), [1, 20, 2, 4, 21]);

    // An assembly of something else gets a number that no element has, and leaves the elements theirs.
    let post = beam(
        s,
        [0.0, 30_000.0, 0.0],
        [0.0, 30_000.0, 2000.0],
        100.0,
        100.0,
    );
    run(
        s,
        "assembly.create",
        json!({"elements": [post], "name": "Pfosten"}),
    );
    run(s, "assembly.number", json!({}));
    let of_post = |s: &Session| {
        let mut all = s.assemblies().into_iter();
        all.find(|own| own.name == "Pfosten").unwrap().number
    };
    assert_eq!(of_post(s), Some(3));
    let elements = |s: &mut Session| -> Vec<u64> {
        let all = rows(s).into_iter();
        all.map(|own| own["number"].as_u64().unwrap()).collect()
    };
    assert_eq!(elements(s), [1, 20, 2, 4, 21]);
    run(
        s,
        "assembly.number",
        json!({"renumber": true, "start": 101}),
    );
    assert_eq!(elements(s), [101, 102, 103, 104, 105]);
    assert_eq!(of_post(s), Some(106));

    // With a text before it the number may be that of an element, and an element has no such text.
    run(
        s,
        "assembly.number",
        json!({"prefix": "P", "start": 101, "name": "Pfosten"}),
    );
    assert_eq!(of_post(s), Some(101));
    assert_eq!(elements(s), [101, 102, 103, 104, 105]);
    let mut post = s.assemblies().into_iter();
    let post = post.rfind(|own| own.name == "Pfosten");
    let post = post.unwrap().id;
    run_err(s, "assembly.edit", json!({"assembly": post, "prefix": ""}));
    run_err(s, "assembly.edit", json!({"assembly": id, "prefix": "W"}));
}

// Two walls in elements, one that is whole, and a floor on them.
#[test]
fn every_element_has_a_sheet_and_plans_name_the_numbers() {
    let mut session = real();
    let s = &mut session;
    for y in [0, 4000, 2000] {
        let line = json!({"start": [0, y, 0], "end": [6000, y, 0], "storey": "EG"});
        run(s, "wall.create", line);
    }
    for own in [1, 2] {
        run(s, "wall.divide", json!({"wall": own, "longest": 4000}));
    }
    let outline = [
        [0, 0, 2500],
        [6000, 0, 2500],
        [6000, 4000, 2500],
        [0, 4000, 2500],
    ];
    run(s, "floor.create", json!({"outline": outline}));
    let listed = numbers(s);
    let names: Vec<&str> = listed.iter().map(|own| own.1.as_str()).collect();
    assert_eq!(
        names[..5],
        [
            "Wand 1 / 1",
            "Wand 1 / 2",
            "Wand 2 / 1",
            "Wand 2 / 2",
            "Wand 3"
        ]
    );
    assert_eq!(listed.len(), 6);

    // All sheets are there. A new wall has none yet, and the check says which.
    let missing = |s: &mut Session| {
        let done = run(s, "sheet.check", json!({}));
        let said = done
            .notes
            .iter()
            .any(|note| note.de.contains("noch kein Blatt"));
        (done.value["elements_without_sheet"].clone(), said)
    };
    assert_eq!(missing(s), (json!([]), false));
    let above = json!({"start": [0, 9000, 2700], "end": [6000, 9000, 2700], "storey": "OG"});
    run(s, "wall.create", above);
    assert_eq!(missing(s), (json!([7]), true));

    // The plan of the storey and of the walls name them all as they are called in the list.
    let line = "Elemente mit den Nummern der Elementliste: ";
    let (by_storey, storeys) = sheets(s, "storey");
    // Three walls are five elements, and the floor lies on them. The wall that came last stands above.
    let of_storeys = on_sheets(&by_storey).into_iter();
    let of_storeys: Vec<String> = of_storeys.map(|own| own.0).collect();
    assert_eq!(of_storeys, ["1–6", "7"]);
    let words: String = storeys[0]
        .split('>')
        .filter_map(|own| own.split('<').next())
        .collect();
    assert!(words.contains(line));
    for (number, name) in &listed[..5] {
        assert!(
            words.contains(&format!("{number} {name}")),
            "{number} {name}: {words}"
        );
    }
    // The first two walls are 1 and 2 with the pieces that came later, 4 and 5. What is no element has a letter.
    let post = beam(
        s,
        [0.0, 30_000.0, 0.0],
        [0.0, 30_000.0, 2000.0],
        100.0,
        100.0,
    );
    let comment =
        json!({"elements": [post], "group": "Lager", "comment": "1 Balkenschuh 100 × 240"});
    run(s, "edit.attributes", comment);
    let of_walls = on_sheets(&sheets(s, "construction").0).into_iter();
    let of_walls: Vec<String> = of_walls.map(|own| own.0).collect();
    assert_eq!(of_walls, ["1, 4", "2, 5", "3", "6", "7"]);
    let (groups, files) = sheets(s, "group");
    let plans = groups.value["plans"].as_array().unwrap();
    let at = plans
        .iter()
        .position(|plan| plan["name"] == "Lager")
        .unwrap();
    assert!(plans[at]["number"].as_str().unwrap().starts_with('G'));
    // The part list has the comment of the part.
    assert!(files[at].contains(">Bemerkung<") && files[at].contains(">1 Balkenschuh 100 × 240<"));
    // Where the plan of the storey shows the walls, each element carries its number.
    let dir = tempfile::tempdir().unwrap();
    let plan = json!({"path": dir.path().join("g.svg"), "language": "de"});
    let drawn = run(s, "sheet.ground_plan", plan);
    let ground = std::fs::read_to_string(drawn.value["files"][0].as_str().unwrap()).unwrap();
    for (number, _) in &listed[..5] {
        assert!(ground.contains(&format!(">Nr. {number}<")), "{number}");
    }
}

/// Two walls of 9000 in elements of up to 4000, drawn with version 0.2.0. The numbers were put in by hand, 101 twice, and
/// all sheets are printed: 206 is the highest, so the second 101 gets 207.
#[test]
fn an_older_drawing_keeps_the_numbers_of_its_elements() {
    let made = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/made_frato/numbers_0_2_0.frato");
    let dir = tempfile::tempdir().unwrap();
    // The numbers are saved with it: opened again there is nothing to say.
    let mut path = made;
    for says in [true, false] {
        let mut session = real();
        let s = &mut session;
        let opening = run(s, "file.open", json!({"path": path}));
        let told = opening.notes.iter();
        let told: Vec<&str> = told
            .map(|note| note.de.as_str())
            .filter(|note| note.contains("eigene Nummer"))
            .collect();
        if says {
            assert!(
                matches!(told[..], [note] if note.contains(": Wand 2 / 3: 101 → 207 (Wand 1 / 3: 101).")),
                "{told:?}"
            );
        } else {
            assert_eq!(told, Vec::<&str>::new());
        }
        // On paper they say less about having the lifting points checked than the sheets do now, so all of them are out.
        let check = run(s, "sheet.check", json!({}));
        assert_eq!(check.value["plans_up_to_date"], json!(0));
        assert_eq!(
            check.value["plans_out_of_date"].as_array().unwrap().len(),
            18
        );
        path = dir.path().join("again.frato");
        run(s, "file.save", json!({"path": path}));
        assert_eq!(only(s), [103, 102, 101, 206, 205, 207]);
    }
}

// Numbers in a file that no element can have or that two have are given anew, the good one stays.
#[test]
fn numbers_from_a_file_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    for y in [0, 5000, 10_000] {
        wall(&mut session, y);
    }
    drop(reopened(&mut session, dir.path()));
    let path = dir.path().join("numbers.frato");
    let format = Format::new(&[]);
    for (numbers, expected) in [
        (
            json!({"by_key": {"w1/": 9, "w2/": 9, "w3/": 0}, "last": 4}),
            [9, 10, 11],
        ),
        (
            json!({"by_key": {"w1/": 4_000_000_000_u32, "w2/": 7}, "last": 4_000_000_000_u32}),
            [1, 7, 2],
        ),
        (json!({"by_key": ["w1/"]}), [1, 2, 3]),
        (json!("none"), [1, 2, 3]),
    ] {
        let mut document = format.load::<Value>(&path).unwrap().package.document;
        document["element_numbers"] = numbers.clone();
        let other = dir.path().join("other.frato");
        format.save(&other, &Package::new(document)).unwrap();
        let mut new = real();
        run(&mut new, "file.open", json!({"path": other}));
        assert_eq!(only(&mut new), expected, "{numbers}");
    }
}

// The front and the cheeks of a dormer are built like walls, but nobody carries them: the wall is the only element.
#[test]
fn a_dormer_brings_no_elements() {
    let mut session = real();
    wall(&mut session, -5000);
    let outline = [
        [0, 0, 3000],
        [10_000, 0, 3000],
        [10_000, 8000, 3000],
        [0, 8000, 3000],
    ];
    let pitch = 45_f64.to_radians();
    let roof = json!({"outline": outline, "pitch": pitch, "measure": "rafter"});
    run(&mut session, "roof.create", roof);
    let dormer = json!({"side": 1, "position": 3800, "up": 2100});
    run(&mut session, "roof.dormer", dormer);
    assert_eq!(numbers(&mut session), [(1, "Wand 1".to_owned())]);
    // So the check says why there is no sheet of them.
    let dir = tempfile::tempdir().unwrap();
    for (cmd, args) in [
        ("sheet.check", json!({})),
        (
            "list.export",
            json!({"layout":"drawings","path":dir.path().join("list.csv")}),
        ),
        ("sheet.plans", json!({"path":dir.path().join("plans.svg")})),
    ] {
        let check = run(&mut session, cmd, args);
        let is_said =
            |note: &&frato_command::Message| note.de.contains("(nicht geteilt), 1 Gaube in ");
        assert_eq!(
            check.notes.iter().filter(is_said).count(),
            1,
            "{cmd}: {check:?}"
        );
    }
}

// A stud of the second piece in the assembly of the first one, as older drawings have it whose walls would be divided
// elsewhere today. Both are still the assemblies of their elements, and no sheet comes twice.
#[test]
fn an_assembly_called_like_its_element_belongs_to_it() {
    let mut session = real();
    let s = &mut session;
    wall(s, 0);
    run(s, "wall.divide", json!({"longest": 4000}));
    let all = s.assemblies();
    let [first, second] = ["Wand 1 / 1", "Wand 1 / 2"].map(|name| {
        let own = all.iter().find(|own| own.name == name).unwrap();
        (own.id, own.elements[0])
    });
    run(s, "assembly.remove", json!({"elements": [second.1]}));
    run(
        s,
        "assembly.add",
        json!({"elements": [second.1], "assembly": first.0}),
    );
    assert_eq!(only(s), [1, 2]);
}

// Two walls of two elements each, and 21 groups of one post each, one plan more than are drawn without a word.
#[test]
fn plans_are_drawn_of_what_is_chosen_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let s = &mut session;
    wall(s, 0);
    wall(s, 5000);
    run(s, "wall.divide", json!({"longest": 4000}));
    let all = s.assemblies();
    let stud = all.iter().find(|own| own.name == "Wand 2 / 1").unwrap();
    let stud = stud.elements[0];
    let mut posts = Vec::new();
    for number in 0..21 {
        let x = 10_000 + 500 * number;
        let post = json!({"start": [x, 0, 0], "end": [x, 0, 1000], "width": 80, "height": 80});
        let post = run(s, "beam.create", post).created[0];
        let ObjectRef::Element(post) = post else {
            panic!("{post:?}");
        };
        let group = json!({"elements": [post], "group": format!("Post {number}")});
        run(s, "edit.attributes", group);
        posts.push(post);
    }
    let choose = |s: &mut Session, ids: &[u64]| {
        let mode = if ids.is_empty() { "none" } else { "replace" };
        run(s, "edit.select", json!({"elements": ids, "mode": mode}));
    };
    let path = dir.path().join("plans.svg");
    let ask = |by: &str| json!({"by": by, "path": path, "language": "de"});

    choose(s, &[stud]);
    let names = |done: &Outcome| -> Vec<String> {
        let sheets = on_sheets(done).into_iter();
        sheets.map(|(_, name)| name).collect()
    };
    let (done, _) = sheets(s, "assembly");
    assert_eq!(names(&done), ["Wand 2 / 1"]);
    assert!(done.notes[0].de.contains("1 von 4"), "{done:?}");
    // The parts can also be named, and then the selection does not count.
    let mut named = ask("group");
    named["elements"] = json!(posts[..20]);
    assert_eq!(s.question("sheet.plans", &named), None);
    assert_eq!(on_sheets(&run(s, "sheet.plans", named)).len(), 20);

    // A post is in no element.
    choose(s, &posts[..1]);
    let refused = run_err(s, "sheet.plans", ask("assembly"));
    assert!(format!("{refused:?}").contains("alle 4"), "{refused:?}");

    choose(s, &posts);
    let question = s.question("sheet.plans", &ask("group")).unwrap();
    assert!(question.de.contains("21 Pläne"), "{question:?}");
    let done = run(s, "sheet.plans", ask("group"));
    assert!(done.notes[0].de.starts_with("21 Pläne"), "{done:?}");
}

#[test]
fn the_drawing_list_accounts_for_undivided_walls_before_the_first_print() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = real();
    for y in [0, 4000] {
        run(
            &mut s,
            "wall.create",
            json!({"start":[0,y,0],"end":[6000,y,0],"height":2600}),
        );
    }
    // Two whole walls, then one in two pieces plus the other whole wall.
    for expected in [2, 3] {
        if expected == 3 {
            run(&mut s, "wall.divide", json!({"wall":1,"longest":3400}));
        }
        let out = run(
            &mut s,
            "list.export",
            json!({"layout":"drawings","path":dir.path().join("list.csv")}),
        );
        let rows = out.value["drawings"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .filter(|r| r["kind"] == "plan" && r["state"] == "missing")
                .count(),
            expected
        );
    }
}
