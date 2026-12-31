//! What stands on a wall or a floor goes up and down with it: the floor on the walls, the walls on the
//! floor, the roof on top, the stair between two floors, carports, and loose timbers. What stands on what is asked
//! of the geometry, nothing of it is kept in the drawing. Specification: `docs/specs/floor.md`, section 7.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{CommandError, Language, Message, Outcome, ParamSpec, number, plural};
use frato_floor::Opening;
use frato_geom::{Aabb, DVec2, DVec3, Frame};
use frato_timber::{ElementId, Model};
use frato_wall::Wall;
use serde_json::{Value, json};

use crate::along::{self, Alone, Taken};
use crate::braces::{go_along, say_gone_along, settle_free};
use crate::canopies::canopies_of;
use crate::canopy_plan::CanopyPlan;
use crate::commands::{model_error, settle_moved};
use crate::constructions::{Change, Constructions, named, rework};
use crate::detail_use::Wanted;
use crate::doc::Doc;
use crate::floor_openings::corners_of;
use crate::floor_plan::Surface;
use crate::floor_plan::{FloorPlan, Level};
use crate::floor_walls::{Followed, supports, wall_top};
use crate::floors::{again_on_walls, floors_of};
use crate::gables;
use crate::naming::{say_renamed, speak};
use crate::onward::Line;
use crate::params::Args;
use crate::railing_edge::{self, railings_of};
use crate::railing_plan::RailingPlan;
use crate::recipe::{Motion, Plans, Recipe};
use crate::resting;
use crate::roof_plan::RoofPlan;
use crate::roofs::{lay_on_walls, roofs_of};
use crate::session::Session;
use crate::specs::t;
use crate::stacking::{Foot, eaves, feet, meets, passes, remarks};
use crate::stair_plan::StairPlan;
use crate::stair_room;
use crate::stairs::stairs_of;
use crate::stayed::say_left_behind;
use crate::timberwall_plan::TimberwallPlan;
use crate::timberwalls::timberwalls_of;
use crate::wall_outline::{area, inside};
use crate::wall_plan::inward;
use crate::walls::{flag, plans_of};

pub(crate) const LIFT_ABOVE: ParamSpec = flag(
    "lift_above",
    "Take along what stands on it (yes if nothing is said)",
    "Alles mitnehmen, das darauf steht (ja, wenn nichts angegeben ist)",
);

/// Whether what stands on a changed thing goes along.
pub(crate) fn lifts(args: &Args) -> bool {
    args.flag(LIFT_ABOVE.name) != Some(false)
}

/// Heights that differ by less than this are one, in mm.
const LEVEL: f64 = 0.5;
/// The offered stair opening rounds out to whole mm, then gives the corners to tenths.
const AT_EDGE: f64 = 1.1;
/// How far an edge drawn from rounded points may be out of square across the flight, in mm.
const OUT_OF_SQUARE: f64 = 0.1;
/// Timbers this near to each other touch, in mm.
pub(crate) const TOUCH: f64 = 1.0;
/// How far beside a wall the joists may end that hang on it, in mm.
const BESIDE: f64 = 50.0;
/// A change of height that is none, in mm.
const NOTHING: f64 = 1e-6;
/// What ends further below a floor is a wall of half height and meant so, in mm.
const HALF_HEIGHT: f64 = 300.0;

/// A wall, floor, roof, stair, carport, railing or timber-framed wall by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Unit {
    Wall(u32),
    Floor(u32),
    Roof(u32),
    Stair(u32),
    Canopy(u32),
    Railing(u32),
    Timberwall(u32),
}

/// How much higher a thing is than it was.
#[derive(Debug, Clone, Copy, Default)]
struct Rise {
    foot: f64,
    top: f64,
    /// Of a floor: the top of its joists.
    joists: f64,
}

/// A place on which something may stand, and how much higher it is now.
struct Ground {
    ring: Vec<DVec2>,
    z: f64,
    by: f64,
}

/// What went along with a change.
#[derive(Default)]
pub(crate) struct Lifted {
    units: BTreeMap<Unit, f64>,
    /// How far an eaves of a roof went down while the others stayed.
    tilted: BTreeMap<Unit, f64>,
    /// Walls that no longer reach what lay on them.
    short: BTreeSet<u32>,
    /// Timber-framed walls that have another height now, because a floor lies on them.
    reach: BTreeMap<u32, f64>,
    /// What is said of stairs and timber-framed walls of another height.
    heights: Vec<Message>,
    /// The tops that are at another height than before.
    grounds: Vec<Ground>,
    /// What the user changed himself: loose timbers may touch it.
    changed: BTreeSet<Unit>,
}

/// The outline of a wall in plan.
pub(crate) fn ring(wall: &Wall) -> Vec<DVec2> {
    let into = inward(wall) * wall.thickness();
    vec![wall.start, wall.end, wall.end + into, wall.start + into]
}

/// Whether two convex outlines in plan share more than an edge.
pub(crate) fn overlap(a: &[DVec2], b: &[DVec2]) -> bool {
    let parted_by = |ring: &[DVec2]| {
        let nexts = ring.iter().cycle().skip(1);
        ring.iter().zip(nexts).any(|(from, to)| {
            let across = (*to - *from).perp().normalize_or_zero();
            let reach = |points: &[DVec2]| {
                let places = points.iter().map(|point| point.dot(across));
                places.fold((f64::MAX, f64::MIN), |(low, high), place| {
                    (low.min(place), high.max(place))
                })
            };
            let ((a_low, a_high), (b_low, b_high)) = (reach(a), reach(b));
            across != DVec2::ZERO && (a_high < b_low + TOUCH || b_high < a_low + TOUCH)
        })
    };
    !parted_by(a) && !parted_by(b)
}

/// Whether the joists of a floor may hang on the long side of a wall.
fn hangs_beside(floor: &FloorPlan, wall: &Wall) -> bool {
    let into = inward(wall);
    let mut sides = [-BESIDE, wall.thickness() + BESIDE].into_iter();
    sides.any(|depth| {
        let into = into * depth;
        passes(&floor.corners, wall.start + into, wall.end + into)
    })
}

/// Whether two outlines have the same corners in the same order.
fn is_near(a: &[DVec2], b: &[DVec2]) -> bool {
    let mut pairs = a.iter().zip(b);
    a.len() == b.len() && pairs.all(|(a, b)| a.distance(*b) <= TOUCH)
}

/// Whether an outline takes in clearly more than another one.
fn is_larger(a: &[DVec2], b: &[DVec2]) -> bool {
    area(a).abs() > area(b).abs() * 1.01
}

/// The things of a drawing by their numbers.
struct House<'a> {
    walls: BTreeMap<u32, &'a Wall>,
    floors: BTreeMap<u32, &'a FloorPlan>,
}

impl<'a> House<'a> {
    fn of(plans: &'a Plans) -> Self {
        let walls = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
        Self {
            walls: walls.map(|wall| (wall.id.0, wall)).collect(),
            floors: floors_of(plans)
                .map(|floor| (floor.number, floor))
                .collect(),
        }
    }

    /// How much higher everything is that is still there.
    fn rises(&self, now: &House) -> HashMap<Unit, Rise> {
        let walls = self.walls.iter().filter_map(|(id, was)| {
            let is = now.walls.get(id)?;
            let rise = Rise {
                foot: is.base - was.base,
                top: wall_top(is) - wall_top(was),
                joists: 0.0,
            };
            Some((Unit::Wall(*id), rise))
        });
        let floors = self.floors.iter().filter_map(|(id, was)| {
            let is = now.floors.get(id)?;
            // The first reading can move on the very same plane. Compare at one fixed corner.
            let at = was.corners.first().copied().unwrap_or_default();
            let level = |f: &FloorPlan| {
                f.height_at(
                    match f.level {
                        Level::Bottom(_) => Surface::Bottom,
                        Level::Top(_) => Surface::Joists,
                    },
                    at,
                )
            };
            let rise = Rise {
                foot: level(is) - level(was),
                top: is.height_at(Surface::Top, at) - was.height_at(Surface::Top, at),
                joists: is.height_at(Surface::Joists, at) - was.height_at(Surface::Joists, at),
            };
            Some((Unit::Floor(*id), rise))
        });
        walls.chain(floors).collect()
    }
}

/// What carries what, as it was before the change.
struct Stack {
    /// For every wall and floor what it stands on, and by which of its heights.
    under: BTreeMap<Unit, Vec<(Unit, By)>>,
}

/// The height of a thing that something else keeps to.
#[derive(Debug, Clone, Copy)]
enum By {
    Top,
    Joists,
    /// It hangs on the side of a wall that goes on above: only with all of that it goes along.
    Whole,
}

impl Stack {
    fn of(plans: &Plans, house: &House) -> Self {
        let mut under: BTreeMap<Unit, Vec<(Unit, By)>> = BTreeMap::new();
        for floor in house.floors.values() {
            let own = Unit::Floor(floor.number);
            for support in supports(plans, floor) {
                let Some(wall) = house.walls.get(&support.id) else {
                    continue;
                };
                let on_wall = Unit::Wall(support.id);
                let joists = floor.height_at(Surface::Joists, wall.start);
                if support.on_top {
                    if meets(floor, wall) {
                        let is_on_joists = (wall.base - joists).abs() <= LEVEL;
                        let by = if is_on_joists { By::Joists } else { By::Top };
                        under.entry(on_wall).or_default().push((own, by));
                    }
                    continue;
                }
                let top = wall_top(wall);
                let is_level = top <= floor.height_at(Surface::Bottom, wall.start) + LEVEL
                    || (top - joists).abs() <= LEVEL;
                let by = if is_level { By::Top } else { By::Whole };
                under.entry(own).or_default().push((on_wall, by));
            }
        }
        for wall in house.walls.values() {
            let lower = house.walls.values().filter(|other| other.id != wall.id);
            let lower = lower.filter(|other| (wall_top(other) - wall.base).abs() <= LEVEL);
            let lower = lower.filter(|other| overlap(&ring(other), &ring(wall)));
            let lower = lower.map(|other| (Unit::Wall(other.id.0), By::Top));
            let own = under.entry(Unit::Wall(wall.id.0)).or_default();
            own.extend(lower);
        }
        Self { under }
    }
}

/// A floor that lies too high over its walls, because the one that had lifted it is gone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Aloft {
    pub floor: u32,
    /// The highest of the walls that are left.
    pub wall: u32,
    /// How far above them it belongs, in mm: as thick as the strips under its joists are.
    pub gap: f64,
}

