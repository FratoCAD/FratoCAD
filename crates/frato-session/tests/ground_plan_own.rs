//! A ground plan that is kept in the drawing: what somebody puts on it by hand hangs on the walls, their openings and
//! their layers, and what was changed stays with the wall, the opening or the room it was changed at.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, DrawnSheet, Message};
use frato_io_native::Package;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// 20 + 160 + 20, so 200 thick, from the inside to the outside.
const WALL: &str = "platte 20; ständer 160; platte 20";
/// 15 + 95 + 15, so 125 thick.
const INNER: &str = "platte 15; ständer 95; platte 15";
/// The height at which the ground plan is cut.
const CUT: f64 = 1000.0;

fn page(session: &mut Session) -> Arc<DrawnSheet> {
    page_of(session, 1)
}

fn page_of(session: &mut Session, drawing: u64) -> Arc<DrawnSheet> {
    loop {
        let state = session.drawing_sheet(drawing).unwrap();
        if !state.is_working {
            assert!(state.refused.is_none(), "{:?}", state.refused);
            return state.sheet.unwrap();
        }
        session.wait_idle();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The numbers on the sheet by the keys of their things, of those that begin like this.
fn texts(page: &DrawnSheet, of: &str) -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = BTreeMap::new();
    for own in &page.texts {
        let thing = &page.things[usize::try_from(own.thing.unwrap()).unwrap()];
        if thing.key.starts_with(of) {
            all.entry(thing.key.clone())
                .or_default()
                .push_str(&own.text.text);
        }
    }
    all
}

/// The numbers of the dimensions by hand, each one a single value.
fn own(session: &mut Session) -> Vec<String> {
    texts(&page(session), "own/").into_values().collect()
}

fn wall(s: &mut Session, from: [f64; 2], to: [f64; 2], layers: &str) {
    let line = json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0], "layers": layers});
    run(s, "wall.create", line);
}

/// A dimension between two places of the plan.
fn measure(s: &mut Session, points: [[f64; 2]; 2], through: [f64; 2], along: &str) {
    let points = points.map(|[x, y]| [x, y, CUT]);
    let through = [through[0], through[1], CUT];
    let view = page(s).views[0].key.clone();
    let new = json!({"view": view, "points": points, "through": through, "along": along});
    run(s, "drawing.dimension", new);
}

/// A wall 4000 long with its inner face on the X axis and the outer one at −200, and a window from 1500 to 2500.
fn one_wall() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    wall(&mut s, [0.0, 0.0], [4000.0, 0.0], WALL);
    let window = json!({"wall": 1, "position": 1500, "width": 1000});
    run(&mut s, "wall.opening", window);
    run(&mut s, "drawing.ground_plan", json!({}));
    s
}

#[test]
fn what_is_measured_on_a_wall_hangs_on_its_faces_jambs_and_layers() {
    let mut s = one_wall();
    // The window knows the jambs, from the inside to the outside, so that a click takes them before a frame.
    let sheet = page(&mut s);
    let view = &sheet.views[0];
    let places = view.openings.iter().flatten().flatten();
    let places = places.map(|at| view.to_world(*at).map(f64::round));
    let places: Vec<[f64; 2]> = places.map(|[x, y, _]| [x, y]).collect();
    let jamb = |x: f64| [[x, 0.0], [x, -200.0]];
    assert_eq!(places, [jamb(1500.0), jamb(2500.0)].concat());
    for (points, through, along) in [
        // From the start of the wall to the jamb, and over the opening.
        ([[0.0, 0.0], [1500.0, 0.0]], [700.0, 600.0], "level"),
        ([[1500.0, 0.0], [2500.0, 0.0]], [2000.0, 600.0], "level"),
        // From the jamb to the middle of the opening, which is not drawn.
        ([[1500.0, 0.0], [2000.0, 0.0]], [1700.0, 900.0], "level"),
        // From face to face at the end of the wall.
        (
            [[4000.0, 0.0], [4000.0, -200.0]],
            [4600.0, -100.0],
            "upright",
        ),
        // From the inner face to the outer side of the studs.
        (
            [[4000.0, 0.0], [4000.0, -180.0]],
            [5200.0, -100.0],
            "upright",
        ),
        // From the axis to the inner face, in the middle of the wall.
        (
            [[1000.0, -100.0], [1000.0, 0.0]],
            [1000.0, -50.0],
            "upright",
        ),
        // From the inner side of the studs to the outer face.
        (
            [[4000.0, -20.0], [4000.0, -200.0]],
            [5800.0, -100.0],
            "upright",
        ),
    ] {
        measure(&mut s, points, through, along);
    }
    let first = ["1500", "1000", "500", "200", "180", "100", "180"];
    assert_eq!(own(&mut s), first);

    let move_window = json!({"opening": 1, "position": 1750});
    let thicker = |layers: &str| json!({"wall": 1, "layers": layers});
    for (id, change, wanted, says) in [
        (
            "wall.opening",
            move_window,
            vec!["1750", "1000", "500", "200", "180", "100", "180"],
            None,
        ),
        // 40 more to the outside; the axis goes 20 outwards.
        (
            "wall.edit",
            thicker("platte 20; ständer 200; platte 20"),
            vec!["1500", "1000", "500", "240", "220", "120", "220"],
            None,
        ),
        // Without the inner sheet the studs are the second layer from outside as before, and their inner side is the face
        // of the wall now: 160 to their outer side, 180 to the outer face.
        (
            "wall.edit",
            thicker("ständer 160; platte 20"),
            vec!["1500", "1000", "500", "180", "160", "90", "180"],
            None,
        ),
        // The studs are the outermost layer now, and in their place, the second one, is a sheet.
        (
            "wall.edit",
            thicker("platte 20; ständer 160"),
            vec!["1500", "1000", "500", "180", "90"],
            Some("Die 2. Schicht der Wand 1"),
        ),
        // Only what hangs on the window sleeps.
        (
            "wall.opening",
            json!({"opening": 1, "remove": true}),
            vec!["200", "180", "100", "180"],
            Some("Die Öffnung 1 in der Wand 1"),
        ),
    ] {
        let what = format!("{id} {change}");
        run(&mut s, id, change);
        assert_eq!(own(&mut s), wanted, "{what}");
        let notices = page(&mut s).notices.clone();
        let is_said = says.is_none_or(|says| notices.iter().any(|note| note.de.contains(says)));
        assert!(is_said, "{what}: {notices:?}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(own(&mut s), first, "back from {what}");
    }

    // The same after saving and opening.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let kept = page(&mut s);
    let mut again = Session::new(Arc::new(KernelGeometry));
    run(&mut again, "file.open", json!({"path": path}));
    let read = page(&mut again);
    assert_eq!((&read.lines, &read.texts), (&kept.lines, &kept.texts));
}

#[test]
fn the_width_of_a_room_follows_its_walls_also_askew() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    // Their inner faces look at each other, 3500 apart.
    wall(&mut s, [0.0, 0.0], [4000.0, 0.0], WALL);
    wall(&mut s, [4000.0, 3500.0], [0.0, 3500.0], WALL);
    run(&mut s, "drawing.ground_plan", json!({}));
    let view = page(&mut s).views[0].key.clone();
    // The first two points give the edge, so that it is measured square to the wall.
    let square = json!({"view": view, "points": [[1000, 0, CUT], [2000, 0, CUT], [3000, 3500, CUT]],
        "through": [2000, 1000, CUT], "along": "square"});
    run(&mut s, "drawing.dimension", square);
    let ends = [[0.0, 0.0], [4000.0, 0.0]];
    measure(&mut s, ends, [2000.0, 700.0], "straight");
    assert_eq!(own(&mut s), ["3500", "4000"]);
    let further = json!({"wall": 2, "start": [4000, 3600, 0], "end": [0, 3600, 0]});
    run(&mut s, "wall.edit", further);
    assert_eq!(own(&mut s), ["3600", "4000"]);
    let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
    let angle = 23.0_f64.to_radians();
    let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": angle});
    run(&mut s, "modify.rotate", turn);
    assert_eq!(own(&mut s), ["3600", "4000"]);
}

/// A house of two storeys, 6000 by 4000 inside, with a wall across from 3000 that parts the ground floor into two rooms.
fn two_storeys() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    for (storey, foot) in [("EG", 0), ("OG", 2800)] {
        let corners = [[0, 0], [6000, 0], [6000, 4000], [0, 4000]];
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let line = json!({"start": [from[0], from[1], foot], "end": [to[0], to[1], foot],
                "layers": WALL, "storey": storey, "height": 2500});
            run(&mut s, "wall.create", line);
        }
    }
    let across = json!({"start": [3000, 0, 0], "end": [3000, 4000, 0], "layers": "platte 10; ständer 80; platte 10",
        "storey": "EG"});
    run(&mut s, "wall.create", across);
    s
}

