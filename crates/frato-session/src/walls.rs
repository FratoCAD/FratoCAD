//! The commands for walls. A wall is drawn with two points and stays a wall: these commands change
//! its values, and `constructions.rs` lets its parts follow.
//!
//! Walls and openings have numbers that are unique in the drawing, so nobody needs to know which set
//! a wall belongs to. Specification: `docs/specs/constructions.md`, section 4.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, number,
};
use frato_geom::{DVec2, DVec3};
use frato_timber::ElementId;
use frato_wall::{
    Backing, BuildUp, Layer, LengthBy, Opening, OpeningId, OpeningKind, RunThrough, Side,
    StartEdge, TooCloseAction, Wall, WallId, WallSet,
};
use serde_json::json;

use crate::along::TAKE_ALONG;
use crate::braces::go_along;
use crate::commands::{not_available, nothing_selected, refused};
use crate::constructions::{Change, rework};
use crate::detail_groups::{DetailGroups, Group, lengths_by_wall, note_changed};
use crate::detail_use::{Wanted, choose_ends, choose_opening, guessed_layers, named_layers};
use crate::doc::Doc;
use crate::elements::Densities;
use crate::floor_edge;
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::gables::{self, Ending};
use crate::group_again::{divided, lost, replaced, say_gone, say_in_one, say_kept, say_lost};
use crate::lifting::{LIFT_ABOVE, lifts};
use crate::modules::Module;
use crate::naming::{self, say_renamed, speak};
use crate::onward::Line;
use crate::opening_numbers::{meant_openings, next_opening};
use crate::params::{Args, bad, need};
use crate::railing_edge;
use crate::recipe::{Planned, Plans, Recipe};
use crate::roof_walls::{self, reaching_in};
use crate::roofs::{ROOF, roofs_of, unknown_roof};
use crate::session::Session;
use crate::specs::{ELEMENTS, PRESET, choice, p, spec, t};
use crate::stacking::remarks;
use crate::stair_room;
use crate::storey_names::{self, STOREY};
use crate::wall_layers::{self, BUILD_UPS};
use crate::wall_plan::{WallPlan, direction, inward, touch};
use crate::window_details;

/// How far beside a wall a point may be that names the wall, in mm.
const NEAR: f64 = 500.0;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "wall.create" => session.wall_create(args),
        "wall.above" => session.wall_above(args),
        "wall.opening" => session.wall_opening(args),
        "wall.edit" => session.wall_edit(args),
        "wall.frame" => session.wall_frame(args),
        "wall.delete" => session.wall_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        let all = &session.history.state().constructions;
        if id != "wall.create" && all.count(|own| matches!(own, Recipe::Walls(_))) == 0 {
            return Err(not_available(
                "There are no walls yet.",
                "Es gibt noch keine Wände.",
            ));
        }
        if id == "wall.above" && all.count(|own| matches!(own, Recipe::Floor(_))) == 0 {
            return Err(no_floors());
        }
        let of_selection = matches!(id, "wall.edit" | "wall.delete");
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

const SIDES: [Choice; 2] = [
    choice("right", "Right of the line", "Rechts der Linie"),
    choice("left", "Left of the line", "Links der Linie"),
];
pub(crate) const LANGUAGES: [Choice; 2] = [
    choice("de", "German", "Deutsch"),
    choice("en", "English", "Englisch"),
];
const STOREY_LAP_ON: [Choice; 2] = [
    choice("lower", "The wall below", "Untere Wand"),
    choice("upper", "The wall above", "Obere Wand"),
];

const KINDS: [Choice; 2] = [
    choice("window", "Window", "Fenster"),
    choice("door", "Door", "Tür"),
];
pub(crate) const MEASURES: [Choice; 3] = [
    choice("start", "Near edge", "Nahe Kante"),
    choice("middle", "Middle", "Mitte"),
    choice("end", "Far edge", "Ferne Kante"),
];
const EDGES: [Choice; 3] = [
    choice("start", "Start of the wall", "Wandanfang"),
    choice("end", "End of the wall", "Wandende"),
    choice("line", "Line at a distance", "Rasterlinie mit Abstand"),
];
const TOPS: [Choice; 3] = [
    choice("level", "Level", "Waagerecht"),
    choice("roof", "Up to the roof", "Bis unter das Dach"),
    choice("floor", "At the floor", "An der Decke"),
];
const TOO_CLOSE: [Choice; 2] = [
    choice("move", "Move", "Verschieben"),
    choice("drop", "Leave out", "Weglassen"),
];

pub(crate) const fn length(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Optional)
}

pub(crate) const fn flag(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Flag, Fallback::Optional)
}

pub(crate) const fn count(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Count, Fallback::Optional)
}

pub(crate) const fn count_from_zero(
    name: &'static str,
    en: &'static str,
    de: &'static str,
) -> ParamSpec {
    p(name, en, de, ParamKind::CountFromZero, Fallback::Optional)
}

pub(crate) const fn one_of(
    name: &'static str,
    en: &'static str,
    de: &'static str,
    choices: &'static [Choice],
) -> ParamSpec {
    p(name, en, de, ParamKind::Choice(choices), Fallback::Optional)
}

/// Where a command does the same to several of a kind: `wall=1,2,3`.
pub(crate) const fn numbers(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Counts, Fallback::Optional)
}

pub(crate) const WALL: ParamSpec = count("wall", "Number of the wall", "Nummer der Wand");
pub(crate) const WALLS: ParamSpec = numbers("wall", "Number of the wall", "Nummer der Wand");
pub(crate) const NAME: ParamSpec = p("name", "Name", "Name", ParamKind::Text, Fallback::Optional);
pub(crate) const LAYERS: ParamSpec = p(
    "layers",
    "Layers of its own, from the inside to the outside (panel 15 OSB; studs 160; panel 60 Wood fibre)",
    "Eigene Schichten, von innen nach außen (platte 15 OSB; ständer 160; platte 60 Holzfaser)",
    ParamKind::Text,
    Fallback::Optional,
);
const BASE: ParamSpec = length("base", "Height of the foot", "Fußhöhe");
const ON_FLOOR: ParamSpec = count(
    "on_floor",
    "Stands on the floor with this number",
    "Steht auf der Decke mit dieser Nummer",
);
pub(crate) const DETAILS: ParamSpec = p(
    "details",
    "Group of details (`none` for the usual rules)",
    "Detailgruppe („ohne“ für die üblichen Regeln)",
    ParamKind::Text,
    Fallback::Optional,
);
const RUNS_THROUGH: ParamSpec = flag(
    "runs_through",
    "Runs through at corners",
    "Läuft an Ecken durch",
);
pub(crate) const LANGUAGE: ParamSpec = one_of(
    "language",
    "Language of the part names",
    "Sprache der Teilenamen",
    &LANGUAGES,
);

const CORE: ParamSpec = count(
    "core",
    "Bearing layer from the inside",
    "Tragende Schicht von innen",
);

