//! Says in one sentence how a part of a drawn detail is held, so that a wrong guess is seen at once and not
//! at the tenth wall. Specification: `docs/specs/details.md`, section 4.

use frato_command::{Language, Message, Text};
use frato_wall::{Direction, Drawn, DrawnPart, Held, Hold, Line, Spacing, Way};

use crate::specs::t;

/// A place in millimetres as people write it.
fn number(value: f64, language: Language) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    let text = format!("{rounded}");
    match language {
        Language::English => text,
        Language::German => text.replace('.', ","),
    }
}

/// `the left edge`; in German as it stands after `von` or `an`.
fn line_name(line: Line, direction: Direction, is_corner: bool, language: Language) -> String {
    let layer = |far: u8, inside: bool| {
        let (en, de) = if inside {
            (
                "the inner side of layer {n} before the studs",
                "der Innenseite der {n}. Schicht vor den Ständern",
            )
        } else {
            (
                "the outer side of layer {n} behind the studs",
                "der Außenseite der {n}. Schicht hinter den Ständern",
            )
        };
        t(en, de).get(language).replace("{n}", &far.to_string())
    };
    let name = match line {
        Line::Left => t("the left edge", "der linken Kante"),
        Line::Right => t("the right edge", "der rechten Kante"),
        Line::Middle => t("the middle of the opening", "der Mitte der Öffnung"),
        Line::Joint => t("the joint", "der Stoßlinie"),
        Line::Room => t("the inner side of the wall", "der Innenseite der Wand"),
        Line::Outside => t("the outer side of the wall", "der Außenseite der Wand"),
        Line::Inner(0) => t("the inner side of the studs", "der Innenseite der Ständer"),
        Line::Outer(0) => t("the outer side of the studs", "der Außenseite der Ständer"),
        Line::Foot => t("the foot of the wall", "der Unterkante der Wand"),
        Line::PlateTop => t("the bottom plate", "der Oberkante der Schwelle"),
        Line::Sill => t(
            "the lower edge of the opening",
            "der Unterkante der Öffnung",
        ),
        Line::Lintel => t("the upper edge of the opening", "der Oberkante der Öffnung"),
        Line::PlatesUnder => t("the top plates", "der Unterkante des Rähms"),
        Line::Top => t("the top of the wall", "der Oberkante der Wand"),
        Line::Inner(far) => return of_other(layer(far, true), direction, is_corner, language),
        Line::Outer(far) => return of_other(layer(far, false), direction, is_corner, language),
    };
    of_other(
        name.get(language).to_owned(),
        direction,
        is_corner,
        language,
    )
}

/// Along a wall at a corner the lines are those of the other wall.
fn of_other(name: String, direction: Direction, is_corner: bool, language: Language) -> String {
    if direction != Direction::Along || !is_corner {
        return name;
    }
    let other = t("{} of the other wall", "{} (andere Wand)");
    other.get(language).replace("{}", &name)
}

/// The words for before and beyond a line: `40 left of`, and `20 to the left`.
fn sides(direction: Direction, is_corner: bool) -> [[Text; 2]; 2] {
    match (direction, is_corner) {
        (Direction::Along, false) => [
            [t("left of", "links"), t("right of", "rechts")],
            [t("to the left", "links"), t("to the right", "rechts")],
        ],
        (Direction::Along, true) => [
            [t("beyond", "jenseits"), t("this side of", "diesseits")],
            [
                t("beyond it", "jenseits"),
                t("this side of it", "diesseits"),
            ],
        ],
        (Direction::Across, _) => [
            [t("inside of", "innerhalb"), t("outside of", "außerhalb")],
            [t("to the inside", "innen"), t("to the outside", "außen")],
        ],
        (Direction::Up, _) => [
            [t("below", "unter"), t("above", "über")],
            [t("below", "darunter"), t("above", "darüber")],
        ],
    }
}

/// `60 left of the left edge`
fn place(hold: Hold, direction: Direction, is_corner: bool, language: Language) -> String {
    let name = line_name(hold.line, direction, is_corner, language);
    let [[before, beyond], _] = sides(direction, is_corner);
    if hold.at == 0.0 {
        return name;
    }
    let word = if hold.at < 0.0 { before } else { beyond };
    let far = number(hold.at.abs(), language);
    format!("{far} {} {name}", word.get(language))
}

