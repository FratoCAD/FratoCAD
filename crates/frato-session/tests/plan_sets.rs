//! The plans of a permit as a set in the drawing, on the real kernel and read from the files that are printed.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::path::Path;
use std::sync::Arc;

use common::house::{around, house, lower_house, roof, upper_walls, wall};
use common::*;
use frato_command::{CommandHost, DrawnSheet, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// The files of a print by their names, with what is in them.
fn files(outcome: &Outcome) -> Vec<(String, String)> {
    let files = outcome.value["files"].as_array().unwrap().iter();
    let files = files.map(|file| {
        let file = Path::new(file.as_str().unwrap());
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        // DXF files have a byte for each letter.
        let bytes = std::fs::read(file).unwrap();
        let text = String::from_utf8(bytes);
        let text =
            text.unwrap_or_else(|bad| bad.as_bytes().iter().map(|own| char::from(*own)).collect());
        (name, text)
    });
    files.collect()
}

fn print(s: &mut Session, id: &str, ending: &str, more: Value) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let mut ask = json!({"path": dir.path().join(format!("p.{ending}"))});
    let own = ask.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    files(&run(s, id, ask))
}

#[track_caller]
fn assert_same(what: &str, one: &[(String, String)], other: &[(String, String)]) {
    let names = |all: &[(String, String)]| all.iter().map(|own| own.0.clone()).collect::<Vec<_>>();
    assert_eq!(names(one), names(other), "{what}");
    for ((name, one), (_, other)) in one.iter().zip(other) {
        let lines = one.lines().zip(other.lines()).enumerate();
        for (at, (one, other)) in lines {
            assert_eq!(one, other, "{what}: line {at} of {name}");
        }
        assert_eq!(one.lines().count(), other.lines().count(), "{what}: {name}");
    }
}

/// The name of every sheet of the set and the number that is on it; none if it is asleep.
fn sheets(s: &mut Session) -> Vec<(String, Option<String>)> {
    let list = run(s, "drawing.list", json!({})).value;
    let plans = list["drawings"].as_array().unwrap();
    let ids = list["sets"][0]["drawings"].as_array().unwrap().iter();
    let own = ids.map(|id| plans.iter().find(|own| own["drawing"] == *id).unwrap());
    let own = own.map(|own| {
        let number = own["number"].as_str().unwrap().to_owned();
        let is_awake = own["asleep"] == false;
        (
            own["name"].as_str().unwrap().to_owned(),
            is_awake.then_some(number),
        )
    });
    own.collect()
}

fn names(s: &mut Session) -> Vec<String> {
    sheets(s).into_iter().map(|own| own.0).collect()
}

fn numbers(s: &mut Session) -> Vec<Option<String>> {
    sheets(s).into_iter().map(|own| own.1).collect()
}

/// `1 / 3`, `2 / 3`, `3 / 3`.
fn counted(count: usize) -> Vec<Option<String>> {
    (1..=count)
        .map(|at| Some(format!("{at} / {count}")))
        .collect()
}

/// The things of a plan with this in their keys: the key, whether it is hidden and whether it is moved.
fn found(s: &mut Session, plan: u64, text: &str) -> Vec<(String, bool, bool)> {
    let things = run(s, "drawing.things", json!({"drawing": plan, "find": text})).value;
    let things = things["things"].as_array().unwrap().iter();
    let things = things.map(|own| {
        let key = own["key"].as_str().unwrap().to_owned();
        (
            key,
            own["hidden"] == true,
            own["moved"] != json!([0.0, 0.0]),
        )
    });
    things.collect()
}

/// Where a thing of a plan lies on the paper.
fn at(s: &mut Session, plan: u64, key: &str) -> [f64; 2] {
    let things = run(s, "drawing.things", json!({"drawing": plan, "find": key})).value;
    let mut things = things["things"].as_array().unwrap().iter();
    let own = things.find(|own| own["key"] == key);
    let own = own.unwrap_or_else(|| panic!("{key} is not on plan {plan}"));
    [0, 1].map(|axis| own["low"][axis].as_f64().unwrap())
}

fn says(outcome: &Outcome, text: &str) -> usize {
    let notes = outcome.notes.iter();
    notes.map(|note| note.de.matches(text).count()).sum()
}

#[test]
fn a_shifted_dimension_keeps_its_key_when_the_ground_plan_changes_colour() {
    let mut s = lower_house();
    run(&mut s, "drawing.ground_plan", json!({}));
    let key = "ground/length/below-whole";
    run(
        &mut s,
        "drawing.move",
        json!({"drawing":1,"things":[key],"up":-7}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"all":true,"mark":"existing"}),
    );
    run(
        &mut s,
        "building.mark",
        json!({"wall":5,"mark":"demolished"}),
    );
    // A child segment has the same prefix; only the whole dimension was moved.
    let whole = found(&mut s, 1, key).into_iter().find(|own| own.0 == key);
    assert_eq!(whole, Some((key.to_owned(), false, true)));
    let dxf = print(&mut s, "drawing.print", "dxf", json!({"drawing":1}));
    let layers: Vec<_> = dxf[0].1.lines().collect();
    for (name, present) in [
        ("EXISTING", true),
        ("DEMOLISHED", true),
        ("NEW_WORK", false),
    ] {
        assert_eq!(
            layers
                .windows(2)
                .any(|pair| pair[0].trim() == "8" && pair[1] == name),
            present,
            "{name}"
        );
    }
}

