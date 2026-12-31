//! Details that the user draws once: a wall to draw on, taking what was drawn there, and saying how a part is
//! held. Specification: `docs/specs/details.md`, section 4.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, Text,
};
use frato_geom::{DVec2, DVec3};
use frato_timber::{Element, ElementId, JointId, Kind, Section};
use frato_wall::{
    BuildUp, Direction, Drawn, DrawnPart, Layer, LayerRole, Line, MAX_DRAWN, Opening, OpeningId,
    OpeningKind, Side, Situation, Spacing, Span, Spot, Spread, Wall, WallId, WallJoint, WallSet,
    Way, corner_spots, joint_spot, opening_spot,
};
use serde_json::{Value, json};

use crate::commands::{model_error, refused};
use crate::constructions::{Change, rework};
use crate::detail_groups::{
    Group, MAX_NAME, fresh_number, in_opening, situation_name, situation_of,
};
use crate::detail_words::sentence;
use crate::details::{new_detail, text};
use crate::doc::Doc;
use crate::elements::Densities;
use crate::modules::Module;
use crate::opening_numbers::next_opening;
use crate::params::{Args, bad, need};
use crate::recipe::{Planned, Recipe};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::wall_plan::WallPlan;
use crate::walls::{
    LANGUAGE, count, flag, length, one_of, plans_mut, plans_of, take_group, walls_of,
};
use crate::window_details;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| {
        session.profile.read();
        match id {
            "detail.sample" => session.detail_sample(args),
            "detail.draw" => session.detail_draw(args),
            "detail.part" => session.detail_part(args),
            _ => Err(CommandError::Unknown(id.to_owned())),
        }
    },
    available: |_, _, _| Ok(()),
};

const SITUATIONS: [Choice; 4] = [
    choice("corner", "Corner", "Ecke"),
    choice("window", "Window", "Fenster"),
    choice("door", "Door", "Tür"),
    choice("joint", "Joint between elements", "Elementstoß"),
];
const WAYS: [Choice; 5] = [
    choice("stretch", "Stretches", "Streckt sich"),
    choice(
        "shift",
        "At the nearest line",
        "Bleibt an der nächsten Linie",
    ),
    choice(
        "near",
        "At the lower or left line",
        "Bleibt unten oder links",
    ),
    choice(
        "far",
        "At the upper or right line",
        "Bleibt oben oder rechts",
    ),
    choice("middle", "In the middle", "Bleibt in der Mitte"),
];
const REPEATS: [Choice; 4] = [
    choice("none", "Not repeated", "Nicht wiederholt"),
    choice("along", "Along the wall", "Längs der Wand"),
    choice("up", "Upwards", "In der Höhe"),
    choice("across", "Across the wall", "Quer zur Wand"),
];

const NAME: ParamSpec = p(
    "name",
    "Name of the group",
    "Name der Gruppe",
    ParamKind::Text,
    Fallback::Required,
);
const SITUATION: ParamSpec = p(
    "situation",
    "Situation",
    "Stelle",
    ParamKind::Choice(&SITUATIONS),
    Fallback::Required,
);

static SPECS: &[CommandSpec] = &[
    spec(
        "detail.sample",
        t("detailsample", "detailmuster"),
        t("Put up a sample", "Muster aufstellen"),
        t(
            "Puts up a short piece of wall with a corner, a window, a door or a joint between elements as the group builds it, beside everything else. There you move, delete and add timbers and boards; `drawdetail` makes a detail of it.",
            "Stellt ein kurzes Stück Wand mit einer Ecke, einem Fenster, einer Tür oder einem Elementstoß auf, wie die Gruppe es baut, neben allem anderen. Dort verschiebst, löschst und zeichnest du Hölzer und Platten; `detailzeichnen` macht daraus ein Detail.",
        ),
        CommandGroup::Modify,
        None,
        &[
            NAME,
            SITUATION,
            text(
                "detail",
                "Name of the detail (the usual one if nothing is said)",
                "Name des Details (das übliche, wenn nichts angegeben ist)",
            ),
            p(
                "at",
                "Place of the sample",
                "Stelle des Musters",
                ParamKind::Point,
                Fallback::Optional,
            ),
            LANGUAGE,
        ],
    ),
    spec(
        "detail.draw",
        t("drawdetail", "detailzeichnen"),
        t("Take drawn detail", "Gezeichnetes Detail übernehmen"),
        t(
            "Makes a detail of a group from the timbers and boards at a window, a door, a corner or a joint between elements. The program finds out what holds every part, such as the edge of the opening, and says it of each. So the detail fits openings and walls of other sizes. The place itself is built with it from then on. Without a number and a selection it takes the sample.",
            "Macht aus den Hölzern und Platten an einem Fenster, einer Tür, einer Ecke oder einem Elementstoß ein Detail der Gruppe. Das Programm findet selbst heraus, woran jedes Teil hängt, zum Beispiel an der Kante der Öffnung, und sagt es zu jedem Teil. So passt das Detail auch an andere Öffnungen und Wände. Die Stelle selbst ist ab dann damit gebaut. Ohne Nummer und Auswahl nimmt es das Muster.",
        ),
        CommandGroup::Modify,
        None,
        &[
            NAME,
            p(
                "situation",
                "Situation",
                "Stelle",
                ParamKind::Choice(&SITUATIONS),
                Fallback::Optional,
            ),
            ELEMENTS,
            count("opening", "Number of the opening", "Nummer der Öffnung"),
            count(
                "wall",
                "Number of the wall with the joint, or of one at the corner",
                "Nummer der Wand mit dem Stoß oder einer Wand an der Ecke",
            ),
            text("detail", "Name of the detail", "Name des Details"),
            flag("usual", "Make it the usual one", "Zum üblichen machen"),
        ],
    ),
    spec(
        "detail.part",
        t("partrule", "teilregel"),
        t("How a part is held", "Teil eines Details"),
        t(
            "Says how a part of a drawn detail is held where the program guessed wrong: whether it stretches between two lines or keeps its size beside one of them, and whether it is repeated.",
            "Legt fest, woran ein Teil eines gezeichneten Details hängt, wenn das Programm es falsch geraten hat: ob es sich zwischen zwei Linien streckt oder mit seiner Größe an einer bleibt, und ob es sich wiederholt.",
        ),
        CommandGroup::Modify,
        None,
        &[
            NAME,
            SITUATION,
            p(
                "part",
                "Number of the part",
                "Nummer des Teils",
                ParamKind::Count,
                Fallback::Required,
            ),
            text(
                "detail",
                "Name of the detail (the usual one if nothing is said)",
                "Name des Details (das übliche, wenn nichts angegeben ist)",
            ),
            one_of("along", "Along the wall", "Längs der Wand", &WAYS),
            one_of("up", "Upwards", "In der Höhe", &WAYS),
            one_of("across", "Across the wall", "Quer zur Wand", &WAYS),
            one_of("repeat", "Repeated", "Wiederholt", &REPEATS),
            length("every", "Every (spacing)", "Alle (Abstand)"),
            count("pieces", "Or so many in all", "Oder insgesamt so viele"),
            text("new_name", "New name", "Neuer Name"),
            flag("remove", "Remove the part", "Teil entfernen"),
        ],
    ),
];

