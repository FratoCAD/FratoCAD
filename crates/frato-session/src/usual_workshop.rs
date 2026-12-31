//! Workshop defaults for single parts and their joints. Nothing here is stored in a drawing.

use frato_timber::{
    FastenerKind, TenonDirection,
    suggest::{TenonOptions, usual_tenon_length, workshop_tenon_length},
};
use serde_json::{Value, json};

use crate::braces::mm;
use crate::fasteners::usual_diameter;
use crate::params::Args;
use crate::pegs::PEG;
use crate::usual::{Rule, Usual, UsualValues, Word, material, rule, word};
use frato_command::{Language, Message, Text};

/// Material for a new single timber or panel. An empty name means no material.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualMaterials {
    pub timber: String,
    pub panel: String,
}

impl Default for UsualMaterials {
    fn default() -> Self {
        Self {
            timber: "C24".to_owned(),
            panel: String::new(),
        }
    }
}

impl UsualMaterials {
    /// What counts without a window: the material that somebody has chosen, but not the delivered one, so that old
    /// scripts stay as they are.
    pub fn chosen(&self) -> Self {
        let delivered = Self::default();
        let chosen = |own: &String, delivered: &String| {
            if own == delivered {
                String::new()
            } else {
                own.clone()
            }
        };
        Self {
            timber: chosen(&self.timber, &delivered.timber),
            panel: chosen(&self.panel, &delivered.panel),
        }
    }

    /// Old scripts without a window keep making unassigned parts.
    pub fn without_window() -> Self {
        Self {
            timber: String::new(),
            panel: String::new(),
        }
    }

    pub(crate) fn answers(
        &self,
        language: Language,
    ) -> impl Iterator<Item = (&'static str, &'static str, Value)> {
        let show = |name: &str| {
            let none = match language {
                Language::English => "none",
                Language::German => "ohne",
            };
            Value::from(if name.is_empty() { none } else { name })
        };
        [
            ("beam.create", show(&self.timber)),
            ("beam.round", show(&self.timber)),
            ("aid.timber", show(&self.timber)),
            ("panel.create", show(&self.panel)),
            ("panel.rectangle", show(&self.panel)),
            ("panel.outline", show(&self.panel)),
        ]
        .into_iter()
        .map(|(command, value)| (command, "material", value))
    }
}

/// The material of a new part, allowing either language to say that it should have none.
pub(crate) fn material_name(text: &str) -> &str {
    let text = text.trim();
    if text.eq_ignore_ascii_case("none") || text.eq_ignore_ascii_case("ohne") {
        return "";
    }
    text
}

fn read_material(text: &str) -> Result<String, Message> {
    material(material_name(text))
}

impl Usual for UsualMaterials {
    const RULES: &'static [Rule<Self>] = &[];
    const WORDS: &'static [Word<Self>] = &[
        word(
            "new_materials.timber",
            ["Material of single timbers", "Material einzelner Hölzer"],
            [
                "For new timbers without a material of their own; write “none” to leave it unassigned.",
                "Für neue Hölzer ohne eigenes Material; mit „ohne“ bleibt das Material leer.",
            ],
            read_material,
            |own| &mut own.timber,
        ),
        word(
            "new_materials.panel",
            ["Material of single panels", "Material einzelner Platten"],
            [
                "For new panels without a material of their own; write “none” to leave it unassigned.",
                "Für neue Platten ohne eigenes Material; mit „ohne“ bleibt das Material leer.",
            ],
            read_material,
            |own| &mut own.panel,
        ),
    ];

    fn fits(&self) -> Result<(), Message> {
        Ok(())
    }

    fn of(all: &UsualValues) -> &Self {
        &all.materials
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.materials
    }
}

/// Sizes for new hand-placed tenons and their wooden pegs.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualTenons {
    pub thickness: f64,
    pub length: f64,
    pub play: f64,
    pub diameter: f64,
}

impl Default for UsualTenons {
    fn default() -> Self {
        let options = TenonOptions::default();
        Self {
            thickness: options.thickness,
            length: usual_tenon_length(false, TenonDirection::Axis),
            play: options.play,
            diameter: PEG,
        }
    }
}

impl UsualTenons {
    /// Says that a length of the workshop's own was not taken for tenons under slanting timbers. `names` is the
    /// parameter that sets it for one command.
    pub(crate) fn not_on_a_slope(&self, names: Text) -> Option<Message> {
        let depth = workshop_tenon_length(true, TenonDirection::USUAL, self.length);
        if self.length == Self::default().length || self.length == depth {
            return None;
        }
        let say = |language| (mm(depth, language), mm(self.length, language));
        let ((en, own), (de, eigene)) = (say(Language::English), say(Language::German));
        Some(Message::new(
            format!(
                "On slanting timbers a tenon is {en} mm deep, and the {own} mm of the settings count there only with “{}={own}” in the command.",
                names.en
            ),
            format!(
                "Am schrägen Holz ist ein Zapfen {de} mm tief, und die {eigene} mm aus den Einstellungen gelten dort nur mit „{}={eigene}“ im Befehl.",
                names.de
            ),
        ))
    }

