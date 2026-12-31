//! The load plan of a drawn house, on the real kernel: who goes on which lorry, what is said when that no longer fits, and
//! that nothing moves by itself. The arithmetic of a load is tested where it is, in `loads/packing.rs`.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, Outcome};
use frato_io_native::Package;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

fn wall(s: &mut Session, y: i32, long: i32, more: &Value) {
    let mut wall = json!({"start": [0, y, 0], "end": [long, y, 0], "height": 2500,
        "layers": "ständer 160; platte 15"});
    let more = more.as_object().unwrap().clone();
    wall.as_object_mut().unwrap().extend(more);
    run(s, "wall.create", wall);
}

/// Six walls that do not touch, the first of them an inner one, two elements of a floor and four of a roof.
fn house() -> Session {
    let mut session = real();
    let s = &mut session;
    let inner = json!({"layers": "platte 12; ständer 100; platte 12"});
    wall(s, 0, 4000, &inner);
    for (y, long) in [(1000, 8000), (2000, 5000), (3000, 8000), (4000, 5000)] {
        wall(s, y, long, &json!({}));
    }
    wall(s, 5000, 3000, &inner);
    let outline = json!([[0, 0, 0], [5000, 0, 0], [5000, 5000, 0], [0, 5000, 0]]);
    let floor = json!({"outline": outline, "height": 2500, "above": "platte 22 OSB/3"});
    run(s, "floor.create", floor);
    run(s, "floor.divide", json!({}));
    let outline = json!([[0, 0, 0], [5000, 0, 0], [5000, 6000, 0], [0, 6000, 0]]);
    let roof = json!({"outline": outline, "height": 2800, "pitch": 30_f64.to_radians(),
        "overhang": 0, "verge": 0});
    run(s, "roof.create", roof);
    run(s, "roof.divide", json!({}));
    session
}

fn list(session: &mut Session) -> (Value, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loads.csv");
    let list = json!({"path": path, "layout": "loads", "language": "de"});
    let done = run(session, "list.export", list);
    (done.value, std::fs::read_to_string(path).unwrap())
}

/// The numbers on the two sides of each load, what lies on the left.
fn sides(value: &Value) -> Vec<[Vec<u64>; 2]> {
    let loads = value["loads"].as_array().unwrap().iter();
    let load = |load: &Value| {
        [["left", "lying"], ["right"; 2]].map(|names| {
            let own = load["elements"].as_array().unwrap().iter();
            let own = own.filter(|own| names.contains(&own["side"].as_str().unwrap()));
            own.map(|own| own["number"].as_u64().unwrap()).collect()
        })
    };
    loads.map(load).collect()
}

fn planned(session: &mut Session) -> Vec<[Vec<u64>; 2]> {
    sides(&list(session).0)
}

fn german(done: &Outcome) -> String {
    let notes: Vec<&str> = done.notes.iter().map(|note| note.de.as_str()).collect();
    notes.join("\n")
}

fn plan(session: &mut Session, params: Value) -> Outcome {
    run(session, "load.plan", params)
}

// Upright each side of the frame has (2480 - 400) / 2 = 1040. The outer walls come first although an inner one is number 1.
// 2 (8000 long, 408 kg) to the left; 3 (5000, 258) to the right; 4 (8000, 408) to the lighter right, in the same row, as
// 13000 of 13600 are used; 5 (5000, 258) to the left with 408, where the row is full now, too. Both have 666, so 1 (4000,
// 222) goes to the left into a second row and 6 (3000, 166) to the right: 888 and 832, a difference of 56. The outer rows
// are 175 thick, the inner ones 124: the outermost corner on the left is 200 + 124 + 175 = 499 from the middle.
// 1200 and 2500 make 3700. The floor is 7 and 8 with 5000 x 2500, the roof 9 to 14 with 2979 x 2260, 10 and 13 only 1480
// wide. Of load 2 the last ones are below: 10, 9 and 8 on 2979 + 2979 + 5000 = 10958, and 7 on 9 and 8. With 11 there
// would be only 11, 10 and 9 below, and 8 or 7 on the 1480 of 10, which is more than 300 too narrow; by size the roof
// would lie on the floor. So 11 begins load 3: four of 2979 in one layer, 1200 + 200 = 1400 high.
#[test]
fn a_house_goes_on_three_lorries_in_the_order_of_putting_up() {
    let mut session = house();
    let s = &mut session;
    let done = plan(s, json!({}));
    assert!(!german(&done).contains("Ladung 1:"), "{}", german(&done));
    let (value, file) = list(s);
    assert_eq!(value["loads"], done.value["loads"]);
    let all = sides(&value);
    assert_eq!(all[0], [vec![2, 5, 1], vec![3, 4, 6]]);
    assert_eq!(all[1], [vec![7, 8, 9, 10], vec![]], "{file}");
    assert_eq!(all[2], [vec![11, 12, 13, 14], vec![]]);
    let load = &value["loads"][0];
    assert_eq!(load["elements"][0]["at"], json!([300.0, -499.0, 1200.0]));
    let sums = ["left", "right", "weight", "height"].map(|key| load[key].as_f64().unwrap());
    assert_eq!(sums, [888.0, 832.0, 1720.0, 3700.0]);
    assert_eq!(value["loads"][2]["height"], 1400.0);
    // The same weights as in the list of the elements.
    let path = tempfile::tempdir().unwrap();
    let elements = json!({"path": path.path().join("e.csv"), "layout": "elements"});
    let listed = run(s, "list.export", elements).value["elements"].clone();
    let weight = |own: &Value| own["weight"].as_f64().unwrap().ceil();
    let whole: f64 = listed.as_array().unwrap().iter().map(weight).sum();
    let loads = value["loads"].as_array().unwrap().iter();
    let loaded: f64 = loads.map(|own| own["weight"].as_f64().unwrap()).sum();
    assert_eq!(loaded, whole);
    // As text: the wall with its size and place, and the sum below its load.
    assert!(
        file.contains("\n1;links;1;1;2;Wand 2;8000;2500;175;408;300;"),
        "{file}"
    );
    assert!(
        file.contains(";1720;;") && file.contains(";56;3700;Auflieger"),
        "{file}"
    );
    assert!(file.contains(
        "kein Nachweis der Ladungssicherung. Vor der Ausführung von einer Fachperson prüfen lassen."
    ));
}

