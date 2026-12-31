//! The commands for carports, terrace roofs and porch roofs. Each stays one: these commands change its values, and
//! `constructions.rs` lets its parts follow. Specification: `docs/specs/canopy.md`.

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, number,
};
use frato_geom::{DVec2, DVec3};
use frato_timber::FastenerKind;
use frato_wall::{Wall, WallId};
use serde_json::{Value, json};

use crate::canopy_plan::{CanopyPlan, Fixing, Height, Rise, Stand};
use crate::canopy_rules::{
    BIRDSMOUTH, BRACE_HEIGHT, BRACE_WIDTH, CANOPY_RULES, EDGE, GAP, LEDGER_HEIGHT, LEDGER_WIDTH,
    LEG, OVERHANG, OVERHANG_BACK, OVERHANG_FRONT, POST_DEPTH, POST_SPACING, POST_WIDTH,
    PURLIN_HEIGHT, PURLIN_WIDTH, RAFTER_HEIGHT, RAFTER_WIDTH, SPACING, TENON, TENON_THICKNESS,
};
use crate::commands::{not_available, nothing_selected};
use crate::floor_walls::wall_top;
use crate::modules::Module;
use crate::naming;
use crate::params::{Args, bad, need};
use crate::recipe::{Planned, Plans, Recipe};
use crate::roofs::material;
use crate::session::Session;
use crate::specs::{PRESET, TENON_WAYS, choice, p, spec, t, tenon_direction};
use crate::storey_names;
use crate::usual::Usual;
use crate::wall_plan::inward;
use crate::walls::{LANGUAGE, NAME, WALL, count, length, name, one_of, unknown_wall, walls_of};

/// How far a ledger may be from the face of its wall and still lie on it, in mm.
const NEAR: f64 = 1.0;
/// The usual size over the outer faces of the posts, in mm. On a wall it is less deep.
const LENGTH: f64 = 6000.0;
const DEPTH: f64 = 5000.0;
const DEPTH_ON_WALL: f64 = 3500.0;
const CLEAR: f64 = 2250.0;
const PITCH: f64 = 5.0;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "canopy.create" => session.canopy_create(args),
        "canopy.edit" => session.canopy_edit(args),
        "canopy.delete" => session.canopy_delete(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| {
        if id == "canopy.create" {
            return Ok(());
        }
        let all = &session.history.state().constructions;
        let count = all.count(|own| matches!(own, Recipe::Canopy(_)));
        if count == 0 {
            return Err(not_available(
                "There is no carport and no terrace roof yet.",
                "Es gibt noch kein Carport und kein Terrassendach.",
            ));
        }
        let of_selection = id == "canopy.delete" || count > 1;
        if of_selection && selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        Ok(())
    },
};

const STANDS: [Choice; 2] = [
    choice(
        "free",
        "On two rows of posts (carport)",
        "Frei auf zwei Pfostenreihen (Carport)",
    ),
    choice(
        "wall",
        "At the house, with one row of posts",
        "Am Haus, mit einer Pfostenreihe",
    ),
];
const FIXINGS: [Choice; 3] = [
    choice("none", "Only the birdsmouths", "Nur die Kerven"),
    choice("bolt", "Bolts", "Bolzen"),
    choice("screw", "Screws", "Holzschrauben"),
];

