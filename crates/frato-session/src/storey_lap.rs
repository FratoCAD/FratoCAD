//! Walls that stand directly on the wall below, with the floor hung in between: the inner sheets of one stand over the
//! joint and those of the other stay back. Specification: `docs/specs/floor.md`, section 7.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message};
use frato_timber::ElementId;
use frato_wall::{InnerEnds, LayerRole, Opening, Wall, WallId};
use serde_json::Value;

use crate::boards::short;
use crate::checks::{Finding, Severity};
use crate::constructions::named;
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::gables::studs;
use crate::recipe::{Plans, Recipe};
use crate::stacking::{LEVEL, passes};
use crate::wall_plan::{direction, inward};
use crate::walls::{plans_of, walls_mut, walls_of};

/// Walls in one line lie no further apart than this, in mm.
const IN_LINE: f64 = 1.0;
/// Walls that share less than this of their length do not stand on each other, in mm.
const SHARED: f64 = 100.0;
/// So much of the plate is left for the row of the other sheet, in mm.
const LEAST_LEFT: f64 = 10.0;
/// So far from the wall a floor that is hung on it may end, in mm.
const GAP: f64 = 50.0;
/// Two directions are one if their cosine is no less.
const PARALLEL: f64 = 1.0 - 1.0e-6;

/// What is to be said about a wall with a lap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Why {
    /// It stands on no wall.
    NoWall,
    NotInLine,
    /// One of the two walls, or both, have no sheet inside of the studs.
    NoSheet,
    /// The plate on which the sheet lies is too low: the top plate of the wall below, or else the bottom plate.
    Plate {
        on_top: bool,
    },
    /// A floor hangs before the row.
    Floor(u32),
}

/// What it is said of. If anything of this changes it is said again.
#[derive(Debug, Clone, PartialEq)]
struct Fault {
    walls: Vec<WallId>,
    /// The lap and the height of the plate.
    measures: Option<[f64; 2]>,
}

/// By the wall above the joint.
type Faults = BTreeMap<(Why, WallId), Fault>;

fn shared(wall: &Wall, other: &Wall) -> f64 {
    let place = |point| direction(wall).dot(point - wall.start);
    let (a, b) = (place(other.start), place(other.end));
    a.max(b).min(wall.length()) - a.min(b).max(0.0)
}

fn is_level(wall: &Wall) -> bool {
    wall.line.is_empty() && !wall.gable_apart
}

/// Whether the foot of the one lies on the top of the other, wherever its layers are.
fn stands_on(upper: &Wall, lower: &Wall) -> bool {
    let (near, far) = studs(lower);
    let depth = |own: f64| {
        let face = upper.start + inward(upper) * own;
        (face - lower.start).dot(inward(lower))
    };
    let own = studs(upper);
    let (a, b) = (depth(own.0), depth(own.1));
    upper.id != lower.id
        && upper.foot.is_none()
        && is_level(lower)
        && (lower.base + lower.height - upper.base).abs() <= LEVEL
        && direction(upper).dot(direction(lower)).abs() >= PARALLEL
        && shared(lower, upper) > SHARED
        && a.max(b).min(far) - a.min(b).max(near) > IN_LINE
}

/// The inner face of the studs lies in one line from end to end, with the room on the same side.
fn is_in_line(upper: &Wall, lower: &Wall) -> bool {
    let ends = |wall: &Wall| {
        let face = inward(wall) * studs(wall).0;
        [wall.start + face, wall.end + face]
    };
    let ([a, b], [c, d]) = (ends(upper), ends(lower));
    let near = |one: [_; 2], two: [_; 2]| {
        let mut pairs = one.iter().zip(&two);
        pairs.all(|(one, two): (&frato_geom::DVec2, _)| one.distance(*two) <= IN_LINE)
    };
    inward(upper).dot(inward(lower)) > 0.0 && (near([a, b], [c, d]) || near([a, b], [d, c]))
}

/// Boards and panels cover the joint; membranes and battens do not.
fn has_sheet(wall: &Wall) -> bool {
    let is_framing = |role| role == LayerRole::Framing;
    let framing = wall.layers.iter().position(|own| is_framing(own.role));
    let mut inside = wall.layers.iter().take(framing.unwrap_or(0));
    inside.any(|own| matches!(own.role, LayerRole::Panel | LayerRole::Boards))
}

