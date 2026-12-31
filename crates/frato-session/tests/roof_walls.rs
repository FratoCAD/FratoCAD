//! What a roof says of the walls around and under it that do not end at it, through the public interface; what
//! comes out between rafters on the real kernel. The lines that the notes name are carried out.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, Language, Outcome, ParamKind, typed_name};
use frato_geom::DVec2;
use frato_session::{KernelGeometry, SPECS, Session};
use serde_json::{Value, json};

/// The outer faces of the studs of a house, anticlockwise from the front.
const HOUSE: [[f64; 2]; 4] = [
    [0.0, 0.0],
    [10_000.0, 0.0],
    [10_000.0, 6000.0],
    [0.0, 6000.0],
];

/// The outline of a roof whose edge lies this far outside of the faces.
fn outline(out: f64) -> Value {
    let (low, x, y) = (-out, 10_000.0 + out, 6000.0 + out);
    json!([[low, low, 0], [x, low, 0], [x, y, 0], [low, y, 0]])
}

/// The notes that are about walls that do not end at the roof, in both languages.
fn hints(outcome: &Outcome) -> Vec<[String; 2]> {
    let notes = outcome.notes.iter();
    let hints = notes.filter(|note| {
        note.de.starts_with("Steht neben dem Rand von Dach")
            || note.de.starts_with("Ragt in die Sparren von Dach")
    });
    hints.map(|n| [n.de.clone(), n.en.clone()]).collect()
}

/// Carries out the first line that a note names in each language, the English one after undoing the other. Both
/// have to give the same drawing. Answers what the last one said.
fn follow(session: &mut Session, [de, en]: &[String; 2]) -> Outcome {
    let between = |text: &str, from: char, to: char| {
        let rest = text.split_once(from).unwrap_or_else(|| panic!("{text}")).1;
        rest.split_once(to).unwrap().0.to_owned()
    };
    let lines = [between(de, '„', '“'), between(en, '`', '`')];
    let mut drawings = Vec::new();
    let mut last = Outcome::default();
    for line in lines {
        let mut words = line.split(' ');
        let id = match words.next().unwrap() {
            "dachdaten" | "roofdata" => "roof.edit",
            "wanddaten" | "walldata" => "wall.edit",
            "dachverschneiden" | "joinroofs" => "roof.join",
            other => panic!("{other} in {line}"),
        };
        let mut params = json!({});
        for word in words {
            let (name, value) = word.split_once('=').unwrap_or(("wall", word));
            // A line says the names and the choices in its language.
            let spec = SPECS.iter().find(|spec| spec.id == id).unwrap();
            let mut meant = spec.params.iter();
            let meant =
                meant.find(|p| p.name == name || typed_name(spec, p, Language::German) == name);
            let meant = meant.unwrap_or_else(|| panic!("{name} in {line}"));
            let choices = match meant.kind {
                ParamKind::Choice(own) | ParamKind::Choices(own) => own,
                _ => &[],
            };
            let mut choices = choices.iter();
            let chosen = choices.find(|own| {
                let mut words = [own.label.de, own.label.en]
                    .into_iter()
                    .chain(own.also.iter().copied());
                let begins = |word: &str| word.to_lowercase().split(' ').next() == Some(value);
                own.key == value || words.any(begins)
            });
            params[meant.name] = match value {
                _ if chosen.is_some() => json!(chosen.unwrap().key),
                "ja" | "yes" => json!(true),
                _ if value.contains(';') => {
                    let point = value.split(';').map(|n| n.replace(',', ".").parse::<f64>());
                    json!(point.collect::<Result<Vec<_>, _>>().unwrap())
                }
                _ => value.parse::<u64>().map_or(json!(value), |n| json!(n)),
            };
        }
        if !drawings.is_empty() {
            run(session, "edit.undo", json!({}));
        }
        let outcome = run(session, id, params);
        assert_eq!(hints(&outcome), Vec::<[String; 2]>::new(), "{line}");
        drawings.push(session.constructions());
        last = outcome;
    }
    assert_eq!(drawings[0], drawings[1]);
    last
}

/// The walls that run up to roof 1.
fn raised(session: &Session) -> Vec<u64> {
    let all = session.constructions().into_iter();
    let walls = all.filter(|c| c.kind == "walls").flat_map(|c| {
        let walls = c.params["walls"].as_array().unwrap().clone();
        walls.into_iter()
    });
    let raised = walls.filter(|wall| wall["roof"] == 1 && wall.get("line").is_some());
    let mut raised: Vec<u64> = raised.map(|wall| wall["id"].as_u64().unwrap()).collect();
    raised.sort_unstable();
    raised
}

/// Walls are 230 thick, 160 of it studs, and drawn on the inside of a board of 15: so the outline on the lines
/// lies 175 inside of the outer faces of the studs. A wall belongs to a side of the roof if that face lies on it or up to
/// 100 inside. One that is up to its own thickness further away is told: up to 330 inside, or with the inner
/// face of the studs up to 230 outside, which is the outer face up to 390.
#[test]
fn a_wall_beside_the_edge_of_a_roof_is_told_with_what_links_it() {
    const ALL: &str = "Wand 1 (Seite 1), Wand 2 (Seite 2), Wand 3 (Seite 3), Wand 4 (Seite 4)";
    for (out, told) in [
        (0.0, false),
        (99.0, false),
        (101.0, true),
        (329.0, true),
        (331.0, false),
        (-175.0, true),
        (-388.0, true),
        (-391.0, false),
    ] {
        let (mut s, _) = Fake::session();
        walls_along(&mut s, &HOUSE, 175.0, &json!({}));
        let params = json!({"outline": outline(out), "height": 2620});
        let outcome = run(&mut s, "roof.create", params);
        let hints = hints(&outcome);
        assert_eq!(hints.len(), usize::from(told), "{out}: {hints:?}");
        let is_linked = (0.0..100.0).contains(&out);
        assert_eq!(raised(&s).len(), if is_linked { 2 } else { 0 }, "{out}");
        if let [hint] = hints.as_slice() {
            assert!(hint[0].contains(ALL), "{out}: {hint:?}");
            follow(&mut s, hint);
            assert_eq!(raised(&s), [2, 4], "{out}");
        }
    }

    // Gables that are to be level are open on purpose.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    let params = json!({"outline": outline(-175.0), "height": 2620, "gable_walls": "level"});
    let told = hints(&run(&mut s, "roof.create", params));
    let names = ": Wand 1 (Seite 1), Wand 3 (Seite 3).";
    assert!(told.len() == 1 && told[0][0].contains(names), "{told:?}");

    // A floor lies on the walls: with the outline in its place the gables end under it, and that is said.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    run(&mut s, "floor.create", json!({}));
    let params = json!({"outline": outline(-175.0), "height": 2900});
    let told = hints(&run(&mut s, "roof.create", params));
    assert!(told.len() == 1 && told[0][0].contains(ALL), "{told:?}");
    let outcome = follow(&mut s, &told[0]);
    let under = "Endet unter Decke 1: Wand 2, Wand 4. „wandauf“";
    assert!(
        outcome.notes.iter().any(|n| n.de.starts_with(under)),
        "{outcome:?}"
    );

    // Walls that close no ring: each gable is led up by itself.
    let (mut s, _) = Fake::session();
    for x in [[9825, 175, 5825], [175, 5825, 175]] {
        let wall = json!({"start": [x[0], x[1], 0], "end": [x[0], x[2], 0]});
        run(&mut s, "wall.create", wall);
    }
    let params = json!({"outline": outline(-175.0), "height": 2620});
    let outcome = run(&mut s, "roof.create", params);
    let told = hints(&outcome);
    let names = "Wand 1 (Seite 2), Wand 2 (Seite 4)";
    assert!(told.len() == 1 && told[0][0].contains(names), "{told:?}");
    follow(&mut s, &told[0]);
    assert_eq!(raised(&s), [1]);

    // An edge that is moved off its walls, or onto walls that it has nothing to do with yet.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    let params = json!({"outline": outline(-1000.0), "height": 2620});
    let outcome = run(&mut s, "roof.create", params);
    assert_eq!(hints(&outcome), Vec::<[String; 2]>::new());
    for out in [-175.0, 0.0] {
        let outcome = run(&mut s, "roof.edit", json!({"outline": outline(out)}));
        assert_eq!(raised(&s), Vec::<u64>::new());
        let told = hints(&outcome);
        assert!(told.len() == 1 && told[0][0].contains(ALL), "{told:?}");
    }
    // Another pitch has nothing to do with it.
    let outcome = run(&mut s, "roof.edit", json!({"pitch": 0.5}));
    assert_eq!(hints(&outcome), Vec::<[String; 2]>::new());
    // One side that becomes eaves is told alone.
    let outcome = run(&mut s, "roof.edit", json!({"side": 2, "kind": "eaves"}));
    assert_eq!(
        hints(&outcome),
        Vec::<[String; 2]>::new(),
        "it is linked now"
    );
}

/// Nothing is said of walls that have nothing to do with the roof.
#[test]
fn a_roof_is_silent_about_walls_that_are_not_its_own() {
    let porch = json!([[0, -3000, 0], [10_000, -3000, 0], [10_000, 0, 0], [0, 0, 0]]);
    // The edge at the house lies on the outer face of its wall, or 50 before it.
    let apart = json!([
        [0, -3000, 0],
        [10_000, -3000, 0],
        [10_000, -50, 0],
        [0, -50, 0]
    ]);
    type Case = (&'static str, Vec<(&'static str, Value)>, Value);
    let cases: [Case; 4] = [
        (
            "a carport",
            vec![],
            json!({"outline": outline(0.0), "height": 2620}),
        ),
        (
            "a porch at a high house",
            vec![("walls", json!({"height": 5000}))],
            json!({"outline": porch, "height": 2620, "shape": "shed", "pitch": 0.1}),
        ),
        (
            "a porch just before a high house",
            vec![("walls", json!({"height": 5000}))],
            json!({"outline": apart, "height": 2620, "shape": "shed", "pitch": 0.1}),
        ),
        // A thin wall stands 200 inside of the gable, which is linked.
        (
            "a second wall behind the gable",
            vec![
                ("walls", json!({})),
                (
                    "wall.create",
                    json!({"start": [9700, 1000, 0], "end": [9700, 5000, 0], "build_up": "inner"}),
                ),
            ],
            json!({}),
        ),
    ];
    for (name, before, create) in cases {
        let (mut s, _) = Fake::session();
        for (id, params) in before {
            if id == "walls" {
                walls_along(&mut s, &HOUSE, 175.0, &params);
            } else {
                run(&mut s, id, params);
            }
        }
        let outcome = run(&mut s, "roof.create", create);
        assert_eq!(hints(&outcome), Vec::<[String; 2]>::new(), "{name}");
    }
}

