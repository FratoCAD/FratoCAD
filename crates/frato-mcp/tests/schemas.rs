//! The generated tools against the real command descriptions and the real session.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::{collections::BTreeSet, sync::Arc};

use common::Fake;
use frato_command::{CommandError, CommandHost, CommandSpec, ParamKind, ParamSpec};
use frato_mcp::{Catalog, command_id, hints, input_schema, tool_name};
use frato_session::{SPECS, Session};
use serde_json::{Value, json};

/// Checks `value` against the small part of JSON Schema that `input_schema` writes.
fn matches_schema(schema: &Value, value: &Value) -> Result<(), String> {
    if let Some(ways) = schema["anyOf"].as_array() {
        let fits = ways.iter().any(|own| matches_schema(own, value).is_ok());
        return fits.then_some(()).ok_or(format!("{value} fits none"));
    }
    let kind = schema["type"].as_str().ok_or("schema has no type")?;
    match kind {
        "object" => {
            let object = value.as_object().ok_or("expected an object")?;
            for key in schema["required"].as_array().into_iter().flatten() {
                let key = key.as_str().unwrap();
                if !object.contains_key(key) {
                    return Err(format!("missing `{key}`"));
                }
            }
            for (key, item) in object {
                match schema["properties"].get(key) {
                    Some(sub) => matches_schema(sub, item).map_err(|e| format!("{key}: {e}"))?,
                    None if schema["additionalProperties"] == json!(false) => {
                        return Err(format!("unknown `{key}`"));
                    }
                    None => {}
                }
            }
            Ok(())
        }
        "array" => {
            let items = value.as_array().ok_or("expected an array")?;
            let min = schema["minItems"].as_u64().unwrap_or(0) as usize;
            let max = schema["maxItems"].as_u64().unwrap_or(u64::MAX) as usize;
            if items.len() < min || items.len() > max {
                return Err(format!("{} items, expected {min}..={max}", items.len()));
            }
            items
                .iter()
                .try_for_each(|item| matches_schema(&schema["items"], item))
        }
        "string" => {
            let text = value.as_str().ok_or("expected a string")?;
            match schema["enum"].as_array() {
                Some(options) if !options.iter().any(|o| o == text) => {
                    Err(format!("`{text}` is not one of the choices"))
                }
                _ => Ok(()),
            }
        }
        "boolean" => value
            .is_boolean()
            .then_some(())
            .ok_or("expected a boolean".into()),
        "integer" | "number" => {
            let number = value.as_f64().ok_or("expected a number")?;
            if kind == "integer" && number.fract() != 0.0 {
                return Err("expected a whole number".into());
            }
            match schema["minimum"].as_f64() {
                Some(min) if number < min => Err(format!("below {min}")),
                _ => Ok(()),
            }
        }
        other => Err(format!("unknown type {other}")),
    }
}

#[test]
fn every_command_becomes_one_tool_with_a_name_that_maps_back() {
    let catalog = Catalog::new(&SPECS);
    assert!(
        catalog.skipped().is_empty(),
        "skipped: {:?}",
        catalog.skipped()
    );
    assert_eq!(catalog.tools().len(), SPECS.len());
    let mut seen = BTreeSet::new();
    for tool in catalog.tools() {
        assert!(
            seen.insert(tool.name.to_string()),
            "duplicate {}",
            tool.name
        );
        assert!(
            tool.name.len() <= 64
                && tool
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "{}",
            tool.name
        );
    }
    for spec in SPECS.iter() {
        let name = tool_name(spec.id).unwrap();
        assert_eq!(command_id(&name).as_deref(), Some(spec.id));
        assert_eq!(catalog.spec_for(&name).map(|s| s.id), Some(spec.id));
        assert_eq!(catalog.spec_for(spec.id).map(|s| s.id), Some(spec.id));
    }
    for reserved in [
        "document_state",
        "list_elements",
        "list_joints",
        "part_list",
        "picture",
        "run_commands",
    ] {
        assert!(!seen.contains(reserved));
    }
}

#[test]
fn ids_that_cannot_be_named_safely_are_skipped_not_guessed() {
    for bad in [
        "", "nodot", "a.b.c", "A.b", "a.b c", "a__b.c", "a.b__c", "_a.b", "a.b_", ".b", "a.",
        "a._b", "a_.b", "ä.b",
    ] {
        assert_eq!(tool_name(bad), None, "{bad:?}");
    }
    assert_eq!(tool_name(&format!("a.{}", "b".repeat(70))), None);
    for bad in [
        "joint_half_lap",
        "joint__",
        "__x",
        "a__b__c",
        "a__b.c",
        "",
        "A__b",
    ] {
        assert_eq!(command_id(bad), None, "{bad:?}");
    }
    let twin = SPECS[0];
    let mut odd = SPECS[0];
    odd.id = "bad id";
    let catalog = Catalog::new(&[SPECS[0], twin, odd]);
    assert_eq!(catalog.tools().len(), 1);
    assert_eq!(catalog.skipped().len(), 2);
}

