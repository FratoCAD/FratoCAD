//! The commands for roofs. A roof stands on an outline, which may come from walls, and stays a roof:
//! these commands change its values, and `constructions.rs` lets its timbers follow. Specification:
//! `docs/specs/roof.md`, section 4. The rules for the timbers are in `roof_rules.rs`, the openings in
//! `roof_openings.rs`, the dormers in `dormers.rs`, the list for the roofer in `roof_list.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec,
};
use frato_geom::{DVec2, DVec3};
use frato_roof::{Roof, RoofLayers};
use frato_wall::{Wall, WallId};
use serde_json::{Map, Value, json};

use crate::braces::mm;
use crate::commands::{not_available, nothing_selected};
use crate::detail_groups::Group;
use crate::detail_use::Wanted;
use crate::dormers::DORMER;
use crate::elements::Densities;
use crate::gables::{self, Ending};
use crate::group_again::{divided, say_in_one};
use crate::modules::Module;
use crate::naming;
use crate::params::{Args, bad, need};
use crate::recipe::{Planned, Plans, Recipe};
use crate::rectangle;
use crate::roof_elements::RoofDivision;
use crate::roof_joins::JOIN;
use crate::roof_layers::{LAYERS, LayerParts, Sums};
use crate::roof_list::LIST;
use crate::roof_openings::OPENING;
use crate::roof_plan::{
    Bend, Level, MAX_WORD, RoofPlan, RoofSide, anticlockwise, is_word, least_turn, wing_ends,
};
use crate::roof_rules::{
    ABOVE_PLATE, FRAME, MIDDLE_PURLINS, PLATE_HEIGHT, PLATE_WIDTH, RAFTER_HEIGHT, RAFTER_WIDTH,
    RIDGE, RIDGE_HEIGHT, RIDGE_WIDTH, SPACING, check_above_plate, items, set_above_plate,
    set_rules,
};
use crate::roof_walls::{self, Through, beside_edges, reaching_in};
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::stacking::{Upper, on_floors, upper_storey};
use crate::usual_buildings;
use crate::wall_outline::{HouseSide, NoHouse, around, inside};
use crate::walls::{
    DETAILS, LANGUAGE, NAME, count, flag, language_after, length, name, next_number, numbers,
    one_of, plans_of,
};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "roof.create" => session.roof_create(args),
        "roof.opening" => session.roof_opening(args),
        "roof.dormer" => session.roof_dormer(args),
        "roof.join" => session.roof_join(args),
        "roof.edit" => session.roof_edit(args),
        "roof.frame" => session.roof_frame(args),
        "roof.layers" => session.roof_layers(args),
        "roof.delete" => session.roof_delete(args),
        "list.roof" => session.list_roof(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        let all = &session.history.state().constructions;
        let count = all.count(|own| matches!(own, Recipe::Roof(_)));
        if id == "roof.edit" && count == 0 {
            return Err(not_available(
                "There is no roof yet. Rafters drawn one by one have no pitch to change. “gable roof” or “shed roof” makes a roof that has one.",
                "Es gibt noch kein Dach. Einzeln gezeichnete Sparren haben keine Neigung zum Ändern. „satteldach“ oder „pultdach“ macht ein Dach, das eine hat.",
            ));
        }
        if id != "roof.create" && count == 0 {
            return Err(not_available(
                "There is no roof yet.",
                "Es gibt noch kein Dach.",
            ));
        }
        if id == "roof.join" && count < 2 {
            return Err(not_available(
                "Two roofs are needed for this.",
                "Dafür braucht es zwei Dächer.",
            ));
        }
        let of_selection = match id {
            "roof.delete" => true,
            "roof.edit" | "roof.frame" | "roof.layers" => count > 1,
            "roof.join" => count > 2,
            _ => false,
        };
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

const SHAPES: [Choice; 3] = [
    choice("gable", "Gable roof", "Satteldach"),
    choice("hip", "Hipped roof", "Walmdach"),
    choice("shed", "Shed roof", "Pultdach"),
];
const MEASURES: [Choice; 2] = [
    choice("plate", "Top of the wall plate", "Oberkante Fußpfette"),
    choice("rafter", "Top of the rafters", "Oberkante Sparren"),
];
const KINDS: [Choice; 2] = [
    choice("eaves", "Eaves", "Traufe"),
    choice("gable", "Gable", "Giebel"),
];

const GABLE_WALLS: [Choice; 3] = [
    choice("roof", "Run up to the roof", "Reichen bis unter das Dach"),
    choice(
        "plate",
        "Get a level plate with the gable on it",
        "Behalten ein waagerechtes Rähm, der Giebel steht darauf",
    ),
    choice("level", "Are level", "Sind waagerecht"),
];

const fn elements(en: &'static str, de: &'static str) -> ParamSpec {
    p("elements", en, de, ParamKind::Elements, Fallback::Optional)
}

const fn angle(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Angle, Fallback::Optional)
}

const fn default_length(
    name: &'static str,
    en: &'static str,
    de: &'static str,
    value: f64,
) -> ParamSpec {
    p(name, en, de, ParamKind::Length, Fallback::Number(value))
}