#[test]
fn a_set_prints_the_sheets_of_the_permit() {
    for more in [
        json!({"ground": -300}),
        json!({"sheets": "single", "units": "m", "language": "en"}),
        json!({"walls": "built", "scale": "50", "text": 2.5}),
        json!({"sheets": "single", "views": ["sections", "ground_plans"], "paper": "a3"}),
    ] {
        let mut s = house();
        run(
            &mut s,
            "project.data",
            json!({"name": "Neubau", "north": "20"}),
        );
        let permit = print(&mut s, "sheet.permit", "dxf", more.clone());
        let set = run(&mut s, "drawing.permit", more.clone()).value["set"].to_string();
        let set = print(&mut s, "drawing.print", "dxf", json!({"set": set}));
        assert_same(&more.to_string(), &permit, &set);
        // What was printed is known as printed.
        let list = run(&mut s, "drawing.list", json!({})).value;
        let mut plans = list["drawings"].as_array().unwrap().iter();
        assert!(plans.all(|own| own["up_to_date"] == true), "{more}: {list}");
    }
}

#[test]
fn a_printed_permit_is_kept_as_it_was_printed() {
    let mut s = house();
    let ask = json!({"ground": -300, "units": "m", "paper": "a2", "orientation": "upright"});
    let permit = print(&mut s, "sheet.permit", "dxf", ask);
    let kept = run(&mut s, "drawing.keep", json!({"plan": "Ansicht hinten"}));
    assert_eq!(
        kept.value["drawings"].as_array().unwrap().len(),
        permit.len()
    );
    let set = print(&mut s, "drawing.print", "dxf", json!({"set": "Bauantrag"}));
    assert_same("kept", &permit, &set);

    // What is gone is not kept: its print stays known, and whoever asks for it hears why.
    let mut s = house();
    print(
        &mut s,
        "sheet.permit",
        "dxf",
        json!({"views": ["ground_plans"]}),
    );
    for wall in [6, 7, 8, 9] {
        run(&mut s, "wall.delete", json!({"wall": wall}));
    }
    run_err(&mut s, "drawing.keep", json!({"plan": "Grundriss OG"}));
    let kept = run(&mut s, "drawing.keep", json!({"plan": "Grundriss EG"}));
    assert_eq!(says(&kept, "sein Druck bleibt"), 1, "{:?}", kept.notes);
    assert_eq!(names(&mut s), ["Grundriss EG"]);
    let why = run_err(&mut s, "drawing.keep", json!({"plan": "Grundriss OG"}));
    assert!(why.to_string().contains("OG"), "{why}");
}

#[test]
fn edited_eaves_stay_with_their_side_after_a_pitch_change() {
    let mut s = house();
    let pitch = |rise: f64| json!({"side": 1, "pitch": rise.atan()});
    run(&mut s, "roof.edit", pitch(0.75));
    run(
        &mut s,
        "drawing.permit",
        json!({"sheets": "single", "views": ["elevations"]}),
    );
    let marks = found(&mut s, 3, "height/eaves-1");
    assert_eq!(marks.len(), 2, "{marks:?}");
    let key = |end: &str| marks.iter().find(|m| m.0.ends_with(end)).unwrap().0.clone();
    let low = key("eaves-1");
    let high = key("eaves-1-side-1");
    run(
        &mut s,
        "drawing.move",
        json!({"drawing":3,"things":[low],"up":7}),
    );
    // Automatic heights cannot be overwritten: hide one and put the user's own text in its place.
    run(&mut s, "drawing.hide", json!({"drawing":3,"things":[high]}));
    run(
        &mut s,
        "drawing.text",
        json!({"drawing":3,"at":[40,60,0],"text":"Hoftraufe","on":"sheet"}),
    );
    run(&mut s, "roof.edit", pitch(0.8));
    let dir = tempfile::tempdir().unwrap();
    let file = json!({"path":dir.path().join("plans.frato")});
    run(&mut s, "file.save", file.clone());
    let mut opened = Session::new(Arc::new(KernelGeometry));
    run(&mut opened, "file.open", file);
    for session in [&mut s, &mut opened] {
        let marks = found(session, 3, "height/eaves-1");
        assert!(marks.contains(&(low.clone(), false, true)), "{marks:?}");
        assert!(marks.contains(&(high.clone(), true, false)), "{marks:?}");
        let pages = print(session, "drawing.print", "svg", json!({"drawing":3}));
        assert!(pages.iter().any(|(_, svg)| svg.contains(">Hoftraufe<")));
    }
}