/// The plates end at 2500 + 120, and 160 of the rafters above them: with 45 degrees the roof is over the edge
/// of the house at 2620 + 160 root 2 = 2846.27, and the underside of its rafters, 200 deep, at
/// 2846.27 - 200 root 2 = 2563.43. Both rise by 1 for each millimetre into the house.
#[test]
fn an_inner_wall_that_reaches_into_the_rafters_is_told() {
    // Drawn along `y` from south to north a wall 125 thick lies to the east, along `x` to the south of its line.
    let across = |height: f64| json!({"start": [3800, 175, 0], "end": [3800, 5825, 0], "height": height, "build_up": "inner"});
    let along = |height: f64| json!({"start": [2000, 2125, 0], "end": [8000, 2125, 0], "height": height, "build_up": "inner"});
    let steep = 45.0_f64.to_radians();
    for (name, wall, is_told) in [
        // It begins 175 inside of the edge, at 2738.43.
        ("across, below", across(2738.0), false),
        ("across, above", across(2740.0), true),
        // The southern face of its studs, behind a board of 12.5, stands 2012.5 inside, at 4575.93; the ridge is a
        // thousand higher.
        ("along, below", along(4575.0), false),
        ("along, above", along(4579.0), true),
    ] {
        // It does not matter which of the two comes first.
        for roof_first in [false, true] {
            let (mut s, _) = Fake::session();
            walls_along(&mut s, &HOUSE, 175.0, &json!({}));
            let roof = ("roof.create", json!({"pitch": steep}));
            let wall = ("wall.create", wall.clone());
            let (first, second) = if roof_first {
                (roof, wall)
            } else {
                (wall, roof)
            };
            let outcome = run(&mut s, first.0, first.1);
            assert_eq!(hints(&outcome), Vec::<[String; 2]>::new(), "{name}");
            let outcome = run(&mut s, second.0, second.1);
            let told = hints(&outcome);
            assert_eq!(told.len(), usize::from(is_told), "{name}: {told:?}");
            if let [told] = told.as_slice() {
                assert!(told[0].contains("Dach 1 oder darüber hinaus: Wand 5."));
                follow(&mut s, told);
                assert_eq!(raised(&s), [2, 4, 5], "{name}");
            }
        }
    }

    // Two walls, one note. A flatter roof comes down on them: with 30 degrees the underside lies at
    // 2620 - 40 / cos + 175 tan = 2674.85 where they begin. It is said once.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": steep}));
    for x in [3800, 6000] {
        let wall =
            json!({"start": [x, 175, 0], "end": [x, 5825, 0], "height": 2700, "build_up": "inner"});
        let outcome = run(&mut s, "wall.create", wall);
        assert_eq!(hints(&outcome), Vec::<[String; 2]>::new());
    }
    let flat = 30.0_f64.to_radians();
    let outcome = run(&mut s, "roof.edit", json!({"pitch": flat}));
    let told = hints(&outcome);
    assert!(
        told.len() == 1 && told[0][0].contains(": Wand 5, Wand 6."),
        "{told:?}"
    );
    let outcome = run(&mut s, "roof.edit", json!({"overhang": 600}));
    assert_eq!(hints(&outcome), Vec::<[String; 2]>::new());

    // Heights of its own count: level it would end at 2500, but in its middle it is 4500 high. With 10 degrees
    // the underside begins at 2620 - 40 / cos + 175 tan = 2610.24 and is at 3108.36 under the ridge.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": steep}));
    run(&mut s, "wall.create", across(2500.0));
    run(
        &mut s,
        "wall.edit",
        json!({"wall": 5, "heights": "2500; 4500; 2500"}),
    );
    let outcome = run(&mut s, "roof.edit", json!({"pitch": 10.0_f64.to_radians()}));
    assert_eq!(hints(&outcome).len(), 1);
    // It is not named again for another wall or another roof; nor is a wall that stands above the ridge.
    let apart = json!({"start": [20_000, 0, 0], "end": [22_000, 0, 0]});
    let above = json!({"start": [3000, 3000, 7000], "end": [7000, 3000, 7000]});
    let carport = json!([
        [30_000, 0, 0],
        [35_000, 0, 0],
        [35_000, 5000, 0],
        [30_000, 5000, 0]
    ]);
    let carport = json!({"outline": carport, "height": 2400});
    for (id, params) in [
        ("wall.create", apart),
        ("wall.create", above),
        ("roof.create", carport),
    ] {
        let outcome = run(&mut s, id, params);
        assert_eq!(hints(&outcome), Vec::<[String; 2]>::new(), "{id}");
    }

    // Under a dormer there is room: its front stands 1000 inside, and its rafters begin 1200 above the roof there.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    run(&mut s, "roof.create", json!({"pitch": steep}));
    let dormer = json!({"side": 1, "position": 3800, "up": 1500.0 * 2.0_f64.sqrt()});
    run(&mut s, "roof.dormer", dormer);
    let wall = |x: [f64; 2]| json!({"start": [x[0], 1625, 0], "end": [x[1], 1625, 0], "height": 4300, "build_up": "inner"});
    let outcome = run(&mut s, "wall.create", wall([4100.0, 5900.0]));
    assert_eq!(hints(&outcome), Vec::<[String; 2]>::new());
    let outcome = run(&mut s, "wall.create", wall([7000.0, 9000.0]));
    assert_eq!(hints(&outcome).len(), 1);

    // A floor lies on the wall, so it cannot go up. The note says why and names no line.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    run(&mut s, "wall.create", across(2500.0));
    run(&mut s, "floor.create", json!({}));
    let low = json!({"outline": outline(0.0), "height": 2400, "pitch": flat});
    let told = hints(&run(&mut s, "roof.create", low));
    assert!(told.len() == 1 && !told[0][0].contains('„'), "{told:?}");
}

/// The rafters are 80 wide and stand 765.71 apart from -400 on: one from 3428.57 to 3508.57, the next from
/// 4194.29. A wall from 3800 to 3925 stands free between them, from 1000 to 2500 inside of the edge, away from
/// plates and purlins. The roof is there at 3846.27 and 5346.27.
#[test]
fn the_check_finds_a_wall_that_comes_out_between_rafters() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls_along(&mut s, &HOUSE, 175.0, &json!({}));
    run(
        &mut s,
        "roof.create",
        json!({"pitch": 45.0_f64.to_radians()}),
    );
    let wall = json!({"start": [3800, 1000, 0], "end": [3800, 2500, 0], "height": 4500, "build_up": "inner"});
    let wall = made(&run(&mut s, "wall.create", wall), "wall");
    let found = |s: &mut Session, params: Value| {
        s.wait_idle();
        let outcome = run(s, "model.check", params);
        outcome.value["findings"].as_array().unwrap().clone()
    };
    let all = found(&mut s, json!({}));
    assert_eq!(all.len(), 1, "{all:?}");
    let through = &all[0];
    assert_eq!(
        [&through["kind"], &through["severity"]],
        ["through", "warning"]
    );
    let text =
        [&through["text"]["de"], &through["text"]["en"]].map(|t| t.as_str().unwrap().to_owned());
    assert!(
        text[0].starts_with("Wand 5 ragt aus Dach 1 heraus"),
        "{text:?}"
    );
    // The top plate is one of the parts that come out, the bottom plate is none.
    let ids = through["elements"].as_array().unwrap().clone();
    let own = |name: &str| {
        let elements = s.elements().into_iter();
        let mut own =
            elements.filter(|e| e.name == name && e.group.contains(&format!("Wand {wall}")));
        own.next().unwrap_or_else(|| panic!("no {name}")).id
    };
    let (top, bottom) = (json!(own("Rähm")), json!(own("Schwelle")));
    assert!(ids.contains(&top) && !ids.contains(&bottom), "{ids:?}");
    // Asked about one part, only what it has to do with counts.
    let of = |part: &Value| json!({"elements": [part], "find": ["through"]});
    assert_eq!(found(&mut s, of(&top)).len(), 1);
    assert_eq!(found(&mut s, of(&bottom)), Vec::<Value>::new());

    follow(&mut s, &text);
    assert_eq!(found(&mut s, json!({})), Vec::<Value>::new());
    // With heights of its own, 100 below the roof, its box still reaches above the place where the roof is lowest.
    let own = json!({"wall": wall, "heights": "3746; 5246"});
    run(&mut s, "wall.edit", own);
    assert_eq!(found(&mut s, json!({})), Vec::<Value>::new());
    run(
        &mut s,
        "wall.edit",
        json!({"wall": wall, "heights": "3946; 5446"}),
    );
    assert_eq!(found(&mut s, json!({})).len(), 1);

    // A wall under a dormer has room there, as in the notes: it is higher than the roof beside, which is at
    // 4346.27 over its southern face.
    run(&mut s, "wall.delete", json!({"wall": wall}));
    let dormer = json!({"side": 1, "position": 3800, "up": 1500.0 * 2.0_f64.sqrt()});
    run(&mut s, "roof.dormer", dormer);
    let under = json!({"start": [4100, 1625, 0], "end": [5900, 1625, 0], "height": 4600, "build_up": "inner"});
    run(&mut s, "wall.create", under);
    let through = json!({"find": ["through"]});
    assert_eq!(found(&mut s, through.clone()), Vec::<Value>::new());

    // The studs of a high house stand at the edge of its porch, and only what is on them reaches 55 into it.
    let mut s = Session::new(Arc::new(KernelGeometry));
    walls_along(&mut s, &HOUSE, 175.0, &json!({"height": 5000}));
    let porch = json!([[0, -3000, 0], [10_000, -3000, 0], [10_000, 0, 0], [0, 0, 0]]);
    let porch = json!({"outline": porch, "height": 2620, "shape": "shed", "pitch": 0.1});
    run(&mut s, "roof.create", porch);
    assert_eq!(found(&mut s, through), Vec::<Value>::new());
}

/// Parts through each other.
fn overlaps(s: &mut Session) -> usize {
    s.wait_idle();
    let outcome = run(s, "model.check", json!({"find": ["overlap"]}));
    outcome.value["findings"].as_array().unwrap().len()
}

