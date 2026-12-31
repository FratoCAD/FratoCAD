//! Walls that go on a floor over the walls below, through the public interface and on the real kernel. The
//! gables between a floor and a roof are tested with the roofs.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ElementView, Message, Outcome};
use frato_geom::DVec3;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn says(outcome: &Outcome, part: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(part))
}

fn numbers(outcome: &Outcome) -> Vec<u64> {
    serde_json::from_value(outcome.value["walls"].clone()).unwrap()
}

fn wall(session: &Session, number: u64) -> Value {
    let all = session.constructions().into_iter();
    let mut walls = all
        .filter(|c| c.kind == "walls")
        .flat_map(|c| c.params["walls"].as_array().unwrap().clone());
    walls.find(|wall| wall["id"] == number).unwrap()
}

/// What a wall is made of: names, sections and lengths.
fn parts(session: &Session, number: u64) -> Vec<String> {
    let own = wall(session, number)["elements"].clone();
    let own: Vec<u64> = serde_json::from_value(own).unwrap();
    let all = session.elements().into_iter();
    let mut parts: Vec<String> = all
        .filter(|e| own.contains(&e.id))
        .map(|e| format!("{} {:.3} {:.3} {:.3}", e.name, e.length, e.width, e.height))
        .collect();
    assert!(!parts.is_empty());
    parts.sort();
    parts
}

/// Whether a part lies outside of the studs.
fn is_outer(name: &str) -> bool {
    name.starts_with("Beplankung außen") || name.starts_with("Konterlatte")
}

/// A house with a wall across, a window and a door. One of its walls runs through where it would not by
/// itself.
fn house(session: &mut Session) {
    for (start, end, more) in [
        ([0, 0, 0], [8000, 0, 0], json!({})),
        ([8000, 0, 0], [8000, 5000, 0], json!({"runs_through": true})),
        ([8000, 5000, 0], [0, 5000, 0], json!({})),
        ([0, 5000, 0], [0, 0, 0], json!({})),
        ([4000, 0, 0], [4000, 5000, 0], json!({"build_up": "inner"})),
    ] {
        let mut wall = json!({"start": start, "end": end});
        let more = more.as_object().unwrap().clone();
        wall.as_object_mut().unwrap().extend(more);
        run(session, "wall.create", wall);
    }
    let window = json!({"wall": 1, "position": 1000});
    run(session, "wall.opening", window);
    let door = json!({"wall": 5, "position": 2000, "kind": "door"});
    run(session, "wall.opening", door);
}

/// Two walls on a corner, the second one a little higher or lower. Up to 5 apart, the tolerance of junctions, they are built
/// together; up to 0.5 the second one takes over the name of the storey.
#[test]
fn walls_at_a_corner_may_stand_a_little_apart() {
    let cases = [
        (0.5, true, true),
        (-0.5, true, true),
        (0.6, true, false),
        (5.0, true, false),
        (5.1, false, false),
        (-5.1, false, false),
    ];
    for (base, meet, is_named) in cases {
        let (mut s, _) = Fake::session();
        let first = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "storey": "EG"});
        run(&mut s, "wall.create", first);
        let second = json!({"start": [5000, 0, 0], "end": [5000, 4000, 0], "base": base});
        run(&mut s, "wall.create", second);
        let sets = s.constructions().into_iter().filter(|c| c.kind == "walls");
        assert_eq!(sets.count(), if meet { 1 } else { 2 }, "{base}");
        let is_in = |own: &ElementView| own.storey == "EG";
        assert_eq!(s.elements().iter().all(is_in), is_named, "{base}");
    }
}

/// The walls end at 2500, the joists are 240 high and the sheets 22, so each storey begins 2762 over the
/// one below. The outer layers of a wall at the edge of the floor go down to the wall below, 2762 instead of 2500.
#[test]
fn a_storey_is_like_the_one_below() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    let error = run_err(&mut s, "wall.above", json!({}));
    assert!(error.to_string().contains("no floors yet"), "{error}");
    run(&mut s, "floor.create", json!({}));

    // With its windows and doors every wall has the same parts as the one it stands on: corners and tees
    // are the same.
    let outcome = run(&mut s, "wall.above", json!({"openings": true}));
    assert_eq!(numbers(&outcome), [6, 7, 8, 9, 10]);
    assert!(outcome.notes.is_empty(), "{:?}", outcome.notes);
    for below in 1..=5 {
        let (lower, upper) = (wall(&s, below), wall(&s, below + 5));
        for name in ["start", "end", "side", "height", "build_up"] {
            assert_eq!(upper[name], lower[name], "{name} over wall {below}");
        }
        assert_eq!(upper["base"], 2762.0);
        let mut lower = parts(&s, below);
        for part in lower.iter_mut().filter(|part| below != 5 && is_outer(part)) {
            // From the foot to the top of the wall, or to the sill of the window.
            *part = part
                .replace(" 2500.000 ", " 2762.000 ")
                .replace(" 900.000 ", " 1162.000 ");
        }
        lower.sort();
        assert_eq!(parts(&s, below + 5), lower, "over wall {below}");
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.constructions().len(), 2);

    // Only over the one that is chosen, and without a window.
    let outcome = run(&mut s, "wall.above", json!({"wall": 1, "height": 2300}));
    assert_eq!(numbers(&outcome), [6]);
    assert_eq!(wall(&s, 6)["height"], 2300.0);
    let has_lintel = |s: &Session, number| parts(s, number).iter().any(|p| p.starts_with("Sturz"));
    assert!(has_lintel(&s, 1) && !has_lintel(&s, 6));
    // What stands there already is left out, or refused if it is all.
    let error = run_err(&mut s, "wall.above", json!({"wall": 1}));
    let error = error.to_string();
    assert!(
        error.contains("There is a wall above already: wall 1"),
        "{error}"
    );
    let all: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
    let outcome = run(&mut s, "wall.above", json!({"elements": all}));
    assert_eq!(numbers(&outcome), [7, 8, 9, 10]);
    assert!(says(&outcome, "Darüber steht schon eine Wand: Wand 1"));
    assert!(says(&outcome, "Darauf liegt keine Decke: Wand 6"));

    // The next floor and storey go on top, and a roof on that, with all timbers chosen as well.
    let all = |s: &Session| -> Vec<u64> { s.elements().iter().map(|e| e.id).collect() };
    run(&mut s, "wall.edit", json!({"wall": 6, "height": 2500}));
    let chosen = json!({"elements": all(&s)});
    run(&mut s, "floor.create", chosen);
    let outcome = run(&mut s, "wall.above", json!({"height": 1000}));
    assert_eq!(numbers(&outcome), [11, 12, 13, 14, 15]);
    assert_eq!(wall(&s, 11)["base"], 2.0 * 2762.0);
    let chosen = json!({"elements": all(&s)});
    let outcome = run(&mut s, "roof.create", chosen);
    assert!(says(
        &outcome,
        "Reicht bis unter das Dach: Wand 12, Wand 14"
    ));
    let error = run_err(&mut s, "wall.above", json!({}));
    assert!(error.to_string().contains("no room for a wall"), "{error}");
    run(&mut s, "wall.edit", json!({"wall": 15, "top": "roof"}));
    s.wait_idle();
    let found = run(&mut s, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));
}

/// The storey above has the windows of the one below, with their names and rules and under numbers of their own. In a
/// wall that is only 2000 high there is no room for the window from 900 to 2100 and the door of 2010; one from 300 to
/// 900 has room.
#[test]
fn a_storey_has_the_windows_of_the_one_below() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    let put = json!({"opening": 1, "name": "Küche", "remark": "Sicherheitsglas", "leaves": 2});
    run(&mut s, "windows.create", put);
    let low = json!({"wall": 3, "position": 1000, "sill": 300, "height": 600});
    run(&mut s, "windows.create", low);
    run(&mut s, "floor.create", json!({}));

    let windows = |s: &Session| {
        let all = s.constructions().into_iter();
        all.filter(|c| c.kind == "windows").collect::<Vec<_>>()
    };
    let about = |s: &Session| {
        let own = windows(s).into_iter().map(|c| {
            let [opening, remark, leaves] =
                ["opening", "remark", "leaves"].map(|name| c.params[name].clone());
            (c.name, opening, remark, leaves)
        });
        own.collect::<Vec<_>>()
    };
    let window = |name: &str, opening: u32, remark: &str, leaves: u32| {
        (
            name.to_owned(),
            json!(opening),
            json!(remark),
            json!(leaves),
        )
    };
    let below = [
        window("Küche", 1, "Sicherheitsglas", 2),
        window("Fenster 3", 3, "", 1),
    ];
    let outcome = run(&mut s, "wall.above", json!({"openings": true}));
    assert!(outcome.notes.is_empty(), "{:?}", outcome.notes);
    // The openings in the order of the walls: 4 in wall 6, 5 in wall 8, and the door is 6 in wall 10.
    let above = [
        window("Küche", 4, "Sicherheitsglas", 2),
        window("Fenster 5", 5, "", 1),
    ];
    assert_eq!(about(&s), [below.clone(), above].concat());
    let all = windows(&s);
    assert_eq!(all[0].elements.len(), all[2].elements.len());
    let foot = |s: &Session, id: u64| s.place(id).unwrap().low[2];
    let up = foot(&s, all[2].elements[0]) - foot(&s, all[0].elements[0]);
    assert!((up - 2762.0).abs() < 1e-6, "{up}");
    s.wait_idle();
    let found = run(&mut s, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));
    run(&mut s, "edit.undo", json!({}));

    let outcome = run(
        &mut s,
        "wall.above",
        json!({"openings": true, "height": 2000}),
    );
    for missing in [
        "Küche passt nicht in Wand 6 und fehlt dort: Die Öffnung 1 ",
        "Die Türöffnung 2 passt nicht in Wand 10 und fehlt dort: Die Öffnung 2 ",
    ] {
        assert!(says(&outcome, missing), "{missing}: {:?}", outcome.notes);
    }
    let above = [window("Fenster 4", 4, "", 1)];
    assert_eq!(about(&s), [&below[..], &above[..]].concat());
}

/// A wall over one with a name of its own has that name with the storey, also over an upper one, and no name twice.
/// Walls without a name of their own have none above either.
#[test]
fn upper_walls_have_the_names_of_those_below() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    for (k, name) in ["Süd", "Ost", "", "West"].into_iter().enumerate() {
        let wall = json!({"start": corners[k], "end": corners[(k + 1) % 4], "name": name});
        run(&mut s, "wall.create", wall);
    }
    let name = |s: &Session, number: u64| wall(s, number)["name"].as_str().unwrap().to_owned();
    for (storey, names) in [
        (
            json!({"storey": "OG"}),
            ["Süd OG", "Ost OG", "Wand 7", "West OG"],
        ),
        (
            json!({"storey": "DG"}),
            ["Süd DG", "Ost DG", "Wand 11", "West DG"],
        ),
        (json!({}), ["Süd oben", "Ost oben", "Wand 15", "West oben"]),
    ] {
        run(&mut s, "floor.create", json!({}));
        let above = numbers(&run(&mut s, "wall.above", storey));
        let above: Vec<String> = above.into_iter().map(|own| name(&s, own)).collect();
        assert_eq!(above, names);
    }
}

/// Whatever has a storey, by the name of it: `Wand 1`, or the number of a loose timber.
fn storeys(session: &Session) -> BTreeMap<String, BTreeSet<String>> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let owned: BTreeSet<u64> = session
        .constructions()
        .iter()
        .flat_map(|c| c.elements.clone())
        .collect();
    for element in session.elements() {
        let name = match owned.contains(&element.id) {
            true => element.group,
            false => element.id.to_string(),
        };
        found.entry(element.storey).or_default().insert(name);
    }
    found
}