/// What was changed by hand stays with its own thing: it goes to no other one that looks the same, and is not lost when the
/// house around it changes.
#[test]
fn changes_by_hand_stay_with_their_own_thing() {
    // Two houses side by side with one pitch, the first one larger. Its slope has the words; without it the other one has.
    let mut s = Session::new(Arc::new(KernelGeometry));
    let more = json!({"storey": "EG", "height": 2500});
    around(&mut s, [0, 0], [8000, 5000], 0, &more);
    around(&mut s, [11500, 0], [16500, 4000], 0, &more);
    roof(&mut s, [-190, -190], [8190, 5190], 4000);
    roof(&mut s, [11310, -190], [16690, 4190], 3600);
    let ask = json!({"sheets": "single", "views": ["elevations"], "ground": -1000});
    run(&mut s, "drawing.permit", ask);
    let words = found(&mut s, 1, "note/pitch");
    assert!(
        words.len() == 1 && words[0].0.contains("pitch-1-"),
        "{words:?}"
    );
    let shift = json!({"drawing": 1, "things": [words[0].0], "up": 7});
    run(&mut s, "drawing.move", shift);
    run(&mut s, "roof.delete", json!({"roof": 1}));
    let words = found(&mut s, 1, "note/pitch");
    assert!(
        words.len() == 1 && words[0].0.contains("pitch-2-"),
        "{words:?}"
    );
    assert!(!words[0].2, "{words:?}");

    // One wall more in a storey of 44.
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(&mut s, [0, 0], [8000, 5000], 0, &more);
    for at in 0..40 {
        let x = 200 + 150 * at;
        wall(&mut s, [x, 700, 0], [x, 1100, 0], "EG");
    }
    let ask = json!({"sheets": "single", "views": ["elevations"], "ground": -1000});
    run(&mut s, "drawing.permit", ask);
    let floor = "side/height/storey-1to44";
    run(
        &mut s,
        "drawing.move",
        json!({"drawing": 1, "things": [floor], "up": 7}),
    );
    let moved = at(&mut s, 1, floor);
    wall(&mut s, [1000, 2200, 0], [2000, 2200, 0], "EG");
    assert_eq!(at(&mut s, 1, "side/height/storey-1to45"), moved);

    // The clear height under the roof is 3545 and gets less when the roof is less steep.
    let mut s = house();
    let ask = json!({"sheets": "single", "views": ["sections", "ground_plans"]});
    let set = run(&mut s, "drawing.permit", ask).value["set"].to_string();
    let clear = "section/length/inside/storey-6-7-8-9/clear";
    let hide = json!({"drawing": 1, "things": [clear]});
    run(&mut s, "drawing.hide", hide);
    let flatter = json!({"roof": 1, "pitch": std::f64::consts::FRAC_PI_6});
    run(&mut s, "roof.edit", flatter);
    assert_eq!(
        found(&mut s, 1, "storey-6-7-8-9/clear"),
        [(clear.to_owned(), true, false)]
    );
    // The floor over the lower storey goes by its number.
    assert_eq!(found(&mut s, 1, "/floor-1").len(), 1);

    // The title changed, not the parts. Both checks must call for a new print.
    // A copy with a name also has it in its title block.
    print(&mut s, "drawing.print", "svg", json!({"set": set}));
    let name = json!({"drawing": 1, "name": "Schnitt lang"});
    run(&mut s, "drawing.edit", name);
    let list = run(&mut s, "drawing.list", json!({}));
    assert_eq!(says(&list, "Schriftfeld seit dem Druck"), 1);
    let check = run(&mut s, "sheet.check", json!({}));
    assert_eq!(says(&check, "Schnitt lang"), 1, "{:?}", check.notes);
    assert!(s.exports().last().unwrap().stale);
    let copy = run(
        &mut s,
        "drawing.copy",
        json!({"drawing": 2, "name": "Kopie"}),
    );
    let copy = json!({"drawing": copy.value["drawing"]});
    let copy = print(&mut s, "drawing.print", "svg", copy);
    assert!(copy[0].1.contains(">Kopie<"));
}