static SPECS: &[CommandSpec] = &[
    spec(
        "wall.create",
        t("wall", "wand"),
        t("Draw wall", "Wand zeichnen"),
        t(
            "Draws a framed wall along a line on its inside face. Walls whose ends meet join at the corner. The wall stays a wall: when its height, its openings or its framing change, its parts follow.",
            "Zeichnet eine Holzrahmenwand entlang einer Linie auf ihrer Innenseite. Wände, deren Enden sich treffen, verbinden sich an der Ecke. Die Wand bleibt eine Wand: Ändern sich Höhe, Öffnungen oder Ständerwerk, folgen ihre Hölzer.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "start",
                "Start point",
                "Anfangspunkt",
                ParamKind::Point,
                Fallback::Required,
            ),
            p(
                "end",
                "End point",
                "Endpunkt",
                ParamKind::Point,
                Fallback::Required,
            ),
            p(
                "height",
                "Height",
                "Höhe",
                ParamKind::Length,
                Fallback::Number(2500.0),
            ),
            p(
                "build_up",
                "Build-up",
                "Aufbau",
                ParamKind::Choice(&BUILD_UPS),
                Fallback::Text("outer"),
            ),
            p(
                "side",
                "Side of the line",
                "Seite der Linie",
                ParamKind::Choice(&SIDES),
                Fallback::Text("right"),
            ),
            DETAILS,
            LAYERS,
            BASE,
            ON_FLOOR,
            NAME,
            STOREY,
            RUNS_THROUGH,
            LANGUAGE,
            CORE,
            PRESET,
        ],
    ),
    spec(
        "wall.above",
        t("wallabove", "wandauf"),
        t("Put walls on the floor", "Wände aufsetzen"),
        t(
            "Puts walls on a floor, over the walls that carry it, with the same line, build-up and corners. Without a selection it closes the gables between floor and roof, or else makes the next storey over all walls with a floor on them. With a height it makes level walls all around, on which the roof can be laid.",
            "Stellt Wände auf eine Decke, über die Wände, die sie tragen, mit derselben Linie, demselben Aufbau und denselben Ecken. Ohne Auswahl schließt der Befehl die Giebel zwischen Decke und Dach, sonst macht er das nächste Geschoss über allen Wänden, auf denen eine Decke liegt. Mit einer Höhe entstehen rundum waagerechte Wände, auf die sich das Dach setzen lässt.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "elements",
                "Walls below, by their parts",
                "Wände darunter, durch ihre Hölzer",
                ParamKind::Elements,
                Fallback::Optional,
            ),
            length("height", "Height", "Höhe"),
            p(
                "openings",
                "With the windows and doors of the walls below",
                "Mit den Fenstern und Türen der Wände darunter",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            STOREY,
            WALLS,
        ],
    ),
    spec(
        "wall.opening",
        t("opening", "öffnung"),
        t("Opening in the wall", "Öffnung in der Wand"),
        t(
            "Makes an opening for a window or a door where you point at a wall. With the number of an opening, changes or removes that one. Usual sizes: window 1200 by 1200 on a sill at 900, door 885 by 2005.",
            "Macht eine Öffnung für ein Fenster oder eine Tür, wo auf eine Wand gezeigt wird. Mit der Nummer einer Öffnung ändert oder entfernt der Befehl diese. Übliche Maße: Fenster 1200 mal 1200 mit Brüstung 900, Tür 885 mal 2005.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "at",
                "Place on the wall",
                "Stelle an der Wand",
                ParamKind::Point,
                Fallback::Optional,
            ),
            one_of("kind", "Kind", "Art", &KINDS),
            length("width", "Width", "Breite"),
            length("height", "Height", "Höhe"),
            length("sill", "Height of the sill", "Brüstungshöhe"),
            one_of(
                "measure",
                "The place is that of the",
                "Die Stelle meint die",
                &MEASURES,
            ),
            length(
                "position",
                "Distance from the start of the wall",
                "Abstand vom Wandanfang",
            ),
            WALL,
            numbers("opening", "Number of the opening", "Nummer der Öffnung"),
            numbers(
                "window",
                "Number of a window or a door in it",
                "Nummer eines Fensters oder einer Tür darin",
            ),
            p(
                "detail",
                "Detail of its group",
                "Detail aus der Detailgruppe",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "remove",
                "Remove it",
                "Entfernen",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
            PRESET,
        ],
    ),
    spec(
        "wall.edit",
        t("walldata", "wanddaten"),
        t("Change wall", "Wand ändern"),
        t(
            "Changes height, line, side, build-up or name of walls; whatever is not given stays. A wall can run up to the roof over it and follow it, or have an upper edge of its own: `2500; 5300; 2500` spreads the heights evenly, `0: 2500; 3000: 5300` puts them at distances from the start. The parts follow, but what was changed on them by hand stays.",
            "Ändert Höhe, Linie, Seite, Aufbau oder Namen von Wänden; was nicht angegeben ist, bleibt. Eine Wand kann bis unter das Dach reichen und ihm folgen oder eine eigene Oberkante haben: `2500; 5300; 2500` verteilt die Höhen gleichmäßig, `0: 2500; 3000: 5300` setzt sie in Abständen vom Wandanfang. Die Hölzer folgen, von Hand Geändertes bleibt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            length("height", "Height", "Höhe"),
            one_of("build_up", "Build-up", "Aufbau", &BUILD_UPS),
            one_of("side", "Side of the line", "Seite der Linie", &SIDES),
            DETAILS,
            LAYERS,
            BASE,
            ON_FLOOR,
            LIFT_ABOVE,
            TAKE_ALONG,
            NAME,
            p(
                "start",
                "Start point",
                "Anfangspunkt",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "end",
                "End point",
                "Endpunkt",
                ParamKind::Point,
                Fallback::Optional,
            ),
            one_of("top", "Upper edge", "Oberkante", &TOPS),
            p(
                "heights",
                "Heights along the wall, with semicolons",
                "Höhen entlang der Wand, mit Semikolon getrennt",
                ParamKind::Text,
                Fallback::Optional,
            ),
            flag(
                "level_plate",
                "Level plate, with the gable on it",
                "Rähm waagerecht, der Giebel steht darauf",
            ),
            RUNS_THROUGH,
            LANGUAGE,
            p(
                "start_detail",
                "Detail at the start of the wall",
                "Detail am Wandanfang",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "end_detail",
                "Detail at the end of the wall",
                "Detail am Wandende",
                ParamKind::Text,
                Fallback::Optional,
            ),
            WALLS,
            ROOF,
            CORE,
        ],
    ),
    spec(
        "wall.frame",
        t("framing", "ständerwerk"),
        t("Framing of walls", "Ständerwerk der Wände"),
        t(
            "Changes the rules for studs, plates, lintels, noggings, sheets and battens; whatever is not given stays. Without elements, all walls are meant.",
            "Ändert die Regeln für Ständer, Schwelle, Rähm, Sturz, Riegel, Platten und Latten; was nicht angegeben ist, bleibt. Ohne Hölzer sind alle Wände gemeint.",
        ),
        CommandGroup::Modify,
        None,
        &[
            ELEMENTS,
            length("spacing", "Spacing of studs", "Ständerabstand"),
            length("stud_width", "Width of studs", "Ständerbreite"),
            length("stud_depth", "Depth of studs", "Ständertiefe"),
            one_of(
                "grid_from",
                "Studs are measured from",
                "Ständerraster beginnt an",
                &EDGES,
            ),
            length(
                "grid_line",
                "Distance of the line",
                "Abstand der Rasterlinie",
            ),
            length(
                "plate_height",
                "Thickness of plates",
                "Dicke von Schwelle und Rähm",
            ),
            flag("bottom_plate", "Bottom plate", "Schwelle"),
            count("top_plates", "Number of top plates", "Anzahl Rähme"),
            flag("end_studs", "Studs at the ends", "Randständer"),
            flag("king_studs", "Studs beside openings", "Öffnungsständer"),
            flag("jack_studs", "Studs under lintels", "Sturzständer"),
            flag(
                "cripples",
                "Short studs above and below openings",
                "Kurzständer über und unter Öffnungen",
            ),
            length("lintel_width", "Width of lintels", "Sturzbreite"),
            length("lintel_height", "Height of lintels", "Sturzhöhe"),
            flag("lintel_flat", "Lintels lie flat", "Sturz liegt flach"),
            count("lintel_pieces", "Timbers per lintel", "Hölzer je Sturz"),
            length(
                "sill_thickness",
                "Thickness of sills",
                "Dicke des Brüstungsriegels",
            ),
            p(
                "noggings",
                "Heights of noggings, with semicolons",
                "Riegelhöhen, mit Semikolon getrennt",
                ParamKind::Text,
                Fallback::Optional,
            ),
            flag(
                "noggings_at_joints",
                "Noggings behind joints of sheets",
                "Riegel an Plattenstößen",
            ),
            flag(
                "corner_studs",
                "Studs for nailing in corners",
                "Eckständer als Nagelbasis",
            ),
            length("min_clear", "Least clear distance", "Mindestabstand"),
            one_of(
                "too_close",
                "Studs that are too close",
                "Zu nahe Ständer",
                &TOO_CLOSE,
            ),
            length("sheet_width", "Width of sheets", "Plattenbreite"),
            length("sheet_length", "Length of sheets", "Plattenlänge"),
            flag("sheets_stand", "Sheets stand upright", "Platten stehen"),
            one_of(
                "sheets_from",
                "Sheets are measured from",
                "Plattenraster beginnt an",
                &EDGES,
            ),
            length(
                "sheets_line",
                "Distance of the line for sheets",
                "Abstand der Plattenrasterlinie",
            ),
            length("row_offset", "Offset of rows", "Versatz der Reihen"),
            length("smallest_strip", "Narrowest strip", "Schmalster Streifen"),
            flag("joints_on_studs", "Joints on studs", "Stöße auf Ständern"),
            length("batten_width", "Width of battens", "Lattenbreite"),
            length("batten_spacing", "Spacing of battens", "Lattenabstand"),
            length(
                "counter_spacing",
                "Spacing of counter battens",
                "Abstand der Konterlatten",
            ),
            flag(
                "over_floor",
                "Outer layers over the edge of the floor",
                "Äußere Schichten über den Deckenrand",
            ),
            length(
                "outer_below",
                "Outer layers below the foot",
                "Äußere Schichten unter den Fuß",
            ),
            length(
                "storey_lap",
                "Inner layers over the joint with the wall directly below, 0 to 300",
                "Innere Schichten über den Stoß mit der Wand direkt darunter, 0 bis 300",
            ),
            p(
                "storey_lap_on",
                "Which of the two walls they stand over on",
                "An welcher der beiden Wände sie überstehen",
                ParamKind::Choice(&STOREY_LAP_ON),
                Fallback::Optional,
            ),
            WALLS,
            PRESET,
        ],
    ),
    spec(
        "wall.delete",
        t("removewall", "wandweg"),
        t("Delete wall", "Wand löschen"),
        t(
            "Deletes walls with all their parts and openings. Walls that met them close the corner.",
            "Löscht Wände mit allen Teilen und Öffnungen. Wände, die an sie stießen, schließen die Ecke.",
        ),
        CommandGroup::Edit,
        None,
        &[ELEMENTS, WALLS],
    ),
];

/// The sets of walls among the constructions.
pub(crate) fn plans_of(plans: &Plans) -> impl Iterator<Item = (u64, &WallPlan)> {
    plans.iter().filter_map(|(id, plan)| match &plan.recipe {
        Recipe::Walls(plan) => Some((*id, plan)),
        _ => None,
    })
}

pub(crate) fn plans_mut(plans: &mut Plans) -> impl Iterator<Item = &mut WallPlan> {
    plans
        .values_mut()
        .filter_map(|plan| match &mut plan.recipe {
            Recipe::Walls(plan) => Some(plan),
            _ => None,
        })
}

pub(crate) fn walls_of(plans: &Plans) -> impl Iterator<Item = &Wall> {
    plans_of(plans).flat_map(|(_, plan)| &plan.set.walls)
}

pub(crate) fn walls_mut(plans: &mut Plans) -> impl Iterator<Item = &mut Wall> {
    plans_mut(plans).flat_map(|plan| &mut plan.set.walls)
}

/// The set a wall is in.
pub(crate) fn home_of(plans: &mut Plans, wall: WallId) -> Option<&mut WallSet> {
    let mut sets = plans_mut(plans).map(|plan| &mut plan.set);
    sets.find(|set| set.walls.iter().any(|other| other.id == wall))
}

fn no_floors() -> CommandError {
    not_available("There are no floors yet.", "Es gibt noch keine Decken.")
}

pub(crate) fn unknown_wall(id: u32) -> CommandError {
    bad(
        "wall",
        format!("there is no wall {id}"),
        format!("Es gibt keine Wand {id}"),
    )
}

fn no_wall() -> CommandError {
    refused(
        "None of the elements belongs to a wall.",
        "Keines der Hölzer gehört zu einer Wand.",
    )
}

/// The number after the largest one.
pub(crate) fn next_number(numbers: impl Iterator<Item = u32>) -> u32 {
    numbers.max().unwrap_or(0).saturating_add(1)
}

/// The lines of new walls in plan, and what these walls have in common.
pub(crate) struct Lines {
    pub lines: Vec<(DVec2, DVec2)>,
    pub height: f64,
    pub side: Side,
    pub base: f64,
}

fn plan(point: DVec3) -> DVec2 {
    DVec2::new(point.x, point.y)
}

fn side(args: &Args) -> Option<Side> {
    args.choice("side").map(|side| match side {
        "left" => Side::Left,
        _ => Side::Right,
    })
}

