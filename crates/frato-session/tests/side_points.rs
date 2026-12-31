//! What somebody measures on an elevation or in a section hangs on the sills and heads of openings, the feet and tops
//! of walls and the faces of floors and roofs, on the real kernel.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::house::{around, roof};
use common::*;
use frato_command::{CommandHost, DrawnSheet, Outcome};
use frato_io_native::{Format, Package};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// The plans of [`permit`].
const FRONT: u64 = 1;
const SECTION: u64 = 5;

fn page(s: &mut Session, plan: u64) -> Arc<DrawnSheet> {
    loop {
        let state = s.drawing_sheet(plan).unwrap();
        if !state.is_working {
            assert!(state.refused.is_none(), "{:?}", state.refused);
            return state.sheet.unwrap();
        }
        s.wait_idle();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// The numbers of what is on a plan by hand, one after the other as they are drawn.
fn own(s: &mut Session, plan: u64) -> Vec<String> {
    let page = page(s, plan);
    let texts = page.texts.iter().filter(|text| {
        let thing = &page.things[usize::try_from(text.thing.unwrap()).unwrap()];
        thing.key.starts_with("own/")
    });
    texts.map(|own| own.text.text.clone()).collect()
}

/// Walls 2488 high under a floor of 240 + 22, so that the finished floor over it is at 2750; the other one is at 0.
/// Walls of 1000 stand on it, and the roof has the upper edge of its rafters at 4000 over the outer face, 190 outside of
/// 8000 x 5000. The window in wall 1, which is the front one, goes from 3000 to 5000 and from 900 to 2100.
fn house() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let ground = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    around(
        &mut s,
        [0, 0],
        [8000, 5000],
        0,
        &json!({"storey": "EG", "height": 2488}),
    );
    let window = json!({"wall": 1, "position": 3000, "width": 2000, "sill": 900, "height": 1200});
    run(&mut s, "wall.opening", window);
    run(&mut s, "floor.create", json!({}));
    run(
        &mut s,
        "floor.create",
        json!({"outline": ground, "height": -262}),
    );
    around(
        &mut s,
        [0, 0],
        [8000, 5000],
        2750,
        &json!({"storey": "OG", "height": 1000}),
    );
    roof(&mut s, [-190, -190], [8190, 5190], 4000);
    s
}

/// The elevations, the sections and the ground plans as a set, each on a sheet of its own.
fn permit(s: &mut Session) {
    let ask = json!({"sheets": "single", "units": "mm", "language": "de"});
    let made = run(s, "drawing.permit", ask);
    assert_eq!(made.value["drawings"][4], SECTION, "{:?}", made.value);
}

/// A dimension upwards at a place in a view, through the heights.
fn heights(s: &mut Session, plan: u64, [x, y]: [f64; 2], heights: &[f64]) -> Outcome {
    let points: Vec<[f64; 3]> = heights.iter().map(|z| [x, y, *z]).collect();
    let view = page(s, plan).views[0].key.clone();
    let through = [x - 600.0, y - 600.0, heights[0]];
    let new = json!({"drawing": plan, "view": view, "points": points, "through": through, "along": "upright"});
    run(s, "drawing.dimension", new)
}

/// What the points of the plans by hand hang on, as the file has it.
fn kept(s: &mut Session) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    run(s, "file.save", json!({"path": path}));
    let document = newest().load::<Value>(&path).unwrap().package.document;
    let plans = document["drawings"]["plans"].as_array().unwrap().iter();
    let things = plans.flat_map(|plan| plan["own"].as_array().cloned().unwrap_or_default());
    things
        .flat_map(|own| own["points"].as_array().cloned().unwrap())
        .collect()
}

