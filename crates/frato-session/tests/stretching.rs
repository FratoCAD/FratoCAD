//! Parts that move against others they are joined to, and one side of a frame that takes the rest along.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{Cell, CommandError, CommandHost, JointView, Outcome};
use frato_geom::DVec3;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

fn german(outcome: &Outcome) -> Vec<&str> {
    outcome.notes.iter().map(|note| note.de.as_str()).collect()
}

/// 120 x 120 x 2500, from x to x + 120 and from y = 0 to 120.
fn post(session: &mut Session, x: f64) -> u64 {
    let post = json!({"start": [x, 0.0, 0.0], "end": [x, 0.0, 2500.0], "width": 120, "height": 120,
        "up": [0, 1, 0]});
    made(&run(session, "beam.create", post), "element")
}

/// Two posts of 120 x 120 x 2500 at x = 0 and x = 3000 with tenons in a tie from x = -200 to 3320, and a
/// peg through each. Answers with the posts, the tie and the pegs.
fn portal(session: &mut Session) -> ([u64; 2], u64, [u64; 2]) {
    let posts = [0.0, 3000.0].map(|x| post(session, x));
    let tie = [[-200.0, 0.0, 2500.0], [3320.0, 0.0, 2500.0]];
    let tie = beam(session, tie[0], tie[1], 120.0, 200.0);
    for post in posts {
        let tenon = json!({"guest": post, "host": tie, "thickness": 40, "width": 80, "length": 80});
        run(session, "joint.tenon", tenon);
    }
    let pegs = [60.0, 3060.0].map(|x| {
        let peg = json!({"start": [x, 0.0, 2540.0], "direction": [0, 1, 0], "kind": "dowel",
            "diameter": 16});
        made(&run(session, "fastener.create", peg), "joint")
    });
    (posts, tie, pegs)
}

fn start(session: &Session, peg: u64) -> [f64; 3] {
    let joints = session.joints();
    let peg = joints.iter().find(|joint| joint.id == peg).unwrap();
    serde_json::from_value(peg.params["start"].clone()).unwrap()
}

fn sound(session: &mut Session) -> bool {
    session.wait_idle();
    session.joints().iter().all(|joint| joint.issue.is_none())
}

fn length(session: &Session, id: u64) -> f64 {
    let elements = session.elements();
    elements.iter().find(|e| e.id == id).unwrap().length
}

#[test]
fn fasteners_go_where_their_timbers_are_joined() {
    let (mut session, _) = Fake::session();
    let ([post, _], tie, [peg, other]) = portal(&mut session);
    // Version 7 wrote wooden pegs as dowels. Name the article without rewriting the joint.
    let hardware = run(&mut session, "list.hardware", json!({}));
    let row = &hardware.value["hardware"][0];
    assert_eq!(row["article"], "Wooden peg");
    assert_eq!(row["quantity"], 2);
    let joint = session.joints().into_iter().find(|j| j.id == peg).unwrap();
    assert_eq!(joint.label.de, "Holznagel");
    assert_eq!(joint.params["kind"], "dowel");
    // Along the tie the tenon goes with the post, and so does the peg, although the tie is the first of
    // its timbers.
    let along = json!({"elements": [post], "by": [700, 0, 0]});
    let out = run(&mut session, "modify.move", along);
    assert_eq!(german(&out), [""; 0]);
    assert!(sound(&mut session));
    assert_eq!(start(&session, peg), [760.0, 0.0, 2540.0]);
    assert_eq!(start(&session, other), [3060.0, 0.0, 2540.0]);
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(start(&session, peg), [60.0, 0.0, 2540.0]);

    // The other way round it stays with the post that stays.
    let tie_only = json!({"elements": [tie], "by": [50, 0, 0]});
    run(&mut session, "modify.move", tie_only);
    assert!(sound(&mut session));
    assert_eq!(start(&session, peg), [60.0, 0.0, 2540.0]);
    run(&mut session, "edit.undo", json!({}));

    // Out of the tie nothing fits, and it is said at once.
    let aside = json!({"elements": [post], "by": [0, 900, 0]});
    let out = run(&mut session, "modify.move", aside);
    let notes = german(&out);
    assert!(!sound(&mut session));
    // Without the tie the post has no tenon, so it is sawn 80 shorter.
    let lost = notes.iter().filter(|note| note.contains("nicht mehr"));
    assert_eq!(lost.count(), 2, "{notes:?}");
    let shorter = format!("#{post}: 2500,0 (vorher 2580,0)");
    assert!(notes[2].ends_with(&shorter), "{notes:?}");
}

#[test]
fn a_fastener_through_what_is_not_meant_is_doubted() {
    let (mut session, _) = Fake::session();
    // Posts of 120 at every 1500 from x = 0: 120 of wood and 1380 of air each.
    for at in 0..8 {
        let x = f64::from(at) * 1500.0;
        post(&mut session, x);
    }
    let long = json!({"start": [-200, 60, 1000], "direction": [1, 0, 0], "kind": "dowel",
        "diameter": 16});
    // 7 * 1500 + 120, less what a dowel stays below the surface.
    let out = run(&mut session, "fastener.create", long.clone());
    assert_eq!(out.value["elements"].as_array().unwrap().len(), 8);
    let [note] = german(&out)[..] else {
        panic!("{out:?}");
    };
    assert!(note.contains("durch 8 Hölzer, mit 9660 mm Luft"), "{note}");
    run(&mut session, "edit.undo", json!({}));
    // With an end after the first post there is nothing to doubt, nor through two that touch.
    let mut short = long;
    short.as_object_mut().unwrap().remove("direction");
    short["end"] = json!([200, 60, 1000]);
    assert_eq!(
        german(&run(&mut session, "fastener.create", short)),
        [""; 0]
    );

    // A bolt through two posts side by side, 240 of wood, gets longer when one goes away from the
    // other. With 200 of air between them that is still told by nobody, with 300 it is.
    let [one, next] = [20000.0, 20120.0].map(|x| post(&mut session, x));
    let bolt = json!({"start": [19900, 60, 1000], "direction": [1, 0, 0], "kind": "bolt",
        "diameter": 12});
    let out = run(&mut session, "fastener.create", bolt);
    assert_eq!(german(&out), [""; 0]);
    let bolt = made(&out, "joint");
    let away = |by: i32| json!({"elements": [next], "by": [by, 0, 0]});
    let near = run(&mut session, "modify.move", away(200));
    assert_eq!(german(&near), [""; 0]);
    assert_eq!(
        german(&run(&mut session, "modify.move", away(100))),
        [format!(
            "Verbindung #{bolt} (#{one}, #{next}): Jetzt zu lang, zwischen den Hölzern ist mehr Luft als Holz."
        )]
    );

    // Three posts side by side are one bolt long, but whoever meant two of them reads it.
    let three = [30000.0, 30120.0, 30240.0].map(|x| post(&mut session, x));
    let bolt = json!({"start": [29900, 60, 1000], "direction": [1, 0, 0], "kind": "bolt",
        "diameter": 12});
    let out = run(&mut session, "fastener.create", bolt);
    let [a, b, c] = three;
    let [note] = german(&out)[..] else {
        panic!("{out:?}");
    };
    assert!(
        note.contains(&format!("durch 3 Hölzer: #{a}, #{b}, #{c}.")),
        "{note}"
    );
}

#[test]
fn a_side_that_moves_takes_the_rest_along_in_one_step() {
    let (mut session, _) = Fake::session();
    let ([post, far], tie, [peg, other]) = portal(&mut session);
    let before = (drawn(&session), session.joints());
    // From x = 2000 on: the far post, its peg and the end of the tie.
    let boxed = json!({"corner": [2000, 0, 0], "opposite": [4000, 0, 0], "by": [500, 0, 0]});
    let chosen = json!({"elements": [far], "from": [0, 0, 0], "to": [500, 0, 0]});
    for params in [boxed, chosen] {
        let out = run(&mut session, "modify.stretch", params);
        assert_eq!(
            german(&out),
            [
                "1 Teil verschoben, 1 hat eine andere Länge.".to_owned(),
                format!("Jetzt anders lang zu sägen, in mm: #{tie}: 4020,0 (vorher 3520,0)"),
            ]
        );
        assert_eq!(
            out.value,
            json!({"moved": [far], "longer": [tie], "turned": [], "carried": [], "left": []})
        );
        assert!(sound(&mut session));
        assert_eq!(length(&session, tie), 4020.0);
        assert_eq!(start(&session, peg), [60.0, 0.0, 2540.0]);
        assert_eq!(start(&session, other), [3560.0, 0.0, 2540.0]);
        run(&mut session, "edit.undo", json!({}));
        assert_eq!((drawn(&session), session.joints()), before);
    }

    // What says nothing, or what nothing can follow.
    let refused = [
        (json!({"elements": [post], "by": [0, 0, 0]}), Some("by")),
        (
            json!({"corner": [0, 0, 0], "by": [1, 0, 0]}),
            Some("opposite"),
        ),
        (
            json!({"opposite": [0, 0, 0], "by": [1, 0, 0]}),
            Some("corner"),
        ),
        (
            json!({"corner": [1, 1, 1], "opposite": [1, 1, 1], "by": [1, 0, 0]}),
            Some("opposite"),
        ),
        (
            json!({"corner": [7000, 0, 0], "opposite": [9000, 0, 0], "by": [1, 0, 0]}),
            None,
        ),
        (json!({"elements": [far], "by": [-9000, 0, 0]}), None),
    ];
    let before = fingerprint(&session);
    for (params, key) in refused {
        let error = run_err(&mut session, "modify.stretch", params.clone());
        match (error, key) {
            (CommandError::BadParameter { name, .. }, Some(key)) => assert_eq!(name, key),
            (CommandError::Refused(_), None) => {}
            (error, _) => panic!("{params}: {error:?}"),
        }
    }
    assert_eq!(before, fingerprint(&session));
}

