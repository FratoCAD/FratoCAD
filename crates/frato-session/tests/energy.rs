//! Stage A through the public commands. Figures from docs/specs/energy.md, section 6.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use common::{Fake, run, run_err};
use frato_session::Session;
use serde_json::{Value, json};

const SET: &str = "energy.set";
const LIST: &str = "list.energy";

fn box_house(degrees: f64) -> Session {
    let (mut session, _) = Fake::session();
    let (sin, cos) = degrees.to_radians().sin_cos();
    let turn = |[x, y]: [f64; 2], z| [x * cos - y * sin, x * sin + y * cos, z];
    let inside = [[445., 445.], [9555., 445.], [9555., 7555.], [445., 7555.]];
    let layers = "sheet 15; sheet 300; sheet 120; sheet 10";
    for (index, (start, end)) in inside.iter().zip(inside.iter().cycle().skip(1)).enumerate() {
        run(
            &mut session,
            "wall.create",
            json!({
                "start": turn(*start, 0.), "end": turn(*end, 0.), "height": 3000,
                "storey": "EG", "layers": layers, "language": "en"
            }),
        );
        run(
            &mut session,
            "envelope.set",
            json!({"wall": index + 1, "u_value": (1.0_f64 / 3.933).to_string()}),
        );
    }
    let outside = [[0., 0.], [10_000., 0.], [10_000., 8000.], [0., 8000.]];
    for (index, (height, u)) in [
        (-242., 1. / (0.17 + 0.060 / 1.4 + 0.100 / 0.04 + 0.200 / 2.)),
        (3000., 1. / 5.25),
    ]
    .into_iter()
    .enumerate()
    {
        run(
            &mut session,
            "floor.create",
            json!({"outline": outside.map(|at| turn(at, height))}),
        );
        run(
            &mut session,
            "envelope.set",
            json!({"floor": index + 1, "u_value": f64::to_string(&u)}),
        );
    }
    run(
        &mut session,
        "room.name",
        json!({"room": 1, "name": "Living"}),
    );
    run(
        &mut session,
        "roof.create",
        json!({
            "outline": outside.map(|at| turn(at, 3300.)), "pitch": 45_f64.to_radians()
        }),
    );
    for (index, (kind, position, width, height, sill, u)) in [
        ("window", 500, 2000, 1200, 900, "1.3"),
        ("door", 3500, 1000, 2100, 0, "1.8"),
        ("window", 5500, 2000, 1200, 900, "1.3"),
    ]
    .into_iter()
    .enumerate()
    {
        run(
            &mut session,
            "wall.opening",
            json!({
                "wall": 1, "kind": kind, "position": position, "width": width, "height": height, "sill": sill
            }),
        );
        run(
            &mut session,
            "envelope.set",
            json!({"opening": index + 1, "u_value": u}),
        );
    }
    session
}

#[track_caller]
fn near(value: &Value, expected: f64, tolerance: f64) {
    let got = value.as_f64().unwrap_or(f64::NAN);
    assert!((got - expected).abs() <= tolerance, "{got} for {expected}");
}

#[test]
fn the_box_uses_net_areas_and_border_factors_even_when_turned() {
    for degrees in [0., 23.] {
        let mut session = box_house(degrees);
        run(
            &mut session,
            SET,
            json!({"outside": "-12", "volume": "240"}),
        );
        let answer = run(&mut session, LIST, json!({})).value;
        let result = &answer["states"][0];
        let parts = result["parts"].as_array().unwrap();
        assert_eq!(answer["areas"], "as_drawn");
        assert_eq!(answer["volume_from"], "typed");
        assert_eq!(answer["missing"]["u_value"], json!([]));
        // With the floor at ground (F=0.6) and the ceiling under a cold loft (F=0.8):
        // 101.1/3.933 + 4.8×1.3 + 2.1×1.8 + 80×0.8/5.25 + 80×0.6/2.812857 + 268×0.1.
        for (part, border, factor, area) in [
            ("wall 1", "outside", 1.0, 23.1),
            ("floor 1", "ground", 0.6, 80.),
            ("floor 2", "unheated", 0.8, 80.),
        ] {
            let row = parts.iter().find(|row| row["part"] == part).unwrap();
            assert_eq!(row["borders"], border, "{row}");
            assert_eq!(row["factor"], factor);
            near(&row["net_m2"], area, 0.015);
        }
        near(&result["h_t"], 91.78, 0.02);
        near(&result["h_t_per_m2"], 0.342, 0.0005);
        // 0.190 × 240, then (91.78 + 45.60) × 32 / 1000.
        near(&result["h_v"], 45.60, 1e-8);
        near(&result["load_kw"], 4.40, 0.005);
        let shares = result["shares"].as_array().unwrap();
        let percent: f64 = shares
            .iter()
            .map(|share| share["percent"].as_f64().unwrap())
            .sum();
        assert!((percent - 100.).abs() < 1e-8);
        let door = shares.iter().find(|share| share["of"] == "doors").unwrap();
        near(&door["w_per_k"], 3.78, 1e-8);
    }
}

