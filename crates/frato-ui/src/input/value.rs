use std::ops::Range;

use frato_command::{Choice, CommandSpec, Fallback, Language, Message, ParamKind, ParamSpec, Text};
use frato_geom::DVec3;
use serde_json::{Value, json};

use super::{
    Context, InputError, JOINT_EDIT, LONGEST_INPUT, Measure, args, direction, find, fold,
    is_distance, matches_start,
    moving::is_own_axis,
    moving::with_sign,
    number,
    point::{is_axis, is_bare_axis, is_in_plan, point},
    units,
    ways::TIP,
    words::unhyphened,
};
use crate::texts::split_label;

/// Counts above this are typing errors.
const HIGHEST_COUNT: f64 = 1_000_000.0;
/// The longest run of numbers written as `1-4`.
const MOST_NUMBERS: u64 = 1000;

/// Reads the text as a parameter of this kind and returns its JSON.
pub fn value(kind: ParamKind, text: &str, context: &Context<'_>) -> Result<Value, InputError> {
    if text.len() > LONGEST_INPUT {
        return Err(InputError::new(
            0..0,
            "This input is too long",
            "Diese Eingabe ist zu lang",
        ));
    }
    if text.trim().is_empty() {
        return Err(InputError::new(
            text.len()..text.len(),
            "Something is missing here",
            "Hier fehlt eine Angabe",
        ));
    }
    match kind {
        ParamKind::Length => number(text, Measure::Length).map(Value::from),
        ParamKind::Angle => number(text, Measure::Angle).map(Value::from),
        ParamKind::Number => number(text, Measure::Plain).map(Value::from),
        // The session says what a point or a comma in it means, as it does for a file.
        ParamKind::Amount if is_marked(text) => Ok(Value::from(text.trim())),
        ParamKind::Amount => number(text, Measure::Plain).map(Value::from),
        ParamKind::Count => count(text, 1),
        ParamKind::CountFromZero => count(text, 0),
        ParamKind::Counts => counts(text),
        ParamKind::Text => Ok(Value::from(unquoted(text))),
        ParamKind::Path => Ok(Value::from(unquoted(text))),
        ParamKind::Flag => flag(text),
        ParamKind::Choice(choices) => choice(choices, text),
        ParamKind::Point => {
            point(text, context.reference, context.pointer, context.square).map(coordinates)
        }
        ParamKind::Direction => direction(text, context.square).map(coordinates),
        ParamKind::Element => element(text, context),
        ParamKind::Elements => elements(text, context),
        ParamKind::Joint => {
            let at = numbered(text, &JOINT);
            let id = id(text, at.clone(), &JOINT)?;
            let is_known = context.joints.iter().any(|(joint, _)| *joint == id);
            known(id, at, is_known, &JOINT).map(Value::from)
        }
        ParamKind::Points => points(text, context),
        ParamKind::Choices(choices) => several(choices, text),
        ParamKind::Keys => {
            let keys = unquoted(text).split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
            Ok(keys
                .filter(|key| !key.is_empty())
                .map(Value::from)
                .collect())
        }
        // Nobody types these; the window builds them from single values.
        ParamKind::PointLists | ParamKind::Object => Err(InputError::new(
            trimmed(text),
            "This value cannot be typed",
            "Dieser Wert lässt sich nicht eintippen",
        )),
    }
}

/// Digits with a point or a comma, and nothing else.
fn is_marked(text: &str) -> bool {
    let is_sign = |c: char| matches!(c, '.' | ',');
    let mut signs = text.trim().chars();
    text.contains(is_sign)
        && text.contains(|c: char| c.is_ascii_digit())
        && signs.all(|c| c.is_ascii_digit() || is_sign(c))
}

