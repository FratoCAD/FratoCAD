//! What lies on a wall goes aside with it, if somebody wants that: the walls right above, the sides of floors and roofs.
//! What goes by which wall is asked of the geometry before the change. What was left behind is kept in the drawing, for
//! afterwards geometry does not tell it any more. Specification: `docs/specs/floor.md`, section 7.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Language, Message, Outcome, ParamSpec,
};
use frato_geom::DVec2;
use frato_timber::MAX_COORDINATE;
use frato_wall::{JunctionKind, Wall, WallId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::boards::short;
use crate::braces::go_along;
use crate::commands::refused;
use crate::constructions::{Change, named, rework};
use crate::doc::{Doc, lenient, listed};
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floor_walls::{supports, wall_top};
use crate::floors::floors_of;
use crate::lifting::{Aloft, LeftBehind, Unit, overlap, ring, unit_name};
use crate::modules::Module;
use crate::neighbours::{has_moved, stays_behind, stretch};
use crate::onward::Line;
use crate::params::Args;
use crate::railing_edge;
use crate::reason;
use crate::recipe::{Plans, Recipe};
use crate::roof_plan::RoofPlan;
use crate::roofs::roofs_of;
use crate::session::Session;
use crate::specs::{spec, t};
use crate::stacking::{feet, is_on_floor, meets, remarks};
use crate::stair_room;
use crate::stairs::stairs_of;
use crate::wall_outline::{pushed_out, studs};
use crate::wall_plan::{direction, inward};
use crate::walls::{count, flag, plans_of, walls_of};

pub(crate) const TAKE_ALONG: ParamSpec = flag(
    "take_along",
    "Take along what lies on a wall that goes aside or gets thicker: floors, walls above, roof",
    "Decke, Wände darüber und Dach mitnehmen, wenn eine Wand zur Seite geht oder dicker wird",
);

/// Faces of studs that are this near to each other lie in one plane, in mm.
const FLUSH: f64 = 1.0;
/// A distance that is this near to the one asked for is that one, in mm.
const RIGHT: f64 = 0.01;
/// A way that is none, in mm.
const NOTHING: f64 = 1e-6;
/// Heights that differ by less than this are one, in mm.
const LEVEL: f64 = 0.5;
/// Lines that turn by less than this run the same way (sine of the angle).
const PARALLEL: f64 = 1.0e-4;
/// Walls that cross at a smaller angle than this (its sine) have no end at each other.
const ACROSS: f64 = 0.05;
/// Things that share less of their length have nothing to do with each other, in mm.
const SHARED: f64 = 100.0;
/// How far behind a wall the edge of a floor may lie that hangs on it, in mm.
const BEHIND: f64 = 50.0;
/// A side further before its wall than this belongs to none, in mm.
const FURTHEST: f64 = 2_000.0;
/// So far over a wall a roof still lies on it: there may be a floor between the two, in mm.
const OVER: f64 = 1_000.0;
/// An edge that ends this near to the outer face of the studs goes over them up to it, in mm.
const REACHED: f64 = 20.0;
/// So far before the face of a wall a girder is not the wall's own, in mm.
const APART: f64 = 100.0;
/// Most things that a drawing remembers as left behind.
const MOST: usize = 5_000;

/// The ends of a wall that ends over another one, in place of a side.
const START: u32 = 0;
const END: u32 = 1;

/// What goes by which wall, and how far before the outer face of its studs it lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tie {
    /// A wall, a floor or a roof.
    thing: Unit,
    /// The number of its side. For a wall none, or one of its ends: [`START`] or [`END`].
    side: Option<u32>,
    wall: u32,
    /// Outwards, in mm.
    gap: f64,
}

/// The same in a file. A floor without a side is one that lies too high over its walls: `gap` is how far above the highest one it
/// belongs. An earlier version leaves such an entry out.
#[derive(Debug, Default, Serialize, Deserialize)]
struct InFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    above: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    floor: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roof: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    side: Option<u32>,
    wall: u32,
    gap: f64,
}

pub(crate) fn to_file(strays: &[Tie], aloft: &[Aloft]) -> Value {
    let own = strays.iter().map(|tie| {
        let (above, floor, roof) = match tie.thing {
            Unit::Wall(id) => (Some(id), None, None),
            Unit::Floor(id) => (None, Some(id), None),
            Unit::Roof(id) => (None, None, Some(id)),
            Unit::Stair(_) | Unit::Canopy(_) | Unit::Railing(_) | Unit::Timberwall(_) => {
                (None, None, None)
            }
        };
        InFile {
            above,
            floor,
            roof,
            side: tie.side,
            wall: tie.wall,
            gap: tie.gap,
        }
    });
    let high = aloft.iter().map(|own| InFile {
        floor: Some(own.floor),
        wall: own.wall,
        gap: own.gap,
        ..InFile::default()
    });
    listed(own.chain(high).collect::<Vec<_>>().iter())
}

/// The floors in it that lie too high over their walls.
pub(crate) fn aloft_from_file(value: &Value) -> Vec<Aloft> {
    let own = lenient::<InFile>(value).into_iter().filter_map(|own| {
        let is_one = own.side.is_none() && own.above.is_none() && own.roof.is_none();
        let is_sound = is_one && (0.0..=MAX_COORDINATE).contains(&own.gap);
        own.floor.filter(|_| is_sound).map(|floor| Aloft {
            floor,
            wall: own.wall,
            gap: own.gap,
        })
    });
    own.take(MOST).collect()
}

/// What of a file makes sense. Whether the things are there is asked when somebody needs them.
pub(crate) fn from_file(value: &Value) -> Vec<Tie> {
    let sound = lenient::<InFile>(value).into_iter().filter_map(|own| {
        let thing = match (own.above, own.floor, own.roof) {
            (Some(id), None, None) => Unit::Wall(id),
            (None, Some(id), None) => Unit::Floor(id),
            (None, None, Some(id)) => Unit::Roof(id),
            _ => return None,
        };
        let is_wall = matches!(thing, Unit::Wall(_));
        let is_sound = own.gap.is_finite()
            && own.gap.abs() <= MAX_COORDINATE
            && (if is_wall {
                own.side.is_none_or(|end| end <= END)
            } else {
                own.side.is_some()
            })
            && thing != Unit::Wall(own.wall);
        is_sound.then_some(Tie {
            thing,
            side: own.side,
            wall: own.wall,
            gap: own.gap,
        })
    });
    sound.take(MOST).collect()
}

/// The things of a drawing by their numbers.
struct Things<'a> {
    walls: BTreeMap<u32, &'a Wall>,
    floors: BTreeMap<u32, &'a FloorPlan>,
    roofs: BTreeMap<u32, &'a RoofPlan>,
}

/// Where the outer face of the studs lies in this direction.
fn face(wall: &Wall, out: DVec2) -> f64 {
    wall.start.dot(out) + studs(wall, out).0[1]
}

fn end_of(wall: &Wall, end: u32) -> DVec2 {
    if end == START { wall.start } else { wall.end }
}

fn runs_with(a: DVec2, b: DVec2) -> bool {
    a.perp_dot(b).abs() <= PARALLEL
}

/// How much of its length a wall shares with a line.
fn shared(wall: &Wall, (from, to): (DVec2, DVec2)) -> f64 {
    let along = direction(wall);
    let [a, b] = [from, to].map(|end| (end - wall.start).dot(along));
    a.max(b).min(wall.length()) - a.min(b).max(0.0)
}

