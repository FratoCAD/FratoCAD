//! Sections, distances and joints of a timber-framed wall, with their usual values. The table [`TIMBERWALL_RULES`] is the
//! one place that lists them: the commands, the file and the settings go by it.

use frato_command::Message;
use frato_timber::TenonDirection;
use serde::{Deserialize, Serialize};

use crate::pegs::{PEG, THINNER_PEG};
use crate::usual::{Rule, Usual, UsualValues, Word, material, rule, word};

/// What a timber-framed wall is made of. Every value is a usual one and no proof of strength. In millimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimberwallRules {
    /// Of the wall and so across it of every timber. All other sizes are seen from the front.
    pub thickness: f64,
    pub sill_height: f64,
    pub plate_height: f64,
    pub post_width: f64,
    pub corner_width: f64,
    pub rail_height: f64,
    pub brace_width: f64,
    pub post_spacing: f64,
    pub rail_spacing: f64,
    pub brace_gap: f64,
    pub tenon: f64,
    pub tenon_thickness: f64,
    /// Which way the tenons of the braces go: `Square` or `Flat`, so that the plate comes down on them from above. Files
    /// without it are older than the choice.
    #[serde(
        default = "square_to_the_sill",
        skip_serializing_if = "is_square_to_the_sill"
    )]
    pub tenon_direction: TenonDirection,
    pub pins: f64,
    /// So wide are the holes where one of `pins` has no room, as long as nobody names a width. Files without it are older or
    /// have a width that was named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinner_pins: Option<f64>,
    pub material: String,
}