/// Reads the text for this parameter of this command. What a preset is for can be said with the word
/// of the command as well.
pub(crate) fn told(
    specs: &[CommandSpec],
    spec: &CommandSpec,
    param: &ParamSpec,
    text: &str,
    context: &Context<'_>,
) -> Result<Value, InputError> {
    if spec.id.starts_with("floor.")
        && param.name == "trimmer_joint"
        && text.trim().eq_ignore_ascii_case("butt")
    {
        return Ok(Value::from("none"));
    }
    // Keep an explicit list strict, even when it happens to contain every part.
    if spec.id == "sheathing.fasten" && param.name == "elements" && is_all(text.trim()) {
        return Ok(Value::from("all"));
    }
    if spec.id == "roof.frame"
        && param.name == "tie_joint"
        && matches!(text.trim().to_lowercase().as_str(), "hanger" | "schuh")
    {
        return Err(InputError::new(
            trimmed(text),
            "A collar tie never meets a square face for a hanger.",
            "Ein Kehlbalken trifft nie rechtwinklig auf den Sparren. Ein Balkenschuh passt nicht.",
        ));
    }
    // The values of a joint that is there say what changes.
    let open = ParamSpec {
        fallback: Fallback::Optional,
        ..*param
    };
    let is_change = spec.id == JOINT_EDIT;
    let read = param_value(if is_change { &open } else { param }, text, context);
    if read.is_err()
        && spec.id.starts_with("preset.")
        && let ParamKind::Choice(choices) = param.kind
        && let Some(command) = find(specs, text, context.language)
        && choices.iter().any(|choice| choice.key == command.id)
    {
        return Ok(Value::from(command.id));
    }
    // Tipping has no axis to choose. Up to 0.7.0 its word stood for the command that has one.
    let word = text.trim();
    if read.is_err()
        && spec.id == TIP
        && matches!(param.kind, ParamKind::Angle | ParamKind::Point)
        && (is_bare_axis(word) || is_own_axis(word))
    {
        let turn = specs.iter().find(|turn| turn.id == "modify.rotate");
        let (en, de) = turn.map_or(("rotate", "drehen"), |turn| (turn.word.en, turn.word.de));
        return Err(InputError {
            at: trimmed(text),
            message: Message::new(
                format!(
                    "“{word}” does not belong here. “{en}” turns about an axis, such as {en} {word} 30"
                ),
                format!(
                    "„{word}“ gehört hier nicht hin. Um eine Achse dreht „{de}“, zum Beispiel {de} {word} 30"
                ),
            ),
        });
    }
    // Two points typed for a command that works on timbers that are there: it is not what makes one.
    if read.is_err()
        && matches!(param.kind, ParamKind::Element | ParamKind::Elements)
        && is_point_like(text)
        && !spec
            .params
            .iter()
            .any(|own| matches!(own.kind, ParamKind::Point | ParamKind::Points))
    {
        let beam = specs.iter().find(|beam| beam.id == "beam.create");
        let word = |spec: &CommandSpec, language| spec.word.get(language);
        let first = |text: &'static str| text.split_once(". ").map_or(text, |(first, _)| first);
        let (en, de) = (
            first(spec.help.en).trim_end_matches('.'),
            first(spec.help.de).trim_end_matches('.'),
        );
        let (beam_en, beam_de) = beam.map_or(("beam", "balken"), |beam| {
            (word(beam, Language::English), word(beam, Language::German))
        });
        let (own_en, own_de) = (word(spec, Language::English), word(spec, Language::German));
        return Err(InputError {
            at: trimmed(text),
            message: Message::new(
                format!(
                    "“{own_en}” takes the numbers of timbers that are there, not points. What it does: {en}. A single timber from point to point is made with “{beam_en}”."
                ),
                format!(
                    "„{own_de}“ nimmt die Nummern vorhandener Hölzer, keine Punkte. Was es tut: {de}. Ein einzelnes Holz von Punkt zu Punkt legst du mit „{beam_de}“ an."
                ),
            ),
        });
    }
    read.map(|value| with_sign(spec, param, text, value))
}

/// Three numbers with semicolons between them, as a point is typed, such as `0;0;0` or `5000;0;3000`.
fn is_point_like(text: &str) -> bool {
    let parts: Vec<&str> = text.trim().split(';').collect();
    parts.len() == 3 && parts.iter().all(|part| part.trim().parse::<f64>().is_ok())
}