/// The walls on which a floor may lie, if none goes up beside it and no girder holds it. Those below another floor are not among them.
fn walls_below<'a>(plans: &'a Plans, floor: &FloorPlan) -> Vec<&'a Wall> {
    let is_held = !floor.girders.is_empty() || timberwalls_of(plans).next().is_some();
    let highest = floor.lowest(Surface::Bottom) + LEVEL;
    let all = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
    let all: Vec<&Wall> = all.filter(|wall| wall.base < highest).collect();
    let supports = supports(plans, floor);
    let goes_up =
        |wall: &&Wall| wall_top(wall) > highest && supports.iter().any(|own| own.id == wall.id.0);
    if is_held || all.iter().any(goes_up) {
        return Vec::new();
    }
    let lower: Vec<&FloorPlan> = floors_of(plans)
        .filter(|other| other.lowest(Surface::Top) < highest && other.number != floor.number)
        .collect();
    let is_under = |wall: &&Wall| {
        // One that ends at the rafters follows its roof.
        let is_level = || gables::link_of(plans, wall.id.0).is_none_or(|link| link.level);
        let carries_other = |other: &&FloorPlan| {
            wall_top(wall) <= other.height_at(Surface::Bottom, wall.start) + LEVEL
                && meets(other, wall)
        };
        wall_top(wall) <= highest
            && meets(floor, wall)
            && !lower.iter().any(carries_other)
            && is_level()
    };
    all.into_iter().filter(is_under).collect()
}

