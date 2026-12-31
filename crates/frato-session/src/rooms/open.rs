//! Reasons a room is open. Proposed closures serve only as diagnostics; they never become outlines.

use std::collections::{BTreeSet, HashMap};

use frato_command::Message;
use frato_geom::{Areas, DVec2, DVec3, nearest_on};

use crate::checks::{Finding, Severity};
use crate::doc::Doc;
use crate::plan_sheets::Scope;
use crate::recipe::Recipe;

use super::{
    CLOSED, Footprint, GAP_ROUNDING, Gap, MOST_GAPS, Rooms, THREAD, TOUCH, WORTH_NAMING, WallKey,
    all_of, around, distance, is_room, joined, prints_by_storey, rooms_of, storeys_of, threads,
    wall_prints,
};

#[derive(Debug)]
pub(super) struct WrongStorey {
    wall: WallKey,
    storey: Message,
    span: Option<f64>,
    middle: DVec2,
    outline: Areas,
    walls: BTreeSet<WallKey>,
}

impl WrongStorey {
    pub(super) fn say(&self, here: &Message) -> Message {
        let wall = self.wall.label();
        let other = &self.storey;
        let span = self
            .span
            .map_or_else(String::new, |span| format!(" ({span:.0} mm)"));
        Message::new(
            format!(
                "{}: {} would close the open side{span}, but it belongs to {}.",
                here.en, wall.en, other.en,
            ),
            format!(
                "{}: {} würde die offene Seite schließen{span}, gehört aber zu {}.",
                here.de, wall.de, other.de,
            ),
        )
    }
}

/// The length and position of the closure come from the room's edge, not the wall beyond it.
fn side_in(outline: &Areas, along: DVec2, on_face: impl Fn(DVec2) -> bool) -> Option<[DVec2; 2]> {
    let edge = outline.rings().into_iter().next()?;
    edge.iter()
        .zip(edge.iter().cycle().skip(1))
        .filter(|(a, b)| (**b - **a).perp_dot(along).abs() <= TOUCH)
        .filter(|(a, b)| a.distance_squared(**b) > TOUCH * TOUCH && on_face(**a) && on_face(**b))
        .max_by(|(a, b), (c, d)| a.distance_squared(**b).total_cmp(&c.distance_squared(**d)))
        .map(|(a, b)| [*a, *b])
}

pub(super) fn wrong_storeys<'a>(
    own: &[&Footprint],
    ground: &Areas,
    inside: &Areas,
    others: impl Iterator<Item = (&'a (Message, Scope), &'a Vec<&'a Footprint>)>,
) -> Vec<WrongStorey> {
    let own_keys: BTreeSet<WallKey> = own.iter().map(|wall| wall.key).collect();
    let mut looked = BTreeSet::new();
    let candidates =
        others.flat_map(|((name, _), walls)| walls.iter().map(move |wall| (name, *wall)));
    let candidates = candidates.filter(|(_, wall)| {
        !own_keys.contains(&wall.key)
            // Stacked storeys often use exactly the same footprint; adding it cannot close anything new.
            && !own.iter().any(|other| other.low == wall.low && other.high == wall.high
                && other.layers == wall.layers)
            && own
                .iter()
                .filter(|other| {
                    (wall.low - CLOSED).cmple(other.high).all()
                        && (other.low - CLOSED).cmple(wall.high).all()
                })
                .take(2)
                .count()
                == 2
            && looked.insert(wall.key)
    });
    let mut wrong = Vec::new();
    for (name, candidate) in candidates.take(MOST_GAPS) {
        let near: Vec<Gap> = own
            .iter()
            .filter_map(|other| candidate.gap(other))
            .filter(|gap| gap.width <= CLOSED + GAP_ROUNDING)
            .collect();
        let closed = ground
            .with(&all_of(&candidate.layers))
            .with(&threads(&near));
        let extra = closed.closed_in().without(inside);
        for outline in extra
            .pieces()
            .filter(|area| area.area() >= WORTH_NAMING && is_room(area))
        {
            let (_, mut walls) = around(&outline, own);
            walls.insert(candidate.key);
            let edge = side_in(&outline, candidate.way().0, |at| {
                candidate.distance(at) <= TOUCH
            });
            let span = edge.map(|[from, to]| from.distance(to));
            let middle = edge.map_or_else(
                || outline.middle().map_or(candidate.start, |(point, _)| point),
                |[from, to]| from.midpoint(to),
            );
            wrong.push(WrongStorey {
                wall: candidate.key,
                storey: name.clone(),
                span,
                middle,
                outline,
                walls,
            });
        }
    }
    wrong
}

