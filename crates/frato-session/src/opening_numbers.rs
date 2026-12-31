//! One counting for the openings in walls and what stands in them. A window takes the number of its opening, so
//! that the 2 in `Fenster 2` is the 2 of `öffnung opening=2`. Only a further window between the timbers of one
//! opening gets a number of its own, and no opening has that one.
//!
//! Drawings of earlier versions counted both by themselves. There a number may mean two things, and then a command
//! that could reach the wrong window says so. Specification: `docs/specs/window.md`, section 4.

use std::collections::BTreeSet;

use frato_command::{CommandError, Language, Message};
use frato_wall::OpeningId;

use crate::constructions::Constructions;
use crate::params::{Args, bad};
use crate::recipe::{Plans, Recipe};
use crate::walls::plans_of;
use crate::window_follow::opening_in;
use crate::window_plan::WindowPlan;
use crate::windows::windows_of;

/// The number after the largest one of all openings and windows.
pub(crate) fn next_opening(plans: &Plans) -> u32 {
    let openings = plans_of(plans).flat_map(|(_, plan)| &plan.set.openings);
    let openings = openings.map(|opening| opening.id.0);
    let windows = windows_of(plans).map(|window| window.number);
    plans.next_number("opening", openings.chain(windows))
}

/// The number of a new window in this opening: the one of the opening, if no window has it.
pub(crate) fn window_number(plans: &Plans, opening: Option<u32>) -> u32 {
    let is_free = |number: &u32| windows_of(plans).all(|window| window.number != *number);
    opening
        .filter(is_free)
        .unwrap_or_else(|| next_opening(plans).max(opening.unwrap_or(0).saturating_add(1)))
}

/// Says that windows and openings are counted together if a window or an opening that a command made has another
/// number than in earlier versions, which counted on from the largest number of its own kind. Lines that name it by the
/// number they expect would mean another one. That is so only where a number means two things already, and no drawing
/// comes to that which was begun with one counting.
pub(crate) fn say_counting(before: &Constructions, after: &Constructions) -> Option<Message> {
    if !counts_apart(before) {
        return None;
    }
    let windows = |all: &Constructions| -> BTreeSet<u32> {
        let own = all.iter().filter_map(|own| match &own.recipe {
            Recipe::Window(window) => Some(window.number),
            _ => None,
        });
        own.collect()
    };
    let openings = |all: &Constructions| -> BTreeSet<u32> {
        let sets = all.iter().filter_map(|own| match &own.recipe {
            Recipe::Walls(plan) => Some(&plan.set.openings),
            _ => None,
        });
        sets.flatten().map(|opening| opening.id.0).collect()
    };
    let other = |before: &BTreeSet<u32>, after: &BTreeSet<u32>| {
        let next = before.last().map_or(1, |last| last.saturating_add(1));
        let mut new = after.difference(before).copied().zip(next..);
        new.find(|(number, former)| number != former)
    };
    let window = other(&windows(before), &windows(after));
    let opening = || other(&openings(before), &openings(after));
    let ((en, de), (number, former)) = match window {
        Some(numbers) => (("window or door", "das neue Fenster oder die Tür"), numbers),
        None => (("opening", "die neue Öffnung"), opening()?),
    };
    Some(Message::new(
        format!(
            "Openings, windows and doors are counted together, so the new {en} has the number {number}, and not {former} as in earlier versions. Look through scripts that name one by its number."
        ),
        format!(
            "Öffnungen, Fenster und Türen zählen gemeinsam, darum hat {de} die Nummer {number} und nicht {former} wie in früheren Fassungen. Sieh Skripte durch, die sie mit Nummer nennen."
        ),
    ))
}

/// Whether a number is that of an opening and of a window in another one, as only earlier versions gave them.
fn counts_apart(all: &Constructions) -> bool {
    let sets = all.iter().filter_map(|own| match &own.recipe {
        Recipe::Walls(plan) => Some(&plan.set.openings),
        _ => None,
    });
    let openings: BTreeSet<u32> = sets.flatten().map(|opening| opening.id.0).collect();
    all.iter().any(|own| match &own.recipe {
        Recipe::Window(window) => {
            let is_other = window.opening.is_some_and(|home| home != window.number);
            is_other && openings.contains(&window.number)
        }
        _ => false,
    })
}

fn titles(windows: &[&WindowPlan]) -> (String, String) {
    let list = |language, and: &str| {
        let names: Vec<String> = windows.iter().map(|own| own.title(language)).collect();
        names.join(and)
    };
    (
        list(Language::English, " and "),
        list(Language::German, " und "),
    )
}