const OF_CANOPY: ParamSpec = p(
    "elements",
    "Parts of the carport",
    "Hölzer des Carports",
    ParamKind::Elements,
    Fallback::Optional,
);
const OF_WALL: ParamSpec = p(
    "elements",
    "Wall of the house",
    "Wand des Hauses",
    ParamKind::Elements,
    Fallback::Optional,
);
const CANOPY: ParamSpec = count("canopy", "Number of the carport", "Nummer des Carports");
const STAND: ParamSpec = one_of("stand", "Stands", "Steht", &STANDS);
const START: ParamSpec = p(
    "start",
    "First corner (at the front, or on the wall)",
    "Erste Ecke (vorn, oder an der Wand)",
    ParamKind::Point,
    Fallback::Optional,
);
const TO: ParamSpec = p(
    "to",
    "Opposite corner, or the right end on the wall",
    "Ecke gegenüber, oder das rechte Ende an der Wand",
    ParamKind::Point,
    Fallback::Optional,
);
const TURNED: ParamSpec = p(
    "angle",
    "Direction of the purlins (0: along X)",
    "Richtung der Pfetten (0: längs X)",
    ParamKind::Angle,
    Fallback::Optional,
);
const LENGTH_OVER: ParamSpec = length(
    "length",
    "Length (over the posts, along the purlins)",
    "Länge (über die Pfosten, längs der Pfetten)",
);
const DEPTH_OVER: ParamSpec = length(
    "depth",
    "Depth (over the posts, or up to the wall)",
    "Tiefe (über die Pfosten, oder bis zur Wand)",
);
const HEIGHT: ParamSpec = length(
    "height",
    "Clear height under the front purlin",
    "Lichte Höhe unter der vorderen Pfette",
);
const TOP: ParamSpec = length(
    "top",
    "Upper edge of the front purlin (instead of the clear height)",
    "Oberkante der vorderen Pfette (statt der lichten Höhe)",
);
const RISES: ParamSpec = p(
    "pitch",
    "Pitch",
    "Dachneigung",
    ParamKind::Angle,
    Fallback::Optional,
);
const AT_HOUSE: ParamSpec = length(
    "at_house",
    "Upper edge of the rafters at the house (instead of the pitch)",
    "Sparrenoberkante am Haus (statt der Neigung)",
);
const POSTS: ParamSpec = count("posts", "Posts in a row", "Pfosten je Reihe");
const FIXED: ParamSpec = one_of(
    "fixing",
    "Rafters are held by",
    "Sparren befestigen mit",
    &FIXINGS,
);
const DIAMETER: ParamSpec = length(
    "diameter",
    "Diameter of the bolts or screws",
    "Durchmesser der Bolzen oder Schrauben",
);
const TENON_DIRECTION: ParamSpec = one_of(
    "tenon_direction",
    "Tenon direction (of the braces)",
    "Zapfenrichtung (der Kopfbänder)",
    &TENON_WAYS,
);
const MATERIAL: ParamSpec = p(
    "material",
    "Material",
    "Material",
    ParamKind::Text,
    Fallback::Optional,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "canopy.create",
        t("carport", "carport"),
        t(
            "Make carport or terrace roof",
            "Carport oder Terrassendach erzeugen",
        ),
        t(
            "Makes a lean-to roof on posts with purlins, braces and rafters: free on two rows of posts, or at the house with one row and a ledger flat against the wall. It takes two corners, or one with length and depth; at the house a wall or two points on it. Birdsmouths, tenons and end cuts come along. It stays one thing: when its values change, the timbers follow. The sections are usual ones and no proof of strength.",
            "Erzeugt ein Pultdach auf Pfosten mit Pfetten, Kopfbändern und Sparren: frei auf zwei Pfostenreihen, oder am Haus mit einer Reihe und einem Streichbalken an der Wand. Dazu reichen zwei Ecken, oder eine mit Länge und Tiefe; am Haus eine Wand oder zwei Punkte daran. Kerven, Zapfen und Lotschnitte sind dabei. Es bleibt ein Ganzes: Ändern sich die Werte, folgen die Hölzer. Die Querschnitte sind übliche Maße und kein statischer Nachweis.",
        ),
        CommandGroup::Create,
        None,
        &[
            // Only asked at a house, and there they come first.
            OF_WALL,
            WALL,
            START,
            TO,
            STAND,
            TURNED,
            LENGTH_OVER,
            DEPTH_OVER,
            HEIGHT,
            TOP,
            RISES,
            AT_HOUSE,
            POSTS,
            POST_SPACING.param(),
            SPACING.param(),
            OVERHANG.param(),
            OVERHANG_FRONT.param(),
            OVERHANG_BACK.param(),
            LEG.param(),
            FIXED,
            DIAMETER,
            POST_WIDTH.param(),
            POST_DEPTH.param(),
            PURLIN_WIDTH.param(),
            PURLIN_HEIGHT.param(),
            LEDGER_WIDTH.param(),
            LEDGER_HEIGHT.param(),
            RAFTER_WIDTH.param(),
            RAFTER_HEIGHT.param(),
            BRACE_WIDTH.param(),
            BRACE_HEIGHT.param(),
            EDGE.param(),
            BIRDSMOUTH.param(),
            TENON.param(),
            TENON_THICKNESS.param(),
            TENON_DIRECTION,
            GAP.param(),
            MATERIAL,
            NAME,
            storey_names::STOREY,
            LANGUAGE,
            PRESET,
        ],
    ),
    spec(
        "canopy.edit",
        t("carportdata", "carportdaten"),
        t("Change carport", "Carport ändern"),
        t(
            "Changes place, size, height, pitch, sections or distances of a carport or terrace roof; whatever is not given stays. The timbers follow, but what was changed on them by hand stays. The sections are usual ones and no proof of strength.",
            "Ändert Lage, Größe, Höhe, Neigung, Querschnitte oder Abstände eines Carports oder Terrassendachs; was nicht angegeben ist, bleibt. Die Hölzer folgen, von Hand Geändertes bleibt. Die Querschnitte sind übliche Maße und kein statischer Nachweis.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_CANOPY,
            LENGTH_OVER,
            DEPTH_OVER,
            HEIGHT,
            TOP,
            RISES,
            AT_HOUSE,
            POSTS,
            POST_SPACING.param(),
            SPACING.param(),
            OVERHANG.param(),
            OVERHANG_FRONT.param(),
            OVERHANG_BACK.param(),
            LEG.param(),
            FIXED,
            DIAMETER,
            POST_WIDTH.param(),
            POST_DEPTH.param(),
            PURLIN_WIDTH.param(),
            PURLIN_HEIGHT.param(),
            LEDGER_WIDTH.param(),
            LEDGER_HEIGHT.param(),
            RAFTER_WIDTH.param(),
            RAFTER_HEIGHT.param(),
            BRACE_WIDTH.param(),
            BRACE_HEIGHT.param(),
            EDGE.param(),
            BIRDSMOUTH.param(),
            TENON.param(),
            TENON_THICKNESS.param(),
            TENON_DIRECTION,
            GAP.param(),
            MATERIAL,
            CANOPY,
            STAND,
            START,
            TO,
            WALL,
            TURNED,
            NAME,
            LANGUAGE,
        ],
    ),
    spec(
        "canopy.delete",
        t("removecarport", "carportweg"),
        t("Delete carport", "Carport löschen"),
        t(
            "Deletes a carport or terrace roof with all its timbers.",
            "Löscht ein Carport oder Terrassendach mit allen Hölzern.",
        ),
        CommandGroup::Edit,
        None,
        &[OF_CANOPY, CANOPY],
    ),
];

