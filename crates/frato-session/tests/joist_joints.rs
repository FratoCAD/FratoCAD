//! Joists in pieces over a wall: blunt, side by side or spliced, through the public interface. Where every piece lies is
//! tested in `frato-floor`.
#![cfg(feature = "kernel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::{CommandHost, ElementView, JointView, Outcome};
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// 14 000 x 9000 over all with walls of 160, a wall of 100 across the joists at 4500 and one along them at 7000 before
/// that. No joist is longer than 6000, so that 25 of them are in pieces.
fn house(s: &mut Session, [width, depth]: [f64; 2], across: f64) {
    let outline = [[0.0, 0.0], [width, 0.0], [width, depth], [0.0, depth]];
    walls_along(s, &outline, 160.0, &json!({"build_up": "frame"}));
    let start = across - 50.0;
    for (start, end) in [
        ([160.0, start, 0.0], [width - 160.0, start, 0.0]),
        ([7050.0, 160.0, 0.0], [7050.0, start, 0.0]),
    ] {
        let wall = json!({"start": start, "end": end, "side": "left", "layers": "ständer 100"});
        run(s, "wall.create", wall);
    }
}

fn floor_with(s: &mut Session, rules: &Value) -> Outcome {
    run(s, "floor.create", json!({"along": [0, 1, 0]}));
    let mut all = json!({"longest": 6000});
    let rules = rules.as_object().unwrap().clone();
    all.as_object_mut().unwrap().extend(rules);
    run(s, "floor.frame", all)
}

fn joists(s: &Session) -> Vec<ElementView> {
    let all = s.elements().into_iter();
    all.filter(|own| own.group.starts_with("Decke") && own.height == 240.0)
        .collect()
}

fn splices(s: &Session) -> Vec<JointView> {
    let all = s.joints().into_iter();
    all.filter(|joint| joint.edit_command == "joint.splice")
        .collect()
}

fn findings(s: &mut Session) -> Value {
    s.wait_idle();
    run(s, "model.check", json!({})).value["findings"].clone()
}

/// The stair begins before the wall, the other opening behind it, and the girder makes a second field.
fn check_no_clashes(share: Share) {
    let nothing: [(&str, Value); 0] = [];
    let near = [
        (
            "floor.opening",
            json!({"from": [9000, 1000, 0], "to": [10_000, 4000, 0]}),
        ),
        (
            "floor.opening",
            json!({"from": [3000, 4700, 0], "to": [4000, 7000, 0]}),
        ),
    ];
    let girder = [(
        "floor.girder",
        json!({"from": [0, 7500, 0], "place": "flush"}),
    )];
    let rules = [
        json!({"joist_joint": "beside", "blocking": ["walls", "ends"], "rim": true}),
        json!({"joist_joint": "scarf", "blocking": ["walls"]}),
        json!({"joist_splice": "upright"}),
        json!({"joist_splice": "slanted"}),
    ];
    let cases = rules.iter().flat_map(|rules| {
        [&nothing[..], &near, &girder]
            .into_iter()
            .map(move |more| (rules, more))
    });
    for (number, (rules, more)) in share.of(cases.enumerate()) {
        let mut s = Session::new(Arc::new(KernelGeometry));
        house(&mut s, [14_000.0, 9000.0], 4500.0);
        floor_with(&mut s, rules);
        for (id, params) in more {
            run(&mut s, id, params.clone());
        }
        assert_eq!(findings(&mut s), json!([]), "{rules} {more:?}");
        let all: Vec<u64> = s.elements().iter().map(|own| own.id).collect();
        let before = (joists(&s).len(), splices(&s).len());
        assert_eq!(before.1 > 15, number >= 3, "{rules} {more:?}");
        let turn = json!({"elements": all, "centre": [0, 0, 0], "axis": [0, 0, 1],
            "angle": 23_f64.to_radians()});
        run(&mut s, "modify.rotate", turn);
        run(&mut s, "floor.frame", json!({"spacing": 600}));
        run(&mut s, "floor.frame", json!({"spacing": 625}));
        assert_eq!((joists(&s).len(), splices(&s).len()), before);
        assert_eq!(findings(&mut s), json!([]), "turned: {rules} {more:?}");
    }
}

shares!(check_no_clashes:
    no_clashes_0 no_clashes_1 no_clashes_2 no_clashes_3 no_clashes_4 no_clashes_5
    no_clashes_6 no_clashes_7 no_clashes_8 no_clashes_9 no_clashes_10 no_clashes_11);

