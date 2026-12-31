//! The command that makes an outline from measured lengths and diagonals (`docs/specs/as-measured.md`, section 2A). It keeps
//! nothing of its own: what comes out are walls like any others, or construction lines.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::{DVec2, DVec3};
use frato_timber::MAX_COORDINATE;
use frato_wall::Side;
use serde_json::{Value, json};

use std::collections::BTreeSet;

use crate::commands::refused;
use crate::diffs;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::roof_plan::capital;
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::taped::{self, Laid, Several, Taped, Wrong};
use crate::wall_layers::{self, BUILD_UPS};
use crate::wall_outline::{HouseSide, inset};
use crate::walls::{Lines, length, one_of, walls_of};

/// Most corners of an outline.
const MAX_CORNERS: usize = 24;
/// Between these a length is taken for one that somebody measured, in mm.
const LENGTHS: [f64; 2] = [100.0, 100_000.0];
/// What is shown as 0 is no misfit, in mm.
const FITS: f64 = 0.05;
/// So many diagonals are told one by one.
const MAX_TOLD: usize = 4;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "survey.outline" => session.survey_outline(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

const MEASURED: [Choice; 2] = [
    choice("inside", "Inside", "Innen"),
    choice("outside", "Outside", "Außen"),
];
const MISFIT: [Choice; 2] = [
    choice("spread", "Spread evenly", "Gleichmäßig verteilen"),
    choice("keep", "Leave at one corner", "An einer Ecke lassen"),
];

static SPECS: &[CommandSpec] = &[spec(
    "survey.outline",
    t("tapeoutline", "aufmass"),
    t("Outline from measured lengths", "Umriss aus Maßen"),
    t(
        "Makes the outline of a room or a house from the lengths of its sides and its diagonals, as a tape gives them. With a height it draws the walls, else lines to draw on. The corners count counter-clockwise seen from above; side 1 runs from corner 1 to corner 2. Four corners need one diagonal, each further corner one more, and they have to run inside the room. Every diagonal beyond that checks the others. If the lengths fit more than one outline, name the corners that point into the room.",
        "Macht den Umriss eines Raums oder eines Hauses aus den Längen seiner Seiten und seinen Diagonalen, wie das Maßband sie gibt. Mit einer Höhe entstehen die Wände, sonst Hilfslinien zum Weiterzeichnen. Die Ecken zählen von oben gesehen gegen den Uhrzeigersinn; Seite 1 geht von Ecke 1 nach Ecke 2. Vier Ecken brauchen eine Diagonale, jede weitere Ecke eine mehr, und sie müssen im Raum verlaufen. Jede Diagonale darüber hinaus prüft die anderen. Passen die Maße auf mehrere Umrisse, nenne die Ecken, die in den Raum springen.",
    ),
    CommandGroup::Create,
    None,
    &[
        p(
            "sides",
            "Lengths of the sides, in order (counter-clockwise: 5200; 4071; 5177; 3981)",
            "Längen der Seiten, der Reihe nach (gegen den Uhrzeigersinn: 5200; 4071; 5177; 3981)",
            ParamKind::Text,
            Fallback::Required,
        ),
        p(
            "diagonals",
            "Diagonals (from corner to corner: 1-3: 6555; 2-4: 6590)",
            "Diagonalen (von Ecke zu Ecke: 1-3: 6555; 2-4: 6590)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "inward",
            "Corners that point into the room (as in an L: 4; 0 for none)",
            "Ecken, die in den Raum springen (wie in einem L: 4; 0 für keine)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        length(
            "height",
            "Height (without one only lines are drawn)",
            "Höhe (ohne Angabe entstehen nur Hilfslinien)",
        ),
        one_of("build_up", "Build-up", "Aufbau", &BUILD_UPS),
        p(
            "measured",
            "Measured",
            "Gemessen",
            ParamKind::Choice(&MEASURED),
            Fallback::Text("inside"),
        ),
        length("thickness", "Thickness of the walls", "Wanddicke"),
        p(
            "misfit",
            "What does not fit",
            "Abweichung",
            ParamKind::Choice(&MISFIT),
            Fallback::Text("spread"),
        ),
        p(
            "at",
            "Corner 1",
            "Ecke 1",
            ParamKind::Point,
            Fallback::Optional,
        ),
        p(
            "direction",
            "Direction of side 1",
            "Richtung der Seite 1",
            ParamKind::Direction,
            Fallback::Optional,
        ),
    ],
)];

/// Millimetres as a message shows them, English and German.
fn mm(value: f64) -> [String; 2] {
    [diffs::mm(value, false), diffs::mm(value, true)]
}

/// A list as people say it, English and German.
fn list(items: Vec<[String; 2]>) -> [String; 2] {
    let [mut en, mut de] = [String::new(), String::new()];
    let count = items.len();
    for (place, [own_en, own_de]) in items.into_iter().enumerate() {
        let (and, und) = match place {
            0 => ("", ""),
            _ if place + 1 == count => (" and ", " und "),
            _ => (", ", ", "),
        };
        en += and;
        en += &own_en;
        de += und;
        de += &own_de;
    }
    [en, de]
}

fn pair((from, to): (usize, usize)) -> String {
    format!("{}-{}", from + 1, to + 1)
}

/// `side 2` or `diagonal 1-3`, English and German.
fn called(own: &Taped, count: usize) -> [String; 2] {
    match own.side(count) {
        Some(side) => [format!("side {}", side + 1), format!("Seite {}", side + 1)],
        None => {
            let ends = pair((own.from, own.to));
            [format!("diagonal {ends}"), format!("Diagonale {ends}")]
        }
    }
}

/// A length as somebody writes it, with or without `mm` behind it.
fn written(text: &str) -> Option<f64> {
    wall_layers::number(text.trim().trim_end_matches("mm").trim_end())
}

fn within(name: &str, called: [String; 2], length: f64) -> Result<(), CommandError> {
    let [least, most] = LENGTHS;
    if (least..=most).contains(&length) {
        return Ok(());
    }
    let [en, de] = called;
    let [own_en, own_de] = if length.abs() < 1.0e9 {
        mm(length)
    } else {
        ["far too long".to_owned(), "viel zu lang".to_owned()]
    };
    Err(bad(
        name,
        format!("{en} is {own_en}; a length has to lie between {least} and {most} mm"),
        format!("{de} ist {own_de}; eine Länge muss zwischen {least} und {most} mm liegen"),
    ))
}

fn read_sides(text: &str) -> Result<Vec<f64>, CommandError> {
    let has_marks = text.contains(';');
    let items = text.split(|c: char| c == ';' || (!has_marks && c.is_whitespace()));
    let items = items.map(str::trim).filter(|item| !item.is_empty());
    let sides: Option<Vec<f64>> = items.map(written).collect();
    let sides = sides.ok_or_else(|| {
        bad(
            "sides",
            "write the lengths with semicolons between them, for example `5200; 4071; 5177; 3981`",
            "Die Längen mit Semikolon dazwischen schreiben, zum Beispiel „5200; 4071; 5177; 3981“",
        )
    })?;
    let count = sides.len();
    if !(3..=MAX_CORNERS).contains(&count) {
        return Err(bad(
            "sides",
            format!("an outline has 3 to {MAX_CORNERS} sides, {count} are given"),
            format!("Ein Umriss hat 3 bis {MAX_CORNERS} Seiten, angegeben sind {count}"),
        ));
    }
    for (side, length) in sides.iter().enumerate() {
        let name = [format!("side {}", side + 1), format!("Seite {}", side + 1)];
        within("sides", name, *length)?;
    }
    Ok(sides)
}

/// The number of a corner that a text begins with, and what comes after it.
fn read_corner(text: &str) -> Option<(usize, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit())?;
    let (digits, rest) = text.split_at_checked(end)?;
    Some((digits.parse().ok()?, rest.trim_start()))
}

