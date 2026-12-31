//! The dimensions that an elevation or a section gets in one go, on the real kernel.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::house::around;
use common::*;
use frato_command::{CommandHost, DrawnSheet, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

const FRONT: u64 = 1;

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

/// The chains by hand on a plan, each with its numbers as they are drawn.
fn own(s: &mut Session, plan: u64) -> Vec<Vec<String>> {
    let page = page(s, plan);
    let mut chains: Vec<(String, Vec<String>)> = Vec::new();
    for text in &page.texts {
        let key = &page.things[usize::try_from(text.thing.unwrap()).unwrap()].key;
        let Some(id) = key.strip_prefix("own/") else {
            continue;
        };
        let id = id.split('/').next().unwrap().to_owned();
        let number = text.text.text.clone();
        match chains.iter_mut().find(|own| own.0 == id) {
            Some(own) => own.1.push(number),
            None => chains.push((id, vec![number])),
        }
    }
    chains.into_iter().map(|own| own.1).collect()
}

/// 8000 x 5000 inside and 8380 x 5380 outside, with a finished floor at 0 and one at 2750. The window goes from 1810 to
/// 2710, so it begins 2000 from the outer corner, and from 900 to 2100. The roof is at 4000 over the outer face.
fn house() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let ground = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    let lower = json!({"storey": "EG", "height": 2488});
    around(&mut s, [0, 0], [8000, 5000], 0, &lower);
    let window = json!({"wall": 1, "position": 1810, "width": 900, "sill": 900, "height": 1200});
    run(&mut s, "wall.opening", window);
    run(&mut s, "floor.create", json!({}));
    let floor = json!({"outline": ground, "height": -262});
    run(&mut s, "floor.create", floor);
    let upper = json!({"storey": "OG", "height": 1000});
    around(&mut s, [0, 0], [8000, 5000], 2750, &upper);
    let outline = [
        [-190, -190, 4000],
        [8190, -190, 4000],
        [8190, 5190, 4000],
        [-190, 5190, 4000],
    ];
    let roof = json!({"outline": outline, "pitch": 38.0_f64.to_radians(), "measure": "rafter",
        "overhang": 500});
    run(&mut s, "roof.create", roof);
    s
}

fn permit(s: &mut Session) {
    let ask = json!({"sheets": "single", "units": "mm", "language": "de"});
    run(s, "drawing.permit", ask);
}

fn measure(s: &mut Session, plan: u64) -> Outcome {
    run(s, "drawing.measure", json!({"drawing": plan}))
}

fn says(outcome: &Outcome, words: &str) -> bool {
    outcome.notes.iter().any(|note| note.de.contains(words))
}

/// The roof rises 38 degrees, so the eaves are at 4000 - 500 x tan 38° = 3609.4 and the ridge is at 4000 + 2690 x tan 38°
/// = 6101.7. That leaves 859.4 and 2492.3 over the finished floor at 2750.
const FRONT_NOW: [&[&str]; 3] = [
    &["900", "1200", "650", "859,4", "2492,3"],
    // From corner to corner: 8380 - 2000 - 900.
    &["2000", "900", "5480"],
    &["8380"],
];

/// At either wall the finished face starts at 2500 + 280/cos(pitch).
/// Equating its rise over x with the opposite rise over span - x gives
/// 5046.1 then 5220.6 over 6000, and 6341.3 then 6073.2 over 7000.
#[test]
fn the_measured_ridge_follows_the_finished_faces() {
    for (shape, width, span, pitch, first, next, views, height, mark) in [
        (
            "gable",
            8000,
            6000,
            45_f64,
            30_f64,
            33_f64,
            &[1, 3, 6][..],
            5220.6,
            "+5,22 First",
        ),
        (
            "hip",
            10000,
            7000,
            40.,
            50.,
            45.,
            &[2][..],
            6073.2,
            "+6,07 First",
        ),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        around(
            &mut s,
            [190, 190],
            [width - 190, span - 190],
            0,
            &json!({"storey":"EG","height":2200}),
        );
        let outline = [
            [0, 0, 2500],
            [width, 0, 2500],
            [width, span, 2500],
            [0, span, 2500],
        ];
        run(
            &mut s,
            "roof.create",
            json!({"shape":shape,"outline":outline,"measure":"rafter","pitch":pitch.to_radians(),"overhang":500}),
        );
        let edit = |angle: f64| json!({"side":1,"pitch":angle.to_radians()});
        run(&mut s, "roof.edit", edit(first));
        run(
            &mut s,
            "roof.layers",
            json!({"above":"dämmung 200 Mineralwolle; konterlattung 40; lattung 40"}),
        );
        permit(&mut s);
        for &view in views {
            measure(&mut s, view);
        }
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"path":dir.path().join("chain.frato")});
        run(&mut s, "file.save", file.clone());
        let mut reopened = Session::new(Arc::new(KernelGeometry));
        run(&mut reopened, "file.open", file);
        for &view in views {
            let before = own(&mut reopened, view);
            measure(&mut reopened, view);
            assert_eq!(own(&mut reopened, view), before);
        }
        run(&mut reopened, "roof.edit", edit(next));
        for &view in views {
            let sheet = page(&mut reopened, view);
            assert!(
                sheet.texts.iter().any(|t| t.text.text == mark),
                "{shape} {view}"
            );
            let chains = own(&mut reopened, view);
            let count = if shape == "gable" && view != FRONT {
                3
            } else {
                2
            };
            let sum: f64 = chains[0]
                .iter()
                .map(|n| n.replace(',', ".").parse::<f64>().unwrap())
                .sum();
            assert!(
                chains[0].len() == count && (sum - height).abs() < 0.2,
                "{shape} {view}: {chains:?}"
            );
        }
    }
}

