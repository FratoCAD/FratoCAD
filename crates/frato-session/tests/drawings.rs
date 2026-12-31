//! Plans that are kept in the drawing: what was moved and hidden on them stays so while the parts change, undo and the file
//! bring it back, and what no longer belongs to anything is told. What a sheet looks like is tested in `frato-drawing`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, DrawingState, DrawnLine, DrawnSheet, DrawnThing};
use frato_io_native::Package;
use frato_session::Session;
use serde_json::{Value, json};

/// What is known of a plan, once nothing works on it any more.
fn settled(session: &mut Session, id: u64) -> DrawingState {
    loop {
        let state = session.drawing_sheet(id).unwrap();
        if !state.is_working {
            return state;
        }
        session.wait_idle();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The picture of a plan, once it is there.
fn page(session: &mut Session, id: u64) -> Arc<DrawnSheet> {
    let state = settled(session, id);
    assert!(state.refused.is_none(), "{:?}", state.refused);
    state.sheet.unwrap()
}

fn thing<'a>(page: &'a DrawnSheet, key: &str) -> &'a DrawnThing {
    let found = page.things.iter().find(|thing| thing.key == key);
    found.unwrap_or_else(|| {
        let keys: Vec<&str> = page.things.iter().map(|thing| thing.key.as_str()).collect();
        panic!("no {key} in {keys:?}")
    })
}

/// What is written of everything on the sheet, by its key.
fn texts(page: &DrawnSheet) -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = BTreeMap::new();
    for own in &page.texts {
        let at = usize::try_from(own.thing.unwrap()).unwrap();
        let said = all.entry(page.things[at].key.clone()).or_default();
        said.push_str(&own.text.text);
    }
    all
}

fn is_near(a: [f64; 2], b: [f64; 2]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
}

/// Two sheets with the same lines and texts at the same places, to a hundredth of a millimetre. The title block names
/// the state of the parts, which is another one as soon as they lie elsewhere, and the front is only called so along the
/// axes.
fn assert_alike(one: &DrawnSheet, two: &DrawnSheet, what: &str) {
    let more = |a: &DrawnSheet, b: &DrawnSheet| -> Vec<String> {
        let is_there = |own: &[[f64; 2]]| {
            b.lines.iter().any(|line| {
                line.points.len() == own.len()
                    && line.points.iter().zip(own).all(|(a, b)| is_near(*a, *b))
            })
        };
        let lines = a.lines.iter().filter(|line| !is_there(&line.points));
        lines.map(|line| format!("{line:?}")).collect()
    };
    let more = [more(one, two), more(two, one)];
    assert_eq!(one.lines.len(), two.lines.len(), "{what}: {more:#?}");
    for (a, b) in one.lines.iter().zip(&two.lines) {
        let is_same = a.points.len() == b.points.len()
            && a.points.iter().zip(&b.points).all(|(a, b)| is_near(*a, *b));
        assert!(is_same && a.width == b.width, "{what}: {a:?} {b:?}");
    }
    let [mut words, mut others] = [texts(one), texts(two)];
    for key in ["sheet/title", "front/name"] {
        assert!(words.remove(key).is_some() && others.remove(key).is_some());
    }
    assert_eq!(words, others, "{what}");
    for (a, b) in one.texts.iter().zip(&two.texts) {
        // The scale stands behind the name of the view.
        let own = usize::try_from(a.thing.unwrap()).unwrap();
        let is_there = one.things[own].key == "front/name" || is_near(a.text.at, b.text.at);
        assert!(is_there, "{what}: {a:?} {b:?}");
    }
}

fn says(page: &DrawnSheet, german: &str) -> bool {
    page.notices.iter().any(|note| note.de.contains(german))
}

/// A wall 4000 long with numbers on its parts, and its studs from left to right as one sees them from the front.
fn wall(session: &mut Session) -> Vec<u64> {
    let line =
        json!({"start": [0, 0, 0], "end": [4000, 0, 0], "layers": "ständer 160", "storey": "EG"});
    run(session, "wall.create", line);
    run(session, "list.number", json!({"purpose": "production"}));
    let mut studs: Vec<(f64, u64)> = Vec::new();
    for part in session.elements() {
        let place = session.place(part.id).unwrap();
        let size = [0, 2].map(|axis: usize| place.high[axis] - place.low[axis]);
        if size[0] < 100.0 && size[1] > 2000.0 {
            studs.push((place.low[0], part.id));
        }
    }
    studs.sort_by(|a, b| a.0.total_cmp(&b.0));
    studs.into_iter().map(|(_, id)| id).collect()
}

fn printed(session: &mut Session, path: &Path, id: u64) -> String {
    let ask = json!({"path": path, "drawing": id});
    run(session, "drawing.print", ask);
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn what_was_changed_by_hand_stays_so_when_a_stud_moves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut session, _) = Fake::session();
    let studs = wall(&mut session);
    let made = run(
        &mut session,
        "drawing.new",
        json!({"paper": "a2", "views": ["front"]}),
    );
    assert_eq!(made.value["drawing"], json!(1), "{made:?}");
    run(&mut session, "drawing.edit", json!({"scale": 20}));
    // The second plan stays as the program draws it, to compare with.
    let copy = run(&mut session, "drawing.copy", json!({}));
    assert_eq!(copy.value["drawing"], json!(2));
    let down = json!({"drawing": 1, "things": ["front/chain/below"], "up": -10});
    run(&mut session, "drawing.move", down);
    let number = format!("front/number/e{}", studs[1]);
    let hide = json!({"drawing": 1, "things": [number]});
    run(&mut session, "drawing.hide", hide);

    let check = |session: &mut Session, what: &str| -> BTreeMap<String, String> {
        let (own, auto) = (page(session, 1), page(session, 2));
        assert_eq!(own.views[0].scale, 20.0, "{what}");
        for drawn in &auto.things {
            let moved = thing(&own, &drawn.key);
            let by = if drawn.key.starts_with("front/chain/below") {
                [0.0, -10.0]
            } else {
                [0.0, 0.0]
            };
            let at = |thing: &DrawnThing| [thing.low[0], thing.low[1]];
            let wanted = [at(drawn)[0] + by[0], at(drawn)[1] + by[1]];
            // What a view or a whole chain takes in reaches as far as its parts.
            assert!(
                is_near(at(moved), wanted) || drawn.key == "front",
                "{what}: {} {:?} {wanted:?}",
                drawn.key,
                at(moved)
            );
            assert_eq!(
                moved.is_hidden,
                drawn.key == number,
                "{what}: {}",
                drawn.key
            );
        }
        let (mut own, mut auto) = (texts(&own), texts(&auto));
        assert!(auto.remove(&number).is_some() && own.remove(&number).is_none());
        // It has the name of the plan.
        assert!(auto.remove("sheet/title") != own.remove("sheet/title"));
        assert_eq!(own, auto, "{what}");
        own.retain(|key, _| key.starts_with("front/chain/below/"));
        own
    };
    let before = check(&mut session, "before");
    let by = json!({"elements": [studs[2]], "by": [100, 0, 0]});
    run(&mut session, "modify.move", by);
    let after = check(&mut session, "after");
    // The values run from one end of the wall, so the one of this stud is 100 more or less and the others are the same.
    let sheet = page(&mut session, 1);
    let own = |key: &String| thing(&sheet, key).elements.contains(&studs[2]);
    let ways = ["chain/below", "chain/left", "name"];
    let ways = ways.map(|key| thing(&sheet, &format!("front/{key}")).direction);
    assert_eq!(ways, [Some([0.0, 1.0]), Some([1.0, 0.0]), None]);
    assert!(before.keys().any(own), "{before:?}");
    for (key, text) in &before {
        let [old, new] = [text, &after[key]].map(|text| text.parse::<f64>().unwrap());
        let change = if own(key) { 100.0 } else { 0.0 };
        assert_eq!((new - old).abs(), change, "{key}: {old} {new}");
    }

    // Saved, opened and printed it is the same sheet.
    let path = |name: &str| dir.path().join(name);
    run(&mut session, "file.save", json!({"path": path("w.frato")}));
    let first = printed(&mut session, &path("1.svg"), 1);
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path("w.frato")}));
    assert_eq!(printed(&mut other, &path("2.svg"), 1), first);
    // The file has a name now, and that is in the title block.
    let sheet = page(&mut session, 1);
    assert_alike(&page(&mut other, 1), &sheet, "opened");

    // The print is one step, moving the stud another one.
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(check(&mut session, "undone"), before);
}

#[test]
fn changes_of_parts_that_are_gone_are_told_and_wait() {
    let (mut session, _) = Fake::session();
    let mut post =
        |x: f64, y: f64, high: f64| beam(&mut session, [x, y, 0.0], [x, y, high], 100.0, 100.0);
    // Two of them stand one behind the other, and one sees the upper end of the farther one.
    let posts = [
        (0.0, 0.0, 1000.0),
        (1000.0, 0.0, 1000.0),
        (1000.0, 500.0, 1200.0),
        (1500.0, 0.0, 1000.0),
        (2500.0, 0.0, 1000.0),
    ];
    let posts = posts.map(|(x, y, high)| post(x, y, high));
    let sill = beam(
        &mut session,
        [-50.0, 0.0, -50.0],
        [2550.0, 0.0, -50.0],
        100.0,
        100.0,
    );
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    let all: Vec<u64> = posts.into_iter().chain([sill]).collect();
    run(
        &mut session,
        "drawing.new",
        json!({"elements": all, "views": ["front"]}),
    );

    let number = format!("front/number/e{}", posts[3]);
    run(&mut session, "drawing.hide", json!({"things": [number]}));
    let value_of = |page: &DrawnSheet, id: u64| -> DrawnThing {
        let mut things = page.things.iter();
        let own = things
            .find(|own| own.key.starts_with("front/chain/below/") && own.elements.contains(&id));
        own.unwrap_or_else(|| panic!("{:?}", page.things)).clone()
    };
    let shared = value_of(&page(&mut session, 1), posts[1]);
    assert_eq!(shared.elements, [posts[1], posts[2]]);
    let shift = json!({"things": [shared.key], "right": 4});
    run(&mut session, "drawing.move", shift);
    let before = page(&mut session, 1);
    assert!(!says(&before, "von Hand"), "{:?}", before.notices);
    // It stood straight over its tick, and now a line leads there.
    let own = |thing: Option<u32>| &before.things[usize::try_from(thing.unwrap()).unwrap()].key;
    let mut lines = before
        .lines
        .iter()
        .filter(|line| own(line.thing) == &shared.key);
    let across = |line: &DrawnLine| line.points.last().unwrap()[0] - line.points[0][0];
    assert!(lines.any(|line| (across(line) - 4.0).abs() < 0.01));

    // The place now belongs to the other post alone, and what was moved there still is.
    run(&mut session, "edit.delete", json!({"elements": [posts[1]]}));
    let drawn = page(&mut session, 1);
    assert_eq!(value_of(&drawn, posts[2]).moved, [4.0, 0.0]);
    assert!(!says(&drawn, "von Hand"), "{:?}", drawn.notices);

    // Its number has nothing to hide any more. That is no error, and the program says so.
    run(&mut session, "edit.delete", json!({"elements": [posts[3]]}));
    let drawn = page(&mut session, 1);
    assert_eq!(value_of(&drawn, posts[2]).moved, [4.0, 0.0]);
    assert!(says(&drawn, "1 Änderung von Hand"), "{:?}", drawn.notices);
    assert!(says(&drawn, "1 Positionsnummer"), "{:?}", drawn.notices);

    // Nobody loses the other one for a word too few.
    let asked = session.execute("drawing.reset", &json!({})).unwrap_err();
    let CommandError::Refused(asked) = asked else {
        panic!("{asked:?}")
    };
    assert!(asked.de.contains("sind 2 Änderungen von Hand"), "{asked:?}");
    for (params, left, said) in [
        (json!({"lost": true}), 1, "1 Änderung verworfen"),
        (json!({"all": true}), 0, "2 Änderungen zurückgenommen"),
    ] {
        let done = run(&mut session, "drawing.reset", params);
        assert!(done.notes[0].de.starts_with(said), "{:?}", done.notes);
        let list = run(&mut session, "drawing.list", json!({}));
        assert_eq!(list.value["drawings"][0]["changes"], json!(left));
        run(&mut session, "edit.undo", json!({}));
    }

    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));
    let again = page(&mut session, 1);
    assert_alike(&again, &before, "undone");
    assert!(thing(&again, &number).is_hidden && !says(&again, "von Hand"));
}