/// The sides of an anticlockwise outline.
fn sides(corners: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> {
    let nexts = corners.iter().cycle().skip(1);
    corners.iter().copied().zip(nexts.copied())
}

/// The direction that leads out of an anticlockwise outline over one of its sides.
fn outward((from, to): (DVec2, DVec2)) -> DVec2 {
    -(to - from).normalize_or_zero().perp()
}

impl<'a> Things<'a> {
    fn of(plans: &'a Plans) -> Self {
        Self {
            walls: walls_of(plans).map(|wall| (wall.id.0, wall)).collect(),
            floors: floors_of(plans).map(|own| (own.number, own)).collect(),
            roofs: roofs_of(plans).map(|own| (own.number, own)).collect(),
        }
    }

    fn side(&self, thing: Unit, id: u32) -> Option<(DVec2, DVec2)> {
        match thing {
            Unit::Floor(own) => {
                let floor = self.floors.get(&own)?;
                let at = floor.sides.iter().position(|side| *side == id)?;
                sides(&floor.corners).nth(at)
            }
            Unit::Roof(own) => {
                let roof = self.roofs.get(&own)?;
                let at = roof.sides.iter().position(|side| side.id == id)?;
                sides(&roof.corners).nth(at)
            }
            Unit::Wall(_)
            | Unit::Stair(_)
            | Unit::Canopy(_)
            | Unit::Railing(_)
            | Unit::Timberwall(_) => None,
        }
    }

    fn is_there(&self, tie: &Tie) -> bool {
        let is_thing = match tie.thing {
            Unit::Wall(id) => self.walls.contains_key(&id),
            _ => tie
                .side
                .is_some_and(|id| self.side(tie.thing, id).is_some()),
        };
        is_thing && self.walls.contains_key(&tie.wall)
    }

    /// The direction out of the wall in which a tie is measured, and how far that way the wall and the thing lie. None if one of
    /// them is gone or they do not run the same way any more.
    fn places(&self, tie: &Tie) -> Option<(DVec2, f64, f64)> {
        let wall = self.walls.get(&tie.wall)?;
        if let Unit::Wall(_) = tie.thing {
            let out = inward(wall);
            return Some((out, face(wall, out), self.place(tie, out)?));
        }
        let side = self.side(tie.thing, tie.side?)?;
        let out = outward(side);
        let is_side = out != DVec2::ZERO && runs_with(out.perp(), direction(wall));
        is_side.then(|| (out, face(wall, out), side.0.dot(out)))
    }

    /// How far in a direction the thing of a tie lies.
    fn place(&self, tie: &Tie, out: DVec2) -> Option<f64> {
        match (tie.thing, tie.side) {
            (Unit::Wall(id), None) => {
                let own = self.walls.get(&id)?;
                runs_with(direction(own), out.perp()).then(|| face(own, out))
            }
            (Unit::Wall(id), Some(end)) => {
                let own = self.walls.get(&id)?;
                let is_across = direction(own).dot(out).abs() >= ACROSS;
                is_across.then(|| end_of(own, end).dot(out))
            }
            (thing, Some(side)) => Some(self.side(thing, side)?.0.dot(out)),
            _ => None,
        }
    }

    /// The walls below over which a wall ends, with how far before their outer faces.
    fn below_end(&self, wall: &Wall, end: u32) -> Vec<(u32, f64)> {
        let point = end_of(wall, end);
        let under = self.walls.iter().filter_map(|(id, below)| {
            let out = inward(below);
            let gap = point.dot(out) - face(below, out);
            let thickness = below.thickness();
            let place = (point - below.start).dot(direction(below));
            let is_over = wall_top(below) <= wall.base + LEVEL
                && direction(wall).dot(out).abs() >= ACROSS
                && (-thickness - FLUSH..=thickness).contains(&gap)
                && (-thickness..=below.length() + thickness).contains(&place);
            is_over.then_some((*id, gap))
        });
        self.uppermost(under.collect())
    }

    fn gap(&self, tie: &Tie) -> Option<f64> {
        self.places(tie).map(|(_, wall, thing)| thing - wall)
    }

    /// Whether the thing lies elsewhere than it belongs. What was left behind also holds the walls that are right, where one side
    /// lies on several.
    fn is_off(&self, tie: &Tie) -> bool {
        self.gap(tie)
            .is_some_and(|gap| (gap - tie.gap).abs() > RIGHT)
    }

    /// The walls among these by which a side goes: the nearest one, and others in the same plane. The side is no further out
    /// than `furthest`.
    fn beside(&self, side: (DVec2, DVec2), among: &[u32], furthest: f64) -> Vec<(u32, f64)> {
        let out = outward(side);
        let near = among.iter().filter_map(|id| {
            let wall = self.walls.get(id)?;
            let gap = side.0.dot(out) - face(wall, out);
            let is_near = (-wall.thickness() - BEHIND..=furthest).contains(&gap);
            let runs = out != DVec2::ZERO && runs_with(out.perp(), direction(wall));
            (is_near && runs && shared(wall, side) >= SHARED).then_some((*id, gap))
        });
        let near: Vec<(u32, f64)> = near.collect();
        let best = near.iter().map(|(_, gap)| gap.abs());
        let best = best.fold(f64::INFINITY, f64::min);
        let best = near.iter().find(|(_, gap)| gap.abs() == best);
        let Some(best) = best.map(|(_, gap)| *gap) else {
            return Vec::new();
        };
        let near = near.iter().filter(|(_, gap)| (gap - best).abs() <= FLUSH);
        near.copied().collect()
    }

    /// Those that reach highest.
    fn uppermost(&self, walls: Vec<(u32, f64)>) -> Vec<(u32, f64)> {
        let top = |id: &u32| self.walls.get(id).map_or(f64::MIN, |wall| wall_top(wall));
        let highest = walls.iter().map(|(id, _)| top(id)).fold(f64::MIN, f64::max);
        let highest = walls
            .into_iter()
            .filter(|(id, _)| top(id) >= highest - LEVEL);
        highest.collect()
    }

    /// Whether a girder between a wall and the side of the floor before it carries that side.
    fn is_held(floor: &FloorPlan, side: (DVec2, DVec2), gap: f64) -> bool {
        let out = outward(side);
        let edge = side.0.dot(out);
        floor.girders.iter().any(|girder| {
            let (from, to) = (girder.beam.from, girder.beam.to);
            let before = from.dot(out) - (edge - gap);
            let along = out.perp();
            let [a, b, c, d] = [from, to, side.0, side.1].map(|point| point.dot(along));
            runs_with((to - from).normalize_or_zero(), along)
                && (APART..=gap + BEHIND).contains(&before)
                && a.max(b).min(c.max(d)) - a.min(b).max(c.min(d)) >= SHARED
        })
    }
}

/// The ends of walls at which they meet others of their storey.
fn joined_ends(plans: &Plans) -> BTreeSet<(u32, u32)> {
    let mut joined = BTreeSet::new();
    for (_, plan) in plans_of(plans) {
        for junction in frato_wall::junctions(&plan.set).unwrap_or_default() {
            let is_corner = junction.kind == JunctionKind::Corner;
            let other = is_corner.then_some(junction.runs_through);
            for own in [Some(junction.butts), other].into_iter().flatten() {
                let wall = plan.set.walls.iter().find(|wall| wall.id == own);
                let end = wall.map(|wall| {
                    let [start, end] = [wall.start, wall.end].map(|p| p.distance(junction.at));
                    if start < end { START } else { END }
                });
                joined.extend(end.map(|end| (own.0, end)));
            }
        }
    }
    joined
}

/// The walls that carry a floor.
fn carrying(plans: &Plans, floor: &FloorPlan) -> Vec<u32> {
    let walls = supports(plans, floor);
    let walls = walls.iter().filter(|wall| !wall.on_top);
    walls.map(|wall| wall.id).collect()
}

/// How thick the studs of a wall are.
fn width(wall: &Wall) -> f64 {
    let out = inward(wall);
    face(wall, out) + face(wall, -out)
}

/// In which direction the outside of the house lies at these walls. A floor or a roof tells it; without one a wall has the outside
/// where its last layer is. With a floor on either side a wall parts rooms, and counts from its line.
fn outsides(ties: &[Tie], things: &Things) -> BTreeMap<u32, DVec2> {
    let mut found: BTreeMap<u32, DVec2> = BTreeMap::new();
    for tie in ties {
        let side = tie.side.and_then(|side| things.side(tie.thing, side));
        if let Some((side, wall)) = side.zip(things.walls.get(&tie.wall)) {
            let out = outward(side);
            let known = found.entry(tie.wall).or_insert(out);
            if known.dot(out) < 0.0 {
                *known = -inward(wall);
            }
        }
    }
    // Where a wall stands right on a wall, only the upper one has a floor or a roof.
    for tie in ties.iter().filter(|tie| tie.side.is_none()) {
        if let Unit::Wall(upper) = tie.thing
            && let Some(out) = found.get(&upper).copied()
        {
            found.entry(tie.wall).or_insert(out);
        }
    }
    found
}

/// An edge that ends over a wall or before it.
#[derive(Debug, Clone, Copy)]
struct Edge {
    /// The direction in which the thing ends.
    out: DVec2,
    /// How far that way it ends, or belongs.
    at: f64,
}

/// By what of a wall an edge goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    /// The face of the studs up to which it goes over them, or beyond.
    Far,
    /// It lies on a part of the studs: the face over which it comes.
    Near,
    /// It ends before the studs: the face of the wall that is turned to it.
    Beside,
}

impl Edge {
    /// The one of a floor, a roof or the end of a wall, as it belongs. None for a wall that goes along the one below.
    fn of(tie: &Tie, things: &Things) -> Option<Self> {
        let (side, wall) = (tie.side?, things.walls.get(&tie.wall)?);
        let Unit::Wall(id) = tie.thing else {
            let out = outward(things.side(tie.thing, side)?);
            let at = face(wall, out) + tie.gap;
            return Some(Self { out, at });
        };
        let own = things.walls.get(&id)?;
        let into = inward(wall);
        let other = if side == START { END } else { START };
        let is_far = (end_of(own, side) - end_of(own, other)).dot(into) > 0.0;
        let at = face(wall, into) + tie.gap;
        let (out, at) = if is_far { (into, at) } else { (-into, -at) };
        Some(Self { out, at })
    }

    fn by(&self, wall: &Wall) -> By {
        let (before, over) = (
            self.at - face(wall, self.out),
            self.at + face(wall, -self.out),
        );
        if before >= -REACHED && before.abs() <= over.abs() || before > 0.0 {
            By::Far
        } else if over >= -FLUSH {
            By::Near
        } else {
            By::Beside
        }
    }

    /// Where it belongs when this wall has other layers or lies elsewhere. `is_shared` says that another floor comes from the other side
    /// and both lie on a part of the studs: then the line of the wall counts, so that they still meet.
    fn next(&self, old: &Wall, new: &Wall, is_shared: bool) -> f64 {
        let turned_to = |wall: &Wall| {
            let depth = (-inward(wall).dot(self.out) * wall.thickness()).max(0.0);
            wall.start.dot(self.out) - depth
        };
        let place = |wall: &Wall| match self.by(old) {
            By::Far => face(wall, self.out),
            By::Near => -face(wall, -self.out),
            By::Beside => turned_to(wall),
        };
        if is_shared && self.by(old) == By::Near {
            let into = self.at - old.start.dot(self.out);
            let is_turned = inward(old).dot(inward(new)) < 0.0;
            return new.start.dot(self.out) + if is_turned { -into } else { into };
        }
        self.at + place(new) - place(old)
    }
}