    pub(crate) fn answers(&self) -> impl Iterator<Item = (&'static str, &'static str, Value)> {
        ["joint.tenon", "joint.brace"]
            .into_iter()
            .flat_map(|command| {
                [
                    (command, "thickness", json!(self.thickness)),
                    (command, "play", json!(self.play)),
                ]
            })
            .chain(std::iter::once((
                "joint.pegs",
                "diameter",
                json!(self.diameter),
            )))
    }
}

impl Usual for UsualTenons {
    const RULES: &'static [Rule<Self>] = &[
        rule(
            "new_tenons.thickness",
            ["Tenon thickness", "Zapfendicke"],
            ["Thickness of a new tenon.", "Dicke eines neuen Zapfens."],
            (5.0, 500.0),
            |own| &mut own.thickness,
        ),
        rule(
            "new_tenons.length",
            ["Tenon length", "Zapfenlänge"],
            [
                "For straight joints and tenons along the timber. On a slope, flat and square tenons stay 55 mm deep unless the command names a depth.",
                "Für gerade Anschlüsse und Zapfen längs zum Holz. Am schrägen Holz bleiben abgestirnte und rechtwinklige Zapfen 55 mm tief, wenn der Befehl keine Tiefe nennt.",
            ],
            (10.0, 500.0),
            |own| &mut own.length,
        ),
        rule(
            "new_tenons.play",
            ["Play in the mortise", "Spiel im Zapfenloch"],
            [
                "Extra room on each side of the tenon.",
                "Zusätzlicher Platz auf jeder Seite des Zapfens.",
            ],
            (0.0, 50.0),
            |own| &mut own.play,
        ),
        rule(
            "new_tenons.diameter",
            ["Wooden peg diameter", "Holznageldurchmesser"],
            [
                "Diameter when pegging tenons. The usual 20 mm can go down to 16 mm if there is not enough room.",
                "Durchmesser beim Vernageln von Zapfen. Die üblichen 20 mm gehen bei zu wenig Platz auf 16 mm zurück.",
            ],
            (1.0, 60.0),
            |own| &mut own.diameter,
        ),
    ];
    const WORDS: &'static [Word<Self>] = &[];

    fn fits(&self) -> Result<(), Message> {
        Ok(())
    }

    fn of(all: &UsualValues) -> &Self {
        &all.tenons
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.tenons
    }
}

/// Cross-section and leg of the braces made by the standalone brace command.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualBraces {
    pub width: f64,
    pub height: f64,
    pub leg: f64,
}

impl UsualBraces {
    pub(crate) const WIDTH: f64 = 100.0;
    pub(crate) const HEIGHT: f64 = 100.0;
    pub(crate) const LEG: f64 = 700.0;

    pub(crate) fn answers(&self) -> impl Iterator<Item = (&'static str, &'static str, Value)> {
        [
            ("width", self.width),
            ("height", self.height),
            ("leg", self.leg),
        ]
        .into_iter()
        .map(|(name, value)| ("joint.brace", name, json!(value)))
    }
}

impl Default for UsualBraces {
    fn default() -> Self {
        Self {
            width: Self::WIDTH,
            height: Self::HEIGHT,
            leg: Self::LEG,
        }
    }
}

impl Usual for UsualBraces {
    const RULES: &'static [Rule<Self>] = &[
        rule(
            "new_braces.width",
            ["Brace width", "Kopfbandbreite"],
            [
                "Width across the plane of the post and purlin.",
                "Breite quer zur Ebene von Pfosten und Pfette.",
            ],
            (20.0, 1_000.0),
            |own| &mut own.width,
        ),
        rule(
            "new_braces.height",
            ["Brace height", "Kopfbandhöhe"],
            [
                "Height in the plane of the post and purlin.",
                "Höhe in der Ebene von Pfosten und Pfette.",
            ],
            (20.0, 1_000.0),
            |own| &mut own.height,
        ),
        rule(
            "new_braces.leg",
            ["Length of the brace leg", "Kopfband-Schenkellänge"],
            [
                "Distance along the post from the corner to the outer edge of the brace, or to the axis if chosen in the command.",
                "Abstand am Pfosten von der Ecke bis zur Außenkante des Kopfbands, oder bis zur Achse, wenn im Befehl so gewählt.",
            ],
            (1.0, 5_000.0),
            |own| &mut own.leg,
        ),
    ];
    const WORDS: &'static [Word<Self>] = &[];

    fn fits(&self) -> Result<(), Message> {
        // At 45° with the leg to the outer edge, both halves of the section occupy
        // height / sin(45°) along the post. Leave the same 1 mm as the brace construction.
        let least = self.height * std::f64::consts::SQRT_2 + 1.0;
        if self.leg >= least {
            return Ok(());
        }
        Err(Message::new(
            "The usual brace leg is too short for that height in a square corner.",
            "Der übliche Kopfband-Schenkel ist für diese Höhe im rechten Eck zu kurz.",
        ))
    }

    fn of(all: &UsualValues) -> &Self {
        &all.braces
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.braces
    }
}

