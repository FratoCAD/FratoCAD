//! Names follow their rooms. Every command that changes the drawing passes here: a name goes with the room that it was
//! the name of, wherever the walls of that room are now. Specification: `docs/specs/rooms.md`, section 4, and for what
//! was said of the heating `docs/specs/building-envelope.md`, section 5.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Language, Message};
use frato_geom::{Areas, DVec2};

use crate::doc::Doc;
use crate::room_names::{RoomName, in_quotes, say_heating, say_waiting};
use crate::rooms::{Room, Rooms, WallKey, rooms_of};

/// Puts the names of the drawing where their rooms are after a change. Costs nothing without names.
pub(crate) fn follow_rooms(before: &Doc, doc: &mut Doc, notes: &mut Vec<Message>) {
    if before.rooms.is_empty()
        || (before.constructions == doc.constructions && before.building == doc.building)
    {
        return;
    }
    let (old, new) = (rooms_of(before, false), rooms_of(doc, false));
    // Names that the command itself gave or took away are none of these.
    let named = old.rooms.iter().filter_map(|room| {
        let at = room.given?;
        let own = doc.rooms.get(at)?;
        (before.rooms.get(at) == Some(own)).then_some((at, room))
    });
    let named: Vec<(usize, &Room)> = named.collect();
    let rooms: Vec<&Room> = named.iter().map(|(_, room)| *room).collect();
    let walls = [&old.wall_ends, &new.wall_ends];
    let found = matched(&rooms, &new.rooms, &walls);
    let targets: BTreeMap<usize, usize> = (named.iter().zip(&found))
        .filter_map(|((at, _), found)| Some((*at, (*found)?)))
        .collect();

    // Of several rooms that are one now the largest one gives it its name.
    let mut one: BTreeMap<usize, Vec<(usize, &Room)>> = BTreeMap::new();
    let mut lost = Vec::new();
    for (own, found) in named.iter().zip(&found) {
        match (found, doc.rooms.get(own.0)) {
            (Some(found), _) => one.entry(*found).or_default().push(*own),
            (None, Some(said)) if !said.name.is_empty() => lost.push(say_waiting(said)),
            (None, _) => {}
        }
    }
    let mut follows: BTreeMap<usize, RoomName> = BTreeMap::new();
    // What says nothing but the heating goes with its room: without a name nobody would find it again.
    let mut dropped = without_a_room(before, doc, &old, &targets);
    if !dropped.is_empty() {
        let count = dropped.len();
        notes.push(Message::new(
            format!(
                "Rooms without a name that are gone: {count}. What was set for their heating went with them."
            ),
            format!(
                "Räume ohne Namen, die es nicht mehr gibt: {count}. Ihre Angabe zur Heizung ist mit ihnen entfallen."
            ),
        ));
    }
    for (at, mut all) in one {
        all.sort_by(|(_, a), (_, b)| {
            let larger = b.outline.area().total_cmp(&a.outline.area());
            larger.then(a.number.cmp(&b.number))
        });
        let (Some((first, room)), Some(now)) = (all.first(), new.rooms.get(at)) else {
            continue;
        };
        // One of which only the heating is said has no name to give.
        let mut names = all.iter().map(|(_, room)| room.name.as_str());
        let name = names.find(|name| !name.is_empty()).unwrap_or_default();
        if let Some(own) = doc.rooms.get(*first) {
            let stays = room.outline == now.outline
                && room.foot.to_bits() == now.foot.to_bits()
                && now.contains(own.place().truncate());
            let at = if stays {
                own.at
            } else {
                now.middle().extend(now.foot).to_array()
            };
            let own = RoomName {
                at,
                name: name.to_owned(),
                heated: own.heated,
            };
            follows.insert(*first, own);
        }
        let others = all.iter().skip(1);
        dropped.extend(others.clone().map(|(at, _)| *at));
        let gone: BTreeSet<&str> = others
            .map(|(_, other)| other.name.as_str())
            .filter(|own| *own != name && !own.is_empty())
            .collect();
        if !gone.is_empty() {
            let gone = in_quotes(gone.into_iter());
            notes.push(Message::new(
                format!("Rooms have become one: it keeps the name „{name}“. Dropped: {gone}."),
                format!(
                    "Räume sind zu einem geworden: Er behält den Namen „{name}“. Entfallen: {gone}."
                ),
            ));
        }
    }
    if !lost.is_empty() {
        let (en, de): (Vec<String>, Vec<String>) =
            lost.into_iter().map(|own| (own.en, own.de)).unzip();
        let (en, de) = (en.join(", "), de.join(", "));
        notes.push(Message::new(
            format!("Walls do not close in these rooms any more: {en}. Their names are kept, `room` shows them."),
            format!("Diese Räume umschließen keine Wände mehr: {de}. Ihre Namen bleiben gemerkt, „raum“ zeigt sie."),
        ));
    }
    notes.extend(say_changed_heating(
        (&old, before),
        &new,
        &walls,
        &targets,
        &follows,
    ));
    notes.extend(say_back(before, &old, &new));
    // What waits for a room stands before the others, so that it takes no name away from a room.
    let count = before.rooms.len();
    let (mut names, mut added) = (Vec::new(), Vec::new());
    for (at, own) in std::mem::take(&mut doc.rooms).into_iter().enumerate() {
        if at >= count {
            added.push(own);
        } else if !follows.contains_key(&at) && !dropped.contains(&at) {
            names.push(own);
        }
    }
    names.extend(follows.into_values());
    names.append(&mut added);
    doc.rooms = names;
}

