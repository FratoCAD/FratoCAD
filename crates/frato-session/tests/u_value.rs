//! The U-value of walls and floors from their layers. The numbers are worked out by hand in
//! `docs/specs/u-value.md`, section 6, or beside the case.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
mod common;

use common::{Fake, fingerprint, run, run_err};
use frato_command::{CommandHost, Outcome};
use frato_session::Session;
use serde_json::{Value, json};

fn wall(session: &mut Session, more: Value) {
    let mut params = json!({"start": [0, 0, 0], "end": [5000, 0, 0], "height": 2500});
    let more = more.as_object().unwrap().clone();
    params.as_object_mut().unwrap().extend(more);
    run(session, "wall.create", params);
}

fn one(outcome: &Outcome) -> &Value {
    let all = outcome.value["constructions"].as_array().unwrap();
    assert_eq!(all.len(), 1);
    &all[0]
}

fn assert_near(value: &Value, wanted: f64, what: &str) {
    let got = value.as_f64().unwrap_or(f64::NAN);
    assert!((got - wanted).abs() < 6e-4, "{what}: {value} for {wanted}");
}

#[test]
fn a_wall_has_the_u_value_of_its_layers() {
    let (mut s, _) = Fake::session();
    let group = "Mineralwolle 035";
    for (layers, towards, wanted, left_out) in [
        // As worked out in the specification.
        (
            format!("platte 15 OSB/3; ständer 160 C24 + {group}; platte 15 Gipsfaserplatte; konterlattung 40 C24"),
            None,
            Some(0.243),
            1,
        ),
        // Without battens the wind reaches the board, so 0.04 instead of 0.13 outside: 0.3323 without the studs,
        // R' = 1/(0.096/1.5631 + 0.904/4.9037) = 4.0688, R'' = 4.0487 - 0.09.
        (
            format!("platte 15 OSB/3; ständer 160 C24 + {group}; platte 15 Gipsfaserplatte"),
            None,
            Some(0.2491),
            0,
        ),
        // The same from both sides is a wall between rooms: 0.26 + 2 · 0.0391 without the studs 60 at 625.
        // R' = 1/(0.096/(0.3381 + 0.9231) + 0.904/(0.3381 + 3.0)) = 2.8824, 1/(0.096/0.9231 + 0.904/3) = 2.4670,
        // R'' = 2.8052.
        (
            "platte 12.5 Gipsfaserplatte; ständer 120 C24 + Mineralwolle; platte 12.5 Gipsfaserplatte".to_owned(),
            None,
            Some(0.3516),
            0,
        ),
        // To the outside, if somebody wants it so: 0.2481 without the studs, R' = 2.7756, R'' = 2.7152.
        (
            "platte 12.5 Gipsfaserplatte; ständer 120 C24 + Mineralwolle; platte 12.5 Gipsfaserplatte".to_owned(),
            Some("outside"),
            Some(0.3642),
            0,
        ),
        // Nobody said what is between the studs, or the material has no value.
        ("platte 15 OSB/3; ständer 160 C24".to_owned(), None, None, 0),
        ("platte 15 Probefaser; ständer 160 C24 + Zellulose".to_owned(), None, None, 0),
    ] {
        wall(&mut s, json!({ "layers": layers }));
        let mut params = json!({});
        if let Some(towards) = towards {
            params["towards"] = json!(towards);
        }
        let before = fingerprint(&s);
        let outcome = run(&mut s, "list.u_value", params);
        assert_eq!(fingerprint(&s), before, "it only looks");
        let found = one(&outcome);
        match wanted {
            Some(u) => {
                assert_near(&found["u_value"], u, &layers);
                // Plates and lintels make it worse.
                let built = &found["as_built"];
                assert!(built["u_value"].as_f64() > found["u_value"].as_f64(), "{found}");
                let share = built["timber_share"].as_f64().unwrap();
                assert!((0.1..0.25).contains(&share), "{share}");
            }
            None => assert!(found.get("u_value").is_none(), "{found}"),
        }
        let out = found["left_out"].as_array().map_or(0, Vec::len);
        assert_eq!(out, left_out, "{layers}");
        // The text goes back into the command as it came out.
        let view = &s.constructions()[0].params["walls"][0];
        assert_eq!(view["build_up"], json!(layers));
        if towards.is_none() {
            assert_eq!(view["heat"]["u_value"], found["as_built"]["u_value"]);
        }
        run(&mut s, "wall.delete", json!({"wall": found["wall"]}));
    }
}

