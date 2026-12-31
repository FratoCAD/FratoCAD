//! The commands for timber-framed walls. Each stays one: these commands change its values, and `constructions.rs` lets its
//! timbers follow. Specification: `docs/specs/timber-frame-wall.md`.

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec,
};
use frato_geom::DVec2;
use serde_json::{Value, json};

use crate::commands::{not_available, nothing_selected};
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::modules::Module;
use crate::naming;
use crate::params::{Args, bad, need};
use crate::recipe::{Planned, Plans, Recipe};
use crate::roofs::material;
use crate::session::Session;
use crate::specs::{PRESET, TENON_WAYS_FROM_ABOVE, choice, p, spec, t, tenon_direction};
use crate::storey_names;
use crate::timberwall_plan::{
    Braces, Crosses, Gap, Infill, ROOM, Rails, Side, Spot, TimberwallPlan, both, line_of, no_side,
    turned_in,
};
use crate::timberwall_rules::{
    BRACE_GAP, BRACE_WIDTH, CORNER_WIDTH, PINS, PLATE_HEIGHT, POST_SPACING, POST_WIDTH,
    RAIL_HEIGHT, RAIL_SPACING, SILL_HEIGHT, TENON, TENON_THICKNESS, THICKNESS, TIMBERWALL_RULES,
};
use crate::usual::Usual;
use crate::walls::{
    LANGUAGE, MEASURES, NAME, count, flag, length, name, near_edge, next_number, one_of,
};

const HEIGHT: f64 = 2500.0;
/// How far a point may lie from the wall in plan and still mean it, in mm.
const NEAR: f64 = 1_000.0;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "timberwall.create" => session.timberwall_create(args),
        "timberwall.edit" => session.timberwall_edit(args),
        "timberwall.opening" => session.timberwall_opening(args),
        "timberwall.delete" => session.timberwall_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        if id == "timberwall.create" {
            return Ok(());
        }
        let all = &session.history.state().constructions;
        let count = all.count(|own| matches!(own, Recipe::Timberwall(_)));
        if count == 0 {
            return Err(not_available(
                "There is no timber-framed wall yet.",
                "Es gibt noch keine Fachwerkwand.",
            ));
        }
        let of_selection = id == "timberwall.delete" || count > 1;
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

const INSIDES: [Choice; 2] = [
    choice("left", "Left of the line", "Links der Linie"),
    choice("right", "Right of the line", "Rechts der Linie"),
];
const BRACED: [Choice; 3] = [
    choice(
        "ends",
        "In the outer bays of each side",
        "In den äußeren Feldern jeder Seite",
    ),
    choice(
        "all",
        "In all bays without an opening",
        "In allen Feldern ohne Öffnung",
    ),
    choice("none", "None", "Keine"),
];
const KINDS: [Choice; 2] = [
    choice("brace", "From sill to plate", "Von Schwelle bis Rähm"),
    choice(
        "cross",
        "Crossed below the windows",
        "Gekreuzt unter den Fenstern",
    ),
];
const BRACE_JOINTS: [Choice; 2] = [
    choice("tenon", "Tenon", "Zapfen"),
    choice("step", "Step joint", "Versatz"),
];
const DOOR_SILLS: [Choice; 2] = [
    choice("cut", "Ends beside the door", "Endet neben der Tür"),
    choice(
        "through",
        "Runs through below the door",
        "Läuft unter der Tür durch",
    ),
];
const OPENINGS: [Choice; 2] = [
    choice("window", "Window", "Fenster"),
    choice("door", "Door", "Tür"),
];