/// Five walls, one of them a wall across, a floor on them and five walls on that, a stair and a post.
#[test]
fn the_name_of_a_storey_goes_through_lists_plans_views_and_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    let names =
        |list: &[&str]| -> BTreeSet<String> { list.iter().map(|n| (*n).to_owned()).collect() };
    let post = beam(
        &mut s,
        [9000.0, 0.0, 0.0],
        [9000.0, 0.0, 2000.0],
        120.0,
        120.0,
    );
    let stud = s.elements()[3].id;

    // One timber stands for its wall, but not for the walls that touch it.
    let outcome = run(
        &mut s,
        "storey.name",
        json!({"elements": [stud, post], "name": "EG"}),
    );
    assert_eq!(outcome.notes[0].de, "EG: Wand 1, 1 einzelnes Holz.");
    assert_eq!(storeys(&s)["EG"], names(&["Wand 1", &post.to_string()]));
    // The same storey is written like before, unless all of it gets another name.
    let ground: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
    let others = of_walls(&s, &[2, 3, 4, 5]);
    for (chosen, typed, now) in [
        (&others, " eg ", "EG"),
        (&ground, "Eg", "Eg"),
        (&ground, "EG", "EG"),
    ] {
        let name = json!({"elements": chosen, "name": typed});
        run(&mut s, "storey.name", name);
        let all = storeys(&s).into_keys();
        assert_eq!(all.collect::<Vec<_>>(), [now]);
    }

    // What is made on these walls and between them belongs to them, what stands on the floor does not.
    run(&mut s, "floor.create", json!({}));
    run(
        &mut s,
        "stair.create",
        json!({"start": [7000, 400, 0], "to": [7000, 4000, 0]}),
    );
    run(
        &mut s,
        "wall.above",
        json!({"openings": true, "storey": "OG"}),
    );
    let inner = json!({"start": [6000, 0, 2762], "end": [6000, 5000, 2762], "build_up": "inner"});
    run(&mut s, "wall.create", inner);
    let low = json!({"start": [0, 9000, 300], "end": [4000, 9000, 300]});
    run(&mut s, "wall.create", low);
    let ground = [
        "Wand 1",
        "Wand 2",
        "Wand 3",
        "Wand 4",
        "Wand 5",
        "Decke 1",
        "Treppe 1",
        &post.to_string(),
    ];
    let upper = ["Wand 6", "Wand 7", "Wand 8", "Wand 9", "Wand 10", "Wand 11"];
    let all = [
        ("EG", names(&ground)),
        ("OG", names(&upper)),
        ("", names(&["Wand 12"])),
    ];
    let all: BTreeMap<String, BTreeSet<String>> =
        all.map(|(name, of)| (name.to_owned(), of)).into();
    assert_eq!(storeys(&s), all);

    // A copy beside it is in the same storey, one on top of it is not. Where the walls at its height have two
    // names it gets none.
    let wall_1 = wall(&s, 1)["elements"].clone();
    let copied_to = |s: &mut Session, by: [i32; 3], storey: &str| {
        run(s, "modify.copy", json!({"elements": wall_1, "by": by}));
        assert!(storeys(s)[storey].contains("Wand 13"), "{by:?}");
        run(s, "edit.undo", json!({}));
    };
    copied_to(&mut s, [0, 20_000, 0], "EG");
    copied_to(&mut s, [0, 0, 5524], "");
    copied_to(&mut s, [0, 20_000, 2762], "OG");
    let other = json!({"elements": of_walls(&s, &[6]), "name": "Anbau"});
    run(&mut s, "storey.name", other);
    copied_to(&mut s, [0, 20_000, 2762], "");
    run(&mut s, "edit.undo", json!({}));
    for (z, copy) in [(500, "EG"), (2762, "")] {
        let up = json!({"elements": [post], "by": [0, 0, z]});
        let copied = run(&mut s, "modify.copy", up).value["elements"][0].clone();
        let of_copy = &storeys(&s)[copy];
        assert!(of_copy.contains(&copied.to_string()), "{z}");
        run(&mut s, "edit.undo", json!({}));
    }

    // A floor is in the storey of the walls below it, not of those on it.
    run(&mut s, "floor.delete", json!({"floor": 1}));
    let below = of_walls(&s, &[1, 2, 3, 4, 5]);
    run(&mut s, "floor.create", json!({"elements": below}));
    assert_eq!(storeys(&s), all);

    // A storey begins at its lowest wall, and storeys are in the order of their heights.
    let low = json!({"elements": of_walls(&s, &[12]), "name": "EG"});
    run(&mut s, "storey.name", low);
    let cellar = json!({"start": [0, 9000, -2500], "end": [4000, 9000, -2500], "storey": "KG"});
    run(&mut s, "wall.create", cellar);

    // Shown alone, chosen, and a name that is not there.
    let count = |s: &Session, is: fn(&ElementView) -> bool| {
        let elements = s.elements().into_iter().filter(is);
        elements.map(|e| e.storey).collect::<BTreeSet<_>>()
    };
    run(&mut s, "edit.show", json!({"storey": "og"}));
    assert_eq!(count(&s, |e| e.visible), names(&["OG"]));
    run(&mut s, "edit.show", json!({"mode": "all"}));
    run(&mut s, "edit.select", json!({"storey": "EG"}));
    assert_eq!(count(&s, |e| e.selected), names(&["EG"]));
    run(
        &mut s,
        "view.save",
        json!({"name": "oben", "by": "storey", "text": "OG"}),
    );
    run(&mut s, "view.restore", json!({"name": "oben"}));
    assert_eq!(count(&s, |e| e.visible), names(&["OG"]));
    let error = run_err(&mut s, "edit.show", json!({"storey": "DG"})).to_string();
    assert!(error.contains("only: KG, EG, OG"), "{error}");
    let like = json!({"elements": [post], "by": ["storey"]});
    run(&mut s, "edit.select_like", like);
    assert_eq!(count(&s, |e| e.selected), names(&["EG"]));

    // A list of one storey, and one plan for each, from below. The cellar is one wall and gets the plans of a
    // wall. With wall 12 the ground floor is 8 m by 9 m, and no plan of a floor for all that.
    let list = dir.path().join("list.csv");
    run(
        &mut s,
        "list.export",
        json!({"path": list, "storey": "OG", "language": "de"}),
    );
    let list = std::fs::read_to_string(list).unwrap();
    let mut lines = list.lines();
    let at = lines
        .next()
        .unwrap()
        .split(';')
        .position(|c| c.contains("Geschoss"))
        .unwrap();
    let cells: BTreeSet<&str> = lines.map(|line| line.split(';').nth(at).unwrap()).collect();
    assert_eq!(
        cells,
        BTreeSet::from(["", "OG"]),
        "the last line has the sums"
    );
    let plans = dir.path().join("plans.pdf");
    // Of what is chosen there would be plans only of its storey.
    run(&mut s, "edit.select", json!({"mode": "none"}));
    for (what, expected) in [
        (
            json!({"by": "storey"}),
            vec!["KG", "KG Außenseite", "KG Innenseite", "EG", "OG"],
        ),
        (
            json!({"by": "group", "storey": "KG", "layers": "all"}),
            vec!["Wand 13"],
        ),
    ] {
        let mut what = what;
        what["path"] = json!(plans);
        let outcome = run(&mut s, "sheet.plans", what);
        let drawn = outcome.value["plans"].as_array().unwrap().iter();
        let drawn: Vec<&str> = drawn.map(|plan| plan["name"].as_str().unwrap()).collect();
        assert_eq!(drawn, expected);
    }
    run(&mut s, "edit.select", json!({"storey": "EG"}));

    // Into files and back, and the parts keep it when the walls are given up.
    let ifc = dir.path().join("house.ifc");
    run(&mut s, "file.export_ifc", json!({"path": ifc}));
    let text = std::fs::read_to_string(&ifc).unwrap();
    let written = text.lines().filter(|l| l.contains("IFCBUILDINGSTOREY"));
    let written: Vec<(&str, &str)> = written
        .map(|line| {
            let height = line.rsplit(',').next().unwrap();
            (line.split('\'').nth(3).unwrap(), height)
        })
        .collect();
    assert_eq!(
        written,
        [("KG", "-2500.);"), ("EG", "0.);"), ("OG", "2762.);")]
    );
    let btlx = dir.path().join("house.btlx");
    run(&mut s, "file.export_btlx", json!({"path": btlx}));
    let text = std::fs::read_to_string(btlx).unwrap();
    let has = |storey: &str| text.contains(&format!(" Storey=\"{storey}\""));
    assert!(has("EG") && !has("OG"), "only what is chosen goes in");
    let by_id = |s: &Session| -> BTreeMap<u64, String> {
        s.elements().into_iter().map(|e| (e.id, e.storey)).collect()
    };
    let before = by_id(&s);
    let file = dir.path().join("house.frato");
    run(&mut s, "file.save", json!({"path": file}));
    let mut again = Session::new(Arc::new(KernelGeometry));
    run(&mut again, "file.open", json!({"path": file}));
    assert_eq!(by_id(&again), before);
    run(&mut again, "wall.edit", json!({"wall": 6, "height": 2450}));
    assert!(storeys(&again)["OG"].contains("Wand 6"));
    let all: Vec<u64> = before.keys().copied().collect();
    run(&mut s, "construction.dissolve", json!({"elements": all}));
    assert_eq!(by_id(&s), before);
    let mut read = Session::new(Arc::new(KernelGeometry));
    run(&mut read, "file.import_ifc", json!({"path": ifc}));
    let count = |s: &Session| {
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        for element in s.elements() {
            *count.entry(element.storey).or_default() += 1;
        }
        count
    };
    assert_eq!(count(&read), count(&s));

    // An empty name takes it away.
    run(
        &mut s,
        "storey.name",
        json!({"elements": [post], "name": ""}),
    );
    assert_eq!(by_id(&s)[&post], "");
}

/// Nobody named a storey: the file has one for the walls at 0 and one for those on the floor, whose top is at 2762. The
/// joists lie on the lower walls and belong there, a loose timber upstairs does not. Read again, nothing has a name.
#[test]
fn storeys_without_a_name_have_one_in_an_ifc_file() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("house.ifc");
    // The name and the height of each storey, and how many parts stand in it by themselves.
    let written = |s: &mut Session| -> Vec<(String, String, usize)> {
        run(s, "file.export_ifc", json!({"path": path}));
        let text = std::fs::read_to_string(&path).unwrap();
        let storeys = text
            .lines()
            .filter(|line| line.contains("=IFCBUILDINGSTOREY("));
        let row = |line: &str| {
            let (step, rest) = line.split_once('=').unwrap();
            let height = rest.rsplit(',').next().unwrap().trim_end_matches(");");
            let end = format!("),{step});");
            let inside = text.lines().find(|line| {
                line.contains("=IFCRELCONTAINEDINSPATIALSTRUCTURE(") && line.ends_with(&end)
            });
            let count = inside.map_or(0, |line| line.matches('#').count() - 2);
            (
                rest.split('\'').nth(3).unwrap().to_owned(),
                height.to_owned(),
                count,
            )
        };
        storeys.map(row).collect()
    };
    let ground = s.elements().len();
    assert_eq!(
        written(&mut s),
        [("Geschoss".to_owned(), "0.".to_owned(), ground)]
    );

    // The sheets of the walls above hang down over the edge of the floor, and a gable on top of them begins no storey.
    run(&mut s, "floor.create", json!({}));
    let below = s.elements().len();
    run(&mut s, "wall.above", json!({}));
    let gable = json!({"start": [0, 0, 5262], "end": [0, 5000, 5262], "height": 1500});
    run(&mut s, "wall.create", gable);
    let post = json!({"start": [2000, 2000, 2762], "end": [2000, 2000, 5000]});
    run(&mut s, "beam.create", post);
    let above = s.elements().len() - below;
    let expected = [("Geschoss 1", "0.", below), ("Geschoss 2", "2762.", above)];
    let expected = expected.map(|(name, foot, count)| (name.to_owned(), foot.to_owned(), count));
    assert_eq!(written(&mut s), expected);

    let mut again = Session::new(Arc::new(KernelGeometry));
    run(&mut again, "file.import_ifc", json!({"path": path}));
    assert!(again.elements().iter().all(|e| e.storey.is_empty()));
}

/// The numbers of the parts of some walls.
fn of_walls(session: &Session, numbers: &[u64]) -> Vec<u64> {
    let own = numbers
        .iter()
        .map(|number| wall(session, *number)["elements"].clone());
    let own = own.map(|own| serde_json::from_value::<Vec<u64>>(own).unwrap());
    own.flatten().collect()
}

/// The feet of walls and stairs, the undersides of joists, and loose timbers by the height of their origin
/// in the order they were drawn.
fn heights(session: &mut Session) -> BTreeMap<String, f64> {
    let places = places(session);
    let mut found = BTreeMap::new();
    let mut owned = BTreeSet::new();
    for one in session.constructions() {
        owned.extend(one.elements.iter().copied());
        let number = &one.params["number"];
        match one.kind {
            "walls" => {
                for wall in one.params["walls"].as_array().unwrap() {
                    let foot = wall["base"].as_f64().unwrap();
                    found.insert(format!("wall {}", wall["id"]), foot);
                }
            }
            "floor" => {
                let bottom = one.params["level"]["bottom"].as_f64().unwrap();
                found.insert(format!("floor {number}"), bottom);
            }
            "stair" => {
                let params = &one.params;
                found.insert(
                    format!("stair {number}"),
                    params["bottom"].as_f64().unwrap(),
                );
                found.insert(
                    format!("rise of stair {number}"),
                    params["height"].as_f64().unwrap(),
                );
            }
            _ => {}
        }
    }
    let loose = places.iter().filter(|(id, _)| !owned.contains(id));
    for (count, (_, place)) in loose.enumerate() {
        found.insert(format!("timber {}", count + 1), place.z);
    }
    found
}