/// Reads the text for this parameter. A distance never starts from a point, so `@0;0;500` and
/// `0;0;500` are the same. Where a point may be left out, `x;y` stays without a height: the session gives it
/// that of the thing that is there.
pub fn param_value(
    param: &ParamSpec,
    text: &str,
    context: &Context<'_>,
) -> Result<Value, InputError> {
    let origin = Context {
        reference: Some(DVec3::ZERO),
        pointer: None,
        ..*context
    };
    if is_distance(param) {
        return value(param.kind, text, &origin);
    }
    let read = value(param.kind, text, context)?;
    let is_open =
        param.kind == ParamKind::Point && param.fallback == Fallback::Optional && is_in_plan(text);
    Ok(match read {
        Value::Array(mut point) if is_open => {
            point.truncate(2);
            Value::Array(point)
        }
        read => read,
    })
}

/// A numeric field either has a command parameter or stands on its own (for example a slider).
pub(crate) enum FieldKind<'a> {
    Param(&'a str, &'a ParamSpec),
    Length,
    Angle,
    Whole,
    Unsigned,
    Sizes,
}

/// Reads an editable field, without changing how the command line or imported numbers are read.
pub(crate) fn field_value(
    field: FieldKind<'_>,
    text: &str,
    context: &Context<'_>,
) -> Result<Value, InputError> {
    use FieldKind::{Angle, Length, Param, Sizes, Unsigned, Whole};
    let dimensional = match field {
        Length | Angle | Whole | Unsigned | Sizes => true,
        Param(command, param) => {
            matches!(
                param.kind,
                ParamKind::Length | ParamKind::Angle | ParamKind::Count | ParamKind::Counts
            ) || matches!(
                (command, param.name),
                ("list.cutting" | "list.boards", "stock")
                    | ("list.insulation", "waste")
                    | (
                        "material.set",
                        "sections"
                            | "thicknesses"
                            | "sheets"
                            | "stock_lengths"
                            | "density"
                            | "price"
                            | "heat_capacity"
                    )
                    | (
                        "sheathing.fasten",
                        "size" | "distance" | "site" | "site_size"
                    )
                    | ("wall.screws", "screw")
                    | ("detail.rule", "screw" | "foot_batten" | "foot_batten_screw")
                    | ("windows.create", "bars")
            )
        }
    };
    let tokens = match field {
        Param(
            "load.plan",
            ParamSpec {
                name: "vehicles", ..
            },
        ) => Some(Dimensions::Platform),
        Param(command, ParamSpec { name, .. })
            if matches!(
                (command, *name),
                (
                    "wall.create" | "wall.edit" | "roof.dormer",
                    "layers" | "build_up"
                ) | (
                    "floor.create" | "floor.edit" | "floor.parts",
                    "above" | "below" | "between"
                ) | ("detail.save", "layers" | "inner_layers")
                    | ("settings.walls", "layers")
                    | ("settings.floors", "above")
            ) =>
        {
            Some(Dimensions::Layer)
        }
        _ => dimensional.then_some(Dimensions::Whole),
    };
    if let Some(tokens) = tokens {
        check_dimensions(text, context.language, tokens)?;
    }
    match field {
        // A single decimal point in conductivity means a decimal even in German.
        // Leave grouped amounts to the material reader after checking the ambiguous ones.
        Param(
            "material.set",
            ParamSpec {
                name: "lambda",
                kind: ParamKind::Amount,
                ..
            },
        ) if text.matches([',', '.']).count() <= 1
            && (context.language == Language::German || !text.contains(',')) =>
        {
            value(ParamKind::Number, text, context)
        }
        Param(
            "material.set",
            ParamSpec {
                name: "mu" | "sd", ..
            },
        ) if context.language == Language::German
            && !text.trim().is_empty()
            && text.len() <= LONGEST_INPUT =>
        {
            let words = text.split(|c: char| c.is_whitespace() || c == '/');
            let words = words.filter(|word| !word.is_empty()).map(|word| {
                if word.matches([',', '.']).count() == 1 {
                    word.replace('.', ",")
                } else {
                    word.to_owned()
                }
            });
            Ok(Value::from(words.collect::<Vec<_>>().join("/")))
        }
        Param("list.cutting", ParamSpec { name: "stock", .. }) => {
            let value = value(ParamKind::Text, text, context)?;
            let stock = value.as_str().unwrap_or_default();
            let stock = stock.split_inclusive(char::is_whitespace).map(|word| {
                let decimal = word
                    .trim_end()
                    .split_once(',')
                    .is_some_and(|(whole, fraction)| {
                        !whole.contains('.')
                            && (1..=2).contains(&fraction.len())
                            && fraction.bytes().all(|digit| digit.is_ascii_digit())
                    });
                // A comma followed by a full second length is not a decimal mark.
                if decimal {
                    word.replacen(',', ".", 1)
                } else {
                    word.to_owned()
                }
            });
            Ok(Value::from(stock.collect::<String>()))
        }
        Param(_, param) => param_value(param, text, context),
        Length => value(ParamKind::Length, text, context),
        Angle => value(ParamKind::Angle, text, context),
        Whole => value(ParamKind::Number, text, context),
        Sizes => value(ParamKind::Text, text, context),
        Unsigned => text
            .trim()
            .parse::<u32>()
            .map(Value::from)
            .map_err(|_| InputError {
                at: trimmed(text),
                message: crate::texts::NO_NUMBER.into(),
            }),
    }
}