/// The distance that a thing keeps to a wall that is thicker or thinner now, or has its body on the other side of its line.
/// - An edge goes by the face at which it lies.
/// - A wall above goes with the outer face of the studs, and if it was flush with the inner one alone, with that.
///
/// None if the distance is the one that it had.
fn new_gap(
    tie: &Tie,
    was: &Things,
    is: &Things,
    outsides: &BTreeMap<u32, DVec2>,
    shared: &BTreeSet<u32>,
) -> Option<f64> {
    let (old, new) = (was.walls.get(&tie.wall)?, is.walls.get(&tie.wall)?);
    if !runs_with(direction(old), direction(new)) {
        return None;
    }
    let out = inward(old);
    let is_turned = inward(new).dot(out) < 0.0;
    if let Some(edge) = Edge::of(tie, was) {
        let at = edge.next(old, new, shared.contains(&tie.wall));
        let gap = if matches!(tie.thing, Unit::Wall(_)) {
            let into = inward(new);
            at * edge.out.dot(into) - face(new, into)
        } else {
            at - face(new, edge.out)
        };
        return ((gap - tie.gap).abs() > NOTHING).then_some(gap);
    }
    let Unit::Wall(upper) = tie.thing else {
        return None;
    };
    let is_as_thick = (width(old) - width(new)).abs() <= NOTHING;
    if is_as_thick && !is_turned {
        return None;
    }
    let [width_was, width_is] =
        [was.walls.get(&upper)?, is.walls.get(&upper)?].map(|own| width(own));
    let is_far = outsides.get(&tie.wall).is_none_or(|own| own.dot(out) > 0.0);
    // The far face is the one away from the base line, as the distance is measured.
    let near = tie.gap - width_was + width(old);
    let [far, near] = [tie.gap, near].map(|gap| gap.abs() <= FLUSH);
    let by_far = if is_far { far || !near } else { far && !near };
    let goal = if by_far {
        face(new, out) + tie.gap
    } else {
        face(old, out) + tie.gap - width_was + face(old, -out) - face(new, -out) + width_is
    };
    Some(if is_turned {
        width_is - goal - face(new, -out)
    } else {
        goal - face(new, out)
    })
}

/// The walls on which floors meet that come from both sides and lie on a part of the studs each.
fn shared_walls(ties: &[Tie], things: &Things) -> BTreeSet<u32> {
    let mut ways: BTreeMap<u32, [bool; 2]> = BTreeMap::new();
    for tie in ties {
        if let Some((edge, wall)) = Edge::of(tie, things).zip(things.walls.get(&tie.wall))
            && edge.by(wall) == By::Near
        {
            let [with, against] = ways.entry(tie.wall).or_default();
            let is_with = edge.out.dot(inward(wall)) > 0.0;
            *(if is_with { with } else { against }) = true;
        }
    }
    let both = ways.into_iter().filter(|(_, ways)| *ways == [true; 2]);
    both.map(|(wall, _)| wall).collect()
}

/// The ties of a drawing as they count after its walls got other layers or sides.
fn refaced(mut ties: Vec<Tie>, was: &Things, is: &Things) -> Vec<Tie> {
    let (outsides, shared) = (outsides(&ties, was), shared_walls(&ties, was));
    for tie in &mut ties {
        tie.gap = new_gap(tie, was, is, &outsides, &shared).unwrap_or(tie.gap);
    }
    ties
}

/// Whether a wall stands at this edge of a floor.
fn stands_at(wall: &Wall, floor: &FloorPlan, side: (DVec2, DVec2)) -> bool {
    let out = outward(side);
    (floor.height_at(Surface::Top, wall.start) - wall.base).abs() <= LEVEL
        && runs_with(out.perp(), direction(wall))
        && shared(wall, side) >= SHARED
        && (face(wall, out) - side.0.dot(out)).abs() <= FLUSH
}

/// All ties of a drawing. For what was left behind before, those of then count.
fn ties(plans: &Plans, strays: &[Tie]) -> Vec<Tie> {
    let things = Things::of(plans);
    let strays = strays.iter().filter(|tie| things.is_there(tie));
    let mut ties: Vec<Tie> = strays.copied().collect();
    let known: BTreeSet<(Unit, Option<u32>)> =
        ties.iter().map(|tie| (tie.thing, tie.side)).collect();
    let is_known = |thing, side| known.contains(&(thing, side));

    for (id, floor) in &things.floors {
        let thing = Unit::Floor(*id);
        let carrying = carrying(plans, floor);
        for (side, own) in sides(&floor.corners).zip(&floor.sides) {
            if is_known(thing, Some(*own)) {
                continue;
            }
            let near = things.beside(side, &carrying, FURTHEST).into_iter();
            let near = near.filter(|(_, gap)| !Things::is_held(floor, side, *gap));
            ties.extend(near.map(|(wall, gap)| Tie {
                thing,
                side: Some(*own),
                wall,
                gap,
            }));
        }
    }

    // An end that meets no wall of its own storey, as that of a gable, goes with the wall below at that end.
    let joined = joined_ends(plans);
    for (id, wall) in &things.walls {
        let thing = Unit::Wall(*id);
        for end in [START, END] {
            if joined.contains(&(*id, end)) || is_known(thing, Some(end)) {
                continue;
            }
            let under = things.below_end(wall, end).into_iter();
            ties.extend(under.map(|(wall, gap)| Tie {
                thing,
                side: Some(end),
                wall,
                gap,
            }));
        }
        if is_known(thing, None) {
            continue;
        }
        let line = (wall.start, wall.end);
        let below = things.walls.iter().filter(|(other, below)| {
            *other != id
                && wall_top(below) <= wall.base + LEVEL
                && runs_with(direction(below), direction(wall))
                && shared(below, line) >= SHARED
        });
        let flush = below.filter_map(|(other, below)| {
            // Outside, or inside if one is thinner.
            let out = inward(below);
            let gap = face(wall, out) - face(below, out);
            let inside = face(below, -out) - face(wall, -out);
            let is_flush = gap.abs().min(inside.abs()) <= FLUSH;
            is_flush.then_some((*other, gap))
        });
        let mut under = things.uppermost(flush.collect());
        if under.is_empty() {
            // It stands at the edge of a floor that juts out: it goes with that edge.
            let edges = ties.iter().filter_map(|tie| {
                let Unit::Floor(floor) = tie.thing else {
                    return None;
                };
                let floor = things.floors.get(&floor)?;
                let side = things.side(tie.thing, tie.side?)?;
                let (out, below) = (outward(side), things.walls.get(&tie.wall)?);
                let is_at_edge = stands_at(wall, floor, side) && out.dot(inward(below)) > 0.0;
                is_at_edge.then(|| (tie.wall, tie.gap + face(wall, out) - side.0.dot(out)))
            });
            under = edges.collect();
        }
        ties.extend(under.into_iter().map(|(wall, gap)| Tie {
            thing,
            side: None,
            wall,
            gap,
        }));
    }

    for (id, roof) in &things.roofs {
        let thing = Unit::Roof(*id);
        for ((side, foot), own) in sides(&roof.corners).zip(feet(roof)).zip(&roof.sides) {
            if is_known(thing, Some(own.id)) {
                continue;
            }
            let below = things.walls.iter();
            let below = below.filter(|(_, wall)| {
                wall.base < foot.base - LEVEL && wall_top(wall) >= foot.base - OVER
            });
            let below: Vec<u32> = below.map(|(id, _)| *id).collect();
            let near = things.beside(side, &below, FURTHEST);
            let near = things.uppermost(near).into_iter();
            ties.extend(near.map(|(wall, gap)| Tie {
                thing,
                side: Some(own.id),
                wall,
                gap,
            }));
        }
    }
    ties
}

/// What went along with a wall.
#[derive(Debug, Default)]
pub(crate) struct Taken {
    units: BTreeSet<Unit>,
    /// What went, in one sentence, and what has to be said of dormers.
    pub notes: Vec<Message>,
}

impl Taken {
    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn has(&self, unit: Unit) -> bool {
        self.units.contains(&unit)
    }

    /// The constructions of the roofs that only went along: what they remarked before is not said again.
    pub fn quiet(&self, plans: &Plans) -> BTreeSet<u64> {
        let roofs = plans.iter().filter(|(_, planned)| match &planned.recipe {
            Recipe::Roof(roof) => self.has(Unit::Roof(roof.number)),
            _ => false,
        });
        roofs.map(|(id, _)| *id).collect()
    }

    pub fn value(&self) -> Value {
        let units = self.units.iter().map(|unit| match unit {
            Unit::Wall(id) => json!({"wall": id}),
            Unit::Floor(id) => json!({"floor": id}),
            Unit::Roof(id) => json!({"roof": id}),
            Unit::Stair(id) => json!({"stair": id}),
            Unit::Canopy(id) => json!({"canopy": id}),
            Unit::Railing(id) => json!({"railing": id}),
            Unit::Timberwall(id) => json!({"timberwall": id}),
        });
        units.collect()
    }

    fn say(&self, plans: &Plans) -> Message {
        let (en, de) = named(self.units.iter().map(|unit| both(plans, *unit)));
        Message::new(format!("Taken along: {en}."), format!("Mitgenommen: {de}."))
    }
}

fn both(plans: &Plans, unit: Unit) -> (String, String) {
    let name = |language| unit_name(plans, unit, language);
    (name(Language::English), name(Language::German))
}

