//! Two commands of the section view that ask for something: the section at an axis of a building grid,
//! and how thick a slab of the model is left behind the plane.

use frato_command::{
    AidView, CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text,
};
use frato_geom::DVec3;
use frato_viewport::{Scene, Section, ViewportState};
use serde_json::Value;

use crate::views::{facing, new_section, nothing_to_cut};

/// Thicker than this no model is, in millimetres.
const THICKEST: f64 = 1e7;

const fn param(name: &'static str, label: Text, kind: ParamKind, fallback: Fallback) -> ParamSpec {
    ParamSpec {
        name,
        label,
        kind,
        fallback,
    }
}

pub const AXIS: CommandSpec = CommandSpec {
    id: "view.section_axis",
    word: Text::new("gridsection", "achsschnitt"),
    label: Text::new("Section at a grid axis", "Schnittansicht an einer Achse"),
    help: Text::new(
        "Cuts the view open upright along an axis of a building grid. With a depth only a slab that thick \
         is left behind it.",
        "Schneidet die Ansicht lotrecht entlang einer Achse eines Achsrasters auf. Mit einer Tiefe bleibt \
         dahinter nur eine so dicke Scheibe stehen.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[
        param(
            "axis",
            Text::new("Axis (A or 1)", "Achse (A oder 1)"),
            ParamKind::Text,
            Fallback::Required,
        ),
        param(
            "depth",
            Text::new("Depth (of the slab)", "Tiefe (der Scheibe)"),
            ParamKind::Length,
            Fallback::Optional,
        ),
        param(
            "aid",
            Text::new(
                "Grid (its number, if there are several)",
                "Raster (seine Nummer, bei mehreren)",
            ),
            ParamKind::Count,
            Fallback::Optional,
        ),
    ],
};

