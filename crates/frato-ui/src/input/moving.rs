//! Commands that can be told the same in several ways, and whose values say themselves which one is meant:
//! `kopieren x 625`, `kopieren drehen z 90`, `kopieren 0;0;0 1000;0;0`, `spiegeln x 500`. The rules are in
//! `docs/specs/commands.md`, "Moving, copying and turning" and "Stretching".

use frato_command::{CommandSpec, ParamKind, ParamSpec, Text};
use serde_json::Value;

use super::{
    Context, Measure, number,
    point::{Axis, is_bare_axis, is_point},
    value as read,
};
use crate::texts;

const MOVE: &str = "modify.move";
const COPY: &str = "modify.copy";
const ROTATE: &str = "modify.rotate";
const STRETCH: &str = "modify.stretch";
const DIVIDE: &str = "modify.divide";
const MIRROR: &str = "modify.mirror";
const LENGTH: &str = "modify.length";
const END_CUT: &str = "joint.end_cut";

const WAY: &str = "way";
const ALONG: &str = "along";
const DISTANCE: &str = "distance";
/// The part whose length, width and height are meant. The window gives it.
pub(crate) const AXES_OF: &str = "axes_of";
/// The end that is meant.
pub(crate) const END: &str = "end";
const ABOUT: &str = "about";
const CENTRE: &str = "centre";
/// The point that says which end is meant. The window gives it, see [`near`].
pub(crate) const NEAR: &str = "near";
/// Whether a timber is to be drawn as long as it can be seen to be, at both ends.
pub(crate) const VISIBLE: &str = "visible";
/// The timber that a joint cuts.
pub(crate) const GUEST: &str = "guest";
pub(crate) const TRIM: &str = "joint.trim";

const ANGLE: &str = "angle";
/// The two directions that say the angle: a point in the present one, and a point or an axis for the new one.
pub(crate) const FACING: &str = "facing";
const TOWARDS: &str = "towards";
const ONTO: &str = "onto";

const OF_TURN: [&str; 7] = [ABOUT, CENTRE, "axis", ANGLE, FACING, TOWARDS, ONTO];
const OF_DIRECTIONS: [&str; 3] = [FACING, TOWARDS, ONTO];
const OF_BOX: [&str; 2] = ["corner", "opposite"];
const OF_MEASURE: [&str; 3] = ["change", "measure", "end"];
const OF_DISTANCE: [&str; 3] = [ALONG, DISTANCE, "by"];
const OF_POINTS: [&str; 2] = ["from", "to"];
/// What stays free before the target. Nobody is asked, for most go all the way.
pub(crate) const STOP_SHORT: &str = "stop_short";
/// The plane of a mirror without a direction.
const OF_PLANE: [&str; 2] = ["point", "normal"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Distance,
    Turn,
    Points,
    /// One end of each part goes.
    Length,
    /// Each part gets another section or thickness.
    Section,
}

/// Whether the values of the command find their place themselves.
pub(crate) fn is_moving(spec: &CommandSpec) -> bool {
    matches!(spec.id, MOVE | COPY | ROTATE | STRETCH | DIVIDE | MIRROR)
}

/// Whether the value has a shorter way that people are asked for, `x625` or `=2400` or an axis across, or is
/// known to the window. What lies on a wall goes along as the settings say, for few timbers that move are walls.
pub(crate) fn is_only_typed(spec: &CommandSpec, name: &str) -> bool {
    is_moving(spec)
        && matches!(
            name,
            "by" | "axis" | "measure" | "take_along" | FACING | ONTO
        )
        || (spec.id, name) == ("edit.select_like", "field")
        // The window says it by itself.
        || (spec.id, name) == ("view.restore", "keep")
        // Whoever is asked for all values would hand all of them to the tenons that are there.
        || (spec.id, name) == ("joint.tenon", "existing")
        || is_of_window(spec, name)
}