/// Diameters of the fasteners that somebody sets by hand. Those of details, rules and carports have their own.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualFasteners {
    pub bolt: f64,
    pub dowel: f64,
    pub screw: f64,
}

impl Default for UsualFasteners {
    fn default() -> Self {
        Self {
            bolt: usual_diameter(FastenerKind::Bolt),
            dowel: usual_diameter(FastenerKind::Dowel),
            screw: usual_diameter(FastenerKind::Screw),
        }
    }
}

impl UsualFasteners {
    pub(crate) fn diameter(&self, kind: FastenerKind) -> f64 {
        match kind {
            FastenerKind::Bolt | FastenerKind::Rod | FastenerKind::Bore => self.bolt,
            FastenerKind::Dowel => self.dowel,
            FastenerKind::Peg => crate::pegs::PEG,
            FastenerKind::Screw => self.screw,
        }
    }

    /// Says that a carport does not go by a diameter of the workshop's own.
    pub(crate) fn not_on_a_carport(&self, kind: FastenerKind) -> Option<Message> {
        let (own, taken) = (self.diameter(kind), usual_diameter(kind));
        if own == taken {
            return None;
        }
        let say = |language| (mm(taken, language), mm(own, language));
        let ((en, own), (de, eigene)) = (say(Language::English), say(Language::German));
        Some(Message::new(
            format!(
                "The rafters of a carport are held with {en} mm, and the {own} mm of the settings count there only with “diameter={own}” in the command."
            ),
            format!(
                "Die Sparren eines Carports werden mit {de} mm Durchmesser befestigt, und die {eigene} mm aus den Einstellungen gelten dort nur mit „durchmesser={eigene}“ im Befehl."
            ),
        ))
    }

    pub(crate) fn answers(&self) -> impl Iterator<Item = (&'static str, &'static str, Value)> {
        let by_kind = json!({
            "bolt": self.bolt, "rod": self.bolt, "bore": self.bolt, "dowel": self.dowel, "screw": self.screw,
        });
        ["fastener.create", "fastener.crossings"]
            .into_iter()
            .map(move |command| (command, "diameter", by_kind.clone()))
    }
}

impl Usual for UsualFasteners {
    const RULES: &'static [Rule<Self>] = &[
        rule(
            "new_fasteners.bolt",
            ["Diameter of bolts", "Durchmesser von Bolzen"],
            [
                "For bolts, threaded rods and holes that you set yourself.",
                "Für Bolzen, Gewindestangen und Bohrungen, die du selbst setzt.",
            ],
            (4.0, 60.0),
            |own| &mut own.bolt,
        ),
        rule(
            "new_fasteners.dowel",
            ["Diameter of steel dowels", "Durchmesser von Stabdübeln"],
            [
                "For dowels that you set yourself. Wooden pegs in tenons have a row of their own.",
                "Für Stabdübel, die du selbst setzt. Holznägel in Zapfen haben eine eigene Zeile.",
            ],
            (4.0, 60.0),
            |own| &mut own.dowel,
        ),
        rule(
            "new_fasteners.screw",
            ["Diameter of screws", "Durchmesser von Schrauben"],
            [
                "For screws that you set yourself. Those of details and screw plans keep what is said there.",
                "Für Schrauben, die du selbst setzt. In Details und Schraubplänen gilt, was dort steht.",
            ],
            (3.0, 30.0),
            |own| &mut own.screw,
        ),
    ];
    const WORDS: &'static [Word<Self>] = &[];

    fn fits(&self) -> Result<(), Message> {
        Ok(())
    }

    fn of(all: &UsualValues) -> &Self {
        &all.fasteners
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.fasteners
    }
}

/// Of the panels that somebody draws one by one.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualPanels {
    pub thickness: f64,
}

impl UsualPanels {
    pub(crate) const THICKNESS: f64 = 18.0;

    /// The thickness of a new panel: the word in the command or its preset, else the setting.
    pub(crate) fn thickness(&self, args: &Args) -> f64 {
        args.given_number("thickness").unwrap_or(self.thickness)
    }

    pub(crate) fn answers(&self) -> impl Iterator<Item = (&'static str, &'static str, Value)> {
        let thickness = self.thickness;
        [
            "panel.create",
            "panel.rectangle",
            "panel.outline",
            "plan.outline",
        ]
        .into_iter()
        .map(move |command| (command, "thickness", json!(thickness)))
    }
}

impl Default for UsualPanels {
    fn default() -> Self {
        Self {
            thickness: Self::THICKNESS,
        }
    }
}

impl Usual for UsualPanels {
    const RULES: &'static [Rule<Self>] = &[rule(
        "new_panels.thickness",
        ["Panel thickness", "Plattendicke"],
        [
            "For new single panels. Walls, floors and roofs have their layers.",
            "Für neue einzelne Platten. Wände, Decken und Dächer haben ihre Schichten.",
        ],
        (1.0, 500.0),
        |own| &mut own.thickness,
    )];
    const WORDS: &'static [Word<Self>] = &[];

    fn fits(&self) -> Result<(), Message> {
        Ok(())
    }

    fn of(all: &UsualValues) -> &Self {
        &all.panels
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.panels
    }
}