/// The first diagonal of `1-3: 6555; 2-4: 6590`, corners as they are written, and the rest of the text. Between two of them
/// stands a semicolon, a comma with a space or only a space; a comma within a number is a decimal one.
fn next_diagonal(text: &str) -> Option<((usize, usize, f64), &str)> {
    let (from, rest) = read_corner(text)?;
    let (to, rest) = read_corner(rest.strip_prefix(['-', '–', '—'])?.trim_start())?;
    let rest = rest.strip_prefix([':', '=']).unwrap_or(rest).trim_start();
    let nexts = rest.chars().skip(1).map(Some).chain([None]);
    let mut letters = rest.char_indices().zip(nexts);
    let end = letters.find(|((_, c), next)| {
        *c == ';' || c.is_whitespace() || (*c == ',' && next.is_none_or(char::is_whitespace))
    });
    let end = end.map_or(rest.len(), |((at, _), _)| at);
    let (length, rest) = rest.split_at_checked(end)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix("mm").unwrap_or(rest);
    let rest = rest.trim_start_matches(|c: char| c == ';' || c == ',' || c.is_whitespace());
    Some(((from, to, written(length)?), rest))
}

fn read_diagonals(text: &str, count: usize) -> Result<Vec<Taped>, CommandError> {
    let mut all: Vec<Taped> = Vec::new();
    let mut rest = text.trim_matches(|c: char| c == ';' || c.is_whitespace());
    while !rest.is_empty() {
        let ((a, b, length), after) = next_diagonal(rest).ok_or_else(|| {
            bad(
                "diagonals",
                "write each diagonal with its two corners and its length, for example `1-3: 6555; 2-4: 6590`",
                "Jede Diagonale mit ihren beiden Ecken und ihrer Länge schreiben, zum Beispiel „1-3: 6555; 2-4: 6590“",
            )
        })?;
        rest = after;
        if let Some(none) = [a, b].into_iter().find(|own| !(1..=count).contains(own)) {
            return Err(bad(
                "diagonals",
                format!("there is no corner {none}, the outline has {count}"),
                format!("Es gibt keine Ecke {none}, der Umriss hat {count}"),
            ));
        }
        let own = Taped {
            from: a.min(b) - 1,
            to: a.max(b) - 1,
            length,
        };
        let ends = pair((own.from, own.to));
        if own.from == own.to || own.side(count).is_some() {
            return Err(bad(
                "diagonals",
                format!(
                    "{ends} is no diagonal, those join corners that are not next to each other"
                ),
                format!(
                    "{ends} ist keine Diagonale, die verbindet Ecken, die nicht nebeneinander liegen"
                ),
            ));
        }
        if all
            .iter()
            .any(|other| (other.from, other.to) == (own.from, own.to))
        {
            return Err(bad(
                "diagonals",
                format!("diagonal {ends} is given twice"),
                format!("Diagonale {ends} ist zweimal angegeben"),
            ));
        }
        within("diagonals", called(&own, count), length)?;
        all.push(own);
    }
    Ok(all)
}

