//! How much the 3D view does for its looks: the command `view.look`, kept in the settings, and what the
//! program chooses on a slow computer as long as nobody else has.

use std::time::Duration;

use frato_command::{
    Choice, CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text,
};
use frato_viewport::{Camera, Shading};
use serde_json::{Map, Value, json};

pub const LEVEL: &str = "level";
pub const FINE: &str = "fine";
pub const SIMPLE: &str = "simple";
pub const OWN: &str = "own";

const LEVELS: [Choice; 3] = [
    Choice {
        key: FINE,
        label: Text::new("fine", "schön"),
        also: &[],
    },
    Choice {
        key: SIMPLE,
        label: Text::new("simple", "einfach"),
        also: &[],
    },
    Choice {
        key: OWN,
        label: Text::new("one by one", "einzeln"),
        also: &[],
    },
];

/// One thing that can be left out: its name in the command and in the settings, and where it stands in
/// [`Shading`].
type Switch = (&'static str, fn(&mut Shading) -> &mut bool);

const SWITCHES: [Switch; 4] = [
    ("corners", |look| &mut look.contact),
    ("ground", |look| &mut look.ground),
    ("edges", |look| &mut look.edges),
    ("hidden", |look| &mut look.hidden),
];

/// How strongly one sees what things are made of, from 0 to 100.
pub const GRAIN: &str = "grain";

const fn param(name: &'static str, label: Text, kind: ParamKind) -> ParamSpec {
    ParamSpec {
        name,
        label,
        kind,
        fallback: Fallback::Optional,
    }
}

pub const COMMAND: CommandSpec = CommandSpec {
    id: "view.look",
    word: Text::new("picture", "bild"),
    label: Text::new(
        "Fine or simple picture, edges",
        "Schön oder einfach, Kanten",
    ),
    help: Text::new(
        "Fine shows darker corners, a shadow on the ground and the grain of the wood, which makes the model \
         easier to read. Simple leaves them out, for a slow computer. One by one asks for each of them, for the \
         edges of bodies and for dashed hidden edges.",
        "Schön zeigt dunklere Ecken, einen Schatten am Boden und die Maserung, damit das Modell besser zu \
         lesen ist. Einfach lässt alles weg, für einen langsamen Rechner. Einzeln fragt nach \
         jedem davon, nach den Kanten der Körper und nach gestrichelten verdeckten Kanten.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[
        param(
            LEVEL,
            Text::new("Picture", "Bild"),
            ParamKind::Choice(&LEVELS),
        ),
        param(
            "corners",
            Text::new("Corners (darker)", "Ecken (dunkler)"),
            ParamKind::Flag,
        ),
        param(
            "ground",
            Text::new("Shadow (on the ground)", "Schatten (am Boden)"),
            ParamKind::Flag,
        ),
        param(
            GRAIN,
            Text::new("Grain (0 to 100)", "Maserung (0 bis 100)"),
            ParamKind::Number,
        ),
        param(
            "edges",
            Text::new("Edges (of bodies)", "Kanten (an Körpern)"),
            ParamKind::Flag,
        ),
        param(
            "hidden",
            Text::new("Hidden edges (dashed)", "Verdeckte Kanten (gestrichelt)"),
            ParamKind::Flag,
        ),
    ],
};

/// The same lines, which cost no time, with another level of the rest.
fn with_lines_of(now: Shading, level: Shading) -> Shading {
    Shading {
        edges: now.edges,
        hidden: now.hidden,
        ..level
    }
}

/// The simple picture.
pub fn simple(now: Shading) -> Shading {
    with_lines_of(now, Shading::none())
}

/// What the command makes of the present look. What is not said stays.
pub fn changed(now: Shading, params: &Value) -> Shading {
    let mut look = match params.get(LEVEL).and_then(Value::as_str) {
        Some(FINE) => with_lines_of(now, Shading::default()),
        Some(SIMPLE) => simple(now),
        _ => now,
    };
    for (name, place) in SWITCHES {
        if let Some(on) = params.get(name).and_then(Value::as_bool) {
            *place(&mut look) = on;
        }
    }
    if let Some(grain) = params.get(GRAIN).and_then(Value::as_f64) {
        look.grain = grain.clamp(0.0, 100.0).round() as u8;
    }
    look
}

/// The name of the present look.
pub fn level(look: Shading) -> &'static str {
    match look {
        _ if look == with_lines_of(look, Shading::default()) => FINE,
        _ if look == simple(look) => SIMPLE,
        _ => OWN,
    }
}

/// What the command offers: the present look, by the names of its parameters.
pub fn offers(mut look: Shading) -> Vec<(&'static str, Value)> {
    let level = level(look);
    let switches = SWITCHES.map(|(name, place)| (name, json!(*place(&mut look))));
    std::iter::once((LEVEL, json!(level)))
        .chain(switches)
        .chain([(GRAIN, json!(look.grain))])
        .collect()
}

/// From the settings. Without the key nobody has chosen; what is missing or wrong is as usual.
pub fn read(value: Option<&Value>) -> Option<Shading> {
    let value = value.filter(|value| value.is_object())?;
    Some(changed(Shading::default(), value))
}