/// How the name of a wall begins that was put up to draw on.
const SAMPLE: Text = t("Sample", "Muster");

fn is_sample(name: &str) -> bool {
    let mut words = [Language::English, Language::German].into_iter();
    words.any(|language| name.split(' ').next() == Some(SAMPLE.get(language)))
}

/// The clear room around a sample.
const BESIDE: f64 = 2_000.0;
/// How long the walls of a sample are, and those of a corner.
const LONG: f64 = 3_000.0;
const SHORT: f64 = 2_000.0;
const HEIGHT: f64 = 2_500.0;
/// Parts of the user's own as near as this to an opening or a corner belong to it.
const AROUND: f64 = 600.0;
/// So far a part may stand out of the wall, and out of its foot and top.
const OUT_OF_WALL: f64 = 300.0;
const OUT_OF_HEIGHT: f64 = 50.0;

/// A joint between two elements by what the keys of the parts on its two sides have in them: the names of
/// the joints at which these elements begin, none for the first one.
struct AtJoint {
    before: String,
    name: String,
}

/// A place at which somebody drew.
struct Place {
    situation: Situation,
    opening: Option<OpeningId>,
    joint: Option<AtJoint>,
    /// The one wall, or that which runs through the corner and the one that ends at it.
    spots: Vec<Spot>,
    /// What is built there, if somebody drew it.
    drawn: Option<Drawn>,
    /// In the world.
    middle: DVec3,
    /// It was put up to draw on.
    is_sample: bool,
}

impl Place {
    fn called(&self) -> Message {
        let title = situation_name(self.situation);
        match (self.opening, self.spots.as_slice()) {
            (Some(opening), _) => Message::new(
                format!("{} {}", title.en, opening.0),
                format!("{} {}", title.de, opening.0),
            ),
            (None, [one, other]) => Message::new(
                format!("corner of the walls {} and {}", one.wall.0, other.wall.0),
                format!("Ecke der Wände {} und {}", one.wall.0, other.wall.0),
            ),
            (None, [one]) => Message::new(
                format!("{}, wall {}", title.en, one.wall.0),
                format!("{}, Wand {}", title.de, one.wall.0),
            ),
            _ => Message::new(title.en, title.de),
        }
    }

    /// Whether the rules put a part with this key here. The short studs of the grid are not among them:
    /// they come by themselves wherever the grid goes.
    fn owns(&self, plan: &WallPlan, key: &str) -> bool {
        let Some((wall, layer)) = plan.layer_of(key) else {
            return false;
        };
        let framing = |layer: &Layer| layer.role == LayerRole::Framing;
        if wall.layers.iter().position(framing) != Some(layer) {
            return false;
        }
        let part = key.rsplit('/').next().unwrap_or_default();
        if let Some(opening) = self.opening {
            let of_grid = ["above", "below", "between"];
            let own = format!("o{}", opening.0);
            return key.split('/').any(|step| step == own)
                && !of_grid.iter().any(|word| part.starts_with(word));
        }
        if let Some(joint) = &self.joint {
            // `w1/l1/j2/joint-stud-start`, without the name of a joint in the first element.
            let steps: Vec<&str> = key.split('/').collect();
            let (layer, element) = match steps.as_slice() {
                [_, layer, _] => (layer, ""),
                [_, layer, element, _] => (layer, *element),
                _ => return false,
            };
            let begins = |end: &str| {
                let mut words = ["joint-stud", "joint-part"].into_iter();
                words.any(|word| part.starts_with(&format!("{word}-{end}")))
            };
            let is_here = self.spots.iter().any(|spot| spot.wall == wall.id);
            return is_here
                && layer.starts_with('l')
                && (element == joint.before && begins("end")
                    || element == joint.name && begins("start"));
        }
        let mut spots = self.spots.iter().filter(|spot| spot.wall == wall.id);
        spots.any(|spot| {
            let end = if spot.is_turned { "end" } else { "start" };
            let words = ["end-stud", "corner-stud", "corner-part"];
            words
                .iter()
                .any(|word| part.starts_with(&format!("{word}-{end}")))
        })
    }

    /// Whether something of the user's own lies here.
    fn is_near(&self, span: &Span, spot: &Spot) -> bool {
        let at = |way, line| spot.lines.at(way, line).unwrap_or_default();
        let (from, to) = match self.opening {
            Some(_) => (-AROUND, at(Direction::Along, Line::Right) + AROUND),
            None if self.joint.is_some() => (-AROUND, AROUND),
            None => (at(Direction::Along, Line::Outside) - OUT_OF_WALL, AROUND),
        };
        let deep = at(Direction::Across, Line::Outside);
        let (foot, top) = (at(Direction::Up, Line::Foot), at(Direction::Up, Line::Top));
        let within = [
            (from, to),
            (-OUT_OF_WALL, deep + OUT_OF_WALL),
            (foot - OUT_OF_HEIGHT, top + OUT_OF_HEIGHT),
        ];
        let mut ways = Direction::ALL.into_iter().zip(within);
        ways.all(|(way, (from, to))| way.of(span.low) >= from && way.of(span.high) <= to)
    }

    /// The wall that a part of the user's own belongs to: the one in whose body it is, or the nearer one.
    fn home(&self, element: &Element) -> Option<&Spot> {
        let around = element.bounds()?;
        let middle = (around.min + around.max) / 2.0;
        let far = |spot: &&Spot| {
            let [along, across, _] = spot.local(middle);
            let at = |way| {
                spot.lines
                    .at(way, Line::Outside)
                    .unwrap_or(f64::NEG_INFINITY)
            };
            let beside = (-across).max(across - at(Direction::Across));
            beside.max(at(Direction::Along) - along).max(0.0)
        };
        // Of two that are as near the first one.
        self.spots.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
    }
}