/// The corners that point into the room, 0 or a word for none. None if nothing is said.
fn read_inward(text: &str, count: usize) -> Result<Option<BTreeSet<usize>>, CommandError> {
    let items = text.split(|c: char| c == ';' || c == ',' || c.is_whitespace());
    let items: Vec<&str> = items.filter(|item| !item.is_empty()).collect();
    match items.as_slice() {
        [] => return Ok(None),
        ["0" | "none" | "keine"] => return Ok(Some(BTreeSet::new())),
        _ => {}
    }
    let mut all = BTreeSet::new();
    for item in items {
        let corner: usize = item.parse().map_err(|_| {
            bad(
                "inward",
                "write the numbers of the corners, for example `4; 5`, or `0` for none",
                "Die Nummern der Ecken schreiben, zum Beispiel „4; 5“, oder „0“ für keine",
            )
        })?;
        if !(1..=count).contains(&corner) {
            return Err(bad(
                "inward",
                format!("there is no corner {corner}, the outline has {count}"),
                format!("Es gibt keine Ecke {corner}, der Umriss hat {count}"),
            ));
        }
        if !all.insert(corner - 1) {
            return Err(bad(
                "inward",
                format!("corner {corner} is given twice"),
                format!("Ecke {corner} ist zweimal angegeben"),
            ));
        }
    }
    if all.len() + 3 > count {
        return Err(bad(
            "inward",
            format!(
                "at least 3 corners of a room point outwards, that leaves {} here",
                count - 3
            ),
            format!(
                "Mindestens 3 Ecken eines Raums stehen nach außen, hier bleiben also {}",
                count - 3
            ),
        ));
    }
    Ok(Some(all))
}