#[test]
fn a_row_that_is_torn_apart_says_where_and_how_to_fill_the_gap() {
    let (mut session, _) = Fake::session();
    // Two purlins with 6 joists of 60 on top, one every 640 from x = 0 to 3200. The three posts below
    // stand 1550 apart; a wider gap between those is what was wanted.
    for x in [0.0, 1550.0, 3100.0] {
        let (foot, head) = ([x, 0.0, -2000.0], [x, 0.0, 0.0]);
        beam(&mut session, foot, head, 100.0, 100.0);
    }
    for y in [0.0, 3000.0] {
        beam(&mut session, [0.0, y, 0.0], [3260.0, y, 0.0], 100.0, 200.0);
    }
    let joists: Vec<u64> = (0..6)
        .map(|at| {
            let x = f64::from(at) * 640.0;
            beam(
                &mut session,
                [x, 0.0, 200.0],
                [x, 3100.0, 200.0],
                60.0,
                160.0,
            )
        })
        .collect();
    // From x = 2800 on: only the last joist, the last post and the ends of the purlins.
    let side = |by: i32| json!({"corner": [2800, -500, -3000], "opposite": [4000, 4000, 1000], "by": [by, 0, 0]});
    let told = |session: &mut Session, by: i32| -> Vec<String> {
        let out = run(session, "modify.stretch", side(by));
        run(session, "edit.undo", json!({}));
        let notes = german(&out).into_iter();
        let notes = notes.filter(|note| note.contains("in der Reihe"));
        notes.map(str::to_owned).collect()
    };
    let [before, last] = [joists[4], joists[5]];
    // 640 + 300 is more than one step and less than two; 640 + 800 more than two and less than three.
    for (by, now, between, parts) in [(300, 940, "eines", 2), (800, 1440, "2", 3)] {
        assert_eq!(
            told(&mut session, by),
            [format!(
                "Zwischen #{before} und #{last} sind es jetzt {now} mm, sonst in der Reihe höchstens 640. Diese Zeile setzt {between} dazwischen: verteilen #{before} 0;0;0 {now};0;0 {parts}"
            )]
        );
    }
    // A gap that gets smaller, and a row that goes along as a whole, need nothing.
    assert_eq!(told(&mut session, -300), [""; 0]);
    let whole = json!({"elements": joists, "by": [100, 0, 0]});
    let out = run(&mut session, "modify.stretch", whole);
    assert!(!german(&out).iter().any(|note| note.contains("Reihe")));
}

/// Two rafters of 80 x 160 x 4500 that rise 3 in 4 and meet above x = 3000, notched 40 deep over purlins
/// whose outer edges are at x = 0 and 6000.
#[test]
fn a_roof_says_what_became_of_its_ridge_and_its_pitch() {
    let (mut session, _) = Fake::session();
    let [left, right] = [
        (120.0, [-504.0, 20.0, 2432.0], [3096.0, 20.0, 5132.0]),
        (6000.0, [6504.0, 100.0, 2432.0], [2904.0, 100.0, 5132.0]),
    ]
    .map(|(x, foot, head)| {
        let (from, to) = ([x, -1000.0, 2700.0], [x, 2000.0, 2700.0]);
        let purlin = beam(&mut session, from, to, 120.0, 160.0);
        let rafter = beam(&mut session, foot, head, 80.0, 160.0);
        let seat = json!({"rafter": rafter, "purlin": purlin, "depth": 40});
        run(&mut session, "joint.birdsmouth", seat);
        (purlin, rafter)
    });
    let ridge = json!({"first": left.1, "second": right.1});
    run(&mut session, "joint.ridge", ridge);
    let before = (drawn(&session), session.joints());
    // From 6000 to 7245 the ridge goes 622.5 aside and 3 in 4 of it up. With 8490 between the edges and
    // its height kept, or 4245 on one side, the pitch is 8 in 15.
    // Half a millimetre of the ridge turns the rafters by less than a hundredth of a degree: no word of that.
    let turned = "Neigung jetzt 28,1° statt 36,9°";
    let cases = [
        (
            "height",
            1,
            vec![
                "1 Teil verschoben.".to_owned(),
                "Der First behält seine Höhe und ging 0,5 mm zur Seite.".to_owned(),
            ],
        ),
        (
            "pitch",
            1245,
            vec![
                "2 Teile verschoben, 2 haben eine andere Länge.".to_owned(),
                "Die Sparren behalten ihre Neigung, darum ging der First 622,5 mm zur Seite und 466,9 mm nach oben. Soll er auf seiner Höhe bleiben, „Höhe“ wählen.".to_owned(),
            ],
        ),
        (
            "height",
            2490,
            vec![
                "1 Teil verschoben.".to_owned(),
                "Der First behält seine Höhe und ging 1245,0 mm zur Seite.".to_owned(),
                format!("{turned}: #{}, #{}", left.1, right.1),
            ],
        ),
        (
            "ridge",
            1245,
            vec![
                "1 Teil verschoben.".to_owned(),
                format!("{turned}: #{}", right.1),
            ],
        ),
    ];
    for (keep, by, expected) in cases {
        let how = json!({"elements": [right.0], "by": [by, 0, 0], "keep": keep});
        let out = run(&mut session, "modify.stretch", how);
        assert!(sound(&mut session), "{keep}");
        let (told, rest) = out.notes.split_at(expected.len());
        let told: Vec<&str> = told.iter().map(|note| note.de.as_str()).collect();
        assert_eq!(told, expected, "{keep}");
        let is_length = |note: &frato_command::Message| note.de.starts_with("Jetzt anders lang");
        assert!(rest.iter().all(is_length), "{keep}: {rest:?}");
        run(&mut session, "edit.undo", json!({}));
        assert!(sound(&mut session));
        assert_eq!((drawn(&session), session.joints()), before);
    }
}

/// That roof with a purlin of 120 x 160 under the middle of its right rafter, on a post from the ground. The underside of
/// the rafter is 3935 high at x = 4500, and 40 deep on the slant are 50 upright: so high lies the upper outer edge
/// of the purlin.
#[test]
fn what_goes_with_the_rafters_is_named_and_so_is_what_would_be_gone() {
    let (mut session, _) = Fake::session();
    let rafters = [
        [[-504.0, 20.0, 2432.0], [3096.0, 20.0, 5132.0]],
        [[6504.0, 100.0, 2432.0], [2904.0, 100.0, 5132.0]],
    ];
    let [left, right] = rafters.map(|[from, to]| beam(&mut session, from, to, 80.0, 160.0));
    let ridge = json!({"first": left, "second": right});
    run(&mut session, "joint.ridge", ridge);
    let places = [
        (120.0, 2700.0, left),
        (6000.0, 2700.0, right),
        (4500.0, 3825.0, right),
    ];
    let [other, foot, middle] = places.map(|(x, z, rafter)| {
        let purlin = beam(&mut session, [x, -1000.0, z], [x, 2000.0, z], 120.0, 160.0);
        let seat = json!({"rafter": rafter, "purlin": purlin, "depth": 40});
        run(&mut session, "joint.birdsmouth", seat);
        purlin
    });
    let post = json!({"start": [4380, 0, 0], "end": [4380, 0, 3825], "width": 120, "height": 120,
        "up": [0, 1, 0]});
    let post = made(&run(&mut session, "beam.create", post), "element");
    let tenon = json!({"guest": post, "host": middle});
    run(&mut session, "joint.tenon", tenon);

    let aside = json!({"elements": [foot], "by": [500, 0, 0]});
    let outcome = run(&mut session, "modify.stretch", aside);
    let named = format!("2 Teile: #{middle}, #{post}.");
    let told = german(&outcome);
    assert!(told.iter().any(|note| note.contains(&named)), "{told:?}");
    run(&mut session, "edit.undo", json!({}));

    // 4000 down there is nothing left of the post, which stands on the ground.
    let down = json!({"elements": [other, foot], "by": [0, 0, -4000]});
    let refused = run_err(&mut session, "modify.stretch", down);
    let CommandError::Refused(why) = refused else {
        panic!("{refused:?}");
    };
    let nothing = format!(
        "Von #{post} bliebe nichts übrig: Es ist 3825,0 lang und müsste um 4000,0 kürzer werden"
    );
    assert!(why.de.contains(&nothing), "{why:?}");
}

