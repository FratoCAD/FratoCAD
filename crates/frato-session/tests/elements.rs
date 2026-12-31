//! Walls and floors that are taken apart into elements, through the public interface.

#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::*;
use frato_command::{AssemblyView, CommandError, CommandHost};
use frato_session::Session;
use serde_json::{Value, json};

/// The elements of a wall as `[from, to]`, in their order.
fn elements(session: &Session, wall: u64) -> Vec<[f64; 2]> {
    ends(&element_views(session, wall))
}

fn ends(views: &[Value]) -> Vec<[f64; 2]> {
    let ends = |own: &Value| [own["from"].as_f64().unwrap(), own["to"].as_f64().unwrap()];
    views.iter().map(ends).collect()
}

fn floor_views(session: &Session, floor: u64) -> Vec<Value> {
    let all = session.constructions();
    let mut floors = all.iter().filter(|c| c.kind == "floor");
    let own = floors.find(|c| c.params["number"] == floor).unwrap();
    own.params["apart"].as_array().cloned().unwrap_or_default()
}

/// The same of a floor, across its joists.
fn floor_elements(session: &Session, floor: u64) -> Vec<[f64; 2]> {
    ends(&floor_views(session, floor))
}

fn element_views(session: &Session, wall: u64) -> Vec<Value> {
    let all = session.constructions();
    let walls = all.iter().filter(|c| c.kind == "walls");
    let mut walls = walls.flat_map(|c| c.params["walls"].as_array().unwrap());
    let own = walls.find(|own| own["id"] == wall).unwrap();
    own["apart"].as_array().cloned().unwrap_or_default()
}

fn assembly(session: &Session, name: &str) -> AssemblyView {
    let mut all = session.assemblies().into_iter();
    let found = all.find(|assembly| assembly.name == name);
    found.unwrap_or_else(|| panic!("no assembly {name}: {:?}", names(session)))
}

fn names(session: &Session) -> Vec<String> {
    let all = session.assemblies().into_iter();
    all.map(|assembly| assembly.name).collect()
}

/// Each assembly has the parts of its element, and nothing beside it.
fn assert_in_line(session: &Session, wall: u64, names: &[&str]) {
    assert_are_assemblies(session, &element_views(session, wall), names);
}

/// The same of any elements of something that begins at zero and runs along X.
fn assert_are_assemblies(session: &Session, views: &[Value], names: &[&str]) {
    assert_eq!(views.len(), names.len());
    for (view, name) in views.iter().zip(names) {
        let own: BTreeSet<u64> = assembly(session, name).elements.into_iter().collect();
        let parts: Vec<u64> = serde_json::from_value(view["elements"].clone()).unwrap();
        assert!(!own.is_empty());
        assert_eq!(own, parts.into_iter().collect(), "{name}");
        let (from, to) = (view["from"].as_f64().unwrap(), view["to"].as_f64().unwrap());
        for id in own {
            let place = session.place(id).unwrap();
            let is_inside = place.low[0] > from - 1.0 && place.high[0] < to + 1.0;
            assert!(is_inside, "{name}: part {id}");
        }
    }
}

// A wall of 14 000 with a group. Its elements may be 12 000 long and weigh 2000 kg. Two of them are joined
// nearest to 7000, on the stud at 6875 (11 x 625). A window from 6500 to 7700 with a jack and a king of 60
// on each side takes 6380 to 7820; the nearest free lines are 6250 (750 away) and 8125 (1125).
#[test]
fn elements_are_assemblies_that_follow_their_wall() {
    let (mut session, _) = Fake::session();
    run(
        &mut session,
        "detail.choose",
        json!({"name": "Holzrahmen 160"}),
    );
    let line = json!({"start": [0, 0, 0], "end": [14_000, 0, 0]});
    let done = run(&mut session, "wall.create", line);
    assert!(
        done.notes
            .iter()
            .any(|note| note.de == "Wand 1 steht in 2 Elementen.")
    );
    assert_eq!(elements(&session, 1), [[0.0, 6875.0], [6875.0, 14_000.0]]);
    assert_in_line(&session, 1, &["Wand 1 / 1", "Wand 1 / 2"]);
    let ids = |session: &Session| [1, 2].map(|n| assembly(session, &format!("Wand 1 / {n}")).id);
    let before = ids(&session);

    let window = json!({"wall": 1, "position": 6500, "width": 1200});
    run(&mut session, "wall.opening", window);
    assert_eq!(elements(&session, 1), [[0.0, 6250.0], [6250.0, 14_000.0]]);
    assert_eq!(ids(&session), before);
    assert_in_line(&session, 1, &["Wand 1 / 1", "Wand 1 / 2"]);

    // A name of the user stays, the other one follows that of the wall.
    let own = json!({"assembly": before[1], "name": "Nordwest"});
    run(&mut session, "assembly.edit", own);
    run(&mut session, "wall.edit", json!({"wall": 1, "name": "Süd"}));
    assert_in_line(&session, 1, &["Süd / 1", "Nordwest"]);

    // What was taken apart by hand does not come back with the next change.
    run(
        &mut session,
        "assembly.dissolve",
        json!({"assembly": before[0]}),
    );
    run(
        &mut session,
        "wall.edit",
        json!({"wall": 1, "height": 2600}),
    );
    assert_eq!(names(&session), ["Nordwest"]);

    // A copy has elements of its own.
    let all = json!({"mode": "all"});
    run(&mut session, "edit.select", all);
    run(&mut session, "modify.copy", json!({"by": [0, 5000, 0]}));
    assert_eq!(elements(&session, 2), elements(&session, 1));

    run(
        &mut session,
        "wall.divide",
        json!({"wall": 1, "remove": true}),
    );
    assert!(elements(&session, 1).is_empty());
    assert_eq!(names(&session), ["Nordwest"]);
    assert_eq!(elements(&session, 2).len(), 2);
}