pub(crate) const OF_ROOF: ParamSpec = elements("Timbers of the roof", "Hölzer des Daches");
pub(crate) const ROOF: ParamSpec = count("roof", "Number of the roof", "Nummer des Daches");
pub(crate) const ROOFS: ParamSpec = numbers("roof", "Number of the roof", "Nummer des Daches");
const MEASURE: ParamSpec = one_of(
    "measure",
    "The height is that of the",
    "Die Höhe meint",
    &MEASURES,
);
const HIGH_OVERHANG: ParamSpec = length(
    "high_overhang",
    "Overhang at the high side of a shed roof",
    "Pultdachüberstand an der hohen Seite",
);
const OUTLINE: ParamSpec = p(
    "outline",
    "Corners of the outline",
    "Ecken des Umrisses",
    ParamKind::Points,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "roof.create",
        t("roof", "dach"),
        t("Make roof", "Dach erzeugen"),
        t(
            "Makes a roof with all timbers and joints on an outline: along the points you give, or around the walls you choose, or without a choice around all walls. The outline is the outer edge of the wall plates, on walls the outer face of the studs; the overhang is measured from there. Walls at a gable run up to it. Rafters, purlins and overhangs that are not given come from the user's settings, which can differ from the defaults named here. The roof stays a roof: when its values change, its timbers and these walls follow.",
            "Erzeugt ein Dach mit allen Hölzern und Verbindungen auf einem Umriss: entlang der angegebenen Punkte, um die gewählten Wände oder ohne Auswahl um alle Wände. Der Umriss ist die Außenkante der Fußpfetten, auf Wänden die Außenseite des Ständerwerks; ab dort zählt der Überstand. Wände an einem Giebel reichen bis unter das Dach. Sparren, Pfetten und Überstände ohne Angabe kommen aus den Einstellungen. Das Dach bleibt ein Dach: Ändern sich seine Werte, folgen die Hölzer und diese Wände.",
        ),
        CommandGroup::Create,
        None,
        &[
            OUTLINE,
            elements("Walls it stands on", "Wände, auf denen es steht"),
            p(
                "shape",
                "Shape",
                "Dachform",
                ParamKind::Choice(&SHAPES),
                Fallback::Text("gable"),
            ),
            p(
                "pitch",
                "Pitch",
                "Dachneigung",
                ParamKind::Angle,
                Fallback::Number(38.0 * PI / 180.0),
            ),
            default_length(
                "overhang",
                "Overhang at the eaves",
                "Überstand an der Traufe",
                usual_buildings::OVERHANG,
            ),
            default_length(
                "verge",
                "Overhang at the gable",
                "Überstand am Giebel",
                usual_buildings::VERGE,
            ),
            length(
                "height",
                "Height (without one, that of the walls)",
                "Höhe (ohne Angabe die der Wände)",
            ),
            // In the order in which a carpenter says them; the strip has no room for the last ones. Whether there are middle
            // purlins has to be in sight in a small window too.
            MIDDLE_PURLINS,
            RAFTER_WIDTH,
            RAFTER_HEIGHT,
            SPACING,
            RIDGE,
            RIDGE_WIDTH,
            RIDGE_HEIGHT,
            PLATE_WIDTH,
            PLATE_HEIGHT,
            MEASURE,
            ABOVE_PLATE,
            HIGH_OVERHANG,
            p(
                "gables",
                "Numbers of the gable sides, with semicolons",
                "Nummern der Giebelseiten, mit Semikolon getrennt",
                ParamKind::Text,
                Fallback::Optional,
            ),
            p(
                "gable_walls",
                "The walls at the gables",
                "Die Wände an den Giebeln",
                ParamKind::Choice(&GABLE_WALLS),
                Fallback::Text("roof"),
            ),
            DETAILS,
            NAME,
            LANGUAGE,
            crate::roof_rules::TRIMMER,
            PRESET,
        ],
    ),
    OPENING,
    DORMER,
    spec(
        "roof.edit",
        t("roofdata", "dachdaten"),
        t("Change roof", "Dach ändern"),
        t(
            "Changes pitch, heights, overhangs, outline or name of a roof; whatever is not given stays. With a side, only that one changes: it can become a gable or eaves, or get a break. The timbers and the walls that end at the roof follow, but what was changed on them by hand stays.",
            "Ändert Neigung, Höhen, Überstände, Umriss oder Namen eines Daches; was nicht angegeben ist, bleibt. Mit einer Seite ändert sich nur diese: Sie kann Giebel oder Traufe werden oder einen Knick bekommen. Die Hölzer und die Wände, die am Dach enden, folgen, von Hand Geändertes bleibt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_ROOF,
            angle("pitch", "Pitch", "Dachneigung"),
            // `eaves=` and `traufe=` are the measure there, as in `roof.create`, not the place of the break. No other
            // label begins with „Überstand“, so that this word alone means the same.
            length(
                "overhang",
                "Overhang at the eaves",
                "Überstand an der Traufe",
            ),
            length("verge", "Overhang at the gables", "Giebelüberstand"),
            HIGH_OVERHANG,
            length("height", "Height", "Höhe"),
            MEASURE,
            ABOVE_PLATE,
            p(
                "at",
                "Only the side at this point",
                "Nur die Seite an diesem Punkt",
                ParamKind::Point,
                Fallback::Optional,
            ),
            one_of("kind", "This side is", "Diese Seite ist", &KINDS),
            length(
                "break_height",
                "Height of the break (above the eaves)",
                "Höhe des Knicks (über der Traufe)",
            ),
            angle(
                "break_pitch",
                "Pitch above the break",
                "Neigung über dem Knick",
            ),
            flag("straight", "Without a break", "Ohne Knick"),
            rectangle::ROOF_LENGTH,
            rectangle::ROOF_WIDTH,
            rectangle::END,
            OUTLINE,
            flag(
                "from_walls",
                "Take outline and heights from the walls",
                "Umriss und Höhen von den Wänden nehmen",
            ),
            one_of(
                "gable_walls",
                "The walls at the gables",
                "Die Wände an den Giebeln",
                &GABLE_WALLS,
            ),
            DETAILS,
            NAME,
            LANGUAGE,
            count("side", "Number of the side", "Nummer der Seite"),
            ROOFS,
        ],
    ),
    FRAME,
    LAYERS,
    JOIN,
    spec(
        "roof.delete",
        t("removeroof", "dachweg"),
        t("Delete roof", "Dach löschen"),
        t(
            "Deletes a roof with all its timbers.",
            "Löscht ein Dach mit allen Hölzern.",
        ),
        CommandGroup::Edit,
        None,
        &[OF_ROOF, ROOFS],
    ),
    LIST,
];

/// The roofs among the constructions.
pub(crate) fn roofs_of(plans: &Plans) -> impl Iterator<Item = &RoofPlan> {
    plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Roof(roof) => Some(roof.as_ref()),
        _ => None,
    })
}

/// Lets `change` work on every roof and brings the name of the construction in line.
pub(crate) fn change_roofs(
    plans: &mut Plans,
    mut change: impl FnMut(&mut RoofPlan) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    for planned in plans.values_mut() {
        if let Recipe::Roof(roof) = &mut planned.recipe {
            change(roof)?;
            planned.name = roof.title(roof.language);
        }
    }
    Ok(())
}

pub(crate) fn unknown_roof(number: u32) -> CommandError {
    bad(
        "roof",
        format!("there is no roof {number}"),
        format!("Es gibt kein Dach {number}"),
    )
}

pub(crate) fn nothing_to_change(name: &str) -> CommandError {
    bad(
        name,
        "give at least one thing to change",
        "Es fehlt, was sich ändern soll, zum Beispiel die Neigung",
    )
}

pub(crate) fn corners_of(house: &[HouseSide]) -> Vec<DVec2> {
    house.iter().map(|side| side.corner).collect()
}