/// The wall of these that reaches highest, and how far below the floor it ends.
fn nearest(walls: &[&Wall], floor: &FloorPlan) -> Option<(u32, f64)> {
    let gaps = walls.iter();
    let gaps = gaps.map(|wall| {
        (
            wall.id.0,
            (floor.height_at(Surface::Bottom, wall.start) - wall_top(wall)).max(0.0),
        )
    });
    gaps.min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The floors that lie too high over their walls after a change: those `known` before that still do, and those that lay on a wall
/// that is gone. Of these the notes say how far above the others they are. Nothing moves then.
pub(crate) fn aloft(
    before: &Plans,
    after: &Plans,
    known: &[Aloft],
    notes: &mut Vec<Message>,
) -> Vec<Aloft> {
    let numbers = |plans: &Plans| -> BTreeSet<u32> {
        let walls = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
        walls.map(|wall| wall.id.0).collect()
    };
    let is_gone = !numbers(before).is_subset(&numbers(after));
    if known.is_empty() && !is_gone {
        return Vec::new();
    }
    let mut found = Vec::new();
    for floor in floors_of(after) {
        let Some(old) = floors_of(before).find(|old| old.number == floor.number) else {
            continue;
        };
        let known = known.iter().find(|own| own.floor == floor.number);
        let was = nearest(&walls_below(before, old), old);
        let is = nearest(&walls_below(after, floor), floor);
        let (Some((_, was)), Some((wall, is))) = (was, is) else {
            continue;
        };
        let stays = (floor.lowest(Surface::Bottom) - old.lowest(Surface::Bottom)).abs() <= NOTHING;
        // As the whole house goes, what is wrong in it goes along.
        let gap = match known {
            Some(own) if stays || (is - was).abs() <= LEVEL => own.gap,
            None if is_gone && stays => was,
            _ => continue,
        };
        let far = is - gap;
        if far <= LEVEL {
            continue;
        }
        let is_kept = is <= HALF_HEIGHT;
        if is_gone && is > was + LEVEL {
            notes.push(say_aloft(floor, far, is_kept));
        }
        if is_kept {
            let floor = floor.number;
            found.push(Aloft { floor, wall, gap });
        }
    }
    found
}

fn say_aloft(floor: &FloorPlan, far: f64, is_kept: bool) -> Message {
    let z = floor.lowest(match floor.level {
        Level::Bottom(_) => Surface::Bottom,
        Level::Top(_) => Surface::Joists,
    });
    let height = ((z - far) * 10.0).round() / 10.0;
    let line = Line::new("floor.edit", t("Down on the wall", "Auf die Wand legen"));
    let line = line.with("floor", floor.number);
    let line = line.called("height", t("height", "höhe"), height);
    let [(en, by), (de, um)] = [Language::English, Language::German]
        .map(|language| (floor.title(language), short(far, language)));
    let mut text = Message::new(
        format!("{en} lies {by} above its highest wall now."),
        format!("{de} liegt jetzt {um} über ihrer höchsten Wand."),
    );
    if is_kept {
        text.en += " When the height of a wall below it changes next, it comes down on that.";
        text.de += " Bei der nächsten Höhenänderung einer Wand darunter kommt sie wieder darauf.";
    }
    let (down, runter) = line.quoted();
    text.en += &format!(" At once: {down}.");
    text.de += &format!(" Sofort: {runter}.");
    text.going_on(line)
}

/// How much higher the floor lies that belongs on the highest of its walls again. None if none of them has another height.
fn back_down(
    before: &Plans,
    floor: &FloorPlan,
    known: &[Aloft],
    rises: &HashMap<Unit, Rise>,
) -> Option<f64> {
    let own = known.iter().find(|own| own.floor == floor.number)?;
    let walls = walls_below(before, floor);
    let rise = |wall: &&Wall| rises.get(&Unit::Wall(wall.id.0)).map_or(0.0, |own| own.top);
    if walls.iter().all(|wall| rise(wall).abs() <= NOTHING) {
        return None;
    }
    // One that is deleted in the same step carries nothing.
    let left = walls.iter();
    let left = left.filter(|wall| rises.contains_key(&Unit::Wall(wall.id.0)));
    let top = left
        .map(|wall| wall_top(wall) + rise(wall))
        .reduce(f64::max);
    top.map(|top| top + own.gap - floor.lowest(Surface::Bottom))
}

/// How much higher a floor lies on the wall that reaches highest after a change. The walls that carry it may end at different
/// heights, and others may end so far below that they do not carry it. `steps` says how much higher those are that carry it.
fn landing(
    before: &Plans,
    house: &House,
    floor: &FloorPlan,
    steps: &[(Unit, f64)],
    rises: &HashMap<Unit, Rise>,
) -> Option<f64> {
    let gap = |wall: &Wall| floor.height_at(Surface::Bottom, wall.start) - wall_top(wall);
    // One that reaches up beside it, or is level with its joists, has no gap below it.
    let gap_of = |unit: &Unit| match unit {
        Unit::Wall(id) => house.walls.get(id).map(|wall| gap(wall)),
        _ => None,
    };
    let below = |own: f64| own >= -LEVEL;
    let gaps = steps.iter().filter_map(|(unit, _)| gap_of(unit));
    let least = gaps.filter(|own| below(*own)).reduce(f64::min);
    // Strips under the joists stay as thick as they are.
    let least = least.unwrap_or(0.0);
    let carrying = steps.iter().map(|(unit, step)| {
        let own = gap_of(unit).filter(|own| below(*own));
        step - own.map_or(0.0, |own| own - least)
    });
    let carried = carrying.reduce(f64::max);
    let others = house.walls.iter().filter_map(|(id, wall)| {
        let unit = Unit::Wall(*id);
        let ends_below = below(gap(wall)) && steps.iter().all(|(known, _)| *known != unit);
        // One that ends at the rafters follows its roof.
        let is_own = || gables::link_of(before, *id).is_none_or(|link| link.level);
        let is_under = ends_below && meets(floor, wall) && is_own();
        is_under.then(|| rises.get(&unit).map_or(0.0, |rise| rise.top) - (gap(wall) - least))
    });
    let highest = others.reduce(f64::max);
    match (carried, highest) {
        (Some(carried), Some(highest)) => Some(carried.max(highest)),
        // Nothing says why it lies there, so it only goes out of the way.
        (None, Some(highest)) => Some(highest.max(0.0)),
        (carried, None) => carried,
    }
}

/// Raises what stands on things whose top is at another height after a change, and what stands on that. A
/// thing on several others keeps to the one that is highest now. What the change itself has put at a height
/// stays there.
pub(crate) fn raise(before: &Plans, after: &mut Plans) -> Lifted {
    raise_from(before, after, &[])
}

/// The same with the floors that lie too high before the change.
fn raise_from(before: &Plans, after: &mut Plans, aloft: &[Aloft]) -> Lifted {
    let house = House::of(before);
    let now = after.clone();
    let present = House::of(&now);
    let mut rises = house.rises(&present);
    let mut lifted = Lifted::default();
    let is_given = |unit: Unit, rises: &HashMap<Unit, Rise>| {
        rises
            .get(&unit)
            .is_none_or(|rise| rise.foot.abs() > NOTHING)
    };
    lifted.changed = rises
        .iter()
        .filter(|(_, rise)| rise.top.abs() > NOTHING || rise.foot.abs() > NOTHING)
        .map(|(unit, _)| *unit)
        .collect();
    // The ends of a gable may be higher now while its ridge is where it was.
    let shaped = house.walls.iter().filter(|(id, was)| {
        let is = present.walls.get(*id);
        is.is_some_and(|is| is.line != was.line)
    });
    lifted.changed.extend(shaped.map(|(id, _)| Unit::Wall(*id)));
    let mut floors_now: Vec<FloorPlan> = present.floors.values().copied().cloned().collect();
    let is_new = |floor: &FloorPlan| !house.floors.contains_key(&floor.number);
    let turns = floors_now.iter().any(|floor| {
        house
            .floors
            .get(&floor.number)
            .is_some_and(|old| old.rise() != floor.rise())
    });
    if lifted.changed.is_empty() && !turns && !floors_now.iter().any(is_new) {
        // Lower joists under a surface that stays bring only the underside to another height.
        raise_canopies(before, after, &mut lifted);
        raise_timberwalls(before, after, &mut lifted);
        return lifted;
    }

    // From the ground up.
    let stack = Stack::of(before, &house);
    let walls = house
        .walls
        .iter()
        .map(|(id, wall)| (wall.base, Unit::Wall(*id)));
    let floors = house
        .floors
        .iter()
        .map(|(id, floor)| (floor.lowest(Surface::Bottom), Unit::Floor(*id)));
    let mut order: Vec<(f64, Unit)> = walls.chain(floors).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    for (_, unit) in order {
        if is_given(unit, &rises) {
            continue;
        }
        let under = stack.under.get(&unit).into_iter().flatten();
        let steps = under.filter_map(|(under, by)| {
            let rise = rises.get(under)?;
            // A change of slope can raise one end of the house and lower the other.
            if let (Unit::Wall(id), Unit::Floor(number)) = (unit, *under)
                && let (Some(was), Some(is)) =
                    (house.floors.get(&number), present.floors.get(&number))
                && (was.slope.is_some() || is.slope.is_some())
            {
                let at = house.walls.get(&id)?.start;
                let face = if matches!(by, By::Joists) {
                    Surface::Joists
                } else {
                    Surface::Top
                };
                return Some((*under, is.height_at(face, at) - was.height_at(face, at)));
            }
            let step = match by {
                By::Top => rise.top,
                By::Joists => rise.joists,
                By::Whole if (rise.top - rise.foot).abs() < NOTHING => rise.top,
                By::Whole => 0.0,
            };
            Some((*under, step))
        });
        let steps: Vec<(Unit, f64)> = steps.collect();
        let mut by = steps.iter().map(|(_, by)| *by).reduce(f64::max);
        if let Unit::Floor(id) = unit
            && let Some(floor) = house.floors.get(&id)
        {
            // The survey sets the plane. The wall tops follow it, not vice versa.
            if present
                .floors
                .get(&id)
                .is_some_and(|own| own.slope.is_some())
            {
                continue;
            }
            by = back_down(before, floor, aloft, &rises)
                .or_else(|| landing(before, &house, floor, &steps, &rises));
        }
        if let Unit::Wall(id) = unit
            && let Some((was, is)) = house.walls.get(&id).zip(present.walls.get(&id))
        {
            // Out of a floor that came to where it stands.
            let mut foot = was.base + by.unwrap_or(0.0);
            let is_in = |floor: &FloorPlan, foot: f64, wall: &Wall| {
                let height = floor.height_at(Surface::Bottom, wall.start) - LEVEL
                    ..floor.height_at(Surface::Top, wall.start) - LEVEL;
                height.contains(&foot) && meets(floor, wall)
            };
            for floor in &floors_now {
                let old = house.floors.get(&floor.number);
                if is_in(floor, foot, is) && !old.is_some_and(|old| is_in(old, was.base, was)) {
                    foot = floor.height_at(crate::floor_plan::Surface::Top, is.start);
                }
            }
            by = Some(foot - was.base);
        }
        let by = by.unwrap_or(0.0);
        let short = steps.iter().filter(|(_, step)| *step < by - LEVEL);
        lifted
            .short
            .extend(short.filter_map(|(under, _)| match under {
                Unit::Wall(id) => Some(*id),
                _ => None,
            }));
        if by.abs() <= NOTHING {
            continue;
        }
        if let Some(rise) = rises.get_mut(&unit) {
            rise.foot += by;
            rise.top += by;
            rise.joists += by;
        }
        lifted.units.insert(unit, by);
        move_up(after, unit, by);
        if let Unit::Floor(id) = unit {
            let mut floors = floors_now.iter_mut();
            if let Some(floor) = floors.find(|floor| floor.number == id) {
                floor.level = floor.level.raised(by);
            }
        }
    }
    let new_floors: Vec<&FloorPlan> = floors_now.iter().filter(|floor| is_new(floor)).collect();
    lifted.grounds = grounds(&house, &rises, &new_floors);
    raise_roofs(before, &now, after, &rises, &floors_now, &mut lifted);
    raise_stairs(before, after, &rises, &floors_now, &mut lifted);
    raise_railings(before, after, &rises, &mut lifted);
    raise_canopies(before, after, &mut lifted);
    raise_timberwalls(before, after, &mut lifted);
    lifted
}

fn move_up(plans: &mut Plans, unit: Unit, by: f64) {
    let motion = Motion::Move(DVec3::Z * by);
    for planned in plans.values_mut() {
        match (&mut planned.recipe, unit) {
            (Recipe::Walls(plan), Unit::Wall(id)) => {
                let mut walls = plan.set.walls.iter_mut();
                if let Some(wall) = walls.find(|wall| wall.id.0 == id) {
                    wall.base += by;
                }
            }
            (Recipe::Floor(floor), Unit::Floor(id)) if floor.number == id => {
                if let Some(moved) = floor.moved(&motion) {
                    **floor = moved;
                }
            }
            (Recipe::Roof(roof), Unit::Roof(id)) if roof.number == id => {
                if let Some(moved) = roof.moved(&motion) {
                    **roof = moved;
                }
            }
            (Recipe::Stair(stair), Unit::Stair(id)) if stair.number == id => stair.bottom += by,
            (Recipe::Canopy(own), Unit::Canopy(id)) if own.number == id => own.base += by,
            (Recipe::Railing(railing), Unit::Railing(id)) if railing.number == id => {
                railing.edge.bottom += by;
            }
            (Recipe::Timberwall(own), Unit::Timberwall(id)) if own.number == id => own.base += by,
            _ => {}
        }
    }
}

/// The tops of walls and floors that are at another height.
fn grounds(house: &House, rises: &HashMap<Unit, Rise>, new_floors: &[&FloorPlan]) -> Vec<Ground> {
    let top_of = |unit| rises.get(&unit).map_or(0.0, |rise: &Rise| rise.top);
    let walls = house.walls.values().map(|wall| Ground {
        ring: ring(wall),
        z: wall_top(wall),
        by: top_of(Unit::Wall(wall.id.0)),
    });
    let floors = house.floors.values().map(|floor| Ground {
        ring: floor.corners.clone(),
        z: floor.lowest(Surface::Top),
        by: top_of(Unit::Floor(floor.number)),
    });
    let fresh = new_floors.iter().map(|floor| Ground {
        ring: floor.corners.clone(),
        z: floor.lowest(Surface::Bottom),
        by: floor.lowest(Surface::Top) - floor.lowest(Surface::Bottom),
    });
    let all = walls.chain(floors).chain(fresh);
    all.filter(|ground| ground.by.abs() > NOTHING).collect()
}

/// An outline can put the *top* of the plate at wall height. The wall then already
/// reaches past the underside and does not count as a support in raise_roofs.
fn stayed_roofs(before: &Plans, after: &Plans) -> Vec<Message> {
    let (was, now) = (House::of(before), House::of(after));
    let changed = now
        .walls
        .iter()
        .filter_map(|(id, wall)| {
            let old = was.walls.get(id)?;
            let (from, to) = (wall_top(old), wall_top(wall));
            (wall.line.is_empty() && (to - from).abs() > LEVEL).then_some((*wall, from, to))
        })
        .collect::<Vec<_>>();
    if changed.is_empty() {
        return Vec::new();
    }
    let stayed = roofs_of(after).filter(|roof| roofs_of(before).any(|old| old == *roof));
    stayed
        .filter_map(|roof| {
            let plate = roof.rules.plate?;
            let mut hits = Vec::new();
            for (foot, side) in feet(roof).zip(&roof.sides).filter(|(_, side)| !side.gable) {
                let strip = foot.ring();
                for &(wall, from, to) in &changed {
                    // A higher wall of the main house can run past a wing's plate.
                    // A seated plate is already covered by the ordinary lift.
                    if from > foot.base + plate.height + LEVEL || (from - foot.base).abs() <= LEVEL
                    {
                        continue;
                    }
                    let over = to - foot.base;
                    let higher = to > from && over > LEVEL;
                    let clear = from > foot.base + LEVEL && over < -LEVEL;
                    if (higher || clear)
                        && wall.base < foot.base
                        && foot.met_by(wall).is_none()
                        && overlap(&strip, &ring(wall))
                    {
                        hits.push(PlateChange {
                            wall: wall.id.0,
                            side: side.id,
                            base: foot.base,
                            over,
                            target: if higher {
                                to + plate.height
                            } else {
                                wall.height - over
                            },
                        });
                    }
                }
            }
            plate_note(roof, &hits)
        })
        .collect()
}

struct PlateChange {
    wall: u32,
    side: u32,
    base: f64,
    over: f64,
    /// New plate top for a clash, new wall height for a gap.
    target: f64,
}

fn plate_note(roof: &RoofPlan, hits: &[PlateChange]) -> Option<Message> {
    let first = hits.first()?;
    let (en, de) = (Language::English, Language::German);
    let mut note = Message::new(
        format!("{} stayed put.", roof.title(en)),
        format!("{} blieb stehen.", roof.title(de)),
    );
    let mut walls = BTreeSet::new();
    let mut sides = BTreeSet::new();
    for hit in hits {
        walls.insert(hit.wall);
        sides.insert(hit.side);
        let (mm, mass) = (short(hit.over.abs(), en), short(hit.over.abs(), de));
        let id = hit.wall;
        if hit.over > 0.0 {
            note.en +=
                &format!(" Wall {id} reaches {mm} mm above the underside of the wall plate.");
            note.de += &format!(" Wand {id} reicht {mass} mm über die Unterkante der Fußpfette.");
        } else {
            note.en += &format!(" Wall {id} ends {mm} mm below the wall plate.");
            note.de += &format!(" Wand {id} endet {mass} mm unter der Fußpfette.");
        }
    }
    let same = hits.iter().all(|hit| {
        (hit.target - first.target).abs() <= NOTHING && hit.over.signum() == first.over.signum()
    });
    if !same {
        return Some(note);
    }
    let height = (first.target * 10.0).round() / 10.0;
    let line = if first.over > 0.0 {
        let mut line =
            Line::new("roof.edit", t("Raise roof", "Dach anheben")).with("roof", roof.number);
        // roof.edit accepts one side or the whole roof, never a subset.
        if sides.len() == 1 {
            line = line.with("side", first.side);
        } else if sides.len() != eaves(roof).count()
            || hits
                .iter()
                .any(|hit| (hit.base - first.base).abs() > NOTHING)
        {
            return Some(note);
        }
        line.with("measure", "plate").with("height", height)
    } else {
        let line = Line::new("wall.edit", t("Raise walls", "Wände anheben"));
        let ids = if walls.len() == 1 {
            json!(first.wall)
        } else {
            json!(walls)
        };
        line.with("wall", ids).with("height", height)
    };
    let (up, hoch) = line.quoted();
    note.en += &format!(" To put it right: {up}.");
    note.de += &format!(" So passt es wieder: {hoch}.");
    Some(note.going_on(line))
}

/// Every side of a roof goes with the floor or the walls on which its plate lies. If all do the same, so do
/// the purlins that have a height of their own. `now` is what the change itself has made.
fn raise_roofs(
    before: &Plans,
    now: &Plans,
    after: &mut Plans,
    rises: &HashMap<Unit, Rise>,
    floors_now: &[FloorPlan],
    lifted: &mut Lifted,
) {
    let (house, present) = (House::of(before), House::of(now));
    let rise_of = |unit| rises.get(&unit).map(|rise: &Rise| rise.top);
    // How high a wall ended at the plate and by how much more it does now. Across the plate its height there counts and not
    // the one at its ridge; along it the highest place, on which a straight plate lies.
    let at_foot = |foot: &Foot, was: &Wall| -> (f64, Option<f64>) {
        let (top, rise) = (wall_top(was), rise_of(Unit::Wall(was.id.0)));
        let Some(is) = present.walls.get(&was.id.0) else {
            return (top, rise);
        };
        let Some(place) = foot.met_by(was) else {
            return (top, rise);
        };
        // From the nearer end, for a wall that became longer.
        let from_end = was.length() - place;
        let place_now = if place <= from_end {
            place.min(is.length())
        } else {
            (is.length() - from_end).max(0.0)
        };
        let height = |wall: &Wall, place: f64| {
            if wall.line.is_empty() {
                wall_top(wall)
            } else {
                gables::height_at(wall, place)
            }
        };
        let there = height(was, place);
        let of_shape = (height(is, place_now) - there) - (wall_top(is) - top);
        (there, rise.map(|rise| rise + of_shape))
    };
    // A wall that the change itself lets end at a roof goes up to that one or down from it. It carries no roof up. One that
    // only went along with its floor does.
    let ending: BTreeSet<u32> = (house.walls.keys().copied())
        .filter(|id| lifted.changed.contains(&Unit::Wall(*id)))
        .filter(|id| gables::link_of(after, *id).is_some_and(|link| !link.level))
        .collect();
    for roof in roofs_of(before) {
        let is_there = |now: &RoofPlan| {
            let mut feet = feet(roof).zip(feet(now));
            feet.all(|(was, is)| (was.base - is.base).abs() <= NOTHING)
        };
        if !roofs_of(after).any(|now| now.number == roof.number && is_there(now)) {
            continue;
        }
        let step = |foot: &Foot| -> Option<f64> {
            let floors = house.floors.values().filter(|floor| foot.rests_on(floor));
            let floors = floors.filter_map(|floor| rise_of(Unit::Floor(floor.number)));
            let strip = foot.ring();
            let walls = house
                .walls
                .values()
                .filter(|wall| !ending.contains(&wall.id.0) && overlap(&ring(wall), &strip));
            let walls = walls.filter_map(|wall| {
                let (top, rise) = at_foot(foot, wall);
                rise.filter(|_| (top - foot.base).abs() <= LEVEL)
            });
            floors.chain(walls).reduce(f64::max)
        };
        // And out of a floor that came to where it stands.
        let whole = |foot: Foot, by: Option<f64>| {
            let was_in = |floor: &&FloorPlan| {
                let old = house.floors.get(&floor.number);
                old.is_some_and(|old| foot.runs_into(old))
            };
            let floors: Vec<&FloorPlan> = floors_now.iter().filter(|f| !was_in(f)).collect();
            foot.higher(by.unwrap_or(0.0)).raised(&floors) - foot.base
        };
        let own: Vec<Option<f64>> = eaves(roof).map(|foot| step(&foot)).collect();
        let highest = own.iter().flatten().copied().reduce(f64::max);
        let steps = feet(roof).zip(&roof.sides).map(|(foot, side)| {
            let by = if side.gable {
                highest
            } else {
                step(&foot).or(highest)
            };
            whole(foot, by)
        });
        let steps: Vec<f64> = steps.collect();
        let of_eaves = roof
            .sides
            .iter()
            .zip(&steps)
            .filter(|(side, _)| !side.gable);
        let of_eaves: Vec<f64> = of_eaves.map(|(_, by)| *by).collect();
        let Some(by) = of_eaves.iter().copied().reduce(f64::max) else {
            continue;
        };
        if steps.iter().all(|step| step.abs() <= NOTHING) {
            continue;
        }
        let unit = Unit::Roof(roof.number);
        lifted.units.insert(unit, by);
        let lowest = of_eaves.iter().copied().fold(by, f64::min);
        if by.abs() <= NOTHING && lowest < -NOTHING {
            lifted.tilted.insert(unit, lowest);
        }
        if of_eaves.iter().all(|step| (step - by).abs() <= NOTHING) {
            move_up(after, unit, by);
            continue;
        }
        for planned in after.values_mut() {
            if let Recipe::Roof(now) = &mut planned.recipe
                && now.number == roof.number
            {
                for (side, by) in now.sides.iter_mut().zip(&steps) {
                    side.level = side.level.raised(*by);
                }
            }
        }
    }
}

/// A stair stands on its floor and reaches the next one: its height is what lies between them then, and
/// its steps follow from that.
fn raise_stairs(
    before: &Plans,
    after: &mut Plans,
    rises: &HashMap<Unit, Rise>,
    floors_now: &[FloorPlan],
    lifted: &mut Lifted,
) {
    let house = House::of(before);
    for stair in stairs_of(before) {
        let unit = Unit::Stair(stair.number);
        let is_there = |now: &StairPlan| (now.bottom - stair.bottom).abs() <= NOTHING;
        if !stairs_of(after).any(|now| now.number == stair.number && is_there(now)) {
            continue;
        }
        let ends = [stair.start, stair.end()];
        let step = |z: f64| {
            let floors = house.floors.values().filter(|floor| {
                (floor.lowest(Surface::Top) - z).abs() <= LEVEL
                    && ends.iter().any(|at| inside(&floor.corners, *at))
            });
            let floors = floors.filter_map(|floor| rises.get(&Unit::Floor(floor.number)));
            floors.map(|rise| rise.top).reduce(f64::max)
        };
        let foot = step(stair.bottom).unwrap_or(0.0);
        let higher = step(stair.top()).map_or(0.0, |top| top - foot);
        if foot.abs() > NOTHING {
            lifted.units.insert(unit, foot);
            move_up(after, unit, foot);
        }
        if higher.abs() <= NOTHING {
            continue;
        }
        for planned in after.values_mut() {
            if let Recipe::Stair(now) = &mut planned.recipe
                && now.number == stair.number
            {
                now.height += higher;
                lifted
                    .heights
                    .extend(new_steps(stair, now, &house, floors_now));
            }
        }
    }
}

/// A railing stands on the floor whose top is at its foot.
fn raise_railings(
    before: &Plans,
    after: &mut Plans,
    rises: &HashMap<Unit, Rise>,
    lifted: &mut Lifted,
) {
    let house = House::of(before);
    for railing in railings_of(before) {
        let (number, foot) = (railing.number, railing.edge.bottom);
        let is_there =
            |now: &RailingPlan| now.number == number && (now.edge.bottom - foot).abs() <= NOTHING;
        if !railings_of(after).any(is_there) {
            continue;
        }
        // It may stand beside an opening or at the outermost edge: a place on it lies inside or just beside the outline.
        let on = |floor: &&&FloorPlan| {
            let is_level = (floor.lowest(Surface::Top) - foot).abs() <= LEVEL;
            let mut line = railing.edge.line.iter();
            is_level && line.any(|at| near_outline(&floor.corners, *at))
        };
        let floors = house.floors.values().filter(on);
        let steps = floors.filter_map(|floor| rises.get(&Unit::Floor(floor.number)));
        let by = steps.map(|rise| rise.top).reduce(f64::max).unwrap_or(0.0);
        if by.abs() > NOTHING {
            lifted.units.insert(Unit::Railing(number), by);
            move_up(after, Unit::Railing(number), by);
        }
    }
}

/// A carport or a terrace roof stands on a floor with its posts, as a wall does. What only reaches over a floor says nothing.
fn raise_canopies(before: &Plans, after: &mut Plans, lifted: &mut Lifted) {
    let (house, present) = (House::of(before), House::of(after));
    let mut steps = Vec::new();
    for was in canopies_of(before) {
        let is_there = |now: &&CanopyPlan| now.number == was.number && now.base == was.base;
        let Some(is) = canopies_of(after).find(is_there) else {
            continue;
        };
        let [old, new] = [was, is].map(CanopyPlan::post_places);
        let over = |posts: &[DVec2], floor: &FloorPlan| {
            posts.iter().any(|post| inside(&floor.corners, *post))
        };
        let foot = new_foot(
            (&house, &present),
            was.base,
            |floor| over(&old, floor),
            |floor| over(&new, floor),
        );
        steps.push((was.number, foot - was.base));
    }
    for (number, by) in steps {
        if by.abs() > NOTHING {
            let unit = Unit::Canopy(number);
            lifted.units.insert(unit, by);
            move_up(after, unit, by);
        }
    }
}

/// The height of a foot that was at `base`: it goes with the floors of which the top or the joists were there, and out of one that
/// came to where it stands. Whether it was over a floor and is now is asked of the last two.
fn new_foot(
    (house, present): (&House, &House),
    base: f64,
    was_over: impl Fn(&FloorPlan) -> bool,
    is_over: impl Fn(&FloorPlan) -> bool,
) -> f64 {
    let joists = |floor: &FloorPlan| floor.lowest(Surface::Joists);
    let floors = house.floors.iter().filter(|(_, old)| was_over(old));
    let pairs = floors.filter_map(|(id, old)| Some((*old, *present.floors.get(id)?)));
    let steps = pairs.filter_map(|(old, now)| {
        if (old.lowest(Surface::Top) - base).abs() <= LEVEL {
            Some(now.lowest(Surface::Top) - old.lowest(Surface::Top))
        } else {
            let is_on_joists = (joists(old) - base).abs() <= LEVEL;
            is_on_joists.then(|| joists(now) - joists(old))
        }
    });
    let mut foot = base + steps.reduce(f64::max).unwrap_or(0.0);
    let reaches = |floor: &FloorPlan, foot: f64| {
        let height = floor.lowest(Surface::Bottom) - LEVEL..floor.lowest(Surface::Top) - LEVEL;
        height.contains(&foot)
    };
    for (id, floor) in &present.floors {
        let was_in = |old: &&FloorPlan| reaches(old, base) && was_over(old);
        if reaches(floor, foot) && is_over(floor) && !house.floors.get(id).is_some_and(was_in) {
            foot = floor.lowest(Surface::Top);
        }
    }
    foot
}

/// A timber-framed wall stands on a floor as any wall does, and one that ends at the underside of a floor goes on reaching it.
/// It carries nothing by itself, so this comes after the floors.
fn raise_timberwalls(before: &Plans, after: &mut Plans, lifted: &mut Lifted) {
    let (house, present) = (House::of(before), House::of(after));
    let mut steps = Vec::new();
    for was in timberwalls_of(before) {
        let mut same = timberwalls_of(after).filter(|now| now.number == was.number);
        let is_there = |now: &&TimberwallPlan| (now.base, now.height) == (was.base, was.height);
        let Some(is) = same.next().filter(is_there) else {
            continue;
        };
        let floors = house.floors.iter().filter(|(_, old)| is_along(old, was));
        let pairs = floors.filter_map(|(id, old)| Some((*old, *present.floors.get(id)?)));
        let pairs: Vec<(&FloorPlan, &FloorPlan)> = pairs.collect();
        let foot = new_foot(
            (&house, &present),
            was.base,
            |floor| is_along(floor, was),
            |floor| is_along(floor, is),
        );
        // Under several floors it ends at the lowest.
        let top = was.base + was.height;
        let above = pairs
            .iter()
            .filter(|(old, _)| (old.lowest(Surface::Bottom) - top).abs() <= LEVEL);
        let above =
            above.map(|(old, now)| top + now.lowest(Surface::Bottom) - old.lowest(Surface::Bottom));
        let height = above.reduce(f64::min).map_or(was.height, |top| top - foot);
        steps.push((was.number, foot - was.base, height));
    }
    for planned in after.values_mut() {
        let Recipe::Timberwall(wall) = &mut planned.recipe else {
            continue;
        };
        let step = steps.iter().find(|(number, _, _)| *number == wall.number);
        let Some((number, by, height)) = step.copied() else {
            continue;
        };
        if by.abs() > NOTHING {
            wall.base += by;
            lifted.units.insert(Unit::Timberwall(number), by);
        }
        if (height - wall.height).abs() > NOTHING {
            let say = |language| {
                let [is, was] = [height, wall.height].map(|value| short(value, language));
                (wall.title(language), is, was)
            };
            let ((en, is, was), (de, ist, war)) = (say(Language::English), say(Language::German));
            lifted.heights.push(Message::new(
                format!("{en} is {is} high now instead of {was}."),
                format!("{de} ist jetzt {ist} hoch statt {war}."),
            ));
            wall.height = height;
            lifted.reach.insert(number, height);
        }
    }
}

/// Whether the floor lies over or under a side of the timber-framed wall.
fn is_along(floor: &FloorPlan, wall: &TimberwallPlan) -> bool {
    let sides = wall.sides().unwrap_or_default();
    sides.iter().any(|side| {
        let start = side.origin + side.along * side.lead;
        let end = start + side.along * wall.length_of(side);
        // Beside each face: a floor may end on the wall.
        [1.0, wall.rules.thickness - 1.0].into_iter().any(|depth| {
            let into = side.along.perp() * depth;
            passes(&floor.corners, start + into, end + into)
        })
    })
}

/// Whether a place lies in an outline or on its edge.
fn near_outline(ring: &[DVec2], at: DVec2) -> bool {
    let nexts = ring.iter().cycle().skip(1);
    inside(ring, at)
        || ring.iter().zip(nexts).any(|(from, to)| {
            let way = *to - *from;
            let share = (at - *from).dot(way) / way.length_squared().max(1.0);
            at.distance(*from + way * share.clamp(0.0, 1.0)) <= BESIDE
        })
}

/// How far the exit reaches into the floor (negative for a gap). In the frame of the last flight
/// the far edge runs from right to left. A corner or an edge beside the flight does not count.
fn past_edge(exit: &Frame, half: f64, opening: &Opening, floor: &FloorPlan) -> Option<f64> {
    // Both the joists and the floor boards keep this much further away on each side.
    let hole = Opening {
        length: opening.length + 2.0 * opening.clear,
        width: opening.width + 2.0 * opening.clear,
        ..*opening
    };
    let corners = corners_of(&hole).map(|p| exit.point_to_local(p.extend(0.0)));
    let mut edges = corners.iter().zip(corners.iter().cycle().skip(1));
    let edge = edges.find_map(|(a, b)| {
        if a.y > -half + LEVEL || b.y < half - LEVEL {
            return None;
        }
        // Measure on the stair axis, not at the middle of a wider opening.
        let slope = (b.x - a.x) / (b.y - a.y);
        (slope.abs() * 2.0 * half <= OUT_OF_SQUARE).then_some(a.x - slope * a.y)
    })?;
    // An opening can reach the outside of the floor, with no floor to step onto.
    let beyond = exit.point_to_world(DVec3::X * (edge + LEVEL));
    inside(&floor.corners, beyond.truncate()).then_some(-edge)
}

/// Only the change of height knows whether the stair met this opening before.
fn lost_edge(
    old: &Frame,
    new: &Frame,
    half: f64,
    house: &House,
    floors: &[FloorPlan],
) -> Option<f64> {
    let mut above = floors.iter().filter(|floor| {
        (floor.height_at(Surface::Top, new.origin().truncate()) - new.origin().z).abs() <= LEVEL
    });
    above.find_map(|floor| {
        let before = house.floors.get(&floor.number)?;
        if (before.height_at(Surface::Top, old.origin().truncate()) - old.origin().z).abs() > LEVEL
        {
            return None;
        }
        before.openings.iter().find_map(|met| {
            let was = past_edge(old, half, met, before).filter(|by| by.abs() <= AT_EDGE)?;
            let opening = floor.openings.iter().find(|opening| opening.id == met.id)?;
            past_edge(new, half, opening, floor).filter(|by| (by - was).abs() > LEVEL)
        })
    })
}

/// Says how many steps a stair of another height has, and where it ends if its run changes too.
fn new_steps(
    was: &StairPlan,
    is: &StairPlan,
    house: &House,
    floors: &[FloorPlan],
) -> Option<Message> {
    let (before, (count, rise)) = (was.steps().ok()?.0, is.steps().ok()?);
    let text = |language: Language| {
        let [height, rise] = [is.height, rise].map(|value| short(value, language));
        (is.title(language), height, rise)
    };
    let ((en, height, step), (de, height_de, step_de)) =
        (text(Language::English), text(Language::German));
    let (or, statt) = if count == before {
        (String::new(), String::new())
    } else {
        (format!(" instead of {before}"), format!(" statt {before}"))
    };
    let mut text = Message::new(
        format!("{en} goes up {height} now, in {count}{or} rises of {step}."),
        format!("{de} geht jetzt {height_de} hoch, mit {count}{statt} Steigungen von {step_de}."),
    );
    let run = |stair: &StairPlan| stair.measures().ok()?.get("run")?.as_f64();
    if let Some((old, new)) = run(was).zip(run(is))
        && (old - new).abs() > LEVEL
    {
        let old_run = (old * 10.0).round() / 10.0;
        let line = Line::new("stair.edit", t("Keep the run", "Lauflänge behalten"));
        let line = line.bare("stair", is.number).with("run", old_run);
        let (typed, getippt) = line.quoted();
        let [(old, new), (alt, neu)] = [Language::English, Language::German]
            .map(|language| (short(old, language), short(new, language)));
        text.en += &format!(" Its run is {new} instead of {old} now");
        text.de += &format!(" Die Lauflänge ist jetzt {neu} statt {alt}");
        let exit = |stair: &StairPlan| stair.output().ok().map(|output| output.exit);
        let exits = exit(was).zip(exit(is));
        let moved = exits
            .as_ref()
            .is_some_and(|(a, b)| a.origin().truncate().distance(b.origin().truncate()) > LEVEL);
        let distance = exits.and_then(|(a, b)| lost_edge(&a, &b, is.rules.beside(), house, floors));
        if let Some(by) = distance {
            let [far, weit] =
                [Language::English, Language::German].map(|lang| short(by.abs(), lang));
            if by.abs() < 0.05 {
                text.en += ". The stair now ends at the edge of the opening.";
                text.de += ". Die Treppe endet jetzt am Rand der Öffnung.";
            } else if by < 0.0 {
                text.en += &format!(". The stair ends {far} mm short of the edge of the opening.");
                text.de += &format!(". Die Treppe endet {weit} mm vor dem Rand der Öffnung.");
            } else {
                text.en += &format!(". The stair reaches {far} mm into the floor.");
                text.de += &format!(". Die Treppe ragt {weit} mm in die Decke.");
            }
        } else if moved {
            text.en += ", so it ends at another place.";
            text.de += ", die Treppe endet also an einer anderen Stelle.";
        } else {
            text.en.push('.');
            text.de.push('.');
        }
        text.en += &format!(" With {typed} it stays {old}.");
        text.de += &format!(" Mit {getippt} bleibt es bei {alt}.");
        text = text.going_on(line);
    }
    Some(text)
}

/// A length without needless places.
fn short(value: f64, language: Language) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    number(rounded, usize::from(rounded.fract() != 0.0), language)
}

