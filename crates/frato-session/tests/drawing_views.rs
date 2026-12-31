//! The views of a plan that is kept: further ones beside the first, details, pieces, what stands in line, and that all of it
//! follows the parts. What was changed by hand on dimensions and numbers is in `drawings.rs`.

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
use frato_command::{CommandHost, DrawnSheet, DrawnThing, DrawnView};
use frato_io_native::Package;
use frato_session::Session;
use serde_json::{Value, json};

/// The picture of plan 1, once it is there.
fn page(session: &mut Session) -> Arc<DrawnSheet> {
    loop {
        let state = session.drawing_sheet(1).unwrap();
        if !state.is_working {
            assert!(state.refused.is_none(), "{:?}", state.refused);
            return state.sheet.unwrap();
        }
        session.wait_idle();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn view<'a>(page: &'a DrawnSheet, key: &str) -> &'a DrawnView {
    let found = page.views.iter().find(|view| view.key == key);
    found.unwrap_or_else(|| {
        let keys: Vec<&str> = page.views.iter().map(|view| view.key.as_str()).collect();
        panic!("no {key} in {keys:?}")
    })
}

fn thing<'a>(page: &'a DrawnSheet, key: &str) -> &'a DrawnThing {
    let found = page.things.iter().find(|thing| thing.key == key);
    found.unwrap_or_else(|| {
        let keys: Vec<&str> = page.things.iter().map(|thing| thing.key.as_str()).collect();
        panic!("no {key} in {keys:?}")
    })
}

fn names(page: &DrawnSheet) -> Vec<&str> {
    page.views.iter().map(|view| view.name.as_str()).collect()
}

/// What is written of the things with keys that begin like this.
fn texts(page: &DrawnSheet, begins: &str) -> Vec<String> {
    let own = page.texts.iter().filter(|own| {
        let at = usize::try_from(own.thing.unwrap()).unwrap();
        page.things[at].key.starts_with(begins)
    });
    own.map(|own| own.text.text.clone()).collect()
}

fn is_near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

fn wide(view: &DrawnView) -> f64 {
    view.high[0] - view.low[0]
}

fn high(view: &DrawnView) -> f64 {
    view.high[1] - view.low[1]
}

/// The same lines and texts at the same places. What the names say may be different.
fn assert_alike(one: &DrawnSheet, two: &DrawnSheet, what: &str) {
    assert_same_places(one, two, what);
    assert_eq!(one.lines.len(), two.lines.len(), "{what}");
    for (a, b) in one.lines.iter().zip(&two.lines) {
        let is_same = a.points.len() == b.points.len()
            && a.points
                .iter()
                .flatten()
                .zip(b.points.iter().flatten())
                .all(|(a, b)| is_near(*a, *b));
        assert!(is_same, "{what}: {a:?} {b:?}");
    }
}

fn assert_same_places(one: &DrawnSheet, two: &DrawnSheet, what: &str) {
    let places = |page: &DrawnSheet| -> Vec<(String, [f64; 2])> {
        let things = page.things.iter().filter(|own| own.key != "sheet/title");
        things.map(|own| (own.key.clone(), own.low)).collect()
    };
    let [one, two] = [places(one), places(two)];
    let keys = |own: &[(String, [f64; 2])]| -> Vec<String> {
        own.iter().map(|(key, _)| key.clone()).collect()
    };
    assert_eq!(keys(&one), keys(&two), "{what}");
    for ((key, a), (other, b)) in one.iter().zip(&two) {
        let is_same = is_near(a[0], b[0]) && is_near(a[1], b[1]);
        assert!(is_same, "{what}: {key} {a:?} {other} {b:?}");
    }
}

/// A wall 4000 long, seen from the front at 1:20 on A2, and the left faces of its studs with their numbers. The studs are
/// 60 wide and stand every 625.
fn planned_wall(session: &mut Session, views: Value) -> BTreeMap<i64, u64> {
    planned_wall_with(session, views, "ständer 160", "framing")
}

fn planned_wall_with(
    session: &mut Session,
    views: Value,
    layers: &str,
    shown: &str,
) -> BTreeMap<i64, u64> {
    let line = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "layers": layers, "storey": "EG"});
    run(session, "wall.create", line);
    run(session, "list.number", json!({"purpose": "production"}));
    run(
        session,
        "drawing.new",
        json!({"paper": "a2", "views": views, "layers": shown}),
    );
    run(session, "drawing.edit", json!({"scale": 20}));
    let mut studs = BTreeMap::new();
    for part in session.elements() {
        let place = session.place(part.id).unwrap();
        if place.high[0] - place.low[0] < 100.0 && place.high[2] - place.low[2] > 2000.0 {
            studs.insert(place.low[0].round() as i64, part.id);
        }
    }
    studs
}

fn add(session: &mut Session, params: Value) -> String {
    let made = run(session, "drawing.view_add", params);
    made.value["view"].as_str().unwrap().to_owned()
}

#[test]
fn views_in_line_stay_so_by_the_places_of_the_building() {
    let (mut session, _) = Fake::session();
    let studs = planned_wall(&mut session, json!(["front"]));
    let top = add(&mut session, json!({"view": "top"}));
    let left = *studs.keys().nth(2).unwrap() as f64;
    let plumb = |page: &DrawnSheet| {
        for place in [[left, 0.0, 0.0], [0.0, 500.0, 0.0]] {
            let at = |key: &str| view(page, key).to_paper(place)[0];
            assert!(is_near(at("front"), at(&top)), "{:?}", page.views);
        }
    };
    let before = page(&mut session);
    plumb(&before);
    assert!(view(&before, &top).high[1] < view(&before, "front").low[1]);

    // 500 more to the left are 25 on the paper, and the first view keeps its corner.
    run(
        &mut session,
        "wall.edit",
        json!({"wall": 1, "start": [-500, 0, 0]}),
    );
    let after = page(&mut session);
    plumb(&after);
    for key in ["front", top.as_str()] {
        let more = wide(view(&after, key)) - wide(view(&before, key));
        assert!(is_near(more, 25.0), "{key} {more}");
    }
    assert_eq!(view(&after, "front").low, view(&before, "front").low);
    run(&mut session, "edit.undo", json!({}));

    // Pulled along they stay in line, and one that is untied goes alone.
    let at = |page: &DrawnSheet, key: &str| view(page, key).low;
    let moved = |session: &mut Session, params: Value| -> [[f64; 2]; 2] {
        let old = page(session);
        run(session, "drawing.move", params);
        let new = page(session);
        ["front", top.as_str()].map(|key| [0, 1].map(|i| at(&new, key)[i] - at(&old, key)[i]))
    };
    let is_moved = |is: [[f64; 2]; 2], wanted: [[f64; 2]; 2]| {
        let all = is.iter().flatten().zip(wanted.iter().flatten());
        assert!(
            all.clone().all(|(a, b)| is_near(*a, *b)),
            "{is:?} {wanted:?}"
        );
    };
    let own = moved(&mut session, json!({"things": [top], "right": 7, "up": -3}));
    is_moved(own, [[7.0, 0.0], [7.0, -3.0]]);
    let own = moved(
        &mut session,
        json!({"things": [top], "right": 7, "in_line": false}),
    );
    is_moved(own, [[0.0, 0.0], [7.0, 0.0]]);
    let own = moved(&mut session, json!({"things": ["front"], "right": -7}));
    is_moved(own, [[-7.0, 0.0], [0.0, 0.0]]);
    let tied = json!({"view": top, "in_line": true});
    run(&mut session, "drawing.view_edit", tied);
    plumb(&page(&mut session));

    // `front` alone looks along the axes of the drawing whichever way the wall runs, and so does what is added to it.
    let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": 0.4});
    run(&mut session, "modify.rotate", turn);
    plumb(&page(&mut session));
}