/// What says nothing but the heating and had a room that is gone, or none before either.
fn without_a_room(
    before: &Doc,
    doc: &Doc,
    old: &Rooms,
    targets: &BTreeMap<usize, usize>,
) -> BTreeSet<usize> {
    let own = before.rooms.iter().enumerate();
    let own = own.filter(|(at, own)| own.name.is_empty() && doc.rooms.get(*at) == Some(*own));
    let own = own.map(|(at, _)| at);
    let had_room = |at: usize| old.rooms.iter().any(|room| room.given == Some(at));
    own.filter(|at| !had_room(*at) || !targets.contains_key(at))
        .collect()
}

/// That rooms have become one or that one is divided, where that changes what somebody set for their heating.
fn say_changed_heating(
    (old, before): (&Rooms, &Doc),
    new: &Rooms,
    walls: &[&WallEnds; 2],
    targets: &BTreeMap<usize, usize>,
    follows: &BTreeMap<usize, RoomName>,
) -> Vec<Message> {
    let set = |room: &Room| before.rooms.get(room.given?)?.heated;
    if !old.rooms.iter().any(|room| set(room).is_some()) {
        return Vec::new();
    }
    let all: Vec<&Room> = old.rooms.iter().collect();
    let found = matched(&all, &new.rooms, walls);
    // Where each room is now; one that has a name or a value where that is.
    let now: Vec<(&Room, usize)> = (all.iter().zip(found))
        .filter_map(|(room, found)| {
            let own = room.given.and_then(|at| targets.get(&at).copied());
            Some((*room, own.or(found)?))
        })
        .collect();
    let mut out = Vec::new();
    for (at, room) in new.rooms.iter().enumerate() {
        let number = room.number;
        let parts: Vec<&Room> = (now.iter().filter(|(_, own)| *own == at))
            .map(|(room, _)| *room)
            .collect();
        let kept = parts.iter().filter_map(|own| follows.get(&own.given?));
        let kept = kept.map(|own| own.heated).next().flatten();
        if parts.len() < 2 || parts.iter().all(|own| set(own) == kept) {
            continue;
        }
        out.push(if let Some(heated) = kept {
            let said = say_heating(heated);
            Message::new(
                format!(
                    "Room {number} takes in several rooms and is now {} as a whole.",
                    said.en
                ),
                format!(
                    "Raum {number} umfasst jetzt mehrere Räume und ist im Ganzen {}.",
                    said.de
                ),
            )
        } else {
            let said = parts.iter().filter_map(|own| {
                let said = say_heating(set(own)?);
                Some(Message::new(
                    format!("{} ({})", own.title(Language::English), said.en),
                    format!("{} ({})", own.title(Language::German), said.de),
                ))
            });
            let (en, de): (Vec<String>, Vec<String>) = said.map(|own| (own.en, own.de)).unzip();
            let (en, de) = (en.join(", "), de.join(", "));
            Message::new(
                format!("Room {number} takes in several rooms. What was set for the heating of a part does not count any more: {en}."),
                format!("Raum {number} umfasst jetzt mehrere Räume. Was für die Heizung eines Teils gesetzt war, gilt nicht mehr: {de}."),
            )
        });
    }
    for (room, at) in &now {
        let Some(said) = set(room).map(say_heating) else {
            continue;
        };
        let parts = new.rooms.iter().enumerate();
        let parts = parts.filter(|(other, own)| {
            !now.iter().any(|(_, taken)| taken == other)
                && own.given.is_none()
                && room.shared(own) >= own.outline.area() / 2.0
        });
        let parts: Vec<String> = parts.map(|(_, own)| own.number.to_string()).collect();
        let Some(own) = new.rooms.get(*at).filter(|_| !parts.is_empty()) else {
            continue;
        };
        let (number, parts) = (own.number, parts.join(", "));
        out.push(Message::new(
            format!(
                "A room is divided: only room {number} stays {}. Nothing is set for: room {parts}.",
                said.en
            ),
            format!(
                "Ein Raum ist geteilt: Nur Raum {number} bleibt {}. Nichts gesetzt ist für: Raum {parts}.",
                said.de
            ),
        ));
    }
    out
}

