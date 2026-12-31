use frato_command::{CommandGroup, CommandSpec, Fallback, ParamKind, ParamSpec};
use serde_json::Value;

use crate::window::SHOW;

use super::{
    moving,
    point::is_point,
    value::{marks_ids, names_all, names_two},
};

pub(crate) const BEAM: &str = "beam.create";
pub(crate) const ROUND_BEAM: &str = "beam.round";
/// The commands that draw one timber from its start to its end.
pub(crate) const TIMBERS: [&str; 3] = [BEAM, ROUND_BEAM, "beam.steel"];
pub(crate) const JOINT_EDIT: &str = "joint.edit";
/// Tips every timber about a line along its length.
pub(crate) const TIP: &str = "modify.roll";
pub(crate) const JOINT_DELETE: &str = "joint.delete";
pub(crate) const PRESET_SAVE: &str = "preset.save";
/// The plan that a command is about, and the things on it.
pub(crate) const PLAN_OF: &str = "drawing";
pub(crate) const THINGS: &str = "things";
const RECESS: &str = "joint.recess";
/// The flag that lets a command throw unsaved changes away.
pub(crate) const DISCARD: &str = "discard";
/// Takes from another element what is not given.
const LIKE: &str = "like";
/// Takes from saved values what is not given.
const PRESET: &str = "preset";
/// What happens to joints that are there already: no value of a joint, and nothing to keep in a preset.
const EXISTING: &str = "existing";
/// The name of a storey: things take it from the walls at their level, and few commands are for one alone.
const STOREY: &str = "storey";
const ELEMENTS: &str = "elements";
/// The number of an assembly; one of its elements in the model leads to it as well.
pub(crate) const ASSEMBLY: &str = "assembly";
/// The kinds of construction. A command that has the number of two of them changes the first: a carport can be told
/// another wall. A kind is the first half of the
/// names of its commands and the name of its number in them. **All the window has to be told of a new kind
/// is its name here.** How its commands ask and its place in the tools follow from that, and its row in the
/// list from what the session says.
pub(crate) const KINDS: [&str; 8] = [
    CANOPY, WALL, TIMBERWALL, ROOF, "floor", "stair", "railing", "windows",
];
/// The number of a construction of any kind.
const CONSTRUCTION: &str = "construction";
const WALL: &str = "wall";
const CANOPY: &str = "canopy";
const CANOPY_CREATE: &str = "canopy.create";
const CANOPY_EDIT: &str = "canopy.edit";
const TIMBERWALL: &str = "timberwall";
const TIMBERWALL_CREATE: &str = "timberwall.create";
const TIMBERWALL_EDIT: &str = "timberwall.edit";
pub const WALL_CREATE: &str = "wall.create";
pub const WALL_OPENING: &str = "wall.opening";
pub const WALL_DIVIDE: &str = "wall.divide";
pub const ROOF_DIVIDE: &str = "roof.divide";
pub const FLOOR_DIVIDE: &str = "floor.divide";
/// The number of a roof.
pub(crate) const ROOF: &str = "roof";
/// The corners of something that can stand on walls instead, see [`stands_on_walls`].
const OUTLINE: &str = "outline";

/// What there is of bars or whole boards.
pub(crate) const STOCK: &str = "stock";

/// Whether the command divides timber among bars or boards. All loose lengths behind it are those in stock, and what the
/// saw takes is told by name only: `zuschnitt 4000 5000 6000` has no saw kerf of 5000.
pub(crate) fn takes_stock(spec: &CommandSpec) -> bool {
    matches!(spec.id, "list.cutting" | "list.boards")
}

/// Whether the value is told by its name only and never has its turn on a line.
pub(crate) fn is_by_name(spec: &CommandSpec, name: &str) -> bool {
    takes_stock(spec) && matches!(name, "kerf" | "trim" | "trim_end")
}

/// Whether this is the language of names, a list or a file. It is that of the window, so it stands in no
/// strip and no form; whoever wants another one types it.
pub fn is_language(param: &ParamSpec) -> bool {
    param.name == "language" && matches!(param.kind, ParamKind::Choice(_))
}