/// Whether the window knows the value from what was clicked last. On a line it needs its name.
pub(crate) fn is_of_window(spec: &CommandSpec, name: &str) -> bool {
    matches!(name, NEAR | AXES_OF) && (is_moving(spec) || matches!(spec.id, LENGTH | TRIM))
}

/// Whether this is what stretching asks first: a measure of each part, or a side of all.
pub(crate) fn is_side_usual(spec: &CommandSpec, param: &ParamSpec) -> bool {
    spec.id == STRETCH && param.name == WAY
}

/// Whether the point that was clicked last says which end is meant, because nobody did, by name or by a point.
pub(crate) fn wants_near<'a>(spec: &CommandSpec, said: impl Fn(&str) -> Option<&'a Value>) -> bool {
    let changes_end = match spec.id {
        // A point up to which it goes says it as well.
        STRETCH => way(spec, &said) == Way::Length && said("to").is_none(),
        id => id == LENGTH,
    };
    let is_visible = said(VISIBLE).is_some_and(|value| *value == Value::Bool(true));
    changes_end && !is_visible && !any(&[END, NEAR], &said)
}

/// Whether the end has no usual value, so that somebody has to be asked if nothing was clicked.
pub(crate) fn has_no_usual_end(spec: &CommandSpec) -> bool {
    spec.id == LENGTH
}

/// Whether this asks which end of the timbers moves.
pub(crate) fn asks_for_end(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    matches!(spec.id, LENGTH | STRETCH) && asked.name == END
}

/// Whether the end at the point that was clicked last is what Enter takes. It has to be asked for, since a cut at the
/// wrong end is seen late.
pub(crate) fn offers_end(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    spec.id == END_CUT && asked.name == END
}

/// The parameter for a word that says the angle of a turn by directions: a point at the question for the angle is where it
/// points now, as a click there, and `x` at the question for the new direction is the axis to lay it along.
pub(crate) fn says_direction(
    spec: &CommandSpec,
    asked: &ParamSpec,
    word: &str,
) -> Option<&'static str> {
    let is_one = |name| match name {
        ANGLE => is_point(word).then_some(FACING),
        TOWARDS => is_letter(word.trim()).then_some(ONTO),
        _ => None,
    };
    is_one(asked.name).filter(|_| is_moving(spec))
}

/// The parameter for a word that says which end is meant: a point at the question for the end, or `anfang`
/// where the length asks for something else.
pub(crate) fn says_end(spec: &CommandSpec, asked: &ParamSpec, word: &str) -> Option<&'static str> {
    if asks_for_end(spec, asked) {
        return word.contains(';').then_some(NEAR);
    }
    let end = spec.params.iter().find(|param| param.name == END)?;
    let is_measure = matches!(asked.kind, ParamKind::Length | ParamKind::Point);
    let is_end = || read(end.kind, word, &Context::default()).is_ok();
    (spec.id == LENGTH && is_measure && is_end()).then_some(END)
}

/// The value that was read, with the sign of a zero where that counts: `-0` puts the image on the other side.
pub(crate) fn with_sign(spec: &CommandSpec, param: &ParamSpec, word: &str, value: Value) -> Value {
    let is_signed = spec.id == MIRROR && param.name == DISTANCE;
    let is_zero = value.as_f64().is_some_and(|value| value == 0.0);
    if is_signed && is_zero && word.trim().starts_with('-') {
        Value::from(-0.0)
    } else {
        value
    }
}

/// Whether the direction is one of a part: its length, width or height.
pub(crate) fn is_of_part<'a>(said: impl Fn(&str) -> Option<&'a Value>) -> bool {
    let is_own = |own: &Value| own == "l" || own == "w" || own == "h";
    [ALONG, ABOUT]
        .iter()
        .any(|name| said(name).is_some_and(is_own))
}

/// Whether it goes along a direction as far as to a point, and nobody said from where.
pub(crate) fn wants_start<'a>(
    spec: &CommandSpec,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    is_moving(spec) && goes_to_point(&said) && said("to").is_some() && said("from").is_none()
}