#[test]
fn a_detail_shows_its_piece_and_goes_with_its_part() {
    let (mut session, _) = Fake::session();
    let studs = planned_wall(&mut session, json!(["front"]));
    let (left, stud) = studs
        .iter()
        .nth(2)
        .map(|(at, id)| (*at as f64, *id))
        .unwrap();
    let detail = json!({"view": "detail", "of": "front", "scale": 5,
        "from": [left - 170.0, 0, -50], "to": [left + 230.0, 0, 250]});
    let key = add(&mut session, detail);
    let before = page(&mut session);
    let own = view(&before, &key);
    // 400 x 300 at 1:5.
    assert!(
        is_near(wide(own), 80.0) && is_near(high(own), 60.0),
        "{own:?}"
    );
    assert_eq!(own.name, "Detail A");
    let written = texts(&before, &format!("{key}/name"));
    assert_eq!(written, ["Detail A", "1:5"]);
    // Its letter stands in the view that it is from.
    assert_eq!(texts(&before, "front/ring"), ["A"]);

    // The foot of the stud is 60 wide and 12 on the paper, 170 / 5 = 34 from the left edge.
    let stands = |page: &DrawnSheet, left: f64| {
        let own = view(page, &key);
        let lines = page.lines.iter().filter(|line| line.is_edge);
        let ends = lines.flat_map(|line| line.points.iter());
        let inside = |at: &&[f64; 2]| {
            at[0] >= own.low[0] - 0.01
                && at[0] <= own.high[0] + 0.01
                && at[1] >= own.low[1] - 0.01
                && at[1] <= own.high[1] + 0.01
        };
        let ends: Vec<f64> = ends.filter(inside).map(|at| at[0] - own.low[0]).collect();
        for wanted in [34.0, 46.0] {
            assert!(
                ends.iter().any(|x| is_near(*x, wanted)),
                "{wanted} {ends:?}"
            );
        }
        assert!(is_near(
            own.to_paper([left, 0.0, 0.0])[0] - own.low[0],
            34.0
        ));
    };
    stands(&before, left);
    let by = json!({"elements": [stud], "by": [100, 0, 0]});
    run(&mut session, "modify.move", by);
    let after = page(&mut session);
    stands(&after, left + 100.0);
    assert_eq!(view(&after, &key).low, own.low);

    // Without the stud it stays where it was, and nothing falls over.
    run(&mut session, "edit.delete", json!({"elements": [stud]}));
    let gone = page(&mut session);
    let own = view(&gone, &key);
    assert!(is_near(
        own.to_paper([left + 100.0, 0.0, 0.0])[0] - own.low[0],
        34.0
    ));
}

#[test]
fn a_piece_has_only_the_dimensions_of_what_is_in_it() {
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["front"]));
    let whole = page(&mut session);
    // The axes of the studs, which are 60 wide: the first and the last one stand at the ends of the wall.
    let all = [30, 625, 1250, 1875, 2500, 3125, 3750, 3970].map(|at| at.to_string());
    assert_eq!(texts(&whole, "front/chain/below"), all);
    let heights = texts(&whole, "front/chain/left");
    let [out_level, out_upright] = [
        "Maße unten zählen vom linken Ende",
        "Maße links zählen vom unteren Ende",
    ];
    // Where the piece begins and ends, how many of the studs before and in it, and whether the end of the wall and the
    // floor are outside of it, so that the sheet has to say from where the values count.
    for (from, to, before, own, is_out) in [
        ([-100, -500], [2000, 5000], 0, 4, [false, false]),
        ([1000, -500], [3000, 5000], 2, 3, [true, false]),
        ([3000, -500], [4100, 5000], 5, 3, [true, false]),
        ([-100, -500], [4100, 1500], 0, 8, [false, false]),
        ([1000, 1000], [3000, 5000], 2, 3, [true, true]),
    ] {
        let piece =
            json!({"view": "front", "from": [from[0], 0, from[1]], "to": [to[0], 0, to[1]]});
        run(&mut session, "drawing.view_edit", piece.clone());
        let cut = page(&mut session);
        assert_eq!(
            texts(&cut, "front/chain/below"),
            all[before..before + own],
            "{piece}"
        );
        let in_piece = heights.iter().filter(|text| {
            let at: i32 = text.parse().unwrap();
            from[1] <= at && at <= to[1]
        });
        let in_piece: Vec<&String> = in_piece.collect();
        assert!(!in_piece.is_empty());
        assert_eq!(
            texts(&cut, "front/chain/left").iter().collect::<Vec<_>>(),
            in_piece,
            "{piece}"
        );
        let remarks = texts(&cut, "sheet/remarks").concat();
        let says = [out_level, out_upright].map(|own| remarks.contains(own));
        assert_eq!(says, is_out, "{piece}: {remarks}");
        // Without the line there are no values to explain.
        let hide = json!({"things": ["front/chain/below"]});
        run(&mut session, "drawing.hide", hide);
        let remarks = texts(&page(&mut session), "sheet/remarks").concat();
        let says = [out_level, out_upright].map(|own| remarks.contains(own));
        assert_eq!(says, [false, is_out[1]], "{piece}: {remarks}");
        for _ in 0..2 {
            run(&mut session, "edit.undo", json!({}));
        }
    }
    // What is hidden on the whole view is hidden on a piece of it, and the other way round.
    let value = whole
        .texts
        .iter()
        .find(|own| own.text.text == "1875")
        .unwrap();
    let value = whole.things[usize::try_from(value.thing.unwrap()).unwrap()]
        .key
        .clone();
    run(&mut session, "drawing.hide", json!({"things": [value]}));
    let piece = json!({"view": "front", "from": [1000, 0, -500], "to": [3000, 0, 5000]});
    run(&mut session, "drawing.view_edit", piece.clone());
    assert_eq!(
        texts(&page(&mut session), "front/chain/below"),
        ["1250", "2500"]
    );
    for _ in 0..2 {
        run(&mut session, "edit.undo", json!({}));
    }
    run(&mut session, "drawing.view_edit", piece);
    let cut = page(&mut session);
    assert!(is_near(wide(view(&cut, "front")), 100.0));
    let has_overall = |page: &DrawnSheet| {
        page.things
            .iter()
            .any(|own| own.key == "front/overall/width")
    };
    assert!(has_overall(&whole) && !has_overall(&cut));
    // What is seen of it stays where it was on the paper.
    let at = |page: &DrawnSheet| view(page, "front").to_paper([1250.0, 0.0, 0.0]);
    assert!(is_near(at(&whole)[0], at(&cut)[0]) && is_near(at(&whole)[1], at(&cut)[1]));

    run(
        &mut session,
        "drawing.view_edit",
        json!({"view": "front", "whole": true}),
    );
    assert_alike(&page(&mut session), &whole, "whole again");
}