/// That a name that waited has a room again, if it brings something for the heating.
fn say_back(before: &Doc, old: &Rooms, new: &Rooms) -> Vec<Message> {
    let back = new.rooms.iter().filter_map(|room| {
        let at = room.given?;
        let own = before.rooms.get(at).filter(|own| !own.name.is_empty())?;
        let heated = own.heated?;
        let is_new = own.name == room.name && !old.rooms.iter().any(|own| own.given == Some(at));
        is_new.then(|| {
            let (number, name, said) = (room.number, &own.name, say_heating(heated));
            Message::new(
                format!("Room {number} is „{name}“ again and {}.", said.en),
                format!("Raum {number} ist wieder „{name}“ und {}.", said.de),
            )
        })
    });
    back.collect()
}

/// How far the ends of a wall may lie from where the others of its house have gone, in mm.
const ASTRAY: f64 = 1.0;

type WallEnds = HashMap<WallKey, [DVec2; 2]>;

/// Where a room lies after its walls were moved, turned or mirrored together; where it was if they were not.
fn carried(room: &Room, [before, after]: &[&WallEnds; 2]) -> Areas {
    let pairs = room.walls.iter().filter_map(|number| {
        let ([old_start, old_end], [new_start, new_end]) =
            (before.get(number)?, after.get(number)?);
        Some([(*old_start, *new_start), (*old_end, *new_end)])
    });
    let pairs: Vec<[(DVec2, DVec2); 2]> = pairs.collect();
    let Some([(from, to), (end, now)]) = pairs.first().copied() else {
        return room.outline.clone();
    };
    let turned = (now - to).normalize_or_zero();
    let ways = [1.0, -1.0].map(|side| {
        let flat = move |at: DVec2| DVec2::new(at.x, at.y * side);
        let back = flat(end - from).normalize_or_zero() * DVec2::new(1.0, -1.0);
        let turn = turned.rotate(back);
        move |at: DVec2| to + turn.rotate(flat(at - from))
    });
    let way = ways.into_iter().find(|way| {
        let mut ends = pairs.iter().flatten();
        ends.all(|(old, new)| way(*old).distance(*new) < ASTRAY)
    });
    let Some(way) = way else {
        return room.outline.clone();
    };
    let rings = room.outline.rings().into_iter();
    let rings: Vec<Vec<DVec2>> = rings
        .map(|ring| ring.into_iter().map(&way).collect())
        .collect();
    Areas::of(rings.iter().map(Vec::as_slice))
}

/// For each of some rooms the place of the one that it is now: the one between the same walls, otherwise the one that
/// covers most of it and is not another one of them already. A room that has gone into one of those is that one too.
fn matched(old: &[&Room], new: &[Room], walls: &[&WallEnds; 2]) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = vec![None; old.len()];
    let mut taken: BTreeSet<usize> = BTreeSet::new();
    let mut take = |found: &mut Vec<Option<usize>>, mut pairs: Vec<(usize, usize, f64)>| {
        pairs.sort_by(|a, b| a.2.total_cmp(&b.2).then((a.0, a.1).cmp(&(b.0, b.1))));
        for (one, other, _) in pairs {
            if let Some(own) = found.get_mut(one)
                && own.is_none()
                && taken.insert(other)
            {
                *own = Some(other);
            }
        }
    };

    // An attic without walls is over those of the rooms below, which are other rooms.
    let mut between: HashMap<(&BTreeSet<WallKey>, bool), Vec<usize>> = HashMap::new();
    for (at, room) in new.iter().enumerate() {
        between
            .entry((&room.walls, room.is_under_roof_alone))
            .or_default()
            .push(at);
    }
    // Where several are between the same walls, those in the same place belong together, then those of the same size.
    let (mut places, mut sizes) = (Vec::new(), Vec::new());
    for (at, room) in old.iter().enumerate() {
        let Some(others) = between.get(&(&room.walls, room.is_under_roof_alone)) else {
            continue;
        };
        let place = carried(room, walls);
        for other in others {
            if let Some(now) = new.get(*other) {
                let shared = place.within(&now.outline).area();
                if shared > 0.0 {
                    places.push((at, *other, -shared));
                }
                sizes.push((at, *other, (now.outline.area() - room.outline.area()).abs()));
            }
        }
    }
    take(&mut found, places);
    take(&mut found, sizes);

    // What of a room is where now. A sliver of it does not make it that room.
    let mut parts = Vec::new();
    let mut whole: Vec<Option<(usize, f64)>> = vec![None; old.len()];
    for (at, room) in old.iter().enumerate() {
        if found.get(at).is_none_or(Option::is_some) {
            continue;
        }
        let half = room.outline.area() / 2.0;
        for (other, now) in new.iter().enumerate() {
            let shared = room.shared(now);
            if shared >= half.min(now.outline.area() / 2.0) && shared > 0.0 {
                parts.push((at, other, -shared));
            }
            let best = whole.get_mut(at);
            if let Some(best) = best.filter(|_| shared >= half && shared > 0.0)
                && best.is_none_or(|(_, most)| shared > most)
            {
                *best = Some((other, shared));
            }
        }
    }
    take(&mut found, parts);
    for (own, whole) in found.iter_mut().zip(whole) {
        *own = own.or(whole.map(|(other, _)| other));
    }
    found
}