/// Whether a person is asked for this parameter. Some are put together by the window, [`DISCARD`]
/// belongs to its question about unsaved changes, and the values of a joint follow from the joint. A
/// file is written after the choice of its name; the rare wish for auxiliary parts, for timbers
/// without their bolts or for some of the parts is typed.
pub fn is_asked(spec: &CommandSpec, param: &ParamSpec) -> bool {
    match param.kind {
        ParamKind::Object | ParamKind::PointLists => false,
        _ if is_tie(param) => false,
        _ if (spec.id, param.name) == ("edit.select", "filter") => false,
        _ if is_language(param) || moving::is_only_typed(spec, param.name) => false,
        // What is open and chosen on the plan says it.
        _ if is_of_plan(spec.id) && matches!(param.name, PLAN_OF | THINGS) => false,
        // The window begins this one itself. A line that was begun goes on with the points alone.
        _ if spec.id == "measure.angle" => matches!(param.name, "at" | "first" | "second"),
        // First a place, then the window asks for the file.
        ParamKind::Path if spec.id == PICTURE => false,
        // Whoever keeps something is not asked about deleting. That has a word of its own.
        ParamKind::Flag if spec.id == SYMBOL_SAVE => false,
        // The bar over the plan and its properties are the way for those who do not type.
        _ if is_of_views(spec.id) => param.fallback == Fallback::Required,
        // Three clicks make a dimension. How it looks is chosen when it is there.
        _ if is_put_on_plan(spec.id) => {
            param.fallback == Fallback::Required || spec.id == SIGN && param.name == "to"
        }
        // The tab with the values of the attributes is the way for those who do not type.
        _ if spec.id == SHOW && matches!(param.name, "by" | "value") => false,
        // A click says which joint. Whoever means all between some timbers names these.
        ParamKind::Elements if spec.id == JOINT_DELETE => false,
        ParamKind::Flag if param.name == DISCARD => false,
        // New stays a single keystroke. A catalogue template is chosen explicitly.
        ParamKind::Text if spec.id == "file.new" && param.name == "catalog" => false,
        ParamKind::Flag if spec.id.starts_with("file.export_") => false,
        _ if spec.id.starts_with("file.export_")
            && matches!(param.name, "parts" | "storey" | "view") =>
        {
            false
        }
        kind => spec.id != JOINT_EDIT || kind == ParamKind::Joint,
    }
}

/// Whether a value without a name on the line can be for it. Which plan and which things are meant is never asked for,
/// but can be typed: `implanausblenden front/name`.
pub(crate) fn is_bare(spec: &CommandSpec, param: &ParamSpec) -> bool {
    is_asked(spec, param)
        || is_of_views(spec.id)
        || spec.id == PICTURE && param.kind == ParamKind::Path
        || is_of_plan(spec.id) && matches!(param.name, PLAN_OF | THINGS)
}

/// Whether a command is about the views of a plan.
fn is_of_views(id: &str) -> bool {
    id.starts_with("drawing.view_") || matches!(id, "drawing.arrange" | "drawing.measure")
}

const ENVELOPE_SET: &str = "envelope.set";
const PICTURE: &str = "drawing.picture";
const SYMBOL_SAVE: &str = "drawing.symbol_save";
/// Only a fastener among its signs has a second end.
const SIGN: &str = "drawing.sign";

/// Whether a command works on the plans.
pub(crate) fn is_of_plan(id: &str) -> bool {
    id.starts_with("drawing.")
}

/// The command that keeps in the drawing what this one prints. It takes the same values but the file.
pub(crate) fn kept_by(id: &str) -> Option<&'static str> {
    match id {
        "sheet.permit" => Some("drawing.permit"),
        "sheet.ground_plan" => Some("drawing.ground_plan"),
        "sheet.part" => Some("drawing.new"),
        _ => None,
    }
}

/// Whether a command puts something on the plan where somebody clicks.
pub(crate) fn is_put_on_plan(id: &str) -> bool {
    crate::drawing::is_drawn(id)
        || matches!(
            id,
            "drawing.dimension" | "drawing.angle" | "drawing.diameter" | "drawing.level"
        )
}

/// Whether it does something to things on a plan that have to be chosen.
pub(crate) fn needs_things(spec: &CommandSpec) -> bool {
    let is_needed =
        |param: &ParamSpec| param.name == THINGS && matches!(param.fallback, Fallback::Required);
    is_of_plan(spec.id) && spec.params.iter().any(is_needed)
}

/// Whether the parameter can be written on a line as `name=value`, also if nobody is asked for it.
pub fn is_typed(param: &ParamSpec) -> bool {
    !matches!(param.kind, ParamKind::Object | ParamKind::PointLists)
}

/// Whether this command is told the parameter of another one as well: a joint is changed by the
/// values it was made with, and a preset keeps values of its command.
pub fn takes_over(spec: &CommandSpec, param: &ParamSpec) -> bool {
    match spec.id {
        JOINT_EDIT => {
            param.name != EXISTING
                && !matches!(
                    param.kind,
                    ParamKind::Element
                        | ParamKind::Elements
                        | ParamKind::Joint
                        | ParamKind::PointLists
                        | ParamKind::Object
                )
        }
        PRESET_SAVE => is_storable(param),
        _ => false,
    }
}