/// What was drawn at a place.
struct Taken {
    drawn: Drawn,
    /// The parts of the user's own among it.
    elements: Vec<ElementId>,
    reported: BTreeSet<ElementId>,
    notes: Vec<Message>,
}

/// What becomes of a place whose detail is in a group now.
struct There {
    /// Its name if it is not the usual one.
    detail: Option<String>,
    /// The keys of the parts there. Nothing that was done to them by hand counts any more: the detail has it.
    keys: BTreeSet<String>,
    /// Parts of the user's own that are parts of the wall now.
    elements: Vec<ElementId>,
    /// Named as taken without their work in the note sent after store_group.
    reported: BTreeSet<ElementId>,
}

/// Builds the place with the detail that was drawn there: its parts belong to the wall from now on. Walls
/// that are built with another group, or with none, stay as they are.
fn build_there(
    place: &Place,
    there: There,
    doc: &mut Doc,
    group: &Group,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let mut plans = doc.constructions.plans();
    let is_here = |wall: &Wall| place.spots.iter().any(|spot| spot.wall == wall.id);
    let has_group = |wall: &Wall| wall.group.as_ref().is_some_and(|mark| mark.id == group.id);
    if !walls_of(&plans).filter(|wall| is_here(wall)).all(has_group) {
        return Ok(());
    }
    for id in there.elements {
        let removed = doc.model.remove_element(id).map_err(model_error)?;
        if there.reported.contains(&id) {
            for joint in removed.joints {
                doc.receipts.retire(joint.id);
            }
        }
    }
    let name = there.detail.as_deref();
    let chosen = name.and_then(|name| group.find(&[place.situation], name));
    for plan in plans_mut(&mut plans) {
        for wall in plan.set.walls.iter_mut().filter(|wall| is_here(wall)) {
            let openings = plan.set.openings.iter_mut();
            let mut openings: Vec<_> = openings.filter(|own| own.wall == wall.id).collect();
            take_group(wall, &mut openings, group, notes);
            let own = openings.iter_mut();
            for opening in own.filter(|own| Some(own.id) == place.opening) {
                opening.detail = chosen.cloned();
            }
            if place.situation == Situation::Joint {
                wall.joint_detail = chosen.cloned();
            }
            if place.situation == Situation::Corner {
                // The one that runs through says what the corner is.
                for (spot, detail) in place.spots.iter().zip([chosen, None]) {
                    if spot.wall == wall.id && spot.is_turned {
                        wall.end_detail = detail.cloned();
                    } else if spot.wall == wall.id {
                        wall.start_detail = detail.cloned();
                    }
                }
            }
        }
    }
    let mut change = Change::to(plans);
    change.reset = there.keys;
    rework(doc, change, notes)
}

/// The samples of a group are there to work on it, so they are built with every change at once.
pub(crate) fn samples_follow(
    doc: &mut Doc,
    group: &Group,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let mut plans = doc.constructions.plans();
    let mut is_changed = false;
    for plan in plans_mut(&mut plans) {
        for wall in &mut plan.set.walls {
            let mark = wall.group.as_ref();
            let is_older = mark.is_some_and(|own| own.id == group.id && own.state < group.state);
            if is_older && is_sample(&wall.name) {
                let openings = plan.set.openings.iter_mut();
                let mut openings: Vec<_> = openings.filter(|own| own.wall == wall.id).collect();
                take_group(wall, &mut openings, group, notes);
                is_changed = true;
            }
        }
    }
    if is_changed {
        rework(doc, Change::to(plans), notes)?;
    }
    Ok(())
}

fn walls_in(recipe: &Recipe) -> Option<&WallPlan> {
    match recipe {
        Recipe::Walls(plan) => Some(plan),
        _ => None,
    }
}

/// The number of a part in its detail, and that of its copy, from a key such as `w1/l1/o2/part7.1`.
fn number_in(key: &str) -> Option<(u32, usize)> {
    let last = key
        .rsplit('/')
        .next()
        .filter(|last| last.contains("part"))?;
    let digits = last.trim_start_matches(|c: char| !c.is_ascii_digit());
    let (part, copy) = digits.split_once('.').unwrap_or((digits, "0"));
    Some((part.parse().ok()?, copy.parse().ok()?))
}

/// Whether two boxes are the same as far as anybody can draw.
fn is_alike(one: &Span, other: &Span) -> bool {
    let ends = |span: &Span| [span.low, span.high].concat();
    let both = ends(one).into_iter().zip(ends(other));
    both.into_iter().all(|(a, b)| (a - b).abs() <= 0.5)
}

/// The box around some points of the world, in the directions of a place.
fn box_around(spot: &Spot, points: impl Iterator<Item = DVec3>) -> Span {
    let ends = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let (low, high) = points.fold(ends, |(low, high), point| {
        let [x, y, z] = spot.local(point);
        let ([a, b, c], [d, e, f]) = (low, high);
        (
            [a.min(x), b.min(y), c.min(z)],
            [d.max(x), e.max(y), f.max(z)],
        )
    });
    Span { low, high }
}

fn eight(low: DVec3, high: DVec3) -> impl Iterator<Item = DVec3> {
    let ends = move |of: fn(DVec3) -> f64| [of(low), of(high)];
    ends(|own| own.x).into_iter().flat_map(move |x| {
        let across = ends(|own| own.y).into_iter();
        across.flat_map(move |y| ends(|own| own.z).map(|z| DVec3::new(x, y, z)))
    })
}

/// The corners of a timber or a sheet in the world, its volume, and one step in the direction of its length, or
/// of what is thin in a sheet. None if it is round or a body.
fn corners_of(element: &Element) -> Option<(Vec<DVec3>, f64, DVec3)> {
    let (corners, volume, step) = match &element.kind {
        Kind::Beam {
            section: Section::Rect { width, height },
            length,
        } => {
            let far = DVec3::new(*length, *width, *height);
            let corners: Vec<DVec3> = eight(DVec3::ZERO, far).collect();
            (corners, far.element_product(), DVec3::X)
        }
        Kind::Panel { outline, thickness } => {
            let ends = [0.0, *thickness];
            let corners = outline.outer().iter();
            let corners = corners.flat_map(|c| ends.map(|z| DVec3::new(c.x, c.y, z)));
            (corners.collect(), outline.area() * thickness, DVec3::Z)
        }
        _ => return None,
    };
    let corners = corners.into_iter();
    let corners = corners.map(|corner| element.frame.point_to_world(corner));
    Some((corners.collect(), volume, step))
}