/// The canopies among the constructions.
pub(crate) fn canopies_of(plans: &Plans) -> impl Iterator<Item = &CanopyPlan> {
    plans.values().filter_map(|plan| match &plan.recipe {
        Recipe::Canopy(canopy) => Some(canopy.as_ref()),
        _ => None,
    })
}

fn canopies_mut(plans: &mut Plans) -> impl Iterator<Item = &mut CanopyPlan> {
    plans
        .values_mut()
        .filter_map(|plan| match &mut plan.recipe {
            Recipe::Canopy(canopy) => Some(canopy.as_mut()),
            _ => None,
        })
}

fn unknown_canopy(number: u32) -> CommandError {
    bad(
        "canopy",
        format!("there is no carport or terrace roof {number}"),
        format!("Es gibt kein Carport oder Terrassendach {number}"),
    )
}

/// The language of the names in all canopies, set if one is given; without one that of the other constructions.
fn language(plans: &mut Plans, args: &Args) -> Language {
    let wanted = args.language();
    if let Some(wanted) = wanted {
        canopies_mut(plans).for_each(|canopy| canopy.language = wanted);
    }
    let present = canopies_of(plans).next().map(|canopy| canopy.language);
    let language = wanted.or(present).or_else(|| naming::present(plans));
    language.unwrap_or_default()
}

/// The outer face of a wall: a point of it, the way along with the house on the left, and from where to where it goes.
fn face(wall: &Wall) -> (DVec2, DVec2, f64, f64) {
    let out = inward(wall);
    let along = out.perp();
    let origin = wall.start + out * wall.thickness();
    let ends = [wall.start, wall.end].map(|end| (end - origin).dot(along));
    let [a, b] = ends;
    (origin, along, a.min(b), a.max(b))
}

/// Whether the back of the canopy lies on the outer face of the wall.
fn lies_on(canopy: &CanopyPlan, wall: &Wall) -> bool {
    let (origin, along, from, to) = face(wall);
    let own = canopy.along.normalize_or_zero();
    let ends = [canopy.start, canopy.start + own * canopy.length].map(|end| end - origin);
    let is_near = ends.iter().all(|end| end.dot(along.perp()).abs() <= NEAR);
    let [a, b] = ends.map(|end| end.dot(along));
    canopy.stand == Stand::Wall && own.dot(along) > 0.0 && is_near && a.max(from) < b.min(to)
}

