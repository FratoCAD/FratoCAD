//! What a typed word is for if it does not fit the parameter whose turn it is.

use frato_command::{CommandSpec, ParamKind, ParamSpec};
use serde_json::Value;

use super::{
    Context, follows_selection, is_distance,
    moving::is_needed,
    point::is_bare_axis,
    value as read,
    value::{is_plain_number, names_all, names_elements, names_ids, names_numbers},
    way_of,
    ways::{JOINT_DELETE, JOINT_EDIT, TIP, is_asked, number_of},
};

/// Whether this asks which end of a timber gets longer.
pub(super) fn is_end(spec: &CommandSpec, asked: &ParamSpec) -> bool {
    asked.name == "end" && is_needed(spec, asked.name)
}

/// Whether these are the numbers of several joints: `97-104`, `97;99` or `97; 99`.
fn names_joints(word: &str) -> bool {
    let numbers = word.split(['-', '–', ',', ';']);
    word.contains(['-', '–', ',', ';'])
        && numbers
            .map(str::trim)
            .map(|number| number.strip_prefix('#').unwrap_or(number))
            .all(is_plain_number)
}

/// What a word says to tipping: a point is a line to turn about, a number the angle, and `unten` what stays.
fn meant_for_tipping(spec: &CommandSpec, word: &str) -> Option<&'static str> {
    if word.contains(';') {
        return Some("centre");
    }
    let reads = |name: &str| {
        let mut params = spec.params.iter();
        let param = params.find(|param| param.name == name);
        param.is_some_and(|param| read(param.kind, word, &Context::default()).is_ok())
    };
    ["angle", "keep"].into_iter().find(|name| reads(name))
}

/// The name of the parameter that the word is for, although `asked` has its turn:
///
/// - `zeigen alle` shows everything, because `alle` is one of the ways of showing;
/// - `wandweg 3` is the wall 3 and `wandweg #3` the wall of the timber 3;
/// - `bolzen 0;0;0 y` goes along Y, because without a pointer `y` is no second point;
/// - `länge #3 ende 0;0;2500` goes to a point, because a length has no semicolons;
/// - `lösen 97-104` are several joints, because one has no range;
/// - `#3` and `alle` are elements wherever something else is asked.
pub(crate) fn meant(
    spec: &CommandSpec,
    asked: Option<&ParamSpec>,
    word: &str,
    has_pointer: bool,
) -> Option<&'static str> {
    let word = word.trim();
    let kind = asked.map(|asked| asked.kind);
    let of_selection = asked.is_some_and(follows_selection);
    let own_way = asked.and_then(|asked| way_of(spec, asked.name));
    let is_other_way = |param: &&ParamSpec| {
        let way = way_of(spec, param.name);
        way.is_some() && own_way.is_some() && way != own_way
    };
    // The timbers that a joint takes in are always called by name.
    let params = spec.params.iter();
    let mut params = params
        .filter(|param| spec.id != JOINT_EDIT || param.name == "joints" || is_asked(spec, param));
    if spec.id == TIP
        && let Some(asked) =
            asked.filter(|asked| !of_selection && asked.kind != ParamKind::Elements)
    {
        return meant_for_tipping(spec, word).filter(|name| *name != asked.name);
    }
    let found = match kind {
        Some(ParamKind::Elements | ParamKind::Point) if is_plain_number(word) => {
            number_of(spec).filter(|number| of_selection || is_other_way(number))
        }
        // `wanddaten 1,2,3` are walls, and `#1,#2` are timbers.
        Some(ParamKind::Elements | ParamKind::Point)
            if names_numbers(word)
                && number_of(spec).is_some_and(|number| number.kind == ParamKind::Counts) =>
        {
            number_of(spec).filter(|number| of_selection || is_other_way(number))
        }
        Some(ParamKind::Elements) if of_selection && !names_ids(word) => {
            // `alle` begins other choices as well, such as the same number for all, and braces in all bays
            // or all layers of a wall on a plan are no elements.
            let takes = |param: &&ParamSpec| {
                let choice = read(param.kind, word, &Context::default());
                let fits = |value: Value| !names_all(word) || value == "all";
                matches!(param.kind, ParamKind::Choice(_) | ParamKind::Choices(_))
                    && !(names_all(word) && ["braces", "layers"].contains(&param.name))
                    && choice.is_ok_and(fits)
            };
            params.find(takes)
        }
        Some(ParamKind::Point) if !has_pointer && is_bare_axis(word) => {
            let asked = asked.filter(|asked| !is_distance(asked));
            let turns = |param: &&ParamSpec| param.kind == ParamKind::Direction;
            asked.and_then(|_| params.find(|param| turns(param) && is_other_way(param)))
        }
        // `länge 0;0;2500` goes to a point, and which end does so is told by what was clicked.
        Some(ParamKind::Choice(_))
            if word.contains(';') && asked.is_some_and(|asked| is_end(spec, asked)) =>
        {
            params.find(|param| param.name == "to")
        }
        // `querschnitt 100 140 unten`: no measure, but what stays.
        Some(kind @ ParamKind::Length)
            if spec.id == "modify.section"
                && read(kind, word, &Context::default()).is_err()
                && !names_ids(word) =>
        {
            params.find(|param| {
                matches!(param.kind, ParamKind::Choice(_))
                    && read(param.kind, word, &Context::default()).is_ok()
            })
        }
        Some(ParamKind::Length) if word.contains(';') => {
            params.find(|param| param.kind == ParamKind::Point && is_other_way(param))
        }
        // `lösen 97-104` are several, and one number is one joint.
        Some(ParamKind::Joint)
            if matches!(spec.id, JOINT_DELETE | JOINT_EDIT) && names_joints(word) =>
        {
            params.find(|param| param.name == "joints")
        }
        Some(
            ParamKind::Element
            | ParamKind::Elements
            | ParamKind::Joint
            | ParamKind::Text
            | ParamKind::Path,
        ) => None,
        None if names_ids(word) => params.find(|param| param.kind == ParamKind::Elements),
        _ if names_elements(word) => params.find(|param| param.kind == ParamKind::Elements),
        _ => None,
    };
    found.map(|param| param.name)
}