#[test]
fn letters_and_keys_belong_to_one_view_for_good() {
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["front"]));
    let cut = |x: f64| json!({"view": "section", "at": [x, 0, 1000], "of": "front"});
    let first = add(&mut session, cut(900.0));
    let second = add(&mut session, cut(2100.0));
    let drawn = page(&mut session);
    assert_eq!(
        [&first, &second].map(|key| view(&drawn, key).name.as_str()),
        ["Schnitt A–A", "Schnitt B–B"]
    );
    run(&mut session, "drawing.view_delete", json!({"view": first}));
    let drawn = page(&mut session);
    assert_eq!(view(&drawn, &second).name, "Schnitt B–B");
    assert_eq!(texts(&drawn, "front/trace"), ["B", "B"]);
    let third = add(&mut session, cut(3300.0));
    assert_eq!(view(&page(&mut session), &third).name, "Schnitt C–C");

    // The same side twice: two views, no key twice, and a chain moved in one stays in the other.
    let again = add(&mut session, json!({"view": "front"}));
    let drawn = page(&mut session);
    let keys: BTreeSet<&str> = drawn.things.iter().map(|own| own.key.as_str()).collect();
    assert_eq!(keys.len(), drawn.things.len(), "{keys:?}");
    let chain = format!("{again}/chain/below");
    let down = json!({"things": [chain], "up": -5});
    run(&mut session, "drawing.move", down);
    let moved = page(&mut session);
    assert_eq!(thing(&moved, &chain).moved, [0.0, -5.0]);
    assert_eq!(
        thing(&moved, "front/chain/below"),
        thing(&drawn, "front/chain/below")
    );

    // A view of a second wall names that one. When it is gone, the next wall is the third, or the view would show it.
    let ids = |session: &Session| -> BTreeSet<u64> {
        session.elements().iter().map(|own| own.id).collect()
    };
    let line = json!({"start": [0, 3000, 0], "end": [2000, 3000, 0], "layers": "ständer 160"});
    let first = ids(&session);
    run(&mut session, "wall.create", line.clone());
    let second: Vec<u64> = ids(&session).difference(&first).copied().collect();
    add(
        &mut session,
        json!({"view": "front", "elements": second.clone()}),
    );
    run(&mut session, "edit.delete", json!({"elements": second}));
    run(&mut session, "wall.create", line);
    let end = |wall: u32| json!({"wall": wall, "end": [2500, 3000, 0]});
    run_err(&mut session, "wall.edit", end(2));
    run(&mut session, "wall.edit", end(3));
}

/// A plan with a bit of everything that a view can have.
fn full_plan(session: &mut Session) -> Vec<(&'static str, Value)> {
    // This set of views turns with the wall.
    let studs = planned_wall(session, json!(["truss"]));
    let some: Vec<u64> = studs.values().take(2).copied().collect();
    vec![
        ("drawing.view_add", json!({"view": "top"})),
        (
            "drawing.view_add",
            json!({"view": "section", "at": [900, 0, 1000], "of": "front"}),
        ),
        (
            "drawing.view_add",
            json!({"view": "detail", "of": "front", "from": [500, 0, -50], "to": [800, 0, 200], "round": true}),
        ),
        (
            "drawing.view_add",
            json!({"view": "isometric", "name": "Übersicht"}),
        ),
        (
            "drawing.view_edit",
            json!({"view": "Übersicht", "scale": 50}),
        ),
        (
            "drawing.view_edit",
            json!({"view": "front", "parts": "hide", "elements": some, "dimensions": "overall", "hidden": true}),
        ),
        (
            "drawing.view_edit",
            json!({"view": "s2/top", "from": [1000, -500, 0], "to": [3000, 500, 0], "numbers": false}),
        ),
        (
            "drawing.move",
            json!({"things": ["front"], "right": 5, "up": 2}),
        ),
        ("drawing.view_delete", json!({"view": "s3/cut"})),
        ("drawing.view_add", json!({"view": "back", "scale": 50})),
        ("drawing.arrange", json!({"paper": "a1"})),
    ]
}

#[test]
fn every_step_can_be_undone_and_the_file_brings_the_same_plan_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let (mut session, _) = Fake::session();
    for (id, params) in full_plan(&mut session) {
        let what = format!("{id} {params}");
        let before = page(&mut session);
        run(&mut session, id, params);
        let after = page(&mut session);
        run(&mut session, "edit.undo", json!({}));
        assert_alike(&page(&mut session), &before, &what);
        run(&mut session, "edit.redo", json!({}));
        assert_alike(&page(&mut session), &after, &what);
    }
    run(&mut session, "file.save", json!({"path": path("a.frato")}));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path("a.frato")}));
    let own = page(&mut session);
    assert_alike(&page(&mut other), &own, "opened");
    assert_eq!(names(&page(&mut other)), names(&own));
    let print = |session: &mut Session, name: &str| {
        run(
            session,
            "drawing.print",
            json!({"path": path(name), "drawing": 1}),
        );
        std::fs::read_to_string(path(name)).unwrap()
    };
    assert_eq!(print(&mut other, "2.svg"), print(&mut session, "1.svg"));

    // Everything hangs on the parts, so it goes with them wherever they go. An isometric view looks along the axes of the
    // drawing and shows a turned wall from another side.
    let isometric = json!({"view": "Übersicht"});
    run(&mut session, "drawing.view_delete", isometric);
    let own = page(&mut session);
    let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    for (id, params) in [
        (
            "modify.move",
            json!({"elements": all, "by": [10_000, -3000, 200]}),
        ),
        (
            "modify.rotate",
            json!({"elements": all, "centre": [500, 700, 0], "about": "z",
            "angle": 23.0_f64.to_radians()}),
        ),
    ] {
        run(&mut session, id, params);
        // An edge that is partly hidden may be in other pieces when it is turned.
        assert_same_places(&page(&mut session), &own, id);
    }

    // A plan with one source that a version before this one saved has nothing of all that in it.
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["truss"]));
    let own = page(&mut session);
    run(&mut session, "file.save", json!({"path": path("b.frato")}));
    let mut document = newest()
        .load::<Value>(&path("b.frato"))
        .unwrap()
        .package
        .document;
    let plan = document["drawings"]["plans"][0].as_object_mut().unwrap();
    assert!(!plan.contains_key("sources"));
    for view in plan["views"].as_array_mut().unwrap() {
        let view = view.as_object_mut().unwrap();
        view.retain(|key, _| ["id", "name", "at", "scale", "by_hand"].contains(&key.as_str()));
    }
    newest()
        .save(&path("old.frato"), &Package::new(document))
        .unwrap();
    run(
        &mut other,
        "file.open",
        json!({"path": path("old.frato"), "discard": true}),
    );
    assert_alike(&page(&mut other), &own, "old");
}

#[test]
fn a_full_plan_says_so_and_offers_the_next_paper() {
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["front"]));
    let down = json!({"things": ["front/chain/below"], "up": -4});
    run(&mut session, "drawing.move", down);
    // Its letters stand above and below each view that it crosses and take room there.
    let section = json!({"view": "section", "at": [900, 0, 1000], "of": "front"});
    add(&mut session, section);
    let beside = "neben dem Papier";
    let says =
        |page: &DrawnSheet, german: &str| page.notices.iter().any(|note| note.de.contains(german));
    let mut last = String::new();
    // The wall is 200 wide and some 140 high on a paper of 594 x 420.
    for count in 0.. {
        assert!(count < 8, "{:?}", page(&mut session).views);
        last = add(&mut session, json!({"view": "back"}));
        let drawn = page(&mut session);
        // With the heading, the dimensions and the letters.
        let own = thing(&drawn, &last);
        let others = drawn.views.iter().filter(|other| other.key != last);
        for other in others.map(|other| thing(&drawn, &other.key)) {
            let is_apart =
                (0..2).any(|i| own.low[i] >= other.high[i] || own.high[i] <= other.low[i]);
            assert!(is_apart, "{own:?} {other:?}");
        }
        if says(&drawn, beside) {
            assert!(own.low[0] >= drawn.size[0]);
            break;
        }
    }
    assert!(
        says(&page(&mut session), "papier=a1"),
        "{:?}",
        page(&mut session).notices
    );
    run(&mut session, "drawing.arrange", json!({"paper": "a1"}));
    let drawn = page(&mut session);
    assert!(
        !says(&drawn, beside) && view(&drawn, &last).high[0] < drawn.size[0],
        "{:?}",
        drawn.notices
    );
    // What was changed on a dimension stays.
    assert_eq!(thing(&drawn, "front/chain/below").moved, [0.0, -4.0]);
}

