//! A stair, the opening that it goes up through and the railing around that belong together. An opening that is moved without
//! another size takes both along; what cannot go along says why. The opening does not follow the stair, for its joists would
//! change. The check names the values with which a stair fits. Specification: `docs/specs/stair.md`, section 9.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Language, Message, number};
use frato_floor::{Opening, OpeningKind};
use frato_geom::{DVec2, DVec3};
use frato_stair::Goings;
use frato_timber::{ElementId, JointId, Misfit};
use serde_json::{Value, json};

use crate::checks::Finding;
use crate::constructions::{Change, Construction, named, rework};
use crate::doc::Doc;
use crate::floor_openings::corners_of;
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floor_walls::wall_top;
use crate::floors::floors_of;
use crate::onward::Line;
use crate::railing_edge::railings_of;
use crate::railing_plan::RailingPlan;
use crate::recipe::{Motion, Plans, Recipe};
use crate::specs::t;
use crate::stair_plan::StairPlan;
use crate::stair_room::{ends_at, larger_opening, needed_in, ring};
use crate::stairs::stairs_of;
use crate::wall_outline::inside;
use crate::wall_plan::inward;
use crate::walls::{plans_of, walls_of};

/// Places closer than this are one, in mm.
const SAME: f64 = 0.01;
/// Rectangles are laid out in full millimetres: less than this too little is nothing.
const FULL: f64 = 1.0;
/// Heights that differ by less than this are one, in mm.
const LEVEL: f64 = 0.5;
/// A stair stands on a floor if its foot is so near to the top of it, in mm.
const FOOT: f64 = 50.0;
/// So far before its end a stair is in its opening, in mm.
const BEFORE: f64 = 50.0;
/// The line of a railing around an opening is no further from the edge than this, in mm.
const BESIDE: f64 = 50.0;
/// The sine of the angle between things that are taken as square: half a degree.
const ASKEW: f64 = 0.009;
/// Usual thicknesses of posts, in mm.
const POSTS: [f64; 7] = [80.0, 100.0, 120.0, 140.0, 160.0, 180.0, 200.0];

/// What became of an opening.
enum Went {
    Nowhere,
    /// It is as large as before, so far away.
    By(DVec2),
    /// It has another size or lies another way.
    Otherwise,
}

impl Went {
    fn of(was: &Opening, is: &Opening) -> Self {
        let way = is.middle - was.middle;
        let now = corners_of(is);
        let is_there = |corner: &DVec2| now.iter().any(|own| (*corner + way).distance(*own) < SAME);
        if !corners_of(was).iter().all(is_there) {
            Self::Otherwise
        } else if way.length() < SAME {
            Self::Nowhere
        } else {
            Self::By(way)
        }
    }
}

fn floor_with(plans: &Plans, number: u32) -> Option<&FloorPlan> {
    floors_of(plans).find(|floor| floor.number == number)
}

fn stair_with(plans: &Plans, number: u32) -> Option<&StairPlan> {
    stairs_of(plans).find(|stair| stair.number == number)
}

fn opening_with(floor: &FloorPlan, id: u32) -> Option<&Opening> {
    floor.openings.iter().find(|opening| opening.id == id)
}

/// How much a stair needs beyond an opening on each side, in mm.
fn missing(stair: &StairPlan, floor: &FloorPlan, opening: &Opening) -> Option<[f64; 4]> {
    let needed = needed_in(stair, floor, &stair.output().ok()?)?;
    Some(needed.beyond(&ring(&corners_of(opening), floor)))
}

fn sum(sides: [f64; 4]) -> f64 {
    sides.iter().sum()
}

/// By how much more is missing on the side that got worse most; `None` if no side did.
fn worse(was: [f64; 4], is: [f64; 4]) -> Option<f64> {
    let sides = was.iter().zip(is);
    let worse = sides.filter(|(was, is)| *is > **was + FULL);
    worse.map(|(_, is)| is).reduce(f64::max)
}