/// The number of a wall and the like, where elements lead to the same.
pub fn number_of(spec: &CommandSpec) -> Option<&'static ParamSpec> {
    let mut params = spec.params.iter();
    params.find(|param| {
        matches!(
            param.kind,
            ParamKind::Count | ParamKind::CountFromZero | ParamKind::Counts
        ) && is_number(param.name)
    })
}

/// Whether this text is a list of the numbers of wall, floor and roof elements, which goes on as long as numbers follow:
/// `order=3 5 1-2`.
pub(crate) fn lists_numbers(spec: &CommandSpec, name: &str) -> bool {
    spec.id == "load.plan" && matches!(name, NUMBERS | "order")
}

/// The parameter for bare numbers, where they are not those of timbers: `verladen 3`.
pub(crate) const NUMBERS: &str = "numbers";

/// Numbers of what is told by its elements first: they are in sight, and the numbers are not.
fn is_number(name: &str) -> bool {
    name == CONSTRUCTION || KINDS.contains(&name)
}

/// The kind of construction that the command is about.
pub(crate) fn kind_of(spec: &CommandSpec) -> Option<&'static str> {
    let (family, _) = spec.id.split_once('.')?;
    KINDS.into_iter().find(|kind| *kind == family)
}

/// Whether there is no doubt which construction the command is to change if there is only one of its kind.
/// Walls stand side by side, so the session always wants to know which one, and so it does before it
/// deletes anything.
pub(crate) fn needs_no_choice(spec: &CommandSpec) -> bool {
    let kind = kind_of(spec).filter(|kind| *kind != WALL);
    let first_way = ways(spec).map(|[first, _]| first);
    spec.group == CommandGroup::Modify && kind.is_some_and(|kind| first_way == Some(vec![kind]))
}

/// Whether the parameter is only offered, for whoever wants it, and never comes up by itself.
pub fn is_extra(param: &ParamSpec) -> bool {
    let is_like = param.kind == ParamKind::Element && param.name == LIKE;
    is_preset(param) || is_like || param.kind == ParamKind::Text && param.name == STOREY
}

/// Whether the command places parts that hang at the cursor.
pub fn places(command: &str) -> bool {
    matches!(
        command,
        "clipboard.paste" | "file.insert" | "catalog.insert"
    )
}

/// Whether nobody is asked for this value of the command, although it stands among the others for whoever
/// wants it.
pub fn is_by_the_way(spec: &CommandSpec, param: &ParamSpec) -> bool {
    is_extra(param)
        || param.name == moving::STOP_SHORT
        || places(spec.id) && matches!(param.name, "turn" | "base")
        || spec.id == "clipboard.copy" && param.name == "base"
        || spec.id == "modify.length" && param.name == moving::VISIBLE
        || spec.id == WALL_OPENING && param.name == "window"
        || matches!(spec.id, JOINT_DELETE | JOINT_EDIT) && param.name == "joints"
        || spec.id == "edit.select" && param.name == "name"
        || spec.id == "catalog.save" && matches!(param.name, "base" | "replace")
        || spec.id.starts_with("catalog.") && matches!(param.name, "revision" | "prices")
        || spec.id == "view.save" && param.name == "by"
        || spec.id == "joint.ridge" && param.name == "gap"
        || spec.id == TIP && matches!(param.name, "angle" | "keep")
}

/// Whether the parameter is the name of a preset.
pub fn is_preset(param: &ParamSpec) -> bool {
    param.kind == ParamKind::Text && param.name == PRESET
}

/// Whose name a parameter takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// A group of construction details.
    Group,
    /// A detail in one of them.
    Detail,
}

/// Whether the parameter is the name of a group of construction details or of a detail.
pub fn named_details(spec: &CommandSpec, param: Option<&ParamSpec>) -> Option<Named> {
    let param = param.filter(|param| param.kind == ParamKind::Text)?;
    let is_of_details = spec.id.starts_with("detail.");
    let is_of_walls = spec.id.starts_with("wall.") || spec.id.starts_with("roof.");
    match param.name {
        "name" if is_of_details => Some(Named::Group),
        "details" if is_of_walls => Some(Named::Group),
        "detail" if is_of_details || is_of_walls => Some(Named::Detail),
        "start_detail" | "end_detail" if is_of_walls => Some(Named::Detail),
        _ => None,
    }
}

/// Whether the question is which of the saved views is meant.
pub fn is_saved_view(spec: &CommandSpec, param: Option<&ParamSpec>) -> bool {
    matches!(spec.id, "view.restore" | "view.delete" | "view.rename")
        && param.is_some_and(|param| param.name == "name")
}

