//! `floor.girder`: beams that carry the joists of a floor between the walls, with their posts. What is made of
//! them is in `docs/specs/floor.md`, section 2.

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec,
};
use frato_floor::{FloorError, Girder, GirderPlace, Posts, Section, Support, floor_over};
use frato_geom::{DVec2, DVec3};
use frato_timber::Element;
use serde_json::json;

use crate::floor_plan::Surface;
use crate::floor_plan::{FloorGirder, FloorPlan, GirderEnd, refusal};
use crate::floor_walls::supports;
use crate::floors::{EVEN, FLOOR, change_floors, floors_of, unknown_floor};
use crate::params::{Args, bad, need};
use crate::recipe::{Built, Plans, Recipe};
use crate::roofs::material;
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::walls::{count, flag, length, next_number, one_of};

const PLACES: [Choice; 2] = [
    choice("under", "On top of it", "Oben auf ihm"),
    choice(
        "flush",
        "Between, level with it at the top (they hang in it)",
        "Dazwischen, oben bündig (sie hängen darin)",
    ),
];

const fn point(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Point, Fallback::Optional)
}

pub(crate) const GIRDER: CommandSpec = spec(
    "floor.girder",
    t("girder", "unterzug"),
    t("Girder under the floor", "Unterzug der Decke"),
    t(
        "Lays a beam under the joists of a floor or between them, from wall to wall, and sets posts under it. One point is enough: the girder then runs square to the joists over the whole floor. With the number of a girder, that one is changed or removed. The sizes are usual ones and no proof of strength.",
        "Legt einen Träger unter die Balken einer Decke oder dazwischen, von Wand zu Wand, und stellt Stützen darunter. Ein Punkt genügt: Dann läuft der Unterzug quer zu den Balken über die ganze Decke. Mit der Nummer eines Unterzugs wird dieser geändert oder entfernt. Die Maße sind übliche Werte und kein statischer Nachweis.",
    ),
    CommandGroup::Create,
    None,
    &[
        point("from", "One end", "Ein Ende"),
        point(
            "to",
            "Other end (without it: over the whole floor)",
            "Anderes Ende (ohne Angabe: über die ganze Decke)",
        ),
        one_of("place", "The joists lie", "Die Balken liegen", &PLACES),
        length("width", "Width", "Breite"),
        length("height", "Height", "Höhe"),
        flag("posts", "Posts under it", "Stützen darunter"),
        length(
            "spacing",
            "Largest distance between posts",
            "Größter Abstand der Stützen",
        ),
        length(
            "post_width",
            "Posts along the girder",
            "Stützen in Richtung des Unterzugs",
        ),
        length(
            "post_depth",
            "Posts across the girder",
            "Stützen quer zum Unterzug",
        ),
        length(
            "foot",
            "Height at which the posts stand",
            "Höhe, auf der die Stützen stehen",
        ),
        p(
            "material",
            "Material",
            "Material",
            ParamKind::Text,
            Fallback::Optional,
        ),
        count("girder", "Number of the girder", "Nummer des Unterzugs"),
        FLOOR,
        p(
            "remove",
            "Remove the girder",
            "Unterzug entfernen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
        PRESET,
    ],
);

impl Session {
    pub(crate) fn floor_girder(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let number = args.count("girder");
        let number = number.map(|number| u32::try_from(number).unwrap_or(u32::MAX));
        let removes = args.flag("remove") == Some(true);
        if removes && number.is_none() {
            return Err(bad(
                "girder",
                "say which girder goes",
                "Es fehlt, welcher Unterzug entfernt werden soll",
            ));
        }
        let title = Message::new("Girder under the floor", "Unterzug der Decke");
        self.edit_plans(title, |plans| {
            let home = floor_with(plans, args, number)?;
            let mut done = number.unwrap_or_default();
            change_floors(plans, |floor| {
                if floor.number != home {
                    return Ok(());
                }
                if removes {
                    floor.girders.retain(|own| Some(own.beam.id) != number);
                    return Ok(());
                }
                let place = floor.girders.iter().position(|o| Some(o.beam.id) == number);
                let known = place.and_then(|place| floor.girders.get(place));
                let girder = girder(floor, known, args)?;
                done = girder.beam.id;
                match place.and_then(|place| floor.girders.get_mut(place)) {
                    Some(slot) => *slot = girder,
                    None => floor.girders.push(girder),
                }
                Ok(())
            })?;
            Ok(json!({ "girder": done, "floor": home }))
        })
    }
}

/// The floor a girder is of or comes to: the one that is named, that has the girder, or that lies there; of
/// several floors above each other the lowest one over the point.
fn floor_with(plans: &Plans, args: &Args, girder: Option<u32>) -> Result<u32, CommandError> {
    let mut floors: Vec<&FloorPlan> = floors_of(plans).collect();
    if let Some(number) = args.count("floor") {
        let number = u32::try_from(number).unwrap_or(u32::MAX);
        floors.retain(|floor| floor.number == number);
        if floors.is_empty() {
            return Err(unknown_floor(number));
        }
    }
    let given = args.vector("from");
    let middle = args
        .vector("to")
        .zip(given)
        .map(|(to, from)| to.midpoint(from));
    match (girder, middle.or(given)) {
        (Some(id), _) => {
            floors.retain(|floor| floor.girders.iter().any(|girder| girder.beam.id == id));
            if floors.is_empty() {
                return Err(bad(
                    "girder",
                    format!("there is no girder {id}"),
                    format!("Es gibt keinen Unterzug {id}"),
                ));
            }
        }
        (None, Some(point)) => {
            // A point on either edge still names this floor, also after a turn.
            floors.retain(|floor| {
                floor_over(&floor.corners, point.truncate(), DVec2::X, 2.0 * AT_EDGE)
                    .iter()
                    .any(|[a, b]| *a <= AT_EDGE && *b >= -AT_EDGE)
            });
            // One who points from below means the floor above, also who stands on another floor.
            let is_over = |floor: &&FloorPlan| {
                floor.height_at(Surface::Top, point.truncate()) > point.z + EVEN
            };
            if floors.iter().any(is_over) {
                floors.retain(is_over);
            }
            let away = |floor: &&FloorPlan| {
                (floor.height_at(Surface::Bottom, point.truncate()) - point.z).abs()
            };
            let nearest = floors.iter().map(away).fold(f64::MAX, f64::min);
            floors.retain(|floor| away(floor) <= nearest + EVEN);
            if floors.is_empty() {
                return Err(bad(
                    "from",
                    "there is no floor over this point",
                    "Über diesem Punkt ist keine Decke",
                ));
            }
        }
        (None, None) => {
            return Err(bad(
                "from",
                "say where the girder goes: one point under the floor, or both ends",
                "Es fehlt der Ort des Unterzugs: ein Punkt unter der Decke oder beide Enden",
            ));
        }
    }
    match floors.as_slice() {
        [floor] => Ok(floor.number),
        _ => Err(bad(
            "floor",
            "there are several such floors; give the number of one",
            "Es gibt mehrere solche Decken; nötig ist die Nummer einer davon",
        )),
    }
}

/// An end of a girder this near to the edge of the floor or to the face of a wall lies at it.
const AT_EDGE: f64 = 1.0;
/// So much beyond the edge comes from the arithmetic only.
const EXACT: f64 = 1e-3;
/// A girder is no shorter than this.
const SHORTEST: f64 = 300.0 - 1e-6;
/// A girder that meets a wall at less than this (sine of the angle) does not end at it.
const FLAT: f64 = 0.2;

/// How far the floor reaches from a point in a direction, at any of its corners.
fn reach(corners: &[DVec2], from: DVec2, way: DVec2) -> f64 {
    let places = corners.iter().map(|corner| (*corner - from).dot(way));
    places.fold(f64::MIN, f64::max)
}

/// How far from the edge an end belongs to it: on the thickest of the walls that carry the floor.
fn on_the_wall(walls: &[Support]) -> f64 {
    let walls = walls.iter().filter(|wall| !wall.on_top);
    walls.map(|wall| wall.left + wall.right).fold(0.0, f64::max) + AT_EDGE
}

/// Where the faces of a wall and of its studs lie, to the left of its middle.
fn faces(wall: &Support) -> [f64; 4] {
    let half = wall.width / 2.0;
    [wall.left, -wall.right, half, -half]
}

/// The direction of a wall, and how far a point lies along it and to the left of its middle.
fn beside(wall: &Support, at: DVec2) -> (DVec2, DVec2) {
    let along = (wall.to - wall.from).normalize_or_zero();
    let away = at - wall.from;
    (along, DVec2::new(away.dot(along), along.perp_dot(away)))
}

/// The number of the face at which an end lies, if it lies at one of this wall.
fn face_at(wall: &Support, at: DVec2, way: DVec2) -> Option<usize> {
    let (along, place) = beside(wall, at);
    let room = wall.left + wall.right;
    let reach = -room..=wall.from.distance(wall.to) + room;
    if wall.on_top || along.perp_dot(way).abs() < FLAT || !reach.contains(&place.x) {
        return None;
    }
    let mut faces = faces(wall).into_iter();
    faces.position(|face| (place.y - face).abs() <= AT_EDGE)
}

/// Where the end of a girder comes to when the floor gets another outline; `way` points out of the girder. One at the edge
/// goes with it. One at the face of a wall stays there. One that is so `near` to the edge keeps its distance, and one
/// further inside stays. All that is seen from where it lies.
fn end(beam: (DVec2, DVec2), width: f64, walls: &[Support], was: &[DVec2], is: &[DVec2]) -> DVec2 {
    let (at, way) = beam;
    let near = on_the_wall(walls);
    let own = floor_over(was, at, way, width).into_iter();
    let own = own.min_by(|a, b| a[1].abs().total_cmp(&b[1].abs()));
    let own = own.filter(|[_, high]| high.abs() <= near);
    let is_at_edge = own.is_some_and(|[_, high]| high.abs() <= AT_EDGE);
    let by = if !is_at_edge && reach(was, at, way).abs() <= AT_EDGE {
        // Older drawings hold it where the floor ends at any of its sides, for one that was drawn across all of it.
        Some(reach(is, at, way))
    } else if !is_at_edge && walls.iter().any(|wall| face_at(wall, at, way).is_some()) {
        None
    } else {
        own.and_then(|own| {
            let new = floor_over(is, at, way, width).into_iter();
            let new = new.filter(|new| new[0] < own[1] && own[0] < new[1]);
            let edge = new.map(|[_, high]| high).reduce(f64::max);
            edge.map(|edge| edge - own[1])
        })
    };
    // Adding and taking away again must not change an end that stays.
    let by = by.filter(|by| by.is_finite() && by.abs() > 1e-6);
    by.map_or(at, |by| at + way * by)
}

/// The line of a girder when the floor on these walls gets another outline: it stays where it is, and its ends go with
/// the edges at which they lie.
pub(crate) fn with_the_edge(
    FloorGirder { beam, ends, .. }: &FloorGirder,
    walls: &[Support],
    was: &[DVec2],
    is: &[DVec2],
) -> (DVec2, DVec2) {
    let along = (beam.to - beam.from).normalize_or_zero();
    if along == DVec2::ZERO {
        return (beam.from, beam.to);
    }
    let width = beam.section.width;
    let goes = |at: DVec2, way: DVec2, own: Option<GirderEnd>| match own {
        Some(GirderEnd::Wall | GirderEnd::Inside) => at,
        Some(GirderEnd::Edge) | None => end((at, way), width, walls, was, is),
    };
    let [from, to] = each(*ends);
    (goes(beam.from, -along, from), goes(beam.to, along, to))
}

/// The same when the walls under the floor went too and are now as `is`: an end at the face of a wall goes with that wall.
pub(crate) fn with_edge_and_wall(
    girder: &FloorGirder,
    (walls, now): (&[Support], &[Support]),
    was: &[DVec2],
    is: &[DVec2],
) -> (DVec2, DVec2) {
    let FloorGirder { beam, ends, .. } = girder;
    let along = (beam.to - beam.from).normalize_or_zero();
    let (from, to) = with_the_edge(girder, walls, was, is);
    let goes = |(at, way): (DVec2, DVec2), other, edge: DVec2, own| {
        if edge != at || own == Some(GirderEnd::Inside) || along == DVec2::ZERO {
            return edge;
        }
        // Inwards there is room under the floor as it was, outwards under the new one.
        let mut rooms = [was, is].into_iter();
        let place = rooms.find_map(|corners| {
            with_the_wall((at, way), other, beam.section.width, corners, (walls, now))
        });
        place.unwrap_or(at)
    };
    let [first, last] = each(*ends);
    (
        goes((beam.from, -along), beam.to, from, first),
        goes((beam.to, along), beam.from, to, last),
    )
}

/// What is known of each end.
fn each(ends: Option<[GirderEnd; 2]>) -> [Option<GirderEnd>; 2] {
    ends.map_or([None, None], |ends| ends.map(Some))
}

/// What an end belongs to that somebody puts there; `way` points out of the girder. One beyond the edge will be cut off
/// at it.
fn belongs(at: DVec2, way: DVec2, width: f64, floor: &FloorPlan) -> GirderEnd {
    let own = floor_over(&floor.corners, at, way, width).into_iter();
    let own = own.min_by(|a, b| a[1].abs().total_cmp(&b[1].abs()));
    if own.is_none_or(|[_, high]| high <= on_the_wall(&floor.walls)) {
        GirderEnd::Edge
    } else if floor.walls.iter().any(|w| face_at(w, at, way).is_some()) {
        GirderEnd::Wall
    } else {
        GirderEnd::Inside
    }
}

/// Where the end of a girder comes to when the wall at whose face it lies goes somewhere else. It does not leave the floor:
/// then it waits until that follows the walls.
fn with_the_wall(
    (at, way): (DVec2, DVec2),
    other: DVec2,
    width: f64,
    corners: &[DVec2],
    (was, is): (&[Support], &[Support]),
) -> Option<DVec2> {
    let room = floor_over(corners, at, way, width).into_iter();
    let mut room = room.filter(|[low, high]| *low < 0.0 && *high > AT_EDGE);
    let [_, room] = room.next()?;
    let mut places = was.iter().filter_map(|wall| {
        let face = face_at(wall, at, way)?;
        let now = is.iter().find(|now| now.id == wall.id && !now.on_top)?;
        let (along, place) = beside(now, at);
        let across = along.perp_dot(way);
        let is_same_way = along.dot(beside(wall, at).0) > 0.0;
        let face = *faces(now).get(face)?;
        (is_same_way && across.abs() >= FLAT).then(|| (face - place.y) / across)
    });
    let by = places.next()?;
    let place = at + way * by;
    let fits = by <= room + AT_EDGE && (place - other).dot(way) >= SHORTEST;
    (fits && by.abs() > 1e-6).then_some(place)
}

/// Lets the ends of girders that lie at the face of a wall go along with it. `is` are the walls of the floor now.
pub(crate) fn follow_walls(floor: &mut FloorPlan, before: &[&Recipe], is: &[Support]) {
    let Some(was) = twin(floor, before) else {
        return;
    };
    let walls = (was.walls.as_slice(), is);
    for FloorGirder { beam, ends, .. } in &mut floor.girders {
        // One that went somewhere else in this step is where it shall be.
        let stayed = was.girders.iter().any(|own| {
            own.beam.id == beam.id && (own.beam.from, own.beam.to) == (beam.from, beam.to)
        });
        let along = (beam.to - beam.from).normalize_or_zero();
        if !stayed || along == DVec2::ZERO {
            continue;
        }
        let width = beam.section.width;
        let [is_free, is_free_too] = each(*ends).map(|end| end == Some(GirderEnd::Inside));
        if !is_free {
            let from = with_the_wall((beam.from, -along), beam.to, width, &floor.corners, walls);
            beam.from = from.unwrap_or(beam.from);
        }
        if !is_free_too {
            let to = with_the_wall((beam.to, along), beam.from, width, &floor.corners, walls);
            beam.to = to.unwrap_or(beam.to);
        }
    }
}

/// The same floor as it was.
pub(crate) fn twin<'a>(floor: &FloorPlan, before: &[&'a Recipe]) -> Option<&'a FloorPlan> {
    before.iter().find_map(|recipe| match recipe {
        Recipe::Floor(was) if was.number == floor.number => Some(&**was),
        _ => None,
    })
}