#[test]
fn views_keep_their_places_when_the_parts_grow_and_when_the_house_is_moved_and_turned() {
    let (mut session, _) = Fake::session();
    wall(&mut session);
    let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    run(
        &mut session,
        "drawing.new",
        json!({"elements": all, "paper": "a2", "views": ["truss"]}),
    );
    let down = json!({"things": ["front/chain/below"], "up": -4});
    run(&mut session, "drawing.move", down);
    // At 1:20 the middle of the wall of 160 is 4 mm from its faces on the paper, the least at which both have a value.
    run(&mut session, "drawing.edit", json!({"scale": 20}));
    let before = page(&mut session, 1);

    // Of a hidden view nothing is left on the paper, not even the hatching of what it cuts.
    let of_section = |page: &DrawnSheet| {
        let lines = page.lines.iter().map(|line| line.thing);
        let all = lines.chain(page.fills.iter().map(|fill| fill.thing));
        let keys = all.map(|at| &page.things[usize::try_from(at.unwrap()).unwrap()].key);
        keys.filter(|key| key.starts_with("section")).count()
    };
    assert!(of_section(&before) > 0);
    let hide = json!({"things": ["section"]});
    run(&mut session, "drawing.hide", hide);
    assert_eq!(of_section(&page(&mut session, 1)), 0);
    run(&mut session, "edit.undo", json!({}));

    // Seen from the front and along it a wall lies in itself, wherever that is.
    let ways = [
        (
            "modify.move",
            json!({"elements": all, "by": [10_000, -3000, 200]}),
        ),
        (
            "modify.rotate",
            json!({"elements": all, "centre": [500, 700, 0], "about": "z",
                "angle": 23.0_f64.to_radians()}),
        ),
    ];
    for (id, params) in ways {
        run(&mut session, id, params);
        assert_alike(&page(&mut session, 1), &before, id);
    }
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));

    let grow = json!({"wall": 1, "start": [-1000, 0, 0]});
    run(&mut session, "wall.edit", grow.clone());
    let after = page(&mut session, 1);
    assert_eq!(after.size, before.size);
    assert_eq!(after.views.len(), 2);
    for (old, new) in before.views.iter().zip(&after.views) {
        assert!(is_near(old.low, new.low), "{old:?} {new:?}");
        assert_eq!(old.scale, new.scale);
        // One looks along the wall in the section.
        let more = if new.key == "section" { 0.0 } else { 1000.0 };
        let wide = [old, new].map(|view| view.high[0] - view.low[0]);
        assert!(
            (wide[1] - wide[0] - more / new.scale).abs() < 0.01,
            "{}: {wide:?}",
            new.key
        );
    }

    // At 1:8 the wall of 4000 takes 500 of the 594 mm of the paper, and one of 5000 takes 625.
    run(&mut session, "edit.undo", json!({}));
    run(
        &mut session,
        "drawing.new",
        json!({"paper": "a2", "views": ["front"]}),
    );
    let large = json!({"drawing": 2, "scale": 8, "orientation": "landscape"});
    run(&mut session, "drawing.edit", large);
    let edge = "über den Rand des Papiers";
    let drawn = page(&mut session, 2);
    assert!(!says(&drawn, edge), "{:?}", drawn.notices);
    run(&mut session, "wall.edit", grow);
    let drawn = page(&mut session, 2);
    let is_told = says(&drawn, edge) && says(&drawn, "plananordnen");
    assert!(is_told, "{:?}", drawn.notices);
}

#[cfg(feature = "kernel")]
#[test]
fn a_plan_of_chosen_timbers_keeps_the_pieces_of_each_split_timber() {
    use std::collections::BTreeSet;

    use frato_session::KernelGeometry;

    let dir = tempfile::tempdir().unwrap();
    for (command, count) in [("modify.split", 2), ("modify.cut_up", 3)] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let ids = [0.0, 500.0, 1000.0]
            .map(|y| beam(&mut session, [0.0, y, y], [4000.0, y, y], 100.0, 160.0));
        run(
            &mut session,
            "drawing.new",
            json!({"elements": ids, "views": ["top", "front"]}),
        );
        run(
            &mut session,
            "drawing.view_edit",
            json!({"view":"top", "parts":"hide", "elements":[ids[1]]}),
        );
        let parts_on = |s: &mut Session, view: &str| {
            page(s, 1)
                .things
                .iter()
                .filter(|thing| thing.key.starts_with(view))
                .flat_map(|thing| thing.elements.iter().copied())
                .collect::<BTreeSet<_>>()
        };
        let ask = if count == 2 {
            json!({"elements": [ids[1]], "point": [2000, 0, 0], "normal": [1, 0, 0]})
        } else {
            json!({"elements": [ids[1]], "parts": 3})
        };
        let cut = run(&mut session, command, ask);
        let pieces: Vec<u64> = serde_json::from_value(cut.value["pieces"][0].clone()).unwrap();
        assert_eq!(pieces.len(), count);
        // The middle timber's two or three pieces are all on the front and none on the top.
        let split: BTreeSet<_> = ids.into_iter().chain(pieces.iter().copied()).collect();
        let top = BTreeSet::from([ids[0], ids[2]]);
        assert_eq!(parts_on(&mut session, "front/"), split);
        assert_eq!(parts_on(&mut session, "top/"), top);
        run(&mut session, "edit.undo", json!({}));
        assert_eq!(parts_on(&mut session, "front/"), BTreeSet::from(ids));
        run(&mut session, "edit.redo", json!({}));
        let path = dir.path().join(format!("split-{count}.frato"));
        run(&mut session, "file.save", json!({"path": path}));
        let mut opened = Session::new(Arc::new(KernelGeometry));
        run(&mut opened, "file.open", json!({"path": path}));
        assert_eq!(parts_on(&mut opened, "front/"), split);
        assert_eq!(parts_on(&mut opened, "top/"), top);
        run(&mut opened, "modify.merge", json!({"elements": pieces}));
        run(&mut opened, "edit.undo", json!({}));
        assert_eq!(parts_on(&mut opened, "front/"), split);
        run(&mut opened, "edit.redo", json!({}));
        assert_eq!(parts_on(&mut opened, "front/"), BTreeSet::from(ids));
        assert_eq!(parts_on(&mut opened, "top/"), top);
        assert!(!says(&page(&mut opened, 1), "nicht mehr da"));
        let list = run(&mut opened, "drawing.list", json!({}));
        let views = list.value["drawings"][0]["views"].as_array().unwrap();
        assert_eq!(
            views.iter().find(|view| view["view"] == "top").unwrap()["without"],
            1
        );
    }

    let mut wall = Session::new(Arc::new(KernelGeometry));
    run(
        &mut wall,
        "wall.create",
        json!({
            "start": [0, 0, 0], "end": [4000, 0, 0], "height": 2600, "layers": "studs 160"
        }),
    );
    let ids: Vec<_> = wall.elements().iter().map(|own| own.id).collect();
    run(
        &mut wall,
        "drawing.new",
        json!({"elements": ids, "views": ["front"], "name": "Wall"}),
    );
    let split = run(
        &mut wall,
        "modify.split",
        json!({
            "elements": ids, "point": [0, 0, 1300], "normal": [0, 0, 1]
        }),
    );
    assert!(
        split
            .notes
            .iter()
            .any(|note| note.en.contains("Plan 1 “Wall”")
                && note.en.contains("planview top selected=yes")),
        "{:?}",
        split.notes
    );
}

#[test]
fn a_part_that_only_stayed_visible_in_a_view_is_not_on_its_plan() {
    let (mut session, _) = Fake::session();
    let ids = [0.0, 1000.0].map(|z| {
        let ends = [[0.0, 0.0, z], [3000.0, 0.0, z]];
        beam(&mut session, ends[0], ends[1], 100.0, 200.0)
    });
    let one = json!({"elements": [ids[0]], "mode": "isolate"});
    run(&mut session, "edit.show", one);
    run(&mut session, "view.save", json!({"name": "A"}));
    run(&mut session, "edit.show", json!({"mode": "all"}));
    let drawn = |session: &mut Session, plan: u64| {
        let page = page(session, plan);
        ids.map(|id| (page.things.iter()).any(|thing| thing.elements.contains(&id)))
    };
    let plan = json!({"paper": "a2", "views": ["front"]});
    // Seen because it is chosen, and no longer chosen when the plan is made. Shown by name it belongs to it.
    for (then, wanted) in [
        ("none", [true, false]),
        ("show", [true, true]),
        ("chosen", [false, true]),
    ] {
        run(&mut session, "edit.show", json!({"mode": "all"}));
        run(&mut session, "edit.select", json!({"elements": [ids[1]]}));
        let kept = json!({"name": "A", "keep": "chosen"});
        run(&mut session, "view.restore", kept);
        if then == "show" {
            run(&mut session, "edit.show", json!({"mode": "show"}));
        }
        if then != "chosen" {
            run(&mut session, "edit.select", json!({"mode": "none"}));
        }
        let made = run(&mut session, "drawing.new", plan.clone());
        let id = made.value["drawing"].as_u64().unwrap();
        assert_eq!(drawn(&mut session, id), wanted, "{then}");
    }
}

