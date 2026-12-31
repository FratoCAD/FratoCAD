//! What the elements of walls and floors weigh and how they hang at the crane, on the real kernel: weights and
//! places come from the solids.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use common::*;
use frato_command::{CommandError, CommandHost, ElementKind, Message, Outcome};
use frato_geom::DVec3;
use frato_io_native::Package;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// The outline gives the top of a 120 plate at 1300, so its underside is
/// 1180. A wall at 1500 reaches 320 past it, not just the 200 it went up.
#[test]
fn a_plate_left_in_the_wall_is_named_once_and_can_be_lifted() {
    let corners = [[0., 0.], [8680., 0.], [8680., 6680.], [0., 6680.]];
    let outline = corners.map(|[x, y]| [x, y, 1300.]);
    let (mut s, _) = Fake::session();
    walls_along(
        &mut s,
        &corners,
        340.,
        &json!({"height":1300,"layers":"platte 340 XZiegel"}),
    );
    let roof = json!({"outline":outline,"shape":"gable","gables":"2;4","plate_height":120,"plate_width":140,
        "pitch":40_f64.to_radians(),"gable_walls":"roof"});
    run(&mut s, "roof.create", roof);
    let seat = |s: &Session| {
        let mut plates: Vec<_> = s
            .elements()
            .into_iter()
            .filter(|e| e.name == "Fußpfette")
            .map(|e| s.place(e.id).unwrap().start[2])
            .collect();
        plates.sort_by(f64::total_cmp);
        assert_eq!(plates.len(), 2);
        plates
    };
    let before = seat(&s);
    for (walls, height, distance) in [
        (json!([1, 3]), 1500, 320),
        (json!(1), 1500, 320),
        (json!(1), 1200, 0),
        (json!(1), 1180, 0),
        (json!([1, 3]), 1100, 80),
    ] {
        let done = run(&mut s, "wall.edit", json!({"wall":walls,"height":height}));
        let notes: Vec<_> = done
            .notes
            .iter()
            .filter(|n| n.en.contains("Roof 1 stayed put"))
            .collect();
        assert_eq!(
            notes.len(),
            usize::from(distance != 0),
            "{height}: {:?}",
            done.notes
        );
        assert_eq!(seat(&s), before);
        if let [note] = notes.as_slice() {
            let mm = format!("{distance} mm");
            assert!(note.en.contains(&mm) && note.de.contains(&mm) && note.de.contains("Dach 1"));
            let line = note.next.clone().unwrap();
            if height == 1100 {
                assert!(note.de.contains("Wand 1") && note.de.contains("Wand 3"));
                assert_eq!(line.params["wall"], json!([1, 3]));
            }
            run(&mut s, line.id, Value::Object(line.params));
            let lift = if height == 1500 { 320.0 } else { 0.0 };
            let after = seat(&s);
            assert!((after[1] - before[1] - lift).abs() < 1e-6);
            let other = if walls.is_array() { lift } else { 0.0 };
            assert!((after[0] - before[0] - other).abs() < 1e-6);
            run(&mut s, "edit.undo", json!({}));
        }
        run(&mut s, "edit.undo", json!({}));
    }
    // Raising one eaves must not bring the other down from 2120 to 1620.
    run(&mut s, "wall.edit", json!({"wall":3,"height":2000}));
    run(
        &mut s,
        "roof.edit",
        json!({"roof":1,"side":3,"height":2120,"measure":"plate"}),
    );
    let high = seat(&s)[1];
    let done = run(&mut s, "wall.edit", json!({"wall":1,"height":1500}));
    let line = done
        .notes
        .iter()
        .find_map(|n| n.next.clone().filter(|l| l.id == "roof.edit"))
        .unwrap();
    assert_eq!(line.params["side"], 1);
    run(&mut s, line.id, Value::Object(line.params));
    assert_eq!(seat(&s)[1], high);

    for wing in [false, true] {
        let (mut s, _) = Fake::session();
        let layers = json!({"height":2500,"layers":"platte 340 XZiegel"});
        walls_along(&mut s, &corners, 340., &layers);
        if wing {
            run(&mut s, "roof.create", json!({"shape":"gable"}));
            // The wing overlaps the front of the house, whose walls already pass its plate.
            let side = [[8340., 0.], [13020., 0.], [13020., 4680.], [8340., 4680.]];
            walls_along(
                &mut s,
                &side,
                340.,
                &json!({"height":2000,"layers":"platte 340 XZiegel"}),
            );
            run(
                &mut s,
                "roof.create",
                json!({"outline":[[8000,0,2120],[13020,0,2120],[13020,4680,2120],[8000,4680,2120]],
                "shape":"gable","gables":"2;4","plate_height":120,"plate_width":140,"gable_walls":"level"}),
            );
        } else {
            // 2500 + 240 + 22 + 1300 = 4062 at the top of the plate.
            run(
                &mut s,
                "floor.create",
                json!({"joist_height":240,"above":"platte 22 OSB/3"}),
            );
            run(&mut s, "wall.above", json!({"height":1300}));
            run(
                &mut s,
                "roof.create",
                json!({"outline":corners.map(|[x,y]|[x,y,4062.]),"shape":"gable","gables":"2;4","plate_height":120,"plate_width":140}),
            );
        }
        let args = if wing {
            json!({"wall":[1,3],"height":2600})
        } else {
            json!({"wall":[1,2,3,4],"height":2700})
        };
        let done = run(&mut s, "wall.edit", args);
        let stayed = done.notes.iter().find(|n| n.en.contains("stayed put"));
        if wing {
            assert!(stayed.is_none(), "{:?}", done.notes);
        } else {
            let note = stayed.unwrap();
            assert!(note.en.contains("320 mm"));
            assert_eq!(note.next.as_ref().unwrap().params["height"], json!(4382.0));
        }
    }
}

fn real() -> Session {
    Session::new(Arc::new(KernelGeometry))
}

/// The list of the elements as data, and as the file that was written.
fn listed(session: &mut Session) -> (Vec<Value>, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("elements.csv");
    let list = json!({"path": path, "layout": "elements", "language": "de"});
    let done = run(session, "list.export", list);
    let text = std::fs::read_to_string(path).unwrap();
    (done.value["elements"].as_array().unwrap().clone(), text)
}

/// Where the slings are, on X, and what each carries.
fn points(hung: &Value) -> Vec<[f64; 2]> {
    let points = hung["points"].as_array().unwrap().iter();
    let point = |own: &Value| [own["at"][0].as_f64(), own["weight"].as_f64()].map(Option::unwrap);
    points.map(point).collect()
}

/// The elements in the order of the list, and where the slings of each are, on X.
fn places(session: &mut Session) -> Vec<(String, Vec<f64>)> {
    let own = |hung: &Value| {
        let places = hung["points"].as_array().unwrap().iter();
        let places = places.map(|own| own["at"][0].as_f64().unwrap());
        (
            hung["element"].as_str().unwrap().to_owned(),
            places.collect(),
        )
    };
    listed(session).0.iter().map(own).collect()
}

/// Whether the window says how it hangs when all is selected that there is.
fn shows_all(session: &mut Session) -> bool {
    run(session, "edit.select", json!({"mode": "all"}));
    session.wait_idle();
    session.balance().is_some()
}

/// The last sheet of those that are drawn one for each of `by`.
fn sheet(session: &mut Session, by: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let sheets = json!({"by": by, "path": dir.path().join("sheets.svg"), "language": "de"});
    let drawn = run(session, "sheet.plans", sheets);
    let last = drawn.value["files"].as_array().unwrap().last().unwrap();
    std::fs::read_to_string(last.as_str().unwrap()).unwrap()
}

/// The timber whose box has this place at its lower corner along two axes, `[axis, value]`.
fn part_at(session: &Session, place: [(usize, f64); 2]) -> u64 {
    let ids = session.elements().into_iter().map(|own| own.id);
    let mut own = ids.filter(|id| {
        let low = session.place(*id).unwrap().low;
        place.iter().all(|(axis, at)| (low[*axis] - at).abs() < 0.5)
    });
    let found = own.next().unwrap();
    assert_eq!(own.next(), None);
    found
}

/// What each sling pulls at most.
fn pulls(hung: &Value) -> Vec<f64> {
    let points = hung["points"].as_array().unwrap().iter();
    points.map(|own| own["pull"].as_f64().unwrap()).collect()
}

fn said_in(done: &Outcome, text: &str) -> bool {
    said(done).iter().any(|own| own.contains(text))
}

fn said(done: &Outcome) -> Vec<&str> {
    done.notes.iter().map(|note| note.de.as_str()).collect()
}

// Two 2.4 m plates and five 2.38 m studs, each .06 × .16 m at 420 kg/m³:
// 67.3344 kg in all, 57.73824 kg with one stud left out. No. 6 stands at x = 600.
#[test]
fn auxiliary_timbers_take_neither_weight_nor_a_sling() {
    for (ids, restore, kg) in [
        (vec![4], "", 57.8_f64),
        (vec![6], "", 57.8),
        (vec![1, 2, 4, 5, 6, 7, 8], "", 0.0),
        (vec![6], "remove", 67.4),
        (vec![6], "undo", 67.4),
    ] {
        let mut session = real();
        let wall = json!({"start":[0,0,0],"end":[2400,0,0],"height":2500,"layers":"studs 160 C24"});
        run(&mut session, "wall.create", wall);
        let frame =
            json!({"wall":1,"spacing":600,"stud_width":60,"plate_height":60,"top_plates":1});
        run(&mut session, "wall.frame", frame);
        let mark = json!({"elements":ids,"auxiliary":true});
        run(&mut session, "edit.attributes", mark);
        if !restore.is_empty() {
            assert_eq!(listed(&mut session).0[0]["weight"], 57.8);
            if restore == "undo" {
                run(&mut session, "edit.undo", json!({}));
            } else {
                run(
                    &mut session,
                    "edit.attributes",
                    json!({"elements":ids,"auxiliary":false}),
                );
            }
        }
        if kg == 0.0 {
            for (id, args) in [
                ("load.plan", json!({})),
                ("element.lift", json!({"at":[600,-80,2500]})),
            ] {
                let CommandError::Refused(why) = run_err(&mut session, id, args) else {
                    panic!("expected a reason from {id}")
                };
                assert!(
                    why.de.contains("Wand 1") && why.de.contains("Hilfshölzer"),
                    "{why:?}"
                );
                assert!(why.en.contains("auxiliary"), "{why:?}");
            }
            // Export refuses an empty list. A second wall makes both the list
            // and the load usable and keeps its original number.
            let second = json!({"start":[0,3000,0],"end":[2400,3000,0],"layers":"studs 160 C24"});
            run(&mut session, "wall.create", second);
            let (rows, _) = listed(&mut session);
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0]["number"], 2);
            let plan = run(&mut session, "load.plan", json!({}));
            assert!(said_in(&plan, "Hilfshölzer") && said_in(&plan, "Wand 1"));
            assert_eq!(
                plan.value["loads"][0]["elements"].as_array().unwrap().len(),
                1
            );
            continue;
        }
        let (rows, _) = listed(&mut session);
        assert_eq!(rows[0]["weight"], kg);
        let places = points(&rows[0]);
        assert_eq!(places.len(), 2);
        if ids == [6] {
            assert_eq!(places.iter().any(|at| at[0] == 600.0), !restore.is_empty());
        }
        let plan = run(&mut session, "load.plan", json!({}));
        assert_eq!(plan.value["loads"][0]["weight"], kg.ceil());
    }
}

// Two plates and five studs: (2 × 2.5 + 5 × 2.38) × .06 × .16 × 420 = 68.1408 kg.
// The bar against the inside face adds 2.5 × .1 × .1 × 420 = 10.5 kg and 100 mm.
#[test]
fn each_part_hangs_once_even_in_an_assembly_of_several_walls() {
    for (group, walls, bar, kg, thick) in [
        ("none", 1, false, 69.0, 160.0),
        ("split", 1, false, 64.0, 160.0),
        ("partial", 1, true, 79.0, 260.0),
        ("four", 1, true, 79.0, 260.0),
        ("minority", 1, true, 69.0, 160.0),
        ("flat", 1, true, 79.0, 260.0),
        // Existing bar spans y = 2000..2100; the outside face is at -160.
        ("list first", 1, true, 79.0, 2260.0),
        ("load first", 1, true, 79.0, 2260.0),
        ("demolished", 1, true, 69.0, 160.0),
        ("nested", 1, true, 79.0, 260.0),
        ("pair", 2, false, 69.0, 160.0),
        ("shared", 2, true, 69.0, 160.0),
        ("unknown", 2, true, 69.0, 160.0),
        ("delivery", 1, true, 69.0, 160.0),
        ("girder", 1, false, 69.0, 160.0),
    ] {
        let s = &mut real();
        let girder = group == "girder";
        for y in (0..walls).map(|i| if girder { 6000 } else { i * 1000 }) {
            run(
                s,
                "wall.create",
                json!({"start":[0,y,0], "end":[2500,y,0], "build_up":"frame"}),
            );
        }
        let numbers: Vec<_> = (1..=walls).collect();
        run(s, "wall.frame", json!({"wall":numbers, "top_plates":1}));
        if girder {
            let outline = json!([[0, 0, 0], [4000, 0, 0], [4000, 3000, 0], [0, 3000, 0]]);
            run(
                s,
                "floor.create",
                json!({"outline":outline,"height":2500,"along":[0,1,0]}),
            );
            run(
                s,
                "floor.girder",
                json!({"floor":1,"from":[0,1500],"to":[4000,1500]}),
            );
        }
        if group == "delivery" {
            let frame: Vec<_> = s.elements().iter().map(|own| own.id).collect();
            run(
                s,
                "assembly.create",
                json!({"elements":frame,"name":"Frame"}),
            );
        }
        let marked = matches!(group, "list first" | "load first" | "demolished");
        if bar {
            let (x, y) = if marked { (1000, 2000) } else { (0, 0) };
            run(
                s,
                "beam.create",
                json!({"start":[x,y,1200],"end":[x+2500,y,1200],
                "width":100,"height":100,"material":"C24","name":"Crossbar"}),
            );
        }
        let all: Vec<_> = s.elements().iter().map(|own| own.id).collect();
        if group == "nested" {
            run(
                s,
                "assembly.create",
                json!({"elements":[1,2],"name":"Plates"}),
            );
        }
        if group == "split" {
            // Both halves of the stud weigh 1.19 x .06 x .16 x 420 = 4.79808 kg.
            run(
                s,
                "modify.split",
                json!({"elements":[all[3]],"point":[0,0,1250],"normal":[0,0,1]}),
            );
        } else if matches!(group, "partial" | "four" | "minority") {
            let count = match group {
                "partial" => 6,
                "four" => 4,
                _ => 1,
            };
            let mut kit = all[..count].to_vec();
            kit.push(all[7]);
            run(s, "assembly.create", json!({"elements":kit,"name":"Kit"}));
        } else if group != "none" {
            run(s, "assembly.create", json!({"elements":all,"name":"Kit"}));
        }

        if marked {
            let mark = if group == "demolished" {
                "demolished"
            } else {
                "existing"
            };
            run(
                s,
                "building.mark",
                json!({"elements":[all[7]], "mark":mark}),
            );
        }
        let first = (group == "load first").then(|| run(s, "load.plan", json!({})));
        let unknown = group == "unknown";
        if unknown {
            run(
                s,
                "edit.attributes",
                json!({"elements":[1],"material":"Mondholz"}),
            );
        }
        let (rows, file) = listed(s);
        assert_eq!(rows.len(), walls + usize::from(girder));
        for (i, row) in rows.iter().take(walls).enumerate() {
            if unknown && i == 0 {
                assert!(row["weight"].is_null());
            } else {
                assert_eq!(row["weight"].as_f64().unwrap().ceil(), kg, "{group}");
            }
            assert_eq!(row["size"][2], thick, "{group}");
        }
        let plan = first.unwrap_or_else(|| run(s, "load.plan", json!({})));
        let loads = plan.value["loads"].as_array().unwrap();
        let total: f64 = loads
            .iter()
            .map(|load| load["weight"].as_f64().unwrap())
            .sum();
        let notes = said(&plan).join(" ");
        if girder {
            // Eight joists and the sheet: 8 × .08 × .24 × 3 × 420 + 12 × .022 × 600 = 351.936.
            // Girder 4 × .16 × .28 × 420 = 75.264, posts 2.22 × .16² × 420 = 23.86944 each.
            // Together with the wall: 566.94912 kg, before rounding up per element.
            assert_eq!(rows[1]["weight"], 352.0);
            assert_eq!(total, 421.0);
            for text in [file, notes] {
                assert_eq!(text.matches("75,3 kg").count(), 1, "{text}");
                assert_eq!(text.matches("23,9 kg").count(), 3, "{text}");
            }
            continue;
        }
        assert_eq!(loads.len(), 1, "{group}");
        if marked {
            // Only the symmetric wall travels, centred on the 13600 platform.
            assert_eq!(total, 69.0, "{group}");
            assert_eq!(loads[0]["centre"], 6800.0);
            assert_eq!(
                loads[0]["elements"][0]["size"],
                json!([2500.0, 160.0, 2500.0])
            );
            assert_eq!(loads[0]["special"], false);
            assert!(notes.contains("#9 Crossbar"), "{notes}");
            // An existing bar shifts the listed centre by 1000 x 10.5 / 78.6408.
            let x = if group == "demolished" {
                1250.0
            } else {
                1383.5
            };
            assert_eq!(rows[0]["centre"][0], x);
            continue;
        }
        if group == "split" {
            assert_eq!(total, 64.0);
            for text in [file, notes] {
                assert_eq!(text.matches("#9 ").count(), 1, "{text}");
                assert!(text.contains("4,8 kg"), "{text}");
            }
            for mark in ["existing", "demolished"] {
                run(s, "building.mark", json!({"elements":[9],"mark":mark}));
                let plan = run(s, "load.plan", json!({}));
                assert!(!said(&plan).join(" ").contains("keinem Element zugeordnet"));
            }
            continue;
        }
        let loose = matches!(group, "shared" | "delivery" | "unknown" | "minority");
        let known = walls - usize::from(unknown);
        let parts = 68.1408 * known as f64 + if bar { 10.5 } else { 0.0 };
        let carried = parts - if loose { 10.5 } else { 0.0 };
        assert!(
            (0.0..known as f64).contains(&(total - carried)),
            "{group}: {total}"
        );
        for text in [file, notes] {
            assert_eq!(
                text.matches("Crossbar").count(),
                usize::from(loose),
                "{text}"
            );
            if loose {
                assert!(
                    text.contains("Crossbar (10,5 kg, keinem Element zugeordnet)"),
                    "{text}"
                );
            }
        }
        if matches!(group, "four" | "flat" | "minority") {
            run(s, "building.mark", json!({"wall":1,"mark":"existing"}));
            let CommandError::Refused(why) = run_err(s, "load.plan", json!({})) else {
                panic!()
            };
            assert!(why.de.contains("#9 Crossbar (10,5 kg"), "{}", why.de);
            // The new bar must not send an existing wall to site. Only wall 2 travels.
            run(
                s,
                "wall.create",
                json!({"start":[0,1000,0],"end":[2500,1000,0],"build_up":"frame"}),
            );
            run(s, "wall.frame", json!({"wall":2,"top_plates":1}));
            let plan = run(s, "load.plan", json!({}));
            assert_eq!(plan.value["loads"][0]["weight"], 69.0, "{group}");
            let dir = tempfile::tempdir().unwrap();
            let list = run(
                s,
                "list.export",
                json!({"layout":"loads","path":dir.path().join("loads.csv")}),
            );
            for outcome in [plan, list] {
                assert_eq!(
                    said(&outcome)
                        .join(" ")
                        .matches("#9 Crossbar (10,5 kg")
                        .count(),
                    1,
                    "{group}"
                );
            }
            if group == "flat" {
                run(s, "building.mark", json!({"wall":1,"mark":"new"}));
                run(
                    s,
                    "edit.attributes",
                    json!({"elements":all[..7],"auxiliary":true}),
                );
                run(
                    s,
                    "beam.create",
                    json!({"start":[0,2000,0],"end":[500,2000,0],"width":100,"height":100}),
                );
                let id = s.elements().last().unwrap().id;
                run(
                    s,
                    "building.mark",
                    json!({"elements":[id],"mark":"existing"}),
                );
                // Auxiliary frame: only the bar travels with wall 2, 11 + 69.
                let plan = run(s, "load.plan", json!({}));
                assert_eq!(plan.value["loads"][0]["weight"], 80.0);
            }
        }
        if group == "shared" {
            let second = run(s, "load.plan", json!({"numbers":"2"}));
            assert_eq!(said(&second).join(" ").matches("Crossbar").count(), 1);
        }
    }
}

