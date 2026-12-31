//! The list of insulation and membranes, on the real kernel: what the timbers leave comes from their solids.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::sync::Arc;

use common::*;
use frato_command::CommandHost;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// A drawing with a wool of 50 kg/m³.
fn real() -> Session {
    let mut session = Session::new(Arc::new(KernelGeometry));
    let wool = json!({"name": "Klemmfilz", "density": 50, "kind": "insulation"});
    run(&mut session, "material.set", wool);
    session
}

fn list(session: &mut Session, mut args: Value) -> (Vec<Value>, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("list.csv");
    args["path"] = json!(path);
    args["language"] = json!("en");
    let done = run(session, "list.insulation", args);
    let text = std::fs::read_to_string(path).unwrap();
    (done.value["rows"].as_array().unwrap().clone(), text)
}

/// Rows as `what: [numbers]`, so that a test reads like the list.
fn numbers(row: &Value, keys: &[&str]) -> Vec<f64> {
    let own = keys.iter().map(|key| row[*key].as_f64().unwrap_or(0.0));
    own.collect()
}

#[track_caller]
fn near(own: &[f64], hand: &[f64]) {
    let is_near =
        own.len() == hand.len() && own.iter().zip(hand).all(|(a, b)| (a - b).abs() < 2e-3);
    assert!(is_near, "{own:?}, not {hand:?}");
}

/// A house of 8000 x 6000 with insulation of one kind in all it has: walls with a door and a window, gables, a floor and a
/// roof with a dormer, between their timbers, between battens and as a layer between two others.
fn house() -> Session {
    let mut s = real();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
    for (at, start) in corners.iter().enumerate() {
        let wall = json!({"start": start, "end": corners[(at + 1) % 4], "height": 2600,
            "layers": "ständer 160 C24 + Klemmfilz; platte 15 OSB/3"});
        run(&mut s, "wall.create", wall);
    }
    run(&mut s, "wall.opening", json!({"at": [3000, 0, 0]}));
    run(&mut s, "roof.create", json!({}));
    run(
        &mut s,
        "roof.layers",
        json!({"above": "platte 22 OSB/3; dämmung 60 Klemmfilz; konterlattung 40; lattung 30",
            "between": "dämmung 200 Klemmfilz", "below": "lattung 40 + Klemmfilz; platte 12 Gipsplatte"}),
    );
    let dormer = json!({"side": 1, "position": 3000, "up": 800, "layers": "ständer 120 C24 + Klemmfilz; platte 15 OSB/3"});
    run(&mut s, "roof.dormer", dormer);
    let outline = json!([
        [20000, 0, 0],
        [26000, 0, 0],
        [26000, 4000, 0],
        [20000, 4000, 0]
    ]);
    let floor = json!({"outline": outline, "height": 2500, "above": "platte 22 OSB/3"});
    run(&mut s, "floor.create", floor);
    run(
        &mut s,
        "floor.frame",
        json!({"above": "platte 22 OSB/3; dämmung 30 Klemmfilz; platte 18 OSB/3", "between": "dämmung 100 Klemmfilz",
            "below": "lattung 40 + Klemmfilz; platte 12 Gipsplatte"}),
    );
    s
}

/// The weights in the element list, by name.
fn weights(s: &mut Session) -> Vec<(String, f64)> {
    let dir = tempfile::tempdir().unwrap();
    let args = json!({"path": dir.path().join("e.csv"), "layout": "elements"});
    let done = run(s, "list.export", args);
    let all = done.value["elements"].as_array().unwrap().iter();
    let own = |row: &Value| {
        (
            row["element"].as_str().unwrap().to_owned(),
            row["weight"].as_f64().unwrap(),
        )
    };
    all.map(own).collect()
}