#[test]
fn a_front_gets_its_heights_and_widths_and_they_go_with_the_house() {
    let mut s = house();
    permit(&mut s);
    measure(&mut s, FRONT);
    assert_eq!(own(&mut s, FRONT), FRONT_NOW);
    // Nobody sees the window from behind.
    let back = measure(&mut s, 2);
    let back_now = [vec!["2750", "859,4", "2492,3"], vec!["8380"]];
    assert_eq!(own(&mut s, 2), back_now, "{back:?}");
    // The faces of the walls that the cross-section cuts.
    measure(&mut s, 6);
    let cut = [
        vec!["2750", "859,4", "2492,3"],
        vec!["190", "5000", "190"],
        vec!["5380"],
    ];
    assert_eq!(own(&mut s, 6), cut);

    let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
    let turn =
        json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": 23.0_f64.to_radians()});
    let whole = &FRONT_NOW[2];
    let cases: [(&str, Value, [&[&str]; 3]); 4] = [
        (
            "wall.opening",
            json!({"opening": 1, "sill": 1000, "height": 1100}),
            [
                &["1000", "1100", "650", "859,4", "2492,3"],
                FRONT_NOW[1],
                whole,
            ],
        ),
        (
            "wall.opening",
            json!({"opening": 1, "position": 2060}),
            [FRONT_NOW[0], &["2250", "900", "5230"], whole],
        ),
        ("modify.rotate", turn, FRONT_NOW),
        // What hung on the window rests, everything else stays.
        (
            "wall.opening",
            json!({"opening": 1, "remove": true}),
            [&["2750", "859,4", "2492,3"], whole, whole],
        ),
    ];
    for (id, change, wanted) in cases {
        run(&mut s, id, change);
        assert_eq!(own(&mut s, FRONT), wanted, "{id}");
        run(&mut s, "edit.undo", json!({}));
        assert_eq!(own(&mut s, FRONT), FRONT_NOW, "back from {id}");
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    assert_eq!(own(&mut s, FRONT), FRONT_NOW);
    // Three plans were measured in three steps.
    let again = measure(&mut s, FRONT);
    assert_eq!(again.value["things"], json!([]));
    assert!(says(&again, "schon da"), "{again:?}");
}

/// The same numbers in a house that was turned before its plans were made.
#[test]
fn a_turned_house_is_measured_as_a_straight_one() {
    let mut s = house();
    let all: Vec<u64> = s.elements().iter().map(|part| part.id).collect();
    let turn =
        json!({"elements": all, "centre": [0, 0, 0], "about": "z", "angle": 23.0_f64.to_radians()});
    run(&mut s, "modify.rotate", turn);
    permit(&mut s);
    measure(&mut s, FRONT);
    assert_eq!(own(&mut s, FRONT), FRONT_NOW);
}

/// A plan that is none of a permit has no height marks of its own, but the house has the same heights.
#[test]
fn a_plan_of_the_house_that_is_no_permit_gets_the_same_heights() {
    let mut s = house();
    let new = json!({"views": ["front"], "language": "de"});
    run(&mut s, "drawing.new", new);
    measure(&mut s, FRONT);
    assert_eq!(own(&mut s, FRONT), FRONT_NOW);
}

/// How far the lines are from the picture and in which places each chain has its points, as the file has it.
fn lines(s: &mut Session) -> Vec<(f64, usize)> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    run(s, "file.save", json!({"path": path}));
    let document = newest().load::<Value>(&path).unwrap().package.document;
    let own = document["drawings"]["plans"][0]["own"].as_array().unwrap();
    let line = |own: &Value| {
        (
            own["off"].as_f64().unwrap(),
            own["points"].as_array().unwrap().len(),
        )
    };
    own.iter().map(line).collect()
}

#[test]
fn a_second_call_adds_what_is_new_and_brings_nothing_back() {
    let mut s = house();
    permit(&mut s);
    measure(&mut s, FRONT);
    run(
        &mut s,
        "drawing.move",
        json!({"drawing": FRONT, "things": ["own/2"], "up": -30}),
    );
    let [_, (moved, 4), _] = lines(&mut s)[..] else {
        panic!("{:?}", lines(&mut s));
    };

    // With just two points left (outer corner and left jamb) the short chain is not the whole.
    let drop = json!({"drawing":1,"chain":"own/2","drop":[[2710,-190,0],[8190,-190,0]]});
    run(&mut s, "drawing.chain", drop);
    let said = measure(&mut s, FRONT);
    assert!(says(&said, "fehlen 2 Stellen"), "{said:?}");
    assert_eq!(own(&mut s, FRONT), [FRONT_NOW[0], &["2000"], FRONT_NOW[2]]);
    run(&mut s, "edit.undo", json!({}));

    // One more window of the same heights from 4810 to 5810, so 5000 from the corner; right of it 8380 - 6000 are left.
    let second = json!({"wall": 1, "position": 4810, "width": 1000, "sill": 900, "height": 1200});
    run(&mut s, "wall.opening", second);
    let said = measure(&mut s, FRONT);
    assert_eq!(said.value["things"], json!(["own/2"]), "{said:?}");
    let widths = ["2000", "900", "2100", "1000", "2380"];
    assert_eq!(own(&mut s, FRONT)[1], widths);
    assert_eq!(lines(&mut s)[1], (moved, 6));

    // A place that was taken out by hand is told and stays out, also when something else is new then.
    let at = json!([[2710, -190, 0]]);
    run(
        &mut s,
        "drawing.chain",
        json!({"drawing": FRONT, "chain": "own/2", "drop": at}),
    );
    let dropped = ["2000", "3000", "1000", "2380"];
    assert_eq!(own(&mut s, FRONT)[1], dropped);
    let said = measure(&mut s, FRONT);
    assert_eq!(said.value["things"], json!([]), "{said:?}");
    assert!(says(&said, "fehlt eine Stelle"), "{said:?}");
    assert_eq!(own(&mut s, FRONT)[1], dropped);

    // Both openings end at 2100. Dropping the first sill must not put it between 500 and 2100
    // on the intact chain. The main chain still measures 2500 - 2100 at the top.
    let mut s = simple();
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":4000,"width":900,"sill":500,"height":1600}),
    );
    permit(&mut s);
    let heights = json!({"drawing":1,"what":"heights"});
    run(&mut s, "drawing.measure", heights.clone());
    run(
        &mut s,
        "drawing.chain",
        json!({"drawing":1,"chain":"own/2","drop":[[-190,-190,900]]}),
    );
    let said = run(&mut s, "drawing.measure", heights);
    assert!(says(&said, "fehlt eine Stelle"), "{said:?}");
    assert_eq!(own(&mut s, 1), [["500", "1600"], ["2100", "400"]]);
}