/// Whether somebody changed the floor: more than what it is called or what the walls bring.
fn is_changed(was: &FloorPlan, is: &FloorPlan) -> bool {
    let same = FloorPlan {
        walls: is.walls.clone(),
        foot: is.foot,
        name: is.name.clone(),
        storey: is.storey.clone(),
        language: is.language,
        densities: is.densities.clone(),
        ..was.clone()
    };
    same != *is
}

/// The line of a girder up to the edges of the floor, and whether something of it was cut off. None if nothing is left.
fn cut(beam: &Girder, corners: &[DVec2]) -> Option<(DVec2, DVec2, bool)> {
    let along = (beam.to - beam.from).normalize_or_zero();
    let length = beam.from.distance(beam.to);
    let floor = floor_over(corners, beam.from, along, beam.section.width).into_iter();
    // Do not add the gap between two wings to the usable length.
    let floor = floor.filter(|[low, high]| high.min(length) - low.max(0.0) >= SHORTEST);
    let [low, high] = floor.reduce(|all, own| [all[0].min(own[0]), all[1].max(own[1])])?;
    let (low, high) = (low.max(0.0), (length - high).max(0.0));
    let from = if low > EXACT {
        beam.from + along * low
    } else {
        beam.from
    };
    let to = if high > EXACT {
        beam.to - along * high
    } else {
        beam.to
    };
    Some((from, to, low.max(high) > AT_EDGE))
}

