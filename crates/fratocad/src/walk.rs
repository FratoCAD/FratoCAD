//! Walking through the model: standing somewhere, going on and back, looking about. See `docs/specs/viewport.md`,
//! "Moving the view".

use frato_command::{CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text};
use frato_geom::DVec3;
use frato_viewport::{Projection, ViewportState};
use serde_json::Value;

/// How high the eye is above the floor unless it is said, in millimetres.
const EYE: f64 = 1650.0;
const HIGHEST: f64 = 1e6;
/// One step in millimetres, and one turn of the head in degrees.
const STEP: f64 = 500.0;
const TURN: f64 = 15.0;

const fn command(
    id: &'static str,
    word: Text,
    label: Text,
    help: Text,
    shortcut: Option<&'static str>,
    params: &'static [ParamSpec],
) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group: CommandGroup::Edit,
        shortcut,
        params,
    }
}

const fn param(name: &'static str, label: Text, kind: ParamKind, fallback: Fallback) -> ParamSpec {
    ParamSpec {
        name,
        label,
        kind,
        fallback,
    }
}

pub const COMMANDS: [CommandSpec; 5] = [
    command(
        "view.stand",
        Text::new("standpoint", "standort"),
        Text::new("Stand in the model", "Ins Modell stellen"),
        Text::new(
            "Puts you on a point of the floor and lets you look level at another one, in perspective. Without a point \
             you go down to the ground where you are.",
            "Stellt dich auf einen Punkt des Bodens und lässt dich waagerecht zu einem anderen blicken, in \
             Perspektive. Ohne Punkt gehst du dort, wo du bist, auf den Boden hinunter.",
        ),
        None,
        &[
            param(
                "at",
                Text::new("Stand on (point)", "Stehen auf (Punkt)"),
                ParamKind::Point,
                Fallback::Optional,
            ),
            param(
                "toward",
                Text::new("Look towards (point)", "Blick zu (Punkt)"),
                ParamKind::Point,
                Fallback::Optional,
            ),
            param(
                "eye",
                Text::new("Height of the eye", "Augenhöhe"),
                ParamKind::Length,
                Fallback::Number(EYE),
            ),
        ],
    ),
    command(
        "view.walk_on",
        Text::new("stepon", "vorgehen"),
        Text::new("One step on", "Einen Schritt vor"),
        Text::new(
            "Goes 500 mm the way you look, always level.",
            "Geht 500 mm dahin, wohin du blickst, immer waagerecht.",
        ),
        Some("Alt+Shift+Up"),
        &[],
    ),
    command(
        "view.walk_back",
        Text::new("stepback", "zurückgehen"),
        Text::new("One step back", "Einen Schritt zurück"),
        Text::new(
            "Goes 500 mm back and still looks the same way.",
            "Geht 500 mm zurück und blickt weiter in dieselbe Richtung.",
        ),
        Some("Alt+Shift+Down"),
        &[],
    ),
    command(
        "view.look_left",
        Text::new("lookleft", "linksblicken"),
        Text::new("Look to the left", "Nach links blicken"),
        Text::new(
            "Turns your head by 15 degrees; you stay where you are.",
            "Dreht den Kopf um 15 Grad, du bleibst stehen.",
        ),
        Some("Alt+Shift+Left"),
        &[],
    ),
    command(
        "view.look_right",
        Text::new("lookright", "rechtsblicken"),
        Text::new("Look to the right", "Nach rechts blicken"),
        Text::new(
            "Turns your head by 15 degrees; you stay where you are.",
            "Dreht den Kopf um 15 Grad, du bleibst stehen.",
        ),
        Some("Alt+Shift+Right"),
        &[],
    ),
];

pub fn is_own(id: &str) -> bool {
    COMMANDS.iter().any(|spec| spec.id == id)
}