/// The house grows by a storey and loses it again, turns under the compass and stands lower in the ground.
#[test]
fn a_set_follows_the_house_and_keeps_what_was_done_by_hand() {
    let mut s = lower_house();
    roof(&mut s, [-190, -190], [8190, 5190], 4000);
    let made = run(&mut s, "drawing.permit", json!({"sheets": "single"}));
    let plans = made.value["drawings"].as_array().unwrap().iter();
    let plans: Vec<u64> = plans.map(|own| own.as_u64().unwrap()).collect();
    assert_eq!(numbers(&mut s), counted(7), "{:?}", names(&mut s));
    let (front, ground) = (plans[0], plans[6]);
    let ridge = "side/height/ridge-1";
    let before = at(&mut s, front, ridge);
    let by = json!({"drawing": front, "things": [ridge], "up": 6});
    run(&mut s, "drawing.move", by);
    let moved = at(&mut s, front, ridge);
    assert!((moved[1] - before[1] - 6.0).abs() < 0.01);

    // A storey more is told once and comes in when somebody asks for it. The others change by their number alone.
    upper_walls(&mut s);
    let list = run(&mut s, "drawing.list", json!({}));
    assert_eq!(says(&list, "Das Geschoss OG hat"), 1, "{:?}", list.notes);
    assert_eq!(numbers(&mut s), counted(7));
    let old = print(&mut s, "drawing.print", "svg", json!({"set": "Bauantrag"}));
    let added = run(&mut s, "drawing.permit", json!({"set": "Bauantrag"}));
    assert_eq!(added.value["drawings"].as_array().unwrap().len(), 1);
    assert_eq!(numbers(&mut s), counted(8));
    assert_eq!(names(&mut s)[7], "Grundriss OG");
    let mut new = print(&mut s, "drawing.print", "svg", json!({"set": "Bauantrag"}));
    for own in &mut new {
        own.1 = own
            .1
            .replace(" / 8 ", " / 7 ")
            .replace(" von 8<", " von 7<");
    }
    let last = new.pop().unwrap();
    assert!(last.1.contains(">8 von 7<"));
    let bare = |all: Vec<(String, String)>| -> Vec<(String, String)> {
        all.into_iter().map(|own| (String::new(), own.1)).collect()
    };
    assert_same("with one sheet more", &bare(old), &bare(new));
    let again = run(&mut s, "drawing.permit", json!({"set": "Bauantrag"}));
    assert_eq!(says(&again, "hat alle Pläne"), 1, "{:?}", again.notes);

    // Without the storey its sheet sleeps, and undo brings it back with what was hidden on it.
    let upper = added.value["drawings"][0].as_u64().unwrap();
    let hide = json!({"drawing": upper, "things": ["ground/length/left-whole"]});
    run(&mut s, "drawing.hide", hide);
    for wall in [6, 7, 8, 9] {
        run(&mut s, "wall.delete", json!({"wall": wall}));
    }
    let mut short = counted(7);
    short.push(None);
    assert_eq!(numbers(&mut s), short);
    let printed = print(&mut s, "drawing.print", "svg", json!({"set": "Bauantrag"}));
    assert_eq!(printed.len(), 7);
    run(&mut s, "edit.undo", json!({}));
    for _ in 0..4 {
        run(&mut s, "edit.undo", json!({}));
    }
    assert_eq!(numbers(&mut s), counted(8));
    let things = run(
        &mut s,
        "drawing.things",
        json!({"drawing": upper, "find": "left-whole"}),
    );
    assert_eq!(things.value["things"][0]["hidden"], true, "{things:?}");

    // The names go by the compass, the changes do not.
    run(&mut s, "project.data", json!({"north": "90"}));
    let named = names(&mut s);
    assert!(
        named[..4].iter().all(|own| !own.contains("vorn")),
        "{named:?}"
    );
    assert_eq!(at(&mut s, front, ridge), moved);

    // 300 lower is 3 mm on the paper at 1:100, and nothing else moves. From 1000 on no mark has to make room for another.
    let level = |s: &mut Session, key: &str| -> Vec<f64> {
        let views = ["side", "side", "side", "side", "section", "section"];
        let own = plans.iter().zip(views);
        own.map(|(plan, view)| at(s, *plan, &format!("{view}/height/{key}"))[1])
            .collect()
    };
    let lower = |s: &mut Session, ground: i32| {
        let ask = json!({"set": "Bauantrag", "ground": ground});
        run(s, "drawing.permit", ask);
    };
    lower(&mut s, -1000);
    let floor = "storey-1-2-3-4-5";
    let (zero, old) = (level(&mut s, floor), level(&mut s, "ground"));
    lower(&mut s, -1300);
    assert_eq!(level(&mut s, floor), zero);
    for (old, new) in old.iter().zip(level(&mut s, "ground")) {
        assert!((old - new - 3.0).abs() < 0.01, "{old} {new}");
    }

    // The order of the set is that of the pages.
    let mut order = plans.clone();
    order.push(upper);
    order.reverse();
    run(
        &mut s,
        "drawing.plan_set",
        json!({"set": "Bauantrag", "drawings": order}),
    );
    let mut turned = named.clone();
    turned.reverse();
    assert_eq!((names(&mut s), numbers(&mut s)), (turned, counted(8)));
    let pages = print(&mut s, "drawing.print", "svg", json!({"set": "Bauantrag"}));
    assert!(pages[0].1.contains(">Grundriss OG<") && pages[0].1.contains(">1 von 8<"));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(names(&mut s), named);

    // Saved and opened it is the same.
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let before = print(&mut s, "drawing.print", "dxf", json!({"set": "Bauantrag"}));
    run(&mut s, "file.save", json!({"path": path("a.frato")}));
    let mut other = Session::new(Arc::new(KernelGeometry));
    run(&mut other, "file.open", json!({"path": path("a.frato")}));
    let after = print(
        &mut other,
        "drawing.print",
        "dxf",
        json!({"set": "Bauantrag"}),
    );
    assert_same("opened", &before, &after);

    // Sections that a set gets later are marked on its ground plans.
    let ask = json!({"name": "Grundrisse", "views": ["ground_plans"], "sheets": "single"});
    let grounds = run(&mut other, "drawing.permit", ask).value;
    let plan = grounds["drawings"][0].as_u64().unwrap();
    assert_eq!(found(&mut other, plan, "trace/"), []);
    let more = json!({"set": "grundrisse", "views": ["sections"]});
    let added = run(&mut other, "drawing.permit", more);
    assert_eq!(added.value["drawings"].as_array().unwrap().len(), 2);
    assert_eq!(says(&added, "wo die Schnitte verlaufen"), 1);
    assert!(!found(&mut other, plan, "trace/").is_empty());

    // What is thrown away on purpose is not missing, and comes back when its kind is asked for.
    run(&mut s, "drawing.delete", json!({"drawing": ground}));
    let list = run(&mut s, "drawing.list", json!({}));
    assert_eq!(says(&list, "ergänzt"), 0, "{:?}", list.notes);
    let views = json!({"set": "Bauantrag", "views": ["ground_plans"]});
    let back = run(&mut s, "drawing.permit", views);
    assert_eq!(back.value["drawings"].as_array().unwrap().len(), 1);
    // Behind the sections and before the storey above.
    assert_eq!(names(&mut s)[6..], ["Grundriss EG", "Grundriss OG"]);
}