#[test]
fn a_timber_drawn_later_leaves_the_sheet_of_a_wall_as_it_is() {
    let (mut session, _) = Fake::session();
    wall(&mut session);
    let name = session.constructions()[0].name.clone();
    // Nothing is chosen, so all that comes later belongs to it as well.
    for wanted in [name.clone(), format!("{name} 2")] {
        run(&mut session, "drawing.new", json!({"paper": "a2"}));
        let views = session.drawings();
        assert_eq!(views.last().unwrap().name, wanted);
    }
    let down = json!({"drawing": 1, "things": ["front/chain/below"], "up": -4});
    run(&mut session, "drawing.move", down);
    let before = page(&mut session, 1);
    let keys = |page: &DrawnSheet| -> Vec<String> {
        page.views.iter().map(|view| view.key.clone()).collect()
    };
    assert_eq!(keys(&before), ["front", "top", "section"]);
    let values = |page: &DrawnSheet| {
        let mut all = texts(page);
        all.retain(|key, _| key.starts_with("front/chain/below/"));
        all
    };

    // One lies a metre before the wall and one half a metre over it. With either of them the parts lie in no plane.
    for (y, z) in [(-1000.0, 0.0), (0.0, 3000.0)] {
        let ends = [[0.0, y, z], [1000.0, y, z]];
        let id = beam(&mut session, ends[0], ends[1], 60.0, 120.0);
        let arrange = json!({"drawing": 1, "arrange": true});
        for is_arranged in [false, true] {
            if is_arranged {
                run(&mut session, "drawing.edit", arrange.clone());
            }
            let drawn = page(&mut session, 1);
            assert_eq!(keys(&drawn), keys(&before), "{y} {z}");
            assert!(drawn.things.iter().any(|own| own.elements == [id]));
            assert_eq!(thing(&drawn, "front/chain/below").moved, [0.0, -4.0]);
            let now = values(&drawn);
            for (key, text) in values(&before) {
                assert_eq!(now.get(&key), Some(&text), "{y} {z}: {key}");
            }
            for false_reason in ["nichts mehr", "nicht mehr da"] {
                assert!(!says(&drawn, false_reason), "{:?}", drawn.notices);
            }
        }

        // Without the wall it is laid out for what there is, and says so until that is kept.
        let mut parts: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        parts.retain(|own| *own != id);
        run(&mut session, "edit.delete", json!({"elements": parts}));
        let gone = "für die dieser Plan gemacht ist, sind nicht mehr da";
        assert!(says(&page(&mut session, 1), gone), "{y} {z}");
        run(&mut session, "drawing.edit", arrange);
        assert!(!says(&page(&mut session, 1), gone), "{y} {z}");
        for _ in 0..4 {
            run(&mut session, "edit.undo", json!({}));
        }
        assert_alike(&page(&mut session, 1), &before, "undone");
    }

    // The next wall gets the number after it, although the first one is gone, or the plan would be of that one.
    let parts: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    let made = run(
        &mut session,
        "drawing.new",
        json!({"elements": parts.clone()}),
    );
    assert_eq!(made.value["drawing"], json!(3));
    run(&mut session, "edit.delete", json!({"elements": parts}));
    wall(&mut session);
    let walls: Vec<u64> = session.constructions().iter().map(|own| own.id).collect();
    assert_eq!(walls, [2]);
    run_err(
        &mut session,
        "wall.edit",
        json!({"wall": 1, "end": [5000, 0, 0]}),
    );
    // An empty sheet that says why, and nothing that has to be thrown away.
    let empty = page(&mut session, 3);
    assert!(empty.views.is_empty() && !empty.notices.is_empty());
}

/// What is written in the lower chain of the front, from left to right, with its keys.
fn values(page: &DrawnSheet) -> Vec<(f64, String)> {
    let texts = texts(page).into_iter();
    let own = texts.filter(|(key, _)| key.starts_with("front/chain/below/"));
    let own = own.map(|(key, text)| (text.parse().unwrap(), key));
    let mut own: Vec<(f64, String)> = own.collect();
    own.sort_by(|a, b| a.0.total_cmp(&b.0));
    own
}

/// Those of them that were moved.
fn moved(page: &DrawnSheet) -> Vec<f64> {
    let mut own = values(page);
    own.retain(|(_, key)| thing(page, key).is_moved);
    own.into_iter().map(|(value, _)| value).collect()
}

#[test]
fn a_change_stays_with_its_end_of_a_timber() {
    // Two sheets stand side by side and the last value, the end of the second one at 2500, was moved. With a third sheet
    // behind them the row ends at 3000, and what was moved stays with the second one.
    let (mut session, _) = Fake::session();
    let sheet = |session: &mut Session, from: f64, to: f64| {
        let points = json!([[from, 0, 0], [to, 0, 0], [to, 0, 2000], [from, 0, 2000]]);
        let outline = json!({"points": points, "thickness": 15});
        run(session, "panel.outline", outline);
    };
    sheet(&mut session, 0.0, 1000.0);
    sheet(&mut session, 1000.0, 2500.0);
    let views = json!({"paper": "a2", "views": ["front"]});
    run(&mut session, "drawing.new", views);
    let shift = |session: &mut Session, key: &str| {
        let shift = json!({"things": [key], "right": 4});
        run(session, "drawing.move", shift);
    };
    let all = values(&page(&mut session, 1));
    let (last, key) = all.last().unwrap();
    assert_eq!(*last, 2500.0);
    shift(&mut session, key);
    sheet(&mut session, 2500.0, 3000.0);
    let drawn = page(&mut session, 1);
    assert_eq!(values(&drawn).last().unwrap().0, 3000.0);
    assert_eq!(moved(&drawn), [2500.0]);

    // A front looks at the side of a wall that faces low Y. Between 80 and 103 degrees that is the other one, so the
    // end of the plates at 3000 lies at 0 then.
    let (mut session, _) = Fake::session();
    let end = |degrees: f64| {
        let (y, x) = degrees.to_radians().sin_cos();
        json!([3000.0 * x, 3000.0 * y, 0])
    };
    let line = json!({"start": [0, 0, 0], "end": end(80.0), "layers": "ständer 160"});
    run(&mut session, "wall.create", line);
    run(&mut session, "drawing.new", json!({"paper": "a1"}));
    run(&mut session, "drawing.edit", json!({"scale": 5}));
    let all = values(&page(&mut session, 1));
    let (last, key) = all.last().unwrap();
    assert_eq!(*last, 3000.0, "{all:?}");
    shift(&mut session, key);
    let turn = json!({"wall": 1, "end": end(103.0)});
    run(&mut session, "wall.edit", turn);
    assert_eq!(moved(&page(&mut session, 1)), [0.0]);
}

#[test]
fn a_view_is_never_taken_for_another_one() {
    // Joists show no front in their set, but the plan has one of its own.
    let (mut session, _) = Fake::session();
    let joists = [0.0, 800.0, 1600.0]
        .map(|x| beam(&mut session, [x, 0.0, 0.0], [x, 3000.0, 0.0], 80.0, 200.0));
    let views = json!({"paper": "a2", "views": ["auto", "front"]});
    run(&mut session, "drawing.new", views);
    let down = json!({"things": ["single-front/chain/below"], "up": -4});
    run(&mut session, "drawing.move", down);
    let keys = |page: &DrawnSheet| -> Vec<String> {
        page.views.iter().map(|view| view.key.clone()).collect()
    };
    assert!(!keys(&page(&mut session, 1)).contains(&"front".to_owned()));

    // The set of a wall has a front, and this one stands at an angle. The other one still looks along the axes.
    let line = json!({"start": [0, 0, 0], "end": [2000, 2000, 0], "layers": "ständer 160"});
    run(&mut session, "wall.create", line);
    run(&mut session, "edit.delete", json!({"elements": joists}));
    let drawn = page(&mut session, 1);
    assert!(says(&drawn, "noch keinen Platz"), "{:?}", drawn.notices);
    let view = drawn.views.iter().find(|view| view.key == "single-front");
    let right = view.unwrap().right;
    assert!(right[0] > 0.0 && right[1].abs() < 1e-9, "{right:?}");
    assert_eq!(thing(&drawn, "single-front/chain/below").moved, [0.0, -4.0]);
}

#[test]
fn everything_is_taken_back_also_of_a_view_that_shows_nothing() {
    let (mut session, _) = Fake::session();
    let mut post = |x: f64| beam(&mut session, [x, 0.0, 0.0], [x, 0.0, 1000.0], 100.0, 100.0);
    let posts = [0.0, 3000.0].map(&mut post);
    let place = session.place(posts[1]).unwrap();
    let middle = [0, 1, 2].map(|axis: usize| (place.low[axis] + place.high[axis]) / 2.0);
    let views = json!({"paper": "a2", "views": ["front"],
        "section": {"at": middle, "toward": "right"}, "depth": 500});
    run(&mut session, "drawing.new", views);
    let shift = json!({"things": ["cut"], "right": 5});
    run(&mut session, "drawing.move", shift);
    let hide = json!({"things": ["front/overall/width"]});
    run(&mut session, "drawing.hide", hide);
    let changes = |session: &mut Session| {
        let list = run(session, "drawing.list", json!({}));
        list.value["drawings"][0]["changes"].clone()
    };
    assert_eq!(changes(&mut session), json!(2));

    // First the section shows nothing, then nothing at all is left.
    for post in [posts[1], posts[0]] {
        run(&mut session, "edit.delete", json!({"elements": [post]}));
        run(&mut session, "drawing.reset", json!({"all": true}));
        assert_eq!(changes(&mut session), json!(0));
        run(&mut session, "edit.undo", json!({}));
    }
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "drawing.reset", json!({"all": true}));

    // When there is something to see in it again, it does not come back to where it was moved.
    beam(
        &mut session,
        [3000.0, 0.0, 0.0],
        [3000.0, 0.0, 1000.0],
        100.0,
        100.0,
    );
    let drawn = page(&mut session, 1);
    assert!(says(&drawn, "noch keinen Platz"), "{:?}", drawn.notices);
    run(&mut session, "drawing.edit", json!({"arrange": true}));
    assert!(!thing(&page(&mut session, 1), "cut").is_moved);
}

#[test]
fn a_corner_of_the_model_is_found_at_the_end_of_its_edge() {
    let (mut session, _) = Fake::session();
    let id = beam(
        &mut session,
        [300.0, 200.0, 100.0],
        [1300.0, 200.0, 100.0],
        100.0,
        200.0,
    );
    let place = session.place(id).unwrap();
    let corner = |at: usize| {
        [0, 1, 2].map(|axis| if at & (1 << axis) == 0 { place.low } else { place.high }[axis])
    };
    let corners: Vec<[f64; 3]> = (0..8).map(corner).collect();
    let views = ["front", "back", "left", "right", "top", "isometric"];
    run(&mut session, "drawing.new", json!({"views": views}));
    // One view with a scale of its own.
    run(
        &mut session,
        "drawing.edit",
        json!({"view": "front", "scale": 7}),
    );
    let aside = json!({"things": ["top"], "right": 5});
    run(&mut session, "drawing.move", aside);
    let drawn = page(&mut session, 1);
    let by_hand = drawn.things.iter().filter(|own| own.is_moved);
    let by_hand: Vec<&str> = by_hand.map(|own| own.key.as_str()).collect();
    assert_eq!(by_hand, ["front", "top"]);
    assert_eq!(drawn.views.len(), views.len());
    for view in &drawn.views {
        let ends: Vec<[f64; 2]> = drawn
            .lines
            .iter()
            .filter(|line| line.is_edge)
            .flat_map(|line| line.points.iter().copied())
            .collect();
        let is_end = |corner: &&[f64; 3]| {
            let at = view.to_paper(**corner);
            ends.iter().any(|end| is_near(*end, at))
        };
        // From a corner of the room one of the eight lies behind the beam.
        let seen = if view.key == "isometric" { 7 } else { 8 };
        let found = corners.iter().filter(is_end).count();
        assert_eq!(found, seen, "{}: {view:?}", view.key);
    }
}