#[test]
fn all_timber_belongs_to_the_length_between_the_built_ends() {
    let (mut s, _) = Fake::session();
    let layers = "studs 200 C24 + Vollziegel Altbau";
    wall(
        &mut s,
        json!({"end":[3000,0,0],"height":2400,"layers":layers}),
    );
    let check = |s: &mut Session, id: u32, length: f64, studs: f64, u: f64| {
        let result = run(s, "list.u_value", json!({"wall":id}));
        let built = &one(&result)["as_built"];
        // Three plates, two ends, the grid at 625 and one extra stud at each corner.
        let share = (180.0 * length + studs * 60.0 * 2220.0) / (length * 2400.0);
        assert!((built["timber_share"].as_f64().unwrap() - share).abs() < 1e-8);
        // Mean of the two resistance limits with lambda 0.13 and 0.76, surfaces 0.13 + 0.04.
        assert_near(&built["u_value"], u, "all timber");
    };
    check(&mut s, 1, 3000., 6., 2.032265);
    let copy = json!({"elements":[7],"by":[200,0,0]});
    run(&mut s, "modify.copy", copy);
    run(&mut s, "edit.delete", json!({"elements":[7]}));
    check(&mut s, 1, 3000., 6., 2.032265);
    run(&mut s, "edit.undo", json!({}));
    run(&mut s, "edit.undo", json!({}));
    // One 60 x 2220 stud less: f=.1675, R'=1/(f/1.70846+(1-f)/.43316),
    // R''=.17+.2/(.13f+.76(1-f)), U=2/(R'+R'').
    run(&mut s, "edit.delete", json!({"elements":[6]}));
    check(&mut s, 1, 3000., 5., 2.060487);
    assert_near(
        &s.constructions()[0].params["walls"][0]["heat"]["u_value"],
        2.060487,
        "window",
    );
    run(&mut s, "edit.undo", json!({}));
    for (start, end) in [([3000, 0, 0], [3000, 2000, 0]), ([0, 2000, 0], [0, 0, 0])] {
        wall(
            &mut s,
            json!({"start":start,"end":end,"height":2400,"layers":"panel 200 Vollziegel Altbau"}),
        );
    }
    check(&mut s, 1, 3400., 8., 2.002199);
    run(&mut s, "edit.undo", json!({}));
    check(&mut s, 1, 3200., 7., 2.016316);
    run(&mut s, "edit.redo", json!({}));
    // Same plate length standing free: five studs on the grid, no corner studs.
    wall(
        &mut s,
        json!({"start":[-200,-4000,0],"end":[3200,-4000,0],"height":2400,"layers":layers}),
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("corners.frato");
    run(&mut s, "file.save", json!({"path":path}));
    let (mut opened, _) = Fake::session();
    run(&mut opened, "file.open", json!({"path":path}));
    check(&mut opened, 1, 3400., 8., 2.002199);
    check(&mut opened, 4, 3400., 7., 2.027267);
}

#[test]
fn the_grid_cannot_supply_a_missing_wall_loss() {
    let (mut s, _) = Fake::session();
    for (name, kind, density, lambda) in [
        ("ProbeT", "solid", 400, 1.05),
        ("Wool", "mineral", 40, 0.035),
    ] {
        run(
            &mut s,
            "material.set",
            json!({"name":name, "kind":kind, "density":density, "heat_capacity":900, "lambda":lambda}),
        );
    }
    let outline = |z| [[0, 0, z], [5000, 0, z], [5000, 4000, z], [0, 4000, z]];
    let corners = outline(0);
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        wall(
            &mut s,
            json!({"start":a,"end":b,"storey":"EG","layers":"studs 160 ProbeT + Wool"}),
        );
    }
    for (id, z) in [(1, -180), (2, 2500)] {
        run(
            &mut s,
            "floor.create",
            json!({"outline":outline(z),"height":z,"measure":"bottom","joist_height":180,"above":"none","along":[0,1,0],"lift_above":false}),
        );
        run(&mut s, "envelope.set", json!({"floor":id,"u_value":"1"}));
    }
    run(
        &mut s,
        "energy.set",
        json!({"thermal_bridges":"0","volume":"100","outside":"-10"}),
    );
    // R'=1/(f/(.17+.16/1.05)+(1-f)/(.17+.16/.035)), R''=.17+.16/(.035+1.015f).
    // At f=60/625 their ratio is 1.4856. Three plates plus 11,9,10,8 studs of
    // 2.32 m on 5.32,4.16,5.16,4 m give 1.509,1.507,1.511,1.510: all over 1.5.
    let answer = run(&mut s, "list.u_value", json!({"wall":1}));
    assert_near(&one(&answer)["u_value"], 0.583872, "grid");
    assert!(one(&answer)["as_built"]["timber_share"].is_number());
    assert!(one(&answer)["as_built"]["u_value"].is_null());
    assert!(s.constructions()[0].params["walls"][0]["heat"]["u_value"].is_null());
    let energy = run(&mut s, "list.energy", json!({})).value;
    // Not (48.2 x .583872 + 20 x 1.6 + 19) x 30/1000 = 2.37 kW.
    assert_eq!(energy["missing"]["u_value"].as_array().unwrap().len(), 4);
    assert!(energy["states"][0]["load_kw"].is_null());

    // At lambda .13 and with one stud less in wall 1, the same method gives
    // H_T = 13.3(.303225+.304905) + 10.8(.311402+.306693) + 20(1+.6).
    run(
        &mut s,
        "material.set",
        json!({"name":"ProbeT","kind":"solid","density":400,"heat_capacity":900,"lambda":0.13}),
    );
    run(&mut s, "edit.delete", json!({"elements":[9]}));
    let state = &run(&mut s, "list.energy", json!({})).value["states"][0];
    assert_near(&state["h_t"], 46.76355, "transmission");
    assert_near(&state["load_kw"], (46.76355 + 19.0) * 0.030, "load");
}