/// Whether an end that lies inside the floor stayed while the edge before it went.
fn stayed(
    before: &Girder,
    FloorGirder { beam, ends, .. }: &FloorGirder,
    near: f64,
    was: &[DVec2],
    is: &[DVec2],
) -> bool {
    let [from, to] = each(*ends);
    let along = (beam.to - beam.from).normalize_or_zero();
    let ends = [
        (before.from, beam.from, -along, from),
        (before.to, beam.to, along, to),
    ];
    // With a floor that was moved the ends went too.
    let mut ends = ends.into_iter().filter(|(was, is, ..)| was == is);
    ends.any(|(_, at, way, own)| {
        // One that belongs to its place may have had the edge right there.
        let least = match own {
            Some(GirderEnd::Wall | GirderEnd::Inside) => [-AT_EDGE, AT_EDGE],
            Some(GirderEnd::Edge) | None => [near; 2],
        };
        let edge = |corners: &[DVec2], least: f64| {
            let mut all = floor_over(corners, at, way, beam.section.width).into_iter();
            let own = all.find(|[low, high]| *low < AT_EDGE && *high > least);
            own.map(|[_, high]| high)
        };
        let edges = edge(was, least[0]).zip(edge(is, least[1]));
        edges.is_some_and(|(was, is)| (was - is).abs() > AT_EDGE)
    })
}