/// A house with an upper storey, and a wing whose wall goes on in line with the gable, up past the floor, all turned
/// around the origin. The lines are the inner faces of the walls; `house` and `wing` are what the walls have besides
/// their height; `storey` and `height` are how high the upper walls of the house
/// and those of the wing are. Answers what is said of walls in corners when the
/// roofs are joined.
fn wing_in_line(
    s: &mut Session,
    (turn, storey, height): (f64, f64, f64),
    house: &Value,
    wing: &Value,
) -> Vec<[String; 2]> {
    let (sin, cos) = turn.to_radians().sin_cos();
    let at = |[x, y]: [f64; 2]| [x * cos - y * sin, x * sin + y * cos, 0.0];
    let walls = |s: &mut Session, height: f64, more: &Value, corners: &[[f64; 2]]| {
        for ends in corners.windows(2) {
            let mut wall = json!({"start": at(ends[0]), "end": at(ends[1]), "height": height});
            let more = more.as_object().unwrap().clone();
            wall.as_object_mut().unwrap().extend(more);
            run(s, "wall.create", wall);
        }
    };
    let corners = [
        [0.0, 0.0],
        [11_000.0, 0.0],
        [11_000.0, 7500.0],
        [0.0, 7500.0],
        [0.0, 0.0],
    ];
    walls(s, 2600.0, house, &corners);
    run(s, "floor.create", json!({}));
    run(s, "wall.above", json!({"height": storey}));
    let pitch = 40.0_f64.to_radians();
    run(s, "roof.create", json!({"pitch": pitch}));
    let corners = [
        [7400.0, 0.0],
        [7400.0, -4200.0],
        [11_000.0, -4200.0],
        [11_000.0, 0.0],
    ];
    walls(s, height, wing, &corners);
    let outline = [
        [7225.0, -4375.0],
        [11_175.0, -4375.0],
        [11_175.0, -290.0],
        [7225.0, -290.0],
    ];
    let roof = json!({"outline": outline.map(at), "height": height + 120.0,
        "pitch": 45.0_f64.to_radians(), "overhang": 400, "verge": 500});
    run(s, "roof.create", roof);
    in_corners(s)
}

/// What is said of walls in corners when the roofs are joined, in both languages.
fn in_corners(s: &mut Session) -> Vec<[String; 2]> {
    let outcome = run(s, "roof.join", json!({"roof": 2, "main": 1}));
    let notes = outcome.notes.iter();
    let notes = notes.filter(|note| note.de.contains("bis in deren Ecke"));
    notes.map(|n| [n.de.clone(), n.en.clone()]).collect()
}

/// Drawn up to the corner of the house the wall lies in its walls; the line in the note ends it at their outer face,
/// also where that is no round number, and nothing is left of the overlaps. The walls are 230 thick, so that face lies
/// at y = -230 before the house is turned. The other wall of the wing ends in the middle of the wall across it, and
/// nothing is said of it. Beside a full upper storey the plates of the wing end at that face as well.
#[test]
fn a_wall_of_a_wing_that_runs_into_the_corner_of_the_house_is_told() {
    let (knee, full) = ((1200.0, 4062.0), (2600.0, 5200.0));
    for (turn, (storey, height), line) in [
        (0.0, knee, Some("11000;-230;0")),
        (0.0, full, Some("11000;-230;0")),
        (17.2, knee, None),
        (63.7, knee, None),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let notes = wing_in_line(&mut s, (turn, storey, height), &json!({}), &json!({}));
        let [note] = notes.as_slice() else {
            panic!("{turn}: {notes:?}");
        };
        if let Some(line) = line {
            assert!(
                note[0].contains(&format!("„wanddaten 11 endpunkt={line}“")),
                "{note:?}"
            );
            assert!(
                note[1].contains(&format!("`walldata 11 end={line}`")),
                "{note:?}"
            );
        }
        assert!(overlaps(&mut s) > 0, "{turn}");
        follow(&mut s, note);
        assert_eq!(overlaps(&mut s), 0, "{turn}: {note:?}");
        assert_eq!(in_corners(&mut s), Vec::<[String; 2]>::new(), "{turn}");
    }
}

/// The plates of a wing end before the outer layers of the wall over them if these are there when the roofs are joined. A
/// join that was made without them, as in older drawings, keeps its plates whatever becomes of the wall. Joined again they
/// end 15 + 40 earlier, and with a sheet of 30 another 15; each time they are named. A rafter that would stand in those
/// layers is left out.
#[test]
fn plates_of_a_wing_get_shorter_only_when_told() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let bare = json!({"layers": "ständer 160"});
    wing_in_line(&mut s, (0.0, 2600.0, 5200.0), &bare, &json!({}));
    let lengths = |s: &Session| {
        let all = s.elements().into_iter();
        let own = all.filter(|e| e.group == "Dach 2" && e.name.contains("pfette"));
        own.map(|e| (e.id, e.length)).collect::<Vec<_>>()
    };
    let layers = |sheet: u32| {
        let layers = format!("ständer 160; platte {sheet}; latten 40");
        (
            "wall.edit",
            json!({"wall": 5, "layers": layers, "language": "de"}),
        )
    };
    let join = ("roof.join", json!({"roof": 2, "main": 1}));
    let mut was = lengths(&s);
    for ((command, params), shorter) in [(layers(15), 0.0), (join, 55.0), (layers(30), 15.0)] {
        let outcome = run(&mut s, command, params);
        let is = lengths(&s);
        let cut = was.iter().zip(&is).filter(|(was, is)| was.1 != is.1);
        let cut: Vec<_> = cut.collect();
        assert_eq!(
            cut.len(),
            if shorter > 0.0 { 2 } else { 0 },
            "{was:?} {is:?}"
        );
        for ((id, was), (now, is)) in cut {
            assert_eq!(
                (id, (was - is - shorter).abs() < 1e-6),
                (now, true),
                "{was} {is}"
            );
        }
        let notes = outcome.notes.iter();
        let named =
            notes.filter(|note| note.de.starts_with("Jetzt anders lang zu sägen, in mm: #"));
        assert_eq!(
            named.count(),
            usize::from(shorter > 0.0),
            "{:?}",
            outcome.notes
        );
        was = is;
    }
    // At 25 degrees the rafter around y = -234 would stand in the layers and beside the plate, which ends at -230.
    let flat = json!({"roof": 2, "pitch": 25.0_f64.to_radians()});
    let outcome = run(&mut s, "roof.edit", flat);
    let mut notes = outcome.notes.iter();
    let is_told = notes.any(|note| note.de.contains("in den äußeren Schichten der Wand"));
    assert!(is_told, "{:?}", outcome.notes);
    let rafters = s.elements().into_iter();
    let rafters = rafters.filter(|e| e.group == "Dach 2" && e.name == "Sparren");
    let places: Vec<f64> = rafters
        .filter_map(|e| Some(s.place(e.id)?.start[1]))
        .collect();
    assert!(places.len() > 6, "{places:?}");
    let in_layers = |y: &&f64| (-270.0..0.0).contains(*y);
    assert_eq!(places.iter().find(in_layers), None, "{places:?}");
    // An opening whose header rests on that rafter keeps it in the outer layers, and the roof says so.
    let opening =
        json!({"roof": 2, "side": 4, "position": 500, "up": 1000, "width": 500, "length": 800});
    let outcome = run(&mut s, "roof.opening", opening);
    assert!(
        outcome.notes.iter().any(|note| note
            .de
            .contains("einen Wechsel tragen, bleiben in den äußeren Schichten")),
        "{:?}",
        outcome.notes
    );
}

