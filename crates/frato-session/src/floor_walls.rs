//! The walls that a floor lies on and those that stand on it. They come from the drawing after every
//! change of a construction, so that a joist on a wall goes where the wall goes. Specification:
//! `docs/specs/floor.md`, section 2.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number, plural};
use frato_floor::{AlongWalls, Division, MAX_WALLS, Role, Support};
use frato_geom::{DVec2, DVec3};
use frato_timber::{Element, Kind};
use frato_wall::Wall;

use crate::floor_girders::{follow_walls, twin};
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floors::{EVEN, floors_of};
use crate::lifting::{Unit, unit_name};
use crate::recipe::{Built, Plans, Recipe};
use crate::wall_outline::{inside, studs};
use crate::wall_plan::{WallPlan, direction, inward};
use crate::walls::{plans_of, walls_of};

/// So much may lie between a wall and the floor: strips, shims, a thin layer.
const GAP: f64 = 50.0;
/// A part that went less than this is where it was.
const SAME: f64 = 0.1;
/// Two walls that meet at less than this (sine of the angle) do not end at each other.
const FLAT: f64 = 0.2;

/// The walls of one set, and how near they have to be to meet.
struct Neighbours<'a> {
    walls: &'a [Wall],
    tolerance: f64,
}

/// Lets every floor know its walls. One that lies on none and carries none keeps those it knew: so its
/// timbers stay when it is copied without its walls, or outlives them. Girders that end at a wall go along with it since
/// the constructions were as `before`.
pub(crate) fn look_around(
    mut plans: Plans,
    before: &[&Recipe],
    meant: Option<&BTreeSet<u32>>,
    notes: &mut Vec<Message>,
) -> Plans {
    let found: Vec<_> = plans
        .iter()
        .filter_map(|(id, plan)| {
            let Recipe::Floor(floor) = &plan.recipe else {
                return None;
            };
            let n = floor.number;
            let marked = plans.building.mark("floor", n).is_some();
            if marked && meant.is_some_and(|ids| !ids.contains(&n)) {
                return None;
            }
            let walls = supports(&plans, floor);
            if marked && meant.is_none() {
                // A newly numbered marked floor is a copy, with its own saved bearings.
                let was = twin(floor, before)?;
                if frato_timber::line::rigid(&was.corners, &floor.corners) {
                    if plans.building.present("floor", n)
                        && changed_bearings(&plans, before, was, floor, &walls)
                    {
                        notes.push(Message::new(
                            format!("Floor {n} is marked and keeps its joists. Check the bearings."),
                            format!("Decke {n} ist gekennzeichnet und behält ihre Balken. Auflager prüfen."),
                        ));
                    }
                    // Raising the supporting storey lifts the floor but not the ground.
                    let ground = foot(&plans, &walls).filter(|z| *z != floor.foot)?;
                    return Some((*id, None, Some(ground)));
                }
            }
            // No walls in a detached copy is not the same as losing the last bearing to demolition.
            if walls.is_empty()
                && floor
                    .walls
                    .iter()
                    .all(|w| plans.building.present("wall", w.id))
            {
                return None;
            }
            let foot = foot(&plans, &walls);
            Some((*id, Some(walls), foot))
        })
        .collect();
    for (id, walls, foot) in found {
        if let Some(Recipe::Floor(floor)) = plans.get_mut(&id).map(|plan| &mut plan.recipe) {
            if let Some(walls) = walls {
                follow_walls(floor, before, &walls);
                floor.walls = walls;
            }
            floor.foot = foot.unwrap_or(floor.foot);
        }
    }
    plans
}

/// The height at which posts under a floor stand: where the lowest of the walls that carry it does.
fn foot(plans: &Plans, walls: &[Support]) -> Option<f64> {
    let carrying: BTreeSet<u32> = walls.iter().filter(|w| !w.on_top).map(|w| w.id).collect();
    let walls = walls_of(plans).filter(|wall| carrying.contains(&wall.id.0));
    walls.map(|wall| wall.base).reduce(f64::min)
}

/// The walls that carry a floor and those that stand on it.
pub(crate) fn supports(plans: &Plans, floor: &FloorPlan) -> Vec<Support> {
    supports_in(plans, floor, plans_of(plans).map(|(_, p)| p))
}

