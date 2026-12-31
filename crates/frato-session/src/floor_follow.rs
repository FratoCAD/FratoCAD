//! Contact between a measured floor and upright walls. Work from the old
//! contacts when the datum changes, not from already lifted bounding boxes.
use frato_command::Message;
use frato_geom::DVec2;
use frato_wall::Wall;
use std::collections::{BTreeMap, BTreeSet};

use crate::floor_plan::{FloorPlan, Surface};
use crate::floor_walls::wall_top;
use crate::floors::{floors_of, present_floors};
use crate::recipe::{Plans, Recipe};
use crate::stacking::meets;
use crate::wall_plan::UnderFloor::{Automatic, Manual};
use crate::wall_plan::inward;
use crate::walls::{plans_mut, walls_of};

pub(crate) fn release(plans: &mut Plans, ids: &BTreeSet<u32>) {
    for plan in plans_mut(plans) {
        plan.under_floor
            .retain(|(Automatic(wall, _) | Manual { wall, .. })| !ids.contains(wall));
        for w in &mut plan.set.walls {
            if ids.contains(&w.id.0) && w.cross.top.take().is_some() {
                w.line.clear();
            }
        }
    }
}

pub(crate) fn attach(plans: &mut Plans, ids: &BTreeSet<u32>) -> Result<(), Message> {
    let mut links = BTreeMap::new();
    for wall in walls_of(plans).filter(|w| ids.contains(&w.id.0)) {
        let next = present_floors(plans)
            .filter(|f| {
                f.height_at(Surface::Bottom, wall.start) > wall.base + 1.0 && meets(f, wall)
            })
            .min_by(|a, b| {
                a.height_at(Surface::Bottom, wall.start)
                    .total_cmp(&b.height_at(Surface::Bottom, wall.start))
            });
        let Some(floor) = next else {
            let id = wall.id.0;
            return Err(Message::new(
                format!("No floor lies above wall {id}."),
                format!("Über Wand {id} liegt keine Decke."),
            ));
        };
        links.insert(wall.id, floor.number);
    }
    crate::gables::release(plans, ids);
    for plan in plans_mut(plans) {
        for w in &plan.set.walls {
            if let Some(&floor) = links.get(&w.id) {
                plan.under_floor.push(Manual {
                    wall: w.id.0,
                    floor,
                });
            }
        }
    }
    Ok(())
}

fn on_top(w: &mut Wall, f: &FloorPlan) {
    w.base = f.height_at(Surface::Top, w.start);
    w.foot = f.slope.map(|_| {
        (
            DVec2::ZERO,
            DVec2::new(w.length(), f.height_at(Surface::Top, w.end) - w.base),
        )
    });
    w.cross.foot = f.slope.map(|s| s.by.dot(inward(w)));
}

fn underneath(w: &mut Wall, f: &FloorPlan) {
    let z = |at| f.height_at(Surface::Bottom, at) - w.base;
    let (start, end) = (z(w.start), z(w.end));
    w.cross.top = f.slope.map(|s| s.by.dot(inward(w)));
    if f.slope.is_some() {
        w.line = vec![DVec2::Y * start, DVec2::new(w.length(), end)];
    } else {
        w.height = start;
        w.line.clear();
    }
}

fn carried(f: &FloorPlan, w: &Wall) -> bool {
    let at = w.start.midpoint(w.end);
    (wall_top(w) - f.height_at(Surface::Bottom, at)).abs() <= 50.0 && meets(f, w)
}