/// The wall that carries this one, if the sheets of both can make a joint.
fn below<'a>(plans: &'a Plans, upper: &Wall) -> Result<&'a Wall, (Why, Vec<WallId>)> {
    let mut why = Why::NoWall;
    for lower in walls_of(plans).filter(|lower| stands_on(upper, lower)) {
        if !is_in_line(upper, lower) {
            why = Why::NotInLine;
            continue;
        }
        let bare = [lower, upper].into_iter().filter(|wall| !has_sheet(wall));
        let bare: Vec<WallId> = bare.map(|wall| wall.id).collect();
        return if bare.is_empty() {
            Ok(lower)
        } else {
            Err((Why::NoSheet, bare))
        };
    }
    Err((why, vec![upper.id]))
}

/// The joints at which sheets lap, each with the wall above and the one below.
fn joints(plans: &Plans) -> impl Iterator<Item = (&Wall, &Wall)> {
    let upper = walls_of(plans).filter(|wall| wall.storey_lap.lap > 0.0);
    upper.filter_map(move |upper| Some((upper, below(plans, upper).ok()?)))
}

/// The walls whose inner sheets are fastened to another one on the site, with that one. A wall can be there twice, as its
/// sheets may stand over at the head and at the foot.
pub(crate) fn carriers(plans: &Plans) -> impl Iterator<Item = (WallId, WallId)> {
    joints(plans).map(|(upper, lower)| {
        if upper.storey_lap.on_upper {
            (upper.id, lower.id)
        } else {
            (lower.id, upper.id)
        }
    })
}

/// The walls that stand directly on another one.
pub(crate) fn on_walls(plans: &Plans) -> BTreeSet<WallId> {
    let on = |upper: &&Wall| walls_of(plans).any(|lower| stands_on(upper, lower));
    walls_of(plans).filter(on).map(|wall| wall.id).collect()
}

/// Says of a wall that stands directly on another one that it does, for the window.
pub(crate) fn add_to_view(on_walls: &BTreeSet<WallId>, recipe: &Recipe, params: &mut Value) {
    let Recipe::Walls(plan) = recipe else {
        return;
    };
    let walls = params.get_mut("walls").and_then(Value::as_array_mut);
    for (params, wall) in walls.into_iter().flatten().zip(&plan.set.walls) {
        let params = params.as_object_mut();
        if let Some(params) = params.filter(|_| on_walls.contains(&wall.id)) {
            params.insert("on_wall".into(), Value::Bool(true));
        }
    }
}

/// Lets the layers inside of the studs lap over the joint with the wall below, as the rule of the upper wall says.
pub(crate) fn lap(plans: &mut Plans) {
    let mut ends: BTreeMap<WallId, InnerEnds> = BTreeMap::new();
    for (upper, lower) in joints(plans) {
        let rule = upper.storey_lap;
        let sets = plans_of(plans).map(|(_, plan)| &plan.set);
        let doors = sets.flat_map(|set| &set.openings);
        let doors = doors.filter(|own| own.wall == upper.id && own.sill < rule.lap);
        let on = if rule.on_upper { upper } else { lower };
        let place = |own: &Opening| {
            let along = |at: f64| {
                let point = upper.start + direction(upper) * at;
                (point - on.start).dot(direction(on))
            };
            let (a, b) = (along(own.position), along(own.position + own.width));
            (a.min(b), a.max(b))
        };
        let gaps = doors.map(place).collect();
        let by = if rule.on_upper { -rule.lap } else { rule.lap };
        let (upper, lower) = (upper.id, lower.id);
        ends.entry(upper).or_default().foot = by;
        ends.entry(lower).or_default().head = -by;
        ends.entry(if rule.on_upper { upper } else { lower })
            .or_default()
            .gaps
            .extend::<Vec<_>>(gaps);
    }
    for wall in walls_mut(plans) {
        wall.inner = ends.remove(&wall.id).unwrap_or_default();
    }
}

