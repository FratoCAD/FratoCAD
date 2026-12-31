//! `view.section_box`: only what lies in a box around the selected parts is left in the view, see
//! `docs/specs/viewport.md`, "A box around the selection".

use frato_command::{CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text};
use frato_geom::{Aabb, DVec3};
use frato_viewport::{Entry, ItemId, Scene, Section, ViewportState};
use serde_json::Value;

/// How much larger than the parts the box is on each side unless it is said, in millimetres.
const MARGIN: f64 = 200.0;
/// Larger than this no model is.
const LARGEST: f64 = 1e7;

pub const COMMAND: CommandSpec = CommandSpec {
    id: "view.section_box",
    word: Text::new("sectionbox", "schnittkasten"),
    label: Text::new("Section box", "Schnittkasten"),
    help: Text::new(
        "Leaves only what lies in a box around the selected parts, or without a selection around everything \
         that can be seen. The arrow in the view moves its front.",
        "Lässt nur stehen, was in einem Kasten um die ausgewählten Teile liegt, ohne Auswahl um alles \
         Sichtbare. Der Pfeil in der Ansicht verschiebt seine Vorderseite.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[ParamSpec {
        name: "margin",
        label: Text::new("Margin (on each side)", "Rand (auf jeder Seite)"),
        kind: ParamKind::Length,
        fallback: Fallback::Number(MARGIN),
    }],
};

pub fn run(
    params: &Value,
    chosen: &[ItemId],
    viewport: &ViewportState,
    scene: &mut Scene,
) -> Result<(), Message> {
    let margin = params.get("margin").and_then(Value::as_f64);
    let margin = margin.unwrap_or(MARGIN);
    if margin.is_nan() || margin.abs() > LARGEST {
        return Err(Message::new(
            "The margin must be at most 10 km.",
            "Der Rand darf höchstens 10 km betragen.",
        ));
    }
    let seen = chosen.iter().filter_map(|id| scene.entry(*id));
    let seen = seen.filter(|entry| entry.item.visible);
    let around = seen.filter_map(Entry::world_bounds).copied();
    let around = around.reduce(|all, one| all.union(&one));
    let around = around.or_else(|| scene.bounds()).ok_or_else(|| {
        Message::new(
            "There is nothing to put a box around yet.",
            "Es gibt noch nichts, worum ein Kasten passt.",
        )
    })?;
    let bounds = Aabb {
        min: around.min - DVec3::splat(margin),
        max: around.max + DVec3::splat(margin),
    };
    let section = Section::around(&bounds, -viewport.camera.forward());
    let section = section.ok_or_else(|| {
        Message::new(
            "The box would have no room inside. Give a larger margin.",
            "Der Kasten hätte innen keinen Platz. Gib einen größeren Rand an.",
        )
    })?;
    scene.set_section(Some(section));
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use frato_geom::Frame;
    use frato_viewport::primitives::box_mesh;
    use frato_viewport::{SceneItem, StandardView};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_box_is_as_large_as_the_selection_and_its_margin() {
        let mut viewport = ViewportState::default();
        viewport.set_view(StandardView::Front);
        let mut scene = Scene::new();
        assert!(run(&json!({}), &[], &viewport, &mut scene).is_err());
        // From x = 0 to 1000, 4000 to 5000 and 9000 to 10000, all y 0..100 and z 0..200.
        for (id, x) in [(1, 0.0), (2, 4000.0), (3, 9000.0)] {
            let mesh = box_mesh(
                DVec3::new(x, 0.0, 0.0),
                DVec3::new(x + 1000.0, 100.0, 200.0),
            );
            scene.insert(SceneItem::new(id, Arc::new(mesh), Frame::WORLD, [0.5; 3]));
        }
        scene.set_visible(3, false);
        // (selection, margin, the box along x, y and z). What is hidden does not count.
        type Span = [f64; 2];
        let cases: [(&[ItemId], Value, [Span; 3]); 4] = [
            (
                &[2],
                json!({}),
                [[3800.0, 5200.0], [-200.0, 300.0], [-200.0, 400.0]],
            ),
            (
                &[1, 2],
                json!({"margin": 10}),
                [[-10.0, 5010.0], [-10.0, 110.0], [-10.0, 210.0]],
            ),
            (
                &[],
                json!({"margin": -20}),
                [[20.0, 4980.0], [20.0, 80.0], [20.0, 180.0]],
            ),
            (
                &[2, 3],
                json!({"margin": 0}),
                [[4000.0, 5000.0], [0.0, 100.0], [0.0, 200.0]],
            ),
        ];
        for (chosen, params, spans) in cases {
            run(&params, chosen, &viewport, &mut scene).unwrap();
            let section = scene.section().unwrap();
            // Seen from the front it is the front that moves.
            assert_eq!(section.normal(), -DVec3::Y, "{params}");
            let middle = DVec3::from(spans.map(|[from, to]| f64::midpoint(from, to)));
            let ways = [DVec3::X, DVec3::Y, DVec3::Z];
            for (way, [from, to]) in ways.into_iter().zip(spans) {
                for (at, stays) in [
                    (from - 1.0, false),
                    (from + 1.0, true),
                    (to - 1.0, true),
                    (to + 1.0, false),
                ] {
                    let point = middle + way * (at - middle.dot(way));
                    assert_eq!(section.keeps(point), stays, "{params} {point}");
                }
            }
        }
        // Refused, and the box stays.
        let before = scene.section().copied();
        for margin in [-50.0, 1e9] {
            let refused = run(&json!({"margin": margin}), &[1], &viewport, &mut scene);
            assert!(refused.is_err(), "{margin}");
        }
        assert_eq!(scene.section().copied(), before);
    }
}