#[test]
fn only_air_outside_of_what_carries_a_wall_is_ventilated() {
    let (mut s, _) = Fake::session();
    let lined = "platte 12.5 Gipskartonplatte; lattung 40 C24; platte 120 Massivholzplatte; dämmung 140 Holzfaserplatte";
    let wool = "ständer 160 C24 + Mineralwolle 035";
    for (layers, wanted, left_out) in [
        // Battens 60 at 500 with 40 of still air inside. Without them 0.05 + 0.9231 + 2.8 and twice 0.13 are 4.0331.
        // R' = 1/(0.12/4.3408 + 0.88/4.2131) = 4.2280; the layer 1/(0.12/0.3077 + 0.88/0.18) = 0.1894, R'' = 4.2225.
        (format!("{lined}; konterlattung 40 C24"), 0.2367, 1),
        // Without battens outside there is wind, 0.04: R' = 1/(0.12/4.2508 + 0.88/4.1231) = 4.1380, R'' = 4.1325.
        (lined.to_owned(), 0.2418, 0),
        // The battens inside are filled, those outside are open: no wall between rooms. Battens 60 at 500 lying,
        // studs 60 at 625: timber 0.3077 and 1.2308, beside it 1.1429 and 4.5714, 0.26 without both. Four ways through:
        // R' = 5.1881; the layers 1/(0.12/0.3077 + 0.88/1.1429) = 0.8621 and 3.6265, R'' = 4.7485.
        (
            format!("lattung 40 C24 + Mineralwolle 035; {wool}; lattung 40 C24"),
            0.2013,
            1,
        ),
    ] {
        wall(&mut s, json!({ "layers": layers }));
        let outcome = run(&mut s, "list.u_value", json!({}));
        let found = one(&outcome);
        assert_near(&found["u_value"], wanted, &layers);
        let out = found["left_out"].as_array().map_or(0, Vec::len);
        assert_eq!(out, left_out, "{layers}");
        run(&mut s, "wall.delete", json!({"wall": found["wall"]}));
    }
}