/// Not all sheets again after every step, and what was done by hand is not lost without a word.
#[test]
fn a_set_says_what_became_of_it() {
    let mut s = lower_house();
    let ask = json!({"sheets": "single", "views": ["elevations"]});
    let made = run(&mut s, "drawing.permit", ask);
    assert_eq!(says(&made, "Plansatz „Bauantrag“ mit 4"), 1);
    let named = names(&mut s);
    for (order, wanted) in [
        ([4, 1, 2, 3], vec![(3, 1)]),
        ([1, 2, 3, 4], vec![(3, 4)]),
        // Nobody can tell which of the two it was.
        ([1, 3, 2, 4], vec![(2, 2), (1, 3)]),
    ] {
        let ask = json!({"set": "Bauantrag", "drawings": order});
        let said = run(&mut s, "drawing.plan_set", ask).notes;
        let wanted = wanted.iter().map(|(plan, place)| {
            let name: &String = &named[*plan];
            format!("„{name}“ ist jetzt Blatt {place} von 4")
        });
        let wanted = wanted.collect::<Vec<_>>().join(", ") + ".";
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].de, wanted);
    }
    let text = json!({"drawing": 1, "at": [40, 60, 0], "text": "Lärche", "on": "sheet"});
    run(&mut s, "drawing.text", text);
    let ask = json!({"set": "Bauantrag", "delete": true, "plans": true});
    let gone = run(&mut s, "drawing.plan_set", ask);
    assert_eq!(says(&gone, "1 davon hatte Änderungen von Hand"), 1);
    let undone = run(&mut s, "edit.undo", json!({}));
    assert_eq!(says(&undone, "Plansatz mit Plänen löschen"), 1);
}

/// Adds a view to plan 1; its key and the sheet with it.
fn with_view(s: &mut Session, ask: Value) -> (String, Arc<DrawnSheet>) {
    let key = run(s, "drawing.view_add", ask).value["view"].clone();
    (key.as_str().unwrap().to_owned(), sheet_of(s))
}

fn sheet_of(s: &mut Session) -> Arc<DrawnSheet> {
    sheet_number(s, 1)
}

fn sheet_number(s: &mut Session, id: u64) -> Arc<DrawnSheet> {
    loop {
        let state = s.drawing_sheet(id).unwrap();
        if !state.is_working {
            return state.sheet.unwrap();
        }
        s.wait_idle();
    }
}