pub fn write(mut look: Shading) -> Value {
    let switches = SWITCHES.map(|(name, place)| (name.to_owned(), json!(*place(&mut look))));
    let grain = (GRAIN.to_owned(), json!(look.grain));
    Value::Object(Map::from_iter(switches.into_iter().chain([grain])))
}

/// What the program says when it has chosen the simple picture itself.
pub fn simplified() -> Message {
    Message::new(
        "This computer draws slowly, so the picture is simple now, without darker corners, shadow and grain. \
         `picture fine` brings them back.",
        "Dieser Rechner zeichnet langsam. Das Bild ist deshalb jetzt einfach, ohne dunklere Ecken, \
         Schatten und Maserung. „bild schön“ holt sie zurück.",
    )
}

/// Finds out whether the graphics chip is too slow for the fine picture. A chip that has nothing to do
/// works slowly at first, and another program can hold it up for a moment, so only pictures of a view in
/// motion count, and several in a row must be slow.
#[derive(Debug, Default)]
pub struct Pace {
    camera: Option<Camera>,
    moved: u32,
    slow: u32,
}

impl Pace {
    /// Fewer than fifteen pictures in a second, without the time for the rest of the window.
    const TOO_LONG: Duration = Duration::from_millis(66);
    /// So many slow ones in a row. With [`Self::EVERY`] that is about a second of turning the view on a
    /// chip that is just too slow.
    const ENOUGH: u32 = 4;
    /// Taking the time holds the picture up a little, so not every one is taken.
    const EVERY: u32 = 4;

    /// Begins anew, because the pictures before and after are not alike.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// Whether to take the time of the next picture.
    pub fn asks(&mut self, camera: &Camera) -> bool {
        if self.camera.replace(*camera) == Some(*camera) {
            return false;
        }
        self.moved = self.moved.wrapping_add(1);
        self.moved.is_multiple_of(Self::EVERY)
    }

    /// Takes the time of a picture. True once the fine picture is too much.
    pub fn is_too_slow(&mut self, time: Duration) -> bool {
        self.slow = if time > Self::TOO_LONG {
            self.slow + 1
        } else {
            0
        };
        self.slow >= Self::ENOUGH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_changes_what_is_said_and_the_settings_keep_it() {
        let look = |contact, ground, grain| Shading {
            contact,
            ground,
            grain,
            ..Shading::default()
        };
        // The lines are no part of the levels.
        let lines = |look| Shading {
            edges: false,
            hidden: true,
            ..look
        };
        let (fine, simple) = (look(true, true, 50), look(false, false, 0));
        let cases = [
            (fine, json!({"level": "simple"}), simple),
            (simple, json!({"level": "fine"}), fine),
            (fine, json!({"corners": false}), look(false, true, 50)),
            (
                simple,
                json!({"level": "own", "ground": true, "grain": 25}),
                look(false, true, 25),
            ),
            // The level first, whatever is named beside it goes before.
            (
                fine,
                json!({"level": "simple", "ground": true}),
                look(false, true, 0),
            ),
            (fine, json!({"grain": 1e9}), look(true, true, 100)),
            (fine, json!({"edges": false, "hidden": true}), lines(fine)),
            (lines(fine), json!({"level": "simple"}), lines(simple)),
            // Enter on the empty line.
            (look(false, true, 7), json!({}), look(false, true, 7)),
        ];
        for (now, params, wanted) in cases {
            let then = changed(now, &params);
            assert_eq!(then, wanted, "{params}");
            assert_eq!(read(Some(&write(then))), Some(then));
            // What it offers next changes nothing if it is taken.
            let offered = offers(then).into_iter().map(|(k, v)| (k.to_owned(), v));
            let offered = Value::Object(offered.collect());
            assert_eq!(changed(fine, &offered), then, "{offered}");
        }
        // Damaged settings, and none.
        let damaged = json!({"corners": false, "ground": 7, "grain": "x"});
        assert_eq!(read(Some(&damaged)), Some(look(false, true, 50)));
        assert_eq!(read(Some(&json!("simple"))), None);
        assert_eq!(read(None), None);
    }

    #[test]
    fn only_a_view_that_moves_slowly_for_a_while_counts() {
        let ms = Duration::from_millis;
        let judged = |times: &[u64]| {
            let mut pace = Pace::default();
            times.iter().any(|time| pace.is_too_slow(ms(*time)))
        };
        assert!(judged(&[20, 90, 90, 90, 90]));
        // A chip that wakes up, and one that was busy for a moment.
        assert!(!judged(&[200, 90, 90, 12, 90, 90, 90, 10]));

        let mut pace = Pace::default();
        let mut camera = Camera::default();
        assert!(!(0..100).any(|_| pace.asks(&camera)), "it stands still");
        let asked = (0..100).filter(|_| {
            camera.yaw += 0.01;
            pace.asks(&camera)
        });
        assert_eq!(asked.count(), 25);
    }
}