/// Where a diagonal has to run.
const INSIDE: [&str; 2] = [
    "to run inside the room; if a corner points into it, measure from that corner.",
    "im Raum verlaufen; springt eine Ecke in den Raum, miss von dieser Ecke aus.",
];

/// Why more than one outline fits, and the ways out.
fn say_several(several: &Several, is_said: bool) -> CommandError {
    let (many_en, many_de) = if several.count == 2 {
        ("two outlines", "zwei Umrisse")
    } else {
        ("several outlines", "mehrere Umrisse")
    };
    let numbers = |corners: &[usize]| -> Vec<[String; 2]> {
        let own = corners.iter().map(|corner| (corner + 1).to_string());
        own.map(|own| [own.clone(), own]).collect()
    };
    let [open_en, open_de] = list(numbers(&several.open));
    let (open_en, open_de) = match several.open.len() {
        0 => (String::new(), String::new()),
        1 => (
            format!(": corner {open_en} points into the room or not"),
            format!(": Ecke {open_de} springt in den Raum oder nicht"),
        ),
        _ => (
            format!(": it is open which of the corners {open_en} point into the room"),
            format!(": Offen ist, welche der Ecken {open_de} in den Raum springen"),
        ),
    };
    let measure = several.decides.map(|(ends, is_inside)| {
        let ends = pair(ends);
        if is_inside {
            [
                format!("Measure {ends} as well"),
                format!("Miss noch {ends}"),
            ]
        } else {
            [
                format!("Measure {ends} as well if it runs inside the room"),
                format!("Miss noch {ends}, wenn sie im Raum verläuft"),
            ]
        }
    });
    // Who has named the corners already needs another length.
    let helps = !several.open.is_empty() || several.count == 1;
    let name = (!is_said && helps).then(|| {
        let example: Vec<String> = several.example.iter().map(|own| (own + 1).to_string()).collect();
        let example = if example.is_empty() { "4".to_owned() } else { example.join(";") };
        // With one open corner this is the answer, else only how to write it.
        let (such_en, such_de) = match several.open.len() {
            1 => ("", ""),
            _ => ("for example ", "zum Beispiel "),
        };
        [
            format!("name the corners that point into the room: {such_en}inward={example}, or inward=0 for none"),
            format!("nenne die Ecken, die in den Raum springen: {such_de}innenecken={example}, oder innenecken=0 für keine"),
        ]
    });
    let [way_en, way_de] = match (measure, name) {
        (Some([a_en, a_de]), Some([b_en, b_de])) => [
            format!(" {a_en}, or {b_en}."),
            format!(" {a_de}, oder {b_de}."),
        ],
        (Some([en, de]), None) => [format!(" {en}."), format!(" {de}.")],
        (None, Some([en, de])) => [format!(" Please {en}."), format!(" Bitte {de}.")],
        (None, None) => [
            " Measure the lengths again.".to_owned(),
            " Miss die Längen nach.".to_owned(),
        ],
    };
    refused(
        format!("These lengths fit {many_en}{open_en}.{way_en}"),
        format!("Diese Maße passen auf {many_de}{open_de}.{way_de}"),
    )
}