fn found(plans: &Plans) -> Faults {
    let mut all = Faults::new();
    for upper in walls_of(plans).filter(|wall| wall.storey_lap.lap > 0.0) {
        let rule = upper.storey_lap;
        let lower = match below(plans, upper) {
            Ok(lower) => lower,
            Err((why, walls)) => {
                let measures = None;
                all.insert((why, upper.id), Fault { walls, measures });
                continue;
            }
        };
        let fault = |measures| Fault {
            walls: vec![upper.id],
            measures,
        };
        let plate = if rule.on_upper {
            lower.head_rules()
        } else {
            upper.foot_rules()
        };
        let height = if plate.pieces == 0 {
            0.0
        } else {
            plate.thickness
        };
        if rule.lap + LEAST_LEFT > height {
            let on_top = rule.on_upper;
            let measures = Some([rule.lap, height]);
            all.insert((Why::Plate { on_top }, upper.id), fault(measures));
        }
        let half = if rule.on_upper { -0.5 } else { 0.5 };
        let row = upper.base + rule.lap * half;
        let before = inward(lower) * -(GAP + 1.0);
        let (start, end) = (lower.start + before, lower.end + before);
        let hangs = floors_of(plans).filter(|floor| {
            floor.height_at(Surface::Bottom, start) < row
                && row < floor.height_at(Surface::Top, start)
                && passes(&floor.corners, start, end)
        });
        all.extend(hangs.map(|floor| ((Why::Floor(floor.number), upper.id), fault(None))));
    }
    all
}

fn name_of(plans: &Plans, wall: WallId) -> (String, String) {
    let mut plans = plans_of(plans).map(|(_, plan)| plan);
    let plan = plans.find(|plan| plan.wall(wall.0).is_some());
    let name = |language| plan.map(|plan| plan.wall_name(wall.0, language));
    let [en, de] = [Language::English, Language::German].map(name);
    (en.unwrap_or_default(), de.unwrap_or_default())
}

/// The plate on which the lap lies has no room for it and for the row of the other sheet.
fn low_plate((en, de): (String, String), on_top: bool, [lap, height]: [f64; 2]) -> Message {
    let (plate_en, plate_de) = if on_top {
        ("top plate of the wall below", "das Rähm der Wand darunter")
    } else {
        ("bottom plate", "die Schwelle")
    };
    let text = |language| [lap, height, lap + LEAST_LEFT].map(|own| short(own, language));
    let [by, own, least] = text(Language::English);
    let en = format!(
        "{en}: the {plate_en} is {own} high. For inner sheets that lap by {by} it has to be at least {least} high."
    );
    let [by, own, least] = text(Language::German);
    let de = format!(
        "{de}: {plate_de} ist {own} hoch. Bei {by} Überstand der inneren Platten muss das Maß mindestens {least} sein."
    );
    Message::new(en, de)
}

/// All walls with the same in one sentence.
fn say(plans: &Plans, faults: Faults) -> Vec<Message> {
    let mut notes = Vec::new();
    let mut told: BTreeMap<Why, BTreeSet<WallId>> = BTreeMap::new();
    for ((why, _), own) in faults {
        match (why, own.measures) {
            (Why::Plate { on_top }, Some(measures)) => {
                let names = own.walls.iter().map(|wall| name_of(plans, *wall));
                notes.extend(names.map(|name| low_plate(name, on_top, measures)));
            }
            _ => told.entry(why).or_default().extend(own.walls),
        }
    }
    for (why, walls) in told {
        let (en, de) = named(walls.into_iter().map(|wall| name_of(plans, wall)));
        notes.push(match why {
            Why::Floor(number) => {
                let floor = floors_of(plans).find(|floor| floor.number == number);
                let title = |language| floor.map(|floor| floor.title(language)).unwrap_or_default();
                Message::new(
                    format!(
                        "{} hangs before the joint below {en}. The inner sheets can only be fastened there before the floor is hung.",
                        title(Language::English)
                    ),
                    format!(
                        "{} liegt vor dem Stoß unter {de}. Die inneren Platten lassen sich dort nur befestigen, bevor die Decke eingehängt ist.",
                        title(Language::German)
                    ),
                )
            }
            Why::NotInLine => Message::new(
                format!(
                    "Not in one line with the wall below or not as long, so without a lap of the inner sheets below: {en}."
                ),
                format!(
                    "Nicht in einer Linie mit der Wand darunter oder nicht gleich lang und darum unten ohne Überstand der inneren Platten: {de}."
                ),
            ),
            Why::NoSheet => Message::new(
                format!(
                    "No sheet inside of the studs, so no lap of the inner sheets at the joint of the storeys: {en}."
                ),
                format!(
                    "Innen keine Platte und darum am Geschossstoß kein Überstand der inneren Platten: {de}."
                ),
            ),
            Why::NoWall | Why::Plate { .. } => Message::new(
                format!(
                    "Not directly on another wall, so without a lap of the inner sheets below: {en}."
                ),
                format!(
                    "Nicht direkt auf einer anderen Wand und darum unten ohne Überstand der inneren Platten: {de}."
                ),
            ),
        });
    }
    notes
}