// The wall is 200 wide and some 140 high in the middle of a paper of 594 x 420, with less than 200 free on each side.
#[test]
fn a_detail_takes_a_smaller_scale_rather_than_a_place_beside_the_paper() {
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["front"]));
    let s = &mut session;
    // 1000 x 700 is 200 x 140 at 1:5, the largest scale that is no more than 35 % of the paper, 208 x 147, and 100 x 70
    // at 1:10, the only scale between that and the 1:20 of the wall.
    let detail =
        json!({"view": "detail", "of": "front", "from": [1000, 0, 500], "to": [2000, 0, 1200]});
    let before = page(s);
    let mut given = detail.clone();
    given["scale"] = json!(2);
    let made = run(s, "drawing.view_add", given);
    let key = made.value["view"].as_str().unwrap();
    // 500 x 350 has no room beside the wall.
    assert!(view(&page(s), key).low[0] >= before.size[0]);
    let says = |text: &str| made.notes.iter().any(|note| note.de.contains(text));
    assert!(says("Platz für „Detail A“ ist in 1:10"), "{:?}", made.notes);
    run(s, "edit.undo", json!({}));

    let key = add(s, detail);
    let after = page(s);
    let own = view(&after, &key);
    assert!(is_near(own.scale, 10.0), "{own:?}");
    let own = thing(&after, &key);
    let is_on_paper = (0..2).all(|i| own.low[i] >= 0.0 && own.high[i] <= after.size[i]);
    assert!(is_on_paper, "{own:?}");
    for old in &before.views {
        let (now, was) = (view(&after, &old.key), old);
        assert_eq!(
            (now.low, now.high),
            (was.low, was.high),
            "nothing else moves"
        );
        let other = thing(&after, &old.key);
        let is_apart = (0..2).any(|i| own.low[i] >= other.high[i] || own.high[i] <= other.low[i]);
        assert!(is_apart, "{own:?} {other:?}");
    }
}

/// What somebody put on the sheet takes the room of its lines and letters, also where it hangs on a view.
#[test]
fn a_detail_covers_nothing_that_somebody_put_on_the_sheet() {
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["front"]));
    let s = &mut session;
    let detail =
        json!({"view": "detail", "of": "front", "from": [1000, 0, 500], "to": [2000, 0, 1400]});
    let key = add(s, detail.clone());
    let sheet = page(s);
    let old = thing(&sheet, &key).clone();
    let [x, y] = [0, 1].map(|axis| f64::midpoint(old.low[axis], old.high[axis]));
    // How far left of the wall that is, as seen from the front.
    let front = view(&sheet, "front");
    let zero = front.to_paper([0.0, 0.0, 0.0]);
    let left = (x - zero[0]) * front.scale;
    run(s, "edit.undo", json!({}));
    let line = json!({"points": [[0, 0, 0], [0, 0, 2400]], "through": [left, 0, 1000]});
    for (what, own, stays) in [
        (
            "text",
            json!({"on": "sheet", "at": [x, y, 0], "text": "Zimmerei", "height": 5, "frame": true}),
            false,
        ),
        // Only its arrow is in the way.
        (
            "note",
            json!({"on": "sheet", "at": [x, y - 80.0, 0], "through": [x, y, 0], "text": "Hier"}),
            false,
        ),
        ("dimension", line, false),
        // Within a frame around the whole sheet there is as much room as before.
        (
            "shape",
            json!({"on": "sheet", "form": "rectangle", "points": [[2, 2, 0], [592, 418, 0]]}),
            true,
        ),
    ] {
        run(s, &format!("drawing.{what}"), own);
        let key = add(s, detail.clone());
        let sheet = page(s);
        let own = thing(&sheet, &key);
        assert_eq!((own.low, own.high) == (old.low, old.high), stays, "{what}");
        let is_in = |at: [f64; 2]| (0..2).all(|i| own.low[i] < at[i] && at[i] < own.high[i]);
        let is_put = |thing: Option<u32>| {
            let thing = thing.and_then(|own| sheet.things.get(own as usize));
            thing.is_some_and(|own| own.key.starts_with("own/"))
        };
        let lines = sheet.lines.iter().filter(|line| is_put(line.thing));
        let mut count = 0;
        for (a, b) in lines.flat_map(|line| line.points.iter().zip(line.points.iter().skip(1))) {
            count += 1;
            let mut between = (0..=100).map(|part| {
                [0, 1].map(|axis| a[axis] + (b[axis] - a[axis]) * f64::from(part) / 100.0)
            });
            assert!(!between.any(is_in), "{what}: {a:?} {b:?} in {own:?}");
        }
        assert!(count > 0, "{what} has lines");
        run(s, "edit.undo", json!({}));
        run(s, "edit.undo", json!({}));
    }
}

#[test]
fn a_view_shows_the_parts_and_layers_that_are_wanted() {
    let (mut session, _) = Fake::session();
    let line = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "layers": "platte 15 OSB; ständer 160 C24; platte 15 OSB"});
    run(&mut session, "wall.create", line);
    run(
        &mut session,
        "list.number",
        json!({"purpose": "production"}),
    );
    run(
        &mut session,
        "drawing.new",
        json!({"paper": "a2", "views": ["front"], "layers": "all"}),
    );
    let shown = |page: &DrawnSheet, key: &str| -> BTreeSet<u64> {
        let begins = format!("{key}/number/");
        let own = page
            .things
            .iter()
            .filter(|own| own.key.starts_with(&begins));
        own.flat_map(|own| own.elements.iter().copied()).collect()
    };
    let all: BTreeSet<u64> = session.elements().iter().map(|own| own.id).collect();
    let studs: BTreeSet<u64> = session
        .elements()
        .iter()
        .filter(|own| {
            let place = session.place(own.id).unwrap();
            place.high[0] - place.low[0] < 100.0
        })
        .map(|own| own.id)
        .collect();
    run(
        &mut session,
        "drawing.view_edit",
        json!({"view": "front", "layers": "framing"}),
    );
    let framing = shown(&page(&mut session), "front");
    assert!(
        studs.is_subset(&framing) && framing.len() < all.len(),
        "{framing:?} {all:?}"
    );

    let first = *studs.first().unwrap();
    let hide = json!({"view": "front", "parts": "hide", "elements": [first]});
    let list = run(&mut session, "drawing.view_edit", hide);
    let drawn = page(&mut session);
    let rest: BTreeSet<u64> = framing.iter().copied().filter(|id| *id != first).collect();
    assert_eq!(shown(&drawn, "front"), rest, "{list:?}");
    let list = run(&mut session, "drawing.list", json!({}));
    assert!(
        list.notes
            .iter()
            .any(|note| note.de.contains("lässt 1 Teil weg")),
        "{:?}",
        list.notes
    );
    // Another view of the same plan still has it, and one of other parts has only these.
    let other = add(&mut session, json!({"view": "back", "layers": "framing"}));
    assert!(shown(&page(&mut session), &other).contains(&first));
    let alone = add(
        &mut session,
        json!({"view": "back", "layers": "all", "elements": [first]}),
    );
    assert_eq!(shown(&page(&mut session), &alone), BTreeSet::from([first]));
}