#[test]
fn heights_go_with_the_window_and_the_floors_and_not_with_timbers() {
    let mut s = house();
    permit(&mut s);
    // At the jamb of the window from its wall's foot over the sill to its head, and beside it at the corner of the house.
    let said = heights(&mut s, FRONT, [3000.0, -190.0], &[0.0, 900.0, 2100.0]);
    let wanted = "Die Punkte hängen an: 1 Fuß der Wand 1; 2 Brüstung der Öffnung 1 in der Wand 1; 3 Sturz der Öffnung 1 in der Wand 1.";
    let is_said = said.notes.iter().any(|note| note.de == wanted);
    assert!(is_said, "{:?}", said.notes);
    heights(&mut s, SECTION, [1500.0, 1200.0], &[0.0, 2750.0]);
    // The joists between are 2488 to 2728, whatever lies on them.
    heights(&mut s, SECTION, [4500.0, 1200.0], &[0.0, 2488.0, 2728.0]);
    assert_eq!(own(&mut s, FRONT), ["900", "1200"]);
    assert_eq!(own(&mut s, SECTION), ["2750", "2488", "240"]);
    let up: Vec<Value> = kept(&mut s)
        .iter()
        .map(|own| own["side"]["up"]["at"].clone())
        .collect();
    assert_eq!(up[..5], ["foot", "sill", "head", "floor", "floor"]);

    // The house stands on the zero of the project, so a height counts from there as well as from ±0.00.
    let view = page(&mut s, FRONT).views[0].key.clone();
    // Beside the middle of the window only its height hangs on that, not its place along the wall.
    let level = json!({"drawing": FRONT, "view": view, "at": [4300, -190, 900],
        "through": [5500, -190, 1200]});
    let said = run(&mut s, "drawing.level", level).notes;
    let wanted = "Der Punkt hängt an: Brüstung der Öffnung 1 in der Wand 1.";
    assert!(said.iter().any(|note| note.de == wanted), "{said:?}");
    let first = ["+0,90", "900", "1200"];
    assert_eq!(own(&mut s, FRONT), first);

    let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
    let turn =
        json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": 23.0_f64.to_radians()});
    let raise = json!({"elements": all, "by": [0, 0, 300]});
    let cases: [(&str, Value, &[&str], &[&str]); 8] = [
        // The head stays where it is: 2100 - 1000.
        (
            "wall.opening",
            json!({"opening": 1, "sill": 1000, "height": 1100}),
            &["+1,00", "1000", "1100"],
            &["2750", "2488", "240"],
        ),
        (
            "wall.opening",
            json!({"opening": 1, "position": 5000}),
            &first,
            &["2750", "2488", "240"],
        ),
        (
            "wall.edit",
            json!({"wall": 1, "start": [0, -500, 0], "end": [8000, -500, 0]}),
            &first,
            &["2750", "2488", "240"],
        ),
        ("modify.rotate", turn, &first, &["2750", "2488", "240"]),
        // ±0.00 goes along, so the sill is not at +1.20.
        ("modify.move", raise, &first, &["2750", "2488", "240"]),
        // A sheet of 22 + 20 on the joists.
        (
            "floor.frame",
            json!({"floor": 1, "above": "platte 42"}),
            &first,
            &["2770", "2488", "240"],
        ),
        // 60 more, and the joists are the third layer from above then, still the only ones.
        (
            "floor.frame",
            json!({"floor": 1, "above": "platte 22; platte 60 Estrich"}),
            &first,
            &["2810", "2488", "240"],
        ),
        // Of three places only the foot of the wall is left.
        (
            "wall.opening",
            json!({"opening": 1, "remove": true}),
            &[],
            &["2750", "2488", "240"],
        ),
    ];
    for (id, change, front, section) in cases {
        let out = run(&mut s, id, change);
        if front.is_empty() {
            assert!(
                out.notes.iter().any(|note| note.en.contains("(resting)")),
                "{out:?}"
            );
        }
        assert_eq!(own(&mut s, FRONT), front, "{id}");
        assert_eq!(own(&mut s, SECTION), section, "{id}");
        if front.is_empty() {
            let notices = page(&mut s, FRONT).notices.clone();
            for says in ["Die Öffnung 1 in der Wand 1", "900 / 1200"] {
                assert!(
                    notices.iter().any(|note| note.de.contains(says)),
                    "{says}: {notices:?}"
                );
            }
        }
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(own(&mut s, FRONT), first, "back from {id}");
    }

    // Mirrored walls are single parts from then on: the plan says what is gone, and it measures to nothing else.
    let mirror =
        json!({"elements": all, "point": [4000, 0, 0], "normal": [1, 0, 0], "copy": false});
    run(&mut s, "modify.mirror", mirror);
    assert_eq!(own(&mut s, FRONT), Vec::<String>::new());
    let notices = page(&mut s, FRONT).notices.clone();
    let is_told = notices.iter().any(|note| note.de.contains("Wand 1"));
    assert!(is_told, "{notices:?}");
    run(&mut s, "edit.undo", json!({}));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    assert_eq!(own(&mut s, FRONT), first);
    assert_eq!(own(&mut s, SECTION), ["2750", "2488", "240"]);
}