#[test]
fn what_is_typed_changes_the_plan() {
    let mut session = house();
    let s = &mut session;
    // 6 and 1 are inner walls of 3000 and 4000, 5 a wall of 5000. 6 to the left (166), 1 to the right (222), 5 to the left
    // (424), 4 to the right (630), 3 to the left (682): 3000 + 5000 + 5000 = 13000, 2 to the right: 4000 + 8000 + 8000 is too
    // long for one row, so it stands in the second.
    plan(s, json!({"order": "6, 1 5-3"}));
    assert_eq!(planned(s)[0], [vec![6, 5, 3], vec![1, 4, 2]]);
    // By number, whatever is selected, and the plan that goes had more.
    let done = plan(s, json!({"numbers": "3 5-6"}));
    assert_eq!(sides(&done.value), [[vec![3, 6], vec![5]]]);
    let said = german(&done);
    assert!(said.contains("Der Plan davor hatte 14 Elemente."), "{said}");
    let done = plan(s, json!({}));
    assert!(!german(&done).contains("Plan davor"), "{}", german(&done));
    // Only what is chosen, and only that is missed later.
    let first = s.elements()[0].id;
    let done = plan(s, json!({"elements": [first]}));
    assert_eq!(sides(&done.value), [[vec![1], vec![]]]);
    assert!(!german(&done).contains("Auf keiner Ladung"));
    // On 7000 the walls of 8000 are too long, so they are on a trailer. Named by its beginning.
    let done = plan(s, json!({"vehicle": "kurz"}));
    for load in done.value["loads"].as_array().unwrap() {
        let elements = load["elements"].as_array().unwrap().iter();
        let is_long = |own: &Value| own["size"][0].as_f64().unwrap() > 7000.0;
        let long = elements.filter(|own| is_long(own)).count();
        assert!(long == 0 || load["vehicle"] == "Auflieger", "{load}");
    }
    // Lorries that take nothing: every element is a special transport and says what is too large, with both measures.
    let done = plan(s, json!({"vehicles": "Karre 2000x1000x3400 10"}));
    let said = german(&done);
    assert_eq!(done.value["loads"].as_array().unwrap().len(), 14);
    assert!(said.contains("Ladung 1: Sondertransport"), "{said}");
    assert!(
        said.contains("Wand 2 (Nr. 2) ist 8000 lang, die Ladefläche 2000."),
        "{said}"
    );
    assert!(said.contains("Wand 2 (Nr. 2) ist 2500 hoch, auf dieser Ladefläche sind 600 erlaubt."));
    assert!(
        said.contains("Die Ladung wiegt 408 kg, die Nutzlast ist 10 kg."),
        "{said}"
    );
}

// Wall 2 of three has studs that nobody knows the density of. It is on no lorry by itself; by hand it is, and then the lorry
// weighs at least what the two others do, whatever the payload is.
#[test]
fn an_element_of_unknown_weight_goes_on_a_lorry_only_by_hand() {
    let mut session = real();
    let s = &mut session;
    for (y, material) in [(0, "C24"), (1000, "Eibe"), (2000, "C24")] {
        let layers = json!({"layers": format!("ständer 160 {material}; platte 15")});
        wall(s, y, 5000, &layers);
    }
    let done = plan(s, json!({}));
    assert_eq!(
        sides(&done.value).concat().concat().len(),
        2,
        "{}",
        done.value
    );
    let named = "weil das Gewicht nicht bekannt ist: 2.";
    let said = german(&done);
    assert!(
        said.contains(named) && said.contains("materialzeile Eibe rohdichte="),
        "{said}"
    );
    let two = list(s).0["loads"][0]["weight"].clone();
    assert!(two.as_f64().unwrap() > 100.0);

    let least = "also lässt sich die Nutzlast nicht prüfen";
    let done = run(s, "load.move", json!({"element": 2, "load": 1}));
    assert!(german(&done).contains(least), "{}", german(&done));
    let (value, file) = list(s);
    let load = &value["loads"][0];
    assert_eq!(
        (&load["weight"], &load["weight_is_least"]),
        (&two, &json!(true))
    );
    let least_of = format!("Mindestens {} kg: ", two.as_f64().unwrap());
    assert!(file.contains(&least_of) && file.contains(least), "{file}");

    run(s, "material.set", json!({"name": "Eibe", "density": 420}));
    let (value, file) = list(s);
    let whole = value["loads"][0]["weight"].as_f64().unwrap();
    assert_eq!(whole, two.as_f64().unwrap() * 1.5);
    assert!(
        !file.contains("Mindestens") && !file.contains(least),
        "{file}"
    );
}

