//! The colours of the axes and the axes of the chosen part: two commands, both kept in the settings.

use frato_command::{
    Choice, CommandGroup, CommandSpec, Fallback, Message, ParamKind, ParamSpec, Text, colour,
};
use frato_ui::{SettingChoice, SettingControl, SettingGroup, SettingRow};
use frato_viewport::AxisColours;
use serde_json::{Map, Value, json};

const SET: &str = "set";
const USUAL: &str = "usual";
const OTHER: &str = "green_yellow_blue";
const OWN: &str = "own";
/// The names of the own colours in the command and in the settings.
const AXES: [&str; 3] = ["x", "y", "z"];
/// Red, green and blue, for whoever begins to choose.
const FIRST: [[u8; 3]; 3] = [[0xc8, 0x3a, 0x30], [0x2f, 0x9a, 0x3f], [0x2a, 0x6c, 0xc8]];

const SETS: [Choice; 3] = [
    Choice {
        key: USUAL,
        label: Text::new("red, green, blue (usual)", "rot, grün, blau (üblich)"),
        also: &["usual", "üblich", "red", "rot"],
    },
    Choice {
        key: OTHER,
        label: Text::new(
            "green, yellow, blue (for red-green blindness)",
            "grün, gelb, blau (bei Rot-Grün-Schwäche)",
        ),
        also: &["green", "grün"],
    },
    Choice {
        key: OWN,
        label: Text::new("own colours", "eigene Farben"),
        also: &["own", "eigene"],
    },
];

const fn param(name: &'static str, label: Text, kind: ParamKind) -> ParamSpec {
    ParamSpec {
        name,
        label,
        kind,
        fallback: Fallback::Optional,
    }
}

pub const COLOURS: CommandSpec = CommandSpec {
    id: "view.axis_colours",
    word: Text::new("axiscolours", "achsfarben"),
    label: Text::new("Colours of the axes", "Farben der Achsen"),
    help: Text::new(
        "In which colours the axes X, Y and Z are shown. Green, yellow and blue can also be told apart by those who \
         see red and green alike.",
        "In welchen Farben die Achsen X, Y und Z erscheinen. Grün, Gelb und Blau kann auch unterscheiden, wer Rot \
         und Grün schlecht auseinanderhält.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[
        param(
            SET,
            Text::new("Colours", "Farben"),
            ParamKind::Choice(&SETS),
        ),
        param(
            "x",
            Text::new("Colour of X", "Farbe von X"),
            ParamKind::Text,
        ),
        param(
            "y",
            Text::new("Colour of Y", "Farbe von Y"),
            ParamKind::Text,
        ),
        param(
            "z",
            Text::new("Colour of Z", "Farbe von Z"),
            ParamKind::Text,
        ),
    ],
};

pub const OF_PART: CommandSpec = CommandSpec {
    id: "view.part_axes",
    word: Text::new("partaxes", "teilachsen"),
    label: Text::new("Axes of the chosen part", "Achsen am gewählten Teil"),
    help: Text::new(
        "Shows or hides the arrows for length, width and height at the start of the chosen part.",
        "Zeigt oder verbirgt die Pfeile für Länge, Breite und Höhe am Anfang des gewählten Teils.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[],
};

/// What the settings keep of both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axes {
    set: &'static str,
    /// They stay when another set is chosen.
    own: [[u8; 3]; 3],
    /// Whether the chosen part shows its axes.
    pub of_part: bool,
}

impl Default for Axes {
    fn default() -> Self {
        Self {
            set: USUAL,
            own: FIRST,
            of_part: true,
        }
    }
}

impl Axes {
    pub fn colours(&self) -> AxisColours {
        match self.set {
            OTHER => AxisColours::GreenYellowBlue,
            OWN => AxisColours::Own(self.own),
            _ => AxisColours::Usual,
        }
    }

    /// What the values of [`COLOURS`] make of it. A colour without a set means the own ones. Nothing changes if a
    /// colour cannot be read.
    pub fn changed(self, params: &Value) -> Result<Self, Message> {
        let mut new = self;
        for ((name, own), first) in AXES.into_iter().zip(&mut new.own).zip(FIRST) {
            if let Some(text) = params.get(name).and_then(Value::as_str) {
                *own = colour::read(text)?.unwrap_or(first);
                new.set = OWN;
            }
        }
        if let Some(name) = params.get(SET).and_then(Value::as_str) {
            new.set = named(name).unwrap_or(new.set);
        }
        Ok(new)
    }

