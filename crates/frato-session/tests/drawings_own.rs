//! Dimensions, angles, diameters and heights that somebody puts on a plan by hand: their numbers are those of the model,
//! also after a part has moved, and what hangs on a part that is gone waits for it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use frato_command::{CommandHost, DrawnSheet, DrawnThing};
use frato_io_native::Package;
use frato_session::Session;
use serde_json::{Value, json};

#[test]
fn a_dimension_square_to_the_roof_keeps_measuring_its_depth() {
    let mut s = Session::new(Arc::new(frato_session::KernelGeometry));
    let roof = json!({"outline":[[0,0,2600],[8000,0,2600],[8000,5000,2600],[0,5000,2600]],
        "pitch":0.75_f64.atan(),"measure":"rafter","rafter_height":160,"rafter_width":80,"overhang":500});
    run(&mut s, "roof.create", roof);
    run(&mut s, "drawing.new", json!({"views":["right"]}));
    // At 3:4 the normal in the elevation is (-3,4)/5. Across 160 that is (-96,128).
    let dim = json!({"view":"right","points":[[1200,700,2925],[1200,604,3053]],
        "through":[-900,-900,-900],"along":"straight"});
    run(&mut s, "drawing.dimension", dim);
    // At a fixed station a plumb measurement must still give 200 / cos(pitch) = 250.
    let vertical = json!({"view":"right","points":[[1200,700,2925],[1200,700,3125]],
        "through":[1100,300,3300],"along":"straight"});
    run(&mut s, "drawing.dimension", vertical);
    let depth = |s: &mut Session| along(&page(s, 1), "own/1/");
    assert_eq!(depth(&mut s), ["160"]);
    run(&mut s, "roof.frame", json!({"roof":1,"rafter_height":200}));
    assert_eq!(depth(&mut s), ["200"]);
    assert_eq!(along(&page(&mut s, 1), "own/2/"), ["250"]);
    run(
        &mut s,
        "roof.edit",
        json!({"roof":1,"pitch":0.5_f64.atan()}),
    );
    assert_eq!(depth(&mut s), ["200"]);
}

/// The picture of a plan, once it is there.
fn page(session: &mut Session, id: u64) -> Arc<DrawnSheet> {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let state = session.drawing_sheet(id).unwrap();
        if !state.is_working {
            assert!(state.refused.is_none(), "{:?}", state.refused);
            return state.sheet.unwrap();
        }
        let last = state.sheet.map(|sheet| sheet.revision);
        assert!(
            Instant::now() < until,
            "still at work, last picture {last:?}"
        );
        session.wait_idle();
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// What is written of a thing and of what belongs to it, by its key.
fn texts(page: &DrawnSheet, of: &str) -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = BTreeMap::new();
    for own in &page.texts {
        let thing = &page.things[usize::try_from(own.thing.unwrap()).unwrap()];
        if thing.key == of || thing.key.starts_with(&format!("{of}/")) {
            let said = all.entry(thing.key.clone()).or_default();
            said.push_str(&own.text.text);
        }
    }
    all
}

fn list(own: &[(&str, &str)]) -> BTreeMap<String, String> {
    let own = own.iter();
    own.map(|(key, text)| ((*key).to_owned(), (*text).to_owned()))
        .collect()
}

/// What is written on a dimension line of the program, from left to right.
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

fn thing<'a>(page: &'a DrawnSheet, key: &str) -> Option<&'a DrawnThing> {
    page.things.iter().find(|thing| thing.key == key)
}

fn says(page: &DrawnSheet, german: &str) -> bool {
    page.notices.iter().any(|note| note.de.contains(german))
}

/// Four posts 60 wide with their left edges at 0, 625, 1250 and 1875 between a sill and a plate.
fn frame(session: &mut Session) -> ([u64; 4], Vec<u64>) {
    // A beam begins with its lower left edge at the points it is given.
    let posts = [0.0, 625.0, 1250.0, 1875.0]
        .map(|x| beam(session, [x, 0.0, 60.0], [x, 0.0, 2560.0], 60.0, 60.0));
    let rails = [0.0, 2560.0].map(|z| beam(session, [0.0, 0.0, z], [1935.0, 0.0, z], 60.0, 60.0));
    (posts, posts.into_iter().chain(rails).collect())
}

#[test]
fn plan_contents_gives_the_drawn_dimension_and_note_tip_after_model_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wall.frato");
    for (start, end, round, before, after) in [
        (4000, 4200, 1, "4000", "4200"),
        (4002, 4203, 5, "4000", "4205"),
    ] {
        let (mut session, _) = Fake::session();
        run(
            &mut session,
            "wall.create",
            json!({
                "start": [0, 0, 0], "end": [start, 0, 0], "height": 2600,
                "storey": "EG", "layers": "studs 160"
            }),
        );
        run(
            &mut session,
            "drawing.ground_plan",
            json!({"storey": "EG", "language": "en"}),
        );
        run(
            &mut session,
            "drawing.dimension",
            json!({
                "drawing": 1, "points": [[0, 0, 1000], [start, 0, 1000]],
                "through": [2000, 500, 1000], "along": "level", "round": round
            }),
        );
        run(
            &mut session,
            "drawing.note",
            json!({
                "drawing": 1, "at": [start, 0, 1000], "through": [3200, 1100, 1000],
                "text": "Wall end", "on": "view"
            }),
        );
        let check = |session: &mut Session, text: &str, tip: i32| {
            let response = run(
                session,
                "drawing.things",
                json!({"drawing": 1, "find": "own/"}),
            );
            let rows = response.value["things"].as_array().unwrap();
            let row = |key| rows.iter().find(|row| row["key"] == key).unwrap();
            // The span starts at zero; round to the nearest 5 where requested.
            assert_eq!(row("own/1")["values"]["numbers"], json!([text]));
            assert_eq!(row("own/1/1/2")["text"], text);
            assert_eq!(row("own/2")["values"]["at"], json!([f64::from(tip), 0.0]));
            row("own/2")["points"][0][0].as_f64().unwrap()
        };
        let x = check(&mut session, before, start);
        run(
            &mut session,
            "wall.edit",
            json!({"wall": 1, "end": [end, 0, 0]}),
        );
        let moved = check(&mut session, after, end);
        // The plan is 1:50, so the first wall's 200 mm become 4 mm on the paper.
        assert!((moved - x - f64::from(end - start) / 50.0).abs() < 1e-6);
        run(&mut session, "edit.undo", json!({}));
        check(&mut session, before, start);
        run(&mut session, "edit.redo", json!({}));
        check(&mut session, after, end);
        run(&mut session, "file.save", json!({"path": path}));
        let (mut opened, _) = Fake::session();
        run(&mut opened, "file.open", json!({"path": path}));
        assert!((check(&mut opened, after, end) - moved).abs() < 1e-6);
    }
}