#[test]
fn the_weight_limit_precedes_the_summary_of_loose_parts_on_paper() {
    let s = &mut real();
    run(
        s,
        "wall.create",
        json!({"start":[0,0,0],"end":[5000,0,0],"build_up":"frame"}),
    );
    run(s, "wall.frame", json!({"wall":1,"top_plates":1}));
    run(s, "wall.divide", json!({"wall":1,"heaviest":50}));
    run(s, "material.set", json!({"name":"C24","density":840}));
    // Each frame now weighs 2 × 38.86848 kg. Of 20 bars, the last 15
    // weigh 15 × 2.5 × .1 × .1 × 840 = 315 kg.
    for i in 0..20 {
        let z = 100 + 110 * i;
        run(
            s,
            "beam.create",
            json!({"start":[0,300,z],"end":[2500,300,z],"width":100,
            "height":100,"material":"C24","name":format!("Bar {i}")}),
        );
    }
    let ids: Vec<_> = s.elements().iter().map(|own| own.id).collect();
    run(
        s,
        "assembly.create",
        json!({"elements":ids,"name":"Delivery"}),
    );
    let dir = tempfile::tempdir().unwrap();
    let sheets = json!({"by":"assembly","path":dir.path().join("walls.svg"),"language":"de"});
    let drawn = run(s, "sheet.plans", sheets);
    let path = drawn.value["files"][0].as_str().unwrap();
    let svg = std::fs::read_to_string(path).unwrap();
    let text = svg
        .split("<text")
        .skip(1)
        .filter_map(|line| line.split_once('>')?.1.split_once('<').map(|s| s.0))
        .collect::<Vec<_>>()
        .join(" ");
    let (_, after) = text
        .split_once("mehr als die erlaubten 50 kg")
        .unwrap_or_else(|| panic!("{text}"));
    assert_eq!(
        after.matches("keinem Element zugeordnet").count(),
        5,
        "{text}"
    );
    assert!(after.contains("15 weitere, zusammen 315 kg"), "{text}");
}

#[test]
fn the_crane_names_the_printed_element_even_after_weighing() {
    let s = &mut real();
    run(
        s,
        "wall.create",
        json!({"start":[0,0,0],"end":[3750,0,0],
        "name":"South","layers":"panel 45 OSB/3; studs 160 C24"}),
    );
    run(
        s,
        "wall.frame",
        json!({"wall":1,"top_plates":1,"sheet_width":1300}),
    );
    run(s, "wall.divide", json!({"wall":1,"sheet_lap_inside":27}));
    let divided = run(s, "wall.joint", json!({"wall":1,"position":1250}));
    // The short piece below weighs a little over 125 kg before any cuts.
    assert_eq!(divided.value["elements"][0]["weight"], 126.0);
    let at = json!({"at":[30,-125,2500],"point":1});
    run(s, "element.lift", at.clone());
    // Swap names without touching the timbers. The short piece is still on the left:
    // (2 × 1.25 + 3 × 2.38) × .06 × .16 × 420 + 1.277 × 2.5 × .045 × 600 = 125.06598 kg.
    for (id, name) in [(1, "End"), (2, "South / 1"), (1, "South / 2")] {
        run(s, "assembly.edit", json!({"assembly":id,"name":name}));
    }
    run(s, "assembly.edit", json!({"assembly":1,"number":17}));
    let lift = run(s, "element.lift", at);
    assert_eq!(lift.value["weight"], 125.1);
    assert!(said_in(&lift, "South / 2 (Nr. 17)"));
    let (listed, _) = listed(s);
    let load = run(s, "load.plan", json!({}));
    let cargo = load.value["loads"][0]["elements"].as_array().unwrap();
    let short = cargo.iter().find(|row| row["weight"] == 126.0).unwrap();
    for row in [&lift.value, &listed[0], short] {
        assert_eq!(row["element"], "South / 2");
        assert_eq!(row["number"], 17);
    }
    let changed = run(s, "material.set", json!({"name":"C24","density":840}));
    assert!(
        said_in(&changed, "South / 2 (Nr. 17) von "),
        "{:?}",
        said(&changed)
    );
}

// Studs of 60 x 160 at 420 kg/m³ with their middles at 30, 625, 1250 ... 3750 and 3970, mean 2140.625, and 2320
// high: 9.354 kg each. One plate below and two above: 16.128 kg each. Mineral wool 100 x 4000 x 2500 is 1 m³ at
// 30 kg, OSB 15 is 0.15 m³ at 600, 90 kg. Together 243.2 kg.
// Along: 2000 + 8 x 9.354 x 140.625 / 243.2 = 2043.3. Up: 1317.7. Across: (123.2 x 80 + 30 x 210 + 90 x 267.5) /
// 243.2 = 165.4 to the outside, which is -Y. That is 85.4 from the middle of the plate and 1182.3 below it: it leans
// by atan 0.0722 = 4.1 degrees.
// Of the studs that are 1400 to 2800 apart 1250 and 3125 have the middle that is nearest, 2187.5. The first one
// carries (3125 - 2043.3) / 1875 = 57.7 %. The hook is 937.5 x tan 60 = 1623.8 over them: atan(144.2 / 2806.1) = 2.9.
// Pull: level the slings have 140.3 and 102.9 / sin 60 = 162.0 and 118.8. As it hangs, the centre is 1185.4 below the
// line of the points and the way to the hook leans by 144.2 in 2809.2, that is 0.0513 along and 0.9987 up: 243.2 / 2 x
// (0.9987 / sin 60 -+ 0.0513 / cos 60) = 127.8 and 152.7, where the second one is lifted. The larger ones count. That
// sling is 30 + 2.9 degrees out of plumb then, so 127.8 x cos 32.9 = 107.2 comes straight down, and 107.3 on slings that
// are a little longer.
// A sling that is 10 longer turns it by 10 / 1875 = 0.3 degrees more, 3.2 in all on the shortest slings, 1875 and 1865. The centre goes 6.3 aside then, and 243.2 x
// 6.3 / 1875 = 0.8 kg come to the other point: 141.1 and, from 107.3, a little less, 107.7. The second pull is 128.17.
// Everything is rounded up: 243.218, 141.14, 162.026 and 128.17 are 243.3, 141.2, 162.1 and 128.2.
#[test]
fn a_wall_hangs_from_the_plate_over_two_studs() {
    let mut session = real();
    let wool = json!({"name": "Mineralwolle", "density": 30});
    run(&mut session, "material.set", wool);
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2500,
        "layers": "ständer 160 C24; dämmung 100 Mineralwolle; platte 15 OSB/3; dämmung 60 Mineralwolle"});
    run(&mut session, "wall.create", wall);
    let (hung, file) = listed(&mut session);
    let own = &hung[0];
    assert_eq!(own["weight"], 243.3);
    let without = own["without"].as_str().unwrap();
    let known = "including 30 kg of insulation, without insulation between";
    assert!(without.starts_with(known), "{own}");
    assert_eq!(own["centre"], json!([2043.3, -165.4, 1317.7]));
    assert_eq!(own["points"][0]["at"], json!([1250.0, -80.0, 2500.0]));
    assert_eq!(points(own), [[1250.0, 141.2], [3125.0, 107.7]]);
    assert_eq!(pulls(own), [162.1, 128.2]);
    assert_eq!(own["tilt"], json!([3.2, 4.1]));
    assert_eq!(own["size"], json!([4000.0, 2500.0, 275.0]));
    // The last layer comes when the wall stands, and nobody knows the insulation between the studs.
    let line = file.lines().nth(1).unwrap();
    assert!(
        line.contains(
            ";244;\"davon Dämmung 30 kg, ohne Dämmung zwischen den Hölzern, Schrauben, Beschläge und Dämmung Mineralwolle\";"
        ),
        "{line}"
    );
    assert!(
        line.contains("142; 108") && line.contains("163; 129"),
        "{line}"
    );
    // Who has only the list knows what the pulls hold for.
    let last = file.lines().last().unwrap();
    let holds = [
        "einen Haken",
        "je Punkt eine eigene Schlinge",
        "bis auf 10 mm gleich lang",
        "60° zur Waagerechten",
    ];
    assert!(holds.iter().all(|text| last.contains(text)), "{last}");
    // Nobody said that it is carried. Its sheet has the weight of all, and not only of the 213.2 kg that are drawn, with
    // what that leaves out.
    assert!(!shows_all(&mut session));
    let drawn = sheet(&mut session, "construction");
    let note = "Gewicht 244 kg, davon Dämmung 30 kg, ohne Dämmung zwischen den Hölzern, Schrauben, Beschläge und Dämmung Mineralwolle";
    assert!(drawn.contains(note) && drawn.contains(">244 kg<"));
    assert!(!drawn.contains(">S 244 kg<") && !drawn.contains("Vorschlag"));

    // The same wall down along Y: its outside is at -X, and what was along X counts from 4000 downwards.
    let mut turned = real();
    let wool = json!({"name": "Mineralwolle", "density": 30});
    run(&mut turned, "material.set", wool);
    let wall = json!({"start": [0, 4000, 0], "end": [0, 0, 0], "height": 2500,
        "layers": "ständer 160 C24; dämmung 100 Mineralwolle; platte 15 OSB/3; dämmung 60 Mineralwolle"});
    run(&mut turned, "wall.create", wall);
    let other = &listed(&mut turned).0[0];
    assert_eq!(other["centre"], json!([-165.4, 1956.7, 1317.7]));
    assert_eq!(other["points"][0]["at"], json!([-80.0, 2750.0, 2500.0]));
    assert_eq!(other["points"][1]["at"], json!([-80.0, 875.0, 2500.0]));
    assert_eq!((pulls(other), &other["tilt"]), (pulls(own), &own["tilt"]));

    // By hand: the nearer one goes to 3750, and 68.3 % of the weight to the first. The centre is 456.7 beside their
    // middle and 3350.5 below the hook: 121.6 x (0.9908 / sin 60 -+ 0.1351 / cos 60) = 106.3 and 172.0, level 191.7 and 89.1.
    // Straight down it is 106.3 x cos 37.8 = 84.0, and 84.7 on longer slings. Slings that differ by 10 mm add 0.2 to that, and
    // on long ones 243.2 x 10 x 1182 / 2500² = 0.5 to the first point.
    let done = run(&mut session, "element.lift", json!({"at": [3760, 0, 1000]}));
    assert_eq!(points(&done.value), [[1250.0, 166.5], [3750.0, 84.9]]);
    assert_eq!(
        said(&done),
        [
            format!("Wand 1 (Nr. 1) (experimentell): {note}").as_str(),
            "Senkrechte Last je Punkt, von Hand gesetzt, höchstens: 1: 167 kg, 2: 85 kg",
            "Zug in der Schlinge, höchstens: 1: 192 kg, 2: 107 kg",
            "Schieflage bis 8,0° längs, 4,1° quer",
            "Gemessen ab 0, dem Ende des Rähms: Schwerpunkt 2043, 1: 1250, 2: 3750",
            "Experimentell. Planungshilfe, kein Nachweis der Tragfähigkeit. Vor der Ausführung von einer Fachperson prüfen lassen. Der Vorschlag gilt für einen Haken und je Punkt eine eigene Schlinge, alle bis auf 10 mm gleich lang und an jedem Punkt 60° zur Waagerechten oder steiler, solange das Element waagerecht liegt."
        ]
    );
    let notes = done.value["notes"].as_array().unwrap();
    assert!(
        notes.len() == 6
            && notes[0]
                .as_str()
                .unwrap()
                .starts_with("Weight 244 kg, including 30 kg of insulation, without")
    );
    // Now somebody did.
    assert!(shows_all(&mut session));
    let drawn = sheet(&mut session, "construction");
    assert!(drawn.contains(">S 244 kg<") && drawn.contains(">244 kg<"));
    let both_before = json!({"at": [625, 0, 1000], "point": 2});
    let refused = run_err(&mut session, "element.lift", both_before);
    assert!(
        matches!(&refused, CommandError::Refused(why) if why.de.contains("an ihrem Rand, über einem von ihnen oder daneben")),
        "{refused:?}"
    );

    // They go along with the wall and stay as long as there are studs.
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.move", json!({"by": [1000, 0, 0]}));
    let first = |places: [f64; 2]| vec![("Wand 1".to_owned(), places.to_vec())];
    assert_eq!(places(&mut session), first([2250.0, 4750.0]));
    let done = run(
        &mut session,
        "wall.frame",
        json!({"wall": 1, "spacing": 800}),
    );
    let is_lost = |note: &&str| note.contains("Anschlagpunkte von Hand") && note.contains("Wand 1");
    assert_eq!(
        said(&done).iter().filter(|note| is_lost(note)).count(),
        1,
        "{done:?}"
    );
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(places(&mut session), first([2250.0, 4750.0]));

    // A copy has points of its own. It is put up first, as it stands lower.
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.copy", json!({"by": [0, 5000, -3000]}));
    let both = |of_copy: [f64; 2], own: [f64; 2]| {
        let copy = vec![("Wand 2".to_owned(), of_copy.to_vec())];
        [copy, first(own)].concat()
    };
    let by_hand = [2250.0, 4750.0];
    assert_eq!(places(&mut session), both(by_hand, by_hand));
    let of_copy = json!({"at": [4750, 5000, -2000], "remove": true});
    run(&mut session, "element.lift", of_copy);
    let proposal = [2250.0, 4125.0];
    assert_eq!(places(&mut session), both(proposal, by_hand));
    run(&mut session, "element.lift", json!({"remove": true}));
    assert_eq!(places(&mut session), both(proposal, proposal));
}