/// The parts whose picture is in a view.
fn seen_in(page: &DrawnSheet, key: &str) -> BTreeSet<u64> {
    let begins = format!("{key}/part/");
    let own = page
        .things
        .iter()
        .filter(|own| own.key.starts_with(&begins));
    own.flat_map(|own| own.elements.iter().copied()).collect()
}

fn says(page: &DrawnSheet, german: &str) -> bool {
    page.notices.iter().any(|note| note.de.contains(german))
}

fn all_ids(session: &Session) -> Vec<u64> {
    session.elements().iter().map(|own| own.id).collect()
}

/// A wall 4000 long with a window from 1500 to 2500. A section at 2000 stands between two studs, and one at 900 as well;
/// both go through the plates and the first also through the lintel and the sill rail.
#[test]
fn sections_details_and_pieces_go_with_their_timber_however_it_moves_and_turns() {
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["front"]));
    let window =
        json!({"wall": 1, "kind": "window", "position": 1500, "width": 1000, "height": 1200});
    run(&mut session, "wall.opening", window);
    let all = json!({"purpose": "production"});
    run(&mut session, "list.number", all);
    let cut = |x: f64| json!({"view": "section", "at": [x, 0, 1000], "of": "front"});
    let through_window = add(&mut session, cut(2000.0));
    let through_bay = add(&mut session, cut(900.0));
    let detail = json!({"view": "detail", "of": "front", "scale": 5,
        "from": [1400, 0, 800], "to": [1950, 0, 1000]});
    let detail = add(&mut session, detail);
    let piece = add(&mut session, json!({"view": "back", "scale": 50}));
    let half = json!({"view": piece, "from": [-100, 0, -100], "to": [2000, 0, 3000]});
    run(&mut session, "drawing.view_edit", half);

    let before = page(&mut session);
    let keys = [&through_window, &through_bay, &detail, &piece];
    let seen = |page: &DrawnSheet| keys.map(|key| seen_in(page, key));
    let shown = seen(&before);
    // Both plates, and in the window also what lies over and under it.
    assert!(
        shown[0].len() > shown[1].len() && shown[1].len() >= 2,
        "{shown:?}"
    );
    assert!(!shown[2].is_empty() && !shown[3].is_empty(), "{shown:?}");
    let thick = |page: &DrawnSheet, key: &str| wide(view(page, key)) * view(page, key).scale;
    let is_thick = |page: &DrawnSheet, what: &str| {
        for key in [&through_window, &through_bay] {
            let own = thick(page, key);
            assert!((own - 160.0).abs() < 0.1, "{what}: {key} {own}");
        }
    };
    is_thick(&before, "as drawn");
    assert_eq!(before.notices.len(), 0, "{:?}", before.notices);

    let move_by = |x: f64| ("modify.move", json!({"by": [x, 0, 0]}));
    let turn = |angle: f64| {
        let angle = angle.to_radians();
        (
            "modify.rotate",
            json!({"centre": [0, 0, 0], "about": "z", "angle": angle}),
        )
    };
    let mirrored = json!({"point": [900, 0, 0], "normal": [1, 0, 0]});
    let mirrored = ("modify.mirror", mirrored);
    let askew = "schräg stehendes Holz";
    let undrawn = "in keiner Ansicht eingezeichnet";
    let other_way = "Holz jetzt aus einer anderen Richtung";
    for (what, (id, mut params), is_turned, is_short) in [
        ("by 700", move_by(700.0), false, false),
        ("by -900", move_by(-900.0), false, false),
        // A mirror image has the same wood in every view, the detail and the piece as well.
        ("as a mirror image", mirrored, false, false),
        ("by 23 degrees", turn(23.0), true, true),
        // Now one looks at its end, where no length is short.
        ("by 90 degrees", turn(90.0), true, false),
    ] {
        params["elements"] = json!(all_ids(&session));
        run(&mut session, id, params);
        let after = page(&mut session);
        is_thick(&after, what);
        assert_eq!(seen(&after)[..2], shown[..2], "{what}");
        if !is_turned {
            assert_eq!(seen(&after), shown, "{what}");
        }
        for (note, is_said) in [
            (askew, is_short),
            (undrawn, is_turned),
            (other_way, is_turned),
        ] {
            assert_eq!(says(&after, note), is_said, "{what}: {:?}", after.notices);
        }
        // A whole view says so only if another side of the timber is turned to it.
        let front = format!("„{}“", view(&after, "front").name);
        let mut told = after
            .notices
            .iter()
            .filter(|own| own.de.contains(other_way));
        let is_told = told.any(|own| own.de.contains(&front));
        assert_eq!(is_told, is_turned && !is_short, "{what}: {front}");
        if is_short {
            // 4000 x cos 23° = 3682 and 160 x sin 23° = 62.5.
            let own = thick(&after, "front");
            assert!((own - 3744.5).abs() < 1.0, "{own}");
            let texts = after.texts.iter();
            let mut texts =
                texts.filter(|own| own.text.text.contains("Holz steht schräg, Längen verkürzt"));
            assert!(texts.next().is_some());
        }
        run(&mut session, "edit.undo", json!({}));
        assert_alike(&page(&mut session), &before, what);
    }
}

/// Where the mark of a section stands in the front view, and how far its arrow goes to the right.
fn section_arrow(page: &DrawnSheet, key: &str) -> (f64, f64) {
    let key = format!("front/trace/{}", key.replace('/', "-"));
    let at = page.things.iter().position(|own| own.key == key).unwrap();
    let at = Some(u32::try_from(at).unwrap());
    let mut lines = page.lines.iter().filter(|own| own.thing == at);
    let arrow = lines
        .find(|own| is_near(own.points[0][1], own.points[1][1]))
        .unwrap();
    (arrow.points[0][0], arrow.points[1][0] - arrow.points[0][0])
}