const fn text(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

const OF_WALL: ParamSpec = p(
    "elements",
    "Timbers of the wall",
    "Hölzer der Fachwerkwand",
    ParamKind::Elements,
    Fallback::Optional,
);
const TIMBERWALL: ParamSpec = count(
    "timberwall",
    "Number of the timber-framed wall",
    "Nummer der Fachwerkwand",
);
const POINTS: ParamSpec = p(
    "points",
    "Line over the outer face, with corners of 90 degrees",
    "Linie der Außenseite, mit Ecken von 90 Grad",
    ParamKind::Points,
    Fallback::Optional,
);
const CLOSED: ParamSpec = flag("closed", "Closed all around", "Ringsum geschlossen");
const INSIDE: ParamSpec = one_of("inside", "The wall lies", "Die Wand liegt", &INSIDES);
const TALL: ParamSpec = length(
    "height",
    "Height with sill and plate",
    "Höhe mit Schwelle und Rähm",
);
const TO_FLOOR: ParamSpec = count(
    "to_floor",
    "Up to the underside of the floor with this number",
    "Bis unter die Decke mit dieser Nummer",
);
const BASE: ParamSpec = length("base", "Height of the foot", "Fußhöhe");
const ON_FLOOR: ParamSpec = count(
    "on_floor",
    "Stands on the floor with this number",
    "Steht auf der Decke mit dieser Nummer",
);
const POSTS: ParamSpec = text(
    "posts",
    "Middles of the posts from the left end of the side, such as 1200/2300 (`even`: spread evenly)",
    "Mitten der Stiele vom linken Ende der Seite, etwa 1200/2300 („gleich“: gleichmäßig)",
);
const RAILS: ParamSpec = count("rails", "Rows of rails", "Riegelreihen");
const RAIL_HEIGHTS: ParamSpec = text(
    "rail_heights",
    "Upper edges of the rails above the foot, such as 900/1700 (`none`: no rails, `even`: spread evenly)",
    "Oberkanten der Riegel über dem Fuß, etwa 900/1700 („keine“: ohne Riegel, „gleich“: gleichmäßig)",
);
const BRACES: ParamSpec = one_of("braces", "Braces", "Streben", &BRACED);
const KIND: ParamSpec = one_of("kind", "Kind of braces", "Art der Streben", &KINDS);
const FIELDS: ParamSpec = text(
    "fields",
    "Only in the bays with these numbers, such as 2/5",
    "Nur in den Feldern mit diesen Nummern, etwa 2/5",
);
const BRACE_JOINT: ParamSpec = one_of(
    "brace_joint",
    "Joint of the braces",
    "Verbindung der Streben",
    &BRACE_JOINTS,
);
const TENON_DIRECTION: ParamSpec = one_of(
    "tenon_direction",
    "Tenon direction (of the braces)",
    "Zapfenrichtung (der Streben)",
    &TENON_WAYS_FROM_ABOVE,
);
const DOOR_SILL: ParamSpec = one_of(
    "door_sill",
    "Sill at doors",
    "Schwelle an Türen",
    &DOOR_SILLS,
);
const LONGEST: ParamSpec = length(
    "longest",
    "Longest timber; longer sills and plates are spliced",
    "Längstes Holz; längere Schwellen und Rähme werden gestoßen",
);
const INFILL: ParamSpec = text(
    "infill",
    "Material in the fields (`none`: empty)",
    "Material in den Gefachen („ohne“: leer)",
);
const INFILL_THICKNESS: ParamSpec = length(
    "infill_thickness",
    "Thickness of the infill",
    "Dicke der Ausfachung",
);
const INFILL_INSET: ParamSpec = length(
    "infill_inset",
    "Infill behind the outer face",
    "Rücksprung der Ausfachung",
);
const MATERIAL: ParamSpec = text("material", "Material", "Material");

static SPECS: &[CommandSpec] = &[
    spec(
        "timberwall.create",
        t("timberframe", "fachwerk"),
        t("Timber-framed wall", "Fachwerkwand"),
        t(
            "Draws a timber-framed wall along a line on its outer face, with corners of 90 degrees: sill, posts, rails, braces and plate with their tenons, laps and wooden pegs. It stays one wall: when a value or an opening changes, its timbers follow. The sections are usual ones and no proof of strength.",
            "Zeichnet eine Fachwerkwand entlang einer Linie auf ihrer Außenseite, mit Ecken von 90 Grad: Schwelle, Stiele, Riegel, Streben und Rähm mit Zapfen, Blättern und Holznägeln. Sie bleibt eine Wand: Ändert sich ein Wert oder eine Öffnung, folgen die Hölzer. Die Querschnitte sind übliche Maße und kein statischer Nachweis.",
        ),
        CommandGroup::Create,
        None,
        &[
            POINTS,
            CLOSED,
            INSIDE,
            TALL,
            TO_FLOOR,
            BASE,
            ON_FLOOR,
            POST_SPACING.param(),
            POSTS,
            RAILS,
            RAIL_HEIGHTS,
            RAIL_SPACING.param(),
            BRACES,
            KIND,
            FIELDS,
            BRACE_JOINT,
            DOOR_SILL,
            THICKNESS.param(),
            SILL_HEIGHT.param(),
            PLATE_HEIGHT.param(),
            POST_WIDTH.param(),
            CORNER_WIDTH.param(),
            RAIL_HEIGHT.param(),
            BRACE_WIDTH.param(),
            BRACE_GAP.param(),
            TENON.param(),
            TENON_THICKNESS.param(),
            TENON_DIRECTION,
            PINS.param(),
            LONGEST,
            INFILL,
            INFILL_THICKNESS,
            INFILL_INSET,
            MATERIAL,
            NAME,
            storey_names::STOREY,
            LANGUAGE,
            PRESET,
        ],
    ),
    spec(
        "timberwall.edit",
        t("timberframedata", "fachwerkdaten"),
        t("Change timber-framed wall", "Fachwerkwand ändern"),
        t(
            "Changes the height, the posts, rails, braces, sections or joints of a timber-framed wall, or the length of one of its sides; whatever is not given stays. The timbers follow, but what was changed on them by hand stays. The sections are usual ones and no proof of strength.",
            "Ändert Höhe, Stiele, Riegel, Streben, Querschnitte oder Verbindungen einer Fachwerkwand oder die Länge einer ihrer Seiten; was nicht angegeben ist, bleibt. Die Hölzer folgen, von Hand Geändertes bleibt. Die Querschnitte sind übliche Maße und kein statischer Nachweis.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_WALL,
            TALL,
            TO_FLOOR,
            BASE,
            ON_FLOOR,
            POST_SPACING.param(),
            count("side", "Side of the wall", "Seite der Wand"),
            length("length", "Length of this side", "Länge dieser Seite"),
            POSTS,
            RAILS,
            RAIL_HEIGHTS,
            RAIL_SPACING.param(),
            BRACES,
            KIND,
            FIELDS,
            BRACE_JOINT,
            DOOR_SILL,
            THICKNESS.param(),
            SILL_HEIGHT.param(),
            PLATE_HEIGHT.param(),
            POST_WIDTH.param(),
            CORNER_WIDTH.param(),
            RAIL_HEIGHT.param(),
            BRACE_WIDTH.param(),
            BRACE_GAP.param(),
            TENON.param(),
            TENON_THICKNESS.param(),
            TENON_DIRECTION,
            PINS.param(),
            LONGEST,
            INFILL,
            INFILL_THICKNESS,
            INFILL_INSET,
            MATERIAL,
            TIMBERWALL,
            POINTS,
            CLOSED,
            INSIDE,
            NAME,
            LANGUAGE,
        ],
    ),
    spec(
        "timberwall.opening",
        t("timberframeopening", "fachwerköffnung"),
        t("Opening in the timber frame", "Öffnung im Fachwerk"),
        t(
            "Makes an opening for a window or a door in a timber-framed wall, with posts beside it and rails above and below. With the number of an opening, changes or removes that one. Usual sizes: window 1200 by 1200 on a sill at 900, door 885 by 2005.",
            "Macht eine Öffnung für ein Fenster oder eine Tür in eine Fachwerkwand, mit Stielen daneben und Riegeln darüber und darunter. Mit der Nummer einer Öffnung ändert oder entfernt der Befehl diese. Übliche Maße: Fenster 1200 mal 1200 mit Brüstung 900, Tür 885 mal 2005.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "at",
                "Place on the outer face",
                "Stelle an der Außenseite",
                ParamKind::Point,
                Fallback::Optional,
            ),
            one_of("kind", "Kind", "Art", &OPENINGS),
            length("width", "Width", "Breite"),
            length("height", "Height", "Höhe"),
            length("sill", "Height above the floor", "Brüstungshöhe"),
            one_of(
                "measure",
                "The place is that of the",
                "Die Stelle meint die",
                &MEASURES,
            ),
            length(
                "position",
                "Distance from the left end of the side, seen from outside",
                "Abstand vom linken Ende der Seite, von außen gesehen",
            ),
            count("side", "Side of the wall", "Seite der Wand"),
            count("opening", "Number of the opening", "Nummer der Öffnung"),
            flag("remove", "Remove the opening", "Öffnung entfernen"),
            TIMBERWALL,
            p(
                "elements",
                "Timbers of the wall",
                "Hölzer der Fachwerkwand",
                ParamKind::Elements,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "timberwall.delete",
        t("removetimberframe", "fachwerkweg"),
        t("Delete timber-framed wall", "Fachwerkwand löschen"),
        t(
            "Deletes a timber-framed wall with all its timbers.",
            "Löscht eine Fachwerkwand mit allen Hölzern.",
        ),
        CommandGroup::Edit,
        None,
        &[OF_WALL, TIMBERWALL],
    ),
];

/// The timber-framed walls among the constructions.
pub(crate) fn timberwalls_of(plans: &Plans) -> impl Iterator<Item = &TimberwallPlan> {
    plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Timberwall(wall) => Some(wall.as_ref()),
        _ => None,
    })
}