/// A floor must still reach the station. The section cuts the house near y = 2000.
#[test]
fn a_height_never_moves_to_another_bay_or_another_floor() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(
        &mut s,
        [0, 0],
        [6000, 4000],
        0,
        &json!({"height": 2700, "layers": "platte 160 Ziegel"}),
    );
    let outline = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    let floor = json!({"outline": outline, "height": 2700});
    run(&mut s, "floor.create", floor.clone());
    let parts = s
        .constructions()
        .into_iter()
        .find(|c| c.kind == "floor")
        .unwrap()
        .elements;
    permit(&mut s);
    // At x = 1500 the underside is at 2700 and the top at 2700 + 240 + 22.
    heights(
        &mut s,
        SECTION,
        [1500.0, 1500.0],
        &[0.0, 2700.0, 2940.0, 2962.0],
    );
    heights(&mut s, FRONT, [1500.0, 0.0], &[0.0, 2962.0]);
    let check = |s: &mut Session, section: &[&str], front: &[&str]| {
        for (plan, expected) in [(SECTION, section), (FRONT, front)] {
            assert_eq!(own(s, plan), expected, "plan {plan}");
            let notes = &page(s, plan).notices;
            assert_eq!(
                notes.iter().any(|note| note.en.contains("Floor 1")),
                expected.is_empty(),
                "{notes:?}"
            );
        }
    };
    let section = &["2700", "240", "22"][..];
    let front = &["2962"][..];
    check(&mut s, section, front);
    let shift = |x, y| json!({"elements": parts, "by": [x,y,500]});
    let stairs = |x| json!({"from": [x,1000,0], "to": [x + 1000,3000,0]});
    let raised = &["3200", "240", "22"][..];
    let above = &["3462"][..];
    for (command, args, cut, face) in [
        ("modify.move", shift(0, 0), raised, above),
        ("modify.move", shift(1500, 0), raised, above),
        ("modify.move", shift(2499, 0), raised, above),
        ("modify.move", shift(2501, 0), &[], &[]),
        ("modify.move", shift(0, 5000), &[], above),
        ("floor.opening", stairs(1500), section, front),
        ("floor.opening", stairs(1000), &[], front),
    ] {
        run(&mut s, command, args);
        check(&mut s, cut, face);
        run(&mut s, "edit.undo", json!({}));
        check(&mut s, section, front);
    }
    // The old floor is only 999 away. A second floor under the witness makes that ambiguous.
    run(&mut s, "modify.move", shift(2499, 0));
    let other = [[0, 0, 0], [2400, 0, 0], [2400, 4000, 0], [0, 4000, 0]];
    run(
        &mut s,
        "floor.create",
        json!({"outline":other,"height":2700}),
    );
    check(&mut s, &[], &[]);
    run(&mut s, "edit.undo", json!({}));
    check(&mut s, raised, above);
    run(&mut s, "edit.undo", json!({}));
    check(&mut s, section, front);
    run(&mut s, "modify.move", shift(6500, 0));
    run(&mut s, "floor.create", floor);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bays.frato");
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    check(&mut s, &[], &[]);
}

/// The floor lies within a metre of the corner. The witness stays at the corner.
#[test]
fn an_automatic_height_can_start_at_the_house_corner_beside_its_floor() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(&mut s, [0, 0], [6000, 4000], 0, &json!({"height":2700}));
    let outline = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
    run(
        &mut s,
        "floor.create",
        json!({"outline": outline, "height": 2700}),
    );
    permit(&mut s);
    let ask = json!({"drawing":SECTION, "what":"heights"});
    run(&mut s, "drawing.measure", ask.clone());
    // The left corner is at -190, the floor starts at 0. Its top is 2700 + 240 + 22.
    assert_eq!(own(&mut s, SECTION), ["2962"]);
    assert_eq!(
        run(&mut s, "drawing.measure", ask).value["things"],
        json!([])
    );
    // The witness starts at -190, not at 0: the metre ends at 810, not 1000.
    let parts = s
        .constructions()
        .into_iter()
        .find(|c| c.kind == "floor")
        .unwrap()
        .elements;
    for (x, expected) in [(1, &["2962"][..]), (810, &["2962"][..]), (811, &[][..])] {
        run(
            &mut s,
            "modify.move",
            json!({"elements":parts,"by":[x,0,0]}),
        );
        assert_eq!(own(&mut s, SECTION), expected, "{x}");
        run(&mut s, "edit.undo", json!({}));
    }
    run(
        &mut s,
        "floor.frame",
        json!({"floor": 1, "above":"platte 42"}),
    );
    assert_eq!(own(&mut s, SECTION), ["2982"]);
}