enum Dimensions {
    Whole,
    Layer,
    Platform,
}

/// Inspect only the dimensional words in each entry, leaving its grammar to the command.
fn check_dimensions(text: &str, language: Language, kind: Dimensions) -> Result<(), InputError> {
    if language != Language::German || text.len() > LONGEST_INPUT {
        return Ok(());
    }
    let mut offset = 0;
    for entry in text.split_inclusive([';', '\n']) {
        let part = entry.trim_end_matches([';', '\n']);
        let token = match kind {
            Dimensions::Whole => Some(part),
            Dimensions::Layer => part.split_whitespace().nth(1),
            Dimensions::Platform => {
                let part = part.trim();
                let part = part.strip_suffix("kg").unwrap_or(part).trim_end();
                part.rsplit_once(char::is_whitespace)
                    .and_then(|(rest, _)| rest.trim_end().rsplit_once(char::is_whitespace))
                    .map(|(_, sizes)| sizes)
            }
        };
        if let Some(token) = token
            && let Some(error) = super::two_readings(token, language)
        {
            let within = token.as_ptr().addr() - part.as_ptr().addr();
            return Err(error.shifted(offset + within));
        }
        offset += entry.len();
    }
    Ok(())
}

/// Splits a cross section such as `80x200` into its two numbers.
pub fn pair(text: &str) -> Option<(Range<usize>, Range<usize>)> {
    let at = text.find(['x', 'X', '×'])?;
    let sign = text.get(at..)?.chars().next()?;
    let (first, second) = (0..at, at + sign.len_utf8()..text.len());
    let is_number = |part: &Range<usize>| {
        text.get(part.clone())
            .is_some_and(|part| number(part, Measure::Length).is_ok())
    };
    (is_number(&first) && is_number(&second)).then_some((first, second))
}

fn coordinates(point: DVec3) -> Value {
    json!([point.x, point.y, point.z])
}

/// The bytes of the text without the spaces around it.
fn trimmed(text: &str) -> Range<usize> {
    let start = text.len() - text.trim_start().len();
    start..start + text.trim().len()
}

fn unquoted(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .map_or(text, |rest| rest.strip_suffix('"').unwrap_or(rest))
}

fn count(text: &str, least: u8) -> Result<Value, InputError> {
    let value = number(text, Measure::Plain)?;
    if value.fract() == 0.0 && (f64::from(least)..=HIGHEST_COUNT).contains(&value) {
        // In range and whole, so nothing is lost.
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let whole = value as u64;
        Ok(Value::from(whole))
    } else {
        Err(InputError::new(
            trimmed(text),
            format!("A whole number from {least} is needed"),
            format!("Hier gehört eine ganze Zahl ab {least} hin"),
        ))
    }
}

/// `3`, `1,2,3` or `1-4`. One number stays a number.
fn counts(text: &str) -> Result<Value, InputError> {
    if !names_numbers(text) {
        return count(text, 1);
    }
    let mut numbers: Vec<u64> = Vec::new();
    for part in text.split([',', ';', ' ']).filter(|part| !part.is_empty()) {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let [Some(from), Some(to)] = [from, to].map(|end| count(end, 1).ok()?.as_u64()) else {
            return count("0", 1).map_err(|error| InputError {
                at: trimmed(text),
                ..error
            });
        };
        if to < from || to - from > MOST_NUMBERS {
            return Err(InputError::new(
                trimmed(text),
                "The numbers run from the smaller to the larger one, as in 1-4",
                "Die Nummern laufen von der kleineren zur größeren, wie bei 1-4",
            ));
        }
        numbers.extend(from..=to);
    }
    Ok(match numbers[..] {
        [one] => Value::from(one),
        _ => Value::from(numbers),
    })
}