/// The lowest and the highest place in both directions.
fn extent(corners: &[DVec2]) -> (DVec2, DVec2) {
    let start = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
    corners
        .iter()
        .fold(start, |(low, high), c| (low.min(*c), high.max(*c)))
}

/// The outline of the house a roof goes on: around the walls that are meant, if those close a ring,
/// or around the set they belong to. Without any, around the only house of the drawing; of several
/// storeys the uppermost counts. `present` is the outline of a roof or floor that looks for its house,
/// and `level` the height of the wall tops that a floor lies on, so that it stays in its storey.
pub(crate) fn house(
    plans: &Plans,
    meant: &BTreeSet<WallId>,
    present: Option<&[DVec2]>,
    level: Option<f64>,
) -> Result<Vec<HouseSide>, CommandError> {
    let sets = plans_of(plans).map(|(_, plan)| &plan.set);
    let sets: Vec<_> = sets
        .filter(|set| meant.is_empty() || set.walls.iter().any(|wall| meant.contains(&wall.id)))
        .collect();
    if sets.is_empty() {
        return Err(bad(
            "outline",
            "give the corners of the outline, or draw walls first",
            "Es fehlen die Ecken des Umrisses; ohne sie braucht es Wände in der Zeichnung",
        ));
    }
    let tolerance = sets
        .iter()
        .fold(0.0, |most: f64, set| most.max(set.junction_tolerance));
    let present_wall = |wall: &&Wall| plans.building.present("wall", wall.id.0);
    let chosen = sets.iter().flat_map(|set| &set.walls).filter(present_wall);
    let chosen: Vec<&Wall> = chosen.filter(|wall| meant.contains(&wall.id)).collect();
    // The walls of several storeys do not make one house together.
    let foot = chosen.iter().fold(f64::MIN, |foot, w| foot.max(w.base));
    let is_one_storey = chosen.iter().all(|w| w.base + w.height > foot);
    if is_one_storey && let Ok(house) = around(&chosen, tolerance) {
        return Ok(house);
    }
    let mut problem = NoHouse::Open;
    let mut houses: Vec<Vec<HouseSide>> = Vec::new();
    for set in sets {
        let walls: Vec<&Wall> = set.walls.iter().filter(present_wall).collect();
        match around(&walls, tolerance) {
            Ok(house) => houses.push(house),
            Err(NoHouse::Several) => problem = NoHouse::Several,
            Err(NoHouse::Open) => {}
        }
    }
    if let Some(present) = present {
        let (low, high) = extent(present);
        houses.retain(|house| {
            let (from, to) = extent(&corners_of(house));
            from.cmplt(high).all() && low.cmplt(to).all()
        });
    }
    let top = |house: &[HouseSide]| house.iter().fold(f64::MIN, |top, side| top.max(side.top));
    if let Some(level) = level {
        let away = |house: &[HouseSide]| (top(house) - level).abs();
        let nearest = houses.iter().map(|house| away(house));
        let nearest = nearest.fold(f64::MAX, f64::min);
        houses.retain(|house| away(house) <= nearest + 0.5);
    }
    let covers = |a: &[HouseSide], b: &[HouseSide]| {
        let (ring, other) = (corners_of(a), corners_of(b));
        ring == other || other.iter().any(|corner| inside(&ring, *corner))
    };
    let over = |a: &[HouseSide], b: &[HouseSide]| top(a) > top(b) && (covers(a, b) || covers(b, a));
    let highest: Vec<&Vec<HouseSide>> = houses
        .iter()
        .filter(|house| !houses.iter().any(|other| over(other, house)))
        .collect();
    match (highest.as_slice(), problem) {
        ([house], _) => Ok((*house).clone()),
        ([], NoHouse::Open) => Err(bad(
            "elements",
            "the walls do not close a ring; choose walls that meet all around, or give the corners of the outline",
            "Die Wände schließen keinen Umriss; nötig sind Wände, die rundum aneinanderstoßen, oder die Ecken des Umrisses",
        )),
        _ => Err(bad(
            "elements",
            "there are several houses; choose the walls of one of them",
            "Es gibt mehrere Häuser; bitte die Wände eines davon wählen",
        )),
    }
}

/// An outline with the height that is known of each side.
type Outline = (Vec<DVec2>, Vec<Option<Level>>);

fn on_the_top_storey() -> Message {
    Message::new(
        "Another storey stands on the chosen walls, so the roof lies on the top one.",
        "Auf den gewählten Wänden steht noch ein Geschoss, deshalb liegt das Dach auf dem obersten.",
    )
}

fn runs_through() -> Message {
    Message::new(
        "Another storey stands on these walls, and the roof runs into it. With no walls chosen, `roof` goes on the top one.",
        "Auf diesen Wänden steht noch ein Geschoss, das Dach stößt hinein. Ohne gewählte Wände kommt „dach“ auf das oberste.",
    )
}

fn on_walls(house: Vec<HouseSide>) -> Outline {
    let sides = house.into_iter();
    sides
        .map(|side| (side.corner, Some(Level::Wall(side.top))))
        .unzip()
}

/// The corners a person gave; the first one again at the end closes the line and is no corner.
pub(crate) fn drawn_corners(points: &[DVec3]) -> Vec<DVec2> {
    let mut corners: Vec<DVec2> = points.iter().map(|point| point.truncate()).collect();
    while corners.len() > 1
        && corners
            .first()
            .zip(corners.last())
            .is_some_and(|(a, b)| a.distance(*b) < 0.01)
    {
        corners.pop();
    }
    corners
}

/// The height that a number means.
fn level(measure: Option<&str>, height: f64) -> Level {
    match measure {
        Some("rafter") => Level::Rafter(height),
        _ => Level::Plate(height),
    }
}

/// The material a person gave, in one line.
pub(crate) fn material(args: &Args) -> Result<Option<&str>, CommandError> {
    let material = args.text("material").map(str::trim);
    if material.is_none_or(is_word) {
        return Ok(material);
    }
    Err(bad(
        "material",
        format!("may have up to {MAX_WORD} characters in one line"),
        format!("Das Material darf bis zu {MAX_WORD} Zeichen in einer Zeile haben"),
    ))
}

/// The language of the names in all roofs, set if one is given; without a roof that of the walls.
fn language(plans: &mut Plans, args: &Args) -> Result<Language, CommandError> {
    let wanted = args.language();
    if let Some(wanted) = wanted {
        change_roofs(plans, |roof| {
            roof.language = wanted;
            Ok(())
        })?;
    }
    let present = roofs_of(plans).next().map(|roof| roof.language);
    let language = wanted.or(present).or_else(|| naming::present(plans));
    Ok(language.unwrap_or_default())
}