/// At 45 degrees the eaves are at 2750 + 120 + (200 - 40) × √2 - 500 = 2596.3.
/// From there to the ridge: half the depth + 175 bearing + 500 overhang. A second
/// storey adds 1000 to the eaves. Inside the walls the joists end at 2488 instead of starting there.
fn with_eaves(hip: bool) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(&mut s, [0, 0], [8000, 5000], 0, &json!({"height":2488}));
    let window = json!({"wall":1,"position":3000,"width":2000,"sill":900,"height":1200});
    run(&mut s, "wall.opening", window);
    run(&mut s, "floor.create", json!({}));
    let mut roof = json!({"pitch":45.0_f64.to_radians(),"overhang":500});
    if hip {
        roof["shape"] = json!("hip");
    } else {
        around(&mut s, [0, 0], [8000, 5000], 2750, &json!({"height":1000}));
    }
    run(&mut s, "roof.create", roof);
    let permit =
        json!({"sheets":"single","views":["elevations","sections"],"units":"mm","language":"en"});
    run(&mut s, "drawing.permit", permit);
    s
}

fn chain(s: &mut Session, plan: u64) -> Outcome {
    run(
        s,
        "drawing.measure",
        json!({"drawing":plan,"what":"heights"}),
    )
}

/// Earlier writers used the left house corner for every witness and side 1 for both roof edges.
#[test]
fn opening_a_version_seven_hip_house_loses_no_height_at_the_corner() {
    let mut s = with_eaves(true);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hip.frato");
    run(&mut s, "file.save", json!({"path":path}));
    let old = Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok]);
    let mut doc = newest().load::<Value>(&path).unwrap().package.document;
    // Neither the floors nor the roof had a separate opening joint in version 7.
    for own in doc["constructions"].as_array_mut().unwrap() {
        let recipe = &mut own["recipe"];
        if recipe["kind"] == "roof" {
            recipe["rules"]
                .as_object_mut()
                .unwrap()
                .remove("trimmer_joint");
        } else if recipe["kind"] == "floor" {
            recipe.as_object_mut().unwrap().remove("trimmer_joint");
        }
    }
    let corners = [
        (1, "first", 1),
        (2, "last", 1),
        (3, "last", 2),
        (1, "last", 1),
        (4, "last", 3),
        (1, "last", 1),
    ];
    for (i, (wall, end, foot)) in corners.into_iter().enumerate() {
        let along = json!({"wall":{"across":{"at":"outer"},"along":{"at":end},"id":wall}});
        let mut marks = vec![json!({"at":"foot","wall":foot})];
        if matches!(i, 0 | 5) {
            for at in ["sill", "head"] {
                marks.push(json!({"at":at,"wall":1,"opening":1}));
            }
        }
        for edge in ["eaves", "ridge"] {
            marks.push(json!({"at":"roof","roof":1,"side":1,"edge":edge,"is_upper":true}));
        }
        let points: Vec<_> = (1..)
            .zip(marks)
            .map(|(number, up)| json!({"number":number,"side":{"along":along,"up":up}}))
            .collect();
        let view = if i < 4 { "side" } else { "section" };
        doc["drawings"]["plans"][i]["own"] = json!([{"id":1,"kind":"dimension",
            "points":points,"view":view,"way":"upright","off":-9}]);
    }
    old.save(&path, &Package::new(doc)).unwrap();
    run(&mut s, "file.open", json!({"path":path,"discard":true}));
    for plan in 1..=6 {
        let expected = if matches!(plan, 1 | 6) {
            &["900", "1200", "496.3", "3175"][..]
        } else {
            &["2596.3", "3175"]
        };
        assert_eq!(own(&mut s, plan), expected, "plan {plan}");
    }
}

fn move_front(y: i32) -> Value {
    json!({"wall":1,"start":[0,y,0],"end":[8000,y,0],"take_along":true})
}