/// Four walls of 2500 with a floor of 240 and a sheet of 22 on it, or without a floor, and what else each case
/// puts there. Then one of the heights changes. Named is every thing whose height is another one then.
/// - Walls stand on the sheets at 2762 or on the joists at 2740. When the sheet gets 40 thick, only the first
///   goes up, by 18.
/// - A floor hangs between walls of 5000. Higher walls leave it where it is, a higher foot takes it along.
/// - A wall stands right on another one, and a floor that comes under it puts it on its top.
/// - One that stood in the joists before stays there, and one that is given a height gets that and no other.
/// - A wall 78 over the floor, on nothing: a floor that comes up by 100 puts it on its top, at 2862.
/// - Two storeys with a stair between their floors: 100 at the bottom lifts the stair and leaves its height.
/// - Loose: a rail on the floor goes along. It stays if it touches a post that stands on the ground, or a wall
///   that does not go, or lies on two walls that do not go up by the same. A beam that is joined to a post
///   on the floor goes with it, although it ends 40 beside it.
#[test]
fn heights_and_places_say_what_stands_on_what() {
    type Step = (&'static str, Value);
    // What it is, how high the walls are, what else is there, what changes, and what is where then.
    type Case = (&'static str, i32, Vec<Step>, Step, Vec<(&'static str, f64)>);
    let line =
        |from: [i32; 3], to: [i32; 3]| json!({"start": from, "end": to, "build_up": "frame"});
    let inner = |z: i32| ("wall.create", line([1500, 2000, z], [6000, 2000, z]));
    let timber = |from: [i32; 3], to: [i32; 3]| {
        let size = json!({"start": from, "end": to, "width": 100, "height": 100});
        ("beam.create", size)
    };
    let floor = || ("floor.create", json!({"walls": [1, 2, 3, 4]}));
    let higher = |by: i32| {
        (
            "wall.edit",
            json!({"walls": [1, 2, 3, 4], "height": 2500 + by}),
        )
    };
    let rail = || timber([2000, 1000, 2762], [5000, 1000, 2762]);
    let cases: Vec<Case> = vec![
        (
            "on the joists and on the sheets",
            2500,
            vec![
                floor(),
                inner(2740),
                ("wall.create", line([1500, 3500, 2762], [6000, 3500, 2762])),
            ],
            ("floor.frame", json!({"above": "platte 40"})),
            vec![("wall 6", 2780.0)],
        ),
        (
            "a floor between higher walls",
            5000,
            vec![(
                "floor.create",
                json!({"walls": [1, 2, 3, 4], "height": 2500, "edge": "inside"}),
            )],
            ("wall.edit", json!({"walls": [1, 2, 3, 4], "height": 5100})),
            vec![],
        ),
        (
            "a floor between walls that go up",
            5000,
            vec![(
                "floor.create",
                json!({"walls": [1, 2, 3, 4], "height": 2500, "edge": "inside"}),
            )],
            ("wall.edit", json!({"walls": [1, 2, 3, 4], "base": 100})),
            vec![
                ("floor 1", 2600.0),
                ("wall 1", 100.0),
                ("wall 2", 100.0),
                ("wall 3", 100.0),
                ("wall 4", 100.0),
            ],
        ),
        (
            "a wall on a wall",
            2500,
            vec![("wall.create", line([0, 0, 2500], [8000, 0, 2500]))],
            higher(100),
            vec![("wall 5", 2600.0)],
        ),
        (
            "a floor that comes under a wall",
            2500,
            vec![("wall.create", line([0, 0, 2500], [8000, 0, 2500]))],
            floor(),
            vec![("floor 1", 2500.0), ("wall 5", 2762.0)],
        ),
        (
            "a wall that stood in the joists",
            2500,
            vec![floor(), inner(2600)],
            ("floor.frame", json!({"joist_height": 260})),
            vec![],
        ),
        (
            "a height that is given",
            2500,
            vec![floor(), inner(2762)],
            ("wall.edit", json!({"walls": [1, 5], "base": 50})),
            vec![("wall 1", 50.0), ("wall 5", 50.0), ("floor 1", 2550.0)],
        ),
        (
            "a floor that comes up to a wall",
            2500,
            vec![floor(), inner(2840)],
            higher(100),
            vec![("floor 1", 2600.0), ("wall 5", 2862.0)],
        ),
        (
            "a stair between two floors",
            2500,
            vec![
                floor(),
                ("wall.above", json!({})),
                ("floor.create", json!({"walls": [5, 6, 7, 8]})),
                (
                    "stair.create",
                    json!({"start": [1000, 1000, 2762], "to": [5000, 1000, 2762]}),
                ),
            ],
            higher(100),
            vec![
                ("floor 1", 2600.0),
                ("wall 5", 2862.0),
                ("wall 6", 2862.0),
                ("wall 7", 2862.0),
                ("wall 8", 2862.0),
                ("floor 2", 5362.0),
                ("stair 1", 2862.0),
            ],
        ),
        (
            "a rail on the floor",
            2500,
            vec![floor(), rail()],
            higher(100),
            vec![("floor 1", 2600.0), ("timber 1", 2862.0)],
        ),
        (
            "a rail that touches a post from the ground",
            2500,
            vec![
                floor(),
                timber([-500, 1000, 2762], [5000, 1000, 2762]),
                timber([-600, 1000, 0], [-600, 1000, 4000]),
            ],
            higher(100),
            vec![("floor 1", 2600.0)],
        ),
        (
            "a rail that touches the wall of a neighbour",
            2500,
            vec![
                floor(),
                timber([-500, 1000, 2762], [5000, 1000, 2762]),
                (
                    "wall.create",
                    json!({"start": [-500, 4000, 0], "end": [-500, -1000, 0], "height": 2862, "build_up": "frame"}),
                ),
            ],
            higher(100),
            vec![("floor 1", 2600.0)],
        ),
        (
            "a rail on two walls",
            2500,
            vec![
                (
                    "wall.edit",
                    json!({"walls": [3], "base": 500, "height": 2000}),
                ),
                timber([3000, -100, 2500], [3000, 5100, 2500]),
            ],
            higher(100),
            vec![],
        ),
        (
            "a beam that is joined to a post",
            2500,
            vec![
                floor(),
                timber([2000, 1000, 2762], [2000, 1000, 4000]),
                timber([2140, 1000, 3500], [5000, 1000, 3500]),
                ("joint.trim", json!({"guest": 2, "host": 1})),
            ],
            higher(100),
            vec![
                ("floor 1", 2600.0),
                ("timber 1", 2862.0),
                ("timber 2", 3600.0),
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for (case, height, setup, change, expected) in cases {
        let (mut s, _) = Fake::session();
        let mut loose: Vec<u64> = Vec::new();
        let mut act = |s: &mut Session, (id, mut params): Step| {
            let object = params.as_object_mut().unwrap();
            if let Some(walls) = object.remove("walls") {
                let walls: Vec<u64> = serde_json::from_value(walls).unwrap();
                object.insert("elements".into(), json!(of_walls(s, &walls)));
            }
            for role in ["guest", "host"] {
                if let Some(number) = object.get_mut(role) {
                    *number = json!(loose[number.as_u64().unwrap() as usize - 1]);
                }
            }
            let outcome = run(s, id, params);
            if id == "beam.create" {
                loose.push(made(&outcome, "element"));
            }
        };
        let corners = [
            [0, 0, 0],
            [8000, 0, 0],
            [8000, 5000, 0],
            [0, 5000, 0],
            [0, 0, 0],
        ];
        for ends in corners.windows(2) {
            let mut wall = line(ends[0], ends[1]);
            wall["height"] = json!(height);
            act(&mut s, ("wall.create", wall));
        }
        setup.into_iter().for_each(|step| act(&mut s, step));
        let before = heights(&mut s);
        act(&mut s, change);
        let mut changed = heights(&mut s);
        changed.retain(|name, z| before.get(name).is_none_or(|was| (was - *z).abs() > 1e-6));
        let expected: BTreeMap<String, f64> = expected
            .into_iter()
            .map(|(name, z)| (name.to_owned(), z))
            .collect();
        if changed != expected {
            wrong.push(format!("{case}: {changed:?}, not {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A floor lies on the wall that reaches highest, whichever of them changes and however far the others end below it. The four walls are
/// 2500 high and one inside, 2450, does not reach it. Named is where the floor lies after each step. What was drawn over it goes along,
/// and at the end everything is as it was.
#[test]
fn a_floor_lies_on_the_wall_that_reaches_highest() {
    let (mut s, _) = Fake::session();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    for k in 0..4 {
        let wall = json!({"start": corners[k], "end": corners[(k + 1) % 4]});
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
    let low =
        json!({"start": [4000, 0, 0], "end": [4000, 5000, 0], "height": 2400, "build_up": "inner"});
    run(&mut s, "wall.create", low);
    let first = of_walls(&s, &[1]);
    run(&mut s, "wall.above", json!({"elements": first}));
    let before = (drawn(&s), places(&mut s));
    let seen = |s: &mut Session| {
        let heights = heights(s);
        [heights["floor 1"], heights["wall 6"] - 262.0]
    };
    let edit = |s: &mut Session, wall: u64, height: u32, lift: bool| {
        let change = json!({"wall": wall, "height": height, "lift_above": lift});
        run(s, "wall.edit", change)
    };
    for (wall, height, bottom) in [
        (1, 2550, 2550.0),
        (3, 2800, 2800.0),
        (1, 2900, 2900.0),
        (1, 2500, 2800.0),
        (5, 2850, 2850.0),
        (5, 2400, 2800.0),
        (3, 2300, 2500.0),
        (3, 2500, 2500.0),
        (1, 2550, 2550.0),
        (1, 2500, 2500.0),
    ] {
        let outcome = edit(&mut s, wall, height, true);
        assert_eq!(seen(&mut s), [bottom; 2], "{wall} {height}: {outcome:?}");
    }
    assert_eq!((drawn(&s), places(&mut s)), before);

    // If nothing is to go along, the answer says how far it lies off, for the second wall as for the first.
    let far = "Bleibt auf der alten Höhe: Wand 6, Decke 1. Es liegt jetzt 200 zu tief. ";
    for wall in [1, 3] {
        let outcome = edit(&mut s, wall, 2700, false);
        assert!(says(&outcome, far), "{wall}: {outcome:?}");
        run(&mut s, "edit.undo", json!({}));
    }
}

/// The front lifts the floor by so much and is deleted then. Nothing comes down with that, but it is said how far the floor lies above
/// the others, once, and the check finds it, also if it lies on strips of 30. The next wall under it that gets another height gets it back, as deep as it lay on
/// them; or the line in the note does it.
#[test]
fn a_floor_comes_down_after_the_wall_that_lifted_it_is_deleted() {
    let cases = [
        (0.0, 2700.0, vec![(2650.0, 2650.0), (2750.0, 2750.0)]),
        (0.0, 2650.0, vec![(2700.0, 2700.0)]),
        (0.0, 2700.0, vec![(2500.0, 2600.0)]),
        (30.0, 2700.0, vec![(2750.0, 2780.0)]),
    ];
    for (strips, front, steps) in cases {
        let what = format!("{strips} {front}");
        let (mut s, _) = Fake::session();
        let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
        for k in 0..4 {
            let wall = json!({"start": corners[k], "end": corners[(k + 1) % 4], "height": 2600});
            run(&mut s, "wall.create", wall);
        }
        run(&mut s, "floor.create", json!({"height": 2600.0 + strips}));
        for k in 0..4 {
            let wall = json!({"start": corners[k], "end": corners[(k + 1) % 4], "on_floor": 1});
            run(&mut s, "wall.create", wall);
        }
        let seen = |s: &mut Session| {
            let heights = heights(s);
            [heights["floor 1"], heights["wall 6"] - 262.0]
        };
        run(&mut s, "wall.edit", json!({"wall": 1, "height": front}));
        assert_eq!(seen(&mut s), [front + strips; 2], "{what}");
        let outcome = run(&mut s, "wall.delete", json!({"wall": 1}));
        assert_eq!(seen(&mut s), [front + strips; 2], "{what}: deleted");
        let far = front - 2600.0;
        let far = format!("Decke 1 liegt jetzt {far} über ihrer höchsten Wand.");
        let is_told = |note: &Message| note.de.contains(" über ");
        let mut notes = outcome.notes.into_iter().filter(is_told);
        let note = notes.next().filter(|note| note.de.contains(&far));
        assert_eq!(notes.next().map(|note| note.de), None, "{what}: said once");
        let down = note.and_then(|note| note.next).expect(&what);
        run(&mut s, down.id, Value::Object(down.params));
        assert_eq!(seen(&mut s), [2600.0 + strips; 2], "{what}: at once");
        run(&mut s, "edit.undo", json!({}));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.frato");
        run(&mut s, "file.save", json!({"path": path}));
        run(&mut s, "file.open", json!({"path": path}));
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({"find": ["above"]})).value;
        let found = found["findings"].as_array().unwrap().iter();
        let found: Vec<&Value> = found.map(|own| &own["text"]["de"]).collect();
        let by = front + strips - 2600.0;
        let text = format!(
            "Decke 1 liegt auf keiner Wand mehr, bis zu {by} über Wand 2, Wand 3, Wand 4: Ihre Balken haben kein Auflager."
        );
        assert_eq!(found, [&json!(text)], "{what}");
        for (height, bottom) in steps {
            let outcome = run(&mut s, "wall.edit", json!({"wall": 3, "height": height}));
            assert_eq!(seen(&mut s), [bottom; 2], "{what} {height}: {outcome:?}");
        }
    }
}

/// Where every part has the origin of its frame.
fn places(session: &mut Session) -> BTreeMap<u64, DVec3> {
    session.wait_idle();
    let scene = session.scene();
    let items = scene.items.iter();
    items.map(|item| (item.id, item.frame.origin())).collect()
}

/// The numbers of all parts of the constructions of one kind.
fn parts_of(session: &Session, kind: &str) -> Vec<u64> {
    let all = session.constructions().into_iter();
    all.filter(|c| c.kind == kind)
        .flat_map(|c| c.elements)
        .collect()
}

/// The exit lies at 1000 + 14 × (630 - 2 × 2700/15) + 60 = 4840. Raising the floor by 100
/// takes 14 × 200/15 = 186.7 off the run; lowering it by 50 adds 93.3. A clearance of 60
/// puts an edge drawn at 4780 at 4840. An edge already at 4840 then lies too far away.
/// At 2710, 2733 and 2810 the offered opening rounds 4821.33, 4778.4 and 5241.25 up.
/// Add these remainders to 14 × 60/15 or 15 × 60/16 for the gap after lifting by 30.
/// Lowering 2810 by 0.6 instead adds 15 × 1.2/16, so the exit passes the edge by 0.375.
/// On a half turn with 16 rises each flight loses 7 × 200/16, in opposite directions.
#[test]
fn a_change_of_run_names_the_edge_that_the_stair_met() {
    #[derive(Debug, Clone, Copy)]
    enum Layout {
        Drawn(i32, i32),
        Turned,
        Offered,
        HalfTurn,
    }
    use Layout::*;
    let short = (
        "186.7 mm short of the edge of the opening",
        "186,7 mm vor dem Rand der Öffnung",
    );
    let moved = (
        "ends at another place",
        "endet also an einer anderen Stelle",
    );
    for (layout, top, steps, lift, (en, de)) in [
        (Drawn(4840, 0), 2700, 15, 100.0, short),
        (
            Drawn(4840, 0),
            2700,
            15,
            -50.0,
            ("93.3 mm into the floor", "93,3 mm in die Decke"),
        ),
        (Drawn(4780, 60), 2700, 15, 100.0, short),
        (Drawn(4840, 60), 2700, 15, 100.0, moved),
        (Turned, 2700, 15, 100.0, short),
        (Offered, 2710, 15, 30.0, ("56.7 mm short", "56,7 mm vor")),
        (Offered, 2733, 15, 30.0, ("56.6 mm short", "56,6 mm vor")),
        (Offered, 2810, 16, 30.0, ("57 mm short", "57 mm vor")),
        (Offered, 2810, 16, -0.6, ("0.4 mm into", "0,4 mm in die")),
        (
            HalfTurn,
            2700,
            16,
            100.0,
            ("3920 instead of 4095 now.", "3920 statt 4095."),
        ),
    ] {
        let what = format!("{layout:?}, {top}, {lift}");
        let mut s = Session::new(Arc::new(KernelGeometry));
        let angle = if matches!(layout, Turned) {
            23_f64.to_radians()
        } else {
            0.0
        };
        let (sin, cos) = angle.sin_cos();
        let at = |x: i32, y: i32| {
            let (x, y) = (f64::from(x), f64::from(y));
            [cos * x - sin * y, sin * x + cos * y, 0.0].map(|v| (v * 100.0).round() / 100.0)
        };
        let outline = [at(0, 0), at(8000, 0), at(8000, 7000), at(0, 7000)];
        let floor =
            json!({"outline": outline, "height": top - 262, "along": at(0, 7000), "spacing": 500});
        run(&mut s, "floor.create", floor);
        let mut stair =
            json!({"start": at(2000, 1000), "to": at(2000, 5000), "height": top, "steps": steps});
        if matches!(layout, HalfTurn) {
            stair["form"] = json!("half_landing");
            stair["turn"] = json!("right");
        }
        let made = run(&mut s, "stair.create", stair);
        let draw =
            |end, clear: i32| json!({"from": at(1500, 1200), "to": at(2500, end), "clear": clear});
        let opening = match layout {
            Drawn(end, clear) => draw(end, clear),
            Turned => draw(4840, 0),
            Offered | HalfTurn => {
                let mut lines = made.notes.into_iter().filter_map(|note| note.next);
                let line = lines.find(|line| line.id == "floor.opening").expect(&what);
                Value::Object(line.params)
            }
        };
        run(&mut s, "floor.opening", opening);
        let outcome = run(
            &mut s,
            "floor.edit",
            json!({"height": f64::from(top - 262) + lift}),
        );
        let note = outcome
            .notes
            .iter()
            .find(|n| n.en.contains(en) && n.de.contains(de));
        let note = note.unwrap_or_else(|| panic!("{what}: {:?}", outcome.notes));
        if !matches!(layout, Drawn(..)) {
            continue;
        }
        let run_now = if lift > 0.0 { "3593,3" } else { "3873,3" };
        assert!(
            note.de.contains(&format!("{run_now} statt 3780")),
            "{note:?}"
        );
        let keep = note.next.as_ref().unwrap();
        assert_eq!(keep.id, "stair.edit");
        assert_eq!(keep.params["run"].as_f64(), Some(3780.0));

        let dir = tempfile::tempdir_in(".").unwrap();
        let path = dir.path().join("stair.frato");
        run(&mut s, "file.save", json!({"path": path}));
        run(&mut s, "file.open", json!({"path": path}));
        s.wait_idle();
        run(&mut s, keep.id, Value::Object(keep.params.clone()));
        let check = run(&mut s, "model.check", json!({}));
        assert_eq!(check.value["findings"], json!([]), "{what}");
    }
}

/// A storey of 2500 with a floor of 262, walls of 1000 on it and a roof; a stair of 2762, which is 15 rises (184,
/// the nearest to 180). On the floor stands a post that nobody but the carpenter knows, with a purlin on it, and
/// under the joists lies a beam. 100 more in the ground floor lift all that stands on it by as much. The
/// stair goes up 2862 then, in 16 rises of 178.9; by the step rule its run of 14 x (630 - 2 x 184.13) becomes
/// 15 x (630 - 2 x 178.875), and the line that keeps the old one is offered.
#[test]
fn what_stands_on_a_storey_goes_up_with_it() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    let ground: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
    run(&mut s, "floor.create", json!({}));
    run(&mut s, "wall.above", json!({"height": 1000}));
    let all: Vec<u64> = s.elements().iter().map(|e| e.id).collect();
    run(&mut s, "roof.create", json!({"elements": all}));
    let ties = json!({"collar_ties": true, "collar_height": 4700});
    run(&mut s, "roof.frame", ties);
    for opening in [json!({"side": 1}), json!({"side": 3, "kind": "chimney"})] {
        run(&mut s, "roof.opening", opening);
    }
    let dormer = json!({"side": 1, "position": 700, "height": 700, "width": 1600});
    run(&mut s, "roof.dormer", dormer);
    let roof = parts_of(&s, "roof");
    let up = json!({"start": [7000, 400, 0], "to": [7000, 4000, 0]});
    run(&mut s, "stair.create", up);
    let hole = json!({"from": [6500, 900, 0], "to": [7500, 4550, 0], "kind": "stairs", "clear": 0});
    run(&mut s, "floor.opening", hole);
    let post = beam(
        &mut s,
        [6000.0, 1200.0, 2762.0],
        [6000.0, 1200.0, 3700.0],
        120.0,
        120.0,
    );
    let purlin = beam(
        &mut s,
        [5400.0, 1200.0, 3700.0],
        [6400.0, 1200.0, 3700.0],
        120.0,
        120.0,
    );
    let below = beam(
        &mut s,
        [500.0, 2000.0, 2260.0],
        [3500.0, 2000.0, 2260.0],
        160.0,
        240.0,
    );
    let before = (drawn(&s), places(&mut s));
    let check = |s: &mut Session| {
        let found = run(s, "model.check", json!({})).value;
        let found = found["findings"].as_array().unwrap().iter();
        found.map(|one| one["kind"].clone()).collect::<Vec<Value>>()
    };
    let clashes = check(&mut s);

    let is_ground = |id: &u64| ground.contains(id) || *id == below;
    let steps = |s: &mut Session, stair: &[u64]| {
        let now = places(s);
        let is_known = |id: &&u64| before.1.contains_key(id) && !stair.contains(id);
        let ids: Vec<u64> = now.keys().filter(is_known).copied().collect();
        let steps = ids.into_iter().map(|id| (id, now[&id] - before.1[&id]));
        steps.collect::<BTreeMap<u64, DVec3>>()
    };
    let stair = parts_of(&s, "stair");
    let higher = json!({"elements": ground, "height": 2600});
    let outcome = run(&mut s, "wall.edit", higher.clone());
    let moved = steps(&mut s, &stair);
    assert!(moved.contains_key(&post) && moved.contains_key(&purlin));
    for (id, step) in moved.iter().filter(|(id, _)| !is_ground(id)) {
        assert!(step.distance(DVec3::Z * 100.0) < 1e-6, "{id}: {step:?}");
    }
    assert_eq!(moved[&below], DVec3::ZERO);
    // With what lies around its openings.
    assert_eq!(parts_of(&s, "roof"), roof);
    assert!(roof.iter().all(|id| moved.contains_key(id)));
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    let stays =
        format!("Einzelne Hölzer, die nicht nur darauf stehen, bleiben, wo sie sind: #{below}.");
    assert_eq!(
        notes,
        [
            stays.as_str(),
            "Um 100 mit angehoben: Wand 6, Wand 7, Wand 8, Wand 9, Wand 10, Decke 1, Dach 1, 2 einzelne Hölzer.",
            "Treppe 1 geht jetzt 2862 hoch, mit 16 statt 15 Steigungen von 178,9. Die Lauflänge ist jetzt 4083,8 statt 3664,3, die Treppe endet also an einer anderen Stelle. Mit „treppendaten 1 lauflänge=3664,3“ bleibt es bei 3664,3.",
        ]
    );
    assert_eq!(outcome.value["lifted"].as_array().unwrap().len(), 9);
    assert_eq!(check(&mut s), clashes);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!((drawn(&s), places(&mut s)), before);

    // Not if the walls are moved by hand, but it is named, the post and the purlin too; what is chosen as well
    // goes along. The stair ends 100 under the floor then. A rail on the floor stays with the column in the
    // opening of the stair that it is held by. A board in that opening ends up where the top of the floor was,
    // and has not stayed there.
    let rail = ([5000.0, 3000.0, 2762.0], [6600.0, 3000.0, 2762.0]);
    let rail = beam(&mut s, rail.0, rail.1, 120.0, 120.0);
    let column = ([6600.0, 3000.0, 0.0], [6600.0, 3000.0, 3600.0]);
    beam(&mut s, column.0, column.1, 120.0, 120.0);
    let board = ([6800.0, 4400.0, 2662.0], [7300.0, 4400.0, 2662.0]);
    let board = beam(&mut s, board.0, board.1, 120.0, 60.0);
    let storey = |s: &Session| -> Vec<u64> {
        let above = ["roof", "floor"].map(|kind| parts_of(s, kind)).concat();
        let upper = of_walls(s, &[6, 7, 8, 9, 10]);
        ground.iter().chain(&above).chain(&upper).copied().collect()
    };
    let timbers = format!("#{post}, #{purlin}, #{rail}");
    let upper = "Wand 6, Wand 7, Wand 8, Wand 9, Wand 10, Decke 1, Dach 1";
    let loose = vec![post, purlin, rail, board];
    let whole = [storey(&s), loose, stair.clone()].concat();
    let cases = [
        // The inner wall carries the floor no more, so its joist goes.
        (
            ground.clone(),
            vec![
                format!("Bleibt auf der alten Höhe: {upper}, {timbers}."),
                "Die Balken von Decke 1 folgen den Wänden: 1 Teil neu, 1 entfernt.".to_owned(),
            ],
        ),
        (
            storey(&s),
            vec![format!("Bleibt auf der alten Höhe: {timbers}."), "Treppe 1 endet 100 mm unter der Oberkante von Decke 1. „treppendaten treppe=1 geschosshöhe=2862“ gleicht das aus.".to_owned()],
        ),
        (whole, vec![]),
    ];
    for (chosen, expected) in cases {
        let up = json!({"elements": chosen, "by": [0, 0, 100]});
        let outcome = run(&mut s, "modify.move", up);
        let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
        assert_eq!(notes, expected);
        run(&mut s, "edit.undo", json!({}));
    }

    // Only if that is wanted. The walls below stand 100 up into the edge of the floor then, so the outer layers end 100
    // higher than before.
    let mut alone = higher;
    alone["lift_above"] = json!(false);
    let outcome = run(&mut s, "wall.edit", alone);
    assert!(
        says(&outcome, "Bleibt auf der alten Höhe: Wand 6, "),
        "{outcome:?}"
    );
    let moved = steps(&mut s, &[]);
    let stayed = moved.iter().filter(|(id, _)| !is_ground(id));
    let own = of_walls(&s, &[6, 7, 8, 9]);
    let all = s.elements().into_iter();
    let outer = all.filter(|e| own.contains(&e.id) && is_outer(&e.name));
    let outer: BTreeSet<u64> = outer.map(|e| e.id).collect();
    let elements = s.elements();
    let rails = elements.iter().filter(|e| e.name == "Riegel");
    let rails: BTreeSet<u64> = rails.map(|e| e.id).collect();
    for (id, step) in stayed.clone() {
        // The wood behind a joint of the outer sheets goes with it, that behind an inner one stays. In a gable it
        // begins further in.
        let is_behind = rails.contains(id) && step.z != 0.0;
        if outer.contains(id) || is_behind {
            assert!((step.z - 100.0).abs() < 1e-6, "{id}: {step:?}");
        } else {
            assert_eq!(*step, DVec3::ZERO, "{id}");
        }
    }
    run(&mut s, "edit.undo", json!({}));

    // A floor lies on the highest of its walls.
    let outcome = run(&mut s, "wall.edit", json!({"wall": 1, "height": 2400}));
    assert!(
        says(
            &outcome,
            "Decke 1 liegt bis zu 100 über Wand 1: Dort haben die Balken kein Auflager."
        ),
        "{outcome:?}"
    );
    assert_eq!(wall(&s, 6)["base"], 2762.0);
    run(&mut s, "edit.undo", json!({}));

    // Lower joists: what lies on them comes down, by 40.
    let outcome = run(&mut s, "floor.frame", json!({"joist_height": 200}));
    assert!(
        says(&outcome, "Um 40 mit abgesenkt: Wand 6, "),
        "{outcome:?}"
    );
    assert!((places(&mut s)[&post] - before.1[&post]).distance(DVec3::Z * -40.0) < 1e-6);

    // A wall can be told on which floor it stands.
    let new = json!({"start": [6000, 5000, 0], "end": [6000, 0, 0], "on_floor": 1});
    let new = made(&run(&mut s, "wall.create", new), "wall");
    assert_eq!(wall(&s, new)["base"], 2722.0);
    for more in [json!({"on_floor": 2}), json!({"on_floor": 1, "base": 0})] {
        let mut change = more;
        change["wall"] = json!(new);
        run_err(&mut s, "wall.edit", change);
    }
}

/// Four walls of 2650 with a floor on them; what is said of it at the change, and what the check finds afterwards. The floor goes
/// up with a wall by itself.
#[test]
fn a_floor_above_a_lowered_wall_is_told() {
    let edit = |wall: u32, name: &str, value: Value| {
        let mut params = json!({"wall": wall});
        params[name] = value;
        params
    };
    let height = |wall: u32, height: f64| edit(wall, "height", json!(height));
    let says = |by: u32, wall: u32, way: &str| {
        format!(
            "Decke 1 liegt bis zu {by} über Wand {wall}: Dort haben die Balken kein Auflager. „wanddaten wand={wall} {way}“ \
             bringt die Wand wieder darunter."
        )
    };
    let sloping = || says(65, 1, "oberkante=waagerecht höhe=2650");
    let lifted = || [2, 3, 4].map(|wall| says(50, wall, "höhe=2700 anheben=nein"));
    let cases = [
        (
            vec![edit(1, "heights", json!("2650; 2585"))],
            vec![sloping()],
            vec![sloping()],
        ),
        // Another name moves nothing, so it is not told again.
        (
            vec![height(1, 2350.0), edit(1, "name", json!("Küche"))],
            vec![says(300, 1, "höhe=2650")],
            vec![says(300, 1, "höhe=2650").replace("Wand 1:", "Küche:")],
        ),
        // What ends further below is a wall of half height. Up to 3 there may be a shim.
        (
            vec![height(1, 2349.0)],
            vec![says(301, 1, "höhe=2650")],
            vec![],
        ),
        (vec![height(1, 2647.0)], vec![], vec![]),
        // Up with the wall.
        (
            vec![height(1, 2700.0)],
            lifted().to_vec(),
            lifted().to_vec(),
        ),
    ];
    for (changes, notes, findings) in cases {
        let (mut s, _) = Fake::session();
        let corners = [[0, 0, 0], [10_000, 0, 0], [10_000, 7000, 0], [0, 7000, 0]];
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let wall = json!({"start": from, "end": to, "height": 2650});
            run(&mut s, "wall.create", wall);
        }
        run(&mut s, "floor.create", json!({}));
        let mut told = Vec::new();
        let mut ways = Vec::new();
        for change in &changes {
            let said = run(&mut s, "wall.edit", change.clone()).notes.into_iter();
            for note in said.filter(|note| note.de.contains("kein Auflager")) {
                told.push(note.de);
                ways.extend(note.next);
            }
        }
        assert_eq!(told, notes, "{changes:?}");
        let find = |s: &mut Session| -> Vec<String> {
            s.wait_idle();
            let found = run(s, "model.check", json!({"find": ["above"]})).value;
            let found = found["findings"].as_array().unwrap().iter();
            found
                .map(|own| own["text"]["de"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(find(&mut s), findings, "{changes:?}");
        // What the notes offer mends it.
        for way in ways {
            run(&mut s, way.id, Value::Object(way.params));
        }
        assert_eq!(find(&mut s), Vec::<String>::new(), "{changes:?}");
    }
}

/// The wall ends at 2500, the joists begin at 2600. Sawing 60 off the packing leaves
/// the same 40 on the wall as drawing a plate of 40 in the first place.
#[test]
fn only_the_wood_left_over_the_wall_carries_the_floor() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let walls = json!({"height": 2600, "layers": "studs 160"});
    house::around(&mut s, [0, 0], [4000, 3500], 0, &walls);
    run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
    run(&mut s, "wall.edit", json!({"wall": 1, "height": 2500}));
    let warnings = |s: &mut Session| {
        s.wait_idle();
        let found = run(s, "model.check", json!({"find": ["above"]}));
        found.value["counts"]["warning"].as_u64().unwrap()
    };
    let plate = |s: &mut Session, end, height| {
        beam(
            s,
            [0.0, -160.0, 2500.0],
            [end, -160.0, 2500.0],
            160.0,
            height,
        )
    };
    let bare = warnings(&mut s);
    let id = plate(&mut s, 4000.0, 100.0);
    let full = warnings(&mut s);
    let cut =
        json!({"elements": [id], "point": [0, 0, 2540], "normal": [0, 0, 1], "keep": [0, 0, 2500]});
    run(&mut s, "joint.plane_cut", cut);
    let sawn = warnings(&mut s);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plate.frato");
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    let opened = warnings(&mut s);
    run(&mut s, "edit.delete", json!({"elements": [id]}));
    let short = plate(&mut s, 4000.0, 40.0);
    assert_eq!(
        [bare, full, sawn, opened, warnings(&mut s)],
        [1, 0, 1, 1, 1]
    );
    run(&mut s, "edit.delete", json!({"elements": [short]}));

    // The plate projects 200 past the wall. At 3999 there is still 1 mm of
    // bearing, at 4000 none, even though the far end is still 100 deep.
    let id = plate(&mut s, 4200.0, 100.0);
    for (side, at, length, expected) in [
        ("top", 4000, 100, 0),
        ("top", 0, 3999, 0),
        ("top", 0, 4000, 1),
        ("bottom", 0, 4000, 1),
    ] {
        recess(
            &mut s,
            id,
            json!({"side": side, "at": at, "length": length, "depth": 60}),
        );
        let (_, corners) = wood(&mut s, id);
        let edge = if side == "top" {
            [2540, 2600]
        } else {
            [2500, 2560]
        };
        for z in edge {
            assert!(
                corners.contains(&[(at + length) * 100, 0, z * 100]),
                "{corners:?}"
            );
        }
        assert_eq!(warnings(&mut s), expected, "{side} {at} + {length}");
        run(&mut s, "edit.undo", json!({}));
    }
}

/// Four walls of 2500 with a floor on them, and one of another height across the house in the middle. What the check says of that: only
/// where joists end over it do they lack a bearing. A girder or a plate on it carries them, and a line that would run it into a
/// girder is not offered.
#[test]
fn a_lower_wall_inside_is_a_partition_unless_joists_end_over_it() {
    let passed = |by: u32, rest: &str| {
        format!(
            "Wand 5 endet {by} unter Decke 1 und trägt sie nicht. Bei einer Trennwand ist das richtig{rest}."
        )
    };
    let line = "; soll sie tragen: „wanddaten wand=5 höhe=2500“";
    let girder = |height: u32| {
        json!({"from": [0, 3000, 0], "to": [8000, 3000, 0], "place": "under", "width": 100,
            "height": height})
    };
    let along = |height: u32| {
        json!({"from": [4060, 0, 0], "to": [4060, 6000, 0], "place": "under", "width": 100,
            "height": height})
    };
    let plate =
        json!({"start": [4060, 200, 2420], "end": [4060, 5800, 2420], "width": 100, "height": 80});
    let cases = [
        ("a joint for settling", 2480.0, false, None, None),
        (
            "a partition",
            2435.0,
            false,
            None,
            Some(("hint", passed(65, line))),
        ),
        (
            "the most",
            2200.0,
            false,
            None,
            Some(("hint", passed(300, line))),
        ),
        ("half height", 2199.0, false, None, None),
        (
            "joists in pieces",
            2470.0,
            true,
            None,
            Some((
                "warning",
                "Decke 1 liegt bis zu 30 über Wand 5: Dort haben die Balken kein Auflager. \
                 „wanddaten wand=5 höhe=2500 anheben=nein“ bringt die Wand wieder darunter."
                    .to_owned(),
            )),
        ),
        (
            "a girder across it",
            2260.0,
            false,
            Some(("floor.girder", girder(240))),
            None,
        ),
        (
            "a girder along it",
            2260.0,
            false,
            Some(("floor.girder", along(240))),
            None,
        ),
        ("a plate", 2420.0, false, Some(("beam.create", plate)), None),
        (
            "a girder above it",
            2220.0,
            false,
            Some(("floor.girder", girder(240))),
            Some(("hint", passed(280, ""))),
        ),
    ];
    for (case, height, is_split, thing, expected) in cases {
        let (mut s, _) = Fake::session();
        let corners = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let wall = json!({"start": from, "end": to, "height": 2500});
            run(&mut s, "wall.create", wall);
        }
        let inner = json!({"start": [4000, 0, 0], "end": [4000, 6000, 0], "height": height, "layers": "ständer 120"});
        run(&mut s, "wall.create", inner);
        // Square to a girder.
        let is_across = case.starts_with("a girder") && !case.contains("along it");
        let joists = if is_across { [0, 1, 0] } else { [1, 0, 0] };
        let floor = json!({"height": 2500, "along": joists});
        run(&mut s, "floor.create", floor);
        if is_split {
            run(&mut s, "floor.frame", json!({"split": true}));
        }
        if let Some((id, params)) = thing {
            run(&mut s, id, params);
        }
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({"find": ["above"]})).value;
        let found = found["findings"].as_array().unwrap().iter();
        let found = found.map(|own| [&own["severity"], &own["text"]["de"]]);
        let found: Vec<[&Value; 2]> = found.collect();
        let found = json!(found);
        let expected: Vec<(&str, String)> = expected.into_iter().collect();
        assert_eq!(found, json!(expected), "{case}");
    }
}

/// The front of the ground floor goes 300 in, and with it the walls that end there: 4700 long instead of 5000. The
/// floor and the wall above it stay, and the answer says how they come along. Then the upper storey stands on
/// the lower one again. It is the same with a roof right on the walls; that one has been told to do without
/// rafters under 1000, and does not say so again when it only goes up with the walls. What was moved along by
/// hand is not named.
#[test]
fn what_stays_over_a_wall_that_moves_is_named_with_what_brings_it_along() {
    let texts = |outcome: &Outcome| -> Vec<String> {
        outcome.notes.iter().map(|note| note.de.clone()).collect()
    };
    let clashes = |s: &mut Session| {
        s.wait_idle();
        run(s, "model.check", json!({})).value["findings"].clone()
    };
    let inwards = json!({"wall": 1, "start": [0, 300, 0], "end": [8000, 300, 0]});
    let neighbours = |numbers: [u64; 3]| {
        let names = numbers.map(|number| format!("Wand {number} (4700 lang statt 5000)"));
        format!("Die Nachbarn gehen mit: {}.", names.join(", "))
    };

    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    run(&mut s, "floor.create", json!({}));
    // The gable wall goes 500 in, under the open floor: that gets a joist over it, though its outline stays. One sentence
    // says both. The two joists beyond it have lost the walls at their ends, which the others still have.
    let gable = json!({"wall": 2, "start": [7500, 0, 0], "end": [7500, 5000, 0]});
    let outcome = run(&mut s, "wall.edit", gable);
    let above = "Über Wand 2 bleibt, wo es war: Decke 1 (nur der Umriss; ihre Balken folgen den Wänden: 1 Teil neu, 0 entfernt). Zum Nachziehen: „nachziehen wand=2“.";
    let along =
        "Die Nachbarn gehen mit: Wand 1 (7500 lang statt 8000), Wand 3 (7500 lang statt 8000).";
    let bare = "2 Balken liegen weniger als 40 mm auf der Wand auf und brauchen je einen Balkenschuh: 0 mm bei 8125; 8310. Gemessen ist von der ersten Kante bis Balkenmitte.";
    assert_eq!(texts(&outcome), [above, along, bare]);
    // Once more: now the floor has a joist over it, and that goes along.
    let gable = json!({"wall": 2, "start": [7450, 0, 0], "end": [7450, 5000, 0]});
    let outcome = run(&mut s, "wall.edit", gable);
    let above = "Über Wand 2 bleibt, wo es war: Decke 1 (nur der Umriss; ihre Balken folgen den Wänden: 0 Teile neu, 0 entfernt, 1 verschoben oder anders lang). Zum Nachziehen: „nachziehen wand=2“.";
    assert_eq!(texts(&outcome)[0], above);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "wall.above", json!({}));
    let outcome = run(&mut s, "wall.edit", inwards.clone());
    let above =
        "Über Wand 1 bleibt, wo es war: Decke 1, Wand 6. Zum Nachziehen: „nachziehen wand=1“.";
    assert_eq!(texts(&outcome), [above, &neighbours([2, 4, 5])]);
    run(
        &mut s,
        "floor.edit",
        json!({"floor": 1, "from_walls": true}),
    );
    let mut upper = inwards.clone();
    upper["wall"] = json!(6);
    let outcome = run(&mut s, "wall.edit", upper);
    assert_eq!(texts(&outcome), [neighbours([7, 9, 10])]);
    for below in 1..=5 {
        let (lower, upper) = (wall(&s, below), wall(&s, below + 5));
        assert_eq!(
            [&upper["start"], &upper["end"]],
            [&lower["start"], &lower["end"]]
        );
    }
    assert_eq!(clashes(&mut s), json!([]));

    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    run(&mut s, "roof.create", json!({"shape": "hip"}));
    let outcome = run(&mut s, "roof.frame", json!({"shortest": 1000}));
    assert!(says(&outcome, "Sparren unter 1000 mm"), "{outcome:?}");
    let outcome = run(&mut s, "wall.edit", inwards);
    let above = "Über Wand 1 bleibt, wo es war: Dach 1. Zum Nachziehen: „nachziehen wand=1“.";
    assert_eq!(texts(&outcome), [above, &neighbours([2, 4, 5])]);
    run(&mut s, "roof.edit", json!({"from_walls": true}));
    assert_eq!(clashes(&mut s), json!([]));
    let higher = json!({"elements": of_walls(&s, &[1, 2, 3, 4, 5]), "height": 2600});
    let outcome = run(&mut s, "wall.edit", higher);
    assert_eq!(texts(&outcome), ["Um 100 mit angehoben: Dach 1."]);

    // The floor goes along by hand. The wall on it is half as long as the one below, so that the ends of that
    // one are none for it, but its distance is. The roof is further up. If the wall goes along as well, nothing stays.
    let (mut s, _) = Fake::session();
    house(&mut s);
    run(&mut s, "floor.create", json!({}));
    let half = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "on_floor": 1});
    run(&mut s, "wall.create", half);
    let outline = json!([
        [-160, -160, 0],
        [8160, -160, 0],
        [8160, 5160, 0],
        [-160, 5160, 0]
    ]);
    let roof = |height: f64| json!({"outline": outline, "height": height, "shape": "gable"});
    run(&mut s, "roof.create", roof(8000.0));
    let along = neighbours([2, 4, 5]);
    let above =
        "Über Wand 1 bleibt, wo es war: Wand 6. Zum Nachziehen: „nachziehen wand=1“.".to_owned();
    let cases = [
        (vec![1], vec![above, along.clone()]),
        (vec![1, 6], vec![along]),
    ];
    for (moved, notes) in cases {
        let all = [of_walls(&s, &moved), parts_of(&s, "floor")].concat();
        let by = json!({"elements": all, "by": [0, 300, 0]});
        assert_eq!(texts(&run(&mut s, "modify.move", by)), notes);
        run(&mut s, "edit.undo", json!({}));
    }
    // Nor if the whole house goes up, with a stair on the floor.
    let stair = json!({"start": [1000, 1000, 2762], "to": [5000, 1000, 2762], "height": 2800});
    run(&mut s, "stair.create", stair);
    run(&mut s, "edit.select", json!({"mode": "all"}));
    let up = json!({"by": [0, 0, 100]});
    assert!(texts(&run(&mut s, "modify.move", up)).is_empty());

    // A wall that goes up into the gable carries the roof as well.
    let (mut s, _) = Fake::session();
    house(&mut s);
    run(&mut s, "roof.create", roof(2500.0));
    let gable = json!({"wall": 4, "heights": "2500; 4000; 2500"});
    run(&mut s, "wall.edit", gable);
    let out = json!({"wall": 4, "start": [-300, 5000, 0], "end": [-300, 0, 0]});
    let outcome = run(&mut s, "wall.edit", out);
    let notes = [
        "Über Wand 4 bleibt, wo es war: Dach 1. Zum Nachziehen: „nachziehen wand=4“.",
        "Die Nachbarn gehen mit: Wand 1 (8300 lang statt 8000), Wand 3 (8300 lang statt 8000).",
    ];
    assert_eq!(texts(&outcome), notes);
}

/// Two storeys with a floor on the lower one. Walls that are chosen from the lower storey are what is left of a
/// choice made before: the roof lies on the upper walls, at 2762 + 2500, as without a choice. Named by their
/// numbers they are meant, and the roof stands on their floor, with a word of what it runs into. The same
/// if the upper storey covers half of the house, but not if it juts out by 300. Of two storeys above, the
/// roof takes the upper one, at 2 * 2762 + 2500. Two gables that stand on the floor are no storey, and
/// neither is a higher house beside this one.
#[test]
fn a_roof_goes_on_the_top_storey_unless_the_walls_below_are_named() {
    let on_top = "Auf den gewählten Wänden steht noch ein Geschoss, deshalb liegt das Dach auf dem obersten.";
    let runs_in = "Auf diesen Wänden steht noch ein Geschoss, das Dach stößt hinein.";
    let ground = [1, 2, 3, 4, 5];
    for (upper, chosen, named, plate, says_so) in [
        ("whole", &[][..], &[][..], 5262.0, ""),
        ("whole", &ground[..], &[], 5262.0, on_top),
        ("whole", &[2], &[], 5262.0, on_top),
        ("whole", &[2], &ground, 2762.0, runs_in),
        ("half", &ground, &[], 2762.0, runs_in),
        ("jutting", &ground, &[], 5262.0, on_top),
        ("two", &ground, &[], 8024.0, on_top),
        ("gables", &ground, &[], 2762.0, ""),
        ("beside", &ground, &[], 2762.0, ""),
    ] {
        let (mut s, _) = Fake::session();
        house(&mut s);
        run(&mut s, "floor.create", json!({}));
        match upper {
            "whole" => {
                run(&mut s, "wall.above", json!({}));
            }
            "two" => {
                run(&mut s, "wall.above", json!({}));
                let second = of_walls(&s, &[6, 7, 8, 9, 10]);
                run(&mut s, "floor.create", json!({"elements": second}));
                run(&mut s, "wall.above", json!({}));
            }
            "gables" => {
                let gables = of_walls(&s, &[2, 4]);
                run(&mut s, "wall.above", json!({"elements": gables}));
            }
            _ => {
                let (from, to) = match upper {
                    "half" => ([0, 0], [4000, 5000]),
                    "jutting" => ([-300, -300], [8300, 5300]),
                    _ => ([20000, 0], [24000, 5000]),
                };
                let corners = [from, [to[0], from[1]], to, [from[0], to[1]]];
                for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                    let mut wall =
                        json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]});
                    match upper {
                        "beside" => wall["height"] = json!(4000),
                        _ => wall["on_floor"] = json!(1),
                    }
                    run(&mut s, "wall.create", wall);
                }
            }
        }
        let choice = match of_walls(&s, chosen) {
            ids if ids.is_empty() => json!({"mode": "none"}),
            ids => json!({"elements": ids, "mode": "replace"}),
        };
        run(&mut s, "edit.select", choice);
        let mut params = json!({});
        if !named.is_empty() {
            params["elements"] = json!(of_walls(&s, named));
        }
        let outcome = run(&mut s, "roof.create", params);
        let case = format!("{upper} {chosen:?} {named:?}: {:?}", outcome.notes);
        let about = outcome
            .notes
            .iter()
            .filter(|note| note.de.contains("noch ein Geschoss"));
        let about: Vec<&str> = about.map(|note| note.de.as_str()).collect();
        assert_eq!(about.len(), usize::from(!says_so.is_empty()), "{case}");
        assert!(about.iter().all(|note| note.starts_with(says_so)), "{case}");
        let mut roofs = s.constructions().into_iter().filter(|c| c.kind == "roof");
        let sides = roofs.next().unwrap().params["sides"].clone();
        let levels = sides
            .as_array()
            .unwrap()
            .iter()
            .map(|side| side["level"].clone());
        assert_eq!(
            levels.collect::<Vec<_>>(),
            vec![json!({"wall": plate}); 4],
            "{case}"
        );
    }
}