fn flag(text: &str) -> Result<Value, InputError> {
    match fold(text.trim()).as_str() {
        "ja" | "j" | "yes" | "y" | "an" | "on" | "wahr" | "true" | "1" => Ok(Value::Bool(true)),
        "nein" | "n" | "no" | "aus" | "off" | "falsch" | "false" | "0" => Ok(Value::Bool(false)),
        _ => Err(InputError::new(
            trimmed(text),
            "Type yes or no",
            "Möglich ist ja oder nein",
        )),
    }
}

/// One point after the other, separated by spaces. `@` counts from the point before.
fn points(text: &str, context: &Context<'_>) -> Result<Value, InputError> {
    let mut reference = context.reference;
    let mut points = Vec::new();
    // `umriss="0;0 5000;0"` holds them together like a text. What is read stays at its place.
    let bare = text.replace('"', " ");
    let mut arguments = args::split(&bare, 0)?.into_iter().map(|part| part.value);
    while let Some(mut at) = arguments.next() {
        if is_axis(text.get(at.clone()).unwrap_or_default())
            && let Some(length) = arguments.next()
        {
            // `x 500` is one point.
            at.end = length.end;
        }
        let part = text.get(at.clone()).unwrap_or_default();
        let next = point(part, reference, context.pointer, context.square);
        let next = next.map_err(|error| error.shifted(at.start))?;
        reference = Some(next);
        points.push(coordinates(next));
    }
    Ok(Value::Array(points))
}

/// Several choices, separated by commas or semicolons.
fn several(choices: &[Choice], text: &str) -> Result<Value, InputError> {
    let mut keys: Vec<Value> = Vec::new();
    let mut start = 0;
    for part in text.split([',', ';']) {
        let at = start;
        start += part.len() + 1;
        if part.trim().is_empty() {
            continue;
        }
        let key = choice(choices, part).map_err(|error| error.shifted(at))?;
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    Ok(Value::Array(keys))
}

/// A line that is run again comes without the spaces inside its values.
fn plain(text: &str) -> String {
    fold(&unhyphened(text)).replace(' ', "")
}

/// Whether the text says one of the choices, or several, in all their words.
pub(super) fn names_choices(choices: &[Choice], text: &str) -> bool {
    let mut parts = text.split([',', ';']);
    parts.all(|part| exact(choices, &plain(part)).is_some())
}

fn exact<'c>(choices: &'c [Choice], wanted: &str) -> Option<&'c Choice> {
    choices.iter().find(|choice| {
        let labels = [choice.label.de, choice.label.en];
        let labels = labels.into_iter().flat_map(|own| [own, split_label(own).0]);
        let mut words = labels
            .chain([choice.key])
            .chain(choice.also.iter().copied());
        words.any(|word| plain(word) == wanted)
    })
}

fn choice(choices: &[Choice], text: &str) -> Result<Value, InputError> {
    let wanted = plain(unquoted(text));
    let names = |choice: &Choice| [choice.key, choice.label.de, choice.label.en].map(plain);
    let exact = exact(choices, &wanted);
    let mut starting = choices
        .iter()
        .filter(|choice| names(choice).iter().any(|name| name.starts_with(&wanted)));
    let found = exact.or_else(|| starting.next().filter(|_| starting.next().is_none()));
    if let Some(choice) = found {
        return Ok(Value::from(choice.key));
    }
    let list = |label: fn(&Choice) -> &'static str| {
        let labels = choices.iter().map(|choice| split_label(label(choice)).0);
        labels.collect::<Vec<_>>().join(", ")
    };
    Err(InputError::new(
        trimmed(text),
        format!("Choose one of: {}", list(|choice| choice.label.en)),
        format!("Zur Wahl stehen: {}", list(|choice| choice.label.de)),
    ))
}