/// Lets the walls under a roof end at it: those at the gables as the parameters say, or else up to the
/// roof, the others level. `before` is the roof as it was; where a side is what it was, its walls stay as
/// they are, unless they are spoken of, or the outline comes from walls that are new here.
fn set_walls(
    plans: &mut Plans,
    number: u32,
    before: Option<&RoofPlan>,
    args: &Args,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let Some(roof) = roofs_of(plans).find(|roof| roof.number == number).cloned() else {
        return Ok(());
    };
    let wanted = args.choice("gable_walls");
    let from_walls = args.flag("from_walls") == Some(true);
    let mut endings = endings(plans, &roof, before, wanted, from_walls);
    let mut kept = Vec::new();
    endings.retain(|&wall, ending| {
        let fit =
            plans.building.mark("wall", wall).is_none() && plans.building.present("roof", number);
        if !fit
            && *ending != Ending::Level
            && gables::link_of(plans, wall).is_none_or(|l| l.roof != number || l.level)
        {
            kept.push(wall);
        }
        fit
    });
    if !kept.is_empty() {
        notes.push(gables::not_fitted(number, &kept));
    }
    let refused = gables::attach(plans, number, &endings);
    notes.extend(refused.map_err(CommandError::Refused)?);
    let raised = endings.keys().filter(|wall| {
        let link = gables::link_of(plans, **wall);
        link.is_some_and(|link| link.roof == number && !link.level)
    });
    let raised: Vec<u32> = raised.copied().collect();
    if !raised.is_empty() {
        let (en, de) = gables::listed(&raised);
        notes.push(Message::new(
            format!("Runs up to the roof: {en}"),
            format!("Reicht bis unter das Dach: {de}"),
        ));
    }
    // Sides that are where and what they were have been spoken of.
    let is_new = |side: &RoofSide| {
        let level = side.gable && wanted == Some("level");
        !level && (args.given("outline") || from_walls || is_another(before, side))
    };
    notes.extend(beside_edges(plans, &roof, is_new, &endings));
    Ok(())
}

/// Whether a side is new or was no gable before, or is none any more.
fn is_another(before: Option<&RoofPlan>, side: &RoofSide) -> bool {
    let was = before.and_then(|roof| roof.sides.iter().find(|other| other.id == side.id));
    was.is_none_or(|was| was.gable != side.gable)
}

/// How the walls under the sides of a roof are to end, see [`set_walls`].
pub(crate) fn endings(
    plans: &Plans,
    roof: &RoofPlan,
    before: Option<&RoofPlan>,
    wanted: Option<&str>,
    from_walls: bool,
) -> BTreeMap<u32, Ending> {
    let mut endings = BTreeMap::new();
    for (index, side) in roof.sides.iter().enumerate() {
        let mut walls = gables::walls_at(roof, plans, index);
        if !is_another(before, side) && !(side.gable && wanted.is_some()) {
            if !from_walls {
                continue;
            }
            walls.retain(|wall| gables::link_of(plans, *wall).is_none());
        }
        let ending = match wanted {
            _ if !side.gable => Ending::Level,
            Some("level") => Ending::Level,
            _ => Ending::Roof {
                level_plate: Some(wanted == Some("plate")),
            },
        };
        endings.extend(walls.into_iter().map(|wall| (wall, ending)));
    }
    endings
}

/// Lays a roof on the walls that are there.
pub(crate) fn lay_on_walls(roof: &mut RoofPlan, plans: &Plans) -> Result<(), CommandError> {
    let house = house(plans, &BTreeSet::new(), Some(&roof.corners), None)?;
    let (corners, levels) = on_walls(on_floors(plans, roof.rules.plate, house));
    roof.set_outline(corners, levels);
    Ok(())
}

/// The same quantities for the command answer and the optional table.
pub(crate) fn answer(
    roofs: &[&RoofPlan],
    session: Option<&Session>,
    mut row: impl FnMut(&RoofPlan, &Roof, Option<&Sums>),
) -> Result<Value, CommandError> {
    let constructions = session.map(|s| &s.history.state().constructions);
    let mut actual = session
        .map(|s| LayerParts::of(s.history.state(), roofs))
        .unwrap_or_default();
    let mut lengths = None;
    let mut all = Vec::with_capacity(roofs.len());
    for plan in roofs {
        let roof = plan.roof().map_err(CommandError::Refused)?;
        let mut value = Map::new();
        value.insert("roof".into(), json!(plan.number));
        value.extend(plan.measures(&roof, true));
        let home = constructions.and_then(|all| {
            all.iter()
                .find(|c| matches!(&c.recipe, Recipe::Roof(own) if own.number == plan.number))
        });
        let mut sums = plan
            .layer_sums(home.zip(session.map(|s| s.history.state())), &mut actual)
            .map_err(CommandError::Refused)?;
        if let (Some(sums), Some((home, session))) = (&mut sums, home.zip(session)) {
            sums.count_battens(plan, &roof, home, session, &mut lengths, &actual);
        }
        row(plan, &roof, sums.as_ref());
        for (name, sums) in sums.iter().flat_map(|sums| sums.view(plan)) {
            value.insert(name.into(), sums);
        }
        all.push(Value::Object(value));
    }
    Ok(match all.len() {
        1 => all.remove(0),
        _ => json!({ "roofs": all }),
    })
}

fn deep_birdsmouth(roof: &RoofPlan, side: &RoofSide) -> Option<f64> {
    let height = roof.rules.rafter.height;
    let depth = height - roof.above_plate(side.pitch);
    (roof.timbers && !side.gable && depth > height / 2.0 + 0.05).then_some(depth)
}

/// One example is enough when several sides or roofs cross the limit in one command.
fn new_deep_birdsmouth(roof: &RoofPlan, before: Option<&RoofPlan>) -> Option<Message> {
    let depth = roof.sides.iter().find_map(|side| {
        let depth = deep_birdsmouth(roof, side)?;
        let was_deep = before.is_some_and(|old| {
            old.sides
                .iter()
                .any(|was| was.id == side.id && deep_birdsmouth(old, was).is_some())
        });
        (!was_deep).then_some(depth)
    })?;
    let say = |language| [depth, roof.rules.rafter.height].map(|value| mm(value, language));
    let ([deep, high], [tief, hoch]) = (say(Language::English), say(Language::German));
    Some(Message::new(
        format!(
            "The birdsmouths are {deep} mm deep and take more than half of the rafters, which are {high} mm high. Check whether that holds."
        ),
        format!(
            "Die Kerven sind {tief} mm tief und nehmen mehr als die Hälfte der {hoch} mm hohen Sparren weg. Prüfe, ob das hält."
        ),
    ))
}