/// Compare the two drawings, not the bearings frozen in the surveyed floor.
/// A change of mark has already been reported by the marking command.
fn changed_bearings(
    plans: &Plans,
    before: &[&Recipe],
    was: &FloorPlan,
    now: &FloorPlan,
    walls: &[Support],
) -> bool {
    let old = before.iter().filter_map(|r| match r {
        Recipe::Walls(plan) => Some(plan),
        _ => None,
    });
    let old = supports_in(plans, was, old);
    let ([a, b, ..], [c, d, ..]) = (was.corners.as_slice(), now.corners.as_slice()) else {
        return false;
    };
    old.len() != walls.len()
        || old.iter().zip(walls).any(|(x, y)| {
            (x.id, x.on_top) != (y.id, y.on_top)
                || (x.width - y.width).abs() > 1e-6
                || (x.left - y.left).abs() > 1e-6
                || (x.right - y.right).abs() > 1e-6
                || !frato_timber::line::rigid(&[*a, *b, x.from, x.to], &[*c, *d, y.from, y.to])
        })
}

fn supports_in<'a>(
    plans: &Plans,
    floor: &FloorPlan,
    sets: impl Iterator<Item = &'a WallPlan>,
) -> Vec<Support> {
    let (low, high) = extent(floor.corners.iter().copied());
    let mut found = Vec::new();
    for plan in sets {
        let set = &plan.set;
        let near = Neighbours {
            walls: &set.walls,
            tolerance: set.junction_tolerance.max(1.0),
        };
        for wall in set
            .walls
            .iter()
            .filter(|w| plans.building.present("wall", w.id.0))
        {
            let Some(on_top) = place(floor, wall) else {
                continue;
            };
            let support = support(wall, &near, on_top);
            let (from, to) = extent([support.from, support.to].into_iter());
            let half = if wall_top(wall) > floor.height_at(Surface::Bottom, wall.start) + EVEN {
                // A floor between walls ends at what they have on the inside of their studs.
                support.left.max(support.right)
            } else {
                support.width / 2.0
            };
            let half = DVec2::splat(half + 1.0);
            let is_near = (from - half).cmplt(high).all() && low.cmplt(to + half).all();
            let is_sound = support.width > 0.0 && support.from.distance(support.to) > 1.0;
            if is_near && is_sound {
                found.push(support);
            }
        }
    }
    found.sort_by_key(|wall: &Support| wall.id);
    found.truncate(MAX_WALLS);
    found
}

/// Says of a floor whose joists are to be in pieces over every wall which walls end too low for that and by how much, or
/// that no wall divides them. None if all is as it is wanted.
pub(crate) fn undivided(plans: &Plans, floor: &FloorPlan) -> Option<Message> {
    if !floor.rules.split {
        return None;
    }
    // Only the joists, and none that a wall along them would bring.
    let mut bare = floor.clone();
    bare.rules.along_walls = AlongWalls::None;
    bare.division = Division::default();
    (bare.above, bare.below, bare.between) = (Vec::new(), Vec::new(), Vec::new());
    let further = |floor: &FloorPlan| -> Option<usize> {
        let members = floor.worked_out().ok()?.members;
        let joists = members.iter().filter(|own| own.role != Role::Girder);
        // The keys of the pieces behind the first one.
        Some(joists.filter(|own| own.key.contains('+')).count())
    };
    let now = further(&bare)?;
    let bottom = floor.lowest(Surface::Bottom);
    // A wall that carries a floor below this one ends where it should, also if others go on up to this one.
    let lower = floors_of(plans).filter(|other| other.lowest(Surface::Top) < bottom);
    let lower = lower.flat_map(|other| &other.walls);
    let done: BTreeSet<u32> = lower.filter(|w| !w.on_top).map(|w| w.id).collect();
    let mut low: Vec<(u32, f64)> = Vec::new();
    for (_, plan) in plans_of(plans) {
        let near = Neighbours {
            walls: &plan.set.walls,
            tolerance: plan.set.junction_tolerance.max(1.0),
        };
        // Those of the storeys below end where this one begins.
        let short = plan.set.walls.iter().filter(|wall| {
            let top = wall_top(wall);
            plans.building.present("wall", wall.id.0)
                && top > floor.foot + EVEN
                && top < bottom - GAP
                && !done.contains(&wall.id.0)
        });
        for wall in short {
            let mut with = bare.clone();
            with.walls.push(support(wall, &near, false));
            if further(&with).is_some_and(|count| count > now) {
                low.push((wall.id.0, bottom - wall_top(wall)));
            }
        }
    }
    let [en, de] = [Language::English, Language::German].map(|language| floor.title(language));
    if low.is_empty() {
        return (now == 0).then(|| {
            Message::new(
                format!("The joists of {en} stay whole: no inner wall across them ends at their underside."),
                format!("Die Balken von {de} laufen durch: Keine Innenwand quer zu ihnen endet an ihrer Unterseite."),
            )
        });
    }
    let listed = |language, by: &str| {
        let walls = low.iter().map(|(id, gap)| {
            let gap = (gap * 10.0).round() / 10.0;
            let gap = number(gap, usize::from(gap.fract() != 0.0), language);
            format!("{} {by} {gap}", unit_name(plans, Unit::Wall(*id), language))
        });
        walls.collect::<Vec<_>>().join(", ")
    };
    Some(Message::new(
        format!(
            "The joists of {en} stay whole over what ends too low for them: {}.",
            listed(Language::English, "by")
        ),
        format!(
            "Die Balken von {de} laufen durch, wo eine Wand zu tief endet: {}.",
            listed(Language::German, "um")
        ),
    ))
}