/// The storey begins at 2762 on a floor of 240 + 22. The layers outside the studs of its outer walls begin at
/// 2500 instead, where those of the walls below end: battens of 2762, also under a door. The inner wall has a
/// layer there as well, but the floor lies under it. Joists of 200 bring the foot down to 2722, and the
/// layers still begin at 2500. With a gap of 10 they begin at 2510, and by the usual rule at the foot.
#[test]
fn the_outer_layers_cover_the_edge_of_the_floor() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s);
    run(&mut s, "floor.create", json!({}));
    // Nobody asks for it.
    let outcome = run(&mut s, "wall.above", json!({"openings": true}));
    assert_eq!(outcome.notes, []);
    let door = json!({"wall": 8, "position": 3000, "kind": "door"});
    run(&mut s, "wall.opening", door);
    let lowest_of = |s: &mut Session, numbers: &[u64]| -> Vec<f64> {
        let places = places(s);
        let lowest = |number: &u64| {
            let own = of_walls(s, &[*number]);
            let own = own.iter().map(|id| places[id].z);
            (own.fold(f64::MAX, f64::min) * 1e3).round() / 1e3
        };
        numbers.iter().map(lowest).collect()
    };
    let lowest = |s: &mut Session| lowest_of(s, &[1, 6, 7, 8, 9, 10]);
    assert_eq!(
        lowest(&mut s),
        [0.0, 2500.0, 2500.0, 2500.0, 2500.0, 2762.0]
    );
    let battens = |number| {
        let parts = parts(&s, number).into_iter();
        let battens = parts.filter_map(|part| {
            let length = part.strip_prefix("Konterlatte ")?.split(' ').next()?;
            length.parse::<f64>().ok()
        });
        battens.fold(0.0, f64::max)
    };
    assert_eq!([battens(1), battens(6)], [2500.0, 2762.0]);
    let found = run(&mut s, "model.check", json!({}));
    assert_eq!(found.value["findings"], json!([]));

    run(&mut s, "floor.frame", json!({"joist_height": 200}));
    assert_eq!(
        lowest(&mut s),
        [0.0, 2500.0, 2500.0, 2500.0, 2500.0, 2722.0]
    );
    run(&mut s, "wall.frame", json!({"outer_below": -10}));
    assert_eq!(
        lowest(&mut s),
        [0.0, 2510.0, 2510.0, 2510.0, 2510.0, 2722.0]
    );
    let usual = json!({"over_floor": false, "outer_below": 0});
    run(&mut s, "wall.frame", usual);
    assert_eq!(
        lowest(&mut s),
        [0.0, 2722.0, 2722.0, 2722.0, 2722.0, 2722.0]
    );
    let by_length = json!({"wall": 6, "outer_below": 30});
    run(&mut s, "wall.frame", by_length);
    assert_eq!(
        lowest(&mut s),
        [0.0, 2692.0, 2722.0, 2722.0, 2722.0, 2722.0]
    );

    // In a corner that goes into the house the floor lies outside of a short wall for 175 of its 1000.
    let (mut s, _) = Fake::session();
    let ring = [
        [0, 0],
        [8000, 0],
        [8000, 5000],
        [7000, 5000],
        [7000, 6000],
        [0, 6000],
    ];
    for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let ends = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0]});
        run(&mut s, "wall.create", ends);
    }
    run(&mut s, "floor.create", json!({}));
    let outcome = run(&mut s, "wall.above", json!({}));
    assert_eq!(outcome.notes, []);
    assert_eq!(lowest_of(&mut s, &[7, 8, 9, 10, 11, 12]), [2500.0; 6]);
}