/// A plate's foot is at 4330 - 120 = 4210. Touching it is fine; at 4300 the skin crosses each of the two
/// plates over 90 × 15 × 120 mm. Only the explicit rejoin may shorten the plates to clear the skin.
#[test]
fn a_wall_and_roof_that_begin_to_overlap_are_told_once() {
    let points = [
        [0, 0, 3000],
        [6000, 0, 3000],
        [6000, 4000, 3000],
        [0, 4000, 3000],
    ];
    let warnings = |outcome: &Outcome| {
        outcome
            .notes
            .iter()
            .filter(|note| note.en.starts_with("The wall plates of Roof 2 overlap"))
            .map(|note| [note.de.clone(), note.en.clone()])
            .collect::<Vec<_>>()
    };
    let common = |s: &mut Session| {
        let parts = s.elements();
        let plates: Vec<_> = parts
            .iter()
            .filter(|part| part.group == "Roof 2" && part.name == "Wall plate")
            .map(|part| part.id)
            .collect();
        let check = run(s, "model.check", json!({"find": ["overlap"]}));
        check.value["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|finding| {
                let pair = finding["elements"].as_array()?;
                let is_plate = pair
                    .iter()
                    .any(|id| id.as_u64().is_some_and(|id| plates.contains(&id)));
                let is_sheet = pair.iter().any(|id| {
                    parts
                        .iter()
                        .any(|part| id.as_u64() == Some(part.id) && part.material == "OSB/3")
                });
                finding["volume"].as_f64().filter(|_| is_plate && is_sheet)
            })
            .sum::<f64>()
    };
    let join = json!({"roof": 2, "main": 1});
    for (from_wall, joined, turned, rafters_at_risk) in [
        (true, true, false, false),
        (false, true, false, false),
        (false, false, false, false),
        (true, false, true, false),
        (true, true, false, true),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let wall_height = if from_wall { 1200 } else { 1300 };
        let roof_height = if from_wall { 4330 } else { 4430 };
        let at = |[x, y, z]: [i32; 3]| {
            let (x, y, z) = (f64::from(x), f64::from(y), f64::from(z));
            let (sin, cos) = if turned {
                23_f64.to_radians().sin_cos()
            } else {
                (0.0, 1.0)
            };
            [
                x * cos - y * sin + if turned { 80_000.0 } else { 0.0 },
                x * sin + y * cos,
                z,
            ]
        };
        for (i, start) in points.iter().enumerate() {
            let layers = if i == 0 {
                "studs 160 C24; panel 15 OSB/3"
            } else {
                "studs 160 C24"
            };
            run(
                &mut s,
                "wall.create",
                json!({"start": at(*start), "end": at(points[(i + 1) % points.len()]),
                "height": wall_height, "layers": layers, "language": "en"}),
            );
        }
        if joined {
            run(
                &mut s,
                "roof.create",
                json!({"pitch": 40_f64.to_radians(), "overhang": 400,
                "verge": 0, "plate_width": 120, "plate_height": 120, "language": "en"}),
            );
        } else {
            run(
                &mut s,
                "roof.create",
                json!({"outline": [[10000, 0, 0], [14000, 0, 0],
                [14000, 4000, 0], [10000, 4000, 0]], "height": 2500}),
            );
        }
        let (end, verge) = if joined { (-290, 500) } else { (-160, 0) };
        let far = if rafters_at_risk { -2700 } else { -3100 };
        let wing = [
            [1200, far, 0],
            [4000, far, 0],
            [4000, end, 0],
            [1200, end, 0],
        ]
        .map(at);
        run(
            &mut s,
            "roof.create",
            json!({"outline": wing, "height": roof_height, "pitch": 45_f64.to_radians(),
            "gables": "1;3", "overhang": 0, "verge": verge, "plate_width": 120,
            "plate_height": 120, "language": "en"}),
        );
        if joined {
            run(&mut s, "roof.join", join.clone());
        }
        assert_eq!(common(&mut s), 0.0);
        if rafters_at_risk {
            let done = run(
                &mut s,
                "wall.edit",
                json!({"wall": 1, "height": 1450,
                "layers": "studs 160 C24; panel 15 OSB/3; battens 40; panel 24 OSB/3"}),
            );
            let notes = warnings(&done);
            let [note] = notes.as_slice() else {
                panic!("{done:?}")
            };
            assert!(note[1].contains("would also remove parts"), "{note:?}");
            assert!(
                done.notes.iter().all(|note| note.lines.is_empty()),
                "{done:?}"
            );
            let rafters = |session: &Session| {
                session
                    .elements()
                    .iter()
                    .filter(|part| part.group == "Roof 2" && part.name == "Rafter")
                    .count()
            };
            let before = rafters(&s);
            run(&mut s, "roof.join", join.clone());
            assert_eq!(rafters(&s) + 2, before);
            continue;
        }
        let (command, args) = if from_wall {
            for (height, reports) in [
                (1210.0, false),
                (1210.049, false),
                (1210.050, true),
                (1210.051, true),
            ] {
                let done = run(&mut s, "wall.edit", json!({"wall": 1, "height": height}));
                assert_eq!(
                    warnings(&done).len(),
                    usize::from(reports),
                    "{turned}: {height}: {done:?}"
                );
                assert_eq!(common(&mut s) > 0.0, reports, "{turned}: {height}");
                run(&mut s, "edit.undo", json!({}));
            }
            // A rejoin only uses cladding more than 1 mm above the foot of the plate.
            let shallow = run(&mut s, "wall.edit", json!({"wall": 1, "height": 1210.5}));
            let shallow = warnings(&shallow);
            let [warning] = shallow.as_slice() else {
                panic!("{shallow:?}")
            };
            assert!(
                !warning[0].contains('„') && !warning[1].contains('`'),
                "{warning:?}"
            );
            run(&mut s, "edit.undo", json!({}));
            ("wall.edit", json!({"wall": 1, "height": 1300}))
        } else {
            ("roof.edit", json!({"roof": 2, "height": 4330}))
        };
        let done = run(&mut s, command, args.clone());
        let notes = warnings(&done);
        let [note] = notes.as_slice() else {
            panic!("{done:?}")
        };
        assert!(
            note[0].contains("90,0 mm hoch in die äußeren Schichten von Wand 1"),
            "{note:?}"
        );
        assert!(
            note[1].contains("outer layers of Wall 1 by up to 90.0 mm in height"),
            "{note:?}"
        );
        assert!((common(&mut s) - 324_000.0).abs() < 1.0, "{notes:?}");
        let repeated = run(&mut s, command, args);
        assert!(warnings(&repeated).is_empty(), "{repeated:?}");
        if joined {
            assert!(done.notes.iter().any(|note| note.lines
                == [[
                    "joinroofs roof=2 main=1",
                    "dachverschneiden nebendach=2 hauptdach=1",
                ]]));
            assert!(
                note[0].contains("Dabei werden die Fußpfetten kürzer."),
                "{note:?}"
            );
            assert!(
                note[1].contains("This shortens the wall plates."),
                "{note:?}"
            );
            let repaired = follow(&mut s, note);
            assert!(warnings(&repaired).is_empty());
            assert_eq!(common(&mut s), 0.0);
        } else {
            assert!(!note[0].contains('„') && !note[1].contains('`'), "{note:?}");
        }
    }

    // Both openings cover a plate end. Closing each one in turn adds 120 × 120 × 15 mm³,
    // though the second plate does not make the overlap any taller than the first one did.
    let mut s = Session::new(Arc::new(KernelGeometry));
    run(
        &mut s,
        "wall.create",
        json!({"start": [0, 0, 3000], "end": [6000, 0, 3000],
        "height": 2500, "layers": "studs 160 C24; panel 15 OSB/3", "language": "en"}),
    );
    for position in [1260, 3940] {
        run(
            &mut s,
            "wall.opening",
            json!({"wall": 1, "position": position, "measure": "middle",
            "width": 800, "height": 1000, "sill": 900}),
        );
    }
    run(
        &mut s,
        "roof.create",
        json!({"outline": [[10000, 0, 0], [14000, 0, 0],
        [14000, 4000, 0], [10000, 4000, 0]], "height": 2500}),
    );
    run(
        &mut s,
        "roof.create",
        json!({"outline": [[1200, -2700, 0], [4000, -2700, 0],
        [4000, -160, 0], [1200, -160, 0]], "height": 4330, "pitch": 45_f64.to_radians(),
        "gables": "1;3", "overhang": 0, "verge": 0, "plate_width": 120,
        "plate_height": 120, "language": "en"}),
    );
    assert_eq!(common(&mut s), 0.0);
    for opening in [1, 2] {
        let done = run(
            &mut s,
            "wall.opening",
            json!({"opening": opening, "remove": true}),
        );
        assert_eq!(warnings(&done).len(), 1, "{done:?}");
        assert!(
            (common(&mut s) - 216_000.0 * f64::from(opening)).abs() < 1.0,
            "{opening}"
        );
    }
}

/// With other studs than the house, or with its body on the other side of its line, the wall ends at the outer face by
/// itself, and nothing is said.
#[test]
fn a_wall_that_ends_at_the_house_by_itself_is_not_told() {
    for (house, wing) in [
        (json!({}), json!({"layers": "ständer 100"})),
        (json!({}), json!({"side": "left"})),
        (json!({"layers": "ständer 100"}), json!({})),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let notes = wing_in_line(&mut s, (0.0, 1200.0, 4062.0), &house, &wing);
        assert_eq!(notes, Vec::<[String; 2]>::new(), "{house} {wing}");
        assert_eq!(overlaps(&mut s), 0, "{house} {wing}");
    }
}

/// The heights at which the sides of a roof lie on their walls.
fn seats(session: &Session, number: u64) -> Vec<f64> {
    let all = session.constructions().into_iter();
    let mut roofs = all.filter(|c| c.kind == "roof" && c.params["number"] == number);
    let sides = roofs.next().unwrap().params["sides"].clone();
    let sides = sides.as_array().unwrap().iter();
    sides
        .map(|side| side["level"]["wall"].as_f64().unwrap())
        .collect()
}

/// How high a wall comes: its height, or the highest point of the line under the roof.
fn highest(session: &Session, number: u64) -> f64 {
    let all = session.constructions().into_iter();
    let mut walls = all.filter(|c| c.kind == "walls").flat_map(|c| {
        let walls = c.params["walls"].as_array().unwrap().clone();
        walls.into_iter()
    });
    let wall = walls.find(|wall| wall["id"] == number).unwrap();
    let base = wall["base"].as_f64().unwrap();
    let Some(line) = wall.get("line").and_then(Value::as_array) else {
        return base + wall["height"].as_f64().unwrap();
    };
    let heights = line.iter().map(|point| point[1].as_f64().unwrap());
    base + heights.fold(f64::MIN, f64::max)
}

fn gable_roof(s: &mut Session, x: i32) {
    let roof = json!({"outline":[[x,0,3000],[x+10000,0,3000],[x+10000,8000,3000],[x,8000,3000]],
        "pitch":std::f64::consts::FRAC_PI_4,"overhang":0,"verge":0,"measure":"plate",
        "height":3100,"plate_height":100,"plate_width":120,"rafter_height":180,"rafter_width":80,
        "spacing":625,"ridge":"none"});
    run(s, "roof.create", roof);
}

fn collars(roof: u32) -> Value {
    json!({"roof":roof,"tie":"between","tie_joint":"none","collar_height":5000,
        "collar_depth":160,"collar_width":80,"every":1})
}

/// The underside starts 40 / cos(p) below the plate top; the two plates
/// take 120 each off the span. At height z the width is twice the rise left to the peak
/// divided by the slope. Each board takes an 80 deep trapezium between z and z + 160.
#[test]
fn a_collar_tie_takes_its_seat_not_the_gable_above_it() {
    use frato_geom::{Convex, DVec3, Frame};
    use frato_timber::{ElementId, Finished, Model};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gable.frato");
    let mut s = Session::new(Arc::new(KernelGeometry));
    let wall =
        json!({"start":[365,7880,0],"end":[365,120,0],"height":3000,"layers":"panel 365 Brick"});
    run(&mut s, "wall.create", wall);
    run(
        &mut s,
        "wall.frame",
        json!({"sheet_length":10000,"sheet_width":10000}),
    );
    gable_roof(&mut s, 0);
    let id = s
        .elements()
        .into_iter()
        .find(|e| e.material == "Brick")
        .unwrap()
        .id;
    // At 100 overhang neither of the first two ties (-100..-20 and 495..575) touches
    // the wall. At 400 the second pair straddles the rafter at -360 + 10720 / 18.
    let axis = -360.0 + 10720.0 / 18.0;
    let pair = json!({"roof":1,"tie":"pair","bolts":0,"setback":0,"collar_height":5000,"every":1,
        "collar_depth":160,"collar_width":80});
    let single = &[0.0][..];
    let steep = (7100.0 - 40.0 * 2_f64.sqrt(), 1.0);
    // At 3:4 the peak is 3100 + 3000 - 40 / 0.8 = 6050.
    let shallow = (6050.0, 0.75);
    for (command, params, z, starts, (peak, slope)) in [
        ("roof.frame", collars(1), 5000.0, single, steep),
        (
            "roof.frame",
            json!({"roof":1,"collar_height":5300}),
            5300.0,
            single,
            steep,
        ),
        ("edit.undo", json!({}), 5000.0, single, steep),
        (
            "roof.edit",
            json!({"roof":1,"pitch":0.75_f64.atan()}),
            5000.0,
            single,
            shallow,
        ),
        (
            "roof.edit",
            json!({"roof":1,"pitch":std::f64::consts::FRAC_PI_4,"verge":100}),
            5000.0,
            &[],
            steep,
        ),
        (
            "roof.edit",
            json!({"roof":1,"verge":400}),
            5000.0,
            &[axis - 40.0],
            steep,
        ),
        (
            "roof.frame",
            pair,
            5000.0,
            &[axis - 120.0, axis + 40.0],
            steep,
        ),
        (
            "roof.frame",
            json!({"roof":1,"collar_ties":false}),
            5000.0,
            &[],
            steep,
        ),
    ] {
        run(&mut s, command, params);
        assert_eq!(overlaps(&mut s), 0);
        let face = 7760.0 * (peak - 1940.0 * slope);
        let lost = starts.len() as f64 * 160.0 * (2.0 * (peak - z) - 160.0) * 80.0 / slope;
        assert_volume(&mut s, id, face * 365.0 - lost);
        run(&mut s, "file.save", json!({"path":path}));
        let doc = newest().load::<Value>(&path).unwrap().package.document;
        let model: Model = serde_json::from_value(doc["model"].clone()).unwrap();
        let id = ElementId(id);
        let body = Finished::of(
            &model.part(id).unwrap(),
            &model.element(id).unwrap().frame,
            &Frame::WORLD,
        )
        .unwrap();
        assert!((body.reach(DVec3::Z).1 - peak).abs() < 0.01);
        let solid = |x, height| {
            let p = DVec3::new(x, 4000.0, height);
            let r = DVec3::splat(0.08);
            body.overlaps(&Convex::block(p - r, p + r).unwrap())
        };
        for &x in starts {
            assert!(!solid(x + 79.8, z + 80.0));
            assert!(solid(x + 80.2, z + 80.0));
            assert!(solid(x + 40.0, z + 160.2));
            assert!(!solid(x + 40.0, z + 159.8));
        }
        assert!(solid(40.0, if z == 5000.0 { 5380.0 } else { 5080.0 }));
    }
}