#[test]
fn a_damaged_file_costs_only_what_makes_no_sense_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let (mut session, _) = Fake::session();
    let id = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 100.0, 200.0);
    run(
        &mut session,
        "drawing.new",
        json!({"views": ["front"], "name": "Riegel"}),
    );
    let hide = json!({"things": ["front/overall/width"]});
    run(&mut session, "drawing.hide", hide);
    run(
        &mut session,
        "file.save",
        json!({"path": path("good.frato")}),
    );
    let good = newest().load::<Value>(&path("good.frato")).unwrap();
    // 0.6.0 knows version 6 and nothing newer.
    assert_eq!(good.source_version, 7);
    let good = good.package.document;
    let plan = good["drawings"]["plans"][0].clone();

    type Damage = fn(&mut Value, &Value);
    let cases: [(&str, Damage, usize, Option<&str>); 16] = [
        ("as it was", |_, _| {}, 1, None),
        (
            "unknown sheathing",
            |own, _| own["plans"][0]["recipe"]["sheathing"] = json!({"future": true}),
            1,
            None,
        ),
        (
            "from a newer version",
            |own, _| {
                own["future"] = json!({"a": [1]});
                own["plans"][0]["later"] = json!("x");
                own["plans"][0]["views"][0]["in_line"] = json!("top");
                own["plans"][0]["changes"]["front/overall/width"]["bold"] = json!(true);
                own["plans"][0]["changes"]["own/7"] = json!({"text": "Hallo"});
            },
            1,
            None,
        ),
        (
            "twice the same number",
            |own, plan| own["plans"] = json!([plan, plan]),
            1,
            Some("1 Plan"),
        ),
        (
            "no plans at all",
            |own, _| own["plans"] = json!([5, null, {}, {"id": 0}, {"id": 3, "recipe": 1}]),
            0,
            Some("5 Pläne"),
        ),
        (
            "wild numbers",
            |own, _| {
                own["last"] = json!(u64::MAX);
                own["plans"][0]["scale"] = json!(1e300);
                own["plans"][0]["foot"] = json!(-1e300);
                own["plans"][0]["views"][0]["at"] = json!([1e300, 0]);
                own["plans"][0]["changes"]["front/name"] = json!({"by": [1e9, 0]});
                // Nobody counts these walls out.
                own["plans"][0]["changes"]["front/height/storey-1to4000000000"] =
                    json!({"hidden": true});
            },
            1,
            Some("4 Einträge"),
        ),
        (
            "other kinds of values",
            |own, _| {
                own["plans"][0]["views"] = json!(5);
                own["plans"][0]["changes"] = json!([1]);
                own["plans"][0]["printed"] = json!("x".repeat(65));
            },
            1,
            Some("3 Einträge"),
        ),
        (
            "more views than a sheet has room for",
            |own, _| own["plans"][0]["recipe"]["views"] = vec!["house"; 13].into(),
            0,
            Some("1 Plan"),
        ),
        (
            "a piece that is nowhere",
            |own, _| {
                let far = json!([3e9, 0, 0]);
                own["plans"][0]["views"][0]["piece"] =
                    json!({"at": {"at": far}, "low": [0, 0], "high": [100, 100]});
            },
            1,
            Some("1 Eintrag"),
        ),
        (
            "more views from all sources than a sheet has room for",
            |own, _| {
                let mut recipe = own["plans"][0]["recipe"].clone();
                recipe["views"] = vec!["house"; 3].into();
                let all = (2..30).map(|id| json!({"id": id, "recipe": recipe}));
                own["plans"][0]["sources"] = all.collect();
            },
            1,
            Some("Einträge"),
        ),
        (
            "views of a source that is gone",
            |own, _| {
                own["plans"][0]["sources"] = json!([{"id": 2, "recipe": 5}]);
                own["plans"][0]["changes"]["s2/top/overall/width"] = json!({"hidden": true});
            },
            1,
            Some("1 Eintrag"),
        ),
        (
            "too long a key and an unknown paper",
            |own, _| {
                own["plans"][0]["paper"] = json!("tapete");
                own["plans"][0]["changes"]["x".repeat(201)] = json!({"hidden": true});
            },
            1,
            Some("2 Einträge"),
        ),
        (
            "far too many changes",
            |own, _| {
                let all = (0..10_002).map(|at| (format!("front/{at:05}"), json!({"hidden": true})));
                own["plans"][0]["changes"] = Value::Object(all.collect());
            },
            1,
            Some("2 Einträge"),
        ),
        (
            "far too many plans",
            |own, plan| {
                let all = (1..=2003).map(|id| {
                    let mut plan = plan.clone();
                    plan["id"] = json!(id);
                    plan
                });
                own["plans"] = all.collect();
            },
            2000,
            Some("3 Pläne"),
        ),
        (
            // One plan twice and one that is not there, a plan of two sets, one with nothing but plans that are not
            // there, one with the number of a plan, no set at all, and a permit without sense.
            "sets that cannot be",
            |own, _| {
                own["sets"] = json!([
                    {"id": 7, "name": "A", "plans": [1, 1, 99], "permit": {"scale": -1, "text": 2}},
                    {"id": 8, "name": "B", "plans": [1]},
                    {"id": 9, "name": "C", "plans": (2..10_002).collect::<Vec<u64>>()},
                    {"id": 1, "name": "D", "plans": [1]},
                    5,
                ]);
            },
            1,
            Some("7 Einträge"),
        ),
        (
            "one number left",
            |own, _| own["last"] = json!(99_999_999),
            1,
            None,
        ),
    ];
    for (label, damage, count, told) in cases {
        let mut document = good.clone();
        damage(&mut document["drawings"], &plan);
        newest()
            .save(&path("bad.frato"), &Package::new(document))
            .unwrap();
        let (mut other, _) = Fake::session();
        let out = run(&mut other, "file.open", json!({"path": path("bad.frato")}));
        assert_eq!(other.drawings().len(), count, "{label}");
        assert_eq!(other.elements()[0].id, id, "{label}");
        let lost = out
            .notes
            .iter()
            .find(|note| note.de.contains("nicht lesbar"));
        match told {
            Some(told) => assert!(lost.unwrap().de.contains(told), "{label}: {lost:?}"),
            None => assert!(lost.is_none(), "{label}: {lost:?}"),
        }
        if count == 1 {
            page(&mut other, 1);
        }
        if label == "unknown sheathing" {
            assert!(
                out.notes
                    .iter()
                    .any(|note| note.en.contains("Riegel") && note.en.contains("sheathing"))
            );
            assert_eq!(
                run(&mut other, "drawing.things", json!({})).value["sheathing"],
                "none"
            );
        }
        if label == "views of a source that is gone" {
            // What was changed on its view does not come to the next one.
            let made = run(&mut other, "drawing.view_add", json!({"view": "top"}));
            assert_eq!(made.value["view"], json!("s3/top"));
        }
        if label == "sets that cannot be" {
            let sets = run(&mut other, "drawing.list", json!({})).value["sets"].clone();
            assert_eq!(sets.as_array().unwrap().len(), 1, "{sets}");
            assert_eq!(sets[0]["drawings"], json!([1]));
        }
        if label == "from a newer version" {
            // It is still there after something else was changed and the drawing was saved.
            let shift = json!({"things": ["front/name"], "up": 1});
            run(&mut other, "drawing.move", shift);
            run(&mut other, "file.save", json!({}));
            let saved = newest().load::<Value>(&path("bad.frato")).unwrap();
            let own = &saved.package.document["drawings"];
            assert_eq!(own["future"], json!({"a": [1]}));
            let own = &own["plans"][0];
            assert_eq!(own["later"], json!("x"));
            assert_eq!(own["views"][0]["in_line"], json!("top"));
            assert_eq!(own["changes"]["own/7"], json!({"text": "Hallo"}));
            assert_eq!(own["changes"]["front/overall/width"]["bold"], json!(true));
        }
        if count < 2000 {
            // A number is never given twice.
            let made = run(&mut other, "drawing.new", json!({}));
            let made = made.value["drawing"].as_u64().unwrap();
            assert!(made > count as u64, "{label}: {made}");
        } else {
            // Sheets of parts that would be too many are counted for whoever asked, and none is made.
            let why = run_err(&mut other, "drawing.new", json!({"parts": []}));
            let CommandError::Refused(why) = why else {
                panic!("{label}: {why:?}");
            };
            assert!(why.de.starts_with("Das wäre"), "{label}: {why:?}");
            assert!(why.de.contains("höchstens 2000"), "{label}: {why:?}");
            assert_eq!(other.drawings().len(), count, "{label}");
        }
        if label == "one number left" {
            // The last plan can be read again, and there is none that could not.
            assert!(other.execute("drawing.new", &json!({})).is_err());
            let set = json!({"drawings": [1]});
            assert!(other.execute("drawing.plan_set", &set).is_err());
            run(&mut other, "file.save", json!({}));
            run(&mut other, "file.open", json!({"path": path("bad.frato")}));
            let ids: Vec<u64> = other.drawings().iter().map(|own| own.id).collect();
            assert_eq!(ids, [1, 100_000_000]);
        }
    }

    // 0.7.0 reads 500 plans, leaves out what is beyond, and would lose it when it saves: it has to refuse more.
    for (count, version) in [(500, 7), (501, 8)] {
        let mut document = good.clone();
        let all = (1..=count).map(|id| {
            let mut plan = plan.clone();
            plan["id"] = json!(id);
            plan
        });
        document["drawings"]["plans"] = all.collect();
        newest()
            .save(&path("many.frato"), &Package::new(document))
            .unwrap();
        let (mut other, _) = Fake::session();
        run(&mut other, "file.open", json!({"path": path("many.frato")}));
        run(&mut other, "file.save", json!({}));
        let saved = newest().load::<Value>(&path("many.frato")).unwrap();
        assert_eq!(saved.source_version, version, "{count} plans");
    }

    // Without a plan any older program that knows the parts opens the drawing.
    run(&mut session, "drawing.delete", json!({}));
    run(&mut session, "file.save", json!({}));
    let empty = newest().load::<Value>(&path("good.frato")).unwrap();
    assert_eq!(empty.source_version, 1);
    // The number of the plan that is gone is not given again.
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path("good.frato")}));
    // Nor is that of one that was undone.
    for number in [2, 3] {
        let made = run(&mut other, "drawing.new", json!({}));
        assert_eq!(made.value["drawing"], json!(number));
        run(&mut other, "edit.undo", json!({}));
    }
}