#[test]
fn what_is_missing_for_a_u_value_is_named_and_can_be_added() {
    let (mut s, _) = Fake::session();
    wall(
        &mut s,
        json!({"layers": "platte 20 Probefaser; folie 0.2 Dampfbremse; ständer 160 C24 + Zellulose"}),
    );
    let outcome = run(&mut s, "list.u_value", json!({"wall": 1}));
    assert_eq!(one(&outcome)["missing_lambda"], json!(["Probefaser"]));
    assert!(outcome.notes[0].de.contains("Probefaser"), "{outcome:?}");
    let last = outcome.notes.last().unwrap();
    assert!(last.de.contains("kein Nachweis"));
    run(
        &mut s,
        "material.set",
        json!({"name": "Probefaser", "density": 70, "lambda": 0.045, "mu": "1/2"}),
    );
    let outcome = run(&mut s, "list.u_value", json!({"wall": 1}));
    let found = one(&outcome);
    assert!(found["u_value"].is_f64(), "{found}");
    // 0.02 to 0.04 m, the foil 2 m, 0.16 m of cellulose with µ 3.
    assert_near(&found["sd_m"][0], 2.50, "moist");
    assert_near(&found["sd_m"][1], 2.52, "dry");
}

#[test]
fn a_floor_is_worked_out_with_what_lies_between_its_joists() {
    let (mut s, _) = Fake::session();
    let outline = json!([
        [0, 0, 2500],
        [4000, 0, 2500],
        [4000, 5000, 2500],
        [0, 5000, 2500]
    ]);
    run(
        &mut s,
        "floor.create",
        json!({"outline": outline, "language": "de"}),
    );
    // Joists that one sees do not count: 0.022/0.13 and twice 0.10 for the sheet on them are 0.3692.
    let outcome = run(&mut s, "list.u_value", json!({}));
    assert_near(&one(&outcome)["u_value"], 2.7083, "sheet on open joists");
    let said = &outcome.notes[0].de;
    assert!(said.contains("ohne die Balkenlage, weil nichts"), "{said}");
    run(
        &mut s,
        "floor.frame",
        json!({"below": "lattung 30; platte 12.5 Gipsplatte", "between": "dämmung 100 Mineralwolle 035"}),
    );
    // Joists 80 x 240 at 625, battens 60 at 500; 140 mm of air stay above the wool. Four ways through as in
    // the specification: R' = 3.3956, R'' = 2.8854. Downwards to the outside with other air and surfaces:
    // R' = 3.4844, R'' = 2.9946.
    for (params, u) in [
        (json!({}), 0.3184),
        (json!({"flow": "down", "towards": "outside"}), 0.3087),
    ] {
        let outcome = run(&mut s, "list.u_value", params);
        assert_near(&one(&outcome)["u_value"], u, "floor");
    }
    // Lower joists do not make it thinner without a word.
    let refused = run_err(&mut s, "floor.frame", json!({"joist_height": 80}));
    let said = format!("{refused:?}");
    assert!(
        said.contains("100 mm") && said.contains("dämmung 80"),
        "{said}"
    );
    // What it names fits into joists that are no whole number high.
    let refused = run_err(&mut s, "floor.frame", json!({"joist_height": 79.6}));
    let said = format!("{refused:?}");
    assert!(
        said.contains("79,6 mm") && said.contains("dämmung 79 "),
        "{said}"
    );
    for between in ["dämmung 300 Mineralwolle", "platte 12 OSB", "ständer 100"] {
        let refused = s.execute("floor.frame", &json!({ "between": between }));
        assert!(refused.is_err(), "{between}");
    }
    assert_eq!(
        s.constructions()[0].params["layers_between"],
        json!("dämmung 100 Mineralwolle 035")
    );
    // Named air and what is left above it are one layer of 240 with 0.16: R' = 0.8198, R'' = 0.7665.
    run(&mut s, "floor.frame", json!({"between": "luft 40 Luft"}));
    let outcome = run(&mut s, "list.u_value", json!({}));
    assert_near(&one(&outcome)["u_value"], 1.2608, "only air");
}