/// How much of the back of a canopy the wall stands behind, across and in height: 2 all of it, 1 a part, 0 nothing.
fn behind(canopy: &CanopyPlan, wall: &Wall) -> Option<(Behind, [u8; 2])> {
    let laid = canopy.lay().ok()?;
    let (origin, along, from, to) = face(wall);
    let start = (canopy.start - origin).dot(along) - canopy.rules.overhang;
    let length = canopy.length + 2.0 * canopy.rules.overhang;
    let top = canopy.base + laid.tops.1;
    let ledger = (top - canopy.rules.ledger_height, top);
    let share = |(low, high): (f64, f64), (from, to): (f64, f64)| {
        if low >= from - NEAR && high <= to + NEAR {
            2
        } else {
            u8::from(low < to - NEAR && high > from + NEAR)
        }
    };
    let there = Behind {
        ledger,
        wall: (wall.base, wall_top(wall)),
        length,
        over: ((start + length).min(to) - start.max(from)).max(0.0),
    };
    let shares = [
        share((start, start + length), (from, to)),
        share(ledger, there.wall),
    ];
    Some((there, shares))
}

/// Where a ledger is and what stands behind it, in mm.
struct Behind {
    /// From where to where in height.
    ledger: (f64, f64),
    wall: (f64, f64),
    length: f64,
    /// So much of the length has the wall behind it.
    over: f64,
}

impl Behind {
    /// That the wall no longer stands behind the ledger as it did, in height or else in length.
    fn say(&self, canopy: &CanopyPlan, wall: u32, in_height: bool) -> Message {
        let [(en, a), (de, b)] = [Language::English, Language::German].map(|language| {
            let mm = |value: f64| number(value, 0, language);
            let numbers = if in_height {
                let all = [self.ledger.0, self.ledger.1, self.wall.0, self.wall.1];
                all.map(mm)
            } else {
                [self.length, self.over, 0.0, 0.0].map(mm)
            };
            (canopy.title(language), numbers)
        });
        if in_height {
            Message::new(
                format!(
                    "Wall {wall} no longer stands behind the whole ledger of {en}: that lies at {} to {} mm, the wall goes from {} to {} mm.",
                    a[0], a[1], a[2], a[3]
                ),
                format!(
                    "Wand {wall} steht nicht mehr ganz hinter dem Streichbalken von {de}: Er liegt auf {} bis {} mm Höhe, die Wand geht von {} bis {} mm.",
                    b[0], b[1], b[2], b[3]
                ),
            )
        } else {
            Message::new(
                format!(
                    "Wall {wall} no longer stands behind the whole ledger of {en}: that is {} mm long, the wall is behind {} mm of it.",
                    a[0], a[1]
                ),
                format!(
                    "Wand {wall} steht nicht mehr ganz hinter dem Streichbalken von {de}: Er ist {} mm lang, die Wand steht hinter {} mm davon.",
                    b[0], b[1]
                ),
            )
        }
    }
}

/// Says of each canopy that no longer lies on its wall that it does not; `before` are the recipes as they were. One that is
/// new forgets a wall that it does not lie on, as a copy beside the house.
pub(crate) fn off_the_wall(plans: &mut Plans, before: &[&Recipe], notes: &mut Vec<Message>) {
    let is_on = |canopy: &CanopyPlan, walls: &[Wall]| {
        let mut walls = walls.iter().filter(|wall| Some(wall.id.0) == canopy.wall);
        walls.next().map(|wall| lies_on(canopy, wall))
    };
    if canopies_of(plans).all(|canopy| canopy.wall.is_none()) {
        return;
    }
    let walls: Vec<Wall> = walls_of(plans).cloned().collect();
    let was = before.iter().filter_map(|recipe| match recipe {
        Recipe::Walls(plan) => Some(&plan.set.walls),
        _ => None,
    });
    let was: Vec<Wall> = was.flatten().cloned().collect();
    for canopy in canopies_mut(plans) {
        let Some(wall) = canopy.wall else { continue };
        let old = before.iter().find_map(|recipe| match recipe {
            Recipe::Canopy(old) if old.number == canopy.number => Some(old),
            _ => None,
        });
        let now = is_on(canopy, &walls);
        if now == Some(true) {
            let of = |canopy: &CanopyPlan, walls: &[Wall]| {
                behind(canopy, walls.iter().find(|own| own.id.0 == wall)?)
            };
            let old = old.filter(|old| old.wall == Some(wall) && is_on(old, &was) == Some(true));
            let old = old.and_then(|old| of(old, &was));
            if let (Some((_, [was_long, was_high])), Some((there, [long, high]))) =
                (old, of(canopy, &walls))
            {
                let less = [(was_high, high, true), (was_long, long, false)];
                let less = less.into_iter().filter(|(was, is, _)| is < was);
                notes.extend(less.map(|(.., in_height)| there.say(canopy, wall, in_height)));
            }
            continue;
        }
        if now.is_none() || old.is_none() {
            canopy.wall = None;
        }
        if old.is_none_or(|old| old.wall != Some(wall) || is_on(old, &was) != Some(true)) {
            continue;
        }
        let [en, de] = [Language::English, Language::German].map(|own| canopy.title(own));
        notes.push(if now.is_none() {
            Message::new(
                format!("{en} stays where it is, but wall {wall} behind it is gone."),
                format!("{de} bleibt, wo es ist, aber Wand {wall} dahinter gibt es nicht mehr."),
            )
        } else {
            let number = canopy.number;
            let line = format!("carportdata {number} wall={wall}");
            let zeile = format!("carportdaten {number} wand={wall}");
            Message::new(
                format!("{en} does not lie on wall {wall} any more. `{line}` puts it back there."),
                format!(
                    "{de} liegt nicht mehr an Wand {wall} an. „{zeile}“ setzt es wieder daran."
                ),
            )
            .with_line(line, zeile)
        });
    }
}