/// Lets the girders of the floors that are `meant` and of every other one that somebody changed end at its edge, takes out those that nothing is left of, and
/// says so. A floor that is only read or whose walls went stays as it was drawn. Those with an end that stayed inside
/// the floor are named too: a post stands there now.
pub(crate) fn settle(
    plans: &mut Plans,
    before: &[&Recipe],
    meant: &BTreeSet<u32>,
    notes: &mut Vec<Message>,
) -> Result<(), Message> {
    let floors: Vec<(u64, FloorPlan)> = plans
        .iter()
        .filter_map(|(id, plan)| match &plan.recipe {
            Recipe::Floor(floor) if !floor.girders.is_empty() => Some((*id, (**floor).clone())),
            _ => None,
        })
        .collect();
    for (id, mut floor) in floors {
        let Some(was) = twin(&floor, before) else {
            continue;
        };
        let walls = supports(plans, &floor);
        if !meant.contains(&floor.number)
            && !is_changed(was, &floor)
            && (walls.is_empty() || walls == was.walls)
        {
            continue;
        }
        settle_one(was, &mut floor, walls, notes)?;
        if let Some(Recipe::Floor(own)) = plans.get_mut(&id).map(|plan| &mut plan.recipe) {
            **own = floor;
        }
    }
    Ok(())
}

