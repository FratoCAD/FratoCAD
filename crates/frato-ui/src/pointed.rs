//! The parts that a message names, so that a button can show them: `#12 Ständer`, `Verbindung #3`, `Wand 2`.

use frato_command::Language;

use crate::input;
use crate::prompt::Request;
use crate::snapshot::Snapshot;

/// A part, a joint or a construction in the German text of a message. The English text names the same ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Named {
    Element(u64),
    Joint(u64),
    /// By its title: `Wand 2`, or `Wand 2 / 1` for a piece it is taken apart into.
    Unit(String),
}

/// The words before the number of a construction, as they stand in its title.
const UNITS: [&str; 10] = [
    "Wand",
    "Dach",
    "Decke",
    "Treppe",
    "Fenster",
    "Tür",
    "Carport",
    "Terrassendach",
    "Umwehrung",
    "Fachwerkwand",
];

/// The words for one joint, with its number directly behind them.
const JOINTS: [&str; 5] = ["Verbindung", "Bohrung", "Schnitt", "Bolzen", "Kreuzung"];

/// Behind these it is open whose numbers follow, and so it is behind one of [`JOINTS`] without a number.
const MANY_JOINTS: [&str; 5] = [
    "Verbindungen",
    "Bohrungen",
    "Schnitte",
    "Schnitten",
    "Kreuzungen",
];

/// After these a number is a measure.
const MEASURES: [&str; 8] = ["mm", "cm", "m", "kg", "°", "%", "×", "x"];

/// The way of a message has the numbers of what it changes under these names.
const PARAMS: [(&str, &str); 4] = [
    ("wall", "Wand"),
    ("roof", "Dach"),
    ("floor", "Decke"),
    ("stair", "Treppe"),
];

/// Whether this line runs as it stands and takes nothing apart or away: only then it gets a button.
pub(crate) fn is_to_run(line: &str, snapshot: &Snapshot, language: Language) -> bool {
    let read = input::line(&snapshot.specs, line, &snapshot.context(language, None));
    read.is_ok_and(|read| !read.given.is_empty() && !input::is_final(read.spec))
}

/// What a German text names for certain, without the lines in its quotes. In doubt it names nothing: a button that
/// shows the wrong part is worse than none.
pub(crate) fn named(text: &str) -> Vec<Named> {
    text.lines().flat_map(named_in_line).collect()
}

fn named_in_line(text: &str) -> Vec<Named> {
    let mut quoted = false;
    let open: String = text
        .chars()
        .map(|sign| {
            let was_quoted = quoted;
            match sign {
                '„' => quoted = true,
                '“' | '”' => quoted = false,
                _ => {}
            }
            // Whatever stands there parts a word from its number.
            if quoted || was_quoted { '|' } else { sign }
        })
        .collect();
    let words: Vec<&str> = open.split_whitespace().collect();
    let word = |index: usize| words.get(index).copied().unwrap_or_default();
    let bare = |index: usize| word(index).trim_start_matches('(');
    let marked = |index: usize| bare(index).strip_prefix('#').and_then(number);
    let is_joint = |index: usize| JOINTS.contains(&bare(index));
    let is_loose = |index: usize| {
        let bare = word(index).trim_matches(|sign: char| !sign.is_alphanumeric());
        MANY_JOINTS.contains(&bare) || JOINTS.contains(&bare) && marked(index + 1).is_none()
    };
    let has_loose = (0..words.len()).any(is_loose);
    let mut found = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let here = index;
        index += 1;
        if is_joint(here)
            && let Some(joint) = marked(index)
        {
            found.push(Named::Joint(joint));
            index += 1;
            // `Verbindung #3, #4`: the next one is hardly a timber.
            while matches!(word(index), "und" | "oder") || marked(index).is_some() {
                index += 1;
            }
        } else if let Some(element) = marked(here) {
            // `#8 Ständer`, with nothing between the number and the name.
            let is_closed = !bare(here).ends_with(|sign: char| sign.is_ascii_digit());
            let has_name = !is_closed && word(index).starts_with(char::is_uppercase);
            if has_name || !has_loose {
                found.push(Named::Element(element));
            }
            if has_name {
                // The name can be that of a wall.
                index += 1;
            }
        } else if let Some(title) = UNITS.iter().find(|title| **title == bare(here))
            && let Some(own) = number(word(index))
        {
            index += 1;
            if MEASURES.iter().any(|unit| word(index).starts_with(unit)) {
                continue;
            }
            let piece = (word(index) == "/").then(|| number(word(index + 1)));
            found.push(Named::Unit(match piece.flatten() {
                Some(piece) => format!("{title} {own} / {piece}"),
                None => format!("{title} {own}"),
            }));
        }
    }
    found
}