/// The opening of a floor that a stair goes up through: the one it ends in, or else the one for stairs that has most of what
/// it needs there. A stair that begins on this floor or ends below it goes through none.
fn opening_of<'a>(stair: &StairPlan, floor: &'a FloorPlan) -> Option<&'a Opening> {
    if stair.top() < floor.lowest(Surface::Top) && !ends_at(stair, floor) {
        return None;
    }
    let output = stair.output().ok()?;
    let needed = needed_in(stair, floor, &output)?;
    let end = output.exit.point_to_world(-DVec3::X * BEFORE).truncate();
    let mut openings = floor.openings.iter();
    let ends_in = openings.find(|own| ends_at(stair, floor) && inside(&corners_of(own), end));
    ends_in.or_else(|| {
        let openings = floor.openings.iter();
        let openings = openings.filter(|opening| opening.kind == OpeningKind::Stairs);
        let shares = openings.map(|own| (own, needed.common(&ring(&corners_of(own), floor))));
        let shares = shares.filter(|(_, share)| *share > 0.0);
        let most = shares.max_by(|a, b| a.1.total_cmp(&b.1));
        most.map(|(own, _)| own)
    })
}

/// How many of the pieces of a railing stand along the edge of an opening, and whether all do.
fn stands_along(railing: &RailingPlan, floor: &FloorPlan, opening: &Opening) -> (usize, bool) {
    if (railing.edge.bottom - floor.lowest(Surface::Top)).abs() > LEVEL {
        return (0, false);
    }
    let corners = corners_of(opening);
    let sides: Vec<(DVec2, DVec2)> = corners
        .iter()
        .copied()
        .zip(corners.iter().copied().cycle().skip(1))
        .collect();
    let line = &railing.edge.line;
    let nexts = line.iter().skip(1);
    let nexts = nexts.chain(line.first().filter(|_| railing.edge.closed));
    let is_along = |(from, to): (&DVec2, &DVec2)| {
        let middle = from.midpoint(*to);
        let way = (*to - *from).normalize_or_zero();
        sides.iter().any(|(a, b)| {
            let side = (*b - *a).normalize_or_zero();
            let at = (middle - *a).dot(side);
            way.perp_dot(side).abs() < ASKEW
                && (middle - *a).perp_dot(side).abs() <= BESIDE
                && (0.0..=a.distance(*b)).contains(&at)
        })
    };
    let pieces: Vec<bool> = line.iter().zip(nexts).map(is_along).collect();
    let count = pieces.iter().filter(|own| **own).count();
    (count, count > 0 && count == pieces.len())
}

/// How far one of two convex outlines has to move to be clear of the other; nothing if it is.
fn overlap(one: &[DVec2], other: &[DVec2]) -> f64 {
    let ways = |ring: &[DVec2]| -> Vec<DVec2> {
        let nexts = ring.iter().cycle().skip(1);
        let ways = ring.iter().zip(nexts).map(|(from, to)| *to - *from);
        let ways = ways.filter(|way| way.length() > SAME);
        ways.map(|way| way.perp().normalize_or_zero()).collect()
    };
    let reach = |ring: &[DVec2], way: DVec2| {
        let places = ring.iter().map(|corner| corner.dot(way));
        places.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    };
    let ways = ways(one).into_iter().chain(ways(other));
    let depths = ways.map(|way| {
        let ((a, b), (c, d)) = (reach(one, way), reach(other, way));
        (b - c).min(d - a)
    });
    depths.reduce(f64::min).unwrap_or(0.0).max(0.0)
}