#[test]
fn schemas_state_units_limits_choices_and_what_is_required() {
    let schema_of = |id: &str| {
        let spec = SPECS.iter().find(|s| s.id == id).unwrap();
        Value::Object(input_schema(spec.params))
    };
    let beam = schema_of("beam.create");
    assert_eq!(beam["additionalProperties"], json!(false));
    assert_eq!(beam["required"], json!(["start", "end"]));
    assert_eq!(beam["properties"]["width"]["default"], json!(80.0));
    assert!(
        beam["properties"]["width"]["description"]
            .as_str()
            .unwrap()
            .contains("Millimetres")
    );
    assert!(
        schema_of("modify.rotate")["properties"]["angle"]["description"]
            .as_str()
            .unwrap()
            .contains("Radians")
    );
    let copy = schema_of("modify.copy");
    assert_eq!(copy["properties"]["count"]["minimum"], json!(1));
    assert_eq!(copy["properties"]["count"]["type"], json!("integer"));
    let select = schema_of("edit.select");
    assert_eq!(select["properties"]["mode"]["default"], json!("replace"));
    assert!(
        select["properties"]["mode"]["enum"]
            .as_array()
            .unwrap()
            .len()
            >= 5
    );
    // `elements` falls back to the selection, so it is never required.
    assert_eq!(select["required"], json!([]));
    let edit = schema_of("joint.edit");
    assert_eq!(edit["properties"]["params"]["type"], json!("object"));
    // Neither alternative alone is mandatory. The tool requires exactly one.
    assert_eq!(edit["required"], json!([]));
    let catalog = Catalog::new(&SPECS);
    let tool = |id: &str| catalog.tools().iter().find(|t| t.name == id).unwrap();
    assert_eq!(
        tool("joint__edit").input_schema["oneOf"],
        json!([{"required":["joint"]},{"required":["joints"]}])
    );
    let sheets = &tool("sheathing__fasten").input_schema["properties"]["elements"];
    for value in [json!("all"), json!([1, 2])] {
        matches_schema(sheets, &value).unwrap();
    }
    assert!(matches_schema(sheets, &json!("all!")).is_err());
    let save = schema_of("file.save");
    assert_eq!(save["properties"]["path"]["maxLength"], json!(1024));
    assert_eq!(save["required"], json!([]));
}

/// A session with the beams of the guide's truss, one joint and a preset for every command that
/// takes one, so that every kind of id has something to name: elements 1 to 4 and joint 1.
fn busy_session() -> Session {
    let mut session = Session::with_workers(Arc::new(Fake), 2);
    for (start, end, width, height) in [
        ([-3000.0, -60.0, 0.0], [3000.0, -60.0, 0.0], 120.0, 200.0),
        (
            [-3374.1016, -40.0, -65.9877],
            [90.0, -40.0, 1934.0123],
            80.0,
            180.0,
        ),
        (
            [3374.1016, 40.0, -65.9877],
            [-90.0, 40.0, 1934.0123],
            80.0,
            180.0,
        ),
        ([-50.0, -50.0, 200.0], [-50.0, -50.0, 1700.0], 100.0, 100.0),
    ] {
        let params = json!({ "start": start, "end": end, "width": width, "height": height });
        session.execute("beam.create", &params).unwrap();
    }
    let panel = json!({ "origin": [0, 0, 500], "length": 1000, "width": 600 });
    session.execute("panel.create", &panel).unwrap();
    let joint = json!({ "rafter": 2, "purlin": 1, "depth": 60 });
    session.execute("joint.birdsmouth", &joint).unwrap();
    let storey = json!({ "elements": [1], "name": "sample" });
    session.execute("storey.name", &storey).unwrap();
    let named = json!({ "elements": [1], "name": "sample" });
    session.execute("edit.attributes", &named).unwrap();
    let field = json!({ "key": "sample" });
    session.execute("field.set", &field).unwrap();
    let view = json!({ "name": "sample" });
    session.execute("view.save", &view).unwrap();
    let presets = SPECS.iter().filter(|spec| has_preset(spec));
    for spec in presets {
        let fits_a_preset = |p: &&ParamSpec| {
            use ParamKind::{Angle, Choices, Length, Number};
            matches!(p.kind, Length | Angle | Number | Choices(_))
        };
        let measure = spec.params.iter().find(fits_a_preset).unwrap();
        let values = json!({ measure.name: sample(measure, "") });
        let preset = json!({ "kind": spec.id, "name": "sample", "params": values });
        session.execute("preset.save", &preset).unwrap();
    }
    session
}

fn has_preset(spec: &CommandSpec) -> bool {
    spec.params.iter().any(|param| param.name == "preset")
}

