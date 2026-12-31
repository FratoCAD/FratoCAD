//! Roofs that stand above a wall which was made lower, because other walls still hold them: with level end walls the
//! plate lies on those. Nothing moves then, so it is told, at the change and by `model.check`.
//! Specification: `docs/specs/floor.md`, section 7.

use std::collections::BTreeSet;

use frato_command::{Language, Message};
use frato_geom::DVec3;
use frato_timber::ElementId;
use frato_wall::Wall;

use crate::boards::short;
use crate::checks::{Finding, Severity};
use crate::constructions::named;
use crate::floor_walls::wall_top;
use crate::floors::floors_of;
use crate::gables::{height_at, link_of};
use crate::lifting::{overlap, ring};
use crate::onward::Line;
use crate::recipe::Plans;
use crate::roof_plan::{Level, RoofPlan};
use crate::roofs::roofs_of;
use crate::specs::t;
use crate::stacking::{LEVEL, feet};
use crate::walls::walls_of;

/// A roof that is nearer than this lies on its wall, in mm.
const NEAR: f64 = 3.0;

/// The walls along one side of a roof that end below its plate.
#[derive(Debug, Clone, PartialEq)]
struct Aloft {
    side: usize,
    /// How far they end below it.
    gap: f64,
    low: BTreeSet<u32>,
    /// The walls across, on which the plate lies.
    holders: BTreeSet<u32>,
    /// The middle of the side, on the height of the lower wall.
    place: DVec3,
}

/// The sides of a roof above their walls. A side is one only if a wall across still holds its plate; a roof that
/// nothing holds was meant to stand there.
fn aloft(plans: &Plans, roof: &RoofPlan) -> Vec<Aloft> {
    let mut found = Vec::new();
    for (side, (foot, plan)) in feet(roof).zip(&roof.sides).enumerate() {
        if plan.gable || floors_of(plans).any(|floor| foot.rests_on(floor)) {
            continue;
        }
        let strip = foot.ring();
        // A wall that ends at the rafters follows the roof and carries nothing. One whose studs end level may.
        let is_carrier = |wall: &Wall| link_of(plans, wall.id.0).is_none_or(|link| link.level);
        let near: Vec<&Wall> = walls_of(plans)
            .filter(|wall| overlap(&ring(wall), &strip))
            .collect();
        let is_at = |top: f64| (top - foot.base).abs() <= LEVEL;
        let mut along: Vec<(&Wall, f64)> = Vec::new();
        let mut holders: Vec<&Wall> = Vec::new();
        for wall in near {
            match foot.met_by(wall) {
                None => along.push((wall, wall_top(wall))),
                Some(place) => {
                    let top = if wall.line.is_empty() {
                        wall_top(wall)
                    } else {
                        height_at(wall, place)
                    };
                    if is_at(top) && is_carrier(wall) {
                        holders.push(wall);
                    }
                }
            }
        }
        if along.iter().any(|(_, top)| is_at(*top)) {
            continue;
        }
        // Of the same storey: not the wall below one that is gone.
        let foot_of_storey = holders.iter().map(|wall| wall.base).reduce(f64::max);
        let Some(storey) = foot_of_storey else {
            continue;
        };
        let below = along
            .into_iter()
            .filter(|(wall, top)| (storey + LEVEL..foot.base).contains(top) && is_carrier(wall));
        let below: Vec<(&Wall, f64)> = below.collect();
        let Some(highest) = below.iter().map(|(_, top)| *top).reduce(f64::max) else {
            continue;
        };
        if foot.base - highest < NEAR {
            continue;
        }
        let low = below.iter().filter(|(_, top)| highest - top <= LEVEL);
        let [from, _, to, _] = strip;
        found.push(Aloft {
            side,
            gap: foot.base - highest,
            low: low.map(|(wall, _)| wall.id.0).collect(),
            holders: holders.iter().map(|wall| wall.id.0).collect(),
            place: from.midpoint(to).extend(highest),
        });
    }
    found
}

/// The sides of a roof of which [`findings`] says that they stand above their walls.
pub(crate) fn told_sides(plans: &Plans, roof: &RoofPlan) -> BTreeSet<usize> {
    let sides = aloft(plans, roof).into_iter().map(|own| own.side);
    sides.filter(|side| is_from_wall(roof, *side)).collect()
}

/// Whether the heights of a side came from a wall, so that the roof is known to belong on it.
fn is_from_wall(roof: &RoofPlan, side: usize) -> bool {
    let side = roof.sides.get(side);
    side.is_some_and(|side| matches!(side.level, Level::Wall(_)))
}

/// Sides that are as far above their walls are told of together.
fn grouped(found: Vec<Aloft>) -> Vec<Aloft> {
    let mut groups: Vec<Aloft> = Vec::new();
    for own in found {
        let mut known = groups.iter_mut();
        if let Some(group) = known.find(|group| (group.gap - own.gap).abs() <= LEVEL) {
            group.low.extend(own.low);
            group.holders.extend(own.holders);
        } else {
            groups.push(own);
        }
    }
    groups
}