fn settle_one(
    was: &FloorPlan,
    floor: &mut FloorPlan,
    walls: Vec<Support>,
    notes: &mut Vec<Message>,
) -> Result<(), Message> {
    let has_edge = floor.corners != was.corners;
    // One that somebody lays there now is refused and does not just go.
    let is_meant = |beam: &Girder| {
        let mut others = was.girders.iter().map(|own| &own.beam);
        let is_there =
            others.any(|own| (own.id, own.from, own.to) == (beam.id, beam.from, beam.to));
        !has_edge && !is_there
    };
    let meant: Vec<u32> = floor
        .girders
        .iter()
        .filter(|own| is_meant(&own.beam))
        .map(|own| own.beam.id)
        .collect();
    let (mut gone, mut shorter) = (Vec::new(), Vec::new());
    for beam in floor.girders.iter_mut().map(|girder| &mut girder.beam) {
        match cut(beam, &floor.corners) {
            Some((from, to, is_shorter)) => {
                (beam.from, beam.to) = (from, to);
                shorter.extend(is_shorter.then_some(beam.id));
            }
            None if meant.contains(&beam.id) => {
                return Err(refusal(&FloorError::GirderNowhere(beam.id)));
            }
            None => gone.push(beam.id),
        }
    }
    floor.girders.retain(|own| !gone.contains(&own.beam.id));
    let (mut joined, mut stopped) = (Vec::new(), BTreeSet::new());
    let changed_walls = !walls.is_empty() && walls != was.walls;
    if has_edge || !shorter.is_empty() || !meant.is_empty() || changed_walls {
        let mut look = floor.floor();
        if !walls.is_empty() {
            look.walls = walls;
        }
        let mut old: Vec<Girder> = was.girders.iter().map(|own| own.beam).collect();
        // Every pair can be in each other's way once.
        let count = floor.girders.len();
        let mut tries = count.saturating_mul(count).saturating_add(1);
        // Every other error is told when the floor is built.
        while tries > 0 {
            tries -= 1;
            let result = frato_floor::build(&look).and_then(|output| {
                for note in output.notes {
                    if let frato_floor::Note::NoGirderBearing(id) = note
                        && (has_edge || changed_walls || meant.contains(&id))
                    {
                        return Err(FloorError::GirderNowhere(id));
                    }
                }
                Ok(())
            });
            match result {
                Err(err @ FloorError::GirderNowhere(id))
                    if !has_edge && (changed_walls || meant.contains(&id)) =>
                {
                    return Err(refusal(&err));
                }
                Err(FloorError::GirderNowhere(id) | FloorError::GirderSize(id))
                    if !meant.contains(&id) =>
                {
                    floor.girders.retain(|own| own.beam.id != id);
                    look.girders.retain(|girder| girder.id != id);
                    gone.push(id);
                }
                Err(FloorError::GirdersCross { first, second })
                    if has_edge && !meant.contains(&first) && !meant.contains(&second) =>
                {
                    match part(&mut old, floor, (first, second)) {
                        Some(Parted::Joined { kept, dropped }) => {
                            joined.push(dropped);
                            notes.push(Message::new(
                                format!("Girder {dropped} was joined with girder {kept}."),
                                format!(
                                    "Unterzug {dropped} wurde mit Unterzug {kept} zusammengelegt."
                                ),
                            ));
                        }
                        Some(Parted::Stopped) => stopped.extend([first, second]),
                        None => break,
                    }
                    look.girders = floor.girders.iter().map(|own| own.beam).collect();
                }
                _ => break,
            }
        }
    }
    let title = [Language::English, Language::German].map(|language| floor.title(language));
    let [en, de] = &title;
    notes.extend(gone.iter().map(|id| {
        Message::new(
            format!("Girder {id} is gone: nothing of it fits under {en} any more."),
            format!("Unterzug {id} ist entfallen: Unter {de} ist kein Platz mehr für ihn."),
        )
    }));
    stopped.retain(|id| !gone.contains(id) && !joined.contains(id));
    let stopped: Vec<String> = stopped.iter().map(ToString::to_string).collect();
    if let Some((last, others)) = stopped.split_last().filter(|(_, own)| !own.is_empty()) {
        let others = others.join(", ");
        notes.push(Message::new(
            format!("Girders {others} and {last} stop where they meet."),
            format!("Die Unterzüge {others} und {last} enden dort, wo sie sich treffen."),
        ));
    }
    let shorter = shorter
        .iter()
        .filter(|id| !gone.contains(id) && !joined.contains(id));
    notes.extend(shorter.map(|id| {
        Message::new(
            format!(
                "Girder {id} reached out beyond the floor. It ends at the edge of the floor now."
            ),
            format!(
                "Unterzug {id} reichte über die Decke hinaus. Er endet jetzt am Rand der Decke."
            ),
        )
    }));
    let near = on_the_wall(&was.walls);
    let beams = floor.girders.iter().filter(|girder| {
        let mut before = was.girders.iter().map(|girder| &girder.beam);
        let before = before.find(|own| own.id == girder.beam.id);
        let (was, is) = (&was.corners, &floor.corners);
        has_edge && before.is_some_and(|before| stayed(before, girder, near, was, is))
    });
    notes.extend(beams.map(|girder| {
        let id = girder.beam.id;
        Message::new(
            format!("Girder {id} ends inside {en} and keeps its place there. `girder girder={id}` with `from` or `to` gives it another end."),
            format!("Unterzug {id} endet innerhalb von {de} und behält dort seinen Platz. „unterzug unterzug={id}“ mit „von“ oder „bis“ gibt ihm ein anderes Ende."),
        )
    }));
    Ok(())
}