impl Lifted {
    /// Refuses a height at which a timber-framed wall cannot be built, with the name of the wall and what stands against it.
    fn check_reach(&self, plans: &Plans) -> Result<(), CommandError> {
        for wall in timberwalls_of(plans) {
            let Some(height) = self.reach.get(&wall.number) else {
                continue;
            };
            if let Err(why) = wall.lay() {
                let [name, title] = [Language::English, Language::German].map(|l| wall.title(l));
                let [is, ist] = [Language::English, Language::German].map(|l| short(*height, l));
                return Err(CommandError::Refused(Message::new(
                    format!(
                        "{name} ends under the floor and would be {is} high: {} `lift_above=no` leaves everything above at its height.",
                        why.en
                    ),
                    format!(
                        "{title} endet unter der Decke und wäre dann {ist} hoch: {} „anheben=nein“ lässt alles darüber auf seiner Höhe.",
                        why.de
                    ),
                )));
            }
        }
        Ok(())
    }

    /// The timber-framed walls that only got another height.
    fn only_reach(&self) -> impl Iterator<Item = Unit> {
        let walls = self.reach.keys().map(|number| Unit::Timberwall(*number));
        walls.filter(|unit| !self.units.contains_key(unit))
    }

    /// The units with what to say of how far they went.
    fn told(&self) -> impl Iterator<Item = (Unit, f64)> {
        let units = self.units.iter();
        units.map(|(unit, by)| (*unit, self.tilted.get(unit).copied().unwrap_or(*by)))
    }