#[test]
fn each_storey_has_one_ground_plan() {
    let mut s = two_storeys();
    let names = |s: &mut Session| {
        let all = run(s, "drawing.list", json!({})).value["drawings"].clone();
        let all = all.as_array().unwrap().iter();
        all.map(|own| own["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    run(&mut s, "drawing.ground_plan", json!({"storey": "OG"}));
    assert_eq!(names(&mut s), ["Grundriss OG"]);
    // The other one is made, the one that is there is not made twice.
    run(&mut s, "drawing.ground_plan", json!({}));
    assert_eq!(names(&mut s), ["Grundriss OG", "Grundriss EG"]);
    // Once more there is nothing to make, and the answer leads to the one that is there.
    let again = run(&mut s, "drawing.ground_plan", json!({}));
    assert_eq!(again.value["drawings"], json!([2, 1]));
    assert!(
        again.notes[0].de.contains("1 Grundriss OG"),
        "{:?}",
        again.notes
    );
    assert_eq!(names(&mut s), ["Grundriss OG", "Grundriss EG"]);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(names(&mut s), ["Grundriss OG"]);
    run(&mut s, "edit.undo", json!({}));
    // With a part chosen its storey is meant.
    let stud = s.elements()[0].id;
    run(&mut s, "edit.select", json!({"elements": [stud]}));
    run(&mut s, "drawing.ground_plan", json!({}));
    assert_eq!(names(&mut s), ["Grundriss EG"]);
    // Whoever says that none is meant gets every storey.
    run(&mut s, "drawing.ground_plan", json!({"elements": []}));
    assert_eq!(names(&mut s), ["Grundriss EG", "Grundriss OG"]);
    // Those of a permit show something else and do not count.
    let mut other = two_storeys();
    let permit = json!({"views": ["ground_plans"], "sheets": "single"});
    run(&mut other, "drawing.permit", permit);
    let own = run(&mut other, "drawing.ground_plan", json!({}));
    assert_eq!(own.value["drawings"].as_array().unwrap().len(), 2);
    // A timber beside the house is in none.
    let loose = json!({"start": [0, -5000, 0], "end": [2000, -5000, 0]});
    let loose = run(&mut s, "beam.create", loose).value["element"].clone();
    let error = run_err(&mut s, "drawing.ground_plan", json!({"elements": [loose]}));
    let is_said =
        matches!(&error, CommandError::Refused(m) if m.de.contains("Keins der gewählten Teile"));
    assert!(is_said, "{error:?}");
}

/// The numbers of a chain from left to right.
fn along(page: &DrawnSheet, chain: &str) -> Vec<String> {
    let mut own: Vec<(f64, String)> = Vec::new();
    for text in &page.texts {
        let thing = &page.things[usize::try_from(text.thing.unwrap()).unwrap()];
        if thing.key.starts_with(chain) {
            own.push((text.text.at[0], text.text.text.clone()));
        }
    }
    own.sort_by(|a, b| a.0.total_cmp(&b.0));
    own.into_iter().map(|(_, text)| text).collect()
}

#[test]
fn a_chain_keeps_what_was_taken_out_or_added_when_its_wall_gets_another_window() {
    const CHAIN: &str = "ground/length/below-openings";
    let mut s = two_storeys();
    let window = json!({"wall": 1, "position": 1000, "width": 800});
    run(&mut s, "wall.opening", window);
    run(&mut s, "drawing.ground_plan", json!({"storey": "EG"}));
    let change = |name: &str, x: f64| {
        (
            "drawing.chain",
            json!({"chain": CHAIN, name: [[x, -200, CUT]]}),
        )
    };
    let opening = |params: Value| ("wall.opening", params);
    assert_eq!(along(&page(&mut s), CHAIN), ["1200", "800", "4400"]);
    for ((id, params), wanted) in [
        // The left jamb goes: 1200 + 800.
        (change("drop", 1000.0), &["2000", "4400"][..]),
        // A window from 2100 to 2600: 300 to it and 3600 on to the corner at 6200.
        (
            opening(json!({"wall": 1, "position": 2100, "width": 500})),
            &["2000", "300", "500", "3600"],
        ),
        // The middle of the first one, at 1400 from the inner corner.
        (
            change("add", 1400.0),
            &["1600", "400", "300", "500", "3600"],
        ),
        // It goes 100 to the right, and what was changed goes along.
        (
            opening(json!({"opening": 1, "position": 1100})),
            &["1700", "400", "200", "500", "3600"],
        ),
        // Its left jamb comes back, at 1100. Its circle is on the line of the chain, below the view.
        (
            (
                "drawing.chain",
                json!({"chain": CHAIN, "add": [[1100, -5000, CUT]]}),
            ),
            &["1300", "400", "400", "200", "500", "3600"],
        ),
    ] {
        let before = along(&page(&mut s), CHAIN);
        run(&mut s, id, params);
        assert_eq!(along(&page(&mut s), CHAIN), wanted);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(along(&page(&mut s), CHAIN), before);
        run(&mut s, "edit.redo", json!({}));
    }
}

/// A front with a step: 3400 of it in front and 3000 behind, over the outer faces.
#[test]
fn a_hidden_chain_of_openings_does_not_hide_the_steps_once_the_openings_are_gone() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [
        [0.0, 0.0],
        [3000.0, 0.0],
        [3000.0, 1000.0],
        [6000.0, 1000.0],
        [6000.0, 4000.0],
        [0.0, 4000.0],
    ];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(&mut s, *from, *to, WALL);
    }
    let window = json!({"wall": 1, "position": 1000, "width": 800});
    run(&mut s, "wall.opening", window);
    run(&mut s, "drawing.ground_plan", json!({}));
    let rows = |s: &mut Session| {
        let page = page(s);
        ["openings", "steps"].map(|row| along(&page, &format!("ground/length/below-{row}")))
    };
    let steps = ["3400", "3000"];
    let openings = ["1200", "800", "1400", "3000"];
    assert_eq!(rows(&mut s), [&openings[..], &steps[..]]);
    let hide = json!({"things": ["ground/length/below-openings"]});
    run(&mut s, "drawing.hide", hide);
    assert_eq!(rows(&mut s), [&[][..], &steps[..]]);
    let remove = json!({"opening": 1, "remove": true});
    run(&mut s, "wall.opening", remove);
    assert_eq!(rows(&mut s), [&[][..], &steps[..]]);
}

/// A house of 8000 by 5000 with a window in each wall. The front one stands from 1000 to 1800 and the one at the back from
/// 2200 to 3000, the right one from 1000 to 2010 and the left one from 3000 to 3800.
#[test]
fn a_piece_has_the_chains_of_the_walls_and_openings_in_it() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 5000.0], [0.0, 5000.0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(&mut s, *from, *to, WALL);
    }
    for (wall, position, width) in [
        (1, 1000, 800),
        (2, 1000, 1010),
        (3, 5000, 800),
        (4, 1200, 800),
    ] {
        let window = json!({"wall": wall, "position": position, "width": width});
        run(&mut s, "wall.opening", window);
    }
    run(&mut s, "drawing.ground_plan", json!({}));
    // The piece, on which sides it has a chain of openings, and on which the size of the whole house.
    for (from, to, openings, wholes) in [
        (
            [-500, -500],
            [8500, 5500],
            "below right above left",
            "below right above left",
        ),
        ([-500, -500], [4000, 5500], "below above left", "right left"),
        ([4000, -500], [8500, 5500], "right", "right left"),
        ([-500, -500], [8500, 2500], "below right", "below above"),
        // Only a strip of the left wall, between its faces, and no end of the house.
        ([-100, 500], [4500, 4000], "", ""),
    ] {
        let piece =
            json!({"view": "ground", "from": [from[0], from[1], 0], "to": [to[0], to[1], 0]});
        run(&mut s, "drawing.view_edit", piece.clone());
        let page = page(&mut s);
        let sides = |row: &str| {
            let sides = ["below", "right", "above", "left"].into_iter();
            let is_there = |side: &&str| {
                let key = format!("ground/length/{side}-{row}");
                page.things.iter().any(|own| own.key == key)
            };
            sides.filter(is_there).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            [sides("openings"), sides("steps"), sides("whole")],
            [openings, "", wholes],
            "{piece}"
        );
    }
}

/// The front has a step at 3200 of its outer faces, and the window ends at 1800.
#[test]
fn a_row_moved_on_a_piece_is_still_the_moved_one_when_the_piece_grows() {
    const ROWS: [&str; 2] = ["ground/length/below-openings", "ground/length/below-steps"];
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [
        [0.0, 0.0],
        [3000.0, 0.0],
        [3000.0, 1000.0],
        [6000.0, 1000.0],
        [6000.0, 4000.0],
        [0.0, 4000.0],
    ];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(&mut s, *from, *to, WALL);
    }
    let window = json!({"wall": 1, "position": 1000, "width": 800});
    run(&mut s, "wall.opening", window);
    run(&mut s, "drawing.ground_plan", json!({}));
    let piece = |x: i32| json!({"view": "ground", "from": [x, -500, 0], "to": [6500, 4500, 0]});
    let rows = |s: &mut Session| {
        let page = page(s);
        ROWS.map(|key| {
            let moved = page
                .things
                .iter()
                .find(|own| own.key == key)
                .map(|own| own.moved);
            (along(&page, key), moved)
        })
    };
    // Without the window its row would say the same as that of the steps.
    run(&mut s, "drawing.view_edit", piece(2000));
    let steps = || vec!["3000".to_owned()];
    assert_eq!(rows(&mut s), [(vec![], None), (steps(), Some([0.0, 0.0]))]);
    run(
        &mut s,
        "drawing.move",
        json!({"things": [ROWS[1]], "up": -5}),
    );
    run(&mut s, "drawing.view_edit", piece(500));
    let openings = ["800", "1400", "3000"].map(str::to_owned).to_vec();
    assert_eq!(
        rows(&mut s),
        [(openings, Some([0.0, 0.0])), (steps(), Some([0.0, -5.0]))]
    );
}

/// The axis of wall 1 is at −100, that of the point beside it at −90. Wall 2 looks at both from 3500.
#[test]
fn a_point_sleeps_where_its_wall_does_not_reach_any_more() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    wall(&mut s, [0.0, 0.0], [4000.0, 0.0], WALL);
    wall(&mut s, [6000.0, 3500.0], [0.0, 3500.0], WALL);
    run(&mut s, "drawing.ground_plan", json!({}));
    for (x, y) in [(1375.0, -100.0), (1100.0, -90.0)] {
        measure(&mut s, [[x, y], [x, 3500.0]], [x, 1000.0], "upright");
    }
    assert_eq!(own(&mut s), ["3600", "3590"]);
    for (change, wanted, says) in [
        // 1375 and 1100 from the new start are 3375 and 3100, still in the wall.
        (json!({"start": [2000, 0, 0]}), vec!["3600", "3590"], None),
        // Here they would be 4375 and 4100.
        (
            json!({"start": [3000, 0, 0]}),
            vec![],
            Some("Die Wand 1 ist dort zu Ende."),
        ),
        // The axis goes along, the other one was 90 from the inner face.
        (
            json!({"layers": "ständer 60"}),
            vec!["3530"],
            Some("Die Wand 1 ist nicht mehr so dick."),
        ),
    ] {
        let mut params = json!({"wall": 1});
        let more = change.as_object().unwrap().clone();
        params.as_object_mut().unwrap().extend(more);
        run(&mut s, "wall.edit", params);
        assert_eq!(own(&mut s), wanted, "{change}");
        let notices = page(&mut s).notices.clone();
        let is_said = says.is_none_or(|says| notices.iter().any(|note| note.de.contains(says)));
        assert!(is_said, "{change}: {notices:?}");
        run(&mut s, "edit.undo", json!({}));
    }
}