/// What became of two girders that grew into each other.
enum Parted {
    Joined { kept: u32, dropped: u32 },
    Stopped,
}

/// Parts two girders that grew into each other when the outline of their floor changed. Two alike in one line become one,
/// unless another one stood between them; all others that did not overlap before stop where they meet. `old` holds the girders as they
/// were, and one that was joined as long as both.
fn part(old: &mut [Girder], floor: &mut FloorPlan, (first, second): (u32, u32)) -> Option<Parted> {
    let own = |id| floor.girders.iter().find(|own| own.beam.id == id);
    let (a, b) = (own(first)?.clone(), own(second)?.clone());
    let origin = a.beam.from;
    let along = (a.beam.to - origin).normalize_or_zero();
    let aside = |at: DVec2| along.perp_dot(at - origin);
    let span = |beam: &Girder| {
        let (from, to) = (
            (beam.from - origin).dot(along),
            (beam.to - origin).dot(along),
        );
        [from.min(to), from.max(to)]
    };
    let is_parallel = |beam: &Girder| (aside(beam.from) - aside(beam.to)).abs() <= AT_EDGE;
    if first == second || along == DVec2::ZERO || !is_parallel(&b.beam) {
        return None;
    }
    let was = |id| old.iter().find(|own| own.id == id).copied();
    let (was_a, was_b) = (was(first)?, was(second)?);
    let ([a_low, a_high], [b_low, b_high]) = (span(&was_a), span(&was_b));
    let (low, high, gap) = if a_high <= b_low + AT_EDGE {
        (first, second, [a_high, b_low])
    } else if b_high <= a_low + AT_EDGE {
        (second, first, [b_high, a_low])
    } else {
        return None;
    };
    let stands_between = |beam: &Girder| {
        let [from, to] = span(beam);
        let is_in_line = is_parallel(beam)
            && aside(beam.from).abs() < f64::midpoint(beam.section.width, a.beam.section.width);
        is_in_line && from < gap[1] - AT_EDGE && to > gap[0] + AT_EDGE
    };
    let mut others = floor.girders.iter().map(|own| own.beam.id);
    let is_parted = others
        .any(|id| id != first && id != second && was(id).is_some_and(|beam| stands_between(&beam)));
    let is_alike = aside(b.beam.from).abs() <= AT_EDGE
        && a.material == b.material
        && (a.beam.place, a.beam.section, a.beam.posts)
            == (b.beam.place, b.beam.section, b.beam.posts);
    let at = |along_it: f64| origin + along * along_it;
    if is_alike && !is_parted {
        let (kept, dropped) = (first.min(second), first.max(second));
        let whole = |a: [f64; 2], b: [f64; 2]| (at(a[0].min(b[0])), at(a[1].max(b[1])));
        let now = whole(span(&a.beam), span(&b.beam));
        let before = whole(span(&was_a), span(&was_b));
        floor.girders.retain(|own| own.beam.id != dropped);
        let beams = floor.girders.iter_mut().map(|own| &mut own.beam);
        for (beam, ends) in beams
            .map(|beam| (beam, now))
            .chain(old.iter_mut().map(|beam| (beam, before)))
        {
            if beam.id == kept {
                (beam.from, beam.to) = ends;
            }
        }
        return Some(Parted::Joined { kept, dropped });
    }
    // Between the places where they ended before, or at the one that stayed.
    let is_low_first = low == first;
    let (low_now, high_now) = if is_low_first {
        (span(&a.beam), span(&b.beam))
    } else {
        (span(&b.beam), span(&a.beam))
    };
    let has_grown = (
        low_now[1] > gap[0] + AT_EDGE,
        high_now[0] < gap[1] - AT_EDGE,
    );
    let meet = match has_grown {
        (true, true) => f64::midpoint(gap[0], gap[1]),
        (true, false) => high_now[0],
        (false, true) => low_now[1],
        (false, false) => return None,
    };
    let (low_end, high_start) = (low_now[1].min(meet), high_now[0].max(meet));
    if low_end - low_now[0] < SHORTEST || high_now[1] - high_start < SHORTEST {
        return None;
    }
    for beam in floor.girders.iter_mut().map(|own| &mut own.beam) {
        let (place, is_upper) = match beam.id {
            id if id == low => (low_end, true),
            id if id == high => (high_start, false),
            _ => continue,
        };
        let is_forward = (beam.to - beam.from).dot(along) > 0.0;
        let end = if is_forward == is_upper {
            &mut beam.to
        } else {
            &mut beam.from
        };
        *end += along * (place - (*end - origin).dot(along));
    }
    Some(Parted::Stopped)
}