    /// The constructions that only went along.
    fn quiet(&self, plans: &Plans) -> BTreeSet<u64> {
        let only = plans.iter().filter(|(_, planned)| {
            let units = planned.recipe.units().into_iter();
            let recipes = || plans.values().map(|planned| &planned.recipe);
            let unit = |id| unit_in(&planned.recipe, id, recipes());
            units
                .map(unit)
                .all(|unit| unit.is_some_and(|unit| self.units.contains_key(&unit)))
                && !matches!(&planned.recipe, Recipe::Timberwall(own) if self.reach.contains_key(&own.number))
        });
        only.map(|(id, _)| *id).collect()
    }

    /// What was lifted, in one sentence: `Um 100 mit angehoben: Decke 1, Wand 5.` What went down gets one
    /// of its own. If `lift` says no, what was left where it was.
    fn say(&self, plans: &Plans, loose: &BTreeMap<ElementId, f64>, lift: bool) -> Vec<Message> {
        // By hundredths, so that rounding makes no second group.
        let place = |by: f64| (by * 100.0).round() as i64;
        let mut groups: BTreeMap<i64, Vec<(String, String)>> = BTreeMap::new();
        for (unit, by) in self.told() {
            let name = [Language::English, Language::German].map(|l| unit_name(plans, unit, l));
            groups.entry(place(by)).or_default().push(name.into());
        }
        let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
        for by in loose.values() {
            *counts.entry(place(*by)).or_default() += 1;
        }
        for (by, count) in counts {
            groups.entry(by).or_default().push((
                format!("{count} loose {}", plural(count, "timber", "timbers")),
                format!(
                    "{count} {}",
                    plural(count, "einzelnes Holz", "einzelne Hölzer")
                ),
            ));
        }
        if !lift {
            let far = too_far(&groups);
            let reach = self.only_reach().map(|unit| {
                let name = |language| unit_name(plans, unit, language);
                (name(Language::English), name(Language::German))
            });
            let names: Vec<(String, String)> =
                groups.into_values().flatten().chain(reach).collect();
            if names.is_empty() {
                return Vec::new();
            }
            let (en, de) = named(names.into_iter());
            let (far, weit) = far.map_or_else(Default::default, |far| (far.en, far.de));
            return vec![Message::new(
                format!("Stays at the height it had: {en}.{far} `lift_above=yes` takes it along."),
                format!("Bleibt auf der alten Höhe: {de}.{weit} „anheben=ja“ nimmt es mit."),
            )];
        }
        let (downs, ups): (Vec<_>, Vec<_>) = groups.into_iter().partition(|(by, _)| *by < 0);
        let lists = [
            (ups, "Raised", "angehoben"),
            (downs, "Lowered", "abgesenkt"),
        ];
        let lists = lists
            .into_iter()
            .filter(|(groups, _, _)| !groups.is_empty());
        let sentence = |(groups, raised, angehoben): (Vec<(i64, _)>, &str, &str)| {
            let (mut en, mut de) = (String::new(), String::new());
            for (by, names) in groups {
                let names: Vec<(String, String)> = names;
                let [by, um] = [Language::English, Language::German]
                    .map(|language| short(by.abs() as f64 / 100.0, language));
                let (names, namen) = named(names.into_iter());
                if en.is_empty() {
                    en = format!("{raised} by {by} along with it: {names}");
                    de = format!("Um {um} mit {angehoben}: {namen}");
                } else {
                    en += &format!("; by {by}: {names}");
                    de += &format!("; um {um}: {namen}");
                }
            }
            Message::new(en + ".", de + ".")
        };
        lists.map(sentence).collect()
    }