/// An outline with every side moved out by so much; none if a side would vanish or break in two.
fn shifted(corners: &[DVec2], by: &[f64]) -> Option<Vec<DVec2>> {
    let all: Vec<(DVec2, f64)> = sides(corners)
        .map(outward)
        .zip(by.iter().copied())
        .collect();
    let previous = all.iter().cycle().skip(all.len().max(1) - 1);
    let moved = corners.iter().zip(&all).zip(previous);
    let moved = moved.map(|((corner, own), before)| {
        let is_straight = runs_with(before.0, own.0);
        let breaks = is_straight && (before.1 - own.1).abs() > RIGHT;
        (!breaks).then(|| *corner + pushed_out(*before, *own))
    });
    let moved: Vec<DVec2> = moved.collect::<Option<_>>()?;
    let mut after = sides(&moved).zip(&all);
    let is_left = after.all(|((from, to), (out, _))| (to - from).dot(out.perp()) > 1.0);
    drop(after);
    is_left.then_some(moved)
}

/// How far a side or a wall has to go; `None` if nothing here moves it.
fn way(
    plans: &Plans,
    things: &Things,
    ties: &[&Tie],
    active: &BTreeSet<u32>,
) -> Result<Option<f64>, Message> {
    let mut found: Option<(u32, f64)> = None;
    for tie in ties {
        let is_active = active.contains(&tie.wall);
        let Some(gap) = things.gap(tie) else {
            if is_active && things.is_there(tie) {
                let ((wall, wand), (thing, ding)) =
                    (both(plans, Unit::Wall(tie.wall)), both(plans, tie.thing));
                return Err(Message::new(
                    format!("{wall} runs another way now, and {thing} lies on it"),
                    format!("{wand} läuft jetzt anders als vorher, und {ding} liegt darauf"),
                ));
            }
            continue;
        };
        let need = tie.gap - gap;
        if !is_active && need.abs() > RIGHT {
            // Left behind over another wall, which is not meant.
            continue;
        }
        match found {
            Some((other, by)) if (by - need).abs() > RIGHT => {
                let (thing, ding) = both(plans, tie.thing);
                let [(a, a_de), (b, b_de)] =
                    [other, tie.wall].map(|id| both(plans, Unit::Wall(id)));
                return Err(Message::new(
                    format!(
                        "one side of {thing} lies on {a} and {b}, which do not go the same way"
                    ),
                    format!(
                        "eine Seite von {ding} liegt auf {a_de} und {b_de}, und die gehen nicht gleich weit"
                    ),
                ));
            }
            Some(_) => {}
            None => found = Some((tie.wall, need)),
        }
    }
    Ok(found.map(|(_, by)| by).filter(|by| by.abs() > NOTHING))
}

/// Puts the ends of walls that went aside to where they meet their neighbours of `before` again, if these went too.
fn close(before: &Plans, after: &mut Plans, went: &BTreeSet<u32>) {
    let was: BTreeMap<u32, &Wall> = Things::of(before).walls;
    let is: BTreeMap<u32, Wall> = walls_of(after).map(|w| (w.id.0, w.clone())).collect();
    let mut ends: BTreeMap<u32, [Option<DVec2>; 2]> = BTreeMap::new();
    for (_, plan) in plans_of(before) {
        if !plan.set.walls.iter().any(|wall| went.contains(&wall.id.0)) {
            continue;
        }
        for junction in frato_wall::junctions(&plan.set).unwrap_or_default() {
            let pair = (junction.butts.0, junction.runs_through.0);
            let other = (junction.kind == JunctionKind::Corner).then_some((pair.1, pair.0));
            for (own, host) in [Some(pair), other].into_iter().flatten() {
                let hosts = was.get(&host).zip(is.get(&host));
                let Some(((old, now), (host_was, host_is))) =
                    was.get(&own).zip(is.get(&own)).zip(hosts)
                else {
                    continue;
                };
                let out = inward(host_was);
                let is_turned = !runs_with(direction(host_was), direction(host_is));
                if !went.contains(&own) || is_turned {
                    continue;
                }
                let at_start = old.start.distance(junction.at) < old.end.distance(junction.at);
                let (from, to) = if at_start {
                    (old.start, now.start)
                } else {
                    (old.end, now.end)
                };
                let along = direction(now);
                let across = along.dot(out);
                if across.abs() < ACROSS {
                    continue;
                }
                let short = (host_is.start - host_was.start).dot(out) - (to - from).dot(out);
                let [start, end] = ends.entry(own).or_default();
                let place = if at_start { start } else { end };
                *place = place.or(Some(to + along * (short / across)));
            }
        }
    }
    for (id, [start, end]) in ends {
        if let Some(own) = is.get(&id) {
            let (start, end) = (start.unwrap_or(own.start), end.unwrap_or(own.end));
            if (end - start).dot(direction(own)) > 0.0 {
                stretch(after, WallId(id), start, end);
            }
        }
    }
}

/// Brings everything that goes by an `active` wall to the distance that it had, from below upwards. What was `put` somewhere
/// by the command stays there.
fn bring(
    before: &Plans,
    after: &mut Plans,
    ties: &[Tie],
    put: &BTreeSet<Unit>,
    mut active: BTreeSet<u32>,
) -> Result<Taken, Message> {
    let mut of: BTreeMap<Unit, Vec<&Tie>> = BTreeMap::new();
    for tie in ties.iter().filter(|tie| !put.contains(&tie.thing)) {
        of.entry(tie.thing).or_default().push(tie);
    }
    let mut taken = Taken::default();
    let mut walls: Vec<(f64, u32)> = walls_of(after).map(|w| (w.base, w.id.0)).collect();
    walls.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut went = BTreeSet::new();
    for (_, id) in walls {
        let Some(own) = of.get(&Unit::Wall(id)) else {
            continue;
        };
        if !own.iter().any(|tie| active.contains(&tie.wall)) {
            continue;
        }
        // As a whole first, then its ends.
        for part in [None, Some(START), Some(END)] {
            let own = own.iter().filter(|tie| tie.side == part).copied();
            let own: Vec<&Tie> = own.collect();
            let things = Things::of(after);
            let Some(by) = way(before, &things, &own, &active)? else {
                continue;
            };
            let out = own.iter().find_map(|tie| things.places(tie));
            let Some(((out, _, _), wall)) = out.zip(things.walls.get(&id)) else {
                continue;
            };
            let (mut start, mut end, along) = (wall.start, wall.end, direction(wall));
            let along = along * (by / along.dot(out));
            match part {
                None => (start, end) = (start + out * by, end + out * by),
                Some(START) => start += along,
                Some(_) => end += along,
            }
            if (end - start).dot(direction(wall)) < SHARED {
                let (en, de) = both(before, Unit::Wall(id));
                return Err(Message::new(
                    format!("nothing would be left of {en}"),
                    format!("von {de} bliebe nichts übrig"),
                ));
            }
            stretch(after, WallId(id), start, end);
            taken.units.insert(Unit::Wall(id));
            if part.is_none() {
                went.insert(id);
                active.insert(id);
            }
        }
    }
    close(before, after, &went);

    let mut outlines: Vec<(Unit, Vec<DVec2>)> = Vec::new();
    let things = Things::of(after);
    let floors = things.floors.iter().map(|(id, floor)| {
        let numbers: Vec<u32> = floor.sides.clone();
        (Unit::Floor(*id), &floor.corners, numbers)
    });
    let roofs = things.roofs.iter().map(|(id, roof)| {
        let numbers: Vec<u32> = roof.sides.iter().map(|side| side.id).collect();
        (Unit::Roof(*id), &roof.corners, numbers)
    });
    for (thing, corners, numbers) in floors.chain(roofs) {
        let Some(own) = of.get(&thing) else {
            continue;
        };
        if !own.iter().any(|tie| active.contains(&tie.wall)) {
            continue;
        }
        let mut by = Vec::with_capacity(numbers.len());
        for side in numbers {
            let own = own.iter().filter(|tie| tie.side == Some(side)).copied();
            let own: Vec<&Tie> = own.collect();
            by.push(way(before, &things, &own, &active)?.unwrap_or(0.0));
        }
        if by.iter().all(|by| *by == 0.0) {
            continue;
        }
        let Some(corners) = shifted(corners, &by) else {
            let (en, de) = both(before, thing);
            return Err(Message::new(
                format!("a side of {en} would vanish or get a step"),
                format!("eine Seite von {de} würde verschwinden oder einen Versatz bekommen"),
            ));
        };
        outlines.push((thing, corners));
    }
    let mut outlines_and_walls = Vec::with_capacity(outlines.len());
    for (thing, corners) in outlines {
        let floor = match thing {
            Unit::Floor(id) => things.floors.get(&id),
            _ => None,
        };
        let walls = floor.map(|floor| {
            let mut floor = (*floor).clone();
            floor.corners.clone_from(&corners);
            supports(after, &floor)
        });
        outlines_and_walls.push((thing, corners, walls.unwrap_or_default()));
    }
    for (thing, corners, walls) in outlines_and_walls {
        for planned in after.values_mut() {
            match (&mut planned.recipe, thing) {
                (Recipe::Floor(floor), Unit::Floor(id)) if floor.number == id => {
                    floor.move_corners(corners.clone(), &walls);
                }
                (Recipe::Roof(roof), Unit::Roof(id)) if roof.number == id => {
                    let was = roof.clone();
                    roof.corners.clone_from(&corners);
                    taken.notes.extend(roof.let_dormers_follow(&was));
                }
                _ => {}
            }
        }
        taken.units.insert(thing);
    }
    Ok(taken)
}