/// The build-up that the parameters name; layers of its own go before the ready-made ones.
fn build_up(
    materials: &frato_materials::Materials,
    args: &Args,
    language: Language,
) -> Result<Option<Vec<frato_wall::Layer>>, CommandError> {
    match (args.text("layers"), args.choice("build_up")) {
        (Some(text), _) if !text.trim().is_empty() => {
            wall_layers::read_with(text, materials).map(Some)
        }
        (_, Some(key)) => Ok(Some(wall_layers::built_in(key, language))),
        _ => Ok(None),
    }
}

/// A name in one line; empty if the wall or roof is to be called by its number.
pub(crate) fn name(args: &Args) -> Result<Option<String>, CommandError> {
    let Some(name) = args.text("name").map(str::trim) else {
        return Ok(None);
    };
    if name.chars().count() > 80 || name.contains(char::is_control) {
        return Err(bad(
            "name",
            "may have up to 80 characters in one line",
            "Der Name darf bis zu 80 Zeichen in einer Zeile haben",
        ));
    }
    Ok(Some(name.to_owned()))
}

/// The language that the names in the drawing have after a command with these parameters.
pub(crate) fn language_after(plans: &Plans, args: &Args) -> Language {
    let present = plans_of(plans).next().map(|(_, plan)| plan.language);
    let present = args.language().or(present);
    present
        .or_else(|| naming::present(plans))
        .unwrap_or_default()
}

/// Sets the language of the names in the whole drawing, if one is given, and says which it is.
fn language(plans: &mut Plans, args: &Args) -> Language {
    if let Some(wanted) = args.language() {
        plans_mut(plans).for_each(|plan| plan.language = wanted);
    }
    language_after(plans, args)
}

/// Says at every wall that touches this one which of the two runs through the corner.
fn run_through(plans: &mut Plans, wall: &Wall, runs: bool) {
    let set = plans_of(plans).find(|(_, plan)| plan.wall(wall.id.0).is_some());
    let tolerance = set.map_or(0.0, |(_, plan)| plan.set.junction_tolerance);
    let others = walls_of(plans).filter(|other| other.id != wall.id);
    let pairs: Vec<RunThrough> = others
        .filter(|other| touch(wall, other, tolerance))
        .map(|other| {
            let (runs_through, butts) = if runs {
                (wall.id, other.id)
            } else {
                (other.id, wall.id)
            };
            RunThrough {
                runs_through,
                butts,
            }
        })
        .collect();
    if let Some(set) = home_of(plans, wall.id) {
        set.run_through.extend(pairs);
    }
}

/// The wall a point lies on or beside, and how far along it.
fn wall_at(plans: &Plans, at: DVec3) -> Option<&Wall> {
    let beyond = |value: f64, end: f64| (-value).max(value - end).max(0.0);
    let gap = |wall: &Wall| {
        let from_start = plan(at) - wall.start;
        let u = from_start.dot(direction(wall));
        let length = wall.length();
        let along = beyond(u, length);
        let across = beyond(from_start.dot(inward(wall)), wall.thickness());
        let top = gables::height_at(wall, u.clamp(0.0, length));
        along.hypot(across) + beyond(at.z - wall.base, top - wall.base)
    };
    let walls = walls_of(plans).map(|wall| (gap(wall), wall));
    let nearest = walls.min_by(|(a, _), (b, _)| a.total_cmp(b));
    nearest
        .filter(|(gap, _)| *gap <= NEAR)
        .map(|(_, wall)| wall)
}

/// Heights separated by semicolons or spaces.
fn heights(text: &str) -> Result<Vec<f64>, CommandError> {
    let items = text.split(|c: char| c == ';' || c.is_whitespace());
    let items = items.filter(|item| !item.is_empty());
    items
        .map(|item| {
            wall_layers::number(item).ok_or_else(|| {
                bad(
                    "noggings",
                    "write heights with semicolons between them, for example `800; 1600`",
                    "Die Höhen mit Semikolon dazwischen schreiben, zum Beispiel „800; 1600“",
                )
            })
        })
        .collect()
}

/// The upper edge of a wall of this length, from heights spread evenly or each at its distance from the
/// start.
fn upper_edge(text: &str, length: f64) -> Result<Vec<DVec2>, CommandError> {
    let has_places = text.contains(':');
    let items = text.split(|c: char| c == ';' || (!has_places && c.is_whitespace()));
    let items: Vec<&str> = items
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    let gaps = items.len().saturating_sub(1).max(1) as f64;
    let points = items.iter().enumerate().map(|(index, item)| {
        let (place, height) = match item.split_once(':') {
            Some((place, height)) => (wall_layers::number(place.trim())?, height.trim()),
            None if has_places => return None,
            None => (length * index as f64 / gaps, *item),
        };
        Some(DVec2::new(place, wall_layers::number(height)?))
    });
    let points: Option<Vec<DVec2>> = points.collect();
    let points = points.filter(|points| points.len() > 1);
    let nexts = points.iter().flatten().skip(1);
    if points.iter().flatten().zip(nexts).any(|(a, b)| a.x > b.x) {
        return Err(bad(
            "heights",
            "the distances from the start of the wall have to grow",
            "Die Abstände vom Wandanfang müssen von Höhe zu Höhe größer werden",
        ));
    }
    points.ok_or_else(|| {
        bad(
            "heights",
            "write two or more heights with semicolons between them, `2500; 5300; 2500`, or each with its distance from the start of the wall, `0: 2500; 3000: 5300`",
            "Zwei oder mehr Höhen mit Semikolon dazwischen schreiben, `2500; 5300; 2500`, oder jede mit ihrem Abstand vom Wandanfang, `0: 2500; 3000: 5300`",
        )
    })
}

/// Lets walls end where the parameters say.
fn set_tops(plans: &mut Plans, meant: &BTreeSet<WallId>, args: &Args) -> Result<(), CommandError> {
    let ids: BTreeSet<u32> = meant.iter().map(|wall| wall.0).collect();
    let roof = args.count("roof");
    let top = args.choice("top").or(roof.map(|_| "roof"));
    let heights = args.text("heights").filter(|text| !text.trim().is_empty());
    let level_plate = args.flag("level_plate");
    if heights.is_some() && top.is_some() {
        return Err(bad(
            "heights",
            "a wall has heights of its own or ends level or at a roof, not both",
            "Eine Wand hat eigene Höhen oder endet waagerecht oder am Dach, nicht beides",
        ));
    }
    if top.is_some() || heights.is_some() {
        crate::floor_follow::release(plans, &ids);
    }
    match (top, heights) {
        (Some("floor"), _) => {
            crate::floor_follow::attach(plans, &ids).map_err(CommandError::Refused)?
        }
        (Some("level"), _) => {
            for id in ids {
                end_level(plans, id).map_err(CommandError::Refused)?;
            }
        }
        (Some(_), _) => {
            let ending = Ending::Roof { level_plate };
            let mut by_roof: BTreeMap<u32, BTreeMap<u32, Ending>> = BTreeMap::new();
            for wall in walls_of(plans).filter(|wall| meant.contains(&wall.id)) {
                let roof = roof_over(plans, wall, roof)?;
                let walls = by_roof.entry(roof).or_default();
                walls.insert(wall.id.0, ending);
            }
            for (roof, walls) in by_roof {
                let refused = gables::attach(plans, roof, &walls);
                let refused = refused.map_err(CommandError::Refused)?;
                if let Some(reason) = refused.into_iter().next() {
                    return Err(CommandError::Refused(reason));
                }
            }
        }
        (None, Some(text)) => {
            gables::release(plans, &ids);
            let walls = plans_mut(plans).flat_map(|plan| &mut plan.set.walls);
            for wall in walls.filter(|wall| meant.contains(&wall.id)) {
                wall.line = upper_edge(text, wall.length())?;
            }
        }
        (None, None) => {}
    }
    if let Some(level_plate) = level_plate {
        let walls = plans_mut(plans).flat_map(|plan| &mut plan.set.walls);
        for wall in walls.filter(|wall| meant.contains(&wall.id)) {
            wall.gable_apart = level_plate;
        }
    }
    Ok(())
}

/// Lets a wall end level at its height, also under a roof.
pub(crate) fn end_level(plans: &mut Plans, wall: u32) -> Result<(), Message> {
    match gables::link_of(plans, wall) {
        Some(link) => {
            let one = BTreeMap::from([(wall, Ending::Level)]);
            gables::attach(plans, link.roof, &one)?;
        }
        None => gables::release(plans, &BTreeSet::from([wall])),
    }
    Ok(())
}

/// Walls that are higher or lower than most of the others by more than this stand out, in mm.
const STANDS_OUT: f64 = 1000.0;

/// Which of several walls do not go along when the others get another height, and how high each of them is. Those that
/// end below a roof have none. As long as no height is that of more than half of the others, all go along, and
/// [`gone_along`] says so.
fn out_of_line(plans: &Plans, meant: &BTreeSet<WallId>) -> Vec<(WallId, Option<f64>)> {
    let is_below_roof = |wall: &Wall| !wall.line.is_empty() && !wall.gable_apart;
    let walls = || walls_of(plans).filter(|wall| meant.contains(&wall.id));
    let level: Vec<&Wall> = walls().filter(|wall| !is_below_roof(wall)).collect();
    let alike = |height: f64| {
        let same = level.iter().filter(|w| (w.height - height).abs() < 0.5);
        same.count()
    };
    let usual = level.iter().map(|wall| wall.height);
    let usual = usual.max_by_key(|height| alike(*height));
    let Some(usual) = usual.filter(|height| alike(*height) >= 2) else {
        return Vec::new();
    };
    let has_usual = alike(usual) * 2 > level.len();
    let out = walls().filter_map(|wall| {
        if is_below_roof(wall) {
            return Some((wall.id, None));
        }
        let is_out = has_usual && (wall.height - usual).abs() > STANDS_OUT;
        is_out.then_some((wall.id, Some(wall.height)))
    });
    out.collect()
}