pub(crate) fn follow(plans: &mut Plans, before: &[&Recipe], notes: &mut Vec<Message>) {
    let old: BTreeMap<_, _> = before
        .iter()
        .filter_map(|recipe| match recipe {
            Recipe::Floor(f) => Some((f.number, f.as_ref())),
            _ => None,
        })
        .collect();
    let former: BTreeMap<_, _> = before
        .iter()
        .filter_map(|recipe| match recipe {
            Recipe::Walls(plan) => Some(&plan.under_floor),
            _ => None,
        })
        .flatten()
        .map(|(Automatic(wall, floor) | Manual { wall, floor })| (*wall, *floor))
        .collect();
    let linked = crate::walls::plans_of(plans).any(|(_, plan)| {
        !plan.under_floor.is_empty() || plan.set.walls.iter().any(|wall| !wall.cross.is_empty())
    });
    if !linked
        && former.is_empty()
        && !floors_of(plans).any(|f| f.slope.is_some())
        && !old.values().any(|f| f.slope.is_some())
    {
        return;
    }
    let previous = crate::wall_plan::walls_before(before);
    let floors: Vec<_> = present_floors(plans).cloned().collect();
    let demolished: BTreeSet<_> = floors_of(plans)
        .chain(old.values().copied())
        .filter(|f| !plans.building.present("floor", f.number))
        .map(|f| f.number)
        .collect();
    let mut kept = Vec::new();
    let mut lost = BTreeSet::new();
    let mut levelled = BTreeSet::new();
    let mut told: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for plan in plans_mut(plans) {
        let mut links = Vec::new();
        for w in &mut plan.set.walls {
            let was = previous.get(&w.id).copied();
            let id = w.id.0;
            let old_link = plan.under_floor.iter().find_map(|link| {
                let (Automatic(wall, floor) | Manual { wall, floor }) = *link;
                (wall == id).then_some((floor, *link))
            });
            // An explicit change of top may already have released or replaced it.
            if let Some(&floor) = former.get(&id)
                && old_link.is_none_or(|(now, _)| now != floor)
            {
                lost.insert((id, floor));
            }
            let above = floors.iter().find(|f| {
                let prior = old.get(&f.number).copied();
                if f.slope.is_none() && prior.is_none_or(|o| o.slope.is_none()) {
                    return false;
                }
                if !meets(f, w) {
                    return false;
                }
                let stood = was.zip(prior).is_some_and(|(wall, floor)| {
                    (wall.base - floor.height_at(Surface::Top, wall.start)).abs() < 1.0
                        && meets(floor, wall)
                });
                let at_start = f.height_at(Surface::Top, w.start);
                let here = (w.base - at_start).abs() < 1.0
                    || (w.base - f.lowest(Surface::Top)).abs() < 1.0;
                here || stood
                    && (w.cross.foot.is_some() || prior.is_some_and(|o| o.slope.is_none()))
            });
            if let Some(wall) = was.filter(|wall| wall.cross.foot.is_some())
                && let Some(floor) = old.values().find(|f| {
                    f.slope.is_some()
                        && (wall.base - f.height_at(Surface::Top, wall.start)).abs() < 1.0
                        && meets(f, wall)
                })
                && above.is_none_or(|f| f.number != floor.number)
            {
                lost.insert((id, floor.number));
            }
            if let Some(f) = above {
                if w.cross.foot.is_some() && f.slope.is_none() {
                    levelled.insert(w.id);
                }
                on_top(w, f);
            } else if w.cross.foot.take().is_some() {
                w.foot = None;
            }
            // The measured cut belongs to the wall, even after its floor is gone.
            if old_link.is_some_and(|(floor, _)| demolished.contains(&floor)) {
                kept.push(id);
                continue;
            }
            let held = old_link
                .and_then(|(number, _)| floors.iter().find(|f| f.number == number && meets(f, w)));
            let below = held.or_else(|| {
                if old_link.is_some()
                    || w.gable_apart
                    || !w.line.is_empty()
                    || plan.under.iter().any(|l| l.wall == id)
                {
                    return None;
                }
                floors.iter().find(|f| {
                    let prior = old.get(&f.number).copied();
                    let new = prior.is_none_or(|o| o.slope.is_none());
                    f.slope.is_some()
                        && (new || was.is_none())
                        && meets(f, w)
                        && (carried(f, w)
                            || was
                                .zip(prior)
                                .is_some_and(|(wall, floor)| carried(floor, wall)))
                })
            });
            if let Some(f) = below {
                underneath(w, f);
                if let Some((_, link)) = old_link {
                    if f.slope.is_none() && matches!(link, Automatic(..)) {
                        lost.insert((id, f.number));
                    } else {
                        links.push(link);
                    }
                } else {
                    links.push(Automatic(id, f.number));
                    told.entry(f.number).or_default().push(id);
                }
            } else {
                if let Some((floor, _)) = old_link {
                    lost.insert((id, floor));
                }
                if old_link.is_some() && w.cross.top.take().is_some() {
                    w.line.clear();
                }
            }
        }
        plan.under_floor = links;
    }
    if !levelled.is_empty() {
        crate::floor_edge::cover(plans, &levelled);
    }
    if !kept.is_empty() {
        let (en, de) = crate::gables::listed(&kept);
        notes.push(Message::new(
            format!("No longer tied to the floor marked for demolition: {en}. The walls keep their shape until edited."),
            format!("Nicht mehr an die Abbruchdecke gebunden: {de}. Die Wände behalten ihre Form bis zur Bearbeitung."),
        ));
    }
    // A single notice keeps a long list of lost contacts out of the repeated-note summary.
    if !lost.is_empty() {
        let (en, de): (Vec<_>, Vec<_>) = lost
            .into_iter()
            .map(|(id, floor)| {
                (
                    format!("Wall {id} no longer follows floor {floor}."),
                    format!("Wand {id} folgt Decke {floor} nicht mehr."),
                )
            })
            .unzip();
        notes.push(Message::new(en.join(" "), de.join(" ")));
    }
    for (floor, ids) in told {
        let ids = ids
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        notes.push(Message::new(
            format!("Walls {ids} end at floor {floor} and follow it."),
            format!("Wände {ids} enden an Decke {floor} und gehen mit ihr mit."),
        ));
    }
}