#[test]
fn a_roof_has_a_u_value_as_soon_as_it_has_layers() {
    let (mut s, _) = Fake::session();
    let outline = json!([
        [0, 0, 2500],
        [10_000, 0, 2500],
        [10_000, 8000, 2500],
        [0, 8000, 2500]
    ]);
    run(
        &mut s,
        "roof.create",
        json!({"outline": outline, "pitch": 30_f64.to_radians(), "language": "de"}),
    );
    let refused = run_err(&mut s, "list.u_value", json!({"roof": 1}));
    assert!(format!("{refused:?}").contains("Schichten"), "{refused:?}");
    // Rafters 80 x 200 at 800, worked out in the specification. The third has the gap above the wool closed:
    // 0.16 for 40 mm of air. Nothing is left out but what lies on the counter battens. In the fourth 40 are left above
    // the air, so all of it is open: R' = 2.9583, R'' = 2.8640. Towards a room all air is still and nothing is
    // left out, with counter battens 50 at 800 and battens 50 at 335: R' = 4.6185, R'' = 4.3639.
    let wool = json!({"between": "dämmung 160 Mineralwolle"});
    for (params, towards, u, left_out) in [
        (json!({"build_up": "insulated"}), "outside", 0.2105, 2),
        (wool.clone(), "outside", 0.2680, 4),
        (
            json!({"between": "dämmung 160 Mineralwolle; luft 40 Luft"}),
            "outside",
            0.2417,
            2,
        ),
        (
            json!({"between": "dämmung 120 Mineralwolle; luft 40 Luft"}),
            "outside",
            0.3435,
            4,
        ),
        (wool, "room", 0.2227, 0),
    ] {
        run(&mut s, "roof.layers", params.clone());
        let asked = json!({"roof": 1, "towards": towards});
        let outcome = run(&mut s, "list.u_value", asked);
        let found = one(&outcome);
        assert_near(&found["u_value"], u, &params.to_string());
        let out = found["left_out"].as_array().map_or(0, Vec::len);
        assert_eq!(out, left_out, "{params}");
        assert!(found["sd_m"].is_array(), "the foils are known: {found}");
        if towards == "outside" {
            assert_eq!(
                s.constructions()[0].params["heat"]["u_value"],
                found["u_value"]
            );
        }
    }
    run(&mut s, "roof.frame", json!({"roof":1,"timbers":false}));
    let refused = run_err(&mut s, "list.u_value", json!({"roof":1}));
    assert!(format!("{refused:?}").contains("Schichten"));
    let disabled = &s.constructions()[0].params["heat"];
    assert!(disabled["u_value"].is_null());
    assert!(
        disabled["said"]["en"]
            .as_str()
            .unwrap()
            .contains("no U-value")
    );
    run(&mut s, "edit.undo", json!({}));
    assert_near(
        &s.constructions()[0].params["heat"]["u_value"],
        0.2680, // Last recipe: 160 wool, now towards outside again.
        "framed again",
    );
}