/// The box of a part at a place, the direction of its length, or of what is thin in a sheet, and whether it
/// is one. None if it is round or a body, or lies in none of the three directions of the wall.
fn boxed(spot: &Spot, element: &Element) -> Option<(Span, Direction, bool)> {
    let (corners, volume, step) = corners_of(element)?;
    let span = box_around(spot, corners.into_iter());
    // Something that slants, or a sheet that is no rectangle, does not fill the box around it.
    let sides = Direction::ALL.map(|way| way.of(span.high) - way.of(span.low));
    let around: f64 = sides.iter().product();
    if (around - volume).abs() > around * 1e-3 {
        return None;
    }
    let from = spot.local(element.frame.origin());
    let to = spot.local(element.frame.point_to_world(step));
    let mut ways = Direction::ALL.into_iter();
    let runs = ways.find(|way| (way.of(to) - way.of(from)).abs() > 0.999)?;
    Some((span, runs, matches!(element.kind, Kind::Panel { .. })))
}

/// The line up to which a part is repeated: the one opposite to its own.
fn opposite(line: Line) -> Option<Line> {
    Some(match line {
        Line::Left => Line::Right,
        Line::Right => Line::Left,
        Line::Room => Line::Outside,
        Line::Outside => Line::Room,
        Line::Inner(far) => Line::Outer(far),
        Line::Outer(far) => Line::Inner(far),
        Line::Foot => Line::Top,
        Line::Top => Line::Foot,
        Line::PlateTop => Line::PlatesUnder,
        Line::PlatesUnder => Line::PlateTop,
        Line::Sill => Line::Lintel,
        Line::Lintel => Line::Sill,
        Line::Middle | Line::Joint => return None,
    })
}

fn direction_of(key: &str) -> Option<Direction> {
    match key {
        "along" => Some(Direction::Along),
        "across" => Some(Direction::Across),
        "up" => Some(Direction::Up),
        _ => None,
    }
}

fn way_of(key: &str) -> Way {
    match key {
        "stretch" => Way::Stretch,
        "near" => Way::Near,
        "far" => Way::Far,
        "middle" => Way::Middle,
        _ => Way::Shift,
    }
}

/// The sentences for some parts, and the same for programs.
fn said<'a>(drawn: &Drawn, parts: impl Iterator<Item = &'a DrawnPart>) -> (Vec<Message>, Value) {
    let said: Vec<(u32, &str, Message)> = parts
        .map(|part| (part.id, part.name.as_str(), sentence(drawn, part)))
        .collect();
    let value = said.iter().map(|(id, name, said)| {
        json!({"part": id, "name": name, "held": {"en": said.en, "de": said.de}})
    });
    let value = value.collect();
    (said.into_iter().map(|(_, _, said)| said).collect(), value)
}

/// A few of them by name, and how many there are more.
const NAMED: usize = 5;

fn some_of(names: &[String]) -> (String, String) {
    let list = names.iter().take(NAMED).cloned().collect::<Vec<_>>();
    let list = list.join(", ");
    match names.len().saturating_sub(NAMED) {
        0 => (list.clone(), list),
        more => (
            format!("{list} and {more} more"),
            format!("{list} und {more} weitere"),
        ),
    }
}

impl Session {
    /// The places of this drawing that a detail can be drawn at.
    fn drawing_places(&self) -> Vec<Place> {
        let plans = self.history.state().constructions.plans();
        let mut out = Vec::new();
        for (_, plan) in plans_of(&plans) {
            for opening in &plan.set.openings {
                let Some(spot) = opening_spot(&plan.set, opening.id) else {
                    continue;
                };
                let wall = plan.set.walls.iter().find(|wall| wall.id == opening.wall);
                let Some(wall) = wall else {
                    continue;
                };
                let along = opening.position + opening.width / 2.0;
                let at = wall.start + crate::wall_plan::direction(wall) * along;
                let height = wall.base + opening.sill + opening.height / 2.0;
                out.push(Place {
                    situation: in_opening(opening),
                    opening: Some(opening.id),
                    joint: None,
                    spots: vec![spot],
                    drawn: wall.drawn_for(opening).cloned(),
                    middle: at.extend(height),
                    is_sample: is_sample(&wall.name),
                });
            }
            for corner in corner_spots(&plan.set).unwrap_or_default() {
                let wall = plan.set.walls.iter();
                let mut wall = wall.filter(|wall| wall.id == corner.runs.wall);
                let wall = wall.next();
                let height = wall.map_or(0.0, |wall| wall.base + wall.height / 2.0);
                out.push(Place {
                    situation: Situation::Corner,
                    opening: None,
                    drawn: corner.drawn,
                    joint: None,
                    middle: corner.at.extend(height),
                    is_sample: wall.is_some_and(|wall| is_sample(&wall.name)),
                    spots: vec![corner.runs, corner.butts],
                });
            }
            out.extend(joints_in(plan));
        }
        out
    }

    /// The place that a command means: the opening or the wall it names, that of the elements, the sample
    /// that was put up last, the only one there is, or the one nearest to the elements.
    fn meant_place(&self, args: &Args) -> Result<Place, CommandError> {
        let mut places = self.drawing_places();
        if let Some(own) = args.choice("situation").and_then(situation_of) {
            places.retain(|place| place.situation == own);
        }
        let elements = args.elements("elements").unwrap_or_default();
        if let Some(number) = args.count("wall") {
            let plans = self.history.state().constructions.plans();
            if !walls_of(&plans).any(|wall| wall.id.0 as usize == number) {
                return Err(bad(
                    "wall",
                    format!("there is no wall {number}"),
                    format!("Es gibt keine Wand {number}"),
                ));
            }
        }
        if let Some(number) = args.count("opening") {
            places.retain(|place| place.opening.is_some_and(|own| own.0 as usize == number));
            return places.pop().ok_or_else(|| {
                bad(
                    "opening",
                    format!("there is no opening {number}"),
                    format!("Es gibt keine Öffnung {number}"),
                )
            });
        }
        if let Some(number) = args.count("wall") {
            places.retain(|place| {
                let mut spots = place.spots.iter();
                place.opening.is_none() && spots.any(|spot| spot.wall.0 as usize == number)
            });
            return match places.len() {
                0 => Err(bad(
                    "wall",
                    format!("wall {number} has no such place: a corner with a right angle or a joint between elements"),
                    format!("Wand {number} hat keine solche Stelle: eine Ecke im rechten Winkel oder einen Elementstoß"),
                )),
                1 => places.pop().ok_or_else(no_place),
                _ => self.place_of(places, elements).ok_or_else(|| {
                    bad(
                        "wall",
                        format!("wall {number} has several corners or joints; select timbers at the one that is meant"),
                        format!("Wand {number} hat mehrere Ecken oder Stöße; bitte Hölzer an der gemeinten Stelle wählen"),
                    )
                }),
            };
        }
        self.place_of(places, elements).ok_or_else(no_place)
    }

