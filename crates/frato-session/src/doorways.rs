//! What stands in a door or window, or so near before it that nobody gets through: another wall, or a timber that is
//! no part of the wall. The bodies as they are built decide. Specification: `docs/specs/checks.md`.

use std::collections::{BTreeMap, HashMap, HashSet};

use frato_command::{Language, Message};
use frato_geom::{Aabb, DVec2, DVec3, Plane};
use frato_timber::{ElementId, Kind};
use frato_wall::{Opening, Wall};

use crate::boards::short;
use crate::checks::{Finding, Info, Severity};
use crate::constructions::Constructions;
use crate::lifting::ring;
use crate::recipe::Recipe;
use crate::wall_plan::{direction, inward};

/// What stands nearer than this before an opening is in the way, on both sides, in mm.
const NEAR: f64 = 100.0;
/// Rounding of an edge or a face, in mm.
const TOUCH: f64 = 1.0;
/// What covers no more of the width lies in the joint around the frame, in mm.
const JOINT: f64 = 15.0;
/// A slice that is thinner is none, in mm.
const ROUNDING: f64 = 0.01;
/// What reaches no further up from the lower edge or down from the upper one closes nothing, in mm: a step, or the
/// bottom plate of a second shell that goes through its door.
const LOW: f64 = 100.0;
/// The openings of two walls behind each other may differ by this, in mm.
const RIM: f64 = 50.0;
/// A timber along an edge is a lining or a casing if it reaches no further into the opening, in mm, ...
const LINING: f64 = 100.0;
/// ... and so is a board, which is no thicker, ...
const BOARD: f64 = 40.0;
/// ... if it reaches no further out of the wall.
const CASING: f64 = 60.0;
/// So high may a floor stand between the walls at the foot of an opening, in mm.
const FLOOR: f64 = 400.0;

type Span = (f64, f64);

/// An opening with its wall. Places in it are along the wall from its start, from the base line into the wall, and
/// up from its foot.
struct Doorway<'a> {
    wall: &'a Wall,
    opening: &'a Opening,
    along: DVec2,
    into: DVec2,
    width: Span,
    depth: Span,
    /// Without the strips at the lower and the upper edge that do not count.
    height: Span,
}

impl<'a> Doorway<'a> {
    fn new(wall: &'a Wall, opening: &'a Opening) -> Self {
        let low = LOW.min(opening.height / 4.0);
        Self {
            wall,
            opening,
            along: direction(wall),
            into: inward(wall),
            width: (opening.position, opening.position + opening.width),
            depth: (-NEAR, wall.thickness() + NEAR),
            height: (opening.sill + low, opening.sill + opening.height - low),
        }
    }

    fn local(&self, at: DVec3) -> DVec3 {
        let from = at.truncate() - self.wall.start;
        DVec3::new(
            from.dot(self.along),
            self.depth_of(at.truncate()),
            at.z - self.wall.base,
        )
    }

    fn depth_of(&self, at: DVec2) -> f64 {
        (at - self.wall.start).dot(self.into)
    }

    fn world(&self, at: DVec3) -> DVec3 {
        let flat = self.wall.start + self.along * at.x + self.into * at.y;
        flat.extend(self.wall.base + at.z)
    }

    /// The box around the opening and the room before it, in the world.
    fn around(&self) -> Option<Aabb> {
        let corners = (0..8u8).map(|at| {
            let pick = |bit: u8, span: Span| if at & bit == 0 { span.0 } else { span.1 };
            self.world(DVec3::new(
                pick(1, self.width),
                pick(2, self.depth),
                pick(4, self.height),
            ))
        });
        Aabb::around(corners)
    }

    /// The box around what of a part lies between these places, seen from the opening.
    fn part_of(&self, info: &Info, between: [Option<Span>; 3]) -> Option<Aabb> {
        let axes = [DVec3::X, DVec3::Y, DVec3::Z];
        let planes = axes.into_iter().zip(between).flat_map(|(axis, span)| {
            let ends = span.map(|(low, high)| [(axis * low, -axis), (axis * high, axis)]);
            ends.into_iter().flatten()
        });
        let planes: Vec<Plane> = planes
            .filter_map(|(at, normal)| Plane::new(at, normal).ok())
            .collect();
        let placed = |at| self.local(info.frame.point_to_world(at));
        info.done.as_ref()?.mesh.box_behind(placed, &planes)
    }

    fn all_of(&self, parts: &[&Info], between: [Option<Span>; 3]) -> Option<Aabb> {
        let boxes = parts
            .iter()
            .filter_map(|info| self.part_of(info, between))
            .collect::<Vec<_>>();
        around(&boxes)
    }

