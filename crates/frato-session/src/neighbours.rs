//! Walls go with a neighbour that gets another place or another thickness: an end that stood at it moves
//! along its own wall to where the neighbour is now. What cannot follow stays and is named.
//! Specification: `docs/specs/wall.md`, section 6.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number};
use frato_geom::DVec2;
use frato_wall::{JunctionKind, Opening, Wall, WallError, WallId};

use crate::lifting::{LeftBehind, left_behind};
use crate::named::AllNamed;
use crate::recipe::{Planned, Plans, Recipe};
use crate::wall_plan::{WallPlan, direction, inward, regrouped, touch};
use crate::walls::{plans_mut, plans_of, points_of, walls_of};

/// Cosine of the angle from which on two walls run in one direction, as for their junctions.
const STRAIGHT: f64 = 0.94;
/// Cosine of the angle from which on a corner is no square one any more.
const SLANTED: f64 = 0.01;
/// Lengths that differ by less than this are one, in mm.
const NOTHING: f64 = 1e-6;
/// A length that is the same for a carpenter, in mm.
const SAME: f64 = 0.05;
/// Two plan points rounded to whole millimetres in X and Y can disagree by sqrt(2) mm.
const LINE_PLAY: f64 = 1.5;

type Walls = BTreeMap<WallId, (Wall, [String; 2])>;

/// The walls of some plans with their names in English and in German.
fn walls<'a>(plans: impl Iterator<Item = &'a WallPlan>) -> Walls {
    let of_plan = |plan: &'a WallPlan| {
        let name = |wall: &Wall| {
            [Language::English, Language::German].map(|l| plan.wall_name(wall.id.0, l))
        };
        let walls = plan.set.walls.iter();
        walls.map(move |wall| (wall.id, (wall.clone(), name(wall))))
    };
    plans.flat_map(of_plan).collect()
}

/// Whether a wall has other ends.
pub(crate) fn has_moved(was: &Wall, is: &Wall) -> bool {
    was.start.distance(is.start) > NOTHING || was.end.distance(is.end) > NOTHING
}

/// The walls that have other ends after a change.
pub(crate) fn moved_walls(before: &Plans, after: &Plans) -> BTreeSet<WallId> {
    let old: BTreeMap<WallId, &Wall> = walls_of(before).map(|wall| (wall.id, wall)).collect();
    let moved = walls_of(after).filter(|is| old.get(&is.id).is_some_and(|was| has_moved(was, is)));
    moved.map(|wall| wall.id).collect()
}

/// Whether a wall is somewhere else in plan, or thicker.
fn differs(was: &Wall, is: &Wall) -> bool {
    has_moved(was, is)
        || inward(was).distance(inward(is)) > NOTHING
        || (was.thickness() - is.thickness()).abs() > NOTHING
}

/// Whether a wall lies beside its old line now. How long it was does not count: its slanting corners changed that when it
/// moved before.
fn slid(was: &Wall, is: &Wall) -> bool {
    let aside = |from: DVec2, to: DVec2| (to - from).dot(inward(was));
    let (start, end) = (aside(was.start, is.start), aside(was.end, is.end));
    let is_forwards = direction(was).dot(direction(is)) > 0.0;
    is_forwards && (start - end).abs() <= SAME && start.abs().min(end.abs()) > NOTHING
}

/// Where the end of a wall that stood at another one belongs now: at the base line of the other one or at
/// the face at which it was, or else as deep in it as before.
fn goal(guest: &Wall, at_start: bool, was: &Wall, is: &Wall, tolerance: f64) -> Option<DVec2> {
    let end = if at_start { guest.start } else { guest.end };
    // Away from the end, into its own wall.
    let along = direction(guest) * if at_start { 1.0 } else { -1.0 };
    if along.dot(direction(is)).abs() >= STRAIGHT {
        return None;
    }
    let depth = (end - was.start).dot(inward(was));
    let depth = if depth.abs() <= tolerance {
        0.0
    } else if (depth - was.thickness()).abs() > tolerance {
        depth.min(is.thickness())
    } else if along.dot(inward(was)) < 0.0 || along.dot(inward(is)) > 0.0 {
        is.thickness()
    } else {
        // It came from the side of the face, and that is the base line now.
        0.0
    };
    let short = depth - (end - is.start).dot(inward(is));
    Some(end + along * (short / along.dot(inward(is))))
}