/// Says how high walls were that all got one height although they were clearly different and no height was that of most of
/// them, with the line that gives the highest ones theirs back.
fn gone_along(plans: &Plans, meant: &BTreeSet<WallId>) -> Option<Message> {
    let mut groups: Vec<(f64, Vec<u32>)> = Vec::new();
    let mut count = 0;
    for wall in walls_of(plans).filter(|wall| meant.contains(&wall.id)) {
        if !wall.line.is_empty() && !wall.gable_apart {
            continue;
        }
        count += 1;
        let same = groups
            .iter_mut()
            .find(|own| (own.0 - wall.height).abs() < 0.5);
        match same {
            Some((_, walls)) => walls.push(wall.id.0),
            None => groups.push((wall.height, vec![wall.id.0])),
        }
    }
    groups.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ((low, _), (high, highest)) = (groups.first()?, groups.last()?);
    let is_most = groups.iter().any(|own| own.1.len() * 2 > count);
    if is_most || high - low <= STANDS_OUT {
        return None;
    }
    let line = Line::new("wall.edit", t("Give the height back", "Höhe zurückgeben"));
    let line = match highest[..] {
        [one] => line.with("wall", one),
        _ => line.with("wall", highest.clone()),
    };
    let line = line.with("height", *high);
    let list = |tall: &str, language| {
        let each = groups.iter().map(|(height, walls)| {
            let (en, de) = gables::listed(walls);
            let walls = if language == Language::German { de } else { en };
            format!("{walls} ({} {tall})", number(*height, 0, language))
        });
        each.collect::<Vec<_>>().join(", ")
    };
    let (en, de) = line.quoted();
    let text = Message::new(
        format!(
            "All of these changed, although they were clearly different: {}. {en} gives the highest their height back.",
            list("high", Language::English)
        ),
        format!(
            "Alle geändert, obwohl sie deutlich verschieden waren: {}. {de} gibt den höchsten ihre Höhe zurück.",
            list("hoch", Language::German)
        ),
    );
    Some(text.going_on(line))
}

/// Names them, with the line that changes them after all.
fn left_alone(apart: &[(WallId, Option<f64>)], height: f64) -> Vec<Message> {
    let high = apart
        .iter()
        .filter_map(|(wall, own)| Some((wall.0, (*own)?)));
    let high: Vec<(u32, f64)> = high.collect();
    let below = apart.iter().filter(|(_, own)| own.is_none());
    let below: Vec<u32> = below.map(|(wall, _)| wall.0).collect();
    let mut notes = Vec::new();
    if !high.is_empty() {
        let list = |word: &str, tall: &str, language| {
            let each = high
                .iter()
                .map(|(wall, own)| format!("{word} {wall} ({} {tall})", number(*own, 0, language)));
            each.collect::<Vec<_>>().join(", ")
        };
        let walls: Vec<u32> = high.iter().map(|(wall, _)| *wall).collect();
        let line = Line::new("wall.edit", t("Change them too", "Auch ändern"));
        let line = match walls[..] {
            [one] => line.with("wall", one),
            _ => line.with("wall", walls),
        };
        let line = line.with("height", height);
        let (en, de) = line.quoted();
        let text = Message::new(
            format!(
                "Left alone, because most of the walls have another height: {}. {en} changes that too.",
                list("wall", "high", Language::English)
            ),
            format!(
                "Bleibt, weil die meisten Wände anders hoch sind: {}. {de} ändert auch das.",
                list("Wand", "hoch", Language::German)
            ),
        );
        notes.push(text.going_on(line));
    }
    if !below.is_empty() {
        let (en, de) = gables::listed(&below);
        notes.push(Message::new(
            format!("Left alone, because it ends below a roof: {en}"),
            format!("Bleibt, weil das Dach darüber die Höhe bestimmt: {de}"),
        ));
    }
    notes
}

/// The roof with the number, or the one the wall stands under.
fn roof_over(plans: &Plans, wall: &Wall, wanted: Option<usize>) -> Result<u32, CommandError> {
    if let Some(number) = wanted {
        let number = u32::try_from(number).unwrap_or(u32::MAX);
        let mut roofs = roofs_of(plans);
        let known = roofs.any(|roof| roof.number == number);
        return known.then_some(number).ok_or_else(|| unknown_roof(number));
    }
    let id = wall.id.0;
    let over = gables::roofs_over(plans, wall).map_err(CommandError::Refused)?;
    match over.as_slice() {
        [roof] => Ok(*roof),
        [] => Err(bad(
            "top",
            format!("wall {id} does not stand under a roof"),
            format!("Wand {id} steht unter keinem Dach"),
        )),
        _ => Err(bad(
            "roof",
            format!("wall {id} stands under several roofs; give the number of one"),
            format!("Wand {id} steht unter mehreren Dächern; die Nummer von einem nennen"),
        )),
    }
}

/// Where a grid begins, after what is given.
fn edge(args: &Args, from: &str, line: &str, now: StartEdge) -> StartEdge {
    match (args.choice(from), args.number(line), now) {
        (Some("start"), _, _) => StartEdge::WallStart,
        (Some("end"), _, _) => StartEdge::WallEnd,
        (_, Some(line), _) => StartEdge::Grid(line),
        (Some(_), None, StartEdge::Grid(line)) => StartEdge::Grid(line),
        (Some(_), None, _) => StartEdge::Grid(0.0),
        (None, None, now) => now,
    }
}