/// Where a wall gets longer, the wall at the corner of the end that moved goes along as a whole. Says which ones went.
fn drag_corners(before: &Plans, after: &mut Plans) -> BTreeSet<u32> {
    let is: BTreeMap<u32, Wall> = walls_of(after).map(|w| (w.id.0, w.clone())).collect();
    let mut drags: BTreeMap<u32, DVec2> = BTreeMap::new();
    for (_, plan) in plans_of(before) {
        let longer = plan.set.walls.iter().filter_map(|was| {
            let now = is.get(&was.id.0)?;
            let along = direction(was);
            let is_longer = (now.length() - was.length()).abs() > RIGHT;
            (is_longer && runs_with(along, direction(now)) && along.dot(direction(now)) > 0.0)
                .then_some((was, now, along))
        });
        let longer: Vec<_> = longer.collect();
        if longer.is_empty() {
            continue;
        }
        let corners = frato_wall::junctions(&plan.set).unwrap_or_default();
        let corners = corners
            .iter()
            .filter(|own| own.kind == JunctionKind::Corner);
        for junction in corners {
            let pair = [
                (junction.butts, junction.runs_through),
                (junction.runs_through, junction.butts),
            ];
            for (own, other) in pair {
                let Some((was, now, along)) = longer.iter().find(|(was, _, _)| was.id == own)
                else {
                    continue;
                };
                let at_start = was.start.distance(junction.at) < was.end.distance(junction.at);
                let by = if at_start {
                    now.start - was.start
                } else {
                    now.end - was.end
                };
                // Along the line of the other wall it goes on meeting that one: only the end there has to follow. Ends
                // that are typed for a slanting corner are rounded.
                let is_aside = by.dot(inward(was)).abs() > RIGHT;
                let near = if is_aside { FLUSH } else { RIGHT };
                let by_line = |wall: &Wall| by.dot(inward(wall)).abs() <= near;
                let by = by.dot(*along);
                let mut walls = plan.set.walls.iter();
                let stays = walls.any(|wall| {
                    wall.id == other
                        && !by_line(wall)
                        && is.get(&other.0).is_some_and(|now| !has_moved(wall, now))
                });
                if stays && by.abs() > NOTHING {
                    drags.entry(other.0).or_insert(*along * by);
                }
            }
        }
    }
    for (id, by) in &drags {
        if let Some(own) = is.get(id) {
            stretch(after, WallId(*id), own.start + *by, own.end + *by);
        }
    }
    let went: BTreeSet<u32> = drags.into_keys().collect();
    close(before, after, &went);
    went
}

/// A stair that would stand in or behind a wall of which the body is elsewhere now.
fn stair_in_the_way(before: &Plans, after: &Plans) -> Option<Message> {
    let was = Things::of(before).walls;
    let is_turned = |was: &Wall, is: &Wall| inward(was).dot(inward(is)) < 0.0;
    let moved = walls_of(after).filter_map(|is| {
        let was = was.get(&is.id.0)?;
        let is_thicker = (was.thickness() - is.thickness()).abs() > RIGHT;
        (has_moved(was, is) || is_thicker || is_turned(was, is)).then_some((*was, is))
    });
    let moved: Vec<(&Wall, &Wall)> = moved.collect();
    for stair in stairs_of(after) {
        if !stairs_of(before).any(|old| old == stair) {
            continue;
        }
        let Ok(output) = stair.output() else {
            continue;
        };
        let points = output.way.iter().flat_map(|stretch| &stretch.whole);
        let points: Vec<DVec2> = points.map(|point| point.truncate()).collect();
        let blocks = |(was, is): &&(&Wall, &Wall)| {
            let is_beside = is.base < stair.top() - LEVEL && wall_top(is) > stair.bottom + LEVEL;
            let depth = |wall: &Wall, point: DVec2| (point - wall.start).dot(inward(wall));
            let passes = |point: &DVec2| {
                let place = (*point - is.start).dot(direction(is));
                let (old, now) = (depth(was, *point), depth(is, *point));
                // In the direction in which the wall lay from its line.
                let (now, from, to) = if is_turned(was, is) {
                    (-now, -is.thickness(), 0.0)
                } else {
                    (now, 0.0, is.thickness())
                };
                let was_behind = old >= was.thickness() - FLUSH && now < to - FLUSH;
                let was_before = old <= FLUSH && now > from + FLUSH;
                (0.0..=is.length()).contains(&place) && (was_behind || was_before)
            };
            is_beside && points.iter().any(passes)
        };
        if let Some((_, wall)) = moved.iter().find(blocks) {
            let ((en, de), (own, eigene)) = (
                both(after, Unit::Stair(stair.number)),
                both(after, Unit::Wall(wall.id.0)),
            );
            return Some(Message::new(
                format!("{en} would stand in {own} or behind it"),
                format!("{de} würde in {eigene} stehen oder dahinter"),
            ));
        }
    }
    None
}

/// What must not be after things went along.
fn check(before: &Plans, after: &Plans) -> Result<(), Message> {
    if let Some(text) = stair_in_the_way(before, after) {
        return Err(text);
    }
    match stays_behind(before, after) {
        Some(text) => Err(text),
        None => Ok(()),
    }
}

/// The outlines and walls that are elsewhere, and what is new.
fn put(before: &Plans, after: &Plans) -> BTreeSet<Unit> {
    let (was, is) = (Things::of(before), Things::of(after));
    let walls = is.walls.iter().filter(|(id, now)| {
        let old = was.walls.get(id);
        old.is_none_or(|old| has_moved(old, now))
    });
    let floors = is.floors.iter().filter(|(id, now)| {
        let old = was.floors.get(id);
        old.is_none_or(|old| old.corners != now.corners)
    });
    let roofs = is.roofs.iter().filter(|(id, now)| {
        let old = was.roofs.get(id);
        old.is_none_or(|old| old.corners != now.corners)
    });
    let walls = walls.map(|(id, _)| Unit::Wall(*id));
    let floors = floors.map(|(id, _)| Unit::Floor(*id));
    walls
        .chain(floors)
        .chain(roofs.map(|(id, _)| Unit::Roof(*id)))
        .collect()
}

/// Whether a face of the studs is elsewhere now, seen in this direction.
fn is_shifted(was: &Wall, is: &Wall, out: DVec2) -> bool {
    (face(is, out) - face(was, out)).abs() > RIGHT
}

/// The walls of which a face, or one of the studs, is elsewhere now, or that run another way. It is the same whether a wall was
/// moved, got thicker or has its body on the other side of its line.
fn went_aside(before: &Plans, after: &Plans) -> BTreeSet<u32> {
    let was = Things::of(before).walls;
    let aside = walls_of(after).filter(|is| {
        was.get(&is.id.0).is_some_and(|was| {
            let out = inward(was);
            !runs_with(direction(was), direction(is))
                || is_shifted(was, is, out)
                || is_shifted(was, is, -out)
                || (was.thickness() - is.thickness()).abs() > RIGHT
        })
    });
    aside.map(|wall| wall.id.0).collect()
}

/// Takes along what lies on walls that a command moves. The error says what is in the way, as the part of a sentence.
pub(crate) fn take(
    before: &Plans,
    after: &mut Plans,
    strays: &[Tie],
) -> Result<Taken, CommandError> {
    with_walls(before, after, strays).map_err(CommandError::Refused)
}

fn with_walls(before: &Plans, after: &mut Plans, strays: &[Tie]) -> Result<Taken, Message> {
    let mut put = put(before, after);
    let is_wall = |unit: &Unit| matches!(unit, Unit::Wall(_));
    if !put.iter().any(is_wall) && went_aside(before, after).is_empty() {
        return Ok(Taken::default());
    }
    let dragged = drag_corners(before, after);
    put.extend(dragged.iter().map(|id| Unit::Wall(*id)));
    let active = went_aside(before, after);
    let ties = refaced(
        ties(before, strays),
        &Things::of(before),
        &Things::of(after),
    );
    // Also where nothing has to go: thicker inwards, a wall can come to where a stair stands.
    let was = Things::of(before).walls;
    let has_other_layers = |id: &u32| {
        let is = walls_of(after).find(|wall| wall.id.0 == *id);
        is.zip(was.get(id))
            .is_some_and(|(is, was)| !has_moved(was, is))
    };
    let mut carrying = ties.iter().filter(|tie| active.contains(&tie.wall));
    let is_other = carrying.any(|tie| has_other_layers(&tie.wall));
    let mut taken = bring(before, after, &ties, &put, active)?;
    taken.units.extend(dragged.into_iter().map(Unit::Wall));
    if taken.is_empty() {
        let stair = stair_in_the_way(before, after).filter(|_| is_other);
        return stair.map_or(Ok(taken), Err);
    }
    check(before, after)?;
    let said = taken.say(after);
    taken.notes.insert(0, said);
    Ok(taken)
}

/// A drawing before a command that takes along what lies on walls, and what that command changes without that.
pub(crate) struct Alone(Option<(Doc, Change)>);

impl Alone {
    pub fn of(takes: bool, doc: &Doc, change: impl FnOnce() -> Change) -> Self {
        Self(takes.then(|| (doc.clone(), change())))
    }