fn end_walls(layers: &str, thickness: i32, party: bool) -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let t = thickness;
    let mut walls = vec![
        (if party { 20000 - t } else { 10000 - t }, t, 8000 - t),
        (t, 8000 - t, t),
    ];
    if party {
        walls.push((10182, 7635, 365));
    }
    for (i, (x, a, b)) in walls.into_iter().enumerate() {
        run(
            &mut s,
            "wall.create",
            json!({"start":[x,a,0],"end":[x,b,0],"height":3000,"layers":layers}),
        );
        run(
            &mut s,
            "wall.frame",
            json!({"wall":i+1,"sheet_length":10000,"sheet_width":10000}),
        );
    }
    run(&mut s, "edit.select", json!({"mode":"none"}));
    gable_roof(&mut s, 0);
    if party {
        gable_roof(&mut s, 10000);
    }
    s
}

fn bricks(s: &mut Session) -> f64 {
    let panels = s.elements().into_iter().filter(|e| e.material == "Brick");
    panels.map(|p| volume(s, p.id)).sum::<f64>() / 1e9
}

/// A pocket stays with the same two pieces, including its number and hand settings.
#[test]
fn a_gable_pocket_keeps_what_was_changed_by_hand() {
    let mut s = end_walls("panel 365 Brick", 365, false);
    run(&mut s, "roof.frame", collars(1));
    let joint = s
        .joints()
        .into_iter()
        .find(|j| j.edit_command == "joint.notch")
        .unwrap();
    let id = joint.id;
    for (edit, command, params, enabled) in [
        (
            json!({"joint":id,"params":{"clearance":10}}),
            "wall.edit",
            json!({"wall":1,"name":"East"}),
            true,
        ),
        (
            json!({"joint":id,"enabled":false}),
            "roof.edit",
            json!({"roof":1,"height":3101}),
            false,
        ),
    ] {
        run(&mut s, "joint.edit", edit);
        run(&mut s, command, params);
        let kept = s.joints().into_iter().find(|j| j.id == id).unwrap();
        assert_eq!(kept.params["clearance"], json!(10.0));
        assert_eq!(kept.enabled, enabled);
    }
    let off = run(&mut s, "roof.frame", json!({"roof":1,"collar_ties":false}));
    assert!(off.notes.iter().any(|n| n.en.contains(&format!("#{id}:"))));
}

/// 7270 x (7043.431 - 7270/4) x 365 per wall, less 3926.863 x 160 x 80 per pocket.
/// Lowering a tie by 200 adds 400 to its sawn length. At 1° the outside face loses
/// a wedge along half the tie: tan(1°) times the integral of half-span squared / 2.
#[test]
fn a_gable_pocket_follows_the_sawn_tie_even_after_a_turn_or_dissolving() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ends.frato");
    let mut s = end_walls("panel 365 Brick", 365, false);
    run(&mut s, "roof.frame", collars(1));
    let tie = s
        .joints()
        .into_iter()
        .filter(|j| j.edit_command == "joint.notch")
        .flat_map(|j| j.elements)
        .find(|id| s.place(*id).unwrap().high[0] < 100.0)
        .unwrap();
    run(&mut s, "file.save", json!({"path":path}));
    for (command, params, want) in [
        (
            "modify.rotate",
            json!({"elements":[tie],"about":"z","angle":1_f64.to_radians()}),
            27.6394,
        ),
        (
            "modify.move",
            json!({"elements":[tie],"along":"z","distance":-200}),
            27.62889,
        ),
        ("construction.dissolve", json!({"elements":[tie]}), 27.6340),
    ] {
        run(&mut s, "file.open", json!({"path":path,"discard":true}));
        run(&mut s, command, params);
        run(&mut s, "wall.edit", json!({"wall":2,"name":"West"}));
        let got = bricks(&mut s);
        assert!(
            (got - want).abs() < 0.00006,
            "{command}: {got} instead of {want}"
        );
        assert_eq!(overlaps(&mut s), 0);
    }
}

/// A pre-pocket drawing: each 45° slope met the underside of the tie 2043.43
/// either side of the centre. Opening is not an edit; the first rebuild is.
#[test]
fn an_old_short_gable_is_named_when_it_changes_or_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.frato");
    let mut s = end_walls("panel 365 Brick", 365, false);
    run(&mut s, "roof.frame", collars(1));
    run(&mut s, "file.save", json!({"path":path}));
    let mut drawing = newest().load::<Value>(&path).unwrap().package.document;
    let clip = |line: &mut Value| {
        let line = line.as_array_mut().unwrap();
        let i = line
            .iter()
            .position(|p| p[1].as_f64().unwrap() > 7000.0)
            .unwrap();
        let middle = line[i][0].as_f64().unwrap();
        let rise = 2100.0 - 40.0 * 2_f64.sqrt();
        let dx = if line[i - 1][0].as_f64().unwrap() < middle {
            rise
        } else {
            -rise
        };
        line.splice(
            i..=i,
            [json!([middle - dx, 5000]), json!([middle + dx, 5000])],
        );
    };
    for c in drawing["constructions"].as_array_mut().unwrap() {
        if c["recipe"]["kind"] == "walls" {
            for wall in c["recipe"]["set"]["walls"].as_array_mut().unwrap() {
                clip(&mut wall["line"]);
            }
            c["made"].as_object_mut().unwrap().remove("joints");
        }
    }
    for e in drawing["model"]["elements"].as_array_mut().unwrap() {
        if e[1]["attributes"]["material"] == "Brick" {
            clip(&mut e[1]["kind"]["panel"]["outline"]["outer"]);
        }
    }
    let seats: Vec<_> = s
        .joints()
        .into_iter()
        .filter(|j| j.edit_command == "joint.notch")
        .map(|j| j.id)
        .collect();
    drawing["model"]["joints"]
        .as_array_mut()
        .unwrap()
        .retain(|j| !seats.contains(&j["id"].as_u64().unwrap()));
    newest()
        .save(&path, &frato_io_native::Package::new(drawing))
        .unwrap();
    let all: Vec<_> = s.elements().into_iter().map(|e| e.id).collect();
    for (command, args, wall, z) in [
        ("roof.edit", json!({"roof":1,"height":3110}), 1, 7053.43),
        (
            "modify.copy",
            json!({"elements":all,"by":[0,20000,0]}),
            3,
            7043.43,
        ),
        (
            "wall.opening",
            json!({"wall":1,"position":3000,"measure":"middle","width":1000,"height":1000,"sill":1000,"kind":"window"}),
            1,
            5000.0,
        ),
    ] {
        run(&mut s, "file.open", json!({"path":path,"discard":true}));
        assert_eq!(highest(&s, 1), 5000.0);
        let done = run(&mut s, command, args);
        assert!((highest(&s, wall) - z).abs() < 0.01);
        if z == 5000.0 {
            assert!(
                done.notes
                    .iter()
                    .any(|n| n.en.contains("4.176 m²") && n.en.contains("top=roof"))
            );
        } else {
            let both = format!("wall {wall}, wall {}", wall + 1);
            assert_eq!(
                done.notes
                    .iter()
                    .filter(|n| n.en.contains("now reach") && n.en.contains(&both))
                    .count(),
                1
            );
        }
    }
}

/// The middle wall spans 9817..10182: it receives both 80 wide ties, the two outside walls one each.
#[test]
fn both_roofs_cut_the_party_wall() {
    let mut s = end_walls("panel 365 Brick", 365, true);
    let peak = 7100.0 - 40.0 * 2_f64.sqrt();
    let gross = 3.0 * 7270.0 * (peak - 7270.0 / 4.0) * 365.0;
    let pocket = (2.0 * (peak - 5000.0) - 160.0) * 160.0 * 80.0;
    for (params, n) in [
        (collars(1), 2.0),
        (collars(2), 4.0),
        (json!({"roof":1,"collar_ties":false}), 2.0),
    ] {
        run(&mut s, "roof.frame", params);
        assert!((bricks(&mut s) * 1e9 - (gross - n * pocket)).abs() < 1.0);
        assert_eq!(overlaps(&mut s), 0);
    }
}

/// A 45° triangle with rise 2043.43 (2044.43 when raised by 1), even if only
/// the outermost leaf ends there. Only the gable with a tie left still has a gap.
#[test]
fn an_open_gable_is_measured_across_all_layers() {
    for (t, extra) in [(235, ""), (335, "; panel 100 Klinker")] {
        let layers = format!("panel 15 OSB; studs 160 C24; panel 60 Holzfaser{extra}");
        let mut s = end_walls(&layers, t, false);
        run(
            &mut s,
            "wall.edit",
            json!({"wall":[1,2],"top":"roof","roof":1}),
        );
        let frame = run(&mut s, "roof.frame", collars(1));
        assert_eq!(
            frame
                .notes
                .iter()
                .filter(|n| n.en.contains("4.176 m²"))
                .count(),
            2
        );
        let tie = s
            .elements()
            .into_iter()
            .find(|e| {
                e.height == 160.0
                    && e.width == 80.0
                    && s.place(e.id)
                        .is_some_and(|p| p.high[0] < 100.0 && (p.low[2] - 5000.0).abs() < 0.01)
            })
            .unwrap();
        run(&mut s, "edit.delete", json!({"elements":[tie.id]}));
        let edit = run(&mut s, "roof.edit", json!({"roof":1,"height":3101}));
        let gaps: Vec<_> = edit
            .notes
            .iter()
            .filter(|n| n.en.contains("of the gable stay open"))
            .collect();
        assert_eq!(gaps.len(), 1, "{:?}", edit.notes);
        assert!(gaps[0].en.contains("Wall 1: 4.180 m²") && !gaps[0].en.contains("tie"));
        assert!((highest(&s, 2) - (7101. - 40. * 2_f64.sqrt())).abs() < 0.01);
    }
}