    fn value(&self, loose: &BTreeMap<ElementId, f64>) -> Value {
        let units = self.told().map(|(unit, by)| match unit {
            Unit::Wall(id) => json!({"wall": id, "by": by}),
            Unit::Floor(id) => json!({"floor": id, "by": by}),
            Unit::Roof(id) => json!({"roof": id, "by": by}),
            Unit::Stair(id) => json!({"stair": id, "by": by}),
            Unit::Canopy(id) => json!({"canopy": id, "by": by}),
            Unit::Railing(id) => json!({"railing": id, "by": by}),
            Unit::Timberwall(id) => json!({"timberwall": id, "by": by}),
        });
        let loose = loose
            .iter()
            .map(|(id, by)| json!({"element": id, "by": by}));
        let reach = self.reach.iter();
        let reach = reach.map(|(id, height)| json!({"timberwall": id, "height": height}));
        units.chain(reach).chain(loose).collect()
    }
}

/// How far what stayed lies from the height at which it belongs. The groups go by hundredths.
fn too_far(groups: &BTreeMap<i64, Vec<(String, String)>>) -> Option<Message> {
    let is_one = groups.len() == 1;
    let texts = groups.iter().map(|(by, names)| {
        let far = |language| short(by.abs() as f64 / 100.0, language);
        let (en, de) = if *by < 0 {
            ("high", "hoch")
        } else {
            ("low", "tief")
        };
        let en = format!("{} too {en}", far(Language::English));
        let de = format!("{} zu {de}", far(Language::German));
        if is_one {
            return (en, de);
        }
        let (own, eigene) = named(names.clone().into_iter());
        (format!("{en} ({own})"), format!("{de} ({eigene})"))
    });
    let texts: Vec<(String, String)> = texts.collect();
    (!texts.is_empty()).then(|| {
        let (en, de) = named(texts.into_iter());
        Message::new(
            format!(" It lies {en} now."),
            format!(" Es liegt jetzt {de}."),
        )
    })
}

/// What stood on walls or floors that were `moved` up or down by hand and is at its old height.
pub(crate) fn left_standing(
    doc: &Doc,
    moved: &BTreeSet<ElementId>,
    after: &Plans,
) -> Option<Message> {
    let before = doc.constructions.plans();
    let lifted = raise(&before, &mut after.clone());
    let units = lifted.units.keys().copied().chain(lifted.only_reach());
    let units = units.map(|unit| {
        let name = |language| unit_name(&before, unit, language);
        (name(Language::English), name(Language::German))
    });
    let loose = loose(&doc.model, &doc.constructions, &lifted, moved);
    // What only touches a floor from below stood on nothing that went.
    let stood = |id: &ElementId| {
        let bounds = doc.model.element(*id).and_then(|timber| timber.bounds());
        bounds.is_some_and(|own| lifted.grounds.iter().any(|ground| stands_on(&own, ground)))
    };
    let held = loose.stay.into_iter().filter(stood);
    let timbers: BTreeSet<ElementId> = loose.go.into_keys().chain(held).collect();
    let timbers = timbers.into_iter().map(|id| doc.model.called(id));
    let names: Vec<(String, String)> = units
        .chain(timbers.map(|name| (name.clone(), name)))
        .collect();
    if names.is_empty() {
        return None;
    }
    let (en, de) = named(names.into_iter());
    Some(Message::new(
        format!("Stays at the height it had: {en}."),
        format!("Bleibt auf der alten Höhe: {de}."),
    ))
}

/// What stood or lay on walls that went aside and is where it was, with the commands that bring it along.
pub(crate) struct LeftBehind {
    /// The note about it as it stands among the others.
    at: usize,
    /// The walls, in both languages.
    over: (String, String),
    units: Vec<(Unit, (String, String))>,
    /// The lines that bring it along, each for one of them or for several.
    commands: Vec<(Option<Unit>, Line)>,
    /// How far it lies from where it belongs, if nobody typed that.
    pub away: Option<Message>,
}

impl LeftBehind {
    /// What one line brings along, or nothing does.
    pub fn of(
        over: (String, String),
        units: Vec<(Unit, (String, String))>,
        line: Option<Line>,
    ) -> Self {
        Self {
            at: 0,
            over,
            units,
            commands: line.map(|line| (None, line)).into_iter().collect(),
            away: None,
        }
    }

    pub fn has(&self, unit: Unit) -> bool {
        self.units.iter().any(|(own, _)| *own == unit)
    }

    /// Names these too.
    pub fn name(
        &mut self,
        things: impl Iterator<Item = (Unit, (String, String))>,
        notes: &mut [Message],
    ) {
        for (unit, name) in things {
            if self.units.iter().all(|(known, _)| *known != unit) {
                self.units.push((unit, name));
            }
        }
        let note = self.say();
        if let Some(own) = notes.get_mut(self.at) {
            *own = note;
        }
    }

    /// Names these too, and instead of the lines for all that is `taken` along the one that does it.
    pub fn offer(
        &mut self,
        things: impl Iterator<Item = (Unit, (String, String))>,
        line: Line,
        taken: &Taken,
        notes: &mut [Message],
    ) {
        let is_taken = |unit: &Option<Unit>| unit.is_some_and(|unit| taken.has(unit));
        self.commands.retain(|(unit, _)| !is_taken(unit));
        self.commands.insert(0, (None, line));
        self.name(things, notes);
    }

    /// Names only those that are to be kept. If none is, there is no note.
    pub fn keep(mut self, keep: impl Fn(&Unit) -> bool, notes: &mut Vec<Message>) -> Option<Self> {
        self.units.retain(|(unit, _)| keep(unit));
        self.commands
            .retain(|(unit, _)| unit.as_ref().is_none_or(&keep));
        if self.units.is_empty() {
            if self.at < notes.len() {
                notes.remove(self.at);
            }
            return None;
        }
        let note = self.say();
        if let Some(own) = notes.get_mut(self.at) {
            *own = note;
        }
        Some(self)
    }

    /// Puts the note about it among the others.
    pub fn tell(mut self, notes: &mut Vec<Message>) -> Self {
        self.at = notes.len();
        notes.push(self.say());
        self
    }

    /// Says in the same note that the joists of this floor followed the walls, though its outline stayed. False if the
    /// floor is not named in it.
    pub fn followed(&mut self, joists: &Followed, notes: &mut [Message]) -> bool {
        let mut units = self.units.iter_mut();
        let floor = units.find(|(unit, _)| *unit == Unit::Floor(joists.floor));
        let Some((_, (en, de))) = floor else {
            return false;
        };
        let parts = joists.parts();
        *en += &format!(
            " (only its outline; its joists follow the walls: {})",
            parts.en
        );
        *de += &format!(
            " (nur der Umriss; ihre Balken folgen den Wänden: {})",
            parts.de
        );
        let note = self.say();
        if let Some(own) = notes.get_mut(self.at) {
            *own = note;
        }
        true
    }