/// The list and the weight of an element have one source: ten times as heavy a wool makes every element heavier by what the
/// list says of it, whether it is a wall of its own or a part of a floor or a roof.
#[test]
fn the_list_has_the_insulation_of_the_element_weights() {
    for (is_divided, elements) in [(false, 5), (true, 16)] {
        let mut s = house();
        if is_divided {
            for id in ["wall.divide", "floor.divide", "roof.divide"] {
                run(&mut s, id, json!({}));
            }
        }
        let light = weights(&mut s);
        let sum = |rows: &[Value], name: &str| -> f64 {
            let own = rows
                .iter()
                .filter(|row| name.is_empty() || row["element"] == name);
            own.filter_map(|row| row["volume"].as_f64()).sum()
        };
        let (rows, _) = list(&mut s, json!({"by": "element"}));
        // Neither divided nor put together otherwise is there more or less of it. The dormer is in no element.
        for by in ["material", "bay"] {
            let own = list(&mut s, json!({"by": by})).0;
            let is_same = (sum(&own, "") - sum(&rows, "")).abs() < 1e-3;
            assert!(is_same, "{by}: {} and {}", sum(&own, ""), sum(&rows, ""));
        }
        assert!(sum(&rows, "Dach 1, Gaube 1") + sum(&rows, "Roof 1, dormer 1") > 0.5);
        let heavy = json!({"name": "Klemmfilz", "density": 1050, "kind": "insulation"});
        run(&mut s, "material.set", heavy);
        let heavy = weights(&mut s);
        assert_eq!(heavy.len(), elements);
        for ((name, light), (_, heavy)) in light.iter().zip(&heavy) {
            // Both weights are rounded to 0.1 kg.
            let own = sum(&rows, name) * 1000.0;
            assert!(
                own > 100.0 && (heavy - light - own).abs() < 0.2,
                "{name}: {light} to {heavy}, {own}"
            );
        }
    }
}

/// A floor of 4000 x 6000: along the longer side three strips cover 3 * 1500 - 2 * 100 = 4300 of 4000, 18 m. A roof over
/// 8000 x 6000 at 45 degrees without overhangs has two sides of 8000 x 3000 root 2 = 4243, each again three strips: 48 m.
#[test]
fn membranes_lie_along_the_longer_side_and_the_eaves() {
    let mut s = real();
    let outline = json!([[0, 0, 0], [4000, 0, 0], [4000, 6000, 0], [0, 6000, 0]]);
    let floor =
        json!({"outline": outline, "height": 2500, "above": "folie 1 PE-Folie; platte 22 OSB/3"});
    run(&mut s, "floor.create", floor);
    let outline = json!([
        [20000, 0, 0],
        [28000, 0, 0],
        [28000, 6000, 0],
        [20000, 6000, 0]
    ]);
    let roof = json!({"outline": outline, "height": 2500, "pitch": std::f64::consts::FRAC_PI_4, "overhang": 0, "verge": 0});
    run(&mut s, "roof.create", roof);
    run(
        &mut s,
        "roof.layers",
        json!({"above": "folie 1 Unterdeckbahn"}),
    );
    // Round a courtyard, 9000 x 6000 with 3000 x 3000 missing in the middle of the upper side: two strips of 9 m, and two in
    // which only the 3 m on each side are left.
    let outline = json!([
        [40000, 0, 0],
        [49000, 0, 0],
        [49000, 6000, 0],
        [46000, 6000, 0],
        [46000, 3000, 0],
        [43000, 3000, 0],
        [43000, 6000, 0],
        [40000, 6000, 0]
    ]);
    let round =
        json!({"outline": outline, "height": 2500, "above": "folie 1 Baupappe; platte 22 OSB/3"});
    run(&mut s, "floor.create", round);
    let rows = list(&mut s, json!({"roll": 1500})).0;
    let of = |name: &str| rows.iter().find(|row| row["material"] == name).unwrap();
    near(
        &numbers(of("PE-Folie"), &["area", "roll_length"]),
        &[24.0, 18.0],
    );
    let side = 8.0 * 3.0 * 2.0_f64.sqrt();
    near(
        &numbers(of("Unterdeckbahn"), &["area", "roll_length"]),
        &[2.0 * side, 48.0],
    );
    let rows = list(&mut s, json!({"roll": 1500, "overlap": 0})).0;
    let of = |name: &str| rows.iter().find(|row| row["material"] == name).unwrap();
    near(
        &numbers(of("Baupappe"), &["area", "roll_length"]),
        &[45.0, 30.0],
    );
}