type Slot<T> = (&'static str, fn(&mut Wall) -> &mut T);

const RULE_LENGTHS: [Slot<f64>; 16] = [
    ("spacing", |wall| &mut wall.framing.spacing),
    ("stud_width", |wall| &mut wall.framing.stud_width),
    ("plate_height", |wall| &mut wall.framing.plate_height),
    ("lintel_width", |wall| &mut wall.framing.lintel_small),
    ("lintel_height", |wall| &mut wall.framing.lintel_large),
    ("sill_thickness", |wall| &mut wall.framing.sill_thickness),
    ("min_clear", |wall| &mut wall.framing.min_clear),
    ("sheet_width", |wall| &mut wall.panels.sheet_width),
    ("sheet_length", |wall| &mut wall.panels.sheet_length),
    ("row_offset", |wall| &mut wall.panels.row_offset),
    ("smallest_strip", |wall| &mut wall.panels.smallest_strip),
    ("batten_width", |wall| &mut wall.battens.width),
    ("batten_spacing", |wall| {
        &mut wall.battens.horizontal_spacing
    }),
    ("counter_spacing", |wall| &mut wall.battens.vertical_spacing),
    ("outer_below", |wall| &mut wall.skirt.below),
    ("storey_lap", |wall| &mut wall.storey_lap.lap),
];

const RULE_FLAGS: [Slot<bool>; 10] = [
    ("bottom_plate", |wall| &mut wall.framing.bottom_plate),
    ("end_studs", |wall| &mut wall.framing.end_studs),
    ("king_studs", |wall| &mut wall.framing.king_studs),
    ("jack_studs", |wall| &mut wall.framing.trimmer_studs),
    ("cripples", |wall| &mut wall.framing.cripples),
    ("noggings_at_joints", |wall| {
        &mut wall.framing.blocking_at_sheet_joints
    }),
    ("corner_studs", |wall| &mut wall.framing.corner_nailing),
    ("sheets_stand", |wall| &mut wall.panels.standing),
    ("joints_on_studs", |wall| &mut wall.panels.joints_on_studs),
    ("over_floor", |wall| &mut wall.skirt.over_floor),
];

const RULE_COUNTS: [Slot<u8>; 2] = [
    ("top_plates", |wall| &mut wall.framing.top_plates),
    ("lintel_pieces", |wall| &mut wall.framing.lintel_pieces),
];

/// Changes the rules of a wall as far as they are given.
fn set_rules(wall: &mut Wall, args: &Args) -> Result<(), CommandError> {
    // Counter battens lie on the studs, so they keep to their grid as long as nobody says otherwise.
    let with_studs = wall.battens.vertical_spacing == wall.framing.spacing
        && wall.battens.start_edge == wall.framing.start_edge
        && !args.given("counter_spacing");
    for (name, slot) in RULE_LENGTHS {
        if let Some(value) = args.number(name) {
            *slot(wall) = value;
        }
    }
    for (name, slot) in RULE_FLAGS {
        if let Some(value) = args.flag(name) {
            *slot(wall) = value;
        }
    }
    for (name, slot) in RULE_COUNTS {
        if let Some(value) = args.count(name) {
            *slot(wall) = u8::try_from(value).unwrap_or(u8::MAX);
        }
    }
    if let Some(on) = args.choice("storey_lap_on") {
        wall.storey_lap.on_upper = on == "upper";
    }
    if args.given("sheet_length") {
        wall.panels.length_by = LengthBy::Hand;
        wall.panels.lengths.clear();
    }
    if let Some(over_floor) = args.flag("over_floor") {
        wall.skirt.declined = !over_floor;
    }
    if args.given("over_floor") || args.given("outer_below") {
        // What is not to reach down any more ends at the foot again.
        wall.outer_layers().for_each(|layer| layer.bottom = 0.0);
    }
    let framing = &mut wall.framing;
    if let Some(depth) = args.number("stud_depth") {
        framing.stud_depth = Some(depth);
    }
    if let Some(flat) = args.flag("lintel_flat") {
        framing.lintel_on_edge = !flat;
    }
    if let Some(text) = args.text("noggings") {
        framing.blocking_heights = heights(text)?;
    }
    if let Some(too_close) = args.choice("too_close") {
        framing.too_close = match too_close {
            "drop" => TooCloseAction::Drop,
            _ => TooCloseAction::Move,
        };
    }
    framing.start_edge = edge(args, "grid_from", "grid_line", framing.start_edge);
    wall.panels.start_edge = edge(args, "sheets_from", "sheets_line", wall.panels.start_edge);
    if with_studs {
        wall.battens.vertical_spacing = wall.framing.spacing;
        wall.battens.start_edge = wall.framing.start_edge;
    }
    Ok(())
}

/// Where a grid begins and what covers a floor or the joint with the wall below belongs to the wall and not to its group.
const OF_THE_PLACE: [&str; 8] = [
    "grid_from",
    "grid_line",
    "sheets_from",
    "sheets_line",
    "outer_below",
    "over_floor",
    "storey_lap",
    "storey_lap_on",
];

/// The rules of the whole wall go into its details too, where they say the same.
fn set_details(wall: &mut Wall, args: &Args) {
    let switch = |count: &mut u8, name: &str| match args.flag(name) {
        Some(true) => *count = (*count).max(1),
        Some(false) => *count = 0,
        None => {}
    };
    let small = |name: &str| args.count(name).map(|n| u8::try_from(n).unwrap_or(u8::MAX));
    let details = &mut wall.details;
    if let Some(end) = &mut details.end {
        switch(&mut end.studs, "end_studs");
    }
    if let Some(corner) = &mut details.corner {
        switch(&mut corner.studs, "end_studs");
        match args.flag("corner_studs") {
            Some(true) if corner.base == Backing::None => corner.base = Backing::Upright,
            Some(false) => corner.base = Backing::None,
            _ => {}
        }
    }
    for frame in [&mut details.window, &mut details.door]
        .into_iter()
        .flatten()
    {
        switch(&mut frame.kings, "king_studs");
        switch(&mut frame.jacks, "jack_studs");
        frame.cripples = args.flag("cripples").unwrap_or(frame.cripples);
        for (slot, name) in [
            (&mut frame.lintel_small, "lintel_width"),
            (&mut frame.lintel_large, "lintel_height"),
            (&mut frame.sill_thickness, "sill_thickness"),
        ] {
            *slot = args.number(name).unwrap_or(*slot);
        }
        let flat = args.flag("lintel_flat");
        frame.lintel_on_edge = flat.map_or(frame.lintel_on_edge, |flat| !flat);
        frame.lintel_pieces = small("lintel_pieces").unwrap_or(frame.lintel_pieces);
    }
    for plates in [&mut details.foot, &mut details.head].into_iter().flatten() {
        plates.thickness = args.number("plate_height").unwrap_or(plates.thickness);
    }
    if let Some(foot) = &mut details.foot {
        switch(&mut foot.pieces, "bottom_plate");
    }
    if let Some(head) = &mut details.head {
        head.pieces = small("top_plates").unwrap_or(head.pieces);
    }
}

/// What a rule is called, and how it is set at a wall if that is a number or a yes or no.
fn told(wall: &Wall, rule: &str) -> Option<(String, String)> {
    let spec = SPECS.iter().find(|spec| spec.id == "wall.frame")?;
    let label = spec.params.iter().find(|param| param.name == rule)?.label;
    let mut wall = wall.clone();
    let of = |name: &&str| *name == rule;
    let length = RULE_LENGTHS.iter().find(|(name, _)| of(name));
    let length = length.map(|(_, slot)| *slot(&mut wall));
    let flag = RULE_FLAGS.iter().find(|(name, _)| of(name));
    let flag = flag.map(|(_, slot)| *slot(&mut wall));
    let count = RULE_COUNTS.iter().find(|(name, _)| of(name));
    let count = count.map(|(_, slot)| *slot(&mut wall));
    let value = |language| {
        let word = |yes: bool| match yes {
            true => t("yes", "ja").get(language).to_owned(),
            false => t("no", "nein").get(language).to_owned(),
        };
        let number = |value: f64| {
            let decimals = usize::from(value.fract().abs() > 0.05);
            number(value, decimals, language)
        };
        let count = count.map(|count| count.to_string());
        let value = length.map(number).or(flag.map(word)).or(count);
        value.map_or(String::new(), |value| format!(" {value}"))
    };
    Some((
        format!("{}{}", label.en, value(Language::English)),
        format!("{}{}", label.de, value(Language::German)),
    ))
}

/// What of a wall was changed since it got its group, and is no longer so with the one that it has now.
fn say_replaced(before: &Wall, wall: &Wall, group: &Group) -> Option<Message> {
    let changed = before.group.as_ref().map(|mark| mark.changed.as_slice());
    let rules = changed.unwrap_or_default().iter();
    let mut rules: Vec<(String, String)> = rules.filter_map(|rule| told(before, rule)).collect();
    rules.extend(replaced(before, wall));
    if rules.is_empty() {
        return None;
    }
    let (en, de): (Vec<String>, Vec<String>) = rules.into_iter().unzip();
    let (id, name) = (wall.id.0, &group.name);
    Some(Message::new(
        format!(
            "Wall {id} has the rules of {name} now. Changed by hand it had: {}.",
            en.join(", ")
        ),
        format!(
            "Wand {id} hat jetzt die Regeln von {name}. Von Hand geändert war: {}.",
            de.join(", ")
        ),
    ))
}

/// Gives a wall another group, or none, and says what goes with that. Returns what a wall without a group loses.
fn regroup(
    set: &mut WallSet,
    id: WallId,
    wanted: &Wanted,
    said: &mut Vec<Message>,
) -> Vec<(String, String)> {
    let Some(wall) = set.walls.iter_mut().find(|wall| wall.id == id) else {
        return Vec::new();
    };
    let openings = set.openings.iter_mut();
    let mut openings: Vec<&mut Opening> = openings.filter(|opening| opening.wall == id).collect();
    let mut out = Vec::new();
    match wanted {
        Wanted::Same => {}
        Wanted::None => {
            out = lost(wall, openings.iter().map(|own| &**own));
            wall.group = None;
            wall.details = frato_wall::Details::default();
            wall.start_detail = None;
            wall.end_detail = None;
            wall.joint_detail = None;
            for opening in &mut openings {
                opening.detail = None;
            }
        }
        Wanted::Group(both) => take_group(wall, &mut openings, &both.0, said),
    }
    out
}

/// Gives a wall and its openings the present state of a group, and says what goes with that.
pub(crate) fn take_group(
    wall: &mut Wall,
    openings: &mut [&mut Opening],
    group: &Group,
    said: &mut Vec<Message>,
) {
    let id = wall.id.0;
    let before = wall.clone();
    let unknown = group.give(wall, openings);
    said.extend(say_replaced(&before, wall, group));
    said.extend(say_gone(&before, wall, group));
    said.extend(say_kept(&before, wall, group));
    for (name, usual) in unknown {
        let group = &group.name;
        said.push(Message::new(
            format!(
                "Wall {id}: {group} has no detail {name}. It stays there as it was chosen; “{}” takes the usual one.",
                usual.en
            ),
            format!(
                "Wand {id}: {group} hat kein Detail {name}. Es bleibt dort, wie es gewählt war; „{}“ nimmt das übliche.",
                usual.de
            ),
        ));
    }
}

/// Gives a wall the layers that the parameters name: written out, or a build-up of its group, or one that
/// every drawing has.
fn relayer(
    materials: &frato_materials::Materials,
    wall: &mut Wall,
    args: &Args,
    language: Language,
    group: Option<&Group>,
) -> Result<(), CommandError> {
    let is_written = args
        .text("layers")
        .is_some_and(|text| !text.trim().is_empty());
    let key = args.choice("build_up").filter(|_| !is_written);
    let of_group = key
        .zip(group)
        .and_then(|(key, group)| named_layers(key, group));
    let old = wall.layers.clone();
    let which = match of_group {
        Some((layers, which)) => {
            wall.layers.clone_from(layers);
            Some(which)
        }
        None => match build_up(materials, args, language)? {
            Some(layers) => {
                wall.layers = layers;
                None
            }
            None => return Ok(()),
        },
    };
    wall_layers::carry_fixings(&old, &mut wall.layers);
    if let Some(mark) = &mut wall.group {
        mark.build_up = which;
    }
    Ok(())
}

fn choose_core(
    wall: &mut Wall,
    args: &Args,
    materials: &frato_materials::Materials,
) -> Result<(), CommandError> {
    use frato_materials::Kind;
    use frato_wall::LayerRole;
    let framing = wall
        .layers
        .iter()
        .position(|l| l.role == LayerRole::Framing);
    let kind = |layer: &frato_wall::Layer| {
        materials
            .find(&layer.material)
            .map(|(row, _)| row.course_kind())
    };
    wall.core = if let Some(index) = args.count("core") {
        let valid = index.checked_sub(1).filter(|&i| {
            wall.layers.get(i).is_some_and(|layer| {
                layer.role == LayerRole::Framing
                    || layer.role == LayerRole::Solid && kind(layer) != Some(Kind::Plaster)
            })
        });
        if valid.is_none() {
            return Err(bad(
                "core",
                "Choose a bearing layer, counting from 1 inside out",
                "Wähle eine tragende Schicht, von innen ab 1 gezählt",
            ));
        }
        valid.filter(|_| wall.has_solid() || valid != framing)
    } else if framing.is_none() && wall.has_solid() {
        let core = wall.layers.iter().position(|l| {
            l.role == LayerRole::Solid && matches!(kind(l), Some(Kind::Masonry | Kind::Concrete))
        });
        if core.is_none() {
            return Err(bad(
                "core",
                "No bearing course recognised. Set core= to a non-plaster solid layer (1 inside out), or add masonry or concrete",
                "Keine Tragschicht erkannt. Wähle mit kern= eine Massivschicht außer Putz (von innen ab 1) oder ergänze Mauerwerk oder Beton",
            ));
        }
        core
    } else {
        None
    };
    Ok(())
}

/// The points of the upper edges of a wall and its layers.
pub(crate) fn points_of(wall: &mut Wall) -> impl Iterator<Item = &mut DVec2> {
    let layers = wall.layers.iter_mut().flat_map(|layer| &mut layer.line);
    wall.line.iter_mut().chain(layers)
}

/// Walls with a build-up of their own keep it when they get a group.
fn keeps_layers(
    plans: &Plans,
    meant: &BTreeSet<WallId>,
    wanted: &Wanted,
    args: &Args,
) -> Option<Message> {
    let group = wanted.group()?;
    let layers = group.layers_of(BuildUp::Outer)?;
    if args.given("build_up") || args.given("layers") {
        return None;
    }
    let own = walls_of(plans).filter(|wall| meant.contains(&wall.id));
    let own = own.filter(|wall| {
        let is_own = crate::detail_use::built_as(wall).is_none();
        // How far they reach under a roof or over a floor is a matter of the place.
        let bare = |layer: &Layer| {
            Layer::new(&layer.name, layer.thickness, &layer.material, layer.role)
                .filled(&layer.fill)
        };
        is_own && !wall.layers.iter().map(bare).eq(layers.iter().map(bare))
    });
    let own: Vec<u32> = own.map(|wall| wall.id.0).collect();
    if own.is_empty() {
        return None;
    }
    let (en, de) = gables::listed(&own);
    let name = &group.name;
    Some(Message::new(
        format!(
            "Keeps its layers: {en}. With `build_up=outer` or `inner` it gets those of {name}."
        ),
        format!(
            "Behält ihre Schichten: {de}. Mit „aufbau=außenwand“ oder „aufbau=innenwand“ bekommt sie die von {name}."
        ),
    ))
}

/// Which walls a command means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Otherwise {
    All,
    Refuse,
}