    fn hex(&self) -> [(&'static str, Value); 3] {
        let [x, y, z] = AXES;
        let [of_x, of_y, of_z] = self.own.map(|own| json!(colour::to_hex(own)));
        [(x, of_x), (y, of_y), (z, of_z)]
    }

    /// What the command offers, by the names of its parameters.
    pub fn offers(&self) -> Vec<(&'static str, Value)> {
        std::iter::once((SET, json!(self.set)))
            .chain(self.hex())
            .collect()
    }

    /// From the settings; what is missing or wrong is as usual.
    pub fn read(value: Option<&Value>) -> Self {
        let mut read = Self::default();
        let get = |name: &str| value.and_then(|value| value.get(name));
        for (name, own) in AXES.into_iter().zip(&mut read.own) {
            let kept = get(name).and_then(Value::as_str);
            *own = kept.and_then(colour::from_hex).unwrap_or(*own);
        }
        let set = get(SET).and_then(Value::as_str).and_then(named);
        read.set = set.unwrap_or(read.set);
        read.of_part = get("of_part") != Some(&Value::Bool(false));
        read
    }

    pub fn write(&self) -> Value {
        let mut map: Map<String, Value> = Map::new();
        for (name, value) in self.offers() {
            map.insert(name.to_owned(), value);
        }
        map.insert("of_part".to_owned(), json!(self.of_part));
        Value::Object(map)
    }

    pub fn rows(&self) -> Vec<SettingRow> {
        let group = SettingGroup::Look;
        let sets = [
            (
                USUAL,
                Text::new("Red, green, blue (usual)", "Rot, Grün, Blau (üblich)"),
            ),
            (
                OTHER,
                Text::new(
                    "Green, yellow, blue (for red-green blindness)",
                    "Grün, Gelb, Blau (bei Rot-Grün-Schwäche)",
                ),
            ),
            (OWN, Text::new("Own colours", "Eigene Farben")),
        ];
        let sets = sets.map(|(key, label)| SettingChoice {
            value: json!(key),
            label: label.into(),
        });
        let mut rows = vec![
            SettingRow::new(
                COLOURS.id,
                group,
                COLOURS.label,
                Text::new(
                    "For the axes X, Y and Z in the model and the cross at the bottom left.",
                    "Für die Achsen X, Y und Z im Modell und das Achsenkreuz unten links.",
                ),
                SettingControl::Choice(sets.to_vec()),
            )
            .words(Text::new(
                "colour blind red green deuteranopia axis cross",
                "farbenblind Farbsehschwäche Rotgrünschwäche Achsenfarben Achsenkreuz",
            ))
            .now(self.set, USUAL)
            .by(COLOURS.id, SET),
        ];
        let names = [
            ("axes.x", Text::new("Colour of X", "Farbe von X")),
            ("axes.y", Text::new("Colour of Y", "Farbe von Y")),
            ("axes.z", Text::new("Colour of Z", "Farbe von Z")),
        ];
        let own = names.into_iter().zip(self.hex()).zip(Self::default().hex());
        let own = own.map(|(((id, name), (param, now)), (_, usual))| {
            SettingRow::new(
                id,
                group,
                name,
                Text::new(
                    "It gets darker or lighter by itself where it could not be seen.",
                    "Sie wird von selbst dunkler oder heller, wo man sie sonst nicht sähe.",
                ),
                SettingControl::Colour,
            )
            .words(Text::new("own axis axes", "eigene Achse Achsen Achsfarben"))
            .now(now, usual)
            .by(COLOURS.id, param)
        });
        if self.set == OWN {
            rows.extend(own);
        }
        rows.push(
            SettingRow::new(
                OF_PART.id,
                group,
                OF_PART.label,
                Text::new(
                    "Arrows L, W and H at its start; the same letters work when moving and stretching.",
                    "Pfeile L, B und H an seinem Anfang; dieselben Buchstaben gelten beim Schieben und Strecken.",
                ),
                SettingControl::Switch {
                    off: json!(false),
                    on: json!(true),
                },
            )
            .words(Text::new(
                "length width height local axes arrows",
                "Länge Breite Höhe Bauteilachsen Holzachsen Pfeile Koordinaten",
            ))
            .now(self.of_part, true)
            .by(OF_PART.id, ""),
        );
        rows
    }
}

fn named(name: &str) -> Option<&'static str> {
    SETS.iter().map(|own| own.key).find(|key| *key == name)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_colours_change_as_said_and_the_settings_keep_them() {
        let start = Axes::default();
        let [red, green, blue] = FIRST;
        let yellow = [0xff, 0xee, 0x00];
        let own = |x, y| AxisColours::Own([x, y, blue]);
        let mut now = start;
        // One after the other.
        for (params, expected) in [
            (json!({"set": OTHER}), AxisColours::GreenYellowBlue),
            // A colour alone means the own ones, and they stay when another set was chosen in between.
            (json!({"y": "#ffee00"}), own(red, yellow)),
            (json!({"set": USUAL}), AxisColours::Usual),
            (json!({"set": OWN}), own(red, yellow)),
            (json!({"set": OWN, "x": "#2f9a3f"}), own(green, yellow)),
            (json!({"y": ""}), own(green, green)),
            (json!({}), own(green, green)),
        ] {
            now = now.changed(&params).unwrap();
            assert_eq!(now.colours(), expected, "{params}");
            assert_eq!(Axes::read(Some(&now.write())), now, "{params}");
        }
        assert!(now.changed(&json!({"x": "red", "y": "nonsense"})).is_err());
        // Damaged settings, value by value, and none.
        let damaged = json!({"set": "rainbow", "x": 5, "y": "#ffee00", "of_part": "no"});
        let read = Axes::read(Some(&damaged));
        assert_eq!((read.colours(), read.of_part), (AxisColours::Usual, true));
        let read = read.changed(&json!({"set": OWN})).unwrap();
        assert_eq!(read.colours(), own(red, yellow));
        assert_eq!(Axes::read(None), start);
        // Whoever looks for the axes finds the own colours as well, in both languages.
        let rows = read.rows();
        assert_eq!(rows.len(), 5);
        for row in rows {
            let said = |own: Text| format!("{} {}", own.de, own.en).to_lowercase();
            let all = said(row.name) + &said(row.words);
            assert!(all.contains("achsen") && all.contains("ax"), "{all}");
        }
    }
}