// The same wall with wool between the studs: 4 x 2.5 x 0.16 = 1.6 m³ less 8 x 0.06 x 0.16 x 2.32 of studs and 3 x 0.06 x
// 0.16 x 4 of plates, 0.293376 m³, leaves 1.306624 m³ x 30 = 39.2 kg, so 282.417 kg. Its middle: along (3200 - 0.178176 x
// 2140.625 - 0.1152 x 2000) / 1.306624 = 1980.8, up (2000 - 0.178176 x 1220 - 0.0384 x (30 + 2410 + 2470)) / 1.306624 =
// 1220.0. All of it: along 2000 + (74.834 x 140.625 - 39.199 x 19.2) / 282.417 = 2034.6, up (243.218 x 1317.7 + 39.199 x
// 1220) / 282.417 = 1304.1, outwards (243.218 x 165.4 + 39.199 x 80) / 282.417 = 153.6.
// With the 30 of the layer 69.2 kg of insulation.
// The element of the floor below with 200 of wool between its joists: 1.75 x 5 x 0.2 less 4 x 0.08 x 5 x 0.2 leaves 1.43 m³
// or 42.9 kg.
#[test]
fn insulation_fills_what_the_timbers_leave() {
    let mut session = real();
    let wool = json!({"name": "Mineralwolle", "density": 30});
    run(&mut session, "material.set", wool);
    let wall = |fill: &str| {
        let layers = format!("ständer 160 C24{fill}; dämmung 100 Mineralwolle; platte 15 OSB/3");
        json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2500, "layers": layers})
    };
    run(&mut session, "wall.create", wall(" + Mineralwolle"));
    let own = &listed(&mut session).0[0];
    assert_eq!(own["weight"], 282.5);
    assert_eq!(own["centre"], json!([2034.6, -153.6, 1304.1]));
    let without = "including 70 kg of insulation, without screws and fittings";
    assert_eq!(own["without"], without);

    // What nobody knows the weight of is named, and air is nothing.
    for (fill, without) in [
        (
            "Probefaser",
            "including 30 kg of insulation, without screws, fittings and Probefaser",
        ),
        (
            "Luft",
            "including 30 kg of insulation, without screws and fittings",
        ),
    ] {
        let layers = wall(&format!(" + {fill}"))["layers"].clone();
        run(
            &mut session,
            "wall.edit",
            json!({"wall": 1, "layers": layers}),
        );
        let own = &listed(&mut session).0[0];
        assert_eq!(
            (&own["weight"], &own["without"]),
            (&json!(243.3), &json!(without))
        );
    }

    let mut session = real();
    let wool = json!({"name": "Mineralwolle", "density": 30});
    run(&mut session, "material.set", wool);
    let outline = json!([[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]]);
    let floor = json!({"outline": outline, "height": 2500, "above": "platte 22 OSB/3"});
    run(&mut session, "floor.create", floor);
    run(&mut session, "floor.divide", json!({}));
    let bare = listed(&mut session).0[3]["weight"].as_f64().unwrap();
    let wool = json!({"between": "dämmung 200 Mineralwolle"});
    run(&mut session, "floor.frame", wool);
    let filled = listed(&mut session).0[3]["weight"].as_f64().unwrap();
    assert!((filled - bare - 42.9).abs() < 0.11, "{bare} {filled}");
}

// `docs/specs/elements.md`, section 6: the last of four elements of a floor of 8000 x 5000 has joists at 6290, 6875,
// 7500 and 7960. Its slings are on the two in the middle, 1250 before and behind the middle of the span.
#[test]
fn an_element_of_a_floor_hangs_from_four_points() {
    let mut session = real();
    let outline = json!([[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]]);
    let floor = json!({"outline": outline, "height": 2500, "above": "platte 22 OSB/3; folie 1"});
    run(&mut session, "floor.create", floor);
    let whole = &listed(&mut session).0[0];
    assert_eq!(
        (&whole["element"], &whole["fits_lorry"]),
        (&json!("Decke 1"), &json!(false))
    );
    assert!(!shows_all(&mut session));

    // Shorten the joists to 2 m: 4 m across the joists now fits along the bed.
    let short = json!([[0, 0, 0], [4000, 0, 0], [4000, 2000, 0], [0, 2000, 0]]);
    run(
        &mut session,
        "floor.edit",
        json!({"outline":short, "along":[0,1,0]}),
    );
    let row = &listed(&mut session).0[0];
    assert_eq!(
        (&row["size"][0], &row["size"][1], &row["fits_lorry"]),
        (&json!(2000.0), &json!(4000.0), &json!(true))
    );
    run(&mut session, "edit.undo", json!({}));

    // Between recesses at all four corners only the joists from 1000 to 2600 run from end to end. Those at 625 and 3125
    // lie better beside the middle, but are 3000 long and carry only a part of it.
    let cross = [
        [1000, 0],
        [2600, 0],
        [2600, 1000],
        [4000, 1000],
        [4000, 4000],
        [2600, 4000],
        [2600, 5000],
        [1000, 5000],
        [1000, 4000],
        [0, 4000],
        [0, 1000],
        [1000, 1000],
    ];
    let cross = cross.map(|[x, y]| [x, y, 0]);
    run(&mut session, "floor.edit", json!({"outline": cross}));
    let own = points(&listed(&mut session).0[0]);
    let is_through = |own: &[f64; 2]| (1000.0..2600.0).contains(&own[0]);
    assert!(own.len() == 4 && own.iter().all(is_through), "{own:?}");
    run(&mut session, "edit.undo", json!({}));

    run(&mut session, "floor.divide", json!({}));
    let (hung, file) = listed(&mut session);
    assert_eq!(hung.len(), 4);
    let own = &hung[3];
    assert_eq!(
        (&own["weight"], &own["fits_lorry"]),
        (&json!(276.8), &json!(true))
    );
    assert_eq!(own["centre"], json!([7143.2, 2500.0, 2674.7]));
    assert_eq!(own["points"][0]["at"], json!([6875.0, 1250.0, 2740.0]));
    let loads = [
        [6875.0, 139.1],
        [6875.0, 139.1],
        [7500.0, 119.5],
        [7500.0, 119.5],
    ];
    assert_eq!(points(own), loads);
    // Three of them may carry it. With the last one slack the first has 7.1 %, the second a half, 138.4 / sin 60 = 159.8, and
    // the third all of its side, 42.9 %, 118.8 / sin 60 = 137.1. As it hangs it is a little more, also straight
    // down, and with slings that differ by 10 mm 0.1 to 0.6 more again. That leans it by 10 / 625 = 0.9 degrees more, and by
    // 10 / 2500 = 0.2 along the joists.
    assert_eq!(pulls(own), [160.2, 160.2, 138.6, 138.6]);
    assert_eq!(own["tilt"], json!([2.1, 0.3]));
    assert!(file.contains("Schrauben, Beschläge und Folie"), "{file}");

    // The window shows it when the element is selected, and nothing else is.
    let assembly = session
        .assemblies()
        .into_iter()
        .find(|own| own.name == "Decke 1 / 4")
        .unwrap();
    run(
        &mut session,
        "edit.select",
        json!({"elements": assembly.elements}),
    );
    session.wait_idle();
    let shown = session.balance().unwrap();
    assert_eq!(
        (shown.name.as_str(), shown.points.len()),
        ("Decke 1 / 4", 4)
    );
    assert!(
        shown.lines[0]
            .de
            .starts_with("Gewicht 277 kg, ohne Dämmung"),
        "{:?}",
        shown.lines
    );
    let is_top_heavy = |line: &Message| line.de.contains("Schwerpunkt liegt über");
    assert!(!shown.lines.iter().any(is_top_heavy));
    let first = &assembly.elements[..1];
    run(
        &mut session,
        "edit.select",
        json!({"elements": first, "mode": "remove"}),
    );
    assert_eq!(session.balance(), None);

    // So does its sheet, with what the numbers stand for.
    let sheet = sheet(&mut session, "assembly");
    for text in [
        ">S 277 kg<",
        ">1: 140 kg, Zug 161 kg<",
        ">4: 120 kg, Zug 139 kg<",
        "Experimentell. Planungshilfe, kein Nachweis der Tragfähigkeit.",
    ] {
        assert!(sheet.contains(text), "{text}");
    }

    // Two of them at one place would show half of what it carries.
    let on_another = json!({"at": [7500, 3750, 2600], "point": 3});
    let refused = run_err(&mut session, "element.lift", on_another);
    assert!(
        matches!(&refused, CommandError::Refused(why) if why.de.contains("200 mm")),
        "{refused:?}"
    );

    // On three joists slings of one length are never all taut. Without the third point the last one has 268.2 / 1085 =
    // 24.7 %, without the last one the third 42.9 %, and the first two have a half at most. As it hangs it is a little more, and with 10 mm between them 0.1 to 0.5 more again.
    let outer = json!({"at": [7960, 3750, 2600]});
    let done = run(&mut session, "element.lift", outer);
    let loads_outer = [
        [6875.0, 140.5],
        [6875.0, 138.5],
        [7500.0, 119.4],
        [7960.0, 68.9],
    ];
    assert_eq!(points(&done.value), loads_outer);
    assert_eq!(pulls(&done.value), [159.8, 159.8, 137.2, 80.9]);

    // A file may have the last two at one place, where each would show a part of what that joist carries.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("floor.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let format = newest();
    let mut document = format.load::<Value>(&path).unwrap().package.document;
    let lift = &mut document["constructions"][0]["recipe"]["lifts"][0];
    lift["points"][3] = lift["points"][2].clone();
    format.save(&path, &Package::new(document)).unwrap();
    let mut opened = real();
    run(&mut opened, "file.open", json!({"path": path}));
    let own = &listed(&mut opened).0[3];
    assert_eq!(points(own), loads);
    let last = own["notes"].as_array().unwrap().last().unwrap();
    assert!(last.as_str().unwrap().contains("put by hand do not hold"));

    // They go along with the floor and its copy. What somebody puts into the assembly hangs along: 0.01 m³ of C24.
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.copy", json!({"by": [0, 9000, 0]}));
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.move", json!({"by": [1000, 0, 0]}));
    let moved = vec![7875.0, 7875.0, 8500.0, 8960.0];
    let all = places(&mut session);
    assert_eq!(all[3], ("Decke 1 / 4".to_owned(), moved.clone()));
    assert_eq!(all[7], ("Decke 2 / 4".to_owned(), moved));
    let beam = json!({"start": [7500, 1000, 3000], "end": [8500, 1000, 3000], "width": 100, "height": 100,
        "material": "C24"});
    run(&mut session, "beam.create", beam);
    let beam = session.elements().iter().map(|own| own.id).max();
    let more = json!({"assembly": assembly.id, "elements": [beam]});
    run(&mut session, "assembly.add", more);
    assert_eq!(listed(&mut session).0[3]["weight"], 281.0);
}

/// Where a sling goes that is put on a wall of 5000 at this place, as `[x, z]` of all of its points.
fn put(heights: &str, with_window: bool, at: [f64; 2]) -> Vec<[f64; 2]> {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "layers": "ständer 160 C24"});
    run(&mut session, "wall.create", wall);
    run(
        &mut session,
        "wall.edit",
        json!({"wall": 1, "heights": heights}),
    );
    if with_window {
        let opening =
            json!({"wall": 1, "position": 2000, "width": 1000, "height": 1200, "sill": 900});
        run(&mut session, "wall.opening", opening);
    }
    let done = run(
        &mut session,
        "element.lift",
        json!({"at": [at[0], 0, at[1]]}),
    );
    let points = done.value["points"].as_array().unwrap().iter();
    let place = |own: &Value| [0, 2].map(|axis| own["at"][axis].as_f64().unwrap());
    points.map(place).collect()
}

// Of a stud that stands through from the foot the sling goes to the top of the plate on that very stud:
// - Under the lower plate at 2500 it stays there, although the plate at 3100 begins 80 beside the stud: that of the grid at
//   3125 leaves 50 free to the one at the step.
// - The post in the pocket of a purlin has no plate, and the plates end 70 beside its middle. The studs beside it are 100
//   away, where the plate is at 2500 + 2400 x 1000 / 2430 = 3487.7.
// - The stud under the peak stands on the lintel of a window. The next ones are the king studs, behind a jack stud of 60
//   beside the opening: 590 from the middle, at 2500 + 1910 x 0.4 = 3264.
#[test]
fn slings_go_to_studs_that_stand_through() {
    let step = put(
        "0: 2500; 3200: 2500; 3200: 3100; 5000: 3100",
        false,
        [3125.0, 1500.0],
    );
    assert!(step.contains(&[3120.0, 2500.0]), "{step:?}");
    let pocket = "0: 2500; 2430: 3500; 2430: 3200; 2570: 3200; 2570: 3500; 5000: 2500";
    let beside = put(pocket, false, [2490.0, 3000.0]);
    assert!(beside.contains(&[2400.0, 3487.7]), "{beside:?}");
    let peak = put("0: 2500; 2500: 3500; 5000: 2500", true, [2490.0, 3300.0]);
    assert!(peak.contains(&[1910.0, 3264.0]), "{peak:?}");
}

// The points are on the studs 1250 and 3750. With 4000 more the middle of the wall is at 4000, beside both.
#[test]
fn points_by_hand_give_way_when_they_hold_no_more() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "layers": "ständer 160 C24"});
    run(&mut session, "wall.create", wall);
    run(&mut session, "element.lift", json!({"at": [3750, 0, 1000]}));
    let by_hand = vec![("Wand 1".to_owned(), vec![1250.0, 3750.0])];
    assert_eq!(places(&mut session), by_hand);

    let longer = json!({"wall": 1, "end": [8000, 0, 0]});
    let done = run(&mut session, "wall.edit", longer.clone());
    let named = "Vorschlag: Wand 1 (Nr. 1) (1250;-80, 3750;-80)";
    let is_named = |note: &&str| note.contains(named);
    assert_eq!(said(&done).iter().filter(|note| is_named(note)).count(), 1);
    let proposal = places(&mut session)[0].1.clone();
    assert!(proposal[0] < 4000.0 && proposal[1] > 4000.0, "{proposal:?}");
    // Window and sheet show the proposal that the note speaks of, as the wall is still one that is carried.
    assert!(shows_all(&mut session));
    assert!(sheet(&mut session, "construction").contains("Senkrechte Last je Anschlagpunkt"));
    // Nothing of them is left that would be said again, and another point can be put at once.
    let higher = json!({"wall": 1, "height": 2600});
    let done = run(&mut session, "wall.edit", higher);
    assert!(!said(&done).iter().any(|note| note.contains("von Hand")));
    assert!(shows_all(&mut session));
    run(&mut session, "element.lift", json!({"at": [5625, 0, 1000]}));
    assert_eq!(places(&mut session)[0].1, [proposal[0], 5625.0]);

    // All of it was one step each, and the sheet was one.
    for _ in 0..4 {
        run(&mut session, "edit.undo", json!({}));
    }
    assert_eq!(places(&mut session), by_hand);
    run(&mut session, "element.lift", json!({"remove": true}));
    assert!(!shows_all(&mut session));
}