/// B runs through the middle at 4040. Its replacement C cuts at 3000, looking from the left.
#[test]
fn ground_plans_mark_the_sections_still_on_the_sheets() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    for (z, storey) in [(0, "EG"), (2762, "OG")] {
        around(&mut s, [0, 0], [8080, 6080], z, &json!({"storey": storey}));
    }
    let ask = json!({"sheets":"single", "paper":"a2", "views":["sections","ground_plans"]});
    let made = run(&mut s, "drawing.permit", ask).value;
    let [cross, lower, upper] = [1usize, 2, 3].map(|i| made["drawings"][i].as_u64().unwrap());
    let set = json!({"set": made["set"].to_string()});
    print(&mut s, "drawing.print", "svg", set.clone());
    let check = |s: &mut Session, b: bool, c: bool, degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        for id in [lower, upper] {
            let sheet = sheet_number(s, id);
            let count = |letter: &str| sheet.texts.iter().filter(|t| t.text.text == letter).count();
            assert_eq!(count("A"), 2);
            assert_eq!(count("B"), if b { 2 } else { 0 });
            assert_eq!(count("C"), if c { 2 } else { 0 });
            // B looks left at 8080/2. C looks right at 3000. Both feet lie on the cut.
            for (shown, key, at, sign) in
                [(b, "/trace/b", 4040.0, -1.0), (c, "/trace/c", 3000.0, 1.0)]
            {
                if !shown {
                    continue;
                }
                let view = &sheet.views[0];
                let x = view.to_paper([at * cos, at * sin, 0.0])[0];
                let mark = sheet.things.iter().position(|t| t.key.ends_with(key));
                let mark = Some(u32::try_from(mark.unwrap()).unwrap());
                let lines = sheet.lines.iter().filter(|line| line.thing == mark);
                let arrows =
                    lines.filter(|line| (line.points[1][1] - line.points[0][1]).abs() < 0.01);
                let feet: Vec<f64> = arrows
                    .map(|line| {
                        assert!(sign * (line.points[1][0] - line.points[0][0]) > 0.0);
                        line.points[0][0]
                    })
                    .collect();
                assert_eq!(feet.len(), 2, "{feet:?}");
                assert!(feet.iter().all(|at| (at - x).abs() < 0.01), "{feet:?} {x}");
            }
        }
    };
    let add = json!({"drawing":cross, "view":"section", "at":[3000,0,1300], "toward":[-1,0,0], "name":"Neu"});
    let delete = json!({"drawing":cross, "view":"section"});
    check(&mut s, true, false, 0.0);
    // A second scale of B still gives one arrow pair at the middle of 8080.
    let copy = run(&mut s, "drawing.copy", json!({"drawing":cross})).value["drawing"].clone();
    run(&mut s, "drawing.edit", json!({"drawing":copy, "scale":50}));
    run(
        &mut s,
        "drawing.plan_set",
        json!({"set":set["set"], "add":[copy]}),
    );
    check(&mut s, true, false, 0.0);
    for _ in 0..3 {
        run(&mut s, "edit.undo", json!({}));
    }

    // Both ground plans still ask for marks when put in a set of their own.
    let grounds = [lower, upper];
    run(
        &mut s,
        "drawing.plan_set",
        json!({"set":set["set"], "take":grounds}),
    );
    run(
        &mut s,
        "drawing.plan_set",
        json!({"name":"Grundrisse", "drawings":grounds}),
    );
    for id in grounds {
        assert!(
            !sheet_number(&mut s, id)
                .things
                .iter()
                .any(|thing| thing.key.contains("/trace/"))
        );
    }
    let list = run(&mut s, "drawing.list", json!({}));
    assert_eq!(says(&list, "keine Schnittzeichen"), 1);
    for _ in 0..2 {
        run(&mut s, "edit.undo", json!({}));
    }

    // A and B are taken. Whichever comes first gets C; the other gets D.
    let detail = json!({"drawing":lower, "view":"detail", "of":"ground", "scale":25,
        "from":[-1190,-1190,0], "to":[1060,1060,0]});
    for (first, second, ring, cut) in [(&detail, &add, "C", "D"), (&add, &detail, "D", "C")] {
        for args in [first, second] {
            run(&mut s, "drawing.view_add", args.clone());
        }
        let sheet = sheet_number(&mut s, lower);
        let count = |letter: &str| sheet.texts.iter().filter(|t| t.text.text == letter).count();
        assert_eq!([count(ring), count(cut)], [1, 2]);
        for _ in 0..2 {
            run(&mut s, "edit.undo", json!({}));
        }
    }

    let added = run(&mut s, "drawing.view_add", add);
    for (key, b, c) in [
        (json!("section"), false, true),
        (added.value["view"].clone(), true, false),
    ] {
        let hide = json!({"drawing":cross,"things":[key]});
        run(&mut s, "drawing.hide", hide);
        check(&mut s, b, c, 0.0);
        run(&mut s, "edit.undo", json!({}));
    }
    let list = run(&mut s, "drawing.list", json!({})).value;
    for id in [lower, upper] {
        let mut plans = list["drawings"].as_array().unwrap().iter();
        let plan = plans.find(|plan| plan["drawing"] == id).unwrap();
        assert_eq!(plan["up_to_date"], false);
    }
    for (command, args, b) in [
        ("drawing.view_delete", delete, false),
        ("edit.undo", json!({}), true),
        ("edit.redo", json!({}), false),
    ] {
        run(&mut s, command, args);
        check(&mut s, b, true, 0.0);
    }
    let ids: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let turn =
        json!({"elements":ids, "axis":[0,0,1], "angle":23_f64.to_radians(), "centre":[0,0,0]});
    run(&mut s, "modify.rotate", turn);
    let dir = tempfile::tempdir().unwrap();
    let path = json!({"path":dir.path().join("marks.frato")});
    run(&mut s, "file.save", path.clone());
    let mut other = Session::new(Arc::new(KernelGeometry));
    run(&mut other, "file.open", path);
    check(&mut other, false, true, 23.0);
    let pages = print(&mut other, "drawing.print", "svg", set);
    assert_eq!(pages.len(), 4);
    for (_, svg) in &pages[2..] {
        assert_eq!(svg.matches(">C<").count(), 2);
        assert!(!svg.contains(">B<"));
    }

    run(&mut s, "edit.undo", json!({}));
    let along = made["drawings"][0].as_u64().unwrap();
    // Two beams across x = 2000. One is enough for D, but neither a hidden nor a lost one counts.
    let [one, two] =
        [800.0, 1200.0].map(|z| beam(&mut s, [1000.0, 900.0, z], [4000.0, 900.0, z], 80.0, 80.0));
    let cut = json!({"drawing":along, "view":"section", "elements":[one,two],
        "at":[2000,900,800], "toward":[-1,0,0]});
    let key = run(&mut s, "drawing.view_add", cut).value["view"].clone();
    let title = |s: &mut Session, id, suffix: &str| {
        let sheet = sheet_number(s, id);
        assert!(
            sheet.views.iter().any(|view| view.name.ends_with(suffix)),
            "{suffix}"
        );
    };
    let marks = |s: &mut Session, c, d| {
        for id in [lower, upper] {
            let sheet = sheet_number(s, id);
            let count = |letter: &str| sheet.texts.iter().filter(|t| t.text.text == letter).count();
            assert_eq!([count("A"), count("C"), count("D")], [2, c, d]);
        }
    };
    title(&mut s, cross, "C–C");
    title(&mut s, along, "D–D");
    marks(&mut s, 2, 2);

    // An old file gave both sheets C. Neither title may change to repair the ground plans.
    let file = dir.path().join("two.frato");
    run(&mut s, "file.save", json!({"path":file}));
    let mut package = newest().load::<Value>(&file).unwrap().package;
    let views = package.document["drawings"]["plans"][0]["views"]
        .as_array_mut()
        .unwrap();
    let view = views.iter_mut().find(|view| view["letter"] == "D").unwrap();
    view["letter"] = json!("C");
    let old = dir.path().join("old.frato");
    newest().save(&old, &package).unwrap();
    run(&mut other, "file.open", json!({"path":old, "discard":true}));
    let list = run(&mut other, "drawing.list", json!({}));
    assert!(
        list.notes
            .iter()
            .any(|note| note.is_warning && note.en.contains("(C)"))
    );
    for id in [along, cross] {
        title(&mut other, id, "C–C");
    }
    marks(&mut other, 0, 0);

    let hide = json!({"drawing":along, "view":key, "parts":"hide", "elements":[two]});
    run(&mut s, "drawing.view_edit", hide);
    marks(&mut s, 2, 2);
    run(&mut s, "edit.delete", json!({"elements":[one]}));
    marks(&mut s, 2, 0);
    let hidden = json!({"path":dir.path().join("hidden.frato")});
    run(&mut s, "file.save", hidden.clone());
    run(&mut other, "file.open", hidden);
    marks(&mut other, 2, 0);
    run(&mut s, "edit.undo", json!({}));
    marks(&mut s, 2, 2);
}