/// What the openings are like decides which chains there are.
#[test]
fn further_openings_get_a_chain_only_if_they_say_something_new() {
    let front = |more: &[Value]| {
        let mut s = house();
        for own in more {
            run(&mut s, "wall.opening", own.clone());
        }
        permit(&mut s);
        let said = measure(&mut s, FRONT);
        (own(&mut s, FRONT), said)
    };
    let opening = |wall: u32, position: u32, sill: u32, height: u32| json!({"wall": wall, "position": position, "width": 900, "sill": sill, "height": height});
    // Wall 5 is the front of the upper storey. Its window is right over the lower one, from 3050 to 3450.
    let above = opening(5, 1810, 300, 400);
    let (chains, said) = front(&[above]);
    let heights = ["900", "1200", "650", "300", "400", "159,4", "2492,3"];
    assert_eq!(
        chains,
        [&heights[..], FRONT_NOW[1], FRONT_NOW[2]],
        "{said:?}"
    );

    // One that stands elsewhere has a line of its own: 5190 from the corner, 8380 - 6090 are left.
    let (chains, said) = front(&[opening(5, 5000, 300, 400)]);
    let above = ["5190", "900", "2290"];
    assert_eq!(chains[2], above, "{said:?}");

    // 1810..5310 spans two lower windows. The outer jambs coincide but the 3500 span is new.
    let mut wide = opening(5, 1810, 300, 400);
    wide["width"] = json!(3500);
    let (chains, said) = front(&[opening(1, 4410, 900, 1200), wide]);
    assert_eq!(chains[2], ["2000", "3500", "2880"], "{said:?}");

    // A later storey extends the main chain rather than repeating the lower 900 / 1200.
    let mut s = simple();
    permit(&mut s);
    let heights = json!({"drawing":1,"what":"heights"});
    run(&mut s, "drawing.measure", heights.clone());
    around(
        &mut s,
        [0, 0],
        [8000, 5000],
        2750,
        &json!({"storey":"OG","height":2500}),
    );
    run(&mut s, "wall.opening", opening(5, 5000, 900, 1200));
    run(&mut s, "drawing.measure", heights.clone());
    assert_eq!(own(&mut s, 1).len(), 1);
    run(&mut s, "wall.opening", opening(5, 3500, 500, 1300));
    run(&mut s, "drawing.measure", heights);
    let all = own(&mut s, 1);
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(all[1], ["500", "1300"]);

    // A door and a window higher up have other heights than the first one; a third kind is only counted: 400 and 2000.
    let more = [
        opening(1, 3500, 900, 1200),
        opening(1, 4600, 0, 2200),
        opening(1, 5700, 0, 2200),
        opening(1, 6800, 400, 1600),
    ];
    let (chains, said) = front(&more);
    assert_eq!(chains[0], ["2200"], "{said:?}");
    assert_eq!(chains[1], FRONT_NOW[0], "{said:?}");
    assert!(says(&said, "2 Höhen von Öffnungen"), "{said:?}");
}

/// A wall in front hides the window, so nothing measures to it.
#[test]
fn a_hidden_window_is_in_no_chain() {
    for height in [2488, 1500] {
        let mut s = house();
        let wing = json!({"start": [1000, -3000, 0], "end": [6000, -3000, 0], "height": height,
        "layers": "platte 15; ständer 160; platte 15"});
        run(&mut s, "wall.create", wing);
        permit(&mut s);
        measure(&mut s, FRONT);
        // The wall hides either the whole opening or just its lower 600. Neither jamb nor sill survives.
        let chains = own(&mut s, FRONT);
        assert_eq!(chains.len(), 2, "{chains:?}");
        assert_eq!(chains[1], ["8380"]);
        assert!(!chains[0].iter().any(|at| at == "900" || at == "1200"));
        if height == 2488 {
            assert_eq!(chains[0], ["2488", "262", "859,4", "2492,3"]);
        }
    }
}

/// A plain box for the section and placement rows below.
fn simple() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    around(
        &mut s,
        [0, 0],
        [8000, 5000],
        0,
        &json!({"storey":"EG","height":2500}),
    );
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":1810,"width":900,"sill":900,"height":1200}),
    );
    s
}

/// The gable at 1:50 is so high and wide that a small sheet has no room at its left. What the answer names helps.
#[test]
fn what_has_no_room_is_told_with_what_helps() {
    for toward in [[1.0, 0.01571, 0.0], [0.01, -1.0, 0.0]] {
        let mut s = simple();
        run(
            &mut s,
            "drawing.new",
            json!({"views":["front"],"section":{"at":[4000,2500,0],"toward":toward},"paper":"a3"}),
        );
        let widths = json!({"drawing":1,"view":"cut","what":"widths"});
        let error = run_err(&mut s, "drawing.measure", widths);
        assert!(format!("{error:?}").contains("2 Wände"), "{error:?}");
        assert!(own(&mut s, 1).is_empty());
    }
    let mut s = simple();
    run(
        &mut s,
        "drawing.new",
        json!({"views":["front"],"elements":[3],"paper":"a2"}),
    );
    let err = run_err(&mut s, "drawing.measure", json!({"drawing":1}));
    assert!(format!("{err:?}").contains("ausgewählte Teile"), "{err:?}");

    // Only the front sees the two openings. The notice stays even on a second call.
    let mut s = simple();
    run(
        &mut s,
        "roof.create",
        json!({"outline":[[-190,-190,2750],[8190,-190,2750],[8190,5190,2750],[-190,5190,2750]],"pitch":38.0_f64.to_radians(),"measure":"rafter","overhang":500}),
    );
    run(
        &mut s,
        "roof.dormer",
        json!({"roof":1,"at":[3000,350,3300],"width":2400,"window_width":1000,"window_height":150,"height":650,"pitch":8.0_f64.to_radians()}),
    );
    run(
        &mut s,
        "roof.opening",
        json!({"roof":1,"at":[5500,700,3400],"width":800,"length":1200}),
    );
    permit(&mut s);
    for plan in [1, 1, 2] {
        let said = measure(&mut s, plan);
        assert_eq!(
            says(&said, "2 Öffnungen in Dach und Gauben"),
            plan == 1,
            "{said:?}"
        );
    }
    let small = || {
        let mut s = house();
        let ask = json!({"sheets": "single", "units": "mm", "language": "de", "paper": "a4",
            "scale": "50"});
        run(&mut s, "drawing.permit", ask);
        let said = measure(&mut s, 3);
        assert_eq!(own(&mut s, 3), [["5380"]], "{said:?}");
        for words in [
            "kein Platz für: Höhen",
            "papier=a3",
            "maßstab=100 anordnen=ja",
        ] {
            assert!(says(&said, words), "{words}: {said:?}");
        }
        s
    };
    let helps = [
        ("drawing.arrange", json!({"drawing": 3, "paper": "a3"})),
        (
            "drawing.edit",
            json!({"drawing": 3, "scale": 100, "arrange": true}),
        ),
    ];
    for (id, params) in helps {
        let mut s = small();
        run(&mut s, id, params);
        measure(&mut s, 3);
        let heights = ["2750", "859,4", "2492,3"];
        assert_eq!(own(&mut s, 3), [&["5380"][..], &heights], "{id}");
    }
}