fn timberwalls_mut(plans: &mut Plans) -> impl Iterator<Item = &mut TimberwallPlan> {
    plans
        .values_mut()
        .filter_map(|plan| match &mut plan.recipe {
            Recipe::Timberwall(wall) => Some(wall.as_mut()),
            _ => None,
        })
}

fn unknown_timberwall(number: u32) -> CommandError {
    bad(
        "timberwall",
        format!("there is no timber-framed wall {number}"),
        format!("Es gibt keine Fachwerkwand {number}"),
    )
}

/// The language of the names in all timber-framed walls, set if one is given; without one that of the other constructions.
fn language(plans: &mut Plans, args: &Args) -> Language {
    let wanted = args.language();
    if let Some(wanted) = wanted {
        timberwalls_mut(plans).for_each(|wall| wall.language = wanted);
    }
    let present = timberwalls_of(plans).next().map(|wall| wall.language);
    let language = wanted.or(present).or_else(|| naming::present(plans));
    language.unwrap_or_default()
}

/// A list of numbers such as `900/1700`, also with spaces or semicolons between them.
fn numbers(name: &str, text: &str) -> Result<Vec<f64>, CommandError> {
    let words =
        text.split(|letter: char| letter.is_whitespace() || matches!(letter, '/' | ';' | '+'));
    let words = words.filter(|word| !word.is_empty());
    let all: Option<Vec<f64>> = words
        .take(1_000)
        .map(|word| {
            word.replace(',', ".")
                .parse()
                .ok()
                .filter(|own: &f64| own.is_finite())
        })
        .collect();
    all.filter(|all| !all.is_empty()).ok_or_else(|| {
        bad(
            name,
            "must be numbers with a slash between them, such as 900/1700",
            "Hier stehen Zahlen mit einem Schrägstrich dazwischen, etwa 900/1700",
        )
    })
}