/// The walls that a stair reaches into, and how far it would have to go the shortest way to be beside each with all its flights.
fn in_walls(plans: &Plans, stair: &StairPlan) -> BTreeMap<u32, f64> {
    let way = stair.output().map(|output| output.way).unwrap_or_default();
    let outlines = way.iter().map(|stretch| {
        let corners = stretch.whole.iter().map(|corner| corner.truncate());
        corners.collect::<Vec<DVec2>>()
    });
    let outlines: Vec<Vec<DVec2>> = outlines.collect();
    let beside = walls_of(plans)
        .filter(|wall| wall.base < stair.top() - LEVEL && wall_top(wall) > stair.bottom + LEVEL);
    let depths = beside.map(|wall| {
        let into = inward(wall) * wall.thickness();
        let ring = [wall.start, wall.end, wall.end + into, wall.start + into];
        let mut hits = outlines.iter();
        let is_in = hits.any(|outline| overlap(outline, &ring) > FULL);
        let way = (wall.end - wall.start).normalize_or(DVec2::X);
        let aside = [way, -way, way.perp(), -way.perp()].map(|way| {
            let end = ring.iter().map(|at| at.dot(way)).fold(f64::MIN, f64::max);
            let all = outlines.iter().flatten().map(|at| at.dot(way));
            end - all.fold(f64::MAX, f64::min)
        });
        let aside = aside.into_iter().fold(f64::MAX, f64::min);
        (wall.id.0, if is_in { aside } else { 0.0 })
    });
    depths.filter(|(_, aside)| *aside > FULL).collect()
}

/// Whether the first step stands on this floor.
fn stands_on(stair: &StairPlan, floor: &FloorPlan) -> bool {
    (floor.lowest(Surface::Top) - stair.bottom).abs() <= FOOT
        && inside(&floor.corners, stair.start)
        && !floor
            .openings
            .iter()
            .any(|opening| inside(&corners_of(opening), stair.start))
}

/// Something said in both languages.
fn both(say: impl Fn(Language) -> String) -> [String; 2] {
    [Language::English, Language::German].map(say)
}

/// A place as it is typed, exact to a hundredth of a millimetre.
fn place(at: DVec2) -> Value {
    json!(at.to_array().map(|v| (v * 100.0).round() / 100.0 + 0.0))
}

/// Why a stair cannot go along with its opening in the floor with the number `home`.
fn in_the_way(before: &Plans, after: &Plans, number_of: u32, home: u32) -> Option<Message> {
    let (was, is) = (
        stair_with(before, number_of)?,
        stair_with(after, number_of)?,
    );
    let [en, de] = both(|language| is.title(language));
    let then = in_walls(before, was);
    let walls = in_walls(after, is).into_iter();
    let deeper = walls.filter(|(id, by)| *by > then.get(id).copied().unwrap_or(0.0) + FULL);
    if let Some((id, by)) = deeper.max_by(|a, b| a.1.total_cmp(&b.1)) {
        let mut sets = plans_of(after).map(|(_, set)| set);
        let set = sets.find(|set| set.wall(id).is_some())?;
        let [wall, wand] = both(|language| set.wall_name(id, language));
        let [far, weit] = both(|language| number(by, 0, language));
        return Some(Message::new(
            format!("{en} would have to stand {far} mm further aside there to be clear of {wall}."),
            format!("{de} müsste dort {weit} mm weiter zur Seite, um nicht in {wand} zu stehen."),
        ));
    }
    for floor in floors_of(after).filter(|floor| floor.number != home) {
        let [own, eigene] = both(|language| floor.title(language));
        if stands_on(was, floor) && !stands_on(is, floor) {
            return Some(Message::new(
                format!("The first step of {en} would not stand on {own} any more."),
                format!("Der Antritt von {de} stünde nicht mehr auf {eigene}."),
            ));
        }
        let Some(opening) = opening_of(was, floor) else {
            continue;
        };
        let sides = [was, is].map(|stair| missing(stair, floor, opening).unwrap_or_default());
        let [was, is] = sides;
        if let Some(by) = worse(was, is) {
            let ([far, weit], id) = (both(|language| number(by, 0, language)), opening.id);
            return Some(Message::new(
                format!(
                    "{en} goes up through opening {id} in {own} as well and would lack {far} mm there."
                ),
                format!(
                    "{de} geht auch durch Öffnung {id} in {eigene}, dort fehlten ihr {weit} mm."
                ),
            ));
        }
    }
    None
}