/// A wall of 4000 x 2700 with studs 60 x 200 at 625, a sill and two plates of 60. The first stud ends at 60, the others have
/// their middles at 625, 1250 … 3750, and the last one begins at 3940. Between sill and plates are 2700 - 3 * 60 = 2520.
/// Bays: 595 - 60 = 535, five times 625 - 60 = 565, and 3940 - 3780 = 160. In all 535 + 2825 + 160 = 3520 wide:
/// 3.520 * 2.520 = 8.8704 m2, 1.77408 m3 and 88.704 kg at 50 kg/m3.
fn wall(s: &mut Session, wool: &str) {
    let layers = format!("folie 0,2 PE-Folie; ständer 200 C24 + {wool}; platte 15 OSB/3");
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2700, "layers": layers});
    run(s, "wall.create", wall);
}

#[test]
fn a_wall_is_ordered_as_it_is_reckoned_by_hand() {
    let mut s = real();
    wall(&mut s, "Klemmfilz");
    let net = ["pieces", "area", "volume", "weight"];
    let (rows, _) = list(&mut s, json!({"oversize": 10}));
    assert_eq!(rows.len(), 2);
    near(&numbers(&rows[0], &net), &[7.0, 8.8704, 1.77408, 88.704]);
    assert_eq!(
        rows[1]["roll_length"],
        Value::Null,
        "nobody said how wide a roll is"
    );

    // Only what is cut is larger: 565 + 10 and 2520 + 10. 5 * 0.565 * 2.520 = 7.119 m2, 1.4238 m3, 71.19 kg.
    let (rows, _) = list(&mut s, json!({"by": "bay", "oversize": 10}));
    let cut = ["width", "height", "pieces", "area", "volume", "weight"];
    for (row, hand) in rows.iter().zip([
        [575.0, 2530.0, 5.0, 7.119, 1.4238, 71.19],
        [545.0, 2530.0, 1.0, 1.3482, 0.26964, 13.482],
        [170.0, 2530.0, 1.0, 0.4032, 0.08064, 4.032],
    ]) {
        near(&numbers(row, &cut), &hand);
    }

    // Two strips of 1500 cover 1500 + 1500 - 100 = 2900 of 2700, each 4 m long: 8 m or 12 m2 for 10.8 m2. One strip is
    // enough for a roll of 2700, and with an overlap of 300 a roll of 1500 covers 2700 with two. Waste of 10 % is 8.8 m.
    let roll = ["area", "roll_length", "roll_area", "order_length"];
    for (args, hand) in [
        (json!({"roll": 1500, "waste": 10}), [10.8, 8.0, 12.0, 8.8]),
        (json!({"roll": 2700}), [10.8, 4.0, 10.8, 4.0]),
        (
            json!({"roll": 1500, "overlap": 300}),
            [10.8, 8.0, 12.0, 8.0],
        ),
        (
            json!({"roll": 1500, "overlap": 301}),
            [10.8, 12.0, 18.0, 12.0],
        ),
    ] {
        let rows = list(&mut s, args).0;
        near(&numbers(&rows[1], &roll), &hand);
    }
    // The width that the material row has goes before what is typed.
    let foil = json!({"name": "PE-Folie", "sheets": "50000x4000", "kind": "membrane"});
    run(&mut s, "material.set", foil);
    let rows = list(&mut s, json!({"roll": 1500})).0;
    near(&numbers(&rows[1], &roll), &[10.8, 4.0, 16.0, 4.0]);
}