/// How far an element reaches in a direction of the plan.
fn extent(element: &Element, way: DVec2) -> Option<[f64; 2]> {
    let own = element.own_bounds()?;
    let corners = (0..8).map(|corner| {
        let pick = |bit: u8, low: f64, high: f64| if corner & bit == 0 { low } else { high };
        let [low, high] = [own.min, own.max];
        let corner = DVec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        );
        element.frame.point_to_world(corner).truncate().dot(way)
    });
    Some(corners.fold([f64::MAX, f64::MIN], |[low, high], at| {
        [low.min(at), high.max(at)]
    }))
}

/// Whether a post stands under the pieces of a girder: with its middle, and with its whole width along the girder.
fn stands_under(post: &Element, girder: &str, built: &Built) -> Option<[bool; 2]> {
    let pieces = built.parts.iter();
    let pieces = pieces.filter(|part| part.key.starts_with(girder));
    let pieces: Vec<&Element> = pieces.map(|part| &part.element).collect();
    let along = pieces.first()?.frame.x().truncate();
    let across = along.perp();
    let middle = |[low, high]: [f64; 2]| f64::midpoint(low, high);
    let side = middle(extent(post, across)?);
    let own = extent(post, along)?;
    let is_covered = |at: f64| {
        let within = |way, at: f64| {
            move |piece: &Element| {
                let reach = extent(piece, way);
                reach.is_some_and(|[low, high]| at >= low - AT_EDGE && at <= high + AT_EDGE)
            }
        };
        let (long, wide) = (within(along, at), within(across, side));
        pieces.iter().any(|piece| long(piece) && wide(piece))
    };
    let is_whole = own.into_iter().all(is_covered);
    Some([is_covered(middle(own)), is_whole])
}