/// Whether the first of two points along a direction is still missing. Then a point that is typed or clicked is that
/// one, if there is no active point: on a line and in the strip the first one is where it starts.
pub(crate) fn lacks_start<'a>(
    spec: &CommandSpec,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    is_moving(spec) && spec.id != MIRROR && said(ALONG).is_some() && !any(&OF_POINTS, &said)
}

/// Whether two points say how far it goes along a direction.
fn goes_to_point<'a>(said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    said(ALONG).is_some() && said(DISTANCE).is_none() && any(&OF_POINTS, said)
}

fn any<'a>(names: &[&str], said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    names.iter().any(|name| said(name).is_some())
}

/// Which way is taken with what is said so far.
fn way<'a>(spec: &CommandSpec, said: &impl Fn(&str) -> Option<&'a Value>) -> Way {
    let by_points = || {
        if any(&OF_POINTS, said) {
            Way::Points
        } else {
            Way::Distance
        }
    };
    match (spec.id, said(WAY).and_then(Value::as_str)) {
        (ROTATE, _) | (COPY, Some("turn")) => Way::Turn,
        (STRETCH, Some("side" | "box")) => by_points(),
        (STRETCH, Some("length")) => Way::Length,
        (STRETCH, Some(_)) => Way::Section,
        (STRETCH, None) if any(&OF_DISTANCE, said) || any(&OF_POINTS, said) => by_points(),
        (STRETCH, None) if any(&OF_BOX, said) => Way::Distance,
        (STRETCH, None) => Way::Length,
        (_, Some("points")) => Way::Points,
        (_, Some(_)) if !goes_to_point(said) => Way::Distance,
        (COPY, None) if any(&OF_TURN, said) => Way::Turn,
        _ => by_points(),
    }
}

/// Whether the axis goes through two points.
fn is_line<'a>(said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    match said(ABOUT) {
        Some(about) => about == "points",
        None => any(&OF_POINTS, said),
    }
}

/// Whether what lies in a box is stretched.
fn is_box<'a>(said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    match said(WAY) {
        Some(way) => way == "box",
        None => any(&OF_BOX, said),
    }
}

/// Whether the parameter does not count with what is said, because another way is taken.
pub(crate) fn is_off<'a>(
    spec: &CommandSpec,
    name: &str,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    let is_said = |name: &str| said(name).is_some();
    match spec.id {
        // From one point to another, or along a direction, which has a distance or a point as well.
        DIVIDE => {
            let has_points = any(&OF_POINTS, &said);
            return match name {
                ALONG => has_points && !is_said(ALONG),
                DISTANCE => has_points || !is_said(ALONG),
                "from" | "to" => is_said(DISTANCE) || is_said(ALONG) && !has_points,
                _ => false,
            };
        }
        // A point and the normal, or a direction with a distance or a point.
        MIRROR => {
            return match name {
                ALONG => any(&OF_PLANE, &said) && !is_said(ALONG),
                DISTANCE => is_said("point") || !is_said(ALONG),
                "point" => is_said(DISTANCE) || is_said(ALONG) && !is_said("point"),
                "normal" => is_said(ALONG) || is_said(DISTANCE),
                _ => false,
            };
        }
        _ if !is_moving(spec) => return false,
        _ => {}
    }
    let way = way(spec, &said);
    let is_line = way == Way::Turn && is_line(&said);
    let is_shift = matches!(way, Way::Distance | Way::Points);
    // The end or the side that is nearer to a point goes there, and the other one stays.
    let is_goal = spec.id == STRETCH && matches!(way, Way::Length | Way::Section);
    let has_goal = is_goal && is_said("to");
    match name {
        ALONG if way == Way::Points => !is_said(ALONG),
        ALONG | DISTANCE => way != Way::Distance || is_said("by"),
        "by" => way != Way::Distance,
        // One that is told and has no target is refused, not dropped.
        STOP_SHORT => way == Way::Turn || !any(&OF_POINTS, &said) && !is_said(STOP_SHORT),
        "to" if has_goal => false,
        "change" | "end" | "stays" if has_goal => !is_said(name),
        "from" | "to" => way != Way::Points && !is_line,
        ABOUT => way != Way::Turn || said("axis").is_some(),
        CENTRE | "axis" => way != Way::Turn || is_line,
        ANGLE => way != Way::Turn || any(&OF_DIRECTIONS, &said),
        FACING => way != Way::Turn || is_said(ANGLE),
        // Asked once somebody said where it points now.
        TOWARDS => way != Way::Turn || is_said(ONTO) || !is_said(FACING),
        ONTO => way != Way::Turn || is_said(TOWARDS) || !is_said(FACING),
        "change" => is_shift || said("measure").is_some(),
        "measure" => is_shift,
        "end" => way != Way::Length || is_said(NEAR),
        NEAR => way != Way::Length,
        "stays" => way != Way::Section,
        "keep" => !is_shift,
        "corner" | "opposite" => !is_box(&said),
        "elements" => spec.id == STRETCH && is_box(&said),
        _ => false,
    }
}