#[test]
fn a_lost_cut_and_detail_can_only_follow_a_part_of_their_view() {
    for hidden in [true, false] {
        let (mut s, _) = Fake::session();
        let timber = |s: &mut Session, z| beam(s, [0.0, 0.0, z], [2000.0, 0.0, z], 80.0, 80.0);
        let host = timber(&mut s, 0.0);
        // The middle beam is nearer and visible on the main plan, but not in either source.
        timber(&mut s, 120.0);
        let other = timber(&mut s, 240.0);
        run(&mut s, "list.number", json!({"purpose": "production"}));
        let plan = json!({"paper":"a2", "views":["front"]});
        run(&mut s, "drawing.new", plan);
        run(&mut s, "drawing.edit", json!({"scale":20}));
        let parts = [host, other];
        let front = add(&mut s, json!({"view":"front", "elements":parts}));
        let cut = json!({"view":"section", "elements":parts, "at":[300,0,0], "toward":[1,0,0]});
        let cut = add(&mut s, cut);
        let detail = json!({"view":"detail", "of":front, "scale":10,
            "from":[-200,0,-350], "to":[400,0,350]});
        let detail = add(&mut s, detail);
        let show = |s: &mut Session, how: &str| {
            for key in [&cut, &detail] {
                let mut args = json!({"view":key, "parts":how});
                if how == "hide" {
                    args["elements"] = json!([other]);
                }
                run(s, "drawing.view_edit", args);
            }
        };
        if hidden {
            show(&mut s, "hide");
        }
        let check = |sheet: &DrawnSheet, start: f64| {
            // The cut is 300 from the start. The detail begins 200 before it: 20 on paper.
            let x = view(sheet, "front").to_paper([start + 300.0, 0.0, 0.0])[0];
            assert!(is_near(section_arrow(sheet, &cut).0, x));
            let own = view(sheet, &detail);
            let offset = own.to_paper([start, 0.0, 0.0])[0] - own.low[0];
            assert!(is_near(offset, 20.0), "{start}: {offset}");
        };
        let shift = |id| json!({"elements":[id], "by":[500,0,0]});
        check(&page(&mut s), 0.0);
        run(&mut s, "modify.move", shift(host));
        let moved = page(&mut s);
        check(&moved, 500.0);
        run(&mut s, "edit.delete", json!({"elements":[host]}));
        let gone = page(&mut s);
        for key in [&cut, &detail] {
            let name = &view(&moved, key).name;
            let lost = gone.notices.iter().any(|note| {
                note.de.contains(name)
                    && note.de.contains("an keinem Holz")
                    && note.en.contains("on no timber")
            });
            assert_eq!(lost, hidden, "{name}: {:?}", gone.notices);
            assert_eq!(gone.views.iter().any(|v| v.key == *key), !hidden);
        }
        run(&mut s, "edit.undo", json!({}));
        assert_alike(&page(&mut s), &moved, "host restored");
        run(&mut s, "edit.redo", json!({}));
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"path":dir.path().join("scope.frato")});
        run(&mut s, "file.save", file.clone());
        let (mut opened, _) = Fake::session();
        run(&mut opened, "file.open", file);
        run(&mut opened, "modify.move", shift(other));
        if hidden {
            // Bring the pictures back to measure the places they kept while empty.
            show(&mut opened, "all");
        }
        check(&page(&mut opened), if hidden { 500.0 } else { 1000.0 });
        // Turning the neighbour tips the cut only if it took over the hold.
        let angle = 23_f64.to_radians();
        let turn = json!({"elements":[other], "centre":[1300,0,0], "about":"z", "angle":angle});
        run(&mut opened, "modify.rotate", turn);
        let right = view(&page(&mut opened), &cut).right;
        let tilt = if hidden { 0.0 } else { angle.sin() };
        assert!(is_near(right[0].abs(), tilt), "{right:?}");
    }
}

/// Two sections through one stud 60 wide, 10 and 50 from its left edge. In a mirror image they are 10 and 50 from its right
/// edge, and look the other way.
#[test]
fn sections_cut_the_same_wood_in_a_mirror_image() {
    let (mut session, _) = Fake::session();
    let studs = planned_wall(&mut session, json!(["front"]));
    let left = *studs.keys().nth(2).unwrap() as f64;
    let sections = [10.0, 50.0].map(|by| {
        let cut = json!({"view": "section", "at": [left + by, 0, 1000], "of": "front"});
        add(&mut session, cut)
    });
    let marks = |page: &DrawnSheet| sections.each_ref().map(|key| section_arrow(page, key));
    let before = marks(&page(&mut session));
    let mirror = json!({"elements": all_ids(&session), "point": [2000, 0, 0], "normal": [1, 0, 0]});
    run(&mut session, "modify.mirror", mirror);
    let after = page(&mut session);
    for ((was, now), by) in before.into_iter().zip(marks(&after)).zip([10.0, 50.0]) {
        let wanted = view(&after, "front").to_paper([4000.0 - left - by, 0.0, 1000.0]);
        assert!(is_near(now.0, wanted[0]), "{by}: {now:?} {wanted:?}");
        assert!(is_near(now.1, -was.1), "{by}: {was:?} {now:?}");
    }
}

/// The first view shows nothing any more, in three ways. The plan says so, and the command that brings the parts back works.
#[test]
fn a_plan_without_anything_to_show_can_be_mended() {
    type Break = fn(&mut Session, &BTreeMap<i64, u64>);
    let nothing: Break = |session, studs| {
        let one = studs.values().nth(2).unwrap();
        let only = json!({"view": "front", "parts": "only", "elements": [one]});
        run(session, "drawing.view_edit", only);
        run(session, "edit.delete", json!({"elements": [one]}));
    };
    let cases: [(&str, Break, &str, Value); 4] = [
        (
            "its only part is gone",
            nothing,
            "drawing.view_edit",
            json!({"view": "front", "parts": "all"}),
        ),
        (
            "another view in its place",
            nothing,
            "drawing.view_add",
            json!({"view": "top"}),
        ),
        (
            "a piece round a part that is gone",
            |session, studs| {
                let (at, one) = studs.iter().nth(2).unwrap();
                let at = *at as f64;
                let round = json!({"view": "front", "from": [at - 50.0, 0, 500], "to": [at + 110.0, 0, 1500]});
                run(session, "drawing.view_edit", round);
                run(session, "edit.delete", json!({"elements": [one]}));
            },
            "drawing.view_edit",
            json!({"view": "front", "whole": true}),
        ),
        (
            "layers that the wall has no more",
            |session, _| {
                run(
                    session,
                    "drawing.view_edit",
                    json!({"view": "front", "layers": "outside"}),
                );
                run(
                    session,
                    "wall.edit",
                    json!({"wall": 1, "layers": "ständer 160 C24"}),
                );
            },
            "drawing.view_edit",
            json!({"view": "front", "layers": "all"}),
        ),
    ];
    for (what, breaks, id, mends) in cases {
        let (mut session, _) = Fake::session();
        let views = json!(["front"]);
        let studs = if what.starts_with("layers") {
            let boards = "platte 15 OSB; ständer 160 C24; platte 15 OSB";
            planned_wall_with(&mut session, views, boards, "all")
        } else {
            planned_wall(&mut session, views)
        };
        breaks(&mut session, &studs);
        let empty = page(&mut session);
        assert!(empty.views.is_empty(), "{what}: {:?}", empty.views);
        assert!(!empty.notices.is_empty(), "{what}");
        let mended = run(&mut session, id, mends);
        let after = page(&mut session);
        assert_eq!(after.views.len(), 1, "{what}: {mended:?}");
        assert!(!seen_in(&after, &after.views[0].key).is_empty(), "{what}");
    }
}