#[test]
fn the_piece_above_the_lintel_counts_from_one_hundred_square_centimetres() {
    // At 1805 the gap is X 1745..1845, Z 2480..2580. Moving the opening
    // a millimetre changes the area by 1 cm2. Eleven other bays are 200 deep.
    for (position, width, cut) in [(1806, 99, false), (1805, 100, true), (1804, 101, true)] {
        let mut s = real();
        wall(&mut s, "Klemmfilz");
        run(
            &mut s,
            "wall.opening",
            json!({"wall":1, "position":position, "width":1200, "height":1200, "sill":1120}),
        );
        let bays = list(&mut s, json!({"by":"bay", "oversize":0})).0;
        let piece = bays
            .iter()
            .find(|r| r["width"] == f64::from(width) && r["height"] == 100.0);
        assert_eq!(
            piece.and_then(|r| r["pieces"].as_u64()),
            cut.then_some(1),
            "{bays:?}"
        );
        assert_eq!(bays.iter().any(|r| r["is_rest"] == true), !cut);
        let rows = list(&mut s, json!({"by":"material"})).0;
        let full = rows.iter().find(|r| r["thickness"] == 200.0).unwrap();
        assert_eq!(full["pieces"], if cut { 12 } else { 11 });
    }
}

/// A window of 1200 x 1200 from 1800 to 3000, 900 over the floor. Its jacks stand at 1740 to 1800 and 3000 to 3060, the
/// studs beside them at 1680 to 1740 and 3060 to 3120. The lintel is 1320 long, two timbers 60 x 160, and lies on the jacks
/// from 2100 on. As high as the room are the bays 60-595, 655-1220, 1280-1680, 3120-3170, 3230-3720 and 3780-3940, for a stud
/// at 3200 stands in the place of that at 3125: 535 + 565 + 400 + 50 + 490 + 160 = 2200 wide, 5.544 m2. Below the sill, which
/// is 60 high, are 900 - 60 - 60 = 780 with two short studs in 1200: 1080 * 780 = 0.8424 m2. Above the lintel are
/// 2640 - 60 - 2260 = 320 with two in 1320: 1200 * 320 = 0.384 m2. Behind the lintel 200 - 2 * 60 = 80 are left:
/// 1.320 * 0.160 * 0.080 = 0.016896 m3.
#[test]
fn a_window_takes_its_hole_and_its_timbers() {
    let mut s = real();
    wall(&mut s, "Klemmfilz");
    let window = json!({"wall": 1, "position": 1800, "width": 1200, "height": 1200, "sill": 900});
    run(&mut s, "wall.opening", window);
    let volume = (5.544 + 0.8424 + 0.384) * 0.2 + 0.016_896;
    // Whoever orders by the area needs two mats, 80 behind the lintel and 200 everywhere else.
    let full = 5.544 + 0.8424 + 0.384;
    let own = ["thickness", "area", "volume", "weight"];
    let hand = [
        [80.0, 0.2112, 0.016_896, 0.8448],
        [200.0, full, full * 0.2, full * 10.0],
    ];
    for by in ["material", "element"] {
        let rows = list(&mut s, json!({"by": by})).0;
        assert_eq!(rows.len(), 3, "{rows:?}");
        for (row, hand) in rows.iter().zip(&hand) {
            near(&numbers(row, &own), hand);
        }
    }
    let rows = list(&mut s, json!({"roll": 1500})).0;
    // The strips run on over the window.
    near(
        &numbers(&rows[2], &["area", "roll_length"]),
        &[10.8 - 1.44, 8.0],
    );
    let bays = list(&mut s, json!({"by": "bay"})).0;
    let own = ["thickness", "width", "height", "pieces", "volume"];
    let lintel = [80.0, 1320.0, 160.0, 1.0, 0.016_896];
    assert!(bays.iter().any(|row| {
        let own = numbers(row, &own);
        own.iter().zip(lintel).all(|(a, b)| (a - b).abs() < 1e-3)
    }));
    let sum: f64 = bays.iter().filter_map(|row| row["volume"].as_f64()).sum();
    near(&[sum], &[volume]);

    // Studs of 100 in the layer of 200 leave 100 behind each of them, and behind the lintel, which is no thicker than they
    // are, it is not the same room as behind a stud.
    run(&mut s, "wall.frame", json!({"stud_depth": 100}));
    let rows = list(&mut s, json!({})).0;
    let bays = list(&mut s, json!({"by": "bay"})).0;
    let of = |rows: &[Value], thickness: f64| -> f64 {
        let is_own = |row: &&Value| (row["thickness"].as_f64().unwrap() - thickness).abs() < 0.1;
        let areas = rows.iter().filter(is_own);
        areas.filter_map(|row| row["area"].as_f64()).sum()
    };
    let depths: Vec<f64> = rows
        .iter()
        .filter_map(|row| row["thickness"].as_f64())
        .collect();
    assert!(
        depths.contains(&100.0) && depths.contains(&200.0),
        "{depths:?}"
    );
    for thickness in depths {
        near(&[of(&rows, thickness)], &[of(&bays, thickness)]);
    }
}

