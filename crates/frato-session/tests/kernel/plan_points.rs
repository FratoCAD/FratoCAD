//! What a point of a dimension by hand hangs on: a hole and a crossing of edges are what they are, wherever they go, and
//! never the next thing that happens to lie there.

use std::sync::Arc;
use std::time::{Duration, Instant};

use frato_command::DrawnSheet;

use super::*;

/// The picture of the plan, once it is there.
fn page(session: &mut Session) -> Arc<DrawnSheet> {
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        let state = session.drawing_sheet(1).unwrap();
        if !state.is_working {
            assert!(state.refused.is_none(), "{:?}", state.refused);
            return state.sheet.unwrap();
        }
        assert!(Instant::now() < until, "still at work after two minutes");
        session.wait_idle();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What is written on the things with such a key, from left to right.
fn texts(page: &DrawnSheet, start: &str) -> Vec<String> {
    let texts = page.texts.iter().filter(|text| {
        let thing = text.thing.and_then(|at| usize::try_from(at).ok());
        let thing = thing.and_then(|at| page.things.get(at));
        thing.is_some_and(|thing| thing.key.starts_with(start))
    });
    let mut texts: Vec<_> = texts.collect();
    texts.sort_by(|a, b| a.text.at[0].total_cmp(&b.text.at[0]));
    texts.iter().map(|own| own.text.text.clone()).collect()
}

/// What is written on the only thing by hand. Empty while it sleeps.
fn shown(page: &DrawnSheet) -> Vec<String> {
    texts(page, "own/1")
}

/// A post 120 x 120 with a hole of 14 whose middle is 30 from its left edge and 600 over its foot.
fn post_with_hole(session: &mut Session) {
    let post = beam(session, [0.0; 3], [0.0, 0.0, 2400.0], 120.0, 120.0);
    let hole = json!({"elements": [post], "start": [30, -100, 600], "direction": [0, 1, 0],
        "diameter": 14, "depth": 400});
    run(session, "joint.drill", hole);
}

/// A second post 1000 beside the first with a hole of 22 at the same place in it.
fn two_posts(session: &mut Session) {
    post_with_hole(session);
    let post = beam(
        session,
        [1000.0, 0.0, 0.0],
        [1000.0, 0.0, 2400.0],
        120.0,
        120.0,
    );
    let hole = json!({"elements": [post], "start": [1030, -100, 600], "direction": [0, 1, 0],
        "diameter": 22, "depth": 400});
    run(session, "joint.drill", hole);
}

/// And a board of 300 that stands beside the post, nearer to who looks from the front.
fn board_beside(session: &mut Session) {
    post_with_hole(session);
    let (start, end) = ([3000.0, -500.0, 0.0], [3000.0, -500.0, 2400.0]);
    beam(session, start, end, 300.0, 300.0);
}

/// A brace that rises by 840 on 940 from the right edge of a post. Its lower edge meets that at
/// 1500 + 60 · 840 / 940 = 1553.6 and leaves the plumb line by atan(940 / 840) = 48.2°.
fn post_and_brace(session: &mut Session) {
    beam(session, [0.0; 3], [0.0, 0.0, 2400.0], 120.0, 120.0);
    beam(
        session,
        [60.0, 0.0, 1500.0],
        [1000.0, 0.0, 2340.0],
        80.0,
        100.0,
    );
}

fn sill(session: &mut Session) {
    beam(session, [0.0; 3], [4000.0, 0.0, 0.0], 120.0, 120.0);
}

/// A command, what the plan shows after it, and what it says of it.
type Step = (&'static str, Value, &'static [&'static str], &'static str);

/// What stands there, what somebody puts on the plan with what it shows, and then each change.
type Case = (
    fn(&mut Session),
    &'static str,
    Value,
    &'static str,
    Vec<Step>,
);

#[test]
fn a_point_stays_on_its_hole_and_on_its_crossing() {
    let hole_to = |joint: u64, at: [f64; 3]| json!({"joint": joint, "params": {"start": at}});
    let by = |part: u64, x: f64| json!({"elements": [part], "by": [x, 0, 0]});
    // The world the other way round, where it stands.
    let mirrored =
        |parts: &[u64]| json!({"elements": parts, "point": [0, 0, 0], "normal": [1, 0, 0]});
    let from_edge = || json!({"points": [[0, 0, 600], [30, 0, 600]], "through": [15, 0, -300]});
    let round = || json!({"at": [30, 0, 600], "through": [300, 0, 900]});
    let angle = || {
        let points = [
            [120.0, 0.0, 2200.0],
            [120.0, 0.0, 1553.6],
            [700.0, 0.0, 2071.9],
        ];
        json!({"points": points, "through": [300, 0, 2000]})
    };
    let cases: [Case; 10] = [
        (
            post_with_hole,
            "drawing.dimension",
            from_edge(),
            "30",
            vec![
                ("joint.edit", hole_to(1, [45.0, -100.0, 600.0]), &["45"], ""),
                // Without the hole there is nothing to measure to, and with it all is as it was.
                (
                    "joint.delete",
                    json!({"joint": 1}),
                    &[],
                    "gibt es nicht mehr",
                ),
                ("edit.undo", json!({}), &["45"], ""),
            ],
        ),
        // The tip of a note hangs on it in the same way.
        (
            post_with_hole,
            "drawing.note",
            json!({"at": [30, 0, 600], "through": [300, 0, 900], "text": "Bolzen"}),
            "Bolzen",
            vec![
                (
                    "joint.delete",
                    json!({"joint": 1}),
                    &[],
                    "auf eine Bohrung oder Kante",
                ),
                ("edit.undo", json!({}), &["Bolzen"], ""),
            ],
        ),
        // A point on the rim, 7 from the middle.
        (
            post_with_hole,
            "drawing.dimension",
            json!({"points": [[0, 0, 600], [37, 0, 600]], "through": [15, 0, -300]}),
            "37",
            vec![
                ("joint.edit", hole_to(1, [45.0, -100.0, 600.0]), &["52"], ""),
                // The edge and the side of the rim change hands with the post: not the 82 to the other ones.
                ("modify.mirror", mirrored(&[1]), &["52"], ""),
            ],
        ),
        (
            post_with_hole,
            "drawing.level",
            json!({"at": [30, 0, 600], "through": [400, 0, 600]}),
            "+0,60",
            vec![(
                "joint.edit",
                hole_to(1, [30.0, -100.0, 1200.0]),
                &["+1,20"],
                "",
            )],
        ),
        // The other hole comes to where this one was, and it does not take that.
        (
            two_posts,
            "drawing.diameter",
            round(),
            "Ø14",
            vec![
                ("modify.move", by(1, 5000.0), &["Ø14"], ""),
                ("modify.move", by(2, -1000.0), &["Ø14"], ""),
                (
                    "joint.delete",
                    json!({"joint": 1}),
                    &[],
                    "gibt es nicht mehr",
                ),
            ],
        ),
        (
            two_posts,
            "drawing.dimension",
            from_edge(),
            "30",
            vec![("edit.delete", json!({"elements": [1]}), &[], "")],
        ),
        // A board that comes in front of the hole.
        (
            board_beside,
            "drawing.dimension",
            from_edge(),
            "30",
            vec![
                ("modify.move", by(2, -3050.0), &[], "nicht zu sehen"),
                ("edit.undo", json!({}), &["30"], ""),
            ],
        ),
        // The brace goes sideways: its lower edge crosses that of the post elsewhere, under the same angle.
        (
            post_and_brace,
            "drawing.angle",
            angle(),
            "48,2°",
            vec![("modify.move", by(2, 200.0), &["48,2°"], "")],
        ),
        // Turned by 23° it is seen shorter: 4000 · cos 23° = 3682. The plan says what it is on the timber.
        (
            sill,
            "drawing.dimension",
            json!({"points": [[0, 0, 0], [4000, 0, 0]], "through": [2000, 0, -400]}),
            "4000",
            vec![(
                "modify.rotate",
                json!({"elements": [1], "centre": [0, 0, 0], "about": "z",
                    "angle": 23.0_f64.to_radians()}),
                &["3682"],
                "Maß 3682, am Holz 4000",
            )],
        ),
        // The height of that crossing: 1553.617, and 200 to the right it lies 200 · 840 / 940 = 178.723 deeper.
        (
            post_and_brace,
            "drawing.level",
            json!({"at": [120, 0, 1553.6], "through": [-300, 0, 1553.6], "unit": "mm"}),
            "+1553,6 mm",
            vec![
                ("modify.move", by(2, 200.0), &["+1374,9 mm"], ""),
                ("modify.mirror", mirrored(&[1, 2]), &["+1374,9 mm"], ""),
                ("edit.delete", json!({"elements":[2]}), &[], ""),
            ],
        ),
    ];
    for (at, (parts, id, mut params, first, steps)) in cases.into_iter().enumerate() {
        let mut session = real();
        parts(&mut session);
        let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
        let new = json!({"elements": all, "views": ["front"], "paper": "a3"});
        run(&mut session, "drawing.new", new);
        params["view"] = json!("front");
        run(&mut session, id, params.clone());
        assert_eq!(shown(&page(&mut session)), [first], "{at} {id} {params}");
        for (id, params, wanted, says) in steps {
            let out = run(&mut session, id, params.clone());
            if id == "edit.delete" && first == "+1553,6 mm" {
                assert!(
                    out.notes
                        .iter()
                        .any(|note| note.en.contains("own/1: +1374,9 mm (resting)")),
                    "{out:?}"
                );
            }
            let page = page(&mut session);
            let notices = &page.notices;
            assert_eq!(shown(&page), wanted, "{at} {id} {params} {notices:?}");
            let is_said = notices.iter().any(|note| note.de.contains(says));
            assert!(says.is_empty() || is_said, "{at} {id} {params} {notices:?}");
        }
    }
}

/// The program measures the bolts of a plan itself. A dimension by hand on the same hole says the same number, however
/// lengths are written there and however the bolt is drawn. Its head covers the hole, and then no diameter points there.
#[test]
fn a_dimension_on_a_bolt_says_what_the_plan_says_there() {
    let mut session = real();
    let s = &mut session;
    // The post reaches from 2000 to 2140 and stands before the tie, which begins at 0.
    let post = json!({"start": [2000, 0, 0], "end": [2000, 0, 3000], "width": 140, "height": 100, "up": [0, 1, 0]});
    let tie =
        json!({"start": [0, 100, 2000], "end": [5000, 100, 2000], "width": 100, "height": 200});
    let [post, tie] = [post, tie].map(|own| made(&run(s, "beam.create", own), "element"));
    let bolt = json!({"start": [2050.4, 0, 2060], "direction": [0, 1, 0], "diameter": 12});
    let bolt = made(&run(s, "fastener.create", bolt), "joint");
    let plan = json!({"elements": [post, tie], "views": ["front"], "paper": "a0", "fasteners_measured": "each"});
    run(s, "drawing.new", plan);
    for (points, down) in [
        (json!([[0, 100, 2000], [2050.4, 0, 2060]]), 1500),
        (
            json!([[2000, 0, 2060], [2050.4, 0, 2060], [2140, 0, 2060]]),
            1000,
        ),
    ] {
        let own = json!({"points": points, "through": [1000, 0, down], "along": "level"});
        run(s, "drawing.dimension", own);
    }
    let round = json!({"at": [2050.4, 0, 2060], "through": [2600, 0, 1500]});
    run(s, "drawing.diameter", round);
    for (edit, to_end, to_edges, diameters) in [
        (json!({"round": 0.5}), "2050,5", ["50,5", "89,5"], 1),
        (json!({"round": 5}), "2050", ["50", "90"], 1),
        (json!({"fasteners": "true"}), "2050", ["50", "90"], 0),
    ] {
        run(s, "drawing.edit", edit.clone());
        let page = page(s);
        let of_plan = [format!("e{tie}-"), format!("e{post}/j{bolt}")];
        let of_plan = of_plan.map(|key| texts(&page, &format!("front/distances/{key}")));
        assert_eq!(of_plan[0], [to_end], "{edit}");
        assert_eq!(of_plan[1], to_edges, "{edit}");
        let by_hand = ["own/1", "own/2"].map(|key| texts(&page, key));
        assert_eq!(by_hand, of_plan, "{edit} {:?}", page.notices);
        assert_eq!(texts(&page, "own/3").len(), diameters, "{edit}");
    }
}

#[test]
fn a_rebuilt_stud_keeps_its_point_but_a_lost_outline_is_told() {
    let mut s = real();
    let corners = [
        [0, 0, 0],
        [8000, 0, 0],
        [8000, 5000, 0],
        [0, 5000, 0],
        [0, 0, 0],
    ];
    for wall in corners.windows(2) {
        run(
            &mut s,
            "wall.create",
            json!({"start":wall[0],"end":wall[1],"height":2500,
            "layers":"platte 15; ständer 160; platte 15"}),
        );
    }
    run(
        &mut s,
        "wall.opening",
        json!({"wall":1,"position":3000,"width":2000,"sill":900,"height":1200}),
    );
    run(&mut s, "floor.create", json!({}));
    run(&mut s, "roof.create", json!({"elements":[1]}));
    for (group, view) in [("Wand 1", "front"), ("Dach 1", "top")] {
        let wall = view == "front";
        let ids: Vec<_> = s
            .elements()
            .into_iter()
            .filter(|e| e.group == group)
            .map(|e| e.id)
            .collect();
        let mut plan = json!({"elements":ids,"views":["top","front"]});
        if wall {
            plan["layers"] = json!("framing");
        }
        let id = made(&run(&mut s, "drawing.new", plan), "drawing");
        for (case, command, args, expected) in [
            (
                "skin",
                "wall.edit",
                json!({"wall":1,"layers":"platte 12; ständer 160; platte 15"}),
                "625",
            ),
            (
                "depth",
                "wall.edit",
                json!({"wall":1,"layers":"platte 15; ständer 200; platte 15"}),
                "625",
            ),
            (
                "height",
                "roof.frame",
                json!({"roof":1,"rafter_height":220}),
                "755,8",
            ),
            (
                "ridge",
                "modify.move",
                json!({"elements":[188],"by":[70,0,0]}),
                "755,8",
            ),
        ] {
            if wall == matches!(case, "height" | "ridge") {
                continue;
            }
            let mut dim = if wall {
                json!({"points":[[595,-175,1200],[1220,-175,1200]],"through":[595,-175,2900]})
            } else {
                // Two rafters 755.84 apart, measured at the upper left edges.
                json!({"points":[[180.83,4200,5174.98],[936.67,4200,5174.98]],"through":[180,1500,5174.98]})
            };
            dim["view"] = json!(view);
            dim["along"] = json!("level");
            dim["drawing"] = json!(id);
            let made = run(&mut s, "drawing.dimension", dim);
            let key = &made.value["things"][0];
            let number = |s: &mut Session| {
                let out = run(s, "drawing.things", json!({"drawing":id,"find":key}));
                let things = out.value["things"].as_array().unwrap();
                things
                    .iter()
                    .find_map(|t| t["text"].as_str().filter(|t| !t.is_empty()))
                    .unwrap()
                    .to_owned()
            };
            assert_eq!(number(&mut s), expected, "{case}");
            let out = run(&mut s, command, args);
            assert_eq!(number(&mut s), expected, "{case}");
            let notes: Vec<_> = out.notes.iter().filter(|n| n.en.contains("own/")).collect();
            if case == "height" {
                // Both rafter edges follow the taller section. The 755.84
                // spacing is unchanged and neither point loses its hold.
                assert!(notes.is_empty(), "{case}: {out:?}");
            } else if matches!(case, "skin" | "depth") {
                assert!(notes.is_empty(), "{case}: {out:?}");
                run(&mut s, "modify.move", json!({"elements":[7],"by":[50,0,0]}));
                assert_eq!(number(&mut s), "675", "{case}");
                run(&mut s, "edit.undo", json!({}));
            } else {
                assert_eq!(notes.len(), 1, "{case}: {out:?}");
                assert!(
                    notes[0].en.contains(&format!(
                        "{expected} (a point no longer lies on the timber)"
                    )) && notes[0].de.contains("ein Punkt liegt nicht mehr am Holz"),
                    "{case}: {out:?}"
                );
            }
            run(&mut s, "edit.undo", json!({}));
            run(&mut s, "edit.undo", json!({}));
        }
    }
}

#[test]
fn the_bore_and_its_diameter_are_counted_with_the_other_lost_holds() {
    let mut s = real();
    beam(&mut s, [0.; 3], [4000., 0., 0.], 80., 200.);
    run(
        &mut s,
        "joint.drill",
        json!({"elements":[1],"start":[1500,40,0],"direction":[0,1,0],"diameter":20}),
    );
    beam(&mut s, [6000., 0., 0.], [8000., 0., 0.], 80., 200.);
    beam(&mut s, [5000., 0., -1000.], [5000., 0., 1000.], 80., 80.);
    run(
        &mut s,
        "drawing.new",
        json!({"elements":[1,2,3],"views":["front","top"]}),
    );
    for (command, mut args) in [
        (
            "drawing.dimension",
            json!({"points":[[0,0,200],[1500,0,0],[4000,0,200],[8000,0,200]],"through":[0,0,1300],"along":"level"}),
        ),
        (
            "drawing.dimension",
            json!({"points":[[1500,0,0],[5000,0,-1000]],"through":[0,0,-1300],"along":"level"}),
        ),
        (
            "drawing.diameter",
            json!({"at":[1500,0,0],"through":[1700,0,500]}),
        ),
        (
            "drawing.level",
            json!({"at":[3000,0,200],"through":[3000,0,700]}),
        ),
        (
            "drawing.dimension",
            json!({"points":[[1000,0,200],[1000,0,0],[5040,0,-500]],"through":[300,0,100],"along":"upright"}),
        ),
    ] {
        args["view"] = json!("front");
        run(&mut s, command, args);
    }
    for (command, args, extra) in [
        ("joint.delete", json!({"joint":1}), false),
        ("edit.delete", json!({"elements":[1]}), true),
    ] {
        let out = run(&mut s, command, args);
        let notes: Vec<_> = out
            .notes
            .iter()
            .filter(|n| n.en.contains("Plan 1"))
            .collect();
        assert_eq!(notes.len(), 1, "{out:?}");
        for (i, was) in ["1500 / 2500 / 4000", "3500", "Ø20"]
            .into_iter()
            .enumerate()
        {
            let key = format!("own/{}", i + 1);
            assert!(
                notes[0].en.contains(&format!("{key}: {was} (resting)")),
                "{out:?}"
            );
            assert!(
                notes[0].de.contains(&format!("{key}: {was} (ruht)")),
                "{out:?}"
            );
            assert!(texts(&page(&mut s), &key).is_empty());
        }
        assert_eq!(notes[0].en.contains("+2 on plan 1"), extra, "{out:?}");
        run(&mut s, "edit.undo", json!({}));
    }
}