fn is_one_of(text: &str, words: &[&str]) -> bool {
    let text = text.trim().to_lowercase();
    words.contains(&text.as_str())
}

const EVEN: [&str; 3] = ["even", "gleich", "gleichmäßig"];
const NONE: [&str; 5] = ["none", "keine", "kein", "ohne", "no"];

fn one_of_two(name: &str, en: &str, de: &str) -> CommandError {
    bad(
        name,
        format!("give {en}, not both"),
        format!("Es geht nur eines von beiden: {de}"),
    )
}

/// Compare with the drawn ends, not the order used to build a right-hand wall.
fn retraced(wall: &TimberwallPlan, line: &[DVec2]) -> bool {
    let ([a, .., b], [c, .., d]) = (wall.points.as_slice(), line) else {
        return false;
    };
    let (a, b) = if wall.backward { (b, a) } else { (a, b) };
    c.distance_squared(*b) < c.distance_squared(*a)
        && d.distance_squared(*a) < d.distance_squared(*b)
}

/// The line, if one is given, and the side of it on which the wall lies.
fn set_line(wall: &mut TimberwallPlan, args: &Args) -> Result<(), CommandError> {
    let right = args.choice("inside").map(|inside| inside == "right");
    let mut closed = args.flag("closed");
    if let Some(points) = args.points("points") {
        let points: Vec<DVec2> = points.iter().map(|point| point.truncate()).collect();
        let (mut line, ring) =
            line_of(&points, closed.unwrap_or(wall.closed)).map_err(CommandError::Refused)?;
        let back = retraced(wall, &line);
        if wall.backward && !wall.closed && !ring && !back && line.len() != wall.points.len() {
            // New legs at the drawn end precede the old legs in the built order.
            let shift = line.len() as i32 - wall.points.len() as i32;
            let moved = |side: u32| side.saturating_add_signed(shift);
            for gap in &mut wall.openings {
                gap.side = moved(gap.side);
            }
            wall.posts = std::mem::take(&mut wall.posts)
                .into_iter()
                .map(|(side, posts)| (moved(side), posts))
                .collect();
            let shift_spots = |spots: &mut Vec<Spot>| {
                for spot in spots {
                    spot.side = moved(spot.side);
                }
            };
            if let Braces::At(spots) = &mut wall.braces {
                shift_spots(spots);
            }
            if let Crosses::At(spots) = &mut wall.crosses {
                shift_spots(spots);
            }
        }
        wall.backward = if !wall.points.is_empty() && (!ring || back) {
            wall.backward ^ back
        } else {
            right
                .filter(|_| !ring)
                .unwrap_or_else(|| turned_in(line.clone(), ring) != line)
        };
        if wall.backward {
            line.reverse();
        }
        wall.points = line;
        closed = Some(ring);
    }
    if let Some(closed) = closed.filter(|closed| *closed != wall.closed) {
        let (line, _) = line_of(&wall.points, closed).map_err(CommandError::Refused)?;
        if closed && turned_in(line.clone(), true) != line {
            wall.turned_over().map_err(CommandError::Refused)?;
        }
        let (line, closed) = line_of(&wall.points, closed).map_err(CommandError::Refused)?;
        wall.points = line;
        wall.closed = closed;
    }
    if right.is_some_and(|right| right != wall.backward) {
        if wall.closed {
            return Err(bad(
                "inside",
                "a closed wall always has its inside within the line",
                "Bei einer geschlossenen Wand liegt innen immer innerhalb der Linie",
            ));
        }
        wall.turned_over().map_err(CommandError::Refused)?;
    }
    Ok(())
}

/// Gives one side another length. What follows on it goes along; in a closed wall only the next side does.
fn set_length(wall: &mut TimberwallPlan, side: u32, length: f64) -> Result<(), CommandError> {
    let sides = wall.sides().map_err(CommandError::Refused)?;
    let own = sides.iter().find(|own| own.number == side);
    let own = own.ok_or_else(|| CommandError::Refused(no_side(side, sides.len())))?;
    let by = own.along * (length - wall.length_of(own));
    let (at, count) = (side as usize, wall.points.len());
    // In a closed wall the side after the next takes what this one gets.
    let other = sides.get((at + 1) % count).filter(|_| wall.closed);
    if let Some(other) = other {
        let left = wall.length_of(other) - other.along.dot(by);
        if left < 2.0 * wall.rules.corner_width + ROOM {
            let ([en, de], [is, ist]) = (both(length), both(left));
            let along = other.number;
            return Err(CommandError::Refused(Message::new(
                format!(
                    "Side {side} cannot be {en} mm long by itself: side {along} changes along with it and would be left with {is} mm. Give side {along} another length first."
                ),
                format!(
                    "Seite {side} kann nicht allein {de} mm lang werden: Seite {along} ändert sich mit und hätte dann {ist} mm. Gib zuerst Seite {along} eine andere Länge."
                ),
            )));
        }
    }
    for (index, point) in wall.points.iter_mut().enumerate() {
        let follows = if wall.closed {
            index == at % count || index == (at + 1) % count
        } else {
            index >= at
        };
        if follows {
            *point += by;
        }
    }
    Ok(())
}