#[test]
fn the_order_includes_unchanged_wool_and_names_a_missing_membrane_price() {
    // (4 - 8 * .06) * (2.7 - 3 * .06) * 10 = 88.704 for wool.
    // Film: 4 * 2.7 * 2 = 21.60 net, two 4 m strips * 1.5 * 2 = 24 to buy.
    // No membrane volume is measured: a cubic price must not turn into zero.
    for (unit, rate, totals) in [("m2", 2, ",110.30,112.70"), ("m3", 5000, ",88.70,88.70,1")] {
        let mut s = real();
        run(
            &mut s,
            "material.set",
            json!({"name":"Klemmfilz","price":10,"unit":"m2"}),
        );
        run(
            &mut s,
            "material.set",
            json!({"name":"PE-Folie","kind":"membrane","density":900,"price":rate,"unit":unit}),
        );
        run(
            &mut s,
            "wall.create",
            json!({"start":[0,0,0],"end":[4000,0,0],"height":2700,
            "layers":"folie 0,2 PE-Folie; ständer 200 C24 + Klemmfilz; platte 15 OSB/3"}),
        );
        let (rows, csv) = list(&mut s, json!({"roll":1500,"overlap":100,"waste":0}));
        assert_eq!(rows[0]["order_price"], json!(88.7));
        assert_eq!(rows[1]["order_price"].is_null(), unit == "m3");
        assert_eq!(csv.contains("Without price"), unit == "m3");
        assert!(csv.trim_end().ends_with(totals), "{csv}");
    }
}

/// By what it is ordered goes by the name; nothing is guessed.
#[test]
fn loose_insulation_is_ordered_by_weight_and_mats_by_area() {
    for (wool, by) in [
        ("Zellulose", "weight"),
        ("Zellulosematte", "area"),
        ("Holzfaser Einblasdämmung", "weight"),
        ("Mineralwolle", "area"),
        ("Lose Steinwolle", "weight"),
        ("Cellulose mat", "area"),
        // Only its row says that it is blown in.
        ("Marke X", "weight"),
        ("Probefaser", "unsaid"),
    ] {
        let mut s = real();
        let row = json!({"name": "Einblasdämmung Holzfaser", "aliases": "Marke X", "density": 40, "kind": "insulation"});
        run(&mut s, "material.set", row);
        wall(&mut s, wool);
        let row = list(&mut s, json!({"by": "bay", "oversize": 10})).0[0].clone();
        assert_eq!(row["order_by"], by, "{wool}");
        // What is blown in is not cut larger.
        let width = if by == "weight" { 565.0 } else { 575.0 };
        assert_eq!(row["width"], width, "{wool}");
        // Nobody knows how heavy eelgrass is.
        assert_eq!(row["weight"].is_null(), wool == "Probefaser", "{wool}");
    }
}