/// Refuses a length that no tape measures so wrong. With few checks nobody can tell which one it is, so it is only the first
/// to measure again.
fn say_too_far(own: &Taped, made: f64, count: usize, is_said: bool) -> CommandError {
    let [name_en, name_de] = called(own, count);
    let ([is_en, is_de], [made_en, made_de]) = (mm(own.length), mm(made.round()));
    let (this, diese, then_en, then_de) = match (own.side(count), count) {
        (Some(_), 3) => (
            "this side",
            "diese Seite",
            "the other sides",
            "die anderen Seiten",
        ),
        (Some(_), _) => (
            "this side",
            "diese Seite",
            "the diagonals, then the other sides",
            "die Diagonalen, dann die anderen Seiten",
        ),
        (None, 4) => (
            "this diagonal",
            "diese Diagonale",
            "the other diagonal, then the sides",
            "die andere Diagonale, dann die Seiten",
        ),
        (None, _) => (
            "this diagonal",
            "diese Diagonale",
            "the other diagonals, then the sides",
            "die anderen Diagonalen, dann die Seiten",
        ),
    };
    let (or_en, or_de) = if is_said {
        (
            " Look as well whether the right corners are named as pointing into the room.",
            " Sieh auch nach, ob die richtigen Ecken als Innenecken genannt sind.",
        )
    } else {
        ("", "")
    };
    let name_en = capital(&name_en);
    refused(
        format!(
            "{name_en} is measured as {is_en}, the other lengths make it {made_en}. That is too much for a tape. Which length is wrong does not follow for certain: measure {this} again first, then {then_en}.{or_en}"
        ),
        format!(
            "{name_de} ist mit {is_de} gemessen, die anderen Maße ergeben {made_de}. Das ist zu viel für ein Maßband. Welches Maß falsch ist, steht damit nicht fest: Miss zuerst {diese} nach, dann {then_de}.{or_de}"
        ),
    )
}

/// Why these lengths give no outline.
fn say_wrong(wrong: Wrong, count: usize, given: usize, is_said: bool) -> CommandError {
    match wrong {
        Wrong::TooFew {
            count: counting,
            missing,
        } => {
            let needed = count - 3;
            let ends = missing.into_iter().map(|own| [pair(own), pair(own)]);
            let [more_en, more_de] = list(ends.collect());
            let (en, de) = match (needed, counting == given) {
                (1, _) => (
                    format!("{count} corners need a diagonal."),
                    format!("{count} Ecken brauchen eine Diagonale."),
                ),
                (_, true) => (
                    format!(
                        "{count} corners need {needed} diagonals that do not cross, {given} {} given.",
                        if given == 1 { "is" } else { "are" }
                    ),
                    format!(
                        "{count} Ecken brauchen {needed} Diagonalen, die sich nicht kreuzen, angegeben {} {given}.",
                        if given == 1 { "ist" } else { "sind" }
                    ),
                ),
                (_, false) => (
                    format!(
                        "{count} corners need {needed} diagonals that do not cross. Of the {given} given only {counting} can count, the others cross."
                    ),
                    format!(
                        "{count} Ecken brauchen {needed} Diagonalen, die sich nicht kreuzen. Von den {given} angegebenen {} nur {counting}, die anderen kreuzen.",
                        if counting == 1 { "zählt" } else { "zählen" }
                    ),
                ),
            };
            let (as_well, noch) = if given == 0 {
                ("", "")
            } else {
                (" as well", "noch ")
            };
            let ([inside_en, inside_de], [each, jede]) = if needed == 1 {
                (INSIDE, ["It has", "Sie muss"])
            } else {
                (INSIDE, ["Each has", "Jede muss"])
            };
            bad(
                "diagonals",
                format!("{en} Measure {more_en}{as_well}. {each} {inside_en}"),
                format!("{de} Miss {noch}{more_de}. {jede} {inside_de}"),
            )
        }
        Wrong::NoTriangle(three, help) => {
            let [a, b, longest] = &three;
            let sum = a.length + b.length;
            let [all_en, all_de] = list(three.iter().map(|own| mm(own.length)).collect());
            let [check_en, check_de] = list(three.iter().map(|own| called(own, count)).collect());
            let [two_en, two_de] = list(vec![mm(a.length), mm(b.length)]);
            let [sum_en, sum_de] = mm(sum);
            let is_flat = (sum - longest.length).abs() < FITS;
            let (en, de) = if is_flat {
                (
                    format!(
                        "{two_en} together are {sum_en} as well, so these three corners lie in one line"
                    ),
                    format!(
                        "{two_de} sind zusammen auch {sum_de}, diese drei Ecken liegen also auf einer Linie"
                    ),
                )
            } else {
                (
                    format!("{two_en} together are only {sum_en}"),
                    format!("{two_de} sind zusammen nur {sum_de}"),
                )
            };
            let [help_en, help_de] =
                list(help.into_iter().map(|own| [pair(own), pair(own)]).collect());
            let (help_en, help_de) = if help_en.is_empty() {
                (String::new(), String::new())
            } else {
                (
                    format!(
                        " If these corners really lie nearly in one line, measure {help_en} as well."
                    ),
                    format!(
                        " Liegen diese Ecken wirklich fast auf einer Linie, miss noch {help_de}."
                    ),
                )
            };
            refused(
                format!("{all_en} make no triangle: {en}. Check {check_en}.{help_en}"),
                format!("{all_de} ergeben kein Dreieck: {de}. Prüfe {check_de}.{help_de}"),
            )
        }
        Wrong::TooFar(own, made) => say_too_far(&own, made, count, is_said),
        Wrong::Several(several) => say_several(&several, is_said),
        Wrong::NotInward => refused(
            "No outline with these lengths has just these corners pointing into the room. Check their numbers, then the lengths.",
            "Kein Umriss mit diesen Maßen hat genau diese Ecken als Innenecken. Prüfe ihre Nummern, dann die Maße.",
        ),
        Wrong::Astray => refused(
            "These lengths contradict each other so far that no outline comes out. Check to which corners each belongs, then measure again.",
            "Diese Maße widersprechen sich so weit, dass kein Umriss herauskommt. Prüfe, zu welchen Ecken jedes gehört, dann miss nach.",
        ),
        Wrong::Crossing(a, b) => {
            let (a, b) = (a + 1, b + 1);
            refused(
                format!(
                    "Side {a} crosses side {b}. Diagonals have to run inside the room, and the corners count counter-clockwise."
                ),
                format!(
                    "Seite {a} kreuzt Seite {b}. Die Diagonalen müssen im Raum verlaufen, und die Ecken zählen gegen den Uhrzeigersinn."
                ),
            )
        }
    }
}

