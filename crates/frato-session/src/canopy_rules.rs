//! Sections, distances and joints of a carport or a terrace roof, with their usual values. The table [`CANOPY_RULES`]
//! is the one place that lists them: the commands, the file and the settings go by it.

use frato_command::{Language, Message, number};
use frato_timber::TenonDirection;
use frato_timber::suggest::usual_tenon_length;
use serde::{Deserialize, Serialize};

use crate::usual::{Rule, Usual, UsualValues, Word, material, rule, word};

/// What a canopy is made of. Every value is a usual one and no proof of strength. In millimetres.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanopyRules {
    /// Along the purlins, and square to them.
    pub post_width: f64,
    pub post_depth: f64,
    pub post_spacing: f64,
    pub gap: f64,
    pub purlin_width: f64,
    pub purlin_height: f64,
    pub overhang: f64,
    pub ledger_width: f64,
    pub ledger_height: f64,
    pub rafter_width: f64,
    pub rafter_height: f64,
    pub spacing: f64,
    pub overhang_front: f64,
    pub overhang_back: f64,
    pub edge: f64,
    pub birdsmouth: f64,
    pub brace_width: f64,
    pub brace_height: f64,
    pub leg: f64,
    pub tenon: f64,
    /// How long those of the braces are, if that is another length: as long as nobody names one. Files without it are older or
    /// have a length that was named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brace_tenon: Option<f64>,
    pub tenon_thickness: f64,
    /// Which way the tenons of the braces go. Files without it are older than the choice: their braces keep the way that
    /// they had, whatever is usual now.
    #[serde(default = "along_the_brace", skip_serializing_if = "is_along")]
    pub tenon_direction: TenonDirection,
    pub material: String,
}