/// The lying lap ends at 4740, the upright one at 4580. The header lies 80 before the opening, and the face of the girder
/// 80 before its middle.
#[test]
fn a_hanger_beside_a_splice_has_room() {
    let opening = |from: f64| {
        let corners = json!({"from": [3000, from, 0], "to": [4200, 6500, 0]});
        ("floor.opening", corners)
    };
    let girder = |at: f64| {
        let flush = json!({"from": [0, at, 0], "width": 160, "place": "flush"});
        ("floor.girder", flush)
    };
    for (lap, (id, params)) in [
        ("lying", opening(4830.0)),
        ("lying", opening(4862.0)),
        ("upright", opening(4670.0)),
        ("upright", opening(4702.0)),
        ("lying", girder(4885.0)),
        ("lying", girder(4900.0)),
    ] {
        let mut s = Session::new(Arc::new(KernelGeometry));
        house(&mut s, [14_000.0, 9000.0], 4500.0);
        floor_with(
            &mut s,
            &json!({"joist_splice": lap, "split": id == "floor.girder"}),
        );
        run(&mut s, id, params.clone());
        assert_eq!(findings(&mut s), json!([]), "{lap} {params}");
    }
}

/// The pieces go 4500 to the middle of the wall and are sawn 240 longer for a lap of 480.
#[test]
fn a_splice_belongs_to_the_floor_and_keeps_what_was_changed_by_hand() {
    let mut s = Session::new(Arc::new(KernelGeometry));
    house(&mut s, [14_000.0, 9000.0], 4500.0);
    let outcome = floor_with(&mut s, &json!({"joist_joint": "scarf"}));
    assert_eq!(outcome.notes, vec![]);
    s.wait_idle();
    assert_eq!((joists(&s).len(), splices(&s).len()), (50, 25));
    for joist in joists(&s) {
        assert_eq!(joist.cut_length.map(f64::round), Some(4740.0));
    }

    // One is made longer by hand, and stays so while the floor and the others change.
    let own = splices(&s)[3].clone();
    let longer = json!({"joint": own.id, "params": {"length": 600}});
    run(&mut s, "joint.edit", longer);
    run(&mut s, "floor.frame", json!({"joist_height": 260}));
    let lengths = |s: &Session| {
        let all = splices(s).into_iter();
        let all = all.map(|joint| (joint.id == own.id, joint.params["length"].as_f64().unwrap()));
        let mut all: Vec<_> = all.collect();
        all.sort_by(|a, b| a.partial_cmp(b).unwrap());
        all
    };
    let mut wanted = vec![(false, 520.0); 24];
    wanted.push((true, 600.0));
    assert_eq!(lengths(&s), wanted);
    let undone = lengths(&s);
    run(&mut s, "floor.frame", json!({"joist_joint": "beside"}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(lengths(&s), undone);

    // A piece with another section does not fit its splice, and beside another piece it lies in that. The check says so.
    let piece = own.elements[1];
    let thicker = json!({"elements": [piece], "width": 120});
    run(&mut s, "modify.section", thicker);
    for joint in ["scarf", "beside"] {
        run(&mut s, "floor.frame", json!({"joist_joint": joint}));
        let all = s.elements();
        let width = all.iter().find(|own| own.id == piece).unwrap().width;
        assert_eq!(width, 120.0, "{joint}");
        assert_ne!(findings(&mut s), json!([]), "{joint}");
    }
}

/// The setting counts for new floors only.
#[test]
fn a_new_floor_takes_the_usual_joint() {
    let (mut s, _) = Fake::session();
    house(&mut s, [14_000.0, 9000.0], 4500.0);
    s.set_usual_joist_joint("beside");
    // On a wall along them lie 40, 7000 and 13960.
    let outcome = floor_with(&mut s, &json!({}));
    let told = outcome.notes.iter().map(|note| note.de.as_str());
    let told: Vec<&str> = told.filter(|note| note.contains("stumpf")).collect();
    assert_eq!(told.len(), 1, "{outcome:?}");
    assert!(told[0].starts_with("Bei 3 Balken"), "{told:?}");
    assert!(
        told[0].contains(": 40; 7000; 13\u{202f}960.") || told[0].contains(": 40; 7000; 13960.")
    );
    s.set_usual_joist_joint("scarf");
    let was = joists(&s).len();
    let outcome = run(&mut s, "floor.frame", json!({"spacing": 625}));
    assert_eq!(
        (joists(&s).len(), splices(&s).len()),
        (was, 0),
        "{outcome:?}"
    );
}

/// Name, length and place of everything that belongs to the floor, and its splices.
fn made_of(s: &Session) -> Vec<String> {
    let round = |v: f64| (v * 10.0 + 0.2).round() / 10.0 + 0.0;
    let all = s.elements().into_iter();
    let all = all.filter(|own| own.group.starts_with("Decke"));
    let place = |id: u64| {
        let place = s.place(id).unwrap();
        (place.start.map(round), place.end.map(round))
    };
    let all = all.map(|own| format!("{} {} {:?}", own.name, round(own.width), place(own.id)));
    let splices = splices(s).into_iter().map(|joint| {
        let places: Vec<_> = joint.elements.iter().map(|id| place(*id)).collect();
        format!(
            "splice {} {} {places:?}",
            joint.params["kind"], joint.params["length"]
        )
    });
    let mut all: Vec<String> = all.chain(splices).collect();
    all.sort();
    all
}

/// 25 floors get four changes each, of the rules, of the walls below and of an opening. In the end each is the one that
/// is made at once with all of that.
fn check_changes(share: Share) {
    for seed in share.of(1..=24_u64) {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut pick = |count: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) % count
        };
        let (mut s, _) = Fake::session();
        let mut across = 4500.0;
        house(&mut s, [14_000.0, 9000.0], across);
        let mut rules = json!({"joist_joint": "beside"});
        floor_with(&mut s, &rules);
        let mut opening = None;
        for _ in 0..4 {
            let (name, value) = match pick(8) {
                0 => (
                    "joist_joint",
                    json!(["butt", "beside", "scarf"][pick(3) as usize]),
                ),
                1 => ("spacing", json!(500 + 25 * pick(8))),
                2 => ("joist_width", json!(60 + 20 * pick(4))),
                3 => ("joist_height", json!(200 + 20 * pick(4))),
                4 => ("longest", json!(5000 + 500 * pick(4))),
                5 => (
                    "along_walls",
                    json!(["on", "beside", "none"][pick(3) as usize]),
                ),
                6 => {
                    across = 4000.0 + 100.0 * pick(11) as f64;
                    let y = across - 50.0;
                    let wall =
                        json!({"wall": 5, "start": [160.0, y, 0.0], "end": [13_840.0, y, 0.0]});
                    run(&mut s, "wall.edit", wall);
                    let wall = json!({"wall": 6, "end": [7050.0, y, 0.0]});
                    run(&mut s, "wall.edit", wall);
                    continue;
                }
                _ if opening.is_none() => {
                    let x = 2000.0 + 50.0 * pick(40) as f64;
                    let y = 2000.0 + 100.0 * pick(40) as f64;
                    let hole = json!({"from": [x, y, 0.0], "to": [x + 1000.0, y + 1800.0, 0.0]});
                    run(&mut s, "floor.opening", hole.clone());
                    opening = Some(hole);
                    continue;
                }
                _ => ("overlap", json!(200 + 50 * pick(8))),
            };
            let change = json!({ name: value });
            // An overlap asks for pieces side by side.
            if name == "overlap" {
                rules["joist_joint"] = json!("beside");
            }
            rules[name] = value;
            run(&mut s, "floor.frame", change);
        }
        let (mut t, _) = Fake::session();
        house(&mut t, [14_000.0, 9000.0], across);
        floor_with(&mut t, &rules);
        if let Some(hole) = &opening {
            run(&mut t, "floor.opening", hole.clone());
        }
        // The floor looks at its walls when it is worked out.
        run(&mut s, "floor.frame", json!({"material": "C24"}));
        let (is, wanted) = (made_of(&s), made_of(&t));
        let odd: Vec<_> = is.iter().filter(|own| !wanted.contains(own)).collect();
        assert!(
            odd.is_empty() && is.len() == wanted.len(),
            "{seed}: {rules} {opening:?} {across}: {odd:#?}"
        );
    }
}

