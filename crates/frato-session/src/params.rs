//! Strict reading of JSON parameters against a `CommandSpec`.
//!
//! Unknown keys, wrong types, numbers that are not finite or out of range, and ids that do not
//! exist all give `BadParameter` with a message in both languages. Nothing here panics.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use frato_command::{CommandError, CommandSpec, Fallback, Language, Message, ParamKind, ParamSpec};
use frato_geom::{DVec2, DVec3};
use frato_timber::{
    BRACE_ANGLES, CHAMFER_ANGLES, ElementId, FLANK_ANGLES, JointId, MAX_COORDINATE, MAX_DIMENSION,
    MAX_END_ANGLE, Model,
};
use serde_json::Value;

use crate::canopy_plan::PITCHES;
use crate::presets::{self, PRESET, Presets};
use crate::selection::Selection;

/// The steepest pitch a beam is drawn with; a plumb one is drawn upwards. 89 degrees.
const STEEPEST_PITCH: f64 = 89.0 * std::f64::consts::PI / 180.0;
/// Most copies one command may ask for (the model's own limit).
const MAX_COUNT: u64 = 10_000;
/// Numbers under which something is kept can grow further.
const MAX_ID: u64 = 1_000_000_000;
/// Longest text parameter, in characters.
pub const MAX_TEXT: usize = 4_000;
const MAX_PATH: usize = 4_096;
const MAX_ELEMENTS: usize = 1_000_000;
/// Most keys one command takes, and the longest of them in characters.
const MAX_KEYS: usize = 10_000;
pub(crate) const MAX_KEY: usize = 200;
const MAX_ANGLE: f64 = 1_000.0;

/// One checked value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Arg {
    Number(f64),
    Count(usize),
    /// Each at most once, in the order they were given.
    Counts(Vec<usize>),
    Text(String),
    Flag(bool),
    Choice(&'static str),
    Point(DVec3),
    /// A place without a height: a thing that is there keeps the one it has.
    InPlan(DVec2),
    Direction(DVec3),
    Element(ElementId),
    Elements(Vec<ElementId>),
    Joint(JointId),
    Path(String),
    Object(serde_json::Map<String, Value>),
    Rounds(Vec<crate::by_value::filter::Round>),
    Points(Vec<DVec3>),
    PointLists(Vec<Vec<DVec3>>),
    Choices(Vec<&'static str>),
    Keys(Vec<String>),
    /// `null` for an optional value in a partial set: take the value away.
    Clear,
}

/// What the parameters of one command came to.
#[derive(Debug, Default, Clone)]
pub(crate) struct Args {
    values: BTreeMap<&'static str, Arg>,
    /// The names the caller wrote or a preset filled in, as opposed to those that got a default.
    explicit: BTreeSet<&'static str>,
    /// The language to take if the command says none, see [`Args::language`].
    pub spoken: Option<Language>,
}

/// What the reader needs to know about the document.
pub(crate) struct Lookup<'a> {
    pub model: &'a Model,
    pub selection: &'a Selection,
    pub presets: &'a Presets,
}

pub(crate) fn bad(name: &str, en: impl Into<String>, de: impl Into<String>) -> CommandError {
    CommandError::BadParameter {
        name: name.to_owned(),
        message: Message::new(en, de),
    }
}

/// An error about a value inside of `params`, the values of another command.
pub(crate) fn inside_params(error: CommandError) -> CommandError {
    match error {
        CommandError::BadParameter { name, message } => CommandError::BadParameter {
            name: format!("params.{name}"),
            message,
        },
        other => other,
    }
}

impl Args {
    /// True if the caller or a preset gave this parameter, not a default.
    pub fn given(&self, name: &str) -> bool {
        self.explicit.contains(name)
    }

    pub fn rounds(&self, name: &str) -> Option<&[crate::by_value::filter::Round]> {
        match self.values.get(name) {
            Some(Arg::Rounds(items)) => Some(items),
            _ => None,
        }
    }

    /// A number from the command or its preset, leaving the choice of a default to the caller.
    pub fn given_number(&self, name: &str) -> Option<f64> {
        self.number(name).filter(|_| self.given(name))
    }

    /// Only those of these values that the caller or a preset gave: what is changed at something that is there.
    pub fn patch(&self, names: &[&str]) -> Self {
        let is_named = |name: &&'static str| names.contains(name) && self.given(name);
        let values = self.values.iter().filter(|(name, _)| is_named(name));
        Self {
            values: values.map(|(name, value)| (*name, value.clone())).collect(),
            explicit: self.explicit.iter().copied().filter(is_named).collect(),
            spoken: self.spoken,
        }
    }

    /// The language of what the command writes: as it is told, else that of the window. None if nobody
    /// says, which is the case without a window.
    pub fn language(&self) -> Option<Language> {
        match self.choice("language") {
            Some("en") => Some(Language::English),
            Some(_) => Some(Language::German),
            None => self.spoken,
        }
    }