/// The strip with the title block goes over the whole width of a sheet, also where nothing is written in it.
#[test]
fn no_chain_goes_into_the_strip_with_the_title_block() {
    let mut s = house();
    let ask = json!({"sheets": "single", "units": "mm", "language": "de", "ground": -300,
        "paper": "a4", "scale": "100"});
    run(&mut s, "drawing.permit", ask);
    // The view stands at the left of the block itself then, a few millimetres over the strip.
    let down = json!({"drawing": FRONT, "things": ["side"], "right": -70, "up": -30});
    run(&mut s, "drawing.move", down);
    let widths = json!({"drawing": FRONT, "what": "widths"});
    let refused = format!("{:?}", run_err(&mut s, "drawing.measure", widths));
    assert!(refused.contains("kein Platz für"), "{refused}");

    // In the middle of the sheet there is room again. The ground lies 300 below the finished floor.
    run(&mut s, "drawing.arrange", json!({"drawing": FRONT}));
    let heights = json!({"drawing": FRONT, "what": "heights"});
    run(&mut s, "drawing.measure", heights);
    let wanted = [["300", "900", "1200", "650", "859,4", "2492,3"]];
    assert_eq!(own(&mut s, FRONT), wanted);

    // In this position the section heights would cross the two widths placed earlier in the same call.
    let mut s = simple();
    run(
        &mut s,
        "roof.create",
        json!({"outline":[[-190,-190,2750],[8190,-190,2750],[8190,5190,2750],[-190,5190,2750]],"pitch":38.0_f64.to_radians(),"measure":"rafter","overhang":500}),
    );
    run(
        &mut s,
        "drawing.permit",
        json!({"sheets":"single","views":["elevations","sections"],"paper":"a3","scale":"100","units":"mm","language":"en"}),
    );
    let add = run(
        &mut s,
        "drawing.view_add",
        json!({"drawing":1,"view":"section","at":[4000,2500,0],"toward":[1,0,0],"name":"Across"}),
    );
    let view = &add.value["view"];
    run(
        &mut s,
        "drawing.view_edit",
        json!({"drawing":1,"view":view,"in_line":false}),
    );
    run(
        &mut s,
        "drawing.move",
        json!({"drawing":1,"things":[view],"right":-60.1,"up":-57.2}),
    );
    let said = measure(&mut s, 1);
    assert_eq!(own(&mut s, 1).len(), 3, "{said:?}");
    assert!(says(&said, "kein Platz für"), "{said:?}");
}

/// Posts of 140 x 140 stand flush under a roof frame of 6000 x 5000, three in a row and two in the depth.
#[test]
fn a_carport_is_measured_over_the_axes_of_its_posts() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let canopy = json!({"start": [0, 0, 0], "length": 6000, "depth": 5000, "height": 2250});
    run(&mut s, "canopy.create", canopy);
    permit(&mut s);
    // (6000 - 140) / 2 and 5000 - 140.
    for (plan, wanted) in [
        (FRONT, [vec!["2930", "2930"], vec!["6000"]]),
        (3, [vec!["4860"], vec!["5000"]]),
    ] {
        let widths = json!({"drawing": plan, "what": "widths"});
        run(&mut s, "drawing.measure", widths);
        assert_eq!(own(&mut s, plan), wanted);
    }
    // At 1000 above the foot the shift is 30 * 1000/3000 = 10. Add two half widths for the outside.
    let mut s = Session::new(Arc::new(KernelGeometry));
    for (x, dx) in [(0, 0), (5000, 30)] {
        for y in [0, 4000] {
            run(
                &mut s,
                "beam.create",
                json!({"start":[x,y,0],"end":[x+dx,y,3000],"up":[0,1,0],"height":140,"width":140}),
            );
        }
    }
    run(
        &mut s,
        "beam.create",
        json!({"start":[0,0,3000],"end":[5200,0,3000],"height":140,"width":140}),
    );
    permit(&mut s);
    run(
        &mut s,
        "drawing.measure",
        json!({"drawing":1,"what":"widths"}),
    );
    assert_eq!(own(&mut s, 1), [["5010"], ["5150"]]);
}

fn three_posts(turn: f64, round: bool) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    for (id, x) in [(1, 0), (2, 2000), (3, 5000)] {
        if round {
            run(
                &mut s,
                "beam.round",
                json!({"start":[x,0,0],"end":[x,0,3000],"diameter":140}),
            );
        } else {
            run(
                &mut s,
                "beam.create",
                json!({"start":[x,0,0],"end":[x,0,3000],"up":[0,1,0],"height":140,"width":140}),
            );
        }
        if turn != 0.0 {
            run(
                &mut s,
                "modify.rotate",
                json!({"elements":[id],"centre":[x,0,0],"about":"z","angle":turn.to_radians()}),
            );
        }
    }
    s
}

#[test]
fn the_outer_faces_follow_the_moved_post_even_at_a_turned_corner() {
    // 5100 between axes plus 140 (cos a + sin a) for a square, or one diameter.
    for (turn, round, outside) in [
        (23.0, false, "5283,6"),
        (45.0, false, "5298"),
        (0.0, false, "5240"),
        (0.0, true, "5240"),
    ] {
        let mut s = three_posts(turn, round);
        run(
            &mut s,
            "drawing.new",
            json!({"views":["front"],"paper":"a2"}),
        );
        run(
            &mut s,
            "drawing.measure",
            json!({"drawing":1,"what":"widths"}),
        );
        run(
            &mut s,
            "modify.move",
            json!({"elements":[3],"by":[100,0,0]}),
        );
        let expected = [vec!["2000", "3100"], vec![outside]];
        assert_eq!(own(&mut s, 1), expected);
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"path":dir.path().join("turned.frato")});
        run(&mut s, "file.save", file.clone());
        let mut reopened = Session::new(Arc::new(KernelGeometry));
        run(&mut reopened, "file.open", file);
        assert_eq!(own(&mut reopened, 1), expected);
    }
}

#[test]
fn a_shared_twist_does_not_shorten_a_spacing_but_one_timber_has_a_true_length() {
    // The post corners differ by (2000, 0, 0). On one beam, measuring
    // opposite arrises still spans its whole horizontal run, not the
    // diagonal: 3000, or 2400 on the 3:4:5 rafter with a rise of 1800.
    for (run_mm, rise, shown) in [(0, 0, "2000"), (3000, 0, "2800,6"), (2400, 1800, "2248,3")] {
        let (mut s, points) = if run_mm == 0 {
            (
                three_posts(23.0, false),
                json!([[0, 0, 1000], [2000, 0, 1000]]),
            )
        } else {
            let mut s = Session::new(Arc::new(KernelGeometry));
            run(
                &mut s,
                "beam.create",
                json!({"start":[0,0,0],"end":[run_mm,0,rise],"width":100,"height":200}),
            );
            let angle = 23.0_f64.to_radians();
            run(
                &mut s,
                "modify.rotate",
                json!({"elements":[1],"centre":[0,0,0],"about":"z","angle":angle}),
            );
            // Seen: horizontal run times cos 23 plus the width times sin 23.
            let (sin, cos) = angle.sin_cos();
            let x = f64::from(run_mm);
            (
                s,
                json!([[-100.0 * sin, 100.0 * cos, 0], [x * cos, x * sin, rise]]),
            )
        };
        run(
            &mut s,
            "drawing.new",
            json!({"views":["front"],"paper":"a2"}),
        );
        // Check the actual length notice here: the general id check in run
        // reads "am Holz 3000,1" as an element number rather than a length.
        let made = s
            .execute(
                "drawing.dimension",
                &json!({
                    "drawing":1,"view":"front","points":points,"through":[0,0,-300],"along":"level"
                }),
            )
            .unwrap();
        let things = s
            .execute("drawing.things", &json!({"drawing":1,"find":"own/"}))
            .unwrap();
        let chain = things.value["things"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["key"] == "own/1")
            .unwrap();
        assert_eq!(chain["values"]["numbers"], json!([shown]));
        if run_mm == 0 {
            assert!(chain["true_sizes"].is_null());
            assert!(!says(&made, "am Holz"));
            assert!(
                !page(&mut s, 1)
                    .notices
                    .iter()
                    .any(|note| note.en.contains("Seen shortened"))
            );
        } else {
            assert!(says(&made, &format!("am Holz {run_mm}")));
            // The clicked points are stored to a tenth of a millimetre.
            let length = chain["true_sizes"][0].as_f64().unwrap();
            assert!((length - f64::from(run_mm)).abs() < 0.1);
        }
    }
}