/// Walls 200 thick stand 1000 apart, more than a key can name one by one.
#[test]
fn a_chain_across_many_walls_keeps_its_change_in_the_file() {
    const ACROSS: &str = "ground/length/inside/across-right-";
    let mut s = Session::new(Arc::new(KernelGeometry));
    for x in (0..65).map(|at| 1000.0 * f64::from(at)) {
        wall(&mut s, [x, 0.0], [x, 2000.0], "ständer 200");
    }
    run(&mut s, "drawing.ground_plan", json!({"paper": "a0"}));
    let before = page(&mut s);
    let chain = before
        .things
        .iter()
        .find(|own| own.key.starts_with(ACROSS))
        .unwrap()
        .key
        .clone();
    // Not every 200 has room on the paper.
    let has_whole = |all: &[String]| all.iter().any(|text| text == "1000");
    assert!(!has_whole(&along(&before, ACROSS)));
    // The side of the first wall goes: 200 + 800.
    let drop = json!({"chain": chain, "drop": [[200, 1000, CUT]]});
    run(&mut s, "drawing.chain", drop);
    let changed = along(&page(&mut s), ACROSS);
    assert!(has_whole(&changed), "{changed:?}");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let mut again = Session::new(Arc::new(KernelGeometry));
    run(&mut again, "file.open", json!({"path": path}));
    assert_eq!(along(&page(&mut again), ACROSS), changed);
}

/// A house of 6000 by 4000 inside, 6400 over the outer faces, and under it one that is 1000 shorter. Nobody names the
/// storeys.
#[test]
fn the_plan_of_a_storey_without_a_name_stays_with_its_walls() {
    fn storey(s: &mut Session, foot: f64, long: f64) {
        let corners = [[0.0, 0.0], [long, 0.0], [long, 4000.0], [0.0, 4000.0]];
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let line = json!({"start": [from[0], from[1], foot], "end": [to[0], to[1], foot],
                "layers": WALL, "height": 2500});
            run(s, "wall.create", line);
        }
    }
    let names = |s: &mut Session| {
        let all = run(s, "drawing.list", json!({})).value["drawings"].clone();
        let all = all.as_array().unwrap().iter();
        all.map(|own| own["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let long = |s: &mut Session| along(&page(s), "ground/length/below-whole");
    let mut s = Session::new(Arc::new(KernelGeometry));
    storey(&mut s, 2800.0, 6000.0);
    run(&mut s, "drawing.ground_plan", json!({}));
    assert_eq!(names(&mut s), ["Grundriss Geschoss"]);
    storey(&mut s, 0.0, 5000.0);
    assert_eq!(long(&mut s), ["6400"]);
    // The second call makes the one of the new storey, and the plan that is there has its new number.
    run(&mut s, "drawing.ground_plan", json!({}));
    let both = ["Grundriss Geschoss 2", "Grundriss Geschoss 1"];
    assert_eq!(names(&mut s), both);
    assert_eq!(long(&mut s), ["6400"]);
    run(&mut s, "drawing.ground_plan", json!({}));
    assert_eq!(names(&mut s), both);

    // A name by hand stays when the storey under it goes, the other plan follows.
    let named = json!({"drawing": 2, "name": "Unten"});
    run(&mut s, "drawing.edit", named);
    // Of the upper walls three are left, then none.
    run(&mut s, "wall.delete", json!({"wall": 3}));
    assert_eq!(long(&mut s), ["6400"]);
    for wall in [1, 2, 4] {
        run(&mut s, "wall.delete", json!({"wall": wall}));
    }
    assert_eq!(names(&mut s), ["Grundriss Geschoss 2", "Unten"]);
    let nothing = page(&mut s);
    let is_said = |note: &Message| note.de.contains("Das Geschoss gibt es nicht mehr");
    assert!(nothing.notices.iter().any(is_said), "{:?}", nothing.notices);
    // One that begins 400 higher than it did is the same storey.
    let last = s.elements().iter().map(|part| part.id).max().unwrap();
    storey(&mut s, 3200.0, 3000.0);
    assert_eq!(long(&mut s), ["3400"]);
    // It gets a name.
    let above = s.elements();
    let above = above.iter().map(|part| part.id).filter(|id| *id > last);
    let above: Vec<u64> = above.collect();
    run(
        &mut s,
        "storey.name",
        json!({"elements": above, "name": "OG"}),
    );
    assert_eq!(long(&mut s), ["3400"]);
    assert_eq!(names(&mut s), ["Grundriss OG", "Unten"]);
}

#[test]
fn a_floor_drawn_after_the_cellar_walls_does_not_take_the_plan_downstairs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("house.frato");
    for walls_first in [true, false] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let walls = |s: &mut Session, z, height| {
            let how = json!({"layers": "studs 160", "height": height});
            common::house::around(s, [0, 0], [5200, 4100], z, &how);
        };
        walls(&mut s, 0, 2500);
        run(&mut s, "floor.create", json!({}));
        run(&mut s, "wall.above", json!({"height": 2400}));
        run(&mut s, "drawing.ground_plan", json!({}));
        run(
            &mut s,
            "drawing.edit",
            json!({"drawing": 1, "name": "Main floor"}),
        );
        let floor = json!({"outline": [[-160,-160,0],[5360,-160,0],[5360,4260,0],[-160,4260,0]], "height": -262});
        for first in [true, false] {
            if first == walls_first {
                walls(&mut s, -2700, 2438);
            } else {
                run(&mut s, "floor.create", floor.clone());
            }
            if first {
                // In one order this saves both sets of walls as a single level.
                run(&mut s, "file.save", json!({"path": path}));
                s = Session::new(Arc::new(KernelGeometry));
                run(&mut s, "file.open", json!({"path": path}));
            }
        }
        run(&mut s, "edit.undo", json!({}));
        run(&mut s, "edit.redo", json!({}));
        // Same outline on all floors. Only the original four walls enclose room 1-2-3-4.
        let rooms = texts(&page(&mut s), "ground/note/room-");
        assert!(rooms.contains_key("ground/note/room-1-2-3-4"), "{rooms:?}");
        let list = run(&mut s, "drawing.list", json!({}));
        assert_eq!(list.value["drawings"][0]["name"], "Main floor");
    }
}

#[test]
fn renewal_finds_the_printed_storey_even_in_an_older_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("house.frato");
    let svg = dir.path().join("ground.svg");
    let print = json!({"path": svg, "language": "en"});
    let how = json!({"layers": "studs 160", "height": 2500});
    let mut s = Session::new(Arc::new(KernelGeometry));
    common::house::around(&mut s, [0, 0], [5200, 4100], 0, &how);
    run(&mut s, "sheet.ground_plan", print.clone());
    run(&mut s, "file.save", json!({"path": path}));
    let original = newest().load::<Value>(&path).unwrap().package.document;
    let check =
        |s: &mut Session| run(s, "sheet.check", json!({})).value["plans_up_to_date"].clone();
    for (old, changed) in [(false, false), (true, false), (true, true)] {
        let mut doc = original.clone();
        let record = &mut doc["printed_plans"]["ground Storey"];
        if old {
            record["request"].as_object_mut().unwrap().remove("storey");
        }
        if changed {
            record["fingerprint"] = json!("0123456789AB");
        }
        newest().save(&path, &Package::new(doc)).unwrap();
        let mut s = Session::new(Arc::new(KernelGeometry));
        run(&mut s, "file.open", json!({"path": path}));
        common::house::around(&mut s, [0, 0], [4200, 3600], -2700, &how);
        assert_eq!(check(&mut s), 0);
        let renewed = dir.path().join("renewed.svg");
        let ask = json!({"path": renewed});
        // An older print is still identifiable even when it was already stale on opening.
        run(&mut s, "sheet.renew", ask);
        let image = std::fs::read_to_string(&renewed).unwrap();
        // The original room is 5.2 x 4.1 m; the cellar is 4.2 x 3.6 m.
        assert!(image.contains("21.32") && !image.contains("15.12"));
        assert!(image.contains("Ground plan Storey 2"));
        assert_eq!(check(&mut s), 1);
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(check(&mut s), 0);
        std::fs::remove_file(renewed).unwrap();
        run(&mut s, "sheet.ground_plan", print.clone());
        assert_eq!(check(&mut s), 2);
    }

    // One old record, two levels. Its ordinal says cellar but only the upper print fits.
    common::house::around(&mut s, [0, 0], [4200, 3600], -2700, &how);
    run(&mut s, "sheet.ground_plan", print);
    run(&mut s, "file.save", json!({"path": path}));
    let mut both = newest().load::<Value>(&path).unwrap().package.document;
    let mut upper = both["printed_plans"]["ground Storey 2"].take();
    upper["request"].as_object_mut().unwrap().remove("storey");
    upper["request"]["scope"]["of"] = json!(0);
    for matches in [true, false] {
        if !matches {
            upper["fingerprint"] = json!("0123456789AB");
        }
        both["printed_plans"] = json!({"ground Storey 2": upper});
        newest().save(&path, &Package::new(both.clone())).unwrap();
        run(&mut s, "file.open", json!({"path": path, "discard": true}));
        assert_eq!(check(&mut s), 0);
        let ask = json!({"path": svg});
        if matches {
            let out = run(&mut s, "sheet.renew", ask);
            assert!(!out.notes.iter().any(|note| note.en.contains("forgotten")));
            assert!(std::fs::read_to_string(&svg).unwrap().contains("21.32"));
            assert_eq!(check(&mut s), 1);
        } else {
            let error = run_err(&mut s, "sheet.renew", ask);
            assert!(matches!(error, CommandError::Refused(why) if why.en.contains("unclear")));
        }
    }
}