    /// The refusal of the command. That the wall can go alone is only said if it can; otherwise that is what is wrong.
    pub fn refuse(self, why: CommandError) -> CommandError {
        let (Some((mut doc, change)), CommandError::Refused(text)) = (self.0, &why) else {
            return why;
        };
        let before = doc.model.clone();
        let done = rework(&mut doc, change, &mut Vec::new());
        match done.and_then(|()| reason::check(&before, &doc.model)) {
            Ok(()) => refusal(text, true),
            Err(error) => error,
        }
    }
}

/// The refusal of a command that was to take things along, and whether the wall could go `alone`.
fn refusal(why: &Message, alone: bool) -> CommandError {
    let (en, de) = (why.en.trim_end_matches('.'), why.de.trim_end_matches('.'));
    let (alone, allein) = if alone {
        (
            " With `take_along=no` the wall moves by itself.",
            " Mit „mitnehmen=nein“ geht die Wand allein.",
        )
    } else {
        ("", "")
    };
    CommandError::Refused(Message::new(
        format!("What lies on the wall cannot go along: {en}. Nothing was changed.{alone}"),
        format!(
            "Was auf der Wand liegt, kann nicht mitgehen: {de}. Es wurde nichts geändert.{allein}"
        ),
    ))
}

/// Brings what was left behind to where it belongs, at one wall or at all.
fn settle(plans: &mut Plans, strays: &[Tie], wall: Option<u32>) -> Result<Taken, Message> {
    let before = plans.clone();
    let meant = Things::of(&before);
    let meant = strays.iter().filter(|tie| meant.is_off(tie));
    let meant: BTreeSet<u32> = meant
        .map(|tie| tie.wall)
        .filter(|id| wall.is_none_or(|own| own == *id))
        .collect();
    let all = ties(&before, strays);
    let mut taken = bring(&before, plans, &all, &BTreeSet::new(), meant.clone())?;
    if !taken.is_empty() {
        // A moved wall can have lost the sloping head while its floor stayed behind.
        // Restore only the recorded pair, never replace a wall's present tie.
        for tie in strays
            .iter()
            .filter(|t| meant.contains(&t.wall) && taken.has(t.thing))
        {
            let Unit::Floor(number) = tie.thing else {
                continue;
            };
            let Some(floor) = floors_of(plans).find(|f| f.number == number && f.slope.is_some())
            else {
                continue;
            };
            let id = tie.wall;
            if !walls_of(plans).any(|w| {
                w.id.0 == id
                    && w.line.is_empty()
                    && !w.gable_apart
                    && crate::stacking::meets(floor, w)
            }) {
                continue;
            }
            for plan in crate::walls::plans_mut(plans).filter(|p| p.wall(id).is_some()) {
                use crate::wall_plan::UnderFloor::{Automatic, Manual};
                if !plan
                    .under_floor
                    .iter()
                    .any(|(Automatic(w, _) | Manual { wall: w, .. })| *w == id)
                    && !plan.under.iter().any(|l| l.wall == id)
                {
                    plan.under_floor.push(Automatic(id, number));
                }
            }
        }
        check(&before, plans)?;
        let said = taken.say(plans);
        taken.notes.insert(0, said);
    }
    Ok(taken)
}

/// What went by a wall that was left behind itself and is gone now goes by the wall below that one from here on.
fn handed_down(was: &Things, is: &Things, all: &[Tie], strays: &[Tie]) -> Vec<Tie> {
    let mut handed = Vec::new();
    for tie in all.iter().filter(|tie| !is.walls.contains_key(&tie.wall)) {
        let upper = strays.iter().filter(|own| {
            own.thing == Unit::Wall(tie.wall)
                && own.side.is_none()
                && is.walls.contains_key(&own.wall)
        });
        for own in upper {
            let ways = was.places(tie).zip(was.places(own));
            if ways.is_some_and(|((out, ..), (below, ..))| out.dot(below) > 0.0) {
                handed.push(Tie {
                    wall: own.wall,
                    gap: tie.gap + own.gap,
                    ..*tie
                });
            }
        }
    }
    handed
}

/// What is left behind after a change: what was before and still is, and what went by a wall that has gone without it.
pub(crate) fn left(before: &Plans, after: &Plans, strays: &[Tie]) -> Vec<Tie> {
    let aside = went_aside(before, after);
    let (was, is) = (Things::of(before), Things::of(after));
    let is_gone = was.walls.keys().any(|id| !is.walls.contains_key(id));
    if aside.is_empty() && !is_gone && put(before, after).is_empty() {
        let now = is;
        let there = strays.iter().filter(|tie| now.is_there(tie));
        return there.copied().collect();
    }
    let mut all = ties(before, strays);
    if is_gone {
        all.extend(handed_down(&was, &is, &all, strays));
        all.retain(|tie| is.walls.contains_key(&tie.wall));
    }
    let all = refaced(all, &was, &is);
    let is_left = |tie: &&Tie| {
        let Some(((out, wall, thing), gap)) = was.places(tie).zip(is.gap(tie)) else {
            return false;
        };
        if (gap - tie.gap).abs() <= RIGHT {
            return false;
        }
        if (gap - (thing - wall)).abs() <= RIGHT {
            // Nothing happened between the two.
            return true;
        }
        // A thing that is elsewhere itself was put there.
        let has_gone = is
            .place(tie, out)
            .is_some_and(|now| (now - thing).abs() > RIGHT);
        (aside.contains(&tie.wall) || strays.contains(tie)) && !has_gone
    };
    let side_of = |tie: &Tie| (tie.thing, tie.side);
    let (left, right): (Vec<&Tie>, Vec<&Tie>) = all.iter().partition(is_left);
    // Where another wall under the same side is where it was, the side cannot follow as a whole. Of a wall that was moved that is
    // meant, as with a step in the house. Of one with other layers nobody has seen it: both walls are kept, so that it can be told
    // why nothing goes along.
    let held: BTreeSet<_> = right.iter().map(|tie| side_of(tie)).collect();
    let has_moved = |tie: &Tie| {
        let pair = was.walls.get(&tie.wall).zip(is.walls.get(&tie.wall));
        pair.is_none_or(|(was, is)| has_moved(was, is))
    };
    let mut left = left;
    left.retain(|tie| !held.contains(&side_of(tie)) || strays.contains(tie) || !has_moved(tie));
    let half: BTreeSet<_> = left.iter().map(|tie| side_of(tie)).collect();
    let holding = right.into_iter().filter(|tie| half.contains(&side_of(tie)));
    let kept = left.iter().copied().chain(holding);
    kept.take(MOST).copied().collect()
}

/// The floors that jut out so far over one of these walls that they do not go with it, and what stands at their edge.
fn far_out(plans: &Plans, ties: &[Tie], went: &BTreeSet<u32>) -> BTreeSet<Unit> {
    let things = Things::of(plans);
    let mut far = BTreeSet::new();
    for (id, floor) in &things.floors {
        let carrying = carrying(plans, floor);
        if carrying.iter().all(|wall| !went.contains(wall)) {
            continue;
        }
        for side in sides(&floor.corners) {
            let near = things.beside(side, &carrying, f64::INFINITY);
            let is_far = near.iter().any(|(wall, gap)| {
                let own = things.walls.get(wall);
                *gap > FURTHEST
                    && went.contains(wall)
                    && own.is_some_and(|own| inward(own).dot(outward(side)) > 0.0)
                    && !Things::is_held(floor, side, *gap)
            });
            if is_far {
                far.insert(Unit::Floor(*id));
                let walls = things.walls.iter();
                let walls = walls.filter(|(_, wall)| stands_at(wall, floor, side));
                far.extend(walls.map(|(id, _)| Unit::Wall(*id)));
            }
        }
    }
    lying_on(far, ties)
}

/// These, and everything that goes by the walls among them.
fn lying_on(mut units: BTreeSet<Unit>, ties: &[Tie]) -> BTreeSet<Unit> {
    // Without walls nothing goes by them, and what is an end only is a wall that crosses.
    let is_whole = |tie: &&Tie| tie.side.is_none() || !matches!(tie.thing, Unit::Wall(_));
    let ties: Vec<&Tie> = ties.iter().filter(is_whole).collect();
    loop {
        let before = units.len();
        for tie in &ties {
            if units.contains(&Unit::Wall(tie.wall)) {
                units.insert(tie.thing);
            }
        }
        if units.len() == before {
            return units;
        }
    }
}

/// The walls that went aside. Thicker on the inside alone, a wall leaves nothing behind that lies out over it.
fn went_out(before: &Plans, after: &Plans) -> BTreeSet<u32> {
    let mut went = went_aside(before, after);
    let (old, new) = (Things::of(before).walls, Things::of(after).walls);
    went.retain(|id| {
        let pair = old.get(id).zip(new.get(id));
        pair.is_some_and(|(was, is)| has_moved(was, is) || is_shifted(was, is, inward(was)))
    });
    went
}