    fn say(&self) -> Message {
        let (moved, moved_de) = &self.over;
        let (left, left_de) = named(self.units.iter().map(|(_, name)| name.clone()));
        let mut note = Message::new(
            format!("Over {moved}, this stays where it was: {left}."),
            format!("Über {moved_de} bleibt, wo es war: {left_de}."),
        );
        if let Some(away) = &self.away {
            note.en += &format!(" {}", away.en);
            note.de += &format!(" {}", away.de);
        }
        if !self.commands.is_empty() {
            let (en, de) = named(self.commands.iter().map(|(_, line)| line.quoted()));
            note.en += &format!(" To bring it along: {en}.");
            note.de += &format!(" Zum Nachziehen: {de}.");
        }
        // One button does it all or most of it; of several lines for one thing each, none would.
        match self.commands.as_slice() {
            [(_, line)] | [(None, line), ..] => note.going_on(line.clone()),
            _ => note,
        }
    }
}

/// Finds it, if walls went aside.
pub(crate) fn left_behind(before: &Plans, after: &Plans) -> Option<LeftBehind> {
    let (was, is) = (House::of(before), House::of(after));
    let went_aside = |(id, wall): &(&u32, &&Wall)| {
        let way = |from: DVec2, to: DVec2| (to - from).dot(inward(wall)).abs();
        let now = is.walls.get(*id);
        now.is_some_and(|now| way(wall.start, now.start).max(way(wall.end, now.end)) > TOUCH)
    };
    let aside = was.walls.iter().filter(went_aside);
    let aside: BTreeMap<u32, &Wall> = aside.map(|(id, wall)| (*id, *wall)).collect();
    if aside.is_empty() {
        return None;
    }
    let stack = Stack::of(before, &was);
    let under = |unit: &Unit| stack.under.get(unit).into_iter().flatten();
    // The walls that carry a wall or a floor, through one floor at most.
    let carriers = |unit: Unit| -> BTreeSet<u32> {
        let below = under(&unit).flat_map(|(below, _)| match (unit, below) {
            (Unit::Wall(upper), Unit::Floor(_)) => {
                let upper = was.walls.get(&upper).map(|wall| ring(wall));
                let carry = under(below).filter_map(|(lower, _)| match lower {
                    Unit::Wall(id) => Some(*id),
                    _ => None,
                });
                let is_over = |id: &u32| {
                    let lower = was.walls.get(id).map(|wall| ring(wall));
                    lower
                        .zip(upper.as_ref())
                        .is_some_and(|(a, b)| overlap(&a, b))
                };
                carry.filter(is_over).collect()
            }
            (Unit::Floor(floor), Unit::Wall(id)) => {
                // The end of a wall only comes near a floor that lies beside the house.
                let pair = was.floors.get(&floor).zip(was.walls.get(id));
                let lies_on = pair
                    .is_some_and(|(floor, wall)| meets(floor, wall) || hangs_beside(floor, wall));
                lies_on.then_some(*id).into_iter().collect()
            }
            (_, Unit::Wall(id)) => vec![*id],
            _ => Vec::new(),
        });
        below.filter(|id| aside.contains_key(id)).collect()
    };
    let mut moved: BTreeSet<u32> = BTreeSet::new();
    let mut left: Vec<Unit> = Vec::new();
    let mut commands: Vec<(Option<Unit>, Line)> = Vec::new();
    let label = t("Bring along", "Nachziehen");
    for (id, floor) in &was.floors {
        let below = carriers(Unit::Floor(*id));
        let stays = is
            .floors
            .get(id)
            .is_some_and(|now| now.corners == floor.corners);
        // A floor over a part of the house would get all of it.
        let whole = again_on_walls(before, floor);
        let is_whole = whole.is_some_and(|whole| !is_larger(&whole, &floor.corners));
        let again = again_on_walls(after, floor);
        // Over a wall inside the house it lies as it should.
        let is_right = again
            .as_ref()
            .is_some_and(|again| is_near(again, &floor.corners));
        if stays && !below.is_empty() && !is_right {
            moved.extend(below);
            left.push(Unit::Floor(*id));
            commands.extend(again.filter(|_| is_whole).map(|_| {
                let line = Line::new("floor.edit", label);
                let line = line.with("floor", *id).with("from_walls", true);
                (Some(Unit::Floor(*id)), line)
            }));
        }
    }
    for (id, wall) in &was.walls {
        let below = carriers(Unit::Wall(*id));
        let is_there = |now: &&Wall| (now.start, now.end) == (wall.start, wall.end);
        if below.is_empty() || !is.walls.get(id).is_some_and(is_there) {
            continue;
        }
        left.push(Unit::Wall(*id));
        let same = below
            .iter()
            .filter_map(|id| aside.get(id).zip(is.walls.get(id)));
        let mut same = same.filter(|(lower, _)| {
            lower.start.distance(wall.start) <= TOUCH && lower.end.distance(wall.end) <= TOUCH
        });
        if let Some((_, now)) = same.next() {
            let [start, end] = [now.start, now.end]
                .map(|point| json!(point.to_array().map(|v| (v * 10.0).round() / 10.0 + 0.0)));
            let line = Line::new("wall.edit", label).bare("wall", *id);
            let line = line.with("start", start).with("end", end);
            commands.push((Some(Unit::Wall(*id)), line));
        }
        moved.extend(below);
    }
    for roof in roofs_of(before) {
        let mut now = roofs_of(after).filter(|now| now.number == roof.number);
        if now.next().is_none_or(|now| now.corners != roof.corners) {
            continue;
        }
        let sides: Vec<(Foot, bool)> = feet(roof).zip(roof.sides.iter().map(|s| s.gable)).collect();
        let carries = |wall: &Wall| {
            sides.iter().any(|(foot, is_gable)| {
                let over = wall_top(wall) - foot.base;
                let reaches = over.abs() <= LEVEL || *is_gable && over > 0.0;
                reaches && overlap(&ring(wall), &foot.ring())
            })
        };
        // Or it stands on a floor that lies on the wall.
        let on_floor = |id: &u32, wall: &Wall| {
            let mut floors = was.floors.iter();
            floors.any(|(floor, plan)| {
                carriers(Unit::Floor(*floor)).contains(id)
                    && sides.iter().any(|(foot, _)| {
                        (plan.height_at(Surface::Top, wall.start) - foot.base).abs() <= LEVEL
                            && overlap(&ring(wall), &foot.ring())
                    })
            })
        };
        let below = aside
            .iter()
            .filter(|(id, wall)| carries(wall) || on_floor(id, wall));
        let below: Vec<u32> = below.map(|(id, _)| *id).collect();
        if !below.is_empty() {
            moved.extend(below);
            left.push(Unit::Roof(roof.number));
            let number = roof.number;
            let on_walls = |plans: &Plans| {
                let mut roof = roof.clone();
                lay_on_walls(&mut roof, plans).ok().map(|_| roof.corners)
            };
            let whole = on_walls(before);
            let is_whole = whole.is_some_and(|whole| !is_larger(&whole, &roof.corners));
            commands.extend((is_whole && on_walls(after).is_some()).then(|| {
                let line = Line::new("roof.edit", label);
                let line = line.with("roof", number).with("from_walls", true);
                (Some(Unit::Roof(number)), line)
            }));
        }
    }
    if left.is_empty() {
        return None;
    }
    let name = |unit: Unit| -> (String, String) {
        let languages = [Language::English, Language::German];
        languages
            .map(|language| unit_name(before, unit, language))
            .into()
    };
    let moved: Vec<_> = moved.into_iter().map(|id| name(Unit::Wall(id))).collect();
    Some(LeftBehind {
        at: 0,
        over: named(moved.into_iter()),
        units: left.into_iter().map(|unit| (unit, name(unit))).collect(),
        commands,
        away: None,
    })
}

pub(crate) fn unit_name(plans: &Plans, unit: Unit, language: Language) -> String {
    let name = match unit {
        Unit::Wall(id) => {
            let mut plans = plans_of(plans).filter(|(_, plan)| plan.wall(id).is_some());
            plans.next().map(|(_, plan)| plan.wall_name(id, language))
        }
        Unit::Floor(id) => {
            let mut floors = floors_of(plans).filter(|floor| floor.number == id);
            floors.next().map(|floor| floor.title(language))
        }
        Unit::Roof(id) => {
            let mut roofs = roofs_of(plans).filter(|roof: &&RoofPlan| roof.number == id);
            roofs.next().map(|roof| roof.title(language))
        }
        Unit::Stair(id) => {
            let mut stairs = stairs_of(plans).filter(|stair| stair.number == id);
            stairs.next().map(|stair| stair.title(language))
        }
        Unit::Canopy(id) => {
            let mut canopies = canopies_of(plans).filter(|own| own.number == id);
            canopies.next().map(|own| own.title(language))
        }
        Unit::Railing(id) => {
            let mut railings = railings_of(plans).filter(|railing| railing.number == id);
            railings.next().map(|railing| railing.title(language))
        }
        Unit::Timberwall(id) => {
            let mut walls = timberwalls_of(plans).filter(|own| own.number == id);
            walls.next().map(|own| own.title(language))
        }
    };
    name.unwrap_or_default()
}

/// What goes up and down as one with the unit of this number. A window goes with its wall, if it still has one.
fn unit_in<'a>(
    recipe: &Recipe,
    number: u32,
    mut all: impl Iterator<Item = &'a Recipe>,
) -> Option<Unit> {
    Some(match recipe {
        Recipe::Walls(_) => Unit::Wall(number),
        Recipe::Floor(_) => Unit::Floor(number),
        Recipe::Roof(_) => Unit::Roof(number),
        Recipe::Stair(_) => Unit::Stair(number),
        Recipe::Canopy(_) => Unit::Canopy(number),
        Recipe::Railing(_) => Unit::Railing(number),
        Recipe::Timberwall(_) => Unit::Timberwall(number),
        Recipe::Window(window) => {
            let opening = window.opening?;
            let wall = all.find_map(|recipe| match recipe {
                Recipe::Walls(walls) => {
                    let mut openings = walls.set.openings.iter();
                    openings.find(|own| own.id.0 == opening).map(|own| own.wall)
                }
                _ => None,
            });
            Unit::Wall(wall?.0)
        }
    })
}

/// Loose timbers above a change: which go along and by how much, and which stay although they touch what
/// goes.
#[derive(Default)]
struct Loose {
    go: BTreeMap<ElementId, f64>,
    stay: BTreeSet<ElementId>,
}

fn touch(a: &Aabb, b: &Aabb) -> bool {
    (a.min - DVec3::splat(TOUCH)).cmple(b.max).all()
        && (b.min - DVec3::splat(TOUCH)).cmple(a.max).all()
}