/// The side that the parameters name, or the only one.
fn side_of(wall: &TimberwallPlan, args: &Args) -> Result<Option<Side>, CommandError> {
    let sides = wall.sides().map_err(CommandError::Refused)?;
    let Some(number) = args.count("side") else {
        return Ok(sides.first().filter(|_| sides.len() == 1).copied());
    };
    let number = u32::try_from(number).unwrap_or(u32::MAX);
    let found = sides.iter().find(|side| side.number == number);
    found
        .copied()
        .map(Some)
        .ok_or_else(|| CommandError::Refused(no_side(number, sides.len())))
}

fn needs_side() -> CommandError {
    bad(
        "side",
        "this wall has several sides, give the number of one: they count from left to right, seen from outside",
        "Diese Wand hat mehrere Seiten, es fehlt die Nummer: Sie zählen von außen gesehen von links nach rechts",
    )
}

/// Posts, rails, braces, sections and joints, as far as they are given.
fn set_values(wall: &mut TimberwallPlan, args: &Args) -> Result<(), CommandError> {
    for rule in &TIMBERWALL_RULES {
        if let Some(value) = args.number(rule.name) {
            wall.rules.set(rule.name, value);
        }
    }
    if let Some(material) = material(args)? {
        material.clone_into(&mut wall.rules.material);
    }
    if let Some(text) = args.text("posts") {
        let side = side_of(wall, args)?.ok_or_else(needs_side)?.number;
        if is_one_of(text, &EVEN) {
            wall.posts.remove(&side);
        } else {
            let posts = if is_one_of(text, &NONE) {
                Vec::new()
            } else {
                numbers("posts", text)?
            };
            wall.posts.insert(side, posts);
        }
    } else if args.given("post_spacing") {
        // Another distance spreads them evenly again.
        match args.count("side").and_then(|side| u32::try_from(side).ok()) {
            Some(side) => drop(wall.posts.remove(&side)),
            None => wall.posts.clear(),
        }
    }
    match (args.count("rails"), args.text("rail_heights")) {
        (Some(_), Some(_)) => {
            let (en, de) = (
                "the number or the heights of the rails",
                "Anzahl oder Höhen der Riegel",
            );
            return Err(one_of_two("rails", en, de));
        }
        (Some(rows), None) => wall.rails = Rails::Rows(u32::try_from(rows).unwrap_or(u32::MAX)),
        (None, Some(text)) if is_one_of(text, &EVEN) => wall.rails = Rails::Spaced,
        (None, Some(text)) if is_one_of(text, &NONE) => wall.rails = Rails::At(Vec::new()),
        (None, Some(text)) => wall.rails = Rails::At(numbers("rail_heights", text)?),
        (None, None) if args.given("rail_spacing") => wall.rails = Rails::Spaced,
        (None, None) => {}
    }
    if let Some(way) = args.choice("tenon_direction") {
        wall.rules.tenon_direction = tenon_direction(way);
    }
    if let Some(joint) = args.choice("brace_joint") {
        wall.stepped = joint == "step";
    }
    if let Some(sill) = args.choice("door_sill") {
        wall.sill_through = sill == "through";
    }
    if let Some(longest) = args.number("longest") {
        wall.longest = Some(longest);
    }
    if let Some(text) = args.text("infill").map(str::trim) {
        wall.infill = if text.is_empty() || is_one_of(text, &NONE) {
            None
        } else {
            let old = wall.infill.take();
            Some(Infill {
                material: text.to_owned(),
                thickness: old.as_ref().and_then(|old| old.thickness),
                inset: old.map_or(0.0, |old| old.inset),
            })
        };
    }
    let sizes = [args.number("infill_thickness"), args.number("infill_inset")];
    if sizes != [None, None] {
        let Some(infill) = &mut wall.infill else {
            return Err(bad(
                "infill",
                "is missing: give the material in the fields",
                "Es fehlt, woraus die Ausfachung ist, zum Beispiel „gefach=Lehmstein“",
            ));
        };
        infill.inset = sizes[1].unwrap_or(infill.inset);
        infill.thickness = sizes[0].or(infill.thickness);
    }
    Ok(())
}