/// Whether the question is for a part of the catalogue.
pub fn is_catalog_part(spec: &CommandSpec, param: Option<&ParamSpec>) -> bool {
    spec.id.starts_with("catalog.") && param.is_some_and(|param| param.name == "part")
}

/// Whether the question is for a steel profile, whose names the window lists.
pub fn is_steel_profile(spec: &CommandSpec, param: Option<&ParamSpec>) -> bool {
    matches!(spec.id, "beam.steel" | "modify.profile")
        && param.is_some_and(|param| param.name == "profile")
}

/// Whether this says what work belongs to. Nobody is asked for that; who wants it types it or finds it in the properties.
pub fn is_tie(param: &ParamSpec) -> bool {
    matches!(param.name, "tied" | "tied_start" | "tied_end")
}

/// Whether a preset can hold this value: measures and choices, but no place, no element and not
/// which end of a beam is meant.
pub fn is_storable(param: &ParamSpec) -> bool {
    let suits_many = matches!(
        param.kind,
        ParamKind::Length
            | ParamKind::Angle
            | ParamKind::Number
            | ParamKind::Count
            | ParamKind::CountFromZero
            | ParamKind::Counts
            | ParamKind::Flag
            | ParamKind::Text
            | ParamKind::Choice(_)
            | ParamKind::Choices(_)
    );
    suits_many && !is_tie(param) && !matches!(param.name, PRESET | EXISTING | "end")
}

/// Whether the parameter is a distance and not a place, although both are points to the session.
pub fn is_distance(param: &ParamSpec) -> bool {
    param.kind == ParamKind::Point && param.name == "by"
}

/// Whether the command turns by 90° if nobody says otherwise, and goes on by as much with each `o`.
pub(crate) fn turns_by_quarters(spec: &CommandSpec) -> bool {
    matches!(spec.id, TIP | "modify.rotate")
}

/// The question that a click on a face answers: with the direction square to it, and the point of [`ON_FACE`] too.
pub fn is_face(param: &ParamSpec) -> bool {
    param.kind == ParamKind::Direction && param.name == "face"
}

/// The point on the face that [`is_face`] asks for.
pub const ON_FACE: &str = "point";

/// Whether the command starts at this point: the active point is meant if nobody gives another, as long as it lies on
/// what the command works on. Without one, turning is about the middle.
pub fn is_start(spec: &CommandSpec, param: &ParamSpec) -> bool {
    matches!(
        (spec.id, param.name),
        (
            "modify.move" | "modify.copy" | "modify.divide" | "modify.stretch",
            "from"
        ) | ("modify.rotate" | "modify.copy", "centre")
            | (
                "modify.mirror" | "modify.split" | "joint.plane_cut",
                "point"
            )
            | ("joint.drill" | BEAM | ROUND_BEAM | "beam.steel", "start")
            | (WALL_CREATE, "start")
            | (TIMBERWALL_CREATE, "points")
            | ("edit.attributes", "at")
    )
}

/// Whether the command draws one timber from its start to its end.
pub(crate) fn draws_timber(spec: &CommandSpec) -> bool {
    TIMBERS.contains(&spec.id)
}

pub(crate) fn draws_wall(spec: &CommandSpec) -> bool {
    matches!(spec.id, WALL_CREATE | TIMBERWALL_CREATE)
}

/// Whether the selection answers this parameter if nobody says otherwise. The elements that are
/// notched and those that notch are not the same, so neither is just the selection.
pub fn follows_selection(param: &ParamSpec) -> bool {
    param.kind == ParamKind::Elements && param.fallback != Fallback::Required
}

/// Whether the command makes something along corners or on walls, such as a roof or a floor. A command
/// that has a number for it changes what is there already.
pub fn stands_on_walls(spec: &CommandSpec) -> bool {
    let has = |name: &str| spec.params.iter().any(|param| param.name == name);
    has(OUTLINE) && has(ELEMENTS) && number_of(spec).is_none()
}

/// Whether the command means the whole model as long as nobody chooses elements for it. What stands
/// on walls stands on all of them then.
pub fn takes_all(spec: &CommandSpec) -> bool {
    let checks = matches!(spec.id, "model.check" | "list.check");
    checks
        || stands_on_walls(spec)
        || matches!(
            spec.id,
            "wall.frame"
                | "wall.divide"
                | "wall.screws"
                | "detail.draw"
                | "wall.above"
                | "floor.divide"
                | "roof.divide"
                | "load.plan"
                | "sheet.part"
                | "sheet.plan"
                | "sheet.plans"
                | "drawing.new"
                | "drawing.ground_plan"
                | "file.export_btlx"
        )
}

