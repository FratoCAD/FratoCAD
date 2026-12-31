//! A collar tie and the sheet it enters belong to different constructions. Their joint belongs
//! to the wall; only after both recipes have been applied do we know which pieces actually exist.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{CommandError, Message};
use frato_geom::{Convex, DVec3};
use frato_roof::Role;
use frato_timber::{ElementId, Finished, Joint, JointId, JointParams, Kind, Model, Notch};

use super::Made;
use crate::commands::model_error;
use crate::doc::Doc;
use crate::gables::{houses_ties, parallel};
use crate::recipe::{Plans, Recipe};

/// Recover the sizing rule from the existing construction keys on opening a drawing.
pub(crate) fn read(doc: &mut Doc) {
    for wall in doc
        .constructions
        .iter()
        .filter(|c| matches!(c.recipe, Recipe::Walls(_)))
    {
        for (key, id) in &wall.made.joints {
            if key.contains("/collar/") {
                doc.model.use_sawn_length(*id);
            }
        }
    }
}

fn partners(joint: &Joint) -> Option<(ElementId, ElementId)> {
    let JointParams::Notch(notch) = &joint.params else {
        return None;
    };
    Some((*notch.hosts.first()?, *notch.guests.first()?))
}

/// The recipes do not know these joints. Keep them by the two actual pieces, even
/// when renumbering a layer or changing which roof the wall ends at.
pub(super) fn existing<'a>(
    made: &Made,
    model: &'a Model,
) -> BTreeMap<(ElementId, ElementId), &'a Joint> {
    made.joints
        .iter()
        .filter_map(|(key, id)| {
            if !key.contains("/collar/") {
                return None;
            }
            let joint = model.joint(*id)?;
            Some((partners(joint)?, joint))
        })
        .collect()
}

/// Dissolving a roof releases its seats from the walls' recipes too, not from the model.
pub(super) fn release(doc: &mut Doc, own: &BTreeSet<ElementId>) {
    for wall in doc
        .constructions
        .items
        .values_mut()
        .filter(|c| matches!(c.recipe, Recipe::Walls(_)))
    {
        let held = |key: &str, id: JointId| {
            key.contains("/collar/")
                && doc
                    .model
                    .joint(id)
                    .and_then(partners)
                    .is_some_and(|(_, tie)| own.contains(&tie))
        };
        if wall.made.joints.iter().any(|(key, id)| held(key, *id)) {
            Arc::make_mut(wall)
                .made
                .joints
                .retain(|key, id| !held(key, *id));
        }
    }
}

/// Includes a tie deleted by hand, which need not cause a rebuild.
pub(crate) fn say_lost(before: &Doc, doc: &Doc, notes: &mut Vec<Message>) {
    for wall in before
        .constructions
        .iter()
        .filter(|c| matches!(c.recipe, Recipe::Walls(_)))
    {
        for (key, id) in &wall.made.joints {
            if !key.contains("/collar/") || doc.model.joint(*id).is_some() {
                continue;
            }
            let Some((host, tie)) = before.model.joint(*id).and_then(partners) else {
                continue;
            };
            if doc.model.element(tie).is_some()
                && doc
                    .constructions
                    .items
                    .get(&wall.id)
                    .is_none_or(|c| c.made.deleted_joints.contains(key))
            {
                continue;
            }
            let tie = before.model.called(tie);
            let panel = before.model.called(host);
            notes.push(Message::new(
                format!("Joint {id}: the pocket for {tie} in {panel} no longer fits and was removed."),
                format!("Verbindung {id}: Die Aussparung für {tie} in {panel} passt nicht mehr und ist entfallen."),
            ));
        }
    }
}

/// When the tie row moves or goes, rework its seats as well as the roof.
pub(super) fn changed(before: &Plans, after: &Plans) -> BTreeSet<u64> {
    let mut walls = BTreeSet::new();
    for (plans, other) in [(before, after), (after, before)] {
        let roofs: Vec<_> = plans
            .iter()
            .filter_map(|(id, plan)| {
                let Recipe::Roof(roof) = &plan.recipe else {
                    return None;
                };
                (roof.rules.collar_ties.is_some() && other.get(id) != Some(plan))
                    .then_some(roof.as_ref())
            })
            .collect();
        if roofs.is_empty() {
            continue;
        }
        for (id, plan) in plans.iter() {
            let Recipe::Walls(set) = &plan.recipe else {
                continue;
            };
            if set.under.iter().any(|link| {
                !link.level
                    && set
                        .wall(link.wall)
                        .is_some_and(|wall| roofs.iter().any(|roof| houses_ties(wall, roof)))
            }) {
                walls.insert(*id);
            }
        }
    }
    walls
}