#[test]
fn printed_plans_are_kept_and_the_plans_of_the_drawing_are_printed_together() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let (mut session, _) = Fake::session();
    let studs = wall(&mut session);
    let print = json!({"path": path("a.pdf"), "name": "Wand", "views": ["front"]});
    run(&mut session, "sheet.plan", print);
    let plan = json!({"path": path("g.pdf"), "storey": "EG"});
    run(&mut session, "sheet.ground_plan", plan);
    run(&mut session, "sheet.permit", json!({"path": path("p.pdf")}));

    // The plans of a permit are named like the others once they are wrong.
    let by = json!({"elements": [studs[2]], "by": [100, 0, 0]});
    run(&mut session, "modify.move", by.clone());
    let printed = run(&mut session, "sheet.check", json!({})).value;
    run(&mut session, "edit.undo", json!({}));
    let permit = printed["plans_out_of_date"].as_array().unwrap().iter();
    let permit = permit.filter_map(Value::as_str);
    let permit = permit.filter(|name| *name != "Wand" && *name != "Grundriss EG");
    let permit: Vec<String> = permit.map(str::to_owned).collect();
    assert!(!permit.is_empty());
    // Without a name there is no telling which of them is meant.
    let error = run_err(&mut session, "drawing.keep", json!({}));
    assert!(matches!(&error, CommandError::BadParameter { name, .. } if name == "plan"));

    for (at, name) in [(1, "wand"), (2, "Grundriss EG")] {
        let kept = run(&mut session, "drawing.keep", json!({"plan": name}));
        assert_eq!(kept.value["drawing"], json!(at), "{kept:?}");
    }
    let names: Vec<String> = session.drawings().into_iter().map(|own| own.name).collect();
    assert_eq!(names, ["Wand", "Grundriss EG"]);
    let states = |session: &mut Session| -> Vec<Value> {
        let list = run(session, "drawing.list", json!({}));
        let rows = list.value["drawings"].as_array().unwrap().clone();
        rows.iter().map(|row| row["up_to_date"].clone()).collect()
    };
    assert_eq!(states(&mut session), [json!(true), json!(true)]);
    // A number that somebody gives a plan stands on its sheet.
    let number = json!({"drawing": 1, "number": "AB-42"});
    run(&mut session, "drawing.edit", number);
    assert!(texts(&page(&mut session, 1))["sheet/title"].contains("AB-42"));

    // A stud moves: both show it and are out of date until they are printed again.
    run(&mut session, "modify.move", by);
    let out_of_date = |session: &mut Session| {
        let answer = run(session, "sheet.check", json!({}));
        answer.value["drawings_out_of_date"].clone()
    };
    assert_eq!(out_of_date(&mut session), json!(["Wand", "Grundriss EG"]));
    let all = json!({"path": path("all.pdf"), "all": true});
    let all = run(&mut session, "drawing.print", all);
    assert_eq!(all.value["plans"].as_array().unwrap().len(), 2, "{all:?}");
    let pdf = std::fs::read(path("all.pdf")).unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    let pages = pdf.matches("/Type /Page").count() - pdf.matches("/Type /Pages").count();
    let lists = all.value["plans"].as_array().unwrap().iter();
    let lists: u64 = lists.map(|own| own["list_sheets"].as_u64().unwrap()).sum();
    assert_eq!(pages as u64, 2 + lists);
    assert_eq!(out_of_date(&mut session), json!([]));
    assert_eq!(states(&mut session), [json!(true), json!(true)]);
}

/// Two timbers of 100 x 1000 one behind the other from Y = 0 to 200, with a bolt M16 (joint 1) through both and two rows of
/// three screws 8 x 160 (the joint it gives back), on a plan of its own at 1:10.
fn bolted(session: &mut Session, fasteners: &Value) -> ([u64; 2], u64) {
    let timbers =
        [0.0, 100.0].map(|y| beam(session, [0.0, y, 0.0], [2000.0, y, 0.0], 100.0, 1000.0));
    let bolt = json!({"start": [400, 0, 100], "direction": [0, 1, 0], "diameter": 16});
    run(session, "fastener.create", bolt);
    let screws = json!({"kind": "screw", "start": [1000, 0, 70], "direction": [0, 1, 0], "diameter": 8,
        "length": 160, "count": 3, "spacing": 60, "rows": 2, "row_spacing": 60});
    let screws = made(&run(session, "fastener.create", screws), "joint");
    let mut plan = json!({"elements": timbers, "views": ["truss"], "paper": "a2"});
    for (key, value) in fasteners.as_object().unwrap() {
        plan[key] = value.clone();
    }
    run(session, "drawing.new", plan);
    run(session, "drawing.edit", json!({"scale": 10}));
    (timbers, screws)
}

#[test]
fn fasteners_on_a_plan_follow_the_model_and_their_labels_stay_where_they_were_put() {
    let (mut session, _) = Fake::session();
    let (timbers, screws) = bolted(&mut session, &json!({}));
    let [bolt_label, label] =
        [(1, "bolt"), (screws, "screw")].map(|(id, kind)| format!("front/fastening/j{id}/{kind}"));
    let drawn = page(&mut session, 1);
    let said = texts(&drawn);
    // 200 of wood, 2 washers of 6, a nut of 14.8 and a turn of 2: 228.8, and the next one to be had is 240.
    assert_eq!(said[&bolt_label], "M16×240");
    assert_eq!(said[&label], "6× 8×160");
    let bore =
        json!({"kind": "bore", "start": [1600, 0, 500], "direction": [0, 1, 0], "diameter": 20});
    let bore = made(&run(&mut session, "fastener.create", bore), "joint");
    let drawn = page(&mut session, 1);
    assert_eq!(
        texts(&drawn)[&format!("front/fastening/j{bore}/hole")],
        "Ø20"
    );
    run(&mut session, "edit.undo", json!({}));
    let up = json!({"things": [label], "up": 12, "right": 5});
    run(&mut session, "drawing.move", up);
    let before = page(&mut session, 1);

    for degrees in [23.0_f64, 61.0, -37.0] {
        let turn = json!({"elements": timbers, "centre": [500, 700, 0], "about": "z", "angle": degrees.to_radians()});
        run(&mut session, "modify.rotate", turn);
        assert_alike(&page(&mut session, 1), &before, &degrees.to_string());
        run(&mut session, "edit.undo", json!({}));
    }
    let mirror = json!({"elements": timbers, "point": [1000, 0, 0], "normal": [1, 0, 0]});
    run(&mut session, "modify.mirror", mirror);
    let mirrored = texts(&page(&mut session, 1));
    assert_eq!(
        [&mirrored[&bolt_label], &mirrored[&label]],
        ["M16×240", "6× 8×160"]
    );
    run(&mut session, "edit.undo", json!({}));

    let more = json!({"joint": screws, "params": {"count": 4}});
    run(&mut session, "joint.edit", more);
    let drawn = page(&mut session, 1);
    assert_eq!(texts(&drawn)[&label], "8× 8×160");
    let [now, then] = [&drawn, &before].map(|page| {
        let mut texts = page.texts.iter();
        let own = texts.find(|own| own.text.text.ends_with("8×160"));
        own.unwrap().text.at
    });
    // The row grew by 60, which is 6 mm on the paper.
    let jump = (now[0] - then[0]).hypot(now[1] - then[1]);
    assert!(jump < 6.1, "{then:?} {now:?}");

    run(&mut session, "joint.delete", json!({"joint": screws}));
    let drawn = page(&mut session, 1);
    assert!(!texts(&drawn).contains_key(&label));
    assert!(says(&drawn, "1 Änderung von Hand"), "{:?}", drawn.notices);
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));
    assert_alike(&page(&mut session, 1), &before, "undone");
}

/// The labels of fasteners on the first plan: what is written there, and nothing for those that are hidden.
fn labels(session: &mut Session) -> BTreeMap<String, String> {
    let drawn = page(session, 1);
    let mut said = texts(&drawn);
    let all = drawn
        .things
        .iter()
        .filter(|own| own.key.contains("/fastening/"));
    all.map(|own| {
        let text = said.remove(&own.key).unwrap_or_default();
        assert_eq!(text.is_empty(), own.is_hidden, "{}", own.key);
        (own.key.clone(), text)
    })
    .collect()
}

#[test]
fn a_label_of_a_row_stays_as_it_was_put_when_the_row_changes() {
    // Three rafters along X at each 1000, and 20 boards of 150 on them at each 200, with a joint of two screws at each
    // crossing.
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let rafters: Vec<u64> = (0..3_i32)
        .map(|at| 1000.0 * f64::from(at))
        .map(|y| beam(s, [0.0, y, 0.0], [4000.0, y, 0.0], 80.0, 160.0))
        .collect();
    let places = (0..20_i32).map(|at| 100.0 + 200.0 * f64::from(at));
    let boards = places
        .clone()
        .map(|x| beam(s, [x, -100.0, 160.0], [x, 2100.0, 160.0], 150.0, 24.0));
    let boards: Vec<u64> = boards.collect();
    let mut joints = Vec::new();
    for y in [0.0, 1000.0, 2000.0] {
        for x in places.clone() {
            let screws = json!({"kind": "screw", "start": [x - 40.0, y, 184], "direction": [0, 0, -1], "diameter": 5,
                "length": 60, "count": 2, "spacing": 80, "along": [1, 0, 0]});
            joints.push(made(&run(s, "fastener.create", screws), "joint"));
        }
    }
    let rafter = rafters[0];
    run(s, "drawing.new", json!({"views": ["top"], "paper": "a1"}));
    // The screws of two boards are 12 apart on the paper, so nothing joins them but the rafter.
    run(s, "drawing.edit", json!({"scale": 10}));
    let label = |joint: usize| format!("top/fastening/j{}/screw", joints[joint]);
    let is = |s: &mut Session, wanted: &[(usize, &str)], what: &str| {
        let wanted = wanted
            .iter()
            .map(|(at, text)| (label(*at), (*text).to_owned()));
        assert_eq!(labels(s), wanted.collect(), "{what}");
    };
    let [full, less] = ["40× 5×60", "38× 5×60"];
    let own = json!({"things": [label(0)]});
    let loosen = |at: usize| ("joint.delete", json!({"joint": joints[at]}));
    is(s, &[(0, full), (20, full), (40, full)], "all");

    run(s, "drawing.hide", own.clone());
    for (step, (id, params), first, others) in [
        ("the fifth joint", loosen(4), 0, full),
        ("the first joint", loosen(0), 1, full),
        (
            "a board",
            ("edit.delete", json!({"elements": [boards[10]]})),
            1,
            less,
        ),
    ] {
        run(s, id, params);
        is(s, &[(first, ""), (20, others), (40, others)], step);
    }
    // 17 joints are left. Nothing of the change is left behind when it is taken back.
    run(s, "drawing.show", json!({"things": [label(1)]}));
    is(s, &[(1, "34× 5×60"), (20, less), (40, less)], "shown");
    run_err(s, "drawing.show", json!({}));
    for _ in 0..5 {
        run(s, "edit.undo", json!({}));
    }

    let place = |s: &mut Session| {
        let drawn = page(s, 1);
        let mut texts = drawn.texts.iter();
        texts.find(|own| own.text.text == less).unwrap().text.at
    };
    let (id, params) = loosen(4);
    run(s, id, params.clone());
    let before = place(s);
    run(s, "edit.undo", json!({}));
    run(s, "drawing.move", json!({"things": [label(0)], "up": 10}));
    run(s, id, params);
    is(s, &[(0, less), (20, full), (40, full)], "moved");
    let after = place(s);
    let by = [after[0] - before[0], after[1] - before[1]];
    assert!(
        by[0].abs() < 1e-6 && (by[1].abs() - 10.0).abs() < 1e-6,
        "{by:?}"
    );
    run(s, "edit.undo", json!({}));
    run(s, "edit.undo", json!({}));

    // Of a rafter in two pieces both follow, each can be shown by itself, and one hidden label hides that of the whole.
    run(s, "drawing.hide", own);
    let half = json!({"elements": [rafter], "point": [2000, 0, 0], "normal": [1, 0, 0]});
    let split = run(s, "modify.split", half).value;
    is(s, &[(0, ""), (10, ""), (20, full), (40, full)], "in two");
    run(s, "drawing.show", json!({"things": [label(0)]}));
    let half = "20× 5×60";
    is(
        s,
        &[(0, half), (10, ""), (20, full), (40, full)],
        "one shown",
    );
    run(s, "modify.merge", json!({"elements": split["pieces"][0]}));
    is(s, &[(0, ""), (20, full), (40, full)], "in one again");
    run(s, "drawing.reset", json!({"things": [label(0)]}));
    is(s, &[(0, full), (20, full), (40, full)], "taken back");
}