fn along_the_brace() -> TenonDirection {
    TenonDirection::Axis
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde asks for a reference
fn is_along(direction: &TenonDirection) -> bool {
    *direction == along_the_brace()
}

impl Default for CanopyRules {
    fn default() -> Self {
        Self {
            post_width: 140.0,
            post_depth: 140.0,
            post_spacing: 3500.0,
            gap: 0.0,
            purlin_width: 140.0,
            purlin_height: 240.0,
            overhang: 650.0,
            ledger_width: 80.0,
            ledger_height: 200.0,
            rafter_width: 80.0,
            rafter_height: 200.0,
            spacing: 800.0,
            overhang_front: 400.0,
            overhang_back: 400.0,
            edge: 40.0,
            birdsmouth: 20.0,
            brace_width: 100.0,
            brace_height: 100.0,
            leg: 600.0,
            tenon: usual_tenon_length(false, TenonDirection::USUAL),
            brace_tenon: Some(usual_tenon_length(true, TenonDirection::USUAL)),
            tenon_thickness: 40.0,
            tenon_direction: TenonDirection::USUAL,
            material: "C24".to_owned(),
        }
    }
}

const SECTION: (f64, f64) = (20.0, 1_000.0);
const REACH: (f64, f64) = (0.0, 5_000.0);
/// What stays of a purlin above the tenon of a post, in mm.
const WOOD_OVER_TENON: f64 = 20.0;

pub(crate) const POST_WIDTH: Rule<CanopyRules> = rule(
    "post_width",
    [
        "Width of posts (along the purlin)",
        "Pfostenbreite (längs der Pfette)",
    ],
    [
        "Seen from the front. A usual size, no proof of strength.",
        "Von vorn gesehen. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.post_width,
);
pub(crate) const POST_DEPTH: Rule<CanopyRules> = rule(
    "post_depth",
    [
        "Depth of posts (square to the purlin)",
        "Pfostentiefe (quer zur Pfette)",
    ],
    [
        "Seen from the side. A usual size, no proof of strength.",
        "Von der Seite gesehen. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.post_depth,
);
pub(crate) const POST_SPACING: Rule<CanopyRules> = rule(
    "post_spacing",
    ["Greatest distance of posts", "Größter Pfostenabstand"],
    [
        "From middle to middle. The number of posts follows from it.",
        "Von Mitte zu Mitte. Daraus folgt, wie viele Pfosten es werden.",
    ],
    (200.0, 20_000.0),
    |own| &mut own.post_spacing,
);
pub(crate) const GAP: Rule<CanopyRules> = rule(
    "gap",
    ["Gap between post and floor", "Luft unter den Pfosten"],
    [
        "Room for a steel foot that you set yourself. 0 is without.",
        "Platz für einen Pfostenträger, den du selbst setzt. 0 ist ohne.",
    ],
    (0.0, 1_000.0),
    |own| &mut own.gap,
);
pub(crate) const PURLIN_WIDTH: Rule<CanopyRules> = rule(
    "purlin_width",
    ["Width of purlins", "Pfettenbreite"],
    [
        "A usual size, no proof of strength.",
        "Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.purlin_width,
);
pub(crate) const PURLIN_HEIGHT: Rule<CanopyRules> = rule(
    "purlin_height",
    ["Height of purlins", "Pfettenhöhe"],
    [
        "A usual size, no proof of strength.",
        "Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.purlin_height,
);
pub(crate) const OVERHANG: Rule<CanopyRules> = rule(
    "overhang",
    ["Purlins beyond the outer posts", "Pfettenüberstand"],
    [
        "How far purlins go on beside the outer posts.",
        "So weit gehen die Pfetten seitlich über die Eckpfosten hinaus.",
    ],
    REACH,
    |own| &mut own.overhang,
);
pub(crate) const LEDGER_WIDTH: Rule<CanopyRules> = rule(
    "ledger_width",
    ["Thickness of the ledger", "Dicke des Streichbalkens"],
    [
        "The timber flat against the house, measured away from the wall.",
        "Das Holz flach am Haus, von der Wand weg gemessen.",
    ],
    SECTION,
    |own| &mut own.ledger_width,
);
pub(crate) const LEDGER_HEIGHT: Rule<CanopyRules> = rule(
    "ledger_height",
    ["Height of the ledger", "Höhe des Streichbalkens"],
    [
        "The timber flat against the house. A usual size, no proof of strength.",
        "Das Holz flach am Haus. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.ledger_height,
);
pub(crate) const RAFTER_WIDTH: Rule<CanopyRules> = rule(
    "rafter_width",
    ["Width of rafters", "Sparrenbreite"],
    [
        "A usual size, no proof of strength.",
        "Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.rafter_width,
);
pub(crate) const RAFTER_HEIGHT: Rule<CanopyRules> = rule(
    "rafter_height",
    ["Height of rafters", "Sparrenhöhe"],
    [
        "A usual size, no proof of strength.",
        "Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.rafter_height,
);
pub(crate) const SPACING: Rule<CanopyRules> = rule(
    "spacing",
    ["Greatest distance of rafters", "Größter Sparrenabstand"],
    [
        "From middle to middle. The rafters are spread evenly.",
        "Von Mitte zu Mitte. Die Sparren werden gleichmäßig verteilt.",
    ],
    (50.0, 5_000.0),
    |own| &mut own.spacing,
);
pub(crate) const OVERHANG_FRONT: Rule<CanopyRules> = rule(
    "overhang_front",
    ["Rafters beyond the front purlin", "Sparrenüberstand vorn"],
    [
        "Level, from the front purlin to the end of the rafters.",
        "Waagerecht von der vorderen Pfette bis zum Sparrenende.",
    ],
    REACH,
    |own| &mut own.overhang_front,
);
pub(crate) const OVERHANG_BACK: Rule<CanopyRules> = rule(
    "overhang_back",
    ["Rafters beyond the back purlin", "Sparrenüberstand hinten"],
    [
        "Level, from the back purlin to the end of the rafters. On a wall they end at the wall.",
        "Waagerecht von der hinteren Pfette bis zum Sparrenende. Am Haus enden sie an der Wand.",
    ],
    REACH,
    |own| &mut own.overhang_back,
);
pub(crate) const EDGE: Rule<CanopyRules> = rule(
    "edge",
    [
        "First rafter from the end of the purlin",
        "Erster Sparren ab Pfettenende",
    ],
    [
        "Between the end of the purlin and the outer rafter.",
        "Zwischen dem Ende der Pfette und dem äußeren Sparren.",
    ],
    REACH,
    |own| &mut own.edge,
);
pub(crate) const BIRDSMOUTH: Rule<CanopyRules> = rule(
    "birdsmouth",
    ["Depth of the birdsmouths", "Kerventiefe"],
    [
        "Square to the rafter, at most half of its height.",
        "Rechtwinklig zum Sparren, höchstens seine halbe Höhe.",
    ],
    (1.0, 500.0),
    |own| &mut own.birdsmouth,
);
pub(crate) const BRACE_WIDTH: Rule<CanopyRules> = rule(
    "brace_width",
    ["Width of braces", "Kopfbandbreite"],
    [
        "Square to the purlin. A usual size, no proof of strength.",
        "Quer zur Pfette. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.brace_width,
);
pub(crate) const BRACE_HEIGHT: Rule<CanopyRules> = rule(
    "brace_height",
    ["Height of braces", "Kopfbandhöhe"],
    [
        "Seen from the front. A usual size, no proof of strength.",
        "Von vorn gesehen. Ein übliches Maß, kein statischer Nachweis.",
    ],
    SECTION,
    |own| &mut own.brace_height,
);
pub(crate) const LEG: Rule<CanopyRules> = rule(
    "leg",
    [
        "Leg of the braces (0: none)",
        "Schenkel der Kopfbänder (0: keine)",
    ],
    [
        "From the corner down the post to the outer edge of the brace. 0 leaves the braces out.",
        "Vom Eck am Pfosten hinunter bis zur Außenkante des Kopfbands. 0 lässt die Kopfbänder weg.",
    ],
    (0.0, 5_000.0),
    |own| &mut own.leg,
);
pub(crate) const TENON: Rule<CanopyRules> = rule(
    "tenon",
    [
        "Length of tenons (left out: 80, of braces 55; 0: none)",
        "Zapfenlänge (ohne Angabe 80, an Kopfbändern 55; 0: keine)",
    ],
    [
        "A length that you name is that of the braces too. As long as it is the usual 80, they get 55, which is as deep at 45 degrees as 80 along the brace. 0 leaves the tenons out.",
        "Eine eigene Länge gilt auch für die Kopfbänder. Solange es die üblichen 80 sind, bekommen sie 55, bei 45 Grad so tief wie 80 längs im Kopfband. 0 lässt die Zapfen weg.",
    ],
    (0.0, 500.0),
    |own| &mut own.tenon,
);
pub(crate) const TENON_THICKNESS: Rule<CanopyRules> = rule(
    "tenon_thickness",
    ["Thickness of tenons", "Zapfendicke"],
    ["Of posts and braces.", "An Pfosten und Kopfbändern."],
    (5.0, 500.0),
    |own| &mut own.tenon_thickness,
);

/// Every number of [`CanopyRules`], in the order in which people read them.
pub static CANOPY_RULES: [Rule<CanopyRules>; 21] = [
    POST_WIDTH,
    POST_DEPTH,
    POST_SPACING,
    GAP,
    PURLIN_WIDTH,
    PURLIN_HEIGHT,
    OVERHANG,
    LEDGER_WIDTH,
    LEDGER_HEIGHT,
    RAFTER_WIDTH,
    RAFTER_HEIGHT,
    SPACING,
    OVERHANG_FRONT,
    OVERHANG_BACK,
    EDGE,
    BIRDSMOUTH,
    BRACE_WIDTH,
    BRACE_HEIGHT,
    LEG,
    TENON,
    TENON_THICKNESS,
];

static WORDS: [Word<CanopyRules>; 1] = [word(
    "canopy.material",
    ["Material", "Material"],
    [
        "Of all timbers of a new carport or terrace roof.",
        "Aller Hölzer eines neuen Carports oder Terrassendachs.",
    ],
    material,
    |own| &mut own.material,
)];

impl CanopyRules {
    /// The length of the tenons of the braces. Along the brace the usual one is that of all.
    pub(crate) fn of_braces(&self) -> f64 {
        let own = self.brace_tenon.filter(|_| self.tenon > 0.0);
        own.filter(|_| self.tenon_direction != TenonDirection::Axis)
            .unwrap_or(self.tenon)
    }
}

impl Usual for CanopyRules {
    const RULES: &'static [Rule<Self>] = &CANOPY_RULES;
    const WORDS: &'static [Word<Self>] = &WORDS;

    fn named(&mut self, name: &str, is_usual: bool) {
        if name == "tenon" {
            self.brace_tenon = Self::default().brace_tenon.filter(|_| is_usual);
        }
    }

    fn of(all: &UsualValues) -> &Self {
        &all.canopy
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.canopy
    }

    fn fits(&self) -> Result<(), Message> {
        if self.birdsmouth > self.rafter_height / 2.0 {
            return Err(Message::new(
                "The birdsmouths would take more than half of the rafters.",
                "Die Kerven würden mehr als die halbe Sparrenhöhe wegnehmen.",
            ));
        }
        let deepest = self.purlin_height - WOOD_OVER_TENON;
        if self.tenon > deepest {
            let say = |language| [self.tenon, deepest].map(|value| number(value, 1, language));
            let ([is, most], [ist, bis]) = (say(Language::English), say(Language::German));
            return Err(Message::new(
                format!(
                    "The tenons are {is} mm long, but these purlins take {most} mm at most, so that some wood stays above them."
                ),
                format!(
                    "Die Zapfen sind {ist} mm lang, in diese Pfetten gehen höchstens {bis} mm, damit darüber noch Holz bleibt."
                ),
            ));
        }
        Ok(())
    }
}