/// Walls 1 and 3 of 2500 carry the plates at the eaves; wall 5 is the gable over the full depth of 6000, in the place of
/// wall 2, so that its ends lie under both plates. The rafters rest 40 deep on plates of 120: over the outer face their
/// underside is at 2620 - 40 / cos, and up to the purlin of 140 at the ridge it rises over 2930. Only a wall that carries
/// lifts the roof, not one that ends below it. With heights of its own the gable counts by the one at the plates, and wall 1
/// by its highest place.
#[test]
fn a_wall_that_ends_below_a_roof_does_not_lift_it() {
    const PITCH: f64 = 0.7;
    let gable = json!({"start": [9825, 0, 0], "end": [9825, 6000, 0], "height": 2500});
    let up = json!({"wall": 5, "top": "roof", "roof": 1});
    let below = |eaves: f64, pitch: f64| eaves + 120.0 - 40.0 / pitch.cos() + 2930.0 * pitch.tan();
    let level = ("wall.create", gable);
    let up = ("wall.edit", up);
    let all = |s: &Session, walls: &[u64]| -> Vec<u64> {
        let all = s.constructions().into_iter().filter(|c| c.kind == "walls");
        let named = all.flat_map(|c| c.elements);
        let of = |id: &u64| {
            s.elements()
                .iter()
                .any(|e| e.id == *id && walls.iter().any(|w| e.group == format!("Wand {w}")))
        };
        named.filter(of).collect()
    };
    type Step = (&'static str, Value);
    // What is done, to all parts of which walls, and where the plates and the top of the gable are then.
    type Case = (Vec<Step>, Option<(&'static [u64], Value)>, [f64; 4], f64);
    let own = |wall: u64, heights: &str| ("wall.edit", json!({"wall": wall, "heights": heights}));
    let cases: [Case; 10] = [
        (
            vec![level.clone(), up.clone()],
            None,
            [2500.0; 4],
            below(2500.0, PITCH),
        ),
        // It follows the roof, and moved it still does.
        (
            vec![
                level.clone(),
                up.clone(),
                ("roof.edit", json!({"pitch": 0.5})),
            ],
            None,
            [2500.0; 4],
            below(2500.0, 0.5),
        ),
        (
            vec![
                level.clone(),
                up.clone(),
                ("wall.edit", json!({"wall": 5, "base": -200})),
            ],
            None,
            [2500.0; 4],
            below(2500.0, PITCH),
        ),
        // All that is chosen is to end at the roof.
        (
            vec![level.clone()],
            Some((&[1, 3, 5], json!({"top": "roof", "roof": 1}))),
            [2500.0; 4],
            below(2500.0, PITCH),
        ),
        // Walls that carry the plates are made higher, before the gable ends at the roof and after it.
        (
            vec![level.clone()],
            Some((&[1, 3, 5], json!({"height": 2600}))),
            [2600.0; 4],
            2600.0,
        ),
        (
            vec![level.clone(), up],
            Some((&[1, 3], json!({"height": 2600}))),
            [2600.0; 4],
            below(2600.0, PITCH),
        ),
        (
            vec![level.clone(), own(5, "2500; 4500; 2500")],
            None,
            [2500.0; 4],
            4500.0,
        ),
        (
            vec![level.clone(), own(5, "2600; 4500; 2600")],
            None,
            [2600.0; 4],
            4500.0,
        ),
        // Its ends go up while its highest place stays.
        (
            vec![
                level.clone(),
                own(5, "2500; 4500; 2500"),
                own(5, "2700; 4500; 2700"),
            ],
            None,
            [2700.0; 4],
            4500.0,
        ),
        // A straight plate along the wall lies on its highest place. The gables have no height of their own.
        (
            vec![level, own(1, "2500; 2800; 2500")],
            None,
            [2800.0, 2800.0, 2500.0, 2800.0],
            2500.0,
        ),
    ];
    for (n, (steps, chosen, eaves, top)) in cases.into_iter().enumerate() {
        let (mut s, _) = Fake::session();
        walls_along(&mut s, &HOUSE, 175.0, &json!({"height": 2500}));
        run(&mut s, "roof.create", json!({"pitch": PITCH}));
        run(&mut s, "wall.delete", json!({"wall": 2}));
        for (id, params) in steps {
            run(&mut s, id, params);
        }
        if let Some((walls, mut params)) = chosen {
            params["elements"] = json!(all(&s, walls));
            run(&mut s, "wall.edit", params);
        }
        assert_eq!(seats(&s, 1), eaves, "{n}");
        let is = highest(&s, 5);
        assert!((is - top).abs() < 1e-6, "{n}: {is}, {top}");
    }

    // Nothing is left of a wall whose foot is above the roof: this one ends under the plate at 2500.
    let (mut s, _) = Fake::session();
    walls_along(&mut s, &HOUSE, 175.0, &json!({"height": 2500}));
    run(&mut s, "roof.create", json!({"pitch": PITCH}));
    let linked = json!({"wall": 1, "top": "roof", "roof": 1});
    run(&mut s, "wall.edit", linked);
    let before = fingerprint(&s);
    let error = run_err(&mut s, "wall.edit", json!({"wall": 1, "base": 2600}));
    let CommandError::Refused(message) = error else {
        panic!("{error:?}")
    };
    let starts = "Wand 1 kann nicht am Dach enden: Ihr Fuß auf 2600 liegt über Dach 1,";
    assert!(message.de.starts_with(starts), "{message:?}");
    assert_eq!(fingerprint(&s), before);
}

/// Walls 2 and 4 of 2500 lie under the eaves of a house of 10 by 6 m whose end walls 1 and 3 are drawn over its whole
/// depth, so that the plates lie on their ends as well: made 300 lower, walls 2 and 4 leave the roof where it is. Drawn
/// the other way round the end walls stand between the others, and the plate goes down with its wall.
#[test]
fn a_roof_that_stays_above_a_lowered_wall_is_told() {
    let house = |across: bool, roof: Value| {
        let (mut s, _) = Fake::session();
        let mut corners = HOUSE;
        if across {
            corners.reverse();
            corners.rotate_right(1);
        }
        for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
            let wall =
                json!({"start": [from[0], from[1], 0], "end": [to[0], to[1], 0], "height": 2500});
            run(&mut s, "wall.create", wall);
        }
        run(&mut s, "roof.create", roof);
        s
    };
    let lower = |s: &mut Session, wall: u64, height: f64| {
        let done = run(s, "wall.edit", json!({"wall": wall, "height": height}));
        let notes = done.notes.iter().map(|note| note.de.clone());
        let notes = notes.filter(|note| note.contains("Dach 1"));
        (notes.collect::<Vec<_>>(), done)
    };
    let finds = |s: &mut Session| -> Vec<String> {
        s.wait_idle();
        let done = run(s, "model.check", json!({"find": ["above"]}));
        let all = done.value["findings"].as_array().unwrap().iter();
        all.map(|found| found["text"]["de"].as_str().unwrap().to_owned())
            .collect()
    };
    let level = json!({"gable_walls": "level"});
    let says = |on: &str, over: &str, wall: u64, others: &str| {
        format!(
            "Dach 1 liegt auf {on} und steht 300 über {over}. Soll es herunter, {on} als Ganzes ebenso um 300 niedriger \
             machen. „wanddaten wand={wall} höhe=2500“ bringt Wand {wall} wieder darunter{others}."
        )
    };

    let mut s = house(true, level.clone());
    let one = says("Wand 1, Wand 3", "Wand 2", 2, "");
    let (notes, done) = lower(&mut s, 2, 2200.0);
    assert_eq!(notes, std::slice::from_ref(&one));
    assert_eq!(finds(&mut s), [one]);
    // Shown is the middle of the plate and not one of its corners.
    let place =
        run(&mut s, "model.check", json!({"find": ["above"]})).value["findings"][0]["place"]
            .clone();
    assert_eq!(place, json!([5000.0, 5925.0, 2200.0]));
    assert_eq!(seats(&s, 1), [2500.0; 4]);
    // The button brings the wall back, and nothing is left to say.
    let next = done.notes.iter().find_map(|note| note.next.clone());
    let next = next.unwrap();
    run(&mut s, next.id, Value::Object(next.params));
    assert_eq!(finds(&mut s), Vec::<String>::new());

    // Both are told of together, and once the end walls are lower too, the roof comes down.
    lower(&mut s, 2, 2200.0);
    lower(&mut s, 4, 2200.0);
    let others = ", ebenso mit ihrer Nummer: Wand 4";
    let on = |walls: &str| says(walls, "Wand 2, Wand 4", 2, others);
    assert_eq!(finds(&mut s), [on("Wand 1, Wand 3")]);
    lower(&mut s, 1, 2200.0);
    assert_eq!(finds(&mut s), [on("Wand 3")]);
    lower(&mut s, 3, 2200.0);
    assert_eq!(finds(&mut s), Vec::<String>::new());
    assert_eq!(seats(&s, 1), [2200.0; 4]);

    // With one eaves the same way brings only that side down. End walls that slope to it leave less than 3 above it, which
    // is told no more.
    for ends in [
        [json!({"height": 2200}), json!({"height": 2200})],
        [
            json!({"heights": "2500; 2200"}),
            json!({"heights": "2200; 2500"}),
        ],
    ] {
        let mut s = house(true, json!({"gable_walls": "level"}));
        lower(&mut s, 2, 2200.0);
        for (wall, mut params) in [1, 3].into_iter().zip(ends.clone()) {
            params["wall"] = json!(wall);
            run(&mut s, "wall.edit", params);
        }
        assert_eq!(finds(&mut s), Vec::<String>::new(), "{ends:?}");
        let mut seats = seats(&s, 1);
        seats.sort_by(f64::total_cmp);
        assert!((seats[0] - 2200.0).abs() < 3.0, "{ends:?}: {seats:?}");
        assert!((seats[3] - 2500.0).abs() < 1e-6, "{ends:?}: {seats:?}");
    }

    // One plate goes down: by 300 and not by the 0 of the other one.
    let mut s = house(false, level);
    let (notes, done) = lower(&mut s, 1, 2200.0);
    assert_eq!(notes, ["Um 300 mit abgesenkt: Dach 1."]);
    assert_eq!(done.value["lifted"], json!([{"roof": 1, "by": -300.0}]));
    assert_eq!(finds(&mut s), Vec::<String>::new());

    // With a height that was typed: plates of 120 on the walls are told of at the change, and then as plates without a
    // bearing. Those that are more than 350 above the wall were meant so.
    for (height, count) in [(2620.0, 1), (3000.0, 0)] {
        let typed = json!({"gable_walls": "level", "measure": "plate", "height": height});
        let mut s = house(true, typed);
        assert_eq!(lower(&mut s, 2, 2200.0).0.len(), count, "{height}");
        let found = finds(&mut s);
        assert_eq!(found.len(), count, "{height}: {found:?}");
        let bare = "Die Fußpfette von Dach 1 hat an Seite 3 kein Auflager: Was von Wand 2 darunter steht, endet 300 tiefer.";
        assert!(found.iter().all(|text| text.starts_with(bare)), "{found:?}");
    }
}

/// Rooms of 4 by 3.6 m outside under a roof whose plates lie on two of the walls, with something out of order: what is said
/// of the plates, and the line that mends it. Without a line nothing would close just that gap.
#[test]
fn a_plate_is_told_only_where_it_lies_free() {
    const SOLID: &str = "platte 300 Beton";
    let outline = |by: f64| {
        let (far, up) = (4000.0, 3600.0 - by);
        json!([[0, by, 0], [far, by, 0], [far, up, 0], [0, up, 0]])
    };
    let house = |layers: &str, depth: f64, by: f64, height: f64| {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let corners = [[0.0, 0.0], [4000.0, 0.0], [4000.0, 3600.0], [0.0, 3600.0]];
        walls_along(
            &mut s,
            &corners,
            depth,
            &json!({"height": 1000, "layers": layers}),
        );
        let roof = json!({"outline": outline(by), "height": height, "pitch": 0.5, "verge": 0,
            "gable_walls": "level"});
        run(&mut s, "roof.create", roof);
        s
    };
    let told = |s: &mut Session| -> Vec<(String, bool)> {
        s.wait_idle();
        let found = run(s, "model.check", json!({"find": ["above"]}));
        let found = found.value["findings"].as_array().unwrap().clone();
        let texts = found
            .iter()
            .map(|f| f["text"]["de"].as_str().unwrap().to_owned());
        texts
            .map(|text| {
                let said = text.split_once("kein Auflager: ").unwrap().1;
                let said = said.split(" „").next().unwrap();
                (said.to_owned(), text.contains('„'))
            })
            .collect()
    };
    let plate = |s: &Session| {
        let mut all = s.elements().into_iter();
        all.find(|e| e.name == "Fußpfette").unwrap().id
    };
    let lower =
        |wall: u64, by: u64| format!("Was von Wand {wall} darunter steht, endet {by} tiefer.");

    // A plate only on the insulation outside of the solid timber, which gives way: nothing carries it, not even the
    // level walls across, whose timber begins 160 further in than they do.
    let mut s = house(
        "platte 100 Fichte; platte 160 Holzfaser",
        260.0,
        20.0,
        1120.0,
    );
    let nothing = |wall: u64| {
        (
            format!("Von Wand {wall} steht nichts Tragendes darunter."),
            false,
        )
    };
    assert_eq!(told(&mut s), [nothing(1), nothing(3)]);

    // Masonry carries, also with a name that speaks of insulation.
    for name in ["Wärmedämmziegel", "Dämmstein", "Porenbeton gedämmt"] {
        let mut s = house(&format!("platte 365 {name}"), 365.0, 0.0, 1120.0);
        assert_eq!(told(&mut s), [], "{name}");
    }

    // Plates 200 above their walls lie free, until posts of 100 stand under both ends of one.
    let mut s = house(SOLID, 300.0, 0.0, 1320.0);
    assert_eq!(told(&mut s), [(lower(1, 200), true), (lower(3, 200), true)]);
    for x in [60.0, 3940.0] {
        beam(&mut s, [x, 60.0, 1000.0], [x, 60.0, 1200.0], 100.0, 100.0);
    }
    assert_eq!(told(&mut s), [(lower(3, 200), true)]);

    // Moved up by 30 by hand a plate is free, and the height of its wall would lift the roof with it. Moved down by 200 onto
    // its wall it lies there, whatever the rule says.
    let mut s = house(SOLID, 300.0, 0.0, 1120.0);
    assert_eq!(told(&mut s), []);
    let first = plate(&s);
    run(
        &mut s,
        "modify.move",
        json!({"elements": [first], "by": [0, 0, 30]}),
    );
    assert_eq!(told(&mut s), [(lower(1, 30), false)]);
    let mut s = house(SOLID, 300.0, 0.0, 1320.0);
    let first = plate(&s);
    run(
        &mut s,
        "modify.move",
        json!({"elements": [first], "by": [0, 0, -200]}),
    );
    assert_eq!(told(&mut s), [(lower(3, 200), true)]);

    // The top of the floor is at 1000 + 200 + 22, and the plates are 8 above it. To lift the walls would lift the floor.
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0.0, 0.0], [4000.0, 0.0], [4000.0, 3600.0], [0.0, 3600.0]];
    walls_along(
        &mut s,
        &corners,
        300.0,
        &json!({"height": 1000, "layers": SOLID}),
    );
    let floor = json!({"height": 1000, "joist_height": 200, "above": "platte 22 OSB/3"});
    run(&mut s, "floor.create", floor);
    run(&mut s, "roof.create", json!({"pitch": 0.5}));
    assert_eq!(told(&mut s), []);
    run(&mut s, "roof.edit", json!({"height": 1350}));
    let said = told(&mut s);
    assert_eq!(said.len(), 2, "{said:?}");
    for (text, has_line) in said {
        assert!(text.starts_with("Das Nächste darunter, Holz #"), "{text}");
        assert!(text.ends_with(", endet 8 tiefer.") && !has_line, "{text}");
    }
}