/// The openings that the parameters mean, each once: `opening` are their own numbers, `window` those of windows in them.
/// Empty if they name none.
/// With each comes what to say if an earlier version gave the number to something else as well.
pub(crate) fn meant_openings(
    plans: &Plans,
    args: &Args,
) -> Result<Vec<(OpeningId, Option<Message>)>, CommandError> {
    let of = |name| args.numbers_of(name).unwrap_or_default();
    let (windows, openings) = (of("window"), of("opening"));
    let mut all: Vec<(OpeningId, Option<Message>)> = Vec::new();
    let mut add = |window, opening| {
        let found = meant_opening(plans, window, opening)?;
        all.extend(found.filter(|(id, _)| !all.iter().any(|(own, _)| own == id)));
        Ok::<(), CommandError>(())
    };
    match (windows.as_slice(), openings.as_slice()) {
        ([], several) => several.iter().try_for_each(|own| add(None, Some(*own)))?,
        ([one], [] | [_]) => add(Some(*one), openings.first().copied())?,
        (several, []) => several.iter().try_for_each(|own| add(Some(*own), None))?,
        _ => {
            return Err(bad(
                "window",
                "several openings are named either by their numbers or by those of their windows",
                "Mehrere Öffnungen nennt man entweder mit ihren Nummern oder mit denen ihrer Fenster",
            ));
        }
    }
    Ok(all)
}

/// One of them, by the number of a window in it, by its own, or by both.
fn meant_opening(
    plans: &Plans,
    window_number: Option<u32>,
    opening_number: Option<u32>,
) -> Result<Option<(OpeningId, Option<Message>)>, CommandError> {
    let within = |opening: u32| -> Vec<&WindowPlan> {
        let own = windows_of(plans).filter(|own| own.opening == Some(opening));
        own.collect()
    };
    let window = |number: u32| windows_of(plans).find(|own| own.number == number);
    if let Some(wanted) = window_number {
        let Some(own) = window(wanted) else {
            return Err(bad(
                "window",
                format!("there is no window {wanted}"),
                format!("Es gibt kein Fenster {wanted}"),
            ));
        };
        let Some(home) = own
            .opening
            .filter(|home| opening_in(plans, *home).is_some())
        else {
            let (en, de) = titles(&[own]);
            return Err(bad(
                "window",
                format!("{en} stands in no opening"),
                format!("{de} steht in keiner Öffnung"),
            ));
        };
        if let Some(opening) = opening_number.filter(|opening| *opening != home) {
            let (en, de) = titles(&[own]);
            return Err(bad(
                "opening",
                format!("{en} stands in opening {home} and not in {opening}"),
                format!("{de} steht in der Öffnung {home} und nicht in {opening}"),
            ));
        }
        return Ok(Some((OpeningId(home), None)));
    }
    let Some(wanted) = opening_number else {
        return Ok(None);
    };
    let is_there = opening_in(plans, wanted).is_some();
    let other = window(wanted).and_then(|own| Some((own, own.opening?)));
    let other = other.filter(|(_, home)| *home != wanted && opening_in(plans, *home).is_some());
    let Some((other, home)) = other else {
        return if is_there {
            Ok(Some((OpeningId(wanted), None)))
        } else {
            Err(bad(
                "opening",
                format!("there is no opening {wanted}"),
                format!("Es gibt keine Öffnung {wanted}"),
            ))
        };
    };
    let (en, de) = titles(&[other]);
    if !is_there {
        // The second meaning of a number is offered and never taken: whoever types a removal twice means one opening.
        return Err(bad(
            "opening",
            format!(
                "there is no opening {wanted}. {en} stands in opening {home}: `window={wanted}`"
            ),
            format!(
                "Es gibt keine Öffnung {wanted}. {de} steht in der Öffnung {home}: „fenster={wanted}“"
            ),
        ));
    }
    let here = within(wanted);
    let Some(first) = here.first() else {
        return Ok(Some((
            OpeningId(wanted),
            Some(Message::new(
                format!(
                    "Opening {wanted} is meant, which has no window. {en} stands in opening {home}."
                ),
                format!(
                    "Gemeint ist die Öffnung {wanted}, in der kein Fenster steht. {de} steht in der Öffnung {home}."
                ),
            )),
        )));
    };
    let (here_en, here_de) = titles(&here);
    let first = first.number;
    Err(bad(
        "opening",
        format!(
            "{wanted} means two things in this drawing: {en} stands in opening {home}, and in opening {wanted} stands {here_en}. Say which window: `window={wanted}` or `window={first}`"
        ),
        format!(
            "{wanted} heißt in dieser Zeichnung zweierlei: {de} steht in der Öffnung {home}, und in der Öffnung {wanted} steht {here_de}. Nenne das Fenster: „fenster={wanted}“ oder „fenster={first}“"
        ),
    ))
}