fn one_of_two(name: &str, en: &str, de: &str) -> CommandError {
    bad(
        name,
        format!("give {en}, not both"),
        format!("Es geht nur eines von beiden: {de}"),
    )
}

/// Puts the canopy on the outer face of a wall. Without points a new one lies in its middle, and without a length its
/// ledger is as long as the wall.
fn put_on(canopy: &mut CanopyPlan, wall: &Wall, args: &Args, is_new: bool) {
    let (origin, along, low, high) = face(wall);
    let over = canopy.rules.overhang;
    let place = |name| {
        let point = args.vector(name)?;
        Some((point.truncate() - origin).dot(along))
    };
    let length = args.number("length");
    let (from, length) = match (place("start"), place("to")) {
        (Some(a), Some(b)) => (a.min(b), length.unwrap_or((b - a).abs())),
        (Some(from), None) | (None, Some(from)) => {
            let rest = if is_new {
                high - over - from
            } else {
                canopy.length
            };
            (from, length.unwrap_or(rest))
        }
        (None, None) if is_new => {
            let length = length.unwrap_or(high - low - 2.0 * over);
            ((low + high - length) / 2.0, length)
        }
        (None, None) => (
            (canopy.start - origin).dot(along),
            length.unwrap_or(canopy.length),
        ),
    };
    canopy.along = along;
    canopy.start = origin + along * from;
    canopy.length = length;
    canopy.base = wall.base;
    canopy.wall = Some(wall.id.0);
}

/// Puts the canopy between two points: opposite corners, or along the wall with the house on the left.
fn put_between(
    canopy: &mut CanopyPlan,
    start: DVec2,
    to: DVec3,
    args: &Args,
) -> Result<(), CommandError> {
    let way = to.truncate() - start;
    let beside = |en: &str, de: &str| Err(bad("to", en, de));
    if canopy.stand == Stand::Wall {
        if args.given("angle") {
            return Err(one_of_two(
                "angle",
                "two points on the wall or a direction",
                "zwei Punkte an der Wand oder Richtung",
            ));
        }
        if way.length() < 1.0 {
            return beside(
                "must lie beside the first point, seen from above",
                "Der Punkt muss von oben gesehen neben dem ersten liegen",
            );
        }
        canopy.start = start;
        canopy.along = way.normalize_or(DVec2::X);
        canopy.length = args.number("length").unwrap_or(way.length());
        return Ok(());
    }
    let mut along = args
        .number("angle")
        .map_or(canopy.along.normalize_or(DVec2::X), DVec2::from_angle);
    let (mut a, b) = (way.dot(along), way.dot(along.perp()));
    if a.abs() < 1.0 || b.abs() < 1.0 {
        return beside(
            "must lie across from the first corner, not in line with it",
            "Die zweite Ecke muss schräg gegenüber liegen, nicht in einer Linie mit der ersten",
        );
    }
    if b < 0.0 {
        (along, a) = (-along, -a);
    }
    canopy.length = args.number("length").unwrap_or(a.abs());
    canopy.depth = args.number("depth").unwrap_or(b.abs());
    canopy.start = if a < 0.0 {
        start - along * canopy.length
    } else {
        start
    };
    canopy.along = along;
    Ok(())
}