/// Moves these stairs and railings.
fn take(plans: &mut Plans, stairs: &[u32], railings: &[u32], way: DVec2) {
    let motion = Motion::Move(way.extend(0.0));
    for planned in plans.values_mut() {
        match &mut planned.recipe {
            Recipe::Stair(own) if stairs.contains(&own.number) => {
                if let Some(moved) = own.moved(&motion) {
                    **own = moved;
                }
            }
            Recipe::Railing(own) if railings.contains(&own.number) => {
                if let Some(moved) = own.moved(&motion) {
                    **own = moved;
                }
            }
            _ => {}
        }
    }
}

/// The names of stairs and railings.
fn names(plans: &Plans, stairs: &[u32], railings: &[u32]) -> (String, String) {
    let stairs = stairs_of(plans).filter(|own| stairs.contains(&own.number));
    let mut names: Vec<[String; 2]> = stairs.map(|own| both(|l| own.title(l))).collect();
    let railings = railings_of(plans).filter(|own| railings.contains(&own.number));
    names.extend(railings.map(|own| both(|l| own.title(l))));
    named(names.into_iter().map(|[en, de]| (en, de)))
}

/// Lets stairs and railings go along with an opening that was moved, unless `takes` says no, and says what went and what
/// stayed. A stair to which its opening is brought stays, unless `takes` says yes.
pub(crate) fn go_along(
    before: &Plans,
    after: &mut Plans,
    (home, id): (u32, u32),
    takes: Option<bool>,
) -> Vec<Message> {
    let floors = floor_with(before, home).zip(floor_with(after, home));
    let Some((old_floor, floor)) = floors.map(|(was, is)| (was, is.clone())) else {
        return Vec::new();
    };
    let Some((was, is)) = opening_with(old_floor, id).zip(opening_with(&floor, id)) else {
        return Vec::new();
    };
    let way = match Went::of(was, is) {
        Went::Nowhere => return Vec::new(),
        Went::By(way) => Some(way),
        Went::Otherwise => None,
    };
    let own = stairs_of(before);
    let own = own.filter(|stair| opening_of(stair, old_floor).is_some_and(|own| own.id == id));
    let mut stairs: Vec<&StairPlan> = own.collect();
    let (mut railings, mut partly) = (Vec::new(), Vec::new());
    for railing in railings_of(before) {
        let is_level = (railing.edge.bottom - old_floor.lowest(Surface::Top)).abs() <= LEVEL;
        let is_tied = |stair: u32| stairs.iter().any(|own| own.number == stair);
        let (count, all) = stands_along(railing, old_floor, was);
        if all || is_level && railing.stair.is_some_and(is_tied) {
            railings.push(railing.number);
        } else if count > 0 {
            partly.push(railing.number);
        }
    }
    let lacks = |stair: &StairPlan| {
        let was = missing(stair, old_floor, was).unwrap_or_default();
        (was, missing(stair, &floor, is).unwrap_or_default())
    };
    let comes_nearer = |stair: &&StairPlan| {
        let (was, is) = lacks(stair);
        sum(is) < sum(was) - FULL
    };
    let mut notes = Vec::new();
    let mut offers = None;
    if let Some(way) = way {
        let is_brought = takes.is_none() && stairs.iter().any(comes_nearer);
        let going: Vec<u32> = stairs.iter().map(|own| own.number).collect();
        let going = if is_brought { Vec::new() } else { going };
        if takes == Some(false) {
            offers = Some(way);
        } else {
            let mut moved = after.clone();
            take(&mut moved, &going, &railings, way);
            let mut reasons = going.iter();
            if let Some(why) = reasons.find_map(|own| in_the_way(before, &moved, *own, home)) {
                let (en, de) = names(before, &going, &railings);
                notes.push(Message::new(
                    format!("Did not go along with the opening: {en}. {}", why.en),
                    format!("Nicht mit der Öffnung mitgegangen: {de}. {}", why.de),
                ));
                railings.clear();
            } else {
                *after = moved;
                if !going.is_empty() || !railings.is_empty() {
                    let (en, de) = names(before, &going, &railings);
                    notes.push(Message::new(
                        format!(
                            "Went along with the opening: {en}. With `take_along=no` they stay where they are."
                        ),
                        format!(
                            "Mit der Öffnung mitgegangen: {de}. Mit „mitnehmen=nein“ bleiben sie stehen."
                        ),
                    ));
                }
                stairs.retain(|own| !going.contains(&own.number));
                railings.clear();
            }
        }
    }
    for stair in stairs {
        let (was, is) = lacks(stair);
        if let Some(by) = worse(was, is) {
            notes.push(stays((before, after), stair, (home, id), by, offers));
        }
    }
    // One that is tied to its stair is told with the opening that this needs.
    let is_free = |own: &&RailingPlan| own.stair.is_none() || partly.contains(&own.number);
    let left = railings_of(before).filter(is_free).map(|own| own.number);
    let left = left.filter(|own| railings.contains(own) || partly.contains(own));
    let left: Vec<u32> = left.collect();
    if !left.is_empty() {
        let (en, de) = names(before, &[], &left);
        notes.push(Message::new(
            format!("Stands where it was, although opening {id} is another one now: {en}."),
            format!("Steht, wo sie war, obwohl die Öffnung {id} jetzt anders liegt: {de}."),
        ));
    }
    notes
}