    /// Whether a timber lines the opening or frames it: it goes along one edge, or it is a board, as beside a post.
    fn is_lining(&self, info: &Info) -> bool {
        let Some(own) = self.part_of(info, [None; 3]) else {
            return false;
        };
        let is_at_wall = own.min.y >= -CASING && own.max.y <= self.wall.thickness() + CASING;
        let goes_along = |low: f64, high: f64, edges: Span| {
            high - low <= BOARD || high <= edges.0 + LINING || low >= edges.1 - LINING
        };
        let sill = self.opening.sill;
        let edges = (sill, sill + self.opening.height);
        is_at_wall
            && (goes_along(own.min.x, own.max.x, self.width)
                || goes_along(own.min.z, own.max.z, edges))
    }

    /// Whether a part closes something and does not only touch the opening.
    fn is_closed(&self, own: &Aabb) -> bool {
        let size = own.size();
        size.x > TOUCH && size.y > ROUNDING && size.z > ROUNDING
    }
}

fn around(boxes: &[Aabb]) -> Option<Aabb> {
    Aabb::around(boxes.iter().flat_map(|own| [own.min, own.max]))
}

/// How much of the width the boxes cover together.
fn covered(boxes: &[Aabb]) -> f64 {
    let mut spans: Vec<Span> = boxes.iter().map(|own| (own.min.x, own.max.x)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut sum = 0.0;
    let mut end = f64::NEG_INFINITY;
    for (from, to) in spans {
        sum += (to - from.max(end)).max(0.0);
        end = end.max(to);
    }
    sum
}

/// What can stand in the way: a wall as a whole, or timbers, which are told of together if they belong together.
struct Thing {
    /// In English and German.
    name: [String; 2],
    parts: Vec<ElementId>,
    /// What of the width it covers, what lies in the way, and how far.
    covers: f64,
    hit: Aabb,
    /// How far it would have to go to the start of the wall, to its end, and away from it.
    ways: [Option<f64>; 3],
    /// Other timbers of the same roof or floor.
    others: usize,
}

fn say(door: &Doorway<'_>, wall: [String; 2], thing: &Thing) -> Message {
    let thick = door.wall.thickness();
    let gap = (-thing.hit.max.y).max(thing.hit.min.y - thick);
    let number = door.opening.id.0;
    let [to_start, to_end, away] = thing.ways;
    let aside = match (to_start, to_end) {
        (Some(start), Some(end)) if start < end => Some((start, true)),
        (_, Some(end)) => Some((end, false)),
        (start, None) => start.map(|start| (start, true)),
    };
    let words = |language: Language, wall: &str, name: &str| {
        let n = |value: f64| short(value, language);
        let is_german = language == Language::German;
        let (from, to) = (n(thing.hit.min.x), n(thing.hit.max.x));
        let (covers, width) = (n(thing.covers), n(door.opening.width));
        let mut ways = Vec::new();
        if let Some((far, is_start)) = aside {
            let far = n(far);
            ways.push(match (is_german, is_start) {
                (true, true) => format!("{far} zum Anfang von {wall} hin"),
                (true, false) => format!("{far} zum Ende von {wall} hin"),
                (false, true) => format!("{far} towards the start of {wall}"),
                (false, false) => format!("{far} towards the end of {wall}"),
            });
        }
        if let Some(far) = away {
            let far = n(far);
            ways.push(if is_german {
                format!("{far} von {wall} weg")
            } else {
                format!("{far} away from {wall}")
            });
        }
        let others = match (is_german, thing.others) {
            (_, 0) => String::new(),
            (true, 1) => " Ein weiteres Holz davon ist auch im Weg.".to_owned(),
            (true, count) => format!(" {count} weitere Hölzer davon sind auch im Weg."),
            (false, 1) => " One more timber of it is in the way too.".to_owned(),
            (false, count) => format!(" {count} more timbers of it are in the way too."),
        };
        if is_german {
            let place = if gap >= TOUCH {
                format!("{} vor", n(gap))
            } else if gap > -TOUCH {
                "direkt vor".to_owned()
            } else {
                "in".to_owned()
            };
            let ways = ways.join(" oder ");
            format!(
                "{name} steht {place} Öffnung {number} von {wall} und verdeckt {covers} von {width} der Breite, von {from} bis {to} ab dem Anfang der Wand. Damit die Öffnung frei ist: {ways} rücken.{others}"
            )
        } else {
            let place = if gap >= TOUCH {
                format!("{} before", n(gap))
            } else if gap > -TOUCH {
                "right before".to_owned()
            } else {
                "in".to_owned()
            };
            let ways = ways.join(" or ");
            format!(
                "{name} stands {place} opening {number} of {wall} and covers {covers} of {width} of the width, from {from} to {to} from the start of the wall. To free the opening, move it {ways}.{others}"
            )
        }
    };
    let [en, de] = &thing.name;
    let [wall_en, wall_de] = &wall;
    Message::new(
        words(Language::English, wall_en, en),
        words(Language::German, wall_de, de),
    )
}

/// A way as it is said, so that the thing is out of the way after it and not a rounding before that.
fn told(far: f64) -> f64 {
    ((far - ROUNDING) * 10.0).ceil() / 10.0
}

/// How far a thing would have to go so that the opening is free: only ways that somebody would go. A wall `reaches` further than
/// its timbers show: as long as its line comes to the wall with the opening, it is built up to that one.
fn ways(door: &Doorway<'_>, parts: &[&Info], reaches: Option<&Wall>) -> [Option<f64>; 3] {
    let beside = door.all_of(parts, [None, Some(door.depth), Some(door.height)]);
    let before = door.all_of(parts, [Some(door.width), None, Some(door.height)]);
    let [mut start, mut end] = [None; 2];
    if let Some(own) = beside {
        start = Some(own.max.x - door.width.0);
        end = Some(door.width.1 - own.min.x);
    }
    let away = before.map(|own| {
        let line = reaches.map(|wall| ring(wall).into_iter().map(|at| door.depth_of(at)));
        let depths = || line.clone().into_iter().flatten();
        let inside = depths().fold(own.max.y, f64::max) - door.depth.0;
        let outside = door.depth.1 - depths().fold(own.min.y, f64::min);
        inside.min(outside)
    });
    let aside = start.into_iter().chain(end).reduce(f64::min);
    let [start, end, away] = [start, end, away].map(|far| far.map(told));
    let (is_near, is_short) = (
        away.is_some_and(|far| far <= door.depth.1 - door.depth.0 + ROUNDING),
        aside.is_some_and(|far| far <= door.opening.width),
    );
    // A wall along this one goes away from it, one across goes aside.
    if is_near && !is_short {
        [None, None, away]
    } else if is_near {
        [start, end, away]
    } else {
        [start, end, None]
    }
}

/// The unit that a part belongs to, `None` for a timber of its own.
type Unit = (&'static str, u32);

/// Whether the part belongs to what an opening brings along or leads to.
fn belongs(unit: Option<&Unit>) -> bool {
    matches!(unit, Some(("window" | "stair" | "railing", _)))
}

/// Walls that are nothing but this wall's second shell have openings of their own.
fn is_shell(constructions: &Constructions, unit: Unit, along: DVec2) -> bool {
    match unit.0 {
        "timberwall" => true,
        "wall" => constructions.iter().any(|own| {
            let Recipe::Walls(plan) = &own.recipe else {
                return false;
            };
            let has_openings = plan.set.openings.iter().any(|o| o.wall.0 == unit.1);
            let wall = plan.wall(unit.1).filter(|_| has_openings);
            wall.is_some_and(|wall| direction(wall).perp_dot(along).abs() < 0.02)
        }),
        _ => false,
    }
}

/// The wall of a unit, none for a timber-framed one.
fn wall_of(constructions: &Constructions, unit: Unit) -> Option<&Wall> {
    constructions.iter().find_map(|own| match &own.recipe {
        Recipe::Walls(plan) if unit.0 == "wall" => plan.wall(unit.1),
        _ => None,
    })
}

fn unit_name(constructions: &Constructions, unit: Unit) -> Option<[String; 2]> {
    let mut all = constructions.iter();
    let own = all.find(|own| {
        own.recipe.unit_kind() == unit.0 && own.parts().any(|(number, _)| number == unit.1)
    })?;
    let name = own.recipe.unit_name(unit.1);
    Some([name.en, name.de])
}

/// What stands in this opening, by what it belongs to.
fn in_the_way(
    constructions: &Constructions,
    units: &HashMap<ElementId, Unit>,
    infos: &[Info],
    bought: &HashSet<ElementId>,
    door: &Doorway<'_>,
) -> Vec<Thing> {
    let Some(room) = door.around() else {
        return Vec::new();
    };
    let own_wall = ("wall", door.wall.id.0);
    let mut near: BTreeMap<(Option<Unit>, u64), Vec<&Info>> = BTreeMap::new();
    for info in infos {
        let shared = info
            .rough
            .map(|rough| rough.max.min(room.max) - rough.min.max(room.min));
        if shared.is_none_or(|shared| shared.min_element() <= 0.0) {
            continue;
        }
        let unit = units.get(&info.id);
        if unit == Some(&own_wall) || belongs(unit) || bought.contains(&info.id) {
            continue;
        }
        let single = if unit.is_none() { info.id.0 } else { 0 };
        near.entry((unit.copied(), single)).or_default().push(info);
    }
    let whole = [Some(door.width), Some(door.depth), Some(door.height)];
    let mut found = Vec::new();
    for ((unit, _), parts) in near {
        let wall = unit.filter(|unit| matches!(unit.0, "wall" | "timberwall"));
        let is_floor = unit.is_some_and(|unit| unit.0 == "floor");
        let is_in_way = |info: &&Info| {
            let is_beam = matches!(info.part.kind, Kind::Beam { .. });
            wall.is_some() || (is_beam && !door.is_lining(info))
        };
        let hits = parts.into_iter().filter(is_in_way);
        let hits = hits.filter_map(|info| Some((info, door.part_of(info, whole)?)));
        // A floor between the walls ends above their foot, and with it above that of a door.
        let hits = hits.filter(|(_, own)| !is_floor || own.max.z > FLOOR);
        let hits = hits.filter(|(_, own)| door.is_closed(own));
        let hits: Vec<(&Info, Aabb)> = hits.collect();
        if let Some(unit) = wall
            && is_shell(constructions, unit, door.along)
        {
            let inner = |(from, to): Span| (from + RIM, to - RIM);
            let inner = [Some(inner(door.width)), whole[1], whole[2]];
            let mut rest = hits
                .iter()
                .filter_map(|(info, _)| door.part_of(info, inner));
            if !rest.any(|own| door.is_closed(&own)) {
                continue;
            }
        }
        let boxes: Vec<Aabb> = hits.iter().map(|(_, own)| *own).collect();
        let Some(hit) = around(&boxes).filter(|hit| hit.size().x > JOINT) else {
            continue;
        };
        let elements: Vec<ElementId> = hits.iter().map(|(info, _)| info.id).collect();
        if let Some(unit) = wall {
            let Some(name) = unit_name(constructions, unit) else {
                continue;
            };
            let all = infos
                .iter()
                .filter(|info| units.get(&info.id) == Some(&unit));
            found.push(Thing {
                name,
                parts: elements,
                covers: covered(&boxes),
                hit,
                ways: ways(door, &all.collect::<Vec<_>>(), wall_of(constructions, unit)),
                others: 0,
            });
            continue;
        }
        let widest = hits
            .iter()
            .max_by(|(_, a), (_, b)| a.size().x.total_cmp(&b.size().x));
        let Some((info, own)) = widest else { continue };
        let own_name = info.id.with_name(&info.name);
        let (mut en, mut de) = (format!("Element {own_name}"), format!("Holz {own_name}"));
        if let Some([unit_en, unit_de]) = unit.and_then(|unit| unit_name(constructions, unit)) {
            en = format!("{en} of {unit_en}");
            de = format!("{de} von {unit_de}");
        }
        found.push(Thing {
            name: [en, de],
            parts: elements,
            covers: own.size().x,
            hit: *own,
            ways: ways(door, &[*info], None),
            others: hits.len() - 1,
        });
    }
    found
}

/// Whatever stands in the openings of the walls. `bought` are the parts of a window or door that was taken apart, among
/// others; `is_meant` says which parts the user asked about.
pub(crate) fn findings(
    constructions: &Constructions,
    infos: &[Info],
    bought: &HashSet<ElementId>,
    is_meant: impl Fn(ElementId) -> bool,
) -> Vec<Finding> {
    let units = constructions.units();
    let mut findings = Vec::new();
    for construction in constructions.iter() {
        let Recipe::Walls(plan) = &construction.recipe else {
            continue;
        };
        for opening in &plan.set.openings {
            let Some(wall) = plan.wall(opening.wall.0) else {
                continue;
            };
            let mut own = construction
                .parts()
                .filter(|(unit, _)| *unit == wall.id.0)
                .map(|(_, part)| part)
                .peekable();
            // Without parts nothing of the wall is there, and no hole in it.
            if own.peek().is_none() {
                continue;
            }
            let wall_is_meant = own.any(&is_meant);
            let door = Doorway::new(wall, opening);
            for thing in in_the_way(constructions, &units, infos, bought, &door) {
                if !wall_is_meant && !thing.parts.iter().any(|part| is_meant(*part)) {
                    continue;
                }
                let name = [Language::English, Language::German]
                    .map(|language| plan.wall_name(wall.id.0, language));
                let text = say(&door, name, &thing);
                let mut finding = Finding::new("opening", Severity::Error, text);
                finding.elements = thing.parts.iter().map(|part| part.0).collect();
                finding.place = Some(door.world(thing.hit.centre()));
                findings.push(finding);
            }
        }
    }
    findings
}