#[test]
fn a_new_issue_keeps_one_print_per_storey_and_language() {
    let dir = tempfile::tempdir().unwrap();
    let print = json!({"path": dir.path().join("all.pdf"), "language": "en"});
    let renew = json!({"path": dir.path().join("again.pdf")});
    for case in [
        "deleted",
        "renumbered",
        "merged",
        "split two",
        "split three",
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let split = case.starts_with("split");
        let storey = if split { "EG" } else { "" };
        let how = json!({"layers": "studs 160", "height": 2500, "storey": storey});
        common::house::around(&mut s, [0, 0], [5200, 4100], 0, &how);
        if !split {
            common::house::around(&mut s, [0, 0], [4200, 3600], 2800, &how);
        }
        if case == "renumbered" {
            common::house::around(&mut s, [0, 0], [4200, 3600], 5600, &how);
        }
        run(&mut s, "sheet.ground_plan", print.clone());
        let parts = |walls: &[i32]| {
            s.elements()
                .into_iter()
                .filter(|e| walls.iter().any(|w| e.group == format!("Wand {w}")))
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        match case {
            "deleted" => {
                run(&mut s, "wall.delete", json!({"wall": [5,6,7,8]}));
                let out = run(&mut s, "sheet.renew", renew.clone());
                assert_eq!(out.value["gone"], json!(["Ground plan Storey 2"]));
            }
            "renumbered" => {
                run(&mut s, "wall.delete", json!({"wall": [1,2,3,4]}));
                run(&mut s, "sheet.ground_plan", print.clone());
            }
            "merged" => {
                let ids = parts(&[5, 6, 7, 8]);
                run(
                    &mut s,
                    "modify.move",
                    json!({"elements": ids, "by": [9000,0,-2800]}),
                );
                let out = run(&mut s, "sheet.renew", renew.clone());
                assert_eq!(out.value["plans"].as_array().unwrap().len(), 1);
            }
            _ => {
                // Even a 2:2 tie or a 3:1 majority elsewhere leaves the EG print with EG.
                let ids = if case == "split two" {
                    parts(&[1, 2])
                } else {
                    parts(&[1, 2, 3])
                };
                run(
                    &mut s,
                    "storey.name",
                    json!({"elements": ids, "name": "Anbau"}),
                );
                let out = run(&mut s, "sheet.renew", renew.clone());
                assert_eq!(out.value["plans"][0]["name"], "Ground plan EG");
                run(
                    &mut s,
                    "sheet.ground_plan",
                    json!({"path": dir.path().join("eg.pdf"), "language": "de", "storey": "EG"}),
                );
            }
        }
        let state = run(&mut s, "sheet.check", json!({})).value;
        assert_eq!(state["plans_out_of_date"], json!([]), "{case}");
        let expected = if split || case == "renumbered" { 2 } else { 1 };
        assert_eq!(state["plans_up_to_date"], expected, "{case}");
    }
}

/// Where the text of a thing is, and how it reads.
fn place(page: &DrawnSheet, key: &str) -> Option<([f64; 2], String)> {
    let mut all = page.texts.iter();
    let own = all.find(|text| {
        let thing = &page.things[usize::try_from(text.thing.unwrap()).unwrap()];
        thing.key == key
    })?;
    Some((own.text.at, own.text.text.clone()))
}

#[test]
fn what_was_changed_at_a_room_goes_with_its_walls_and_never_to_another_room() {
    const LEFT: &str = "ground/note/room-1-3-4-9";
    const RIGHT: &str = "ground/note/room-1-2-3-9";
    let mut s = two_storeys();
    run(&mut s, "drawing.ground_plan", json!({"storey": "EG"}));
    let by = json!({"things": [RIGHT], "right": 9, "up": 7});
    let left = place(&page(&mut s), LEFT);
    let whole = place(&page(&mut s), RIGHT).unwrap();
    run(&mut s, "drawing.move", by);
    let moved = place(&page(&mut s), RIGHT).unwrap();
    let shift = [moved.0[0] - whole.0[0], moved.0[1] - whole.0[1]];
    assert!((shift[0] - 9.0).hypot(shift[1] - 7.0) < 1e-6, "{shift:?}");

    // Another name moves nothing. The middle of the text stays, so a shorter word begins a little farther right.
    run(
        &mut s,
        "room.name",
        json!({"at": [4500, 2000, 0], "name": "Küche"}),
    );
    let named = place(&page(&mut s), RIGHT).unwrap();
    assert_eq!(named.1, "Küche");
    assert!((named.0[1] - moved.0[1]).abs() < 1e-6 && (named.0[0] - moved.0[0]).abs() < 2.0);
    assert_eq!(place(&page(&mut s), LEFT), left);

    // Another wall in the place of the right one: three of the old walls are round both rooms.
    run(&mut s, "wall.delete", json!({"wall": 2}));
    let again =
        json!({"start": [6000, 0, 0], "end": [6000, 4000, 0], "layers": WALL, "storey": "EG"});
    run(&mut s, "wall.create", again);
    let after = page(&mut s);
    let lost = "1 Änderung von Hand findet nichts mehr";
    let is_said = after.notices.iter().any(|note| note.de.contains(lost));
    assert!(is_said, "{:?}", after.notices);
    assert_eq!(place(&after, LEFT), left);
}

/// 8000 by 5000 inside. Wall 5, 125 thick, parts it at 2500, and wall 6 the lower half from 5000 on into a kitchen of 5000
/// by 2375 and a bath of 2875 by 2375. With `is_four` wall 7 does so with the upper half: 5000 and 2875 by 2500.
fn rooms(is_four: bool) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 5000.0], [0.0, 5000.0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(&mut s, *from, *to, WALL);
    }
    wall(&mut s, [0.0, 2500.0], [8000.0, 2500.0], INNER);
    wall(&mut s, [5000.0, 0.0], [5000.0, 2375.0], INNER);
    let mut names = vec![([1000, 1000, 0], "Küche"), ([7000, 1000, 0], "Bad")];
    if is_four {
        wall(&mut s, [5000.0, 2500.0], [5000.0, 5000.0], INNER);
        names.extend([([7000, 4000, 0], "Schlafen"), ([1000, 4000, 0], "Wohnen")]);
    }
    for (at, name) in names {
        run(&mut s, "room.name", json!({"at": at, "name": name}));
    }
    run(&mut s, "drawing.ground_plan", json!({}));
    s
}

const KITCHEN: &str = "ground/note/room-1-4-5-6";
const BATH: &str = "ground/note/room-1-2-5-6";
const SLEEPING: &str = "ground/note/room-2-3-5-7";

/// How far a text was pushed from the place that the plan gives it.
fn pushed(s: &mut Session, key: &str) -> [f64; 2] {
    let at = place(&page(s), key).unwrap().0;
    run(s, "drawing.reset", json!({"all": true}));
    let plain = place(&page(s), key).unwrap().0;
    run(s, "edit.undo", json!({}));
    [at[0] - plain[0], at[1] - plain[1]]
}

fn is_near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 0.01
}

/// The kitchen has 11.875 m² and is 0.62 of the 19 m² that it has without wall 6, the bath with 6.83 m² is 0.36. Without
/// wall 7 there are 20 m², of which 7.19 are 0.36. Without wall 5 all is one room, far larger than each.
#[test]
fn only_a_room_that_is_most_of_a_new_one_gives_it_what_was_changed() {
    const LOWER: &str = "ground/note/room-1-2-4-5";
    const UPPER: &str = "ground/note/room-2-3-4-5";
    for (is_four, hidden, moved, out, key, wanted, asleep) in [
        (
            false,
            Some(BATH),
            vec![],
            6,
            LOWER,
            [0.0, 0.0],
            "Raum „Bad“",
        ),
        (
            false,
            None,
            vec![(BATH, -10, 8)],
            6,
            LOWER,
            [0.0, 0.0],
            "Raum „Bad“",
        ),
        (
            false,
            None,
            vec![(BATH, -10, 8), (KITCHEN, 5, -3)],
            6,
            LOWER,
            [5.0, -3.0],
            "Raum „Bad“",
        ),
        (
            true,
            Some(SLEEPING),
            vec![],
            7,
            UPPER,
            [0.0, 0.0],
            "Raum „Schlafen“",
        ),
        (
            true,
            Some(BATH),
            vec![],
            5,
            "ground/note/room-1-2-3-4-6-7",
            [0.0, 0.0],
            "Raum „Bad“",
        ),
    ] {
        let what = format!("without wall {out}: hidden {hidden:?}, moved {moved:?}");
        let mut s = rooms(is_four);
        if let Some(hidden) = hidden {
            run(&mut s, "drawing.hide", json!({"things": [hidden]}));
        }
        for (key, right, up) in moved {
            run(
                &mut s,
                "drawing.move",
                json!({"things": [key], "right": right, "up": up}),
            );
        }
        run(&mut s, "wall.delete", json!({"wall": out}));
        let after = page(&mut s);
        let keys: Vec<&str> = after.things.iter().map(|own| own.key.as_str()).collect();
        assert!(place(&after, key).is_some(), "{what}: {keys:?}");
        let push = pushed(&mut s, key);
        assert!(is_near(push, wanted), "{what}: {push:?}");
        let is_said = after.notices.iter().any(|note| note.de.contains(asleep));
        assert!(is_said, "{what}: {:?}", after.notices);
        assert!(
            !after.notices.iter().any(|note| note.de.contains("Küche")),
            "{what}"
        );
    }
}

