use std::ops::Range;

use super::{InputError, Measure, number};

/// One argument of a command line, without the spaces around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Argument {
    /// `width` in `width=80`.
    pub name: Option<Range<usize>>,
    pub value: Range<usize>,
    /// Quoted text is never read as anything else.
    pub quoted: bool,
}

const UNITS: [&str; 7] = ["mm", "cm", "m", "°", "deg", "grad", "rad"];

/// Splits the text from `start` at its spaces. Quotes keep text together, and so do signs that
/// cannot end an argument: `0; 0; 0`, `2500 + 120` and `80 mm` are one argument each.
pub(super) fn split(text: &str, start: usize) -> Result<Vec<Argument>, InputError> {
    let mut arguments: Vec<Argument> = Vec::new();
    let mut position = start;
    while let Some(rest) = text.get(position..) {
        position += rest.len() - rest.trim_start().len();
        let Some(rest) = text.get(position..).filter(|rest| !rest.is_empty()) else {
            break;
        };
        let end = position + word_end(rest, position)?;
        let word = text.get(position..end).unwrap_or_default();
        if let Some(after_sign) = word.strip_prefix('=')
            && let Some(last) = arguments
                .last_mut()
                .filter(|last| last.name.is_none() && !last.quoted)
                .filter(|last| is_name(text.get(last.value.clone()).unwrap_or_default()))
        {
            last.name = Some(last.value.clone());
            last.value = position + 1..end;
            last.quoted = after_sign.starts_with('"');
            position = end;
            continue;
        }
        let joined = arguments
            .last_mut()
            .filter(|last| !last.quoted)
            .filter(|last| {
                continues(
                    text.get(last.value.clone()).unwrap_or_default(),
                    word,
                    text.get(end..),
                )
            });
        match joined {
            Some(last) if last.value.is_empty() => {
                last.value = position..end;
                last.quoted = word.starts_with('"');
            }
            Some(last) => last.value.end = end,
            None => arguments.push(argument(word, position)),
        }
        position = end;
    }
    Ok(arguments)
}

/// The length of the next word; spaces inside quotes belong to it.
fn word_end(rest: &str, offset: usize) -> Result<usize, InputError> {
    let mut quote = None;
    for (at, c) in rest.char_indices() {
        match (c, quote) {
            ('"', None) => quote = Some(at),
            ('"', Some(_)) => quote = None,
            (c, None) if c.is_whitespace() => return Ok(at),
            _ => {}
        }
    }
    match quote {
        None => Ok(rest.len()),
        Some(at) => Err(InputError::new(
            offset + at..offset + rest.len(),
            "The closing quotation mark is missing",
            "Das schließende Anführungszeichen fehlt",
        )),
    }
}

fn argument(word: &str, offset: usize) -> Argument {
    let end = offset + word.len();
    let name = word
        .find('=')
        .filter(|at| *at > 0)
        .filter(|at| word.get(..*at).is_some_and(|name| !name.contains('"')));
    let (name, start) = match name {
        Some(at) => (Some(offset..offset + at), offset + at + 1),
        None => (None, offset),
    };
    let quoted = word
        .get(start - offset..)
        .is_some_and(|value| value.starts_with('"'));
    Argument {
        name,
        value: start..end,
        quoted,
    }
}

/// Whether `word` can stand before an `=` as the name of a parameter: letters and underscores only,
/// so `#1 = 3500` keeps `= 3500` as a new measure for stretching.
fn is_name(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c.is_alphabetic() || c == '_')
}

/// Whether `word` belongs to the argument before it.
fn continues(before: &str, word: &str, after: Option<&str>) -> bool {
    if before.is_empty() || before == "=" {
        // `width= 80`, and `= 2400` for a new measure
        return true;
    }
    if argument(word, 0).name.is_some() {
        // `pattern=Zerr* lists=order`: the star is no multiplication.
        return false;
    }
    if before.ends_with([';', ',', '*', '/', '(', '@'])
        || word.starts_with([';', ',', '*', '/', ')'])
    {
        return true;
    }
    let ends_in_number = before
        .rsplit([';', '(', '@'])
        .next()
        .is_some_and(|last| last.ends_with(')') || number(last, Measure::Length).is_ok());
    let lone_sign = matches!(word, "+" | "-" | "−");
    if lone_sign {
        return ends_in_number && after.is_some_and(|after| !after.trim().is_empty());
    }
    if before.ends_with([' ', '+']) || before.ends_with(" -") || before.ends_with(" −") {
        return true;
    }
    ends_in_number && UNITS.contains(&word.to_lowercase().as_str())
}