/// The values of one line of distances of the first plan, in the order in which they stand.
fn row(page: &DrawnSheet, key: &str) -> Vec<String> {
    let key = format!("front/distances/{key}/");
    let own = page.texts.iter().filter(|own| {
        let at = usize::try_from(own.thing.unwrap()).unwrap();
        page.things[at].key.starts_with(&key)
    });
    own.map(|own| own.text.text.clone()).collect()
}

#[test]
fn distances_go_to_the_place_where_a_carpenter_marks() {
    let post = |x: f64, [z, to]: [f64; 2], width: f64| json!({"start": [x, 0, z], "end": [x, 0, to], "width": width, "height": 100, "up": [0, 1, 0]});
    let lying = |[y, z]: [f64; 2], length: f64, height: f64| json!({"start": [0, y, z], "end": [length, y, z], "width": 100, "height": height});
    let bolt = |start: [f64; 3], direction: [f64; 3], more: Value| {
        let mut own = json!({"start": start, "direction": direction, "diameter": 12});
        for (key, value) in more.as_object().unwrap() {
            own[key] = value.clone();
        }
        own
    };
    let along = [0.0, 1.0, 0.0];
    let cases = [
        // At 45 degrees through two timbers of 100: into the upper one at 1000 on its upper side, and 100 further on into the
        // lower one.
        (
            "slanting bolt",
            [
                lying([0.0, 100.0], 3000.0, 100.0),
                lying([0.0, 0.0], 3000.0, 100.0),
            ],
            bolt([1000.0, 50.0, 200.0], [1.0, 0.0, -1.0], json!({})),
            vec![("e1-", vec!["1000"]), ("e2-", vec!["1100"])],
        ),
        // 80 above the sill, 1 to the side for each 2 down: 40 to the side when it gets there.
        (
            "slanting screw",
            [
                post(1000.0, [100.0, 2000.0], 100.0),
                lying([0.0, 0.0], 3000.0, 100.0),
            ],
            bolt(
                [1000.0, 50.0, 180.0],
                [1.0, 0.0, -2.0],
                json!({"kind": "screw", "diameter": 8, "length": 200}),
            ),
            vec![("e1-", vec!["80"]), ("e2-", vec!["1040"])],
        ),
        // The post reaches from 2000 to 2140 and up to 3000, the tie from 2000 to 2200.
        (
            "crossing",
            [
                post(2000.0, [0.0, 3000.0], 140.0),
                lying([100.0, 2000.0], 5000.0, 200.0),
            ],
            bolt(
                [2050.0, 0.0, 2060.0],
                along,
                json!({"count": 2, "spacing": 80, "along": [0, 0, 1]}),
            ),
            vec![
                ("e1+", vec!["80", "860"]),
                ("e2-", vec!["2050"]),
                // Drawn from the right to the left: 90 to the right edge of the post, 50 to the left one.
                ("e1/", vec!["90", "50"]),
                ("e2/", vec!["60", "80", "60"]),
            ],
        ),
    ];
    for (what, timbers, fastener, wanted) in cases {
        let (mut session, _) = Fake::session();
        let ids = timbers.map(|own| made(&run(&mut session, "beam.create", own), "element"));
        assert_eq!(ids, [1, 2], "{what}");
        let joint = made(&run(&mut session, "fastener.create", fastener), "joint");
        let plan = json!({"elements": ids, "views": ["front"], "paper": "a0", "fasteners_measured": "each"});
        run(&mut session, "drawing.new", plan);
        run(&mut session, "drawing.edit", json!({"scale": 10}));
        let drawn = page(&mut session, 1);
        for (key, wanted) in wanted {
            let key = if key.ends_with('/') {
                format!("{key}j{joint}")
            } else {
                key.to_owned()
            };
            assert_eq!(row(&drawn, &key), wanted, "{what}: {key}");
        }
    }
}

#[test]
fn a_plan_says_which_fasteners_it_does_not_show_or_measure() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let timbers = [0.0, 100.0].map(|y| beam(s, [0.0, y, 0.0], [3000.0, y, 0.0], 100.0, 200.0));
    let mut joints = [(300, 1), (500, 1), (1100, 3)].map(|(x, count)| {
        let own = json!({"start": [x, 0, 100], "direction": [0, 1, 0], "diameter": 12, "count": count, "spacing": 150, "along": [1, 0, 0]});
        made(&run(s, "fastener.create", own), "joint")
    });
    joints.sort_unstable();
    let board = beam(s, [1000.0, -60.0, 0.0], [1300.0, -60.0, 0.0], 40.0, 200.0);
    let plan = json!({"elements": [timbers[0], timbers[1], board], "views": ["front"], "paper": "a1", "fasteners_measured": "each"});
    run(s, "drawing.new", plan);
    run(s, "drawing.edit", json!({"scale": 20}));
    let drawn = page(s, 1);
    let label = format!("front/fastening/j{}/bolt", joints[0]);
    assert_eq!(texts(&drawn)[&label], "5× M12×240, 2 verdeckt");
    // The first two of the row at 1100, 1250 and 1400 lie behind the board.
    let wanted = ["300", "200", "900"];
    assert_eq!(row(&drawn, &format!("e{}-", timbers[0])), wanted);
    assert!(says(&drawn, "2 Bolzen sind"), "{:?}", drawn.notices);

    // At x = 200, 350, ..., 2450 the front board hides 1100 and 1250,
    // the back board only 1100. Each visible end has one circle.
    for (kind, two, one) in [
        ("bore", "2 Bohrungen sind", "1 Bohrung ist"),
        ("peg", "2 Holznägel sind", "1 Holznagel ist"),
    ] {
        let (mut other, _) = Fake::session();
        let timbers =
            [0.0, 100.0].map(|y| beam(&mut other, [0.0, y, 0.0], [3000.0, y, 0.0], 100.0, 200.0));
        let field = json!({"kind": kind, "start": [200, 0, 100], "direction": [0, 1, 0],
            "diameter": 16, "count": 16, "spacing": 150, "along": [1, 0, 0]});
        let joint = made(&run(&mut other, "fastener.create", field), "joint");
        let boards = [(-60.0, 1300.0), (300.0, 1200.0)]
            .map(|(y, end)| beam(&mut other, [1000.0, y, 0.0], [end, y, 0.0], 40.0, 200.0));
        let plan = json!({"elements": [timbers[0], timbers[1], boards[0], boards[1]],
            "views": ["front"], "paper": "a1", "fasteners": "symbol"});
        run(&mut other, "drawing.new", plan);
        let check = |session: &mut Session, notice: &str, back: Option<&str>| {
            let sheet = page(session, 1);
            let circles = |view: &str| {
                let key = format!("{view}/fastener/j{joint}");
                let at = sheet.things.iter().position(|thing| thing.key == key);
                sheet
                    .lines
                    .iter()
                    .filter(|line| {
                        line.points.len() > 2
                            && line.thing.is_some_and(|i| usize::try_from(i).ok() == at)
                    })
                    .count()
            };
            assert_eq!(circles("front"), 14, "{kind}");
            if let Some(view) = back {
                assert_eq!(circles(view), 15, "{kind}");
            }
            assert!(says(&sheet, notice), "{:?}", sheet.notices);
            assert!(!says(&sheet, "Stahlteil") && !says(&sheet, "Bolzen"));
            if kind == "bore" {
                let list = session
                    .hardware_list(frato_command::Language::English)
                    .unwrap();
                assert!(list.rows.is_empty());
            }
        };
        check(&mut other, two, None);
        let added = run(&mut other, "drawing.view_add", json!({"view": "back"}));
        let back = added.value["view"].as_str().unwrap();
        check(&mut other, one, Some(back));
        run(&mut other, "edit.undo", json!({}));
        check(&mut other, two, None);
        run(&mut other, "edit.redo", json!({}));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("signs.frato");
        run(&mut other, "file.save", json!({"path": path}));
        let (mut opened, _) = Fake::session();
        run(&mut opened, "file.open", json!({"path": path}));
        check(&mut opened, one, Some(back));
    }

    // Another timber on top, 23 degrees out of the picture.
    let (sin, cos) = 23.0_f64.to_radians().sin_cos();
    let skew = beam(
        s,
        [0.0, 0.0, 200.0],
        [2000.0 * cos, 2000.0 * sin, 200.0],
        100.0,
        100.0,
    );
    let down = json!({"start": [100, 80, 300], "direction": [0, 0, -1], "diameter": 12});
    run(s, "fastener.create", down);
    let plan = json!({"elements": [timbers[0], timbers[1], skew], "views": ["front"], "fasteners_measured": "each"});
    run(s, "drawing.new", plan);
    let drawn = page(s, 2);
    assert!(row(&drawn, &format!("e{skew}-")).is_empty());
    assert!(
        says(&drawn, "Abstand zum Ende des Holzes"),
        "{:?}",
        drawn.notices
    );
}