/// The number at the beginning of a word, if only punctuation follows: no `2,5` and no `45°`.
fn number(word: &str) -> Option<u64> {
    let rest = word.trim_start_matches(|sign: char| sign.is_ascii_digit());
    let digits = word.strip_suffix(rest)?;
    let ends = rest.chars().all(|sign| ",.;:!?)".contains(sign));
    ends.then(|| digits.parse().ok()).flatten()
}

impl Named {
    /// Whether it is in the drawing and nothing else has its title as a name of its own.
    pub fn is_certain(&self, snapshot: &Snapshot) -> bool {
        let Self::Unit(title) = self else {
            return !self.elements(snapshot).is_empty();
        };
        let is_it = |name: &str| name.trim().eq_ignore_ascii_case(title);
        let mut units = snapshot.named_units.iter();
        let is_taken = units.any(|unit| is_it(&unit.name) && unit.title.de != *title)
            || snapshot.elements.iter().any(|own| is_it(&own.name))
            || snapshot.assemblies.iter().any(|own| is_it(&own.name));
        !is_taken && !self.elements(snapshot).is_empty()
    }

    /// The timbers and sheets it stands for. None if it is not in the drawing.
    pub fn elements(&self, snapshot: &Snapshot) -> Vec<u64> {
        let elements = match self {
            Self::Element(id) => vec![*id],
            Self::Joint(id) => {
                let joint = snapshot.joint(*id);
                joint.map_or_else(Vec::new, |joint| joint.elements.clone())
            }
            Self::Unit(title) => {
                let unit = snapshot.named_units.iter();
                let unit = unit.clone().find(|unit| unit.title.de == *title);
                unit.map_or_else(Vec::new, |unit| unit.elements.clone())
            }
        };
        let is_there = |id: &u64| snapshot.element(*id).is_some();
        elements.into_iter().filter(is_there).collect()
    }
}

/// Whether the wall, roof, floor or stair that a command is about is still in the drawing.
pub(crate) fn is_there(request: &Request, snapshot: &Snapshot) -> bool {
    PARAMS.iter().all(|(name, title)| {
        let number = request.params.get(name).and_then(|value| value.as_u64());
        number.is_none_or(|number| {
            let title = format!("{title} {number}");
            let mut units = snapshot.named_units.iter();
            units.any(|unit| unit.title.de == title)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_names_parts_joints_and_constructions_but_no_measures() {
        let unit = |title: &str| Named::Unit(title.to_owned());
        let cases = [
            (
                "Stehen geblieben: #8 Ständer, #9 (Wand 2).",
                vec![Named::Element(8), Named::Element(9), unit("Wand 2")],
            ),
            (
                "Verbindung #3, #4 an #12 Sparren, Bohrung #5: in #13.",
                vec![
                    Named::Joint(3),
                    Named::Element(12),
                    Named::Joint(5),
                    Named::Element(13),
                ],
            ),
            // Joint 3 is no timber 3.
            ("Die Verbindungen #3 und #5 sind jetzt eine: #3", Vec::new()),
            (
                "Schnitte, die entfallen sind: #7 Sparren, #8",
                vec![Named::Element(7)],
            ),
            // One part is no wall 1.
            (
                "Die Balken von Decke 2 folgen den Wänden: 1 Teil neu",
                vec![unit("Decke 2")],
            ),
            (
                "Wände 1, 2 und 3 unter Dach 1: „nachziehen wand=4“ oder „wanddaten 5“",
                vec![unit("Dach 1")],
            ),
            ("#8 Wand 3 bleibt.", vec![Named::Element(8)]),
            ("Wand 2 / 1 wiegt 300 kg.", vec![unit("Wand 2 / 1")]),
            (
                "Eine Decke 200 mm dick, Dach 45° geneigt, Wand 2,5 m hoch, 3 Hölzer",
                Vec::new(),
            ),
        ];
        for (text, expected) in cases {
            assert_eq!(named(text), expected, "{text}");
        }
    }
}