impl Session {
    /// The walls a command means: the one with the number, or those of the elements.
    pub(crate) fn meant_walls(
        &self,
        args: &Args,
        otherwise: Otherwise,
    ) -> Result<BTreeSet<WallId>, CommandError> {
        let constructions = &self.history.state().constructions;
        let plans = constructions.plans();
        let all = walls_of(&plans).map(|wall| wall.id);
        if let Some(numbers) = args.numbers_of("wall") {
            let all: BTreeSet<WallId> = all.collect();
            let numbers: BTreeSet<WallId> = numbers.into_iter().map(WallId).collect();
            return match numbers.difference(&all).next() {
                Some(missing) => Err(unknown_wall(missing.0)),
                None => Ok(numbers),
            };
        }
        let elements = args.elements("elements").unwrap_or_default();
        if elements.is_empty() {
            return match otherwise {
                Otherwise::All => Ok(all.collect()),
                Otherwise::Refuse => Err(nothing_selected()),
            };
        }
        let found = self.walls_of_elements(elements);
        if found.is_empty() {
            return Err(no_wall());
        }
        Ok(found)
    }

    pub(crate) fn walls_of_elements(&self, elements: &[ElementId]) -> BTreeSet<WallId> {
        let constructions = &self.history.state().constructions;
        let owners = constructions.owners();
        let sets: BTreeSet<u64> = plans_of(&constructions.plans()).map(|(id, _)| id).collect();
        elements
            .iter()
            .filter_map(|element| owners.get(element))
            .filter(|(construction, _)| sets.contains(construction))
            .map(|(_, wall)| WallId(*wall))
            .collect()
    }

    /// The walls among the elements for a command that can do without: other parts that happen to be
    /// selected do not count, but those that were named have to belong to walls.
    pub(crate) fn chosen_walls(&self, args: &Args) -> Result<BTreeSet<WallId>, CommandError> {
        let found = self.walls_of_elements(args.elements("elements").unwrap_or_default());
        if found.is_empty() && args.given("elements") {
            return Err(no_wall());
        }
        Ok(found)
    }

    /// Changes the walls, roofs, floors and stairs of the drawing as one undo step.
    pub(crate) fn edit_plans(
        &mut self,
        name: Message,
        change: impl FnOnce(&mut Plans) -> Result<serde_json::Value, CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.edit_plans_with(name, &Wanted::Same, None, change)
    }

    /// The same, and the group that they use goes into the drawing.
    pub(crate) fn edit_plans_with(
        &mut self,
        name: Message,
        groups: &Wanted,
        lay: Option<&BTreeSet<u32>>,
        change: impl FnOnce(&mut Plans) -> Result<serde_json::Value, CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.edit_plans_then(name, groups, lay, change, |_, _| Ok(()))
    }

    /// Keep a follow-up on the rebuilt parts in the same undo step.
    pub(crate) fn edit_plans_then(
        &mut self,
        name: Message,
        groups: &Wanted,
        lay: Option<&BTreeSet<u32>>,
        change: impl FnOnce(&mut Plans) -> Result<serde_json::Value, CommandError>,
        finish: impl FnOnce(&mut Doc, &mut Outcome) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        let language = self.names_in;
        self.edit(name, None, move |doc: &mut Doc, outcome| {
            groups.store(doc);
            let before = doc.plans_for_edit();
            let mut plans = before.clone();
            outcome.value = change(&mut plans)?;
            let renamed = speak(doc, &mut plans, &before, language);
            outcome.notes.extend(remarks(&before, &plans));
            outcome.notes.extend(stair_room::remarks(&before, &plans));
            outcome.notes.extend(railing_edge::remarks(&before, &plans));
            let was = doc.model.clone();
            let mut work = Change::to(plans);
            if let Some(roofs) = lay {
                work.lay.clone_from(roofs);
            }
            rework(doc, work, &mut outcome.notes)?;
            say_renamed(doc, renamed, &mut outcome.notes);
            finish(doc, outcome)?;
            go_along(doc, &was, &mut outcome.notes)
        })
    }

    /// The height of the foot that the parameters give, as a number or as the top of a floor.
    pub(crate) fn base(&self, args: &Args, stud: bool) -> Result<Option<f64>, CommandError> {
        let Some(number) = args.count("on_floor") else {
            return Ok(args.number("base"));
        };
        if args.given("base") {
            return Err(bad(
                "on_floor",
                "a wall stands on a floor or at a height, give one of them",
                "Eine Wand steht auf einer Decke oder auf einer Höhe, nur eines davon angeben",
            ));
        }
        let number = u32::try_from(number).unwrap_or(u32::MAX);
        let plans = self.history.state().constructions.plans();
        if floors_of(&plans).next().is_none() {
            return Err(no_floors());
        }
        let mut floors = floors_of(&plans).filter(|floor| floor.number == number);
        let floor = floors.next().ok_or_else(|| {
            bad(
                "on_floor",
                format!("there is no floor {number}"),
                format!("Es gibt keine Decke {number}"),
            )
        })?;
        if !stud && floor.slope.is_some() {
            return Err(bad(
                "on_floor",
                format!("Floor {number} slopes. A timber-framed wall needs a level sill."),
                format!(
                    "Decke {number} ist schief. Eine Fachwerkwand braucht eine waagerechte Schwelle."
                ),
            ));
        }
        let at = args
            .vector("start")
            .map_or_else(|| floor.low_corner(), plan);
        Ok(Some(floor.height_at(Surface::Top, at)))
    }