#[test]
fn a_plan_measures_the_timber_and_not_its_bolts() {
    // 80 x 200 lying from Y = 0 to 80 and standing from 80 to 160, their axes at 40 and 120, both 2000 long. The bolt goes
    // on for 50 before them.
    let (mut session, _) = Fake::session();
    let lying = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 80.0, 200.0);
    let upright = json!({"start": [900, 160, -1000], "end": [900, 160, 1000], "width": 80, "height": 200, "up": [1, 0, 0]});
    let upright = made(&run(&mut session, "beam.create", upright), "element");
    let bolt = json!({"start": [1000, -50, 100], "direction": [0, 1, 0], "diameter": 16});
    run(&mut session, "fastener.create", bolt);
    run(
        &mut session,
        "drawing.new",
        json!({"elements": [lying, upright]}),
    );
    let values = |session: &mut Session| {
        let drawn = page(session, 1);
        let own = drawn.texts.iter().map(|own| own.text.text.clone());
        own.collect::<Vec<String>>()
    };
    for look in ["symbol", "true", "none"] {
        run(&mut session, "drawing.edit", json!({"fasteners": look}));
        let texts = values(&mut session);
        let has = |text: &str| texts.iter().any(|own| own == text);
        for text in ["40", "120", "160", "2000 × 160 × 2000"] {
            assert!(has(text), "{look}: {text} in {texts:?}");
        }
    }
    // Bolts that are only drawn are none of the model: beside the timber or on it, they change no size, count and label.
    run(
        &mut session,
        "drawing.edit",
        json!({"fasteners": "symbol", "fasteners_measured": "each"}),
    );
    let mut before = values(&mut session);
    for (view, at, to) in [
        ("section", [1300, -200, -500], [1300, 60, -500]),
        ("front", [-300, 40, 100], [500, 40, 100]),
    ] {
        let sign = json!({"kind": "bolt", "view": view, "at": at, "to": to, "diameter": 16});
        run(&mut session, "drawing.sign", sign);
    }
    let mut after = values(&mut session);
    before.sort_unstable();
    after.sort_unstable();
    assert_eq!(after, before);
    run(&mut session, "drawing.edit", json!({"fasteners": "none"}));
    // A plan without fasteners does not list each of them, unless somebody asks for them.
    let is_listed = |params: Value, session: &mut Session| {
        let things = run(session, "drawing.things", params).value["things"].clone();
        let mut things = things.as_array().unwrap().iter();
        things.any(|own| own["kind"] == "fastener")
    };
    assert!(!is_listed(json!({}), &mut session));
    assert!(is_listed(json!({"find": "fastener"}), &mut session));
}

/// The sizes were those with the bolt once. A sheet with those is out of date, and no other one.
#[test]
fn the_state_of_a_sheet_changed_only_where_a_bolt_stands_out() {
    let dir = tempfile::tempdir().unwrap();
    let bolt = json!({"start": [1000, -50, 100], "direction": [0, 1, 0], "diameter": 16});
    let dowel = json!({"kind": "dowel", "start": [1000, 10, 100], "direction": [0, 1, 0], "diameter": 16, "length": 120});
    // The states are those that the program gave before.
    for (what, own, state, is_kept) in [
        ("without", None, "1EAD19D271A2", true),
        ("a dowel in the wood", Some(dowel), "2DBEC17C3FE8", true),
        ("a bolt that stands out", Some(bolt), "CF85F1E6DDDD", false),
    ] {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        beam(s, [0.0, 40.0, 0.0], [2000.0, 40.0, 0.0], 80.0, 200.0);
        let upright = json!({"start": [900, 160, -1000], "end": [900, 160, 1000], "width": 80, "height": 200, "up": [1, 0, 0]});
        run(s, "beam.create", upright);
        if let Some(own) = own {
            run(s, "fastener.create", own);
        }
        let path = dir.path().join(format!("{what}.svg"));
        let made = run(s, "sheet.plan", json!({"path": path, "paper": "a3"}));
        let now = made.value["plans"][0]["fingerprint"].clone();
        assert_eq!(now == json!(state), is_kept, "{what}: {now}");
    }
}

#[test]
fn a_plan_a_view_and_a_joint_say_how_fasteners_are_shown() {
    let (mut session, _) = Fake::session();
    let (timbers, screws) = bolted(&mut session, &json!({"fasteners": "none"}));
    let bolt = "front/fastener/j1";
    let field = format!("front/fastener/j{screws}");
    let shown = |session: &mut Session| {
        let drawn = page(session, 1);
        [bolt, field.as_str()].map(|key| !thing(&drawn, key).is_hidden)
    };
    assert_eq!(shown(&mut session), [false, false], "plan without");
    let steps = [
        ("drawing.show", json!({"things": [bolt]}), [true, false]),
        ("drawing.hide", json!({"things": [bolt]}), [false, false]),
        (
            "drawing.edit",
            json!({"fasteners": "symbol"}),
            [false, true],
        ),
        (
            "drawing.edit",
            json!({"things": [bolt], "fasteners": "true"}),
            [true, true],
        ),
        (
            "drawing.edit",
            json!({"things": [field], "fasteners": "none"}),
            [true, false],
        ),
        ("drawing.show", json!({}), [true, true]),
        (
            "drawing.edit",
            json!({"view": "front", "fasteners": "none"}),
            [true, false],
        ),
        ("drawing.reset", json!({"things": [bolt]}), [false, false]),
        ("drawing.reset", json!({"things": ["front"]}), [true, true]),
        // A label stands for the fasteners that it names.
        (
            "drawing.edit",
            json!({"things": ["front/fastening/j1/bolt"], "fasteners": "none"}),
            [false, true],
        ),
        ("drawing.show", json!({"things": [bolt]}), [true, true]),
    ];
    for (id, params, wanted) in steps {
        run(&mut session, id, params.clone());
        assert_eq!(shown(&mut session), wanted, "{id} {params}");
    }
    // So does one in a view of its own parts, whose key begins with its source.
    let further = json!({"view": "front", "elements": timbers});
    let further = run(&mut session, "drawing.view_add", further).value["view"].clone();
    let further = further.as_str().unwrap();
    assert!(further.starts_with("s2/"), "{further}");
    let label = json!({"things": [format!("{further}/fastening/j1/bolt")], "fasteners": "none"});
    run(&mut session, "drawing.edit", label);
    let drawn = page(&mut session, 1);
    assert!(thing(&drawn, &format!("{further}/fastener/j1")).is_hidden);
    run(&mut session, "edit.undo", json!({}));
    run(&mut session, "edit.undo", json!({}));

    // The joint is shown as a whole, and the answer says what it holds.
    let own = json!({"things": [bolt, field], "fasteners": "true"});
    let said = run(&mut session, "drawing.edit", own).notes;
    let named = format!("Verbindung #1: 1 Bolzen; Verbindung #{screws}: 6 Schrauben.");
    assert!(
        said.iter().any(|note| note.de.ends_with(&named)),
        "{said:?}"
    );
    let measured = json!({"fasteners_measured": "each"});
    run(&mut session, "drawing.edit", measured);
    let state = fingerprint(&session);
    for params in [
        json!({"view": "front"}),
        json!({"things": [bolt]}),
        json!({"things": ["front/name"], "fasteners": "none"}),
        json!({"fasteners": "large"}),
    ] {
        run_err(&mut session, "drawing.edit", params);
    }
    assert_eq!(fingerprint(&session), state);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("f.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let before = page(&mut session, 1);
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path}));
    assert_alike(&page(&mut other, 1), &before, "from the file");
}

#[test]
fn a_change_taken_back_while_the_picture_is_worked_out_leaves_no_error() {
    let (mut session, _) = Fake::session();
    let studs = wall(&mut session);
    let views = json!({"views": ["front", "back", "left", "right", "top", "iso"], "hidden": true});
    let made = run(&mut session, "drawing.new", views);
    let id = made.value["drawing"].as_u64().unwrap();
    // The first view may be done before the second change stops the work, so it is tried more than once.
    for turn in 1..=5 {
        let shift = json!({"elements": [studs[1]], "by": [turn, 0, 0]});
        run(&mut session, "modify.move", shift.clone());
        session.wait_idle();
        assert!(session.drawing_sheet(id).unwrap().is_working);
        run(&mut session, "modify.move", shift);
        session.drawing_sheet(id);
        run(&mut session, "edit.undo", json!({}));
        page(&mut session, id);
    }
}