// The last element of the floor above, with its points put by hand where they were proposed. The joist at 6875 is cut off at
// 1500: 0.08 x 0.24 x 1.5 x 420 = 12.1 kg less, and it runs no more from end to end. Of the others 6290 and 7960 have their
// middle 30 beside the centre at 7155.5, but are far apart: 1.7 % + (95.4 % - 70 %) / 2 = 14.5 %. 6290 and 7500 are 14.9 % beside it.
// In the wall a notch of 40 in the upper plate takes the timber away over the stud at 1250. 625 and 3125 are next.
#[test]
fn points_need_timber_that_is_still_there() {
    let mut session = real();
    let outline = json!([[0, 0, 0], [8000, 0, 0], [8000, 5000, 0], [0, 5000, 0]]);
    let floor = json!({"outline": outline, "height": 2500, "above": "platte 22 OSB/3"});
    run(&mut session, "floor.create", floor);
    run(&mut session, "floor.divide", json!({}));
    run(
        &mut session,
        "element.lift",
        json!({"at": [6875, 1250, 2600]}),
    );
    let last = |session: &mut Session| places(session)[3].1.clone();
    assert_eq!(last(&mut session), [6875.0, 6875.0, 7500.0, 7500.0]);
    let joist = part_at(&session, [(0, 6835.0), (2, 2500.0)]);
    let done = run(
        &mut session,
        "joint.plane_cut",
        json!({"elements": [joist], "point": [6875, 1500, 2600], "normal": [0, 1, 0], "keep": [6875, 4000, 2600]}),
    );
    let named = "Vorschlag: Decke 1 / 4 (Nr. 4) (6875;1250, 6875;3750, 7500;1250, 7500;3750)";
    assert!(
        said(&done).iter().any(|note| note.contains(named)),
        "{done:?}"
    );
    assert_eq!(last(&mut session), [6290.0, 6290.0, 7960.0, 7960.0]);
    assert_eq!(listed(&mut session).0[3]["weight"], 264.7);
    let refused = run_err(
        &mut session,
        "element.lift",
        json!({"at": [6875, 3000, 2600]}),
    );
    assert!(
        matches!(&refused, CommandError::Refused(why) if why.de.contains("volles Holz")),
        "{refused:?}"
    );
    // Notches from above and from below meet in the middle of 7960: two pieces, though it is solid under both points.
    let joist = part_at(&session, [(0, 7920.0), (2, 2500.0)]);
    for side in ["top", "bottom"] {
        let notch =
            json!({"elements": [joist], "side": side, "at": 2400, "length": 200, "depth": 125});
        run(&mut session, "joint.recess", notch);
    }
    assert_eq!(last(&mut session), [6290.0, 6290.0, 7500.0, 7500.0]);

    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2500, "layers": "ständer 160 C24"});
    run(&mut session, "wall.create", wall);
    assert_eq!(places(&mut session)[0].1, [1250.0, 3125.0]);
    let plate = part_at(&session, [(0, 0.0), (2, 2440.0)]);
    let notch = json!({"elements": [plate], "side": "top", "at": 1150, "length": 200, "depth": 40});
    run(&mut session, "joint.recess", notch);
    assert_eq!(places(&mut session)[0].1, [625.0, 3125.0]);
}

// Of 4000 x 2500: the timbers of the first test weigh 123.2 kg, the wool 30, boards of 20 on it 0.2 m³ x 420 = 84. With
// battens of 30 instead of the boards the wool weighs the same.
// A floor of 2400 x 5000: a girder of 160 x 240 between the joists takes the place of 160 of each of five, 2.4 - 5 x
// 0.08 = 2.0 m of its own: 2.0 x 0.16 x 0.24 x 420 = 32.3 kg more. One under them stands there before.
#[test]
fn what_hangs_along_counts_or_is_named() {
    let mut session = real();
    let wool = json!({"name": "Mineralwolle", "density": 30});
    run(&mut session, "material.set", wool);
    for (place, layers) in [(0, "schalung 20 C24"), (5000, "lattung 30 C24")] {
        let layers = format!("ständer 160 C24; dämmung 100 Mineralwolle; {layers}");
        let wall = json!({"start": [0, place, 0], "end": [4000, place, 0], "height": 2500, "layers": layers});
        run(&mut session, "wall.create", wall);
    }
    let (hung, file) = listed(&mut session);
    assert_eq!(hung[0]["weight"], 237.3);
    let battens = session.elements().into_iter();
    let battens = battens.filter(|own| own.name == "Latte");
    let battens: f64 = battens
        .map(|own| own.width * own.height * own.length * 420.0e-9)
        .sum();
    let wool = hung[1]["weight"].as_f64().unwrap() - 123.3 - battens;
    assert!((wool - 30.0).abs() < 0.11, "{wool}, {battens}");
    assert_eq!(file.matches("davon Dämmung 30 kg").count(), 2, "{file}");

    let mut session = real();
    let outline = json!([[0, 0, 0], [2400, 0, 0], [2400, 5000, 0], [0, 5000, 0]]);
    run(
        &mut session,
        "floor.create",
        json!({"outline": outline, "height": 2500, "along": [0, 1, 0], "above": "ohne"}),
    );
    let mut weigh = |more: Value| {
        if !more.is_null() {
            run(&mut session, "floor.girder", more);
        }
        listed(&mut session).0[0]["weight"].as_f64().unwrap()
    };
    let bare = weigh(Value::Null);
    let girder = json!({"from": [0, 2500, 0], "place": "under", "posts": false, "width": 160, "height": 240,
        "material": "C24"});
    assert_eq!(weigh(girder), bare);
    let flush = json!({"girder": 1, "place": "flush"});
    assert!((weigh(flush) - bare - 32.3).abs() < 0.11);
}

// A layer of 60 between two sheets of 4000 x 2500 has 0.6 m³, at 100 kg/m³ 60 kg.
#[test]
fn a_layer_that_becomes_insulation_is_said_to_be_it() {
    let mut session = real();
    let mut said_as = |kind: &str| {
        let row = json!({"name": "Schüttung", "density": 100, "kind": kind});
        run(&mut session, "material.set", row);
        if session.elements().is_empty() {
            let layers = "ständer 160 C24; platte 15 OSB/3; folie 60 Schüttung; platte 15 OSB/3";
            let wall =
                json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2500, "layers": layers});
            run(&mut session, "wall.create", wall);
        }
        let own = listed(&mut session).0[0].clone();
        own["without"].as_str().unwrap().contains("including 60 kg")
    };
    assert_eq!(
        ["mineral", "insulation", "membrane"].map(&mut said_as),
        [false, true, false]
    );
}

// A box of 1000 x 600 x 200 without its lid encloses nothing. Its raw timber is 0.12 m³, at 420 kg/m³ 50.4 kg, and whoever
// lifts it has to know: the same weight stands in the list of the elements, of the assemblies and of the parts and on the plan.
#[test]
fn what_has_no_solid_weighs_as_much_as_its_raw_timber() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2500, "layers": "ständer 160 C24"});
    run(&mut session, "wall.create", wall);
    let bare = listed(&mut session).0[0]["weight"].as_f64().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("open.ifc");
    let text = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
        #1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#2=IFCUNITASSIGNMENT((#1));\n\
        #3=IFCPROJECT('p',$,'P',$,$,$,$,$,#2);\n#4=IFCCARTESIANPOINT((1000.,1000.,0.));\n\
        #5=IFCAXIS2PLACEMENT3D(#4,$,$);\n#6=IFCLOCALPLACEMENT($,#5);\n\
        #11=IFCCARTESIANPOINTLIST3D(((0.,0.,0.),(1000.,0.,0.),(1000.,200.,0.),(0.,200.,0.),\
        (0.,0.,600.),(1000.,0.,600.),(1000.,200.,600.),(0.,200.,600.)));\n\
        #12=IFCINDEXEDPOLYGONALFACE((1,4,3,2));\n#13=IFCINDEXEDPOLYGONALFACE((1,2,6,5));\n\
        #14=IFCINDEXEDPOLYGONALFACE((2,3,7,6));\n#15=IFCINDEXEDPOLYGONALFACE((3,4,8,7));\n\
        #16=IFCINDEXEDPOLYGONALFACE((4,1,5,8));\n\
        #10=IFCPOLYGONALFACESET(#11,.F.,(#12,#13,#14,#15,#16),$);\n\
        #7=IFCSHAPEREPRESENTATION($,'Body','Tessellation',(#10));\n\
        #8=IFCPRODUCTDEFINITIONSHAPE($,$,(#7));\n\
        #9=IFCBEAM('g',$,'Kiste',$,$,#6,#8,'12',$);\nENDSEC;\nEND-ISO-10303-21;\n";
    std::fs::write(&path, text).unwrap();
    run(&mut session, "file.import_ifc", json!({"path": path}));
    let all: Vec<u64> = session.elements().iter().map(|own| own.id).collect();
    let of_box = json!({"elements": [all.last()], "material": "C24"});
    run(&mut session, "edit.attributes", of_box);
    run(
        &mut session,
        "assembly.create",
        json!({"elements": all, "name": "Wand"}),
    );
    session.wait_idle();

    let (hung, file) = listed(&mut session);
    let weight = hung[0]["weight"].as_f64().unwrap();
    assert!((weight - bare - 50.4).abs() < 0.11, "{bare} {weight}");
    assert!(file.contains("ohne Körper"), "{file}");
    // From the wall to the far side of the box.
    assert!(hung[0]["size"][2].as_f64().unwrap() > 1199.0, "{}", hung[0]);
    assert!(sheet(&mut session, "assembly").contains("ohne Körper"));

    let column = |table: &frato_command::Table, key: &str| {
        table.columns.iter().position(|own| own.key == key).unwrap()
    };
    let number = |cell: &frato_command::Cell| match cell {
        frato_command::Cell::Number { value, .. } => *value,
        other => panic!("{other:?}"),
    };
    let table = session.assembly_list().unwrap();
    let whole = number(&table.rows[0][column(&table, "weight")]);
    assert!((whole - weight).abs() < 0.11, "{whole} {weight}");
    let list = session.list("production", None).unwrap();
    let place = |key: &str| list.columns.iter().position(|own| own.key == key).unwrap();
    let (name, volume) = (place("name"), place("volume_each"));
    let is_box = |cell: &frato_command::Cell| matches!(cell, frato_command::Cell::Text(own) if own == "Kiste");
    let row = list
        .rows
        .iter()
        .find(|row| is_box(&row.cells[name]))
        .unwrap();
    assert!((number(&row.cells[volume]) - 0.12).abs() < 1e-9);

    let step = json!({"path": dir.path().join("a.step")});
    let done = run(&mut session, "file.export_step", step);
    let why = said(&done);
    assert!(
        why.iter()
            .any(|own| own.contains("Kiste") && own.contains("umschließt nichts")),
        "{why:?}"
    );
}

// Eibe is in no list of materials. A wall with such studs has no weight and cannot be hung, by nobody's guess, but it is
// divided by weight as before, with the 420 kg/m³ of C24. With these entered it is the wall of C24 in every number.
#[test]
fn an_element_of_unknown_density_is_not_hung_until_it_is_entered() {
    let wall = |material: &str, long: i32| {
        let mut session = real();
        let layers = format!("ständer 160 {material}; platte 15 OSB/3");
        let wall =
            json!({"start": [0, 0, 0], "end": [long, 0, 0], "height": 2500, "layers": layers});
        run(&mut session, "wall.create", wall);
        session
    };
    let mut known = wall("C24", 4000);
    let mut session = wall("Eibe", 4000);
    let lift = json!({"at": [3760, 0, 1000]});
    let (hung, file) = listed(&mut session);
    assert_eq!(
        (&hung[0]["weight"], &hung[0]["centre"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(hung[0]["points"], json!([]));
    let CommandError::Refused(why) = run_err(&mut session, "element.lift", lift.clone()) else {
        panic!("not refused with a reason")
    };
    let is_stud = |own: &&frato_command::ElementView| own.material == "Eibe";
    let all = session.elements();
    let named = all
        .iter()
        .filter(is_stud)
        .any(|own| why.de.contains(&format!("#{} ", own.id)));
    assert!(named, "{why:?}");
    let line = "„materialzeile Eibe rohdichte=“";
    assert!(
        why.de.contains(line) && file.contains("Eibe"),
        "{why:?} {file}"
    );
    assert_eq!(why.next.as_ref().unwrap().id, "material.list");
    // What stands where the weight would be, and what stays of the points.
    assert!(!shows_all(&mut session) || session.balance().unwrap().weight.is_none());

    run(
        &mut session,
        "material.set",
        json!({"name": "Eibe", "density": 420}),
    );
    assert_eq!(listed(&mut session), listed(&mut known));
    let put = [&mut session, &mut known].map(|own| {
        let done = run(own, "element.lift", lift.clone());
        (done.value["weight"].clone(), points(&done.value))
    });
    assert_eq!(put[0], put[1]);
    // The point by hand stays when nobody knows the weight any more, without a load, and the sheet says what it is.
    run(&mut session, "material.delete", json!({"name": "Eibe"}));
    let paper = sheet(&mut session, "assembly");
    for text in [
        "kein Vorschlag für Anschlagpunkte",
        "von Hand gesetzt und ohne Gewicht nicht geprüft",
        "Experimentell. Planungshilfe",
    ] {
        assert!(paper.contains(text), "{text}");
    }
    let refused = run_err(&mut session, "element.lift", lift);
    assert!(matches!(refused, CommandError::Refused(_)));

    let [known, unknown] = ["C24", "Eibe"].map(|material| {
        let mut session = wall(material, 12_000);
        let done = run(&mut session, "wall.divide", json!({"heaviest": 600}));
        let guessed = done
            .notes
            .iter()
            .filter(|own| own.de.contains("geteilt mit 420 kg/m³ für Eibe"));
        let guessed = guessed.count();
        let mut ends: Vec<_> = (session.elements().iter())
            .map(|own| session.place(own.id).unwrap())
            .map(|own| {
                [own.low, own.high].map(|at| [at[0], at[2]].map(|at| (at * 10.0).round() as i64))
            })
            .collect();
        ends.sort_unstable();
        (guessed, listed(&mut session).0.len(), ends)
    });
    assert_eq!((known.0, unknown.0), (0, 1));
    assert!(known.1 > 1);
    assert_eq!((known.1, known.2), (unknown.1, unknown.2));
}

// An element behind the wall that parts a floor is called after that wall, which gets another number in the copy.
#[test]
fn points_in_a_further_row_go_along_with_a_copy() {
    let mut session = real();
    for y in [95, 8095] {
        let wall = json!({"start": [0, y, 0], "end": [4000, y, 0], "height": 2500});
        run(&mut session, "wall.create", wall);
    }
    let outline = json!([[0, 0, 0], [4000, 0, 0], [4000, 16_000, 0], [0, 16_000, 0]]);
    let floor = json!({"outline": outline, "height": 2500, "along": [0, 1, 0]});
    run(&mut session, "floor.create", floor);
    run(&mut session, "floor.divide", json!({}));
    let of_floors = |session: &mut Session| -> Vec<Value> {
        let all = listed(session).0.into_iter();
        let floors = all.filter(|own| own["element"].as_str().unwrap().starts_with("Decke"));
        floors.map(|own| own["points"].clone()).collect()
    };
    let before = of_floors(&mut session);
    assert_eq!(before.len(), 4);
    let outer = json!({"at": [40, 10_500, 2600]});
    run(&mut session, "element.lift", outer);
    let by_hand = of_floors(&mut session);
    assert_ne!(by_hand[2], before[2]);
    run(&mut session, "edit.select", json!({"mode": "all"}));
    let done = run(&mut session, "modify.copy", json!({"by": [9000, 0, 0]}));
    assert!(!said(&done).iter().any(|note| note.contains("von Hand")));
    let all = of_floors(&mut session);
    let load = |points: &Value| points[0]["weight"].clone();
    assert_eq!(all.len(), 8);
    assert_eq!(all[2], by_hand[2]);
    assert_eq!(load(&all[6]), load(&by_hand[2]));
}

// A window of 1170 x 1155 has 1.35 m² of glass and frame. Three panes weigh 30 kg/m² and the timber around them 10
// to 20 kg, whatever the pictures of them weigh. It hangs in the wall when that is carried, also as far as the
// greatest weight goes, unless it comes when the wall stands.
// Nobody knows the insulation XY, so it does not count, and that is said.
#[test]
fn a_window_hangs_in_its_wall() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "height": 3000,
        "layers": "ständer 160 C24; dämmung 40 XY; platte 15"});
    run(&mut session, "wall.create", wall);
    let window = json!({"at": [2000, 0, 1500]});
    run(&mut session, "windows.create", window);
    let with = |session: &mut Session, windows: &str, heaviest: f64| {
        let rules = json!({"windows": windows, "heaviest": heaviest});
        run(session, "wall.divide", rules);
        let (hung, file) = listed(session);
        (hung.len(), hung[0]["weight"].as_f64().unwrap(), file)
    };
    let centre = |session: &mut Session| {
        let own = listed(session).0[0]["centre"].clone();
        [0, 2].map(|axis| own[axis].as_f64().unwrap())
    };
    let (_, bare, without) = with(&mut session, "site", 0.0);
    let of_wall = centre(&mut session);
    let (_, all, file) = with(&mut session, "workshop", 0.0);
    let of_both = centre(&mut session);
    let window = all - bare;
    assert!((35.0..60.0).contains(&window), "{window}");
    // It hangs where it is: in the middle of the opening from 2000 to 3200, which reaches from 900 to 2100.
    for (axis, middle) in [(0, 2600.0), (1, 1500.0)] {
        let own = (all * of_both[axis] - bare * of_wall[axis]) / window;
        assert!((own - middle).abs() < 25.0, "{own} instead of {middle}");
    }
    assert!(file.contains("kg (geschätzt, ohne Griffe)"), "{file}");
    for (file, said) in [(&file, "davon"), (&without, "ohne")] {
        assert!(file.contains(&format!("{said} 1 Fenster")), "{file}");
        assert!(file.contains(" und Dämmung XY"), "{file}");
        assert!(file.contains("höher als 2800"), "{file}");
    }
    assert_eq!(with(&mut session, "site", bare + 10.0).0, 1);
    assert_eq!(with(&mut session, "workshop", bare + 10.0).0, 2);
    // Nobody knows what the box of a roller shutter is made of.
    let fit = json!({"windows": 1, "box_height": 200, "box_depth": 110});
    run(&mut session, "windows.fit", fit);
    let (.., file) = with(&mut session, "workshop", 0.0);
    assert!(file.contains("ohne Griffe und Rollladenkästen"), "{file}");
    // The opening that stays weighs nothing.
    run(&mut session, "windows.delete", json!({"windows": 1}));
    assert_eq!(with(&mut session, "workshop", bare + 10.0).0, 1);
}