#[test]
fn a_detail_of_a_permit_ground_plan_ends_at_its_edge() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let more = json!({"storey": "EG", "height": 2500});
    around(&mut s, [0, 0], [8000, 5000], 0, &more);
    run(
        &mut s,
        "drawing.permit",
        json!({"sheets": "single", "views": ["ground_plans"]}),
    );
    // The walls are one outer ring and one inner ring, a hole, 190 apart, with their outer corner at -190, -190.
    // Up to 1:20 the walls would show their timbers. At 1:25 a square of 2250 is 90 on the paper. It begins 1000 outside of
    // that corner: 1250 x 1250 of the house are in it, without 1060 x 1060 of the room.
    let corner: f64 = 1250.0 * 1250.0 - 1060.0 * 1060.0;
    // The circle of 1125 stands with its middle in the middle of the wall: a strip of 190 with round ends.
    let (radius, half) = (1125.0_f64, 95.0_f64);
    let strip = 2.0
        * (half * (radius * radius - half * half).sqrt()
            + radius * radius * (half / radius).asin());
    for (from, round, area) in [
        ([-1190.0, -1190.0, 0.0], false, corner),
        ([2000.0, -1220.0, 0.0], true, strip),
    ] {
        let to = [from[0] + 2250.0, from[1] + 2250.0, 0.0];
        let ask = json!({"view": "detail", "of": "ground", "scale": 25, "round": round, "from": from, "to": to});
        let (key, sheet) = with_view(&mut s, ask);
        let view = sheet.views.iter().find(|own| own.key == key).unwrap();
        let size = [0, 1].map(|axis| view.high[axis] - view.low[axis]);
        assert!(size.iter().all(|own| (own - 90.0).abs() < 0.01), "{size:?}");

        // All lines of the view but the one around the detail.
        let is_of_view = |thing: Option<u32>| {
            let thing = thing.and_then(|own| sheet.things.get(own as usize));
            let part = thing.and_then(|own| own.key.strip_prefix(&key));
            part.is_some_and(|own| own != "/edge")
        };
        let own: Vec<_> = (sheet.lines.iter())
            .filter(|line| is_of_view(line.thing))
            .collect();
        let middle = [0, 1].map(|axis| f64::midpoint(view.low[axis], view.high[axis]));
        for at in own.iter().flat_map(|line| &line.points) {
            let off = [0, 1].map(|axis| (at[axis] - middle[axis]).abs());
            let is_in = if round {
                off[0].hypot(off[1]) < 45.2
            } else {
                off[0].max(off[1]) < 45.01
            };
            assert!(is_in, "{at:?} is outside of {:?} {:?}", view.low, view.high);
        }
        // Crossed lines, 1.5 from one to the next each way, so all of them together are 2 / 1.5 of the area long. A plan
        // for a permit is written 2.0 high and not 2.2, and its patterns are as much finer.
        let long = |points: &[[f64; 2]]| -> f64 {
            let pairs = points.iter().zip(points.iter().skip(1));
            pairs.map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).sum()
        };
        let hatch = own.iter().filter(|line| line.width < 0.14);
        let hatch: f64 = hatch.map(|line| long(&line.points)).sum();
        let is = hatch * 1.5 * (2.0 / 2.2) / 2.0 * 625.0;
        assert!((is / area - 1.0).abs() < 0.03, "{is} instead of {area}");
        // The edge of the piece is no outline: the corner has 1250 + 1250 + 1060 + 1060, the strip its two sides.
        let outline = own.iter().filter(|line| line.width > 0.45);
        let outline: f64 = outline.map(|line| long(&line.points)).sum();
        let wanted = if round {
            4.0 * (radius * radius - half * half).sqrt()
        } else {
            4620.0
        };
        assert!(
            (outline * 25.0 - wanted).abs() < 20.0,
            "{outline} instead of {wanted}"
        );
    }
}