/// Names the edges of floors that stayed though they lie right over a wall that went aside, with air between the two. The wall does
/// not carry them, so nothing ties them to it, but what stands on them may have gone along, and so may other edges.
pub(crate) fn name_over_air(
    before: &Plans,
    after: &Plans,
    strays: &[Tie],
    notes: &mut Vec<Message>,
) {
    let went = went_out(before, after);
    if went.is_empty() {
        return;
    }
    let (was, is) = (Things::of(before), Things::of(after));
    let ties = ties(before, strays);
    let mut stayed: BTreeMap<(u32, u32), f64> = BTreeMap::new();
    for (id, floor) in &was.floors {
        let thing = Unit::Floor(*id);
        let air = |wall: &Wall| floor.height_at(Surface::Bottom, wall.start) - wall_top(wall);
        for (side, own) in sides(&floor.corners).zip(&floor.sides) {
            // Another edge that goes along only makes this one longer or shorter.
            let out = outward(side);
            let is_still = |(from, to): (DVec2, DVec2)| {
                let ways = [from - side.0, to - side.1];
                ways.iter().all(|way| way.dot(out).abs() <= RIGHT)
            };
            if !is.side(thing, *own).is_some_and(is_still) {
                continue;
            }
            // It lies on another wall there, or on this one.
            let mut held = ties.iter();
            if held.any(|tie| tie.thing == thing && tie.side == Some(*own)) {
                continue;
            }
            let carries_upper = |wall: u32| {
                let mut upper = ties
                    .iter()
                    .filter(|tie| tie.wall == wall && tie.side.is_none());
                upper.any(|tie| match tie.thing {
                    Unit::Wall(id) => {
                        (was.walls.get(&id)).is_some_and(|own| stands_at(own, floor, side))
                    }
                    _ => false,
                })
            };
            let under = went.iter().copied().filter(|id| {
                let air = was.walls.get(id).map_or(0.0, |wall| air(wall));
                air > LEVEL && (air <= OVER || carries_upper(*id))
            });
            let under: Vec<u32> = under.collect();
            for (wall, _) in was.beside(side, &under, BEHIND) {
                let now = was.walls.get(&wall).map_or(f64::INFINITY, |own| air(own));
                let least = stayed.entry((*id, wall)).or_insert(now);
                *least = least.min(now);
            }
        }
    }
    if stayed.is_empty() {
        return;
    }
    let over: BTreeSet<u32> = stayed.keys().map(|(_, wall)| *wall).collect();
    let over = over.into_iter().map(|id| both(before, Unit::Wall(id)));
    let units = stayed.into_iter().map(|((floor, wall), air)| {
        let (en, de) = both(before, Unit::Floor(floor));
        let (wall_en, wall_de) = both(before, Unit::Wall(wall));
        let (high, hoch) = (short(air, Language::English), short(air, Language::German));
        let en = format!("{en}, side over {wall_en} ({high} higher up)");
        let de = format!("{de}, Seite über {wall_de} ({hoch} höher)");
        (Unit::Floor(floor), (en, de))
    });
    LeftBehind::of(named(over), units.collect(), None).tell(notes);
}

/// Names the walls that stood on a floor and lie wholly beside it now, at the same height and with nothing else under them. One
/// that keeps a part of its thickness on the floor is left alone, and so is one of which was told that it stayed.
pub(crate) fn name_off_floor(
    before: &Plans,
    after: &Plans,
    left: Option<&LeftBehind>,
    notes: &mut Vec<Message>,
) {
    let (was, is) = (Things::of(before), Things::of(after));
    let is_level = |floor: &FloorPlan, wall: &Wall| {
        (floor.height_at(Surface::Top, wall.start) - wall.base).abs() <= LEVEL
    };
    let is_on_wall = |wall: &Wall| {
        let mut others = is.walls.values().filter(|own| own.id != wall.id);
        others.any(|own| {
            (wall_top(own) - wall.base).abs() <= LEVEL && overlap(&ring(own), &ring(wall))
        })
    };
    for (id, floor) in &was.floors {
        let Some(now) = is.floors.get(id) else {
            continue;
        };
        let off = is.walls.iter().filter(|(id, wall)| {
            let stood = was.walls.get(id);
            stood.is_some_and(|own| is_level(floor, own) && meets(floor, own))
                && is_level(now, wall)
                && !is_on_floor(after, wall)
                && !is_on_wall(wall)
                && !left.is_some_and(|left| left.has(Unit::Wall(**id)))
        });
        let off: Vec<_> = off.map(|(id, _)| both(after, Unit::Wall(*id))).collect();
        if !off.is_empty() {
            let (floor, decke) = both(after, Unit::Floor(*id));
            let (en, de) = named(off.into_iter());
            notes.push(Message::new(
                format!("No longer on {floor}, with nothing under it: {en}."),
                format!("Nicht mehr auf {decke}, nichts darunter: {de}."),
            ));
        }
    }
}

/// Names what lies so far out over a wall that went aside that it stayed, in the one note about what stayed.
pub(crate) fn name_far_out(
    before: &Plans,
    after: &Plans,
    strays: &[Tie],
    left: &mut Option<LeftBehind>,
    notes: &mut Vec<Message>,
) {
    let went = went_out(before, after);
    if went.is_empty() {
        return;
    }
    let far = far_out(before, &ties(before, strays), &went);
    let (is, put) = (Things::of(after), put(before, after));
    let stays = |unit: &Unit| {
        let is_there = match unit {
            Unit::Wall(id) => is.walls.contains_key(id),
            Unit::Floor(id) => is.floors.contains_key(id),
            Unit::Roof(id) => is.roofs.contains_key(id),
            Unit::Stair(_) | Unit::Canopy(_) | Unit::Railing(_) | Unit::Timberwall(_) => false,
        };
        is_there && !put.contains(unit)
    };
    let far = far.into_iter().filter(stays);
    let far: Vec<_> = far.map(|unit| (unit, both(before, unit))).collect();
    if far.is_empty() {
        return;
    }
    match left {
        Some(left) => left.name(far.into_iter(), notes),
        None => {
            let over: Vec<_> = went
                .iter()
                .map(|id| both(before, Unit::Wall(*id)))
                .collect();
            *left = Some(LeftBehind::of(named(over.into_iter()), far, None).tell(notes));
        }
    }
}

/// Of what stayed over walls that went aside, where things were to go along, only what lies along one of them. What only
/// crosses such a wall or touches its end is where it belongs.
pub(crate) fn only_tied(
    before: &Plans,
    after: &Plans,
    strays: &[Tie],
    left: LeftBehind,
    notes: &mut Vec<Message>,
) -> Option<LeftBehind> {
    let went = went_aside(before, after);
    let ties = ties(before, strays);
    let tied = ties.iter().filter(|tie| went.contains(&tie.wall));
    let mut along: BTreeSet<Unit> = tied.map(|tie| tie.thing).collect();
    // One with other layers or one that is set back does not go with the wall, but lies over it.
    let walls = Things::of(before).walls;
    let lies_along = |wall: &Wall| {
        went.iter().filter_map(|id| walls.get(id)).any(|below| {
            wall_top(below) <= wall.base + LEVEL
                && runs_with(direction(below), direction(wall))
                && shared(below, (wall.start, wall.end)) >= SHARED
        })
    };
    let over = walls.iter().filter(|(_, wall)| lies_along(wall));
    along.extend(lying_on(
        over.map(|(id, _)| Unit::Wall(*id)).collect(),
        &ties,
    ));
    along.extend(far_out(before, &ties, &went));
    left.keep(|unit| along.contains(unit), notes)
}

/// A roof that ended at another one has to do so after things went along: half a joint is none.
pub(crate) fn still_meet(before: &Plans, after: &Plans) -> Result<(), Message> {
    for was in roofs_of(before) {
        let Some(is) = roofs_of(after).find(|is| is.number == was.number) else {
            continue;
        };
        let lost = was.joins.iter().filter(|join| join.end.is_some());
        let mut lost = lost.filter(|join| {
            let mut now = is.joins.iter();
            let now = now.find(|now| (now.roof, now.side) == (join.roof, join.side));
            now.is_some_and(|now| now.end.is_none())
        });
        if let Some(join) = lost.next() {
            let (en, de) = both(after, Unit::Roof(was.number));
            let (main, haupt) = both(after, Unit::Roof(join.roof));
            return Err(Message::new(
                format!("{en} would not meet {main} any more"),
                format!("{de} würde nicht mehr auf {haupt} treffen"),
            ));
        }
    }
    Ok(())
}

/// How far what stayed over walls that are thicker or thinner now lies from where it belongs. Nobody typed that measure, as with a
/// wall that was moved.
fn how_far(before: &Plans, was: &Things, is: &Things, fresh: &[&Tie]) -> Option<Message> {
    let all: Vec<Tie> = fresh.iter().map(|tie| **tie).collect();
    let outsides = outsides(&all, was);
    let mut walls: BTreeMap<i64, BTreeSet<u32>> = BTreeMap::new();
    for tie in fresh {
        let pair = was.walls.get(&tie.wall).zip(is.walls.get(&tie.wall));
        let Some(((_, new), gap)) = pair
            .filter(|(old, new)| !has_moved(old, new))
            .zip(is.gap(tie))
        else {
            continue;
        };
        // Of a wall above the distance is measured away from the base line of the one below.
        let own = outsides.get(&tie.wall);
        let is_back =
            matches!(tie.thing, Unit::Wall(_)) && own.is_some_and(|out| out.dot(inward(new)) < 0.0);
        let by = if is_back {
            tie.gap - gap
        } else {
            gap - tie.gap
        };
        let by = (by * 10.0).round() as i64;
        walls.entry(by).or_default().insert(tie.wall);
    }
    let is_one = walls.len() == 1;
    let texts = walls.into_iter().filter(|(by, _)| *by != 0);
    let texts = texts.map(|(by, walls)| {
        let far = |language| short(by.abs() as f64 / 10.0, language);
        let (en, de) = if by < 0 {
            ("in", "innen")
        } else {
            ("out", "außen")
        };
        let en = format!("{} too far {en}", far(Language::English));
        let de = format!("{} zu weit {de}", far(Language::German));
        if is_one {
            return (en, de);
        }
        let walls = walls.into_iter().map(|id| both(before, Unit::Wall(id)));
        let (over, ueber) = named(walls);
        (format!("{en} over {over}"), format!("{de} über {ueber}"))
    });
    let texts: Vec<(String, String)> = texts.collect();
    (!texts.is_empty()).then(|| {
        let (en, de) = named(texts.into_iter());
        Message::new(
            format!("It lies {en} now."),
            format!("Es liegt jetzt {de}."),
        )
    })
}