// A wall of 6000 without a group, by hand: a click at 2900 means the stud at 3125; the one at 2600 is
// kept as it was given. The window from 1000 to 2200 takes 880 to 2320 and a joint 60 on each side.
#[test]
fn joints_are_put_moved_and_taken_away_by_hand() {
    let (mut session, _) = Fake::session();
    let line = json!({"start": [0, 0, 0], "end": [6000, 0, 0]});
    run(&mut session, "wall.create", line);
    let window = json!({"wall": 1, "position": 1000, "width": 1200});
    run(&mut session, "wall.opening", window);
    let done = run(&mut session, "wall.divide", json!({"wall": 1}));
    assert_eq!(done.notes.len(), 1, "{:?}", done.notes);
    assert!(elements(&session, 1).is_empty());

    let done = run(&mut session, "wall.joint", json!({"at": [2900, 0, 0]}));
    assert_eq!(done.value["joint"], 1);
    assert_eq!(elements(&session, 1), [[0.0, 3125.0], [3125.0, 6000.0]]);
    let moved = json!({"wall": 1, "joint": 1, "position": 2600});
    run(&mut session, "wall.joint", moved);
    assert_eq!(elements(&session, 1), [[0.0, 2600.0], [2600.0, 6000.0]]);

    let refused = [
        (
            "wall.joint",
            json!({"wall": 1, "position": 2300}),
            "position",
        ),
        (
            "wall.joint",
            json!({"wall": 1, "position": 2700}),
            "position",
        ),
        (
            "wall.joint",
            json!({"wall": 1, "joint": 4, "position": 4000}),
            "joint",
        ),
        (
            "wall.joint",
            json!({"at": [5000, 0, 0], "remove": true}),
            "at",
        ),
        ("wall.divide", json!({"wall": 1, "longest": 400}), "longest"),
        (
            "wall.divide",
            json!({"wall": 1, "heaviest": -1}),
            "heaviest",
        ),
        (
            "wall.divide",
            json!({"wall": 1, "detail": "Versetzt"}),
            "detail",
        ),
    ];
    for (id, params, key) in refused {
        match session.execute(id, &params) {
            Err(CommandError::BadParameter { name, .. }) => assert_eq!(name, key, "{params}"),
            other => panic!("{params}: {other:?}"),
        }
    }

    // The start goes 1000 further out: the joint stays where it is in the house.
    let start = json!({"wall": 1, "start": [-1000, 0, 0]});
    run(&mut session, "wall.edit", start);
    assert_eq!(elements(&session, 1), [[0.0, 3600.0], [3600.0, 7000.0]]);
    // A window over the joint pushes it to the next stud, and that is said once.
    let window = json!({"wall": 1, "position": 3500, "width": 800});
    let done = run(&mut session, "wall.opening", window);
    assert!(
        done.notes.iter().any(|note| note.de.contains("Stoß 1")),
        "{:?}",
        done.notes
    );
    let done = run(
        &mut session,
        "wall.edit",
        json!({"wall": 1, "height": 2600}),
    );
    assert!(done.notes.is_empty(), "{:?}", done.notes);
    run(
        &mut session,
        "wall.joint",
        json!({"wall": 1, "joint": 1, "remove": true}),
    );
    assert!(elements(&session, 1).is_empty());
    assert!(session.assemblies().is_empty());
}

// What the user has put together stays together: a wall that is one of his assemblies gets elements but
// no assemblies for them, and its new parts go into his.
#[test]
fn an_assembly_of_the_user_keeps_its_wall() {
    let (mut session, _) = Fake::session();
    let line = json!({"start": [0, 0, 0], "end": [6000, 0, 0]});
    run(&mut session, "wall.create", line);
    let ids: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    run(
        &mut session,
        "assembly.create",
        json!({"elements": ids, "name": "Meine"}),
    );
    run(
        &mut session,
        "wall.divide",
        json!({"wall": 1, "longest": 4000}),
    );
    assert_eq!(elements(&session, 1).len(), 2);
    assert_eq!(names(&session), ["Meine"]);
    assert_eq!(
        assembly(&session, "Meine").elements.len(),
        session.elements().len()
    );
}

// Lists and sheets have one wall after the other.
#[test]
fn the_elements_of_a_wall_stand_together() {
    let (mut session, _) = Fake::session();
    for [from, to] in [[[0, 0, 0], [6000, 0, 0]], [[6000, 0, 0], [6000, 6000, 0]]] {
        run(
            &mut session,
            "wall.create",
            json!({"start": from, "end": to}),
        );
    }
    run(&mut session, "wall.divide", json!({"longest": 4000}));
    let expected = ["Wand 1 / 1", "Wand 1 / 2", "Wand 2 / 1", "Wand 2 / 2"];
    assert_eq!(names(&session), expected);
}

fn rectangle(x: [f64; 2], y: f64) -> Value {
    let [from, to] = x;
    json!([[from, 0, 0], [to, 0, 0], [to, y, 0], [from, y, 0]])
}