/// Roof, cheeks and front of a dormer have U-values of their own, worked out in the specification. The rafters of the
/// dormer are 160 high, so 160 of the 200 of wool lie between them and not 200 as in the roof.
#[test]
fn a_dormer_has_the_u_values_of_its_roof_its_cheeks_and_its_front() {
    let (mut s, _) = Fake::session();
    let outline = json!([
        [0, 0, 2500],
        [10_000, 0, 2500],
        [10_000, 8000, 2500],
        [0, 8000, 2500]
    ]);
    let roof = json!({"outline": outline, "pitch": 45_f64.to_radians(), "language": "de"});
    run(&mut s, "roof.create", roof);
    let dormer = json!({"side": 1, "pitch": 15_f64.to_radians()});
    run(&mut s, "roof.dormer", dormer);
    let said = |outcome: &Outcome, part: &str| outcome.notes.iter().any(|n| n.de.contains(part));

    // Bare studs, and a roof without layers: nothing is left out without a word.
    let outcome = run(&mut s, "list.u_value", json!({"roof": 1}));
    for part in [
        "Dach 1, Gaube 1, Wangen: Kein U-Wert",
        "Dach 1, Gaube 1, Front: Kein U-Wert",
        "Dach 1 hat keine Schichten",
    ] {
        assert!(said(&outcome, part), "{part}: {:?}", outcome.notes);
    }

    let layers = "platte 15 OSB/3; ständer 120 C24 + Mineralwolle 035; platte 15 Gipsfaserplatte";
    let edit = json!({"dormer": 1, "layers": layers});
    run(&mut s, "roof.dormer", edit);
    run(&mut s, "roof.layers", json!({"build_up": "insulated"}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("u.csv");
    let outcome = run(
        &mut s,
        "list.u_value",
        json!({"path": path, "language": "de"}),
    );
    assert!(!said(&outcome, "keine Schichten"), "{:?}", outcome.notes);
    let all = outcome.value["constructions"].as_array().unwrap();
    let expected = [
        ("Dach 1", Value::Null, 0.2105),
        ("Dach 1, Gaube 1, Dach", json!("roof"), 0.2544),
        ("Dach 1, Gaube 1, Wangen", json!("cheeks"), 0.3222),
        ("Dach 1, Gaube 1, Front", json!("front"), 0.3222),
    ];
    assert_eq!(all.len(), expected.len());
    let list = std::fs::read_to_string(path).unwrap();
    for (found, (name, part, u)) in all.iter().zip(expected) {
        assert_eq!(found["name"], name);
        assert_eq!(found["part"], part, "{name}");
        assert_near(&found["u_value"], u, name);
        let cell = if name.contains(',') {
            format!("\"{name}\";")
        } else {
            format!("{name};")
        };
        assert!(list.contains(&cell), "{name}: {list}");
    }
    // The front has studs beside its window and a lintel, the cheeks have not.
    let share = |at: usize| all[at]["as_built"]["timber_share"].as_f64().unwrap();
    assert!(all[1]["as_built"].is_null());
    assert!((share(2) - share(3)).abs() > 0.01, "{all:?}");
}

#[test]
fn the_list_has_a_row_for_every_layer() {
    let (mut s, _) = Fake::session();
    wall(&mut s, json!({"build_up": "outer", "language": "de"}));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("u.csv");
    run(
        &mut s,
        "list.u_value",
        json!({"path": path, "language": "de"}),
    );
    let text = std::fs::read_to_string(path).unwrap();
    // 1/(0.096/1.23077 + 0.904/4.57143) = 1/0.27575 = 3.62647 for the layer of studs, the rest as in the specification.
    for part in [
        "\"Mineralwolle 035, darin C24 60 alle 625 mm\";160,0;0,035;9,6;0,130;3,626",
        "Oberer Grenzwert;;;;;4,182",
        "Gesamt, bis zur Hinterlüftung, nur mit den Ständern im Raster\";;;9,6;;4,116;0,24;0,8;1,1",
        // Three plates of 5000 and nine studs of 2320, all 60 wide: 0.9 + 1.2528 of 12.5 m2. With 0.4223 m2K/W beside the
        // studs R' = 1/(0.1722/1.6531 + 0.8278/4.9937) = 3.7045 and R'' = 0.4223 + 3.1152.
        "Gesamt, bis zur Hinterlüftung, mit allem Holz der Wand\";;;17,2;;3,621;0,28;0,8;1,1",
        "Planungshilfe, kein Nachweis. Vor der Ausführung von einer Fachperson prüfen lassen.",
    ] {
        assert!(text.contains(part), "{part} in\n{text}");
    }
}

#[test]
fn loft_heat_crosses_the_ties_only_as_far_as_they_reach() {
    for (paired, expected) in [(true, 0.1977), (false, 0.186418)] {
        let (mut s, _) = Fake::session();
        run(
            &mut s,
            "roof.create",
            json!({"outline":[[0,0,940],[10000,0,940],[10000,8500,940],[0,8500,940]],"pitch":42_f64.to_radians()}),
        );
        let layers = if paired {
            // 2 x 60 / (2 x 750) = 8% through the first 120. R constant =
            // 0.2 + 0.05 + 0.08/0.04. Four paths with the 10% batten row.
            run(
                &mut s,
                "roof.frame",
                json!({"tie":"pair","every":2,"spacing":750,"collar_depth":120,"collar_height":2800,"bolts":0}),
            );
            json!({"build_up":"insulated","ceiling":"collar"})
        } else {
            // 0.2 + 0.015/0.70 + 0.18/0.035 = 5.364286.
            json!({"ceiling":"2800,5","below":"platte 15 Gipsputz","between":"dämmung 180 Mineralwolle 035"})
        };
        run(&mut s, "roof.layers", layers);
        let outcome = run(&mut s, "list.u_value", json!({"roof":1}));
        let units = outcome.value["constructions"].as_array().unwrap();
        assert_eq!(units.len(), 2);
        let level = units.iter().find(|u| u["part"] == "ceiling").unwrap();
        assert!(level.get("dormer").is_none());
        assert_eq!(level["surfaces"], json!([0.1, 0.1]));
        assert_near(&level["u_value"], expected, "ceiling");
        if paired {
            assert_near(&level["timber_share"], 0.08, "two boards");
            assert_near(&level["upper_limit"], 5.1603, "parallel paths");
            assert_near(&level["lower_limit"], 4.9574, "successive courses");
        } else {
            assert!(level.get("timber_share").is_none());
        }
    }
}