fn sample(param: &ParamSpec, folder: &str) -> Value {
    match param.kind {
        // Must be less than the height of the rafters.
        ParamKind::Length if param.name == "above_plate" => json!(90.0),
        ParamKind::Length if param.name == "longest" => json!(6000.0),
        // No saw takes more than 30.
        ParamKind::Length if param.name == "kerf" => json!(5.0),
        ParamKind::Length => json!(120.0),
        ParamKind::Angle => json!(0.5),
        ParamKind::Count => json!(2),
        ParamKind::CountFromZero => json!(0),
        ParamKind::Counts => json!([1, 2]),
        ParamKind::Number if param.name == "heaviest" => json!(800.0),
        ParamKind::Number | ParamKind::Amount => json!(0.5),
        ParamKind::Text if param.name == "stock" => json!("6000 5x13000"),
        ParamKind::Text if param.name == "layers" => json!("panel 15 OSB; studs 160"),
        ParamKind::Text if param.name == "details" => json!("Timber frame 160"),
        ParamKind::Text if param.name == "above" => json!("panel 22 OSB"),
        ParamKind::Text if param.name == "between" => json!("insulation 100 Mineral wool"),
        ParamKind::Text if param.name == "gables" => json!("2; 3"),
        ParamKind::Text if param.name == "sides" => json!("5200; 4071; 5177; 3981"),
        ParamKind::Text if param.name == "inward" => json!("0"),
        ParamKind::Text if param.name == "diagonals" => json!("1-3: 6555; 2-4: 6590"),
        ParamKind::Text if param.name == "middle_purlins" => json!("50%"),
        // The lists of a material.
        ParamKind::Text if matches!(param.name, "sections" | "sheets") => json!("60x120 80x160"),
        ParamKind::Text if matches!(param.name, "thicknesses" | "stock_lengths") => {
            json!("15 18")
        }
        ParamKind::Text if matches!(param.name, "mu" | "sd") => json!("20/50"),
        ParamKind::Text if matches!(param.name, "u_value" | "mass") => json!("1.4"),
        ParamKind::Text if param.name == "fill" => json!("{name}"),
        ParamKind::Text if param.name == "profile" => json!("HEB 160"),
        ParamKind::Text if param.name == "colour" => json!("#a0522d"),
        ParamKind::Text => json!("sample"),
        ParamKind::Flag => json!(true),
        ParamKind::Choice(choices) => json!(choices[0].key),
        // Two directions square to each other and to the X axis.
        ParamKind::Point if param.name == "facing" => json!([1.0, 502.0, 3.0]),
        ParamKind::Point if param.name == "towards" => json!([1.0, 2.0, 503.0]),
        ParamKind::Point => json!(if matches!(param.name, "end" | "to" | "opposite") {
            [1001.0, 2.0, 3.0]
        } else {
            [1.0, 2.0, 3.0]
        }),
        // Joists lie level.
        ParamKind::Direction if param.name == "along" => json!([0.0, 1.0, 0.0]),
        ParamKind::Direction => json!([0.0, 0.0, 1.0]),
        ParamKind::Element => json!(if param.name == "first" || param.name == "guest" {
            4
        } else {
            1
        }),
        ParamKind::Joint => json!(1),
        ParamKind::Elements => json!([1, 2]),
        ParamKind::Path => json!(format!("{folder}\\sample.frato")),
        ParamKind::Keys if param.name == "drawings" => json!(["1"]),
        ParamKind::Keys => json!(["front/overall/height"]),
        ParamKind::Object => json!({ "depth": 30.0 }),
        ParamKind::Points => json!([[0.0, 0.0, 0.0], [900.0, 0.0, 0.0], [0.0, 900.0, 0.0]]),
        ParamKind::PointLists => json!([]),
        ParamKind::Choices(choices) => json!([choices[0].key]),
    }
}

