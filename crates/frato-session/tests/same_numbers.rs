//! One house in the answer of a command, in CSV, in Excel and in IFC: whoever reads two of them finds the same numbers.
#![cfg(feature = "kernel")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use calamine::{Data, Reader, Xlsx, open_workbook};
use common::run;
use frato_session::{KernelGeometry, Session};
use serde_json::{Value, json};

/// The rows of a list by the first word of their headings, all as text with a decimal point.
type Rows = Vec<BTreeMap<String, String>>;

fn rows_of(lines: Vec<Vec<String>>) -> Rows {
    // Remarks may stand above the headings and below the rows; both are narrower.
    let heading = lines
        .iter()
        .position(|line| line.iter().filter(|c| !c.is_empty()).count() > 3);
    let mut lines = lines.into_iter().skip(heading.unwrap());
    let headings = lines.next().unwrap();
    let key = |text: &String| text.split(" [").next().unwrap().to_owned();
    let keys: Vec<String> = headings.iter().map(key).collect();
    let rows = lines.map(|line| keys.iter().cloned().zip(line).collect());
    rows.collect()
}

fn csv(path: &Path) -> Rows {
    let text = std::fs::read_to_string(path).unwrap();
    let lines = text.trim_start_matches('\u{feff}').lines();
    let lines = lines.map(|line| line.split(';').map(|cell| cell.replace(',', ".")).collect());
    rows_of(lines.collect())
}

fn xlsx(path: &Path) -> Rows {
    let mut book: Xlsx<_> = open_workbook(path).unwrap();
    let sheet = book.worksheet_range_at(0).unwrap().unwrap();
    let text = |cell: &Data| match cell {
        Data::Float(value) => value.to_string(),
        Data::Int(value) => value.to_string(),
        Data::String(text) => text.replace(',', "."),
        _ => String::new(),
    };
    rows_of(
        sheet
            .rows()
            .map(|row| row.iter().map(text).collect())
            .collect(),
    )
}

fn number(text: &str) -> f64 {
    text.parse().unwrap_or(f64::NAN)
}

/// The values of a quantity in an IFC file.
fn quantities(ifc: &str, name: &str) -> Vec<f64> {
    let own = format!("('{name}',$,$,");
    let values = ifc.lines().filter_map(|line| line.split_once(own.as_str()));
    values
        .map(|(_, rest)| number(rest.split(',').next().unwrap()))
        .collect()
}

/// Walls of 160 with OSB and mineral wool around 4000 x 3000, one with a window of 2000 behind whose lintel of 120 there are
/// 40 left; a roof of 45 degrees that ends at the walls; and an IPE 200 of 4 m.
fn house() -> Session {
    let mut s = Session::new(Arc::new(KernelGeometry));
    let corners = [[0, 0, 0], [4000, 0, 0], [4000, 3000, 0], [0, 3000, 0]];
    for (at, start) in corners.iter().enumerate() {
        let wall = json!({"start": start, "end": corners[(at + 1) % 4], "height": 2700, "build_up": "outer"});
        run(&mut s, "wall.create", wall);
    }
    let window = json!({"wall": 1, "position": 1000, "width": 2000, "height": 1500, "sill": 900});
    run(&mut s, "wall.opening", window);
    run(
        &mut s,
        "roof.create",
        json!({"pitch": 45_f64.to_radians(), "overhang": 0}),
    );
    let steel = json!({"start": [0, 9000, 0], "end": [4000, 9000, 0], "profile": "IPE 200", "material": "Stahl S235"});
    run(&mut s, "beam.steel", steel);
    s
}

fn near(a: f64, b: f64, by: f64, what: &str) {
    assert!((a - b).abs() <= by, "{what}: {a}, {b}");
}