fn stands_on(timber: &Aabb, ground: &Ground) -> bool {
    let (low, high) = (timber.min.truncate(), timber.max.truncate());
    let (across, back) = (DVec2::new(high.x, low.y), DVec2::new(low.x, high.y));
    (timber.min.z - ground.z).abs() <= TOUCH
        && (passes(&ground.ring, low, high) || passes(&ground.ring, across, back))
}

/// Timbers that touch or are joined go together. They go if they stand on what goes, all by the same, and
/// touch nothing else that stays. What was `moved` by hand is not asked for and holds nothing.
fn loose(
    model: &Model,
    constructions: &Constructions,
    lifted: &Lifted,
    moved: &BTreeSet<ElementId>,
) -> Loose {
    let mut found = Loose::default();
    if lifted.grounds.is_empty() {
        return found;
    }
    let owners = constructions.owners();
    let unit_of = |id: &ElementId| -> Option<Unit> {
        let (construction, unit) = owners.get(id)?;
        let construction = constructions.iter().find(|own| own.id == *construction)?;
        let recipes = constructions.iter().map(|own| &own.recipe);
        unit_in(&construction.recipe, *unit, recipes)
    };
    let lowest = lifted.grounds.iter().map(|ground| ground.z);
    let lowest = lowest.fold(f64::MAX, f64::min) - TOUCH;
    let boxes = model
        .elements()
        .filter_map(|(id, element)| Some((id, element.bounds()?)));
    let high = boxes.filter(|(_, bounds)| bounds.max.z > lowest);
    let high = high.filter(|(id, _)| owners.contains_key(id) || !moved.contains(id));
    let (parts, timbers): (Vec<_>, Vec<_>) = high.partition(|(id, _)| owners.contains_key(id));
    if timbers.is_empty() {
        return found;
    }
    let joined = partners(model);
    let timbers: BTreeMap<ElementId, Aabb> = timbers.into_iter().collect();
    let mut open: BTreeSet<ElementId> = timbers.keys().copied().collect();
    while let Some(first) = open.pop_first() {
        let mut group = vec![first];
        let mut next = 0;
        let mut steps: Vec<f64> = Vec::new();
        let mut is_held = false;
        while let Some(id) = group.get(next).copied() {
            next += 1;
            let Some(bounds) = timbers.get(&id) else {
                // Joined to a timber far below.
                is_held |= !owners.contains_key(&id);
                continue;
            };
            is_held |= bounds.min.z < lowest;
            let grounds = lifted
                .grounds
                .iter()
                .filter(|ground| stands_on(bounds, ground));
            steps.extend(grounds.map(|ground| ground.by));
            let mates = joined.get(&id);
            let is_mate = |other: &ElementId| mates.is_some_and(|mates| mates.contains(other));
            for (part, _) in parts
                .iter()
                .filter(|(part, other)| is_mate(part) || touch(bounds, other))
            {
                match unit_of(part) {
                    Some(unit) if lifted.units.contains_key(&unit) => {
                        steps.extend(lifted.units.get(&unit));
                    }
                    // On top of it the timber stands, and that is counted already.
                    Some(unit) if lifted.changed.contains(&unit) => {}
                    _ if moved.contains(part) => {}
                    _ => is_held = true,
                }
            }
            let near = timbers.iter().filter(|(_, other)| touch(bounds, other));
            let near = near
                .map(|(id, _)| *id)
                .chain(mates.into_iter().flatten().copied());
            for other in near.collect::<BTreeSet<_>>() {
                if open.remove(&other) {
                    group.push(other);
                } else if !timbers.contains_key(&other) && !owners.contains_key(&other) {
                    is_held = true;
                }
            }
        }
        let Some(by) = steps.iter().copied().reduce(f64::max) else {
            continue;
        };
        if is_held || steps.iter().any(|step| (step - by).abs() > LEVEL) {
            found.stay.extend(group);
        } else {
            found.go.extend(group.into_iter().map(|id| (id, by)));
        }
    }
    found
}

/// The elements with which each one has joints.
fn partners(model: &Model) -> HashMap<ElementId, BTreeSet<ElementId>> {
    let mut partners: HashMap<ElementId, BTreeSet<ElementId>> = HashMap::new();
    for joint in model.joints() {
        let elements = joint.elements();
        for one in &elements {
            let others = elements.iter().filter(|other| *other != one).copied();
            partners.entry(*one).or_default().extend(others);
        }
    }
    partners
}

impl Session {
    /// Changes walls or floors as one undo step and takes along what stands on them, unless `lift` says
    /// no: then the answer names it. If `take` says so, what lies on walls goes aside with them. `answer` gives the value when everything is where it belongs.
    pub(crate) fn edit_lifting(
        &mut self,
        name: Message,
        (lift, take): (bool, bool),
        groups: &Wanted,
        change: impl FnOnce(&mut Plans) -> Result<(), CommandError>,
        answer: impl FnOnce(&mut Plans) -> Result<Value, CommandError>,
    ) -> Result<Outcome, CommandError> {
        let language = self.names_in;
        self.edit(name, None, move |doc: &mut Doc, outcome| {
            groups.store(doc);
            let before = doc.plans_for_edit();
            let mut plans = before.clone();
            change(&mut plans)?;
            let mut lifted = if lift {
                raise_from(&before, &mut plans, &doc.aloft)
            } else {
                raise_from(&before, &mut plans.clone(), &doc.aloft)
            };
            if lift {
                lifted.check_reach(&plans)?;
            }
            let alone = Alone::of(take, doc, || Change::to(plans.clone()));
            let taken = if take {
                match along::take(&before, &mut plans, &doc.strays) {
                    Ok(taken) => taken,
                    Err(why) => return Err(alone.refuse(why)),
                }
            } else {
                Taken::default()
            };
            let none = BTreeSet::new();
            let loose = loose(&doc.model, &doc.constructions, &lifted, &none);
            outcome.value = answer(&mut plans)?;
            // First what no longer fits, then what went along, then the remarks of the constructions.
            let mut list = lifted.say(&plans, &loose.go, lift);
            if !lift {
                outcome.notes.append(&mut list);
            }
            // Test bearing with the wall tops that rework will fit to the measured floor.
            // Keep the original plans for rework itself, including its notices of lost ties.
            let mut fitted;
            let contacts = if floors_of(&plans).any(|floor| floor.slope.is_some())
                || plans_of(&plans).any(|(_, plan)| !plan.under_floor.is_empty())
            {
                fitted = plans.clone();
                let old: Vec<_> = before.values().map(|plan| &plan.recipe).collect();
                crate::floor_follow::follow(&mut fitted, &old, &mut Vec::new());
                &fitted
            } else {
                &plans
            };
            // Of these the remarks say what lies above them.
            let told = resting::told_walls(&before, contacts);
            lifted.short.retain(|wall| !told.contains(wall));
            if lift && !lifted.short.is_empty() {
                let (en, de) = gables::listed(&lifted.short);
                outcome.notes.push(Message::new(
                    format!("Does not reach what lay on it any more: {en}."),
                    format!("Reicht nicht mehr bis zu dem, was darauf lag: {de}."),
                ));
            }
            outcome.notes.extend(remarks(&before, contacts));
            outcome.notes.extend(stayed_roofs(&before, &plans));
            let place_of_stay = outcome.notes.len();
            outcome.notes.extend(stair_room::remarks(&before, &plans));
            outcome.notes.extend(railing_edge::remarks(&before, &plans));
            let renamed = speak(doc, &mut plans, &before, language);
            let mut change = Change::to(plans);
            change.takes = take;
            if lift {
                change.quiet = lifted.quiet(&change.plans);
                list.append(&mut lifted.heights);
                change.along = list;
            }
            if !taken.is_empty() {
                change.quiet.extend(taken.quiet(&change.plans));
                change.along.extend(taken.notes.iter().cloned());
                if let Some(value) = outcome.value.as_object_mut() {
                    value.insert("along".into(), taken.value());
                }
            }
            let was = doc.model.clone();
            let done = rework(doc, change, &mut outcome.notes);
            done.map_err(|error| alone.refuse(error))?;
            say_renamed(doc, renamed, &mut outcome.notes);
            if !lift {
                return go_along(doc, &was, &mut outcome.notes);
            }
            let gone = settle_free(doc, &was, &loose.go)?;
            move_loose(doc, &loose.go, &mut outcome.notes)?;
            say_gone_along(&doc.model, &gone, &mut outcome.notes);
            // Only now it is known which ones did not go along with a joint.
            if let Some(note) = say_stay(&was, &doc.model, &loose.stay) {
                let at = place_of_stay.min(outcome.notes.len());
                outcome.notes.insert(at, note);
            }
            if let Some(value) = outcome.value.as_object_mut()
                && !(lifted.units.is_empty() && lifted.reach.is_empty() && loose.go.is_empty())
            {
                value.insert("lifted".into(), lifted.value(&loose.go));
            }
            say_left_behind(&was, doc, &loose.stay, &mut outcome.notes);
            Ok(())
        })
    }
}

/// Names the loose timbers that are where they were.
fn say_stay(was: &Model, model: &Model, stay: &BTreeSet<ElementId>) -> Option<Message> {
    let is_same = |id: &&ElementId| {
        let pair = was.element(**id).zip(model.element(**id));
        pair.is_some_and(|(was, is)| was.frame == is.frame)
    };
    let names = stay.iter().filter(is_same).map(|id| model.called(*id));
    let names: Vec<(String, String)> = names.map(|name| (name.clone(), name)).collect();
    if names.is_empty() {
        return None;
    }
    let (en, de) = named(names.into_iter());
    Some(Message::new(
        format!("Loose timbers that do not stand on it alone stay where they are: {en}."),
        format!("Einzelne Hölzer, die nicht nur darauf stehen, bleiben, wo sie sind: {de}."),
    ))
}

fn move_loose(
    doc: &mut Doc,
    go: &BTreeMap<ElementId, f64>,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let mut by_height: Vec<(f64, Vec<ElementId>)> = Vec::new();
    for (id, by) in go {
        match by_height.iter_mut().find(|(height, _)| height == by) {
            Some((_, ids)) => ids.push(*id),
            None => by_height.push((*by, vec![*id])),
        }
    }
    for (by, ids) in by_height {
        let before = doc.model.clone();
        let up = DVec3::Z * by;
        doc.model.move_elements(&ids, up).map_err(model_error)?;
        settle_moved(doc, &before, &ids, notes)?;
    }
    Ok(())
}
