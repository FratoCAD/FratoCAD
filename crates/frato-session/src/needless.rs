//! Notches made by hand between timbers of walls, floors and roofs that a change of one of these made needless: they take
//! no wood any more, because the timbers do not reach into each other there. They go with the change and come back with undo.
//! Only a step that gave one of the timbers another place or shape takes them away, not one that names or colours it.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Language, Message};
use frato_geom::Cut;
use frato_timber::{ElementId, JointId, JointParams, Model};

use crate::commands::model_error;
use crate::constructions::Construction;
use crate::doc::Doc;
use crate::fit::names;
use crate::handwork::is_another;

/// Most notches that are named with their timbers; of the others the numbers are said.
const MOST_NAMED: usize = 10;

/// Most of these numbers. A note cut off further on would lose the count.
const MOST_NUMBERS: usize = 200;

/// Takes the needless notches out, and from the others the timbers in which they do nothing any more.
pub(crate) fn go(
    before: &Doc,
    doc: &mut Doc,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let was: BTreeMap<u64, &Construction> =
        before.constructions.iter().map(|c| (c.id, c)).collect();
    let now = doc.constructions.iter();
    let changed = now.filter(|c| was.get(&c.id).is_some_and(|was| was.recipe != c.recipe));
    let changed: BTreeSet<u64> = changed.map(|c| c.id).collect();
    if changed.is_empty() {
        return Ok(());
    }
    let owners = doc.constructions.owners();
    let made = doc.constructions.iter().flat_map(Construction::joints);
    let made: BTreeSet<JointId> = made.chain(doc.element_screws.by_rule()).collect();
    let mut left: Vec<(JointId, JointParams, Vec<ElementId>)> = Vec::new();
    for joint in doc.model.joints() {
        let JointParams::Notch(notch) = &joint.params else {
            continue;
        };
        let elements = joint.elements();
        let mut of = elements.iter().map(|id| owners.get(id).map(|(id, _)| *id));
        let is_theirs = elements.iter().all(|id| owners.contains_key(id));
        let is_touched = of.any(|id| id.is_some_and(|id| changed.contains(&id)));
        if made.contains(&joint.id) || !is_theirs || !is_touched {
            continue;
        }
        if before.model.joint(joint.id).is_none() {
            continue;
        }
        let mut idle = doc.model.idle_hosts(joint.id);
        if idle.is_empty() || !became_others(&before.model, &doc.model, (joint.id, &elements)) {
            continue;
        }
        // A timber into which nothing ever reached is not made needless by this change, unless it lies apart now or the notch
        // takes no wood at all any more.
        let before = before.model.idle_hosts(joint.id);
        let is_needless = |(host, is_apart): &(ElementId, bool)| {
            joint.strained || *is_apart || !before.contains(&(*host, false))
        };
        if idle.len() < notch.hosts.len() || !idle.iter().any(is_needless) {
            idle.retain(is_needless);
        }
        let idle: Vec<ElementId> = idle.into_iter().map(|(host, _)| host).collect();
        if !idle.is_empty() {
            let mut rest = notch.clone();
            rest.hosts.retain(|host| !idle.contains(host));
            left.push((joint.id, JointParams::Notch(rest), idle));
        }
    }
    let (mut gone, mut fewer) = (Vec::new(), Vec::new());
    for (id, rest, idle) in left {
        let is_gone = matches!(&rest, JointParams::Notch(notch) if notch.hosts.is_empty());
        if is_gone {
            doc.model.remove_joint(id).map_err(model_error)?;
            gone.push((id, idle));
        } else {
            doc.model.replace_joint(id, rest).map_err(model_error)?;
            fewer.push((id, idle));
        }
    }
    if !gone.is_empty() {
        let [en, de] = listed(&doc.model, &gone);
        notes.push(Message::new(
            format!("Notches made by hand that nothing reaches into any more are gone; undo brings them back: {en}"),
            format!("Ausklinkungen von Hand, in die kein Holz mehr reicht, sind entfallen; Rückgängig holt sie zurück: {de}"),
        ));
        let named = gone.iter().take(MOST_NAMED + MOST_NUMBERS);
        doc.receipts.named(notes, named.map(|(id, _)| *id));
    }
    if !fewer.is_empty() {
        let [en, de] = listed(&doc.model, &fewer);
        notes.push(Message::new(
            format!("Notches made by hand stay, but no longer in timbers that nothing reaches into any more: {en}"),
            format!("Ausklinkungen von Hand bleiben, nur nicht mehr in Hölzern, in die nichts mehr reicht: {de}"),
        ));
    }
    Ok(())
}

/// Whether one of the timbers of a joint lies elsewhere now, has another section or length or is cut in another way by others.
fn became_others(before: &Model, now: &Model, (joint, timbers): (JointId, &[ElementId])) -> bool {
    timbers.iter().any(|id| {
        let (Some(was), Some(is)) = (before.element(*id), now.element(*id)) else {
            return true;
        };
        let is_same = was.frame == is.frame && was.kind == is.kind || !is_another(was, is);
        !is_same || is_cut_anew(before, now, (joint, *id))
    })
}

/// Whether joints other than this one cut a timber in another way.
fn is_cut_anew(before: &Model, now: &Model, (joint, timber): (JointId, ElementId)) -> bool {
    let (Ok(was), Ok(is)) = (before.part(timber), now.part(timber)) else {
        return true;
    };
    let (was, is) = (was.cuts.iter(), is.cuts.iter());
    let was: Vec<&Cut> = was
        .filter(|cut| cut.joint != joint)
        .map(|cut| &cut.cut)
        .collect();
    let is: Vec<&Cut> = is
        .filter(|cut| cut.joint != joint)
        .map(|cut| &cut.cut)
        .collect();
    let is_same = |(was, is): (&&Cut, &&Cut)| match (was, is) {
        (Cut::Trim(was), Cut::Trim(is)) => {
            let turned = was.normal().distance(is.normal());
            turned < 1e-9 && was.signed_distance(is.origin()).abs() < 1e-6
        }
        _ => was == is,
    };
    was.len() != is.len() || !was.iter().zip(&is).all(is_same)
}

/// `joint #5 (#1 Rail, #2 Post)`, in English and German, and at the end the numbers of those that are too many for that.
fn listed(model: &Model, notches: &[(JointId, Vec<ElementId>)]) -> [String; 2] {
    [Language::English, Language::German].map(|language| {
        let word = match language {
            Language::English => "joint",
            Language::German => "Verbindung",
        };
        let said = notches.iter().take(MOST_NAMED);
        let said = said.map(|(id, hosts)| format!("{word} {id} ({})", names(model, hosts)));
        let mut said: Vec<String> = said.collect();
        let more = notches.len().saturating_sub(MOST_NAMED);
        if more > 0 {
            let numbers = notches.iter().skip(MOST_NAMED).take(MOST_NUMBERS);
            let numbers: Vec<String> = numbers.map(|(id, _)| id.to_string()).collect();
            let rest = if more > MOST_NUMBERS { ", …" } else { "" };
            let word = match language {
                Language::English => "more",
                Language::German => "weitere",
            };
            said.push(format!("{more} {word}: {}{rest}", numbers.join(", ")));
        }
        said.join("; ")
    })
}