/// Where it stands and how large it is, as far as it is given.
fn set_place(
    canopy: &mut CanopyPlan,
    args: &Args,
    wall: Option<&Wall>,
    is_new: bool,
) -> Result<(), CommandError> {
    let stand = args.choice("stand").map(|stand| match stand {
        "wall" => Stand::Wall,
        _ => Stand::Free,
    });
    if wall.is_some() && stand == Some(Stand::Free) {
        return Err(bad(
            "stand",
            "a carport that stands free takes no wall",
            "Frei stehend braucht es keine Wand",
        ));
    }
    let stand = wall.map(|_| Stand::Wall).or(stand).unwrap_or(canopy.stand);
    if stand != canopy.stand {
        canopy.stand_on(stand);
    }
    // On a wall the line at the house stays, on posts the front corner.
    if let Some(depth) = args.number("depth") {
        canopy.depth = depth;
    }
    if let Some(wall) = wall {
        if args.given("angle") {
            return Err(one_of_two(
                "angle",
                "the wall or a direction",
                "Wand oder Richtung",
            ));
        }
        put_on(canopy, wall, args, is_new);
        return Ok(());
    }
    let start = args.point_at("start", canopy.base);
    if let Some(start) = start {
        canopy.base = start.z;
    }
    match args.point_at("to", canopy.base) {
        Some(to) => {
            let start = start.map_or(canopy.start, |start| start.truncate());
            put_between(canopy, start, to, args)
        }
        None => {
            if let Some(start) = start {
                canopy.start = start.truncate();
            }
            if let Some(angle) = args.number("angle") {
                canopy.along = DVec2::from_angle(angle);
            }
            if let Some(length) = args.number("length") {
                canopy.length = length;
            }
            Ok(())
        }
    }
}

/// Heights, pitch, numbers, sections and joints, as far as they are given.
fn set_values(canopy: &mut CanopyPlan, args: &Args) -> Result<(), CommandError> {
    match (args.number("height"), args.number("top")) {
        (Some(_), Some(_)) => {
            let (en, de) = (
                "the clear height or the upper edge",
                "lichte Höhe oder Oberkante",
            );
            return Err(one_of_two("top", en, de));
        }
        (Some(clear), None) => canopy.height = Height::Clear(clear),
        (None, Some(top)) => canopy.height = Height::Top(top),
        (None, None) => {}
    }
    match (args.number("pitch"), args.number("at_house")) {
        (Some(_), Some(_)) => {
            let (en, de) = (
                "the pitch or the height at the house",
                "Neigung oder Höhe am Haus",
            );
            return Err(one_of_two("at_house", en, de));
        }
        (None, Some(_)) if canopy.stand == Stand::Free => {
            return Err(bad(
                "at_house",
                "goes only with a wall: stand=wall",
                "Das geht nur am Haus: stand=wall",
            ));
        }
        (Some(pitch), None) => canopy.rise = Rise::Pitch(pitch),
        (None, Some(height)) => canopy.rise = Rise::House(height),
        (None, None) => {}
    }
    match (args.count("posts"), args.given("post_spacing")) {
        (Some(_), true) => {
            let (en, de) = (
                "the number or the distance of the posts",
                "Anzahl oder Abstand der Pfosten",
            );
            return Err(one_of_two("posts", en, de));
        }
        (Some(posts), false) if posts < 2 => {
            return Err(bad(
                "posts",
                "a row has at least two posts",
                "Eine Reihe hat mindestens zwei Pfosten",
            ));
        }
        (Some(posts), false) => canopy.posts = Some(u32::try_from(posts).unwrap_or(u32::MAX)),
        (None, true) => canopy.posts = None,
        (None, false) => {}
    }
    for rule in &CANOPY_RULES {
        if let Some(value) = args.number(rule.name) {
            canopy.rules.set(rule.name, value);
        }
    }
    if let Some(way) = args.choice("tenon_direction") {
        canopy.rules.tenon_direction = tenon_direction(way);
    }
    if let Some(material) = material(args)? {
        material.clone_into(&mut canopy.rules.material);
    }
    let kind = args.choice("fixing").map(|fixing| match fixing {
        "bolt" => Some(FastenerKind::Bolt),
        "screw" => Some(FastenerKind::Screw),
        _ => None,
    });
    let old = canopy.fixing;
    if let Some(kind) = kind {
        // The diameter of a bolt is none for a screw.
        let diameter = old.filter(|old| Some(old.kind) == kind);
        let diameter = diameter.and_then(|old| old.diameter);
        canopy.fixing = kind.map(|kind| Fixing { kind, diameter });
    }
    if let Some(diameter) = args.number("diameter") {
        let Some(fixing) = &mut canopy.fixing else {
            return Err(bad(
                "diameter",
                "goes with bolts or screws: fixing=bolt or fixing=screw",
                "Das geht nur mit Bolzen oder Schrauben: fixing=bolt oder fixing=screw",
            ));
        };
        fixing.diameter = Some(diameter);
    }
    Ok(())
}