/// Whether the value does not go with what is said already.
pub(super) fn clashes<'a>(
    spec: &CommandSpec,
    name: &str,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    let is_said = |name: &str| said(name).is_some();
    match (spec.id, name) {
        (DIVIDE, DISTANCE) => return any(&OF_POINTS, &said),
        (DIVIDE, "from" | "to") => return is_said(DISTANCE),
        (MIRROR, DISTANCE) => return any(&OF_PLANE, &said),
        (MIRROR, ALONG) => return is_said("normal"),
        (MIRROR, "point") => return is_said(DISTANCE),
        (MIRROR, "normal") => return is_said(DISTANCE) || is_said(ALONG),
        (DIVIDE | MIRROR, _) => return false,
        _ if !is_moving(spec) => return false,
        _ => {}
    }
    let taken = way(spec, &said);
    let is_decided = spec.id == ROTATE || is_said(WAY) || way_with(spec, &said).is_some();
    let is_free = match name {
        "from" | "to" if is_said(ALONG) && !is_said(DISTANCE) => true,
        "to" if spec.id == STRETCH && matches!(taken, Way::Length | Way::Section) => {
            !any(&["change", "measure"], &said)
        }
        // It names the end that goes to the point.
        "end" if spec.id == STRETCH && taken == Way::Length => is_said("to"),
        "from" | "to" if taken == Way::Turn => !any(&[ABOUT, CENTRE, "axis"], &said),
        "from" | "to" if spec.id == STRETCH => taken == Way::Distance && !any(&OF_DISTANCE, &said),
        // A side that was told its distance can still turn out to be a box.
        "corner" | "opposite" if !is_said(WAY) => {
            matches!(taken, Way::Distance | Way::Points)
        }
        "elements" => true,
        // On a line the new direction can come first.
        TOWARDS if taken == Way::Turn => !is_said(ANGLE) && !is_said(ONTO),
        ONTO if taken == Way::Turn => !is_said(ANGLE) && !is_said(TOWARDS),
        // The points may come behind it.
        STOP_SHORT => taken != Way::Turn && !any(&OF_DISTANCE[1..], &said),
        _ => false,
    };
    let is_second = name == "axis" && is_said(ABOUT);
    is_second || is_decided && !is_free && is_off(spec, name, &said)
}

/// Whether the command cannot do without the value, as long as it [counts](is_off).
pub(crate) fn is_needed(spec: &CommandSpec, name: &str) -> bool {
    match spec.id {
        DIVIDE => matches!(name, DISTANCE | "from" | "to"),
        MIRROR => matches!(name, DISTANCE | "point" | "normal"),
        LENGTH => name == "end",
        // One of several ways to say which joints go, and Enter alone says none.
        "joint.edit" => name == "joint",
        "joint.delete" => matches!(name, "joint" | "kind"),
        _ => {
            is_moving(spec)
                && matches!(
                    name,
                    ALONG
                        | DISTANCE
                        | "from"
                        | "to"
                        | ANGLE
                        | TOWARDS
                        | "change"
                        | "corner"
                        | "opposite"
                )
        }
    }
}