// A post in an opening makes two windows of it, and both count, also in the weight by which a wall is taken apart.
// A strip outside over the joint is put on when both elements stand, so none of them carries it.
#[test]
fn what_is_drawn_in_a_detail_hangs_where_it_belongs() {
    let group = "Holzrahmen 160";
    let draw = |session: &mut Session, situation: &str, part: Value| {
        let which = json!({"name": group, "situation": situation});
        run(session, "detail.sample", which);
        run(session, "beam.create", part);
        run(session, "detail.draw", json!({"name": group}));
    };
    let wall =
        |y: i32, length: i32| json!({"start": [0, y, 0], "end": [length, y, 0], "details": group});
    let weights = |session: &mut Session, name: &str| -> Vec<f64> {
        let all = listed(session).0.into_iter();
        let own = all.filter(|own| own["element"].as_str().unwrap().starts_with(name));
        own.map(|own| own["weight"].as_f64().unwrap()).collect()
    };

    let mut session = real();
    let post = json!({"start": [1450, -175, 900], "end": [1450, -175, 2100], "width": 100, "height": 160, "material": "C24"});
    draw(&mut session, "window", post);
    run(&mut session, "wall.create", wall(4000, 9000));
    let window = json!({"wall": 2, "position": 3000, "width": 2400, "height": 1300});
    run(&mut session, "windows.create", window);
    run(
        &mut session,
        "wall.joint",
        json!({"wall": 2, "position": 6250}),
    );
    let [site, workshop] = ["site", "workshop"].map(|windows| {
        let rules = json!({"wall": 2, "windows": windows});
        let done = run(&mut session, "wall.divide", rules);
        let by_rules = done.value["elements"][0]["weight"].as_f64().unwrap();
        [weights(&mut session, "Wand 2")[0], by_rules]
    });
    assert!(listed(&mut session).1.contains("davon 2 Fenster"));
    let [hung, by_rules] = [0, 1].map(|at| workshop[at] - site[at]);
    assert!(
        hung > 60.0 && (hung - by_rules).abs() < 1.5,
        "{hung} {by_rules}"
    );

    let mut session = real();
    run(&mut session, "wall.create", wall(0, 14_000));
    let bare = weights(&mut session, "Wand 1");
    assert_eq!(bare.len(), 2);
    let mut session = real();
    let strip = json!({"start": [1400, -250, 0], "end": [1400, -250, 2500], "width": 200, "height": 20,
        "name": "Deckstreifen", "material": "C24"});
    draw(&mut session, "joint", strip);
    run(&mut session, "wall.create", wall(8000, 14_000));
    let all = session.elements().into_iter();
    assert_eq!(all.filter(|own| own.name == "Deckstreifen").count(), 2);
    assert_eq!(weights(&mut session, "Wand 2"), bare);
}

// Under a plate that rises by 2000 over 2500 the centre is at 1366.8 and 1948.7. Nearest to it is the middle of the studs at
// 625 and 1875, at 3000 and 4000. But on long slings the line between the points turns level, and the upper one would have
// (741.8 x 1250 - 1051.3 x 1000) / (1250² + 1000²) = -4.8 %: the lower one carries everything.
// So the proposal is 30 and 1875, at 2524 and 4000. There the upper one has (1336.8 x 1845 - 575.3 x 1476) / (1845² + 1476²) =
// 28.97 %. The other 71.03 % of 189.4 kg hang from the lower one, and the wall leans by atan 0.8 = 38.7 degrees. Level the
// upper one has 1336.8 / 1845 = 72.5 %, which is 137.2 and / sin 60 = 158.4. A sling that is 10 longer turns it by another
// 10 / 2363 = 0.24 degrees and brings 0.4 kg more to the lower one.
#[test]
fn points_at_different_heights_hang_askew() {
    let mut session = real();
    let wall = json!({"start": [0, 0, 0], "end": [2500, 0, 0], "layers": "ständer 160 C24; platte 15 OSB/3"});
    run(&mut session, "wall.create", wall);
    let heights = json!({"wall": 1, "heights": "0: 2500; 2500: 4500"});
    run(&mut session, "wall.edit", heights);
    let own = &listed(&mut session).0[0];
    assert_eq!(own["centre"], json!([1366.8, -116.4, 1948.7]));
    assert_eq!(points(own), [[30.0, 134.9], [1875.0, 137.2]]);
    assert_eq!(pulls(own), [134.9, 158.4]);
    assert_eq!(own["tilt"][0], json!(38.9));
    let notes = own["notes"].as_array().unwrap().iter();
    let mut notes = notes.map(|own| own.as_str().unwrap());
    assert!(
        notes.any(|own| own.contains("the points lie at different heights")),
        "{own}"
    );

    let nearer = json!({"at": [625, 0, 1500], "point": 1});
    let done = run(&mut session, "element.lift", nearer);
    let lower = &done.value["points"][0];
    assert_eq!(
        (&lower["at"][0], &lower["weight"], &lower["pull"]),
        (&json!(625.0), &Value::Null, &Value::Null)
    );
    let is_said = |note: &&str| note.starts_with("Keine Lasten an den Punkten");
    assert!(said(&done).iter().any(is_said), "{done:?}");
    let (_, file) = listed(&mut session);
    assert!(file.contains("einer kann alles tragen"), "{file}");
}

// Slabs 60 thick of 2000 kg/m³ on joists of 80 x 240 at 40, 625 and 1210: a metre has 150 kg at 270 above the underside and
// 24.2 kg of joists at 120. The centre is (150 x 270 + 24.2 x 120) / 174.2 = 249.2 up, 9.2 above the points, and right between
// the outer joists. So four points lie around it, and two across from each other can carry everything while the others are
// slack: the floor tips from one side of that line to the other.
#[test]
fn a_floor_with_its_weight_on_top_has_no_loads() {
    let mut session = real();
    let slab = json!({"name": "Betonplatte", "density": 2000});
    run(&mut session, "material.set", slab);
    let outline = json!([[0, 0, 0], [1250, 0, 0], [1250, 4000, 0], [0, 4000, 0]]);
    let floor = json!({"outline": outline, "along": [0, 1, 0], "height": 2500, "above": "platte 60 Betonplatte"});
    run(&mut session, "floor.create", floor);
    let (hung, file) = listed(&mut session);
    let own = &hung[0];
    let height = own["centre"][2].as_f64().unwrap() - own["points"][0]["at"][2].as_f64().unwrap();
    assert!((height - 9.2).abs() < 0.1, "{own}");
    assert_eq!(own["points"].as_array().unwrap().len(), 4);
    assert_eq!(
        (&own["points"][0]["pull"], &own["tilt"]),
        (&Value::Null, &Value::Null)
    );
    assert!(own["notes"].to_string().contains("can turn over"), "{own}");
    assert!(file.contains("kann umschlagen"), "{file}");
}

// The same slabs on elements 1875 wide, with joists at 40, 625, 1250 and 1835: 225 and 32.3 kg a metre, centre 251.2 up, 11.2
// above the points. It is over the middle of the two joists between, where it would tip, so the points go to joists 1210
// apart whose middle is 292.5 beside it. There it hangs steadily. The hook is √(605² + 1250²) x tan 60 = 2405.3 over the
// points on the shortest slings: atan(292.5 / 2394.1) = 7.0 degrees, and 10 / 1210 = 0.5 more with 10 mm between the slings.
#[test]
fn a_centre_above_the_points_is_named_with_the_lean() {
    let mut session = real();
    let slab = json!({"name": "Betonplatte", "density": 2000});
    run(&mut session, "material.set", slab);
    let outline = json!([[0, 0, 0], [3750, 0, 0], [3750, 5000, 0], [0, 5000, 0]]);
    let floor = json!({"outline": outline, "along": [0, 1, 0], "height": 2500, "above": "platte 60 Betonplatte"});
    run(&mut session, "floor.create", floor);
    run(&mut session, "floor.divide", json!({}));
    let (hung, file) = listed(&mut session);
    let own = hung.last().unwrap();
    assert_eq!((hung.len(), &own["tilt"]), (2, &json!([7.5, 0.3])), "{own}");
    let height = own["centre"][2].as_f64().unwrap() - own["points"][0]["at"][2].as_f64().unwrap();
    assert!(
        (height - 11.2).abs() < 0.1 && pulls(own).len() == 4,
        "{own}"
    );

    // In the list, in the window and on the sheet.
    let line = file
        .lines()
        .find(|own| own.contains("Decke 1 / 2"))
        .unwrap();
    let is_named = line.contains("Schwerpunkt über den Punkten, führen") && line.contains("7,5");
    assert!(is_named, "{line}");
    let texts = [
        "Der Schwerpunkt liegt über den Anschlagpunkten",
        "Schieflage bis 7,5° quer zu den Balken",
    ];
    let mut assemblies = session.assemblies().into_iter();
    let assembly = assemblies.find(|own| own.name == "Decke 1 / 2").unwrap();
    let elements = json!({"elements": assembly.elements});
    run(&mut session, "edit.select", elements);
    session.wait_idle();
    let shown = session.balance().unwrap().lines;
    let sheet = sheet(&mut session, "assembly");
    for text in texts {
        assert!(shown.iter().any(|line| line.de.contains(text)), "{shown:?}");
        assert!(sheet.contains(text), "{text}");
    }
}

// The second element of the gable roof of `docs/specs/elements.md`, section 3: rafters 80 x 200 with their middles 40, 765.7,
// 1531.4 and 2297.1 - 40 from its edge, 5196.2 up the slope and plumb at both ends, 139.7 kg; boards of 24, 120.3 kg; a
// membrane of 1 mm and 960 kg/m³, 11.5 kg; 16 battens and 4 counter battens of 50 x 30, 23.2 and 13.1 kg. Together 307.74.
// The slings are on the rafters in the middle, 765.7 apart, a quarter of 5311.6 before and behind the centre, which is 3659.6
// high. Seen from above the lower points are 1166.3 before it and the upper ones 1133.7 behind, 382.9 to both sides. The
// hook is where the upper slings stand at 60 degrees, 6424.3 high: 3615.2 and 2393.2 long, 1222 shorter.
// The most over slings of any length from there that differ by 0 or 10, worked out by another program that looks for the
// highest hook: 201.41 and 177.67 in the pitch, straight down 189.50 and 153.99; lying 178.09 and 154.23. On long slings
// it hangs flatter by 2.85 degrees, as 1222 is less than the 1327.9 between the heights.
#[test]
fn an_element_of_a_roof_hangs_lying_and_in_its_pitch() {
    let mut session = real();
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": 30_f64.to_radians(),
        "overhang": 500, "verge": 400});
    run(&mut session, "roof.create", roof);
    run(&mut session, "roof.layers", json!({"build_up": "tiles"}));
    // In one piece nobody carries it.
    let list = json!({"path": "elements.csv", "layout": "elements"});
    let refused = run_err(&mut session, "list.export", list);
    assert!(matches!(refused, CommandError::Refused(_)), "{refused:?}");
    run(&mut session, "roof.divide", json!({}));
    let (hung, file) = listed(&mut session);
    assert_eq!(hung.len(), 10);
    let own = &hung[1];
    assert_eq!(
        (&own["element"], &own["weight"]),
        (&json!("Dach 1 / 2"), &json!(307.8))
    );
    assert_eq!(own["centre"], json!([3085.7, 1753.5, 3659.6]));
    assert_eq!(own["points"][0]["at"], json!([2702.9, 587.2, 3023.8]));
    assert_eq!(own["points"][1]["at"], json!([2702.9, 2887.2, 4351.7]));
    // From the edge and from the eaves, 500 before the walls: 1087.2 and 3387.24 / cos 30.
    assert_eq!(own["points"][0]["from_start"], json!([765.7, 1255.4]));
    assert_eq!(own["points"][1]["from_start"], json!([765.7, 3911.3]));
    // On the lorry it is as wide as along the eaves, up to the next whole millimetre.
    assert_eq!(
        (&own["size"], &own["fits_lorry"]),
        (&json!([5327.0, 2298.0, 285.0]), &json!(true))
    );
    let pitched = json!({"way": "in the pitch", "shorter": [0.0, 1222.0, 0.0, 1222.0],
        "pulls": [201.5, 177.7, 201.5, 177.7], "weights": [189.6, 154.1, 189.6, 154.1], "tilt": [0.7, 2.9]});
    let lying = json!({"way": "lying", "shorter": [0.0, 0.0, 0.0, 0.0],
        "pulls": [178.2, 178.2, 178.2, 178.2], "weights": [154.3, 154.3, 154.3, 154.3], "tilt": [0.9, 0.2]});
    assert_eq!(own["ways"], json!([pitched, lying]));
    // At each point is what its sling has to hold.
    assert_eq!(pulls(own), [201.5, 178.2, 201.5, 178.2]);
    let line = file.lines().nth(2).unwrap();
    let loads = "\"In der Dachneigung, obere Schlingen 1222 mm kürzer\";\"190; 155; 190; 155\";\"202; 178; 202; 178\";2,9;Liegend;\"155; 155; 155; 155\";\"179; 179; 179; 179\";0,9";
    assert!(line.ends_with(loads), "{line}");

    // The window and the sheet say it for both.
    let names = session.assemblies().into_iter();
    let own = names.filter(|own| own.name == "Dach 1 / 2");
    let parts: Vec<u64> = own.flat_map(|own| own.elements).collect();
    run(&mut session, "edit.select", json!({"elements": parts}));
    session.wait_idle();
    let shown = session.balance().unwrap();
    let said: Vec<&str> = shown.lines.iter().map(|line| line.de.as_str()).collect();
    assert_eq!(
        said[..3],
        [
            "Gewicht 308 kg, ohne Dämmung zwischen den Hölzern, Schrauben und Beschläge",
            "In der Dachneigung, obere Schlingen 1222 mm kürzer: senkrecht höchstens 1: 190 kg, 2: 155 kg, 3: 190 kg, 4: 155 kg; Zug höchstens 1: 202 kg, 2: 178 kg, 3: 202 kg, 4: 178 kg; Abweichung von der Neigung bis 0,7° längs der Traufe und 2,9° die Schräge hinauf",
            "Liegend: senkrecht höchstens 155 kg je Punkt; Zug höchstens 179 kg je Punkt; Schieflage bis 0,9° quer zu den Sparren und 0,2° längs",
        ]
    );
    let dir = tempfile::tempdir().unwrap();
    let plan = json!({"elements": parts, "path": dir.path().join("1.svg"), "language": "de"});
    let drawn = run(&mut session, "sheet.plan", plan);
    let drawn = std::fs::read_to_string(drawn.value["files"][0].as_str().unwrap()).unwrap();
    for text in ["1: Zug 202 kg geneigt", "2: Zug 179 kg liegend", "S 308 kg"] {
        assert!(drawn.contains(text), "{text}");
    }

    // By hand: one point further up, on the same rafter. The slings of the others stay as they are proposed.
    let done = run(
        &mut session,
        "element.lift",
        json!({"at": [2702.9, 3300, 4600], "point": 2}),
    );
    let places = |value: &Value| -> Vec<f64> {
        let points = value["points"].as_array().unwrap().iter();
        points.map(|own| own["at"][1].as_f64().unwrap()).collect()
    };
    let by_hand = [587.2, 3300.0, 587.2, 2887.2];
    assert!(
        places(&done.value)
            .iter()
            .zip(by_hand)
            .all(|(a, b)| (a - b).abs() < 1.0),
        "{:?}",
        done.value
    );
    assert!(
        said_in(&done, "kürzere Schlingen: 2 um") && said_in(&done, "von Hand gesetzt"),
        "{done:?}"
    );
    // Below the centre nothing holds it any more.
    let low = json!({"at": [2702.9, 700, 3050], "point": 2});
    assert!(matches!(
        run_err(&mut session, "element.lift", low),
        CommandError::Refused(_)
    ));
    // The points go along with the roof, and give way when the rafter goes.
    run(&mut session, "edit.select", json!({"mode": "all"}));
    run(&mut session, "modify.move", json!({"by": [0, 1000, 0]}));
    let moved = &listed(&mut session).0[1];
    assert!((places(moved)[1] - 4300.0).abs() < 1.0, "{moved}");
    let done = run(&mut session, "roof.divide", json!({"remove": true}));
    assert!(
        said_in(&done, "Anschlagpunkte von Hand") && said_in(&done, "Dach 1 / 2"),
        "{done:?}"
    );
}