// 8000 x 5000 with joists at 625, elements of up to 2550. Four of them: nearest to 2000, 4000 and 6000 lie 1875,
// 3750 and 6250. With a joint at 5000 the pieces are 5000 and 3000, two elements each: 2500, and near 6500 lies
// 6250. With one at 5300 they are 5300 and 2700: near 1767, 3533 and 6650 lie 1875, 3750 and 6875.
#[test]
fn a_floor_is_taken_apart_as_a_wall_is() {
    let (mut session, _) = Fake::session();
    let outline = json!({"outline": rectangle([0.0, 8000.0], 5000.0), "height": 2500});
    run(&mut session, "floor.create", outline);
    let done = run(&mut session, "floor.divide", json!({}));
    let said: Vec<&str> = done.notes.iter().map(|note| note.de.as_str()).collect();
    assert_eq!(said, ["Decke 1 ist in 4 Elemente geteilt."]);
    // Four joists and the sheet: 5 × (4 × .08 × .24 × 420 + 1.875 × .022 × 600) = 285.03 kg.
    assert_eq!(done.value["elements"][0]["weight"], 286.0);
    let own = [
        [0.0, 1875.0],
        [1875.0, 3750.0],
        [3750.0, 6250.0],
        [6250.0, 8000.0],
    ];
    assert_eq!(floor_elements(&session, 1), own);
    let names_of = ["Decke 1 / 1", "Decke 1 / 2", "Decke 1 / 3", "Decke 1 / 4"];
    assert_are_assemblies(&session, &floor_views(&session, 1), &names_of);

    let done = run(
        &mut session,
        "floor.joint",
        json!({"at": [5100, 1000, 2700]}),
    );
    assert_eq!(done.value["joint"], 1);
    let own = [
        [0.0, 2500.0],
        [2500.0, 5000.0],
        [5000.0, 6250.0],
        [6250.0, 8000.0],
    ];
    assert_eq!(floor_elements(&session, 1), own);
    let moved = json!({"floor": 1, "joint": 1, "position": 5300});
    run(&mut session, "floor.joint", moved);
    let own = [
        [0.0, 1875.0],
        [1875.0, 3750.0],
        [3750.0, 5300.0],
        [5300.0, 6875.0],
        [6875.0, 8000.0],
    ];
    assert_eq!(floor_elements(&session, 1), own);

    // The joint goes along with the floor, stays in the house when only the edge moves, and comes back.
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.move", json!({"by": [1000, 0, 0]}));
    assert_eq!(floor_elements(&session, 1), own);
    let wider = json!({"floor": 1, "outline": rectangle([0.0, 9000.0], 5000.0)});
    run(&mut session, "floor.edit", wider);
    let ends = floor_elements(&session, 1).into_iter().map(|own| own[0]);
    assert!(ends.into_iter().any(|from| from == 6300.0));
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(floor_elements(&session, 1), own);

    // Stairs over the joint push it to the nearest free joist, and that is said once.
    let stairs = json!({"at": [6300, 2500, 2700]});
    let done = run(&mut session, "floor.opening", stairs);
    let is_said = |note: &frato_command::Message| note.de.contains("Stoß 1");
    assert!(done.notes.iter().any(is_said), "{:?}", done.notes);
    let done = run(&mut session, "floor.edit", json!({"height": 2600}));
    assert!(done.notes.is_empty(), "{:?}", done.notes);
    assert!(
        floor_elements(&session, 1)
            .iter()
            .any(|own| own[0] == 4375.0)
    );

    // A copy and a file have the same elements.
    let apart = floor_elements(&session, 1);
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.copy", json!({"by": [0, 9000, 0]}));
    assert_eq!(floor_elements(&session, 2), apart);
    let dir = tempfile::tempdir().unwrap();
    let path = json!({"path": dir.path().join("elements.frato")});
    run(&mut session, "file.save", path.clone());
    let before = (session.assemblies(), floor_views(&session, 2));
    run(&mut session, "file.new", json!({"discard": true}));
    run(&mut session, "file.open", path);
    assert_eq!((session.assemblies(), floor_views(&session, 2)), before);

    let gone = json!({"floor": 1, "joint": 1, "remove": true});
    run(&mut session, "floor.joint", gone);
    assert!(
        floor_views(&session, 1)
            .iter()
            .all(|own| own["joint"].is_null())
    );
    run(&mut session, "floor.divide", json!({"remove": true}));
    assert!(floor_elements(&session, 1).is_empty());
    assert!(session.assemblies().is_empty());
}

// The word for walls means the floor if its parts are chosen. This one is 16 000 long and an element 12 000, so it
// also ends over the middle of the studs of the wall, which stays in one piece: they are 160 behind a sheet of 15.
#[test]
fn a_long_floor_ends_over_a_wall_and_says_which() {
    let (mut session, _) = Fake::session();
    let line = json!({"start": [0, 8095, 0], "end": [4000, 8095, 0], "height": 2500});
    run(&mut session, "wall.create", line);
    let outline = json!({"outline": rectangle([0.0, 4000.0], 16_000.0), "height": 2500,
        "along": [0, 1, 0]});
    let made = run(&mut session, "floor.create", outline);
    let frato_command::ObjectRef::Element(joist) = made.created[0] else {
        panic!("{made:?}");
    };
    let done = run(
        &mut session,
        "wall.divide",
        json!({"elements": [joist], "longest": 12_000}),
    );
    let is_said = |note: &frato_command::Message| note.de.contains("über Wand 1");
    assert!(done.notes.iter().any(is_said), "{:?}", done.notes);
    let views = floor_views(&session, 1);
    let along: Vec<&Value> = views.iter().map(|own| &own["along"]).collect();
    let (front, back) = (json!([0.0, 8000.0]), json!([8000.0, 16_000.0]));
    assert_eq!(along, [&front, &front, &back, &back]);
    assert!(elements(&session, 1).is_empty());

    let refused = [
        (
            "floor.joint",
            json!({"floor": 1, "position": 100}),
            "position",
        ),
        (
            "floor.joint",
            json!({"joint": 4, "position": 2000}),
            "joint",
        ),
        ("floor.joint", json!({"at": [20_000, 0, 0]}), "at"),
        (
            "floor.joint",
            json!({"at": [2000, 0, 0], "remove": true}),
            "at",
        ),
        ("floor.divide", json!({"widest": 500}), "widest"),
        ("floor.divide", json!({"floor": 3}), "floor"),
        (
            "wall.divide",
            json!({"elements": [joist], "studs": 2}),
            "studs",
        ),
    ];
    for (id, params, key) in refused {
        match session.execute(id, &params) {
            Err(CommandError::BadParameter { name, .. }) => assert_eq!(name, key, "{params}"),
            other => panic!("{params}: {other:?}"),
        }
    }
}

/// The elements of a side of a roof as `[from, to]`, in their order from the left as seen from outside.
fn roof_elements(session: &Session, roof: u64, side: u64) -> Vec<[f64; 2]> {
    let mut own = roof_views(session, roof);
    own.retain(|view| view["side"] == side);
    ends(&own)
}

fn roof_views(session: &Session, roof: u64) -> Vec<Value> {
    let all = session.constructions();
    let mut roofs = all.iter().filter(|c| c.kind == "roof");
    let own = roofs.find(|c| c.params["number"] == roof).unwrap();
    own.params["apart"].as_array().cloned().unwrap_or_default()
}

/// Name and place of every part.
fn places(session: &Session) -> Vec<(String, [i64; 6])> {
    let all = session.elements().into_iter().map(|part| {
        let place = session.place(part.id).unwrap();
        let ends = [place.low, place.high].concat();
        let ends: Vec<i64> = ends.iter().map(|at| (at * 10.0).round() as i64).collect();
        (part.name, ends.try_into().unwrap())
    });
    let mut all: Vec<_> = all.collect();
    all.sort();
    all
}

