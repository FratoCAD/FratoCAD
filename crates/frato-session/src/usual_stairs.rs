//! What new stairs and railings are made of when nobody says otherwise. The limits of the step rule stay the program's own.

use frato_command::{CommandError, Language, Message};
use frato_stair::{GuardRules, Infill, Rules};
use serde_json::{Value, json};

use crate::braces::mm;
use crate::usual::{Rule, Usual, UsualValues, Word, rule};

/// A handrail that lies lower, or balusters further apart, are taken and told (`docs/specs/railing.md`).
const LEAST_HEIGHT: f64 = 900.0;
const MOST_GAP: f64 = 120.0;

/// What is told of a handrail this high and of balusters this far apart, if one of them is beyond what is usual so that
/// nobody falls. None is not looked at.
pub(crate) fn doubt(height: Option<f64>, gap: Option<f64>) -> Option<Message> {
    let mut all = Message::new("", "");
    let mut add = |value: f64, usual: f64, [en, de]: [[&str; 2]; 2]| {
        let say = |language| [value, usual].map(|size| mm(size, language));
        let ([is, limit], [ist, grenze]) = (say(Language::English), say(Language::German));
        let ([before, between], [davor, dazwischen]) = (en, de);
        all.en += &format!("{before} {is} mm, {between} {limit} mm is usual. ");
        all.de += &format!("{davor} {ist} mm, üblich sind {dazwischen} {grenze} mm. ");
    };
    if let Some(height) = height.filter(|height| *height < LEAST_HEIGHT) {
        let words = [
            ["Height of the handrail:", "at least"],
            ["Höhe des Handlaufs:", "mindestens"],
        ];
        add(height, LEAST_HEIGHT, words);
    }
    if let Some(gap) = gap.filter(|gap| *gap > MOST_GAP) {
        let words = [
            ["Room between the balusters:", "at most"],
            ["Abstand der Geländerstäbe:", "höchstens"],
        ];
        add(gap, MOST_GAP, words);
    }
    if all.en.is_empty() {
        return None;
    }
    all.en += "The program does not check what the building rules ask for.";
    all.de += "Was die Bauvorschriften verlangen, prüft das Programm nicht.";
    Some(all)
}

/// Whether there are gaps in it that a child could get through: `baluster_gap` has no meaning for the other fillings.
pub(crate) fn has_gaps(rules: &GuardRules) -> bool {
    matches!(rules.infill, Infill::Balusters | Infill::Rails)
}

/// A refusal of something new that only the sizes of the settings make impossible, with the word that it is so: the command
/// may have no word for them.
pub(crate) fn because_of_settings(why: CommandError, [en, de]: [&str; 2]) -> CommandError {
    let CommandError::Refused(mut message) = why else {
        return why;
    };
    for (text, more) in [(&mut message.en, en), (&mut message.de, de)] {
        if !text.ends_with(['.', '!', '?', '”', '“']) {
            text.push('.');
        }
        text.push(' ');
        text.push_str(more);
    }
    CommandError::Refused(message)
}

/// The sizes of a new stair.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualStairs {
    pub width: f64,
    pub tread_thickness: f64,
    pub string_thickness: f64,
    pub housing: f64,
    pub nosing: f64,
    pub rail_height: f64,
}

impl Default for UsualStairs {
    fn default() -> Self {
        let own = Rules::default();
        Self {
            width: own.width,
            tread_thickness: own.tread_thickness,
            string_thickness: own.string_thickness,
            housing: own.housing,
            nosing: own.nosing,
            rail_height: own.rail_height,
        }
    }
}

impl UsualStairs {
    /// Balusters are the same beside a stair and along an edge.
    pub(crate) fn rules(&self, railings: &UsualRailings) -> Rules {
        Rules {
            width: self.width,
            tread_thickness: self.tread_thickness,
            string_thickness: self.string_thickness,
            housing: self.housing,
            nosing: self.nosing,
            rail_height: self.rail_height,
            baluster: railings.baluster,
            baluster_gap: railings.baluster_gap,
            ..Rules::default()
        }
    }

    pub(crate) fn answers(&self) -> impl Iterator<Item = (&'static str, &'static str, Value)> {
        // The other sizes have no question when a stair is made.
        std::iter::once(("stair.create", "width", json!(self.width)))
    }
}