/// A hip roof over 10000 x 6000 at 45 degrees with rafters of 80 at 750. The hip lies over x = y and is 120 wide, so its side is
/// at y = x - 60 root 2 = x - 84.853. The room begins at y = 120. Along the slope a piece between two rafters is
/// (x - 84.853 - 120) root 2 long at its longer side, and both its ends are upright, so at every height the same: up to
/// x = 2210 that is 2835.7, up to 2960 it is 3896.4 and up to 1460 it is 1775.0. The shorter side is 670 root 2 = 947.5 less, so
/// the areas are 0.670 * (2.8357 - 0.94752 / 2) = 1.58250, 2.29317 and 0.87187 m2. The last triangle ends at x = 710:
/// 710 - 204.853 = 505.1 wide and root 2 times as long, 714.4.
#[test]
fn pieces_at_a_hip_are_as_long_as_the_room() {
    let mut s = real();
    let corners = json!([[0, 0, 0], [10000, 0, 0], [10000, 6000, 0], [0, 6000, 0]]);
    let roof = json!({"outline": corners, "height": 2500, "shape": "hip", "pitch": std::f64::consts::FRAC_PI_4, "overhang": 0, "verge": 0});
    run(&mut s, "roof.create", roof);
    let layers = json!({"between": "dämmung 200 Klemmfilz"});
    run(&mut s, "roof.layers", layers);
    let rows = list(&mut s, json!({"by": "bay"})).0;
    for [width, height, area] in [
        [670.0, 2835.7, 1.58250],
        [670.0, 3896.4, 2.29317],
        [670.0, 1775.0, 0.87187],
        [505.1, 714.4, 0.18042],
    ] {
        let sides = [width, height];
        let is_it = |row: &&Value| {
            let own = numbers(row, &["width", "height"]);
            own.iter().zip(sides).all(|(a, b)| (a - b).abs() < 0.06)
        };
        let row = rows.iter().find(is_it);
        let row = row.unwrap_or_else(|| panic!("no {width} x {height} in {rows:#?}"));
        let each = row["area"].as_f64().unwrap() / row["pieces"].as_f64().unwrap();
        assert!(
            (each - area).abs() < 1e-4,
            "{width} x {height}: {each}, not {area}"
        );
    }
    // What is called small corners is that.
    let rest = rows.iter().filter(|row| row["is_rest"] == true);
    let rest: f64 = rest.filter_map(|row| row["volume"].as_f64()).sum();
    assert!(rest < 0.03, "{rest}");
}

/// A floor of 4000 x 6000 with battens of 40 below it and wool between them, and a roof with the same. What they have is what
/// the battens leave of the face.
#[test]
fn insulation_between_battens_counts_under_floors_and_roofs() {
    let mut s = real();
    let outline = json!([[0, 0, 0], [4000, 0, 0], [4000, 6000, 0], [0, 6000, 0]]);
    let below = "lattung 40 + Mineralwolle; platte 12 Gipsplatte";
    run(
        &mut s,
        "floor.create",
        json!({"outline": outline, "height": 2500}),
    );
    run(&mut s, "floor.frame", json!({"below": below}));
    let row = list(&mut s, json!({})).0[0].clone();
    assert_eq!(row["thickness"], 40.0);
    let battens = volume_of(&mut s, 40.0);
    near(&numbers(&row, &["volume"]), &[4.0 * 6.0 * 0.04 - battens]);
    let bays = list(&mut s, json!({"by": "bay"})).0;
    let sum: f64 = bays.iter().filter_map(|row| row["volume"].as_f64()).sum();
    near(&[sum], &numbers(&row, &["volume"]));
    assert!(bays.len() > 1 && bays[0]["width"].is_number(), "{bays:?}");

    let mut s = house();
    let layers = json!({"below": "lattung 40 + Mineralwolle; platte 12 Gipsplatte"});
    run(&mut s, "roof.layers", layers);
    let path = tempfile::tempdir().unwrap();
    let done = run(
        &mut s,
        "list.insulation",
        json!({"path": path.path().join("i.csv")}),
    );
    let rows = done.value["rows"].as_array().unwrap();
    let wool = rows.iter().find(|row| row["material"] == "Mineralwolle");
    assert!(wool.unwrap()["volume"].as_f64().unwrap() > 1.0);
}

/// The volume of all timbers of this thickness in m3; they are blocks.
fn volume_of(s: &mut Session, thickness: f64) -> f64 {
    let own = s.elements().into_iter().filter(|own| {
        let sides = [own.width, own.height];
        sides.iter().any(|side| (side - thickness).abs() < 1e-6)
    });
    own.map(|own| own.width * own.height * own.length * 1e-9)
        .sum()
}