/// Which bays have braces. They are kept by their place, so this comes after everything that moves posts.
fn set_braces(wall: &mut TimberwallPlan, args: &Args) -> Result<(), CommandError> {
    let is_cross = args.choice("kind") == Some("cross");
    if let Some(text) = args.text("fields") {
        if args.given("braces") {
            let (en, de) = ("`braces` or `fields`", "„braces“ oder „fields“");
            return Err(one_of_two("fields", en, de));
        }
        let mut spots: Vec<Spot> = Vec::new();
        for number in numbers("fields", text)? {
            spots.push(
                wall.spot_of(number as usize)
                    .map_err(CommandError::Refused)?,
            );
        }
        if is_cross {
            wall.crosses = Crosses::At(spots);
        } else {
            wall.braces = Braces::At(spots);
        }
        return Ok(());
    }
    let wanted = args.choice("braces");
    if is_cross {
        wall.crosses = if wanted == Some("none") {
            Crosses::None
        } else {
            Crosses::All
        };
        return Ok(());
    }
    match wanted {
        Some("ends") => wall.braces = Braces::Ends,
        Some("all") => wall.braces = Braces::All,
        // Without a kind it means all of them.
        Some(_) => {
            wall.braces = Braces::None;
            if !args.given("kind") {
                wall.crosses = Crosses::None;
            }
        }
        None => {}
    }
    Ok(())
}

/// The numbers of the walls with their measures.
fn answer(walls: &[&TimberwallPlan]) -> Result<Value, CommandError> {
    let mut all = Vec::with_capacity(walls.len());
    for wall in walls {
        let mut value = wall.measures().map_err(CommandError::Refused)?;
        value.insert("timberwall".into(), json!(wall.number));
        all.push(Value::Object(value));
    }
    Ok(match all.len() {
        1 => all.remove(0),
        _ => json!({ "timberwalls": all }),
    })
}

fn beyond(value: f64, end: f64) -> f64 {
    (-value).max(value - end).max(0.0)
}

/// Distance to the wall in plan, its nearest side and the station from that side's left end.
fn face_at(wall: &TimberwallPlan, at: DVec2) -> Result<(f64, u32, f64), CommandError> {
    let sides = wall.sides().map_err(CommandError::Refused)?;
    let near = sides.iter().map(|side| {
        let way = at - side.origin;
        let x = way.dot(side.along) - side.lead;
        let y = way.dot(side.along.perp());
        let beside = beyond(x, wall.length_of(side));
        (
            beside.hypot(beyond(y, wall.rules.thickness)),
            side.number,
            x,
        )
    });
    near.min_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(far, _, _)| *far <= NEAR)
        .ok_or_else(|| {
            bad(
                "at",
                "there is no timber-framed wall at this place",
                "An dieser Stelle ist keine Fachwerkwand",
            )
        })
}

/// The place of an opening that the parameters name: the side and the distance to its near edge.
fn place(
    wall: &TimberwallPlan,
    args: &Args,
    old: Option<&Gap>,
    width: f64,
) -> Result<(u32, f64), CommandError> {
    let missing = || {
        bad(
            "position",
            "is missing: point at the outer face, or give the distance from the left end of the side",
            "Es fehlt die Stelle: Auf die Außenseite zeigen oder den Abstand vom linken Ende der Seite angeben",
        )
    };
    if let Some(at) = args.vector("at") {
        if args.given("position") {
            let (en, de) = ("a point or the distance", "Punkt oder Abstand");
            return Err(one_of_two("at", en, de));
        }
        let (_, side, x) = face_at(wall, at.truncate())?;
        return Ok((side, near_edge(args, (x * 1000.0).round() / 1000.0, width)));
    }
    let side = match (args.given("side"), old) {
        (false, Some(old)) => old.side,
        _ => side_of(wall, args)?.ok_or_else(needs_side)?.number,
    };
    let position = match (args.number("position"), old) {
        (Some(position), _) => position,
        // A wider one grows from its near edge, or as the measure says.
        (None, Some(old)) => match args.choice("measure") {
            Some("middle") => old.position + old.width / 2.0,
            Some("end") => old.position + old.width,
            _ => old.position,
        },
        (None, None) => return Err(missing()),
    };
    Ok((side, near_edge(args, position, width)))
}

fn beyond_left() -> CommandError {
    bad(
        "position",
        "the opening would begin before the left end of the side",
        "Die Öffnung begänne vor dem linken Ende der Seite",
    )
}