/// Whether the button or the word alone is enough, although the command has values one could give:
/// checks look at everything, a plan says itself how it is to be read, walls on a floor go where
/// there is room for them, rooms are counted up with the numbers by which one names them, what stayed
/// behind is brought along at every wall, every storey gets its ground plan, and without a name the next plan opens.
pub fn runs_at_once(spec: &CommandSpec) -> bool {
    matches!(
        spec.id,
        "model.check"
            | "list.check"
            | "load.plan"
            | "file.import_dxf"
            | "wall.above"
            | "catalog.list"
            | "room.name"
            | "house.settle"
            | "drawing.ground_plan"
            | crate::window::DRAWING
    )
}

/// Whether another answer says already what this parameter would: the number of an opening says
/// where it is, its corners say how large it is, and whoever wants everything chooses nothing.
pub fn is_spared<'a>(
    spec: &CommandSpec,
    name: &str,
    answer: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    let is_mode = |modes: &[&str]| {
        let mode = answer("mode").and_then(Value::as_str);
        mode.is_some_and(|mode| modes.contains(&mode))
    };
    match (spec.id, name) {
        _ if moving::is_off(spec, name, &answer) => true,
        // A numbered unit or the whole drawing already identifies what to mark.
        ("building.mark", ELEMENTS | WALL) => {
            answer("all") == Some(&Value::Bool(true))
                || spec
                    .params
                    .iter()
                    .any(|p| p.kind == ParamKind::Counts && answer(p.name).is_some())
        }
        ("view.save", "text") => answer("by")
            .and_then(Value::as_str)
            .is_none_or(|by| by == "hidden"),
        ("windows.create", "at" | "position" | "opening")
            if answer("all").or(answer("all_doors")).is_some() =>
        {
            true
        }
        ("wall.opening" | "windows.create", "at" | "wall" | "position")
        | ("timberwall.opening", "at" | "timberwall" | "position")
        | ("floor.opening", "from" | "to" | "at" | "floor")
        | ("roof.opening", "from" | "to" | "at" | "roof")
            if answer("opening").is_some() =>
        {
            true
        }
        // How far along it is enough where there is one wall, and a place is on a wall by itself.
        ("timberwall.opening", "timberwall") if answer("position").is_some() => true,
        // The timbers of a wall say which wall it is, and its number needs no timbers.
        ("wall.screws", "wall") => answer(ELEMENTS).is_some(),
        ("wall.screws", ELEMENTS) => answer("wall").is_some(),
        ("timberwall.opening", ELEMENTS) => ["at", "position", "timberwall", "opening"]
            .iter()
            .any(|name| answer(name).is_some()),
        (WALL_OPENING, "at" | "wall" | "position" | "opening") if answer("window").is_some() => {
            true
        }
        ("roof.dormer", "from" | "to" | "at" | "roof") if answer("dormer").is_some() => true,
        ("floor.girder", "from" | "to" | "floor") if answer("girder").is_some() => true,
        // A joint that goes away needs no place.
        ("wall.joint" | "floor.joint" | "roof.joint", "at" | "position" | "side")
            if answer("remove").is_some() =>
        {
            answer("joint").is_some()
        }
        // One that only gets other rafters stays where it is.
        ("roof.joint", "at" | "position" | "side") if answer("rafters").is_some() => {
            answer("joint").is_some()
        }
        // A new length says how far the end goes, and the other way round.
        // Both ends go where the timber can be seen to end.
        ("modify.length", "end" | "by" | "to" | "length")
            if answer(moving::VISIBLE).is_some_and(|value| *value == Value::Bool(true)) =>
        {
            true
        }
        ("modify.length", "end") => answer(moving::NEAR).is_some(),
        ("modify.length", "by" | "to") => answer("length").is_some(),
        ("modify.length", "length") => answer("by").or_else(|| answer("to")).is_some(),
        // The proposal has all points.
        ("element.lift", "point") => answer("remove").is_some(),
        (SIGN, "to") => {
            let kind = answer("kind").and_then(Value::as_str);
            kind.is_none_or(|kind| matches!(kind, "north" | "scale"))
        }
        // Its ends say how wide it is.
        ("roof.dormer", "width") => answer("to").is_some(),
        // A shed ends with its cheeks.
        ("roof.dormer", "side_overhang") if answer("dormer").is_none() => {
            let kind = answer("kind").and_then(Value::as_str);
            kind.is_none_or(|kind| kind == "shed")
        }
        // Two corners say how large it is.
        ("floor.opening" | "roof.opening", "length" | "width") => answer("to").is_some(),
        // Number and size of the steps can be said in two ways each.
        ("stair.create" | "stair.edit", "steps") => answer("rise").is_some(),
        ("stair.create" | "stair.edit", "rise") => answer("steps").is_some(),
        ("stair.create" | "stair.edit", "going") => answer("run").is_some(),
        ("stair.create" | "stair.edit", "run") => answer("going").is_some(),
        ("stair.create" | "stair.edit", "before") if answer("at").is_some() => true,
        // A straight stair does not turn, only a landing has rises before it, only winding steps have a place, and
        // the flights lie side by side only after half a turn.
        ("stair.create" | "stair.edit", "turn" | "first" | "gap" | "at" | "before") => {
            let form = answer("form").and_then(Value::as_str);
            let of_new = (spec.id == "stair.create").then_some("straight");
            form.or(of_new).is_some_and(|form| match name {
                "turn" => form == "straight",
                "gap" => !form.starts_with("half"),
                "first" => !form.ends_with("landing"),
                _ => !form.ends_with("winding"),
            })
        }
        (CANOPY_CREATE | CANOPY_EDIT, name) if spares_of_canopy(spec, name, &answer) => true,
        // Lines have no build-up, and measured inside the thickness of the walls says nothing.
        ("survey.outline", "build_up") => answer("height").is_none(),
        ("survey.outline", "thickness") => {
            answer("measured").and_then(Value::as_str) != Some("outside")
        }
        // The posts by number or by distance, and no measures of an infill that it does not have.
        ("railing.create" | "railing.edit", "posts") => answer("spacing").is_some(),
        ("railing.create" | "railing.edit", "spacing") => answer("posts").is_some(),
        // Around an opening the sides follow from the stair.
        ("railing.create", "side" | "closed") if answer("stair").is_some() => true,
        ("railing.create" | "railing.edit", name) => {
            let of = match name.split_once('_').map_or(name, |(first, _)| first) {
                "baluster" => "balusters",
                "board" => "boards",
                "bar" => "rails",
                _ => return false,
            };
            let infill = answer("infill").and_then(Value::as_str);
            let of_new = (spec.id == "railing.create").then_some("balusters");
            infill.or(of_new).is_some_and(|infill| infill != of)
        }
        (TIMBERWALL_CREATE | TIMBERWALL_EDIT, name)
            if spares_of_timberwall(spec, name, &answer) =>
        {
            true
        }
        // Its place on a side says where it is.
        ("roof.opening" | "roof.dormer", "from" | "to" | "at") => ["side", "position", "up"]
            .iter()
            .any(|name| answer(name).is_some()),
        // One joint, several numbers, or all of a kind between timbers.
        (JOINT_DELETE | JOINT_EDIT, name) => {
            let has = |names: &[&str]| {
                let is_said = |name: &&str| answer(name).is_some_and(|said| !said.is_null());
                names.iter().any(is_said)
            };
            match name {
                "joint" if spec.id == JOINT_EDIT => has(&["joints"]),
                "joint" => has(&["joints", ELEMENTS, "kind"]),
                "joints" => has(&["joint", ELEMENTS]),
                "kind" if spec.id == JOINT_DELETE => !has(&[ELEMENTS]),
                _ => false,
            }
        }
        (ENVELOPE_SET, name) if spares_of_envelope(name, &answer) => true,
        // Another name or remark for a group needs no wall.
        ("detail.save", ELEMENTS) => ["new_name", "note", "layers", "inner_layers"]
            .iter()
            .any(|name| answer(name).is_some()),
        // A storey says which elements: the ones that are in it. So does a name.
        ("edit.select", ELEMENTS) => {
            let is_named = [STOREY, "name", "filter"]
                .iter()
                .any(|name| answer(name).is_some());
            is_named || is_mode(&["all", "none", "last"])
        }
        (SHOW, ELEMENTS) => {
            let is_named = [STOREY, "value"].iter().any(|name| answer(name).is_some());
            is_named || is_mode(&["all", "back", "forward"])
        }
        // Fine and simple say it for all of them.
        ("view.look", name) if name != "level" => {
            let level = answer("level").and_then(Value::as_str);
            level.is_some_and(|level| level != "own")
        }
        // Only the own colours of the axes have to be said.
        ("view.axis_colours", name) if name != "set" => {
            let set = answer("set").and_then(Value::as_str);
            set.is_some_and(|set| set != "own")
        }
        _ => false,
    }
}