/// Whether a post that somebody moved stood under its girder and does not any more, each time with the parts that the
/// girder was made of. One that was put beside it on purpose stays.
pub(crate) fn lost_its_girder(
    key: &str,
    (was, before): (&Element, &Built),
    (is, now): (&Element, &Built),
) -> bool {
    let Some((girder, _)) = key.split_once("/post") else {
        return false;
    };
    let girder = format!("{girder}/beam");
    let stood = stands_under(was, &girder, before);
    let stands = stands_under(is, &girder, now);
    let mut both = stood
        .into_iter()
        .flatten()
        .zip(stands.into_iter().flatten());
    both.any(|(stood, stands)| stood && !stands)
}

/// The line through a point square to the joists, from edge to edge of the floor.
fn right_across(floor: &FloorPlan, point: DVec2) -> (DVec2, DVec2) {
    let across = -floor.along.normalize_or(DVec2::Y).perp();
    let places = floor
        .corners
        .iter()
        .map(|corner| (*corner - point).dot(across));
    let (low, high) = places.fold((f64::MAX, f64::MIN), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    (point + across * low, point + across * high)
}

/// The girder with everything that is given, and the rest as it was or as is usual.
fn girder(
    floor: &FloorPlan,
    known: Option<&FloorGirder>,
    args: &Args,
) -> Result<FloorGirder, CommandError> {
    let joist = floor.rules.joist.height;
    let [from, to] = ["from", "to"].map(|name| args.vector(name).map(DVec3::truncate));
    let mut next = match known {
        Some(known) => known.clone(),
        None => {
            let from = need(from, "from")?;
            let (from, to) = match to {
                Some(to) => (from, to),
                None => right_across(floor, from),
            };
            let square = Section {
                width: 160.0,
                height: 160.0,
            };
            let ids = floor.girders.iter().map(|girder| girder.beam.id);
            FloorGirder {
                beam: Girder {
                    id: next_number(ids),
                    from,
                    to,
                    section: Section {
                        width: 160.0,
                        height: 280.0,
                    },
                    place: GirderPlace::Under,
                    posts: Some(Posts {
                        section: square,
                        spacing: 3000.0,
                        foot: None,
                    }),
                },
                material: String::new(),
                ends: None,
            }
        }
    };
    let beam = &mut next.beam;
    if known.is_some() {
        (beam.from, beam.to) = (from.unwrap_or(beam.from), to.unwrap_or(beam.to));
    }
    let wanted = args.choice("place").map(|place| match place {
        "flush" => GirderPlace::Flush,
        _ => GirderPlace::Under,
    });
    if let Some(place) = wanted.filter(|place| *place != beam.place) {
        beam.place = place;
        beam.section.height = match place {
            GirderPlace::Flush => joist,
            GirderPlace::Under => 280.0,
        };
    }
    let was = beam.section.width;
    beam.section.width = args.number("width").unwrap_or(was);
    beam.section.height = args.number("height").unwrap_or(beam.section.height);
    let of_posts = ["spacing", "post_width", "post_depth", "foot"];
    let asks = args.flag("posts") == Some(true) || of_posts.iter().any(|name| args.given(name));
    if args.flag("posts") == Some(false) {
        beam.posts = None;
    } else if asks && beam.posts.is_none() {
        beam.posts = Some(Posts {
            section: Section {
                width: beam.section.width,
                height: beam.section.width,
            },
            spacing: 3000.0,
            foot: None,
        });
    }
    if let Some(posts) = &mut beam.posts {
        // As thick as the girder is wide, unless somebody said otherwise.
        for (own, name) in [
            (&mut posts.section.width, "post_width"),
            (&mut posts.section.height, "post_depth"),
        ] {
            if *own == was {
                *own = beam.section.width;
            }
            *own = args.number(name).unwrap_or(*own);
        }
        posts.spacing = args.number("spacing").unwrap_or(posts.spacing);
        posts.foot = args.number("foot").or(posts.foot);
    }
    // Drawn with one point it goes as far as the floor does there. What reaches further was given, and is told.
    if known.is_none()
        && to.is_none()
        && let Some((from, to, _)) = cut(beam, &floor.corners)
    {
        (beam.from, beam.to) = (from, to);
    }
    let along = (beam.to - beam.from).normalize_or_zero();
    let width = beam.section.width;
    let [first, last] = each(next.ends);
    // One that is not given again keeps what it belongs to.
    let first = first.filter(|_| from.is_none());
    let last = last.filter(|_| to.is_none());
    next.ends = Some(if known.is_none() && to.is_none() {
        [GirderEnd::Edge; 2]
    } else {
        [
            first.unwrap_or_else(|| belongs(beam.from, -along, width, floor)),
            last.unwrap_or_else(|| belongs(beam.to, along, width, floor)),
        ]
    });
    if let Some(material) = material(args)? {
        material.clone_into(&mut next.material);
    }
    Ok(next)
}