/// A missing whole side is looked for only at the requested point, not in every unfinished drawing.
fn missing_side(own: &[&Footprint], point: DVec2, storey: &Message) -> Option<Message> {
    let (ground, _) = joined(own);
    let groups: Vec<Areas> = ground.pieces().collect();
    let ends = own
        .iter()
        .filter_map(|wall| {
            let [a, _, c, _] = wall.layers.first()?;
            let group = groups
                .iter()
                .position(|group| group.contains(a.midpoint(*c)))?;
            let along = (wall.end - wall.start).normalize_or_zero();
            let ends = [(wall.start, along), (wall.end, -along)]
                .map(|(at, along)| (wall, at + wall.inward * wall.thickness / 2.0, along, group));
            Some(ends)
        })
        .flatten();
    let mut ends: Vec<_> = ends
        .filter(|(wall, at, _, _)| {
            !own.iter().any(|other| {
                other.key != wall.key
                    && (other.low - CLOSED).cmple(*at).all()
                    && (other.high + CLOSED).cmpge(*at).all()
                    && (other.distance(*at) <= CLOSED
                        || other.layers.iter().any(|quad| {
                            let [a, b, c, d] = *quad;
                            let turns = [(a, b), (b, c), (c, d), (d, a)]
                                .map(|(from, to)| (to - from).perp_dot(*at - from));
                            turns.iter().all(|turn| *turn >= 0.0)
                                || turns.iter().all(|turn| *turn <= 0.0)
                        }))
            })
        })
        .collect();
    ends.sort_by(|(_, a, _, _), (_, b, _, _)| {
        a.distance_squared(point)
            .total_cmp(&b.distance_squared(point))
    });
    ends.truncate(MOST_GAPS);
    let sides = ends
        .iter()
        .enumerate()
        .flat_map(|(index, (wall, from, along, group))| {
            ends.iter()
                .skip(index + 1)
                .filter_map(move |(other, to, their_way, other_group)| {
                    let across = (*to - *from).normalize_or_zero();
                    let width = from.distance(*to);
                    (group == other_group
                        && wall.key != other.key
                        && width > CLOSED
                        && along.dot(across).abs() < 0.95
                        && their_way.dot(across).abs() < 0.95)
                        .then_some((
                            *group,
                            Gap {
                                walls: [wall.key, other.key],
                                width,
                                is_across: false,
                                vertical: false,
                                ends: [*from, *to],
                            },
                        ))
                })
        });
    let mut sides: Vec<_> = sides.collect();
    let away = |side: &Gap| {
        let [a, b] = side.ends;
        nearest_on(a, b, point).distance_squared(point)
    };
    sides.sort_by(|(_, a), (_, b)| {
        a.width
            .total_cmp(&b.width)
            .then_with(|| away(a).total_cmp(&away(b)))
    });
    let mut partially_closed = false;
    for (group, side) in sides.into_iter().take(MOST_GAPS) {
        let closed = ground.with(&all_of(&[side.thread()])).closed_in();
        let Some(outline) = closed
            .pieces()
            .find(|area| area.contains(point) && area.area() >= WORTH_NAMING && is_room(area))
        else {
            continue;
        };
        partially_closed = true;
        // A diagonal to a partition could close one wedge while leaving an exterior end in the open.
        let mut all_ends = ends.iter().filter(|(_, _, _, own)| *own == group);
        if all_ends.any(|(wall, at, _, _)| {
            !outline.contains(*at) && distance(&outline, *at) > wall.thickness + CLOSED
        }) {
            continue;
        }
        let [from, to] = side.ends;
        let along = (to - from).normalize_or_zero();
        let Some([a, b]) = side_in(&outline, along, |at| {
            at.distance(nearest_on(from, to, at)) <= THREAD + TOUCH
        }) else {
            continue;
        };
        let width = a.distance(b).round();
        let [a, b] = side.walls.map(WallKey::label);
        return Some(Message::new(
            format!(
                "{}: there is no wall along the open side between {} and {} ({width:.0} mm).",
                storey.en, a.en, b.en
            ),
            format!(
                "{}: An der offenen Seite zwischen {} und {} fehlt eine Wand ({width:.0} mm).",
                storey.de, a.de, b.de
            ),
        ));
    }
    partially_closed.then(|| {
        Message::new(
            format!(
                "{}: the walls around this point leave a side open.",
                storey.en
            ),
            format!(
                "{}: Die Wände um diesen Punkt lassen eine Seite offen.",
                storey.de
            ),
        )
    })
}