/// Every assembly has the parts of its element, those of side 1 and 3 lie where the element does, and nothing but the
/// timbers that stand before belongs to none.
fn assert_roof_is_apart(session: &Session, roof: u64, title: &str, length: f64) {
    let views = roof_views(session, roof);
    let mut apart: BTreeSet<u64> = BTreeSet::new();
    for (view, number) in views.iter().zip(1..) {
        let name = format!("{title} / {number}");
        assert_eq!(view["name"], name.as_str());
        let parts: BTreeSet<u64> = serde_json::from_value(view["elements"].clone()).unwrap();
        let own: BTreeSet<u64> = assembly(session, &name).elements.into_iter().collect();
        assert_eq!(own, parts, "{name}");
        let (from, to) = (view["from"].as_f64().unwrap(), view["to"].as_f64().unwrap());
        for id in &parts {
            let place = session.place(*id).unwrap();
            let (low, high) = match view["side"].as_u64().unwrap() {
                1 => (place.low[0], place.high[0]),
                _ => (length - place.high[0], length - place.low[0]),
            };
            assert!(low > from - 1.0 && high < to + 1.0, "{name}: part {id}");
        }
        let count = apart.len() + parts.len();
        apart.extend(parts);
        assert_eq!(apart.len(), count, "{name} has parts of another one");
    }
    let rest = session.elements().into_iter();
    let rest = rest.filter(|part| !apart.contains(&part.id) && part.group == title);
    let rest: BTreeSet<String> = rest.map(|part| part.name).collect();
    let before = ["Firstpfette", "Fußpfette"].map(String::from);
    assert_eq!(rest, BTreeSet::from(before));
}

// 10 000 x 8000 under 30 degrees with 400 of verge: rafters stand 765.71 apart from -360 on. Five elements of up to
// 2550 on each side end at the third, sixth, eighth and eleventh of them.
#[test]
fn a_roof_is_taken_apart_on_both_sides_of_the_ridge() {
    let (mut session, _) = Fake::session();
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": 30_f64.to_radians(),
        "overhang": 500, "verge": 400});
    run(&mut session, "roof.create", roof);
    // One layer stands for all: how each kind ends at a joint is in `roof_layers.rs`.
    let layers = json!({"above": "schalung 24", "between": "ohne", "below": "ohne"});
    run(&mut session, "roof.layers", layers);
    let whole = places(&session);
    let done = run(&mut session, "roof.divide", json!({}));
    let said: Vec<&str> = done.notes.iter().map(|note| note.de.as_str()).collect();
    let in_ten = "Dach 1 ist in 10 Elemente geteilt: 5 auf Seite 1, 5 auf Seite 3.";
    assert_eq!(said, [in_ten]);
    let own = [
        [-400.0, 1937.1],
        [1937.1, 4234.3],
        [4234.3, 5765.7],
        [5765.7, 8062.9],
        [8062.9, 10_400.0],
    ];
    for side in [1, 3] {
        assert_eq!(roof_elements(&session, 1, side), own);
    }
    assert_roof_is_apart(&session, 1, "Dach 1", 10_000.0);
    let made = (1..=10).map(|number| assembly(&session, &format!("Dach 1 / {number}")).id);
    assert!(
        made.is_sorted(),
        "the sheets are in another order than the names"
    );
    // Its sheet shows it square to the slope, with the size that it has on the lorry: 4500 / cos 30 up the slope, and
    // the plumb cut at the eaves reaches 200 x tan 30 further.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("1.svg");
    let parts = roof_views(&session, 1)[0]["elements"].clone();
    let sheet = json!({"elements": parts, "path": path, "layers": "framing", "language": "de"});
    let sheet = run(&mut session, "sheet.plan", sheet).value;
    let drawn = std::fs::read_to_string(sheet["files"][0].as_str().unwrap()).unwrap();
    for size in ["2337,1 × 5311,6 × 200", ">5311,6<"] {
        assert!(drawn.contains(size), "{size}");
    }

    // The nearest rafter to 3100 is that at 3468.6. The next joints are nearest to 1534.3, 5779.1 and 8089.5. On the
    // other side it is 6531.4 from the left end.
    let click = json!({"at": [3100, 1000, 3000]});
    let done = run(&mut session, "roof.joint", click);
    assert_eq!(done.value["joint"], 1);
    assert_eq!(done.notes.len(), 0, "{:?}", done.notes);
    let own = |joint: f64| {
        [
            [-400.0, 1171.4],
            [1171.4, joint],
            [joint, 5765.7],
            [5765.7, 8062.9],
            [8062.9, 10_400.0],
        ]
    };
    assert_eq!(roof_elements(&session, 1, 1), own(3468.6));
    let views = roof_views(&session, 1);
    let mut behind = views.iter().filter(|view| view["joint"] == 1);
    assert_eq!(behind.next().unwrap()["from"], 3468.6);
    assert_eq!(behind.next().unwrap()["from"], 6531.4);
    assert!(behind.next().is_none());

    // A distance is kept as it is, between two rafters too, and measured on the side that is named.
    let moved = json!({"joint": 1, "side": 3, "position": 6700});
    run(&mut session, "roof.joint", moved);
    assert_eq!(roof_elements(&session, 1, 1), own(3300.0));
    assert_roof_is_apart(&session, 1, "Dach 1", 10_000.0);
    let at_joint = |session: &Session, joint: f64| -> Vec<i64> {
        let rafters = session.elements().into_iter();
        let rafters = rafters.filter(|part| part.name == "Sparren");
        let places = rafters.map(|part| session.place(part.id).unwrap());
        let near = places.filter(|place| {
            let middle = (place.low[0] + place.high[0]) / 2.0;
            place.low[1] < 1000.0 && (middle - joint).abs() < 100.0
        });
        let mut near: Vec<i64> = near.map(|place| place.low[0].round() as i64).collect();
        near.sort_unstable();
        near
    };
    assert_eq!(at_joint(&session, 3300.0), [3220, 3300]);
    // It gets another choice of rafters where it is, and goes by the roof again.
    let shared = json!({"joint": 1, "rafters": "shared"});
    run(&mut session, "roof.joint", shared);
    assert_eq!(roof_elements(&session, 1, 1), own(3300.0));
    assert_eq!(at_joint(&session, 3300.0), [3260]);
    run(
        &mut session,
        "roof.joint",
        json!({"joint": 1, "rafters": "none"}),
    );
    assert_eq!(at_joint(&session, 3300.0), [3220, 3300]);
    // Whoever says it of a joint by limits puts that one there by hand: with one rafter at the same place, and between
    // two in the middle of the gap before it.
    let shared = json!({"at": [5800, 7000, 3000], "rafters": "shared"});
    let done = run(&mut session, "roof.joint", shared);
    assert_eq!(done.value["joint"], 2);
    assert_eq!(roof_elements(&session, 1, 1), own(3300.0));
    assert_eq!(at_joint(&session, 5765.7), [5726]);
    let between = json!({"at": [5800, 1000, 3000], "rafters": "between"});
    let done = run(&mut session, "roof.joint", between);
    assert_eq!(done.value["joint"], 2);
    let ends: Vec<f64> = roof_elements(&session, 1, 1)
        .iter()
        .map(|own| own[0])
        .collect();
    assert_eq!(ends[2..4], [3300.0, 5382.9]);
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));

    // A window opposite takes its place there only, and that is said once.
    let window = json!({"at": [3400, 2000, 0], "width": 1000});
    let done = run(&mut session, "roof.opening", window);
    let is_said = |note: &frato_command::Message| {
        note.de == "Dach 1: Stoß 1 liegt nur auf Seite 3. Gegenüber im Weg: Öffnung 1 auf Seite 1."
    };
    assert!(done.notes.iter().any(is_said), "{:?}", done.notes);
    let with_joint = |session: &Session| -> Vec<u64> {
        let views = roof_views(session, 1);
        let own = views.iter().filter(|view| view["joint"] == 1);
        own.map(|view| view["side"].as_u64().unwrap()).collect()
    };
    assert_eq!(with_joint(&session), [3]);
    let done = run(&mut session, "roof.edit", json!({"overhang": 510}));
    let is_said = |note: &frato_command::Message| note.de.contains("Stoß 1 ");
    assert!(!done.notes.iter().any(is_said), "{:?}", done.notes);
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));

    // Somebody can say that too, and take it back.
    for (alone, sides) in [(true, &[3][..]), (false, &[1, 3])] {
        run(
            &mut session,
            "roof.joint",
            json!({"joint": 1, "alone": alone}),
        );
        assert_eq!(with_joint(&session), sides);
    }

    // They go along, and a copy and a file have the same ones.
    let before = roof_elements(&session, 1, 1);
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.move", json!({"by": [1234.5, 77, 0]}));
    assert_eq!(roof_elements(&session, 1, 1), before);
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "modify.copy", json!({"by": [0, 20_000, 0]}));
    assert_eq!(roof_elements(&session, 2, 1), before);
    assert_roof_is_apart(&session, 2, "Dach 2", 10_000.0);
    let dir = tempfile::tempdir().unwrap();
    let path = json!({"path": dir.path().join("elements.frato")});
    run(&mut session, "file.save", path.clone());
    let before = (session.assemblies(), roof_views(&session, 2));
    run(&mut session, "file.new", json!({"discard": true}));
    run(&mut session, "file.open", path);
    assert_eq!((session.assemblies(), roof_views(&session, 2)), before);
    run(&mut session, "roof.delete", json!({"roof": 2}));

    // Without joints it is what it was.
    let gone = json!({"at": [3400, 7000, 3000], "remove": true});
    run(&mut session, "roof.joint", gone);
    assert!(
        roof_views(&session, 1)
            .iter()
            .all(|own| own["joint"].is_null())
    );
    run(&mut session, "roof.divide", json!({"remove": true}));
    assert!(roof_views(&session, 1).is_empty() && session.assemblies().is_empty());
    assert_eq!(places(&session), whole);
}