    fn wall_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let start = need(args.vector("start"), "start")?;
        let end = need(args.vector("end"), "end")?;
        let lines = Lines {
            lines: vec![(plan(start), plan(end))],
            height: need(args.number("height"), "height")?,
            side: need(side(args), "side")?,
            base: self.base(args, true)?.unwrap_or(start.z),
        };
        let title = Message::new("Draw wall", "Wand zeichnen");
        let mut outcome = self.draw_walls(title, args, &lines)?;
        let wall = outcome.value.get(0).cloned();
        outcome.value = json!({ "wall": wall });
        Ok(outcome)
    }

    /// The group of details of new walls: the one that the parameters name, that of the drawing or that of the settings. With
    /// a note if the settings name one that is gone.
    fn group_of_new(&mut self, args: &Args) -> Result<(Wanted, Option<Message>), CommandError> {
        let language = language_after(&self.history.state().constructions.plans(), args);
        match self.wanted_group(args, language, true)? {
            Wanted::Same => self.usual_group(language),
            wanted => Ok((wanted, None)),
        }
    }

    /// How thick new walls get by the build-up that the parameters name. None if they name none.
    pub(crate) fn thickness_given(&mut self, args: &Args) -> Result<Option<f64>, CommandError> {
        let group = self.group_of_new(args)?.0;
        let of_group = args.choice("build_up").zip(group.group());
        let of_group = of_group.and_then(|(key, group)| named_layers(key, group));
        let layers = match of_group {
            Some((layers, _)) => Some(layers.clone()),
            None => build_up(&self.materials, args, Language::default())?,
        };
        Ok(layers.map(|layers| layers.iter().map(|layer| layer.thickness).sum()))
    }

    /// Draws walls along these lines in one step, each as if it came after the others. Build-up, group, name and storey are
    /// those of the parameters. The value lists the numbers of the walls.
    pub(crate) fn draw_walls(
        &mut self,
        title: Message,
        args: &Args,
        new: &Lines,
    ) -> Result<Outcome, CommandError> {
        let materials = self.materials.clone();
        let name = name(args)?.unwrap_or_default();
        let storey = storey_names::given(args, "storey")?.unwrap_or_default();
        let runs = args.flag("runs_through");
        let (wanted, gone) = self.group_of_new(args)?;
        let usual = self.usual.walls.clone();
        let limits = self.usual.elements.of_walls();
        let chosen = self.history.state().details.chosen.clone();
        let mut said: Vec<Message> = Vec::new();
        let mut outcome = self.edit_plans_with(title, &wanted, None, |plans| {
            let language = language(plans, args);
            // detail.choose explained the drawing group. For other groups tell it
            // when the first wall takes the group, not with every wall.
            let explain = wanted.group().is_some_and(|group| {
                chosen.as_ref() != Some(&group.id)
                    && !walls_of(plans).any(|w| w.group.as_ref().is_some_and(|g| g.id == group.id))
            });
            let is_open = !args.given("layers") && !args.given("build_up");
            let own = usual.layers(language).filter(|_| is_open);
            let is_own = own.is_some();
            let layers = match own {
                Some(layers) => layers,
                None => build_up(&materials, args, language)?
                    .unwrap_or_else(|| wall_layers::built_in("outer", language)),
            };
            let mut made = Vec::new();
            for (start, end) in &new.lines {
                let id = WallId(plans.next_number("wall", walls_of(plans).map(|wall| wall.id.0)));
                let mut wall = Wall::new(id, *start, *end, new.height, new.side, layers.clone());
                wall.base = new.base;
                wall.name.clone_from(&name);
                wall.storey.clone_from(&storey);
                if let Some(group) = wanted.group() {
                    group.give(&mut wall, &mut []);
                    if explain {
                        crate::elements::say_group_limits(&wall, limits, &mut said);
                    }
                    if !is_own {
                        relayer(&materials, &mut wall, args, language, Some(group))?;
                    }
                    let guess = is_open
                        .then(|| guessed_layers(plans, group, &wall))
                        .flatten();
                    if let (Some((layers, which, note)), Some(mark)) = (guess, &mut wall.group) {
                        wall.layers.clone_from(layers);
                        mark.build_up = Some(which);
                        said.extend(note);
                    }
                } else {
                    usual.frame(&mut wall);
                }
                choose_core(&mut wall, args, &materials)?;
                lengths_by_wall(&mut wall.panels);
                let set = WallSet {
                    walls: vec![wall.clone()],
                    ..WallSet::default()
                };
                let recipe = Recipe::Walls(WallPlan {
                    language,
                    set,
                    under: Vec::new(),
                    under_floor: Vec::new(),
                    lifts: Vec::new(),
                    densities: Densities::default(),
                });
                let own = plans.next_id();
                let name = String::new();
                plans.insert(own, Planned { name, recipe });
                floor_edge::cover(plans, &BTreeSet::from([id]));
                if let Some(runs) = runs {
                    run_through(plans, &wall, runs);
                }
                made.push(id);
            }
            Ok(json!(made))
        })?;
        outcome.notes.extend(gone.into_iter().chain(said));
        let plans = self.history.state().constructions.plans();
        let made: Vec<serde_json::Value> = outcome.value.as_array().cloned().unwrap_or_default();
        let mut walls = reaching_in(&plans);
        walls.retain(|(_, wall)| made.contains(&json!(wall)));
        outcome.notes.extend(roof_walls::told(&plans, &walls));
        Ok(outcome)
    }

    fn wall_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_walls(args, Otherwise::Refuse)?;
        let materials = self.materials.clone();
        let changes = [
            "core",
            "height",
            "build_up",
            "side",
            "layers",
            "base",
            "on_floor",
            "name",
            "start",
            "end",
            "runs_through",
            "language",
            "top",
            "heights",
            "level_plate",
            "roof",
            "details",
            "start_detail",
            "end_detail",
        ];
        if !changes.iter().any(|name| args.given(name)) {
            return Err(bad(
                "height",
                "give at least one thing to change",
                "Es fehlt etwas zum Ändern",
            ));
        }
        // These cannot be the same for several walls.
        let of_one = [
            "name",
            "start",
            "end",
            "runs_through",
            "start_detail",
            "end_detail",
        ];
        if let Some(name) = of_one
            .iter()
            .find(|name| args.given(name) && meant.len() > 1)
        {
            return Err(bad(
                name,
                "can only be given for one wall",
                "Das geht nur für eine einzelne Wand",
            ));
        }
        let name = name(args)?;
        let base = self.base(args, true)?;
        let mut unseen = Vec::new();
        let before = self.history.state().constructions.plans();
        // `wählen geschoss=EG` chooses the high walls of a wing and what ends below a roof as well.
        let is_only_height =
            args.given("height") && changes.iter().filter(|name| args.given(name)).count() == 1;
        let (apart, uneven) = match args.number("height") {
            Some(_) if is_only_height && !args.given("wall") => {
                (out_of_line(&before, &meant), gone_along(&before, &meant))
            }
            _ => Default::default(),
        };
        let meant: BTreeSet<WallId> = {
            let left: BTreeSet<WallId> = apart.iter().map(|own| own.0).collect();
            meant.difference(&left).copied().collect()
        };
        let wanted = self.wanted_group(args, language_after(&before, args), false)?;
        let groups = match &wanted {
            Wanted::Group(both) => both.1.clone(),
            _ => self.history.state().details.clone(),
        };
        let mut said = Vec::new();
        let limits = self.usual.elements.of_walls();
        // A group can replace layers even before relayer runs.
        let cores: BTreeMap<_, _> = walls_of(&before)
            .filter_map(|w| Some((w.id, (w, w.layers.get(w.core?)?))))
            .collect();
        let was_in = divided(&self.history.state().constructions);
        let work = |plans: &mut Plans| {
            let language = language(plans, args);
            let mut without = Vec::new();
            for id in &meant {
                let set = home_of(plans, *id).ok_or_else(|| unknown_wall(id.0))?;
                without.push((id.0, regroup(set, *id, &wanted, &mut said)));
                let walls = set.walls.iter_mut();
                let Some(wall) = walls.into_iter().find(|wall| wall.id == *id) else {
                    continue;
                };
                let start = args.vector("start").map_or(wall.start, plan);
                let end = args.vector("end").map_or(wall.end, plan);
                crate::neighbours::set_line(wall, &mut set.openings, start, end);
                if let Some(height) = args.number("height") {
                    wall.height = height;
                }
                if let Some(base) = base {
                    wall.base = base;
                    if wall.cross.foot.take().is_some() {
                        wall.foot = None;
                    }
                }
                if let Some(side) = side(args) {
                    wall.side = side;
                }
                let mark = wall.group.as_ref();
                let group = mark.and_then(|mark| groups.by_id(&mark.id));
                relayer(&materials, wall, args, language, group)?;
                let changed =
                    args.given("details") || args.given("layers") || args.given("build_up");
                if args.given("core") || changed && !cores.contains_key(id) {
                    choose_core(wall, args, &materials)?;
                } else if changed
                    && let Some(&(was, core)) = cores.get(id)
                    && was.layers != wall.layers
                {
                    let same = |l: &Layer| l.role == core.role && l.material == core.material;
                    let mut matches = wall.layers.iter().enumerate().filter(|(_, l)| same(l));
                    let next = matches.next().map(|(i, _)| i);
                    if next.is_none()
                        || matches.next().is_some()
                        || was.layers.iter().filter(|l| same(l)).count() != 1
                    {
                        let (n, material) = (id.0, &core.material);
                        use frato_materials::Kind;
                        use frato_wall::LayerRole;
                        let mut candidates = wall.layers.iter().enumerate().filter(|(_, l)| {
                            l.role == LayerRole::Framing
                                || l.role == LayerRole::Solid
                                    && materials.find(&l.material).is_some_and(|(m, _)| {
                                        matches!(m.course_kind(), Kind::Masonry | Kind::Concrete)
                                    })
                        });
                        if let (Some((i, only)), None) = (candidates.next(), candidates.next()) {
                            let (k, name) = (i + 1, &only.material);
                            said.push(Message::new(
                                format!("Wall {n}: only layer {k} ({name}) can carry the wall; it replaces {material}."),
                                format!("Wand {n}: Nur Schicht {k} ({name}) kann die Wand tragen; sie ersetzt {material}."),
                            ));
                            wall.core = wall.has_solid().then_some(i);
                        } else {
                            let en = wall_layers::write(&wall.layers, Language::English);
                            let de = wall_layers::write(&wall.layers, Language::German);
                            return Err(bad(
                                "core",
                                format!(
                                    "Wall {n}: cannot identify the bearing layer ({material}). Choose core= from 1 inside out: {en}."
                                ),
                                format!(
                                    "Wand {n}: Die Tragschicht ({material}) ist nicht eindeutig. Wähle kern= von innen ab 1: {de}."
                                ),
                            ));
                        }
                    } else {
                        wall.core = next.filter(|_| wall.has_solid());
                    }
                }
                if args.given("details") {
                    crate::elements::say_group_limits(wall, limits, &mut said);
                }
                if let Some(name) = &name {
                    wall.name.clone_from(name);
                }
                let wall = wall.clone();
                if let Some(runs) = args.flag("runs_through") {
                    run_through(plans, &wall, runs);
                }
            }
            said.extend(say_lost(without));
            for id in &meant {
                choose_ends(plans, &groups, *id, args)?;
            }
            said.extend(keeps_layers(plans, &meant, &wanted, args));
            if let Wanted::Group(_) = &wanted {
                let of_walls = |opening: &Opening| meant.contains(&opening.wall);
                said.extend(window_details::bring(plans, &groups, of_walls)?);
            }
            set_tops(plans, &meant, args)?;
            if args.given("height") {
                let shaped = walls_of(plans).filter(|w| !w.line.is_empty() && !w.gable_apart);
                let shaped = shaped.filter(|wall| meant.contains(&wall.id));
                unseen.extend(shaped.map(|wall| wall.id.0));
            }
            Ok(())
        };
        let title = Message::new("Change wall", "Wand ändern");
        let answer = |_: &mut Plans| Ok(json!({ "walls": meant }));
        let ways = (lifts(args), self.takes_along(args));
        let mut outcome = self.edit_lifting(title, ways, &wanted, work, answer)?;
        outcome.notes.append(&mut said);
        if args.given("details") {
            let now = divided(&self.history.state().constructions);
            outcome.notes.extend(say_in_one(&was_in, &now));
        }
        if let Some(height) = args.number("height") {
            outcome.notes.extend(left_alone(&apart, height));
            outcome.notes.extend(uneven);
        }
        if !unseen.is_empty() {
            let (en, de) = gables::listed(&unseen);
            outcome.notes.push(Message::new(
                format!("The height counts when the upper edge is level again: {en}"),
                format!("Die Höhe zählt erst, wenn die Oberkante wieder waagerecht ist: {de}"),
            ));
        }
        Ok(outcome)
    }

    fn wall_frame(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut meant = self.meant_walls(args, Otherwise::All)?;
        let about_walls = ["elements", "wall", "preset"];
        if !args.names().iter().any(|name| !about_walls.contains(name)) {
            return Err(bad(
                "spacing",
                "give at least one thing to change",
                "Es fehlt etwas zum Ändern",
            ));
        }
        let name = Message::new("Framing of walls", "Ständerwerk der Wände");
        let mut skipped = Vec::new();
        let mut outcome = self.edit_plans(name, |plans| {
            let walls = plans_mut(plans).flat_map(|plan| &mut plan.set.walls);
            for wall in walls {
                if !meant.contains(&wall.id) {
                    continue;
                }
                if wall.has_solid()
                    && !wall
                        .layers
                        .iter()
                        .any(|layer| layer.role == frato_wall::LayerRole::Framing)
                {
                    if !args.given("wall") {
                        skipped.push(wall.id.0);
                        meant.remove(&wall.id);
                        continue;
                    }
                    return Err(bad(
                        "wall",
                        format!(
                            "Wall {} has no framing; change its layers instead",
                            wall.id.0
                        ),
                        format!(
                            "Wand {} hat kein Ständerwerk; ändere ihre Schichten",
                            wall.id.0
                        ),
                    ));
                }
                if wall.cross.foot.is_some() && args.flag("over_floor") == Some(true) {
                    return Err(bad(
                        "over_floor",
                        "The facade cannot cover a sloping floor edge yet.",
                        "Die Fassade kann einen schiefen Deckenrand noch nicht abdecken.",
                    ));
                }
                let before = wall.clone();
                set_rules(wall, args)?;
                set_details(wall, args);
                if *wall != before {
                    let names = args.names().into_iter();
                    let is_rule =
                        |name: &&str| !about_walls.contains(name) && !OF_THE_PLACE.contains(name);
                    note_changed(&mut wall.group, names.filter(is_rule));
                }
            }
            Ok(json!({ "walls": meant }))
        })?;
        if !skipped.is_empty() {
            let (en, de) = gables::listed(&skipped);
            outcome.notes.push(Message::new(
                format!("Skipped (no framing): {en}."),
                format!("Ohne Ständerwerk, ausgelassen: {de}."),
            ));
        }
        Ok(outcome)
    }

    fn wall_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_walls(args, Otherwise::Refuse)?;
        let meant: BTreeSet<u32> = meant.into_iter().map(|wall| wall.0).collect();
        self.edit_plans(Message::new("Delete wall", "Wand löschen"), |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Walls(walls) => match walls.without(&meant) {
                    Some(rest) => {
                        plan.recipe = Recipe::Walls(rest);
                        true
                    }
                    None => false,
                },
                _ => true,
            });
            Ok(json!({ "walls": meant }))
        })
    }

    fn wall_opening(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let present = self.history.state().constructions.plans();
        let meant = meant_openings(&present, args)?;
        let numbers: Vec<OpeningId> = meant.iter().map(|(id, _)| *id).collect();
        let remove = args.flag("remove") == Some(true);
        let (en, de) = match (numbers.as_slice(), remove) {
            ([], _) => ("Opening in the wall", "Öffnung in der Wand"),
            (_, false) => ("Change opening", "Öffnung ändern"),
            (_, true) => ("Remove opening", "Öffnung entfernen"),
        };
        // Several cannot stand at one place.
        let of_one = ["at", "wall", "position"];
        let of_one = of_one.iter().find(|name| args.given(name));
        if let Some(name) = of_one.filter(|_| numbers.len() > 1 && !remove) {
            return Err(bad(
                name,
                "can only be given for one opening",
                "Das geht nur für eine einzelne Öffnung",
            ));
        }
        let groups = self.history.state().details.clone();
        let mut said = Vec::new();
        let change = |plans: &mut Plans| {
            if numbers.is_empty() {
                return if remove {
                    Err(bad(
                        "opening",
                        "say which opening is to be removed",
                        "Es fehlt, welche Öffnung entfernt werden soll",
                    ))
                } else {
                    add_opening(plans, &groups, args)
                };
            }
            let mut changed = Vec::with_capacity(numbers.len());
            for id in &numbers {
                let done = change_opening(plans, &groups, args, *id, remove);
                changed.push(done.map_err(|error| match numbers.len() {
                    1 => error,
                    _ => of_opening(error, id.0),
                })?);
            }
            if args.given("detail") {
                let is_it = |opening: &Opening| numbers.contains(&opening.id);
                said = window_details::bring(plans, &groups, is_it)?;
            }
            Ok(match changed.len() {
                1 => changed.remove(0),
                _ => json!({ "openings": changed }),
            })
        };
        let mut outcome = self.edit_plans(Message::new(en, de), change)?;
        outcome
            .notes
            .splice(0..0, meant.into_iter().filter_map(|(_, note)| note));
        outcome.notes.append(&mut said);
        Ok(outcome)
    }
}