#[test]
fn a_house_has_the_same_numbers_everywhere() {
    let mut s = house();
    let dir = tempfile::tempdir().unwrap();
    let mut list = |id: &str, mut args: Value| {
        args["language"] = json!("de");
        let [text, book] = ["csv", "xlsx"].map(|kind| dir.path().join(format!("list.{kind}")));
        args["path"] = json!(text);
        let answer = run(&mut s, id, args.clone()).value;
        args["path"] = json!(book);
        run(&mut s, id, args);
        (answer, csv(&text), xlsx(&book))
    };

    // Insulation: 40 behind the lintel, which is 2000 + 2 * 60 long and 180 high, 0.3816 m2, and 160 elsewhere.
    let (answer, text, book) = list("list.insulation", json!({"by": "material"}));
    let answer = answer["rows"].as_array().unwrap();
    assert_eq!(answer.len(), 2, "{answer:?}");
    near(
        answer[0]["thickness"].as_f64().unwrap(),
        40.0,
        1e-9,
        "behind the lintel",
    );
    near(
        answer[0]["area"].as_f64().unwrap(),
        0.3816,
        1e-3,
        "behind the lintel",
    );
    for (at, row) in answer.iter().enumerate() {
        let [thickness, area, volume] =
            ["thickness", "area", "volume"].map(|key| row[key].as_f64().unwrap());
        near(area * thickness, volume * 1e3, 0.05, "area by thickness");
        for list in [&text, &book] {
            near(number(&list[at]["Dicke"]), thickness, 1e-9, "thickness");
            near(number(&list[at]["Fläche netto"]), area, 0.005_01, "area");
            near(
                number(&list[at]["Volumen netto"]),
                volume,
                0.000_501,
                "volume",
            );
        }
    }

    // Both U-values of the wall with the window.
    let (answer, text, book) = list("list.u_value", json!({"wall": 1}));
    let answer = &answer["constructions"][0];
    for (words, value) in [
        ("nur mit den Ständern im Raster", &answer["u_value"]),
        ("mit allem Holz der Wand", &answer["as_built"]["u_value"]),
    ] {
        for list in [&text, &book] {
            let mut rows = list.iter();
            let row = rows.find(|row| row["Von innen"].contains(words));
            let found = number(&row.unwrap()["U-Wert"]);
            near(found, value.as_f64().unwrap(), 0.005_01, words);
        }
    }

    // The parts: as long and as heavy in IFC as in the production list.
    let (_, text, book) = list("list.export", json!({"layout": "production"}));
    let path = dir.path().join("house.ifc");
    run(&mut s, "file.export_ifc", json!({"path": path}));
    let ifc = std::fs::read_to_string(path).unwrap();
    for list in [&text, &book] {
        // The sum has no name.
        let parts = || list.iter().filter(|row| !row["Material"].is_empty());
        let sum = |key: &str| -> f64 { parts().map(|row| number(&row[key])).sum() };
        let net: f64 = quantities(&ifc, "NetWeight").iter().sum();
        near(sum("Gewicht"), net, 0.01, "weight");
        let net: f64 = quantities(&ifc, "NetVolume").iter().sum();
        near(sum("Volumen"), net, 1e-4, "volume");
        let bars = parts().filter(|row| {
            ["C24", "S235"]
                .iter()
                .any(|own| row["Material"].contains(own))
        });
        let mut lengths: Vec<f64> = bars
            .flat_map(|row| vec![number(&row["Länge"]); number(&row["Anzahl"]) as usize])
            .collect();
        let mut others = quantities(&ifc, "Length");
        lengths.sort_by(f64::total_cmp);
        others.sort_by(f64::total_cmp);
        assert_eq!(lengths.len(), others.len());
        for (own, other) in lengths.iter().zip(&others) {
            // The list rounds up to a tenth.
            near(*own, *other, 0.1001, "length");
        }
    }
    // An IPE 200 has 28.48 cm2: 11.394 litres and 89.44 kg.
    let steel = |name: &str, hand: f64, by: f64| {
        let is_there = quantities(&ifc, name)
            .iter()
            .any(|own| (own - hand).abs() < by);
        assert!(is_there, "{name} {hand}");
    };
    steel("CrossSectionArea", 0.002_848, 1e-6);
    steel("GrossVolume", 0.011_394, 1e-6);
    steel("GrossWeight", 89.44, 0.01);
}