// The same roof. Of two windows of 800 in front one cuts the rafter at 2702.9 and hangs in those at 1937.1 and 3468.6, the
// other one the next and hangs in 3468.6 and 5000. No joint has room from 1897.1 to 5040, and there is none behind. A joint
// right at the right window is refused, and the nearest place for one is 5040. If the second one goes 380 to the right, there
// is one at 3508.6.
#[test]
fn what_is_in_the_way_of_a_roof_joint_is_named() {
    let (mut session, _) = Fake::session();
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": 30_f64.to_radians(),
        "overhang": 500, "verge": 400});
    run(&mut session, "roof.create", roof);
    for x in [3000, 4300] {
        let window = json!({"at": [x, 1500, 0], "width": 800});
        run(&mut session, "roof.opening", window);
    }
    let refused =
        |session: &mut Session, params: Value| match session.execute("roof.joint", &params) {
            Err(CommandError::BadParameter { name, message }) => (name, message.de),
            other => panic!("{params}: {other:?}"),
        };
    let there = json!({"side": 1, "position": 4300});
    let expected = "Bei 4300 ist kein Platz für einen Stoß; im Weg: Öffnung 2 auf Seite 1; die nächste freie Stelle ist 5040";
    let position = "position".to_owned();
    assert_eq!(
        refused(&mut session, there),
        (position, expected.to_owned())
    );
    // Behind there is room at the same place, 5700 from the left end there.
    run(
        &mut session,
        "roof.joint",
        json!({"side": 3, "position": 5700}),
    );
    assert_eq!(roof_elements(&session, 1, 1).len(), 1);
    assert_eq!(
        roof_elements(&session, 1, 3),
        [[-400.0, 5700.0], [5700.0, 10_400.0]]
    );
    run(
        &mut session,
        "roof.joint",
        json!({"joint": 1, "remove": true}),
    );

    let done = run(&mut session, "roof.divide", json!({"widest": 2000}));
    let large = done.notes.iter().filter(|note| note.de.contains("erlaubt"));
    let large: Vec<&str> = large.map(|note| note.de.as_str()).collect();
    assert_eq!(
        large,
        [
            "Dach 1 / 3 auf Seite 1 ist 3143 breit, das ist mehr als erlaubt (höchstens 2000). Für einen Stoß, der das kleiner macht, ist kein Platz. Im Weg: Öffnung 1 auf Seite 1, Öffnung 2 auf Seite 1. Rückt Öffnung 2 um 380 nach rechts, von außen gesehen, ist bei 3509 Platz für einen Stoß."
        ]
    );
    // A joint by limits that is behind only, as there are windows opposite: whoever points at it and says which rafters it
    // has gets it there, and nothing is said about the other side.
    let behind = roof_elements(&session, 1, 3);
    let mut behind = behind.iter().map(|own| own[0]);
    let joint = behind.find(|from| (4960.0..8102.9).contains(from));
    let click = json!({"at": [10_000.0 - joint.unwrap(), 7000, 3000], "rafters": "own"});
    let done = run(&mut session, "roof.joint", click);
    let views = roof_views(&session, 1);
    let own = views.iter().filter(|view| view["joint"] == 1);
    let sides: Vec<_> = own.map(|view| view["side"].as_u64()).collect();
    assert_eq!(sides, [Some(3)]);
    let is_said = |note: &frato_command::Message| note.de.contains("liegt nur auf");
    assert!(!done.notes.iter().any(is_said), "{:?}", done.notes);
    run(&mut session, "edit.undo", json!({}));

    // What it proposes helps.
    let moved = json!({"opening": 2, "side": 1, "position": 4680});
    let done = run(&mut session, "roof.opening", moved);
    let mut all = done.notes.iter();
    assert!(
        !all.any(|note| note.de.contains("erlaubt")),
        "{:?}",
        done.notes
    );

    // Collar ties hold the rafters in pairs, so no joint with a rafter is on one side only.
    run(
        &mut session,
        "roof.frame",
        json!({"collar_ties": true, "collar_height": 3800}),
    );
    let alone = json!({"side": 3, "position": 700, "alone": true});
    assert_eq!(refused(&mut session, alone).0, "alone");
    let there = json!({"side": 3, "position": 6700});
    let (_, reason) = refused(&mut session, there);
    let expected = "Bei 6700 ist kein Platz für einen Stoß; im Weg: Öffnung 1 auf Seite 1; die Sparren stehen in Paaren";
    assert!(reason.starts_with(expected), "{reason}");
}