pub const SLAB: CommandSpec = CommandSpec {
    id: "view.section_slab",
    word: Text::new("slab", "scheibe"),
    label: Text::new("Slab of the model", "Scheibe des Modells"),
    help: Text::new(
        "Leaves only a slab of the model behind the section and takes away what lies deeper. Without a \
         section it makes one first. `slab whole=yes` shows everything behind the section again.",
        "Lässt hinter der Schnittansicht nur eine Scheibe des Modells stehen und nimmt weg, was tiefer \
         liegt. Ohne Schnittansicht macht es erst eine. „scheibe ganz=ja“ zeigt dahinter wieder alles.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[
        param(
            "depth",
            Text::new("Depth", "Tiefe"),
            ParamKind::Length,
            Fallback::Number(1000.0),
        ),
        param(
            "whole",
            Text::new("Everything behind it again", "Dahinter wieder alles"),
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
};

/// Whether `id` is one of the two; [`run`] carries it out then.
pub fn is_one(id: &str) -> bool {
    [AXIS.id, SLAB.id].contains(&id)
}

pub fn run(
    id: &str,
    params: &Value,
    aids: &[AidView],
    viewport: &ViewportState,
    scene: &mut Scene,
) -> Result<(), Message> {
    if scene.is_empty() {
        return Err(nothing_to_cut());
    }
    let depth = params.get("depth").and_then(Value::as_f64);
    if depth.is_some_and(|depth| !(1.0..=THICKEST).contains(&depth)) {
        return Err(Message::new(
            "The depth must be at least 1 mm and at most 10 km.",
            "Die Tiefe muss mindestens 1 mm und höchstens 10 km betragen.",
        ));
    }
    let next = if id == AXIS.id {
        let name = params.get("axis").and_then(Value::as_str);
        let grid = params.get("aid").and_then(Value::as_u64);
        let [from, to] = axis_named(name.unwrap_or_default().trim(), grid, aids)?;
        let upright = Section::new(from, (to - from).cross(DVec3::Z));
        upright.map(|section| facing(section, viewport).with_depth(depth))
    } else {
        let present = scene.section().copied();
        let present = present.or_else(|| new_section(viewport, scene));
        let is_whole = params.get("whole").and_then(Value::as_bool) == Some(true);
        let depth = if is_whole {
            None
        } else {
            depth.or(Some(1000.0))
        };
        present.map(|section| section.with_depth(depth))
    };
    let next = next.ok_or_else(nothing_to_cut)?;
    scene.set_section(Some(next));
    Ok(())
}

/// The two ends of the axis with this name, in the grid with this number if one is given.
fn axis_named(name: &str, grid: Option<u64>, aids: &[AidView]) -> Result<[DVec3; 2], Message> {
    let grids = aids.iter().filter(|aid| aid.kind == "grid");
    let grids: Vec<_> = grids
        .filter(|aid| grid.is_none_or(|number| aid.id == number))
        .collect();
    if grids.is_empty() {
        return Err(match grid {
            Some(number) => Message::new(
                format!("Aid {number} is no building grid."),
                format!("Hilfe {number} ist kein Achsraster."),
            ),
            None => Message::new(
                "There is no building grid yet. The word buildinggrid draws one.",
                "Noch kein Achsraster da. Das Wort achsraster zeichnet eines.",
            ),
        });
    }
    let found = grids.iter().filter_map(|aid| {
        let place = aid
            .labels
            .iter()
            .position(|label| label.eq_ignore_ascii_case(name))?;
        let ends = aid.points.as_chunks::<2>().0.get(place)?;
        Some((aid.id, ends.map(DVec3::from)))
    });
    let found: Vec<_> = found.collect();
    match found.as_slice() {
        [(_, ends)] => Ok(*ends),
        [] => {
            let labels = grids.iter().flat_map(|aid| &aid.labels);
            let labels: Vec<_> = labels.map(String::as_str).take(40).collect();
            let labels = labels.join(" ");
            Err(Message::new(
                format!("There is no axis “{name}”. There are: {labels}"),
                format!("Es gibt keine Achse „{name}“. Es gibt: {labels}"),
            ))
        }
        several => {
            let numbers = several.iter().map(|(number, _)| number.to_string());
            let numbers = numbers.collect::<Vec<_>>().join(", ");
            Err(Message::new(
                format!(
                    "Several grids have an axis “{name}”: aids {numbers}. Say which with `aid`."
                ),
                format!(
                    "Mehrere Raster haben eine Achse „{name}“: Hilfen {numbers}. Sag mit „aid“, welches."
                ),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use frato_geom::{Frame, Mesh};
    use frato_viewport::{SceneItem, StandardView};
    use serde_json::json;

    use super::*;

    /// A grid with A at `x`, B 6000 further and 1 at y = 0, drawn 500 further at both ends.
    fn grid(id: u64, x: f64) -> AidView {
        AidView {
            id,
            kind: "grid",
            points: vec![
                [x, -500.0, 0.0],
                [x, 3500.0, 0.0],
                [x + 6000.0, -500.0, 0.0],
                [x + 6000.0, 3500.0, 0.0],
                [x - 500.0, 0.0, 0.0],
                [x + 6500.0, 0.0, 0.0],
            ],
            endless: false,
            labels: ["A", "B", "1"].map(str::to_owned).to_vec(),
        }
    }

    /// Something from (0, -4000, 0) to (8000, 4000, 200).
    fn house() -> Scene {
        let mut scene = Scene::new();
        let mesh = Mesh {
            positions: vec![
                DVec3::new(0.0, -4000.0, 0.0),
                DVec3::new(8000.0, 4000.0, 0.0),
                DVec3::new(0.0, 4000.0, 200.0),
            ],
            normals: vec![DVec3::Z; 3],
            triangles: vec![[0, 1, 2]],
            ..Mesh::default()
        };
        scene.insert(SceneItem::new(1, Arc::new(mesh), Frame::WORLD, [0.5; 3]));
        scene
    }

    #[test]
    fn a_section_at_an_axis_or_a_slab_leaves_what_was_asked_for() {
        let mut viewport = ViewportState::default();
        let one = [grid(1, 0.0)];
        // (view, command, parameters, points that stay, points that are gone)
        type Case = (
            StandardView,
            &'static str,
            Value,
            [[f64; 3]; 2],
            [[f64; 3]; 2],
        );
        let cases: [Case; 5] = [
            // From the right one looks along -X: what lies before B at x = 6000 is gone.
            (
                StandardView::Right,
                AXIS.id,
                json!({"axis": "b"}),
                [[5999.0, 0.0, 0.0], [-9000.0, 0.0, 0.0]],
                [[6001.0, 0.0, 0.0], [9000.0, 0.0, 0.0]],
            ),
            // From the left it is the other side, and 500 deep.
            (
                StandardView::Left,
                AXIS.id,
                json!({"axis": "B", "depth": 500}),
                [[6001.0, 0.0, 0.0], [6499.0, 0.0, 0.0]],
                [[5999.0, 0.0, 0.0], [6501.0, 0.0, 0.0]],
            ),
            // Axis 1 runs along X at y = 0; from the front one looks along +Y.
            (
                StandardView::Front,
                AXIS.id,
                json!({"axis": "1", "aid": 1}),
                [[0.0, 1.0, 0.0], [0.0, 9000.0, 0.0]],
                [[0.0, -1.0, 0.0], [0.0, -9000.0, 0.0]],
            ),
            // The section that is there becomes a slab, and a whole half again.
            (
                StandardView::Front,
                SLAB.id,
                json!({"depth": 300}),
                [[0.0, 1.0, 0.0], [0.0, 299.0, 0.0]],
                [[0.0, -1.0, 0.0], [0.0, 301.0, 0.0]],
            ),
            (
                StandardView::Front,
                SLAB.id,
                json!({"depth": 300, "whole": true}),
                [[0.0, 1.0, 0.0], [0.0, 9000.0, 0.0]],
                [[0.0, -1.0, 0.0], [0.0, -9000.0, 0.0]],
            ),
        ];
        let mut scene = house();
        for (view, id, params, stays, goes) in cases {
            viewport.set_view(view);
            run(id, &params, &one, &viewport, &mut scene).unwrap();
            let section = scene.section().unwrap();
            for point in stays {
                assert!(section.keeps(point.into()), "{params}: {point:?}");
            }
            for point in goes {
                assert!(!section.keeps(point.into()), "{params}: {point:?}");
            }
        }

        // Without a section one is made first: through the middle of the model, y = 0.
        let mut scene = house();
        run(SLAB.id, &json!({"depth": 300}), &[], &viewport, &mut scene).unwrap();
        let section = scene.section().unwrap();
        assert!(section.keeps(DVec3::Y * 299.0) && !section.keeps(DVec3::Y * 301.0));

        // What cannot be done is said, and the section stays as it is.
        let before = scene.section().copied();
        let two = [grid(1, 0.0), grid(4, 900.0)];
        let line = AidView {
            kind: "line",
            ..grid(2, 0.0)
        };
        let refused: [(&str, Value, &[AidView], &str); 7] = [
            (AXIS.id, json!({"axis": "A"}), &[], "achsraster"),
            (AXIS.id, json!({"axis": "C"}), &one, "A B 1"),
            (AXIS.id, json!({}), &one, "A B 1"),
            (AXIS.id, json!({"axis": "A"}), &two, "1, 4"),
            (AXIS.id, json!({"axis": "A", "aid": 2}), &[line], "Hilfe 2"),
            (AXIS.id, json!({"axis": "A", "depth": 0}), &one, "Tiefe"),
            (SLAB.id, json!({"depth": -5}), &one, "Tiefe"),
        ];
        for (id, params, aids, says) in refused {
            let reason = run(id, &params, aids, &viewport, &mut scene).unwrap_err();
            assert!(reason.de.contains(says), "{params}: {reason:?}");
        }
        assert_eq!(scene.section().copied(), before);
        let empty = run(SLAB.id, &json!({}), &[], &viewport, &mut Scene::new());
        assert!(empty.is_err());
    }
}