/// A gable on the floor, under a roof that lies on it, meets no wall there. Its outer layers end at the corners of the house
/// where those of the storey below do, seen from the side: the studs 175 outside of the lines, the sheet by its
/// thickness further and the battens of 40 by theirs. The sheet of the eaves walls counts where it is another.
#[test]
fn the_layers_of_a_gable_end_in_line_with_the_storey_below() {
    let layers = |sheet: u32| format!("platte 15; ständer 160; platte {sheet}; konterlattung 40");
    for (gable, eaves, sheet, battens) in [(15, 15, 190.0, 230.0), (15, 60, 235.0, 275.0)] {
        let (mut s, _) = Fake::session();
        let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
        for (index, start) in corners.iter().enumerate() {
            let own = layers(if index % 2 == 0 { eaves } else { gable });
            let end = corners[(index + 1) % 4];
            let wall = json!({"start": start, "end": end, "layers": own, "language": "de"});
            run(&mut s, "wall.create", wall);
        }
        run(&mut s, "floor.create", json!({}));
        run(&mut s, "roof.create", json!({"gables": "2;4"}));
        let outcome = run(&mut s, "wall.above", json!({}));
        assert_eq!(numbers(&outcome), [5, 6]);
        for storey in [[1, 2, 3, 4].as_slice(), &[5], &[6]] {
            for (name, reach) in [("Beplankung außen", sheet), ("Konterlatte", battens)] {
                let own = of_walls(&s, storey);
                let all = s.elements().into_iter();
                let own = all.filter(|e| own.contains(&e.id) && e.name.starts_with(name));
                let ends = own.map(|e| s.place(e.id).unwrap());
                let (low, high) = ends.fold((f64::MAX, f64::MIN), |(low, high), place| {
                    (low.min(place.low[1]), high.max(place.high[1]))
                });
                let is_there = (low + reach).abs() < 1e-6 && (high - 5000.0 - reach).abs() < 1e-6;
                assert!(is_there, "{name} of {storey:?} from {low} to {high}");
            }
        }
    }
}