#[test]
fn only_posts_in_this_view_set_the_span_and_cut_height() {
    for drop in [0, 1500] {
        let mut s = three_posts(0.0, false);
        // A hidden foot at -1500 would put the cut at -500, below both visible posts.
        if drop != 0 {
            run(
                &mut s,
                "modify.move",
                json!({"elements":[3],"by":[0,0,-drop]}),
            );
        }
        run(
            &mut s,
            "drawing.new",
            json!({"views":["front","back"],"paper":"a1"}),
        );
        run(
            &mut s,
            "drawing.view_edit",
            json!({"view":"front","parts":"hide","elements":[3]}),
        );
        let widths = |view: &str| json!({"drawing":1,"view":view,"what":"widths"});
        run(&mut s, "drawing.measure", widths("front"));
        // Outer span is the distance between the outside axes plus two half widths.
        assert_eq!(own(&mut s, 1), [["2000"], ["2140"]]);
        if drop == 0 {
            run(&mut s, "drawing.measure", widths("back"));
            assert_eq!(
                own(&mut s, 1),
                [
                    vec!["2000"],
                    vec!["2140"],
                    vec!["3000", "2000"],
                    vec!["5140"]
                ]
            );
        }
    }
}

#[test]
fn the_post_chains_meet_only_wood_left_at_the_cut() {
    // A beam starts at its corner. The same cut at 5030 measures 5030
    // from x=0, or 5100 when the first axis (not its corner) is at zero.
    let all = vec!["2000", "3000"];
    for (round, offset, point, normal, axes, outside) in [
        (false, 0, [5030, 0, 0], [1, 0, 0], all.clone(), "5030"),
        (false, -70, [5030, 0, 0], [1, 0, 0], all.clone(), "5100"),
        // The sloping side reaches 5050 at the foot, but only 5030 at 1000.
        (false, -70, [5030, 0, 1000], [50, 0, 1], all.clone(), "5100"),
        // Cut the inner side of a round post: the outer tangent stays.
        (true, 0, [5040, 0, 0], [1, 0, 0], all, "5140"),
        // The last post stops at 600. Only the first two reach the cut.
        (false, 0, [5000, 0, 600], [0, 0, 1], vec!["2000"], "2140"),
    ] {
        let mut s = three_posts(0.0, round);
        if offset != 0 {
            run(
                &mut s,
                "modify.move",
                json!({"elements":[1,2,3],"by":[offset,offset,0]}),
            );
        }
        let keep = if round { 5070 } else { 5000 };
        run(
            &mut s,
            "joint.plane_cut",
            json!({"elements":[3],"point":point,"normal":normal,"keep":[keep,0,0]}),
        );
        run(
            &mut s,
            "drawing.new",
            json!({"views":["front"],"paper":"a2"}),
        );
        run(
            &mut s,
            "drawing.measure",
            json!({"drawing":1,"what":"widths"}),
        );
        assert_eq!(own(&mut s, 1), [axes, vec![outside]], "cut at {point:?}");
    }
}

/// A cut at the foot or head does not take anything away at 1000.
/// With 160 instead of 140 the last axis is 10 further out and the face 20.
#[test]
fn distant_bores_and_end_cuts_leave_the_post_section_alone() {
    for (command, mut post, last, outside) in [
        ("beam.round", json!({"diameter":160}), "3010", "5160"),
        ("beam.steel", json!({"profile":"HEB 160"}), "3010", "5160"),
        (
            "beam.create",
            json!({"width":140,"height":140}),
            "3000",
            "5140",
        ),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        for x in [0.0, 2000.0] {
            beam(&mut s, [x, 0.0, 0.0], [x, 0.0, 3000.0], 140.0, 140.0);
        }
        post["start"] = json!([5000, 0, 0]);
        post["end"] = json!([5000, 0, 3000]);
        run(&mut s, command, post);
        match command {
            "beam.round" => {
                run(
                    &mut s,
                    "joint.drill",
                    json!({"elements":[3],"start":[5080,-100,2900],"direction":[0,1,0],"diameter":18}),
                );
            }
            "beam.steel" => {
                run(
                    &mut s,
                    "joint.plane_cut",
                    json!({"elements":[3],"point":[5010,10,2900],"normal":[0,0,1],"keep":[5010,10,0]}),
                );
            }
            _ => {
                run(
                    &mut s,
                    "joint.drill",
                    json!({"elements":[3],"start":[5070,70,-10],"direction":[0,0,1],"diameter":20,"depth":300}),
                );
                run(
                    &mut s,
                    "joint.drill",
                    json!({"elements":[3],"start":[5070,-100,150],"direction":[0,1,0],"diameter":16}),
                );
            }
        }
        run(
            &mut s,
            "drawing.new",
            json!({"views":["front"],"paper":"a1"}),
        );
        run(
            &mut s,
            "drawing.measure",
            json!({"drawing":1,"what":"widths"}),
        );
        assert_eq!(
            own(&mut s, 1),
            [vec!["2000", last], vec![outside]],
            "{command}"
        );
    }
}