/// A floor between the feet of the walls has no carrier to follow. Shift its
/// sides only in the suggested outline, not in the drawing or the saved ties.
fn between_walls(floor: &FloorPlan, was: &Things, is: &Things) -> Option<Message> {
    if is.floors.get(&floor.number)?.corners != floor.corners {
        return None;
    }
    let mut furthest = 0.0_f64;
    let mut agrees = true;
    let mut shifts = Vec::new();
    for side in sides(&floor.corners) {
        let out = outward(side);
        let mut shift = 0.0_f64;
        let mut previous: Option<f64> = None;
        for (id, old) in &was.walls {
            let Some(now) = is.walls.get(id) else {
                continue;
            };
            if (old.base - floor.height_at(Surface::Bottom, old.start)).abs() > LEVEL
                || !runs_with(out.perp(), direction(old))
                || !runs_with(out.perp(), direction(now))
                || shared(old, side) < SHARED
                || shared(now, side) < SHARED
            {
                continue;
            }
            // The face looking into the floor, including any lining.
            let inside = |wall: &Wall| {
                wall.start.dot(out) + (inward(wall).dot(out) * wall.thickness()).min(0.0)
            };
            if (inside(old) - side.0.dot(out)).abs() > FLUSH {
                continue;
            }
            let by = inside(now) - inside(old);
            if previous.is_some_and(|other| (by - other).abs() > RIGHT) {
                agrees = false;
            }
            previous = Some(by);
            if by.abs() > shift.abs() {
                shift = by;
            }
        }
        furthest = furthest.max(shift.abs());
        shifts.push(shift);
    }
    if furthest <= RIGHT {
        return None;
    }
    let (en, de) = (Language::English, Language::German);
    let mut note = Message::new(
        format!(
            "{} stayed put. The inside face of the wall shifted {} mm across the edge.",
            floor.title(en),
            short(furthest, en)
        ),
        format!(
            "{} blieb liegen. Die Wandinnenseite ist um {} mm quer zum Deckenrand versetzt.",
            floor.title(de),
            short(furthest, de)
        ),
    );
    let Some(corners) = shifted(&floor.corners, &shifts).filter(|_| agrees) else {
        return Some(note);
    };
    let points = corners
        .iter()
        .map(|p| {
            let [x, y] = p.to_array().map(|v| (v * 1000.0).round() / 1000.0 + 0.0);
            json!([x, y, 0])
        })
        .collect::<Vec<_>>();
    let line = Line::new("floor.edit", t("Change outline", "Umriss ändern"))
        .called("floor", t("floor", "decke"), floor.number)
        .called("outline", t("outline", "umriss"), points);
    let (change, neu) = line.quoted();
    note.en += &format!(" Change the outline with {change}.");
    note.de += &format!(" Umriss ändern mit {neu}.");
    Some(note.going_on(line))
}

/// Names what stayed over walls that went aside in this change, with the line that brings it along, in the one note about it.
pub(crate) fn offer(
    before: &Plans,
    after: &Plans,
    strays: &[Tie],
    left: &mut Option<LeftBehind>,
    notes: &mut Vec<Message>,
) {
    let went = went_aside(before, after);
    let (was, is) = (Things::of(before), Things::of(after));
    if !went.is_empty() {
        notes.extend(
            was.floors
                .values()
                .filter_map(|floor| between_walls(floor, &was, &is)),
        );
    }
    // Of what goes on lying there as it did, as when the whole house moves, one has been told before.
    let is_as_before = |tie: &Tie| {
        let gaps = was.gap(tie).zip(is.gap(tie));
        gaps.is_some_and(|(old, new)| (old - new).abs() <= RIGHT)
    };
    let strays_off = strays.iter().filter(|tie| is.is_off(tie));
    let fresh = strays_off
        .clone()
        .filter(|tie| went.contains(&tie.wall) && !is_as_before(tie));
    let fresh: Vec<&Tie> = fresh.collect();
    if fresh.is_empty() {
        return;
    }
    let walls: BTreeSet<u32> = strays_off.map(|tie| tie.wall).collect();
    let mut one = walls.iter().filter(|_| walls.len() == 1);
    let one = one.next().copied();
    let mut away = how_far(before, &was, &is, &fresh);
    let taken = match settle(&mut after.clone(), strays, one) {
        Ok(taken) => Some(taken),
        // A wall that was moved is named without that.
        Err(_) if away.is_none() => return,
        Err(why) => {
            if let Some(away) = &mut away {
                away.en += &format!(" It cannot be brought along: {}.", why.en);
                away.de += &format!(" Nachziehen geht nicht: {}.", why.de);
            }
            None
        }
    };
    let line = Line::new("house.settle", t("Bring along", "Nachziehen"));
    let line = match one {
        Some(wall) => line.with("wall", wall),
        None => line,
    };
    let over: BTreeSet<u32> = fresh.iter().map(|tie| tie.wall).collect();
    let over = over.into_iter().map(|id| both(before, Unit::Wall(id)));
    let over: Vec<(String, String)> = over.collect();
    let things: BTreeSet<Unit> = fresh.iter().map(|tie| tie.thing).collect();
    let things = things.into_iter().map(|unit| (unit, both(before, unit)));
    match left {
        Some(left) => {
            left.away = away;
            match taken {
                Some(taken) => left.offer(things, line, &taken, notes),
                None => left.name(things, notes),
            }
        }
        None => {
            let line = taken.map(|_| line);
            let mut own = LeftBehind::of(named(over.into_iter()), things.collect(), line);
            own.away = away;
            *left = Some(own.tell(notes));
        }
    }
}

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "house.settle" => session.house_settle(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static SPECS: &[CommandSpec] = &[spec(
    "house.settle",
    t("settle", "nachziehen"),
    t("Bring along what stayed", "Decke und Dach nachziehen"),
    t(
        "Brings what stayed where it was when a wall moved to where that wall is now: the walls above, floors and the roof. Each keeps the distance to the wall that it had. For one wall, or for all if none is given.",
        "Holt nach, was beim Verschieben einer Wand stehen blieb: die Wände darüber, Decken und das Dach. Jedes behält den Abstand zur Wand, den es hatte. Für eine Wand oder, wenn keine angegeben ist, für alle.",
    ),
    CommandGroup::Modify,
    None,
    &[count(
        "wall",
        "Number of the wall (all if nothing is said)",
        "Nummer der Wand (alle, wenn nichts angegeben ist)",
    )],
)];

impl Session {
    /// Whether what lies on a wall goes along with it: as it is said, else as it is usual.
    pub(crate) fn takes_along(&self, args: &Args) -> bool {
        args.flag(TAKE_ALONG.name).unwrap_or(self.usual_along)
    }

    /// Whether moving a wall takes along what lies on it when nobody says so.
    pub fn set_usual_along(&mut self, usual: bool) {
        self.usual_along = usual;
    }

    fn house_settle(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let doc = self.history.state();
        let wall = args.count("wall").map(u32::try_from);
        let wall = match wall {
            None => None,
            Some(Ok(id)) if walls_of(&doc.constructions.plans()).any(|own| own.id.0 == id) => {
                Some(id)
            }
            Some(_) => {
                return Err(refused(
                    "There is no wall with this number.",
                    "Eine Wand mit dieser Nummer gibt es nicht.",
                ));
            }
        };
        let now = doc.constructions.plans();
        let things = Things::of(&now);
        let mut meant = doc
            .strays
            .iter()
            .filter(|tie| wall.is_none_or(|id| id == tie.wall) && things.is_off(tie));
        if meant.next().is_none() {
            let mut outcome = Outcome::default();
            outcome.notes.push(match wall {
                Some(id) => {
                    let (en, de) = both(&now, Unit::Wall(id));
                    Message::new(
                        format!("Nothing changed: nothing was left behind over {en}."),
                        format!("Nichts geändert: Über {de} ist nichts stehen geblieben."),
                    )
                }
                None => Message::new(
                    "Nothing changed: nothing was left behind over a wall that moved.",
                    "Nichts geändert: Über keiner verschobenen Wand ist etwas stehen geblieben.",
                ),
            });
            outcome.value = json!({ "along": [] });
            return Ok(outcome);
        }
        let title = Message::new("Bring along what stayed", "Nachziehen");
        self.edit(title, None, move |doc, outcome| {
            let before = doc.constructions.plans();
            let mut plans = before.clone();
            let taken =
                settle(&mut plans, &doc.strays, wall).map_err(|why| refusal(&why, false))?;
            outcome.notes.extend(remarks(&before, &plans));
            outcome.notes.extend(stair_room::remarks(&before, &plans));
            outcome.notes.extend(railing_edge::remarks(&before, &plans));
            outcome.value = json!({ "along": taken.value() });
            let mut change = Change::to(plans);
            change.quiet = taken.quiet(&change.plans);
            change.along = taken.notes;
            change.takes = true;
            let was = doc.model.clone();
            let done = rework(doc, change, &mut outcome.notes);
            done.map_err(|error| match error {
                CommandError::Refused(why) => refusal(&why, false),
                other => other,
            })?;
            go_along(doc, &was, &mut outcome.notes)
        })
    }
}