shares!(check_changes: changes_0 changes_1 changes_2 changes_3);

/// 8000 x 7000 over all, the walls 2600 high, and an inner wall across the joists at 4000. Nothing is lifted, and a joist
/// that finds no wall where it could be in pieces is told, with the wall that would do if it were higher.
#[test]
fn joists_that_stay_whole_say_which_wall_ends_too_low() {
    let low = |by: &str| {
        let de = format!(
            "Die Balken von Decke 1 laufen durch, wo eine Wand zu tief endet: Wand 5 um {by}."
        );
        let en = format!(
            "The joists of Floor 1 stay whole over what ends too low for them: Wall 5 by {by}."
        );
        Some([de, en])
    };
    let none = Some([
        "Die Balken von Decke 1 laufen durch: Keine Innenwand quer zu ihnen endet an ihrer Unterseite.".to_owned(),
        "The joists of Floor 1 stay whole: no inner wall across them ends at their underside.".to_owned(),
    ]);
    for (inner, rules, pieces, told) in [
        (Some(2500.0), json!({"split": true}), 1, low("100")),
        (
            Some(2549.5),
            json!({"split": true, "joist_joint": "beside"}),
            1,
            low("50.5"),
        ),
        // Up to 50 are for a strip or a shim.
        (Some(2550.0), json!({"split": true}), 2, None),
        (Some(2600.0), json!({"split": true}), 2, None),
        (Some(2500.0), json!({"spacing": 625}), 1, None),
        (None, json!({"split": true}), 1, none),
    ] {
        let (mut s, _) = Fake::session();
        let outline = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 7000.0], [0.0, 7000.0]];
        walls_along(
            &mut s,
            &outline,
            160.0,
            &json!({"build_up": "frame", "height": 2600}),
        );
        if let Some(height) = inner {
            let wall = json!({"start": [160, 4000, 0], "end": [7840, 4000, 0], "height": height, "build_up": "inner"});
            run(&mut s, "wall.create", wall);
        }
        run(&mut s, "floor.create", json!({"along": [0, 1, 0]}));
        run(&mut s, "floor.frame", json!({"along_walls": "none"}));
        let whole = joists(&s).len();
        let walls = |s: &Session| -> Vec<Value> {
            let all = s.constructions().into_iter();
            all.filter(|c| c.kind == "walls")
                .map(|c| c.params)
                .collect()
        };
        let before = walls(&s);
        let of_joists = |outcome: &Outcome| {
            let notes = outcome.notes.iter();
            let mut own = notes.filter(|note| note.en.contains("stay whole"));
            let first = own
                .next()
                .map(|note| [note.de.replace('\u{202f}', ""), note.en.clone()]);
            assert!(own.next().is_none(), "{outcome:?}");
            first
        };
        let told = told.map(|[de, en]| [de.replace("50.5", "50,5"), en]);
        let outcome = run(&mut s, "floor.frame", rules.clone());
        assert_eq!(of_joists(&outcome), told, "{inner:?} {rules}");
        if rules.get("spacing").is_none() {
            assert_eq!(joists(&s).len(), pieces * whole, "{inner:?} {rules}");
        }
        assert_eq!(walls(&s), before, "{inner:?} {rules}");
        // What was told is not told again with something else.
        let outcome = run(&mut s, "floor.frame", json!({"joist_width": 100}));
        assert_eq!(of_joists(&outcome), None, "{inner:?} {rules}");
        let outcome = run(&mut s, "floor.edit", json!({"name": "Keller"}));
        assert_eq!(of_joists(&outcome), None, "{inner:?} {rules}");
    }
}

/// The outer walls go through two storeys. The inner wall carries the lower floor and is not too low for the upper one.
#[test]
fn a_wall_that_carries_a_floor_below_is_not_too_low() {
    let (mut s, _) = Fake::session();
    let outline = [[0.0, 0.0], [8000.0, 0.0], [8000.0, 7000.0], [0.0, 7000.0]];
    let outer = json!({"build_up": "frame", "height": 5400});
    walls_along(&mut s, &outline, 160.0, &outer);
    let wall = json!({"start": [160, 4000, 0], "end": [7840, 4000, 0], "height": 2500, "build_up": "inner"});
    run(&mut s, "wall.create", wall);
    for height in [2500, 5400] {
        let floor = json!({"along": [0, 1, 0], "height": height, "measure": "bottom"});
        run(&mut s, "floor.create", floor);
    }
    let outcome = run(&mut s, "floor.frame", json!({"floor": 2, "split": true}));
    let told: Vec<&str> = outcome.notes.iter().map(|note| note.en.as_str()).collect();
    let expected =
        "The joists of Floor 2 stay whole: no inner wall across them ends at their underside.";
    assert_eq!(told, [expected]);
}