fn extent(points: impl Iterator<Item = DVec2>) -> (DVec2, DVec2) {
    let start = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    points.fold(start, |(low, high), point| {
        (low.min(point), high.max(point))
    })
}

/// How high the studs of a wall reach.
pub(crate) fn wall_top(wall: &Wall) -> f64 {
    if wall.line.is_empty() {
        studs(wall, direction(wall).perp()).1
    } else {
        wall.base + wall.highest()
    }
}

/// Whether the wall carries the floor (`false`) or stands on it (`true`); none if it does neither. A
/// floor between walls hangs on those beside it.
fn place(floor: &FloorPlan, wall: &Wall) -> Option<bool> {
    if floor.slope.is_some() {
        use crate::floor_plan::Surface;
        if (floor.height_at(Surface::Top, wall.start) - wall.base).abs() < EVEN {
            return Some(true);
        }
        if wall.cross.top.is_some()
            && wall.line.first().is_some_and(|p| {
                (floor.height_at(Surface::Bottom, wall.start) - wall.base - p.y).abs() < EVEN
            })
        {
            return Some(false);
        }
        return None;
    }
    let (bottom, height) = (
        floor.height_at(Surface::Bottom, wall.start),
        floor.rules.joist.height,
    );
    let top = wall_top(wall);
    let is_beside = || {
        // The base line can be the edge of the floor.
        let left = direction(wall).perp();
        let ([right_face, left_face], _) = studs(wall, left);
        let middle = wall.start.midpoint(wall.end) + left * f64::midpoint(right_face, left_face);
        wall.base < bottom && top > bottom && !inside(&floor.corners, middle)
    };
    if (bottom - GAP..=bottom + EVEN).contains(&top) || is_beside() {
        Some(false)
    } else {
        (bottom + height - EVEN..=floor.height_at(Surface::Top, wall.start) + GAP)
            .contains(&wall.base)
            .then_some(true)
    }
}

fn support(wall: &Wall, near: &Neighbours, on_top: bool) -> Support {
    let along = direction(wall);
    let left = along.perp();
    let ([right_face, left_face], _) = studs(wall, left);
    let middle = f64::midpoint(right_face, left_face);
    // The base line is one face of the wall.
    let (first, second) = whole(wall, left);
    let line = |end: DVec2, way: DVec2| end + left * middle + way * near.beyond(wall, end, way);
    Support {
        id: wall.id.0,
        from: line(wall.start, -along),
        to: line(wall.end, along),
        width: left_face - right_face,
        left: second - middle,
        right: middle - first,
        on_top,
    }
}

/// From the base line to both faces of the wall with all its layers, the lower one first.
fn whole(wall: &Wall, out: DVec2) -> (f64, f64) {
    let across = inward(wall).dot(out) * wall.thickness();
    (across.min(0.0), across.max(0.0))
}

