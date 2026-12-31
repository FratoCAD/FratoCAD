//! What a changed roof, wall or floor leaves behind: fasteners that do not hold their timbers any more, and free timbers that
//! stayed where they are. It is only told. Specification: `docs/specs/fasteners.md`, "Moving".

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, Next, Text, plural};
use frato_timber::{ElementId, JointId, JointParams, Model};
use serde_json::json;

use crate::braces::mm;
use crate::doc::Doc;
use crate::fit::Fit;

/// Most kinds of timbers that the note names.
const MOST_KINDS: usize = 4;

/// Says after a change of constructions which fasteners made by hand lost their hold, and which free timbers stayed. That those
/// in `told` stayed was said already.
pub(crate) fn say_left_behind(
    before: &Model,
    doc: &mut Doc,
    told: &BTreeSet<ElementId>,
    notes: &mut Vec<Message>,
) {
    let made = doc.made_joints();
    let owned = doc.constructions.owners();
    let is_changed = |id: &ElementId| {
        let pair = before.element(*id).zip(doc.model.element(*id));
        pair.is_some_and(|(was, is)| was.frame != is.frame || was.kind != is.kind)
    };
    let held = doc.model.joints().filter(|joint| {
        let is_fastener = matches!(joint.params, JointParams::Fastener(_));
        is_fastener
            && joint.enabled
            && !made.contains(&joint.id)
            && (joint.params.elements().iter().any(is_changed)
                || (joint.tied()
                    && before
                        .joint(joint.id)
                        .is_some_and(|was| was.params != joint.params)))
    });
    let held: Vec<JointId> = held.map(|joint| joint.id).collect();
    Fit::say_fasteners(before, &doc.model, &held, notes);
    let loose = doc.model.loosen(before, |id| !made.contains(&id));
    Fit::say_loose(&loose, &doc.model, notes);
    let is_free = |id| !owned.contains_key(&id) && !told.contains(&id);
    let stayed = doc.model.left_behind(before, is_free);
    notes.extend(say_stayed(&doc.model, &stayed));
}

fn say_stayed(model: &Model, stayed: &BTreeSet<ElementId>) -> Option<Message> {
    let mut kinds: BTreeMap<&str, Vec<ElementId>> = BTreeMap::new();
    for id in stayed {
        let name = model.element(*id)?.attributes.name.as_str();
        kinds.entry(name).or_default().push(*id);
    }
    let list = |language: Language| {
        let to = Text::new("to", "bis").get(language);
        let mut named: Vec<String> = kinds
            .iter()
            .take(MOST_KINDS)
            .map(|(name, ids)| match ids.as_slice() {
                [first, .., last] => {
                    let what = format!("{} x {name}", ids.len());
                    format!("{} {first} {to} {last}", what.trim_end())
                }
                one => one.iter().map(|id| model.called(*id)).collect(),
            })
            .collect();
        let more: usize = kinds.values().skip(MOST_KINDS).map(Vec::len).sum();
        if more > 0 {
            let word = Text::new("more", "weitere").get(language);
            named.push(format!("{more} {word}"));
        }
        named.join(", ")
    };
    let n = stayed.len();
    let mut params = serde_json::Map::new();
    let ids: Vec<u64> = stayed.iter().map(|id| id.0).collect();
    params.insert("elements".to_owned(), json!(ids));
    let note = Message::new(
        format!(
            "Stayed where {}, though what {} fastened to has moved: {}. Look whether {}.",
            plural(n, "it is", "they are"),
            plural(n, "it is", "they are"),
            list(Language::English),
            plural(n, "it still fits", "they still fit"),
        ),
        format!(
            "Stehen geblieben, obwohl sich das bewegt hat, woran {}: {}. Bitte nachsehen, ob {}.",
            plural(n, "es befestigt ist", "sie befestigt sind"),
            list(Language::German),
            plural(n, "es noch passt", "sie noch passen"),
        ),
    );
    (n > 0).then(|| {
        note.going_on(Next {
            id: "edit.select",
            label: Text::new("Show", "Zeigen"),
            params,
        })
    })
}

/// The largest gap of these, in words for a list of joints and for one of them.
pub(crate) fn air_between(air: f64, is_one: bool) -> Message {
    let (en, de) = (mm(air, Language::English), mm(air, Language::German));
    if is_one {
        Message::new(
            format!("there are {en} mm of air between its timbers now."),
            format!("Zwischen den Hölzern sind jetzt {de} mm Luft."),
        )
    } else {
        Message::new(
            format!("there is air between their timbers now, up to {en} mm."),
            format!("Zwischen den Hölzern ist jetzt Luft, bis zu {de} mm."),
        )
    }
}