struct Kind {
    en: &'static str,
    de: &'static str,
    /// Other programs get `E8` and `J3` in their files instead of `#8` and `#3`.
    letters: [char; 2],
    /// What can stand before the number, folded: `Holz 8`.
    words: &'static [&'static str],
    /// What to do if it is missing.
    needed: Text,
}

const ELEMENT: Kind = Kind {
    en: "element",
    de: "Holz",
    letters: ['E', 'e'],
    words: &[
        "holz", "hoelzer", "bauteil", "bauteile", "element", "elements", "elemente",
    ],
    needed: Text::new(
        "An element belongs here. Click it in the model or type its number, such as #12",
        "Hier gehört ein Holz hin. Klick es im Modell an oder tippe seine Nummer, zum Beispiel #12",
    ),
};
const ELEMENTS: Kind = Kind {
    needed: Text::new(
        "Elements belong here. Click them in the model or type their numbers, such as #12, #14, or all",
        "Hier gehören Hölzer hin. Klick sie im Modell an oder tippe ihre Nummern, zum Beispiel #12, #14, oder alle",
    ),
    ..ELEMENT
};
const JOINT: Kind = Kind {
    en: "joint",
    de: "Verbindung",
    letters: ['J', 'j'],
    words: &["verbindung", "verbindungen", "joint", "joints"],
    needed: Text::new(
        "A joint belongs here. Click it in the model or type its number, such as #7",
        "Hier gehört eine Verbindung hin. Klick sie im Modell an oder tippe ihre Nummer, zum Beispiel #7",
    ),
};

impl Kind {
    /// `8` of `8`, `#8` and `E8`.
    fn digits<'t>(&self, id: &'t str) -> Option<&'t str> {
        let marked = id.strip_prefix('#');
        let marked = marked.or_else(|| id.strip_prefix(self.letters));
        Some(marked.unwrap_or(id)).filter(|digits| is_plain_number(digits))
    }

    fn is_word(&self, word: &str) -> bool {
        self.words.contains(&fold(word).as_str())
    }
}

/// The bytes of the text without the spaces around it and without the word in `Holz 8`.
fn numbered(text: &str, kind: &Kind) -> Range<usize> {
    let at = trimmed(text);
    let word = text.trim().split_once(' ');
    match word.filter(|(word, _)| kind.is_word(word)) {
        Some((_, ids)) => at.end - ids.trim_start().len()..at.end,
        None => at,
    }
}

/// An id such as `8`, `#8` or `E8`.
fn id(text: &str, at: Range<usize>, kind: &Kind) -> Result<u64, InputError> {
    let digits = kind.digits(text.get(at.clone()).unwrap_or_default());
    if let Some(Ok(id)) = digits.map(str::parse) {
        return Ok(id);
    }
    Err(InputError {
        at,
        message: kind.needed.into(),
    })
}

fn known(id: u64, at: Range<usize>, is_known: bool, kind: &Kind) -> Result<u64, InputError> {
    if is_known {
        return Ok(id);
    }
    Err(InputError {
        at,
        message: Message::new(
            format!("There is no {} #{id}", kind.en),
            format!("{} #{id} gibt es nicht", kind.de),
        ),
    })
}

pub(crate) fn is_selection(text: &str) -> bool {
    matches!(fold(text).as_str(), "auswahl" | "selection")
}

fn is_all(text: &str) -> bool {
    matches!(fold(text).as_str(), "alle" | "alles" | "all")
}

/// Whether letters can be the beginning of a value of this kind.
pub(crate) fn may_begin(kind: ParamKind, letters: &str) -> bool {
    let any = |words: &[&str]| words.iter().any(|word| matches_start(word, letters));
    let of =
        |kind: &Kind| any(kind.words) || kind.letters.iter().any(|own| letters == own.to_string());
    match kind {
        ParamKind::Choice(choices) | ParamKind::Choices(choices) => choices
            .iter()
            .any(|choice| any(&[choice.key, choice.label.de, choice.label.en])),
        ParamKind::Flag => any(&["ja", "nein", "yes", "no"]),
        ParamKind::Element => of(&ELEMENT) || any(&["auswahl", "selection"]),
        ParamKind::Elements => of(&ELEMENT) || any(&["auswahl", "selection", "alles", "all"]),
        ParamKind::Joint => of(&JOINT),
        ParamKind::Point | ParamKind::Points | ParamKind::Direction => is_axis(letters),
        ParamKind::Text => true,
        _ => false,
    }
}