/// `Diagonal 2-4 is 10.8 longer than the other lengths make it.`
fn say_off(own: &Taped, off: f64) -> [String; 2] {
    let ends = pair((own.from, own.to));
    let [by_en, by_de] = mm(off.abs());
    let (longer, länger) = if off > 0.0 {
        ("longer", "länger")
    } else {
        ("shorter", "kürzer")
    };
    [
        format!("Diagonal {ends} is {by_en} {longer} than the other lengths make it."),
        format!("Diagonale {ends} ist {by_de} {länger}, als die anderen Maße ergeben."),
    ]
}

/// What the checking diagonals say about the outline of the others, and where that went.
fn say_misfit(laid: &Laid, left: Option<f64>) -> Option<Message> {
    let mut off: Vec<(&Taped, f64)> = laid
        .checks
        .iter()
        .map(|own| (own, own.off(&laid.corners)))
        .filter(|(_, off)| off.abs() >= FITS)
        .collect();
    off.sort_by(|(_, a), (_, b)| b.abs().total_cmp(&a.abs()));
    let rest = off.len().saturating_sub(MAX_TOLD);
    let [mut en, mut de] = [Vec::new(), Vec::new()];
    let last_of = |own: &Taped| {
        let place = |corner: usize| laid.order.iter().position(|other| *other == corner);
        let is_later = place(own.from) > place(own.to);
        1 + if is_later { own.from } else { own.to }
    };
    for (own, by) in off.iter().take(MAX_TOLD) {
        let [own_en, own_de] = say_off(own, *by);
        en.push(own_en);
        de.push(own_de);
        if left.is_none() {
            let corner = last_of(own);
            en.push(format!("This is left at corner {corner}."));
            de.push(format!("Das bleibt an Ecke {corner}."));
        }
    }
    if rest > 0 {
        en.push(format!("{rest} more are off by less."));
        de.push(format!("{rest} weitere weichen weniger ab."));
    }
    let left = left.filter(|_| !off.is_empty());
    if let Some([most_en, most_de]) = left.map(mm) {
        en.push(format!(
            "This is spread over all lengths; none is off by more than {most_en}."
        ));
        de.push(format!(
            "Das ist auf alle Maße verteilt, keines weicht mehr als {most_de} ab."
        ));
    }
    (!off.is_empty()).then(|| Message::new(en.join(" "), de.join(" ")))
}

