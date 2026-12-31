//! Measures that no timber has. Whoever forgets to mark the old value types 200240 instead of 240, so every command that
//! gives a part such a measure is refused. What a file holds stays as it is.

use frato_command::{CommandError, Language};
use frato_timber::{Element, ElementId, Kind, Model};

use crate::braces::mm;
use crate::commands::refused;
use crate::lengthening::{Measure, span};

/// Millimetres.
const LONGEST: f64 = 100_000.0;
/// Also of the thickness of a panel.
const THICKEST: f64 = 5_000.0;
/// Two measures that are this close are the same.
const SAME: f64 = 1e-6;

/// The measures of the part that are beyond reason, each with its limit.
fn beyond(element: &Element) -> impl Iterator<Item = (Measure, f64, f64)> + '_ {
    let across = match element.kind {
        Kind::Panel { .. } => LONGEST,
        _ => THICKEST,
    };
    let limits = [
        (Measure::Length, LONGEST),
        (Measure::Width, across),
        (Measure::Height, THICKEST),
    ];
    limits.into_iter().filter_map(|(measure, limit)| {
        let (low, high) = span(element, measure)?;
        let size = high - low;
        (size > limit + SAME).then_some((measure, size, limit))
    })
}

/// Refuses a part that is longer or thicker now than any timber, unless the drawing had one of this measure before.
pub(crate) fn check(before: &Model, after: &Model) -> Result<(), CommandError> {
    let own = before.elements().flat_map(|(_, element)| beyond(element));
    let mut known: Vec<f64> = own.map(|(_, size, _)| size).collect();
    known.sort_by(f64::total_cmp);
    let is_known = |size: f64| {
        let first = known.partition_point(|known| *known < size - SAME);
        known.get(first).is_some_and(|known| *known <= size + SAME)
    };
    let mut all = after
        .elements()
        .flat_map(|(id, element)| beyond(element).map(move |found| (id, element, found)));
    match all.find(|(_, _, (_, size, _))| !is_known(*size)) {
        None => Ok(()),
        Some((id, element, found)) => Err(too_much(before, id, element, found)),
    }
}

fn too_much(
    before: &Model,
    id: ElementId,
    element: &Element,
    (measure, size, limit): (Measure, f64, f64),
) -> CommandError {
    let is_panel = matches!(element.kind, Kind::Panel { .. });
    // A part that is not made has no number.
    let (en, de) = match (before.element(id), element.attributes.name.as_str()) {
        (Some(_), _) => (before.called(id), before.called(id)),
        (None, "") if is_panel => ("The panel".to_owned(), "Die Platte".to_owned()),
        (None, "") => ("The timber".to_owned(), "Das Holz".to_owned()),
        (None, name) => (name.to_owned(), name.to_owned()),
    };
    let (en_how, de_how) = match measure {
        Measure::Length => ("long", "lang"),
        Measure::Width => ("wide", "breit"),
        Measure::Height | Measure::Thickness if is_panel => ("thick", "dick"),
        Measure::Height | Measure::Thickness => ("high", "hoch"),
    };
    let (english, german) = (Language::English, Language::German);
    refused(
        format!(
            "{en} would be {} mm {en_how}; at most {} are possible. Is the measure right?",
            mm(size, english),
            mm(limit, english)
        ),
        format!(
            "{de} wäre {} mm {de_how}, möglich sind höchstens {}. Stimmt das Maß?",
            mm(size, german),
            mm(limit, german)
        ),
    )
}