/// A stair for which its opening leaves too little room now, with the line that moves it by the same way.
/// It is tried first: if something is in the way there, that is said instead.
fn stays(
    (before, after): (&Plans, &Plans),
    stair: &StairPlan,
    (home, opening): (u32, u32),
    by: f64,
    way: Option<DVec2>,
) -> Message {
    let [en, de] = both(|language| stair.title(language));
    let [far, weit] = both(|language| number(by, 0, language));
    let text = Message::new(
        format!(
            "{en} stays where it is, and opening {opening} is {far} mm too small for it on one side."
        ),
        format!(
            "{de} bleibt, wo sie ist, und die Öffnung {opening} ist auf einer Seite {weit} mm zu klein für sie."
        ),
    );
    let Some(way) = way else {
        return text;
    };
    let mut moved = after.clone();
    take(&mut moved, &[stair.number], &[], way);
    if let Some(why) = in_the_way(before, &moved, stair.number, home) {
        return Message::new(
            format!("{} It cannot follow: {}", text.en, why.en),
            format!("{} Nachziehen geht nicht: {}", text.de, why.de),
        );
    }
    let line = Line::new("stair.edit", t("Move the stair", "Treppe verschieben"))
        .with("stair", stair.number)
        .with("start", place(stair.start + way));
    let (line_en, line_de) = line.quoted();
    Message::new(
        format!("{} {line_en} moves it by the same way.", text.en),
        format!("{} {line_de} verschiebt sie um denselben Weg.", text.de),
    )
    .going_on(line)
}

/// The first other stair in an opening for which there would be less room in the floor `then`, and how much it would lack.
fn left_short<'a>(
    plans: &'a Plans,
    own: &StairPlan,
    (floor, then): (&FloorPlan, &FloorPlan),
    id: u32,
) -> Option<(&'a StairPlan, f64)> {
    let others = stairs_of(plans).filter(|stair| stair.number != own.number);
    let mut others =
        others.filter(|stair| opening_of(stair, floor).is_some_and(|own| own.id == id));
    others.find_map(|stair| {
        let lacks = |floor| missing(stair, floor, opening_with(floor, id)?);
        let by = worse(
            lacks(floor).unwrap_or_default(),
            lacks(then).unwrap_or_default(),
        )?;
        Some((stair, by))
    })
}