/// A post that ends at a tie is sawn as before when it is drawn longer. Both commands for that say so.
#[test]
fn a_timber_that_ends_at_another_says_so_when_it_gets_longer() {
    let (mut session, _) = Fake::session();
    let ([post, _], ..) = portal(&mut session);
    let ways = [
        ("modify.length", json!({"by": 100})),
        ("modify.stretch", json!({"change": 100})),
    ];
    let told = ways.map(|(command, mut params)| {
        params["elements"] = json!([post]);
        params["end"] = json!("end");
        let outcome = run(&mut session, command, params);
        run(&mut session, "edit.undo", json!({}));
        let told = german(&outcome).join("|");
        assert!(told.contains("bestimmt Verbindung"), "{command}: {told}");
        told
    });
    assert!(told.iter().all(|other| *other == told[0]), "{told:?}");
}

#[test]
fn walls_and_roofs_go_along_whole_or_not_at_all() {
    let (mut session, _) = Fake::session();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "build_up": "frame"});
    run(&mut session, "wall.create", wall);
    let boxed = |from: i32| json!({"corner": [from, -900, 0], "opposite": [9000, 900, 0], "by": [500, 0, 0]});
    let before = fingerprint(&session);
    let error = run_err(&mut session, "modify.stretch", boxed(2000));
    let CommandError::Refused(why) = error else {
        panic!("{error:?}");
    };
    assert!(why.de.contains("geht nur zum Teil mit"), "{}", why.de);
    assert_eq!(before, fingerprint(&session));

    run(&mut session, "modify.stretch", boxed(-100));
    let walls = session.constructions();
    let start = |walls: &Value| walls["walls"][0]["start"][0].as_f64();
    assert_eq!(start(&walls[0].params), Some(500.0), "{}", walls[0].params);

    // So does a roof, and its window and its dormer go with it.
    let outline = [[0, 3000], [8000, 3000], [8000, 9000], [0, 9000]].map(|[x, y]| [x, y, 2500]);
    run(&mut session, "roof.create", json!({"outline": outline}));
    run(&mut session, "roof.opening", json!({"side": 1}));
    run(
        &mut session,
        "roof.dormer",
        json!({"side": 3, "height": 800}),
    );
    let boxed = |from: i32| json!({"corner": [from, 2000, 0], "opposite": [9000, 10_000, 0], "by": [500, 0, 0]});
    let before = (drawn(&session), session.constructions());
    let error = run_err(&mut session, "modify.stretch", boxed(2000));
    let CommandError::Refused(why) = error else {
        panic!("{error:?}");
    };
    let stayed = "Dach 1 geht nur zum Teil mit und blieb darum unverändert.";
    assert!(why.de.starts_with(stayed), "{}", why.de);
    assert_eq!((drawn(&session), session.constructions()), before);
    let window = |session: &Session| {
        let mut all = session.constructions().into_iter();
        all.find(|c| c.kind == "roof").unwrap().params["openings"][0].clone()
    };
    let was = window(&session);
    run(&mut session, "modify.stretch", boxed(-1000));
    let is = window(&session);
    let middle = |window: &Value| window["middle"][0].as_f64().unwrap();
    assert!((middle(&is) - middle(&was) - 500.0).abs() < 1e-6, "{is}");
    assert_eq!(is["position"], was["position"]);
    let mut all = session.constructions().into_iter();
    let roof = all.find(|c| c.kind == "roof").unwrap().params;
    // The house is 8000 long, and the front lay in the middle of its side.
    assert_eq!(roof["dormers"][0]["place"][0], 4500.0);
    assert_eq!(session.elements().len(), before.0.len());
}

/// A shed roof of 4500 on a sill of 4000. The box takes the right end 300 along, and the roof only by its own
/// outline. Rafters of 80 at 740 at most: (4500 - 80) / 6 is 736.7 for 7 of them, (4800 - 80) / 7 is 674.3 for 8.
#[test]
fn the_offered_line_brings_a_roof_along_that_stayed() {
    let (mut session, _) = Fake::session();
    beam(&mut session, [0.0; 3], [4000.0, 0.0, 0.0], 100.0, 100.0);
    let outline = json!([[4250, 3000, 0], [-250, 3000, 0], [-250, 0, 0], [4250, 0, 0]]);
    let roof = json!({"outline": outline, "shape": "shed", "pitch": 8_f64.to_radians(), "height": 1992,
        "overhang": 300, "high_overhang": 300, "verge": 0, "spacing": 740, "rafter_width": 80,
        "rafter_height": 160, "plate_width": 100, "plate_height": 140, "ridge_width": 100,
        "ridge_height": 140});
    run(&mut session, "roof.create", roof);
    // The lengths along the eaves, and where the rafters lie there.
    let measured = |session: &mut Session| {
        session.wait_idle();
        let (mut long, mut at) = (Vec::new(), Vec::new());
        for item in &session.scene().items {
            let axis = item.frame.point_to_world(DVec3::X) - item.frame.origin();
            let own = session.elements().into_iter().find(|e| e.id == item.id);
            let own = own.unwrap();
            if own.name.contains("parren") {
                at.push(item.frame.origin().x);
            } else if own.name.contains("fette") && axis.x.abs() > 0.99 {
                long.push(own.length.round());
            }
        }
        at.sort_by(f64::total_cmp);
        (long, at)
    };
    let (long, at) = measured(&mut session);
    assert_eq!((long, at.len()), (vec![4500.0; 2], 7));

    let boxed =
        json!({"corner": [3000, -1000, -100], "opposite": [6000, 5000, 4000], "by": [300, 0, 0]});
    let outcome = run(&mut session, "modify.stretch", boxed);
    let mut offers = outcome.notes.iter().filter(|note| note.next.is_some());
    let offer = offers.find(|note| note.de.contains("dachdaten")).unwrap();
    let line = "dachdaten dach=1 umriss=4550;3000;0 -250;3000;0 -250;0;0 4550;0;0";
    assert!(offer.de.contains(line), "{}", offer.de);
    assert!(
        offer.en.contains("roof=1 outline=4550;3000;0"),
        "{}",
        offer.en
    );
    assert_eq!(measured(&mut session).1.len(), 7, "nothing moves unasked");

    let next = offer.next.clone().unwrap();
    run(&mut session, next.id, Value::Object(next.params));
    let (long, at) = measured(&mut session);
    assert_eq!((long, at.len()), (vec![4800.0; 2], 8));
    for pair in at.windows(2) {
        assert!((pair[1] - pair[0] - 4720.0 / 7.0).abs() < 1e-6, "{at:?}");
    }
}

/// A gable roof 3000 deep whose back goes 300 further. With another outline it keeps its pitch and its ridge gets
/// higher, so no line is offered where the ridge was to stay.
#[test]
fn no_line_is_offered_that_would_not_keep_the_ridge() {
    for (keep, is_offered) in [("pitch", true), ("ridge", false), ("height", false)] {
        let (mut session, _) = Fake::session();
        beam(&mut session, [0.0; 3], [0.0, 3000.0, 0.0], 100.0, 100.0);
        let outline = json!([[0, 0, 0], [4500, 0, 0], [4500, 3000, 0], [0, 3000, 0]]);
        let roof = json!({"outline": outline, "pitch": 30_f64.to_radians(), "height": 2500,
            "overhang": 300});
        run(&mut session, "roof.create", roof);
        let boxed = json!({"corner": [-1000, 2000, -100], "opposite": [6000, 5000, 6000],
            "by": [0, 300, 0], "keep": keep});
        let outcome = run(&mut session, "modify.stretch", boxed);
        let mut notes = outcome.notes.iter();
        let note = notes.find(|note| note.de.contains("dachdaten")).unwrap();
        assert_eq!(note.next.is_some(), is_offered, "{keep}: {}", note.de);
        assert!(note.de.contains("umriss"), "{keep}: {}", note.de);
    }
}