/// How a part is held in one direction.
fn held(held: Held, direction: Direction, is_corner: bool, language: Language) -> String {
    let says = |en, de| t(en, de).get(language);
    if held.stretches() {
        let depth = [held.low, held.high].map(|hold| (hold.line, hold.at == 0.0));
        if direction == Direction::Across {
            if depth == [(Line::Inner(0), true), (Line::Outer(0), true)] {
                return says("as deep as the studs", "so tief wie die Ständer").to_owned();
            }
            if depth == [(Line::Room, true), (Line::Outside, true)] {
                return says("as deep as the wall", "so tief wie die Wand").to_owned();
            }
        }
        let [low, high] =
            [held.low, held.high].map(|hold| place(hold, direction, is_corner, language));
        let and = says("and", "und");
        let verb = says("stretches between", "streckt sich zwischen");
        return format!("{verb} {low} {and} {high}");
    }
    let (low, high) = (held.low.at, held.high.at);
    let name = line_name(held.low.line, direction, is_corner, language);
    let [[before, beyond], [this, that]] = sides(direction, is_corner);
    let far = |value: f64| number(value.abs(), language);
    let stays = says("stays", "bleibt");
    if low == 0.0 || high == 0.0 {
        let side = if low == 0.0 { that } else { this };
        return match (direction, low == 0.0) {
            (Direction::Up, true) => format!("{} {name}", says("stands on", "steht auf")),
            (Direction::Up, false) => format!("{} {name}", says("ends at", "endet an")),
            _ => {
                let at = says("lies at", "liegt an");
                let side = side.get(language);
                match language {
                    Language::English => format!("{at} {name}, {side}"),
                    Language::German => format!("{at} {name}, {side} davon"),
                }
            }
        };
    }
    if low > 0.0 {
        return format!("{stays} {} {} {name}", far(low), beyond.get(language));
    }
    if high < 0.0 {
        return format!("{stays} {} {} {name}", far(high), before.get(language));
    }
    if (low + high).abs() < 1.0 && held.low.line == Line::Middle {
        return says(
            "stays in the middle of the opening",
            "bleibt in der Mitte der Öffnung",
        )
        .to_owned();
    }
    let (this, that) = (this.get(language), that.get(language));
    let (at, and) = (says("stays at", "bleibt an"), says("and", "und"));
    format!(
        "{at} {name}, {} {this} {and} {} {that}",
        far(low),
        far(high)
    )
}

/// `Part 2, lintel: stretches between the left edge and the right edge; stands on …`
pub(crate) fn sentence(drawn: &Drawn, part: &DrawnPart) -> Message {
    let is_corner = drawn.lines.at(Direction::Along, Line::Room).is_some();
    let say = |language: Language| {
        let ways = [Direction::Along, Direction::Up, Direction::Across];
        let mut said: Vec<String> = ways
            .into_iter()
            .map(|way| held(part.held(way), way, is_corner, language))
            .collect();
        if let Some(spread) = part.spread {
            let to = line_name(spread.to, spread.direction, is_corner, language);
            said.push(match (spread.by, language) {
                (Spacing::Every(every), Language::English) => {
                    format!("again every {} up to {to}", number(every, language))
                }
                (Spacing::Every(every), Language::German) => {
                    format!(
                        "wiederholt sich alle {} bis zu {to}",
                        number(every, language)
                    )
                }
                (Spacing::Count(count), Language::English) => {
                    format!("{count} in all up to {to}")
                }
                (Spacing::Count(count), Language::German) => {
                    format!("insgesamt {count} bis zu {to}")
                }
            });
        }
        let name = if part.name.is_empty() {
            String::new()
        } else {
            format!(", {}", part.name)
        };
        let part_word = t("Part", "Teil").get(language);
        format!("{part_word} {}{name}: {}.", part.id, said.join("; "))
    };
    Message::new(say(Language::English), say(Language::German))
}

/// How it is held in this direction, as `detail.part` takes it.
pub(crate) fn way_of(drawn: &Drawn, part: &DrawnPart, direction: Direction) -> &'static str {
    let held = part.held(direction);
    if held.stretches() {
        return "stretch";
    }
    if held.low.line == Line::Middle {
        return "middle";
    }
    let lines = drawn.lines_of(part);
    let ends = part.span(lines);
    let ends = ends.map(|span| (direction.of(span.low), direction.of(span.high)));
    let is = |way: Way| {
        let same = ends.and_then(|ends| lines.held_as(direction, ends, way));
        same.is_some_and(|same| same.low.line == held.low.line)
    };
    // The nearest line is one of the two, and which one says more.
    if is(Way::Near) {
        "near"
    } else if is(Way::Far) {
        "far"
    } else {
        "shift"
    }
}