    /// The place to which most of the elements belong, or the likeliest one.
    fn place_of(&self, mut places: Vec<Place>, elements: &[ElementId]) -> Option<Place> {
        let doc = self.history.state();
        let wanted: BTreeSet<ElementId> = elements.iter().copied().collect();
        let owned = |place: &Place| {
            let own = self.owned_parts(place).into_values();
            own.filter(|id| wanted.contains(id)).count()
        };
        let counts: Vec<usize> = places.iter().map(owned).collect();
        let most = counts.iter().copied().max().filter(|most| *most > 0);
        if let Some(at) = most.and_then(|most| counts.iter().position(|own| *own == most)) {
            return Some(places.swap_remove(at));
        }
        let newest = |place: &&Place| place.spots.iter().map(|spot| spot.wall).max();
        let samples = places.iter().filter(|place| place.is_sample);
        if let Some(wall) = samples.max_by_key(newest).and_then(|place| newest(&place)) {
            let mut places = places.into_iter();
            return places.find(|place| place.is_sample && newest(&place) == Some(wall));
        }
        if places.len() == 1 {
            return places.pop();
        }
        let boxes = elements
            .iter()
            .filter_map(|id| doc.model.element(*id)?.bounds());
        let around = boxes.reduce(|a, b| frato_geom::Aabb {
            min: a.min.min(b.min),
            max: a.max.max(b.max),
        })?;
        let middle = (around.min + around.max) / 2.0;
        let far = |place: &Place| place.middle.distance(middle);
        places.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// The parts that the rules, or a drawn detail, have put at a place, by their keys.
    fn owned_parts(&self, place: &Place) -> BTreeMap<&str, ElementId> {
        let all = self.history.state().constructions.iter();
        let own = all.flat_map(|own| {
            let plan = walls_in(&own.recipe);
            let parts = own.part_keys();
            parts.filter(move |(key, _)| plan.is_some_and(|plan| place.owns(plan, key)))
        });
        own.collect()
    }

    /// The keys of all parts that were ever there.
    fn keys_at(&self, place: &Place) -> BTreeSet<String> {
        let all = self.history.state().constructions.iter();
        let own = all.flat_map(|own| {
            let plan = walls_in(&own.recipe);
            let keys = own.all_keys();
            keys.filter(move |key| plan.is_some_and(|plan| place.owns(plan, key)))
        });
        own.map(str::to_owned).collect()
    }

    /// Puts up a piece of wall to draw on.
    fn detail_sample(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?;
        let own = need(args.choice("situation").and_then(situation_of), "situation")?;
        // All names have one language, and the sample does not change it.
        let plans = self.history.state().constructions.plans();
        let present = plans.values().next().map(|own| own.recipe.language());
        let language = present.or(args.language()).unwrap_or_default();
        let group = self.group_named(name, "name", language)?;
        let (group, groups) = self.with_group(group)?;
        let detail = match args.text("detail").map(str::trim) {
            Some(name) if !name.is_empty() => {
                let found = group.find(&[own], name);
                Some(found.cloned().ok_or_else(|| no_detail(&group, own))?)
            }
            _ => None,
        };
        let at = args.vector("at").unwrap_or_else(|| self.beside_all());
        let title = situation_name(own);
        let called = format!("{} {}", SAMPLE.get(language), title.get(language));
        let step = Message::new("Put up a sample", "Muster aufstellen");
        let mut outcome = self.edit(step, None, move |doc, outcome| {
            doc.details = groups;
            let mut plans = doc.constructions.plans();
            let first = plans.next_number("wall", walls_of(&plans).map(|wall| wall.id.0));
            let opening = next_opening(&plans);
            let set = sample_of(&group, own, (at, first, opening), detail, &called);
            outcome.value = json!({
                "walls": set.walls.iter().map(|wall| wall.id).collect::<Vec<_>>(),
                "opening": set.openings.first().map(|opening| opening.id),
            });
            let next = plans.next_id();
            let recipe = Recipe::Walls(WallPlan {
                language,
                set,
                under: Vec::new(),
                under_floor: Vec::new(),
                lifts: Vec::new(),
                densities: Densities::default(),
            });
            let name = String::new();
            plans.insert(next, Planned { name, recipe });
            rework(doc, Change::to(plans), &mut outcome.notes)
        })?;
        let answer = |at| outcome.value.pointer(at).and_then(Value::as_u64);
        let wall = answer("/walls/0").unwrap_or_default();
        let place = match answer("/opening") {
            Some(opening) => format!("opening={opening}"),
            None => format!("wall={wall}"),
        };
        outcome.notes.push(Message::new(
            format!(
                "The sample stands. Move, delete and draw timbers there, then: `drawdetail \"{name}\" {place}`."
            ),
            format!(
                "Das Muster steht. Dort Hölzer verschieben, löschen und zeichnen, dann: „detailzeichnen \"{name}\" {place}“."
            ),
        ));
        Ok(outcome)
    }

    /// A place to the right of everything, on a whole metre.
    fn beside_all(&self) -> DVec3 {
        let elements = self.history.state().model.elements();
        let around = elements.filter_map(|(_, element)| element.bounds());
        let ends = around.fold(None, |ends: Option<(f64, f64)>, own| {
            let (x, y) = ends.unwrap_or((own.max.x, own.min.y));
            Some((x.max(own.max.x), y.min(own.min.y)))
        });
        let metre = |value: f64| (value / 1000.0).ceil() * 1000.0;
        ends.map_or(DVec3::ZERO, |(x, y)| {
            DVec3::new(metre(x + BESIDE), metre(y), 0.0)
        })
    }

    /// Takes what was drawn at a place for a detail of a group.
    fn detail_draw(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?;
        let language = self.present_language();
        let mut group = self.group_named(name, "name", language)?;
        let place = self.meant_place(args)?;
        let own = place.situation;
        let taken = self.drawn_at(&place, args)?;
        let wanted = args.text("detail").map(str::trim).filter(|n| !n.is_empty());
        let wanted = wanted.unwrap_or(t("Drawn", "Gezeichnet").get(language));
        let rules = window_details::usual_rules(&group, own);
        let present = group.place_of(own, Some(wanted));
        let mut detail = match present.map(|at| group.details.remove(at)) {
            Some(detail) => detail,
            None => new_detail(&group, own, Some(wanted), (language, &self.usual.elements))?,
        };
        let Taken {
            mut drawn,
            elements,
            reported,
            notes,
        } = taken;
        // Drawn on from what stood there, the detail stays the same one. Its parts have kept their numbers then.
        let before = detail.details.drawn.get(&own).map(|drawn| drawn.id);
        if before != Some(drawn.id) || drawn.id == 0 {
            drawn.id = fresh_number();
        }
        let (details, parts) = said(&drawn, drawn.parts.iter());
        detail.details.drawn.insert(own, drawn);
        // Whoever draws a detail wants to build with it.
        let last = group.details.len();
        let is_usual = args.flag("usual") != Some(false);
        let at = if is_usual { 0 } else { present.unwrap_or(last) };
        let count = details.len();
        let named = detail.name.clone();
        group.details.insert(at.min(last), detail);
        if let Some(opening) = place.opening {
            let plans = self.history.state().constructions.plans();
            window_details::learn_from(&mut group, (own, &named), opening.0, &plans);
        }
        window_details::settle(&mut group, own, rules);
        let title = Message::new("Take drawn detail", "Gezeichnetes Detail übernehmen");
        let there = There {
            detail: (!is_usual).then(|| named.clone()),
            keys: self.keys_at(&place),
            reported,
            elements,
        };
        let mut outcome = self.store_group(title, group, false, |doc, group, notes| {
            build_there(&place, there, doc, group, notes)
        })?;
        let called = place.called();
        let taken = Message::new(
            format!(
                "“{named}” has {count} parts, taken from: {}. How each is held stands below; `partrule` changes it.",
                called.en
            ),
            format!(
                "„{named}“ hat {count} Teile, übernommen von: {}. Woran jedes hängt, steht darunter; „teilregel“ ändert es.",
                called.de
            ),
        );
        outcome
            .notes
            .splice(0..0, std::iter::once(taken).chain(notes));
        outcome.details.extend(details);
        if let Some(value) = outcome.value.as_object_mut() {
            value.insert("detail".into(), json!(named));
            value.insert("parts".into(), parts);
        }
        Ok(outcome)
    }

    /// The parts of a place as a detail, and what is to be said about those that cannot be in it.
    fn drawn_at(&self, place: &Place, args: &Args) -> Result<Taken, CommandError> {
        let doc = self.history.state();
        let owners = doc.constructions.owners();
        let own = self.owned_parts(place);
        // What somebody chose besides belongs to it wherever it is.
        let chosen = args.elements("elements").unwrap_or_default();
        let is_own: BTreeSet<ElementId> = own.values().copied().collect();
        let is_meant = |id: ElementId, element: &Element| {
            let near = || {
                let spot = place.home(element)?;
                let corners = corners_of(element).map(|(corners, ..)| corners);
                let around = || {
                    element
                        .bounds()
                        .map(|own| eight(own.min, own.max).collect())
                };
                let corners: Vec<DVec3> = corners.or_else(around)?;
                let span = box_around(spot, corners.into_iter());
                Some(place.is_near(&span, spot))
            };
            let is_free = !owners.contains_key(&id);
            is_own.contains(&id) || is_free && (chosen.contains(&id) || near() == Some(true))
        };
        let [runs, butts] = [place.spots.first(), place.spots.get(1)];
        let runs = runs.ok_or_else(no_place)?;

        // What was drawn before and is there as it was stays as it is, with what somebody said of it.
        let mut parts: BTreeMap<u32, DrawnPart> = BTreeMap::new();
        let mut done: BTreeSet<ElementId> = BTreeSet::new();
        let numbers: BTreeMap<(u32, usize), ElementId> = own
            .iter()
            .filter_map(|(key, id)| Some((number_in(key)?, *id)))
            .collect();
        for part in place.drawn.iter().flat_map(|drawn| &drawn.parts) {
            let spot = butts.filter(|_| part.of_other).unwrap_or(runs);
            let spans = part.spans(&spot.lines);
            let copies = (0..spans.len()).map(|copy| numbers.get(&(part.id, copy)).copied());
            let Some(copies) = copies.collect::<Option<Vec<ElementId>>>() else {
                continue;
            };
            let is_as_drawn = |(id, span): (&ElementId, &Span)| {
                let element = doc.model.element(*id);
                element.is_some_and(|element| {
                    let own = &element.attributes;
                    let is = |own: &str, drawn: &str| drawn.is_empty() || own == drawn;
                    is(&own.name, &part.name)
                        && is(&own.material, &part.material)
                        && boxed(spot, element).is_some_and(|(own, ..)| is_alike(&own, span))
                })
            };
            if copies.iter().zip(&spans).all(is_as_drawn) {
                done.extend(copies);
                parts.insert(part.id, part.clone());
            }
        }

        let known = place.drawn.iter().flat_map(|drawn| &drawn.parts);
        let mut last = known.map(|part| part.id).max().unwrap_or(0);
        let numbers: BTreeMap<ElementId, u32> = numbers
            .into_iter()
            .filter(|((_, copy), _)| *copy == 0)
            .map(|((part, _), id)| (id, part))
            .collect();
        let (mut unfit, mut cut) = (Vec::new(), Vec::new());
        let mut reported = BTreeSet::new();
        let mut elements: Vec<ElementId> = Vec::new();
        let by_rule = doc.constructions.iter().flat_map(|c| c.joints());
        let by_rule: BTreeSet<JointId> = by_rule.collect();
        let joints = doc.model.joints();
        let joints = joints.filter(|joint| !by_rule.contains(&joint.id));
        let worked: BTreeSet<ElementId> = joints.flat_map(|joint| joint.elements()).collect();
        for (id, element) in doc.model.elements() {
            if done.contains(&id) || !is_meant(id, element) {
                continue;
            }
            let of = owners.get(&id).filter(|_| is_own.contains(&id));
            let of = of.and_then(|(_, wall)| {
                let mut spots = place.spots.iter();
                spots.find(|spot| spot.wall.0 == *wall)
            });
            let found = of.or_else(|| place.home(element));
            let found = found.and_then(|spot| Some((spot, boxed(spot, element)?)));
            let known = numbers
                .get(&id)
                .filter(|number| !parts.contains_key(number));
            let number = known.copied().unwrap_or(last.saturating_add(1));
            let part = found.and_then(|(spot, (span, way, is_sheet))| {
                let part = DrawnPart::found(number, &spot.lines, span, way, is_sheet)?;
                Some((spot, part))
            });
            let Some((spot, part)) = part else {
                unfit.push(doc.model.called(id));
                continue;
            };
            last = last.max(number);
            if worked.contains(&id) {
                if cut.len() < NAMED {
                    reported.insert(id);
                }
                cut.push(doc.model.called(id));
            }
            elements.extend((!is_own.contains(&id)).then_some(id));
            let part = DrawnPart {
                name: element.attributes.name.clone(),
                material: element.attributes.material.clone(),
                of_other: butts.is_some_and(|other| other.wall == spot.wall),
                ..part
            };
            parts.insert(number, part);
        }
        if parts.len() > MAX_DRAWN {
            return Err(refused(
                format!("A drawn detail has up to {MAX_DRAWN} parts."),
                format!("Ein gezeichnetes Detail hat bis zu {MAX_DRAWN} Teile."),
            ));
        }
        if parts.is_empty() {
            return Err(refused(
                "There is nothing here that could be a detail: timbers and boards along, across and up the wall.",
                "Hier ist nichts, was ein Detail sein könnte: Hölzer und Platten längs, quer und senkrecht zur Wand.",
            ));
        }
        let mut notes = Vec::new();
        if !unfit.is_empty() {
            let (en, de) = some_of(&unfit);
            notes.push(Message::new(
                format!("Not taken, as they slant or are round: {en}."),
                format!("Nicht übernommen, weil sie schräg liegen oder rund sind: {de}."),
            ));
        }
        if !cut.is_empty() {
            let (en, de) = some_of(&cut);
            notes.push(Message::new(
                format!("Taken without their joints and cuts: {en}."),
                format!("Ohne ihre Verbindungen und Schnitte übernommen: {de}."),
            ));
        }
        let drawn = Drawn {
            id: place.drawn.as_ref().map_or(0, |drawn| drawn.id),
            lines: runs.lines.clone(),
            other: butts.map(|spot| spot.lines.clone()),
            parts: parts.into_values().collect(),
        };
        Ok(Taken {
            drawn,
            reported,
            elements,
            notes,
        })
    }

    /// Says how a part of a drawn detail is held.
    fn detail_part(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let name = need(args.text("name"), "name")?;
        let own = need(args.choice("situation").and_then(situation_of), "situation")?;
        let number = need(args.count("part"), "part")?;
        let language = self.present_language();
        let mut group = self.group_named(name, "name", language)?;
        let wanted = args.text("detail").map(str::trim).filter(|n| !n.is_empty());
        let missing = no_detail(&group, own);
        let place = group.place_of(own, wanted);
        let detail = place.and_then(|at| group.details.get_mut(at));
        let detail = detail.ok_or(missing)?;
        let Some(drawn) = detail.details.drawn.get_mut(&own) else {
            return Err(refused(
                format!("“{}” is made by rules and has no drawn parts.", detail.name),
                format!(
                    "„{}“ entsteht nach Regeln und hat keine gezeichneten Teile.",
                    detail.name
                ),
            ));
        };
        let last = drawn.parts.iter().map(|part| part.id).max().unwrap_or(0);
        let at = drawn
            .parts
            .iter()
            .position(|part| part.id as usize == number);
        let Some(at) = at else {
            return Err(bad(
                "part",
                format!("the detail has no part {number}; the last one is {last}"),
                format!("Das Detail hat kein Teil {number}; das letzte ist {last}"),
            ));
        };
        if args.flag("remove") == Some(true) {
            drawn.parts.remove(at);
            if drawn.parts.is_empty() {
                return Err(refused(
                    "That is the last part. `detailrule` with `remove=yes` takes the whole detail away.",
                    "Das ist das letzte Teil. „detailregel“ mit „entfernen=ja“ nimmt das ganze Detail weg.",
                ));
            }
        } else {
            let mut part = drawn.parts.remove(at);
            change_part(&mut part, drawn, args)?;
            drawn.parts.insert(at, part);
        }
        let changed = drawn.parts.iter().filter(|part| part.id as usize == number);
        let (notes, parts) = said(drawn, changed);
        let title = Message::new("How a part is held", "Teil eines Details");
        let mut outcome = self.store_group(title, group, false, samples_follow)?;
        outcome.notes.splice(0..0, notes);
        if let Some(value) = outcome.value.as_object_mut() {
            value.insert("parts".into(), parts);
        }
        Ok(outcome)
    }
}

/// Changes how a part is held as far as the parameters say it.
fn change_part(part: &mut DrawnPart, drawn: &Drawn, args: &Args) -> Result<(), CommandError> {
    let names = [
        "along", "up", "across", "repeat", "every", "pieces", "new_name",
    ];
    if !names.iter().any(|name| args.given(name)) {
        return Err(bad(
            "along",
            "give at least one thing to change",
            "Es fehlt etwas zum Ändern",
        ));
    }
    let lines = drawn.lines_of(part).clone();
    let span = part.span(&lines).ok_or_else(no_place)?;
    for name in ["along", "up", "across"] {
        let (Some(wanted), Some(way)) = (args.choice(name), direction_of(name)) else {
            continue;
        };
        let ends = (way.of(span.low), way.of(span.high));
        let held = lines.held_as(way, ends, way_of(wanted));
        let held = held.ok_or_else(|| {
            bad(
                name,
                "there is no such line in this direction",
                "In dieser Richtung gibt es keine solche Linie",
            )
        })?;
        part.hold(way, held);
    }
    if let Some(name) = args.text("new_name") {
        if name.chars().count() > MAX_NAME || name.contains(char::is_control) {
            return Err(bad(
                "new_name",
                format!("a name has up to {MAX_NAME} characters in one line"),
                format!("Ein Name hat bis zu {MAX_NAME} Zeichen in einer Zeile"),
            ));
        }
        name.trim().clone_into(&mut part.name);
    }
    let (every, pieces) = (args.number("every"), args.count("pieces"));
    if every.is_some_and(|every| !(10.0..=100_000.0).contains(&every)) {
        return Err(bad(
            "every",
            "must be between 10 and 100000",
            "Der Abstand muss zwischen 10 und 100000 liegen",
        ));
    }
    if pieces.is_some_and(|count| !(2..=100).contains(&count)) {
        return Err(bad(
            "pieces",
            "must be between 2 and 100",
            "Die Anzahl muss zwischen 2 und 100 liegen",
        ));
    }
    if every.is_some() && pieces.is_some() {
        return Err(bad(
            "pieces",
            "say either the spacing or how many there are",
            "Es geht nur eines: der Abstand oder die Anzahl",
        ));
    }
    let repeat = args.choice("repeat");
    if repeat == Some("none") {
        part.spread = None;
    } else if repeat.is_some() || every.is_some() || pieces.is_some() {
        let present = part.spread;
        let way = repeat.and_then(direction_of);
        let way = way.or(present.map(|spread| spread.direction));
        let way = way.ok_or_else(|| {
            bad(
                "repeat",
                "say in which direction the part is repeated",
                "Es fehlt, in welcher Richtung sich das Teil wiederholt",
            )
        })?;
        let to = opposite(part.held(way).low.line).ok_or_else(|| {
            bad(
                "repeat",
                "a part in the middle or one that stretches is not repeated in this direction",
                "Ein Teil in der Mitte oder eines, das sich streckt, wiederholt sich in dieser Richtung nicht",
            )
        });
        let to = to.and_then(|to| {
            if part.held(way).stretches() {
                return Err(bad(
                    "repeat",
                    "a part that stretches in this direction is not repeated in it",
                    "Ein Teil, das sich in dieser Richtung streckt, wiederholt sich darin nicht",
                ));
            }
            Ok(to)
        })?;
        let by = match (every, pieces) {
            (Some(every), _) => Spacing::Every(every),
            (None, Some(count)) => Spacing::Count(u8::try_from(count).unwrap_or(u8::MAX)),
            (None, None) => present.map(|spread| spread.by).ok_or_else(|| {
                bad(
                    "every",
                    "say the spacing or how many there are",
                    "Es fehlt der Abstand oder die Anzahl",
                )
            })?,
        };
        part.spread = Some(Spread {
            direction: way,
            to,
            by,
        });
    }
    Ok(())
}

/// The joints between the elements of these walls.
fn joints_in(plan: &WallPlan) -> Vec<Place> {
    let is_divided = |wall: &Wall| !wall.joints.is_empty() || wall.joint_rules().is_some();
    if !plan.set.walls.iter().any(is_divided) {
        return Vec::new();
    }
    let elements = plan.build().map(|built| built.elements).unwrap_or_default();
    let mut out = Vec::new();
    for wall in &plan.set.walls {
        let begins = format!("w{}/", wall.id.0);
        let own = elements.iter();
        let own = own.filter_map(|own| Some((own.key.strip_prefix(&begins)?, own.from)));
        // Those of a gable stand on joints of their own.
        let own: Vec<(&str, f64)> = own.filter(|(name, _)| !name.contains('/')).collect();
        for pair in own.windows(2) {
            if let [(before, _), (name, at)] = pair
                && let Some(spot) = joint_spot(&plan.set, wall.id, *at)
            {
                let place = wall.start + crate::wall_plan::direction(wall) * *at;
                out.push(Place {
                    situation: Situation::Joint,
                    opening: None,
                    joint: Some(AtJoint {
                        before: (*before).to_owned(),
                        name: (*name).to_owned(),
                    }),
                    spots: vec![spot],
                    drawn: wall.drawn_joint().cloned(),
                    middle: place.extend(wall.base + wall.height / 2.0),
                    is_sample: is_sample(&wall.name),
                });
            }
        }
    }
    out
}

/// The walls of a sample from a point on, with the numbers that are free.
fn sample_of(
    group: &Group,
    situation: Situation,
    (at, first, opening): (DVec3, u32, u32),
    detail: Option<frato_wall::Chosen>,
    name: &str,
) -> WallSet {
    let at_plan = DVec2::new(at.x, at.y);
    let wall = |id: u32, from: DVec2, to: DVec2| Wall {
        id: WallId(id),
        name: if id == first {
            name.to_owned()
        } else {
            format!("{name} 2")
        },
        start: at_plan + from,
        end: at_plan + to,
        base: at.z,
        height: HEIGHT,
        side: Side::Right,
        ..group.sample(BuildUp::Outer)
    };
    let wall = |id: u32, from: DVec2, to: DVec2| {
        let mut wall = wall(id, from, to);
        if let Some(mark) = &mut wall.group {
            mark.build_up = group.layers_of(BuildUp::Outer).map(|_| BuildUp::Outer);
        }
        wall
    };
    if situation == Situation::Corner {
        let corner = DVec2::X * SHORT;
        let mut runs = wall(first, DVec2::ZERO, corner);
        runs.end_detail = detail;
        let butts = wall(first.saturating_add(1), corner, DVec2::splat(SHORT));
        return WallSet {
            walls: vec![runs, butts],
            ..WallSet::default()
        };
    }
    if situation == Situation::Joint {
        let mut own = wall(first, DVec2::ZERO, DVec2::X * LONG);
        own.joint_detail = detail;
        own.joints = vec![WallJoint {
            id: 1,
            position: LONG / 2.0,
        }];
        return WallSet {
            walls: vec![own],
            ..WallSet::default()
        };
    }
    let (kind, width, height, sill) = if situation == Situation::Door {
        (OpeningKind::Door, 1000.0, 2100.0, 0.0)
    } else {
        (OpeningKind::Window, 1200.0, 1200.0, 900.0)
    };
    WallSet {
        walls: vec![wall(first, DVec2::ZERO, DVec2::X * LONG)],
        openings: vec![Opening {
            id: OpeningId(opening),
            wall: WallId(first),
            kind,
            position: (LONG - width) / 2.0,
            width,
            height,
            sill,
            reaches: Vec::new(),
            further: Vec::new(),
            filled: Vec::new(),
            detail,
            u_value: None,
        }],
        ..WallSet::default()
    }
}

fn no_place() -> CommandError {
    refused(
        "Say at which window, door, corner or joint the detail is drawn: its number, or timbers there.",
        "Es fehlt, an welchem Fenster, welcher Tür, Ecke oder welchem Stoß das Detail gezeichnet ist: die Nummer oder Hölzer dort.",
    )
}

fn no_detail(group: &Group, own: Situation) -> CommandError {
    let title = situation_name(own);
    let names: BTreeMap<String, &str> = group
        .of(own)
        .map(|detail| (detail.name.to_lowercase(), detail.name.as_str()))
        .collect();
    let names = names.into_values().collect::<Vec<_>>().join(", ");
    let (en, de) = if names.is_empty() {
        ("none".to_owned(), "keines".to_owned())
    } else {
        (names.clone(), names)
    };
    bad(
        "detail",
        format!("the group {} has here ({}): {en}", group.name, title.en),
        format!("Die Gruppe {} hat hier ({}): {de}", group.name, title.de),
    )
}