#[test]
fn kept_heights_survive_changes_to_the_ends_of_their_supports() {
    for hip in [true, false] {
        let mut s = with_eaves(hip);
        chain(&mut s, FRONT);
        chain(&mut s, SECTION);
        let changes = if hip {
            [
                ("wall.edit", move_front(-20), "496.3", "2596.3", "3185"),
                ("wall.edit", move_front(-500), "496.3", "2596.3", "3425"),
                (
                    "roof.edit",
                    json!({"roof":1,"side":4,"kind":"gable"}),
                    "496.3",
                    "2596.3",
                    "3175",
                ),
            ]
        } else {
            [
                (
                    "floor.edit",
                    json!({"floor":1,"rest":100}),
                    "650",
                    "2750",
                    "3175",
                ),
                (
                    "floor.edit",
                    json!({"floor":1,"edge":"inside"}),
                    "410",
                    "2510",
                    "3175",
                ),
                (
                    "roof.edit",
                    json!({"roof":1,"verge":0}),
                    "650",
                    "2750",
                    "3175",
                ),
            ]
        };
        for (command, args, above_head, first, ridge) in changes {
            run(&mut s, command, args.clone());
            let mut front = vec!["900", "1200", above_head];
            let mut section = vec![first];
            if !hip {
                front.push("846.3");
                section.push("846.3");
            }
            front.push(ridge);
            section.push(ridge);
            assert_eq!(own(&mut s, FRONT), front, "{args}");
            assert_eq!(own(&mut s, SECTION), section, "{args}");
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

/// All eaves of a hip are at one height. More overhang takes them under the wall top at 2488:
/// 2396.3, and the ridge 3375 above. Side 4 at 60 degrees is seen from the left alone:
/// 2750 + 120 + 160 / cos 60 - 500 tan 60 = 2324, the ridge stays at 5771.3.
#[test]
fn a_height_of_the_eaves_belongs_to_the_side_in_view() {
    let mut s = with_eaves(true);
    for plan in [2, 3, 6] {
        chain(&mut s, plan);
    }
    let wide = json!({"roof":1,"overhang":700});
    let steep = json!({"roof":1,"side":4,"pitch":60.0_f64.to_radians()});
    for (args, plan, expected) in [
        (&wide, 2, &["2396.3", "3375"][..]),
        (&wide, 3, &["2396.3", "3375"]),
        (&wide, 6, &["900", "1200", "296.3", "3375"]),
        (&steep, 2, &["2596.3", "3175"]),
        (&steep, 3, &["2324", "3447.3"]),
    ] {
        run(&mut s, "roof.edit", args.clone());
        assert_eq!(own(&mut s, plan), expected, "{args} plan {plan}");
        run(&mut s, "edit.undo", json!({}));
    }
}

#[test]
fn the_clicked_end_of_a_ridge_keeps_both_its_height_and_its_level() {
    let mut s = with_eaves(true);
    heights(&mut s, FRONT, [2500.0, -190.0], &[0.0, 5771.3]);
    let level =
        json!({"drawing":1,"view":"side","at":[2500,-190,5771.3],"through":[2300,-190,6071.3]});
    run(&mut s, "drawing.level", level);
    run(&mut s, "wall.edit", move_front(-20));
    let shown = own(&mut s, FRONT);
    assert!(shown.iter().any(|text| text == "5781.3"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "+5.78¹"), "{shown:?}");
}

#[test]
fn the_window_height_belongs_to_its_wall_and_not_to_the_corner_of_the_chain() {
    let mut s = with_eaves(false);
    let window = json!({"wall":4,"position":1500,"width":1000,"sill":800,"height":1300});
    run(&mut s, "wall.opening", window);
    chain(&mut s, 3);
    run(&mut s, "wall.edit", json!({"wall":2,"end":[8000,5500,0]}));
    assert_eq!(own(&mut s, 3), ["800", "1300", "650", "846.3", "3175"]);

    let mut s = with_eaves(false);
    chain(&mut s, FRONT);
    let wall = json!({"start":[-3000,-3000,0],"end":[0,-3000,0],"height":2300,"layers":common::house::OUTER});
    run(&mut s, "wall.create", wall);
    assert_eq!(own(&mut s, FRONT), ["900", "1200", "650", "846.3", "3175"]);
    // Only the new garage top, 200 above the head. No second sill and head.
    chain(&mut s, FRONT);
    assert_eq!(
        own(&mut s, FRONT),
        ["900", "1200", "200", "450", "846.3", "3175"]
    );
    assert_eq!(chain(&mut s, FRONT).value["things"], json!([]));
}

/// A point on a ridge takes its depth from the slope, not the other way round.
#[test]
fn a_section_past_the_ridge_still_measures_it_over_the_far_slope() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let outline = [
        [0, 0, 4000],
        [11300, 0, 4000],
        [11300, 7500, 4000],
        [0, 7500, 4000],
    ];
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"pitch":45.0_f64.to_radians(),
        "measure":"rafter","overhang":500,"shape":"hip"}),
    );
    let parts = s
        .constructions()
        .into_iter()
        .find(|c| c.kind == "roof")
        .unwrap()
        .elements;
    // The post keeps the view high enough even with the near half of the roof cut away.
    beam(
        &mut s,
        [9500.0, 6500.0, 0.0],
        [9500.0, 6500.0, 8000.0],
        100.0,
        100.0,
    );
    run(
        &mut s,
        "drawing.new",
        json!({"views":["front"],"paper":"a2",
        "section":{"at":[5000,5150,0],"toward":[0,-1,0]}}),
    );
    // At 45 degrees the ridge is 4000 + 7500/2 high. It runs from x=3750 to 7550 at y=3750.
    run(
        &mut s,
        "drawing.dimension",
        json!({"drawing":1,"view":"cut","along":"upright",
        "points":[[5000,5150,0],[5000,5150,7750]],"through":[4400,5150,0]}),
    );
    assert_eq!(own(&mut s, 1), ["7750"]);
    for (by, seen) in [
        ([1250, 0, 0], true),   // x=5000 exactly on its end
        ([2500, 0, 0], true),   // 1250 past its end, still over the same roof
        ([7000, 0, 0], false),  // neither the ridge nor the roof reaches back that far
        ([0, -8500, 0], false), // the slope has gone out of the section
    ] {
        run(&mut s, "modify.move", json!({"elements":parts,"by":by}));
        let expected = if seen { &["7750"][..] } else { &[] };
        assert_eq!(own(&mut s, 1), expected, "{by:?}");
        run(&mut s, "edit.undo", json!({}));
    }
}