impl Session {
    /// The roofs a command means: the one with the number, those of the elements, or the only one.
    pub(crate) fn meant_roofs(
        &self,
        args: &Args,
        or_only: bool,
    ) -> Result<BTreeSet<u32>, CommandError> {
        let foreign = Message::new(
            "None of the elements belongs to a roof.",
            "Keines der Hölzer gehört zu einem Dach.",
        );
        self.meant_units(args, "roof", or_only, unknown_roof, foreign)
    }

    fn roof_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let pitch = need(args.number("pitch"), "pitch")?;
        let usual = self.usual.roofs.clone();
        // What the command has for itself is that of the program, not of the user.
        let said = |name| args.number(name).filter(|_| args.given(name));
        let overhang = said("overhang").unwrap_or(usual.overhang);
        let verge = said("verge").unwrap_or(usual.verge);
        let shape = need(args.choice("shape"), "shape")?;
        let name = name(args)?.unwrap_or_default();
        let measure = args.choice("measure");
        let points = args.points("outline");
        let walls = match points {
            Some(_) => BTreeSet::new(),
            None => self.chosen_walls(args)?,
        };
        let before = self.history.state().constructions.plans();
        let mut wanted = self.wanted_group(args, language_after(&before, args), true)?;
        let is_open = !args.given("details");
        let is_silent = |group: &Group| is_open && group.roof_joint(None).is_none();
        // The group that is chosen for new walls need not say anything about roofs.
        if wanted.group().is_some_and(is_silent) {
            wanted = Wanted::Same;
        }
        let mut notes = Vec::new();
        let mut made = None;
        let mut is_below = false;
        let is_chosen = shape != "gable"
            || args
                .text("gables")
                .is_some_and(|text| !text.trim().is_empty());
        let title = Message::new("Make roof", "Dach erzeugen");
        let outcome = self.edit_plans_with(title, &wanted, None, |plans| {
            let language = language(plans, args)?;
            let mut rules = usual.frame();
            set_rules(&mut rules, args)?;
            set_above_plate(&mut rules, args)?;
            let (corners, mut levels) = match points {
                // Points may be set at the height of the plate.
                Some(points) => {
                    let height = points.first().map_or(0.0, |point| point.z);
                    let is_level = points.iter().all(|point| (point.z - height).abs() < 0.01);
                    let known = (is_level && height != 0.0).then(|| level(measure, height));
                    let corners = drawn_corners(points);
                    let levels = vec![known; corners.len()];
                    (corners, levels)
                }
                None => {
                    let house = house(plans, &walls, None, None)?;
                    let house = match upper_storey(plans, &house) {
                        // The walls below are what is left of a choice made for something else.
                        Some(Upper::Same(upper)) if !args.given("elements") => {
                            notes.push(on_the_top_storey());
                            upper
                        }
                        Some(_) => {
                            notes.push(runs_through());
                            is_below = true;
                            house
                        }
                        None => house,
                    };
                    on_walls(on_floors(plans, rules.plate, house))
                }
            };
            if let Some(height) = args.number("height") {
                levels.fill(Some(level(measure, height)));
            }
            let gables = gables(args, shape, &corners, &levels)?;
            let mut sides = Vec::with_capacity(corners.len());
            for ((id, level), gable) in (1..).zip(levels).zip(gables) {
                let level = level.ok_or_else(|| {
                    bad(
                        "height",
                        "say how high the top of the wall plate lies",
                        "Es fehlt die Höhe der Oberkante der Fußpfette",
                    )
                })?;
                sides.push(RoofSide {
                    id,
                    gable,
                    level,
                    pitch,
                    overhang,
                    verge,
                    bend: None,
                });
            }
            let mut plan = RoofPlan {
                number: plans.next_number("roof", roofs_of(plans).map(|roof| roof.number)),
                name,
                storey: String::new(),
                language,
                next_side: next_number(sides.iter().map(|side| side.id)),
                corners,
                sides,
                openings: Vec::new(),
                dormers: Vec::new(),
                joins: Vec::new(),
                covered: Vec::new(),
                blocked_ties: Vec::new(),
                deleted_timbers: BTreeSet::new(),
                rules,
                layers: RoofLayers::default(),
                division: RoofDivision::default(),
                material: "C24".to_owned(),
                densities: Densities::default(),
                u_value: None,
                mass: None,
                timbers: true,
            };
            plan.in_order();
            let bearing = crate::walls::walls_of(plans).filter(|w| {
                w.cross.foot.is_some()
                    && (walls.is_empty() || walls.contains(&w.id))
                    && crate::stacking::passes(&plan.corners, w.start, w.end)
            });
            notes.extend(crate::storeys::unequal_tops(bearing));
            set_high_overhang(&mut plan, args)?;
            check_above_plate(&plan, args)?;
            notes.extend(new_deep_birdsmouth(&plan, None));
            notes.extend(plan.regroup(&wanted));
            let answer = answer(&[&plan], None, |_, _, _| {})?;
            if !is_chosen {
                notes.extend(hips(&plan, plans));
            }
            let own = plans.next_id();
            let name = plan.title(language);
            let number = plan.number;
            let recipe = Recipe::Roof(Box::new(plan));
            plans.insert(own, Planned { name, recipe });
            set_walls(plans, number, None, args, &mut notes)?;
            made = Some(number);
            Ok(answer)
        });
        let mut outcome = outcome?;
        outcome.notes.append(&mut notes);
        // Of a storey that stands on the walls the note is there already.
        if !is_below {
            let plans = self.history.state().constructions.plans();
            let mut walls = reaching_in(&plans);
            walls.retain(|(roof, _)| Some(*roof) == made);
            outcome.notes.extend(roof_walls::told(&plans, &walls));
        }
        Ok(outcome)
    }

    /// Changes the roofs that are meant as one undo step. `change` also gets the walls and roofs as
    /// they were.
    pub(crate) fn edit_roofs(
        &mut self,
        title: Message,
        meant: &BTreeSet<u32>,
        args: &Args,
        change: impl FnMut(&mut RoofPlan, &Plans) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        self.edit_roofs_with(title, &Wanted::Same, meant, args, false, change)
    }

    /// The same, and the group of details that they use goes into the drawing.
    pub(crate) fn edit_roofs_with(
        &mut self,
        title: Message,
        wanted: &Wanted,
        meant: &BTreeSet<u32>,
        args: &Args,
        lay: bool,
        mut change: impl FnMut(&mut RoofPlan, &Plans) -> Result<(), CommandError>,
    ) -> Result<Outcome, CommandError> {
        let mut notes = Vec::new();
        let outcome = self.edit_plans_with(title, wanted, lay.then_some(meant), |plans| {
            language(plans, args)?;
            let before = plans.clone();
            change_roofs(plans, |roof| {
                if meant.contains(&roof.number) {
                    change(roof, &before)?;
                }
                Ok(())
            })?;
            for number in meant {
                let mut before = roofs_of(&before);
                let before = before.find(|roof| roof.number == *number);
                set_walls(plans, *number, before, args, &mut notes)?;
            }
            Ok(crate::roof_plan::ties::requested(meant))
        });
        let mut outcome = outcome?;
        outcome.notes.append(&mut notes);
        // As they are now, after they have followed what is around them.
        let constructions = &self.history.state().constructions;
        let plans = constructions.plans();
        let changed = roofs_of(&plans).filter(|roof| meant.contains(&roof.number));
        let mut value = answer(&changed.collect::<Vec<_>>(), Some(self), |_, _, sums| {
            if let Some(sums) = sums.filter(|sums| !sums.left.is_empty()) {
                let pieces = sums.left.join(", ");
                outcome.notes.push(Message::new(
                    format!("Loose pieces of split battens left beside their row: {pieces}."),
                    format!(
                        "Lose Stücke geteilter Latten neben ihrer Reihe zurückgeblieben: {pieces}."
                    ),
                ));
            }
        })?;
        crate::roof_plan::ties::report(&mut value, &outcome.value);
        outcome.value = value;
        Ok(outcome)
    }

    fn roof_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let before: Through = reaching_in(&self.history.state().constructions.plans());
        let mut outcome = self.roof_edited(args)?;
        let plans = self.history.state().constructions.plans();
        let mut walls = reaching_in(&plans);
        walls.retain(|wall| !before.contains(wall));
        outcome.notes.extend(roof_walls::told(&plans, &walls));
        Ok(outcome)
    }

    fn roof_edited(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_roofs(args, true)?;
        let about = ["elements", "roof", "side", "at"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(nothing_to_change("pitch"));
        }
        // These cannot be the same for several roofs.
        let of_one = ["name", "outline", "from_walls", "side", "at"];
        if let Some(name) = of_one
            .iter()
            .find(|name| args.given(name) && meant.len() > 1)
        {
            return Err(bad(
                name,
                "can only be given for one roof",
                "Das geht nur für ein einzelnes Dach",
            ));
        }
        let name = name(args)?;
        let before = self.history.state().constructions.plans();
        let wanted = self.wanted_group(args, language_after(&before, args), false)?;
        let was_in = divided(&self.history.state().constructions);
        let mut said = Vec::new();
        let mut deep = None;
        let title = Message::new("Change roof", "Dach ändern");
        let outcome = self.edit_roofs_with(title, &wanted, &meant, args, false, |roof, plans| {
            let before = roof.clone();
            said.extend(roof.regroup(&wanted));
            if let Some(name) = &name {
                roof.name.clone_from(name);
            }
            if let Some(points) = args.points("outline") {
                let corners = drawn_corners(points);
                let levels = vec![None; corners.len()];
                roof.set_outline(corners, levels);
            }
            let lengthways = roof.lengthways();
            if let Some(corners) = rectangle::resized(args, &roof.corners, lengthways)? {
                let holds = |corners: Vec<DVec2>| {
                    let mut roof = roof.clone();
                    let levels = vec![None; corners.len()];
                    roof.set_outline(corners, levels);
                    roof.has_rafters()
                };
                let timbers = rectangle::RAFTERS;
                rectangle::check_room(args, &roof.corners, lengthways, timbers, holds)?;
                said.extend(rectangle::left_below(plans, &roof.corners, &corners));
                let levels = vec![None; corners.len()];
                roof.set_outline(corners, levels);
            } else if args.flag("from_walls") == Some(true) && !args.given("outline") {
                lay_on_walls(roof, plans)?;
            }
            set_above_plate(&mut roof.rules, args)?;
            let one = chosen_side(roof, args)?;
            change_sides(roof, one, args)?;
            said.extend(not_the_break(roof, one, args));
            set_high_overhang(roof, args)?;
            check_above_plate(roof, args)?;
            if deep.is_none() {
                deep = new_deep_birdsmouth(roof, Some(&before));
            }
            said.extend(roof.let_dormers_follow(&before));
            Ok(())
        });
        let mut outcome = outcome?;
        outcome.notes.append(&mut said);
        if args.given("details") {
            let now = divided(&self.history.state().constructions);
            outcome.notes.extend(say_in_one(&was_in, &now));
        }
        outcome.notes.extend(deep);
        Ok(outcome)
    }

    fn roof_frame(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_roofs(args, true)?;
        let about = ["elements", "roof", "preset"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(nothing_to_change("spacing"));
        }
        let material = material(args)?;
        let title = Message::new("Timbers of the roof", "Hölzer des Daches");
        let mut deep = None;
        let mut missing = Vec::new();
        let mut outcome = self.edit_roofs(title, &meant, args, |roof, plans| {
            if let Some(material) = material {
                material.clone_into(&mut roof.material);
            }
            if let Some(timbers) = args.flag("timbers") {
                roof.timbers = timbers;
            }
            let between = |rules: &frato_roof::FramingRules| match rules.collar_ties?.layout {
                frato_roof::TieLayout::New(frato_roof::TieKind::Between { joint, .. }) => {
                    Some(joint)
                }
                _ => None,
            };
            let old = between(&roof.rules);
            set_rules(&mut roof.rules, args)?;
            roof.check_ceiling().map_err(CommandError::Refused)?;
            if old.is_none()
                && !args.given("tie_joint")
                && roof.rules.trimmer_joint == Some(frato_roof::TrimmerJoint::Hanger)
                && between(&roof.rules) == Some(frato_roof::TieJoint::Screws)
            {
                missing.push(Message::new(
                    "Collar ties meet the rafters at a slope: screws instead of hangers.",
                    "Kehlbalken treffen schräg auf die Sparren: Schrauben statt Balkenschuhen.",
                ));
            }
            if !roof
                .rules
                .collar_ties
                .is_some_and(frato_roof::CollarTies::is_new)
            {
                roof.blocked_ties.clear();
            }
            // Asking again for the same purlin need not change the recipe at all.
            if args.choice("ridge") == Some("purlin") {
                let whole = roof.whole().map_err(CommandError::Refused)?;
                missing.extend(roof.missing_ridge_purlin(&whole));
            }
            if deep.is_none() {
                let before = roofs_of(plans).find(|before| before.number == roof.number);
                deep = new_deep_birdsmouth(roof, before);
            }
            Ok(())
        })?;
        outcome.notes.extend(deep);
        for note in missing {
            if !outcome.notes.contains(&note) {
                outcome.notes.push(note);
            }
        }
        Ok(outcome)
    }

    fn roof_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_roofs(args, false)?;
        self.edit_plans(Message::new("Delete roof", "Dach löschen"), |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Roof(roof) => !meant.contains(&roof.number),
                _ => true,
            });
            Ok(json!({ "roofs": meant }))
        })
    }
}