#[test]
fn missing_inputs_suppress_only_the_results_that_need_them() {
    let mut session = box_house(0.);
    let list = |session: &mut Session| run(session, LIST, json!({})).value;
    let no_volume = list(&mut session);
    assert!(no_volume["volume_from"].is_null());
    assert!(no_volume["states"][0]["h_v"].is_null());
    assert!(no_volume["states"][0]["shares"].is_null());
    near(&no_volume["states"][0]["h_t"], 91.78, 0.02);
    run(
        &mut session,
        SET,
        json!({"volume": "240", "air_change": "0,6"}),
    );
    let no_outside = list(&mut session);
    assert!(no_outside["states"][0]["load_kw"].is_null());
    assert!(no_outside["states"][0]["shares"].is_array());
    near(&no_outside["states"][0]["h_v"], 39.12, 1e-8);
    run(&mut session, SET, json!({"outside": "-12"}));
    run(
        &mut session,
        "envelope.set",
        json!({"opening": 1, "u_value": ""}),
    );
    let missing = list(&mut session);
    assert_eq!(missing["missing"]["u_value"], json!(["opening 1"]));
    let missing_part = &missing["missing"]["parts"][0];
    assert_eq!(missing_part["de"], "Öffnung 1");
    assert!(!missing_part["elements"].as_array().unwrap().is_empty());
    let state = &missing["states"][0];
    for key in ["h_t", "h_t_per_m2", "load_kw", "shares"] {
        assert!(state[key].is_null(), "{key}: {state}");
    }
    let window = state["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["part"] == "opening 1")
        .unwrap();
    assert!(window["w_per_k"].is_null());
    near(&state["h_v"], 39.12, 1e-8);
    // One 2.4 m² window × 1.3 W/(m²K) is missing, but the bridges are unchanged.
    near(&state["h_t_known"], 91.78 - 3.12, 0.02);
    run(
        &mut session,
        "envelope.set",
        json!({"wall": 1, "neighbour": "heated"}),
    );
    let neighbour = list(&mut session);
    let state = &neighbour["states"][0];
    assert_eq!(neighbour["missing"]["u_value"], json!([]));
    // The full 30 m² front (openings included) is no longer counted.
    near(&state["area_m2"], 238., 0.02);
    near(&state["bridges_w_per_k"], 23.8, 0.002);
}

#[test]
fn settings_refuse_the_whole_edit_if_any_value_is_wrong() {
    let (mut session, _) = Fake::session();
    let before = run(&mut session, SET, json!({})).value;
    for patch in [
        json!({"inside": "21", "outside": "-31"}),
        json!({"inside": "21", "volume": "NaN"}),
        json!({"thermal_bridges": "0.31"}),
        json!({"air_change": "0"}),
        json!({"price": "0.20"}),
    ] {
        run_err(&mut session, SET, patch);
        assert_eq!(run(&mut session, SET, json!({})).value, before);
    }
}

#[test]
fn written_lists_carry_the_calculation_in_all_three_formats() {
    use calamine::{Data, Reader, Xlsx, open_workbook};
    let mut session = box_house(0.);
    run(
        &mut session,
        SET,
        json!({"outside": "-12", "volume": "240"}),
    );
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("energy.csv");
    let xlsx = dir.path().join("energy.xlsx");
    let pdf = dir.path().join("energy.pdf");
    for path in [&csv, &xlsx, &pdf] {
        let output = run(&mut session, LIST, json!({"path": path, "language": "en"}));
        near(&output.value["states"][0]["load_kw"], 4.40, 0.005);
    }
    let rows = session.exports();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.command == LIST && !row.stale));
    let text = std::fs::read_to_string(csv).unwrap();
    for expected in [
        "floor 2",
        "0.8",
        "91.78",
        "Heating load estimate",
        "4.40",
        "For planning only",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    let mut workbook: Xlsx<_> = open_workbook(xlsx).unwrap();
    assert_eq!(
        workbook.sheet_names(),
        ["Inputs", "Parts", "Heat loss", "Shares and notes"]
    );
    // 1 / 3.933 has more digits than a sheet holds and still has to be a number there.
    let parts = workbook.worksheet_range_at(1).unwrap().unwrap();
    let u_values: Vec<_> = parts.rows().skip(1).map(|row| &row[4]).collect();
    assert!(
        u_values.len() > 6 && u_values.iter().all(|own| matches!(own, Data::Float(_))),
        "{u_values:?}"
    );
    assert!(std::fs::read(pdf).unwrap().starts_with(b"%PDF-"));
}