fn change_opening(wall: &mut TimberwallPlan, args: &Args) -> Result<Value, CommandError> {
    let kind = args.choice("kind");
    let Some(number) = args.count("opening") else {
        if args.flag("remove") == Some(true) {
            return Err(bad(
                "opening",
                "say which opening is to be removed",
                "Es fehlt, welche Öffnung entfernt werden soll",
            ));
        }
        let (width, height, sill) = match kind {
            Some("door") => (885.0, 2005.0, 0.0),
            _ => (1200.0, 1200.0, 900.0),
        };
        let width = args.number("width").unwrap_or(width);
        let (side, position) = place(wall, args, None, width)?;
        if position < 0.0 {
            return Err(beyond_left());
        }
        let number = next_number(wall.openings.iter().map(|gap| gap.number));
        wall.openings.push(Gap {
            number,
            side,
            position,
            width,
            height: args.number("height").unwrap_or(height),
            sill: args.number("sill").unwrap_or(sill),
        });
        return Ok(json!(number));
    };
    let number = u32::try_from(number).unwrap_or(u32::MAX);
    let found = wall.openings.iter().position(|gap| gap.number == number);
    let old = found.map(|at| wall.openings.remove(at)).ok_or_else(|| {
        bad(
            "opening",
            format!("there is no opening {number} in this wall"),
            format!("Es gibt keine Öffnung {number} in dieser Wand"),
        )
    })?;
    if args.flag("remove") == Some(true) {
        return Ok(json!(number));
    }
    let changes = ["at", "kind", "width", "height", "sill", "position", "side"];
    if !changes.iter().any(|name| args.given(name)) {
        return Err(bad(
            "width",
            "give at least one thing to change",
            "Es fehlt etwas zum Ändern",
        ));
    }
    let width = args.number("width").unwrap_or(old.width);
    let (side, position) = place(wall, args, Some(&old), width)?;
    if position < 0.0 {
        return Err(beyond_left());
    }
    let sill = match kind {
        Some("door") => 0.0,
        Some("window") if old.sill == 0.0 => 900.0,
        _ => old.sill,
    };
    wall.openings.push(Gap {
        number,
        side,
        position,
        width,
        height: args.number("height").unwrap_or(old.height),
        sill: args.number("sill").unwrap_or(sill),
    });
    wall.openings.sort_by_key(|gap| gap.number);
    Ok(json!(number))
}

impl Session {
    /// The walls a command means: the one with the number, those of the elements, or the only one.
    fn meant_timberwalls(&self, args: &Args, or_only: bool) -> Result<BTreeSet<u32>, CommandError> {
        let foreign = Message::new(
            "None of the elements belongs to a timber-framed wall.",
            "Keines der Hölzer gehört zu einer Fachwerkwand.",
        );
        self.meant_units(args, "timberwall", or_only, unknown_timberwall, foreign)
    }

    /// The height that the parameters give, as a number or as the underside of a floor.
    fn timberwall_height(&self, args: &Args, base: f64) -> Result<Option<f64>, CommandError> {
        let Some(number) = args.count("to_floor") else {
            return Ok(args.number("height"));
        };
        if args.given("height") {
            let (en, de) = ("a height or a floor", "Höhe oder Decke");
            return Err(one_of_two("to_floor", en, de));
        }
        let number = u32::try_from(number).unwrap_or(u32::MAX);
        let plans = self.history.state().constructions.plans();
        let floor = floors_of(&plans).find(|floor| floor.number == number);
        let floor = floor.ok_or_else(|| {
            bad(
                "to_floor",
                format!("there is no floor {number}"),
                format!("Es gibt keine Decke {number}"),
            )
        })?;
        let height = floor.lowest(Surface::Bottom) - base;
        if height <= 0.0 {
            return Err(bad(
                "to_floor",
                format!("floor {number} does not lie above the foot of the wall"),
                format!("Decke {number} liegt nicht über dem Fuß der Wand"),
            ));
        }
        Ok(Some(height))
    }