// The same roof with nothing in it. A joint that lies on one side alone holds its place against one from the other side,
// whichever side that is, and the note says that it is in the way there. x = 5000 and 5100 in front and 5000 behind, then
// 5000 behind and 5150 in front.
#[test]
fn a_roof_joint_does_not_give_way_to_one_of_the_other_side() {
    for (first, second, own, other) in [
        ((1, 5100.0), (3, 5000.0), 1, 5000.0),
        ((3, 5000.0), (1, 5150.0), 3, 5150.0),
    ] {
        let (mut session, _) = Fake::session();
        let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
        let roof = json!({"outline": outline, "height": 2500, "pitch": 30_f64.to_radians(),
            "overhang": 500, "verge": 400});
        run(&mut session, "roof.create", roof);
        let there = json!({"side": first.0, "position": first.1, "alone": true});
        run(&mut session, "roof.joint", there);
        let there = json!({"side": second.0, "position": second.1});
        let done = run(&mut session, "roof.joint", there);
        assert_eq!(
            roof_elements(&session, 1, own),
            [[-400.0, first.1], [first.1, 10_400.0]]
        );
        assert_eq!(
            roof_elements(&session, 1, second.0),
            [[-400.0, other], [other, 10_400.0]]
        );
        let expected = format!(
            "Dach 1: Stoß 2 liegt nur auf Seite {}. Gegenüber im Weg: ein anderer Stoß.",
            second.0
        );
        let is_said = done.notes.iter().any(|note| note.de == expected);
        assert!(is_said, "{:?}", done.notes);
    }
}

// The word for walls means the roof if its parts are chosen.
#[test]
fn what_a_roof_in_elements_does_not_take_is_refused() {
    let (mut session, _) = Fake::session();
    let house = |x: f64| {
        json!([
            [x, 0, 0],
            [x + 9000.0, 0, 0],
            [x + 9000.0, 6000, 0],
            [x, 6000, 0]
        ])
    };
    for x in [0.0, 20_000.0] {
        let roof = json!({"outline": house(x), "height": 2500, "shape": "gable"});
        run(&mut session, "roof.create", roof);
    }
    run(
        &mut session,
        "roof.frame",
        json!({"roof": 2, "timbers": false}),
    );
    let parts = session.constructions()[0].elements.clone();
    let done = run(&mut session, "wall.divide", json!({"elements": [parts[0]]}));
    assert_eq!(done.value["roofs"], json!([1]));
    assert!(!roof_views(&session, 1).is_empty());

    let refused = [
        ("roof.divide", json!({"roof": 2}), "roof"),
        ("roof.divide", json!({"roof": 3}), "roof"),
        ("roof.divide", json!({"widest": 500}), "widest"),
        ("roof.divide", json!({"heaviest": 10}), "heaviest"),
        (
            "roof.joint",
            json!({"roof": 2, "side": 1, "position": 3000}),
            "roof",
        ),
        ("roof.joint", json!({"roof": 1, "position": 3000}), "side"),
        (
            "roof.joint",
            json!({"roof": 1, "side": 2, "position": 3000}),
            "side",
        ),
        (
            "roof.joint",
            json!({"roof": 1, "side": 1, "position": 9380}),
            "position",
        ),
        ("roof.joint", json!({"roof": 1, "rafters": "shared"}), "at"),
        ("roof.joint", json!({"at": [50_000, 0, 0]}), "at"),
        (
            "roof.joint",
            json!({"at": [3000, 1000, 0], "remove": true}),
            "at",
        ),
        ("roof.joint", json!({"joint": 4, "rafters": "own"}), "joint"),
        (
            "wall.divide",
            json!({"elements": [parts[0]], "studs": 2}),
            "studs",
        ),
        (
            "wall.divide",
            json!({"elements": [parts[0]], "sheet_lap": 20}),
            "sheet_lap",
        ),
    ];
    for (id, params, key) in refused {
        match session.execute(id, &params) {
            Err(CommandError::BadParameter { name, .. }) => assert_eq!(name, key, "{params}"),
            other => panic!("{params}: {other:?}"),
        }
    }
}