#[test]
fn the_printed_air_change_can_be_used_to_reproduce_ventilation() {
    let mut session = box_house(0.);
    let dir = tempfile::tempdir().unwrap();
    // 0.9999 is not the special case at 1.0. With 10,000 m³:
    // 0.272 × 0.9999 × 10,000 = 2719.728 W/K, not 2700 W/K.
    run(
        &mut session,
        SET,
        json!({"air_change": "0.9999", "volume": "10000", "outside": "-12"}),
    );
    for (language, rate, formula) in [("en", "0.9999", "0.272 × n"), ("de", "0,9999", "0,272 × n")]
    {
        let path = dir.path().join(format!("{language}.csv"));
        let answer = run(
            &mut session,
            LIST,
            json!({"path": path, "language": language}),
        );
        near(&answer.value["states"][0]["h_v"], 2719.728, 1e-8);
        let said = if language == "en" {
            frato_command::Language::English
        } else {
            frato_command::Language::German
        };
        assert!(
            answer
                .notes
                .iter()
                .any(|entry| entry.get(said).contains(rate))
        );
        assert!(
            answer
                .notes
                .iter()
                .any(|entry| entry.get(said).contains(formula))
        );
        let csv = std::fs::read_to_string(path).unwrap();
        assert!(csv.contains(rate) && csv.contains(formula), "{csv}");
    }
}

#[test]
fn only_typed_energy_inputs_need_version_eight_and_bad_file_values_are_named() {
    use common::newest;
    use frato_io_native::{ErrorKind, Format, Package, UpgradeStep};

    let (mut session, _) = Fake::session();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("heat.frato");
    let save = |session: &mut Session| {
        run(session, "file.save", json!({"path": path}));
        newest().load::<Value>(&path).unwrap()
    };
    let plain = save(&mut session);
    assert!(plain.source_version < 8);
    assert!(plain.package.document.get("energy").is_none());
    run(&mut session, SET, json!({"inside": "20", "outside": "-12"}));
    let with_inputs = save(&mut session);
    assert_eq!(with_inputs.source_version, 8);
    assert_eq!(
        with_inputs.package.document["energy"],
        json!({"inside": 20., "outside": -12.})
    );
    let upgrades: [UpgradeStep; 6] = [Ok; 6];
    let refusal = Format::new(&upgrades).load::<Value>(&path).unwrap_err();
    assert_eq!(
        refusal.kind(),
        ErrorKind::NewerVersion {
            found: 8,
            supported: 7
        }
    );
    run(&mut session, "edit.undo", json!({}));
    assert_eq!(save(&mut session).source_version, plain.source_version);
    run(&mut session, "edit.redo", json!({}));
    assert_eq!(save(&mut session).source_version, 8);
    run(&mut session, SET, json!({"inside": "", "outside": ""}));
    let cleared = save(&mut session);
    assert_eq!(cleared.source_version, plain.source_version);
    assert!(cleared.package.document.get("energy").is_none());

    let mut document = with_inputs.package.document;
    document["energy"] = json!({"air_change": 0.6, "inside": 30, "outside": "-Infinity", "volume": null, "variants": []});
    newest().save(&path, &Package::new(document)).unwrap();
    let opened = run(&mut session, "file.open", json!({"path": path}));
    for key in ["inside", "outside", "volume", "variants"] {
        assert!(
            opened.notes.iter().any(|note| note.en.contains(key)),
            "{key}: {:?}",
            opened.notes
        );
    }
    assert_eq!(
        save(&mut session).package.document["energy"],
        json!({"air_change": 0.6})
    );
}