/// 18 mm at 1:50 are 900 mm of the house, and these are 9 mm at 1:100. The line of a chain stays 6 mm off.
#[test]
fn a_text_stays_in_its_room_in_another_scale() {
    const UPPER: &str = "ground/note/room-2-3-4-5";
    let mut s = rooms(false);
    run(&mut s, "drawing.edit", json!({"drawing": 1, "scale": 50}));
    run(
        &mut s,
        "drawing.move",
        json!({"things": [UPPER], "up": -18}),
    );
    run(&mut s, "drawing.edit", json!({"drawing": 1, "scale": 100}));
    let push = pushed(&mut s, UPPER);
    assert!(is_near(push, [0.0, -9.0]), "{push:?}");
    // One more here is 100 of the house, so 1000 in all.
    run(&mut s, "drawing.move", json!({"things": [UPPER], "up": -1}));
    run(&mut s, "drawing.edit", json!({"drawing": 1, "scale": 50}));
    let push = pushed(&mut s, UPPER);
    assert!(is_near(push, [0.0, -20.0]), "{push:?}");
}

/// Without the wall behind it the stair stands in no room, and its words are where they were on the paper.
#[test]
fn the_words_of_a_stair_stay_where_they_were_put_when_its_room_is_open() {
    const STAIR: &str = "ground/note/stair-2";
    let mut s = rooms(false);
    let stair =
        json!({"start": [1000, 3700, 0], "to": [6000, 3700, 0], "height": 2800, "width": 900});
    run(&mut s, "stair.create", stair);
    let by = json!({"things": [STAIR], "right": 6, "up": 4});
    run(&mut s, "drawing.move", by);
    // The room is open, and then closed again.
    let back = json!({"start": [8000, 5000, 0], "end": [0, 5000, 0], "layers": WALL});
    for (id, params) in [("wall.delete", json!({"wall": 3})), ("wall.create", back)] {
        run(&mut s, id, params);
        for id in ["drawing.hide", "drawing.show"] {
            run(&mut s, id, json!({"things": [STAIR]}));
        }
        let push = pushed(&mut s, STAIR);
        assert!(is_near(push, [6.0, 4.0]), "{id}: {push:?}");
    }
}

/// The middle of the studs, 95 in the wall, is no face, axis or layer, and the plate there is not cut.
#[test]
fn a_point_in_a_wall_does_not_hang_on_a_plate_under_the_cut() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    wall(&mut s, [0.0, 0.0], [4000.0, 0.0], WALL);
    run(&mut s, "drawing.ground_plan", json!({}));
    measure(
        &mut s,
        [[0.0, -95.0], [3000.0, -95.0]],
        [300.0, -900.0],
        "level",
    );
    assert_eq!(own(&mut s), ["3000"]);
    let door = json!({"wall": 1, "position": 1500, "kind": "door"});
    run(&mut s, "wall.opening", door);
    assert_eq!(own(&mut s), ["3000"]);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "wall.divide", json!({"wall": 1, "longest": 2000}));
    assert_eq!(own(&mut s), ["3000"]);
}

fn rectangle(storey: &str, width: i32, start: usize) -> Value {
    let mut points = [[0, 0, 0], [width, 0, 0], [width, 4520, 0], [0, 4520, 0]];
    points.rotate_left(start);
    json!({
        "points": points,
        "closed": true, "height": 2500, "thickness": 160, "braces": "none", "pins": 0,
        "storey": storey
    })
}

fn frame(s: &mut Session, storey: &str) {
    run(s, "timberwall.create", rectangle(storey, 3920, 0));
}

#[test]
fn only_remembered_frame_numbers_raise_the_file_version() {
    // Both kinds of wall may be number 1. Only a remembered frame needs more than 32 bits.
    for (case, version) in [
        ("ordinary", 7),
        ("storey", 8),
        ("printed", 8),
        ("named", 7),
        ("directions", 8),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("house.frato");
        match case {
            "ordinary" => wall(&mut s, [0.0, 0.0], [3920.0, 0.0], WALL),
            "named" | "directions" => frame(&mut s, "EG"),
            _ => frame(&mut s, ""),
        }
        if case == "printed" {
            let print = json!({"path": dir.path().join("ground.svg")});
            run(&mut s, "sheet.ground_plan", print);
        } else {
            run(&mut s, "drawing.ground_plan", json!({}));
        }
        if case == "directions" {
            measure(
                &mut s,
                [[0.0, 0.0], [3920.0, 4520.0]],
                [0.0, -600.0],
                "level",
            );
        }
        let file = json!({"path": path});
        run(&mut s, "file.save", file.clone());
        let saved = newest().load::<Value>(&path).unwrap();
        assert_eq!(saved.source_version, version, "{case}");
        let mut again = Session::new(Arc::new(KernelGeometry));
        run(&mut again, "file.open", file.clone());
        run(&mut again, "file.save", file);
        let reopened = newest().load::<Value>(&path).unwrap();
        let key = if case == "printed" {
            "printed_plans"
        } else {
            "drawings"
        };
        assert_eq!(
            saved.package.document[key], reopened.package.document[key],
            "{case}"
        );
    }
}

#[test]
fn both_kept_ground_plans_follow_an_unnamed_frame() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    frame(&mut s, "");
    let frame_parts: Vec<_> = s.elements().iter().map(|part| part.id).collect();
    let room = json!({"at": [1960, 2260, 0], "name": "Octagon"});
    run(&mut s, "room.name", room);
    run(&mut s, "drawing.ground_plan", json!({}));
    run(&mut s, "drawing.permit", json!({"views": ["ground_plans"]}));
    let again = run(&mut s, "drawing.ground_plan", json!({}));
    assert_eq!(again.value["drawing"], 1);
    // Inside the frame (3920 - 2 × 160) × (4520 - 2 × 160) gives 15.12 m².
    let check = |s: &mut Session| {
        for drawing in [1, 2] {
            let sheet = page_of(s, drawing);
            let words: Vec<_> = sheet
                .texts
                .iter()
                .map(|own| own.text.text.as_str())
                .collect();
            for word in ["Octagon", "15,12 m²"] {
                assert!(words.contains(&word), "plan {drawing}: {words:?}");
            }
        }
    };
    check(&mut s);
    // Ordinary wall 1 stands below timber wall 1. Move the frame further than the
    // 500 mm fallback after reopening, so only its saved identity can find it.
    let lower = json!({"start": [0, 0, -3000], "end": [5000, 0, -3000], "height": 2500});
    run(&mut s, "wall.create", lower);
    let dir = tempfile::tempdir().unwrap();
    let file = json!({"path": dir.path().join("frame.frato")});
    run(&mut s, "file.save", file.clone());
    s = Session::new(Arc::new(KernelGeometry));
    run(&mut s, "file.open", file);
    let shift = json!({"elements": frame_parts, "by": [800, 0, 3000]});
    run(&mut s, "modify.move", shift);
    check(&mut s);
    run(&mut s, "timberwall.delete", json!({"timberwall": 1}));
    let rests = |s: &mut Session| {
        let list = run(s, "drawing.list", json!({}));
        assert_eq!(list.value["drawings"][1]["asleep"], true);
        assert!(
            page(s)
                .notices
                .iter()
                .any(|note| note.en.contains("its storey is gone"))
        );
    };
    rests(&mut s);
    // A replacement down at zero may reuse the number, but not the plans.
    frame(&mut s, "");
    rests(&mut s);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    check(&mut s);
}

#[test]
fn a_set_prints_its_half_timber_ground_plan() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    frame(&mut s, "EG");
    run(&mut s, "drawing.ground_plan", json!({}));
    let set = json!({"name": "Ground", "drawings": [1]});
    run(&mut s, "drawing.plan_set", set);
    // The cut at 1000 meets all four sides of the 2500 high frame: one sheet, none asleep.
    let dir = tempfile::tempdir().unwrap();
    let ask = json!({"set": "Ground", "path": dir.path().join("ground.dxf")});
    let printed = run(&mut s, "drawing.print", ask);
    let files = printed.value["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert!(std::path::Path::new(files[0].as_str().unwrap()).is_file());
}