/// The outside of a mitred corner extends past the high end. Its extrapolated height is not the mark.
#[test]
fn a_rising_wall_is_measured_at_its_end() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(
        &mut s,
        [0, 0],
        [6000, 4000],
        0,
        &json!({"height":2700,"layers":"platte 160 Ziegel"}),
    );
    let corners = [
        [16500, 0, 0],
        [21700, 60, 0],
        [21590, 4130, 0],
        [16415, 3980, 0],
    ];
    let edges = corners.iter().zip(corners.iter().cycle().skip(1));
    for ((a, b), height) in edges.zip([2480, 2415, 2480, 2480]) {
        run(
            &mut s,
            "wall.create",
            json!({"start":a,"end":b,"height":height,
            "layers":"platte 20 Kalkputz; ständer 140 C16 + Holzwolleplatte; platte 20 Kalkputz"}),
        );
    }
    for (wall, heights) in [(5, "2480; 2415"), (7, "2415; 2480")] {
        run(&mut s, "wall.edit", json!({"wall":wall,"heights":heights}));
    }
    run(
        &mut s,
        "drawing.permit",
        json!({"sheets":"single","paper":"a2","units":"mm"}),
    );
    run(
        &mut s,
        "drawing.measure",
        json!({"drawing":FRONT,"what":"heights"}),
    );
    // 2700 - 2480 = 220. Measuring 22 mm beyond the start gives 2480.3 and 219.7.
    assert_eq!(own(&mut s, FRONT), ["2480", "220"]);
}

/// Walls of 2500 with a window in one of them, from 3000 to 5000 and up to 2100, under a roof, on their sheets.
fn under(roof: Value, window_in: u32) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(&mut s, [0, 0], [8000, 5000], 0, &json!({"height": 2500}));
    let window =
        json!({"wall": window_in, "position": 3000, "width": 2000, "sill": 900, "height": 1200});
    run(&mut s, "wall.opening", window);
    run(&mut s, "roof.create", roof);
    s
}

/// A slope that the section cuts is as high as it is there, whatever of the walls stands at the same place to the right.
#[test]
fn what_climbs_is_measured_where_the_section_cuts_it() {
    let gable = json!({"pitch": 45.0_f64.to_radians(), "overhang": 500});
    let shed = json!({"shape": "shed", "pitch": 20.0_f64.to_radians(), "overhang": 500});
    // The section lies 100 before the middle between the walls, at 2400, and at 2900 when wall 3 is 1000 further out. The
    // roof stays: 500 x tan 20° = 182 more on the shed roof. The gable roof is cut 400 behind its ridge at 2500 and
    // not 100 before it, so 300 lower, and on its other side.
    let cases = [
        // The gable wall, which is seen from its end.
        (&gable, 8175, 5138.4, Some(4838.4)),
        (&gable, 2222, 5138.4, None),
        (&shed, 2222, 3514.7, Some(3696.7)),
        // At the jamb of the window in the high wall behind.
        (&shed, 3000, 3514.7, Some(3696.7)),
    ];
    for (roof, x, height, after) in cases {
        let mut s = under(roof.clone(), 3);
        permit(&mut s);
        heights(&mut s, SECTION, [f64::from(x), 2500.0], &[0.0, height]);
        let says = |s: &mut Session| {
            let said = own(s, SECTION);
            let said = said.first();
            said.map(|own| own.replace(',', ".").parse::<f64>().unwrap())
        };
        let first = says(&mut s).unwrap();
        assert!((first - height).abs() < 0.2, "{x}: {first}, not {height}");
        let out = json!({"wall": 3, "start": [8000, 6000, 0], "end": [0, 6000, 0]});
        run(&mut s, "wall.edit", out);
        let now = says(&mut s);
        match (now, after) {
            (Some(now), Some(after)) => assert!((now - after).abs() < 0.2, "{x}: {now}"),
            _ => assert_eq!(now, after, "{x}"),
        }
        if after.is_none() {
            let notices = page(&mut s, SECTION).notices.clone();
            let says = "Der Schnitt zeigt das Dach 1 am Maßpunkt nicht mehr.";
            assert!(
                notices.iter().any(|note| note.de.contains(says)),
                "{notices:?}"
            );
        }
    }
}