/// Whether two walls end at one point.
fn is_corner(a: &Wall, b: &Wall, tolerance: f64) -> bool {
    let ends = [a.start, a.end].into_iter();
    ends.flat_map(|own| [b.start, b.end].map(|other| own.distance(other)))
        .any(|gap| gap <= tolerance)
}

/// Whether an end of one of two walls lies on the line of the other one. At a corner that came apart neither does, also
/// where one still stands in the side of the other.
fn is_on_line(a: &Wall, b: &Wall, tolerance: f64) -> bool {
    [(a, b), (b, a)].into_iter().any(|(guest, host)| {
        let aside = |end: DVec2| (end - host.start).dot(inward(host)).abs();
        aside(guest.start).min(aside(guest.end)) <= tolerance
    })
}

/// How far the origin for measures along the wall went when it stretched. A turn or a
/// translation carries the measures with it. Supplying an unchanged end makes no difference.
pub(crate) fn start_shift(was: &Wall, start: DVec2, end: DVec2) -> f64 {
    let along = direction(was);
    let line = end - start;
    let first = start - was.start;
    let last = end - was.end;
    if first.length() <= LINE_PLAY
        || first.distance(last) <= LINE_PLAY
        || line.perp_dot(along).abs() > LINE_PLAY
        || line.dot(along) <= 0.0
    {
        return 0.0;
    }
    first.dot(along)
}

/// A wall edited directly and a wall following its neighbour keep the same places.
pub(crate) fn set_line(wall: &mut Wall, openings: &mut [Opening], start: DVec2, end: DVec2) {
    let by = start_shift(wall, start, end);
    (wall.start, wall.end) = (start, end);
    if by == 0.0 {
        return;
    }
    points_of(wall).for_each(|point| point.x -= by);
    let own = openings.iter_mut().filter(|o| o.wall == wall.id);
    own.for_each(|opening| opening.position -= by);
    wall.joints
        .iter_mut()
        .for_each(|joint| joint.position -= by);
}

/// Puts the ends of a wall somewhere else on its line.
pub(crate) fn stretch(plans: &mut Plans, id: WallId, start: DVec2, end: DVec2) {
    for plan in plans_mut(plans) {
        let mut walls = plan.set.walls.iter_mut();
        let Some(wall) = walls.find(|wall| wall.id == id) else {
            continue;
        };
        // A wall that follows a side of the floor moves on the plane, not horizontally.
        // Its neighbours already need that foot when deciding which ends meet.
        if wall.cross.foot.is_some() {
            wall.base = frato_wall::foot_at(wall, start);
        }
        set_line(wall, &mut plan.set.openings, start, end);
        return;
    }
}

/// One of these walls that cannot be built as it is now, and why.
fn unfit(
    plans: &Plans,
    before: &[&Recipe],
    among: &BTreeSet<WallId>,
) -> Option<(WallId, [String; 2])> {
    if among.is_empty() {
        return None;
    }
    let plans = regrouped(plans.clone(), before);
    let sets = plans_of(&plans).map(|(_, plan)| &plan.set);
    let sets = sets.filter(|set| set.walls.iter().any(|wall| among.contains(&wall.id)));
    for set in sets {
        let Err(error) = frato_wall::build(set) else {
            continue;
        };
        let wall = match &error {
            WallError::WallTooShort { wall, .. }
            | WallError::OpeningBeyondWall { wall, .. }
            | WallError::DrawnDoesNotFit { wall, .. } => Some(*wall),
            WallError::OpeningTooClose { opening, .. }
            | WallError::OpeningTooHigh { opening, .. }
            | WallError::OpeningAcrossPlate { opening, .. } => {
                let mut openings = set.openings.iter();
                let own = openings.find(|own| own.id == *opening);
                own.map(|own| own.wall)
            }
            _ => None,
        };
        if let Some(wall) = wall.filter(|wall| among.contains(wall)) {
            let why = [error.to_string(), error.german()];
            return Some((wall, why.map(|why| why.trim_end_matches('.').to_owned())));
        }
    }
    None
}