// The planned walls are 15 board, 160 studs, 15 board, with the inner face at 0: the studs lie from -175 to -15.
#[test]
fn a_large_detail_of_a_permit_ground_plan_shows_timbers_and_layers() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let more = json!({"storey": "EG", "height": 2500});
    around(&mut s, [0, 0], [8000, 5000], 0, &more);
    let ask = json!({"sheets": "single", "views": ["ground_plans"]});
    let set = run(&mut s, "drawing.permit", ask).value["set"].clone();
    let is_stud = |s: &Session, id: u64| {
        let place = s.place(id).unwrap();
        let is_there = place.low[0] > 1500.0 && place.high[0] < 3000.0 && place.high[1] < -10.0;
        is_there && place.high[0] - place.low[0] < 100.0 && place.high[2] - place.low[2] > 2000.0
    };
    let parts: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let stud = *parts.iter().find(|id| is_stud(&s, **id)).unwrap();
    let place = s.place(stud).unwrap();
    let middle = f64::midpoint(place.low[0], place.high[0]);
    // What lies in the middle of the stud and in the inner board beside it.
    let seen = |s: &mut Session, key: &str| {
        let sheet = sheet_of(s);
        let view = sheet.views.iter().find(|own| own.key == key).unwrap();
        let [wood, board] = [-95.0, -7.5].map(|y| view.to_paper([middle, y, 1000.0]));
        let stud_is = s.drawing_part_at(1, wood) == Some(stud);
        (stud_is, s.drawing_part_at(1, board).is_some())
    };
    let mut keys = Vec::new();
    for (more, wanted) in [
        (json!({"scale": 10}), (true, true)),
        (json!({"scale": 10, "layers": "framing"}), (true, false)),
        (json!({"scale": 50, "layers": "all"}), (true, true)),
        (json!({"scale": 50}), (false, false)),
    ] {
        let mut ask = json!({"view": "detail", "of": "ground", "from": [middle - 300.0, -300.0, 0], "to": [middle + 300.0, 100.0, 0]});
        ask.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let (key, _) = with_view(&mut s, ask);
        assert_eq!(seen(&mut s, &key), wanted, "{more}");
        keys.push((key, wanted));
    }
    // 1000 x 1000 is 50 x 50 at 1:20, until this A4 is full. Then it comes smaller, as planned.
    let from = [middle - 500.0, -500.0, 0.0];
    let ask =
        json!({"view": "detail", "of": "ground", "from": from, "to": [middle + 500.0, 500.0, 0.0]});
    loop {
        assert!(keys.len() < 16, "the paper is never full");
        let (key, sheet) = with_view(&mut s, ask.clone());
        let own = sheet.views.iter().find(|own| own.key == key).unwrap();
        let is_large = own.scale < 21.0;
        assert!(is_large || own.scale < 100.0, "{own:?}");
        assert_eq!(seen(&mut s, &key), (is_large, is_large));
        keys.push((key, (is_large, is_large)));
        if !is_large {
            break;
        }
    }
    // It stays so when something else is asked for of all plans of the set.
    run(
        &mut s,
        "drawing.permit",
        json!({"set": set.to_string(), "text": 2.5}),
    );
    for (key, wanted) in &keys {
        assert_eq!(seen(&mut s, key), *wanted);
    }
    // Built walls for the whole set and planned ones again: the same sheet as before.
    let walls = |s: &mut Session, how: &str| {
        run(
            s,
            "drawing.permit",
            json!({"set": set.to_string(), "walls": how}),
        );
    };
    let before = sheet_of(&mut s);
    walls(&mut s, "built");
    assert!(keys.iter().all(|(key, _)| seen(&mut s, key).0));
    walls(&mut s, "closed");
    let after = sheet_of(&mut s);
    assert_eq!(after.lines.len(), before.lines.len());
    for (a, b) in after.lines.iter().zip(&before.lines) {
        let mut points = a.points.iter().zip(&b.points);
        let is_there = points.all(|(a, b)| (0..2).all(|axis| (a[axis] - b[axis]).abs() < 1e-6));
        assert!(is_there && a.points.len() == b.points.len(), "{a:?} {b:?}");
    }
    // One that came while the walls were built goes with the set, unless it is large or somebody chose its layers.
    walls(&mut s, "built");
    let mut keys = Vec::new();
    for (more, wanted) in [
        (json!({"scale": 50}), (false, false)),
        (json!({"scale": 20}), (true, true)),
        (json!({"scale": 50, "layers": "framing"}), (true, false)),
        (json!({"scale": 50, "layers": "all"}), (true, true)),
    ] {
        let mut ask = ask.clone();
        ask.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        keys.push((with_view(&mut s, ask).0, wanted));
    }
    walls(&mut s, "closed");
    for (key, wanted) in keys {
        assert_eq!(seen(&mut s, &key), wanted);
    }
}