#[test]
fn a_chain_by_hand_has_the_numbers_of_the_model_wherever_the_parts_go() {
    // Seen from the front, and in a wall that stands somewhere and is turned by 23°.
    for (turn, view) in [(0.0_f64, "front"), (0.0, "wall"), (23.0, "wall")] {
        let (mut session, _) = Fake::session();
        let (posts, all) = frame(&mut session);
        let (sin, cos) = turn.to_radians().sin_cos();
        let turned = |x: f64, z: f64| [x * cos, x * sin, z];
        if turn != 0.0 {
            let turn = json!({"elements": all, "centre": [0, 0, 0], "about": "z",
                "angle": turn.to_radians()});
            run(&mut session, "modify.rotate", turn);
        }
        let new = json!({"elements": all, "views": [view], "paper": "a2"});
        run(&mut session, "drawing.new", new);
        let points = [0.0, 625.0, 1250.0, 1875.0].map(|x| turned(x, 60.0));
        let chain = json!({"points": points, "through": turned(900.0, -400.0), "view": "front",
            "show": "both"});
        let made = run(&mut session, "drawing.dimension", chain);
        assert_eq!(made.value["things"], json!(["own/1"]), "{made:?}");
        let what = format!("{view} {turn}");
        let before = page(&mut session, 1);
        // The running sum counts from the first point.
        let whole = [
            ("own/1/1", "0"),
            ("own/1/1/2", "625"),
            ("own/1/2", "625"),
            ("own/1/2/3", "625"),
            ("own/1/3", "1250"),
            ("own/1/3/4", "625"),
            ("own/1/4", "1875"),
        ];
        assert_eq!(texts(&before, "own/1"), list(&whole), "{what}");

        // The third post goes 40 to the right: 665 before it and 585 behind it.
        let [x, y, _] = turned(40.0, 0.0);
        let shift = json!({"elements": [posts[2]], "by": [x, y, 0]});
        run(&mut session, "modify.move", shift);
        let mut moved = whole;
        moved[3].1 = "665";
        moved[4].1 = "1290";
        moved[5].1 = "585";
        let after = page(&mut session, 1);
        assert_eq!(texts(&after, "own/1"), list(&moved), "{what}");

        // A missing post must not turn two 625 spans into one of 1250.
        run(&mut session, "edit.undo", json!({}));
        let gone = run(&mut session, "edit.delete", json!({"elements": [posts[2]]}));
        assert_eq!(
            texts(&page(&mut session, 1), "own/1"),
            list(&whole),
            "{what}"
        );
        assert!(
            gone.notes.iter().any(|n| n.en.contains("own/1")),
            "{gone:?}"
        );
        run(&mut session, "edit.undo", json!({}));
        // Delete all four together: no free point survives to keep the chain.
        let gone = run(&mut session, "edit.delete", json!({"elements":posts}));
        assert!(thing(&page(&mut session, 1), "own/1").is_none(), "{what}");
        assert!(
            gone.notes
                .iter()
                .any(|n| n.en.contains("own/1") && n.en.contains("removed") && !n.en.contains("→")),
            "{gone:?}"
        );
        run(&mut session, "edit.undo", json!({}));
        let again = page(&mut session, 1);
        assert_eq!(again.lines, before.lines, "{what}");
        assert_eq!(again.texts, before.texts, "{what}");
        assert_eq!(again.notices, before.notices, "{what}");
    }
}

#[test]
fn a_dropped_station_rests_but_a_free_station_still_measures() {
    for dropped in [true, false] {
        let (mut s, _) = Fake::session();
        for x in (0..6).map(|i| f64::from(i * 1000)) {
            beam(&mut s, [x, 0., 0.], [x, 3000., 0.], 80., 200.);
        }
        run(
            &mut s,
            "drawing.new",
            json!({"elements":[1,2,3,4,5,6],"views":["top","front"]}),
        );
        let chain = "top/chain/below";
        let (key, before, after): (_, &[_], &[_]) = if dropped {
            // The left edge is 40 before the axis. Count from that edge.
            run(
                &mut s,
                "drawing.chain",
                json!({"drawing":1,"chain":chain,"drop":[[1960,1500,200]]}),
            );
            let kept = &["40", "1040", "3040", "4040", "5040"];
            (chain, kept, kept)
        } else {
            run(
                &mut s,
                "drawing.dimension",
                json!({"view":"top",
                "points":[[0,1500,200],[2000,1500,200],[5000,1500,200]],
                "through":[0,-900,200],"along":"level"}),
            );
            ("own/1", &["2000", "3000"], &["1000", "4000"])
        };
        let gone = run(&mut s, "edit.delete", json!({"elements":[3]}));
        assert_eq!(along(&page(&mut s, 1), key), before);
        let moved = run(
            &mut s,
            "modify.move",
            json!({"elements":[1,2,4,5,6],"by":[1000,0,0]}),
        );
        assert_eq!(along(&page(&mut s, 1), key), after);
        for (out, numbers) in [(gone, "2000 / 3000"), (moved, "2000 / 3000 → 1000 / 4000")] {
            let notices: Vec<_> = out
                .notes
                .iter()
                .filter(|n| n.en.contains("Plan 1"))
                .collect();
            if dropped {
                assert!(notices.is_empty(), "{out:?}");
            } else {
                assert_eq!(notices.len(), 1);
                assert!(notices[0].en.contains(numbers), "{out:?}");
            }
        }
    }
}

#[test]
fn one_notice_names_the_actual_numbers_when_several_dimensions_lose_a_hold() {
    let (mut s, _) = Fake::session();
    for x in [0.0, 11000.0] {
        beam(&mut s, [x, 0.0, 0.0], [x + 100.0, 0.0, 0.0], 100.0, 100.0);
    }
    run(
        &mut s,
        "panel.create",
        json!({"origin":[6200,-50,0],"length":1300,"width":100,"thickness":18}),
    );
    run(&mut s, "drawing.new", json!({"views":["top"]}));
    for y in [-500, -900, -1300, -1700] {
        run(
            &mut s,
            "drawing.dimension",
            json!({"view":"top","points":[[0,0,0],[7000,0,0],[11000,0,0]],"through":[0,y,0],"along":"level"}),
        );
    }
    let check = |out: frato_command::Outcome, numbers: &str| {
        let notes: Vec<_> = out
            .notes
            .iter()
            .filter(|n| n.en.contains("Plan 1"))
            .collect();
        assert_eq!(notes.len(), 1, "{out:?}");
        assert!(notes[0].en.contains("+1 on plan 1") && !notes[0].en.contains("→"));
        assert!(notes[0].de.contains("+1 auf Plan 1") && !notes[0].de.contains("→"));
        for text in [&notes[0].en, &notes[0].de] {
            assert!(
                text.contains("own/1") && text.contains(numbers) && text.contains("+1"),
                "{text}"
            );
        }
    };
    // A real end moves by 100. The paper now says 4100, though the saved label still says 4000.
    let moved = run(
        &mut s,
        "modify.move",
        json!({"elements":[2],"by":[100,0,0]}),
    );
    assert!(!moved.notes.iter().any(|n| n.en.contains("Plan 1")));
    let short = run(
        &mut s,
        "modify.stretch",
        json!({"elements":[3],"way":"length","end":"end","change":-200}),
    );
    assert!(!short.notes.iter().any(|n| n.en.contains("Plan 1")));
    assert_eq!(along(&page(&mut s, 1), "own/1/"), ["7000", "4100"]);
    let gone = run(&mut s, "edit.delete", json!({"elements":[3]}));
    check(gone, "7000 / 4100");
    for id in ["edit.undo", "edit.redo"] {
        assert!(
            !run(&mut s, id, json!({}))
                .notes
                .iter()
                .any(|n| n.en.contains("Plan 1"))
        );
    }
}