    pub fn points(&self, name: &str) -> Option<&[DVec3]> {
        match self.values.get(name) {
            Some(Arg::Points(v)) => Some(v),
            _ => None,
        }
    }

    pub fn point_lists(&self, name: &str) -> Option<&[Vec<DVec3>]> {
        match self.values.get(name) {
            Some(Arg::PointLists(v)) => Some(v),
            _ => None,
        }
    }

    pub fn choices(&self, name: &str) -> Option<&[&'static str]> {
        match self.values.get(name) {
            Some(Arg::Choices(v)) => Some(v),
            _ => None,
        }
    }

    pub fn keys(&self, name: &str) -> Option<&[String]> {
        match self.values.get(name) {
            Some(Arg::Keys(v)) => Some(v),
            _ => None,
        }
    }

    pub fn is_clear(&self, name: &str) -> bool {
        matches!(self.values.get(name), Some(Arg::Clear))
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        match self.values.get(name) {
            Some(Arg::Number(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn count(&self, name: &str) -> Option<usize> {
        match self.values.get(name) {
            Some(Arg::Count(v)) => Some(*v),
            _ => None,
        }
    }

    /// The numbers of the walls, roofs and the like that are named, each at most once.
    pub fn numbers_of(&self, name: &str) -> Option<Vec<u32>> {
        let number = |own: &usize| u32::try_from(*own).unwrap_or(u32::MAX);
        match self.values.get(name) {
            Some(Arg::Count(own)) => Some(vec![number(own)]),
            Some(Arg::Counts(all)) => Some(all.iter().map(number).collect()),
            _ => None,
        }
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.values.get(name) {
            Some(Arg::Text(v) | Arg::Path(v)) => Some(v),
            _ => None,
        }
    }

    pub fn flag(&self, name: &str) -> Option<bool> {
        match self.values.get(name) {
            Some(Arg::Flag(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn choice(&self, name: &str) -> Option<&'static str> {
        match self.values.get(name) {
            Some(Arg::Choice(v)) => Some(v),
            _ => None,
        }
    }

    pub fn vector(&self, name: &str) -> Option<DVec3> {
        match self.values.get(name) {
            Some(Arg::Point(v) | Arg::Direction(v)) => Some(*v),
            Some(Arg::InPlan(v)) => Some(v.extend(0.0)),
            _ => None,
        }
    }

    /// A point that may have come without a height, and then lies on this one. Whatever is there already
    /// and has a height takes its places from here, so that it does not fall to the ground.
    pub fn point_at(&self, name: &str, height: f64) -> Option<DVec3> {
        let point = self.vector(name)?;
        let is_open = self.in_plan(name).is_some();
        Some(if is_open { point.with_z(height) } else { point })
    }

    /// A point that came without a height.
    pub fn in_plan(&self, name: &str) -> Option<DVec2> {
        match self.values.get(name) {
            Some(Arg::InPlan(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn element(&self, name: &str) -> Option<ElementId> {
        match self.values.get(name) {
            Some(Arg::Element(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn elements(&self, name: &str) -> Option<&[ElementId]> {
        match self.values.get(name) {
            Some(Arg::Elements(v)) => Some(v),
            _ => None,
        }
    }

    /// Replaces the elements a command works on, for example by everything joined to them.
    pub fn set_elements(&mut self, name: &'static str, ids: Vec<ElementId>) {
        self.values.insert(name, Arg::Elements(ids));
    }

    pub fn joint(&self, name: &str) -> Option<JointId> {
        match self.values.get(name) {
            Some(Arg::Joint(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn object(&self, name: &str) -> Option<&serde_json::Map<String, Value>> {
        match self.values.get(name) {
            Some(Arg::Object(v)) => Some(v),
            _ => None,
        }
    }

    /// The names that were given, in alphabetical order.
    pub fn names(&self) -> Vec<&'static str> {
        self.values.keys().copied().collect()
    }
}

/// A parameter the command needs but the spec table did not provide: a mistake of the program,
/// reported instead of crashing.
pub(crate) fn missing(name: &str) -> CommandError {
    bad(name, "the parameter is missing", "Der Parameter fehlt")
}

pub(crate) fn need<T>(value: Option<T>, name: &str) -> Result<T, CommandError> {
    value.ok_or_else(|| missing(name))
}

/// Reads all parameters of `spec`. With `partial`, nothing is required and nothing gets a
/// default; `null` clears an optional value. What is not given comes from the preset, if one is
/// named, before any default. `allow_empty` lets a command that works on the selection run with
/// nothing selected.
pub(crate) fn parse(
    spec: &CommandSpec,
    params: &Value,
    cx: &Lookup<'_>,
    partial: bool,
    allow_empty: bool,
) -> Result<Args, CommandError> {
    let empty = serde_json::Map::new();
    let object = match params {
        Value::Object(map) => map,
        Value::Null => &empty,
        _ => {
            return Err(bad(
                "params",
                "the parameters must be a JSON object",
                "Die Parameter müssen ein JSON-Objekt sein",
            ));
        }
    };
    for key in object.keys() {
        if !spec.params.iter().any(|p| p.name == key) {
            return Err(bad(
                &shorten(key),
                format!(
                    "unknown parameter; {} takes: {}",
                    spec.id,
                    names_of(spec.params, false)
                ),
                format!(
                    "Unbekannter Parameter; {} kennt: {}",
                    spec.id,
                    names_of(spec.params, true)
                ),
            ));
        }
    }
    let mut preset = preset_values(spec, object, cx)?;
    preset.retain(|name, _| {
        let said = other_way(spec.id, name).and_then(|other| object.get(other));
        said.is_none_or(Value::is_null)
    });
    let mut args = Args::default();
    for param in spec.params {
        if let (None, Some(value)) = (object.get(param.name), preset.get(param.name)) {
            let arg = read(spec.id, param, value, cx, false).map_err(|_| unusable(param.name))?;
            args.values.insert(param.name, arg);
            args.explicit.insert(param.name);
            continue;
        }
        match object.get(param.name) {
            Some(Value::Null) if partial && matches!(param.fallback, Fallback::Optional) => {
                args.values.insert(param.name, Arg::Clear);
            }
            Some(value) => {
                let arg = read(spec.id, param, value, cx, partial)?;
                args.values.insert(param.name, arg);
                args.explicit.insert(param.name);
            }
            None if partial => {}
            None => {
                if let Some(arg) = fallback(spec.id, param, cx, allow_empty)? {
                    args.values.insert(param.name, arg);
                }
            }
        }
    }
    Ok(args)
}

/// The parameter that says the same thing in another way. What the caller gives of one keeps a preset
/// from saying the other.
fn other_way(command: &str, name: &str) -> Option<&'static str> {
    match (command, name) {
        ("stair.create", "steps") => Some("rise"),
        ("stair.create", "rise") => Some("steps"),
        ("stair.create", "going") => Some("run"),
        ("stair.create", "run") => Some("going"),
        ("canopy.create" | "canopy.edit", "height") => Some("top"),
        ("canopy.create" | "canopy.edit", "top") => Some("height"),
        ("canopy.create" | "canopy.edit", "pitch") => Some("at_house"),
        ("canopy.create" | "canopy.edit", "at_house") => Some("pitch"),
        ("canopy.create" | "canopy.edit", "posts") => Some("post_spacing"),
        ("canopy.create" | "canopy.edit", "post_spacing") => Some("posts"),
        ("railing.create", "spacing") => Some("posts"),
        ("railing.create", "posts") => Some("spacing"),
        ("timberwall.create", "rails") => Some("rail_heights"),
        ("timberwall.create", "rail_heights") => Some("rails"),
        ("timberwall.create", "braces") => Some("fields"),
        ("timberwall.create", "fields") => Some("braces"),
        ("timberwall.create", "height") => Some("to_floor"),
        ("windows.create" | "windows.fit", "place") => Some("setback"),
        ("windows.create" | "windows.fit", "setback") => Some("place"),
        _ => None,
    }
}

/// The values of the preset that the parameters name; none if they name none.
fn preset_values(
    spec: &CommandSpec,
    object: &serde_json::Map<String, Value>,
    cx: &Lookup<'_>,
) -> Result<serde_json::Map<String, Value>, CommandError> {
    let named = spec
        .params
        .iter()
        .find(|p| p.name == PRESET)
        .zip(object.get(PRESET).filter(|value| !value.is_null()));
    let Some((param, value)) = named else {
        return Ok(serde_json::Map::new());
    };
    let Arg::Text(name) = read(spec.id, param, value, cx, false)? else {
        return Err(missing(PRESET));
    };
    let values = presets::find(cx.presets, spec.id, &name, PRESET)?;
    match presets::foreign_key(spec, values) {
        Some(key) => Err(unusable(key)),
        None => Ok(values.clone()),
    }
}

/// Presets are checked when they are saved, but a file may hold anything.
fn unusable(key: &str) -> CommandError {
    let key = shorten(key);
    bad(
        PRESET,
        format!("the preset holds a value for `{key}` that cannot be used; save it again"),
        format!(
            "Die Vorgabe enthält für „{key}“ einen Wert, der sich nicht verwenden lässt; die Vorgabe neu speichern"
        ),
    )
}

fn names_of(params: &[ParamSpec], german: bool) -> String {
    if params.is_empty() {
        return if german { "keine" } else { "nothing" }.to_owned();
    }
    params.iter().map(|p| p.name).collect::<Vec<_>>().join(", ")
}

/// At most 60 characters of a hostile string, without control characters.
pub(crate) fn shorten(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(60)
        .collect()
}

/// Joint commands that take a pair, or `elements` whose partners are found by contact.
pub(crate) const PAIRING: [&str; 11] = [
    "joint.trim",
    "joint.tenon",
    "joint.step",
    "joint.dovetail",
    "joint.splice",
    "joint.bridle",
    "joint.half_lap",
    "joint.birdsmouth",
    "joint.ridge",
    "joint.hanger",
    "joint.bracket",
];

fn fallback(
    command: &str,
    param: &ParamSpec,
    cx: &Lookup<'_>,
    allow_empty: bool,
) -> Result<Option<Arg>, CommandError> {
    // Only elements that may be left out fall back to the selection. The others of an assembly are then found by its name,
    // a joint takes in only what is named, one that goes away needs no timbers, and the sheets of single parts are asked for
    // by naming them.
    if matches!(param.kind, ParamKind::Elements)
        && !matches!(param.fallback, Fallback::Required)
        && !matches!(command, "assembly.alike" | "joint.edit" | "joint.delete")
        && !(command == "drawing.new" && param.name == "parts")
    {
        // The joints that find their partners by contact can also be given the pair, and what is moved
        // aside can be given as a box.
        let otherwise = PAIRING.contains(&command) || command == "modify.stretch";
        if cx.selection.is_empty() && otherwise {
            return Ok(None);
        }
        if cx.selection.is_empty() && !allow_empty {
            return Err(CommandError::NotAvailable(Message::new(
                "Nothing is selected. Select elements or name them.",
                "Es ist nichts ausgewählt. Hölzer wählen oder nennen.",
            )));
        }
        // Counting goes by the clicks, everything else by the drawing.
        let chosen = if command == "list.assign" {
            cx.selection.in_order()
        } else {
            cx.selection.iter().copied().collect()
        };
        return Ok(Some(Arg::Elements(chosen)));
    }
    Ok(match param.fallback {
        Fallback::Required => {
            return Err(bad(
                param.name,
                format!("{} is required", param.name),
                format!("{} fehlt", param.label.de),
            ));
        }
        Fallback::Optional => None,
        Fallback::Number(value) => Some(match param.kind {
            ParamKind::Count | ParamKind::CountFromZero => Arg::Count(value.max(0.0) as usize),
            _ => Arg::Number(value),
        }),
        Fallback::Text(text) => Some(match param.kind {
            ParamKind::Choice(choices) => choices
                .iter()
                .find(|c| c.key == text)
                .map_or_else(|| Arg::Text(text.to_owned()), |c| Arg::Choice(c.key)),
            _ => Arg::Text(text.to_owned()),
        }),
        Fallback::Flag(flag) => Some(Arg::Flag(flag)),
    })
}

/// Whether a single value could be given to this command.
pub(crate) fn check(
    command: &str,
    param: &ParamSpec,
    value: &Value,
    cx: &Lookup<'_>,
) -> Result<(), CommandError> {
    read(command, param, value, cx, false).map(|_| ())
}

enum Range {
    Positive,
    NonNegative,
    Any,
}

fn range_of(command: &str, name: &str) -> Range {
    match (command, name) {
        ("list.cutting", "trim_end") => Range::NonNegative,
        (
            "modify.move" | "modify.copy" | "modify.stretch" | "modify.divide" | "modify.mirror"
            | "modify.align",
            "distance",
        )
        | ("modify.stretch", "change") => Range::Any,
        ("modify.length", "by") | ("file.import_dxf" | "plan.edit", "height") => Range::Any,
        ("joint.tenon", "offset_y" | "offset_z") => Range::Any,
        ("joint.recess", "at" | "corner") | ("joint.bracket", "offset") => Range::Any,
        ("wall.create" | "wall.edit" | "timberwall.create" | "timberwall.edit", "base") => {
            Range::Any
        }
        ("joint.recess", "from")
        | ("joint.chamfer" | "joint.edge_profile", "from_start" | "from_end")
        | ("joint.brace", "tenon") => Range::NonNegative,
        ("joint.rebate", "shift") => Range::Any,
        ("joint.rebate", "base") => Range::NonNegative,
        ("joint.tongue", "offset" | "inset") => Range::NonNegative,
        ("wall.frame", "storey_lap") => Range::NonNegative,
        ("wall.frame", "grid_line" | "sheets_line" | "outer_below") => Range::Any,
        ("sheet.permit" | "drawing.permit", "ground") | ("drawing.move", "right" | "up") => {
            Range::Any
        }
        ("load.plan", "battens" | "frame") => Range::NonNegative,
        ("list.insulation", "overlap" | "oversize") => Range::NonNegative,
        ("roof.create" | "roof.edit", "height") => Range::Any,
        ("roof.create" | "roof.edit", "overhang" | "verge" | "high_overhang") => Range::NonNegative,
        ("roof.frame", "shortest" | "setback") | ("roof.join", "thickness") => Range::NonNegative,
        ("roof.layers", "last_batten" | "row_offset" | "smallest_strip") => Range::NonNegative,
        ("floor.create" | "floor.edit", "height") | ("floor.girder", "foot") => Range::Any,
        ("floor.opening", "clear") => Range::NonNegative,
        ("roof.opening", "position" | "up" | "clear") => Range::NonNegative,
        ("roof.dormer", "position" | "up" | "overhang" | "side_overhang" | "sill") => {
            Range::NonNegative
        }
        ("floor.frame", "min_clear" | "shortest" | "row_offset" | "smallest_strip") => {
            Range::NonNegative
        }
        (
            "stair.parts",
            "string_width" | "margin_above" | "margin_below" | "nosing" | "groove" | "exit_rest"
            | "post_above" | "baluster" | "least_rise" | "least_going" | "least_stride"
            | "least_width",
        ) => Range::NonNegative,
        (
            "canopy.create" | "canopy.edit",
            "overhang" | "overhang_front" | "overhang_back" | "edge" | "leg" | "tenon",
        ) => Range::NonNegative,
        ("railing.create" | "railing.edit", "inset") | ("railing.edit", "level") => Range::Any,
        ("railing.create" | "railing.edit", "lower_rail" | "lower_gap") => Range::NonNegative,
        ("wall.opening" | "timberwall.opening" | "windows.create", "position" | "sill") => {
            Range::NonNegative
        }
        ("windows.create" | "windows.edit", "threshold") => Range::NonNegative,
        ("timberwall.create" | "timberwall.edit", "brace_gap" | "pins" | "infill_inset") => {
            Range::NonNegative
        }
        ("windows.create" | "windows.fit", "setback") => Range::Any,
        ("windows.outside" | "windows.inside", "sheets" | "facade" | "lining") => Range::Any,
        ("windows.fit", "gap_sides" | "gap_top" | "gap_bottom" | "box_height")
        | ("windows.outside" | "windows.inside", _) => Range::NonNegative,
        ("wall.frame", "min_clear" | "row_offset" | "smallest_strip") => Range::NonNegative,
        ("detail.rule", "reach") => Range::NonNegative,
        ("joint.splice", "face_clearance" | "wedge") => Range::NonNegative,
        ("joint.half_lap", "side_clearance" | "back_cut") => Range::NonNegative,
        ("wall.joint" | "floor.joint" | "roof.joint", "position") => Range::NonNegative,
        (
            "detail.rule" | "wall.divide" | "floor.divide" | "roof.divide",
            "longest" | "widest" | "sheet_lap" | "sheet_lap_inside" | "plate_lap",
        ) => Range::NonNegative,
        (
            _,
            "play" | "clearance" | "gap" | "kerf" | "trim" | "hole" | "thread_hole" | "head_depth"
            | "nut_depth" | "add_length" | "add_width" | "add_height" | "round_to",
        ) => Range::NonNegative,
        _ => Range::Positive,
    }
}

fn read(
    command: &str,
    param: &ParamSpec,
    value: &Value,
    cx: &Lookup<'_>,
    partial: bool,
) -> Result<Arg, CommandError> {
    let name = param.name;
    if command == "edit.select" && matches!(name, "filter" | "rounds") {
        let rounds = if name == "filter" {
            crate::by_value::filter::line(value)
        } else {
            crate::by_value::filter::structured(value, false)
        };
        return rounds
            .map(Arg::Rounds)
            .map_err(|message| CommandError::BadParameter {
                name: name.into(),
                message,
            });
    }
    let wrong = |en: &str, de: &str| bad(name, en, format!("{}: {de}", param.label.de));
    match param.kind {
        ParamKind::Length => {
            let number = number(value).ok_or_else(|| {
                wrong(
                    "must be a number in millimetres",
                    "muss eine Zahl in Millimetern sein",
                )
            })?;
            let (limit, low_ok, zero_ok) = match range_of(command, name) {
                Range::Positive => (MAX_DIMENSION, false, false),
                Range::NonNegative => (MAX_DIMENSION, false, true),
                Range::Any => (MAX_COORDINATE, true, true),
            };
            if number.abs() > limit {
                return Err(wrong(
                    &format!("is {number} mm, at most {limit} mm either way"),
                    &format!("ist {number} mm; erlaubt sind höchstens {limit} mm nach jeder Seite"),
                ));
            }
            let fine = (number > 0.0) || (zero_ok && number == 0.0) || (low_ok && number < 0.0);
            if !fine {
                return Err(wrong(
                    if zero_ok {
                        "must not be negative"
                    } else {
                        "must be greater than zero"
                    },
                    if zero_ok {
                        "darf nicht negativ sein"
                    } else {
                        "muss größer als null sein"
                    },
                ));
            }
            Ok(Arg::Number(number))
        }
        ParamKind::Angle => {
            let number = number(value).ok_or_else(|| {
                wrong(
                    "must be a number in radians",
                    "muss eine Zahl im Bogenmaß sein",
                )
            })?;
            let (allowed, en, de) = match (command, name) {
                ("joint.end_cut", _) => (
                    -MAX_END_ANGLE..=MAX_END_ANGLE,
                    "must be at most 80 degrees either way",
                    "darf höchstens 80 Grad nach jeder Seite betragen",
                ),
                ("joint.dovetail", "flank") => (
                    FLANK_ANGLES,
                    "must be from 1 to 45 degrees",
                    "muss zwischen 1 und 45 Grad liegen",
                ),
                ("beam.create", _) => (
                    -STEEPEST_PITCH..=STEEPEST_PITCH,
                    "must be at most 89 degrees up or down",
                    "darf höchstens 89 Grad nach oben oder unten betragen",
                ),
                ("canopy.create" | "canopy.edit", "pitch") => (
                    PITCHES,
                    "must be from 1 to 45 degrees",
                    "muss zwischen 1 und 45 Grad liegen",
                ),
                ("joint.chamfer", _) => (
                    CHAMFER_ANGLES,
                    "must be from 5 to 85 degrees",
                    "muss zwischen 5 und 85 Grad liegen",
                ),
                ("joint.brace", _) => (
                    BRACE_ANGLES,
                    "must be from 10 to 80 degrees",
                    "muss zwischen 10 und 80 Grad liegen",
                ),
                _ => (
                    -MAX_ANGLE..=MAX_ANGLE,
                    "must be between -1000 and 1000 radians",
                    "muss zwischen -1000 und 1000 im Bogenmaß liegen",
                ),
            };
            if !allowed.contains(&number) {
                return Err(wrong(en, de));
            }
            Ok(Arg::Number(number))
        }
        ParamKind::Amount if value.is_string() => {
            let digits = value.as_str().map(str::trim);
            let is_plain = |text: &str| {
                let sign = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',');
                !text.is_empty() && text.len() <= 40 && text.chars().all(sign)
            };
            let text = digits.filter(|text| is_plain(text));
            let text = text.ok_or_else(|| wrong("must be a number", "muss eine Zahl sein"))?;
            Ok(Arg::Text(text.to_owned()))
        }
        ParamKind::Number | ParamKind::Amount => {
            let number =
                number(value).ok_or_else(|| wrong("must be a number", "muss eine Zahl sein"))?;
            let (low, high) = if (command, name) == ("joint.half_lap", "ratio") {
                (0.0, 1.0)
            } else {
                (-MAX_COORDINATE, MAX_COORDINATE)
            };
            if number < low || number > high {
                return Err(wrong(
                    &format!("must be between {low} and {high}"),
                    &format!("muss zwischen {low} und {high} liegen"),
                ));
            }
            Ok(Arg::Number(number))
        }
        ParamKind::Count | ParamKind::CountFromZero => {
            let least = u64::from(param.kind == ParamKind::Count);
            // The number of a plan is a name and no count.
            let most = if name == "drawing" { MAX_ID } else { MAX_COUNT };
            let count = whole(value)
                .filter(|n| (least..=most).contains(n))
                .ok_or_else(|| {
                    wrong(
                        &format!("must be a whole number from {least} to {most}"),
                        &format!("muss eine ganze Zahl von {least} bis {most} sein"),
                    )
                })?;
            Ok(Arg::Count(usize::try_from(count).unwrap_or(usize::MAX)))
        }
        ParamKind::Counts => {
            let one = std::slice::from_ref(value);
            let all = value.as_array().map_or(one, Vec::as_slice);
            let mut seen = HashSet::new();
            let read = |own: &Value| {
                let number = whole(own).filter(|own| (1..=MAX_COUNT).contains(own))?;
                usize::try_from(number).ok()
            };
            let numbers = (1..=MAX_KEYS).contains(&all.len());
            let numbers = numbers.then(|| all.iter().map(read).collect::<Option<Vec<_>>>());
            let mut numbers = numbers.flatten().ok_or_else(|| {
                wrong(
                    &format!("must be a whole number from 1 to {MAX_COUNT}, or a list of them"),
                    &format!(
                        "muss eine ganze Zahl von 1 bis {MAX_COUNT} sein oder eine Liste davon"
                    ),
                )
            })?;
            numbers.retain(|own| seen.insert(*own));
            Ok(Arg::Counts(numbers))
        }
        ParamKind::Text => {
            if matches!(
                (command, name),
                ("roof.frame", "collar_height") | ("roof.layers", "ceiling")
            ) && value.is_number()
            {
                return Ok(Arg::Text(value.to_string()));
            }
            let text = value
                .as_str()
                .ok_or_else(|| wrong("must be text", "muss ein Text sein"))?;
            if text.chars().count() > MAX_TEXT
                || text
                    .chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            {
                return Err(wrong(
                    &format!("has more than {MAX_TEXT} letters or has control characters"),
                    &format!("hat mehr als {MAX_TEXT} Buchstaben oder enthält Steuerzeichen"),
                ));
            }
            Ok(Arg::Text(text.to_owned()))
        }
        ParamKind::Flag => value
            .as_bool()
            .map(Arg::Flag)
            .ok_or_else(|| wrong("must be true or false", "muss wahr oder falsch sein")),
        ParamKind::Choice(choices) => {
            if command.starts_with("floor.")
                && name == "trimmer_joint"
                && value.as_str() == Some("butt")
            {
                return Ok(Arg::Choice("none"));
            }
            if (command, name) == ("roof.frame", "tie_joint")
                && matches!(value.as_str(), Some("hanger" | "schuh"))
            {
                return Err(wrong(
                    "a collar tie never meets a square face for a hanger",
                    "Ein Kehlbalken trifft nie rechtwinklig auf den Sparren. Ein Balkenschuh passt nicht",
                ));
            }
            let key = value
                .as_str()
                .and_then(|s| choices.iter().find(|c| c.key == s));
            match key {
                Some(choice) => Ok(Arg::Choice(choice.key)),
                None => {
                    let keys: Vec<&str> = choices.iter().map(|c| c.key).collect();
                    Err(wrong(
                        &format!("must be one of: {}", keys.join(", ")),
                        &format!("muss eines sein von: {}", keys.join(", ")),
                    ))
                }
            }
        }
        ParamKind::Point => {
            // What is made for the first time needs a height, and `by` is a way and no place.
            let is_place = param.name != "by";
            let may_be_open = is_place && (partial || matches!(param.fallback, Fallback::Optional));
            let open = || in_plan(value).filter(|_| may_be_open).map(Arg::InPlan);
            vector(value).map(Arg::Point).or_else(open).ok_or_else(|| {
                wrong(
                    &format!("must be [x, y, z] in millimetres, none beyond {MAX_COORDINATE} mm"),
                    &format!(
                        "muss [x, y, z] in Millimetern sein, keine Zahl über {MAX_COORDINATE} mm"
                    ),
                )
            })
        }
        ParamKind::Direction => {
            let v = vector(value)
                .filter(|v| v.length() >= 1e-9)
                .ok_or_else(|| {
                    wrong(
                        "must be [x, y, z] and not zero",
                        "muss [x, y, z] und nicht null sein",
                    )
                })?;
            Ok(Arg::Direction(v))
        }
        ParamKind::Element => {
            let id = whole(value)
                .map(ElementId)
                .ok_or_else(|| wrong("must be an element number", "muss eine Holznummer sein"))?;
            known_element(name, param, cx, id)?;
            Ok(Arg::Element(id))
        }
        ParamKind::Elements if command == "sheathing.fasten" && value == "all" => {
            Ok(Arg::Text("all".to_owned()))
        }
        ParamKind::Elements => {
            let list = value.as_array().ok_or_else(|| {
                wrong(
                    "must be a list of element numbers",
                    "muss eine Liste von Holznummern sein",
                )
            })?;
            // Whoever says so wants every storey or every part, whatever is selected.
            let can_be_none = matches!(
                (command, name),
                ("drawing.ground_plan", "elements") | ("drawing.new", "parts")
            );
            if list.is_empty() && !can_be_none || list.len() > MAX_ELEMENTS {
                return Err(wrong(
                    "must name at least one element",
                    "muss mindestens ein Holz nennen",
                ));
            }
            let mut ids: Vec<ElementId> = Vec::with_capacity(list.len());
            let mut seen = HashSet::with_capacity(list.len());
            for item in list {
                let id = whole(item).map(ElementId).ok_or_else(|| {
                    wrong(
                        "must be a list of element numbers",
                        "muss eine Liste von Holznummern sein",
                    )
                })?;
                known_element(name, param, cx, id)?;
                if seen.insert(id) {
                    ids.push(id);
                }
            }
            Ok(Arg::Elements(ids))
        }
        ParamKind::Joint => {
            let id = whole(value).map(JointId).ok_or_else(|| {
                wrong("must be a joint number", "muss eine Verbindungsnummer sein")
            })?;
            if cx.model.joint(id).is_none() {
                return Err(bad(
                    name,
                    format!("joint {id} does not exist"),
                    format!("Die Verbindung {id} gibt es nicht"),
                ));
            }
            Ok(Arg::Joint(id))
        }
        ParamKind::Path => {
            let path = value
                .as_str()
                .filter(|s| !s.trim().is_empty() && s.len() <= MAX_PATH && !s.contains('\0'))
                .ok_or_else(|| wrong("must be a file path", "muss ein Dateipfad sein"))?;
            Ok(Arg::Path(path.to_owned()))
        }
        ParamKind::Points => Ok(Arg::Points(points(value).ok_or_else(|| {
            wrong(
                "must be a list of [x, y, z] points, at most 10000",
                "muss eine Liste von [x, y, z]-Punkten sein, höchstens 10000",
            )
        })?)),
        ParamKind::PointLists => {
            let lists = value
                .as_array()
                .filter(|l| l.len() <= 1_000)
                .and_then(|l| l.iter().map(points).collect::<Option<Vec<_>>>())
                .ok_or_else(|| {
                    wrong(
                        "must be a list of lists of [x, y, z] points",
                        "muss eine Liste von Listen von [x, y, z]-Punkten sein",
                    )
                })?;
            Ok(Arg::PointLists(lists))
        }
        ParamKind::Choices(choices) => {
            let keys = value
                .as_array()
                .and_then(|list| {
                    list.iter()
                        .map(|item| {
                            item.as_str()
                                .and_then(|s| {
                                    let own = choices.iter().find(|c| c.key == s);
                                    own.or_else(|| choices.iter().find(|c| c.also.contains(&s)))
                                })
                                .map(|c| c.key)
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| {
                    let keys: Vec<&str> = choices.iter().map(|c| c.key).collect();
                    wrong(
                        &format!("must be a list of: {}", keys.join(", ")),
                        &format!("muss eine Liste aus diesen sein: {}", keys.join(", ")),
                    )
                })?;
            let mut unique = Vec::new();
            for key in keys {
                if !unique.contains(&key) {
                    unique.push(key);
                }
            }
            Ok(Arg::Choices(unique))
        }
        ParamKind::Keys => {
            let key = |item: &Value| {
                // The numbers of plans, as the answers of the commands have them.
                let number = item.as_u64().map(|own| own.to_string());
                let text = number.as_deref().or(item.as_str())?.trim();
                let fits = !text.is_empty()
                    && text.chars().count() <= MAX_KEY
                    && !text.chars().any(char::is_control);
                fits.then(|| text.to_owned())
            };
            let keys = value.as_array().filter(|list| list.len() <= MAX_KEYS);
            let keys = keys.and_then(|list| list.iter().map(key).collect::<Option<Vec<_>>>());
            let mut keys = keys.filter(|keys| !keys.is_empty()).ok_or_else(|| {
                wrong(
                    "must be a list of keys, none longer than 200 characters",
                    "muss eine Liste von Schlüsseln sein, keiner länger als 200 Zeichen",
                )
            })?;
            let mut seen = HashSet::with_capacity(keys.len());
            keys.retain(|key| seen.insert(key.clone()));
            Ok(Arg::Keys(keys))
        }
        ParamKind::Object => value
            .as_object()
            .map(|map| Arg::Object(map.clone()))
            .ok_or_else(|| wrong("must be a JSON object", "muss ein JSON-Objekt sein")),
    }
}

fn known_element(
    name: &str,
    _param: &ParamSpec,
    cx: &Lookup<'_>,
    id: ElementId,
) -> Result<(), CommandError> {
    if cx.model.element(id).is_some() {
        Ok(())
    } else {
        Err(bad(
            name,
            format!("element {id} does not exist"),
            format!("Das Holz {id} gibt es nicht"),
        ))
    }
}

/// A finite number. JSON cannot hold anything else, but values built in code can.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| v.is_finite())
}

/// A whole number that is not negative; `3.0` counts, `3.5` does not.
fn whole(value: &Value) -> Option<u64> {
    if let Some(n) = value.as_u64() {
        return Some(n);
    }
    let f = value.as_f64()?;
    if f.is_finite() && f >= 0.0 && f.fract() == 0.0 && f < 9.0e15 {
        Some(f as u64)
    } else {
        None
    }
}

fn points(value: &Value) -> Option<Vec<DVec3>> {
    let list = value.as_array().filter(|l| l.len() <= 10_000)?;
    list.iter().map(vector).collect()
}

fn in_plan(value: &Value) -> Option<DVec2> {
    let [x, y] = value.as_array()?.as_slice() else {
        return None;
    };
    let v = DVec2::new(number(x)?, number(y)?);
    (v.abs().max_element() <= MAX_COORDINATE).then_some(v)
}

fn vector(value: &Value) -> Option<DVec3> {
    let list = value.as_array()?;
    let mut parts = list.iter();
    let (x, y, z) = (
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    );
    if parts.next().is_some() {
        return None;
    }
    let v = DVec3::new(x, y, z);
    (v.abs().max_element() <= MAX_COORDINATE).then_some(v)
}