/// Masonry of 300 outside of 8000 x 5000, whose outer face the plates of 120 are flush with. They run from -700 to 8700
/// with the verge. The north wall is out of line at its east end: what lies under the plate decides, and not whether the
/// wall runs like the eaves.
#[test]
fn a_wall_out_of_line_bears_a_plate_like_a_straight_one() {
    /// How far the wall is out, how long it is from the east, the gap above all walls, the turn in degrees.
    type Case = (f64, f64, f64, f64, &'static str);
    // The number of each side that is told of, the free length if a part is held, and how much lower the wall ends.
    let told = |(out, long, gap, degrees, shape): Case| -> Vec<(u32, Option<f64>, Option<f64>)> {
        let mut s = Session::new(Arc::new(KernelGeometry));
        let turn = DVec2::from_angle(degrees.to_radians());
        let at = |x: f64, y: f64| turn.rotate(DVec2::new(x, y)).extend(0.0);
        let west = 8000.0 - long;
        for [start, end] in [
            [at(0.0, 0.0), at(8000.0, 0.0)],
            [at(8000.0, 0.0), at(8000.0, 5000.0 + out)],
            [
                at(8000.0, 5000.0 + out),
                at(west, 5000.0 + out * west / 8000.0),
            ],
            [at(0.0, 5000.0), at(0.0, 0.0)],
        ] {
            let wall = json!({"start": start, "end": end, "height": 2500,
                "layers": "solid 300 Brick masonry"});
            run(&mut s, "wall.create", wall);
        }
        let outline = [
            (-300., -300.),
            (8300., -300.),
            (8300., 5300.),
            (-300., 5300.),
        ];
        let roof = json!({"outline": outline.map(|(x, y)| at(x, y)), "shape": shape, "pitch": 0.7,
            "height": 2620.0 + gap, "measure": "plate", "above_plate": 130});
        run(&mut s, "roof.create", roof);
        s.wait_idle();
        let found = run(&mut s, "model.check", json!({"find": ["above"]}));
        let found = found.value["findings"].as_array().unwrap().clone();
        let number = |text: &str, before: &str, after: &str| {
            let rest = text.split_once(before)?.1;
            rest.split_once(after)?.0.replace(',', ".").parse().ok()
        };
        let texts = found.iter().map(|own| own["text"]["de"].as_str().unwrap());
        texts
            .map(|text| {
                let side = text.split_once("Seite ").unwrap().1;
                let side = side.split(' ').next().unwrap().parse().unwrap();
                let long = number(text, " auf ", " mm kein Auflager");
                (side, long, number(text, "endet ", " tiefer"))
            })
            .collect()
    };
    let gable = "gable";
    for gap in [5.0, 30.0, 200.0] {
        for (out, degrees) in [(20.0, 0.0), (50.0, 23.0), (200.0, 0.0)] {
            let case = (out, 8000.0, gap, degrees, gable);
            let low = Some(gap);
            assert_eq!(told(case), [(1, None, low), (3, None, low)], "{case:?}");
        }
    }
    let low = Some(30.0);
    let hip = [1, 2, 3, 4].map(|side| (side, None, low));
    assert_eq!(told((20.0, 8000.0, 30.0, 0.0, "hip")), hip);
    // On the walls nothing is said: 200 out at one end leaves 100 of the plate on it, 100 in leaves 20.
    for case in [
        (20.0, 8000.0, 0.0, 0.0, gable),
        (20.0, 8000.0, 0.0, 0.0, "hip"),
        (200.0, 8000.0, 0.0, 23.0, gable),
        (-100.0, 8000.0, 0.0, 0.0, gable),
    ] {
        assert_eq!(told(case), [], "{case:?}");
    }
    // 200 in, the wall has 10 left under the plate where it is 110 in, at 4400: 4300 to the end. One that begins at 3000
    // leaves 3700.
    for (case, free) in [
        ((-200.0, 8000.0, 0.0, 0.0, gable), 4300.0),
        ((50.0, 5000.0, 0.0, 23.0, gable), 3700.0),
    ] {
        let found = told(case);
        assert!(
            matches!(found[..], [(3, Some(long), None)] if (long - free).abs() < 6.0),
            "{case:?}: {found:?}"
        );
    }
}

/// The north plate of a roof lies over y = 5180 to 5300, `gap` above 2500. Each wall is drawn from x = 8000 to `to`, is 300
/// thick to the north and ends at `y` + 300, at the west end lower by the 20 of a wall out of line.
#[test]
fn a_plate_is_judged_where_it_lies_by_the_uppermost_wall_below_it() {
    struct Case {
        gap: f64,
        /// y in the east and in the west, the x of the west end, base and height.
        walls: Vec<[f64; 5]>,
        /// How far the plate is moved by hand along y.
        by: f64,
        /// Whether the plate of a second roof fills the gap.
        filled: bool,
        told: Option<&'static str>,
    }
    const NOTHING: &str = " kein Auflager: Von Wand 1 steht nichts Tragendes darunter.";
    const LOW: &str = " kein Auflager: Was von Wand 1 darunter steht, endet 30 tiefer.";
    let case = |gap: f64, walls: &[[f64; 5]], told: Option<&'static str>| Case {
        gap,
        walls: walls.to_vec(),
        by: 0.0,
        filled: false,
        told,
    };
    let askew = |by: f64| [5020.0 + by, 5000.0 + by, 0.0, 0.0, 2500.0];
    let straight = |y: f64, base: f64, height: f64| [y, y, 0.0, base, height];
    let cases = [
        // The wall leaves the plate: 5 are left at one end, 0.5, none, and then it is 360 away.
        case(0.0, &[askew(-135.0)], Some(NOTHING)),
        case(0.0, &[askew(-139.5)], Some(NOTHING)),
        case(0.0, &[askew(-200.0)], Some(NOTHING)),
        case(0.0, &[askew(-500.0)], None),
        // The same on a lower storey that stays; but a higher wall beside the plate carries something else, and so does one
        // on which a storey goes on.
        case(
            0.0,
            &[
                straight(4800.0, 0.0, 2500.0),
                straight(5000.0, -2800.0, 2500.0),
            ],
            Some(NOTHING),
        ),
        case(0.0, &[straight(5320.0, 0.0, 3000.0)], None),
        case(
            120.0,
            &[
                straight(5320.0, 0.0, 2500.0),
                straight(5320.0, 2800.0, 2500.0),
            ],
            None,
        ),
        // Plate and wall are moved together, 30 apart.
        Case {
            by: -150.0,
            ..case(30.0, &[askew(-150.0)], Some(LOW))
        },
        // A wall that begins above the roof has nothing to do with the plate.
        case(
            30.0,
            &[askew(0.0), straight(5000.0, 5000.0, 2000.0)],
            Some(LOW),
        ),
        // 120 of timber fit between the two.
        Case {
            filled: true,
            ..case(120.0, &[askew(0.0)], None)
        },
        // With 30 left above that timber the wall is what ends too low, not the other roof.
        Case {
            filled: true,
            ..case(
                150.0,
                &[askew(0.0)],
                Some(" kein Auflager: Was von Wand 1 darunter steht, endet 150 tiefer."),
            )
        },
        // 10 of the width hold it and 9 do not; 3 below is as good as touching, and 350 below is still told.
        case(0.0, &[straight(4890.0, 0.0, 2500.0)], None),
        case(0.0, &[straight(4889.0, 0.0, 2500.0)], Some(NOTHING)),
        case(3.0, &[straight(5000.0, 0.0, 2500.0)], None),
        case(
            350.0,
            &[straight(5000.0, 0.0, 2500.0)],
            Some(" kein Auflager: Was von Wand 1 darunter steht, endet 350 tiefer."),
        ),
        case(351.0, &[straight(5000.0, 0.0, 2500.0)], None),
        // The plate begins at -300, and the end of the wall is square to it: at y = 5300 it is 280 x 0.0025 further on.
        case(
            0.0,
            &[[5020.0, 5019.625, 7850.0, 0.0, 2500.0]],
            Some(" auf 8149 mm kein Auflager: Von Wand 1 steht nichts Tragendes darunter."),
        ),
        case(
            0.0,
            &[[5020.0, 5019.125, 7650.0, 0.0, 2500.0]],
            Some(" auf 7949 mm kein Auflager: Von Wand 1 steht nichts Tragendes darunter."),
        ),
    ];
    for (index, case) in cases.iter().enumerate() {
        for degrees in [0.0_f64, 23.0] {
            let turn = DVec2::from_angle(degrees.to_radians());
            let at = |x: f64, y: f64, z: f64| turn.rotate(DVec2::new(x, y)).extend(z);
            let mut s = Session::new(Arc::new(KernelGeometry));
            for &[east, west, to, base, height] in &case.walls {
                let wall = json!({"start": at(8000.0, east, base), "end": at(to, west, base), "height": height,
                    "layers": "solid 300 Brick masonry"});
                run(&mut s, "wall.create", wall);
            }
            let roof = |s: &mut Session, y: f64, height: f64| {
                let outline = [
                    (-300., -300.),
                    (8300., -300.),
                    (8300., 5300.),
                    (-300., 5300.),
                ];
                let roof = json!({"outline": outline.map(|(x, at_y)| at(x, y + at_y, 0.0)), "pitch": 0.7,
                    "height": height, "measure": "plate", "above_plate": 130, "verge": 0});
                run(s, "roof.create", roof);
                // The plates are made side by side, the northern one last.
                let plates = s.elements().into_iter().filter(|e| e.name == "Fußpfette");
                plates.map(|e| e.id).max().unwrap()
            };
            let shift = |s: &mut Session, plate, by: f64| {
                let by = json!({"elements": [plate], "by": at(0.0, by, 0.0)});
                run(s, "modify.move", by);
            };
            let plate = roof(&mut s, 0.0, 2620.0 + case.gap);
            if case.by != 0.0 {
                shift(&mut s, plate, case.by);
            }
            if case.filled {
                let other = roof(&mut s, 10_000.0, 2620.0);
                shift(&mut s, other, -10_000.0);
            }
            s.wait_idle();
            let found = run(&mut s, "model.check", json!({"find": ["above"]}));
            let found = found.value["findings"].as_array().unwrap().clone();
            let texts = found.iter().map(|own| own["text"]["de"].as_str().unwrap());
            let told: Vec<&str> = texts
                .map(|text| text.split(" „").next().unwrap())
                .map(|text| {
                    text.strip_prefix("Die Fußpfette von Dach 1 hat an Seite 3")
                        .unwrap_or(text)
                })
                .collect();
            let expected: Vec<&str> = case.told.into_iter().collect();
            assert_eq!(told, expected, "case {index}, {degrees} degrees");
        }
    }
}