fn say_unchecked(better: Option<(usize, usize)>) -> Message {
    let [mut en, mut de] = [
        "No length checks this outline.".to_owned(),
        "Kein Maß prüft diesen Umriss.".to_owned(),
    ];
    if let Some(ends) = better.map(pair) {
        en += &format!(" Another diagonal, {ends}, would.");
        de += &format!(" Eine weitere Diagonale, {ends}, würde es tun.");
    }
    Message::new(en, de)
}

fn rounded(value: f64, steps: f64) -> f64 {
    (value * steps).round() / steps
}

/// Lengths for a caller: the corners between which each was measured, and by how much more than it is in `corners`.
fn values<'a>(lengths: impl Iterator<Item = &'a Taped>, corners: &[DVec2]) -> Vec<Value> {
    let own = lengths.map(|own| {
        json!({
            "from": own.from + 1,
            "to": own.to + 1,
            "measured": own.length,
            "off": rounded(own.off(corners), 100.0),
        })
    });
    own.collect()
}

fn area(corners: &[DVec2]) -> f64 {
    let nexts = corners.iter().cycle().skip(1);
    let sides = corners.iter().zip(nexts);
    sides.map(|(a, b)| a.perp_dot(*b)).sum::<f64>() / 2.0
}

/// Where corner 1 lies, and the direction of side 1 in plan.
fn place(args: &Args) -> Result<(DVec3, DVec2), CommandError> {
    let at = args.vector("at").unwrap_or(DVec3::ZERO);
    let way = args
        .vector("direction")
        .unwrap_or(DVec3::X)
        .normalize_or_zero();
    let way = way.truncate();
    if way.length() < 1e-6 {
        return Err(bad(
            "direction",
            "must not point straight up or down",
            "Die Seite 1 kann nicht senkrecht nach oben oder unten laufen",
        ));
    }
    Ok((at, way.normalize()))
}

/// The room inside walls of this thickness whose outer faces have these corners.
fn within_walls(corners: &[DVec2], thick: f64) -> Result<Vec<DVec2>, CommandError> {
    let sides = corners.iter().map(|corner| HouseSide {
        corner: *corner,
        top: 0.0,
        depth: thick,
        room: 0.0,
    });
    let sides: Vec<HouseSide> = sides.collect();
    let room = inset(&sides, |side| side.depth);
    let room = room.filter(|room| taped::crossing(room).is_none());
    room.ok_or_else(|| {
        let [own_en, own_de] = mm(thick);
        bad(
            "thickness",
            format!("walls {own_en} thick leave no room inside this outline"),
            format!("Bei {own_de} dicken Wänden bleibt in diesem Umriss kein Raum"),
        )
    })
}

impl Session {
    /// Says it if the walls are drawn thicker or thinner than they were measured.
    fn say_thickness(&self, walls: &Value, real: f64) -> Option<Message> {
        let first = walls.get(0)?;
        let plans = self.history.state().constructions.plans();
        let wall = walls_of(&plans).find(|wall| json!(wall.id) == *first)?;
        let drawn = wall.thickness();
        if (drawn - real).abs() < FITS {
            return None;
        }
        let ([drawn_en, drawn_de], [real_en, real_de]) = (mm(drawn), mm(real));
        Some(Message::new(
            format!(
                "The walls are {real_en} thick and drawn {drawn_en} thick by their build-up. Their inside faces lie on the outline."
            ),
            format!(
                "Die Wände sind {real_de} dick, mit ihrem Aufbau aber {drawn_de} dick gezeichnet. Ihre Innenseiten liegen auf dem Umriss."
            ),
        ))
    }