#[test]
fn a_dimension_turns_with_the_frame_that_sets_the_direction_of_the_plan() {
    // The frame outweighs the 5000 diagonal. Its horizontal projection is 9000 - 5000,
    // not the 3000 rise, even when the diagonal passes 45°. Alone the frame spans 3920.
    for (mixed, points, width) in [
        (true, [[5000.0, 0.0], [9000.0, 3000.0]], "4000"),
        (false, [[0.0, 0.0], [3920.0, 4520.0]], "3920"),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        frame(&mut s, "EG");
        if mixed {
            let wall = json!({"start": [5000, 0, 0], "end": [9000, 3000, 0], "height": 2500, "storey": "EG"});
            run(&mut s, "wall.create", wall);
        }
        run(&mut s, "drawing.ground_plan", json!({"paper": "a1"}));
        measure(&mut s, points, [points[0][0], -600.0], "level");
        let all: Vec<_> = s.elements().iter().map(|part| part.id).collect();
        for angle in [23.0_f64, 90.0, -90.0] {
            let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": angle.to_radians()});
            run(&mut s, "modify.rotate", turn);
            assert_eq!(own(&mut s), [width], "{mixed} {angle}");
        }
    }
    // A square can turn onto its own corners. Between the posts it is still
    // 14000 − 10000 along the front, not the 60 offset across it.
    for (degrees, restart) in [(90, false), (180, false), (270, false), (90, true)] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let mut points = [
            [10000, 10000, 0],
            [14000, 10000, 0],
            [14000, 14000, 0],
            [10000, 14000, 0],
        ];
        let mut square = rectangle("EG", 4000, 0);
        square["points"] = json!(points);
        run(&mut s, "timberwall.create", square);
        run(&mut s, "drawing.ground_plan", json!({"paper":"a1"}));
        let ends = [[10000.0, 10000.0], [14000.0, 10060.0]];
        measure(&mut s, ends, [10000.0, 9400.0], "level");
        let ids: Vec<_> = s.elements().iter().map(|part| part.id).collect();
        let angle = f64::from(degrees).to_radians();
        let turn =
            json!({"elements": ids, "centre": [12000, 12000, 0], "about": "z", "angle": angle});
        run(&mut s, "modify.rotate", turn);
        assert_eq!(own(&mut s), ["4000"], "{degrees}");
        if restart {
            // Start one corner back, first immediately after a turn, then without it.
            // The previous command must not make this edit count as another turn.
            let enter = |s: &mut Session, points: [[i32; 3]; 4]| {
                let edit = json!({"timberwall": 1, "closed": true, "points": points});
                run(s, "timberwall.edit", edit);
                own(s)
            };
            let after_turn = enter(&mut s, points);
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.undo", json!({}));
            points.rotate_right(1);
            assert_eq!(after_turn, enter(&mut s, points));
            continue;
        }
        if degrees == 180 {
            // The length alone cannot tell a half turn: the line is now above the house.
            let sheet = page(&mut s);
            assert!(drawn_in(&sheet, "own/1")[1][1] > sheet.views[0].high[1]);
        }
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(own(&mut s), ["4000"]);
        run(&mut s, "edit.redo", json!({}));
        assert_eq!(own(&mut s), ["4000"]);
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"path":dir.path().join("square.frato")});
        run(&mut s, "file.save", file.clone());
        let mut again = Session::new(Arc::new(KernelGeometry));
        run(&mut again, "file.open", file);
        assert_eq!(own(&mut again), ["4000"]);
    }
    // Turn the annex alone. Four or six sides must not outvote the house or turn
    // a dimension between stationary posts. At 60° the paper lies at −30°, so
    // the span is 3920 cos(30°) − 4520 sin(30°) = 1134.82.
    for (on_frame, angle, width) in [
        (false, 90.0_f64, "3920"),
        (false, 60.0, "1134,8"),
        (true, 90.0, "3920"),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let mut annex = rectangle("EG", 3000, 0);
        if on_frame {
            annex["points"] = json!([
                [-9000, 0, 0],
                [-4000, 0, 0],
                [-4000, 2000, 0],
                [-7000, 2000, 0],
                [-7000, 5000, 0],
                [-9000, 5000, 0]
            ]);
        }
        run(&mut s, "timberwall.create", annex);
        let ids: Vec<_> = s.elements().iter().map(|part| part.id).collect();
        let points = if on_frame {
            frame(&mut s, "EG");
            [[0.0, 0.0], [3920.0, 4520.0]]
        } else {
            let wall = json!({"start":[6000,0,0],"end":[14000,0,0],"height":2500,"storey":"EG"});
            run(&mut s, "wall.create", wall);
            posts(&mut s).0
        };
        run(&mut s, "drawing.ground_plan", json!({"paper":"a0"}));
        measure(&mut s, points, [points[0][0], -900.0], "level");
        let turn =
            json!({"elements":ids, "centre":[0,0,0], "about":"z", "angle":angle.to_radians()});
        run(&mut s, "modify.rotate", turn);
        assert_eq!(own(&mut s), [width], "{on_frame} {angle}");
    }
}

fn posts(s: &mut Session) -> ([[f64; 2]; 2], [u64; 2]) {
    let posts = [[20000.0, 0.0], [23920.0, 4520.0]];
    let ids = posts.map(|[x, y]| beam(s, [x, y, 0.0], [x, y, 3000.0], 140.0, 140.0));
    run(s, "storey.name", json!({"elements": ids, "name": "EG"}));
    (posts, ids)
}

#[test]
fn renumbered_or_replaced_frame_sides_do_not_turn_the_plan() {
    let mut longer = None;
    for (width, start, replace) in [
        (3920, 1, false),
        (4200, 0, false),
        (4200, 1, false),
        (3920, 1, true),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        frame(&mut s, "EG");
        // Even when the frame is replaced, the posts still stand 23920 - 20000 apart in X.
        let (posts, ids) = posts(&mut s);
        run(&mut s, "drawing.ground_plan", json!({"paper": "a0"}));
        measure(&mut s, posts, [20000.0, -600.0], "level");
        if !replace {
            measure(
                &mut s,
                [[0.0, 0.0], [3920.0, 4520.0]],
                [0.0, -600.0],
                "level",
            );
        }
        let next = rectangle("EG", width, start);
        if replace {
            run(&mut s, "timberwall.delete", json!({"timberwall": 1}));
            run(&mut s, "timberwall.create", next);
        } else {
            let edit = json!({"timberwall": 1, "points": next["points"], "closed": true});
            run(&mut s, "timberwall.edit", edit);
        }
        let after = own(&mut s);
        assert_eq!(after[0], "3920");
        if !replace && width == 3920 {
            assert_eq!(after[1], "3920");
        } else if width == 4200 && start == 0 {
            longer = Some(after.clone());
        } else if width == 4200 {
            // A longer wall can lose the old pick. Its new first corner must make no difference.
            assert_eq!(longer.as_ref(), Some(&after));
        }
        let frame: Vec<_> = s
            .elements()
            .iter()
            .map(|part| part.id)
            .filter(|id| !ids.contains(id))
            .collect();
        let turn = json!({"elements": frame, "centre": [0, 0, 0], "about": "z", "angle": std::f64::consts::FRAC_PI_2});
        run(&mut s, "modify.rotate", turn);
        assert_eq!(own(&mut s), after);
    }
}

#[test]
fn what_is_on_a_plan_by_hand_goes_along_when_the_house_is_turned() {
    let around = |[x, y]: [f64; 2], degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        [x * cos - y * sin, x * sin + y * cos]
    };
    // Inside along the front and along the left side, 500 off the wall.
    let front = ([[0.0, 0.0], [5000.0, 0.0]], [2000.0, 500.0]);
    let side = ([[0.0, 0.0], [0.0, 2375.0]], [500.0, 1000.0]);
    for turns in [
        vec![45.0],
        vec![60.0],
        vec![90.0],
        vec![180.0],
        vec![-90.0],
        vec![23.0; 4],
    ] {
        let mut s = rooms(false);
        measure(&mut s, front.0, front.1, "level");
        measure(&mut s, side.0, side.1, "upright");
        // Of the chain from the front to the back the upper face of wall 5 goes.
        let whole = page(&mut s);
        let mut chains = whole.things.iter().map(|own| own.key.as_str());
        let chain = chains.find(|key| key.starts_with("ground/length/inside/across-up-"));
        run(
            &mut s,
            "drawing.chain",
            json!({"chain": chain, "drop": [[1000, 2500, CUT]]}),
        );
        let by = json!({"things": ["ground/length/below-whole"], "up": -7});
        run(&mut s, "drawing.move", by);
        run(
            &mut s,
            "drawing.move",
            json!({"things": [BATH], "right": 6}),
        );
        // The words over the plan belong to the paper.
        run(
            &mut s,
            "drawing.move",
            json!({"things": ["ground/name"], "right": 20}),
        );
        for angle in &turns {
            let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
            let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": f64::to_radians(*angle)});
            run(&mut s, "modify.rotate", turn);
        }
        let after = page(&mut s);
        assert_eq!(own(&mut s), ["5000", "2375"], "{turns:?}");
        let name = pushed(&mut s, "ground/name");
        assert!(is_near(name, [20.0, 0.0]), "{turns:?}: {name:?}");
        assert!(
            !after
                .notices
                .iter()
                .any(|note| note.de.contains("nichts mehr")),
            "{turns:?}: {:?}",
            after.notices
        );
        // The same two put there anew, along the walls as they lie now.
        let after = [drawn_in(&after, "own/1"), drawn_in(&after, "own/2")];
        run(
            &mut s,
            "drawing.remove",
            json!({"things": ["own/1", "own/2"]}),
        );
        let angle: f64 = turns.iter().sum();
        for (points, through) in [front, side] {
            let points = points.map(|at| around(at, angle));
            measure(&mut s, points, around(through, angle), "straight");
        }
        let new = page(&mut s);
        let new = [drawn_in(&new, "own/3"), drawn_in(&new, "own/4")];
        for (old, new) in after.iter().zip(&new) {
            let is_same = is_near(old[0], new[0]) && is_near(old[1], new[1]);
            assert!(is_same, "{turns:?}: {after:?} {new:?}");
        }
    }
}