pub(super) fn why_at(
    rooms: &Rooms,
    doc: &Doc,
    at: DVec3,
    height_limit: Option<f64>,
) -> Vec<Message> {
    let point = at.truncate();
    let near = |foot: f64| height_limit.is_none_or(|limit| (at.z - foot).abs() <= limit);
    let mut reasons = Vec::new();
    for storey in rooms.storeys.iter().filter(|storey| near(storey.foot)) {
        let wrong = storey
            .wrong_storey
            .iter()
            .filter(|own| own.outline.contains(point));
        reasons.extend(wrong.map(|own| own.say(&storey.name)));
        if let Some(area) = storey.opened.pieces().find(|area| area.contains(point)) {
            let gaps = storey.gaps.iter().filter(|gap| {
                gap.ends
                    .iter()
                    .any(|end| distance(&area, *end) <= 2.0 * THREAD)
            });
            reasons.extend(gaps.map(|gap| gap.say(&storey.name)));
        }
    }
    if reasons.is_empty() {
        let storeys = storeys_of(doc);
        let built = wall_prints(doc);
        let prints = prints_by_storey(doc, &storeys, &built);
        for ((name, _), prints) in storeys.iter().zip(&prints) {
            let foot = prints.iter().map(|wall| wall.base).reduce(f64::min);
            if foot.is_some_and(near) {
                reasons.extend(missing_side(prints, point, name));
            }
        }
    }
    reasons
}

pub(crate) fn findings(doc: &Doc, is_in_scope: impl Fn(u64) -> bool) -> Vec<Finding> {
    fn unit(key: WallKey) -> WallKey {
        match key {
            WallKey::Timberwall(number, _) => WallKey::Timberwall(number, 0),
            own => own,
        }
    }
    let rooms = rooms_of(doc, true);
    let mut members = HashMap::new();
    for own in doc.constructions.iter() {
        let of: fn(u32) -> WallKey = match &own.recipe {
            Recipe::Walls(_) => WallKey::Wall,
            Recipe::Timberwall(_) => |number| WallKey::Timberwall(number, 0),
            _ => continue,
        };
        for (number, id) in own.parts() {
            let entry = members.entry(of(number)).or_insert((id.0, false));
            entry.1 |= is_in_scope(id.0);
        }
    }
    let finding = |walls: &[WallKey], at: DVec3, words: Message| {
        let ids = walls.iter().filter_map(|key| members.get(&unit(*key)));
        if !ids.clone().any(|(_, in_scope)| *in_scope) {
            return None;
        }
        let mut found = Finding::new("room_gaps", Severity::Warning, words);
        let ids: BTreeSet<u64> = ids.map(|(id, _)| *id).collect();
        found.elements = ids.into_iter().collect();
        found.place = Some(at);
        Some(found)
    };
    rooms
        .storeys
        .iter()
        .flat_map(|storey| {
            let gaps = storey.gaps.iter().filter_map(|gap| {
                let [from, to] = gap.ends;
                finding(
                    &gap.walls,
                    from.midpoint(to).extend(storey.foot),
                    gap.say(&storey.name),
                )
            });
            let wrong = storey.wrong_storey.iter().filter_map(|own| {
                let walls: Vec<_> = own.walls.iter().copied().collect();
                finding(
                    &walls,
                    own.middle.extend(storey.foot),
                    own.say(&storey.name),
                )
            });
            gaps.chain(wrong)
        })
        .collect()
}