/// 100 posts give 99 equal spans. The present command retains the station of post 20. In a file
/// from before that rule its point waits for the missing part and the replacement needs a continuation.
#[test]
fn a_full_chain_keeps_all_spans_when_a_post_is_replaced_and_the_file_reopened() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let post =
        |x: i32| json!({"start":[x,0,0],"end":[x,0,3000],"up":[0,1,0],"height":140,"width":140});
    run(&mut s, "beam.create", post(0));
    run(
        &mut s,
        "modify.copy",
        json!({"elements":[1],"by":[300,0,0],"count":99}),
    );
    run(
        &mut s,
        "beam.create",
        json!({"start":[0,0,3000],"end":[30000,0,3000],"width":140,"height":140}),
    );
    run(
        &mut s,
        "drawing.permit",
        json!({"sheets":"single","paper":"a1","scale":"100","units":"mm"}),
    );
    let widths = json!({"drawing":1,"what":"widths"});
    run(&mut s, "drawing.measure", widths.clone());
    run(&mut s, "beam.create", post(4650));
    assert!(says(&run(&mut s, "drawing.measure", widths.clone()), "100"));
    run(&mut s, "edit.undo", json!({}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("posts.frato");
    run(&mut s, "file.save", json!({"path": path}));
    let original = newest().load::<Value>(&path).unwrap().package.document;
    let gone = run(&mut s, "edit.delete", json!({"elements":[20]}));
    assert!(says(&gone, "own/"));
    let spans = |s: &mut Session| {
        own(s, FRONT)
            .into_iter()
            .flatten()
            .filter(|n| n == "300")
            .count()
    };
    assert_eq!(spans(&mut s), 99);
    run(&mut s, "beam.create", post(5700));
    assert!(says(
        &run(&mut s, "drawing.measure", widths.clone()),
        "schon da"
    ));
    // The old application kept exactly the original plan, still naming the deleted part.
    run(&mut s, "file.save", json!({"path": path}));
    let mut old = newest().load::<Value>(&path).unwrap().package;
    old.document["drawings"] = original["drawings"].clone();
    newest().save(&path, &old).unwrap();
    run(&mut s, "file.open", json!({"path": path}));
    assert_eq!(spans(&mut s), 97);
    assert!(says(&run(&mut s, "drawing.measure", widths.clone()), "100"));
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.open", json!({"path": path}));
    assert_eq!(spans(&mut s), 99);
    assert!(says(&run(&mut s, "drawing.measure", widths), "schon da"));
}

#[test]
fn the_kept_ground_plan_sets_the_axes_for_both_kinds_of_wall() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    // The frame has 2 * (3920 + 4520) along the plan axes. The other
    // wall stands askew and measures sqrt(4000^2 + 3000^2) = 5000.
    run(
        &mut s,
        "timberwall.create",
        json!({
            "points":[[0,0,0],[3920,0,0],[3920,4520,0],[0,4520,0]],
            "closed":true,"height":2500,"thickness":160,"braces":"none","pins":0,"storey":"EG"
        }),
    );
    run(
        &mut s,
        "wall.create",
        json!({"start":[5000,0,0],"end":[9000,3000,0],"height":2500,"storey":"EG"}),
    );
    run(&mut s, "drawing.ground_plan", json!({"paper":"a1"}));
    let missing = |s: &mut Session| {
        page(s, 1)
            .notices
            .iter()
            .any(|note| note.en.contains("measureview"))
    };
    assert!(missing(&mut s));
    run(
        &mut s,
        "drawing.measure",
        json!({"drawing":1,"view":"ground","what":"widths"}),
    );
    assert_eq!(own(&mut s, 1), [["5000"]]);
    assert!(!missing(&mut s));
}

/// A measuring error of 1 in the second diagonal spreads to 0.625 sideways and 0.15 along
/// wall 2. At either end the 300 wall adds 300 / cos(a) +/- 300 tan(a), a = atan(0.625/4500).
/// The 0.04 at either corner drops out when rounded to whole mm. The opposite wall has no door.
#[test]
fn the_door_of_an_askew_wall_is_measured_along_its_face_and_follows_the_jambs() {
    for diagonal in [7500, 7501, 7503, 7512] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let survey = json!({"sides":"6000;4500;6000;4500","diagonals":format!("1-3:7500;2-4:{diagonal}"),
            "misfit":"spread","height":2500});
        run(&mut s, "survey.outline", survey);
        run(
            &mut s,
            "wall.edit",
            json!({"wall":[1,2,3,4],"layers":"panel 300 Ziegelmauerwerk"}),
        );
        let door = json!({"wall":2,"position":1500,"measure":"start","sill":0,"width":900,"height":2050,"kind":"door"});
        run(&mut s, "wall.opening", door);
        run(&mut s, "drawing.ground_plan", json!({}));
        run(&mut s, "drawing.edit", json!({"drawing":1,"round":1}));
        if diagonal == 7500 {
            let ids: Vec<_> = s.elements().iter().map(|e| e.id).collect();
            let turn =
                json!({"elements":ids,"centre":[0,0,0],"about":"z","angle":23.0_f64.to_radians()});
            run(&mut s, "modify.rotate", turn);
            let error = run_err(&mut s, "drawing.measure", json!({"drawing":1}));
            assert!(format!("{error:?}").contains("Jede Wand"), "{error:?}");
            assert!(own(&mut s, 1).is_empty());
            continue;
        }
        run_err(
            &mut s,
            "drawing.measure",
            json!({"drawing":1,"what":"heights"}),
        );
        if diagonal == 7503 {
            // Less than a paper mm outside the first jamb a text cuts off the extension,
            // not the dimension line. Only the opposite wall has room.
            let view = &page(&mut s, 1).views[0];
            let [x, y] = view.to_paper([6300.0, 1500.0, 1000.0]);
            run(
                &mut s,
                "drawing.text",
                json!({"drawing":1,"on":"sheet","text":"A","height":3,"at":[x+0.9,y-1.5,0]}),
            );
            let said = measure(&mut s, 1);
            assert!(says(&said, "kein Platz für: Wand 2"), "{said:?}");
            assert_eq!(said.value["things"], json!(["own/2"]));
            continue;
        }
        let said = measure(&mut s, 1);
        let chains = own(&mut s, 1);
        assert_eq!(chains.len(), 2, "{diagonal}: {said:?}");
        if diagonal == 7512 {
            // 4501.8 between inner corners, plus twice 300 / cos(atan(7.497/4501.8)).
            assert_eq!(chains[1], ["5102"], "{said:?}");
            continue;
        }
        assert_eq!(chains[0], ["1800", "900", "2400"], "{said:?}");
        assert_eq!(chains[1], ["5100"]);
        let sheet = page(&mut s, 1);
        let view = &sheet.views[0];
        assert_eq!(view.scale, 50.0);
        // The second jamb points right through the automatic 5100. There must be a
        // witness stroke on each side of the number and a full 900 between the ticks.
        let [x, y] = view.to_paper([6300.0, 2400.0, 1000.0]);
        let mut witness = Vec::new();
        let mut door_end = None;
        for line in &sheet.lines {
            let Some(id) = line.thing else { continue };
            if sheet.things[id as usize].key != "own/1" {
                continue;
            }
            let [a, b] = line.points.as_slice() else {
                continue;
            };
            for text in &sheet.texts {
                let Some(t) = text.thing else { continue };
                let label = &sheet.things[t as usize];
                assert!(
                    (0..2).any(|axis| a[axis].max(b[axis]) < label.low[axis]
                        || a[axis].min(b[axis]) > label.high[axis]),
                    "{a:?} {b:?} through {label:?}"
                );
            }
            if (a[1] - y).abs() < 0.05 && (b[1] - y).abs() < 0.05 {
                witness.push((a[0], b[0]));
            } else if (b[1] - y).abs() < 0.05 {
                let length = (a[0] - b[0]).hypot(a[1] - b[1]) * view.scale;
                assert!((length - 900.0).abs() < 0.01, "{length}");
                door_end = Some(b[0]);
            }
        }
        assert_eq!(witness.len(), 2, "{witness:?}");
        assert!(witness.iter().all(|(a, b)| b - a >= 1.0), "{witness:?}");
        assert!((witness[0].0 - x).abs() < 1.0 && witness[1].1 > door_end.unwrap());
        run(&mut s, "edit.undo", json!({}));
        assert!(own(&mut s, 1).is_empty());
        run(&mut s, "edit.redo", json!({}));
        run(
            &mut s,
            "wall.opening",
            json!({"opening":1,"position":1600,"measure":"start"}),
        );
        assert_eq!(own(&mut s, 1)[0], ["1900", "900", "2300"]);
        run(
            &mut s,
            "wall.opening",
            json!({"wall":2,"position":3000,"measure":"start","width":800}),
        );
        assert_eq!(measure(&mut s, 1).value["things"], json!(["own/1"]));
        assert_eq!(own(&mut s, 1)[0], ["1900", "900", "500", "800", "1000"]);
        let drop = json!({"drawing":1,"chain":"own/1","drop":[[6300,1600,1000]]});
        run(&mut s, "drawing.chain", drop);
        let again = measure(&mut s, 1);
        assert_eq!(again.value["things"], json!([]));
        assert!(says(&again, "fehlt eine Stelle"), "{again:?}");
        assert_eq!(own(&mut s, 1)[0], ["2800", "500", "800", "1000"]);
    }
}