/// Which sides are gables: those that are named, or those that make the shape.
fn gables(
    args: &Args,
    shape: &str,
    corners: &[DVec2],
    levels: &[Option<Level>],
) -> Result<Vec<bool>, CommandError> {
    let count = corners.len();
    if let Some(text) = args.text("gables").filter(|text| !text.trim().is_empty()) {
        let mut out = vec![false; count];
        for item in items(text) {
            let number = item.parse::<usize>().ok().filter(|number| *number > 0);
            let slot = number.and_then(|number| out.get_mut(number - 1));
            *slot.ok_or_else(|| {
                bad(
                    "gables",
                    format!("write the numbers of sides from 1 to {count}, for example `2; 4`"),
                    format!(
                        "Hier stehen Nummern von Seiten zwischen 1 und {count}, zum Beispiel „2; 4“"
                    ),
                )
            })? = true;
        }
        return Ok(out);
    }
    Ok(match shape {
        "hip" => vec![false; count],
        "shed" => {
            // It rises from its longest side; of equal ones the first.
            let nexts = corners.iter().cycle().skip(1);
            let lengths = corners.iter().zip(nexts).map(|(a, b)| a.distance(*b));
            let mut longest = (0, 0.0);
            for (index, length) in lengths.enumerate() {
                if length > longest.1 + 0.01 {
                    longest = (index, length);
                }
            }
            (0..count).map(|index| index != longest.0).collect()
        }
        _ => {
            let mut corners = corners.to_vec();
            let mut order: Vec<usize> = (0..count).collect();
            anticlockwise(&mut corners, &mut order);
            let level = |side: usize| levels.get(*order.get(side)?).copied().flatten();
            let is_level = |corner: usize| {
                let before = level((corner + count.max(1) - 1) % count.max(1));
                before
                    .zip(level(corner))
                    .is_none_or(|(one, other)| one.goes_on(other))
            };
            let ends = wing_ends(&corners, is_level);
            let ends: BTreeSet<usize> = order
                .into_iter()
                .zip(ends)
                .filter_map(|(index, is_end)| is_end.then_some(index))
                .collect();
            (0..count).map(|index| ends.contains(&index)).collect()
        }
    })
}