/// The same refusal with the opening that it is about.
pub(crate) fn of_opening(error: CommandError, number: u32) -> CommandError {
    of_one(error, |reason| {
        Message::new(
            format!("Opening {number}: {}", reason.en),
            format!("Öffnung {number}: {}", reason.de),
        )
    })
}

/// The same refusal in other words.
pub(crate) fn of_one(error: CommandError, say: impl Fn(Message) -> Message) -> CommandError {
    match error {
        CommandError::BadParameter { name, message } => CommandError::BadParameter {
            name,
            message: say(message),
        },
        CommandError::NotAvailable(message) => CommandError::NotAvailable(say(message)),
        CommandError::Refused(message) => CommandError::Refused(say(message)),
        unknown @ CommandError::Unknown(_) => unknown,
    }
}

/// The wall and the distance from its start that the parameters name, if they do.
pub(crate) fn place(
    plans: &Plans,
    args: &Args,
    present: Option<WallId>,
) -> Result<(Option<WallId>, Option<f64>), CommandError> {
    let named = match args.count("wall") {
        Some(number) => {
            let number = u32::try_from(number).unwrap_or(u32::MAX);
            let mut walls = walls_of(plans);
            let wall = walls.find(|wall| wall.id.0 == number);
            Some(wall.ok_or_else(|| unknown_wall(number))?)
        }
        None => None,
    };
    if let Some(at) = args.vector("at") {
        let own = walls_of(plans).find(|wall| Some(wall.id) == present);
        let base = own.map_or(0.0, |wall| wall.base);
        let wall = match named {
            Some(wall) => wall,
            // An opening of an upper storey stays in it.
            None => wall_at(plans, args.point_at("at", base).unwrap_or(at)).ok_or_else(|| {
                bad(
                    "at",
                    "there is no wall at this place",
                    "An dieser Stelle ist keine Wand",
                )
            })?,
        };
        let along = (plan(at) - wall.start).dot(direction(wall));
        // A thousandth is as good as a point gets.
        return Ok((Some(wall.id), Some((along * 1000.0).round() / 1000.0)));
    }
    let wall = named.map(|wall| wall.id).or(present);
    Ok((wall, args.number("position")))
}

/// The distance to the near edge, for a distance to another place of the opening.
pub(crate) fn near_edge(args: &Args, position: f64, width: f64) -> f64 {
    match args.choice("measure") {
        Some("middle") => position - width / 2.0,
        Some("end") => position - width,
        _ => position,
    }
}

fn kind(args: &Args) -> Option<OpeningKind> {
    args.choice("kind").map(|kind| match kind {
        "door" => OpeningKind::Door,
        _ => OpeningKind::Window,
    })
}

/// Refuses a new opening that does not fit on its wall. It has no number that anybody knows, so the wall says how long
/// it is.
pub(crate) fn within_wall(wall: &Wall, opening: &Opening) -> Result<(), CommandError> {
    let length = wall.length();
    let ends = [opening.position, length - opening.position - opening.width];
    if ends.iter().all(|end| *end >= -1e-6) {
        return Ok(());
    }
    let long = |language| number(length, 0, language);
    let id = wall.id.0;
    Err(CommandError::Refused(Message::new(
        format!(
            "The opening reaches beyond wall {id}, which is {} mm long.",
            long(Language::English)
        ),
        format!(
            "Die Öffnung ragt über die Wand {id} hinaus, die {} mm lang ist.",
            long(Language::German)
        ),
    )))
}

fn add_opening(
    plans: &mut Plans,
    groups: &DetailGroups,
    args: &Args,
) -> Result<serde_json::Value, CommandError> {
    let mut all = walls_of(plans);
    // With one wall there is no doubt which is meant.
    let only = match (all.next(), all.next()) {
        (Some(only), None) => Some(only.id),
        _ => None,
    };
    drop(all);
    let (Some(wall), Some(position)) = place(plans, args, only)? else {
        return Err(bad(
            "at",
            "point at a wall, or give its number and the distance from its start",
            "Auf eine Wand zeigen, oder ihre Nummer und den Abstand vom Wandanfang nennen",
        ));
    };
    let kind = kind(args).unwrap_or(OpeningKind::Window);
    let (width, height, sill) = match kind {
        OpeningKind::Window => (1200.0, 1200.0, 900.0),
        OpeningKind::Door => (885.0, 2005.0, 0.0),
    };
    let width = args.number("width").unwrap_or(width);
    let id = OpeningId(next_opening(plans));
    let mut opening = Opening {
        id,
        wall,
        kind,
        position: near_edge(args, position, width),
        width,
        height: args.number("height").unwrap_or(height),
        sill: args.number("sill").unwrap_or(sill),
        reaches: Vec::new(),
        further: Vec::new(),
        filled: Vec::new(),
        detail: None,
        u_value: None,
    };
    choose_opening(plans, groups, &mut opening, args)?;
    let set = home_of(plans, wall).ok_or_else(|| unknown_wall(wall.0))?;
    if let Some(wall) = set.walls.iter().find(|own| own.id == wall) {
        within_wall(wall, &opening)?;
    }
    set.openings.push(opening);
    Ok(json!({ "opening": id, "wall": wall }))
}

fn change_opening(
    plans: &mut Plans,
    groups: &DetailGroups,
    args: &Args,
    id: OpeningId,
    remove: bool,
) -> Result<serde_json::Value, CommandError> {
    let found = plans_mut(plans).find_map(|plan| {
        let openings = &mut plan.set.openings;
        let at = openings.iter().position(|opening| opening.id == id)?;
        Some(openings.remove(at))
    });
    let Some(mut opening) = found else {
        return Err(bad(
            "opening",
            format!("there is no opening {}", id.0),
            format!("Es gibt keine Öffnung {}", id.0),
        ));
    };
    if remove {
        return Ok(json!({ "opening": id, "wall": opening.wall }));
    }
    let changes = [
        "at", "kind", "width", "height", "sill", "position", "wall", "detail",
    ];
    if !changes.iter().any(|name| args.given(name)) {
        return Err(bad(
            "width",
            "give at least one thing to change",
            "Es fehlt etwas zum Ändern",
        ));
    }
    let (wall, position) = place(plans, args, Some(opening.wall))?;
    opening.wall = wall.unwrap_or(opening.wall);
    opening.kind = kind(args).unwrap_or(opening.kind);
    let width = args.number("width").unwrap_or(opening.width);
    opening.position = match position {
        Some(position) => near_edge(args, position, width),
        // A wider window grows from its near edge, or as the measure says.
        None => {
            let now = match args.choice("measure") {
                Some("middle") => opening.position + opening.width / 2.0,
                Some("end") => opening.position + opening.width,
                _ => opening.position,
            };
            near_edge(args, now, width)
        }
    };
    opening.width = width;
    opening.height = args.number("height").unwrap_or(opening.height);
    opening.sill = args.number("sill").unwrap_or(opening.sill);
    choose_opening(plans, groups, &mut opening, args)?;
    let wall = opening.wall;
    let set = home_of(plans, wall).ok_or_else(|| unknown_wall(wall.0))?;
    set.openings.push(opening);
    Ok(json!({ "opening": id, "wall": wall }))
}