/// The last question at the mirror, after the plane is known.
pub(crate) fn is_of_mirror(spec: &CommandSpec, name: &str) -> bool {
    spec.id == MIRROR && name == "copy"
}

/// The way that is taken by saying these values, if nobody chose one: the parameter that says so and its
/// choice.
pub(crate) fn way_with<'a>(
    spec: &CommandSpec,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> Option<(&'static str, &'static str)> {
    if !is_moving(spec) || matches!(spec.id, DIVIDE | MIRROR) {
        return None;
    }
    let taken = way(spec, &said);
    let is_shift = any(&OF_DISTANCE, &said) || any(&OF_POINTS, &said);
    let key = match taken {
        _ if spec.id == ROTATE || said(WAY).is_some() => None,
        Way::Turn => Some("turn"),
        _ if spec.id == STRETCH && is_box(&said) => Some("box"),
        Way::Points | Way::Distance if spec.id == STRETCH => Some("side"),
        Way::Points if said(ALONG).is_none() => Some("points"),
        Way::Points | Way::Distance => is_shift.then_some("distance"),
        Way::Length | Way::Section => any(&OF_MEASURE, &said).then_some("length"),
    };
    let is_open_line = taken == Way::Turn && said(ABOUT).is_none() && is_line(&said);
    let line = || is_open_line.then_some((ABOUT, "points"));
    key.map(|key| (WAY, key)).or_else(line)
}

/// The parameter for which a point that is clicked at this question is meant, if the question is not for a
/// point itself: the first of two, the one that says how far it goes, or the one at the end that is meant.
pub(crate) fn clicked_at(spec: &CommandSpec, asked: &ParamSpec) -> Option<&'static str> {
    match (spec.id, asked.name) {
        (LENGTH | STRETCH | END_CUT, END) => Some(NEAR),
        (MIRROR, ALONG | DISTANCE) => Some("point"),
        (_, WAY | ALONG | ABOUT) if is_moving(spec) => Some("from"),
        (_, DISTANCE) if is_moving(spec) => Some("to"),
        (STRETCH, "change") => Some("to"),
        (_, ANGLE) if is_moving(spec) => Some(FACING),
        _ => None,
    }
}

/// What the question about the angle of a turn is called, and the two points that say the same.
pub(crate) fn asked_in_turn(spec: &CommandSpec, asked: &ParamSpec) -> Option<Text> {
    let name = match asked.name {
        ANGLE => texts::ANGLE_OR_FROM,
        FACING => texts::FROM_POINT,
        TOWARDS => texts::TO_POINT,
        _ => return None,
    };
    is_moving(spec).then_some(name)
}

/// Whether this asks for the axis of a turn, which an edge answers with its direction and its place.
pub(crate) fn asks_turn_axis(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    is_moving(spec) && asked.name == ABOUT
}

/// Whether this is the first of the two points that say the angle of a turn.
pub(crate) fn is_facing(spec: &CommandSpec, name: &str) -> bool {
    is_moving(spec) && name == FACING
}

/// Whether the open question is to which point it turns, which the pointer answers before the click.
pub(crate) fn asks_towards(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    is_moving(spec) && asked.name == TOWARDS
}

/// Whether a direction answers the question for something else as well.
pub(crate) fn takes_axis(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    is_moving(spec) && matches!(asked.name, WAY | ALONG | ABOUT | TOWARDS)
}

/// Whether the value that is asked for can be told by a point instead.
pub(crate) fn takes_point(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    is_moving(spec) && (asked.name == DISTANCE || clicked_at(spec, asked) == Some("to"))
}

/// Whether the question is one that can be answered with the directions of the length, width and height of a part. The
/// first one of stretching takes the letters for the measures.
pub(crate) fn asks_direction(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    let has_along = spec.params.iter().any(|param| param.name == ALONG);
    let is_along = has_along && (asked.name == ALONG || asked.name == WAY && spec.id != STRETCH);
    is_moving(spec) && (is_along || asked.name == ABOUT)
}