/// What somebody calls insulation is that, whatever its material; a layer of something else is named and nothing is claimed.
#[test]
fn the_word_of_a_layer_says_what_it_is() {
    let mut s = real();
    let layers = "ständer 200 C24 + Klemmfilz; dämmung 60 Steico therm; folie 1 Hausmarke; luft 30 Kork; platte 15 OSB/3";
    let wall = json!({"start": [0, 0, 0], "end": [4000, 0, 0], "height": 2700, "layers": layers});
    run(&mut s, "wall.create", wall);
    let path = tempfile::tempdir().unwrap();
    let done = run(
        &mut s,
        "list.insulation",
        json!({"path": path.path().join("i.csv")}),
    );
    let rows = done.value["rows"].as_array().unwrap();
    let kinds = rows.iter().map(|row| {
        (
            row["material"].as_str().unwrap(),
            row["kind"].as_str().unwrap(),
        )
    });
    let kinds: Vec<_> = kinds.collect();
    let hand = [
        ("Klemmfilz", "insulation"),
        ("Steico therm", "insulation"),
        ("Hausmarke", "membrane"),
    ];
    assert!(
        kinds.len() == 3 && hand.iter().all(|own| kinds.contains(own)),
        "{kinds:?}"
    );
    let is_named = |own: &frato_command::Message| {
        own.en.contains("no material row says") && own.en.contains("Kork")
    };
    assert!(done.notes.iter().any(is_named), "{:?}", done.notes);
}

/// Rows that print the same are one, and a dormer without a filling is named beside a roof that has one.
#[test]
fn no_two_rows_look_the_same() {
    let mut s = house();
    let (_, text) = list(&mut s, json!({"by": "bay"}));
    let mut lines = text.lines();
    let head = lines
        .by_ref()
        .find(|line| line.contains("Thickness"))
        .unwrap();
    let names: Vec<&str> = head.split(',').collect();
    assert!(names.contains(&"Width [mm]"), "{names:?}");
    let looks = |line: &str| {
        let cells = line.split(',').zip(&names);
        let own = cells.filter(|(_, name)| {
            !["Pieces", "Net"]
                .iter()
                .any(|own| name.trim_start_matches('"').starts_with(own))
        });
        own.map(|(cell, _)| cell.to_owned())
            .collect::<Vec<String>>()
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut count = 0;
    for line in lines.filter(|line| line.contains("Klemmfilz")) {
        count += 1;
        assert!(seen.insert(looks(line)), "twice: {line}");
    }
    assert!(count > 5 && text.contains("notched"), "{text}");

    let bare = json!({"dormer": 1, "layers": "ständer 120 C24; platte 15 OSB/3"});
    run(&mut s, "roof.dormer", bare);
    let path = tempfile::tempdir().unwrap();
    for (both, en, de) in [
        (false, "dormer 1 on roof 1", "Gaube 1 auf Dach 1"),
        (
            true,
            "roof 1, dormer 1 on roof 1",
            "Dach 1, Gaube 1 auf Dach 1",
        ),
    ] {
        if both {
            run(&mut s, "roof.layers", json!({"between": ""}));
        }
        let done = run(
            &mut s,
            "list.insulation",
            json!({"path": path.path().join("i.csv"), "language": "en"}),
        );
        assert!(
            done.notes.iter().any(|note| {
                note.en == format!("Nothing is said about what is between the timbers of: {en}.")
                    && note.de == format!("Keine Angabe, was zwischen den Hölzern ist: {de}.")
            }),
            "{:?}",
            done.notes
        );
    }
}

#[test]
fn what_cannot_be_reckoned_is_refused() {
    let mut s = real();
    let folder = tempfile::tempdir().unwrap();
    let path = json!(folder.path().join("i.csv"));
    let plain = json!({"start": [0, 9000, 0], "end": [4000, 9000, 0], "layers": "ständer 200 C24"});
    run(&mut s, "wall.create", plain);
    let error = run_err(&mut s, "list.insulation", json!({"path": path}));
    assert!(error.to_string().contains("no insulation"), "{error}");
    let export = json!({"path": path, "layout": "insulation"});
    let error = run_err(&mut s, "list.export", export);
    assert!(error.to_string().contains("no insulation"), "{error}");
    wall(&mut s, "Klemmfilz");
    for (name, value) in [
        ("roll", json!(100)),
        ("waste", json!(101)),
        ("oversize", json!(1001)),
    ] {
        let mut args = json!({"path": path});
        args[name] = value;
        let error = run_err(&mut s, "list.insulation", args);
        assert!(error.to_string().contains(name), "{error}");
    }
    assert!(!folder.path().join("i.csv").exists());
    // A wall that says nothing is named, and that is all.
    let done = run(&mut s, "list.insulation", json!({"path": path}));
    let said = done
        .notes
        .iter()
        .any(|note| note.en.contains("between the timbers of: Wand 1"));
    assert!(said, "{:?}", done.notes);
}

/// Studs of 200 in a layer of 240, below a gable roof: the walls end askew at the top.
#[test]
fn thin_studs_below_a_gable_roof_leave_the_rest_of_the_layer() {
    let mut s = real();
    let corners = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];
    for (at, start) in corners.iter().enumerate() {
        let wall = json!({"start": start, "end": corners[(at + 1) % 4], "height": 2500,
            "layers": "platte 15 OSB/3; ständer 240 C24 + Klemmfilz; platte 60 Holzfaserplatte"});
        run(&mut s, "wall.create", wall);
    }
    run(
        &mut s,
        "roof.create",
        json!({"shape": "gable", "pitch": 40_f64.to_radians()}),
    );
    for depth in [200, 100] {
        run(&mut s, "wall.frame", json!({"stud_depth": depth}));
        let rows = list(&mut s, json!({})).0;
        let bays = list(&mut s, json!({"by": "bay"})).0;
        let sum =
            |rows: &[Value]| -> f64 { rows.iter().filter_map(|row| row["volume"].as_f64()).sum() };
        near(&[sum(&rows)], &[sum(&bays)]);
        let behind = f64::from(240 - depth);
        let is_there = |row: &Value| (row["thickness"].as_f64().unwrap() - behind).abs() < 0.1;
        assert!(rows.iter().any(is_there), "{rows:?}");
    }
}