/// Two walls and a floor that rises by 100 on 4000. The floor stays behind, and every total says so.
#[test]
fn a_floor_out_of_level_stays_behind_and_is_named() {
    let mut session = real();
    let s = &mut session;
    for y in [0, 1000] {
        wall(s, y, 5000, &json!({}));
    }
    let outline = json!([[0, 5000, 0], [4000, 5000, 0], [4000, 8000, 0], [0, 8000, 0]]);
    let floor = json!({"outline": outline, "heights": "6000;6100;6100;6000"});
    run(s, "floor.create", floor);
    let named = "Auf keinen Lkw gestellt: 3. Decke 1 liegt nicht waagerecht.";
    let CommandError::Refused(why) = run_err(s, "load.plan", json!({"numbers": "3"})) else {
        panic!()
    };
    assert!(why.de.starts_with(named), "{why:?}");
    // Its number still counts in an order that somebody types.
    for order in ["", "3 2"] {
        let done = plan(s, json!({"order": order}));
        let said = german(&done);
        assert!(
            said.contains("mit 2 von 3 Elementen") && said.contains(named),
            "{said}"
        );
        let mut on = sides(&done.value).concat().concat();
        on.sort_unstable();
        assert_eq!(on, [1, 2]);
    }
    assert!(list(s).1.contains("Auf keiner Ladung: 3."));
    let sheets = tempfile::tempdir().unwrap();
    let path = sheets.path().join("loads.svg");
    let done = run(s, "load.sheets", json!({"path": path, "language": "de"}));
    let drawn = std::fs::read_to_string(done.value["files"][0].as_str().unwrap()).unwrap();
    assert!(drawn.contains("Auf keiner Ladung: 3."), "{drawn}");

    // Nobody knows what Eibe weighs, so no list has the weight.
    run(s, "floor.frame", json!({"material": "Eibe"}));
    let said = german(&plan(s, json!({})));
    assert!(
        said.contains(named) && said.contains("Ihr Gewicht ist nicht bekannt."),
        "{said}"
    );
    assert!(!said.contains("Ihr Gewicht steht"), "{said}");
    run(s, "floor.frame", json!({"material": "C24"}));

    run(s, "floor.edit", json!({"heights": "6000"}));
    let said = german(&plan(s, json!({})));
    assert!(
        said.contains("mit 3 von 3 Elementen") && !said.contains("keinen Lkw"),
        "{said}"
    );
}

#[test]
fn a_plan_is_changed_step_by_step_and_kept() {
    let mut session = house();
    let s = &mut session;
    plan(s, json!({"difference": 500}));
    let before = planned(s);
    // To the other side and first there. Left 888 - 408 = 480, right 832 + 408 = 1240: 760 more, which is over 500. The
    // rows on the right are 2 and 3 with 13000, 4 and 6 with 11000.
    let done = run(
        s,
        "load.move",
        json!({"element": 2, "side": "right", "place": 1}),
    );
    assert_eq!(planned(s)[0], [vec![5, 1], vec![2, 3, 4, 6]]);
    assert!(
        german(&done).contains("Links stehen 480 kg, rechts 1240 kg."),
        "{}",
        german(&done)
    );
    // Without 3 the outer row is 2 alone, then come 4 and 6, and 3 is behind 4, which is put up later.
    let done = run(s, "load.move", json!({"element": 3, "place": 4}));
    assert_eq!(planned(s)[0][1], [2, 4, 6, 3]);
    assert!(
        german(&done).contains("Kommt früher dran als etwas, das vorher vom Lkw muss: 3."),
        "{}",
        german(&done)
    );
    for _ in 0..2 {
        run(s, "edit.undo", json!({}));
    }
    assert_eq!(planned(s), before);
    // The first wall on the last lorry is missing from the first day on. Both loads are named, in the answer and in the
    // list, and once only.
    let last = before.len();
    let done = run(s, "load.move", json!({"element": 2, "load": last + 1}));
    let late = format!(
        "Ladung {}: Kommt früher dran als etwas auf Ladung 1: 2.",
        last + 1
    );
    for said in [german(&done), after(s)] {
        assert!(said.contains(&late), "{said}");
        assert_eq!(said.matches("als etwas auf Ladung").count(), 1, "{said}");
    }
    // The window shows the first notes only.
    assert!(german(&done).starts_with(&late), "{}", german(&done));
    run(s, "edit.undo", json!({}));
    // A new load of its own, and back: the empty one is gone.
    run(s, "load.move", json!({"element": 14, "load": 4}));
    assert_eq!(planned(s)[3], [vec![14], vec![]]);
    run(s, "load.move", json!({"element": 14, "load": 3}));
    assert_eq!(planned(s), before);
    // Where it is already it stays, without a step to undo.
    let done = run(s, "load.move", json!({"element": 14, "load": 3}));
    assert!(
        german(&done).contains("(Nr. 14) ist schon dort"),
        "{}",
        german(&done)
    );
    run(s, "edit.undo", json!({}));
    assert_eq!(planned(s)[3], [vec![14], vec![]]);
    run(s, "edit.redo", json!({}));
    assert_eq!(planned(s), before);
    // What stands cannot lie, and there are no loads in between.
    for wrong in [
        json!({"element": 1, "load": 2}),
        json!({"element": 9, "load": 1}),
        json!({"element": 9, "side": "left"}),
        json!({"element": 1, "load": 5}),
        json!({"element": 99}),
    ] {
        run_err(s, "load.move", wrong);
    }
    assert_eq!(planned(s), before);
    // Without its second load the elements are missed, and come back by hand.
    run(s, "load.delete", json!({"load": 2}));
    let (value, _) = list(s);
    assert_eq!(sides(&value).len(), 2);
    assert_eq!(value["changes"], json!(["On no load: 7, 8, 9, 10."]));
    run(s, "load.delete", json!({}));
    run_err(
        s,
        "list.export",
        json!({"path": "loads.csv", "layout": "loads"}),
    );
    let none = run_err(s, "load.sheets", json!({"path": "loads.pdf"}));
    assert!(matches!(none, CommandError::NotAvailable(_)), "{none:?}");
}