/// Whether Enter at the question for the direction leads to the points instead: two, or that of a plane.
pub(crate) fn goes_on_without_direction(spec: &CommandSpec, asked: &ParamSpec) -> Option<bool> {
    let is_plane = spec.id == MIRROR;
    (asked.name == ALONG && (is_plane || spec.id == DIVIDE)).then_some(is_plane)
}

/// Whether an answer goes when the direction of these two is asked for again: it can be told by points then.
pub(crate) fn forgets(spec: &CommandSpec, asked: &str, name: &str) -> bool {
    matches!(spec.id, DIVIDE | MIRROR)
        && asked == ALONG
        && matches!(name, DISTANCE | "from" | "to" | "point" | "normal")
}

/// Whether a direction can still be told.
fn is_direction_open<'a>(spec: &CommandSpec, said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    let has_along = spec.params.iter().any(|param| param.name == ALONG);
    let others = [&OF_DISTANCE[..], &OF_POINTS, &OF_MEASURE, &["normal"]];
    let is_begun = others.iter().any(|names| any(names, said));
    let is_way = said(WAY).is_none_or(|way| way == "distance" || way == "side" || way == "box");
    has_along && is_way && !is_begun && way(spec, said) != Way::Turn
}

/// The parameters for a letter and the number that is joined to it, and where the number begins: a direction and its
/// distance in `l-625`, or for stretching a measure and its change. With `x`, `y` and `z` this is a point as well, which
/// moving, copying and stretching take for their distance.
pub(crate) fn joined<'a>(
    spec: &CommandSpec,
    word: &str,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> Option<([&'static str; 2], usize)> {
    let word = word.trim();
    let letter = word.chars().next()?;
    let is_axis =
        Axis::of(letter).is_some_and(Axis::is_fixed) && matches!(spec.id, DIVIDE | MIRROR);
    let rest = word.get(letter.len_utf8()..)?;
    let is_joined = (is_axis || is_own(letter)) && number(rest, Measure::Length).is_ok();
    let is_open = is_direction_open(spec, &said) && said("point").is_none();
    let names = if means_measure(spec, &said) {
        [WAY, "change"]
    } else {
        [ALONG, DISTANCE]
    };
    (is_joined && is_open).then_some((names, letter.len_utf8()))
}

/// Whether stretching takes `l`, `b` and `h` for the length, width and height, like the words: until a side or a box is
/// named.
fn means_measure<'a>(spec: &CommandSpec, said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    spec.id == STRETCH && said(WAY).is_none() && !any(&OF_BOX, said)
}

/// Whether the letter is one for the length, the width or the height of a part.
fn is_own(letter: char) -> bool {
    matches!(letter, 'l' | 'L' | 'b' | 'B' | 'w' | 'W' | 'h' | 'H')
}

/// Whether the word is such a letter and nothing else.
pub(super) fn is_own_axis(word: &str) -> bool {
    let mut letters = word.chars();
    letters.next().is_some_and(is_own) && letters.next().is_none()
}

/// The choice of the way that is called like this, for `höhe=240`: the height is to become 240.
pub(super) fn way_called(spec: &CommandSpec, name: &str) -> Option<&'static str> {
    let way = spec.params.iter().find(|param| param.name == WAY);
    let ParamKind::Choice(choices) = way.filter(|_| spec.id == STRETCH)?.kind else {
        return None;
    };
    let key = read(ParamKind::Choice(choices), name, &Context::default()).ok()?;
    let choice = choices.iter().find(|choice| key == choice.key)?;
    (!matches!(choice.key, "side" | "box")).then_some(choice.key)
}

/// What a new measure is typed like: `2400` of `=2400`.
pub(crate) fn new_measure<'t>(spec: &CommandSpec, word: &'t str) -> Option<&'t str> {
    word.trim().strip_prefix('=').filter(|_| spec.id == STRETCH)
}