/// What is to be said of joints between storeys since this change.
pub(crate) fn remarks(before: &Plans, after: &Plans) -> Vec<Message> {
    let mut now = found(after);
    if now.is_empty() {
        return Vec::new();
    }
    let was = found(before);
    now.retain(|key, own| was.get(key) != Some(own));
    say(after, now)
}

/// What stays wrong at the joints between storeys, one finding for each. A floor before the row is only a matter of the
/// order of work. `walls` are the parts of walls with the number of their wall.
pub(crate) fn findings(
    plans: &Plans,
    walls: &[(u32, ElementId)],
    is_meant: impl Fn(ElementId) -> bool,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for ((why, upper), fault) in found(plans) {
        if matches!(why, Why::Floor(_)) {
            continue;
        }
        let is_there = |wall: u32| wall == upper.0 || fault.walls.contains(&WallId(wall));
        let parts = walls.iter().filter(|(wall, _)| is_there(*wall));
        let parts: Vec<ElementId> = parts.map(|(_, part)| *part).collect();
        if !parts.iter().any(|part| is_meant(*part)) {
            continue;
        }
        let wall = walls_of(plans).find(|wall| wall.id == upper);
        let place = wall.map(|wall| wall.start.midpoint(wall.end).extend(wall.base));
        for text in say(plans, Faults::from([((why, upper), fault)])) {
            let mut finding = Finding::new("storey_lap", Severity::Warning, text);
            finding.elements = parts.iter().map(|part| part.0).collect();
            finding.place = place;
            findings.push(finding);
        }
    }
    findings
}

/// If one of the two walls of a joint is dissolved, its sheets stay and those of the other one lose their lap. Then they are
/// apart, or one lies in the other.
pub(crate) fn torn(before: &Plans, after: &Plans) -> Vec<Message> {
    let left: BTreeSet<WallId> = walls_of(after).map(|wall| wall.id).collect();
    let mut told: Vec<(bool, f64, Vec<WallId>)> = Vec::new();
    for (upper, lower) in joints(before) {
        let [is_upper, is_lower] = [upper, lower].map(|wall| left.contains(&wall.id));
        if is_upper == is_lower {
            continue;
        }
        let rule = upper.storey_lap;
        // What stood over goes back while the other one stays back.
        let is_gap = if rule.on_upper { is_upper } else { is_lower };
        let mut known = told.iter_mut();
        match known.find(|own| own.0 == is_gap && (own.1 - rule.lap).abs() < 0.01) {
            Some((.., walls)) => walls.push(upper.id),
            None => told.push((is_gap, rule.lap, vec![upper.id])),
        }
    }
    let said = told.into_iter().map(|(is_gap, lap, walls)| {
        let (en, de) = named(walls.into_iter().map(|wall| name_of(before, wall)));
        let [by, um] = [Language::English, Language::German].map(|language| short(lap, language));
        let (what_en, what_de) = if is_gap {
            ("a gap", "eine Fuge")
        } else {
            ("an overlap", "eine Überschneidung")
        };
        Message::new(
            format!(
                "Only one of the two walls is left at the joint below {en}, and its inner sheets lose their lap. Between them and the loose ones there is {what_en} of {by} now."
            ),
            format!(
                "Am Stoß unter {de} ist nur noch eine der beiden Wände da, und ihre inneren Platten verlieren den Überstand. Zwischen ihnen und den losen ist jetzt {what_de} von {um}."
            ),
        )
    });
    said.collect()
}