/// What the values for energy advice do without: one thing is meant at a time, and a room is only heated or not, an
/// opening only has a U-value, and only a wall or floor has a neighbour.
fn spares_of_envelope<'a>(name: &str, answer: impl Fn(&str) -> Option<&'a Value>) -> bool {
    let has = |names: &[&str]| names.iter().any(|name| answer(name).is_some());
    let is_room = has(&["room", STOREY]);
    match name {
        "heated" => !is_room && has(&[WALL, "floor", ROOF, "opening", ELEMENTS]),
        "u_value" => is_room,
        "mass" => is_room || has(&["opening"]),
        "neighbour" => is_room || has(&[ROOF, "opening"]),
        _ => {
            let is_of_roof = |name: &str| matches!(name, ROOF | "opening");
            let all = ["room", STOREY, WALL, "floor", ROOF, "opening", ELEMENTS];
            // An opening in a roof is told by both numbers.
            all.iter().any(|own| {
                *own != name && !(is_of_roof(own) && is_of_roof(name)) && answer(own).is_some()
            })
        }
    }
}

/// What a carport does without after the other answers: height, pitch and number of posts can be said in two ways each, two
/// corners say how large it is, and what is only for the wall of a house is not asked where there is none.
fn spares_of_canopy<'a>(
    spec: &CommandSpec,
    name: &str,
    answer: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    // What happens to be selected puts no carport at a wall: without a value it is no answer here.
    let is_said = |name: &&str| answer(name).is_some_and(|said| !said.is_null());
    let has = |names: &[&str]| names.iter().any(is_said);
    let is_new = spec.id == CANOPY_CREATE;
    let on_wall =
        answer("stand").and_then(Value::as_str) == Some("wall") || is_new && has(&[ELEMENTS, WALL]);
    let is_free = is_new && !on_wall;
    match name {
        "height" => has(&["top"]),
        "top" => has(&["height"]),
        "pitch" => has(&["at_house"]),
        "at_house" => is_free || has(&["pitch"]),
        "posts" => has(&["post_spacing"]),
        "post_spacing" => has(&["posts"]),
        "length" | "angle" => has(&["to"]),
        "depth" => is_free && has(&["to"]),
        "to" => has(&["length", "angle"]) || is_free && has(&["depth"]),
        "diameter" => {
            let fixing = answer("fixing").and_then(Value::as_str);
            fixing.map_or(is_new, |fixing| fixing == "none")
        }
        ELEMENTS | WALL if is_new => is_free || has(&["start"]),
        "start" => is_new && has(&[ELEMENTS, WALL]),
        "ledger_width" | "ledger_height" => is_free,
        "overhang_back" => on_wall,
        _ => false,
    }
}