/// Carries out one of [`COMMANDS`]; the error says what is wrong.
pub fn run(id: &str, params: &Value, viewport: &mut ViewportState) -> Result<(), Message> {
    let mut camera = viewport.destination();
    if id == "view.stand" {
        let point = |name: &str| {
            let [x, y, z] = serde_json::from_value::<[f64; 3]>(params.get(name)?.clone()).ok()?;
            Some(DVec3::new(x, y, z)).filter(|point| point.is_finite())
        };
        let height = params.get("eye").and_then(Value::as_f64).unwrap_or(EYE);
        if !(0.0..=HIGHEST).contains(&height) {
            return Err(Message::new(
                "The height of the eye must lie between 0 and 1 km.",
                "Die Augenhöhe muss zwischen 0 und 1 km liegen.",
            ));
        }
        let floor = point("at").unwrap_or(camera.eye().with_z(0.0));
        camera.projection = Projection::Perspective;
        camera.stand(floor + DVec3::Z * height, point("toward"));
        viewport.take(camera);
        return Ok(());
    }
    if camera.projection == Projection::Parallel {
        return Err(Message::new(
            "Walking needs perspective. The word standpoint puts you into the model.",
            "Gehen kannst du nur in Perspektive. Das Wort standort stellt dich ins Modell.",
        ));
    }
    match id {
        "view.walk_on" => camera.walk(STEP),
        "view.walk_back" => camera.walk(-STEP),
        "view.look_left" => camera.look_aside(TURN.to_radians()),
        _ => camera.look_aside(-TURN.to_radians()),
    }
    viewport.take(camera);
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn one_stands_goes_and_looks_about_at_the_height_of_the_eye() {
        let mut viewport = ViewportState::default();
        viewport.set_view(frato_viewport::StandardView::Top);
        let on = run("view.walk_on", &json!({}), &mut viewport);
        assert!(on.is_err(), "a view from a side is parallel");
        let (r, h) = (15f64.to_radians(), 0.5f64.sqrt());
        // (command, values, where the eye is, where it looks)
        let steps = [
            (
                "view.stand",
                json!({"at": [1000, 2000, 300], "toward": [1000, 9000, 5000]}),
                [1000.0, 2000.0, 1950.0],
                [0.0, 1.0],
            ),
            (
                "view.walk_on",
                json!({}),
                [1000.0, 2500.0, 1950.0],
                [0.0, 1.0],
            ),
            // From +Y to the left is towards -X.
            (
                "view.look_left",
                json!({}),
                [1000.0, 2500.0, 1950.0],
                [-r.sin(), r.cos()],
            ),
            (
                "view.look_right",
                json!({}),
                [1000.0, 2500.0, 1950.0],
                [0.0, 1.0],
            ),
            (
                "view.walk_back",
                json!({}),
                [1000.0, 2000.0, 1950.0],
                [0.0, 1.0],
            ),
            // The same place and another height, the direction stays.
            (
                "view.stand",
                json!({"eye": 1000}),
                [1000.0, 2000.0, 1000.0],
                [0.0, 1.0],
            ),
            (
                "view.stand",
                json!({"at": [0, 0, 0], "toward": [500, -500, 0]}),
                [0.0, 0.0, 1650.0],
                [h, -h],
            ),
        ];
        for (id, params, eye, way) in steps {
            assert!(run(id, &params, &mut viewport).is_ok(), "{id}");
            let camera = viewport.destination();
            assert!(
                camera.eye().distance(DVec3::from(eye)) < 1e-6,
                "{id}: {:?}",
                camera.eye()
            );
            let forward = camera.forward();
            assert!(
                forward.distance(DVec3::new(way[0], way[1], 0.0)) < 1e-9,
                "{id}: {forward:?}"
            );
            assert_eq!(camera.projection, Projection::Perspective);
        }
        for wrong in [-1.0, 1e9] {
            assert!(run("view.stand", &json!({"eye": wrong}), &mut viewport).is_err());
        }
    }
}