/// Whether the text means elements even where something else could stand.
pub(crate) fn names_elements(text: &str) -> bool {
    marks_ids(text) || is_selection(text) || is_all(text)
}

/// Whether the text begins with a number that can only be an element's: `#8`, `E8` or `Holz 8`.
pub(super) fn marks_ids(text: &str) -> bool {
    let is_bare = text.starts_with(|c: char| c.is_ascii_digit());
    text.starts_with('#') || names_ids(text) && !is_bare
}

/// Whether what marks the ids could be the name of something as well: `E8` or `Holz 8`.
pub(super) fn is_like_name(text: &str) -> bool {
    marks_ids(text) && !text.contains('#')
}

/// Whether the word stands before the number of what is asked for, such as `Holz` in `Holz 8`.
/// `asked` is none where nothing has its turn.
pub(super) fn announces(word: &str, number: &str, asked: Option<ParamKind>) -> bool {
    let kind = match asked {
        Some(ParamKind::Text | ParamKind::Path) => return false,
        Some(ParamKind::Joint) => &JOINT,
        _ => &ELEMENT,
    };
    let first = number.split([',', ';', '-']).next().unwrap_or_default();
    kind.is_word(word) && kind.digits(first).is_some()
}

pub(crate) fn names_all(text: &str) -> bool {
    is_all(text)
}

/// `3`, but not `#3`.
pub(super) fn is_plain_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether the text is a list of numbers without a mark: `1,2,3` or `1-4`. With `#` they are those of timbers, and with
/// a zero, as in `0;0;0`, it is a point.
pub(super) fn names_numbers(text: &str) -> bool {
    let is_sign = |c: char| matches!(c, ',' | ';' | '-' | ' ');
    let text = text.trim();
    text.contains(is_sign)
        && text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || is_sign(c))
        && !text.split(is_sign).any(|part| part.starts_with('0'))
        && names_ids(text)
}

/// The numbers alone: `8, 9` of `Hölzer 8, 9`.
pub(super) fn ids(text: &str) -> &str {
    text.get(numbered(text, &ELEMENT)).unwrap_or_default()
}

/// Whether the text is written like the ids of elements, whether these exist or not.
pub(crate) fn names_ids(text: &str) -> bool {
    let is_id = |id: &str| ELEMENT.digits(id).is_some();
    let is_part = |part: &str| match part.split_once('-') {
        Some((from, to)) => is_id(from) && is_id(to),
        None => is_id(part),
    };
    let parts = ids(text).split([',', ';', ' ']);
    let mut parts = parts.filter(|part| !part.is_empty());
    parts.next().is_some_and(is_part) && parts.all(is_part)
}

/// Whether the text names more than one element.
pub(super) fn names_several(text: &str) -> bool {
    names_ids(text) && ids(text).contains([',', ';', ' ', '-'])
}

/// Whether the text is a list of two elements, `#1,#2`.
pub(super) fn names_two(text: &str) -> bool {
    let parts = ids(text).split([',', ';', ' ']);
    names_several(text)
        && !ids(text).contains('-')
        && parts.filter(|part| !part.is_empty()).count() == 2
}

fn element(text: &str, context: &Context<'_>) -> Result<Value, InputError> {
    let at = numbered(text, &ELEMENT);
    if is_selection(text.trim()) {
        return match context.selection {
            [only] => Ok(Value::from(*only)),
            _ => Err(InputError::new(
                at,
                "Exactly one element must be selected for this",
                "Dafür muss genau ein Holz ausgewählt sein",
            )),
        };
    }
    if names_several(text) {
        return Err(InputError::new(
            at,
            "Only one element belongs here",
            "Hier gehört genau ein Holz hin",
        ));
    }
    let id = id(text, at.clone(), &ELEMENT)?;
    let is_known = context.elements.binary_search(&id).is_ok();
    known(id, at, is_known, &ELEMENT).map(Value::from)
}