/// At a slanting corner each layer ends on its own line. The gable goes 1 aside on 6, so a line `own` before its inner face
/// meets the height Y after (Y root 37 + own) / 6. The studs lie from 15 to 175 and end at 6175 or -175 without standing out;
/// the sheet lies to 190 and covers the corner at 6190 or -190; the battens to 230 stay inside of 6230 or -230. The lengths are
/// counted from the ends of the studs. They stay when the same layers are given again, and go at an end that leaves the corner.
#[test]
fn the_layers_of_a_slanting_gable_end_on_their_own_lines() {
    let layers = "platte 15; ständer 160; platte 15; konterlattung 40";
    let (mut s, _) = Fake::session();
    let corners = [[0, 0, 0], [8000, 0, 0], [9000, 6000, 0], [0, 6000, 0]];
    for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let wall = json!({"start": start, "end": end, "layers": layers, "language": "de"});
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "floor.create", json!({}));
    run(&mut s, "roof.create", json!({"gables": "2;4"}));
    run(&mut s, "wall.above", json!({}));
    let check = |s: &Session, expected: [[f64; 2]; 2], case: &str| {
        let wall = wall(s, 5);
        for (index, expected) in [2, 3].into_iter().zip(expected) {
            let layer = &wall["layers"][index];
            let ends = ["start", "end"].map(|key| layer[key].as_f64().unwrap());
            let is_there = ends.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-6);
            assert!(
                is_there,
                "{case}, layer {index}: {ends:?}, not {expected:?}"
            );
        }
    };
    let root = 37.0_f64.sqrt();
    let starts = [-15.0 * root / 6.0, (-55.0 * root + 55.0) / 6.0];
    let ends = [-(15.0 * root + 175.0) / 6.0, -(55.0 * root + 175.0) / 6.0];
    let both = [[starts[0], ends[0]], [starts[1], ends[1]]];
    check(&s, both, "new");
    let again = json!({"wall": 5, "layers": layers, "language": "de"});
    run(&mut s, "wall.edit", again);
    check(&s, both, "the same layers again");
    let wall = wall(&s, 5);
    let [from, to] = ["start", "end"].map(|key| {
        let at = |axis: usize| wall[key][axis].as_f64().unwrap();
        [at(0), at(1)]
    });
    let short = [0, 1].map(|axis| to[axis] + (from[axis] - to[axis]) / 4.0);
    let shorter = json!({"wall": 5, "end": [short[0], short[1], 0]});
    run(&mut s, "wall.edit", shorter);
    check(&s, [[starts[0], 0.0], [starts[1], 0.0]], "an end moved in");
}

/// The heights of the sheets of a wall, each once.
fn sheets(session: &Session, number: u64) -> BTreeSet<i64> {
    let parts = parts(session, number).into_iter();
    let sheets = parts.filter(|part| part.starts_with("Beplankung"));
    let up = sheets.map(|part| {
        part.split(' ')
            .rev()
            .nth(1)
            .unwrap()
            .parse::<f64>()
            .unwrap()
    });
    up.map(|up| up.round() as i64).collect()
}

/// Four walls of 2600 and a floor of 262. Inside and outside one sheet covers each: 2600 below, above 2600 inside and
/// 2600 + 262 outside. A no by hand at wall 1 goes on to wall 5 over it, and to no other. A wall that was there before and is put on
/// the floor by hand keeps its foot, and so does its copy.
#[test]
fn the_rule_comes_with_new_walls_and_a_no_goes_up() {
    let (mut s, _) = Fake::session();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let wall = json!({"start": from, "end": to, "height": 2600});
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "floor.create", json!({}));
    let no = json!({"wall": 1, "over_floor": false});
    run(&mut s, "wall.frame", no);
    run(&mut s, "wall.above", json!({}));
    assert_eq!(sheets(&s, 1), BTreeSet::from([2600]));
    assert_eq!(sheets(&s, 5), BTreeSet::from([2600]));
    for number in [6, 7, 8] {
        assert_eq!(sheets(&s, number), BTreeSet::from([2600, 2862]), "{number}");
    }
    let by_hand = json!({"wall": 6, "sheet_length": 2500});
    run(&mut s, "wall.frame", by_hand);
    // Outside 2500 and 362, inside 2500 and 100.
    assert_eq!(sheets(&s, 6), BTreeSet::from([100, 362, 2500]));

    run(&mut s, "wall.delete", json!({"wall": 7}));
    let old = json!({"start": [8000, 5000, 9000], "end": [0, 5000, 9000], "height": 2600});
    run(&mut s, "wall.create", old);
    let on_floor = json!({"wall": 9, "on_floor": 1, "name": "Alt"});
    run(&mut s, "wall.edit", on_floor);
    run(&mut s, "wall.edit", json!({"wall": 9, "height": 2500}));
    assert_eq!(sheets(&s, 9), BTreeSet::from([2500]));
}

/// A drawing from before the rule: two storeys of walls of 2500, and nothing in the file says how long sheets are or that layers go
/// over the floor. Its walls get 2700 high and stay as they were: rows of 2500 and 200, and the upper one ends at its foot. The
/// wall of the next storey is new and has one sheet inside, 2700, and one outside, 2700 + 262.
#[test]
fn walls_of_an_old_drawing_keep_their_rules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    let (mut s, _) = Fake::session();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(&mut s, "wall.create", json!({"start": from, "end": to}));
    }
    run(&mut s, "floor.create", json!({}));
    run(&mut s, "wall.above", json!({}));
    run(&mut s, "wall.frame", json!({"over_floor": false}));
    run(&mut s, "file.save", json!({"path": path}));
    let format = newest();
    let mut package = format.load::<Value>(&path).unwrap().package;
    let mut taken = 0;
    for own in package.document["constructions"].as_array_mut().unwrap() {
        let walls = own.pointer_mut("/recipe/set/walls");
        for wall in walls
            .into_iter()
            .flat_map(|walls| walls.as_array_mut().unwrap())
        {
            let wall = wall.as_object_mut().unwrap();
            let panels = wall["panels"].as_object_mut().unwrap();
            let is_there = panels.remove("length_by").is_some() && wall.remove("skirt").is_some();
            taken += usize::from(is_there);
        }
    }
    assert_eq!(taken, 8);
    format.save(&path, &package).unwrap();

    let (mut s, _) = Fake::session();
    run(&mut s, "file.open", json!({"path": path}));
    let all = of_walls(&s, &[1, 2, 3, 4, 5, 6, 7, 8]);
    run(
        &mut s,
        "wall.edit",
        json!({"elements": all, "height": 2700}),
    );
    for number in [1, 5] {
        assert_eq!(sheets(&s, number), BTreeSet::from([200, 2500]), "{number}");
    }
    let upper = of_walls(&s, &[5, 6, 7, 8]);
    run(&mut s, "floor.create", json!({"elements": upper}));
    run(&mut s, "wall.above", json!({}));
    assert_eq!(sheets(&s, 9), BTreeSet::from([2700, 2962]));
}

/// A house of 8000 by 5000, its floor 240 + 22 over walls of 2500, so its underside lies at 2500 and its top at 2762. The
/// studs end 175 outside of the lines. What stays open is said once, with the side, which are counted from the front.
#[test]
fn an_edge_that_stays_open_is_named_once() {
    let ring = |low: [i64; 2], high: [i64; 2]| {
        json!([
            [low[0], low[1], 2500],
            [high[0], low[1], 2500],
            [high[0], high[1], 2500],
            [low[0], high[1], 2500]
        ])
    };
    let usual = || ring([-175, -175], [8175, 5175]);
    let front = |more: Value| {
        let mut wall = json!({"start": [0, 0, 2762], "end": [8000, 0, 2762]});
        let own = wall.as_object_mut().unwrap();
        own.extend(more.as_object().unwrap().clone());
        wall
    };
    let plain = || front(json!({}));
    // The outline of the floor, that of a second one, the wall on it, where its layers end, and what is said.
    type Case<'a> = (&'a str, Value, Option<Value>, Value, f64, &'a str);
    let cases: [Case; 10] = [
        ("usual", usual(), None, plain(), 2500.0, ""),
        // The floor goes on 120 further than the studs.
        (
            "out",
            ring([-175, -295], [8175, 5175]),
            None,
            plain(),
            2762.0,
            "Seite 1 (120 mm)",
        ),
        // The same for 3000 of the wall alone.
        (
            "partly out",
            json!([
                [-175, -175, 2500],
                [1000, -175, 2500],
                [1000, -295, 2500],
                [4000, -295, 2500],
                [4000, -175, 2500],
                [8175, -175, 2500],
                [8175, 5175, 2500],
                [-175, 5175, 2500]
            ]),
            None,
            plain(),
            2500.0,
            "Wand 1 von 1000 bis 4000 ab ihrem Anfang",
        ),
        // The wall stands 90 further in.
        (
            "back",
            usual(),
            None,
            json!({"start": [0, 90, 2762], "end": [8000, 90, 2762]}),
            2762.0,
            "Seite 1 (90 mm)",
        ),
        // A balcony of 1500.
        (
            "balcony",
            ring([-175, -1675], [8175, 5175]),
            None,
            plain(),
            2762.0,
            "",
        ),
        (
            "bare",
            usual(),
            None,
            front(json!({"build_up": "frame"})),
            // The upper face of the sill of 60: that is where the frames of the timbers lie.
            2822.0,
            "keine Schicht",
        ),
        (
            "inside",
            usual(),
            None,
            json!({"start": [0, 2500, 2762], "end": [8000, 2500, 2762]}),
            2762.0,
            "",
        ),
        // The floor of a wing before 3000 of the wall, and before all of it.
        (
            "part",
            usual(),
            Some(ring([1000, -3000], [4000, -175])),
            plain(),
            2500.0,
            "",
        ),
        (
            "wing",
            usual(),
            Some(ring([-175, -3000], [8175, -175])),
            plain(),
            2762.0,
            "",
        ),
        // One of which the top lies at 2262 is under the layers.
        (
            "low",
            usual(),
            Some(json!([
                [1000, -3000, 2000],
                [4000, -3000, 2000],
                [4000, -175, 2000],
                [1000, -175, 2000]
            ])),
            plain(),
            2500.0,
            "",
        ),
    ];
    for (case, floor, other, wall, foot, said) in cases {
        let (mut s, _) = Fake::session();
        for outline in [Some(floor), other].into_iter().flatten() {
            let height = outline[0][2].clone();
            let floor = json!({"outline": outline, "height": height});
            run(&mut s, "floor.create", floor);
        }
        let outcome = run(&mut s, "wall.create", wall);
        let open = |outcome: &Outcome| -> Vec<String> {
            let notes = outcome.notes.iter().map(|note| note.de.clone());
            notes.filter(|note| note.contains("Deckenrand")).collect()
        };
        let notes = open(&outcome);
        assert_eq!(
            notes.len(),
            usize::from(!said.is_empty()),
            "{case}: {notes:?}"
        );
        assert!(
            notes
                .iter()
                .all(|note| note.starts_with("Decke 1, Seite ") && note.contains(said)),
            "{case}: {notes:?}"
        );
        let places = places(&mut s);
        let own = of_walls(&s, &[1]);
        let lowest = own.iter().map(|id| places[id].z).fold(f64::MAX, f64::min);
        assert!((lowest - foot).abs() < 1e-6, "{case}: {lowest}");
        let again = run(&mut s, "wall.edit", json!({"wall": 1, "height": 2400}));
        assert!(open(&again).is_empty(), "{case}");
    }
    // Behind an outer wall, with a shaft between them, nothing is open.
    let (mut s, _) = Fake::session();
    run(
        &mut s,
        "floor.create",
        json!({"outline": usual(), "height": 2500}),
    );
    run(&mut s, "wall.create", plain());
    let behind = json!({"start": [1000, 400, 2762], "end": [5000, 400, 2762], "build_up": "inner"});
    assert_eq!(run(&mut s, "wall.create", behind).notes, []);
}