    fn survey_outline(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let sides = read_sides(need(args.text("sides"), "sides")?)?;
        let count = sides.len();
        let mut diagonals = read_diagonals(args.text("diagonals").unwrap_or_default(), count)?;
        let inward = read_inward(args.text("inward").unwrap_or_default(), count)?;
        let (at, way) = place(args)?;
        let height = args.number("height");
        let is_outside = args.choice("measured") == Some("outside");
        let is_kept = args.choice("misfit") == Some("keep");
        // How thick the walls really are goes before how thick they are drawn.
        let drawn = self.thickness_given(args)?;
        let thick = args.number("thickness").or(drawn);
        if is_outside && thick.is_none() {
            return Err(bad(
                "thickness",
                "lengths measured outside need the thickness of the walls",
                "Außen gemessene Längen brauchen die Wanddicke",
            ));
        }

        let laid = taped::lay(&sides, &diagonals, inward.as_ref());
        let laid =
            laid.map_err(|wrong| say_wrong(wrong, count, diagonals.len(), inward.is_some()))?;
        diagonals.sort_by_key(|own| (own.from, own.to));
        let lengths = taped::all_lengths(&sides, &diagonals);
        let corners = if is_kept || laid.checks.is_empty() {
            laid.corners.clone()
        } else {
            laid.spread.clone()
        };
        let left = values(lengths.iter(), &corners);
        let offs = lengths.iter().map(|own| own.off(&corners).abs());
        let most = offs.fold(0.0, f64::max);
        let mut notes: Vec<Message> = if laid.checks.is_empty() {
            vec![say_unchecked(taped::best_check(&corners, &diagonals))]
        } else {
            say_misfit(&laid, (!is_kept).then_some(most))
                .into_iter()
                .collect()
        };

        let room = match thick.filter(|_| is_outside) {
            Some(thick) => within_walls(&corners, thick)?,
            None => corners.clone(),
        };
        let area = rounded(area(&room) / 1.0e6, 100.0);
        let turned = |corners: &[DVec2]| -> Vec<DVec3> {
            let turned = corners.iter().map(|own| way.rotate(*own).extend(0.0) + at);
            turned.collect()
        };
        let (corners, outline) = (turned(&corners), turned(&room));
        let mut all = corners.iter().chain(&outline);
        if all.any(|own| own.abs().max_element() > MAX_COORDINATE) {
            return Err(bad(
                "at",
                "lies too far out",
                "Ecke 1 liegt zu weit draußen",
            ));
        }

        let nexts = outline.iter().cycle().skip(1);
        let pairs: Vec<(DVec3, DVec3)> = outline.iter().copied().zip(nexts.copied()).collect();
        let title = Message::new("Outline from measured lengths", "Umriss aus Maßen");
        let (mut outcome, made) = match height {
            Some(height) => {
                let lines = pairs
                    .iter()
                    .map(|(from, to)| (from.truncate(), to.truncate()));
                let new = Lines {
                    lines: lines.collect(),
                    height,
                    side: Side::Right,
                    base: at.z,
                };
                (self.draw_walls(title, args, &new)?, "walls")
            }
            None => {
                let lines = self.edit(title, None, move |doc, outcome| {
                    let made = pairs.iter().map(|(from, to)| doc.aids.add_line(*from, *to));
                    let made: Result<Vec<u64>, CommandError> = made.collect();
                    outcome.value = json!(made?);
                    Ok(())
                })?;
                (lines, "aids")
            }
        };
        if height.is_some()
            && let Some(real) = args.number("thickness")
        {
            notes.extend(self.say_thickness(&outcome.value, real));
        }
        outcome.value = json!({
            "corners": corners,
            "outline": outline,
            "area": area,
            "misfit": values(laid.checks.iter(), &laid.corners),
            "left": left,
            made: outcome.value,
        });
        notes.append(&mut outcome.notes);
        outcome.notes = notes;
        Ok(outcome)
    }
}