impl Usual for UsualStairs {
    const RULES: &'static [Rule<Self>] = &[
        rule(
            "new_stairs.width",
            ["Width of stairs", "Laufbreite"],
            [
                "Between the strings of a new stair.",
                "Zwischen den Wangen einer neuen Treppe.",
            ],
            (400.0, 5_000.0),
            |own| &mut own.width,
        ),
        rule(
            "new_stairs.tread_thickness",
            ["Tread thickness", "Trittstufendicke"],
            [
                "Thickness of the treads of a new stair.",
                "Dicke der Trittstufen einer neuen Treppe.",
            ],
            (20.0, 100.0),
            |own| &mut own.tread_thickness,
        ),
        rule(
            "new_stairs.string_thickness",
            ["String thickness", "Wangendicke"],
            [
                "Thickness of the strings of a new stair.",
                "Dicke der Wangen einer neuen Treppe.",
            ],
            (20.0, 100.0),
            |own| &mut own.string_thickness,
        ),
        rule(
            "new_stairs.housing",
            ["Depth of housings", "Einstemmtiefe"],
            [
                "How deep treads and risers are let into closed strings. The beams of a landing leave no room for more than 20 mm.",
                "So tief sitzen Tritt- und Setzstufen in eingestemmten Wangen. Mehr als 20 mm lassen die Balken eines Podests nicht zu.",
            ],
            (5.0, 20.0),
            |own| &mut own.housing,
        ),
        rule(
            "new_stairs.nosing",
            ["Nosing", "Unterschneidung"],
            [
                "How far a tread reaches over the one below.",
                "So weit steht eine Stufe über die darunter vor.",
            ],
            (0.0, 100.0),
            |own| &mut own.nosing,
        ),
        rule(
            "new_stairs.rail_height",
            ["Handrail height on stairs", "Handlaufhöhe"],
            [
                "Upper edge of the handrail on a stair, plumb over the front edges. Balusters are as for railings.",
                "Oberkante des Treppengeländers, senkrecht über den Vorderkanten. Stäbe wie bei den Umwehrungen.",
            ],
            (300.0, 2_000.0),
            |own| &mut own.rail_height,
        ),
    ];
    const WORDS: &'static [Word<Self>] = &[];

    fn fits(&self) -> Result<(), Message> {
        // As much wood is left behind the housings as the stair itself asks for.
        if self.housing <= self.string_thickness - 5.0 {
            return Ok(());
        }
        Err(Message::new(
            "The housings are too deep for the strings: at least 5 mm of wood have to stay behind them.",
            "Die Einstemmtiefe ist zu groß für die Wangen: Dahinter müssen mindestens 5 mm Holz bleiben.",
        ))
    }

    fn of(all: &UsualValues) -> &Self {
        &all.stairs
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.stairs
    }
}

/// The sizes of a new railing along an edge. The balusters are those beside a stair as well.
#[derive(Debug, Clone, PartialEq)]
pub struct UsualRailings {
    pub height: f64,
    pub post: f64,
    pub spacing: f64,
    pub baluster: f64,
    pub baluster_gap: f64,
}

impl Default for UsualRailings {
    fn default() -> Self {
        let own = GuardRules::default();
        Self {
            height: own.height,
            post: own.post,
            spacing: own.spacing,
            baluster: own.baluster,
            baluster_gap: own.baluster_gap,
        }
    }
}

impl UsualRailings {
    pub(crate) fn rules(&self) -> GuardRules {
        GuardRules {
            height: self.height,
            post: self.post,
            spacing: self.spacing,
            baluster: self.baluster,
            baluster_gap: self.baluster_gap,
            ..GuardRules::default()
        }
    }

    pub(crate) fn answers(&self) -> impl Iterator<Item = (&'static str, &'static str, Value)> {
        let values = self.values().into_iter();
        values.map(|(name, value)| ("railing.create", name, value))
    }
}

impl Usual for UsualRailings {
    const RULES: &'static [Rule<Self>] = &[
        rule(
            "new_railings.rail_height",
            ["Handrail height of railings", "Umwehrungshöhe"],
            [
                "Upper edge of the handrail over the floor.",
                "Oberkante des Handlaufs über dem Boden.",
            ],
            (300.0, 2_000.0),
            |own| &mut own.height,
        ),
        rule(
            "new_railings.post",
            ["Post thickness", "Pfostendicke"],
            [
                "Square posts of a railing along an edge. A stair has its own.",
                "Quadratische Pfosten einer Umwehrung. Eine Treppe hat ihre eigenen.",
            ],
            (40.0, 400.0),
            |own| &mut own.post,
        ),
        rule(
            "new_railings.spacing",
            ["Post spacing", "Pfostenabstand"],
            [
                "From middle to middle of two posts at most.",
                "Höchstens so weit stehen zwei Pfosten von Mitte zu Mitte auseinander.",
            ],
            (200.0, 10_000.0),
            |own| &mut own.spacing,
        ),
        rule(
            "new_railings.baluster",
            ["Baluster thickness", "Stabdicke"],
            [
                "Square balusters of railings, also beside a stair.",
                "Quadratische Geländerstäbe, auch an der Treppe.",
            ],
            (10.0, 60.0),
            |own| &mut own.baluster,
        ),
        rule(
            "new_railings.baluster_gap",
            ["Largest gap between balusters", "Stababstand"],
            [
                "Most room between two balusters, also beside a stair, and between lying rails.",
                "Größter freier Abstand zwischen zwei Stäben, auch an der Treppe, und zwischen liegenden Riegeln.",
            ],
            (50.0, 2_000.0),
            |own| &mut own.baluster_gap,
        ),
    ];
    const WORDS: &'static [Word<Self>] = &[];

    fn fits(&self) -> Result<(), Message> {
        if self.baluster > self.post {
            return Err(Message::new(
                "The balusters are thicker than the posts.",
                "Die Geländerstäbe sind dicker als die Pfosten.",
            ));
        }
        if self.spacing <= self.post {
            return Err(Message::new(
                "The posts are thicker than their distance from middle to middle.",
                "Die Pfosten sind dicker als ihr Abstand von Mitte zu Mitte.",
            ));
        }
        Ok(())
    }

    fn of(all: &UsualValues) -> &Self {
        &all.railings
    }

    fn of_mut(all: &mut UsualValues) -> &mut Self {
        &mut all.railings
    }
}

impl UsualValues {
    /// What is taken but told: handrails lower and gaps wider than is usual so that nobody falls.
    pub fn doubts(&self) -> Vec<Message> {
        let railings = doubt(Some(self.railings.height), Some(self.railings.baluster_gap));
        let stairs = doubt(Some(self.stairs.rail_height), None);
        railings.into_iter().chain(stairs).collect()
    }
}