/// On each slope the ridge purlin reaches exactly 40 mm into 160 mm: at one quarter
/// each of 13 bays has a thin strip and two full-depth pieces. The window replaces
/// two of those pieces with four above/below and two at its sides: 2 * 13 * 3 - 2 + 6.
#[test]
fn turning_the_roof_keeps_the_same_bays() {
    let mut s = real();
    let outline = [
        [0, 0, 2500],
        [9000, 0, 2500],
        [9000, 7000, 2500],
        [0, 7000, 2500],
    ];
    run(
        &mut s,
        "roof.create",
        json!({"outline":outline,"shape":"gable","pitch":40_f64.to_radians()}),
    );
    run(
        &mut s,
        "roof.layers",
        json!({"between":"insulation 160 Mineral wool; air 40 Air"}),
    );
    run(
        &mut s,
        "roof.opening",
        json!({"at":[4000,1500,3700],"width":900,"length":1200,"kind":"window"}),
    );
    let elements: Vec<_> = s.elements().iter().map(|e| e.id).collect();
    let mut counts = Vec::new();
    for degrees in [0_f64, 23., 90.] {
        if degrees != 0. {
            run(
                &mut s,
                "modify.rotate",
                json!({"elements":elements,"centre":[0,0,0],"about":"z","angle":degrees.to_radians()}),
            );
        }
        let (rows, _) = list(&mut s, json!({"by":"bay"}));
        counts.push(
            rows.iter()
                .filter_map(|row| row["pieces"].as_u64())
                .sum::<u64>(),
        );
        if degrees != 0. {
            run(&mut s, "edit.undo", json!({}));
        }
    }
    assert_eq!(counts, [82; 3]);
}