/// What the plan says after a change, in German.
fn after(session: &mut Session) -> String {
    let dir = tempfile::tempdir().unwrap();
    let list = json!({"path": dir.path().join("loads.csv"), "layout": "loads"});
    german(&run(session, "list.export", list))
}

#[test]
fn a_plan_says_what_has_changed_and_moves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = house();
    let s = &mut session;
    plan(s, json!({}));
    let before = planned(s);
    let quiet = after(s);
    assert!(!quiet.contains("Nr."), "{quiet}");
    // 2 mm more are a third of a kilogram of the 408, so it is the size alone that has changed.
    run(s, "wall.edit", json!({"wall": 2, "height": 2502}));
    let said = after(s);
    assert!(said.contains("und ist jetzt 8000 × 2502 × 175, "), "{said}");
    // Wall 2 is higher than the 2800 over the platform, wall 5 goes and another one comes.
    run(s, "wall.edit", json!({"wall": 2, "height": 2900}));
    let said = after(s);
    assert!(said.contains("Wand 2 (Nr. 2) war beim Planen 8000 × 2500 × 175, 408 kg und ist jetzt 8000 × 2900 × 175, "), "{said}");
    assert!(
        said.contains(
            "Ladung 1: Wand 2 (Nr. 2) ist 2900 hoch, auf dieser Ladefläche sind 2800 erlaubt."
        ),
        "{said}"
    );
    run(s, "wall.delete", json!({"wall": 5}));
    wall(s, 9000, 2000, &json!({}));
    let said = after(s);
    assert!(
        said.contains("Geplant, aber nicht mehr in der Zeichnung: 5."),
        "{said}"
    );
    assert!(said.contains("Auf keiner Ladung: 15."), "{said}");
    // The window says the same above the rows, but what is in a sum of the list only there.
    let shown = s.list("loads", None).unwrap();
    let above: Vec<&str> = shown.notes.iter().map(|own| own.de.as_str()).collect();
    let above = above.join("\n");
    assert!(above.contains("Auf keiner Ladung: 15."), "{above}");
    assert!(!above.contains("erlaubt"), "{above}");
    let now = planned(s);
    assert_eq!(now[0], [vec![2, 1], vec![3, 4, 6]]);
    assert_eq!(now[1..], before[1..]);
    // The file keeps the plan with what it knew.
    let path = dir.path().join("loads.frato");
    run(s, "file.save", json!({"path": path}));
    let mut opened = real();
    run(&mut opened, "file.open", json!({"path": path}));
    assert_eq!(
        (after(&mut opened), planned(&mut opened)),
        (said, now.clone())
    );
    // With other values it would have to plan anew, so it names them and does nothing. What the plan has already is no
    // other value.
    let both =
        json!({"keep": true, "vehicle": "Kurz", "order": "5", "frame": 500, "difference": 1000});
    match run_err(s, "load.plan", both) {
        CommandError::BadParameter { name, message } => {
            assert_eq!(name, "keep");
            assert!(
                message.de.ends_with("lass weg: frame, order, vehicle"),
                "{message:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    // Taken over it is quiet about the size, but not about what does not fit, nor about the wall on no load.
    plan(s, json!({"keep": true}));
    let said = after(s);
    assert_eq!(planned(s), now);
    assert!(
        !said.contains("war beim Planen") && !said.contains("nicht mehr in"),
        "{said}"
    );
    assert!(
        said.contains("sind 2800 erlaubt") && said.contains("Auf keiner Ladung: 15."),
        "{said}"
    );
    run(s, "load.move", json!({"element": 15, "load": 1}));
    // Wall 2 weighs 460 now: 460 + 222 on the left are less than the 832 on the right. 15 is an outer wall, so it is put
    // up before the inner wall 1, and nothing on the other loads comes too late because of it.
    assert_eq!(planned(s)[0], [vec![2, 15, 1], vec![3, 4, 6]]);
    assert!(!after(s).contains("früher dran"), "{}", after(s));
}

#[test]
fn a_sheet_for_each_load_shows_its_elements() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = house();
    let s = &mut session;
    plan(s, json!({}));
    let ask = json!({"path": dir.path().join("loads.svg"), "language": "de"});
    let drawn = run(s, "load.sheets", ask);
    for note in ["Gewichte ohne:", "kein Nachweis der Ladungssicherung"] {
        assert_eq!(german(&drawn).matches(note).count(), 1);
    }
    let files = drawn.value["files"].as_array().unwrap().iter();
    let files: Vec<String> = files
        .map(|file| std::fs::read_to_string(file.as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(files.len(), 3);
    for name in ["Wand 2", "Wand 6", "1720", "Schwerpunkt", "Auflieger"] {
        assert!(files[0].contains(name), "{name}");
    }
    // The walls are 2500 high; the platform drawn below them is no part of that.
    assert!(
        files[0].contains(">2500<") && !files[0].contains(">2650<"),
        "{}",
        files[0]
    );
    // The walls have no insulation that somebody named, and the load has a frame, but no battens.
    let without = "Gewichte ohne: Schrauben, Beschläge, Gestell, Dämmung zwischen den Hölzern";
    assert!(files[0].contains(without), "{}", files[0]);
    // A lorry that nobody has changed is called as in the language of the sheet.
    let ask = json!({"path": dir.path().join("en.svg"), "load": 1, "language": "en"});
    let drawn = run(s, "load.sheets", ask).value["files"][0].clone();
    let english = std::fs::read_to_string(drawn.as_str().unwrap()).unwrap();
    assert!(english.contains("Trailer") && !english.contains("Auflieger"));
    assert!(files[1].contains("Decke 1 / 2") && !files[1].contains("Wand 2"));
    // The last one alone, and a load that is not there.
    let ask = json!({"path": dir.path().join("one.svg"), "load": 3, "language": "de"});
    assert_eq!(
        run(s, "load.sheets", ask).value["files"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    run_err(
        s,
        "load.sheets",
        json!({"path": dir.path().join("no.svg"), "load": 4}),
    );
    // The sheet is out of date when an element goes over to another side.
    let check =
        |s: &mut Session| run(s, "sheet.check", json!({})).value["plans_out_of_date"].clone();
    assert_eq!(check(s), json!([]));
    run(s, "load.move", json!({"element": 1, "side": "right"}));
    assert_eq!(check(s).as_array().unwrap().len(), 1);
    // Who prints a plan that is older than the house is told.
    run(s, "wall.delete", json!({"wall": 6}));
    let ask = json!({"path": dir.path().join("late.svg"), "load": 2});
    let said = german(&run(s, "load.sheets", ask));
    assert!(said.contains("nicht mehr in der Zeichnung: 6."), "{said}");
}

// A = walls, B = floors and roof (7..10), C = roof alone (11..14). The number on B is not a lorry key.
#[test]
fn a_changed_load_sheet_needs_a_fresh_choice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two.svg");
    let issue = json!({"path": path, "load": 2, "language": "de"});
    let renew = json!({"path": path});
    let s = &mut house();
    plan(s, json!({}));
    run(s, "load.sheets", issue.clone());
    let old = std::fs::read_to_string(&path).unwrap();
    assert!(old.contains("Decke 1 / 2"));
    let check = |s: &mut Session, current: bool| {
        let sheets = run(s, "sheet.check", json!({})).value;
        let list = json!({"layout": "drawings", "path": dir.path().join("plans.csv")});
        let rows = run(s, "list.export", list).value;
        let mut rows = rows["drawings"].as_array().unwrap().iter();
        let row = rows.find(|row| row["number"] == "L2").unwrap();
        if current {
            assert_eq!(sheets["plans_out_of_date"], json!([]));
            assert_eq!(row["state"], "up_to_date");
        } else {
            assert_eq!(sheets["plans_out_of_date"], json!(["Ladung 2"]));
            assert_eq!(row["state"], "out_of_date");
        }
    };
    check(s, true);
    for (command, args) in [
        ("material.set", json!({"name": "C24", "density": 840})),
        ("load.delete", json!({"load": 1})),
    ] {
        run(s, command, args);
        let before = s.document().undo;
        let error = run_err(s, "sheet.renew", renew.clone());
        let CommandError::Refused(why) = error else {
            panic!("{error:?}");
        };
        assert!(why.de.contains("Ladung 2") && why.de.contains("ladeblätter"));
        assert!(why.en.contains("loadsheets"));
        assert_eq!(s.document().undo, before);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), old);
        check(s, false);
        run(s, "edit.undo", json!({}));
        check(s, true);
    }
    run(s, "edit.redo", json!({}));
    let file = json!({"path": dir.path().join("changed.frato")});
    run(s, "file.save", file.clone());
    let opened = &mut real();
    run(opened, "file.open", file);
    check(opened, false);

    // Slot 2 still exists when none of its roof elements can be drawn. Do not forget the print.
    run(opened, "roof.delete", json!({"roof": 1}));
    let error = run_err(opened, "sheet.renew", renew.clone());
    assert!(matches!(error, CommandError::Refused(_)));
    run(opened, "edit.undo", json!({}));
    check(opened, false);

    // Another stale plan can still be issued, without replacing B's print.
    let id = beam(
        opened,
        [0.0, -500.0, 0.0],
        [1000.0, -500.0, 0.0],
        80.0,
        120.0,
    );
    let other = dir.path().join("beam.svg");
    let ask = json!({"path": other, "elements": [id], "name": "Beam", "views": ["top"]});
    run(opened, "sheet.plan", ask);
    let longer = json!({"elements": [id], "length": 2400});
    run(opened, "edit.attributes", longer);
    let out = run(opened, "sheet.renew", json!({"path": other}));
    assert_eq!(out.value["plans"].as_array().unwrap().len(), 1);
    assert_eq!(out.value["plans"][0]["name"], "Beam");
    assert!(german(&out).contains("Ladung 2"));
    check(opened, false);
    assert_eq!(planned(opened)[1], [vec![11, 12, 13, 14], vec![]]);
    run(opened, "load.sheets", issue);
    let new = std::fs::read_to_string(&path).unwrap();
    assert!(new.contains("Dach 1 / 6") && !new.contains("Decke 1 / 2"));
    check(opened, true);
    run(opened, "edit.undo", json!({}));
    check(opened, false);

    // Back at A/B/C, B is current. Without C its sheet has to name the roof that is on no load now. With A alone the
    // number really is gone.
    run(s, "edit.undo", json!({}));
    check(s, true);
    let unchanged = run_err(s, "sheet.renew", renew.clone());
    assert!(matches!(unchanged, CommandError::Refused(why) if why.en.contains("No printed plan")));
    run(s, "load.delete", json!({"load": 3}));
    check(s, false);
    run(s, "load.delete", json!({"load": 2}));
    let forgotten = run(s, "sheet.renew", renew);
    assert_eq!(forgotten.value["gone"], json!(["Ladung 2"]));
    assert_eq!(forgotten.value["files"], json!([]));
    run(s, "edit.undo", json!({}));
    check(s, false);

    // One refusal names every print that it holds for.
    run(s, "edit.undo", json!({}));
    let first = json!({"path": dir.path().join("one.svg"), "load": 1, "language": "de"});
    run(s, "load.sheets", first);
    run(s, "material.set", json!({"name": "C24", "density": 840}));
    let error = run_err(s, "sheet.renew", json!({"path": path}));
    assert!(
        matches!(&error, CommandError::Refused(why) if why.de.contains("Ladung 1, Ladung 2")),
        "{error:?}"
    );
}

#[test]
fn hostile_values_are_refused_and_a_hostile_file_is_read() {
    let mut session = house();
    let s = &mut session;
    plan(s, json!({}));
    let before = planned(s);
    let vehicles = |own: &str| json!({ "vehicles": own });
    for (key, wrong) in [
        ("vehicles", vehicles("A 0x2480x1200 24000")),
        ("vehicles", vehicles("A 13600x2480x1200 1e9")),
        ("vehicles", vehicles("A 13600x2480x1200 NaN")),
        ("vehicles", vehicles("A 13600x2480x3900 24000")),
        ("vehicles", vehicles("A 13600x2480 24000")),
        ("vehicles", vehicles("13600x2480x1200 24000")),
        (
            "vehicles",
            vehicles("A 13600x2480x1200 9; a 7000x2480x1200 9"),
        ),
        ("vehicles", vehicles(&"A 1x1x1 1;".repeat(200))),
        ("vehicle", json!({"vehicle": "Zug"})),
        ("order", json!({"order": "3 99"})),
        ("order", json!({"order": "1-99999999999999999999"})),
        ("order", json!({"order": "-1"})),
        ("battens", json!({"battens": 1e9})),
        ("frame", json!({"frame": 1501})),
        ("difference", json!({"difference": -1})),
    ] {
        match run_err(s, "load.plan", wrong) {
            CommandError::BadParameter { name, .. } => assert_eq!(name, key),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(planned(s), before);

    // A lorry that cannot be takes its load along, an element is on the first load that names it, and the rest stays.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("loads.frato");
    run(s, "file.save", json!({"path": path}));
    let format = newest();
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    let plan = &mut document["loads"];
    let first = plan["loads"][0]["sides"][0][0].clone();
    plan["loads"][1]["vehicle"]["length"] = json!(-1);
    plan["loads"][2]["sides"][1] = json!([first, "nothing", ""]);
    plan["known"][first.as_str().unwrap()]["turn"] = json!(u64::MAX);
    format.save(&path, &Package::new(document)).unwrap();
    let mut opened = real();
    run(&mut opened, "file.open", json!({"path": path}));
    assert_eq!(planned(&mut opened), [before[0].clone(), before[2].clone()]);
    // An element that comes in gets a turn although the last one in the file is the highest number there is.
    run(&mut opened, "load.move", json!({"element": 7, "load": 3}));
}

// A standing load starts with four lines. Four warnings and three notes, or two
// warnings and five notes, would both give eleven where the sheet takes ten.
#[test]
fn a_full_load_sheet_keeps_the_exclusions_and_names_the_remaining_warnings() {
    let dir = tempfile::tempdir().unwrap();
    for (length, count) in [(2500, 4), (7200, 2)] {
        let s = &mut real();
        let bar = |s: &mut Session, y| beam(s, [0., y, 0.], [3000., y, 0.], 100., 100.);
        let old = bar(s, -1000.);
        let loose = (length == 7200).then(|| bar(s, -2000.));
        let frame = |s: &mut Session, y| {
            let wall =
                json!({"start":[0,y,0], "end":[length,y,0], "height":2500, "build_up":"frame"});
            run(s, "wall.create", wall).created[0]
        };
        let frato_command::ObjectRef::Element(first) = frame(s, 0) else {
            panic!()
        };
        run(
            s,
            "building.mark",
            json!({"elements":[old], "mark":"existing"}),
        );
        if let Some(id) = loose {
            run(
                s,
                "assembly.create",
                json!({"elements":[id,first], "name":"Kit"}),
            );
            frame(s, 1000);
            plan(s, json!({"difference":100}));
            run(s, "load.move", json!({"element":2,"side":"left","place":1}));
            frame(s, 2000);
        } else {
            // 2500 > 2400, 2500 + 1600 > 4000, 78 kg > 70, hence special transport.
            plan(s, json!({"vehicles":"Cart 2400x1500x1600 70"}));
        }
        let load = &list(s).0["loads"][0];
        assert_eq!(load["remarks"].as_array().unwrap().len(), count);
        for ext in ["pdf", "svg"] {
            let path = dir.path().join(format!("{length}.{ext}"));
            run(
                s,
                "load.sheets",
                json!({"load":1,"path":path,"paper":"a4","language":"en"}),
            );
            let bytes = std::fs::read(path).unwrap();
            if ext == "pdf" {
                assert!(bytes.starts_with(b"%PDF"));
                continue;
            }
            let svg = String::from_utf8(bytes).unwrap();
            for text in [
                "Weights without:",
                "Planning aid",
                "Parts omitted:",
                "More remarks in the load plan list: 1.",
            ] {
                assert!(svg.contains(text), "{length}: {text}");
            }
            if loose.is_some() {
                assert!(
                    svg.contains("not assigned to any element") && svg.contains("On no load: 3.")
                );
            } else {
                assert!(svg.contains("Special transport"));
            }
        }
    }
}

#[test]
fn the_weight_basis_goes_with_the_figures() {
    let dir = tempfile::tempdir().unwrap();
    let s = &mut real();
    wall(s, 0, 2400, &json!({"layers": "studs 160 C24"}));
    run(s, "wall.frame", json!({"wall": 1, "spacing": 600}));
    wall(s, 1000, 2400, &json!({"layers":"studs 160 C24"}));
    run(s, "building.mark", json!({"wall":2, "mark":"existing"}));
    plan(s, json!({}));
    let view = s.list("loads", None).unwrap();
    let above: Vec<_> = view.notes.iter().map(|note| note.de.as_str()).collect();
    let mut texts = vec![above.join("\n")];
    for (command, name, mut ask) in [
        ("list.export", "list.csv", json!({"layout": "loads"})),
        ("load.sheets", "sheet.svg", json!({"load": 1})),
    ] {
        let path = dir.path().join(name);
        ask["path"] = json!(path);
        ask["language"] = json!("de");
        let done = run(s, command, ask);
        texts.push(german(&done));
        texts.push(std::fs::read_to_string(path).unwrap());
    }
    for text in texts {
        for note in [
            "Teile weggelassen:",
            "Schrauben, Beschläge",
            "Dämmung zwischen den Hölzern",
            "Planungshilfe",
        ] {
            assert_eq!(text.matches(note).count(), 1, "{text}");
        }
    }
}

// The dormer stays off the lorry. Its roof has (0.0082 + 0.2938) m³ of insulation, its cheeks have no fill specified.
// With 89.471 kg of parts that makes 98.531 or 107.591 kg. Only the main roof's own insulation changes the load:
// element 2 has 0.00464 + 0.00985 + 0.02304 + 0.45318 m³ on about 145.5 kg of timber.
#[test]
fn insulation_in_the_dormer_estimate_is_not_cargo() {
    let dir = tempfile::tempdir().unwrap();
    let s = &mut real();
    let outline = json!([
        [0, 0, 2700],
        [6000, 0, 2700],
        [6000, 4500, 2700],
        [0, 4500, 2700]
    ]);
    let roof = json!({"outline": outline, "pitch": 45_f64.to_radians(), "measure": "rafter",
        "spacing": 900, "overhang": 300, "verge": 0, "rafter_height": 160});
    run(s, "roof.create", roof);
    let dormer = json!({"side": 1, "position": 1200, "up": 900.0 * 2_f64.sqrt(), "width": 1800,
        "height": 950, "rafter_height": 160, "window": false});
    run(s, "roof.dormer", dormer);
    let layers = json!({"between": "insulation 160 Mineral wool"});
    run(s, "roof.layers", layers);
    let divide = json!({"widest": 3200, "longest": 6000, "heaviest": 2000});
    run(s, "roof.divide", divide);
    let density = |kg: u32| json!({"name": "Mineral wool", "density": kg});
    run(s, "material.set", density(30));
    plan(s, json!({}));
    let read = |s: &mut Session| {
        let path = dir.path().join("plan.csv");
        let ask = json!({"path": path, "layout": "loads", "language": "de"});
        let done = run(s, "list.export", ask);
        let csv = std::fs::read_to_string(path).unwrap();
        let ask = json!({"path": dir.path().join("lift.csv"), "layout": "elements"});
        let elements = run(s, "list.export", ask).value;
        let mut rows = elements["elements"].as_array().unwrap().iter();
        let under = rows.find(|row| row["number"] == 2).unwrap();
        let loads = done.value["loads"].clone();
        (german(&done), csv, loads, under.clone())
    };
    let light = read(s);
    run(s, "material.set", density(60));
    let heavy = read(s);
    // Sum rounded elements: 49 + 161 + 3 × 110 + 49, then 59 + 175 + 2 × 142 + 141 + 59.
    for ((reply, csv, loads, under), estimate, fill, carried, total) in [
        (&light, 99, "9,06", 161.0, 589.0),
        (&heavy, 108, "18,12", 175.0, 718.0),
    ] {
        let note = format!(
            "Gaube 1 (etwa {estimate} kg, davon {fill} kg Dämmung, ohne nicht angegebene Dämmung)"
        );
        for text in [reply, csv] {
            assert_eq!(text.matches(&note).count(), 1, "{text}");
        }
        let words = under["without"].as_str().unwrap();
        assert!(words.contains("fittings and dormer 1 (about"), "{words}");
        assert!(
            words.ends_with("without unspecified insulation)"),
            "{words}"
        );
        assert_eq!(under["weight"].as_f64().unwrap().ceil(), carried);
        let all = loads.as_array().unwrap().iter();
        let kg: f64 = all.map(|load| load["weight"].as_f64().unwrap()).sum();
        assert_eq!(kg, total);
    }
    // The positions, centres of gravity and weight notes follow the edit and survive reopening.
    run(s, "edit.undo", json!({}));
    assert_eq!(read(s), light);
    run(s, "edit.redo", json!({}));
    let file = json!({"path": dir.path().join("dormer.frato")});
    run(s, "file.save", file.clone());
    let opened = &mut real();
    run(opened, "file.open", file);
    assert_eq!(read(opened), heavy);
}

/// A dormer that is lifted with its element is in the weight, but not its window, nor what has no density. The plan and the
/// sheet say so as the list of the elements does.
#[test]
fn what_a_dormer_leaves_out_is_said_on_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = real();
    let s = &mut session;
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": 45_f64.to_radians(),
        "overhang": 500, "verge": 400});
    run(s, "roof.create", roof);
    run(s, "roof.layers", json!({"between": "dämmung 200 luft"}));
    run(s, "roof.divide", json!({}));
    let dormer = json!({"side": 1, "position": 3800, "up": 1500, "window": true,
        "layers": "ständer 120 C24 + Hausmarke"});
    run(s, "roof.dormer", dormer);
    let assemblies = s.assemblies();
    let owned: Vec<u64> = assemblies
        .iter()
        .flat_map(|own| own.elements.clone())
        .collect();
    let parts = s
        .elements()
        .into_iter()
        .filter(|own| own.subgroup == "Gaube 1");
    let parts: Vec<u64> = parts
        .map(|own| own.id)
        .filter(|id| !owned.contains(id))
        .collect();
    let home = assemblies
        .iter()
        .find(|own| own.name == "Dach 1 / 3")
        .unwrap()
        .id;
    run(
        s,
        "assembly.add",
        json!({"assembly": home, "elements": parts}),
    );

    let list = json!({"path": dir.path().join("e.csv"), "layout": "elements"});
    let hung = run(s, "list.export", list).value["elements"].clone();
    let own = hung.as_array().unwrap().iter();
    let own = own.map(|own| own["without"].as_str().unwrap());
    let own = own
        .filter(|own| own.contains("without window and Hausmarke"))
        .count();
    assert_eq!(own, 1, "{hung}");
    let without = "Fenster und Hausmarke von Dach 1, Gaube 1";
    // A standing load as well: its sheet must not mention the dormer on a lying load.
    wall(s, -5000, 2400, &json!({}));
    let said = german(&plan(s, json!({})));
    assert!(said.contains(without), "{said}");
    let ask = json!({"path": dir.path().join("loads.svg"), "language": "de"});
    let drawn = run(s, "load.sheets", ask);
    assert_eq!(german(&drawn).matches(without).count(), 1);
    let files = drawn.value["files"].as_array().unwrap().iter();
    assert!(files.len() > 1);
    let mut found = 0;
    for (load, file) in (1_usize..).zip(files) {
        let sheet = std::fs::read_to_string(file.as_str().unwrap()).unwrap();
        let here = sheet.matches("Hausmarke von Dach 1, Gaube 1").count();
        found += here;
        let ask = json!({"path": dir.path().join("one.svg"), "load": load, "language": "de"});
        let reply = german(&run(s, "load.sheets", ask));
        assert_eq!(reply.matches(without).count(), here, "{reply}");
    }
    assert_eq!(found, 1);
}