    fn timberwall_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let points = need(args.points("points"), "points")?;
        let foot = points.first().map_or(0.0, |point| point.z);
        let base = self.base(args, false)?.unwrap_or(foot);
        let height = self.timberwall_height(args, base)?.unwrap_or(HEIGHT);
        let name = name(args)?.unwrap_or_default();
        let rules = self.usual.timberwall.clone();
        let wood = material(args)?.unwrap_or(&rules.material);
        let longest = self.longest_in_stock(wood);
        let title = Message::new("Draw timber-framed wall", "Fachwerkwand zeichnen");
        self.edit_plans(title, |plans| {
            let language = language(plans, args);
            let mut wall = TimberwallPlan {
                number: plans
                    .next_number("timberwall", timberwalls_of(plans).map(|wall| wall.number)),
                name,
                storey: storey_names::given(args, "storey")?.unwrap_or_default(),
                language,
                points: Vec::new(),
                backward: false,
                closed: false,
                base,
                height,
                posts: std::collections::BTreeMap::new(),
                rails: Rails::default(),
                braces: Braces::default(),
                crosses: Crosses::default(),
                stepped: false,
                sill_through: false,
                openings: Vec::new(),
                longest,
                infill: None,
                rules,
            };
            set_line(&mut wall, args)?;
            set_values(&mut wall, args)?;
            set_braces(&mut wall, args)?;
            let answer = answer(&[&wall])?;
            let own = plans.next_id();
            let name = wall.title(language);
            let recipe = Recipe::Timberwall(Box::new(wall));
            plans.insert(own, Planned { name, recipe });
            Ok(answer)
        })
    }

    fn timberwall_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_timberwalls(args, true)?;
        let about = ["elements", "timberwall", "side", "preset"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(bad(
                "height",
                "give at least one thing to change",
                "Es fehlt, was sich ändern soll, zum Beispiel die Höhe",
            ));
        }
        // These cannot be the same for several.
        let of_one = ["name", "points", "side", "length", "posts", "fields"];
        let several = of_one
            .iter()
            .find(|name| args.given(name) && meant.len() > 1);
        if let Some(name) = several {
            return Err(bad(
                name,
                "can only be given for one wall",
                "Das geht nur für eine einzelne Wand",
            ));
        }
        let name = name(args)?;
        let base = self.base(args, false)?;
        let plans = self.history.state().constructions.plans();
        let mut heights = std::collections::BTreeMap::new();
        let mut stock = std::collections::BTreeMap::new();
        let wood = material(args)?.filter(|_| !args.given("longest"));
        for wall in timberwalls_of(&plans).filter(|wall| meant.contains(&wall.number)) {
            let height = self.timberwall_height(args, base.unwrap_or(wall.base))?;
            heights.insert(wall.number, height);
            // The longest timber in stock is that of the new material, unless another length was given.
            if let Some(wood) = wood
                && wall.longest == self.longest_in_stock(&wall.rules.material)
            {
                stock.insert(wall.number, self.longest_in_stock(wood));
            }
        }
        let title = Message::new("Change timber-framed wall", "Fachwerkwand ändern");
        self.edit_plans_then(title, &crate::detail_use::Wanted::Same, None, |plans| {
            language(plans, args);
            for wall in timberwalls_mut(plans).filter(|wall| meant.contains(&wall.number)) {
                if let Some(name) = &name {
                    wall.name.clone_from(name);
                }
                wall.base = base.unwrap_or(wall.base);
                let height = heights.get(&wall.number).copied().flatten();
                wall.height = height.unwrap_or(wall.height);
                wall.longest = stock.get(&wall.number).copied().unwrap_or(wall.longest);
                set_line(wall, args)?;
                if let Some(length) = args.number("length") {
                    let side = side_of(wall, args)?.ok_or_else(needs_side)?;
                    set_length(wall, side.number, length)?;
                }
                set_values(wall, args)?;
                set_braces(wall, args)?;
            }
            for planned in plans.values_mut() {
                if let Recipe::Timberwall(wall) = &planned.recipe {
                    planned.name = wall.title(wall.language);
                }
            }
            let changed = timberwalls_of(plans).filter(|wall| meant.contains(&wall.number));
            answer(&changed.collect::<Vec<_>>())
        }, |doc, outcome| {
            if let Some(size) = args.number("pins").filter(|size| *size > 0.0) {
                let walls = doc.constructions.iter().filter(|own| matches!(&own.recipe, Recipe::Timberwall(wall) if meant.contains(&wall.number)));
                let ids = walls.flat_map(|own| own.joints()).collect();
                crate::pegs::fill_wall(&mut doc.model, &ids, size, outcome)?;
            }
            Ok(())
        })
    }

    fn timberwall_opening(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        // Whoever points at a wall means that one.
        let pointed = args.vector("at").filter(|_| !args.given("timberwall"));
        let pointed = pointed.and_then(|_| {
            let plans = self.history.state().constructions.plans();
            timberwalls_of(&plans)
                .filter_map(|wall| {
                    let at = args.point_at("at", wall.base)?;
                    let (distance, _, _) = face_at(wall, at.truncate()).ok()?;
                    let vertical = beyond(at.z - wall.base, wall.height);
                    Some((distance.hypot(vertical), wall.number))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, number)| number)
        });
        let meant = match pointed {
            Some(number) => BTreeSet::from([number]),
            None => self.meant_timberwalls(args, true)?,
        };
        let [number] = meant.into_iter().collect::<Vec<_>>()[..] else {
            return Err(bad(
                "timberwall",
                "the timbers belong to several walls, give one of them",
                "Die Hölzer gehören zu mehreren Fachwerkwänden, es geht nur eine",
            ));
        };
        let (en, de) = match (args.given("opening"), args.flag("remove") == Some(true)) {
            (false, _) => ("Opening in the timber frame", "Öffnung im Fachwerk"),
            (true, false) => ("Change opening", "Öffnung ändern"),
            (true, true) => ("Remove opening", "Öffnung entfernen"),
        };
        self.edit_plans(Message::new(en, de), |plans| {
            let wall = timberwalls_mut(plans).find(|wall| wall.number == number);
            let wall = wall.ok_or_else(|| unknown_timberwall(number))?;
            let opening = change_opening(wall, args)?;
            let mut value = answer(&[wall])?;
            if let Some(value) = value.as_object_mut() {
                value.insert("opening".into(), opening);
            }
            Ok(value)
        })
    }

    fn timberwall_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_timberwalls(args, false)?;
        let title = Message::new("Delete timber-framed wall", "Fachwerkwand löschen");
        self.edit_plans(title, |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Timberwall(wall) => !meant.contains(&wall.number),
                _ => true,
            });
            Ok(json!({ "timberwalls": meant }))
        })
    }
}