/// 288 sideways in 5500 is 3 degrees. On the outside the two horizontal faces are
/// 6100 apart, between the rooms 5500. The slant length is the height times hypot(1,288/5500).
/// Read the strokes off the paper too: a value from the wall beside a projected line would lie.
#[test]
fn the_strokes_on_a_permit_follow_each_askew_wall_including_the_partition() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0, 0, 0], [9000, 0, 0], [8712, 5500, 0], [288, 5500, 0]];
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(
            &mut s,
            "wall.create",
            json!({"start":a,"end":b,"layers":"panel 300 Ziegelmauerwerk"}),
        );
    }
    run(
        &mut s,
        "wall.create",
        json!({"start":[3200,0,0],"end":[3488,5500,0],"layers":"panel 150 Ziegelmauerwerk"}),
    );
    for id in [2, 5] {
        run(
            &mut s,
            "wall.opening",
            json!({"wall":id,"position":1500,"measure":"start","sill":0,"width":900,"height":2050,"kind":"door"}),
        );
    }
    let ask = json!({"views":["ground_plans"],"sheets":"single","paper":"a2","units":"mm","language":"de"});
    run(&mut s, "drawing.permit", ask);
    run(&mut s, "drawing.edit", json!({"drawing":1,"round":0.1}));
    let said = measure(&mut s, 1);
    let all = own(&mut s, 1);
    assert_eq!(all.len(), 3, "{all:?}: {said:?}");
    let sheet = page(&mut s, 1);
    let view = &sheet.views[0];
    for (index, values) in all.iter().enumerate() {
        let key = format!("own/{}", index + 1);
        let mut spans = Vec::new();
        for line in &sheet.lines {
            let Some(id) = line.thing else { continue };
            if sheet.things[id as usize].key != key {
                continue;
            }
            let [a, b] = line.points.as_slice() else {
                continue;
            };
            let length = (a[0] - b[0]).hypot(a[1] - b[1]) * view.scale;
            if (a[1] - b[1]).abs() * view.scale < 500.0 {
                continue;
            }
            spans.push(length);
            if index == 2 {
                let [x, _, _] = view.to_world(*a);
                assert!(x > 3488.0 && x < 8712.0, "partition in larger room: {x}");
            }
        }
        let total: f64 = spans.iter().sum();
        let height = if index == 2 { 5500.0 } else { 6100.0 };
        assert!(
            (total - height * 1.0_f64.hypot(288.0 / 5500.0)).abs() < 0.2,
            "{key} {spans:?} {said:?}"
        );
        assert_eq!(spans.len(), values.len(), "{spans:?} {values:?}");
        for (span, value) in spans.iter().zip(values) {
            let printed = value.replace(',', ".").parse::<f64>().unwrap();
            assert!((span - printed).abs() <= 0.051, "{span} vs {printed}");
        }
    }
    assert_eq!(measure(&mut s, 1).value["things"], json!([]));
}

/// The two horizontal faces are h + bottom + top apart. Along the slant this is
/// multiplied by the ratio of the length of wall 2 to its vertical rise.
#[test]
fn an_askew_chain_follows_built_ends_or_names_the_corner_that_moved() {
    for case in [7503, 7505, 80, 93, 95] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let (height, shift) = if case > 100 {
            let survey = json!({"sides":"6000;4500;6000;4500","diagonals":format!("1-3:7500;2-4:{case}"),
                "misfit":"spread","height":2500});
            let plan = run(&mut s, "survey.outline", survey);
            let corners = &plan.value["corners"];
            run(
                &mut s,
                "wall.edit",
                json!({"wall":[1,2,3,4],"layers":"panel 300 Ziegelmauerwerk"}),
            );
            (
                corners[2][1].as_f64().unwrap(),
                corners[2][0].as_f64().unwrap() - corners[1][0].as_f64().unwrap(),
            )
        } else {
            let dx = -4500.0 / f64::from(case).to_radians().tan();
            outline(&mut s, 6000.0, dx, 4500.0, "right");
            (4500.0, dx)
        };
        let ratio = height.hypot(shift) / height;
        ground_door(&mut s, 2);
        run(&mut s, "drawing.edit", json!({"drawing":1,"round":0.1}));
        measure(&mut s, 1);
        let sum = |s: &mut Session| {
            own(s, 1)[0]
                .iter()
                .map(|n| n.replace(',', ".").parse::<f64>().unwrap())
                .sum::<f64>()
        };
        for (walls, extra) in [(vec![1, 2, 3, 4], 320.0), (vec![3], 160.0), (vec![2], 0.0)] {
            if extra == 0.0 && case != 95 {
                continue;
            }
            run(
                &mut s,
                "wall.edit",
                json!({"wall":walls,"layers":"panel 300 Ziegelmauerwerk; panel 160 Holzfaser"}),
            );
            let expected = (height + 600.0 + extra) * ratio;
            let difference = (sum(&mut s) - expected).abs();
            let notices = |s: &mut Session| {
                page(s, 1)
                    .notices
                    .iter()
                    .filter(|n| n.de.contains("Abstand vom Ende der Maßkette"))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            if extra == 320.0 {
                assert!(difference < 0.16, "{case} {expected} {:?}", own(&mut s, 1));
                assert!(notices(&mut s).is_empty());
            } else {
                // With only wall 3 insulated wall 2 still ends at the original layer.
                // With only wall 2 insulated the other end misses by 160 sin(5°).
                let short = if extra == 0.0 {
                    160.0 * 5_f64.to_radians().sin()
                } else {
                    160.0 * ratio
                };
                assert!((difference - short).abs() < 0.16, "{case} {difference}");
                let notes = notices(&mut s);
                assert_eq!(notes.len(), 1, "{case} {notes:?}");
                assert!(notes[0].de.contains("Wand 2:"), "{case} {notes:?}");
                if extra == 160.0 {
                    let distance = format!("{:.1} mm", 160.0 * ratio);
                    assert!(notes[0].en.contains(&distance), "{case} {notes:?}");
                }
                let before = own(&mut s, 1);
                let again = measure(&mut s, 1);
                assert!(says(&again, "Ecke von Wand 2"), "{case} {again:?}");
                assert_eq!(before, own(&mut s, 1));
            }
            run(&mut s, "edit.undo", json!({}));
            assert!(notices(&mut s).is_empty(), "{case}");
        }
    }
}