/// The numbers of the canopies with their measures.
fn answer(canopies: &[&CanopyPlan]) -> Result<Value, CommandError> {
    let mut all = Vec::with_capacity(canopies.len());
    for canopy in canopies {
        let mut value = canopy.measures().map_err(CommandError::Refused)?;
        value.insert("canopy".into(), json!(canopy.number));
        all.push(Value::Object(value));
    }
    Ok(match all.len() {
        1 => all.remove(0),
        _ => json!({ "canopies": all }),
    })
}

impl Session {
    /// The canopies a command means: the one with the number, those of the elements, or the only one.
    fn meant_canopies(&self, args: &Args, or_only: bool) -> Result<BTreeSet<u32>, CommandError> {
        let foreign = Message::new(
            "None of the elements belongs to a carport or terrace roof.",
            "Keines der Hölzer gehört zu einem Carport oder Terrassendach.",
        );
        self.meant_units(args, "canopy", or_only, unknown_canopy, foreign)
    }

    /// The wall that is given by its number, or by its parts where a new canopy has no other place.
    fn wall_behind(&self, args: &Args) -> Result<Option<Wall>, CommandError> {
        let plans = self.history.state().constructions.plans();
        if let Some(number) = args.count("wall") {
            let number = u32::try_from(number).unwrap_or(u32::MAX);
            let wall = walls_of(&plans).find(|wall| wall.id.0 == number);
            return wall.cloned().map(Some).ok_or_else(|| unknown_wall(number));
        }
        let is_named = args.given("elements");
        let is_open = args.choice("stand") != Some("free") && !args.given("start");
        if !is_named && !is_open {
            return Ok(None);
        }
        let elements = args.elements("elements").unwrap_or_default();
        let found: Vec<WallId> = self.walls_of_elements(elements).into_iter().collect();
        match (found.as_slice(), is_named) {
            ([], false) => Ok(None),
            ([one], _) => Ok(walls_of(&plans).find(|wall| wall.id == *one).cloned()),
            ([], true) => Err(bad(
                "elements",
                "none of them belongs to a wall",
                "Keines der Hölzer gehört zu einer Wand",
            )),
            (_, _) => Err(bad(
                "elements",
                "belong to several walls, give one of them",
                "Die Hölzer gehören zu mehreren Wänden, es geht nur eine",
            )),
        }
    }

    fn canopy_create(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let wall = self.wall_behind(args)?;
        if wall.is_none() {
            need(args.vector("start"), "start")?;
        }
        let name = name(args)?.unwrap_or_default();
        let rules = self.usual.canopy.clone();
        let title = Message::new(
            "Make carport or terrace roof",
            "Carport oder Terrassendach erzeugen",
        );
        let outcome = self.edit_plans(title, |plans| {
            let language = language(plans, args);
            let on_wall = wall.is_some() || args.choice("stand") == Some("wall");
            let mut canopy = CanopyPlan {
                number: plans.next_number("canopy", canopies_of(plans).map(|canopy| canopy.number)),
                name,
                storey: storey_names::given(args, "storey")?.unwrap_or_default(),
                language,
                stand: if on_wall { Stand::Wall } else { Stand::Free },
                wall: None,
                start: DVec2::ZERO,
                along: DVec2::X,
                base: 0.0,
                length: LENGTH,
                depth: if on_wall { DEPTH_ON_WALL } else { DEPTH },
                height: Height::Clear(CLEAR),
                rise: Rise::Pitch(PITCH.to_radians()),
                posts: None,
                fixing: None,
                rules,
            };
            // Without a length the overhang of the purlins decides how long it is.
            set_values(&mut canopy, args)?;
            set_place(&mut canopy, args, wall.as_ref(), true)?;
            let answer = answer(&[&canopy])?;
            let own = plans.next_id();
            let name = canopy.title(language);
            let recipe = Recipe::Canopy(Box::new(canopy));
            plans.insert(own, Planned { name, recipe });
            Ok(answer)
        })?;
        let mut outcome = self.with_long_timbers(outcome, &Plans::new());
        outcome.notes.extend(self.own_bolts(args, None));
        Ok(outcome)
    }