/// A wing of 3000 before the front of the house, with walls of 4000 of which the lines go on to that of the front wall. Built
/// they end at its outer face, so the layers of the upper wall go down to 2500 over its whole length. A floor of the wing does lie
/// before the edge from 1825 to 5175: only there they end on it, at 2762.
#[test]
fn a_wing_leaves_the_edge_beside_it_closed() {
    for has_floor in [false, true] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        house(&mut s);
        run(&mut s, "floor.create", json!({}));
        run(&mut s, "wall.above", json!({}));
        let height = if has_floor { 2500 } else { 4000 };
        for (start, end) in [
            ([2000, 0, 0], [2000, -3000, 0]),
            ([2000, -3000, 0], [5000, -3000, 0]),
            ([5000, -3000, 0], [5000, 0, 0]),
        ] {
            let wall = json!({"start": start, "end": end, "height": height});
            let outcome = run(&mut s, "wall.create", wall);
            assert!(!says(&outcome, "Deckenrand"), "{outcome:?}");
        }
        if has_floor {
            let ring = json!([
                [1825, -3175, 2500],
                [5175, -3175, 2500],
                [5175, -175, 2500],
                [1825, -175, 2500]
            ]);
            let floor = json!({"outline": ring, "height": 2500});
            let outcome = run(&mut s, "floor.create", floor);
            assert!(!says(&outcome, "Deckenrand"), "{outcome:?}");
        }
        // One wall of the wing stands before the window of the house, and nothing else is wrong.
        let found = run(&mut s, "model.check", json!({}));
        let kinds = found.value["findings"].as_array().unwrap().iter();
        let kinds: Vec<&Value> = kinds.map(|own| &own["kind"]).collect();
        assert_eq!(kinds, ["opening"], "{has_floor}");
        let places = places(&mut s);
        let own = of_walls(&s, &[6]);
        let all = s.elements().into_iter();
        let battens = all.filter(|e| own.contains(&e.id) && e.name.starts_with("Konterlatte"));
        let feet: Vec<DVec3> = battens.map(|e| places[&e.id]).collect();
        assert!(feet.len() > 10);
        for foot in feet {
            let is_before = has_floor && (1825.0..5175.0).contains(&foot.x);
            let expected = if is_before { 2762.0 } else { 2500.0 };
            assert!((foot.z - expected).abs() < 1e-6, "{has_floor}: {foot}");
        }
    }
}

/// What the plans of a drawing say: their names and the texts of each.
fn plans_by(s: &mut Session, by: &str) -> (Outcome, Vec<(String, Vec<String>)>) {
    let dir = tempfile::tempdir().unwrap();
    let ask = json!({"by": by, "path": dir.path().join("p.svg"), "language": "de"});
    let outcome = run(s, "sheet.plans", ask);
    let names = outcome.value["plans"].as_array().unwrap().iter();
    let names = names.map(|plan| plan["name"].as_str().unwrap().to_owned());
    let files = outcome.value["files"].as_array().unwrap().iter();
    let texts = files.map(|file| {
        let svg = std::fs::read_to_string(file.as_str().unwrap()).unwrap();
        let texts = svg
            .split("</text>")
            .filter_map(|text| text.rsplit('>').next());
        texts.map(str::to_owned).collect()
    });
    let plans = names.zip(texts).collect();
    (outcome, plans)
}

/// 8000 by 5000 inside, the studs and plates of the outer walls 175 deep from there, so 8350 by 5350 over the plates.
/// A window of 2000 stands 3000 behind the corner, a door in the wall across the house.
#[test]
fn a_plan_of_a_storey_measures_what_one_sees_and_says_what_it_leaves_out() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(
            &mut s,
            "wall.create",
            json!({"start": from, "end": to, "storey": "EG"}),
        );
    }
    let across = json!({"start": [0, 2500, 0], "end": [8000, 2500, 0], "build_up": "inner"});
    run(&mut s, "wall.create", across);
    let window = json!({"wall": 1, "position": 3000, "width": 2000});
    run(&mut s, "wall.opening", window);
    let door = json!({"wall": 5, "position": 3700, "kind": "door"});
    run(&mut s, "wall.opening", door);
    let (_, plans) = plans_by(&mut s, "storey");
    let [(name, texts)] = plans.as_slice() else {
        panic!("{plans:?}");
    };
    assert_eq!(name, "EG");
    let count = |value: &str| texts.iter().filter(|text| *text == value).count();
    // The chain of the front: 175 + 3000, the window, and 3175 again. The door behind it, 885 wide, is not in it.
    assert_eq!((count("3175"), count("2000"), count("885")), (2, 1, 0));
    // The plates of the front begin 15 behind its inner face, under a board. Those of the inner wall lie between two
    // boards of 12.5 this side of its line at 2500: from 2387.5 to 2487.5. Together with 2 × 160 that makes 5350.
    let across = ["2402,5", "2527,5", "160", "100", "160"];
    let mut chains = texts.windows(across.len());
    assert!(chains.any(|chain| chain == across), "{texts:?}");

    // The roof is in no storey. It gets a sheet, and somebody says so.
    run(&mut s, "floor.create", json!({}));
    run(&mut s, "roof.create", json!({"pitch": 0.75_f64.atan()}));
    run(&mut s, "list.number", json!({"purpose": "production"}));
    let (outcome, plans) = plans_by(&mut s, "storey");
    let names: Vec<&str> = plans.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["EG", "Dach 1"]);
    assert!(says(
        &outcome,
        "In keinem Geschoss, deshalb auf einem eigenen Blatt: Dach 1."
    ));
    // The weight says that sheets and battens are not drawn, and the whole is that of the list.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("eg.csv");
    let list = json!({"path": path, "storey": "EG", "language": "en"});
    run(&mut s, "list.export", list);
    let list = std::fs::read_to_string(path).unwrap();
    let mut lines = list.lines();
    let mut head = lines.next().unwrap().split(',');
    let at = head.position(|cell| cell == "Weight [kg]").unwrap();
    let whole: f64 = lines
        .last()
        .unwrap()
        .split(',')
        .nth(at)
        .unwrap()
        .parse()
        .unwrap();
    let texts = &plans[0].1;
    assert!(texts.contains(&"Gewicht gezeichnet / gesamt".to_owned()));
    let weight = texts.iter().find(|text| text.ends_with(" kg")).unwrap();
    let weight = weight.trim_end_matches(" kg").replace(',', ".");
    let (drawn, all) = weight.split_once(" / ").unwrap();
    let [drawn, all] = [drawn, all].map(|text| text.parse::<f64>().unwrap());
    assert!(
        (all - whole).abs() < 0.06 && drawn < 0.7 * whole,
        "{weight} {whole}"
    );
    // Wall 10 comes after wall 2. The numbers of the roof stand at its timbers and not only in the list.
    for x in [20_000, 22_000, 24_000, 26_000, 28_000] {
        let wall = json!({"start": [x, 0, 0], "end": [x, 3000, 0], "build_up": "inner"});
        run(&mut s, "wall.create", wall);
    }
    let (_, plans) = plans_by(&mut s, "group");
    let of_walls = plans.iter().filter(|(name, _)| name.starts_with("Wand"));
    let numbers: Vec<u32> = of_walls
        .map(|(name, _)| name.split(' ').nth(1).unwrap().parse().unwrap())
        .collect();
    assert!(numbers.is_sorted() && numbers.contains(&10), "{numbers:?}");
    let rafter = s
        .elements()
        .into_iter()
        .find(|e| e.name == "Sparren")
        .unwrap();
    let number = rafter.part_number.unwrap().to_string();
    let (_, roof) = plans.iter().find(|(name, _)| name == "Dach 1").unwrap();
    assert!(
        roof.iter().filter(|text| **text == number).count() > 5,
        "{roof:?}"
    );
}

/// Two ties lie at 3000 on four posts whose tenons go 80 up into them. The posts end at 3000 however long they were
/// drawn before the joint, on the overview as on the plan of the assembly, and not at 3080.
#[test]
fn heights_on_a_plan_are_those_that_one_sees() {
    for drawn in [2850.0, 3000.0, 3120.0] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        for y in [0.0, 4000.0] {
            // The tie is 300 wide, so that the posts of 100 stand wholly under it.
            let ends = [0.0, 5000.0].map(|x| [x, y - 150.0, 3000.0]);
            let tie = beam(&mut s, ends[0], ends[1], 300.0, 200.0);
            for x in [500.0, 4500.0] {
                let post = beam(&mut s, [x, y, 0.0], [x, y, drawn], 100.0, 100.0);
                let tenon = json!({"guest": post, "host": tie, "width": 40, "length": 80});
                run(&mut s, "joint.tenon", tenon);
            }
        }
        let dir = tempfile::tempdir().unwrap();
        for views in ["house", "front"] {
            let path = dir.path().join(format!("{views}.svg"));
            let ask = json!({"path": path, "views": [views]});
            run(&mut s, "sheet.plan", ask);
            let svg = std::fs::read_to_string(path).unwrap();
            assert!(
                svg.contains(">3000<") && svg.contains(">3200<"),
                "{drawn} {views}"
            );
            let others = [">3080<", ">2850<", ">3120<"];
            assert!(!others.iter().any(|at| svg.contains(at)), "{drawn} {views}");
        }
    }
}

/// A timber of 5000 that is cut off slanting. Its longer edge ends at 4000.22, and lengths are rounded up everywhere.
#[test]
fn the_list_on_a_plan_has_the_length_of_the_finished_part() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let id = beam(&mut s, [0.0; 3], [5000.0, 0.0, 0.0], 100.0, 200.0);
    let cut =
        json!({"elements": [id], "point": [4000.22, 0, 0], "normal": [3, 0, 1], "keep": [0, 0, 0]});
    run(&mut s, "joint.plane_cut", cut);
    run(&mut s, "list.number", json!({"purpose": "production"}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.svg");
    run(
        &mut s,
        "sheet.plan",
        json!({"path": path, "language": "de"}),
    );
    let svg = std::fs::read_to_string(path).unwrap();
    assert!(svg.contains(">100 × 200 × 4000,3<"), "{svg}");
}

/// The name of a storey goes from the end of a name only as a word of its own.
#[test]
fn a_number_in_a_name_is_no_storey() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    for (y, name) in [(0, "Wand 1"), (4000, "Wand 11")] {
        let wall = json!({"start": [0, y, 0], "end": [6000, y, 0], "name": name, "storey": "1"});
        run(&mut s, "wall.create", wall);
    }
    let outline = [
        [-500, -500, 2500],
        [6500, -500, 2500],
        [6500, 4500, 2500],
        [-500, 4500, 2500],
    ];
    run(&mut s, "floor.create", json!({"outline": outline}));
    let above = numbers(&run(&mut s, "wall.above", json!({"storey": "2"})));
    let names = above.into_iter().map(|own| wall(&s, own)["name"].clone());
    assert_eq!(
        names.collect::<Vec<_>>(),
        [json!("Wand 2"), json!("Wand 11 2")]
    );
}

/// Two walls of 2500 x 2700, one directly on the other, OSB 15 inside, plates of 60, studs at 0, 595, 1220, 1845 and 2440.
/// The ends are turned about the origin. Upwards the wall can be drawn the other way round.
fn on_each_other(is_back: bool, turned: f64, more: Value) -> (Session, Outcome) {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let turn = |x: f64| [x * turned.cos(), x * turned.sin(), 0.0];
    for (base, is_back) in [(0.0, false), (2700.0, is_back)] {
        let (from, to, side) = if is_back {
            (2500.0, 0.0, "left")
        } else {
            (0.0, 2500.0, "right")
        };
        let mut wall = json!({"start": turn(from), "end": turn(to), "base": base, "height": 2700,
            "side": side, "layers": "platte 15 OSB; ständer 160; platte 12.5 Gips"});
        wall["base"] = json!(base);
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "wall.frame", json!({"top_plates": 1}));
    let mut lap = json!({"wall": 2, "storey_lap": 27});
    let own = lap.as_object_mut().unwrap();
    own.extend(more.as_object().unwrap().clone());
    let done = run(&mut s, "wall.frame", lap);
    (s, done)
}

/// Bottom and top of the sheets of a wall whose thickness is this, each pair once.
fn sheet_heights(s: &Session, number: u64, thickness: f64) -> BTreeSet<[i64; 2]> {
    let own: Vec<u64> = serde_json::from_value(wall(s, number)["elements"].clone()).unwrap();
    let sheets = s
        .elements()
        .into_iter()
        .filter(|part| own.contains(&part.id) && [part.width, part.height].contains(&thickness));
    let sheets = sheets.map(|part| s.place(part.id).unwrap());
    sheets
        .map(|at| [at.low[2].round() as i64, at.high[2].round() as i64])
        .collect()
}