#[test]
fn what_is_hidden_never_passes_to_a_neighbour() {
    type Step = (&'static str, Value);
    struct Case {
        draw: Vec<Step>,
        /// One thing that is hidden, and what takes it away.
        hidden: &'static str,
        taken: Step,
        /// What is like it, and stays or comes in its place.
        others: Vec<&'static str>,
        /// What is drawn there once more, and the thing that comes of it.
        anew: Option<(Step, &'static str)>,
    }
    let timber = |start: [f64; 3], end: [f64; 3], width: f64, height: f64| {
        let own = json!({"start": start, "end": end, "width": width, "height": height});
        ("beam.create", own)
    };
    let bore = |z: f64| {
        let own =
            json!({"elements": [1], "start": [0, -60, z], "direction": [0, 1, 0], "diameter": 14});
        ("joint.drill", own)
    };
    // A post with a hole each from joints 1 to 4. A new one at the place of the first or the last is from joint 5.
    let places = [500.0, 1000.0, 1700.0, 2600.0];
    let bored = |hidden, joint: usize, others| {
        let post = timber([0.0; 3], [0.0, 0.0, 3000.0], 120.0, 120.0);
        // It says which side is the front, however both are turned.
        let sill = timber([60.0, 0.0, -100.0], [2000.0, 0.0, -100.0], 120.0, 100.0);
        let plan = json!({"views": ["truss"], "bores": true});
        let draw = [post, sill].into_iter().chain(places.map(bore));
        Case {
            draw: draw.chain([("drawing.new", plan)]).collect(),
            hidden,
            taken: ("joint.delete", json!({"joint": joint})),
            others,
            anew: Some((bore(places[joint - 1]), "front/chain/left/e1j5")),
        }
    };
    let [one, two, three, four] = [
        "front/chain/left/e1j1",
        "front/chain/left/e1j2",
        "front/chain/left/e1j3",
        "front/chain/left/e1j4",
    ];
    // A wall and beside it a hall of two rows of posts, all of them measured on the plan of a house.
    let mut hall: Vec<Step> = Vec::new();
    for (x, y) in [5000.0, 6500.0, 8100.0]
        .map(|x| [(x, 0.0), (x, 2000.0)])
        .concat()
    {
        hall.push(timber([x, y, 0.0], [x, y, 2500.0], 120.0, 120.0));
    }
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "layers": "ständer 160"});
    hall.push(("wall.create", wall));
    hall.push(("drawing.new", json!({"paper": "a2"})));
    let dowels = json!({"kind": "dowel", "start": [100, 0, 100], "direction": [0, 1, 0], "diameter": 12,
        "count": 3, "spacing": 60, "plate": 10, "plate_at": 40});
    // Axis B of the first grid lies at 3000, that of the second at 2000.
    let grid = |x: &str| ("aid.grid", json!({"x_distances": x, "y_distances": "3000"}));
    let screws = |screw: &str| {
        let own = json!({"situation": "joint", "screw": screw});
        ("wall.screws", own)
    };
    let by_rule = json!({"name": "Haus", "situation": "joint", "longest": 5000});
    let long = json!({"start": [0, 0, 0], "end": [8000, 0, 0], "height": 2700});
    let cases = [
        bored(one, 1, vec![two, three, four]),
        bored(four, 4, vec![one, two, three]),
        Case {
            draw: hall,
            hidden: "front/length/below",
            taken: ("wall.delete", json!({"wall": 1})),
            others: vec!["front/length/below-loose"],
            anew: None,
        },
        // The dowels become bolts, and the plate stays.
        Case {
            draw: vec![
                timber([0.0; 3], [2000.0, 0.0, 0.0], 100.0, 200.0),
                timber([0.0, 100.0, 0.0], [2000.0, 100.0, 0.0], 100.0, 200.0),
                ("fastener.create", dowels),
                ("drawing.new", json!({"views": ["truss"], "paper": "a2"})),
            ],
            hidden: "front/fastening/j1/dowel",
            taken: (
                "joint.edit",
                json!({"joint": 1, "params": {"kind": "bolt"}}),
            ),
            others: vec!["front/fastening/j1/bolt", "front/fastening/j1/plate"],
            anew: None,
        },
        Case {
            draw: vec![
                timber([0.0; 3], [0.0, 0.0, 2500.0], 120.0, 120.0),
                timber([3000.0, 0.0, 0.0], [3000.0, 0.0, 2500.0], 120.0, 120.0),
                grid("3000"),
                grid("2000"),
                ("drawing.new", json!({"views": ["front"]})),
            ],
            hidden: "front/grid/B~1of2",
            taken: ("aid.delete", json!({"aid": 2})),
            others: vec!["front/grid/B"],
            anew: None,
        },
        // A row that the rule makes once more is from another joint.
        Case {
            draw: vec![
                ("detail.choose", json!({"name": "Holzrahmen 160"})),
                ("wall.create", long),
                ("detail.save", json!({"name": "Haus", "wall": 1})),
                ("detail.rule", by_rule),
                ("wall.edit", json!({"wall": 1, "details": "Haus"})),
                screws("usual"),
                ("drawing.new", json!({"paper": "a2"})),
            ],
            hidden: "front/fastening/j1/screw",
            taken: screws("none"),
            others: Vec::new(),
            anew: Some((screws("usual"), "front/fastening/j2/screw")),
        },
    ];
    // What is hidden by itself, and not with what it belongs to.
    let hidden = |s: &mut Session, own: &str| -> Vec<String> {
        let drawn = page(s, 1);
        let all = drawn.things.iter().filter(|thing| thing.is_hidden);
        let all = all.filter(|thing| !thing.key.starts_with(&format!("{own}/")));
        all.map(|thing| thing.key.clone()).collect()
    };
    let told = "1 Änderung von Hand";
    for case in cases {
        let what = case.hidden;
        let (mut session, _) = Fake::session();
        let s = &mut session;
        let dir = tempfile::tempdir().unwrap();
        let path = json!({"path": dir.path().join("a.frato")});
        let kept = |s: &mut Session| {
            run(s, "file.save", path.clone());
            run(s, "file.open", path.clone());
        };
        for (id, params) in case.draw {
            run(s, id, params);
        }
        thing(&page(s, 1), what);
        run(s, "drawing.hide", json!({"things": [what]}));
        kept(s);
        assert_eq!(hidden(s, what), [what], "opened");
        let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
        let quarter = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": std::f64::consts::FRAC_PI_2});
        // The grid of a building does not turn with its timbers.
        if !what.contains("/grid/") {
            run(s, "modify.rotate", quarter);
            assert_eq!(hidden(s, what), [what], "turned");
            run(s, "edit.undo", json!({}));
        }

        let (id, params) = case.taken;
        run(s, id, params);
        let drawn = page(s, 1);
        for other in &case.others {
            thing(&drawn, other);
        }
        assert!(drawn.things.iter().all(|own| !own.is_hidden), "{what}");
        assert!(says(&drawn, told), "{what}: {:?}", drawn.notices);
        run(s, "edit.undo", json!({}));
        assert_eq!(hidden(s, what), [what], "undone");
        assert!(!says(&page(s, 1), told), "{what}");
        run(s, "edit.redo", json!({}));

        kept(s);
        if let Some(((id, params), new)) = case.anew {
            run(s, id, params);
            assert!(!thing(&page(s, 1), new).is_hidden, "{what}");
        }
        let drawn = page(s, 1);
        assert!(drawn.things.iter().all(|own| !own.is_hidden), "{what}");
        assert!(says(&drawn, told), "{what}: {:?}", drawn.notices);
    }
}

#[test]
fn sheathing_rows_face_the_viewer_and_follow_the_rule_and_their_keys() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rows.frato");
    let (mut s, _) = Fake::session();
    let wall = json!({"start":[0,0,0],"end":[1250,0,0],"height":2500,"side":"left","layers":"platte 15 OSB; ständer 160"});
    run(&mut s, "wall.create", wall);
    run(&mut s, "wall.frame", json!({"wall":1,"top_plates":1}));
    let ids: Vec<_> = s.elements().iter().map(|p| p.id).collect();
    let rule = json!({"elements":ids,"size":"1,8x65","edge":150,"field":300});
    run(&mut s, "sheathing.fasten", rule);
    let plan = json!({"views":["front","back","left"],"layers":"all","paper":"a1","language":"de","name":"OSB"});
    run(&mut s, "drawing.new", plan);
    run(&mut s, "drawing.edit", json!({"scale":20}));
    let plain = page(&mut s, 1);
    assert!(
        !plain
            .things
            .iter()
            .any(|thing| thing.key.contains("/fixing/"))
    );
    let done = run(&mut s, "drawing.edit", json!({"sheathing":"rows"}));
    let before = page(&mut s, 1);
    assert!(
        done.notes.iter().any(|n| n.de.contains("5 Reihen, 1 Text")),
        "{:?}",
        done.notes
    );
    let rows = s.sheathing_rows(&[]);
    let sheet = rows[0].sheet.0;
    let field = rows.iter().find(|r| !r.is_edge).unwrap();
    let key = format!("front/{}", field.key);
    let label = format!("front/fixing/e{sheet}/text");
    // Four edge rows and the middle stud. The back and side views have none.
    let all: Vec<_> = before
        .things
        .iter()
        .filter(|t| t.key.contains("/fixing/"))
        .collect();
    assert_eq!(all.len(), 6);
    assert!(all.iter().all(|t| t.key.starts_with("front/")));
    assert_eq!(texts(&before)[&label], "Kl 1,8x65 e = 150 / 300");
    // Half the sheet width: 625 / 20 = 31.25 on paper.
    let left = thing(&before, &format!("front/part/e{sheet}")).low[0];
    assert!((thing(&before, &key).low[0] - left - 31.25).abs() < 0.01);
    let keys: Vec<_> = all
        .iter()
        .filter(|t| t.key != label)
        .map(|t| &t.key)
        .collect();
    run(&mut s, "drawing.hide", json!({"things":keys}));
    assert!(!texts(&page(&mut s, 1)).contains_key(&label));
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "drawing.move", json!({"things":[label],"right":4}));
    run(&mut s, "drawing.hide", json!({"things":[key]}));
    printed(&mut s, &dir.path().join("rows.svg"), 1);
    run(
        &mut s,
        "sheathing.fasten",
        json!({"elements":ids,"edge":100}),
    );
    let changed = page(&mut s, 1);
    assert_eq!(texts(&changed)[&label], "Kl 1,8x65 e = 100 / 300");
    assert_eq!(thing(&changed, &label).moved, [4.0, 0.0]);
    assert!(thing(&changed, &key).is_hidden);
    let state = run(&mut s, "drawing.list", json!({}));
    assert_eq!(state.value["drawings"][0]["up_to_date"], false);
    let save = |s: &mut Session| {
        run(s, "file.save", json!({"path":path}));
        newest().load::<Value>(&path).unwrap().source_version
    };
    assert_eq!(save(&mut s), 8);
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path":path}));
    // Compare after saving: only then does the title block have the file name.
    assert_alike(&page(&mut s, 1), &page(&mut other, 1), "opened");
    run(&mut other, "drawing.edit", json!({"sheathing":"none"}));
    assert_eq!(save(&mut other), 7);
    run(&mut other, "edit.undo", json!({}));
    assert_eq!(save(&mut other), 8);
    run(&mut s, "edit.delete", json!({"elements":[sheet]}));
    let gone = page(&mut s, 1);
    assert!(says(&gone, "Befestigungsreihe"), "{:?}", gone.notices);
    run(&mut s, "edit.undo", json!({}));
    assert!(thing(&page(&mut s, 1), &key).is_hidden);
}

/// The third edge used to be the top before the opening, the sill afterwards.
/// Nor is the part of the joint below the sill the whole side of the sheet.
#[test]
fn hiding_a_row_does_not_hide_another_after_an_opening_changes() {
    let (mut s, _) = Fake::session();
    let wall = json!({"start":[0,0,0],"end":[3000,0,0],"height":2500,"side":"left","layers":"platte 15 OSB; ständer 160"});
    run(&mut s, "wall.create", wall);
    run(&mut s, "wall.frame", json!({"wall":1,"top_plates":1}));
    let ids: Vec<_> = s.elements().iter().map(|p| p.id).collect();
    run(
        &mut s,
        "sheathing.fasten",
        json!({"elements":ids,"size":"1,8x65","edge":100}),
    );
    let plan = json!({"views":["front"],"layers":"all","paper":"a1","sheathing":"rows"});
    run(&mut s, "drawing.new", plan);
    let first = s.sheathing_rows(&[])[0].sheet.0;
    let key = |page: &DrawnSheet, edge: &str| {
        let start = format!("front/fixing/e{first}/edge-{edge}");
        page.things
            .iter()
            .find(|t| t.key.starts_with(&start))
            .unwrap()
            .key
            .clone()
    };
    let top = key(&page(&mut s, 1), "top-");
    run(
        &mut s,
        "sheathing.fasten",
        json!({"elements":[first],"only":true,"edge":150,"size":"1,8x65"}),
    );
    let labels = texts(&page(&mut s, 1))
        .into_keys()
        .filter(|k| k.contains("/fixing/"))
        .count();
    assert_eq!(labels, 2, "one exception and two equal sheets");
    run(&mut s, "edit.undo", json!({}));
    let window = json!({"wall":1,"position":1500,"measure":"middle","width":800,"height":1000,"sill":900,"kind":"window"});
    let asleep = |s: &mut Session| {
        let now = page(s, 1);
        assert!(says(&now, "Befestigungsreihe"), "{:?}", now.notices);
        assert!(
            !now.things
                .iter()
                .any(|t| t.key.contains("/fixing/") && t.is_hidden)
        );
    };
    run(&mut s, "drawing.hide", json!({"things":[top]}));
    run(&mut s, "wall.opening", window.clone());
    asleep(&mut s);
    run(&mut s, "edit.undo", json!({}));
    assert!(thing(&page(&mut s, 1), &top).is_hidden);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "wall.opening", window);
    let before = page(&mut s, 1);
    let hidden = ["2of8-", "4of8-"].map(|edge| key(&before, edge));
    run(&mut s, "drawing.hide", json!({"things":hidden}));
    for change in [
        json!({"opening":1,"remove":true}),
        json!({"opening":1,"position":1550,"measure":"middle","sill":950}),
    ] {
        run(&mut s, "wall.opening", change);
        asleep(&mut s);
        run(&mut s, "edit.undo", json!({}));
        let restored = page(&mut s, 1);
        assert!(hidden.iter().all(|k| thing(&restored, k).is_hidden));
    }
}