/// Of the front, 4000 long, only the end is in the box with the right wall. It goes with that wall and is 4500
/// long then.
#[test]
fn a_wall_that_goes_with_its_neighbour_is_not_said_to_stay() {
    let (mut session, _) = Fake::session();
    let front = json!({"start": [500, 0, 0], "end": [4500, 0, 0], "build_up": "frame"});
    run(&mut session, "wall.create", front);
    let right = json!({"start": [4500, 0, 0], "end": [4500, 3000, 0], "build_up": "frame"});
    run(&mut session, "wall.create", right);
    let side = json!({"corner": [4400, -900, 0], "opposite": [9000, 4000, 0], "by": [500, 0, 0]});
    let outcome = run(&mut session, "modify.stretch", side);
    let notes: Vec<&str> = outcome.notes.iter().map(|note| note.de.as_str()).collect();
    assert!(
        notes.contains(&"Die Nachbarn gehen mit: Wand 1 (4500 lang statt 4000)."),
        "{notes:?}"
    );
    assert!(
        !notes.iter().any(|note| note.contains("nur zum Teil")),
        "{notes:?}"
    );
}

/// Notches without a partner, on the real kernel.
#[cfg(feature = "kernel")]
mod notches {
    use std::sync::Arc;

    use super::*;
    use frato_session::KernelGeometry;

    /// A tie of 80 x 200 from x = 0 to 3000 with a step of 150 x 30 below its start, a seat of 120 x 40
    /// that begins at 1000, and a step of 100 x 50 above its end.
    #[test]
    fn a_step_goes_with_its_end_and_a_seat_stays() {
        let gone = 80.0 * (150.0 * 30.0 + 120.0 * 40.0 / 2.0 + 100.0 * 50.0);
        let ends = |from: i32, to: i32, by: [i32; 3]| json!({"corner": [from, 0, 0], "opposite": [to, 0, 0], "by": by});
        // What moves; how long the tie is then; how far the inner corners of the three notches went.
        let still = [0, 0, 0];
        let cases = [
            (
                ends(2900, 3100, [500, 0, 0]),
                3500.0,
                [still, still, [500, 0, 0]],
            ),
            (
                ends(2900, 3100, [-400, 0, 0]),
                2600.0,
                [still, still, [-400, 0, 0]],
            ),
            (
                ends(-100, 100, [-300, 0, 0]),
                3300.0,
                [[-300, 0, 0], still, still],
            ),
            (ends(-100, 3100, [70, 0, 20]), 3000.0, [[70, 0, 20]; 3]),
        ];
        for (how, long, went) in cases {
            let mut session = Session::new(Arc::new(KernelGeometry));
            let tie = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
            for notch in [
                json!({"length": 150.0, "depth": 30.0}),
                json!({"at": 1000.0, "length": 120.0, "depth": 40.0, "corner": 90.0}),
                json!({"side": "top", "end": "end", "length": 100.0, "depth": 50.0}),
            ] {
                recess(&mut session, tie, notch);
            }
            run(&mut session, "modify.stretch", how.clone());
            assert!(sound(&mut session), "{how}");
            assert_eq!(length(&session, tie), long, "{how}");
            let (volume, corners) = wood(&mut session, tie);
            assert!((volume - (long * 80.0 * 200.0 - gone)).abs() < 0.5, "{how}");
            let inner = [[150, 0, 30], [1090, 0, 40], [2900, 0, 150]];
            for ([x, y, z], [dx, dy, dz]) in inner.into_iter().zip(went) {
                let corner = [x + dx, y + dy, z + dz].map(|at| at * 100);
                assert!(corners.contains(&corner), "{how}: {corner:?}");
            }
        }
    }

    /// The roof of [`a_roof_says_what_became_of_its_ridge_and_its_pitch`], one rafter drawn from its foot
    /// and one from its head. Each has a notch for a purlin that is not drawn, 2600 from its foot and so nearer to its head.
    #[test]
    fn a_notch_keeps_its_distance_from_the_foot_of_a_rafter() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let feet = ["start", "end"];
        let sides = [
            (120.0, [-504.0, 20.0, 2432.0], [3096.0, 20.0, 5132.0]),
            (6000.0, [2904.0, 20.0, 5132.0], [6504.0, 20.0, 2432.0]),
        ];
        let sides = sides.map(|(x, from, to)| {
            let purlin = ([x, -1000.0, 2700.0], [x, 2000.0, 2700.0]);
            let purlin = beam(&mut session, purlin.0, purlin.1, 120.0, 160.0);
            let rafter = beam(&mut session, from, to, 80.0, 160.0);
            let seat = json!({"rafter": rafter, "purlin": purlin, "depth": 40});
            run(&mut session, "joint.birdsmouth", seat);
            (purlin, rafter)
        });
        let ridge = json!({"first": sides[0].1, "second": sides[1].1});
        run(&mut session, "joint.ridge", ridge);
        let notches: Vec<u64> = (0..2)
            .map(|side| {
                let notch =
                    json!({"end": feet[side], "at": 2600.0, "length": 100.0, "depth": 30.0});
                recess(&mut session, sides[side].1, notch)
            })
            .collect();
        let before = sides.map(|(_, rafter)| wood(&mut session, rafter).0);
        for (keep, by) in [("pitch", 1245), ("height", 2490), ("ridge", 1245)] {
            let how = json!({"elements": [sides[1].0], "by": [by, 0, 0], "keep": keep});
            run(&mut session, "modify.stretch", how);
            assert!(sound(&mut session), "{keep}");
            for side in 0..2 {
                let long = length(&session, sides[side].1);
                let notch = joint_params(&session, notches[side]);
                // It is told from the end that it was counted from.
                assert_eq!(notch["end"], feet[side], "{keep}: {notch}");
                let from_foot = notch["at"].as_f64().unwrap();
                assert!((from_foot - 2600.0).abs() < 1e-6, "{keep}: {notch}");
                // With the pitch kept the ridge goes 622.5 aside, and 5 in 4 of it along each rafter.
                if keep == "pitch" {
                    let further = 622.5 * 5.0 / 4.0;
                    assert!((long - 4500.0 - further).abs() < 1e-6, "{long}");
                    let (volume, _) = wood(&mut session, sides[side].1);
                    let gained = volume - before[side] - further * 80.0 * 160.0;
                    assert!(gained.abs() < 0.5, "{gained}");
                }
            }
            run(&mut session, "edit.undo", json!({}));
        }
    }
}