/// A knee wall 639 high under plates 120 x 120, turned by 23 degrees: 25 + 300 + 15 of concrete, a cladding of 40
/// on studs of 160, or insulation of 160 on solid timber of 100 with a plate of 140. `place` is how far the outer edge of the plate is inside of the outermost face.
///
/// The rafters of 160 are cut a quarter deep at the plate, whose top is at 759: above its outer edge their underside is
/// at 759 - 40 / cos, that is 702.43 at 45 degrees and 712.81 at 30. A layer that carries no plate ends at 639, or below
/// them at its outer edge: 702.43 - 205 = 497.43 and 712.81 - 205 tan 30 = 594.45 for the concrete outside,
/// 702.43 - 135 = 567.43 and 712.81 - 135 tan 30 = 634.87 for the cladding, 702.43 - 120 = 582.43 for the insulation,
/// although 40 of the plate lie over it. What carries the plate stays at 639.
///
/// So a rafter lies in what carries the plate where that goes further out, 180 outside of the edge of the plate with
/// concrete. That is an overlap 80 wide: at 45 degrees a triangle of 639 - (702.43 - 180) = 116.57 both ways, 543,529 mm3,
/// at 30 degrees of 30.11 by 52.15, 62,816 mm3; with studs 95 outside of it 639 - (702.43 - 95) = 31.57, 39,862 mm3.
#[test]
fn what_carries_the_plate_stays_under_it() {
    const SOLID: &str = "platte 15 Gipskarton; platte 300 Beton; platte 25 Beton";
    const STUDS: &str = "platte 15 OSB; ständer 160; platte 40 Holzfaser";
    const WARM: &str = "platte 100 Fichte; platte 160 Holzfaser";
    let turned = |x: f64, y: f64| {
        let (sin, cos) = 23_f64.to_radians().sin_cos();
        [x * cos - y * sin, x * sin + y * cos]
    };
    // How high the outermost layer ends, and what a rafter shares with the wall.
    for (layers, pitch, place, outer, shared) in [
        (SOLID, 45.0, 205.0, 497.43, 543_529.0),
        (SOLID, 30.0, 205.0, 594.45, 62_816.0),
        (SOLID, 45.0, 25.0, 639.0, 0.0),
        (SOLID, 45.0, -35.0, 639.0, 0.0),
        (WARM, 45.0, 120.0, 582.43, 0.0),
        (STUDS, 45.0, 135.0, 567.43, 39_862.0),
        (STUDS, 30.0, 135.0, 634.87, 0.0),
        (STUDS, 45.0, 40.0, 639.0, 0.0),
    ] {
        let what = format!("{layers}, {pitch} degrees, {place}");
        let [total, main, last] = match layers {
            SOLID => [340.0, 300.0, 25.0],
            WARM => [260.0, 100.0, 160.0],
            _ => [215.0, 160.0, 40.0],
        };
        let corners = |by: f64| {
            let (x, y) = (8680.0, 6680.0 - by);
            [[0.0, by], [x, by], [x, y], [0.0, y]].map(|[x, y]| turned(x, y))
        };
        let mut s = Session::new(Arc::new(KernelGeometry));
        let more = json!({"height": 639, "layers": layers});
        walls_along(&mut s, &corners(0.0), total, &more);
        let edge = corners(place).map(|[x, y]| [x, y, 0.0]);
        let roof = json!({"outline": edge, "height": 759, "pitch": f64::to_radians(pitch), "overhang": 650,
            "verge": 0, "rafter_height": 160, "gable_walls": "level",
            "plate_width": if layers == WARM { 140 } else { 120 }});
        run(&mut s, "roof.create", roof);
        s.wait_idle();

        // The height and the volume of a layer of wall 1, which goes through at its corners.
        let (scene, elements) = (s.scene(), s.elements());
        let layer = |thickness: f64| {
            let own = elements.iter().filter(|e| e.group.contains("Wand 1"));
            let own: Vec<u64> = own
                .filter(|e| e.height == thickness || e.width == thickness)
                .map(|e| e.id)
                .collect();
            let items = scene.items.iter().filter(|item| own.contains(&item.id));
            items.fold((0.0_f64, 0.0), |(top, volume), item| {
                let points = item.mesh.positions.iter();
                let heights = points.map(|point| item.frame.point_to_world(*point).z);
                let volume = volume + item.mesh.enclosed_volume();
                (heights.fold(top, f64::max), volume)
            })
        };
        let near = |value: f64, by_hand: f64, within: f64| {
            let off = (value - by_hand).abs();
            assert!(off <= within, "{what}: {value} instead of {by_hand}");
        };
        let (top, volume) = layer(main);
        near(top, 639.0, 0.01);
        if layers != STUDS {
            near(volume, (8680.0 - 2.0 * last) * main * 639.0, 1000.0);
        }
        let (top, volume) = layer(last);
        near(top, outer, 0.01);
        near(volume, 8680.0 * last * outer, 8680.0 * last * 0.01);

        let found = |s: &mut Session, params: Value| {
            s.wait_idle();
            let outcome = run(s, "model.check", params);
            outcome.value["findings"].as_array().unwrap().clone()
        };
        let all = found(&mut s, json!({}));
        assert!(
            all.iter().all(|f| f["kind"] == "overlap"),
            "{what}: {all:?}"
        );
        let most = all.iter().map(|f| f["volume"].as_f64().unwrap());
        near(most.fold(0.0, f64::max), shared, 1.0);

        // With the roof 50 higher both plates hang in the air, and each finding says what brings its wall up to it. A
        // timber that comes up to one of them only at its end carries nothing.
        run(&mut s, "roof.edit", json!({"height": 809}));
        let from = turned(100.0, place + 60.0);
        let to = turned(3100.0, place + 60.0);
        beam(
            &mut s,
            [from[0], from[1], 700.0],
            [to[0], to[1], 200.0],
            60.0,
            60.0,
        );
        for wall in [1, 3] {
            let bare = found(&mut s, json!({"find": ["above"]}));
            let text = bare[0]["text"].clone();
            let text = ["de", "en"].map(|language| text[language].as_str().unwrap().to_owned());
            let says = format!("Was von Wand {wall} darunter steht, endet 50 tiefer.");
            assert!(text[0].contains(&says), "{what}: {bare:?}");
            assert_eq!(
                bare.len(),
                if wall == 1 { 2 } else { 1 },
                "{what}: {bare:?}"
            );
            follow(&mut s, &text);
        }
        let bare = found(&mut s, json!({"find": ["above"]}));
        assert_eq!(bare, Vec::<Value>::new(), "{what}");
    }
}