/// Tells at which corners a roof with gables got a hip, as nobody chose that: two eaves meet at an outer corner. With
/// it comes what makes a gable of the shorter side, if the roof can have one there. A slight bend in a side is none.
fn hips(plan: &RoofPlan, plans: &Plans) -> Option<Message> {
    let mut corners = plan.corners.clone();
    let mut order: Vec<usize> = (0..corners.len()).collect();
    anticlockwise(&mut corners, &mut order);
    let count = corners.len().max(1);
    let at = |index: usize| corners.get(index % count).copied().unwrap_or_default();
    let run = |index: usize| at(index + 1) - at(index);
    let place = |index: usize| order.get(index % count).copied();
    let side = |index: usize| plan.sides.get(place(index)?);
    let is_hip = |index: usize| {
        let (before, after) = (run(index + count - 1), run(index));
        let sides = side(index + count - 1).zip(side(index));
        let is_level = sides.is_none_or(|(one, other)| one.level.goes_on(other.level));
        before.perp_dot(after) > least_turn(is_level) * before.length() * after.length()
            && [index + count - 1, index]
                .iter()
                .all(|index| side(*index).is_some_and(|side| !side.gable))
    };
    let hips: Vec<usize> = (0..count).filter(|index| is_hip(*index)).collect();
    // Two gables do not meet, so that of the side beyond may have to go.
    let with = |changes: &[(usize, bool)]| {
        let mut trial = plan.clone();
        let mut lines = Vec::new();
        for (index, gable) in changes {
            let own = trial.sides.get_mut(place(*index)?)?;
            own.gable = *gable;
            lines.push((own.id, *gable));
        }
        trial.roof().is_ok().then_some(lines)
    };
    let way = hips.first().and_then(|hip| {
        let (before, after) = (hip + count - 1, *hip);
        let mut both = [(before, before + count - 1), (after, after + 1)];
        both.sort_by(|(a, _), (b, _)| run(*a).length().total_cmp(&run(*b).length()));
        let mut both = both.into_iter();
        both.find_map(|(own, beyond)| {
            if side(beyond).is_some_and(|side| side.gable) {
                with(&[(beyond, false), (own, true)])
            } else {
                with(&[(own, true)])
            }
        })
    });
    let named = |language: Language| {
        let title = |index: usize| {
            let walls = place(index).map(|place| gables::walls_at(plan, plans, place));
            let walls = walls.unwrap_or_default().into_iter().filter_map(|wall| {
                let mut homes = plans_of(plans).map(|(_, plan)| plan);
                let home = homes.find(|home| home.wall(wall).is_some())?;
                Some(home.wall_name(wall, language))
            });
            let walls = walls.collect::<Vec<_>>().join(", ");
            let id = side(index).map_or(0, |side| side.id);
            let name = format!("{} {id}", t("side", "Seite").get(language));
            if walls.is_empty() {
                name
            } else {
                format!("{name} ({walls})")
            }
        };
        let and = t("and", "und").get(language);
        let corners = hips
            .iter()
            .map(|hip| format!("{} {and} {}", title(hip + count - 1), title(*hip)));
        corners.collect::<Vec<_>>().join("; ")
    };
    if hips.is_empty() {
        return None;
    }
    let mut text = Message::new(
        format!(
            "Not only gables: where two eaves meet at an outer corner there is a hip, here between {}.",
            named(Language::English)
        ),
        format!(
            "Nicht nur Giebel: Wo zwei Traufen an einer Außenecke zusammentreffen, entsteht ein Walm, hier zwischen {}.",
            named(Language::German)
        ),
    );
    if let Some(way) = way {
        let number = plan.number;
        let lost = way.iter().find(|(_, gable)| !gable).map(|(id, _)| id);
        let lost_en = lost.map(|id| format!("; the gable at side {id} becomes a hip"));
        let lost_de = lost.map(|id| format!("; der Giebel an Seite {id} wird dabei zum Walm"));
        let lines = |[command, side, art]: [&str; 3],
                     [of_gable, of_eaves]: [&str; 2],
                     [open, close]: [&str; 2],
                     then: &str| {
            let lines = way.iter().map(|(id, gable)| {
                let kind = if *gable { of_gable } else { of_eaves };
                format!("{open}{command}={number} {side}={id} {art}={kind}{close}")
            });
            lines.collect::<Vec<_>>().join(then)
        };
        text.en += &format!(
            " For a gable there: {}{}.",
            lines(
                ["roofdata roof", "side", "kind"],
                ["gable", "eaves"],
                ["`", "`"],
                ", then "
            ),
            lost_en.unwrap_or_default()
        );
        text.de += &format!(
            " Für einen Giebel dort: {}{}.",
            lines(
                ["dachdaten dach", "seite", "art"],
                ["giebel", "traufe"],
                ["„", "“"],
                ", danach "
            ),
            lost_de.unwrap_or_default()
        );
    }
    Some(text)
}