// The same roof with 200 of wool between the rafters, which ends inside of the plates: 4000 - 120 = 3880 in plan, 4480.2 up
// the slope. Four rafters leave 2297.1 - 4 x 80 = 1977.1 of the second element: 1.7716 m³ or 53.1 kg.
#[test]
fn what_is_in_an_element_of_a_roof_counts_or_is_named() {
    let mut session = real();
    let wool = json!({"name": "Mineralwolle", "density": 30});
    run(&mut session, "material.set", wool);
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": 30_f64.to_radians(),
        "overhang": 500, "verge": 400});
    run(&mut session, "roof.create", roof);
    let layers = json!({"build_up": "tiles", "between": "dämmung 200 Mineralwolle"});
    run(&mut session, "roof.layers", layers);
    run(&mut session, "roof.divide", json!({}));
    let own = &listed(&mut session).0[1];
    let more = own["weight"].as_f64().unwrap() - 307.74;
    assert!((more - 53.1).abs() < 0.3, "{more}");
    let without = "including 54 kg of insulation between the timbers, without screws and fittings";
    assert_eq!(own["without"], without);

    // Under a point there has to be timber, square to the slope.
    let is_rafter = |id: &u64| {
        let low = session.place(*id).unwrap().low;
        (low[0] - 2662.9).abs() < 0.5 && low[1] < 0.0
    };
    let mut own = session
        .elements()
        .into_iter()
        .map(|own| own.id)
        .filter(is_rafter);
    let rafter = own.next().unwrap();
    assert_eq!(own.next(), None);
    let notch =
        json!({"elements": [rafter], "side": "top", "at": 1000, "length": 800, "depth": 60});
    run(&mut session, "joint.recess", notch);
    let own = points(&listed(&mut session).0[1]);
    assert!(
        own.len() == 4 && own.iter().all(|own| own[0] != 2702.9),
        "{own:?}"
    );
    run(&mut session, "edit.undo", json!({}));

    // A window hangs along, and nobody knows what it weighs. It cuts the rafter at 3468.6 and hangs in 2702.9 and 4234.3, so
    // the element ends right behind that one, at 4274.3, and begins at 1937.1. No sling is on the rafter that is cut, and the
    // middle of the first and the last one, 3105.7, is that of the element.
    let window = json!({"kind": "window", "side": 1, "position": 3000, "up": 2000});
    run(&mut session, "roof.opening", window);
    let hung = listed(&mut session).0;
    let is_named = |own: &&Value| {
        own["without"]
            .as_str()
            .unwrap()
            .ends_with("screws, fittings and 1 roof window")
    };
    let with: Vec<&Value> = hung.iter().filter(is_named).collect();
    assert_eq!(with.len(), 1);
    let places = points(with[0]);
    let rafters: Vec<f64> = places.iter().map(|own| own[0]).collect();
    assert_eq!(rafters, [1977.1, 1977.1, 4234.3, 4234.3]);
}

/// A gable roof over 10 000 x 8000 in elements.
fn roof_in_elements(session: &mut Session, pitch: f64) {
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": pitch.to_radians(),
        "overhang": 500, "verge": 400});
    run(session, "roof.create", roof);
    run(session, "roof.divide", json!({}));
}

fn weighs(session: &mut Session, name: &str, density: u32) {
    let own = json!({"name": name, "density": density});
    run(session, "material.set", own);
}

// Battens of 60 x 40 at 400 under the second element, 2297.143 wide. They reach from the plate at 120 to the ridge purlin at
// 3930, there square to the slope: (3930 - 120 - 40 sin 30) / cos 30 = 4376.3. Of that 12 battens take 720. It leaves 2297.143 x 3656.3 x 40 = 0.33596 m³: 336.0 kg of a filling with 1000 kg/m³.
// Its middle lies at (1937.143 + 4234.286) / 2 = 3085.7 on X. Up the slope the battens lie at 30, at 400, 800 .. 4000 and at
// 4346.3, together 26 376.3, so it is at (4376.3² / 2 - 60 x 26 376.3) / 3656.3 = 2186.2, and from the edge of the house at
// 120 + 20 sin 30 + 2186.2 cos 30 = 2023.3.
#[test]
fn what_is_between_battens_is_in_the_weight_and_the_centre() {
    let mut session = real();
    weighs(&mut session, "Schüttung", 1000);
    roof_in_elements(&mut session, 30.0);
    let mut weigh = |below: &str| {
        let layers = json!({"below": below, "batten_width": 60, "batten_spacing": 400});
        run(&mut session, "roof.layers", layers);
        let own = listed(&mut session).0[1].clone();
        let centre = [0, 1].map(|axis| own["centre"][axis].as_f64().unwrap());
        (own["weight"].as_f64().unwrap(), centre)
    };
    let (bare, before) = weigh("lattung 40 C24");
    let (weight, centre) = weigh("lattung 40 C24 + Schüttung");
    assert!((weight - bare - 336.0).abs() < 0.11, "{bare}, {weight}");
    for (axis, middle) in [3085.7, 2023.3].into_iter().enumerate() {
        let hand = (bare * before[axis] + 336.0 * middle) / (bare + 336.0);
        assert!((centre[axis] - hand).abs() < 0.3, "{centre:?}, not {hand}");
    }
}

// A dormer of 2400 without a window, its front 1066.51 high between the header and the rafters (see `frato-roof`), on a roof of
// 45 degrees and itself at 15, with timbers of 60 x 120. The front has 2160 x 946.51 between its plates, less five studs: 1860
// x 946.51. A cheek is a triangle between its plates: 1066.51 - 120 tan 15 - 60 root 2 - 60 / cos 15 = 887.39 high in front, and
// 1 - tan 15 less for each millimetre further in, so 887.39² / 2 / 0.73205 = 537 840. Its studs in front, 110 and 715 behind
// that take 60 x (865.42 + 784.90 + 342.01) = 119 540. With 120 of depth 0.21126 + 2 x 0.05020 = 0.31165 m³ are left.
#[test]
fn a_dormer_is_named_with_its_weight_or_counts_with_its_element() {
    let mut session = real();
    weighs(&mut session, "Schüttung", 30);
    roof_in_elements(&mut session, 45.0);
    let dormer = json!({"side": 1, "position": 3800, "up": 1500, "window": false,
        "layers": "ständer 120 C24 + Schüttung"});
    run(&mut session, "roof.dormer", dormer);
    // The one element that names it, its weight, and what it says of the dormer.
    let named = |session: &mut Session| {
        let (hung, file) = listed(session);
        assert_eq!(file.matches("Gaube 1").count(), 1, "{file}");
        let words = |own: &Value| own["without"].as_str().unwrap().to_owned();
        let own = hung.iter().find(|own| words(own).contains("dormer 1"));
        let own = own.unwrap();
        let words = words(own);
        let kg = words.split_once("dormer 1 (about ").unwrap().1;
        let kg: f64 = kg.split_once(" kg").unwrap().0.parse().unwrap();
        (own["weight"].as_f64().unwrap(), kg, words)
    };
    let (bare, light, words) = named(&mut session);
    assert!(words.contains("fittings and dormer 1 (about"), "{words}");
    weighs(&mut session, "Schüttung", 1030);
    let (same, heavy, _) = named(&mut session);
    assert_eq!(same, bare);
    assert!(
        (heavy - light - 311.65).abs() < 1.0,
        "{light} and {heavy} kg"
    );

    // Its parts belong to no element until somebody says that they are lifted with one.
    let parts = loose_parts(&session);
    let all = session.elements();
    let header = all.iter().find(|own| own.name == "Wechsel").unwrap().id;
    let mut assemblies = session.assemblies().into_iter();
    let under = assemblies.find(|own| own.elements.contains(&header));
    let under = under.unwrap().id;
    let into = |parts: &[u64]| json!({"assembly": under, "elements": parts});
    run(&mut session, "assembly.add", into(&parts[..3]));
    let (some, rest, words) = named(&mut session);
    assert!(words.contains("the rest of dormer 1"), "{words}");
    // The weight that is named is rounded up to whole kilograms.
    let is_all = |sum: f64| (-1.2..1.2).contains(&(bare + heavy - sum));
    assert!(some > bare && is_all(some + rest), "{some} and {rest}");
    run(&mut session, "assembly.add", into(&parts[3..]));
    // It goes along to the element on which it stands after another division.
    let elements = |session: &Session| session.assemblies().len();
    let count = elements(&session);
    run(&mut session, "roof.divide", json!({"widest": 1600}));
    let (_, own, words) = named(&mut session);
    assert!(elements(&session) > count && own == heavy, "{words}");
    assert!(words.contains(", including dormer 1 (about"), "{words}");
    run(&mut session, "edit.undo", json!({}));
    let (weight, own, words) = named(&mut session);
    assert!(words.contains(", including dormer 1 (about"), "{words}");
    assert!(own == heavy && is_all(weight), "{weight}");
    // The insulation list has it in the same place, and so has a drawing that is opened again.
    let dir = tempfile::tempdir().unwrap();
    let list = json!({"path": dir.path().join("i.csv"), "by": "element", "language": "de"});
    let done = run(&mut session, "list.insulation", list);
    let rows = done.value["rows"].as_array().unwrap();
    assert!(
        rows.len() == 1 && (rows[0]["volume"].as_f64().unwrap() - 0.31165).abs() < 1e-4,
        "{rows:?}"
    );
    assert_eq!(rows[0]["element"], "Dach 1 / 3");
    // What lies outside on the dormer is in that list and not in the weight, and what lies inside is in both.
    for (layers, is_outside) in [
        (
            "ständer 120 C24; dämmung 40 Schüttung; platte 15 OSB/3",
            false,
        ),
        (
            "ständer 120 C24; platte 15 OSB/3; dämmung 40 Schüttung",
            true,
        ),
    ] {
        run(
            &mut session,
            "roof.dormer",
            json!({"dormer": 1, "layers": layers}),
        );
        let list = json!({"path": dir.path().join("o.csv"), "by": "element"});
        let done = run(&mut session, "list.insulation", list);
        assert_eq!(done.value["rows"][0]["element"], "Dach 1 / 3");
        let said = "nicht in den Gewichten der Elementliste, weil es außen auf den Elementen liegt: Schüttung.";
        assert_eq!(said_in(&done, said), is_outside, "{layers}");
        let (_, _, words) = named(&mut session);
        assert_eq!(
            words.contains(" and Schüttung), without"),
            is_outside,
            "{words}"
        );
        run(&mut session, "edit.undo", json!({}));
    }
    let before = listed(&mut session);
    let path = dir.path().join("dormer.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let mut new = real();
    run(&mut new, "file.open", json!({"path": path}));
    assert_eq!(before, listed(&mut new));
    for _ in 0..2 {
        run(&mut session, "edit.undo", json!({}));
    }
    assert_eq!(named(&mut session).0, bare);
}

/// The parts of the first dormer that are in no assembly.
fn loose_parts(session: &Session) -> Vec<u64> {
    let owned = session.assemblies().into_iter();
    let owned: BTreeSet<u64> = owned.flat_map(|own| own.elements).collect();
    let all = session.elements().into_iter();
    let parts = all.filter(|own| own.subgroup == "Gaube 1" && !owned.contains(&own.id));
    parts.map(|own| own.id).collect()
}

// The dormer of 0.31165 m³ again, now with 1000 kg/m³ between its studs, and put into the first element while it stands over
// the third. It is lifted with the first one then: that has all of its weight, and no other one says that it is missing.
#[test]
fn a_dormer_belongs_to_the_element_that_somebody_says() {
    let mut session = real();
    weighs(&mut session, "Schüttung", 1000);
    roof_in_elements(&mut session, 45.0);
    let dormer = json!({"side": 1, "position": 3800, "up": 1500, "window": false,
        "layers": "ständer 120 C24 + Schüttung"});
    run(&mut session, "roof.dormer", dormer);
    // Which elements name it, what each says of it, and what each weighs.
    let told = |session: &mut Session| -> Vec<(String, String, f64)> {
        let (hung, _) = listed(session);
        let own = hung.iter().filter_map(|own| {
            let words = own["without"].as_str().unwrap();
            let (before, said) = words.split_once("dormer 1 (")?;
            let before = before.rsplit([',', ' ']).nth(1).unwrap();
            let said = format!("{before} ({}", said.split_once(')').unwrap().0);
            Some((
                own["element"].as_str().unwrap().to_owned(),
                said,
                own["weight"].as_f64().unwrap(),
            ))
        });
        own.collect()
    };
    let weight = |session: &mut Session, name: &str| {
        let (hung, _) = listed(session);
        let own = hung.iter().find(|own| own["element"] == name).unwrap();
        own["weight"].as_f64().unwrap()
    };
    let first = |session: &Session| {
        let mut all = session.assemblies().into_iter();
        all.find(|own| own.name == "Dach 1 / 1").unwrap().id
    };
    let bare = weight(&mut session, "Dach 1 / 1");
    let [(over, words, _)] = &told(&mut session)[..] else {
        panic!("more than one names it");
    };
    assert_eq!(over, "Dach 1 / 3");
    let kilograms = |words: &str| -> f64 {
        let own = words.split_once("about ").unwrap().1;
        own.split_once(" kg").unwrap().0.parse().unwrap()
    };
    let all = kilograms(words);
    let parts = loose_parts(&session);
    let into = json!({"assembly": first(&session), "elements": &parts[..3]});
    run(&mut session, "assembly.add", into);
    // The rest is named once, and what the first element got is no part of it.
    let some = weight(&mut session, "Dach 1 / 1") - bare;
    let named = told(&mut session);
    assert!(named.len() == 1 && named[0].0 == "Dach 1 / 3", "{named:?}");
    let rest = kilograms(&named[0].1);
    assert!(
        some > 1.0 && (some + rest - all).abs() < 1.2,
        "{some} and {rest} of {all}"
    );
    let into = json!({"assembly": first(&session), "elements": &parts[3..]});
    run(&mut session, "assembly.add", into);
    let is_with = |session: &mut Session, element: &str, over: &str| {
        let named = told(session);
        let (weight, over) = (
            format!("including (about {all} kg "),
            format!(", stands over {over}"),
        );
        let is_said = |own: &str| own.starts_with(&weight) && own.ends_with(&over);
        assert!(
            named.len() == 1 && named[0].0 == element && is_said(&named[0].1),
            "{over}: {named:?}"
        );
        named[0].2
    };
    let own = is_with(&mut session, "Dach 1 / 1", "Dach 1 / 3");
    assert!((own - bare - all).abs() < 1.2, "{own}");

    // It stays there when it is moved, and when the roof is divided anew.
    run(
        &mut session,
        "roof.dormer",
        json!({"dormer": 1, "position": 6800}),
    );
    is_with(&mut session, "Dach 1 / 1", "Dach 1 / 4");
    run(&mut session, "roof.divide", json!({"widest": 1700}));
    is_with(&mut session, "Dach 1 / 1", "Dach 1 / 6");
    // If its element is gone it belongs to none, which is said.
    let done = run(&mut session, "roof.divide", json!({"remove": true}));
    let gone = "Dach 1 / 1 gibt es nicht mehr, darum gehört diese Gaube zu keinem Element mehr: Dach 1, Gaube 1.";
    assert_eq!(
        said(&done).iter().filter(|own| own.contains(gone)).count(),
        1,
        "{:?}",
        said(&done)
    );
    run(&mut session, "roof.divide", json!({}));
    let named = told(&mut session);
    assert!(
        named.len() == 1 && !named[0].1.contains("stands"),
        "{named:?}"
    );
}

// Two floors of 4000 x 3000 with seven battens of 60 x 40 under each, 4000 long: 0.48 - 7 x 0.0096 = 0.4128 m³ lie between
// them, which are 41.3 kg at 100 kg/m³ and as much again at 200. At 101 it is 0.4 kg more, which nobody has to know.
#[test]
fn a_new_weight_on_points_by_hand_is_said() {
    let mut session = real();
    weighs(&mut session, "Schüttung", 100);
    for x in [0, 10_000] {
        let outline = json!([
            [x, 0, 0],
            [x + 4000, 0, 0],
            [x + 4000, 3000, 0],
            [x, 3000, 0]
        ]);
        run(
            &mut session,
            "floor.create",
            json!({"outline": outline, "height": 2500}),
        );
    }
    let filled =
        |floor: u32, fill: &str| json!({"floor": floor, "below": format!("lattung 40 C24{fill}")});
    for floor in [1, 2] {
        run(&mut session, "floor.frame", filled(floor, ""));
    }
    for x in [1250, 11_250] {
        run(
            &mut session,
            "element.lift",
            json!({"point": 1, "at": [x, 750, 2740]}),
        );
    }
    let weights = |session: &mut Session| -> Vec<f64> {
        let (hung, _) = listed(session);
        hung.iter()
            .map(|own| own["weight"].as_f64().unwrap())
            .collect()
    };
    let german = |own: f64| format!("{own:.1}").replace('.', ",");
    // Each change, and which floors are heavier then by what.
    let wool = |density: u32| json!({"name": "Schüttung", "density": density});
    let steps = [
        ("floor.frame", filled(1, " + Schüttung"), vec![1], 41.28),
        ("floor.frame", filled(2, " + Schüttung"), vec![2], 41.28),
        ("material.set", wool(101), vec![], 0.4128),
        ("material.set", wool(201), vec![1, 2], 41.28),
    ];
    let mut before = weights(&mut session);
    for (id, params, heavier, more) in steps {
        let done = run(&mut session, id, params);
        let notes = said(&done).into_iter();
        let notes: Vec<&str> = notes
            .filter(|own| own.contains("Anschlagpunkten von Hand"))
            .collect();
        assert_eq!(
            notes.len(),
            usize::from(!heavier.is_empty()),
            "{id}: {notes:?}"
        );
        let (hung, _) = listed(&mut session);
        let after = weights(&mut session);
        for floor in 1..=2 {
            let name = format!("Decke {floor} (Nr. {floor}) von ");
            let is_named = notes.iter().any(|own| own.contains(&name));
            assert_eq!(is_named, heavier.contains(&floor), "{id}: {notes:?}");
            if !is_named {
                continue;
            }
            let (was, now) = (before[floor - 1], after[floor - 1]);
            assert!((now - was - more).abs() < 0.11, "{was} and {now}");
            let loads = points(&hung[floor - 1]).into_iter().map(|[_, load]| load);
            let load = loads.fold(0.0, f64::max).ceil();
            let pull = pulls(&hung[floor - 1])
                .into_iter()
                .fold(0.0, f64::max)
                .ceil();
            let whole = format!(
                "{name}{} auf {} kg, an einem Punkt jetzt höchstens {load} kg senkrecht und {pull} kg Zug",
                german(was),
                german(now)
            );
            assert!(notes[0].contains(&whole), "{whole}: {notes:?}");
        }
        before = after;
    }
}

// A house of 8000 x 6000 with walls of 120 or more, a floor, a roof of 40 degrees and walls over the gables. The sill and the
// plates of wall 5 lie from y = -55 to 6055, 6110 long: the same on both sides of the ridge at 3000, so the centre is in the
// middle, 3055 from the end that the tape is put on. The points are on studs, 1130 and 4880 from there.
#[test]
fn a_gable_wall_is_measured_from_the_end_of_its_plate() {
    let mut session = real();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
    for (from, to) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        run(
            &mut session,
            "wall.create",
            json!({"start": from, "end": to}),
        );
    }
    let all = |session: &Session| -> Vec<u64> {
        session.elements().into_iter().map(|own| own.id).collect()
    };
    let walls = all(&session);
    run(&mut session, "floor.create", json!({"elements": walls}));
    let walls = all(&session);
    let roof = json!({"elements": walls, "pitch": 40_f64.to_radians()});
    run(&mut session, "roof.create", roof);
    run(&mut session, "wall.above", json!({}));
    // Sheets that end with the wall, so that the weight lies evenly.
    let even = json!({"over_floor": false, "sheet_length": 2500});
    run(&mut session, "wall.frame", even);
    let (_, file) = listed(&mut session);
    let heads: Vec<&str> = file.lines().next().unwrap().split(';').collect();
    let place = |name: &str| heads.iter().position(|head| head.contains(name)).unwrap();
    let line = file.lines().find(|line| line.contains(";Wand 5;")).unwrap();
    let cells: Vec<&str> = line.split(';').collect();
    let own = (
        cells[place("Schwerpunkt ab")],
        cells[place("Anschlagpunkte ab")],
    );
    assert_eq!(own, ("3055", "\"1130"), "{line}");
}