/// A timber along X, 3000 long, 80 wide and 200 high, a round one of 100 above it, and an angular panel:
/// 2000 x 500 with 500 x 500 on its left end, 20 thick. Each box is worked out by hand.
#[test]
fn each_part_gets_its_own_length_width_and_height() {
    let timber = |session: &mut Session| beam(session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    let round = |session: &mut Session| {
        let round = json!({"start": [0, 0, 500], "end": [0, 0, 1500], "diameter": 100});
        made(&run(session, "beam.round", round), "element")
    };
    let panel = |session: &mut Session| {
        let corners = json!([
            [0, 0, 0],
            [2000, 0, 0],
            [2000, 500, 0],
            [500, 500, 0],
            [500, 1000, 0],
            [0, 1000, 0]
        ]);
        let panel = json!({"points": corners, "thickness": 20});
        made(&run(session, "panel.outline", panel), "element")
    };
    type Draw<'a> = &'a dyn Fn(&mut Session) -> u64;
    let cases: [(Draw<'_>, Value, [f64; 3], [f64; 3]); 14] = [
        (
            &timber,
            json!({"change": 500}),
            [0.0, 0.0, 0.0],
            [3500.0, 80.0, 200.0],
        ),
        (
            &timber,
            json!({"measure": 2400, "end": "start"}),
            [600.0, 0.0, 0.0],
            [3000.0, 80.0, 200.0],
        ),
        (
            &timber,
            json!({"way": "width", "change": 20}),
            [0.0, -10.0, 0.0],
            [3000.0, 90.0, 200.0],
        ),
        (
            &timber,
            json!({"way": "height", "measure": 240, "stays": "top"}),
            [0.0, 0.0, -40.0],
            [3000.0, 80.0, 200.0],
        ),
        // The side on the left, seen from the start, is the one at y = 80.
        (
            &timber,
            json!({"way": "width", "change": 20, "stays": "left"}),
            [0.0, -20.0, 0.0],
            [3000.0, 80.0, 200.0],
        ),
        (
            &round,
            json!({"measure": 1200}),
            [0.0, 0.0, 500.0],
            [100.0, 100.0, 1700.0],
        ),
        (
            &round,
            json!({"way": "width", "change": 20}),
            [-10.0, -10.0, 500.0],
            [110.0, 110.0, 1500.0],
        ),
        (
            &panel,
            json!({"change": 500}),
            [0.0, 0.0, 0.0],
            [2500.0, 1000.0, 20.0],
        ),
        (
            &panel,
            json!({"measure": 1800, "end": "start"}),
            [200.0, 0.0, 0.0],
            [2000.0, 1000.0, 20.0],
        ),
        (
            &panel,
            json!({"way": "width", "change": 100, "stays": "left"}),
            [0.0, -100.0, 0.0],
            [2000.0, 1000.0, 20.0],
        ),
        (
            &panel,
            json!({"way": "thickness", "change": 10, "stays": "bottom"}),
            [0.0, 0.0, 0.0],
            [2000.0, 1000.0, 30.0],
        ),
        (
            &panel,
            json!({"way": "height", "measure": 10}),
            [0.0, 0.0, 0.0],
            [2000.0, 1000.0, 10.0],
        ),
        // It gets thicker away from the face it was drawn on, unless the other one is to stay.
        (
            &panel,
            json!({"way": "thickness", "measure": 22}),
            [0.0, 0.0, 0.0],
            [2000.0, 1000.0, 22.0],
        ),
        (
            &panel,
            json!({"way": "thickness", "measure": 22, "stays": "top"}),
            [0.0, 0.0, -2.0],
            [2000.0, 1000.0, 20.0],
        ),
    ];
    for (draw, params, low, high) in cases {
        let (mut session, _) = Fake::session();
        let id = draw(&mut session);
        run(&mut session, "edit.select", json!({"mode": "all"}));
        run(&mut session, "modify.stretch", params.clone());
        let place = session.place(id).unwrap();
        let ends = place.low.iter().zip(low).chain(place.high.iter().zip(high));
        let off = ends
            .map(|(found, own)| (found - own).abs())
            .fold(0.0, f64::max);
        assert!(off < 1e-6, "{params}: {place:?}");
    }

    // The step of the panel keeps its shape: 2500 x 500 and 500 x 500 are 1.5 m2 of 20 mm.
    let (mut session, _) = Fake::session();
    let id = panel(&mut session);
    run(
        &mut session,
        "modify.stretch",
        json!({"elements": [id], "change": 500}),
    );
    session.wait_idle();
    let parts = session.list("production", None).unwrap();
    let volume = parts
        .columns
        .iter()
        .position(|own| own.key == "volume_each")
        .unwrap();
    let Cell::Number { value: volume, .. } = parts.rows[0].cells[volume] else {
        panic!("{:?}", parts.rows);
    };
    assert!((volume - 0.03).abs() < 1e-9, "{volume}");

    // One step for all, each by itself, and what has no thickness is named.
    let post = timber(&mut session);
    let both = json!({"elements": [id, post], "way": "thickness", "measure": 30});
    let outcome = run(&mut session, "modify.stretch", both);
    assert_eq!(
        german(&outcome),
        ["Eine Dicke haben nur Platten. Diese haben Breite und Höhe: #2."]
    );
    assert_eq!(outcome.value["changed"], json!([id]));
}

/// A timber from x = 1000 to 4000, 80 wide and 200 high, and one beside it that was drawn from x = 5500 back to 2000.
/// What is nearer to the point goes there, seen along the measure, and in a drawing turned by 23° it is the same.
#[test]
fn a_part_is_stretched_up_to_a_point() {
    let (low, high) = ([1000.0, 0.0, 0.0], [4000.0, 80.0, 200.0]);
    let cases = [
        (
            json!({"way": "length", "to": [5000, 700, 0]}),
            low,
            [5000.0, 80.0, 200.0],
        ),
        (
            json!({"way": "length", "to": [5000, 700]}),
            low,
            [5000.0, 80.0, 200.0],
        ),
        (
            json!({"way": "length", "to": [500, 0, 900]}),
            [500.0, 0.0, 0.0],
            high,
        ),
        (
            json!({"way": "length", "to": [1500, 0, 0]}),
            [1500.0, 0.0, 0.0],
            high,
        ),
        (
            json!({"way": "length", "to": [1500, 0, 0], "end": "end"}),
            low,
            [1500.0, 80.0, 200.0],
        ),
        (
            json!({"way": "width", "to": [0, 130, 0]}),
            low,
            [4000.0, 130.0, 200.0],
        ),
        (
            json!({"way": "width", "to": [0, -20]}),
            [1000.0, -20.0, 0.0],
            high,
        ),
        (
            json!({"way": "height", "to": [0, 0, 260]}),
            low,
            [4000.0, 80.0, 260.0],
        ),
        (
            json!({"way": "height", "to": [0, 0, -30]}),
            [1000.0, 0.0, -30.0],
            high,
        ),
    ];
    for degrees in [0.0, 23.0_f64] {
        let turn = |x: f64, y: f64| {
            let (s, c) = degrees.to_radians().sin_cos();
            (x * c - y * s, x * s + y * c)
        };
        let draw = |session: &mut Session, from: f64, to: f64, y: f64| {
            let ends = [turn(from, y), turn(to, y)].map(|(x, y)| [x, y, 0.0]);
            beam(session, ends[0], ends[1], 80.0, 200.0)
        };
        let turned = |mut params: Value| {
            let to: Vec<f64> = serde_json::from_value(params["to"].take()).unwrap();
            let (x, y) = turn(to[0], to[1]);
            params["to"] = json!([&[x, y], &to[2..]].concat());
            params
        };
        // The corner at the start and the one opposite, in the drawing as it was before it was turned.
        let corners = |session: &mut Session, id: u64| {
            session.wait_idle();
            let elements = session.elements();
            let own = elements.iter().find(|own| own.id == id).unwrap();
            let scene = session.scene();
            let frame = scene.items.iter().find(|item| item.id == id).unwrap().frame;
            let far = DVec3::new(length(session, id), own.width, own.height);
            let (s, c) = degrees.to_radians().sin_cos();
            [DVec3::ZERO, far].map(|local| {
                let at = frame.point_to_world(local);
                DVec3::new(at.x * c + at.y * s, at.y * c - at.x * s, at.z)
            })
        };
        for (params, low, high) in &cases {
            let (mut session, _) = Fake::session();
            let id = draw(&mut session, 1000.0, 4000.0, 0.0);
            let mut params = turned(params.clone());
            params["elements"] = json!([id]);
            run(&mut session, "modify.stretch", params.clone());
            let is = corners(&mut session, id);
            let off = is[0].distance((*low).into()) + is[1].distance((*high).into());
            assert!(off < 1e-6, "{degrees}° {params}: {is:?}");
        }
        let (mut session, _) = Fake::session();
        let ids = [
            draw(&mut session, 1000.0, 4000.0, 0.0),
            draw(&mut session, 5500.0, 2000.0, 700.0),
        ];
        let params = turned(json!({"elements": ids, "way": "length", "to": [5000, 0, 0]}));
        run(&mut session, "modify.stretch", params);
        // The second one was drawn the other way: its width goes to smaller y.
        let (first, second) = (corners(&mut session, ids[0]), corners(&mut session, ids[1]));
        let off = first[1].distance(DVec3::new(5000.0, 80.0, 200.0))
            + second[0].distance(DVec3::new(5000.0, 700.0, 0.0))
            + second[1].distance(DVec3::new(2000.0, 620.0, 200.0));
        assert!(off < 1e-6, "{degrees}°: {first:?} {second:?}");
        // How high a point without a height lies nobody knows.
        let flat = turned(json!({"elements": ids, "way": "height", "to": [5000, 0]}));
        let before = drawn(&session);
        assert!(session.execute("modify.stretch", &flat).is_err());
        assert_eq!(drawn(&session), before);
    }
}

/// Two timbers from x = 0 to 3000, one at y = 0 and one at y = 500, and a third at y = 1000 that was drawn the other
/// way round. If the point lies at one of them, each changes at its own end that is nearer to the point.
#[test]
fn the_end_next_to_the_point_changes_also_for_a_length() {
    let (low, high) = ((-100.0, 3000.0), (0.0, 3100.0));
    for (told, expected) in [
        (json!({"near": [10, 0, 0]}), [low; 3]),
        (json!({"near": [1400, 580, 200]}), [low; 3]),
        (json!({"near": [1600, 580, 200]}), [high; 3]),
        (json!({"near": [10, 0, 0], "end": "end"}), [high, high, low]),
        (
            json!({"near": [2990, 0, 0], "end": "start"}),
            [low, low, high],
        ),
    ] {
        for (command, change) in [("modify.length", "by"), ("modify.stretch", "change")] {
            let (mut session, _) = Fake::session();
            let ids = [
                (0.0, [0.0, 3000.0]),
                (500.0, [0.0, 3000.0]),
                (1000.0, [3000.0, 0.0]),
            ];
            let ids = ids.map(|(y, [from, to])| {
                beam(&mut session, [from, y, 0.0], [to, y, 0.0], 80.0, 200.0)
            });
            let mut params = told.clone();
            params["elements"] = json!(ids);
            params[change] = json!(100);
            run(&mut session, command, params);
            let found = ids.map(|id| session.place(id).unwrap());
            let found = found.map(|place| (place.low[0], place.high[0]));
            assert_eq!(found, expected, "{command} {told}");
        }
    }
    // A rafter that rises 4000 over 3000, and below it the top of a post, 1000 high: in the box around the rafter, but
    // 1500 * 0.8 - 1000 * 0.6 = 600 below its axis. Such a point says nothing about the ends of the rafter.
    let (mut session, _) = Fake::session();
    let id = beam(&mut session, [0.0; 3], [3000.0, 0.0, 4000.0], 80.0, 200.0);
    let post = [1500, 0, 1000];
    for (command, params, expected) in [
        ("modify.length", json!({"by": 100}), "end"),
        ("modify.length", json!({"by": 100, "near": post}), "near"),
        (
            "modify.stretch",
            json!({"change": 100, "near": post}),
            "near",
        ),
    ] {
        let mut told = params.clone();
        told["elements"] = json!([id]);
        let refused = run_err(&mut session, command, told);
        assert!(
            matches!(refused, CommandError::BadParameter { name, .. } if name == expected),
            "{command} {params}"
        );
    }
}

#[test]
fn a_stretch_that_makes_no_sense_is_refused() {
    let (mut session, _) = Fake::session();
    let id = beam(&mut session, [0.0; 3], [3000.0, 0.0, 0.0], 80.0, 200.0);
    let wall = json!({"start": [0, 5000, 0], "end": [3000, 5000, 0], "height": 2500});
    run(&mut session, "wall.create", wall);
    let whole = session.constructions().remove(0).elements;
    // The side from 0 to 1000 has its middle at 500. At 300 its end lies before the tip at 400, which stays.
    let tip = json!({"points": [[0, 0, 0], [1000, 0, 0], [400, 500, 0]], "thickness": 20});
    let tip = made(&run(&mut session, "panel.outline", tip), "element");
    for (params, words) in [
        (
            json!({"elements": [tip], "measure": 300}),
            "kann nicht 300,0 bekommen: Eine Ecke des Umrisses, die stehen bleibt, reicht weiter, es wären 400,0",
        ),
        (json!({"elements": [id]}), "Es fehlt die Änderung"),
        (
            json!({"elements": [id], "change": 1, "measure": 5}),
            "nicht beides",
        ),
        (json!({"elements": [id], "measure": -5}), "größer als null"),
        (
            json!({"elements": [id], "change": -3000}),
            "bliebe nichts übrig: Das Maß ist nur 3000",
        ),
        (
            json!({"elements": [id], "way": "thickness", "change": 5}),
            "Eine Dicke haben nur Platten",
        ),
        (
            json!({"elements": [id], "change": 5, "along": "x"}),
            "passt nicht zu den anderen",
        ),
        (
            json!({"elements": [id], "way": "box", "along": "x", "distance": 5}),
            "fehlt die erste Ecke",
        ),
        (
            json!({"elements": whole, "change": 500}),
            "Wand 1 ist ganz gewählt",
        ),
    ] {
        let before = fingerprint(&session);
        let error = run_err(&mut session, "modify.stretch", params.clone());
        let (CommandError::BadParameter { message, .. }
        | CommandError::Refused(message)
        | CommandError::NotAvailable(message)) = &error
        else {
            panic!("{error:?}");
        };
        assert!(message.de.contains(words), "{params}: {error:?}");
        assert_eq!(before, fingerprint(&session));
    }
}

/// A beam of 1000 x 120 x 120 along X with a blind bore of 60 in the middle of its start, and where that bore
/// is after what moves this end, or does not.
#[test]
fn a_bore_begins_at_the_end_of_its_timber_wherever_that_goes() {
    let drawn = || {
        let (mut session, _) = Fake::session();
        let id = beam(&mut session, [0.0; 3], [1000.0, 0.0, 0.0], 120.0, 120.0);
        let bore = json!({"elements": [id], "start": [0, 60, 60], "direction": [1, 0, 0],
            "diameter": 20, "depth": 60});
        let bore = made(&run(&mut session, "joint.drill", bore), "joint");
        (session, id, bore)
    };
    let place = |session: &Session, bore: u64| {
        let params = joint_params(session, bore);
        let depth = params["depth"].as_f64().unwrap();
        (start(session, bore)[0], depth)
    };
    let boxed = json!({"corner": [-10, -10, -10], "opposite": [10, 200, 200], "by": [-100, 0, 0]});
    for (command, params, x) in [
        (
            "modify.stretch",
            json!({"change": 100, "end": "start"}),
            -100.0,
        ),
        (
            "modify.stretch",
            json!({"measure": 900, "end": "start"}),
            100.0,
        ),
        ("modify.stretch", json!({"change": 100, "end": "end"}), 0.0),
        ("modify.length", json!({"by": 100, "end": "start"}), -100.0),
        ("modify.stretch", boxed, -100.0),
    ] {
        let (mut session, id, bore) = drawn();
        let mut given = params.clone();
        if given["corner"].is_null() {
            given["elements"] = json!([id]);
        }
        run(&mut session, command, given);
        assert_eq!(place(&session, bore), (x, 60.0), "{command} {params}");
    }
}

/// A change and its opposite leave a bore where it was drilled, to 0.001 mm, and as deep. The beam is 120 x 120 and
/// lies along X from 0 to 2000, with y and z from 0 to 120. The bore begins on top at x = 500 and goes 60 down, or
/// at the start and goes 500 along the beam. Round timbers and other widths of the neighbour are in `bores.rs`.
#[test]
fn a_change_taken_back_leaves_every_bore_as_it_was() {
    const TOP: ([f64; 3], [f64; 3], f64) = ([500.0, 60.0, 120.0], [0.0, 0.0, -1.0], 60.0);
    const ALONG: ([f64; 3], [f64; 3], f64) = ([0.0, 60.0, 60.0], [1.0, 0.0, 0.0], 500.0);
    // The other timber and the joint that is made before the bore.
    type Before = Option<([[f64; 3]; 2], &'static str)>;
    // A timber across the start, whose side is at x = 100 and which is as thick as the beam.
    let beside: Before = Some(([[100.0, -500.0, 0.0], [100.0, 500.0, 0.0]], "joint.trim"));
    // One of the same height that crosses the beam from x = 1440 to 1560. The lap takes the upper 60 of the beam.
    let across: Before = Some((
        [[1560.0, -500.0, 0.0], [1560.0, 500.0, 0.0]],
        "joint.half_lap",
    ));
    let at_cut = ([100.0, 60.0, 60.0], [1.0, 0.0, 0.0], 60.0);
    // What is there before, the bore, the command there and the one back, with "BEAM", "OTHER" and "JOINT" for
    // the numbers, where the bore begins in between, and whether it came out there and is told on the way back.
    let cases = [
        // About the axis: 50 high the beam reaches from 35 to 85, thinner than the bore is deep.
        (
            None,
            TOP,
            (
                "modify.section",
                json!({"elements": ["BEAM"], "height": 50}),
            ),
            (
                "modify.section",
                json!({"elements": ["BEAM"], "height": 120}),
            ),
            [500.0, 60.0, 85.0],
            true,
        ),
        // 50 of wood are left above a recess of 70.
        (
            None,
            TOP,
            (
                "joint.recess",
                json!({"elements": ["BEAM"], "side": "bottom", "at": 400, "length": 200, "depth": 70}),
            ),
            ("joint.delete", json!({"joint": "JOINT"})),
            TOP.0,
            true,
        ),
        (
            None,
            ALONG,
            (
                "modify.length",
                json!({"elements": ["BEAM"], "end": "end", "by": -1700}),
            ),
            (
                "modify.length",
                json!({"elements": ["BEAM"], "end": "end", "by": 1700}),
            ),
            ALONG.0,
            true,
        ),
        (
            beside,
            at_cut,
            (
                "modify.move",
                json!({"elements": ["OTHER"], "by": [-30, 0, 0]}),
            ),
            (
                "modify.move",
                json!({"elements": ["OTHER"], "by": [30, 0, 0]}),
            ),
            [70.0, 60.0, 60.0],
            false,
        ),
        (
            beside,
            at_cut,
            ("joint.edit", json!({"joint": "JOINT", "enabled": false})),
            ("joint.edit", json!({"joint": "JOINT", "enabled": true})),
            // Without the cut the timber begins at 0.
            [0.0, 60.0, 60.0],
            false,
        ),
        // The lap goes over the bore, whose 60 are all in what it takes away.
        (
            across,
            TOP,
            (
                "modify.move",
                json!({"elements": ["OTHER"], "by": [-1000, 0, 0]}),
            ),
            (
                "modify.move",
                json!({"elements": ["OTHER"], "by": [1000, 0, 0]}),
            ),
            TOP.0,
            false,
        ),
    ];
    for (before, (from, direction, depth), there, back, between, is_told) in cases {
        let (mut session, _) = Fake::session();
        let id = beam(&mut session, [0.0; 3], [2000.0, 0.0, 0.0], 120.0, 120.0);
        let (mut other, mut joint) = (0, 0);
        if let Some(([start, end], kind)) = before {
            other = beam(&mut session, start, end, 120.0, 120.0);
            let pair = match kind {
                "joint.trim" => json!({"guest": id, "host": other}),
                _ => json!({"first": id, "second": other}),
            };
            joint = made(&run(&mut session, kind, pair), "joint");
        }
        let drill = json!({"elements": [id], "start": from, "direction": direction, "diameter": 20,
            "depth": depth});
        let bore = made(&run(&mut session, "joint.drill", drill), "joint");
        let what = format!("{there:?}");
        for (n, ((command, params), at)) in [(there, between), (back, from)].into_iter().enumerate()
        {
            let text = params.to_string().replace("\"BEAM\"", &id.to_string());
            let text = text.replace("\"OTHER\"", &other.to_string());
            let text = text.replace("\"JOINT\"", &joint.to_string());
            let outcome = run(&mut session, command, serde_json::from_str(&text).unwrap());
            if command == "joint.recess" {
                joint = outcome.value["joints"][0].as_u64().unwrap();
            }
            let is = start(&session, bore);
            let is_there = is.iter().zip(at).all(|(is, at)| (is - at).abs() < 1e-3);
            assert!(is_there, "{what}: {is:?}, not {at:?}");
            assert_eq!(
                joint_params(&session, bore)["depth"],
                json!(depth),
                "{what}"
            );
            let told = german(&outcome);
            let told = told
                .iter()
                .any(|note| note.contains("jetzt nicht mehr, ihre Tiefe bleibt"));
            assert_eq!(told, is_told && n == 1, "{what}: {outcome:?}");
        }
    }
}

/// Cuts made by hand at rafters of a roof that gets another pitch: 35 degrees and then 45.
#[test]
fn hand_cuts_at_the_rafters_of_a_roof_stay_plumb() {
    let (mut session, _) = Fake::session();
    let s = &mut session;
    let outline = [[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]];
    let old = 35_f64.to_radians();
    let roof = json!({"outline": outline, "pitch": old, "height": 2500, "overhang": 500});
    run(s, "roof.create", roof);
    // Four rafters of side 1, which begin at the eaves.
    let all = drawn(s).into_iter();
    let own = all.filter(|e| e.name == "Sparren" && s.place(e.id).unwrap().axis[1] > 0.0);
    let own: Vec<_> = own.take(4).collect();
    let foot = json!({"element": own[0].id, "end": "start", "tilt": old});
    let foot = made(&run(s, "joint.end_cut", foot), "joint");
    let other = json!({"element": own[1].id, "end": "start", "tilt": 0.1});
    let other = made(&run(s, "joint.end_cut", other), "joint");
    // 200 down from the head.
    let place = s.place(own[2].id).unwrap();
    let (from, to) = (place.start, place.end);
    let at: Vec<f64> = (0..3)
        .map(|i| to[i] - (to[i] - from[i]) * 200.0 / own[2].length)
        .collect();
    let plane = json!({"elements": [own[2].id], "point": at, "normal": [0, to[1] - from[1], 0], "keep": from});
    let head = run(s, "joint.plane_cut", plane);
    let head = head.value["joints"][0].as_u64().unwrap();
    // The plumb cut that the roof itself made at the eaves of the fourth, 50 further in.
    let normal = |joint: &JointView| -> [f64; 3] {
        serde_json::from_value(joint.params["normal"].clone()).unwrap()
    };
    let joints = s.joints().into_iter();
    let mut cuts =
        joints.filter(|j| j.edit_command == "joint.plane_cut" && j.elements.contains(&own[3].id));
    let eaves = cuts.find(|j| normal(j)[2].abs() < 1e-9).unwrap();
    let mut point: [f64; 3] = serde_json::from_value(eaves.params["point"].clone()).unwrap();
    point[1] += 50.0;
    run(
        s,
        "joint.edit",
        json!({"joint": eaves.id, "params": {"point": point}}),
    );
    let out = run(s, "roof.edit", json!({"pitch": 45_f64.to_radians()}));
    let kept = format!(
        "Endschnitte, die weder lotrecht noch waagerecht waren, behalten ihren Winkel zum Holz: #{} Sparren (Anfang)",
        own[1].id
    );
    assert!(german(&out).contains(&kept.as_str()), "{:?}", out.notes);
    let joints = s.joints();
    let tilt = |id: u64| {
        let joint = joints.iter().find(|joint| joint.id == id).unwrap();
        joint.params["tilt"].as_f64().unwrap()
    };
    assert!((tilt(foot) - 45_f64.to_radians()).abs() < 1e-9);
    assert!((tilt(other) - 0.1).abs() < 1e-9);
    for id in [head, eaves.id] {
        let normal = normal(joints.iter().find(|joint| joint.id == id).unwrap());
        assert!(
            normal[2].abs() < 1e-9 && normal[1].abs() > 0.999,
            "{normal:?}"
        );
    }
}

/// A roof of 10 000 by 6000 with a pitch of 3 in 4 (cosine 0.8) and eaves at y = -500, its ridge at 3000. The rafter at
/// x = 5000 is cut plumb by hand at 2800 and at -400, 200 from the ridge and 100 from the eaves. The one at 1937 has a notch over
/// its last 300 and one that is said to begin 2000 from the foot, where it stays. What belongs to an end goes with it if it is still the ridge or the eaves:
/// - Another 400 of overhang make the rafters 400 / 0.8 = 500 longer at the foot.
/// - A house 1000 deeper has its ridge at 3500.
/// - With 45 degrees behind, the top of the rafters lies 160 / cos over the plates (notched by 40 of 200), 200 in front and
///   226.27 behind. So 0.75 y + 200 = 6000 - y + 226.27, and the ridge is at 3443.58.
/// - A window ends the rafter at 5000 below it. The cut stays where it is, and so it does when the foot then moves.
#[test]
fn what_was_cut_by_hand_goes_with_an_end_only_while_that_is_the_same() {
    let edit = |params: Value| ("roof.edit", params);
    let wider = edit(json!({"overhang": 900}));
    let window = json!({"side": 1, "position": 5000, "up": 1700, "width": 900, "length": 1100});
    let window = ("roof.opening", window);
    let deeper = [[0, 0, 0], [10_000, 0, 0], [10_000, 7000, 0], [0, 7000, 0]];
    let steep = json!({"side": 3, "pitch": 45_f64.to_radians()});
    // The changes, and where both cuts lie then.
    let cases = [
        ("overhang", vec![wider.clone()], [2800.0, -800.0]),
        ("window", vec![window.clone()], [2800.0, -400.0]),
        ("both", vec![window, wider], [2800.0, -800.0]),
        (
            "deeper",
            vec![edit(json!({"outline": deeper}))],
            [3300.0, -400.0],
        ),
        ("steep behind", vec![edit(steep)], [3243.58, -400.0]),
    ];
    for (name, changes, expected) in cases {
        let (mut session, _) = Fake::session();
        let s = &mut session;
        let outline = [[0, 0, 0], [10_000, 0, 0], [10_000, 6000, 0], [0, 6000, 0]];
        let roof =
            json!({"outline": outline, "pitch": 0.75_f64.atan(), "height": 2620, "overhang": 500});
        run(s, "roof.create", roof);
        let rafter = |s: &Session, x: f64| {
            let mut all = drawn(s).into_iter().filter(|e| e.name == "Sparren");
            let found = all.find(|e| {
                let place = s.place(e.id).unwrap();
                place.axis[1] > 0.0 && (place.start[0] - x).abs() < 50.0
            });
            found.unwrap().id
        };
        let (cut, notched) = (rafter(s, 5000.0), rafter(s, 1937.0));
        let cuts = [2800.0, -400.0].map(|y| {
            let plane = json!({"elements": [cut], "point": [5000, y, 4000], "normal": [0, 1, 0],
                "keep": [5000, 1000, 4000]});
            let made = run(s, "joint.plane_cut", plane);
            made.value["joints"][0].as_u64().unwrap()
        });
        let [head, middle] = [("end", 0), ("start", 2000)].map(|(end, at)| {
            let notch = json!({"elements": [notched], "side": "top", "end": end, "at": at,
                "length": 300, "depth": 50});
            let made = run(s, "joint.recess", notch);
            made.value["joints"][0].as_u64().unwrap()
        });
        for (command, params) in changes {
            run(s, command, params);
        }
        let places = cuts.map(|id| joint_params(s, id)["point"][1].as_f64().unwrap());
        for (is, expected) in places.iter().zip(expected) {
            assert!((is - expected).abs() < 0.01, "{name}: {places:?}");
        }
        let number = |id: u64, key: &str| joint_params(s, id)[key].as_f64().unwrap();
        assert!((number(head, "length") - 300.0).abs() < 0.01, "{name}");
        assert!((number(middle, "at") - 2000.0).abs() < 0.01, "{name}");
    }
}

/// The length in the part list of the element of this name.
fn sawn(session: &mut Session, name: &str) -> f64 {
    // The cuts are worked out in the background.
    session.wait_idle();
    let parts = session.list("production", None).unwrap();
    let column = |key: &str| parts.columns.iter().position(|c| c.key == key).unwrap();
    let (names, lengths) = (column("name"), column("length"));
    let own = |cell: &Cell| matches!(cell, Cell::Text(text) if text == name);
    let row = parts.rows.iter().find(|row| own(&row.cells[names]));
    let Cell::Number { value, .. } = row.unwrap().cells[lengths] else {
        panic!("{name}")
    };
    value
}

/// The foot of a hip rafter is cut level by hand 60 over its lower corner, beside the two plumb cuts of the roof. With another
/// pitch on one side the hip runs elsewhere and the roof makes these cuts anew. The level one stays 60 over the corner, there and
/// back. With a plumb cut by hand, 170 along the rafter from the upper edge, that one keeps the corner with the level one.
/// Either way the rafter is as long as before when the pitch is.
#[test]
fn a_level_cut_at_the_foot_of_a_hip_rafter_comes_back() {
    for plumb in [None, Some(170.0)] {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        let outline = [[0, 0, 0], [8000, 0, 0], [8000, 7000, 0], [0, 7000, 0]];
        let roof = json!({"outline": outline, "pitch": 0.6, "height": 2600, "shape": "hip"});
        run(s, "roof.create", roof);
        let mut all = drawn(s).into_iter().filter(|e| e.name == "Gratsparren");
        let hip = all
            .find(|e| {
                let [x, y, _] = s.place(e.id).unwrap().start;
                x < 0.0 && y < 0.0
            })
            .unwrap();
        run(
            s,
            "edit.attributes",
            json!({"elements": [hip.id], "name": "Hip"}),
        );
        let place = s.place(hip.id).unwrap();
        let ([x, y, z], along) = (place.start, place.axis);
        if let Some(far) = plumb {
            // Square to the rafter and upwards, times its height.
            let flat = along[0].hypot(along[1]);
            let up = [0, 1].map(|i| -along[2] * along[i] / flat);
            let up = [up[0], up[1], flat].map(|part| part * hip.height);
            let at = |far: f64| [0, 1, 2].map(|i| place.start[i] + up[i] + along[i] * far);
            let plane = json!({"elements": [hip.id], "point": at(far),
                "normal": [along[0], along[1], 0.0], "keep": at(3000.0)});
            run(s, "joint.plane_cut", plane);
        }
        let plane = json!({"elements": [hip.id], "point": [x, y, z + 60.0], "normal": [0, 0, 1],
            "keep": [x, y, z + 600.0]});
        let made = run(s, "joint.plane_cut", plane);
        let level = made.value["joints"][0].as_u64().unwrap();
        let before = sawn(s, "Hip");
        for (side, pitch) in [(Some(1), 0.8), (Some(1), 0.6), (None, 0.8), (None, 0.6)] {
            let mut change = json!({"pitch": pitch});
            if let Some(side) = side {
                change["side"] = json!(side);
            }
            run(s, "roof.edit", change);
            let what = format!("{plumb:?}, {side:?}, {pitch}");
            let corner = s.place(hip.id).unwrap().start[2];
            let high = joint_params(s, level)["point"][2].as_f64().unwrap() - corner;
            assert!(
                plumb.is_some() || (high - 60.0).abs() < 0.1,
                "{what}: {high}"
            );
            let is = sawn(s, "Hip");
            assert!(
                pitch > 0.6 || (is - before).abs() < 0.1,
                "{what}: {is}, not {before}"
            );
        }
    }
}

/// An L-shaped roof with hips over outlines of 9000 by 9000 and wings 5000 wide. The rafter of side 1 next to the wing leans
/// against the ridge with its head. With another pitch on that side it ends far below at a hip. A notch over its last 300 does
/// not go there; it does not touch the rafter any more, and that is told.
#[test]
fn a_notch_does_not_go_to_another_end_with_another_pitch() {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let s = &mut session;
    let outline = [
        [0, 0, 0],
        [9000, 0, 0],
        [9000, 5000, 0],
        [5000, 5000, 0],
        [5000, 9000, 0],
        [0, 9000, 0],
    ];
    let roof = json!({"outline": outline, "pitch": 0.6, "height": 2600, "shape": "hip"});
    run(s, "roof.create", roof);
    let head = |s: &Session, id: u64| s.place(id).unwrap().end;
    let mut all = drawn(s).into_iter().filter(|e| e.name == "Sparren");
    let rafter = all
        .find(|e| {
            let [x, y, _] = head(s, e.id);
            (x - 3340.0).abs() < 50.0 && (2400.0..2700.0).contains(&y)
        })
        .unwrap();
    let notch = json!({"elements": [rafter.id], "side": "top", "end": "end", "at": 0, "length": 300,
        "depth": 50});
    let made = run(s, "joint.recess", notch);
    let notch = made.value["joints"][0].as_u64().unwrap();
    let name = json!({"elements": [rafter.id], "name": "Rafter"});
    run(s, "edit.attributes", name);
    run(s, "roof.edit", json!({"side": 1, "pitch": 0.75}));
    assert!(head(s, rafter.id)[1] < 1000.0);
    // It is sawn as long as it is drawn.
    let is = sawn(s, "Rafter");
    let drawn = length(s, rafter.id);
    assert!((is - drawn).abs() < 0.1, "{is}, not {drawn}");
    let found = run(s, "model.check", json!({}));
    let found = found.value["findings"].as_array().unwrap().iter();
    let mut found = found.filter(|find| find["joint"] == json!(notch));
    assert!(found.next().is_some());
}

/// Sills of walls are cut by hand along their length 200 before an end. A door and a joint between two elements split the sill,
/// and the cut stays on the building: the first piece runs up to the jamb at 3000, or, with elements of at most 3500, to the
/// fifth stud of 625 at 3125, of which the cut at the start takes 200. The other cut goes to the piece behind.
#[test]
fn a_cut_at_a_sill_goes_to_the_piece_behind_a_door_or_a_joint_of_elements() {
    let door = json!({"wall": 1, "kind": "door", "position": 3000, "width": 1000, "height": 2100});
    let cases = [
        (6000.0, vec![5800.0], "wall.opening", door, 3000.0),
        (
            9000.0,
            vec![200.0, 8800.0],
            "wall.divide",
            json!({"wall": 1, "longest": 3500}),
            2925.0,
        ),
    ];
    for (long, cuts, command, params, expected) in cases {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let s = &mut session;
        let wall = json!({"start": [0, 0, 0], "end": [long, 0, 0], "height": 2500,
            "layers": "panel 15 OSB; studs 160 C24"});
        run(s, "wall.create", wall);
        let mut all = drawn(s).into_iter();
        let sill = all
            .find(|e| {
                let place = s.place(e.id).unwrap();
                e.length > long - 1.0
                    && place.axis[0].abs() > 0.9
                    && place.start[2] < 100.0
                    && e.name == "Schwelle"
            })
            .unwrap();
        run(
            s,
            "edit.attributes",
            json!({"elements": [sill.id], "name": "Sill"}),
        );
        let [_, y, z] = s.place(sill.id).unwrap().start;
        let cuts = cuts.into_iter().map(|x| {
            let plane = json!({"elements": [sill.id], "point": [x, y, z], "normal": [1, 0, 0],
                "keep": [long / 2.0, y, z]});
            let made = run(s, "joint.plane_cut", plane);
            made.value["joints"][0].as_u64().unwrap()
        });
        let cuts: Vec<u64> = cuts.collect();
        run(s, command, params);
        let is = sawn(s, "Sill");
        assert!((is - expected).abs() < 0.1, "{command}: {is}");
        let joints = s.joints();
        let last = joints
            .iter()
            .find(|joint| Some(&joint.id) == cuts.last())
            .unwrap();
        // The first piece ends uncut at the door or the joint, the last one is cut where it was.
        assert_eq!(last.issue, None, "{command}");
        assert_ne!(last.elements, [sill.id], "{command}");
    }
}