/// The place in the outline of the side that the parameters name; none if they name none.
pub(crate) fn chosen_side(roof: &RoofPlan, args: &Args) -> Result<Option<usize>, CommandError> {
    let Some(number) = args.count("side") else {
        let point = args.vector("at");
        return Ok(point.and_then(|point| roof.side_near(point.truncate())));
    };
    let mut sides = roof.sides.iter();
    let found = sides.position(|side| u32::try_from(number) == Ok(side.id));
    found.map(Some).ok_or_else(|| {
        let known: Vec<String> = roof.sides.iter().map(|side| side.id.to_string()).collect();
        let known = known.join(", ");
        bad(
            "side",
            format!("there is no side {number}; there are: {known}"),
            format!("Es gibt keine Seite {number}; vorhanden: {known}"),
        )
    })
}

/// Sets how far the roof reaches over the sides it rises to and ends at.
fn set_high_overhang(roof: &mut RoofPlan, args: &Args) -> Result<(), CommandError> {
    let Some(overhang) = args.number("high_overhang") else {
        return Ok(());
    };
    let high = roof.high_sides().map_err(CommandError::Refused)?;
    if high.is_empty() {
        return Err(bad(
            "high_overhang",
            "the overhang on the high side needs a shed roof with a level edge at the top",
            "Der Überstand an der hohen Seite braucht ein Pultdach mit einer waagerechten Kante oben",
        ));
    }
    for (index, side) in roof.sides.iter_mut().enumerate() {
        if high.contains(&index) {
            side.verge = overhang;
        }
    }
    Ok(())
}

/// Until version 0.2.0 `eaves=` and `traufe=` set the height of the break. Says so where a roof has one and only the
/// overhang was given. The pitch of the break beside it does not count: who named that meant the break most likely.
fn not_the_break(roof: &RoofPlan, one: Option<usize>, args: &Args) -> Option<Message> {
    if !args.given("overhang") || args.given("break_height") {
        return None;
    }
    let mut sides = roof.sides.iter().enumerate();
    let has_break = sides.any(|(index, side)| {
        one.is_none_or(|one| one == index) && !side.gable && side.bend.is_some()
    });
    has_break.then(|| {
        Message::new(
            "This is the overhang at the eaves; the break stays where it is, and `break_height=` sets it.",
            "Das ist der Überstand an der Traufe; der Knick bleibt, wo er ist, und „knickhöhe=“ setzt ihn.",
        )
    })
}

/// Changes the values of one side, or of all.
fn change_sides(roof: &mut RoofPlan, one: Option<usize>, args: &Args) -> Result<(), CommandError> {
    if args.given("kind") && one.is_none() {
        return Err(bad(
            "at",
            "say which side becomes a gable or eaves",
            "Es fehlt, welche Seite Giebel oder Traufe wird",
        ));
    }
    let before = roof.clone();
    for (index, side) in roof.sides.iter_mut().enumerate() {
        if one.is_some_and(|one| one != index) {
            continue;
        }
        let was = side.clone();
        if let Some(kind) = args.choice("kind") {
            side.gable = kind == "gable";
        }
        let of_surface = ["pitch", "break_height", "break_pitch"];
        let of_surface = of_surface.iter().find(|name| args.given(name));
        if let Some(name) = of_surface.filter(|_| one.is_some() && side.gable) {
            return Err(bad(
                name,
                format!(
                    "side {} is a gable and has no pitch; make it eaves first",
                    side.id
                ),
                format!(
                    "Seite {} ist ein Giebel und hat keine Neigung; sie muss zuerst Traufe werden",
                    side.id
                ),
            ));
        }
        if let Some(pitch) = args.number("pitch") {
            side.pitch = pitch;
        }
        if let Some(overhang) = args.number("overhang") {
            // Of a side that is meant by itself it is the overhang it has.
            if one.is_some() && side.gable {
                side.verge = overhang;
            } else {
                side.overhang = overhang;
            }
        }
        if let Some(verge) = args.number("verge") {
            side.verge = verge;
        }
        side.level = match (args.number("height"), args.choice("measure"), side.level) {
            (Some(height), None, Level::Rafter(_)) => Level::Rafter(height),
            (Some(height), measure, _) => level(measure, height),
            // The height it had, said in another way: before it gets another pitch.
            (None, Some("rafter"), _) => Level::Rafter(before.rafter_top(&was)),
            (None, Some(_), Level::Rafter(_)) => Level::Plate(before.plate_top(&was)),
            (None, _, now) => now,
        };
        if args.flag("straight") == Some(true) {
            side.bend = None;
        } else if args.given("break_height") || args.given("break_pitch") {
            let height = args.number("break_height").or(side.bend.map(|b| b.above));
            let pitch = args.number("break_pitch").or(side.bend.map(|b| b.pitch));
            let (Some(above), Some(pitch)) = (height, pitch) else {
                let missing = if height.is_none() {
                    "break_height"
                } else {
                    "break_pitch"
                };
                return Err(bad(
                    missing,
                    "a break needs a height and the pitch above it",
                    "Ein Knick braucht eine Höhe und die Neigung darüber",
                ));
            };
            side.bend = Some(Bend { above, pitch });
        }
    }
    Ok(())
}