/// Where the lowest corner of a cloud and the start of a text are in the building.
fn cloud_and_text(s: &mut Session) -> [[f64; 2]; 2] {
    let page = page(s);
    let view = &page.views[0];
    assert_eq!((view.right, view.up), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
    let text = place(&page, "own/2").unwrap().0;
    [drawn_in(&page, "own/1")[0], text]
        .map(|at| [0, 1].map(|axis| view.origin[axis] + (at[axis] - view.low[axis]) * view.scale))
}

/// The house of [`rooms`] with a window from 1500 to 2500 in its front, a cloud around that with its middle at
/// (2000, -100), and a text in the room beside the wall at x = 8000.
#[test]
fn what_is_drawn_on_a_ground_plan_goes_with_its_wall_or_its_window() {
    let mut s = rooms(false);
    let window = |position: f64| json!({"wall": 1, "position": position, "width": 1000});
    run(&mut s, "wall.opening", window(1500.0));
    let view = page(&mut s).views[0].key.clone();
    let cloud =
        json!({"form": "cloud", "points": [[1400, -300, CUT], [2600, 100, CUT]], "view": view});
    run(&mut s, "drawing.shape", cloud);
    let text = json!({"text": "Regal", "at": [7000, 3800, CUT], "view": view});
    run(&mut s, "drawing.text", text);
    let first = cloud_and_text(&mut s);

    let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
    let quarter = std::f64::consts::FRAC_PI_2;
    let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": quarter});
    let further = json!({"wall": 2, "start": [8500, 0, 0], "end": [8500, 5000, 0]});
    let moved = json!({"opening": 1, "position": 1750});
    let gone = json!({"opening": 1, "remove": true});
    let none = [0.0, 0.0];
    for (steps, by_cloud, by_text) in [
        (
            vec![("wall.opening", moved.clone())],
            [250.0, 0.0],
            Some(none),
        ),
        (
            vec![("wall.edit", further.clone())],
            none,
            Some([500.0, 0.0]),
        ),
        // Without the window it holds on the wall, and does not go with a new one.
        (
            vec![("wall.opening", gone), ("wall.opening", window(4000.0))],
            none,
            Some(none),
        ),
        // Without the wall it holds on another one of the storey.
        (vec![("wall.delete", json!({"wall": 1}))], none, Some(none)),
        // The middle goes from (2000, -100) to (100, 2000). It is not turned itself.
        (vec![("modify.rotate", turn)], [-1900.0, 2100.0], None),
    ] {
        let count = steps.len();
        for (id, params) in &steps {
            run(&mut s, id, params.clone());
        }
        let now = cloud_and_text(&mut s);
        let wanted = |at: usize, by: [f64; 2]| [first[at][0] + by[0], first[at][1] + by[1]];
        assert!(
            is_near(now[0], wanted(0, by_cloud)),
            "{steps:?}: {first:?} {now:?}"
        );
        if let Some(by) = by_text {
            assert!(
                is_near(now[1], wanted(1, by)),
                "{steps:?}: {first:?} {now:?}"
            );
        }
        for _ in 0..count {
            run(&mut s, "edit.undo", json!({}));
        }
    }

    // From the file it goes along as before.
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("wolke.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let mut s = Session::new(Arc::new(KernelGeometry));
    run(&mut s, "file.open", json!({"path": path}));
    run(&mut s, "wall.opening", moved);
    let now = cloud_and_text(&mut s);
    assert!(
        is_near(now[0], [first[0][0] + 250.0, first[0][1]]),
        "{first:?} {now:?}"
    );
}

#[test]
fn a_window_label_rests_only_while_its_host_is_outside_the_view() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    for (z, storey) in [(0, "G"), (2800, "U")] {
        let how = json!({"layers": "studs 160", "height": 2500, "storey": storey});
        common::house::around(&mut s, [0, 0], [5200, 4100], z, &how);
    }
    run(
        &mut s,
        "wall.opening",
        json!({"wall": 1, "position": 1200, "width": 1100}),
    );
    run(&mut s, "drawing.ground_plan", json!({"storey": "G"}));
    let label = json!({"drawing": 1, "on": "view", "view": "ground", "at": [1750,250,0], "text": "Window A"});
    run(&mut s, "drawing.text", label);
    let at = |s: &mut Session| place(&page(s), "own/1").map(|(at, _)| at);
    let first = at(&mut s).unwrap();
    // Walls 3 and 7 are in the same place in plan, opposite wall 1, on different floors.
    for (wall, visible) in [(3, true), (7, false), (3, true)] {
        run(
            &mut s,
            "wall.opening",
            json!({"opening": 1, "wall": wall, "position": 2300}),
        );
        if visible {
            // Its centre (250 + half the 100 mm letter height) moves from 300 to 3800: 3500 / 50.
            let now = at(&mut s).unwrap();
            assert!((now[1] - first[1] - 70.0).abs() < 1e-6);
        } else {
            assert!(at(&mut s).is_none());
            assert!(
                page(&mut s)
                    .notices
                    .iter()
                    .any(|note| note.en.contains("Wall 7") && note.en.contains("Window A"))
            );
            for (id, params) in [
                ("wall.opening", json!({"opening": 1, "remove": true})),
                ("wall.delete", json!({"wall": 7})),
            ] {
                run(&mut s, id, params);
                assert!(at(&mut s).is_none());
                assert!(
                    page(&mut s)
                        .notices
                        .iter()
                        .any(|note| note.en.contains("Window A"))
                );
                run(&mut s, "edit.undo", json!({}));
            }
        }
    }
}

/// The lowest and the highest place that the lines of a dimension reach.
fn drawn_in(page: &DrawnSheet, key: &str) -> [[f64; 2]; 2] {
    let lines = page.lines.iter().filter(|line| {
        let thing = line
            .thing
            .map(|at| &page.things[usize::try_from(at).unwrap()]);
        thing.is_some_and(|own| own.key == key || own.key.starts_with(&format!("{key}/")))
    });
    let points: Vec<[f64; 2]> = lines.flat_map(|line| line.points.clone()).collect();
    assert!(!points.is_empty(), "{key}");
    let most = |pick: fn(f64, f64) -> f64| {
        [0, 1].map(|at| points.iter().map(|own| own[at]).reduce(pick).unwrap())
    };
    [most(f64::min), most(f64::max)]
}

/// Through the house over the partition: 200 / 5000 / 125 / 2875 / 200.
#[test]
fn a_chain_goes_on_without_the_wall_that_is_gone() {
    let mut s = rooms(false);
    let view = page(&mut s).views[0].key.clone();
    let points = [-200, 0, 5000, 5125, 8000, 8200].map(|x| [x, 1000, 1000]);
    let new =
        json!({"view": view, "points": points, "through": [2000, 700, CUT], "along": "level"});
    run(&mut s, "drawing.dimension", new);
    measure(
        &mut s,
        [[5000.0, 1500.0], [5125.0, 1500.0]],
        [5000.0, 1800.0],
        "level",
    );
    let numbers = |s: &mut Session| own_numbers(&page(s));
    let whole = vec!["200", "5000", "125", "2875", "200", "125"];
    assert_eq!(numbers(&mut s), whole);
    let removed = run(&mut s, "wall.delete", json!({"wall": 6}));
    // The named wall anchors keep their rule, but the bridged gap is reported on the edit itself.
    assert!(
        removed.notes.iter().any(|n| n
            .en
            .contains("200 / 5000 / 125 / 2875 / 200 → 200 / 8000 / 200")),
        "{:?}",
        removed.notes
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let mut again = Session::new(Arc::new(KernelGeometry));
    run(&mut again, "file.open", json!({"path": path}));
    for s in [&mut s, &mut again] {
        assert_eq!(numbers(s), ["200", "8000", "200"]);
        let notices = page(s).notices.clone();
        // The first goes on without its points on wall 6, the other one has none left.
        for says in ["Die Wand 6", "Maß 200 / 8000 / 200", "Maß 125"] {
            assert!(
                notices.iter().any(|note| note.de.contains(says)),
                "{says}: {notices:?}"
            );
        }
    }
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(numbers(&mut s), whole);
}

/// The numbers of the dimensions by hand, one after the other as they are drawn.
fn own_numbers(page: &DrawnSheet) -> Vec<String> {
    let texts = page.texts.iter().filter(|text| {
        let thing = &page.things[usize::try_from(text.thing.unwrap()).unwrap()];
        thing.key.starts_with("own/")
    });
    texts.map(|own| own.text.text.clone()).collect()
}

#[test]
fn a_ground_plan_has_details_pieces_and_sections() {
    let mut s = two_storeys();
    run(
        &mut s,
        "wall.opening",
        json!({"wall": 1, "position": 1000, "width": 800}),
    );
    run(
        &mut s,
        "drawing.ground_plan",
        json!({"storey": "EG", "paper": "a1"}),
    );
    let views = |s: &mut Session| {
        let page = page(s);
        let all = page.views.iter();
        let size = |low: f64, high: f64, scale: f64| ((high - low) * scale).round();
        all.map(|own| {
            let sizes = [0, 1].map(|axis| size(own.low[axis], own.high[axis], own.scale));
            (own.key.clone(), own.scale, sizes)
        })
        .collect::<Vec<_>>()
    };
    let detail = json!({"view": "detail", "of": "ground", "from": [2700, -300, CUT], "to": [3400, 400, CUT],
        "scale": 10});
    run(&mut s, "drawing.view_add", detail);
    let cut =
        json!({"view": "section", "of": "ground", "at": [1400, 2000, CUT], "toward": [1, 0, 0]});
    run(&mut s, "drawing.view_add", cut);
    // The section across the house shows the storey, 4400 wide and 2500 high.
    let wanted = [
        ("ground", 50.0, [6400.0, 4400.0]),
        ("s2/ground", 10.0, [700.0, 700.0]),
        ("s3/cut", 50.0, [4400.0, 2500.0]),
    ];
    let wanted = wanted.map(|(key, scale, sizes)| (key.to_owned(), scale, sizes));
    assert_eq!(views(&mut s), wanted);

    // In the detail the thickness of the wall across is measured, and then the wall gets thicker.
    let across = json!({"view": "s2/ground", "points": [[3000, 300, CUT], [3100, 300, CUT]],
        "through": [3050, 350, CUT], "along": "level"});
    run(&mut s, "drawing.dimension", across);
    assert_eq!(own(&mut s), ["100"]);
    let thicker = json!({"wall": 9, "layers": "platte 10; ständer 100; platte 10"});
    run(&mut s, "wall.edit", thicker);
    assert_eq!(own(&mut s), ["120"]);

    // A piece of the plan has the dimensions of what it shows.
    let piece = json!({"view": "ground", "from": [-400, -400, CUT], "to": [2900, 4400, CUT]});
    run(&mut s, "drawing.view_edit", piece);
    let openings = along(&page(&mut s), "ground/length/below-openings");
    assert_eq!(openings, ["1200", "800"]);
}

/// A wall and an opening go by their numbers, and a file can write any numbers there.
#[test]
fn a_file_brings_no_places_that_make_no_sense() {
    let mut s = one_wall();
    measure(&mut s, [[0.0, 0.0], [1500.0, 0.0]], [700.0, 600.0], "level");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("plan.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let good = newest().load::<Value>(&path).unwrap().package.document;
    let mut open = |name: &str, change: &dyn Fn(&mut Value)| {
        let mut own = good.clone();
        change(&mut own["drawings"]["plans"][0]);
        let path = dir.path().join(name);
        newest().save(&path, &Package::new(own)).unwrap();
        let opened = json!({"path": path, "discard": true});
        let opened = run(&mut s, "file.open", opened);
        let is_told = opened.notes.iter().any(|note| note.de.contains("Plänen"));
        (is_told, page(&mut s))
    };
    let wall = |along: Value, across: Value| json!({"id": 1, "along": along, "across": across});
    let (start, inner) = (json!({"at": "start", "by": 0}), json!({"at": "inner"}));
    let layer =
        |place: u64| json!({"at": "layer", "place": place, "role": "framing", "is_outer": true});
    for (what, point, is_dropped, says) in [
        (
            "far away",
            wall(json!({"at": "end", "by": 1e300}), inner.clone()),
            true,
            None,
        ),
        ("layer 0", wall(start.clone(), layer(0)), true, None),
        (
            "very many layers",
            wall(start.clone(), layer(u64::MAX)),
            true,
            None,
        ),
        (
            "no such place",
            wall(json!({"at": 7}), inner.clone()),
            true,
            None,
        ),
        (
            "no such opening",
            wall(json!({"at": "near", "opening": u32::MAX}), inner),
            false,
            Some("Die Öffnung 4294967295 in der Wand 1"),
        ),
        (
            "no such layer",
            wall(start, layer(9)),
            false,
            Some("Die 9. Schicht der Wand 1"),
        ),
    ] {
        let (is_told, page) = open("bad.frato", &|plan| {
            plan["own"][0]["points"][1]["wall"] = point.clone();
        });
        assert_eq!(is_told, is_dropped, "{what}");
        assert!(texts(&page, "own/").is_empty(), "{what}");
        let is_said = |says: &str| page.notices.iter().any(|note| note.de.contains(says));
        assert!(says.is_none_or(is_said), "{what}: {:?}", page.notices);
    }
}

/// How many full lines of this pen run from one place of the model to another, whichever way.
fn lines_between(page: &DrawnSheet, width: f64, ends: [[f64; 2]; 2]) -> usize {
    let view = &page.views[0];
    let world = |at: [f64; 2]| {
        let [x, y] = [0, 1].map(|axis| (at[axis] - view.low[axis]) * view.scale);
        [0, 1].map(|axis| view.origin[axis] + view.right[axis] * x + view.up[axis] * y)
    };
    let is_at = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.5;
    let lines = page.lines.iter().filter(|line| {
        let (Some(from), Some(to)) = (line.points.first(), line.points.last()) else {
            return false;
        };
        let (from, to) = (world(*from), world(*to));
        line.pattern.is_empty()
            && line.width == width
            && (is_at(from, ends[0]) && is_at(to, ends[1])
                || is_at(from, ends[1]) && is_at(to, ends[0]))
    });
    lines.count()
}

/// The upper storey is 6000 by 4000 inside, 24.00 m². The hole takes 2500 × 1000 of it, 2.50 m².
#[test]
fn a_hole_in_the_floor_is_on_the_plan_of_the_storey_above_it() {
    const HOLE: &str = "ground/note/hole-1-1";
    let mut s = two_storeys();
    // Its upper side lies at 2800, under the feet of the upper walls.
    let outline = [[0, 0], [6000, 0], [6000, 4000], [0, 4000]].map(|[x, y]| [x, y, 2578]);
    run(&mut s, "floor.create", json!({"outline": outline}));
    run(&mut s, "drawing.ground_plan", json!({"storey": "OG"}));
    let stair =
        json!({"start": [1000, 2500, 0], "to": [4500, 2500, 0], "height": 2800, "width": 900});
    let moved = json!({"opening": 1, "at": [3550, 2500, 2800]});
    let hole = json!({"from": [2000, 2000, 2800], "to": [4500, 3000, 2800], "kind": "stairs"});
    let flue = json!({"at": [1000, 1000, 2800], "kind": "chimney"});
    let chimney =
        json!({"start": [1000, 1000, 0], "end": [1000, 1000, 7000], "width": 360, "height": 360});
    let post =
        json!({"start": [2200, 2200, 0], "end": [2200, 2200, 7000], "width": 120, "height": 120});
    let [first, further] = [2000.0, 2300.0].map(|x| ([x, 2000.0], [x + 2500.0, 3000.0]));
    let small = ([800.0, 800.0], [1200.0, 1200.0]);
    // What is done, which hole is looked at, its cross and its size, and the area of the room.
    for (what, id, params, (low, high), key, size, area) in [
        (
            "cut",
            "floor.opening",
            hole.clone(),
            first,
            HOLE,
            Some("2500 × 1000"),
            "21,50",
        ),
        (
            "moved",
            "floor.opening",
            moved,
            further,
            HOLE,
            Some("2500 × 1000"),
            "21,50",
        ),
        (
            "back",
            "edit.undo",
            json!({}),
            first,
            HOLE,
            Some("2500 × 1000"),
            "21,50",
        ),
        // The lines of the stair stay readable.
        (
            "with a stair",
            "stair.create",
            stair,
            first,
            HOLE,
            None,
            "21,50",
        ),
        (
            "without it",
            "edit.undo",
            json!({}),
            first,
            HOLE,
            Some("2500 × 1000"),
            "21,50",
        ),
        // One still looks through beside a post, but not where a chimney stands.
        (
            "with a post",
            "beam.create",
            post,
            first,
            HOLE,
            Some("2500 × 1000"),
            "21,50",
        ),
        // Until one is drawn, the room has 0.16 m² less by the opening.
        (
            "for a chimney",
            "floor.opening",
            flue,
            small,
            "ground/note/hole-1-2",
            Some("400 × 400"),
            "21,34",
        ),
        // The chimney itself is smaller than its opening: 360 × 360 are 0.13 m².
        (
            "with it",
            "beam.create",
            chimney,
            small,
            "ground/note/hole-1-2",
            None,
            "21,37",
        ),
    ] {
        run(&mut s, id, params);
        let page = page(&mut s);
        let corners = [low, [high[0], low[1]], high, [low[0], high[1]]];
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            assert_eq!(
                lines_between(&page, 0.25, [*from, *to]),
                1,
                "{what}: {from:?} {to:?}"
            );
        }
        for (from, to) in [(0, 2), (1, 3)] {
            let arms = lines_between(&page, 0.13, [corners[from], corners[to]]);
            assert_eq!(arms, usize::from(size.is_some()), "{what}");
        }
        let text = texts(&page, key).remove(key);
        assert_eq!(text.as_deref(), size, "{what}");
        let rooms = texts(&page, "ground/note/room-");
        assert!(
            rooms.values().any(|own| own.contains(area)),
            "{what}: {rooms:?}"
        );
    }

    // What was changed at a hole that is gone does not go over to the next one.
    run(&mut s, "drawing.hide", json!({"things": [HOLE]}));
    run(
        &mut s,
        "floor.opening",
        json!({"opening": 1, "remove": true}),
    );
    run(&mut s, "floor.opening", hole);
    let shown = texts(&page(&mut s), "ground/note/hole-");
    assert_eq!(shown.into_values().collect::<Vec<_>>(), ["2500 × 1000"]);
}

/// Five holes in a row in a house of 12000 by 6000, at 1:50. A text is 2.2 high and stands 1.2 off the side it goes by, so
/// its middle is 2.3 from that, 115 in the building. Beside the arms of the cross it has room in the two long holes only.
#[test]
fn the_size_of_a_hole_stands_in_it_or_right_beside_it() {
    let holes = [
        // Its middle and size, and where the text stands: under the upper side,
        ([2000.0, 3000.0], [2500.0, 1000.0], [2000.0, 3385.0]),
        // to the right of the left side, upright,
        ([4500.0, 3000.0], [1000.0, 2500.0], [4115.0, 3000.0]),
        // over the upper side, to the left of the left side, and over the upper side.
        ([6500.0, 3000.0], [900.0, 800.0], [6500.0, 3515.0]),
        ([8500.0, 3000.0], [800.0, 900.0], [7985.0, 3000.0]),
        ([10_500.0, 3000.0], [1000.0, 1000.0], [10_500.0, 3615.0]),
    ];
    for degrees in [0.0_f64, 23.0] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let corners = [[0, 0], [12_000, 0], [12_000, 6000], [0, 6000]];
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let line = json!({"start": [from[0], from[1], 2800], "end": [to[0], to[1], 2800],
                "layers": WALL, "storey": "OG"});
            run(&mut s, "wall.create", line);
        }
        let outline = corners.map(|[x, y]| [x, y, 2578]);
        run(&mut s, "floor.create", json!({"outline": outline}));
        for ([x, y], [across, up], _) in holes {
            let from = [x - across / 2.0, y - up / 2.0, 2800.0];
            let to = [x + across / 2.0, y + up / 2.0, 2800.0];
            run(&mut s, "floor.opening", json!({"from": from, "to": to}));
        }
        let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
        let angle = degrees.to_radians();
        let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": angle});
        run(&mut s, "modify.rotate", turn);
        run(&mut s, "drawing.ground_plan", json!({}));
        let page = page(&mut s);
        let view = &page.views[0];
        assert_eq!(view.scale, 50.0);
        for (number, (_, [across, up], wanted)) in holes.into_iter().enumerate() {
            let key = format!("ground/note/hole-1-{}", number + 1);
            assert_eq!(texts(&page, &key)[&key], format!("{across} × {up}"));
            let thing = page.things.iter().find(|own| own.key == key).unwrap();
            let paper = [0, 1].map(|axis| f64::midpoint(thing.low[axis], thing.high[axis]));
            let [x, y] = [0, 1].map(|axis| (paper[axis] - view.low[axis]) * view.scale);
            let at =
                [0, 1].map(|axis| view.origin[axis] + view.right[axis] * x + view.up[axis] * y);
            // Back into the house as it stood.
            let (sin, cos) = angle.sin_cos();
            let at = [at[0] * cos + at[1] * sin, at[1] * cos - at[0] * sin];
            let away = (at[0] - wanted[0]).hypot(at[1] - wanted[1]);
            assert!(
                away < 25.0,
                "{degrees}, {across} × {up}: {at:?}, not {wanted:?}"
            );
        }
    }
}