#[test]
fn a_notice_reads_the_same_numbers_as_the_plan_without_drawing_it() {
    // When 900 is cut off the upper beam the point at x = 1903.4 loses its hold, not its
    // position. The hypotenuse is sqrt(1903.4² + 1672.8²) = 2534.007, the slope atan(1672.8/1903.4).
    let tip = [1903.4, 0., 1672.8];
    let axis = json!([[0, 0, 0], tip]);
    for (i, step) in [0.1, 5.].into_iter().enumerate() {
        let (mut s, _) = Fake::session();
        beam(&mut s, [0.; 3], [1000., 0., 0.], 100., 100.);
        let upper = beam(&mut s, [0., 0., 1600.], [2500., 0., 1600.], 100., 200.);
        run(
            &mut s,
            "drawing.new",
            json!({"views":["front"],"paper":"a2","language":"en"}),
        );
        run(&mut s, "drawing.edit", json!({"round":step}));
        for (kind, expected) in [
            ("level", ["1903.4", "1905"]),
            ("upright", ["1672.8", "1675"]),
            ("straight", ["2534", "2535"]),
            ("square", ["1672.8", "1675"]),
            ("height", ["+1.6728", "+1.67⁵"]),
            ("angle", ["41.3°"; 2]),
        ] {
            let (command, mut args) = match kind {
                "angle" => (
                    "drawing.angle",
                    json!({"points":axis,"through":[800,0,200]}),
                ),
                "height" => ("drawing.level", json!({"at":tip,"through":[3200,0,1672.8]})),
                along => {
                    let points = if along == "square" {
                        json!([[0, 0, 0], [1000, 0, 0], tip])
                    } else {
                        axis.clone()
                    };
                    (
                        "drawing.dimension",
                        json!({"along":along,"points":points,"through":[-600,0,2500]}),
                    )
                }
            };
            args["view"] = json!("front");
            args["before"] = json!("about");
            args["after"] = json!("clear");
            let made = run(&mut s, command, args);
            let key = made.value["things"][0].as_str().unwrap();
            let shown = |s: &mut Session| {
                let out = run(s, "drawing.things", json!({"drawing":1,"find":key}));
                let things = out.value["things"].as_array().unwrap();
                let labels: Vec<_> = things
                    .iter()
                    .filter_map(|row| row["text"].as_str())
                    .filter(|text| !text.is_empty())
                    .collect();
                assert_eq!(
                    labels,
                    [format!("about {} clear", expected[i])],
                    "{kind}, {step}"
                );
                labels.join(" / ")
            };
            let before = shown(&mut s);
            let shortened = run(
                &mut s,
                "modify.length",
                json!({"elements":[upper],"end":"end","by":-900}),
            );
            let after = shown(&mut s);
            assert_eq!(before, after);
            let pair = format!("{key}: {before} (a point no longer lies on the timber)");
            assert!(
                shortened.notes.iter().any(|note| note.en.contains(&pair)),
                "{pair}: {:?}",
                shortened.notes
            );
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

#[test]
fn stations_on_the_plan_follow_the_material_or_stay_put_through_undo_and_files() {
    // At 7000 there are 500 mm to the nearer end. Taking 200 off it must not drag the point
    // back to 6800. Moving it bodily by 200 gives 7200 and 11000 - 7200 = 3800.
    let same = ["7000", "4000"];
    let moved = ["7200", "3800"];
    for (part, grid) in [
        ("sheet", false),
        ("beam", false),
        ("sheet", true),
        ("post", true),
    ] {
        let (mut s, _) = Fake::session();
        if grid {
            run(
                &mut s,
                "aid.grid",
                json!({"x_distances":"7000;4000","y_distances":"3000"}),
            );
        }
        for x in [0.0, 11000.0] {
            beam(&mut s, [x, 0., 0.], [x + 100., 0., 0.], 100., 100.);
        }
        let id = match part {
            "sheet" => made(
                &run(
                    &mut s,
                    "panel.create",
                    json!({"origin":[6200,-50,0],"length":1300,"width":100,"thickness":18}),
                ),
                "element",
            ),
            "beam" => beam(&mut s, [6200., 0., 0.], [7500., 0., 0.], 100., 100.),
            _ => beam(&mut s, [7000., 0., 0.], [7000., 0., 1500.], 100., 100.),
        };
        run(&mut s, "drawing.new", json!({"views":["top"]}));
        let out = run(
            &mut s,
            "drawing.dimension",
            json!({"view":"top","along":"level","through":[0,-500,0],"points":[[0,0,0],[7000,0,0],[11000,0,0]]}),
        );
        if grid {
            let word = if part == "post" { "2: #3" } else { "2: free" };
            assert!(
                out.notes
                    .iter()
                    .any(|n| n.en.contains("grid") && n.en.contains(word)),
                "{out:?}"
            );
        }
        let fixed = grid && part == "sheet";
        let cut = if part == "post" {
            json!({"point":[7000,0,1200],"normal":[0,0,1]})
        } else {
            json!({"point":[7300,0,0],"normal":[1,0,0]})
        };
        let shown = |s: &mut Session| along(&page(s, 1), "own/1/");
        for (command, args, want) in [
            (
                "modify.stretch",
                json!({"elements":[id],"way":"length","end":"end","change":-200}),
                same,
            ),
            (
                "joint.plane_cut",
                json!({"elements":[id],"point":cut["point"],"normal":cut["normal"],"keep":[6200,0,0]}),
                same,
            ),
            (
                "modify.move",
                json!({"elements":[id],"by":[200,0,0]}),
                if fixed { same } else { moved },
            ),
            ("edit.delete", json!({"elements":[id]}), same),
        ] {
            let case = format!("{part} grid={grid}: {command}");
            assert_eq!(shown(&mut s), same, "{case}");
            let out = run(&mut s, command, args);
            assert_eq!(shown(&mut s), want, "{case}: {out:?}");
            assert_eq!(
                out.notes.iter().any(|n| n.en.contains("own/1")),
                command == "edit.delete" && !fixed,
                "{case}: {out:?}"
            );
            let dir = tempfile::tempdir().unwrap();
            let file = json!({"path":dir.path().join("stations.frato")});
            run(&mut s, "file.save", file.clone());
            let (mut opened, _) = Fake::session();
            run(&mut opened, "file.open", file);
            assert_eq!(shown(&mut opened), want, "{case}: reopened");
            run(&mut s, "edit.undo", json!({}));
            assert_eq!(shown(&mut s), same, "{case}: undone");
        }
    }
}

#[test]
fn lengths_angles_diameters_and_heights_are_those_of_the_parts() {
    let (mut session, _) = Fake::session();
    // A rafter that rises by 35° over 3000, and a post up to 2860 over zero with a hole of 14 through it.
    let rise = 3000.0 * 35.0_f64.to_radians().tan();
    let rafter = beam(&mut session, [0.0; 3], [3000.0, 0.0, rise], 80.0, 160.0);
    let post = beam(
        &mut session,
        [4950.0, 0.0, 0.0],
        [4950.0, 0.0, 2860.0],
        100.0,
        100.0,
    );
    let bore = json!({"elements": [post], "start": [5000, -100, 1000], "direction": [0, 1, 0],
        "diameter": 14, "depth": 300});
    run(&mut session, "joint.drill", bore);
    // The parts of these tests have no holes in their picture, so the hole is seen by its cross.
    let new = json!({"elements": [rafter, post], "views": ["front", "top"], "paper": "a2",
        "bores": true});
    run(&mut session, "drawing.new", new);

    let axis = json!([[0, 0, 0], [3000, 0, rise]]);
    let (above, right) = (json!([1000, 0, 2000]), json!([1000, 0, 300]));
    // One with a unit of its own says it, or 300 cm would be read as 300 mm.
    let cases: [(&str, Value, &str); 15] = [
        // 3000 / cos 35° = 3662.32.
        (
            "drawing.dimension",
            json!({"points": axis, "along": "straight", "through": above, "round": 0.1}),
            "3662,3",
        ),
        (
            "drawing.dimension",
            json!({"points": axis, "along": "level", "through": above, "before": "ca.", "unit": "cm"}),
            "ca. 300 cm",
        ),
        // 3000 · tan 35° = 2100.62.
        (
            "drawing.dimension",
            json!({"points": axis, "along": "upright", "through": [-500, 0, 0], "after": "(Bau)"}),
            "2100,6 (Bau)",
        ),
        // The thickness, square to the lower edge: the axis of the beam is its lower edge.
        (
            "drawing.dimension",
            json!({"points": thickness(), "along": "square", "through": right}),
            "160",
        ),
        (
            "drawing.angle",
            json!({"points": axis, "through": [1000, 0, 300]}),
            "35°",
        ),
        (
            "drawing.angle",
            json!({"points": axis, "against": "plumb", "through": [500, 0, 1000]}),
            "55°",
        ),
        // On the other side of the tip it is what is missing to 180°.
        (
            "drawing.angle",
            json!({"points": axis, "through": [-500, 0, 1000]}),
            "145°",
        ),
        // Between the rafter and the post, which stands upright: 90° − 35°.
        (
            "drawing.angle",
            json!({"points": [[0, 0, 0], [3000, 0, rise], [5000, 0, 0], [5000, 0, 2860]],
                "through": [4800, 0, 2900]}),
            "55°",
        ),
        // From the top of the post over its foot to the start of the rafter.
        (
            "drawing.angle",
            json!({"points": [[5000, 0, 2860], [5000, 0, 0], [0, 0, 0]], "through": [4500, 0, 500]}),
            "90°",
        ),
        (
            "drawing.diameter",
            json!({"at": [5000, 0, 1000], "through": [5300, 0, 1200]}),
            "Ø14",
        ),
        (
            "drawing.diameter",
            json!({"at": [5007, 0, 1000], "through": [5300, 0, 900], "kind": "radius"}),
            "R7",
        ),
        (
            "drawing.diameter",
            json!({"at": [5000, 0, 1000], "through": [4700, 0, 900], "unit": "cm"}),
            "Ø1,4 cm",
        ),
        (
            "drawing.level",
            json!({"at": [5000, 0, 2860], "through": [5400, 0, 2600], "unit": "mm"}),
            "+2860 mm",
        ),
        (
            "drawing.level",
            json!({"at": [5000, 0, 2860], "through": [5400, 0, 2860]}),
            "+2,86",
        ),
        (
            "drawing.level",
            json!({"at": [5000, 0, 0], "through": [5400, 0, 0], "before": "OK"}),
            "OK ±0,00",
        ),
    ];
    for (at, (id, mut params, wanted)) in cases.into_iter().enumerate() {
        params["view"] = json!("front");
        run(&mut session, id, params.clone());
        let own = texts(&page(&mut session, 1), &format!("own/{}", at + 1));
        let own: Vec<String> = own.into_values().collect();
        assert_eq!(own, [wanted], "{id} {params}");
    }

    // What cannot be measured is refused and leaves the plan as it was.
    let seen = page(&mut session, 1);
    let front = json!("front");
    let refused = [
        (
            "drawing.dimension",
            json!({"points": [[0, 0, 0], [0, 0, 500]], "along": "level", "through": above, "view": front}),
        ),
        (
            "drawing.dimension",
            json!({"points": [[0, 0, 0]], "through": above, "view": front}),
        ),
        (
            "drawing.dimension",
            json!({"points": axis, "through": above, "view": "Nirgends"}),
        ),
        (
            "drawing.dimension",
            json!({"points": axis, "through": above}),
        ),
        (
            "drawing.dimension",
            json!({"points": axis, "through": above, "view": front, "round": 7}),
        ),
        (
            "drawing.angle",
            json!({"points": [[0, 0, 0], [500, 0, 0]], "through": above, "view": front}),
        ),
        (
            "drawing.diameter",
            json!({"at": [5000, 0, 2000], "through": above, "view": front}),
        ),
        (
            "drawing.level",
            json!({"at": [0, 0, 0], "through": above, "view": "top"}),
        ),
        ("drawing.set", json!({"things": ["own/1"], "value": "3700"})),
        (
            "drawing.set",
            json!({"things": ["front/overall/width"], "before": "ca."}),
        ),
        ("drawing.remove", json!({"things": ["front/overall/width"]})),
    ];
    for (id, params) in refused {
        run_err(&mut session, id, params);
    }
    assert_eq!(page(&mut session, 1).texts, seen.texts);
}

/// Two points on the lower edge of the rafter of 160 and one straight across on its upper edge.
fn thickness() -> Value {
    let (sin, cos) = 35.0_f64.to_radians().sin_cos();
    let at = |along: f64, aside: f64| [along * cos - aside * sin, 0.0, along * sin + aside * cos];
    json!([at(500.0, 0.0), at(1500.0, 0.0), at(500.0, 160.0)])
}

#[test]
fn rounded_numbers_never_say_more_than_the_model() {
    let (mut session, _) = Fake::session();
    let all = [0.0, 623.0, 1247.0]
        .map(|x| beam(&mut session, [x, 0.0, 0.0], [x, 0.0, 2000.0], 60.0, 60.0));
    run(
        &mut session,
        "drawing.new",
        json!({"elements": all, "views": ["front"]}),
    );
    let points = json!([[0, 0, 0], [623, 0, 0], [1247, 0, 0]]);
    let mut put = |params: Value| {
        let mut all = json!({"points": points, "through": [600, 0, -500]});
        all.as_object_mut()
            .unwrap()
            .extend(params.as_object().unwrap().clone());
        run(&mut session, "drawing.dimension", all);
    };
    put(json!({}));
    put(json!({"round": 5}));
    put(json!({"round": 5, "kind": "overall"}));
    let shown = |session: &mut Session, id: u64| -> Vec<String> {
        let all = texts(&page(session, 1), &format!("own/{id}"));
        all.into_values().collect()
    };
    assert_eq!(shown(&mut session, 1), ["623", "624"]);
    // 623 and 624 are both closest to 625, and 1247 to 1245.
    assert_eq!(shown(&mut session, 2), ["625", "625"]);
    assert_eq!(shown(&mut session, 3), ["1245"]);

    // The rule of the plan counts where nothing else is said, also for the dimensions of the program.
    run(
        &mut session,
        "drawing.edit",
        json!({"round": 10, "unit": "cm"}),
    );
    assert_eq!(shown(&mut session, 1), ["62", "62"]);
    assert_eq!(shown(&mut session, 3), ["124,5"]);
    // What has the unit of the plan does not say it, what has another one does.
    for (unit, wanted) in [("cm", "62"), ("mm", "620 mm")] {
        let own = json!({"things": ["own/1"], "unit": unit});
        run(&mut session, "drawing.set", own);
        assert_eq!(shown(&mut session, 1), [wanted, wanted]);
    }
    // 1307 over everything.
    let whole = texts(&page(&mut session, 1), "front/overall/width");
    assert_eq!(whole.into_values().collect::<Vec<_>>(), ["131"]);

    // The posts of a hall at 622.49, 622.51 and 622.49 from each other are equal enough for one value, but rounded to 5
    // each says another one, and three times 620 is not there.
    let (mut session, _) = Fake::session();
    for (x, y) in [0.0, 2000.0]
        .into_iter()
        .flat_map(|y| [0.0, 622.49, 1245.0, 1867.49].map(|x| (x, y)))
    {
        beam(&mut session, [x, y, 0.0], [x, y, 2500.0], 60.0, 60.0);
    }
    run(&mut session, "drawing.new", json!({"paper": "a2"}));
    run(&mut session, "drawing.edit", json!({"round": 5}));
    let chain = along(&page(&mut session, 1), "front/length/below");
    assert_eq!(chain, ["620", "625", "620"]);
}

#[test]
fn a_square_dimension_keeps_its_direction_without_the_edge_that_it_goes_by() {
    let (mut session, _) = Fake::session();
    // The sill says along which way, and two more beams over it are measured to: 300 and 700 over its lower edge.
    let [sill, one, other] = [0.0, 300.0, 700.0]
        .map(|z| beam(&mut session, [0.0, 0.0, z], [2000.0, 0.0, z], 60.0, 60.0));
    let new = json!({"elements": [sill, one, other], "views": ["front"], "paper": "a3"});
    run(&mut session, "drawing.new", new);
    let put = json!({"points": [[0, 0, 0], [2000, 0, 0], [0, 0, 300], [0, 0, 700]], "along": "square",
        "through": [-400, 0, 0]});
    run(&mut session, "drawing.dimension", put);
    let shown = |session: &mut Session| -> Vec<String> {
        let all = texts(&page(session, 1), "own/1");
        all.into_values().collect()
    };
    let whole = ["300", "400"];
    assert_eq!(shown(&mut session), whole);
    // The last measured point and both points giving the direction must survive.
    let ids = |id: u64| json!({"elements": [id]});
    run(&mut session, "edit.delete", ids(other));
    assert_eq!(shown(&mut session), whole);
    run(&mut session, "edit.undo", json!({}));
    // Without the sill the way would go by the next two points, which nobody meant.
    run(&mut session, "edit.delete", ids(sill));
    assert_eq!(shown(&mut session), whole);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(shown(&mut session), whole);
}

#[test]
fn a_dimension_can_be_moved_changed_and_taken_off_and_comes_back_from_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("own.frato");
    let (mut session, _) = Fake::session();
    let (_, all) = frame(&mut session);
    run(
        &mut session,
        "drawing.new",
        json!({"elements": all, "views": ["front"], "paper": "a2"}),
    );
    run(&mut session, "drawing.edit", json!({"scale": 20}));
    let chain =
        json!({"points": [[0, 0, 60], [625, 0, 60], [1875, 0, 60]], "through": [900, 0, -400]});
    run(&mut session, "drawing.dimension", chain);

    // At 1:20 the line lies 400 / 20 = 20 mm below the parts, and stays there at 1:50.
    let below = |session: &mut Session| {
        let page = page(session, 1);
        let line = page.lines.iter().filter(|line| {
            let thing = &page.things[usize::try_from(line.thing.unwrap()).unwrap()];
            let level = (line.points[0][1] - line.points[1][1]).abs() < 1e-6;
            thing.key == "own/1" && level
        });
        let line = line.map(|line| line.points[0][1]).next().unwrap();
        page.views[0].low[1] - line
    };
    let is = |value: f64, wanted: f64| assert!((value - wanted).abs() < 0.01, "{value} {wanted}");
    is(below(&mut session), 20.0);
    run(&mut session, "drawing.edit", json!({"scale": 50}));
    is(below(&mut session), 20.0);
    // Moved it is the dimension itself that changes: nothing is left to reset.
    run(
        &mut session,
        "drawing.move",
        json!({"things": ["own/1"], "up": -5, "right": 3}),
    );
    is(below(&mut session), 25.0);
    let own = page(&mut session, 1);
    assert_eq!(thing(&own, "own/1").unwrap().moved, [0.0, 0.0]);

    // The second point goes to the third post, and the chain gets the second one in between again.
    run(
        &mut session,
        "drawing.set",
        json!({"things": ["own/1"], "point": 2, "to": [1250, 0, 60]}),
    );
    let shown = |session: &mut Session| texts(&page(session, 1), "own/1");
    assert_eq!(
        shown(&mut session),
        list(&[("own/1/1/2", "1250"), ("own/1/2/3", "625")])
    );
    run(
        &mut session,
        "drawing.chain",
        json!({"chain": "own/1", "add": [[625, 0, 60]]}),
    );
    let four = [
        ("own/1/1/4", "625"),
        ("own/1/2/3", "625"),
        ("own/1/2/4", "625"),
    ];
    assert_eq!(shown(&mut session), list(&four));
    run(
        &mut session,
        "drawing.chain",
        json!({"chain": "own/1", "drop": [[0, 0, 60]]}),
    );
    assert_eq!(shown(&mut session), list(&four[1..]));
    run(
        &mut session,
        "drawing.set",
        json!({"things": ["own/1"], "kind": "overall", "before": "ca."}),
    );
    assert_eq!(shown(&mut session), list(&[("own/1/3/4", "ca. 1250")]));

    run(&mut session, "file.save", json!({"path": path}));
    let before = page(&mut session, 1);
    let (mut other, _) = Fake::session();
    run(&mut other, "file.open", json!({"path": path}));
    assert_eq!(page(&mut other, 1).lines, before.lines);
    assert_eq!(page(&mut other, 1).texts, before.texts);

    // A number that was given once is not given again.
    run(&mut other, "drawing.remove", json!({"things": ["own/1"]}));
    assert!(thing(&page(&mut other, 1), "own/1").is_none());
    let next = json!({"points": [[0, 0, 60], [625, 0, 60]], "through": [900, 0, -400]});
    let made = run(&mut other, "drawing.dimension", next);
    assert_eq!(made.value["things"], json!(["own/2"]));
    run(&mut other, "edit.undo", json!({}));
    run(&mut other, "edit.undo", json!({}));
    assert_eq!(page(&mut other, 1).texts, before.texts);

    // What makes no sense in a file is left out and told, and the rest is there.
    let good = newest().load::<Value>(&path).unwrap().package.document;
    let mut bad = good.clone();
    let own = bad["drawings"]["plans"][0]["own"].as_array_mut().unwrap();
    let sound = own[0].clone();
    let with = |id: u64, name: &str, value: Value| {
        let mut own = sound.clone();
        own["id"] = json!(id);
        own[name] = value;
        own
    };
    // What a newer version writes stays as it is, also inside of what this one knows.
    let newer = json!({"id": 3, "kind": "cloud", "view": null, "corners": [[1, 2, 3]]});
    own[0]["text"]["colour"] = json!("red");
    own[0]["points"][0]["snap"] = json!({"to": "axis"});
    let first = own[0].clone();
    let mut far_point = sound["points"].clone();
    far_point[0]["number"] = json!(u64::MAX);
    own.extend([
        with(2, "off", json!(1e300)),
        with(4, "points", far_point),
        newer.clone(),
        sound.clone(),
        json!(7),
        json!({"id": 9, "kind": "level"}),
    ]);
    bad["drawings"]["plans"][0]["last_own"] = json!("many");
    let path = dir.path().join("bad.frato");
    newest().save(&path, &Package::new(bad)).unwrap();
    let opened = run(&mut other, "file.open", json!({"path": path}));
    let told = opened
        .notes
        .iter()
        .any(|note| note.de.contains("6 Einträge auf Plänen"));
    assert!(told, "{:?}", opened.notes);
    let seen = page(&mut other, 1);
    let shown = texts(&seen, "own");
    assert_eq!(shown, list(&[("own/1/3/4", "ca. 1250")]));
    assert!(says(&seen, "neueren Version"), "{:?}", seen.notices);
    let path = dir.path().join("again.frato");
    run(&mut other, "file.save", json!({"path": path}));
    let again = newest().load::<Value>(&path).unwrap().package.document;
    assert_eq!(
        again["drawings"]["plans"][0]["own"],
        json!([first, newer]),
        "what a newer version wrote"
    );

    // A list that is none is told as well, and after the last number there is no further one that a file could keep.
    for (name, value, notes) in [
        ("own", json!({"id": 1}), true),
        ("last_own", json!(100_000_000), false),
    ] {
        let mut odd = good.clone();
        odd["drawings"]["plans"][0][name] = value;
        let path = dir.path().join("odd.frato");
        newest().save(&path, &Package::new(odd)).unwrap();
        let opened = json!({"path": path, "discard": true});
        let opened = run(&mut other, "file.open", opened);
        let is_told = (opened.notes.iter()).any(|note| note.de.contains("Plänen"));
        assert_eq!(is_told, notes, "{name} {:?}", opened.notes);
        let next = json!({"points": [[0, 0, 60], [625, 0, 60]], "through": [900, 0, -400]});
        let made = other.execute("drawing.dimension", &next);
        assert_eq!(made.is_ok(), notes, "{name} {made:?}");
    }
}

#[test]
fn a_chain_of_the_program_loses_and_gets_places() {
    let (mut session, _) = Fake::session();
    // Two rows of posts are a hall. Its plan measures the posts by their axes.
    let (posts, _) = frame(&mut session);
    let behind = [0.0, 625.0, 1250.0, 1875.0].map(|x| {
        beam(
            &mut session,
            [x, 2000.0, 60.0],
            [x, 2000.0, 2560.0],
            60.0,
            60.0,
        )
    });
    // Lies at 300 to 500 between the first two.
    let block = beam(
        &mut session,
        [300.0, 0.0, 60.0],
        [500.0, 0.0, 60.0],
        60.0,
        60.0,
    );
    run(&mut session, "drawing.new", json!({"paper": "a2"}));
    const CHAIN: &str = "front/length/below-loose";
    let shown = |session: &mut Session| along(&page(session, 1), CHAIN);
    let change = |session: &mut Session, name: &str, point: [f64; 3]| {
        let params = json!({"drawing": 1, "chain": CHAIN, name: [point]});
        run(session, "drawing.chain", params)
    };
    // Three and more equal lengths in a row are one value.
    assert_eq!(shown(&mut session), ["3 × 625 = 1875"]);

    // The axis of the second post goes: 655 − 30 and 1280 − 655 become one.
    change(&mut session, "drop", [655.0, 0.0, 0.0]);
    assert_eq!(shown(&mut session), ["1250", "625"]);
    // It stays away when the hall gets longer by 200 and when the post itself moves by 40.
    let shift = |ids: &[u64], by: f64| json!({"elements": ids, "by": [by, 0, 0]});
    run(
        &mut session,
        "modify.move",
        shift(&[posts[3], behind[3]], 200.0),
    );
    assert_eq!(shown(&mut session), ["1250", "825"]);
    run(
        &mut session,
        "modify.move",
        shift(&[posts[1], behind[1]], 40.0),
    );
    assert_eq!(shown(&mut session), ["1250", "825"]);
    run(&mut session, "edit.undo", json!({}));

    // The left end of the block, 270 from the axis of the first post, goes with the block.
    change(&mut session, "add", [300.0, 0.0, 60.0]);
    assert_eq!(shown(&mut session), ["270", "980", "825"]);
    run(&mut session, "modify.move", shift(&[block], 10.0));
    assert_eq!(shown(&mut session), ["280", "970", "825"]);
    run(&mut session, "edit.delete", json!({"elements": [block]}));
    assert_eq!(shown(&mut session), ["280", "970", "825"]);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(shown(&mut session), ["280", "970", "825"]);

    // Both back to what the program draws. Another place is refused if it is there already.
    change(&mut session, "drop", [310.0, 0.0, 60.0]);
    // Who clicks 4 beside it gets the very place that was taken out.
    change(&mut session, "add", [651.0, 0.0, 0.0]);
    assert_eq!(shown(&mut session), ["625", "625", "825"]);
    let twice = json!({"drawing": 1, "chain": CHAIN, "add": [[655, 0, 0]]});
    assert!(session.execute("drawing.chain", &twice).is_err());
}

#[test]
fn dimensions_by_hand_belong_to_their_view_also_in_further_ones_pieces_and_details() {
    let (mut session, _) = Fake::session();
    let (posts, all) = frame(&mut session);
    let new = json!({"elements": all, "views": ["front"], "paper": "a1"});
    run(&mut session, "drawing.new", new);
    let mut add = |params: Value| {
        let made = run(&mut session, "drawing.view_add", params);
        made.value["view"].as_str().unwrap().to_owned()
    };
    // The plan is as large as the paper allows, so what comes now stands partly beside it, with its numbers.
    // A view of two posts, and the foot of the second post of all, which stands at 625 to 685.
    let further = add(json!({"view": "front", "elements": [posts[1], posts[2]]}));
    let detail = add(json!({"view": "detail", "of": "front", "scale": 5,
        "from": [500, 0, 0], "to": [800, 0, 200]}));
    assert!(further.starts_with("s2/"), "{further}");
    let piece =
        |from: f64| json!({"view": "front", "from": [from, 0, -100], "to": [1500, 0, 3000]});
    run(&mut session, "drawing.view_edit", piece(500.0));

    // From the left edges of the posts, across one post, and to the right edge of the third at 1250 + 60.
    let chain = |view: &str, [from, to]: [f64; 2], height: f64, line: f64| {
        json!({"view": view,
        "points": [[from, 0, height], [to, 0, height]], "through": [650, 0, line]})
    };
    for (index, chain) in [
        chain(&further, [625.0, 1250.0], 60.0, -400.0),
        chain(&detail, [625.0, 685.0], 100.0, 150.0),
        chain("front", [625.0, 1310.0], 60.0, -400.0),
    ]
    .into_iter()
    .enumerate()
    {
        let made = run(&mut session, "drawing.dimension", chain);
        let key = format!("own/{}", index + 1);
        assert_eq!(made.value["things"], json!([key]), "{made:?}");
    }
    let written = |page: &DrawnSheet| {
        ["own/1", "own/2", "own/3"].map(|own| {
            let own = texts(page, own).into_values();
            own.collect::<Vec<_>>().join(" ")
        })
    };
    let before = page(&mut session, 1);
    assert_eq!(
        written(&before),
        ["625", "60", "685"],
        "{:?}",
        before.notices
    );
    // Each stands in its own view.
    for (own, view) in [
        ("own/1", &*further),
        ("own/2", &*detail),
        ("own/3", "front"),
    ] {
        let within = thing(&before, own).unwrap().within.unwrap();
        assert_eq!(before.things[usize::try_from(within).unwrap()].key, view);
    }

    // The second post goes 40 to the right, and the detail with it.
    let shift = json!({"elements": [posts[1]], "by": [40, 0, 0]});
    run(&mut session, "modify.move", shift);
    assert_eq!(written(&page(&mut session, 1)), ["585", "60", "645"]);

    // It is no longer in the piece, so the dimension there rests. A new one cannot reach out either.
    let is_beside = "außerhalb des Ausschnitts, den die Ansicht zeigt";
    run(&mut session, "drawing.view_edit", piece(900.0));
    let cut = page(&mut session, 1);
    assert_eq!(written(&cut), ["585", "60", ""]);
    assert!(says(&cut, is_beside), "{:?}", cut.notices);
    let again = chain("front", [665.0, 1310.0], 60.0, -400.0);
    run_err(&mut session, "drawing.dimension", again);
    run(&mut session, "drawing.view_edit", piece(500.0));
    let whole = page(&mut session, 1);
    assert_eq!(written(&whole), ["585", "60", "645"]);
    assert!(!says(&whole, is_beside));
}

#[test]
fn dimensions_hold_on_their_hole_when_one_before_it_goes() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    beam(s, [0.0; 3], [0.0, 0.0, 3000.0], 120.0, 120.0);
    for z in [500, 1000, 1700, 2600] {
        let bore =
            json!({"elements": [1], "start": [0, -60, z], "direction": [0, 1, 0], "diameter": 14});
        run(s, "joint.drill", bore);
    }
    run(s, "drawing.new", json!({"views": ["front"], "bores": true}));
    const CHAIN: &str = "front/chain/left";
    let own = json!({"points": [[0, 0, 1000], [0, 0, 2600]], "along": "upright",
        "through": [500, 0, 1500], "view": "front"});
    run(s, "drawing.dimension", own);
    let drop = json!({"drawing": 1, "chain": CHAIN, "drop": [[0, 0, 1700]]});
    run(s, "drawing.chain", drop);
    let measured = |s: &mut Session| {
        let drawn = page(s, 1);
        let own = [CHAIN, "own/1"].map(|key| texts(&drawn, key).into_values().collect::<Vec<_>>());
        own.map(|mut own| {
            own.sort();
            own.join(" ")
        })
    };
    // The line counts from the foot, and by hand it goes from the hole at 1000 to the one at 2600.
    assert_eq!(measured(s), ["0 1000 2600 3000 500", "1600"]);
    run(s, "joint.delete", json!({"joint": 1}));
    assert_eq!(measured(s), ["0 1000 2600 3000", "1600"]);

    // Four bolts of one joint at 100 to 400 through two timbers of 2000, and the third and the fourth hole of the front one
    // measured to its end: 1700 and 1600.
    let row = || {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        for y in [0.0, 100.0] {
            beam(s, [0.0, y, 0.0], [2000.0, y, 0.0], 100.0, 200.0);
        }
        let bolts = json!({"start": [100, 0, 100], "direction": [0, 1, 0], "diameter": 12, "count": 4, "spacing": 100});
        run(s, "fastener.create", bolts);
        let plan = json!({"views": ["truss"], "paper": "a2", "bores": true});
        run(s, "drawing.new", plan);
        for x in [300, 400] {
            let own = json!({"points": [[x, 0, 100], [2000, 0, 100]], "along": "level",
                "through": [1000, 0, 300 + x], "view": "front"});
            run(s, "drawing.dimension", own);
        }
        session
    };
    let measured = |s: &mut Session| {
        let drawn = page(s, 1);
        let own =
            ["own/1", "own/2"].map(|key| texts(&drawn, key).into_values().collect::<String>());
        (own, says(&drawn, "von Hand"))
    };
    let both = ["1700", "1600"].map(str::to_owned);
    let first = ["1700", ""].map(str::to_owned);
    // The front timber begins at 150 now, and the first bolt passes it. Or the row has only three bolts.
    let shorter = json!({"elements": [1], "end": "start", "length": 1850});
    let fewer = json!({"joint": 1, "params": {"count": 3}});
    for (id, params, wanted, is_told) in [
        ("modify.length", shorter, &both, false),
        ("joint.edit", fewer, &first, true),
    ] {
        let mut session = row();
        let s = &mut session;
        assert_eq!(measured(s), (both.clone(), false), "{id}");
        run(s, id, params);
        assert_eq!(measured(s), (wanted.clone(), is_told), "{id}");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.frato");
        run(s, "file.save", json!({"path": path}));
        run(s, "file.open", json!({"path": path}));
        assert_eq!(measured(s), (wanted.clone(), is_told), "{id}: opened");

        // A file that only counts the holes says of none for sure which one it is.
        let mut old = newest().load::<Value>(&path).unwrap().package.document;
        for own in old["drawings"]["plans"][0]["own"].as_array_mut().unwrap() {
            let hole = own["points"][0]["hole"].as_object_mut().unwrap();
            hole.remove("role").unwrap();
            hole.insert("number".to_owned(), json!(1));
        }
        newest().save(&path, &Package::new(old)).unwrap();
        run(s, "file.open", json!({"path": path}));
        assert_eq!(measured(s), (Default::default(), true), "{id}: counted");
    }
}

#[test]
fn what_is_done_by_hand_stays_with_its_own_bolt() {
    type Step = (&'static str, Value);
    struct Case {
        name: &'static str,
        draw: Vec<Step>,
        /// The value that is hidden, and where it stands on its line.
        hidden: (&'static str, &'static str),
        /// The two points of a dimension by hand, and its number.
        points: [[i32; 3]; 2],
        length: &'static str,
        change: Step,
        /// What is hidden then, with what is written there, and the dimension. Nothing if it sleeps.
        after: (&'static str, &'static str, &'static str),
    }
    let post = |y: i32, from: i32, to: i32| {
        let own = json!({"start": [0, y, from], "end": [0, y, to], "width": 120, "height": 120});
        ("beam.create", own)
    };
    let edit = |params: Value| ("joint.edit", json!({"joint": 1, "params": params}));
    let row = |start: [i32; 3], more: Value| {
        let mut own = json!({"kind": "bolt", "start": start, "direction": [0, 1, 0], "along": [0, 0, 1], "diameter": 12});
        let more = more.as_object().unwrap().clone();
        own.as_object_mut().unwrap().extend(more);
        ("fastener.create", own)
    };
    // At 500, 1200 and 1900. The hole on line n is 4 × n + 1, those of the second row begin with 4 × 500 + 1.
    let three = || row([60, -60, 500], json!({"count": 3, "spacing": 700}));
    let second = ("front/chain/left/e1j1.5", "1200");
    let upright = |z: i32, to: i32| [[60, 0, z], [60, 0, to]];
    let foot = json!({"elements": [1], "end": "start", "length": 2000});
    let cases = [
        Case {
            name: "a recess for the head",
            draw: vec![post(0, 0, 3000), three()],
            hidden: second,
            points: upright(1200, 3000),
            length: "1800",
            change: edit(json!({"head_depth": 20, "head_diameter": 60})),
            after: (second.0, second.1, "1800"),
        },
        Case {
            name: "screws",
            draw: vec![post(0, 0, 3000), post(120, 0, 3000), three()],
            hidden: ("front/chain/left/e1j1.9", "1900"),
            points: upright(1200, 3000),
            length: "1800",
            change: edit(json!({"kind": "screw"})),
            after: ("front/chain/left/e1j1.9", "1900", "1800"),
        },
        // It begins at 1000 then, and the first bolt passes it.
        Case {
            name: "a shorter post",
            draw: vec![post(0, 0, 3000), three()],
            hidden: second,
            points: upright(1200, 3000),
            length: "1800",
            change: ("modify.length", foot),
            after: ("front/chain/left/e1j1.5", "200", "1800"),
        },
        // Two rows at 20 and 100 of its width of 120.
        Case {
            name: "one more in each row",
            draw: vec![
                post(0, 0, 3000),
                row(
                    [20, -60, 500],
                    json!({"count": 2, "spacing": 500, "rows": 2, "row_spacing": 80}),
                ),
            ],
            hidden: ("front/chain/below/e1j1.2001", "100"),
            points: [[100, 0, 500], [100, 0, 3000]],
            length: "2500",
            change: edit(json!({"count": 3})),
            after: ("front/chain/below/e1j1.2001", "100", "2500"),
        },
        // The second post begins 1000 lower. Only the first bolt meets the first one, at 2000, and then only the second one, at 800.
        // The hole that the value and the dimension belong to is gone, so both sleep instead of going to the second bolt.
        Case {
            name: "the other bolt",
            draw: vec![
                post(0, 0, 2200),
                post(120, -1000, 4000),
                row([60, -60, 2000], json!({"count": 2, "spacing": 1500})),
            ],
            hidden: ("front/chain/left/e1j1", "3000"),
            points: upright(2000, 2200),
            length: "200",
            change: edit(json!({"start": [60, -200, -700]})),
            after: ("", "", ""),
        },
    ];
    for case in cases {
        let name = case.name;
        let (mut session, _) = Fake::session();
        let s = &mut session;
        for (id, params) in case.draw {
            run(s, id, params);
        }
        run(s, "drawing.new", json!({"views": ["front"], "bores": true}));
        let written = |s: &mut Session, key: &str| {
            let drawn = page(s, 1);
            let all = texts(&drawn, "front/chain");
            let own = all.get(key).cloned();
            own.unwrap_or_else(|| panic!("{name}: {key} is not among {all:?}"))
        };
        assert_eq!(written(s, case.hidden.0), case.hidden.1, "{name}");
        let own = json!({"points": case.points, "along": "upright", "through": [600, 0, 1500], "view": "front"});
        run(s, "drawing.dimension", own);
        run(s, "drawing.hide", json!({"things": [case.hidden.0]}));
        let seen = |s: &mut Session| {
            let drawn = page(s, 1);
            let hidden = drawn.things.iter().filter(|own| own.is_hidden);
            let hidden: Vec<String> = hidden.map(|own| own.key.clone()).collect();
            let own: String = texts(&drawn, "own/1").into_values().collect();
            let told =
                ["1 Änderung von Hand", "ein Maß von Hand hängt"].map(|what| says(&drawn, what));
            (hidden, own, told)
        };
        let whole = |key: &str, length: &str| {
            let hidden = Some(key.to_owned()).filter(|key| !key.is_empty());
            let is_told = [key, length].map(str::is_empty);
            (Vec::from_iter(hidden), length.to_owned(), is_told)
        };
        let before = whole(case.hidden.0, case.length);
        assert_eq!(seen(s), before, "{name}");
        let (id, params) = case.change;
        run(s, id, params);
        let (key, text, length) = case.after;
        assert_eq!(seen(s), whole(key, length), "{name}");
        if !key.is_empty() {
            run(s, "drawing.show", json!({"things": [key]}));
            assert_eq!(written(s, key), text, "{name}");
            run(s, "edit.undo", json!({}));
        }
        run(s, "edit.undo", json!({}));
        assert_eq!(seen(s), before, "{name}: undone");
    }
}

/// Three posts behind a rail and a bolt through the rail and each. The bolt of the first post is longer, so the other two have a
/// label of their own, which goes by the second one. Then all three are of different lengths.
#[test]
fn a_label_that_is_hidden_stays_with_its_own_bolts() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    beam(s, [-500.0, 0.0, 1000.0], [2500.0, 0.0, 1000.0], 80.0, 160.0);
    let posts = [(0.0, 200.0), (1000.0, 160.0), (2000.0, 160.0)].map(|(x, depth)| {
        let y = 40.0 + depth / 2.0;
        beam(s, [x, y, 0.0], [x, y, 2000.0], 120.0, depth)
    });
    let row = json!({"kind": "bolt", "start": [60, -40, 1000], "direction": [0, 1, 0], "along": [1, 0, 0], "diameter": 16,
        "count": 3, "spacing": 1000});
    run(s, "fastener.create", row);
    run(s, "drawing.new", json!({"views": ["front"], "paper": "a2"}));
    let labels = |s: &mut Session| -> Vec<(String, bool)> {
        let drawn = page(s, 1);
        let own = drawn.things.iter();
        let own = own.filter(|own| own.key.starts_with("front/fastening/"));
        let mut own: Vec<_> = own.map(|own| (own.key.clone(), own.is_hidden)).collect();
        own.sort();
        own
    };
    let [first, second, third] =
        ["bolt", "bolt.2", "bolt.3"].map(|own| format!("front/fastening/j1/{own}"));
    let both = page(s, 1);
    let both = texts(&both, &second).into_values().collect::<String>();
    assert!(both.starts_with("2× M16×"), "{both}");
    run(s, "drawing.hide", json!({"things": [first]}));
    let two = [(first.clone(), true), (second.clone(), false)];
    assert_eq!(labels(s), two);
    for (post, depth) in [(posts[0], 160), (posts[1], 200)] {
        let section = json!({"elements": [post], "width": 120, "height": depth});
        run(s, "modify.section", section);
    }
    assert_eq!(labels(s), [(first, true), (second, false), (third, false)]);
}