#[test]
fn views_keep_their_line_scale_and_letter_when_the_plan_is_laid_out_anew() {
    let (mut session, _) = Fake::session();
    planned_wall(&mut session, json!(["front"]));
    let top = add(&mut session, json!({"view": "top"}));
    let section = json!({"view": "section", "at": [900, 0, 1000], "of": "front", "scale": 25});
    let section = add(&mut session, section);
    let detail = json!({"view": "detail", "of": "front", "scale": 5,
        "from": [500, 0, -50], "to": [800, 0, 200]});
    let detail = add(&mut session, detail);
    let plumb = |page: &DrawnSheet| {
        let at = |key: &str| view(page, key).to_paper([0.0; 3])[0];
        is_near(at("front"), at(&top))
    };
    // A section and a detail have one row of letters.
    let drawn = page(&mut session);
    let own = [&section, &detail].map(|key| view(&drawn, key).name.as_str());
    assert_eq!(own, ["Schnitt A–A", "Detail B"]);
    for arrange in [json!({}), json!({"paper": "a1"}), json!({"paper": "a0"})] {
        run(&mut session, "drawing.arrange", arrange.clone());
        let drawn = page(&mut session);
        assert!(plumb(&drawn), "{arrange}: {:?}", drawn.views);
        let own = [&section, &detail].map(|key| view(&drawn, key).scale);
        assert_eq!(own, [25.0, 5.0], "{arrange}");
        // Somebody gave that of the plan, although a0 has room for a larger one.
        assert_eq!(view(&drawn, "front").scale, 20.0, "{arrange}");
        // No view lies on another one, nor on the part list or the title block.
        let is_block = |key: &str| ["sheet/title", "sheet/list"].contains(&key);
        let blocks = drawn.things.iter().filter(|own| is_block(&own.key));
        let views = drawn.views.iter().map(|own| thing(&drawn, &own.key));
        let all: Vec<&DrawnThing> = blocks.chain(views).collect();
        for (at, own) in all.iter().enumerate() {
            for other in &all[at + 1..] {
                let is_apart =
                    (0..2).any(|i| own.low[i] >= other.high[i] || own.high[i] <= other.low[i]);
                assert!(is_apart, "{arrange}: {own:?} {other:?}");
            }
        }
    }

    // At 1:2 the wall is 2000 long, and no paper is. That is told, with the way to a scale that has room.
    let keeps = "behält deinen Maßstab 1:2;";
    run(&mut session, "drawing.edit", json!({"scale": 2}));
    let arrange = json!({"arrange": true});
    run(&mut session, "drawing.edit", arrange);
    let drawn = page(&mut session);
    assert_eq!(view(&drawn, "front").scale, 2.0);
    assert!(says(&drawn, keeps), "{:?}", drawn.notices);
    run(&mut session, "drawing.edit", json!({"scale": 0}));
    let drawn = page(&mut session);
    assert!(view(&drawn, "front").scale > 2.0 && !says(&drawn, keeps));

    // This front is square to the wall and the top is not. Turned they have nothing in common any more, so that one that
    // is moved goes alone.
    let (mut session, _) = Fake::session();
    let line = json!({"start": [0, 0, 0], "end": [6000, 0, 0], "layers": "ständer 160"});
    run(&mut session, "wall.create", line);
    let plan = json!({"paper": "a3", "views": ["wall"]});
    run(&mut session, "drawing.new", plan);
    let top = "top".to_owned();
    let drawn = page(&mut session);
    let held = &view(&drawn, &top).shows.held_by;
    assert!(held[0].is_some(), "{:?}", drawn.views);
    let turn = json!({"elements": all_ids(&session), "centre": [0, 0, 0], "about": "z",
        "angle": 23.0_f64.to_radians()});
    run(&mut session, "modify.rotate", turn);
    let before = page(&mut session);
    run(
        &mut session,
        "drawing.move",
        json!({"things": [top], "right": 20}),
    );
    let after = page(&mut session);
    let way = |key: &str| view(&after, key).low[0] - view(&before, key).low[0];
    assert!(is_near(way(&top), 20.0), "{}", way(&top));
    assert!(is_near(way("front"), 0.0), "{}", way("front"));
}

/// How many millimetres of the wall of 4000 one on the paper is, measured from the lines of its parts.
fn measured_scale(page: &DrawnSheet, key: &str) -> f64 {
    let within = format!("{key}/");
    let lines = page.lines.iter().filter(|line| {
        let thing = line.thing.and_then(|at| usize::try_from(at).ok());
        line.is_edge && thing.is_some_and(|at| page.things[at].key.starts_with(&within))
    });
    let ends = lines.flat_map(|line| line.points.iter().map(|at| at[0]));
    let (low, high) = ends.fold((f64::MAX, f64::MIN), |(low, high), x| {
        (low.min(x), high.max(x))
    });
    4000.0 / (high - low)
}

/// Whoever measures on the sheet goes by the title block.
#[test]
fn the_title_block_and_every_message_name_a_scale_that_is_drawn() {
    let front = |scale: i32| {
        let own = json!({"view": "front", "scale": scale});
        ("drawing.view_edit", own)
    };
    let top = |scale: i32| {
        (
            "drawing.view_edit",
            json!({"view": "s2/top", "scale": scale}),
        )
    };
    let add_top = || ("drawing.view_add", json!({"view": "top"}));
    let arrange = || ("drawing.arrange", json!({"paper": "a2"}));
    let detail = json!({"view": "detail", "of": "front", "scale": 5,
        "from": [500, 0, -50], "to": [800, 0, 200]});
    // What is done to a plan with the front, the view that stands at the scale it names, that scale if it is not the one
    // that the program chose, and what the last command has to say of it.
    let rows = [
        ("as made", vec![], "front", None, ""),
        (
            "another scale",
            vec![("drawing.edit", json!({"scale": 25}))],
            "front",
            Some(25.0),
            "",
        ),
        (
            "arranged",
            vec![front(50), arrange()],
            "front",
            Some(50.0),
            "A2, 1:50",
        ),
        (
            "by drawing.edit",
            vec![("drawing.edit", json!({"view": "front", "scale": 40}))],
            "front",
            Some(40.0),
            "",
        ),
        (
            "a scale that no view takes",
            vec![front(50), ("drawing.edit", json!({"scale": 10}))],
            "front",
            Some(50.0),
            "das Schriftfeld nennt 1:50",
        ),
        // The top is drawn at the scale of the plan, so that counts although the front is larger.
        (
            "the front alone",
            vec![add_top(), front(40)],
            "s2/top",
            None,
            "",
        ),
        // On the paper the front is 100 mm wide and as high as a storey, the top 80 mm wide and 3.2 mm high.
        (
            "each its own",
            vec![add_top(), front(40), top(50)],
            "front",
            Some(40.0),
            "",
        ),
        (
            "one taken away",
            vec![
                add_top(),
                front(40),
                ("drawing.view_delete", json!({"view": "s2/top"})),
            ],
            "front",
            Some(40.0),
            "",
        ),
        (
            "added later",
            vec![front(50), arrange(), add_top()],
            "s2/top",
            Some(50.0),
            "1:50",
        ),
        (
            "a detail",
            vec![("drawing.view_add", detail)],
            "front",
            None,
            "",
        ),
    ];
    for (what, steps, key, scale, says) in rows {
        let (mut session, _) = Fake::session();
        planned_wall(&mut session, json!(["front"]));
        // The program chooses the scale again.
        run(&mut session, "drawing.edit", json!({"scale": 0}));
        let scale = scale.unwrap_or_else(|| view(&page(&mut session), "front").scale);
        run(
            &mut session,
            "drawing.text",
            json!({"at": [30, 60, 0], "on": "sheet", "text": "M {scale}"}),
        );
        let mut said = String::new();
        for (id, params) in steps {
            let done = run(&mut session, id, params);
            said = done.notes.iter().map(|note| note.de.as_str()).collect();
        }
        assert!(said.contains(says), "{what}: {said}");
        let drawn = page(&mut session);
        assert!(is_near(measured_scale(&drawn, key), scale), "{what}");
        let words = format!("1:{scale}");
        let title = texts(&drawn, "sheet/title");
        assert!(title.contains(&words), "{what}: {title:?}");
        assert_eq!(texts(&drawn, "own/1"), [format!("M {words}")], "{what}");
        let list = run(&mut session, "drawing.list", json!({}));
        assert_eq!(list.value["drawings"][0]["scale"], scale, "{what}");
        assert!(
            list.notes[0].de.contains(&words),
            "{what}: {:?}",
            list.notes
        );
        assert!(is_near(session.drawings()[0].scale, scale), "{what}");
        let dir = tempfile::tempdir().unwrap();
        let print = json!({"path": dir.path().join("plan.pdf")});
        let print = run(&mut session, "drawing.print", print);
        assert_eq!(print.value["plans"][0]["scale"], scale, "{what}");
    }
}