fn square_to_the_sill() -> TenonDirection {
    TenonDirection::Square
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde asks for a reference
fn is_square_to_the_sill(direction: &TenonDirection) -> bool {
    *direction == square_to_the_sill()
}

impl Default for TimberwallRules {
    fn default() -> Self {
        Self {
            thickness: 140.0,
            sill_height: 160.0,
            plate_height: 160.0,
            post_width: 140.0,
            corner_width: 160.0,
            rail_height: 120.0,
            brace_width: 140.0,
            post_spacing: 1100.0,
            rail_spacing: 1100.0,
            brace_gap: 100.0,
            tenon: 60.0,
            tenon_thickness: 40.0,
            tenon_direction: TenonDirection::USUAL,
            pins: PEG,
            thinner_pins: Some(THINNER_PEG),
            material: "C24".to_owned(),
        }
    }
}

const SECTION: (f64, f64) = (20.0, 1_000.0);

pub(crate) const THICKNESS: Rule<TimberwallRules> = rule(
    "timberwall.thickness",
    ["Thickness of the wall", "Dicke der Wand"],
    [
        "As wide are all its timbers, flush outside and inside. A usual size, no proof of strength.",
        "So breit sind alle Hölzer, außen und innen bündig. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.thickness,
);
pub(crate) const SILL_HEIGHT: Rule<TimberwallRules> = rule(
    "timberwall.sill_height",
    ["Height of the sill", "Höhe der Schwelle"],
    [
        "A usual size, no proof of strength.",
        "Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.sill_height,
);
pub(crate) const PLATE_HEIGHT: Rule<TimberwallRules> = rule(
    "timberwall.plate_height",
    ["Height of the plate", "Höhe des Rähms"],
    [
        "A usual size, no proof of strength.",
        "Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.plate_height,
);
pub(crate) const POST_WIDTH: Rule<TimberwallRules> = rule(
    "timberwall.post_width",
    ["Width of posts", "Breite der Stiele"],
    [
        "Seen from the front. A usual size, no proof of strength.",
        "Von vorn gesehen. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.post_width,
);
pub(crate) const CORNER_WIDTH: Rule<TimberwallRules> = rule(
    "timberwall.corner_width",
    ["Width of corner posts", "Breite der Eckstiele"],
    [
        "At corners and at the ends of a wall, seen from the front.",
        "An Ecken und Wandenden, von vorn gesehen.",
    ],
    SECTION,
    |own| &mut own.corner_width,
);
pub(crate) const RAIL_HEIGHT: Rule<TimberwallRules> = rule(
    "timberwall.rail_height",
    ["Height of rails", "Höhe der Riegel"],
    [
        "A usual size, no proof of strength.",
        "Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.rail_height,
);
pub(crate) const BRACE_WIDTH: Rule<TimberwallRules> = rule(
    "timberwall.brace_width",
    ["Width of braces", "Breite der Streben"],
    [
        "Seen from the front. A usual size, no proof of strength.",
        "Von vorn gesehen. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.brace_width,
);
pub(crate) const POST_SPACING: Rule<TimberwallRules> = rule(
    "timberwall.post_spacing",
    ["Greatest distance of posts", "Größter Stielabstand"],
    [
        "From middle to middle. Between corners and openings the posts are spread evenly.",
        "Von Mitte zu Mitte. Zwischen Ecken und Öffnungen werden die Stiele gleichmäßig verteilt.",
    ],
    (200.0, 10_000.0),
    |own| &mut own.post_spacing,
);
pub(crate) const RAIL_SPACING: Rule<TimberwallRules> = rule(
    "timberwall.rail_spacing",
    ["Greatest height between rails", "Größter Riegelabstand"],
    [
        "The clear height of the wall gets one row of rails less than it holds pieces of this height.",
        "Die lichte Wandhöhe wird in Stücke bis zu dieser Höhe geteilt. Zwischen ihnen liegen die Riegel.",
    ],
    (200.0, 10_000.0),
    |own| &mut own.rail_spacing,
);
pub(crate) const BRACE_GAP: Rule<TimberwallRules> = rule(
    "timberwall.brace_gap",
    ["Gap between brace and post", "Abstand Strebe zum Stiel"],
    [
        "At sill and plate, so that the tenons stay apart.",
        "An Schwelle und Rähm, damit sich die Zapfen nicht treffen.",
    ],
    (0.0, 2_000.0),
    |own| &mut own.brace_gap,
);
pub(crate) const TENON: Rule<TimberwallRules> = rule(
    "timberwall.tenon",
    ["Length of tenons", "Zapfenlänge"],
    [
        "Of posts, rails and braces.",
        "An Stielen, Riegeln und Streben.",
    ],
    (10.0, 500.0),
    |own| &mut own.tenon,
);
pub(crate) const TENON_THICKNESS: Rule<TimberwallRules> = rule(
    "timberwall.tenon_thickness",
    ["Thickness of tenons", "Zapfendicke"],
    [
        "Of posts, rails and braces.",
        "An Stielen, Riegeln und Streben.",
    ],
    (5.0, 500.0),
    |own| &mut own.tenon_thickness,
);
pub(crate) const PINS: Rule<TimberwallRules> = rule(
    "timberwall.pins",
    [
        "Wooden pegs (left out: 20, or 16 where that has no room; 0: none)",
        "Holznägel (ohne Angabe 20, wo das nicht passt 16; 0: keine)",
    ],
    [
        "Diameter of the hole through each tenon. As long as it is the usual 20, a tenon without room for it gets 16.",
        "Durchmesser der Bohrung durch jeden Zapfen. Solange es die üblichen 20 sind, bekommt ein Zapfen ohne Platz dafür 16.",
    ],
    (0.0, 60.0),
    |own| &mut own.pins,
);

/// Every number of [`TimberwallRules`], in the order in which people read them.
pub static TIMBERWALL_RULES: [Rule<TimberwallRules>; 13] = [
    THICKNESS,
    SILL_HEIGHT,
    PLATE_HEIGHT,
    POST_WIDTH,
    CORNER_WIDTH,
    RAIL_HEIGHT,
    BRACE_WIDTH,
    POST_SPACING,
    RAIL_SPACING,
    BRACE_GAP,
    TENON,
    TENON_THICKNESS,
    PINS,
];

static WORDS: [Word<TimberwallRules>; 1] = [word(
    "timberwall.material",
    ["Material", "Material"],
    [
        "Of all timbers of a new timber-framed wall.",
        "Aller Hölzer einer neuen Fachwerkwand.",
    ],
    material,
    |own| &mut own.material,
)];

impl Usual for TimberwallRules {
    const RULES: &'static [Rule<Self>] = &TIMBERWALL_RULES;
    const WORDS: &'static [Word<Self>] = &WORDS;

    fn named(&mut self, name: &str, is_usual: bool) {
        if name == "pins" {
            self.thinner_pins = is_usual.then_some(THINNER_PEG);
        }
    }

    fn of(all: &UsualValues) -> &Self {
        &all.timberwall
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.timberwall
    }

    fn fits(&self) -> Result<(), Message> {
        if self.tenon_thickness > self.thickness - 20.0 {
            return Err(Message::new(
                "The tenons are too thick for this wall: at least 10 mm stay on either side.",
                "Die Zapfen sind zu dick für diese Wand: Auf jeder Seite bleiben mindestens 10 mm.",
            ));
        }
        if self.tenon_direction == TenonDirection::Axis {
            return Err(Message::new(
                "The tenons of the braces cannot go along the braces here: the plate would not come down on them from above.",
                "Die Zapfen der Streben können hier nicht längs der Streben gehen: Das Rähm ließe sich nicht von oben aufsetzen.",
            ));
        }
        Ok(())
    }
}