/// What a timber-framed wall does without after the other answers: height, foot, posts, rails and braces can be said in two ways
/// each, corners say on which side the inside lies, and only an infill has a thickness.
fn spares_of_timberwall<'a>(
    spec: &CommandSpec,
    name: &str,
    answer: impl Fn(&str) -> Option<&'a Value>,
) -> bool {
    let has = |names: &[&str]| names.iter().any(|name| answer(name).is_some());
    let is_new = spec.id == TIMBERWALL_CREATE;
    match name {
        "height" => has(&["to_floor"]),
        "to_floor" => has(&["height"]),
        "base" => has(&["on_floor"]),
        "on_floor" => has(&["base"]),
        "post_spacing" => has(&["posts"]),
        "posts" => has(&["post_spacing"]),
        "rails" => has(&["rail_heights", "rail_spacing"]),
        "rail_heights" => has(&["rails", "rail_spacing"]),
        "rail_spacing" => has(&["rails", "rail_heights"]),
        "braces" => has(&["fields"]),
        "fields" => has(&["braces"]),
        "inside" => {
            let points = answer("points").and_then(Value::as_array);
            points.is_some_and(|points| points.len() > 2)
        }
        "closed" => {
            let points = answer("points").and_then(Value::as_array);
            points.is_some_and(|points| points.len() < 4)
        }
        "infill_thickness" | "infill_inset" => is_new && !has(&["infill"]),
        _ => false,
    }
}