fn outline(s: &mut Session, width: f64, dx: f64, height: f64, side: &str) {
    let corners = [
        [0.0, 0.0, 0.0],
        [width, 0.0, 0.0],
        [width + dx, height, 0.0],
        [0.0, height, 0.0],
    ];
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(
            s,
            "wall.create",
            json!({"start":a,"end":b,"side":side,"layers":"panel 300 Ziegelmauerwerk"}),
        );
    }
}

fn ground_door(s: &mut Session, wall: u32) {
    run(
        s,
        "wall.opening",
        json!({"wall":wall,"position":1500,"measure":"start","sill":0,"height":2050,"width":900,"kind":"door"}),
    );
    run(s, "drawing.ground_plan", json!({"paper":"a2"}));
    run(s, "drawing.edit", json!({"drawing":1,"round":1}));
}

#[test]
fn an_askew_wall_is_measured_on_the_face_away_from_the_room_or_on_either_partition_face() {
    for (x, dx, thick, first) in [
        (0, 12, 300, 1500),
        (9000, 288, 300, 1785),
        (5500, 800, 240, 1465),
        (3000, 288, 115, 1494),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        if x == 0 {
            // The base lines are the outside. Neither 300 wall may shorten the 4500.
            outline(&mut s, 6000.0, 12.0, 4500.0, "left");
            ground_door(&mut s, 2);
        } else if x == 9000 {
            outline(&mut s, 9000.0, 288.0, 5500.0, "right");
            // A partition meets the askew wall right in its middle, where its room is looked for.
            run(
                &mut s,
                "wall.create",
                json!({"start":[0,2750,0],"end":[9144,2750,0],"layers":"panel 115 Ziegelmauerwerk"}),
            );
            ground_door(&mut s, 2);
        } else {
            // For a partition on the right face the offset is thickness * dx / 5500.
            outline(&mut s, 9000.0, 0.0, 5500.0, "right");
            run(
                &mut s,
                "wall.create",
                json!({"start":[x,0,0],"end":[x+dx,5500,0],"layers":format!("panel {thick} Ziegelmauerwerk")}),
            );
            ground_door(&mut s, 5);
        }
        let said = measure(&mut s, 1);
        let values = own(&mut s, 1);
        assert_eq!(values.len(), 1, "{said:?}");
        assert_eq!(values[0][0], first.to_string(), "{said:?}");
        if x == 0 {
            assert_eq!(values[0], ["1500", "900", "2100"]);
        } else if x == 9000 {
            // Adding a room makes the exterior wall a partition. Do not mix the
            // old outer corners with the ends of the face in the new room.
            let room = [
                [9300, 0, 0],
                [15000, 0, 0],
                [15000, 5500, 0],
                [9588, 5500, 0],
            ];
            for (a, b) in room.iter().zip(room.iter().skip(1)) {
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":a,"end":b,"layers":"panel 300 Ziegelmauerwerk"}),
                );
            }
        } else if x == 3000 {
            run(
                &mut s,
                "wall.edit",
                json!({"wall":5,"start":[5500,0],"end":[5500+dx,5500]}),
            );
        }
        let again = measure(&mut s, 1);
        let words = if x == 9000 {
            "Ecke von Wand 2"
        } else {
            "Alle Maße sind schon da"
        };
        assert!(says(&again, words), "{again:?}");
        assert_eq!(values, own(&mut s, 1));
    }
}

#[test]
fn on_an_askew_wall_only_the_same_corner_to_corner_chain_counts() {
    // At 7501 the face moves 0.625 mm across 4500. Extend it to y=-300 and 4800.15.
    let outside = json!([
        [6300.24, -300, 1000],
        [6300, 1500, 1000],
        [6300, 2400, 1000],
        [6299.53, 4800.15, 1000]
    ]);
    let inside = json!([
        [6000, 0, 1000],
        [6000, 1500, 1000],
        [6000, 2400, 1000],
        [6000, 4500, 1000]
    ]);
    let jambs = json!([[6300, 1500, 1000], [6300, 2400, 1000]]);
    for (points, through, added) in [(outside, 8000, 1), (inside, 5000, 2), (jambs, 8000, 2)] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        run(
            &mut s,
            "survey.outline",
            json!({"sides":"6000;4500;6000;4500","diagonals":"1-3:7500;2-4:7501","misfit":"spread","height":2500}),
        );
        run(
            &mut s,
            "wall.edit",
            json!({"wall":[1,2,3,4],"layers":"panel 300 Ziegelmauerwerk"}),
        );
        ground_door(&mut s, 2);
        run(
            &mut s,
            "drawing.dimension",
            json!({"drawing":1,"points":points,"through":[through,2000,1000],"along":"straight"}),
        );
        let pending = |s: &mut Session| {
            page(s, 1)
                .notices
                .iter()
                .filter(|n| n.en.contains("measureview"))
                .map(|n| n.en.clone())
                .collect::<Vec<_>>()
        };
        if added == 1 {
            // One of the clicked corners moves 0.4 across on adding a thin layer.
            // Over the length of the wall the offset is still below half a mm.
            run(
                &mut s,
                "wall.edit",
                json!({"wall":2,"layers":"panel 300 Ziegelmauerwerk; panel 0.4 Holzfaser"}),
            );
        }
        let before = pending(&mut s);
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].contains("wall 2"), added == 2);
        if through == 5000 {
            run(
                &mut s,
                "wall.edit",
                json!({"wall":3,"layers":"panel 300 Ziegelmauerwerk; panel 160 Holzfaser"}),
            );
            assert!(
                !page(&mut s, 1)
                    .notices
                    .iter()
                    .any(|n| n.de.contains("Abstand vom Ende der Maßkette"))
            );
            run(&mut s, "edit.undo", json!({}));
        }
        let said = measure(&mut s, 1);
        assert_eq!(
            said.value["things"].as_array().unwrap().len(),
            added,
            "{said:?}"
        );
        assert!(!says(&said, "fehlen"), "{said:?}");
        assert!(pending(&mut s).is_empty());
        if points.as_array().unwrap().len() == 2 {
            run(
                &mut s,
                "wall.edit",
                json!({"wall":2,"end":[6000.2,4500.15]}),
            );
            run(&mut s, "wall.edit", json!({"wall":4,"start":[0,4500.15]}));
            let error = run_err(&mut s, "drawing.measure", json!({"drawing":1}));
            for id in [2, 4] {
                assert!(
                    format!("{error:?}").contains(&format!("Wand {id} hat eine automatische")),
                    "{error:?}"
                );
            }
            assert_eq!(own(&mut s, 1).len(), 3);
        }
    }
}