/// Says of a stair that was moved by itself that its opening stays, and how that follows. `told` are openings, by floor, of which
/// something was said already, and `said` is all that was. A line is only named if it works on a copy.
pub(crate) fn openings_stay(
    before: &Plans,
    after: &Plans,
    told: &BTreeSet<(u32, u32)>,
    said: &[Message],
) -> Vec<Message> {
    let mut notes = Vec::new();
    for stair in stairs_of(after) {
        let Some(old) = stair_with(before, stair.number) else {
            continue;
        };
        let way = stair.start - old.start;
        let mut unmoved = stair.clone();
        unmoved.start = old.start;
        if way.length() < SAME || unmoved != *old {
            continue;
        }
        for floor in floors_of(after) {
            let was = floor_with(before, floor.number).and_then(|floor| opening_of(old, floor));
            let is = was.and_then(|was| opening_with(floor, was.id).filter(|is| *is == was));
            let Some(opening) = is.filter(|own| !told.contains(&(floor.number, own.id))) else {
                continue;
            };
            let lacks = |stair: &StairPlan, floor: &FloorPlan| {
                let opening = opening_with(floor, opening.id);
                let lacks = opening.and_then(|opening| missing(stair, floor, opening));
                sum(lacks.unwrap_or_default())
            };
            let (then, now) = (lacks(old, floor), lacks(stair, floor));
            // It was brought to its opening.
            if now < then - FULL {
                continue;
            }
            let mut brought = floor.clone();
            for own in &mut brought.openings {
                if own.id == opening.id {
                    own.middle += way;
                }
            }
            let ([en, de], id) = (both(|language| floor.title(language)), opening.id);
            let text = Message::new(
                format!("Opening {id} in {en} stays where it is."),
                format!("Die Öffnung {id} in {de} bleibt, wo sie ist."),
            );
            if brought.worked_out().is_err() {
                notes.push(Message::new(
                    format!("{} There is no room to move it by the same way.", text.en),
                    format!("{} Für denselben Weg ist dort kein Platz.", text.de),
                ));
                continue;
            }
            if let Some((other, by)) = left_short(after, stair, (floor, &brought), id) {
                let [own, eigene] = both(|language| other.title(language));
                let [far, weit] = both(|language| number(by, 0, language));
                let text = Message::new(
                    format!(
                        "{} Moved by the same way it would lack {far} mm for {own}.",
                        text.en
                    ),
                    format!(
                        "{} Um denselben Weg verlegt, fehlten {eigene} dort {weit} mm.",
                        text.de
                    ),
                );
                notes.push(larger(stair, floor, now, text, said));
                continue;
            }
            let mut line = Line::new("floor.opening", t("Move the opening", "Öffnung verlegen"))
                .with("floor", floor.number)
                .with("opening", id)
                .with("at", place(opening.middle + way));
            // Otherwise the stair would go on with it.
            if lacks(stair, &brought) >= now - FULL {
                line = line.with("take_along", false);
            }
            let (line_en, line_de) = line.quoted();
            notes.push(
                Message::new(
                    format!("{} {line_en} moves it by the same way.", text.en),
                    format!("{} {line_de} verlegt sie um denselben Weg.", text.de),
                )
                .going_on(line),
            );
        }
    }
    notes
}

/// Adds the line that makes an opening large enough for a stair that lacks room, unless it was said or the floor has none.
fn larger(
    stair: &StairPlan,
    floor: &FloorPlan,
    lacks: f64,
    text: Message,
    said: &[Message],
) -> Message {
    let output = stair.output().ok().filter(|_| lacks > FULL);
    let found = output.and_then(|output| larger_opening(stair, floor, &output));
    let Some((line, _)) = found.filter(|(_, has_room)| *has_room) else {
        return text;
    };
    let (en, de) = line.quoted();
    if said.iter().any(|text| text.en.contains(&en)) {
        return text;
    }
    Message::new(
        format!("{} {en} makes it large enough.", text.en),
        format!("{} {de} macht sie groß genug.", text.de),
    )
    .going_on(line)
}