pub(super) fn fit(
    doc: &mut Doc,
    rebuilt: &BTreeSet<u64>,
    old: &BTreeMap<(ElementId, ElementId), &Joint>,
) -> Result<(), CommandError> {
    let roofs: BTreeMap<_, _> = doc
        .constructions
        .iter()
        .filter_map(|c| {
            let Recipe::Roof(roof) = &c.recipe else {
                return None;
            };
            roof.rules
                .collar_ties
                .is_some()
                .then_some((roof.number, (c, roof)))
        })
        .collect();
    if roofs.is_empty() {
        return Ok(());
    }
    let mut rows = BTreeMap::new();
    let mut seats = Vec::new();
    for c in doc.constructions.iter().filter(|c| rebuilt.contains(&c.id)) {
        let Recipe::Walls(set) = &c.recipe else {
            continue;
        };
        for link in set.under.iter().filter(|l| !l.level) {
            let Some(wall) = set.wall(link.wall) else {
                continue;
            };
            // A party wall can receive a tie from each side. Its single slope link does not change.
            for (&number, (owner, roof)) in &roofs {
                if !houses_ties(wall, roof) {
                    continue;
                }
                let row = match rows.entry(number) {
                    std::collections::btree_map::Entry::Occupied(known) => known.into_mut(),
                    std::collections::btree_map::Entry::Vacant(new) => {
                        let whole = roof.whole().map_err(CommandError::Refused)?;
                        let output = roof.output(&whole).map_err(CommandError::Refused)?;
                        let ties = output
                            .framing
                            .members
                            .iter()
                            .filter(|m| m.role == Role::CollarTie && m.key.dormer.is_none());
                        let keys = ties.filter_map(|m| {
                            let key = m.key.text(|i| roof.side_id(i));
                            let id = owner.part(&format!("r{number}/{key}"))?;
                            Some((key, id))
                        });
                        new.insert(keys.collect::<Vec<_>>())
                    }
                };
                for (key, guest) in row.iter() {
                    let Some(tie) = doc.model.element(*guest) else {
                        continue;
                    };
                    let along = parallel(wall, tie.frame.x().truncate());
                    for (panel, host) in c
                        .part_keys()
                        .filter(|(k, _)| set.wall_of(k) == Some(link.wall))
                    {
                        if !(along || old.contains_key(&(host, *guest)))
                            || !meets(&doc.model, host, *guest)?
                        {
                            continue;
                        }
                        let seat = if number == link.roof {
                            format!("{panel}/collar/{key}")
                        } else {
                            format!("{panel}/collar/r{number}/{key}")
                        };
                        if !c.made.has_joint(&seat) {
                            seats.push((c.id, seat, host, *guest));
                        }
                    }
                }
            }
        }
    }
    for (id, key, host, guest) in seats {
        let Some(c) = doc.constructions.items.get_mut(&id) else {
            continue;
        };
        let joint = if let Some(&joint) = old.get(&(host, guest)) {
            doc.model
                .put_back_joint(joint.clone())
                .map_err(model_error)?;
            joint.id
        } else {
            let notch = JointParams::Notch(Notch {
                hosts: vec![host],
                guests: vec![guest],
                clearance: 0.0,
            });
            doc.model.add_joint(notch).map_err(model_error)?
        };
        doc.model.use_sawn_length(joint);
        Arc::make_mut(c).made.joints.insert(key, joint);
    }
    Ok(())
}

fn meets(model: &Model, host: ElementId, guest: ElementId) -> Result<bool, CommandError> {
    let Some((panel, tie)) = model.element(host).zip(model.element(guest)) else {
        return Ok(false);
    };
    let Some(section) = tie.section() else {
        return Ok(false);
    };
    if !matches!(panel.kind, Kind::Panel { .. })
        || !panel
            .bounds()
            .zip(tie.bounds())
            .is_some_and(|(a, b)| a.overlaps(&b))
    {
        return Ok(false);
    }
    let length = model.sawn_blank(guest);
    let tie = length.as_ref().unwrap_or(tie);
    let size = DVec3::new(tie.length(), section.width(), section.height());
    let Some(body) = Convex::block(DVec3::ZERO, size) else {
        return Ok(false);
    };
    let part = model.part(host).map_err(model_error)?;
    Ok(Finished::of(&part, &panel.frame, &tie.frame).is_some_and(|face| face.overlaps(&body)))
}