/// Walls that meet at the corners of a house, the third drawn the other way round, with a floor and a roof on them.
fn house(session: &mut Session) {
    let walls = [
        ([0, 0, 0], [8000, 0, 0], "right"),
        ([8000, 0, 0], [8000, 6000, 0], "right"),
        ([0, 6000, 0], [8000, 6000, 0], "left"),
        ([0, 6000, 0], [0, 0, 0], "right"),
    ];
    for (from, to, side) in walls {
        let wall = json!({"start": from, "end": to, "side": side});
        run(session, "wall.create", wall);
    }
    run(session, "wall.divide", json!({"longest": 3000}));
    let all: Vec<u64> = session.elements().into_iter().map(|own| own.id).collect();
    run(session, "floor.create", json!({"elements": all}));
    run(session, "floor.divide", json!({}));
    let roof =
        json!({"elements": all, "pitch": 40_f64.to_radians(), "overhang": 500, "verge": 400});
    run(session, "roof.create", roof);
    run(session, "roof.layers", json!({"build_up": "tiles"}));
    run(session, "roof.divide", json!({}));
}

/// What a sheet has at the rings of lifting points and centres of gravity, which are 1.5 in radius: how many rings there
/// are, and each text whose box comes into one.
fn on_rings(svg: &str) -> (usize, Vec<String>) {
    let number = |tag: &str, name: &str| -> f64 {
        let (_, rest) = tag.split_once(&format!(" {name}=\"")).unwrap();
        rest.split_once('"').unwrap().0.parse().unwrap()
    };
    let ring = |line: &str| {
        let path = line.strip_prefix("<path class=\"VISIBLE\" d=\"M")?;
        let points = path.trim_end_matches("\"/>").split('L').map(|own| {
            let (x, y) = own.split_once(' ').unwrap();
            [x, y].map(|value| value.parse::<f64>().unwrap())
        });
        let points: Vec<[f64; 2]> = points.collect();
        let around = |axis: usize| {
            let own = points.iter().map(|point| point[axis]);
            let (low, high) = own.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            ((high - low - 3.0).abs() < 0.01).then_some((low + high) / 2.0)
        };
        let is_round = points.len() == 25;
        is_round.then_some(())?;
        Some([around(0)?, around(1)?])
    };
    let rings: Vec<[f64; 2]> = svg.lines().filter_map(ring).collect();
    let mut over = Vec::new();
    for text in svg.split("</text>") {
        let Some((_, own)) = text.rsplit_once("<text") else {
            continue;
        };
        let (tag, words) = own.split_once('>').unwrap();
        let [x, y, long] = ["x", "y", "textLength"].map(|name| number(tag, name));
        // Capitals are 0.698 of the size of the typeface high.
        let high = number(tag, "font-size") * 0.698;
        let (low, top) = if tag.contains("rotate(-90") {
            ([x - high, y - long], [x, y])
        } else {
            ([x, y - high], [x + long, y])
        };
        for at in &rings {
            let nearest = [0, 1].map(|axis| at[axis].clamp(low[axis], top[axis]));
            if (nearest[0] - at[0]).hypot(nearest[1] - at[1]) < 1.45 {
                over.push(format!("{words} at {at:?}"));
            }
        }
    }
    (rings.len(), over)
}

// Every element of the house has its sheet, and on none of them stands a text on a ring. Two walls of 8000 in three
// pieces, two of 6000 in two, one wall more that nobody divided, the floor and the roof.
#[test]
fn no_text_stands_on_a_lifting_point() {
    let mut session = real();
    house(&mut session);
    let wall = json!({"start": [0, 9000, 0], "end": [2500, 9000, 0]});
    run(&mut session, "wall.create", wall);
    let hung = listed(&mut session).0;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sheets.svg");
    let ask = json!({"by": "assembly", "path": path, "language": "de"});
    let drawn = run(&mut session, "sheet.plans", ask);
    let plans = drawn.value["plans"].as_array().unwrap().iter();
    let on_sheets: BTreeMap<u64, &str> = plans
        .map(|plan| {
            let number = plan["number"].as_str().unwrap().parse().unwrap();
            (number, plan["name"].as_str().unwrap())
        })
        .collect();
    let in_list = hung.iter().map(|own| own["number"].as_u64().unwrap());
    let in_list: Vec<u64> = in_list.collect();
    let in_order: BTreeSet<u64> = in_list.iter().copied().collect();
    assert_eq!(in_list.len(), in_order.len());
    assert!(in_order.iter().eq(on_sheets.keys()), "{on_sheets:?}");
    let mut rings = 0;
    for file in drawn.value["files"].as_array().unwrap() {
        let file = file.as_str().unwrap();
        let (count, over) = on_rings(&std::fs::read_to_string(file).unwrap());
        rings += count;
        assert!(over.is_empty(), "{file}: {over:?}");
    }
    // Each point and each centre at least once.
    let marks = hung
        .iter()
        .map(|own| own["points"].as_array().unwrap().len() + 1);
    assert!(rings >= marks.sum(), "{rings}");
}

/// Frames of rafters over this outline.
fn rafters_over(session: &mut Session, outline: &[[i32; 2]], shape: &str, pitch: f64) {
    let outline: Vec<[i32; 3]> = outline.iter().map(|[x, y]| [*x, *y, 0]).collect();
    let roof = json!({"outline": outline, "height": 2500, "shape": shape, "pitch": pitch.to_radians(), "measure": "rafter"});
    run(session, "roof.create", roof);
    run(session, "roof.divide", json!({}));
}

/// Walls of 6000 whose upper edge slopes, with and without a level plate under the gable, two that meet askew, and one
/// that ends under a slope.
fn walls_with_sloping_plates(session: &mut Session) {
    let gable = "0: 2500; 3000: 4800; 6000: 2500";
    for (y, heights, level_plate) in [
        (0, gable, true),
        (4000, gable, false),
        (8000, "0: 2500; 6000: 3500", false),
        (12_000, "0: 2500; 3000: 2500; 6000: 3500", false),
    ] {
        let wall =
            json!({"start": [0, y, 0], "end": [6000, y, 0], "height": 2500, "build_up": "outer"});
        let wall = made(&run(session, "wall.create", wall), "wall");
        let edge = json!({"wall": wall, "heights": heights, "level_plate": level_plate});
        run(session, "wall.edit", edge);
    }
    for (from, to) in [
        ([0, 20_000, 0], [6000, 20_000, 0]),
        ([6000, 20_000, 0], [9000, 25_000, 0]),
    ] {
        run(
            session,
            "wall.create",
            json!({"start": from, "end": to, "height": 2500}),
        );
    }
    run(session, "wall.divide", json!({"longest": 3500}));
}

/// The first joist of a floor is cut off askew by hand and notched from below at its head, and so is the first rafter of a
/// roof, notched from above.
fn cut_by_hand(session: &mut Session) {
    let outline = json!([
        [0, -5000, 0],
        [4000, -5000, 0],
        [4000, -1000, 0],
        [0, -1000, 0]
    ]);
    let floor = json!({"outline": outline, "height": 2500, "along": [0, 1, 0]});
    run(session, "floor.create", floor);
    run(session, "floor.divide", json!({}));
    let joist = part_at(session, [(0, 0.0), (2, 2500.0)]);
    let outline = [[0, 0], [6000, 0], [6000, 5000], [0, 5000]];
    rafters_over(session, &outline, "gable", 30.0);
    let rafters = session.elements().into_iter();
    let rafters = rafters
        .filter(|own| own.name == "Sparren")
        .map(|own| own.id);
    let corner = |id: &u64| session.place(*id).unwrap().low[..2].iter().sum::<f64>();
    let rafter = rafters.min_by(|a, b| corner(a).total_cmp(&corner(b)));
    for (timber, point, normal, side) in [
        (joist, [0, -4500, 2500], [0.3, 1.0, 0.0], "bottom"),
        (rafter.unwrap(), [0, 300, 0], [0.2, 1.0, 0.0], "top"),
    ] {
        let place = session.place(timber).unwrap();
        let keep = [0, 1, 2].map(|axis| f64::midpoint(place.low[axis], place.high[axis]));
        let cut = json!({"elements": [timber], "point": point, "normal": normal, "keep": keep});
        run(session, "joint.plane_cut", cut);
        let notch =
            json!({"elements": [timber], "side": side, "at": 0, "length": 900, "depth": 20});
        run(session, "joint.recess", notch);
    }
}

/// The timbers from which an element is measured, as it says: the way each runs, and the corners of its solid that count.
fn measured_timbers(
    session: &Session,
    corners: &BTreeMap<u64, Vec<DVec3>>,
    own: &Value,
) -> Vec<(DVec3, Vec<DVec3>)> {
    let name = own["element"].as_str().unwrap();
    let words = own["notes"].to_string();
    let named = match words.contains("the end of the top plate") {
        true => "Rähm",
        false if words.contains("the end of the bottom plate") => "Schwelle",
        false => "",
    };
    assert_eq!(
        name.starts_with("Wand"),
        !named.is_empty(),
        "{name}: {words}"
    );
    let assembly = session
        .assemblies()
        .into_iter()
        .find(|own| own.name == name);
    let is_in = |id: u64| {
        assembly
            .as_ref()
            .is_none_or(|own| own.elements.contains(&id))
    };
    let timbers = session.elements().into_iter().filter(|own| {
        own.kind == ElementKind::Beam
            && is_in(own.id)
            && own.name.contains(named)
            && !own.name.contains("latte")
    });
    let timbers = timbers.map(|own| {
        let place = session.place(own.id).unwrap();
        let mut corners = corners[&own.id].clone();
        if name.starts_with("Dach") {
            // The tape lies on the rafters.
            let up = DVec3::from_array(place.up);
            let top = corners.iter().map(|at| at.dot(up)).fold(f64::MIN, f64::max);
            corners.retain(|at| at.dot(up) > top - 0.1);
        }
        (DVec3::from_array(place.axis), corners)
    });
    let mut timbers: Vec<_> = timbers.collect();
    if named == "Rähm" {
        let height =
            |own: &(DVec3, Vec<DVec3>)| own.1.iter().map(|at| at.z).fold(f64::MIN, f64::max);
        let top = timbers.iter().map(height).fold(f64::MIN, f64::max);
        timbers.retain(|own| height(own) > top - 1.0);
    }
    timbers
}

// Everything is measured from where a finished timber ends. In a floor and a roof that is a corner of a solid, however the
// timber is cut: at an eave, a valley, a hip, a slanting edge or by hand. Both distances begin at one corner, unless the first
// timber ends further back than another one, as at a valley; then each has its own, and the text says so. Along a wall it is
// the end of the uppermost plate, or of the sill if that one slopes. No timber that is named begins before the start, and
// what is said is the way from there.
shares! { elements_are_measured_from_the_ends_of_their_timbers: ends_1 ends_2 ends_3 ends_4 }