/// The front gets 1:50. If no other view is seen at the scale of the plan then, the plan takes 1:50 with the next view. What
/// had the old scale has to keep it.
#[test]
fn a_new_view_leaves_the_scale_and_place_of_every_other_one() {
    let boards = "platte 15 OSB; ständer 160 C24; platte 15 OSB";
    let other = |layers: &str| ("wall.edit", json!({"wall": 1, "layers": layers}));
    let edit = |more: Value| ("drawing.view_edit", more);
    let detail = json!({"view": "detail", "of": "front", "scale": 5,
        "from": [500, 0, -50], "to": [800, 0, 200]});
    type Steps = Vec<(&'static str, Value)>;
    // What is added first, what happens to it before the front gets its scale and after that, and what brings it back once
    // another view is there.
    let rows: [(&str, Value, Steps, Steps, Steps); 5] = [
        ("seen", json!({"view": "top"}), vec![], vec![], vec![]),
        (
            "a detail at the scale of the plan, by hand",
            detail,
            vec![edit(json!({"view": "KEY", "scale": "PLAN"}))],
            vec![],
            vec![],
        ),
        (
            "hidden",
            json!({"view": "top"}),
            vec![],
            vec![("drawing.hide", json!({"things": ["KEY"]}))],
            vec![("drawing.show", json!({"things": ["KEY"]}))],
        ),
        (
            "taken away",
            json!({"view": "top"}),
            vec![],
            vec![("drawing.view_delete", json!({"view": "KEY"}))],
            vec![("drawing.view_add", json!({"view": "top"}))],
        ),
        (
            "without its layers for a while",
            json!({"view": "top"}),
            vec![edit(json!({"view": "KEY", "layers": "outside"}))],
            vec![other("ständer 160 C24")],
            vec![other(boards)],
        ),
    ];
    for (what, first, before, after, back) in rows {
        let (mut session, _) = Fake::session();
        planned_wall_with(&mut session, json!(["front"]), boards, "all");
        // The program chooses the scale, so that it may change.
        run(&mut session, "drawing.edit", json!({"scale": 0}));
        let of_plan = view(&page(&mut session), "front").scale;
        assert!(of_plan < 50.0);
        let key = add(&mut session, first);
        let go = |session: &mut Session, steps: Steps| {
            for (id, params) in steps {
                let params = params.to_string().replace("KEY", &key);
                let params = params.replace("\"PLAN\"", &of_plan.to_string());
                run(session, id, serde_json::from_str(&params).unwrap());
            }
        };
        go(&mut session, before);
        run(
            &mut session,
            "drawing.view_edit",
            json!({"view": "front", "scale": 50}),
        );
        let places = |page: &DrawnSheet| {
            ["front", key.as_str()].map(|key| {
                let own = view(page, key);
                (own.scale, own.low.map(|at| (at * 100.0).round()))
            })
        };
        let old = places(&page(&mut session));
        assert_eq!(old.map(|own| own.0), [50.0, of_plan], "{what}");
        go(&mut session, after);
        let left = add(&mut session, json!({"view": "left"}));
        go(&mut session, back);
        let now = page(&mut session);
        let [front, own] = places(&now);
        assert_eq!((front, own.0), (old[0], old[1].0), "{what}");
        // Where one was taken away the new one may stand.
        assert!(own.1 == old[1].1 || what == "taken away", "{what}: {own:?}");
        let of_new = if what == "seen" { of_plan } else { 50.0 };
        assert_eq!(view(&now, &left).scale, of_new, "{what}");
    }
}

/// The only stud of the top is deleted. The front, at 1:50, is all that is left, though the plan has 1:20.
#[test]
fn a_view_whose_parts_are_gone_names_no_scale() {
    let (mut session, _) = Fake::session();
    let studs = planned_wall(&mut session, json!(["front"]));
    let stud = *studs.values().nth(1).unwrap();
    add(&mut session, json!({"view": "top", "elements": [stud]}));
    run(
        &mut session,
        "drawing.view_edit",
        json!({"view": "front", "scale": 50}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let check = |session: &mut Session, scale: i32, what: &str| {
        assert_eq!(session.drawings()[0].scale, f64::from(scale), "{what}");
        let list = run(session, "drawing.list", json!({}));
        assert_eq!(
            list.value["drawings"][0]["scale"],
            f64::from(scale),
            "{what}"
        );
        let title = texts(&page(session), "sheet/title");
        assert!(title.contains(&format!("1:{scale}")), "{what}: {title:?}");
        let print = run(session, "drawing.print", json!({"path": path("p.pdf")}));
        assert_eq!(print.value["plans"][0]["scale"], f64::from(scale), "{what}");
    };
    check(&mut session, 20, "with the stud");
    run(&mut session, "edit.delete", json!({"elements": [stud]}));
    check(&mut session, 50, "without it");
    run(&mut session, "file.save", json!({"path": path("a.frato")}));
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path("a.frato")}));
    check(&mut other, 50, "opened");
}

#[test]
fn a_view_comes_back_only_if_the_same_is_asked_for_and_names_have_to_say_which() {
    let (mut session, _) = Fake::session();
    let studs = planned_wall(&mut session, json!(["front", "top"]));
    let stud = *studs.values().nth(1).unwrap();
    run(&mut session, "drawing.view_delete", json!({"view": "top"}));
    let one = json!({"view": "top", "elements": [stud], "name": "Pfosten"});
    let one = add(&mut session, one);
    let drawn = page(&mut session);
    assert_eq!(view(&drawn, &one).name, "Pfosten");
    assert_eq!(seen_in(&drawn, &one), BTreeSet::from([stud]));
    let old = add(&mut session, json!({"view": "top"}));
    assert_eq!(old, "top");
    // The wall again, 4000 at 1:20.
    assert!(is_near(wide(view(&page(&mut session), "top")), 200.0));

    let same = add(&mut session, json!({"view": "front", "elements": [stud]}));
    let refused = [
        // Two views are called so, and their keys tell them apart.
        (
            "drawing.view_edit",
            json!({"view": "Ansicht von vorn", "scale": 25}),
            same.as_str(),
        ),
        (
            "drawing.view_edit",
            json!({"view": "front", "numbers": true}),
            "",
        ),
        (
            "drawing.view_edit",
            json!({"view": "front", "dimensions": "all"}),
            "",
        ),
        (
            "drawing.view_edit",
            json!({"view": "front", "from": [-1e6, 0, 0], "to": [1e6, 0, 100]}),
            "to",
        ),
    ];
    for (id, params, told) in refused {
        let error = format!("{:?}", run_err(&mut session, id, params.clone()));
        assert!(error.contains(told), "{params}: {error}");
    }

    // A printed plan is out of date by a view as well as by a part, and it says by which.
    let dir = tempfile::tempdir().unwrap();
    let print = json!({"drawing": 1, "path": dir.path().join("a.pdf")});
    run(&mut session, "drawing.print", print);
    let list = |session: &mut Session, german: &str| {
        let list = run(session, "drawing.list", json!({}));
        list.notes.iter().any(|note| note.de.contains(german))
    };
    let (views, parts) = (
        "Ansichten seit dem Druck geändert",
        "Teile seit dem Druck geändert",
    );
    assert!(!list(&mut session, views) && !list(&mut session, parts));
    add(&mut session, json!({"view": "back"}));
    assert!(list(&mut session, views) && !list(&mut session, parts));
    let by = json!({"elements": [stud], "by": [50, 0, 0]});
    run(&mut session, "modify.move", by);
    assert!(list(&mut session, parts));
}