/// Ids separated by commas, semicolons or spaces, with ranges: `12, 14, 20-24`. Or the names of walls, windows and so on:
/// `Wand 1, Fenster 2`.
fn elements(text: &str, context: &Context<'_>) -> Result<Value, InputError> {
    let word = text.trim();
    if is_all(word) {
        return Ok(Value::from(context.elements.to_vec()));
    }
    if is_selection(word) {
        return if context.selection.is_empty() {
            Err(InputError::new(
                trimmed(text),
                "Nothing is selected",
                "Es ist nichts ausgewählt",
            ))
        } else {
            Ok(Value::from(context.selection.to_vec()))
        };
    }
    let by_id = |text: &str| marked(text, context);
    match units::elements_of(text, context, by_id) {
        Some(found) => found,
        None => marked(text, context).map(Value::from),
    }
}

/// The elements with these numbers.
fn marked(text: &str, context: &Context<'_>) -> Result<Vec<u64>, InputError> {
    let mut ids: Vec<u64> = Vec::new();
    let list = numbered(text, &ELEMENT);
    let mut start = list.start;
    for part in text.get(list).unwrap_or_default().split([',', ';', ' ']) {
        let at = start..start + part.len();
        start = at.end + 1;
        if part.is_empty() {
            continue;
        }
        match part.split_once('-') {
            None => {
                let id = id(text, at.clone(), &ELEMENTS)?;
                let is_known = context.elements.binary_search(&id).is_ok();
                ids.push(known(id, at, is_known, &ELEMENT)?);
            }
            Some((from, to)) => {
                let split = at.start + from.len();
                let first = id(text, at.start..split, &ELEMENTS)?;
                let last = id(text, split + 1..split + 1 + to.len(), &ELEMENTS)?;
                let range = context
                    .elements
                    .iter()
                    .copied()
                    .filter(|id| (first..=last).contains(id));
                let before = ids.len();
                ids.extend(range);
                if ids.len() == before {
                    return Err(InputError::new(
                        at,
                        "There is no element in this range",
                        "In diesem Bereich gibt es kein Holz",
                    ));
                }
            }
        }
    }
    let mut unique = Vec::with_capacity(ids.len());
    for id in ids {
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    if unique.is_empty() {
        return Err(InputError::new(
            trimmed(text),
            "Name at least one element",
            "Nenne mindestens ein Holz",
        ));
    }
    Ok(unique)
}

#[cfg(test)]
mod field_tests {
    use super::*;

    #[test]
    fn a_compound_field_checks_only_its_sizes() {
        let context = Context {
            language: Language::German,
            ..Default::default()
        };
        for (command, name, accepted, refused) in [
            (
                "load.plan",
                "vehicles",
                "Trailer 1.200 13600x2480x1200 1.250",
                "Trailer 13600x2480x1.200 24000",
            ),
            (
                "wall.edit",
                "layers",
                "studs 160 C24; panel 12,5 Board 2.400",
                "studs 160 C24; panel 2.400 OSB/3",
            ),
            (
                "settings.floors",
                "above",
                "panel 12,5 Board 2.400",
                "panel 2.400 OSB/3",
            ),
            ("detail.rule", "foot_batten", "60x60", "60x2.400"),
            ("detail.rule", "foot_batten_screw", "8x120", "8.000x120"),
        ] {
            let param = ParamSpec {
                name,
                label: Text::new("", ""),
                kind: ParamKind::Text,
                fallback: Fallback::Optional,
            };
            let field = || FieldKind::Param(command, &param);
            assert_eq!(
                field_value(field(), accepted, &context).unwrap(),
                json!(accepted)
            );
            let error = field_value(field(), refused, &context).unwrap_err();
            assert!(error.message.de.contains("Bitte ohne Punkt"), "{error:?}");
            assert!(refused[error.at].contains('.'));
        }
    }

    #[test]
    fn cutting_defaults_are_read_in_the_active_field_language() {
        let choice = crate::lists::ListChoice {
            trim: "2.400".into(),
            ..Default::default()
        };
        for (language, trim) in [(Language::English, Some(2.4)), (Language::German, None)] {
            assert_eq!(choice.usual_plans(language)[0].trim, trim);
        }
    }
}