// A wing 4000 wide and 5000 long that ends at the side of a house. Under the roof of that its surfaces run on, but the
// joint is measured from the corner that was drawn.
#[test]
fn a_wing_is_measured_from_the_corner_it_was_drawn_with() {
    let (mut session, _) = Fake::session();
    for [x0, y0, x1, y1] in [[0, 0, 10_000, 8000], [3000, -5000, 7000, 0]] {
        let outline = json!([
            [x0, y0, 3000],
            [x1, y0, 3000],
            [x1, y1, 3000],
            [x0, y1, 3000]
        ]);
        let roof = json!({"outline": outline, "pitch": 45_f64.to_radians(), "measure": "rafter"});
        run(&mut session, "roof.create", roof);
    }
    run(&mut session, "roof.join", json!({"roof": 2, "main": 1}));
    // Side 4 runs from the main roof at y = 0 to the gable at -5000.
    let joint = json!({"roof": 2, "side": 4, "position": 2000});
    run(&mut session, "roof.joint", joint);
    let joints: Vec<f64> = {
        let views = roof_views(&session, 2);
        let own = views.iter().filter(|view| view["joint"] == 1);
        own.map(|view| view["from"].as_f64().unwrap()).collect()
    };
    // Side 2 runs the other way round.
    assert_eq!(joints, [3000.0, 2000.0]);
    let edges = session.elements().into_iter().filter_map(|part| {
        let place = session.place(part.id).unwrap();
        let is_near = (place.low[1] + 2000.0).abs() < 1.0 || (place.high[1] + 2000.0).abs() < 1.0;
        (is_near && part.group == "Dach 2").then_some(part.name)
    });
    assert_eq!(edges.collect::<Vec<_>>(), ["Sparren"; 4]);
}

#[test]
fn work_in_each_of_two_neighbours_stays_there() {
    // Two timbers side by side at a joint between elements, or on both sides of a wall under the floor. Each gets a
    // notch 100 long at a distance of its own. Lifting, moving and opening take neither to the other one.
    let floor = json!({"outline": [[0,0,0],[6000,0,0],[6000,4000,0],[0,4000,0]], "height": 2500, "along": [0,1,0],
        "spacing": 500, "above": "none"});
    let roof = json!({"outline": [[0,0,0],[8000,0,0],[8000,6000,0],[0,6000,0]], "height": 2500, "pitch": 0.7});
    let wall = |from: [i64; 3], to: [i64; 3]| {
        let own = json!({"start": from, "end": to, "height": 2500, "build_up": "frame"});
        ("wall.create", own)
    };
    let over = json!({"along": [0,1,0], "spacing": 500, "above": "none"});
    let beside = json!({"floor": 1, "along_walls": "beside"});
    type Step = (&'static str, Value);
    let cases: [(&str, Vec<Step>, f64, usize, Step); 4] = [
        (
            "floor",
            vec![
                ("floor.create", floor),
                ("floor.divide", json!({"floor": 1, "longest": 3200})),
            ],
            80.0,
            4,
            ("floor.edit", json!({"floor": 1, "height": 2600})),
        ),
        (
            "beside a wall",
            vec![
                wall([0, 0, 0], [6000, 0, 0]),
                wall([6000, 0, 0], [6000, 4000, 0]),
                wall([6000, 4000, 0], [0, 4000, 0]),
                wall([0, 4000, 0], [0, 0, 0]),
                wall([3000, 0, 0], [3000, 4000, 0]),
                ("floor.create", over),
                ("floor.frame", beside),
            ],
            400.0,
            2,
            ("floor.edit", json!({"floor": 1, "height": 2600})),
        ),
        (
            "wall",
            vec![
                (
                    "wall.create",
                    json!({"start": [0,0,0], "end": [7000,0,0], "build_up": "frame"}),
                ),
                ("wall.divide", json!({"wall": 1, "longest": 4000})),
            ],
            60.0,
            2,
            ("wall.edit", json!({"wall": 1, "height": 2700})),
        ),
        (
            "roof",
            vec![
                ("roof.create", roof),
                ("roof.divide", json!({"widest": 2500})),
            ],
            80.0,
            4,
            ("roof.edit", json!({"roof": 1, "height": 2600})),
        ),
    ];
    for (name, steps, apart, least, lift) in cases {
        let (mut s, _) = Fake::session();
        for (command, params) in steps {
            run(&mut s, command, params);
        }
        let all: Vec<_> = s
            .elements()
            .iter()
            .filter(|e| e.length > 1500.0 && (name != "beside a wall" || e.height == 240.0))
            .filter_map(|e| Some((e.id, s.place(e.id)?)))
            .collect();
        let dot = |a: [f64; 3], b: [f64; 3]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
        let mut near = BTreeSet::new();
        for (i, (a, p)) in all.iter().enumerate() {
            for (b, q) in &all[i + 1..] {
                let way = [0, 1, 2].map(|n| q.start[n] - p.start[n]);
                let far = dot(way, way).sqrt();
                if dot(p.axis, q.axis) > 0.999
                    && dot(way, p.axis).abs() < 1.0
                    && far > 1.0
                    && far < apart + 1.0
                {
                    near.extend([*a, *b]);
                }
            }
        }
        assert!(near.len() >= least, "{name}: {near:?}");
        let mut notches = Vec::new();
        for (i, id) in near.into_iter().enumerate() {
            let at = 800 + 150 * i;
            let own = json!({"side": "top", "end": "start", "at": at, "length": 100, "depth": 20});
            notches.push((recess(&mut s, id, own), id, at as f64));
        }
        let stay = |s: &Session, step: &str| {
            for (joint, id, at) in &notches {
                let joints = s.joints();
                let is = joints.iter().find(|j| j.id == *joint).unwrap();
                let from = is.params["at"].as_f64().map(f64::round);
                assert_eq!(
                    (&is.elements, from),
                    (&vec![*id], Some(*at)),
                    "{name}, {step}"
                );
            }
        };
        stay(&s, "made");
        run(&mut s, lift.0, lift.1.clone());
        stay(&s, "lifted");
        let ids: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
        run(
            &mut s,
            "modify.move",
            json!({"elements": ids, "by": [500, 300, 0]}),
        );
        stay(&s, "moved");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("neighbours.frato");
        run(&mut s, "file.save", json!({"path": path}));
        let (mut t, _) = Fake::session();
        run(&mut t, "file.open", json!({"path": path}));
        stay(&t, "opened");
        let mut again = lift.1;
        again["height"] = json!(2750);
        run(&mut t, lift.0, again);
        stay(&t, "lifted again");
    }
}

// Floor: joists of 200 along Y, 2400 across them and 1800 along them, under one sheet of 22. Wall 1: 2400 long, studs of
// 160, 2300 high. Wall 2: 4800 along Y. The box of the world around the floor turned by 23
// degrees would be 2400 cos 23 + 1800 sin 23 = 2912.5 long. The roof is that of the test of both sides of the ridge.
#[test]
fn an_element_sheet_gives_the_same_size_however_the_house_is_turned() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let floor = json!({"outline": [[0, 0, 0], [2400, 0, 0], [2400, 1800, 0], [0, 1800, 0]], "along": [0, 1, 0],
        "height": 2400, "joist_height": 200, "joist_width": 80, "spacing": 600, "above": "panel 22 OSB/3"});
    run(s, "floor.create", floor);
    let frame = json!({"floor": 1, "rim": true, "rim_width": 80, "sheet_length": 4000, "sheet_width": 4000});
    run(s, "floor.frame", frame);
    run(
        s,
        "floor.divide",
        json!({"floor": 1, "widest": 0, "longest": 0}),
    );
    for (wall, end, longest) in [(1, [2400, 5000, 0], 0), (2, [0, 9800, 0], 0)] {
        let start = json!([0, 5000, 0]);
        let wall_of = json!({"start": start, "end": end, "height": 2300, "layers": "studs 160"});
        run(s, "wall.create", wall_of);
        run(
            s,
            "wall.divide",
            json!({"wall": [wall], "longest": longest}),
        );
    }
    let outline = json!([
        [0, 20_000, 0],
        [10_000, 20_000, 0],
        [10_000, 28_000, 0],
        [0, 28_000, 0]
    ]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": 30_f64.to_radians(),
        "overhang": 500, "verge": 400});
    run(s, "roof.create", roof);
    run(s, "roof.divide", json!({}));
    let parts_of = |group: &str| -> Vec<u64> {
        let own = s.elements().into_iter().filter(|own| own.group == group);
        own.map(|own| own.id).collect()
    };
    let [floor, short, long] = ["Decke 1", "Wand 1", "Wand 2"].map(parts_of);
    let roof: Vec<u64> = serde_json::from_value(roof_views(s, 1)[0]["elements"].clone()).unwrap();
    let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
    let cases = [
        (&floor, "framing", "Maß ohne Schichten", "2400 × 1800 × 200"),
        (
            &floor,
            "outside",
            "Maß dieser Schichten",
            "2400 × 1800 × 22",
        ),
        (&short, "all", "Gesamtmaß", "2400 × 160 × 2300"),
        (&long, "all", "Gesamtmaß", "4800 × 160 × 2300"),
        (&roof, "all", "Gesamtmaß", "2337,1 × 5311,6 × 200"),
    ];
    let dir = tempfile::tempdir().unwrap();
    let drawn = |s: &mut Session, name: String, parts: Value, layers: &str| -> String {
        let path = dir.path().join(name);
        let ask = json!({"elements": parts, "path": path, "layers": layers, "language": "de"});
        let done = run(s, "sheet.plan", ask).value;
        std::fs::read_to_string(done["files"][0].as_str().unwrap()).unwrap()
    };
    for (degrees, by) in [(0, 0.0), (23, 23.0), (90, 67.0)] {
        if by > 0.0 {
            let turn = json!({"elements": all, "centre": [0, 0, 0], "axis": [0, 0, 1],
                "angle": f64::to_radians(by)});
            run(s, "modify.rotate", turn);
        }
        for (at, (parts, layers, label, size)) in cases.iter().enumerate() {
            let svg = drawn(s, format!("{degrees}-{at}.svg"), json!(parts), layers);
            for text in [label, size] {
                assert!(
                    svg.contains(&format!(">{text}<")),
                    "{degrees}: {label} {size}"
                );
            }
        }
    }
}