/// The window has its head at the same height, but nobody sees it behind the wall in front.
#[test]
fn a_point_hangs_on_what_stands_in_front() {
    let mut s = under(json!({"pitch": 45.0_f64.to_radians(), "overhang": 500}), 1);
    let garden = json!({"start": [1000, -3000, 0], "end": [6000, -3000, 0], "height": 2100,
        "layers": "platte 15; ständer 160; platte 15"});
    run(&mut s, "wall.create", garden);
    permit(&mut s);
    heights(&mut s, FRONT, [3700.0, -3190.0], &[0.0, 2100.0]);
    assert_eq!(own(&mut s, FRONT), ["2100"]);
    run(&mut s, "wall.edit", json!({"wall": 5, "height": 1800}));
    assert_eq!(own(&mut s, FRONT), ["1800"]);
}

/// Version 7 keeps a side point but can reuse the number of its opening. One point alone must bar that writer.
#[test]
fn a_side_point_anywhere_on_a_plan_needs_version_eight_on_saving() {
    let mut s = house();
    permit(&mut s);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let old = Format::new(&[Ok, Ok, Ok, Ok, Ok, Ok]);
    let mut base = newest().load::<Value>(&path).unwrap().package.document;
    // Neither the floors nor the roof had a separate opening joint in version 7.
    for own in base["constructions"].as_array_mut().unwrap() {
        let recipe = &mut own["recipe"];
        if recipe["kind"] == "roof" {
            recipe["rules"]
                .as_object_mut()
                .unwrap()
                .remove("trimmer_joint");
        } else if recipe["kind"] == "floor" {
            recipe.as_object_mut().unwrap().remove("trimmer_joint");
        }
    }
    let side = json!({"up":{"at":"sill","wall":1,"opening":1}, "along":{"free":[3000.0,-190.0]}});
    let point = json!({"side":side});
    let foot = json!({"at":[3000,0,0]});
    let cases = [
        (
            "dimension",
            json!({"points":[{"number":1,"at":[3000,0,0]},{"number":2,"side":side}], "off":10, "way":"upright"}),
            "/own/0/points/1",
        ),
        (
            "angle",
            json!({"points":[foot,point],"between":"level","radius":10}),
            "/own/0/points/1",
        ),
        ("level", json!({"at":point,"place":[10,0]}), "/own/0/at"),
        (
            "note",
            json!({"on":point,"at":[0,0],"by":[10,10],"text":"Sill","letters":{"height":3}}),
            "/own/0/on",
        ),
        ("add", json!([point]), "/changes/chain/add/0"),
        ("drop", json!([point]), "/changes/chain/drop/0"),
    ];
    for (kind, mut item, at) in cases {
        let mut document = base.clone();
        let plan = &mut document["drawings"]["plans"][0];
        if matches!(kind, "add" | "drop") {
            plan["changes"]["chain"][kind] = item;
        } else {
            item["kind"] = json!(kind);
            item["id"] = json!(1);
            item["view"] = json!("side");
            plan["own"] = json!([item]);
        }
        old.save(&path, &Package::new(document)).unwrap();
        run(&mut s, "file.open", json!({"path":path, "discard":true}));
        run(&mut s, "file.save", json!({"path":path}));
        let saved = newest().load::<Value>(&path).unwrap();
        let plan = &saved.package.document["drawings"]["plans"][0];
        assert_eq!(plan.pointer(at).unwrap()["side"], side, "{kind}");
        assert_eq!(saved.source_version, 8, "{kind}");
    }
}