fn elements_are_measured_from_the_ends_of_their_timbers(share: Share) {
    const ANGLE: [[i32; 2]; 6] = [
        [0, 0],
        [14_000, 0],
        [14_000, 8000],
        [7000, 8000],
        [7000, 13_000],
        [0, 13_000],
    ];
    const COURT: [[i32; 2]; 8] = [
        [0, 0],
        [12_000, 0],
        [12_000, 9000],
        [7500, 9000],
        [7500, 5000],
        [4500, 5000],
        [4500, 9000],
        [0, 9000],
    ];
    const ASKEW: [[i32; 2]; 4] = [[0, 0], [9000, 0], [10_000, 7000], [0, 6000]];
    // `Dach 1 / 12` at 50 degrees and `Dach 1 / 11` at 30 were 13 and 42 off.
    const SMALL_ANGLE: [[i32; 2]; 6] = [
        [0, 0],
        [10_000, 0],
        [10_000, 6000],
        [5000, 6000],
        [5000, 10_000],
        [0, 10_000],
    ];
    type Build = fn(&mut Session);
    let cases: [(&str, Build, usize, bool); 11] = [
        ("house", house, 24, false),
        (
            "angle 25",
            |s| rafters_over(s, &ANGLE, "gable", 25.0),
            24,
            true,
        ),
        (
            "angle 60",
            |s| rafters_over(s, &ANGLE, "gable", 60.0),
            24,
            true,
        ),
        (
            "angle hipped",
            |s| rafters_over(s, &ANGLE, "hip", 45.0),
            35,
            true,
        ),
        (
            "small angle hipped",
            |s| rafters_over(s, &SMALL_ANGLE, "hip", 50.0),
            26,
            true,
        ),
        (
            "small angle",
            |s| rafters_over(s, &SMALL_ANGLE, "gable", 30.0),
            19,
            true,
        ),
        ("court", |s| rafters_over(s, &COURT, "hip", 35.0), 34, true),
        ("askew", |s| rafters_over(s, &ASKEW, "hip", 30.0), 18, false),
        (
            "askew floor",
            |s| {
                let outline = json!([[1500, 0, 0], [8000, 0, 0], [9000, 5000, 0], [0, 4000, 0]]);
                run(
                    s,
                    "floor.create",
                    json!({"outline": outline, "height": 2500}),
                );
                run(s, "floor.divide", json!({}));
            },
            4,
            true,
        ),
        ("sloping plates", walls_with_sloping_plates, 12, false),
        ("cut by hand", cut_by_hand, 6, true),
    ];
    let mut wrong = Vec::new();
    for (name, build, least, has_apart) in share.of(cases) {
        let mut session = real();
        build(&mut session);
        let (hung, _) = listed(&mut session);
        assert!(hung.len() >= least, "{name}: {}", hung.len());
        let scene = session.scene();
        let corners = scene.items.iter().map(|item| {
            let ends = item
                .mesh
                .edges
                .iter()
                .flat_map(|line| [line[0], line[line.len() - 1]]);
            let ends = ends.map(|at| item.frame.point_to_world(at));
            (item.id, ends.collect::<Vec<DVec3>>())
        });
        let corners: BTreeMap<u64, Vec<DVec3>> = corners.collect();
        let apart = hung.iter().filter(|own| own.get("second_start").is_some());
        assert_eq!(apart.count() > 0, has_apart, "{name}");
        for own in &hung {
            let element = own["element"].as_str().unwrap();
            let name = format!("{name}, {element}");
            let is_wall = element.starts_with("Wand");
            let timbers = measured_timbers(&session, &corners, own);
            let along = timbers[0].0;
            let ways = if is_wall {
                vec![along]
            } else {
                vec![along.cross(DVec3::Z).normalize(), along]
            };
            let place = |value: &Value| -> DVec3 { serde_json::from_value(value.clone()).unwrap() };
            let first = place(&own["start"]);
            let second = own.get("second_start").map(place);
            for (number, way) in ways.into_iter().enumerate() {
                let start = second.filter(|_| number == 1).unwrap_or(first);
                // It leads from the start to the centre.
                let way = way * (place(&own["centre"]) - start).dot(way).signum();
                let own_corners = || timbers.iter().flat_map(|(_, corners)| corners);
                let away = own_corners().map(|at| {
                    if is_wall {
                        (*at - start).dot(way).abs()
                    } else {
                        at.distance(start)
                    }
                });
                let away = away.fold(f64::MAX, f64::min);
                if away > 0.1 {
                    wrong.push(format!("{name}: {start} is {away} from the next corner"));
                }
                let before = own_corners()
                    .map(|at| (*at - start).dot(way))
                    .fold(f64::MAX, f64::min);
                if before < -0.1 {
                    wrong.push(format!("{name}: a timber begins {before} before {start}"));
                }
                let points = own["points"].as_array().unwrap().iter();
                let said = points.map(|point| (&point["at"], &point["from_start"]));
                for (at, said) in said.chain([(&own["centre"], &own["centre_from_start"])]) {
                    let real = (place(at) - start).dot(way);
                    let said = said[number].as_f64().unwrap();
                    if (real - said).abs() > 0.2 {
                        wrong.push(format!("{name}: {real} and not {said}"));
                    }
                }
            }
            let words = own["notes"].to_string();
            let says_two =
                words.contains("from the first timber") || words.contains("of the first rafter");
            if second.is_some() != says_two {
                wrong.push(format!("{name}: {words}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// What an element may weigh is what the list and the sheet show, with the insulation in it and by the materials of the drawing.
// Without it the elements of the roof weigh up to 408 kg, those of the wall 12 000 / 3 long 341, those of the floor 285.
#[test]
fn no_element_weighs_more_than_allowed() {
    let outline = json!([[0, 0, 0], [5000, 0, 0], [5000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 3000, "pitch": 30_f64.to_radians(), "measure": "rafter"});
    let wall = json!({"start": [0, 0, 0], "end": [12_000, 0, 0], "height": 2500,
        "layers": "ständer 160 C24 + Schüttung; platte 15 OSB/3; folie 2 Schwerfolie; platte 12.5 Gipskarton"});
    let floor = json!({"outline": outline, "height": 2500});
    let insulated = ("roof.layers", json!({"build_up": "insulated"}));
    let filled = ("floor.frame", json!({"between": "dämmung 160 Schüttung"}));
    let cases = [
        ("roof.create", &roof, Some(insulated), "roof.divide", 410.0),
        ("wall.create", &wall, None, "wall.divide", 600.0),
        ("floor.create", &floor, Some(filled), "floor.divide", 500.0),
    ];
    for (create, values, more, divide, heaviest) in cases {
        let mut session = real();
        for (name, density) in [("Schüttung", 180), ("Schwerfolie", 1500)] {
            let own = json!({"name": name, "density": density});
            run(&mut session, "material.set", own);
        }
        run(&mut session, create, values.clone());
        if let Some((id, values)) = more {
            run(&mut session, id, values);
        }
        let done = run(&mut session, divide, json!({"heaviest": heaviest}));
        assert!(!said_in(&done, "mehr als erlaubt"), "{divide}: {done:?}");
        let (hung, file) = listed(&mut session);
        let weights = hung.iter().map(|own| own["weight"].as_f64().unwrap());
        let most = weights.fold(0.0, f64::max);
        assert!(most <= heaviest, "{divide}: {most}");
        assert!(most > heaviest * 0.6, "{divide}: {most}");
        assert!(!file.contains("mehr als die erlaubten"), "{file}");

        // What cannot get lighter is named with the weight that the list has, or a little more.
        let done = run(&mut session, divide, json!({"heaviest": 60}));
        assert!(said_in(&done, "mehr als erlaubt"), "{divide}: {done:?}");
        let (hung, file) = listed(&mut session);
        assert!(file.contains("mehr als die erlaubten 60 kg"), "{file}");
        // The note begins with the first one.
        let first = &hung[0];
        let name = first["element"].as_str().unwrap();
        let note = said(&done)
            .into_iter()
            .find(|own| own.starts_with(name) && own.contains(" kg, das ist mehr"));
        let note = note.unwrap_or_else(|| panic!("{name}: {:?}", said(&done)));
        let before = note.split(" kg").next().unwrap();
        let named: f64 = before.rsplit(' ').next().unwrap().parse().unwrap();
        let exact = first["weight"].as_f64().unwrap();
        assert!(
            (-0.5..exact * 0.03).contains(&(named - exact)),
            "{note}: {exact}"
        );
    }
}

// At the corner of a hip the jack rafters get short, and one of them ends below the centre of gravity. The points lie nearer
// then, and not as a rectangle, but they hold.
#[test]
fn elements_at_the_corner_of_a_hip_hang_too() {
    let mut session = real();
    let outline = json!([[0, 0, 0], [10_000, 0, 0], [10_000, 8000, 0], [0, 8000, 0]]);
    let roof = json!({"outline": outline, "height": 3000, "pitch": 40_f64.to_radians(), "measure": "rafter",
        "shape": "hip"});
    run(&mut session, "roof.create", roof);
    run(
        &mut session,
        "roof.layers",
        json!({"build_up": "insulated"}),
    );
    run(&mut session, "roof.divide", json!({}));
    let (hung, _) = listed(&mut session);
    assert_eq!(hung.len(), 22);
    let bare: Vec<String> = (hung.iter())
        .filter(|own| own["points"].as_array().unwrap().len() != 4)
        .map(|own| format!("{} {}", own["element"], own["notes"]))
        .collect();
    assert!(bare.is_empty(), "{bare:#?}");
}

// The ends of a small hip roof have a few short jack rafters each, between which nothing holds. The list does not leave the cell
// empty there.
#[test]
fn the_list_says_why_there_are_no_points() {
    let mut session = real();
    let outline = [[0, 0], [3000, 0], [3000, 2400], [0, 2400]];
    rafters_over(&mut session, &outline, "hip", 40.0);
    let (hung, file) = listed(&mut session);
    let mut lines = file.lines();
    let heads = lines.next().unwrap().split(';');
    let mut heads = heads.enumerate();
    let place = heads
        .find(|(_, head)| head.contains("Anschlagpunkte ab"))
        .unwrap()
        .0;
    let mut bare = 0;
    for (own, line) in hung.iter().zip(lines) {
        let cell = line.split(';').nth(place).unwrap();
        let has_none = own["points"].as_array().unwrap().is_empty();
        assert_eq!(
            cell.trim_start_matches('"').starts_with("keine: "),
            has_none,
            "{line}"
        );
        bare += usize::from(has_none);
    }
    assert!(bare > 0, "{file}");
}

// What an element weighs is kept as long as nothing in it changes. Each of these steps shows in the list, in the end it is the
// one of a program that opens the drawing for the first time, and undo brings the first one back.
#[test]
fn kept_weights_follow_every_change() {
    let mut session = real();
    let wool = json!({"name": "Mineralwolle", "density": 30});
    run(&mut session, "material.set", wool);
    let outline = json!([[0, 0, 0], [5000, 0, 0], [5000, 4000, 0], [0, 4000, 0]]);
    let roof = json!({"outline": outline, "height": 3000, "pitch": 40_f64.to_radians(), "measure": "rafter",
        "shape": "hip"});
    run(&mut session, "roof.create", roof);
    let layers = json!({"build_up": "insulated"});
    run(&mut session, "roof.layers", layers);
    run(&mut session, "roof.divide", json!({}));
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2500,
        "layers": "ständer 160 C24 + Mineralwolle; platte 15 OSB/3"});
    run(&mut session, "wall.create", wall);
    let of_roof = |name: &str| {
        let mut own = session.elements().into_iter();
        own.find(|own| own.name == name).unwrap().id
    };
    let [rafter, hip] = ["Sparren", "Gratsparren"].map(of_roof);
    let stud = part_at(&session, [(0, 1220.0), (2, 60.0)]);
    let steps = [
        (
            "roof.layers",
            json!({"between": "dämmung 180 Mineralwolle"}),
        ),
        (
            "material.set",
            json!({"name": "Mineralwolle", "density": 60}),
        ),
        ("material.set", json!({"name": "OSB/3", "density": 700})),
        (
            "edit.attributes",
            json!({"elements": [stud], "material": "Eiche"}),
        ),
        (
            "joint.recess",
            json!({"elements": [rafter], "side": "top", "at": 1500, "length": 200, "depth": 60}),
        ),
        // It belongs to no element, but it stands in the insulation of two.
        (
            "joint.recess",
            json!({"elements": [hip], "side": "top", "at": 1500, "length": 800, "depth": 100}),
        ),
        ("element.lift", json!({"at": [625, 0, 2500], "point": 1})),
        ("windows.create", json!({"at": [2000, 0, 1500]})),
    ];
    let first = listed(&mut session);
    let (count, mut before) = (steps.len(), first.clone());
    for (id, values) in steps {
        run(&mut session, id, values.clone());
        let now = listed(&mut session);
        assert_ne!(now, before, "{id} {values} changes nothing");
        before = now;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kept.frato");
    run(&mut session, "file.save", json!({"path": path}));
    let mut new = real();
    run(&mut new, "file.open", json!({"path": path}));
    assert_eq!(before, listed(&mut new));
    for _ in 0..count {
        run(&mut session, "edit.undo", json!({}));
    }
    assert_eq!(listed(&mut session), first);
}

// A gable roof of 10 000 x 8000 under 30 degrees with 400 of verge and tiles, a window in front and one behind, that
// version 0.2.0 took apart by 2450 and 900 kg: at the same places on both sides, so nothing had room between 2702.9 and
// 8062.9. This version finds joints there. A rafter with its counter batten weighs 5196.15 x 200 x 80 and 5210.59 x 50 x 30
// at 420 kg/m³, 38.2 kg, and the rest of the layers 67.48 kg on 1000 along the eaves (`elements.md`, section 3): the first
// element has three rafters on 1571.4, 220.6 kg, the second one three on 1531.4, 217.9 kg. The third weighed 682.7 kg then.
#[test]
fn an_older_roof_has_the_elements_of_its_timbers_until_it_changes() {
    let mut session = real();
    let path = "tests/made_frato/elements_0_2_0.frato";
    run(&mut session, "file.open", json!({"path": path}));
    let slings = |along: [f64; 2]| [along[0], along[0], along[1], along[1]].to_vec();
    let front = [
        (220.6, slings([-360.0, 1131.4])),
        (217.9, slings([1211.4, 2662.9])),
        (682.7, slings([3468.6, 7297.1])),
        (310.5, slings([8828.6, 9594.3])),
    ];
    let behind = front.iter().rev().map(|(weight, slings)| {
        let slings = slings.iter().rev().copied();
        (*weight, slings.collect::<Vec<f64>>())
    });
    let expected: Vec<(f64, Vec<f64>)> = front.iter().cloned().chain(behind).collect();
    let hung = |session: &mut Session| -> Vec<(f64, Vec<f64>)> {
        let own = listed(session).0;
        let own = own.iter().map(|own| {
            let places = own["points"].as_array().unwrap().iter();
            let places = places.map(|own| own["at"][0].as_f64().unwrap());
            (own["weight"].as_f64().unwrap(), places.collect())
        });
        own.collect()
    };
    // The assemblies come from the file: what the older version put into each element.
    let belongs = |session: &Session| {
        let roof = &session.constructions()[0].params["apart"];
        let apart = roof.as_array().unwrap().iter().map(|own| {
            let mut parts: Vec<u64> = serde_json::from_value(own["elements"].clone()).unwrap();
            parts.sort_unstable();
            (own["name"].as_str().unwrap().to_owned(), parts)
        });
        let assemblies = session.assemblies().into_iter().map(|own| {
            let mut parts = own.elements;
            parts.sort_unstable();
            (own.name, parts)
        });
        let sorted = |mut all: Vec<(String, Vec<u64>)>| {
            all.sort();
            all
        };
        let (apart, assemblies) = (sorted(apart.collect()), sorted(assemblies.collect()));
        assert_eq!(apart, assemblies);
        apart.len()
    };
    assert_eq!(belongs(&session), 8);
    assert_eq!(hung(&mut session), expected);

    // Another name leaves them, and so do another way through a file and a wall beside it.
    let dir = tempfile::tempdir().unwrap();
    let path = json!({"path": dir.path().join("again.frato")});
    run(&mut session, "roof.edit", json!({"name": "Haus"}));
    run(&mut session, "file.save", path.clone());
    run(&mut session, "file.new", json!({"discard": true}));
    run(&mut session, "file.open", path);
    let wall = json!({"start": [0, 20_000, 0], "end": [4000, 20_000, 0]});
    run(&mut session, "wall.create", wall);
    let roof = |all: Vec<(f64, Vec<f64>)>| all[all.len() - 8..].to_vec();
    assert_eq!(roof(hung(&mut session)), expected);

    // With a change of the roof it is divided anew, and that is said.
    let done = run(&mut session, "roof.edit", json!({"verge": 410}));
    assert!(said_in(&done, "früheren Version"), "{:?}", said(&done));
    assert!(belongs(&session) > 8);
    let done = run(&mut session, "roof.edit", json!({"verge": 420}));
    assert!(!said_in(&done, "Version"), "{:?}", said(&done));
}

// Walls and floors that nobody divided are in the list and on the load plan, so the sheet that goes with them has the same
// points and loads. Five studs of 2320 and three plates of 2500 are 19.1 m of 160 x 60, at 420 kg/m³ 77.0112 kg. The points are over the
// second and the fourth stud, at 625 and 1875, half of it at each: 38.5. Slings that differ by 10 lean it by 10 / 1250 = 0.46 degrees; the centre,
// 1116 below the points, goes 8.9 aside and 0.6 kg to one point: 39.1, up to the next whole one 40, and 39.1 / sin 60 = 45.
#[test]
fn the_sheet_of_an_undivided_element_has_the_points_of_the_list() {
    let mut wall = real();
    let line =
        json!({"start": [0, 0, 0], "end": [2500, 0, 0], "height": 2500, "build_up": "frame"});
    run(&mut wall, "wall.create", line);
    let mut floor = real();
    let outline = json!([[0, 0, 0], [2400, 0, 0], [2400, 2400, 0], [0, 2400, 0]]);
    let flat = json!({"outline": outline, "height": 2300});
    run(&mut floor, "floor.create", flat);
    let up = |own: &Value| own.as_f64().unwrap().ceil();
    for (session, count) in [(&mut wall, 2), (&mut floor, 4)] {
        let own = listed(session).0.remove(0);
        let drawn = sheet(session, "assembly");
        let points = own["points"].as_array().unwrap();
        assert_eq!(points.len(), count, "{own}");
        for (number, point) in (1..).zip(points) {
            let [load, pull] = ["weight", "pull"].map(|name| up(&point[name]));
            let text = format!(">{number}: {load} kg, Zug {pull} kg<");
            assert!(drawn.contains(&text), "{text} in {own}");
        }
        assert!(drawn.contains(&format!(">S {} kg<", up(&own["weight"]))));
        assert!(drawn.contains("Experimentell"));
        // Nobody said that it is carried: the plan of the construction has the weight alone.
        assert!(!sheet(session, "construction").contains("Zug"));
    }
    let own = listed(&mut wall).0.remove(0);
    let places: Vec<f64> = points(&own).iter().map(|own| own[0]).collect();
    assert_eq!(places, [625.0, 1875.0]);
    assert!(sheet(&mut wall, "assembly").contains(">1: 40 kg, Zug 45 kg<"));
}