/// A sharp angle has (100 + 65 - 8) x 8 = 1256 mm², not the 6500 of its box.
/// After import the profile is unknown but the solid still weighs 39.4384 kg.
#[test]
fn an_imported_steel_angle_keeps_its_weight() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("angle.ifc");
    let mut s = Session::new(Arc::new(KernelGeometry));
    let steel =
        json!({"start":[0,0,0], "end":[4000,0,0], "profile":"L 100x65x8", "material":"Stahl S235"});
    run(&mut s, "beam.steel", steel);
    run(&mut s, "file.export_ifc", json!({"path":path}));

    // If even one face is missing, a box 65 x 100 x 4000 at
    // 7850 kg/m³ gives 204.1 kg. It must not pass as a measured weight.
    let (mut open, fake) = common::Fake::session();
    fake.missing_faces
        .store(1, std::sync::atomic::Ordering::SeqCst);
    run(&mut open, "file.import_ifc", json!({"path":path}));
    let fallback = dir.path().join("open.ifc");
    let out = run(&mut open, "file.export_ifc", json!({"path": fallback}));
    assert!(
        out.notes
            .iter()
            .any(|note| note.en.contains("box") && note.de.contains("Quader")),
        "{out:?}"
    );
    let gross = quantities(&std::fs::read_to_string(fallback).unwrap(), "GrossWeight");
    assert_eq!(gross, [204.1]);

    let original = path;
    let path = dir.path().join("back.ifc");
    // Diameter 20 through the horizontal leg of thickness 8, well
    // clear of the upright. The blank still has 1256 x 4000 mm³.
    let bore = std::f64::consts::PI * 100. * 8.;
    for (material, drilled, density) in [
        ("Stahl S235", false, Some(7850.)),
        ("Stahl S235", true, Some(7850.)),
        ("S235JR", true, None),
        ("Edelstahl", true, Some(7700.)),
    ] {
        let mut back = Session::new(Arc::new(KernelGeometry));
        run(&mut back, "file.import_ifc", json!({"path":original}));
        if drilled {
            run(
                &mut back,
                "joint.drill",
                json!({"elements":[1],"start":[1000,35,200],
                "direction":[0,0,-1],"diameter":20}),
            );
        }
        if material != "Stahl S235" {
            run(
                &mut back,
                "edit.attributes",
                json!({"elements":[1],"material":material}),
            );
        }
        let out = run(&mut back, "file.export_ifc", json!({"path":path}));
        let ifc = std::fs::read_to_string(&path).unwrap();
        let gross = 1256. * 4000.;
        let net = if drilled { gross - bore } else { gross };
        for (which, volume) in [("Gross", gross), ("Net", net)] {
            let volumes = quantities(&ifc, &format!("{which}Volume"));
            assert_eq!(volumes.len(), 1);
            near(volumes[0], volume / 1e9, 1e-9, material);
            let weights = quantities(&ifc, &format!("{which}Weight"));
            if let Some(density) = density {
                assert_eq!(weights.len(), 1);
                near(weights[0], volume * density / 1e9, 0.0001, material);
            } else {
                assert!(weights.is_empty(), "{material}: {weights:?}");
                assert!(
                    out.notes
                        .iter()
                        .any(|note| note.en.contains("density") && note.de.contains("Rohdichte")),
                    "{out:?}"
                );
            }
        }
    }
}

#[test]
fn the_picture_of_a_round_beam_cannot_weigh_it() {
    use frato_command::{Cell, CommandHost};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("round.ifc");
    // There is no display quality switch. Fake draws a square box; the kernel draws the circle in chords.
    let mut counts = Vec::new();
    for mut s in [
        common::Fake::session().0,
        Session::new(Arc::new(KernelGeometry)),
    ] {
        run(
            &mut s,
            "beam.round",
            json!({"start":[0,0,0],"end":[2000,0,0],"diameter":160,"material":"C24"}),
        );
        s.wait_idle();
        counts.push(s.scene().items[0].mesh.triangles.len());
        // lists.rs already checks the fake box against the exact cylinder.
        let list = (counts.len() == 2).then(|| s.list("production", None).unwrap());
        run(&mut s, "file.export_ifc", json!({"path":path}));
        let ifc = std::fs::read_to_string(&path).unwrap();
        // Radius 80 mm, length 2 m, C24 at 420 kg/m³.
        let volume = std::f64::consts::PI * 0.08 * 0.08 * 2.;
        for (key, name, want) in [
            ("length", "Length", 2000.),
            ("volume_each", "NetVolume", volume),
            ("weight", "NetWeight", 420. * volume),
        ] {
            if let Some(list) = &list {
                let at = list.columns.iter().position(|c| c.key == key).unwrap();
                let Cell::Number { value, .. } = list.rows[0].cells[at] else {
                    panic!("{key}")
                };
                near(value, want, 1e-7, key);
            }
            let got = quantities(&ifc, name);
            assert_eq!(got.len(), 1, "{name}: {got:?}");
            near(got[0], want, 1e-7, name);
        }
    }
    assert!(counts[0] < counts[1]);
}