    fn canopy_edit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_canopies(args, true)?;
        let about = ["elements", "canopy", "preset"];
        if !args.names().iter().any(|name| !about.contains(name)) {
            return Err(bad(
                "depth",
                "give at least one thing to change",
                "Es fehlt, was sich ändern soll, zum Beispiel die Tiefe",
            ));
        }
        // These cannot be the same for several.
        let of_one = ["name", "start", "to"];
        if let Some(name) = of_one
            .iter()
            .find(|name| args.given(name) && meant.len() > 1)
        {
            return Err(bad(
                name,
                "can only be given for one carport",
                "Das geht nur für ein einzelnes Carport",
            ));
        }
        let name = name(args)?;
        let before = self.history.state().constructions.plans();
        let wall = match args.count("wall") {
            Some(_) => self.wall_behind(args)?,
            None => None,
        };
        let title = Message::new("Change carport", "Carport ändern");
        let outcome = self.edit_plans(title, |plans| {
            language(plans, args);
            for canopy in canopies_mut(plans).filter(|canopy| meant.contains(&canopy.number)) {
                if let Some(name) = &name {
                    canopy.name.clone_from(name);
                }
                set_place(canopy, args, wall.as_ref(), false)?;
                set_values(canopy, args)?;
            }
            for planned in plans.values_mut() {
                if let Recipe::Canopy(canopy) = &planned.recipe {
                    planned.name = canopy.title(canopy.language);
                }
            }
            let changed = canopies_of(plans).filter(|canopy| meant.contains(&canopy.number));
            answer(&changed.collect::<Vec<_>>())
        })?;
        let mut old = canopies_of(&before).filter(|canopy| meant.contains(&canopy.number));
        let old = old.find_map(|canopy| canopy.fixing);
        let mut outcome = self.with_long_timbers(outcome, &before);
        outcome.notes.extend(self.own_bolts(args, old));
        Ok(outcome)
    }

    /// The remark that bolts or screws nobody gave a diameter do not go by the settings. `old` are those from before.
    fn own_bolts(&self, args: &Args, old: Option<Fixing>) -> Option<Message> {
        let kind = match args.choice("fixing")? {
            "bolt" => FastenerKind::Bolt,
            "screw" => FastenerKind::Screw,
            _ => return None,
        };
        // The same kind keeps the diameter that it had.
        let is_kept = old.is_some_and(|old| old.kind == kind);
        if is_kept || args.number("diameter").is_some() {
            return None;
        }
        self.usual::<crate::UsualFasteners>().not_on_a_carport(kind)
    }

    fn canopy_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_canopies(args, false)?;
        self.edit_plans(Message::new("Delete carport", "Carport löschen"), |plans| {
            plans.retain(|_, plan| match &plan.recipe {
                Recipe::Canopy(canopy) => !meant.contains(&canopy.number),
                _ => true,
            });
            Ok(json!({ "canopies": meant }))
        })
    }

    /// Adds what became longer than the longest timber in stock. Nothing is cut because of it.
    fn with_long_timbers(&self, mut outcome: Outcome, before: &Plans) -> Outcome {
        let plans = self.history.state().constructions.plans();
        for canopy in canopies_of(&plans) {
            let old = canopies_of(before).find(|old| old.number == canopy.number);
            let old = old.and_then(|old| old.lengths().ok());
            let Ok(lengths) = canopy.lengths() else {
                continue;
            };
            let Some(longest) = self.longest_in_stock(&canopy.rules.material) else {
                continue;
            };
            let names = [("purlins", "Die Pfetten"), ("rafters", "Die Sparren")];
            for (at, ((en, de), length)) in names.into_iter().zip(lengths).enumerate() {
                let was = old.and_then(|old| old.get(at).copied());
                let is_known = was.is_some_and(|was| (was - length).abs() < 0.05);
                if length <= longest || is_known {
                    continue;
                }
                let say = |language| [length.ceil(), longest].map(|v| number(v, 0, language));
                let [is, most] = say(Language::English);
                let [ist, bis] = say(Language::German);
                outcome.notes.push(Message::new(
                    format!("The {en} are {is} mm long, the longest timber in stock has {most} mm. They stay in one piece: order them longer, or divide them where a post stands."),
                    format!("{de} sind {ist} mm lang, das längste Holz im Lager hat {bis} mm. Sie bleiben in einem Stück: Bestell sie länger, oder teile sie dort, wo ein Pfosten steht."),
                ));
            }
        }
        outcome
    }
}