/// How far a stair reaches beyond the end of its opening, if it ends within the sides of that.
fn beyond(stair: &StairPlan, opening: &Opening) -> Option<f64> {
    let exit = stair.output().ok()?.exit;
    let (end, on) = (exit.origin().truncate(), exit.x().truncate());
    let ways = corners_of(opening).map(|corner| corner - end);
    let across = ways.map(|way| on.perp_dot(way));
    let is_between = across.iter().any(|at| *at < 0.0) && across.iter().any(|at| *at > 0.0);
    let far = ways.iter().map(|way| way.dot(on)).fold(f64::MIN, f64::max);
    is_between.then_some(-far)
}

/// The run with which a stair that is too long ends at the edge of its opening.
fn run_that_fits(plans: &Plans, stair: &StairPlan, floor: &FloorPlan) -> Option<f64> {
    let opening = opening_of(stair, floor)?;
    let output = stair.output().ok()?;
    let too_long = beyond(stair, opening).filter(|by| *by > LEVEL)?;
    let with = |run: f64| StairPlan {
        goings: Goings::Run(run),
        ..stair.clone()
    };
    let mut last = (output.measures.run, too_long);
    let mut run = last.0 - too_long;
    // Where the stair turns, only a share of the run lies on the way to the end.
    for _ in 0..8 {
        let by = beyond(&with(run), opening)?;
        if by.abs() < SAME || (last.1 - by).abs() < SAME {
            break;
        }
        let next = run - by * (last.0 - run) / (last.1 - by);
        (last, run) = ((run, by), next);
    }
    let run = (run + SAME).floor();
    let short = with(run);
    let notes = short.output().ok()?.notes.len();
    let sides = missing(stair, floor, opening).zip(missing(&short, floor, opening));
    let then = in_walls(plans, stair);
    let mut walls = in_walls(plans, &short).into_iter();
    let is_better = run > 0.0
        && beyond(&short, opening)?.abs() <= FULL + LEVEL
        && notes <= output.notes.len()
        && sides.is_none_or(|(was, is)| sum(is) <= sum(was))
        && !walls.any(|(id, by)| by > then.get(&id).copied().unwrap_or(0.0) + FULL);
    is_better.then_some(run)
}

/// The joints of a stair that do not fit any more.
fn unfit(doc: &Doc, construction: u64) -> BTreeSet<JointId> {
    let mut all = doc.constructions.iter();
    let own = all.find(|own| own.id == construction);
    let joints = own.into_iter().flat_map(Construction::joints);
    joints
        .filter(|id| doc.model.misfit(*id).is_some())
        .collect()
}

/// The joints that would not fit any more if the posts of a stair were so thick.
fn unfit_with(doc: &Doc, construction: u64, post: f64) -> Option<BTreeSet<JointId>> {
    let mut plans = doc.constructions.plans();
    let Recipe::Stair(stair) = &mut plans.get_mut(&construction)?.recipe else {
        return None;
    };
    stair.rules.post = post;
    let mut then = doc.clone();
    rework(&mut then, Change::to(plans), &mut Vec::new()).ok()?;
    then.model.strain(&doc.model);
    Some(unfit(&then, construction))
}

