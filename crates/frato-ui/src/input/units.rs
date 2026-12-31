//! Walls, windows, roofs and so on by the names they have in the lists: `wählen Fenster 1` means all its timbers.

use std::ops::Range;

use frato_command::{Language, Message};
use serde_json::Value;

use super::{Context, InputError, fold, matches_start, value::names_ids};

/// So many of the same name are told apart in a message.
const MOST_SAID: usize = 5;

/// Something that is made of elements and has a name of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    /// As it stands in the lists.
    pub name: String,
    /// Its kind and its number, `Window 1`, which no other one has.
    pub title: Message,
    /// The ids of its elements.
    pub elements: Vec<u64>,
}

impl Unit {
    fn names(&self) -> [&str; 3] {
        [&self.name, &self.title.de, &self.title.en]
    }

    /// The name that begins with what was typed, that of the lists before the others.
    pub(crate) fn name_like(&self, typed: &str, language: Language) -> Option<&str> {
        let names = [
            self.name.as_str(),
            self.title.get(language),
            &self.title.de,
            &self.title.en,
        ];
        let can_be_typed = |name: &&str| !name.contains(['=', '"', ',', ';']);
        let mut names = names.into_iter().filter(can_be_typed);
        names.find(|name| !name.trim().is_empty() && matches_start(name, typed))
    }
}

/// Spaces and capitals do not count.
fn plain(name: &str) -> String {
    fold(name).split_whitespace().collect()
}

fn called<'a>(units: &'a [Unit], name: &str) -> Vec<&'a Unit> {
    let name = plain(name);
    let is_called = |unit: &&Unit| unit.names().iter().any(|own| plain(own) == name);
    if name.is_empty() {
        return Vec::new();
    }
    units.iter().filter(is_called).collect()
}

/// Whether it is written like the name of a unit, there or not: `Wand 9`.
fn is_like_title(text: &str) -> bool {
    const WORDS: [&str; 17] = [
        "wand",
        "fenster",
        "tuer",
        "dach",
        "decke",
        "treppe",
        "wall",
        "window",
        "door",
        "roof",
        "floor",
        "stair",
        "carport",
        "terrassendach",
        "umwehrung",
        "guardrail",
        "fachwerkwand",
    ];
    let folded = fold(text.trim());
    let word = folded.find(|c: char| !c.is_alphabetic());
    let Some((word, number)) = word.and_then(|at| folded.split_at_checked(at)) else {
        return false;
    };
    WORDS.contains(&word)
        && number
            .trim_start()
            .starts_with(|c: char| c.is_ascii_digit())
}

fn unquoted(text: &str) -> Range<usize> {
    let start = text.len() - text.trim_start().len();
    let end = start + text.trim().len();
    let inside = text
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'));
    match inside {
        Some(inside) => start + 1..start + 1 + inside.len(),
        None => start..end,
    }
}

/// The parts of the text between commas and semicolons that are not empty. A name may have a comma itself.
fn parts(text: &str, units: &[Unit]) -> Vec<Range<usize>> {
    let whole = unquoted(text);
    let inside = text.get(whole.clone()).unwrap_or_default();
    if !called(units, inside).is_empty() {
        return vec![whole];
    }
    let mut start = whole.start;
    let mut parts = Vec::new();
    for part in inside.split([',', ';']) {
        let left = part.len() - part.trim_start().len();
        if !part.trim().is_empty() {
            parts.push(start + left..start + left + part.trim().len());
        }
        start += part.len() + 1;
    }
    parts
}

/// Whether the text begins with the name of a unit, or with what looks like one.
pub(super) fn begins_with_unit(text: &str, units: &[Unit]) -> bool {
    let parts = parts(text, units);
    let first = parts.first().and_then(|part| text.get(part.clone()));
    first.is_some_and(|first| is_like_title(first) || !called(units, first).is_empty())
}

/// Whether every part of the text is the name of a unit or the mark of an element, and the first one is a name.
pub(super) fn is_all_known(text: &str, units: &[Unit]) -> bool {
    let is_known = |part: &Range<usize>| {
        let part = text.get(part.clone()).unwrap_or_default();
        part.starts_with('#') && names_ids(part) || !called(units, part).is_empty()
    };
    begins_with_unit(text, units) && parts(text, units).iter().all(is_known)
}

/// The elements of all units that the text names, and those it names by `#12` behind them. `None` if it does not
/// begin with a unit.
pub(super) fn elements_of(
    text: &str,
    context: &Context<'_>,
    by_id: impl Fn(&str) -> Result<Vec<u64>, InputError>,
) -> Option<Result<Value, InputError>> {
    if !begins_with_unit(text, context.units) {
        return None;
    }
    let mut ids: Vec<u64> = Vec::new();
    for at in parts(text, context.units) {
        let part = text.get(at.clone()).unwrap_or_default();
        let found = match called(context.units, part)[..] {
            [only] => Ok(only.elements.clone()),
            [] if part.starts_with('#') => by_id(part).map_err(|error| error.shifted(at.start)),
            [] => Err(unknown(part, at)),
            ref several => Err(ambiguous(part, at, several)),
        };
        match found {
            Ok(found) => ids.extend(found),
            Err(error) => return Some(Err(error)),
        }
    }
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(*id));
    if ids.is_empty() {
        return Some(Err(InputError::new(
            unquoted(text),
            "It has no elements",
            "Dazu gibt es keine Hölzer",
        )));
    }
    Some(Ok(Value::from(ids)))
}

fn unknown(part: &str, at: Range<usize>) -> InputError {
    if names_ids(part) {
        // Behind a wall a bare number could be the next wall as well as a timber.
        return InputError::new(
            at,
            format!("Write #{part} for the element, or the whole name, such as Wall {part}"),
            format!("Schreib #{part} für das Holz oder den ganzen Namen, zum Beispiel Wand {part}"),
        );
    }
    InputError::new(
        at,
        format!("There is no “{part}”"),
        format!("„{part}“ gibt es nicht"),
    )
}

fn ambiguous(part: &str, at: Range<usize>, several: &[&Unit]) -> InputError {
    let titles = |language| {
        let titles = several.iter().take(MOST_SAID);
        let mut titles: Vec<&str> = titles.map(|unit| unit.title.get(language)).collect();
        if several.len() > MOST_SAID {
            titles.push("…");
        }
        titles.join(", ")
    };
    InputError::new(
        at,
        format!("Several are called “{part}”: {}", titles(Language::English)),
        format!("So heißen mehrere: {}", titles(Language::German)),
    )
}