/// Some commands take the same thing in two ways, and never in both at once: a distance or two
/// points, a length or the point it goes to, a number of parts or their spacing, a second point or a direction, two corners or the
/// middle, an outline or the walls under it, a pair of elements or all that touch. Returns the names of the parameters of each way.
/// The first way is the usual one.
pub fn ways(spec: &CommandSpec) -> Option<[Vec<&'static str>; 2]> {
    // Dividing has two ways to say how many, whatever says how far.
    if moving::is_moving(spec) && !has_steps(spec) || is_of_views(spec.id) {
        return None;
    }
    let optional = || {
        let params = spec.params.iter();
        params.filter(|param| param.fallback == Fallback::Optional)
    };
    let has = |name: &str| optional().any(|param| param.name == name);
    let has_distance = optional().any(is_distance);
    if has_distance && has("from") && has("to") {
        return Some([vec!["from", "to"], vec!["by"]]);
    }
    // How much longer, or how far.
    if has("by") && has("to") {
        return Some([vec!["by"], vec!["to"]]);
    }
    // An opening in a floor.
    if has("from") && has("to") && has("at") {
        return Some([vec!["from", "to"], vec!["at"]]);
    }
    if has_steps(spec) {
        return Some([vec!["parts"], vec!["spacing"]]);
    }
    // A place on a wall or a floor, or which one and how far along it.
    let home = [WALL, TIMBERWALL, "floor"]
        .into_iter()
        .find(|kind| has(kind));
    if let Some(home) = home.filter(|_| has("at") && has("position")) {
        return Some([vec!["at"], vec![home, "position"]]);
    }
    // Flush with a part or with a point.
    if spec.id == "modify.align" {
        return Some([vec!["with"], vec!["at"]]);
    }
    // A notch by its measures or by its corners.
    if spec.id == RECESS {
        let is_measure = |param: &&ParamSpec| !matches!(param.name, ELEMENTS | "points" | "planes");
        let measures = spec.params.iter().filter(is_measure);
        return Some([measures.map(|param| param.name).collect(), vec!["points"]]);
    }
    if has("end") && has("direction") {
        return Some([vec!["end"], vec!["direction"]]);
    }
    // The assembly or the wall itself, or the one that chosen elements belong to.
    let number = [ASSEMBLY, CONSTRUCTION].into_iter().chain(KINDS);
    let number = number.into_iter().find(|number| has(number));
    if let Some(number) = number
        && has(ELEMENTS)
        && !takes_all(spec)
    {
        return Some([vec![number], vec![ELEMENTS]]);
    }
    // A railing along a line or around the opening of a stair.
    if has("line") && has("stair") {
        return Some([vec!["line"], vec!["stair"]]);
    }
    if has(OUTLINE) && has(ELEMENTS) {
        return Some([vec![OUTLINE], vec![ELEMENTS]]);
    }
    let pair = optional().filter(|param| param.kind == ParamKind::Element && !is_extra(param));
    let pair: Vec<_> = pair.map(|param| param.name).collect();
    (spec.group == CommandGroup::Joint && pair.len() == 2 && has(ELEMENTS))
        .then(|| [pair, vec![ELEMENTS]])
}

/// Whether a stretch is divided by a number or by a spacing.
fn has_steps(spec: &CommandSpec) -> bool {
    let is_open = |param: &ParamSpec| param.fallback == Fallback::Optional;
    let has = |name: &str| {
        let mut params = spec.params.iter();
        params.any(|param| param.name == name && is_open(param))
    };
    has("parts") && has("spacing")
}

/// Whether the parameter can be left out although its way is taken: a notch says how long it is, and all
/// else about it goes without saying.
pub fn can_be_left_out(spec: &CommandSpec, param: &ParamSpec) -> bool {
    spec.id == RECESS && !matches!(param.name, "length" | "points")
}

/// To which of the two [`ways`] the parameter belongs, if it is not needed for both.
pub fn way_of(spec: &CommandSpec, name: &str) -> Option<usize> {
    ways(spec)?.iter().position(|names| names.contains(&name))
}

/// The way that fits what is selected: several elements are joined where they touch, and one is
/// enough to lead to its assembly.
pub fn usual_way(spec: &CommandSpec, selected: usize) -> usize {
    let least = match ways(spec) {
        Some([first, other]) if other == [ELEMENTS] => match first.as_slice() {
            [ASSEMBLY] => 1,
            [first] if *first == OUTLINE || is_number(first) => 0,
            _ => 2,
        },
        _ => return 0,
    };
    usize::from(selected >= least)
}

/// The way that a line takes whose first value is this one: `#4` begins a pair or leads to a wall,
/// `alle` is no pair, and a point begins an outline.
pub fn way_by(spec: &CommandSpec, first: &str, selected: usize) -> usize {
    let first_way = match ways(spec) {
        Some([names, other]) if other == [ELEMENTS] => names,
        _ => return usual_way(spec, selected),
    };
    let starts_pair = first_way.len() == 2;
    if first_way == [OUTLINE] {
        usize::from(!is_point(first))
    } else if names_all(first) {
        1
    } else if marks_ids(first) {
        // `zapfen #1,#2` are timbers that touch; `zapfen #1 #2` says which of them has the tenon.
        usize::from(!starts_pair || names_two(first))
    } else {
        usual_way(spec, selected)
    }
}