// Studs of 160 in walls 3270 long and 2460 high, their thickness to the right. Several elements are measured along X, Y
// and Z as ever, also if all but one came later or if they lie nearly the same way.
// Two walls: from (0, 0) at 23 degrees and from (7000, 3000) along Y. X from 0 to 7160, Y from -160 cos 23 = -147.3 to 6270.
// Six walls: from (0, 5000 i) at 0.002 i degrees, then turned by 23. X from -25,000 sin 23 = -9768.3 to
// 3270 cos 23 + 160 sin 23 = 3072.6; Y from -147.3 to 25,000 cos 23 + 3270 sin 23.01 = 24,290.8.
#[test]
fn a_sheet_of_several_elements_is_measured_along_the_axes_of_the_drawing() {
    let dir = tempfile::tempdir().unwrap();
    let wall = |s: &mut Session, start: [f64; 2], degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let end = [start[0] + 3270.0 * cos, start[1] + 3270.0 * sin, 0.0];
        let wall = json!({"start": [start[0], start[1], 0], "end": end, "height": 2460, "layers": "studs 160"});
        run(s, "wall.create", wall);
    };
    let has = |path: &std::path::Path, size: &str| {
        let svg = std::fs::read_to_string(path).unwrap();
        for text in ["Gesamtmaß", size] {
            assert!(svg.contains(&format!(">{text}<")), "{path:?}: {text}");
        }
    };
    let (mut session, _) = Fake::session();
    let s = &mut session;
    wall(s, [0.0, 0.0], 23.0);
    run(s, "drawing.new", json!({"layers": "all"}));
    let kept = dir.path().join("kept.svg");
    run(s, "drawing.print", json!({"path": kept, "drawing": 1}));
    has(&kept, "3270 × 160 × 2460");
    wall(s, [7000.0, 3000.0], 90.0);
    let later = dir.path().join("later.svg");
    run(s, "drawing.print", json!({"path": later, "drawing": 1}));
    has(&later, "7160 × 6417,3 × 2460");

    for (at, order) in [[0, 1, 2, 3, 4, 5], [5, 4, 3, 2, 1, 0]].iter().enumerate() {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        for own in order {
            let own = f64::from(*own);
            wall(s, [0.0, 5000.0 * own], 0.002 * own);
        }
        let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
        let turn = json!({"elements": all, "centre": [0, 0, 0], "axis": [0, 0, 1], "angle": 23_f64.to_radians()});
        run(s, "modify.rotate", turn);
        let path = dir.path().join(format!("six-{at}.svg"));
        run(
            s,
            "sheet.plan",
            json!({"path": path, "layers": "all", "language": "de"}),
        );
        has(&path, "12840,8 × 24438,1 × 2460");
    }
}