/// The parameter that a word is for, going by what it is and by what is said already.
pub(crate) fn place_of<'a>(
    spec: &CommandSpec,
    word: &str,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> Option<&'static str> {
    let word = word.trim();
    if is_own_axis(word) && is_direction_open(spec, &said) {
        let is_measure = means_measure(spec, &said);
        return Some(if is_measure { WAY } else { ALONG });
    }
    match spec.id {
        DIVIDE => return place_in_stretch(word, &said),
        MIRROR => return place_at_plane(word, &said),
        _ => {}
    }
    let param = |name: &str| spec.params.iter().find(|param| param.name == name);
    let is_open = |name: &str| said(name).is_none() && !is_off(spec, name, &said);
    // The first of these that is still open.
    let first = |names: &[&'static str]| {
        let mut names = names.iter().copied();
        names.find(|name| param(name).is_some() && is_open(name))
    };
    let fits = |name: &str| {
        let kind = param(name).map(|param| param.kind);
        let choice = kind.filter(|kind| matches!(kind, ParamKind::Choice(_)));
        choice.is_some_and(|kind| read(kind, word, &Context::default()).is_ok())
    };
    let is_number = |measure| number(word, measure).is_ok();
    let is_begun = [&OF_TURN[..], &OF_BOX, &OF_MEASURE, &OF_DISTANCE, &OF_POINTS]
        .iter()
        .any(|names| any(names, &said));
    if said(WAY).is_none() && !is_begun && fits(WAY) {
        return Some(WAY);
    }
    if new_measure(spec, word).is_some() {
        return first(&["measure"]);
    }
    let taken = way(spec, &said);
    // A direction, a distance or a point makes a side of it.
    let is_side = taken == Way::Length && said(WAY).is_none() && !is_begun;
    match taken {
        Way::Turn if said(FACING).is_some() && is_letter(word) => first(&[ONTO]),
        Way::Turn if fits(ABOUT) && is_open(ABOUT) => Some(ABOUT),
        Way::Turn if is_bare_axis(word) => first(&["axis"]).filter(|_| said(ABOUT).is_none()),
        Way::Turn if is_point(word) && is_line(&said) => first(&["from", "to", FACING, TOWARDS]),
        Way::Turn if is_point(word) => match first(&[CENTRE]) {
            // `drehen 0;0;0 0;0;1 90` has the axis as a direction.
            None if said(ABOUT).is_none() && said("axis").is_none() => first(&["axis"]),
            // Behind the axis and a point on it: from this direction to that one.
            None => first(&[FACING, TOWARDS]),
            centre => centre,
        },
        Way::Turn if is_number(Measure::Angle) => first(&[ANGLE, "count"]),
        Way::Turn => None,
        Way::Length if is_side && fits("along") => Some("along"),
        Way::Length if is_side && word.contains(';') && !word.starts_with('@') => Some("from"),
        Way::Length if is_side && is_point(word) => Some("by"),
        Way::Length | Way::Section if is_goal(word, &said) => Some("to"),
        // Behind a point nobody is asked for the end, but it can be named.
        Way::Length if fits("end") => {
            let is_named = said("to").is_some() && said("end").is_none();
            first(&["end"]).or(is_named.then_some("end"))
        }
        Way::Section if fits("stays") => first(&["stays"]),
        Way::Length | Way::Section if is_number(Measure::Length) => first(&["change"]),
        Way::Length | Way::Section => None,
        _ if is_point(word) && first(&OF_BOX).is_some() => first(&OF_BOX),
        _ if fits("keep") => first(&["keep"]),
        Way::Points if said(ALONG).is_some() && is_number(Measure::Length) => first(&["count"]),
        Way::Points => first(&["from", "to", "count"]),
        // `x 500;0;0` goes as far as to that point.
        Way::Distance if is_target(word, &said) => Some("to"),
        Way::Distance if fits("along") && is_open("along") => Some("along"),
        // Two points, if nothing says that it goes along an axis.
        Way::Distance if word.contains(';') && !word.starts_with('@') => {
            let is_free = said(WAY).is_none_or(|way| way == "side" || way == "box");
            (is_free && !any(&OF_DISTANCE, &said)).then_some("from")
        }
        Way::Distance if is_point(word) => {
            let is_whole = said("along").is_none() && said("distance").is_none();
            first(&["by"]).filter(|_| is_whole)
        }
        Way::Distance if is_number(Measure::Length) => first(&["distance", "count"]),
        Way::Distance => None,
    }
}