#[test]
fn what_the_schema_allows_is_what_the_session_accepts() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().to_string_lossy().into_owned();
    // Two ways to say the same thing are tried one after the other, all else is given at once.
    let ways = [
        (&["by"][..], &["from", "to"][..]),
        (&["end"], &["direction"]),
        (&["steps", "going"], &["rise", "run"]),
        (&["base"], &["on_floor"]),
        (&["values"], &["fill"]),
        (
            &["elements"],
            &["guest", "host", "first", "second", "rafter", "purlin"],
        ),
    ];
    // The commands that move have more of them: the values of each, besides the elements.
    let motions: [(&str, &[&[&str]]); 10] = [
        // What it takes over goes with the timber it is from.
        ("edit.inherit", &[&["from", "by", "preset"]]),
        (
            "modify.align",
            &[
                &["with", "side", "place", "distance"],
                &["at", "side", "place", "distance"],
            ],
        ),
        (
            "modify.length",
            &[
                &["end", "by"],
                &["near", "to"],
                &["end", "length"],
                &["visible"],
            ],
        ),
        (
            "modify.move",
            &[
                &["way", "along", "distance", "axes_of", "take_along"],
                &["by"],
                &["along", "from", "to", "stop_short"],
            ],
        ),
        (
            "modify.copy",
            &[
                &["way", "along", "distance", "count", "axes_of"],
                &["by"],
                &["from", "to", "stop_short"],
                &["about", "centre", "angle"],
                &["axis", "angle"],
                &["about", "centre", "facing", "towards"],
                &["axis", "facing", "onto"],
            ],
        ),
        (
            "modify.rotate",
            &[
                &["about", "centre", "angle"],
                &["axis", "angle"],
                &["about", "centre", "facing", "towards"],
                &["axis", "facing", "onto"],
                &["from", "to", "angle"],
                &["about", "axes_of", "angle"],
            ],
        ),
        (
            "modify.stretch",
            &[
                &["way", "change", "end", "near", "stays"],
                &["measure"],
                &["way", "to", "end"],
                &["along", "distance", "axes_of", "keep", "take_along"],
                &["by", "corner", "opposite"],
                &["from", "to"],
            ],
        ),
        (
            "modify.divide",
            &[
                &["along", "distance", "axes_of", "parts", "last"],
                &["from", "to", "spacing"],
            ],
        ),
        (
            "modify.cut_up",
            &[
                &["parts", "gap", "from", "to", "ends"],
                &["spacing", "kind", "length", "clearance"],
            ],
        ),
        (
            "modify.mirror",
            &[
                &["along", "distance", "axes_of", "copy"],
                &["point", "normal"],
            ],
        ),
    ];
    let mut bad = Vec::new();
    for spec in SPECS.iter() {
        let has = |names: &[&str]| spec.params.iter().any(|param| names.contains(&param.name));
        let two = ways.iter().find(|(one, other)| has(one) && has(other));
        let mut tries: Vec<Vec<&str>> = two.map_or(vec![Vec::new()], |(one, other)| {
            vec![one.to_vec(), other.to_vec()]
        });
        if let Some((_, own)) = motions.iter().find(|(id, _)| *id == spec.id) {
            let names = || spec.params.iter().map(|param| param.name);
            let is_given = |name: &str| own.iter().any(|way| way.contains(&name));
            assert!(names().all(|name| name == "elements" || is_given(name)));
            let others = |way: &&[&str]| {
                let others = names().filter(|name| *name != "elements" && !way.contains(name));
                others.collect()
            };
            tries = own.iter().map(others).collect();
        }
        // A railing stands along a line or around the opening of a stair, and its posts by number or by distance.
        if matches!(spec.id, "railing.create" | "railing.edit") {
            tries = vec![
                vec!["stair", "from_stair", "posts"],
                vec!["line", "side", "closed", "level", "spacing"],
            ];
        }
        // The outline, or the length and the width of a rectangle.
        if matches!(spec.id, "roof.edit" | "floor.edit") {
            tries = vec![vec!["length", "width", "end"], vec!["outline"]];
        }
        // A single height, corner heights or measured points. The sample
        // preset itself supplies a single height, so omit it for surveys.
        if matches!(spec.id, "floor.create" | "floor.edit") {
            for omitted in &mut tries {
                omitted.extend(["heights", "points", "room"]);
            }
            tries.push(vec!["height", "preset", "points", "length", "width", "end"]);
            tries.push(vec![
                "height", "preset", "heights", "room", "length", "width", "end",
            ]);
        }
        // Parts are counted along a direction or along a line.
        if spec.id == "list.assign" {
            tries = vec![vec!["along"], vec!["start", "end", "seen"]];
        }
        // A plan has views of its own, or it is the sheet of a part.
        if spec.id == "drawing.new" {
            tries = vec![
                vec!["parts"],
                vec![
                    "views",
                    "section",
                    "depth",
                    "layers",
                    "hidden",
                    "bores",
                    "fasteners",
                    "fasteners_measured",
                    "sheathing",
                    "elements",
                ],
            ];
        }
        // One thing at a time gets values for energy advice, and a room has others than a part.
        if spec.id == "envelope.set" {
            let numbered = ["storey", "wall", "floor", "roof", "opening"];
            let of_room = ["elements", "u_value", "mass", "neighbour"];
            tries = [&of_room[..], &["room", "heated"]]
                .map(|own| [&numbered[..], own].concat())
                .to_vec();
        }
        // Select by the old criteria, by a filter with a mode, or by rounds alone.
        if spec.id == "edit.select" {
            tries = vec![
                vec!["filter", "rounds"],
                vec!["elements", "storey", "name", "rounds"],
                vec!["elements", "storey", "name", "mode", "filter"],
            ];
        }
        if spec.id == "joint.edit" {
            tries = vec![vec!["joint"], vec!["joints"]];
        }
        // Joints are released by one number, by several, or between timbers.
        if spec.id == "joint.delete" {
            tries = vec![
                vec!["joints", "elements"],
                vec!["joint", "elements"],
                vec!["joint", "joints"],
            ];
        }
        for left_out in tries {
            let params: serde_json::Map<String, Value> = spec
                .params
                .iter()
                .filter(|param| !left_out.contains(&param.name))
                .map(|param| (param.name.to_string(), sample(param, &folder)))
                .collect();
            let mut params = Value::Object(params);
            if spec.id == "edit.select" {
                if params.get("filter").is_some() {
                    params["filter"] = json!("kind=timber; width=80,120");
                    params["mode"] = json!("narrow");
                }
                if params.get("rounds").is_some() {
                    params["rounds"] = json!({"items":[{"how":"add","where":{"width":[80,120]}}]});
                }
            }
            if spec.id == "panel.create" {
                params["like"] = json!(5);
            }
            if spec.id == "energy.set" {
                params = json!({
                    "thermal_bridges": "0.10", "air_change": "0.7", "inside": "20",
                    "outside": "-12", "volume": "240",
                });
            }
            // Only the length, width and height are those of a part.
            if spec.id == "modify.rotate" && params.get("axes_of").is_some() {
                params["about"] = json!("l");
            }
            if matches!(spec.id, "floor.create" | "floor.edit") && params.get("room").is_some() {
                params["outline"] = json!([[0, 0, 0], [4000, 0, 0], [4000, 3000, 0], [0, 3000, 0]]);
                params["room"] = json!(1);
                params["heights"] = json!("2500; 2540; 2540; 2500");
            }
            // The first side of an outline lies in plan, the sample points up.
            if spec.id == "survey.outline" {
                params["direction"] = json!([1.0, 1.0, 0.0]);
            }
            // The old seam stays within the overlap.
            if spec.id == "joint.rebate" {
                params["shift"] = json!(1);
            }
            // The offset is measured from a side, if there is one tongue.
            if spec.id == "joint.tongue" {
                params["count"] = json!(1);
                params["position"] = json!("top");
            }
            // Room for wedges is at a hook, and a straight lap has no blunt ends to choose.
            if spec.id == "joint.splice" {
                params["kind"] = json!("hooked");
            }
            // Only a splice has a length and a clearance.
            if spec.id == "modify.cut_up" && params.get("clearance").is_some() {
                params["kind"] = json!("scarf");
            }
            // Three points make a rectangle, the same one three times makes none.
            if spec.id == "panel.rectangle" {
                params["second"] = json!([2000.0, 2.0, 3.0]);
                params["third"] = json!([1.0, 900.0, 3.0]);
            }
            if spec.id == "assembly.create_by" {
                // Only these have no name of their own.
                params["by"] = json!("contact");
            }
            // The sample of an object is a depth, which not every kind has.
            // The sample file name is a model; sheets go to PDF, SVG or DXF.
            if matches!(
                spec.id,
                "sheet.part"
                    | "sheet.plan"
                    | "sheet.plans"
                    | "sheet.view"
                    | "sheet.ground_plan"
                    | "sheet.renew"
                    | "sheet.permit"
                    | "load.sheets"
                    | "drawing.print"
            ) {
                params["path"] = json!(format!("{folder}\\sample.pdf"));
            }
            if spec.id.starts_with("list.") && params.get("path").is_some() {
                params["path"] = json!(format!("{folder}\\sample.csv"));
            }
            if spec.id == "file.export_mesh" {
                params["path"] = json!(format!("{folder}\\sample.glb"));
                params["scale"] = json!(50.0);
            }
            // Lines have a heading, a date is a date, and north is an angle.
            for (name, value) in [
                ("lines", "Statics: Office"),
                ("date", "2026-12-24"),
                ("north", "15"),
            ] {
                if spec.id.starts_with("project.") && params.get(name).is_some() {
                    params[name] = json!(value);
                }
            }
            if matches!(spec.id, "sheet.ground_plan" | "drawing.ground_plan") {
                params["cut"] = json!(1000);
            }
            // Three points of which two would be the same. A corner goes without elements.
            if spec.id == "measure.angle" {
                for key in ["first_element", "second_element"] {
                    params.as_object_mut().unwrap().remove(key);
                }
                (params["first"], params["second"]) = (json!([9, 0, 0]), json!([0, 9, 0]));
            }
            if matches!(spec.id, "sheet.permit" | "drawing.permit") {
                params["text"] = json!(2);
            }
            if matches!(spec.id, "sheet.plan" | "drawing.new") && params.get("section").is_some() {
                params["section"] = json!({"at": [0.0, 0.0, 0.0]});
            }
            // A view has a scale and no paper, and keys are only for fasteners that are there.
            if spec.id == "drawing.edit" {
                params["scale"] = json!(20);
                for key in ["view", "things"] {
                    params.as_object_mut().unwrap().remove(key);
                }
            }
            if spec.id == "sheet.view" {
                params["look"] = json!({"toward": "front"});
                params["section"] = json!({"at": [0.0, 0.0, 0.0]});
            }
            if spec.id == "edit.attributes" {
                params["section"] = json!("140x140");
            }
            if spec.id == "view.labels" {
                params["text"] = json!("{name}");
            }
            if spec.id == "preset.save" {
                params["kind"] = json!("joint.step");
            }
            if spec.id == "roof.frame" {
                // A single tie has a joint; setback, bolts and diameter belong only to a pair.
                params["collar_ties"] = json!(true);
                params["tie"] = json!("between");
                params["collar_height"] = json!("3000");
                let fields = params.as_object_mut().unwrap();
                for name in ["setback", "bolts", "diameter"] {
                    fields.remove(name);
                }
            }
            // The roof of the sample, a triangle, rises to a corner and has no high side.
            if spec.id == "roof.create" {
                params.as_object_mut().unwrap().remove("high_overhang");
            }
            // A direction and a line are for counting.
            if spec.id == "list.assign" {
                params["mode"] = json!("count");
            } // Room for each assembly is for numbers by assembly, which are not in one row then.
            if spec.id == "list.number" {
                params["by"] = json!("assembly");
                params["gapless"] = json!(false);
            }
            // The value of a kind is its name.
            if spec.id == "edit.show" {
                (params["by"], params["value"]) = (json!("kind"), json!("beam"));
            }
            // Whoever keeps the loads says nothing else.
            if spec.id == "load.plan" {
                params["keep"] = json!(false);
            }
            // Only round edges have a radius.
            if spec.id == "joint.tenon" {
                params["shape"] = json!("round");
            }
            // A slotted hole is longer than wide, and runs across the fastener. Only a screw has a head to choose.
            if spec.id == "fastener.create" {
                params["slot_length"] = json!(2000);
                params.as_object_mut().unwrap().remove("screw_head");
            }
            // A room is named by its number or by a point in it.
            if spec.id == "room.name" {
                params.as_object_mut().unwrap().remove("at");
            }
            // A rule is for a layer or for single sheets.
            if spec.id == "sheathing.fasten" {
                params.as_object_mut().unwrap().remove("only");
            }
            // Boards have two sides.
            if spec.id == "list.boards" {
                params["stock"] = json!("2500x1250");
            }
            // A roll is wider than the overlap.
            if spec.id == "list.insulation" {
                params["roll"] = json!(1500);
            }
            // The parts have no name and are in no element.
            if spec.id == "file.export_btlx" {
                params["material"] = json!("*");
                let given = params.as_object_mut().unwrap();
                given.retain(|name, _| !["name", "element"].contains(&name.as_str()));
            }
            // The sample is a file, and the catalogue is a folder.
            if spec.id == "catalog.folder" {
                params["path"] = json!(folder);
            }
            // Groups of details have names, and every situation has values of its own.
            if spec.id.starts_with("detail.") {
                params["name"] = json!("Timber frame 160");
                let of_end = ["name", "situation", "studs", "gap", "elements", "part"];
                let given = params.as_object_mut().unwrap();
                given.retain(|name, _| of_end.contains(&name.as_str()));
            }
            if spec.id == "file.export_details" {
                params["names"] = json!("Timber frame 160");
            }
            if params.get("joints").is_some() {
                params["joints"] = json!("1-1000000");
            }
            if params.get("gaps").is_some() {
                params["gaps"] = json!("1000;1900");
            }
            // A landing comes after some rises, winding steps lie at a place.
            if matches!(spec.id, "stair.create" | "stair.edit") {
                let (form, others) = if left_out.contains(&"steps") {
                    ("half_winding", &["first"][..])
                } else {
                    ("half_landing", &["at", "before"][..])
                };
                params["form"] = json!(form);
                let given = params.as_object_mut().unwrap();
                given.retain(|name, _| !others.contains(&name.as_str()));
            }
            // A carport that stands free has no wall, and one value says it instead of another.
            if matches!(spec.id, "canopy.create" | "canopy.edit") {
                params["to"] = json!([1001.0, 2002.0, 3.0]);
                params["fixing"] = json!("bolt");
                let others = ["top", "at_house", "post_spacing", "wall"];
                let given = params.as_object_mut().unwrap();
                given.retain(|name, _| !others.contains(&name.as_str()));
                if spec.id == "canopy.create" {
                    given.remove("elements");
                }
            }
            // A timber-framed wall has corners of 90 degrees, and one value says it instead of another.
            if spec.id.starts_with("timberwall.") {
                let others = [
                    "points",
                    "to_floor",
                    "rail_heights",
                    "posts",
                    "fields",
                    "side",
                    "at",
                ];
                let given = params.as_object_mut().unwrap();
                given.retain(|name, _| !others.contains(&name.as_str()));
                if spec.id == "timberwall.create" {
                    let points = json!([[0.0, 0.0, 0.0], [4000.0, 0.0, 0.0]]);
                    given.insert("points".to_owned(), points);
                    given.insert("closed".to_owned(), json!(false));
                }
            }
            let schema = Value::Object(input_schema(spec.params));
            matches_schema(&schema, &params).unwrap_or_else(|e| panic!("{}: {e}", spec.id));

            // The session may refuse the values for reasons of the model, but it must not say
            // that a parameter is unknown, missing or of the wrong kind.
            let mut session = if spec.id == "floor.create" && params.get("room").is_some() {
                // Use a closed room apart from the sample truss and its named storey.
                let mut room = Session::with_workers(Arc::new(Fake), 2);
                let corners = params["outline"].as_array().unwrap();
                for (start, end) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                    let wall = json!({"start":start,"end":end,"build_up":"frame","height":2500,"storey":"EG"});
                    room.execute("wall.create", &wall).unwrap();
                }
                room
            } else {
                busy_session()
            };
            let answer = session.execute(spec.id, &params);
            if let Err(CommandError::BadParameter { name, message }) = answer {
                bad.push(format!("{}: `{name}` {}", spec.id, message.en));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn values_that_the_schema_forbids_do_not_match() {
    let spec = |id: &str| {
        Value::Object(input_schema(
            SPECS.iter().find(|s| s.id == id).unwrap().params,
        ))
    };
    for (id, bad) in [
        ("beam.create", json!({})),
        ("beam.create", json!({ "start": [0, 0], "end": [1, 0, 0] })),
        (
            "beam.create",
            json!({ "start": [0, 0, 0], "end": [1, 0, 0], "width": "wide" }),
        ),
        (
            "beam.create",
            json!({ "start": [0, 0, 0], "end": [1, 0, 0], "colour": 1 }),
        ),
        ("edit.select", json!({ "mode": "everything" })),
        ("modify.copy", json!({ "by": [1, 0, 0], "count": 0 })),
        ("modify.copy", json!({ "by": [1, 0, 0], "count": 1.5 })),
    ] {
        assert!(matches_schema(&spec(id), &bad).is_err(), "{id} {bad}");
    }
}

#[test]
fn hints_mark_what_each_real_command_does() {
    let ids = |pick: &dyn Fn(&frato_mcp::Hints) -> bool| -> BTreeSet<&str> {
        SPECS
            .iter()
            .map(|s| s.id)
            .filter(|id| pick(&hints(id)))
            .collect()
    };
    let set = |list: &[&'static str]| list.iter().copied().collect::<BTreeSet<_>>();
    // The checks only look.
    assert_eq!(
        ids(&|h| h.read_only),
        set(&[
            "measure.angle",
            "model.check",
            "list.check",
            "sheet.check",
            "sheet.titles",
            "material.list",
            "list.layouts",
            "drawing.list",
            "drawing.things",
        ])
    );
    assert_eq!(
        ids(&|h| h.destructive),
        set(&[
            "file.new",
            "file.open",
            "file.save",
            "file.export_step",
            "file.export_ifc",
            "file.export_mesh",
            "edit.undo",
            "edit.delete",
            "edit.attributes",
            "edit.inherit",
            "storey.name",
            "house.settle",
            "room.name",
            "envelope.set",
            "energy.set",
            "building.mark",
            "modify.move",
            "modify.roll",
            "modify.rotate",
            "modify.align",
            "modify.length",
            "modify.section",
            "modify.convert",
            "modify.reach",
            "modify.axes",
            "modify.profile",
            "modify.stretch",
            "modify.mirror",
            "modify.split",
            "modify.cut_up",
            "modify.merge",
            "joint.edit",
            "joint.delete",
            "preset.save",
            "preset.delete",
            "list.export",
            "list.cutting",
            "list.boards",
            "list.insulation",
            "list.assemblies",
            "list.roof",
            "list.windows",
            "list.u_value",
            "list.envelope",
            "list.energy",
            "assembly.edit",
            "assembly.remove",
            "assembly.dissolve",
            "assembly.alike",
            "edit.separate",
            "view.save",
            "view.rename",
            "view.delete",
            "aid.delete",
            "aid.clear",
            "list.hardware",
            "list.sheathing_fasteners",
            "list.element_screws",
            "file.export_btlx",
            "sheet.part",
            "sheet.plan",
            "sheet.plans",
            "sheet.view",
            "sheet.ground_plan",
            "sheet.renew",
            "sheet.permit",
            "load.plan",
            "load.move",
            "load.delete",
            "load.sheets",
            "drawing.permit",
            "drawing.plan_set",
            "drawing.edit",
            "drawing.view_edit",
            "drawing.view_delete",
            "drawing.arrange",
            "drawing.delete",
            "drawing.print",
            "drawing.move",
            "drawing.hide",
            "drawing.show",
            "drawing.reset",
            "drawing.chain",
            "drawing.set",
            "drawing.group",
            "drawing.order",
            "drawing.symbol_save",
            "drawing.remove",
            "name.set",
            "project.data",
            "project.change_delete",
            "sheet.firm",
            "sheet.logo",
            "sheet.logo_delete",
            "sheet.setup",
            "sheet.title",
            "sheet.title_delete",
            "file.export_titles",
            "name.delete",
            "name.oversize",
            "material.set",
            "material.delete",
            "material.keep",
            "file.export_materials",
            "file.import_materials",
            "list.layout",
            "list.layout_delete",
            "file.export_layouts",
            "file.export_presets",
            "file.import_presets",
            "file.export_names",
            "file.import_names",
            "field.set",
            "view.labels",
            "view.sheathing",
            "field.value",
            "field.delete",
            "wall.opening",
            "wall.edit",
            "wall.frame",
            "wall.divide",
            "sheathing.fasten",
            "wall.screws",
            "wall.joint",
            "wall.delete",
            "detail.choose",
            "detail.save",
            "detail.rule",
            "detail.draw",
            "detail.part",
            "detail.delete",
            "file.export_details",
            "roof.opening",
            "roof.dormer",
            "roof.edit",
            "roof.frame",
            "roof.layers",
            "roof.divide",
            "roof.joint",
            "roof.join",
            "roof.delete",
            "floor.opening",
            "floor.girder",
            "floor.edit",
            "floor.frame",
            "floor.divide",
            "floor.joint",
            "element.lift",
            "floor.delete",
            "stair.edit",
            "stair.parts",
            "stair.delete",
            "canopy.edit",
            "canopy.delete",
            "railing.edit",
            "railing.delete",
            "timberwall.edit",
            "timberwall.opening",
            "timberwall.delete",
            "windows.edit",
            "windows.fit",
            "windows.outside",
            "windows.inside",
            "windows.delete",
            "construction.dissolve",
            "construction.reset",
            "file.part",
            "catalog.put_materials",
            "catalog.get_materials",
            "catalog.put_details",
            "catalog.get_details",
            "catalog.put_presets",
            "catalog.get_presets",
            "catalog.put_template",
            "catalog.save",
            "catalog.edit",
            "catalog.delete",
            "catalog.folder",
            "plan.move",
            "plan.edit",
            "plan.delete",
        ])
    );
    assert_eq!(
        ids(&|h| h.idempotent),
        set(&[
            "file.save",
            "clipboard.copy",
            "file.part",
            "catalog.put_materials",
            "catalog.get_materials",
            "catalog.put_details",
            "catalog.get_details",
            "catalog.put_presets",
            "catalog.get_presets",
            "catalog.put_template",
            "catalog.save",
            "catalog.list",
            "catalog.folder",
            "file.export_step",
            "file.export_ifc",
            "file.export_mesh",
            "edit.attributes",
            "edit.inherit",
            "storey.name",
            "house.settle",
            "room.name",
            "envelope.set",
            "energy.set",
            "building.mark",
            "modify.reach",
            "modify.section",
            "modify.align",
            "modify.profile",
            "joint.edit",
            "preset.save",
            "list.number",
            "list.assign",
            "list.check",
            "material.list",
            "list.export",
            "list.cutting",
            "list.boards",
            "list.insulation",
            "list.assemblies",
            "list.roof",
            "list.windows",
            "list.u_value",
            "list.envelope",
            "list.energy",
            "assembly.number",
            "assembly.edit",
            "assembly.select",
            "edit.join_mode",
            "view.save",
            "view.rename",
            "view.restore",
            "measure.angle",
            "model.check",
            "list.hardware",
            "list.sheathing_fasteners",
            "list.element_screws",
            "file.export_btlx",
            "sheet.part",
            "sheet.plan",
            "sheet.plans",
            "sheet.view",
            "sheet.ground_plan",
            "sheet.renew",
            "sheet.permit",
            "load.sheets",
            "drawing.list",
            "drawing.things",
            "drawing.edit",
            "drawing.view_edit",
            "drawing.arrange",
            "drawing.print",
            "drawing.hide",
            "drawing.show",
            "drawing.reset",
            "drawing.set",
            "drawing.group",
            "drawing.order",
            "drawing.symbol_save",
            "sheet.check",
            "name.set",
            "project.data",
            "sheet.firm",
            "sheet.logo",
            "sheet.setup",
            "sheet.title",
            "sheet.titles",
            "file.export_titles",
            "name.oversize",
            "material.set",
            "material.keep",
            "file.export_materials",
            "file.import_materials",
            "list.layouts",
            "list.layout",
            "file.export_layouts",
            "file.export_presets",
            "file.import_presets",
            "file.export_names",
            "file.import_names",
            "field.set",
            "view.labels",
            "view.sheathing",
            "field.value",
            "wall.edit",
            "wall.frame",
            "wall.divide",
            "sheathing.fasten",
            "wall.screws",
            "detail.choose",
            "detail.save",
            "detail.rule",
            "detail.draw",
            "detail.part",
            "file.export_details",
            "roof.edit",
            "roof.frame",
            "roof.layers",
            "roof.divide",
            "floor.edit",
            "floor.frame",
            "floor.divide",
            "stair.edit",
            "stair.parts",
            "canopy.edit",
            "railing.edit",
            "timberwall.edit",
            "windows.edit",
            "windows.fit",
            "windows.outside",
            "windows.inside",
            "construction.reset",
            "plan.edit",
        ])
    );
    // A command that only asks something is read-only; an unknown one is treated with care.
    assert!(hints("model.measure").read_only);
    assert!(hints("mystery.thing").destructive && !hints("mystery.thing").read_only);
}