impl Neighbours<'_> {
    /// How far the wall goes on beyond its base line until the outer face of the studs that it ends at.
    fn beyond(&self, wall: &Wall, end: DVec2, way: DVec2) -> f64 {
        let others = self.walls.iter().filter(|other| other.id != wall.id);
        let faces = others.filter_map(|other| {
            let (along, away) = (direction(other), end - other.start);
            let normal = along.perp();
            let across = way.dot(normal);
            let reach = -self.tolerance..=other.length() + self.tolerance;
            let meets =
                away.dot(normal).abs() <= self.tolerance && reach.contains(&away.dot(along));
            (meets && across.abs() > FLAT).then(|| {
                let normal = normal * across.signum();
                let ([_, far], _) = studs(other, normal);
                (far - away.dot(normal)) / across.abs()
            })
        });
        faces.fold(0.0, f64::max)
    }
}

/// The parts of a floor by their keys, as it was or as it is.
fn own_parts<'a>(
    built: &'a Built,
    (was, is): (&FloorPlan, &FloorPlan),
) -> BTreeMap<&'a str, &'a Element> {
    let own = built.parts.iter();
    own.filter(|part| is.owns(&part.key) || was.owns(&part.key))
        .map(|part| (part.key.as_str(), &part.element))
        .collect()
}

/// Whether a part lies somewhere else or has another length.
fn went(was: &Element, is: &Element) -> bool {
    let far = |element: &Element| {
        let length = match &element.kind {
            Kind::Beam { length, .. } => *length,
            Kind::Panel { .. } | Kind::Body(_) => 0.0,
        };
        element.frame.origin() + element.frame.x() * length
    };
    let is_same = |a: DVec3, b: DVec3| a.distance(b) < SAME;
    !is_same(was.frame.origin(), is.frame.origin()) || !is_same(far(was), far(is))
}

/// A floor whose timbers followed the walls although nobody changed the floor. Its outline is as it was.
pub(crate) struct Followed {
    pub floor: u32,
    title: [String; 2],
    more: usize,
    less: usize,
    /// Those that are still there, somewhere else or with another length.
    moved: usize,
}

impl Followed {
    pub fn of(was: &Recipe, is: &Recipe, old: &Built, new: &Built) -> Option<Self> {
        let (Recipe::Floor(was), Recipe::Floor(is)) = (was, is) else {
            return None;
        };
        let same = FloorPlan {
            walls: is.walls.clone(),
            foot: is.foot,
            girders: is.girders.clone(),
            ..(**was).clone()
        };
        if was.walls == is.walls && was.foot == is.foot || same != **is {
            return None;
        }
        let (old, new) = (own_parts(old, (was, is)), own_parts(new, (was, is)));
        let is_new = |key: &&&str| !old.contains_key(**key);
        let more = new.keys().filter(is_new).count();
        let stayed = old
            .iter()
            .filter_map(|(key, was)| Some((*was, *new.get(key)?)));
        let stayed: Vec<(&Element, &Element)> = stayed.collect();
        let less = old.len() - stayed.len();
        let moved = stayed.iter().filter(|(was, is)| went(was, is)).count();
        (more + less + moved > 0).then(|| Self {
            floor: is.number,
            title: [Language::English, Language::German].map(|language| is.title(language)),
            more,
            less,
            moved,
        })
    }

    /// How many parts came, went, and are somewhere else.
    pub fn parts(&self) -> Message {
        let (more, less) = (self.more, self.less);
        let mut parts = Message::new(
            format!(
                "{more} new {}, {less} removed",
                plural(more, "part", "parts")
            ),
            format!(
                "{more} {}, {less} entfernt",
                plural(more, "Teil neu", "Teile neu")
            ),
        );
        if self.moved > 0 {
            parts.en += &format!(", {} moved or of another length", self.moved);
            parts.de += &format!(", {} verschoben oder anders lang", self.moved);
        }
        parts
    }

    pub fn say(&self) -> Message {
        let ([title, title_de], parts) = (&self.title, self.parts());
        Message::new(
            format!("The joists of {title} follow the walls: {}.", parts.en),
            format!("Die Balken von {title_de} folgen den Wänden: {}.", parts.de),
        )
    }
}