/// Whether the word is the point up to which a length, width or height goes.
fn is_goal<'a>(word: &str, said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    let is_open = said(WAY).is_some() && !any(&["change", "measure", "to"], said);
    is_open && is_point(word) && word.contains(';')
}

/// Whether the word is the point up to which it goes along the direction.
fn is_target<'a>(word: &str, said: &impl Fn(&str) -> Option<&'a Value>) -> bool {
    let is_open = said(ALONG).is_some() && said(DISTANCE).is_none() && said("by").is_none();
    is_open && !any(&OF_POINTS, said) && word.contains(';') && !word.starts_with('@')
}

/// Whether the point before this one was the first of two: `x 0;0;0 500;0;0` goes from one to the other, and
/// `x 500;0;0` alone as far as to that point.
pub(super) fn follows_start<'a>(
    spec: &CommandSpec,
    word: &str,
    said: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    wants_start(spec, said) && is_point(word)
}

fn is_yes_or_no(word: &str) -> bool {
    read(ParamKind::Flag, word, &Context::default()).is_ok()
}

fn is_letter(word: &str) -> bool {
    let mut letters = word.chars();
    letters
        .next()
        .and_then(Axis::of)
        .is_some_and(Axis::is_fixed)
        && letters.next().is_none()
}

/// The place of a word for `verteilen`: `x 2000 4`, `0;0;0 2000;0;0 4 ja`.
fn place_in_stretch<'a>(
    word: &str,
    said: &impl Fn(&str) -> Option<&'a Value>,
) -> Option<&'static str> {
    let is_open = |name: &str| said(name).is_none();
    let has_points = any(&OF_POINTS, said);
    if is_letter(word) && is_open(ALONG) && !has_points {
        return Some(ALONG);
    }
    if is_target(word, said) {
        return Some("to");
    }
    if is_point(word) {
        let is_free = is_open(DISTANCE) && (is_open(ALONG) || has_points);
        let mut points = OF_POINTS.into_iter();
        return points.find(|name| is_free && is_open(name));
    }
    if number(word, Measure::Length).is_ok() {
        if !is_open(ALONG) && is_open(DISTANCE) && !has_points {
            return Some(DISTANCE);
        }
        // Before anybody said where, a number is not how many.
        let is_told = !is_open(DISTANCE) || has_points;
        return (is_told && is_open("parts") && is_open("spacing")).then_some("parts");
    }
    (is_yes_or_no(word) && is_open("last")).then_some("last")
}

/// The place of a word for `spiegeln`: `x 500`, `x 0;0;0`, `0;0;0 x ja`.
fn place_at_plane<'a>(
    word: &str,
    said: &impl Fn(&str) -> Option<&'a Value>,
) -> Option<&'static str> {
    let is_open = |name: &str| said(name).is_none();
    let is_whole = !is_open("point") || !is_open(DISTANCE);
    let wants_normal = !is_open("point") && is_open("normal") && is_open(ALONG);
    if wants_normal && (is_bare_axis(word) || is_point(word)) {
        return Some("normal");
    }
    if is_letter(word) && is_open(ALONG) && is_open("normal") {
        return Some(ALONG);
    }
    if is_point(word) {
        return (!is_whole).then_some("point");
    }
    if number(word, Measure::Length).is_ok() {
        return (!is_open(ALONG) && !is_whole).then_some(DISTANCE);
    }
    (is_yes_or_no(word) && is_open("copy")).then_some("copy")
}