/// Takes along the ends of walls that stood at one that is somewhere else now. Says which walls could not
/// follow and which ones do not meet any more, then what stood on a wall that moved and is where it was, and
/// last which walls have another length.
pub(crate) fn follow(
    plans: &mut Plans,
    before: &[&Recipe],
    notes: &mut Vec<Message>,
) -> Option<LeftBehind> {
    all_follow(plans, before, notes).0
}

/// The first wall that cannot follow its neighbour, and why.
pub(crate) fn stays_behind(before: &Plans, after: &Plans) -> Option<Message> {
    let before: Vec<&Recipe> = before.values().map(|planned| &planned.recipe).collect();
    let (_, stay) = all_follow(&mut after.clone(), &before, &mut Vec::new());
    let (id, [why, why_de]) = stay.into_iter().next()?;
    let mut plans = plans_of(after).filter(|(_, plan)| plan.wall(id.0).is_some());
    let (_, plan) = plans.next()?;
    Some(Message::new(
        format!(
            "{} cannot follow: {why}",
            plan.wall_name(id.0, Language::English)
        ),
        format!(
            "{} kann nicht folgen: {why_de}",
            plan.wall_name(id.0, Language::German)
        ),
    ))
}

/// The same, with the walls that stay and why.
fn all_follow(
    plans: &mut Plans,
    before: &[&Recipe],
    notes: &mut Vec<Message>,
) -> (Option<LeftBehind>, BTreeMap<WallId, [String; 2]>) {
    let earlier = || {
        before.iter().filter_map(|recipe| match recipe {
            Recipe::Walls(plan) => Some(plan),
            _ => None,
        })
    };
    let old = walls(earlier());
    let new = walls(plans_of(plans).map(|(_, plan)| plan));
    let both = |id: &WallId| Some((&old.get(id)?.0, &new.get(id)?.0));
    let is_elsewhere = |id: &WallId| both(id).is_some_and(|(was, is)| differs(was, is));
    let is_changed = |id: &WallId| {
        is_elsewhere(id)
            || both(id).is_some_and(|(was, is)| {
                (was.base - is.base).abs() > NOTHING
                    || (was.cross.foot.is_some() && was.foot != is.foot)
            })
    };
    let changed: BTreeSet<WallId> = old.keys().copied().filter(is_changed).collect();
    if changed.is_empty() {
        return (None, BTreeMap::new());
    }
    let name = |id: &WallId| {
        new.get(id)
            .map(|(_, name)| name.clone())
            .unwrap_or_default()
    };

    let mut goals: BTreeMap<WallId, [Option<DVec2>; 2]> = BTreeMap::new();
    // Walls that slid, with the neighbours at their slanting corners and which end of these is there.
    let mut slanting: BTreeMap<WallId, Vec<(WallId, bool)>> = BTreeMap::new();
    let mut stay: BTreeMap<WallId, [String; 2]> = BTreeMap::new();
    let mut refuse = |guest: WallId, host: WallId, why: [&str; 2]| {
        let [en, de] = name(&host);
        let [why, why_de] = why;
        stay.insert(guest, [format!("{why} {en}"), format!("{why_de} {de}")]);
    };
    for plan in earlier() {
        if !plan.set.walls.iter().any(|wall| is_elsewhere(&wall.id)) {
            continue;
        }
        let tolerance = plan.set.junction_tolerance;
        for junction in frato_wall::junctions(&plan.set).unwrap_or_default() {
            let pair = (junction.butts, junction.runs_through);
            let other = (junction.kind == JunctionKind::Corner).then_some((pair.1, pair.0));
            for (guest, host) in [Some(pair), other].into_iter().flatten() {
                let Some(((old_own, own), (was, is))) = both(&guest).zip(both(&host)) else {
                    continue;
                };
                if has_moved(old_own, own) || !is_elsewhere(&host) {
                    continue;
                }
                let is_at_start =
                    |wall: &Wall| wall.start.distance(junction.at) < wall.end.distance(junction.at);
                let at_start = is_at_start(own);
                let Some(goal) = goal(own, at_start, was, is, tolerance) else {
                    // A wall in one line, or with a slight bend, did so before. It has nothing to follow if the other one
                    // stays where it is.
                    let did = direction(own).dot(direction(was)).abs() >= STRAIGHT;
                    let why = if did {
                        [
                            "runs in the same direction as",
                            "läuft in derselben Richtung wie",
                        ]
                    } else {
                        [
                            "runs in the same direction now as",
                            "läuft jetzt in derselben Richtung wie",
                        ]
                    };
                    if !did || has_moved(was, is) {
                        refuse(guest, host, why);
                    }
                    continue;
                };
                let mut there = own.clone();
                if at_start {
                    there.base = frato_wall::foot_at(own, goal);
                    there.start = goal;
                } else {
                    there.end = goal;
                }
                if (there.end - there.start).dot(direction(own)) <= 0.0 {
                    refuse(
                        guest,
                        host,
                        ["lies wholly behind", "liegt jetzt ganz hinter"],
                    );
                    continue;
                }
                let is_slanting = direction(own).dot(direction(is)).abs() > SLANTED;
                let mut ends = vec![(guest, at_start)];
                if junction.kind == JunctionKind::Corner && is_slanting && slid(was, is) {
                    ends.push((host, is_at_start(was)));
                    slanting.entry(host).or_default().push((guest, at_start));
                } else if !touch(&there, is, tolerance) {
                    continue;
                }
                for (wall, at_start) in ends {
                    let [start, end] = goals.entry(wall).or_default();
                    let place = if at_start { start } else { end };
                    *place = place.or(Some(goal));
                }
            }
        }
    }
    // Moved so far that its neighbours cross before they reach it, a wall stays as long as it was.
    slanting.retain(|host, corners| {
        let ends = goals.get(host).copied().unwrap_or_default();
        let [start, end] = ends;
        let is_left = new.get(host).is_some_and(|(own, _)| {
            let way = end.unwrap_or(own.end) - start.unwrap_or(own.start);
            way.dot(direction(own)) > 0.0
        });
        if !is_left {
            goals.remove(host);
            for (guest, at_start) in corners.iter() {
                if let Some([start, end]) = goals.get_mut(guest) {
                    *(if *at_start { start } else { end }) = None;
                }
            }
        }
        is_left
    });
    // An end that has a new place at one wall does not need the other.
    let mut went: BTreeSet<WallId> = BTreeSet::new();
    for (id, [start, end]) in &goals {
        let Some((own, _)) = new.get(id) else {
            continue;
        };
        if stay.contains_key(id) {
            continue;
        }
        let (start, end) = (start.unwrap_or(own.start), end.unwrap_or(own.end));
        if start.distance(own.start) > NOTHING || end.distance(own.end) > NOTHING {
            stretch(plans, *id, start, end);
            went.insert(*id);
        }
    }
    while let Some((id, why)) = unfit(plans, before, &went) {
        went.remove(&id);
        if let Some((own, _)) = new.get(&id) {
            stretch(plans, id, own.start, own.end);
        }
        stay.insert(id, why);
    }

    let now: BTreeMap<WallId, Wall> = walls_of(plans)
        .map(|wall| (wall.id, wall.clone()))
        .collect();
    let words = |id: &WallId| {
        let (was, is) = (new.get(id)?.0.length(), now.get(id)?.length());
        let [en, de] = name(id);
        if (was - is).abs() < SAME {
            return Some((en, de));
        }
        let long = |value: f64, language| {
            let text = number(value, 1, language);
            text.trim_end_matches('0')
                .trim_end_matches(['.', ','])
                .to_owned()
        };
        let [was_en, is_en] = [was, is].map(|value| long(value, Language::English));
        let [was_de, is_de] = [was, is].map(|value| long(value, Language::German));
        Some((
            format!("{en} ({is_en} long instead of {was_en})"),
            format!("{de} ({is_de} lang statt {was_de})"),
        ))
    };
    let (own, others): (Vec<&WallId>, Vec<&WallId>) =
        went.iter().partition(|id| slanting.contains_key(*id));
    let (en, de): (Vec<String>, Vec<String>) = own.into_iter().filter_map(words).unzip();
    let fitted = (!en.is_empty()).then(|| {
        Message::new(
            format!("Fits its slanting corners again: {}.", en.join(", ")),
            format!("Passt wieder an die schrägen Ecken: {}.", de.join(", ")),
        )
    });
    let (en, de): (Vec<String>, Vec<String>) = others.into_iter().filter_map(words).unzip();
    let went = (!en.is_empty()).then(|| {
        Message::new(
            format!("Neighbours went along: {}.", en.join(", ")),
            format!("Die Nachbarn gehen mit: {}.", de.join(", ")),
        )
    });
    for (id, [why, why_de]) in &stay {
        let [en, de] = name(id);
        notes.push(Message::new(
            format!("{en} stays as it is: {why}."),
            format!("{de} bleibt, wie sie ist: {why_de}."),
        ));
    }
    // What met before and does not any more.
    let tolerance = earlier().map(|plan| plan.set.junction_tolerance);
    let tolerance = tolerance.fold(0.0, f64::max);
    let mut apart: Vec<[String; 2]> = Vec::new();
    let mut open: Vec<[String; 2]> = Vec::new();
    for (id, (one, _)) in &old {
        for (other_id, (other, _)) in old.range(*id..).skip(1) {
            let is_meant = changed.contains(id) || changed.contains(other_id);
            let is_told = stay.contains_key(id) && changed.contains(other_id)
                || stay.contains_key(other_id) && changed.contains(id);
            let Some((now, other_now)) = now.get(id).zip(now.get(other_id)) else {
                continue;
            };
            if !is_meant || is_told || !touch(one, other, tolerance) {
                continue;
            }
            let ([a, a_de], [b, b_de]) = (name(id), name(other_id));
            let pair = [format!("{a} and {b}"), format!("{a_de} und {b_de}")];
            if !touch(now, other_now, tolerance) {
                apart.push(pair);
            } else if is_corner(one, other, tolerance) && !is_on_line(now, other_now, tolerance) {
                let behind = [(id, [&a, &a_de]), (other_id, [&b, &b_de])];
                let mut behind = behind.into_iter().filter(|(id, _)| !changed.contains(id));
                let [en, de] = pair;
                open.push(match behind.next() {
                    Some((_, [own, own_de])) => [
                        format!("{en} ({own} stays behind)"),
                        format!("{de} ({own_de} bleibt zurück)"),
                    ],
                    None => [en, de],
                });
            }
        }
    }
    let list = |pairs: &[[String; 2]], at: usize| {
        let texts = pairs.iter().filter_map(|pair| pair.get(at).cloned());
        texts.collect::<Vec<_>>().join(", ")
    };
    if !apart.is_empty() {
        notes.push(Message::new(
            format!("Do not meet any more: {}.", list(&apart, 0)),
            format!("Treffen nicht mehr aufeinander: {}.", list(&apart, 1)),
        ));
    }
    if !open.is_empty() {
        notes.push(Message::new(
            format!("Make no corner any more: {}.", list(&open, 0)),
            format!("Bilden keine Ecke mehr: {}.", list(&open, 1)),
        ));
    }
    let left = if old.keys().any(is_elsewhere) {
        let earlier = before.iter().zip(0..).map(|(recipe, id)| {
            let name = String::new();
            let recipe = (*recipe).clone();
            (id, Planned { name, recipe })
        });
        left_behind(&Plans::of(earlier, AllNamed::default()), plans).map(|left| left.tell(notes))
    } else {
        None
    };
    notes.extend(fitted);
    notes.extend(went);
    (left, stay)
}