/// What a newer version hangs a point on stays in the file as it is, and nothing is measured without it.
#[test]
fn what_only_a_newer_version_knows_comes_back_as_it_was() {
    let mut s = house();
    permit(&mut s);
    heights(&mut s, FRONT, [3000.0, -190.0], &[0.0, 900.0, 2100.0]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let good = newest().load::<Value>(&path).unwrap().package.document;
    let cut =
        json!({"cut": {"element": 3, "joint": 7, "role": 1, "face": "seat", "corner": "heel"}});
    let sill = &good["drawings"]["plans"][0]["own"][0]["points"][1];
    let but = |place: &str, value: Value| {
        let mut own = sill.clone();
        let (inside, key) = place.rsplit_once('/').unwrap();
        own.pointer_mut(inside).unwrap()[key] = value;
        own
    };
    let hip = json!({"at": "roof", "roof": 1, "side": 1, "is_upper": true, "edge": "hip"});
    let shingles = json!({"at": "top", "wall": 1, "layer": {"place": 1, "role": "shingles"}});
    let layer = json!({"at": "floor", "floor": 1, "is_upper": true,
        "layer": {"place": 2, "role": "framing", "finish": ""}});
    // It says no opening. The place in the world beside it would be measured by an older form.
    let mut both = but("/side/up", json!({"at": "sill", "wall": 1}));
    both["at"] = json!([100, 0, 900]);
    let all_new = [
        cut,
        but("/side/up", json!({"at": "lintel", "beam": 4})),
        but("/side/up", hip),
        but("/side/up", shingles),
        but("/side/up", layer),
        but("/side/up/relative_to_finish", json!(false)),
        but("/side/up/by", json!(0)),
        but("/side/along/wall/across/shift", json!(0)),
        but("/side/extra", Value::Null),
        but("/side/up/offset", json!(50)),
        but("/side/along/post", json!({"id": 3})),
        but(
            "/side/along/wall/along",
            json!({"at": "reveal", "opening": 1}),
        ),
        both,
    ];
    for mut new in all_new {
        new["number"] = json!(2);
        let mut changed = good.clone();
        changed["drawings"]["plans"][0]["own"][0]["points"][1] = new.clone();
        newest().save(&path, &Package::new(changed)).unwrap();
        run(&mut s, "file.open", json!({"path": path, "discard": true}));
        // The chain does not go on without it, which would say 2100.
        assert_eq!(own(&mut s, FRONT), Vec::<String>::new(), "{new}");
        let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
        run(
            &mut s,
            "modify.move",
            json!({"elements": all, "by": [0, 0, 300]}),
        );
        assert_eq!(kept(&mut s)[1], new);
    }

    // Writing out the defaults on the right variants changes neither 900 - 0 nor 2100 - 900.
    let mut same = good;
    let foot = &mut same["drawings"]["plans"][0]["own"][0]["points"][0]["side"];
    foot["up"]["by"] = json!(0);
    foot["at_cut"] = json!(false);
    newest().save(&path, &Package::new(same)).unwrap();
    run(&mut s, "file.open", json!({"path": path, "discard": true}));
    assert_eq!(own(&mut s, FRONT), ["900", "1200"]);
}

/// The sheet of a part goes on with an equal one when its own is deleted. A point that only a newer version knows does not
/// go along: it names the part that is gone, and nothing is measured to the other one in its place.
#[test]
fn an_equal_part_does_not_take_over_what_only_a_newer_version_knows() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let [first, _] = [0, 1000].map(|y| {
        let new = json!({"start": [0, y, 0], "end": [3000, y, 0], "width": 80, "height": 200});
        run(&mut s, "beam.create", new);
        s.elements().last().unwrap().id
    });
    run(&mut s, "list.number", json!({"purpose": "production"}));
    run(
        &mut s,
        "drawing.new",
        json!({"parts": [first], "language": "de"}),
    );
    for (from, up) in [(200, 320), (300, 400)] {
        let points = json!([[from, 0, 200], [2900, 0, 200]]);
        let new = json!({"view": "side-1", "points": points, "through": [200, 0, up]});
        run(&mut s, "drawing.dimension", new);
    }
    assert_eq!(own(&mut s, 1), ["2700", "2600"]);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let mut document = newest().load::<Value>(&path).unwrap().package.document;
    let point = &mut document["drawings"]["plans"][0]["own"][0]["points"][1];
    let new = json!({"cut": {"element": first, "joint": 7, "role": 1, "face": "seat"},
        "number": point["number"]});
    *point = new.clone();
    newest().save(&path, &Package::new(document)).unwrap();
    run(&mut s, "file.open", json!({"path": path}));
    run(&mut s, "edit.delete", json!({"elements": [first]}));
    // The other dimension went along to the equal part.
    assert_eq!(own(&mut s, 1), ["2600"]);
    let notices = page(&mut s, 1).notices.clone();
    let is_told = notices
        .iter()
        .any(|note| note.de.contains("nichts mehr zu messen"));
    assert!(is_told, "{notices:?}");
    assert_eq!(kept(&mut s)[1], new);
}