/// The lower sheet goes from 0 to 2727 and the upper one from there to 5400, and the row on the site lies in the middle of
/// the strip at 2713.5, in the bottom plate of the upper wall: 1235 - 30 = 1205, by 70 in 18 spacings, 19 places on each of
/// the two sheets. If the upper wall carries the lap the edge is at 2673 and the row at 2686.5.
#[test]
fn inner_sheets_lap_over_the_joint_of_two_storeys() {
    let cases = [
        ("lower", 2727, 2713.5, 2743.5),
        ("upper", 2673, 2686.5, 2656.5),
    ];
    for (on, edge, on_site, in_hall) in cases {
        for (is_back, turned) in [(false, 0.0), (true, 0.0), (false, 0.4), (true, 0.4)] {
            let name = format!("{on}, back: {is_back}, turned: {turned}");
            let more = json!({"storey_lap_on": on});
            let (mut s, done) = on_each_other(is_back, turned, more);
            assert_eq!(done.notes, vec![], "{name}");
            assert_eq!(
                sheet_heights(&s, 1, 15.0),
                BTreeSet::from([[0, edge]]),
                "{name}"
            );
            assert_eq!(
                sheet_heights(&s, 2, 15.0),
                BTreeSet::from([[edge, 5400]]),
                "{name}"
            );
            assert_eq!(
                sheet_heights(&s, 1, 12.5),
                BTreeSet::from([[0, 2700]]),
                "{name}"
            );
            assert_eq!(
                sheet_heights(&s, 2, 12.5),
                BTreeSet::from([[2700, 5400]]),
                "{name}"
            );
            let all = json!({"mode": "all"});
            run(&mut s, "edit.select", all);
            run(
                &mut s,
                "sheathing.fasten",
                json!({"layer": "1", "kind": "staple"}),
            );
            let rows = s.sheathing_rows(&[]);
            let site: Vec<(f64, f64, u32)> = rows
                .iter()
                .filter(|row| row.is_on_site)
                .map(|row| (row.from.z, row.to.z, row.count))
                .collect();
            let is_there = |at: &(f64, f64, u32)| {
                (at.0 - on_site).abs() < 1e-6 && (at.1 - on_site).abs() < 1e-6 && at.2 == 19
            };
            assert!(
                site.len() == 2 && site.iter().all(is_there),
                "{name}: {site:?}"
            );
            let level = |z: f64| {
                let own = rows.iter().filter(|row| row.is_edge && !row.is_on_site);
                own.filter(|row| (row.from.z - z).abs() < 1e-6 && (row.to.z - z).abs() < 1e-6)
                    .count()
            };
            assert_eq!(level(in_hall), 2, "{name}");
        }
    }
}

/// A door of 900 in the upper wall goes down to its foot: nothing stands up into it or hangs down below it. It takes
/// 900 x 27 x 15 of the strip, and of the upper sheets 900 x 2000 x 15 as before.
#[test]
fn a_door_keeps_the_lap_of_the_storeys_clear() {
    for (on, lower, upper) in [("lower", 27.0_f64, -27.0_f64), ("upper", -27.0, 27.0)] {
        for is_back in [false, true] {
            let (mut s, _) = on_each_other(is_back, 0.0, json!({"storey_lap_on": on}));
            let door =
                json!({"wall": 2, "position": 300, "width": 900, "height": 2000, "kind": "door"});
            run(&mut s, "wall.opening", door);
            let volume = |s: &mut Session, number: u64| -> f64 {
                let own: Vec<u64> =
                    serde_json::from_value(wall(s, number)["elements"].clone()).unwrap();
                let sheets = s.elements().into_iter();
                let sheets = sheets.filter(|part| {
                    own.contains(&part.id) && [part.width, part.height].contains(&15.0)
                });
                let sheets: Vec<u64> = sheets.map(|part| part.id).collect();
                sheets.into_iter().map(|id| common::volume(s, id)).sum()
            };
            // What stands over is left out at the door; what stays back ends above its foot anyway.
            let door = |by: f64| 900.0 * if by > 0.0 { by } else { 0.0 };
            let by_hand = (2500.0 * (2700.0 + lower) - door(lower)) * 15.0;
            assert!((volume(&mut s, 1) - by_hand).abs() < 1.0, "{on} {is_back}");
            let cut = 900.0 * (2000.0 + upper.min(0.0));
            let by_hand = (2500.0 * (2700.0 + upper) - cut - door(upper)) * 15.0;
            assert!((volume(&mut s, 2) - by_hand).abs() < 1.0, "{on} {is_back}");
        }
    }
}

/// What `model.check` says of the joints between storeys.
fn wrong_joints(s: &mut Session) -> Vec<String> {
    let found = run(s, "model.check", json!({"find": ["storey_lap"]}));
    let found = found.value["findings"].as_array().unwrap().iter();
    found
        .map(|own| own["text"]["de"].as_str().unwrap().to_owned())
        .collect()
}

/// What stands in the way of the joint is said once and stays a finding, and walls that do not make one keep their sheets:
/// the lower ones then end at 2700. Without a sheet the studs are where they were, 15 behind the line.
#[test]
fn a_lap_of_storeys_that_cannot_hold_is_named_once() {
    let whole = [Some([0, 2700]), Some([2700, 5400])];
    let bare = |wall: u64, base: i32, layers: &str, y: f64| json!({"wall": wall, "layers": layers, "start": [0, y, base], "end": [2500, y, base]});
    let on_upper = json!({"storey_lap_on": "upper"});
    let cases = [
        (
            json!({}),
            "wall.edit",
            json!({"wall": 2, "base": 2722}),
            "Nicht direkt auf einer anderen Wand",
            [whole[0], Some([2722, 5422])],
        ),
        (
            json!({}),
            "wall.edit",
            json!({"wall": 2, "end": [2300, 0, 2700]}),
            "Nicht in einer Linie mit der Wand darunter oder nicht gleich lang",
            whole,
        ),
        (
            json!({}),
            "wall.edit",
            json!({"wall": 2, "start": [0, 30, 2700], "end": [2500, 30, 2700]}),
            "Nicht in einer Linie",
            whole,
        ),
        (
            json!({}),
            "wall.edit",
            bare(1, 0, "ständer 160", -15.0),
            "kein Überstand der inneren Platten: Wand 1.",
            [None, whole[1]],
        ),
        // A membrane covers no joint.
        (
            on_upper.clone(),
            "wall.edit",
            bare(1, 0, "folie 0.2; ständer 160", -14.8),
            "kein Überstand der inneren Platten: Wand 1.",
            [None, whole[1]],
        ),
        (
            on_upper,
            "wall.edit",
            bare(2, 2700, "ständer 160", -15.0),
            "kein Überstand der inneren Platten: Wand 2.",
            [whole[0], None],
        ),
        (
            json!({}),
            "wall.frame",
            json!({"wall": 2, "plate_height": 36}),
            "die Schwelle ist 36 hoch. Bei 27 Überstand",
            [Some([0, 2727]), Some([2727, 5400])],
        ),
    ];
    for (more, id, params, told, heights) in cases {
        let (mut s, _) = on_each_other(false, 0.0, more);
        let sheets = |s: &Session| [1, 2].map(|wall| sheet_heights(s, wall, 15.0));
        let before = sheets(&s);
        assert_eq!(wrong_joints(&mut s), [""; 0], "{params}");
        let done = run(&mut s, id, params.clone());
        assert!(says(&done, told), "{params}: {:?}", done.notes);
        let heights = heights.map(|own| own.into_iter().collect::<BTreeSet<_>>());
        assert_eq!(sheets(&s), heights, "{params}");
        let wrong = wrong_joints(&mut s);
        assert!(
            matches!(&wrong[..], [one] if one.contains(told)),
            "{params}: {wrong:?}"
        );
        let again = run(&mut s, "wall.edit", json!({"wall": 2, "name": "Süd"}));
        assert!(!says(&again, told), "{params}: {:?}", again.notes);
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(sheets(&s), before, "{params}");
    }
}

/// The bottom plate is 60 high and has to be 10 higher than the lap. A lap that asks for another height is told again.
#[test]
fn a_lap_of_storeys_that_gets_larger_is_told_again() {
    let (mut s, _) = on_each_other(false, 0.0, json!({}));
    for (lap, least) in [
        (50, None),
        (55, Some(65)),
        (120, Some(130)),
        (300, Some(310)),
    ] {
        let done = run(&mut s, "wall.frame", json!({"wall": 2, "storey_lap": lap}));
        let told = least.map(|least| {
            format!("Bei {lap} Überstand der inneren Platten muss das Maß mindestens {least} sein.")
        });
        match told {
            Some(told) => assert!(says(&done, &told), "{lap}: {:?}", done.notes),
            None => assert_eq!(done.notes, vec![], "{lap}"),
        }
    }
}

/// The wall in the middle carries no lap, one or both: 2 sheets with 19 places on the site at each joint, always 76.
#[test]
fn a_wall_between_two_others_laps_at_both_ends() {
    for (foot, first) in [("lower", 2727), ("upper", 2673)] {
        for (head, second) in [("lower", 5427), ("upper", 5373)] {
            let (mut s, _) = on_each_other(false, 0.0, json!({"storey_lap_on": foot}));
            let third = json!({"start": [0, 0, 5400], "end": [2500, 0, 5400], "height": 2700,
                "layers": "platte 15 OSB; ständer 160; platte 12.5 Gips"});
            run(&mut s, "wall.create", third);
            let lap = json!({"wall": 3, "top_plates": 1, "storey_lap": 27, "storey_lap_on": head});
            run(&mut s, "wall.frame", lap);
            let heights = [1, 2, 3].map(|wall| sheet_heights(&s, wall, 15.0));
            let expected = [[0, first], [first, second], [second, 8100]];
            assert_eq!(
                heights,
                expected.map(|own| BTreeSet::from([own])),
                "{foot}, {head}"
            );
            run(&mut s, "edit.select", json!({"mode": "all"}));
            let staples = json!({"layer": "1", "kind": "staple"});
            run(&mut s, "sheathing.fasten", staples);
            let rows = s.sheathing_rows(&[]);
            let site = rows.iter().filter(|row| row.is_on_site);
            let mut site: Vec<(i64, u32)> = site
                .map(|row| ((row.from.z * 10.0).round() as i64, row.count))
                .collect();
            site.sort_unstable();
            // In the middle of the strip, 13.5 above or below the joint.
            let [low, high] =
                [(first, 27_000), (second, 54_000)].map(|(edge, at)| (edge * 10 + at) / 2);
            let expected = [(low, 19), (low, 19), (high, 19), (high, 19)];
            assert_eq!(site, expected, "{foot}, {head}");
        }
    }
}

/// The sheets of the dissolved wall stay where they are, and those of the other one end at 2700 again: that is a gap of 27
/// if they stood over, and an overlap if they stayed back. The 38 places on the site belong to the wall that carries.
#[test]
fn a_dissolved_wall_leaves_a_joint_of_storeys_that_is_named() {
    let gap = "eine Fuge von 27.";
    let overlap = "eine Überschneidung von 27.";
    // Two 1250-wide sheets, each with a row between the side studs (1205 mm).
    // At 70: 18 gaps and 19 staples; at 150: 9 gaps and 10 staples.
    // Thus 2 x 19 leave the site, 2 x 10 join the workshop and 18 disappear.
    let on_site = "Halle +20, Baustelle -38, insgesamt -18";
    for (on, gone, told, is_carrier) in [
        ("lower", 1, overlap, true),
        ("lower", 2, gap, false),
        ("upper", 1, gap, false),
        ("upper", 2, overlap, true),
    ] {
        let (mut s, _) = on_each_other(false, 0.0, json!({"storey_lap_on": on}));
        run(&mut s, "edit.select", json!({"mode": "all"}));
        let staples = json!({"layer": "1", "kind": "staple"});
        run(&mut s, "sheathing.fasten", staples);
        let parts = wall(&s, gone)["elements"].clone();
        let done = run(&mut s, "construction.dissolve", json!({"elements": parts}));
        assert!(says(&done, told), "{on}, {gone}: {:?}", done.notes);
        if is_carrier {
            assert!(says(&done, on_site), "{on}, {gone}: {:?}", done.notes);
        } else {
            assert!(
                !says(&done, "Befestigungsmittel im Vergleich"),
                "{on}, {gone}"
            );
        }
        let left = 3 - gone;
        let whole = if left == 1 { [0, 2700] } else { [2700, 5400] };
        assert_eq!(
            sheet_heights(&s, left, 15.0),
            BTreeSet::from([whole]),
            "{on}, {gone}"
        );
    }
    // The mirror image of both consists of plain parts, which fit each other as before.
    let (mut s, _) = on_each_other(false, 0.0, json!({}));
    run(&mut s, "edit.select", json!({"mode": "all"}));
    let staples = json!({"layer": "1", "kind": "staple"});
    run(&mut s, "sheathing.fasten", staples);
    let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
    let image = json!({"elements": all, "point": [0, 1000, 0], "normal": [0, 1, 0], "copy": true});
    let done = run(&mut s, "modify.mirror", image);
    assert!(says(&done, on_site), "{:?}", done.notes);
    let done = run(&mut s, "construction.dissolve", json!({"elements": all}));
    assert!(says(&done, on_site), "{:?}", done.notes);
    assert!(!says(&done, "Am Stoß unter"), "{:?}", done.notes);
}

/// The floor between the inner faces of the walls lies before the row, whichever wall stands over.
#[test]
fn a_floor_that_hangs_before_the_joint_of_storeys_is_named() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let outline = [[0.0, 0.0], [6000.0, 0.0], [6000.0, 4000.0], [0.0, 4000.0]];
    let layers = json!({"layers": "platte 15 OSB; ständer 160", "height": 2700});
    walls_along(&mut s, &outline, 160.0, &layers);
    run(&mut s, "floor.create", json!({"edge": "inside"}));
    let mut upper = layers;
    upper["base"] = json!(2700);
    let upper = walls_along(&mut s, &outline, 160.0, &upper);
    let done = run(
        &mut s,
        "wall.frame",
        json!({"wall": upper[0], "storey_lap": 27}),
    );
    let told = "liegt vor dem Stoß unter";
    assert!(says(&done, told), "{:?}", done.notes);
    assert_eq!(
        sheet_heights(&s, upper[0], 15.0),
        BTreeSet::from([[2727, 5400]])
    );
    // The other walls have no such value.
    assert_eq!(
        sheet_heights(&s, upper[1], 15.0),
        BTreeSet::from([[2700, 5400]])
    );
    // For all walls at once: those on the ground are named in one sentence.
    let done = run(&mut s, "wall.frame", json!({"storey_lap": 27}));
    let alone = done
        .notes
        .iter()
        .filter(|note| note.de.contains("icht direkt auf"));
    let alone: Vec<_> = alone.map(|note| note.de.as_str()).collect();
    let names = "Wand 1, Wand 2, Wand 3, Wand 4.";
    assert!(
        matches!(alone[..], [one] if one.ends_with(names)),
        "{alone:?}"
    );
    // The wall below is set aside: its neighbours get longer by themselves, and the walls on them lose their lap too.
    let aside = json!({"wall": 1, "start": [0, -200, 0], "end": [6000, -200, 0]});
    let done = run(&mut s, "wall.edit", aside);
    assert!(
        says(&done, "Überstand der inneren Platten: Wand 5."),
        "{:?}",
        done.notes
    );
    let longer = "Überstand der inneren Platten: Wand 6, Wand 8.";
    assert!(says(&done, longer), "{:?}", done.notes);
    run(&mut s, "edit.undo", json!({}));
    let below = wall(&s, 1)["elements"].clone();
    let done = run(&mut s, "edit.delete", json!({"elements": below}));
    assert!(
        says(&done, "Überstand der inneren Platten: Wand 5."),
        "{:?}",
        done.notes
    );
    assert_eq!(
        sheet_heights(&s, upper[0], 15.0),
        BTreeSet::from([[2700, 5400]])
    );
}