/// The line that gives a stair posts with which this joint fits again, if thicker ones help and all others fit as before.
fn thicker_posts(doc: &Doc, id: JointId) -> Option<Line> {
    let Some(Misfit::Deep(depth)) = doc.model.misfit(id) else {
        return None;
    };
    for construction in doc.constructions.iter() {
        let Recipe::Stair(stair) = &construction.recipe else {
            continue;
        };
        if !construction.joints().any(|own| own == id) {
            continue;
        }
        let mut parts = construction.part_keys();
        if !parts.any(|(key, own)| own == depth.element && key.contains("post")) {
            return None;
        }
        let known = unfit(doc, construction.id);
        let mut thicker = POSTS
            .iter()
            .filter(|post| **post > stair.rules.post + LEVEL);
        let post = thicker.find(|post| {
            let then = unfit_with(doc, construction.id, **post);
            then.is_some_and(|then| !then.contains(&id) && then.is_subset(&known))
        })?;
        let line = Line::new("stair.parts", t("Thicker posts", "Dickere Pfosten"));
        return Some(line.bare("stair", stair.number).with("post", *post));
    }
    None
}

/// Says after a command with which posts the joints fit that do not fit any more.
pub(crate) fn say_posts(doc: &Doc, was: &frato_timber::Model, notes: &mut Vec<Message>) {
    let joints = doc
        .constructions
        .iter()
        .filter(|own| matches!(own.recipe, Recipe::Stair(_)));
    let joints = joints.flat_map(Construction::joints);
    let news = joints.filter(|id| doc.model.misfit(*id).is_some() && was.misfit(*id).is_none());
    let mut said = BTreeSet::new();
    for line in news.filter_map(|id| thicker_posts(doc, id)) {
        let (en, de) = line.quoted();
        if said.insert(en.clone()) {
            let text = Message::new(
                format!("With {en} the steps fit the posts again."),
                format!("Mit {de} passen die Stufen wieder in die Pfosten."),
            );
            notes.push(text.going_on(line));
        }
    }
}

/// Adds to what the check found on stairs the values with which they fit.
pub(crate) fn ways_out(doc: &Doc, findings: &mut [Finding]) {
    let mut plans = None;
    let owners = doc.constructions.owners();
    let recipe_of = |id: &u64| {
        let (own, _) = owners.get(&ElementId(*id))?;
        let mut all = doc.constructions.iter();
        all.find(|construction| construction.id == *own)
            .map(|own| &own.recipe)
    };
    let mut runs: HashMap<(u32, u32), Option<f64>> = HashMap::new();
    for finding in findings {
        if finding.kind == "unfit" {
            let joint = finding.joint.map(JointId);
            if let Some(line) = joint.and_then(|id| thicker_posts(doc, id)) {
                let (en, de) = line.quoted();
                finding.message.en += &format!(" With {en} it fits again.");
                finding.message.de += &format!(" Mit {de} passt sie wieder.");
            }
        }
        if !matches!(finding.kind, "overlap" | "inside") {
            continue;
        }
        let recipes: Vec<&Recipe> = finding.elements.iter().filter_map(recipe_of).collect();
        let (mut stairs, mut floors) = (recipes.iter(), recipes.iter());
        let stair = stairs.find_map(|recipe| match recipe {
            Recipe::Stair(stair) => Some(stair.as_ref()),
            _ => None,
        });
        let floor = floors.find_map(|recipe| match recipe {
            Recipe::Floor(floor) => Some(floor.as_ref()),
            _ => None,
        });
        let Some((stair, floor)) = stair.zip(floor) else {
            continue;
        };
        let plans = plans.get_or_insert_with(|| doc.constructions.plans());
        let run = runs.entry((stair.number, floor.number));
        let run = *run.or_insert_with(|| run_that_fits(plans, stair, floor));
        if let Some(run) = run {
            let line = Line::new("stair.edit", t("Fit the run", "Lauflänge anpassen"));
            let (en, de) = line.with("stair", stair.number).with("run", run).quoted();
            finding.message.en += &format!(" With {en} the stair ends at its opening.");
            finding.message.de += &format!(" Mit {de} endet die Treppe an ihrer Öffnung.");
        }
    }
}