fn names<'a>(walls: impl IntoIterator<Item = &'a u32>) -> (String, String) {
    let names = walls.into_iter();
    let names = names.map(|wall| (format!("wall {wall}"), format!("Wand {wall}")));
    named(names.collect::<Vec<_>>().into_iter())
}

fn say(plans: &Plans, roof: &RoofPlan, own: &Aloft) -> Message {
    let ((on, auf), (over, ueber)) = (names(&own.holders), names(&own.low));
    let [by, um] = [Language::English, Language::German].map(|language| short(own.gap, language));
    let [en, de] = [Language::English, Language::German].map(|language| roof.title(language));
    // One that ends level would slope if it got lower at one end only, and the plate would cut into it.
    let holders = walls_of(plans).filter(|wall| own.holders.contains(&wall.id.0));
    let (whole, sloped): (Vec<&Wall>, Vec<&Wall>) = holders.partition(|wall| wall.line.is_empty());
    let ways = [
        (whole, "as a whole", "als Ganzes"),
        (sloped, "at this eaves", "an dieser Traufe"),
    ];
    let ways = ways.iter().filter(|(walls, ..)| !walls.is_empty());
    let ways = ways.map(|(walls, where_en, where_de)| {
        let (en, de) = names(walls.iter().map(|wall| &wall.id.0));
        (format!("{en} {where_en}"), format!("{de} {where_de}"))
    });
    let (these, diese): (Vec<String>, Vec<String>) = ways.unzip();
    let [these, diese] = [these.join(" and "), diese.join(" und ")];
    let mut text = Message::new(
        format!(
            "{en} lies on {on} and is {by} above {over}. To bring it down, make {these} {by} lower as well."
        ),
        format!(
            "{de} liegt auf {auf} und steht {um} über {ueber}. Soll es herunter, {diese} ebenso um {um} niedriger machen."
        ),
    );
    let level = walls_of(plans).filter(|wall| own.low.contains(&wall.id.0) && wall.line.is_empty());
    let mut level = level.collect::<Vec<_>>().into_iter();
    let Some(first) = level.next() else {
        return text;
    };
    let number = first.id.0;
    let height = ((first.height + own.gap) * 10.0).round() / 10.0;
    let line = Line::new(
        "wall.edit",
        t("Up to the roof again", "Wieder bis ans Dach"),
    );
    let line = line.with("wall", number).with("height", height);
    let (en, de) = line.quoted();
    text.en += &format!(" {en} brings wall {number} up to it again");
    text.de += &format!(" {de} bringt Wand {number} wieder darunter");
    let others: Vec<u32> = level.map(|wall| wall.id.0).collect();
    if others.is_empty() {
        text = text.going_on(line);
    } else {
        let (en, de) = names(&others);
        text.en += &format!(", and the same with its number: {en}");
        text.de += &format!(", ebenso mit ihrer Nummer: {de}");
    }
    text.en += ".";
    text.de += ".";
    text
}

/// What to say of roofs that stay above a wall after a change. One that already stood above it is not told again, and
/// neither is one with a height of its own that this wall never carried.
pub(crate) fn remarks(before: &Plans, after: &Plans) -> Vec<Message> {
    let mut remarks = Vec::new();
    for roof in roofs_of(after) {
        let old = roofs_of(before).find(|old| old.number == roof.number);
        let known = old.map_or_else(Vec::new, |old| aloft(before, old));
        let carried = |own: &Aloft| {
            let foot = old.and_then(|old| feet(old).nth(own.side));
            foot.is_some_and(|foot| {
                let mut walls = walls_of(before).filter(|wall| own.low.contains(&wall.id.0));
                walls.any(|wall| (wall_top(wall) - foot.base).abs() <= LEVEL)
            })
        };
        let is_new = |own: &Aloft| {
            let is_known = known.iter().any(|known| {
                known.side == own.side
                    && known.low == own.low
                    && (known.gap - own.gap).abs() <= LEVEL
            });
            !is_known && (is_from_wall(roof, own.side) || carried(own))
        };
        let new = aloft(after, roof).into_iter().filter(is_new).collect();
        remarks.extend(grouped(new).iter().map(|own| say(after, roof, own)));
    }
    remarks
}

/// The roofs that belong on walls and stand above them. `walls` are the parts of walls with the number of their wall;
/// `is_meant` says which parts the user asked about.
pub(crate) fn findings(
    plans: &Plans,
    walls: &[(u32, ElementId)],
    is_meant: impl Fn(ElementId) -> bool,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for roof in roofs_of(plans) {
        let mut found = aloft(plans, roof);
        found.retain(|own| is_from_wall(roof, own.side));
        for own in grouped(found) {
            let parts = walls.iter().filter(|(wall, _)| own.low.contains(wall));
            let parts: Vec<ElementId> = parts.map(|(_, part)| *part).collect();
            if !parts.iter().any(|part| is_meant(*part)) {
                continue;
            }
            let text = say(plans, roof, &own);
            let mut finding = Finding::new("above", Severity::Warning, text);
            finding.elements = parts.iter().map(|part| part.0).collect();
            finding.place = Some(own.place);
            findings.push(finding);
        }
    }
    findings
}
