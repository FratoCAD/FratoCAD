//! An assembly that is there several times: one was changed, and the others are made like it. The rules are in
//! `docs/specs/assemblies-and-views.md`, "Making assemblies alike".

use std::collections::{BTreeMap, BTreeSet};
use std::mem::discriminant;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, plural,
};
use frato_timber::{Element, ElementId, Model};
use serde_json::json;

use crate::assemblies::Assemblies;
use crate::commands::{model_error, refused};
use crate::doc::Doc;
use crate::modelling::finish_copies;
use crate::modules::Module;
use crate::params::{Args, need};
use crate::recipe::Motion;
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::transferring::{ENDS, element, place, way};

/// How far apart two places or measures may be that count as the same, in millimetres.
const SAME: f64 = 1.0;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, _, args| session.make_alike(args),
    available: |session, _, _| {
        if session.history.state().assemblies.iter().next().is_none() {
            return Err(refused(
                "There is no assembly in this drawing.",
                "In dieser Zeichnung gibt es keine Baugruppe.",
            ));
        }
        Ok(())
    },
};

static SPECS: &[CommandSpec] = &[spec(
    "assembly.alike",
    t("makealike", "angleichen"),
    t("Make assemblies alike", "Baugruppen angleichen"),
    t(
        "Makes assemblies like one that was changed: their timbers and joints are replaced by copies of its own, at the place of each. Without other timbers, all assemblies of the same name are meant.",
        "Macht Baugruppen wie eine, die geändert wurde: Kopien ihrer Hölzer und Verbindungen ersetzen die der anderen, am Platz einer jeden. Ohne Angabe anderer Hölzer sind alle Baugruppen gleichen Namens gemeint.",
    ),
    CommandGroup::Edit,
    None,
    &[
        p(
            "from",
            "Timber of the changed assembly that is where it was",
            "Holz der geänderten Baugruppe, das noch liegt wie vorher",
            ParamKind::Element,
            Fallback::Required,
        ),
        p(
            "to",
            "The same timber in the others",
            "Dasselbe Holz in den anderen",
            ParamKind::Elements,
            Fallback::Optional,
        ),
        p(
            "end",
            "Counted from (if they are not equally long)",
            "Gemessen von (wenn sie nicht gleich lang sind)",
            ParamKind::Choice(&ENDS),
            Fallback::Text("start"),
        ),
    ],
)];

/// An assembly that is to become like the first one.
struct Other {
    assembly: u64,
    /// Its timber that lies in it as `from` lies in the first one.
    at: ElementId,
    /// What was in it.
    old: BTreeSet<ElementId>,
    motion: Motion,
}

/// Whether both are the same timber but for their place: name, kind and measures.
fn is_same_part(one: &Element, other: &Element) -> bool {
    let size = |element: &Element| element.own_bounds().map(|own| own.max - own.min);
    let same_size = match (size(one), size(other)) {
        (Some(one), Some(other)) => (one - other).abs().max_element() < SAME,
        (None, None) => true,
        _ => false,
    };
    same_size
        && discriminant(&one.kind) == discriminant(&other.kind)
        && one.attributes.name.trim() == other.attributes.name.trim()
}

/// How many joints there are between these elements and others.
fn outward(model: &Model, own: &BTreeSet<ElementId>) -> usize {
    let is_outward = |elements: &[ElementId]| {
        let inside = elements.iter().filter(|id| own.contains(id)).count();
        inside > 0 && inside < elements.len()
    };
    let joints = model.joints();
    joints.filter(|joint| is_outward(&joint.elements())).count()
}

/// The timbers that lie in the other assemblies of the same name as `from` lies in its own.
fn counterparts(
    model: &Model,
    assemblies: &Assemblies,
    from: ElementId,
    own: u64,
) -> Result<Vec<ElementId>, CommandError> {
    let title = |id: u64| {
        let name = assemblies.get(id).map(|assembly| assembly.name.trim());
        name.unwrap_or_default().to_lowercase()
    };
    let name = title(own);
    let others = assemblies.iter().map(|assembly| assembly.id);
    let others = others.filter(|id| *id != own && title(*id) == name);
    let others: Vec<u64> = others.collect();
    if name.is_empty() || others.is_empty() {
        return Err(refused(
            "There is no other assembly of the same name. Name with `to` the timber in each of the others.",
            "Es gibt keine andere Baugruppe gleichen Namens. Nenne mit „to“ das Holz in jeder der anderen.",
        ));
    }
    let source = element(model, from)?;
    let like = |id: u64| -> Vec<ElementId> {
        let all = assemblies.leaves(id).into_iter();
        let is_like = |id: &ElementId| model.element(*id).is_some_and(|e| is_same_part(source, e));
        all.filter(is_like).collect()
    };
    let several = like(own).len() > 1;
    let mut found = Vec::with_capacity(others.len());
    for id in others {
        match like(id)[..] {
            [only] if !several => found.push(only),
            [] => {
                return Err(refused(
                    format!(
                        "Assembly {id} has no timber like {from}. Choose one that all of them have, or name them with `to`."
                    ),
                    format!(
                        "Baugruppe {id} hat kein Holz wie {from}. Wähle eines, das es in allen gibt, oder nenne sie mit „to“."
                    ),
                ));
            }
            _ => {
                return Err(refused(
                    format!(
                        "There are several timbers like {from} in one assembly. Choose one that is there only once, or name with `to` the same timber in the others."
                    ),
                    format!(
                        "Hölzer wie {from} gibt es mehrmals in einer Baugruppe. Wähle eines, das nur einmal vorkommt, oder nenne mit „to“ dasselbe Holz in den anderen."
                    ),
                ));
            }
        }
    }
    Ok(found)
}

/// Whether a part of the other assembly lies as one of the first does.
fn lies_alike(model: &Model, own: &BTreeSet<ElementId>, from: ElementId, other: &Other) -> bool {
    let rest = |all: &BTreeSet<ElementId>, but: ElementId| -> Vec<Element> {
        let all = all.iter().filter(|id| **id != but);
        all.filter_map(|id| model.element(*id).cloned()).collect()
    };
    let (own, old) = (rest(own, from), rest(&other.old, other.at));
    if own.is_empty() || old.is_empty() {
        return true;
    }
    own.iter().any(|part| {
        let Ok(frame) = other.motion.frame(&part.frame) else {
            return false;
        };
        let is_there = |old: &Element| {
            (old.frame.origin() - frame.origin()).length() < SAME
                && (old.frame.x() - frame.x()).length() < 0.01
        };
        old.iter().any(is_there)
    })
}

/// A copy that had the group, subgroup or storey of `from` gets that of the timber in its place.
fn keep_groups(
    model: &mut Model,
    (from, at): (&Element, &Element),
    pairs: &[(ElementId, ElementId)],
) -> Result<(), CommandError> {
    let (from, at) = (&from.attributes, &at.attributes);
    for (source, copy) in pairs {
        let Some(was) = model.element(*source).map(|e| e.attributes.clone()) else {
            continue;
        };
        let Some(mut element) = model.element(*copy).cloned() else {
            continue;
        };
        let own = &mut element.attributes;
        if was.group == from.group {
            own.group.clone_from(&at.group);
        }
        if was.subgroup == from.subgroup {
            own.subgroup.clone_from(&at.subgroup);
        }
        if was.storey == from.storey {
            own.storey.clone_from(&at.storey);
        }
        model.replace_element(*copy, element).map_err(model_error)?;
    }
    Ok(())
}

impl Session {
    fn make_alike(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let from = need(args.element("from"), "from")?;
        let end = need(args.choice("end"), "end")?;
        let doc = self.history.state();
        let (model, assemblies) = (&doc.model, &doc.assemblies);
        let (owner, _) = assemblies.owners();
        let of = |id: ElementId| {
            owner.get(&id).copied().ok_or_else(|| {
                refused(
                    format!("Element {id} belongs to no assembly."),
                    format!("Holz {id} gehört zu keiner Baugruppe."),
                )
            })
        };
        let first = of(from)?;
        let own = assemblies.leaves(first);
        let named = args.elements("to").unwrap_or_default();
        let targets = if named.is_empty() {
            counterparts(model, assemblies, from, first)?
        } else {
            named.iter().copied().filter(|id| *id != from).collect()
        };
        let start = place(element(model, from)?, end)?;
        let mut taken = own.clone();
        let mut others = Vec::with_capacity(targets.len());
        for at in targets {
            let assembly = of(at)?;
            let old = assemblies.leaves(assembly);
            if !taken.is_disjoint(&old) {
                return Err(refused(
                    format!(
                        "Element {at} is in the same assembly as another one that was named. Name one timber of each."
                    ),
                    format!(
                        "Holz {at} ist in derselben Baugruppe wie ein anderes genanntes. Nenne ein Holz aus jeder."
                    ),
                ));
            }
            taken.extend(&old);
            let motion = way(start, place(element(model, at)?, end)?);
            let other = Other {
                assembly,
                at,
                old,
                motion,
            };
            if !lies_alike(model, &own, from, &other) {
                return Err(refused(
                    format!(
                        "Seen from {at}, nothing in assembly {assembly} lies as in the changed one. Name the timber that lies in it as the first one does in its own."
                    ),
                    format!(
                        "Von {at} aus liegt in Baugruppe {assembly} nichts wie in der geänderten. Nenne das Holz, das darin liegt wie das erste in seiner."
                    ),
                ));
            }
            others.push(other);
        }
        if others.is_empty() {
            return Err(refused(
                format!("Name timbers of other assemblies than that of {from}."),
                format!("Nenne Hölzer aus anderen Baugruppen als der von {from}."),
            ));
        }
        let owned = doc.constructions.owners();
        if let Some(id) = taken.iter().find(|id| owned.contains_key(id)) {
            return Err(refused(
                format!(
                    "Element {id} belongs to a wall, roof or floor, which is made by its own rules. Change it there."
                ),
                format!(
                    "Holz {id} gehört zu einer Wand, einem Dach oder einer Decke, die nach eigenen Regeln entstehen. Ändere es dort."
                ),
            ));
        }
        self.edit(
            Message::new("Make assemblies alike", "Baugruppen angleichen"),
            None,
            move |doc, outcome| replace(doc, from, &own, &others, outcome),
        )
    }
}

/// Match the *old target* timbers to their successors. The copy report
/// starts at the source instead, whose members may have changed.
fn pair_parts(
    before: &Model,
    after: &Model,
    other: &Other,
    from: ElementId,
    pairs: &BTreeMap<ElementId, ElementId>,
    parts: &mut BTreeMap<ElementId, ElementId>,
) {
    if let Some(copy) = pairs.get(&from) {
        parts.insert(other.at, *copy);
    }
    let mut free: BTreeSet<_> = pairs
        .iter()
        .filter(|(id, _)| **id != from)
        .map(|(_, copy)| *copy)
        .collect();
    for id in other.old.iter().filter(|id| **id != other.at) {
        let Some(old) = before.element(*id) else {
            continue;
        };
        let mut here = free.iter().copied().filter(|copy| {
            after.element(*copy).is_some_and(|new| {
                discriminant(&old.kind) == discriminant(&new.kind)
                    && crate::handwork::same_frame(&old.frame, &new.frame)
            })
        });
        if let (Some(copy), None) = (here.next(), here.next()) {
            parts.insert(*id, copy);
            free.remove(&copy);
        }
    }
}

/// A replacement must actually have been built, including any partner
/// outside the assembly. One new job cannot stand for two old ones.
fn carried(doc: &mut Doc, before: &Model, parts: &BTreeMap<ElementId, ElementId>) {
    let mut fresh = BTreeMap::<_, Vec<_>>::new();
    for new in doc.model.joints().filter(|j| before.joint(j.id).is_none()) {
        fresh.entry(new.elements()).or_default().push(new);
    }
    for old in before.joints().filter(|j| doc.model.joint(j.id).is_none()) {
        let mapped = old.remapped(&|id| parts.get(&id).copied().unwrap_or(id));
        let Some(candidates) = fresh.get_mut(&mapped.elements()) else {
            continue;
        };
        let same = candidates.iter().position(|new| {
            mapped.enabled == new.enabled
                && mapped.pieces == new.pieces
                && crate::handwork::alike(&mapped.params, &new.params)
        });
        if let Some(at) = same {
            doc.receipts.replace(old.id, candidates.swap_remove(at).id);
        }
    }
}

fn replace(
    doc: &mut Doc,
    from: ElementId,
    own: &BTreeSet<ElementId>,
    others: &[Other],
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    let before = doc.model.clone();
    let old: BTreeSet<ElementId> = others
        .iter()
        .flat_map(|other| &other.old)
        .copied()
        .collect();
    // They go first, or the copies would be joined to them.
    for id in &old {
        doc.model.remove_element(*id).map_err(model_error)?;
    }
    let ids: Vec<ElementId> = own.iter().copied().collect();
    let motions: Vec<Motion> = others.iter().map(|other| other.motion).collect();
    let spreads: Vec<_> = motions.iter().map(Motion::spread).collect();
    let copies = doc.model.copy_each(&ids, &spreads).map_err(model_error)?;
    finish_copies(doc, &copies, &motions, outcome)?;
    let (owner, _) = doc.assemblies.owners();
    let source = element(&before, from)?;
    let mut parts = BTreeMap::new();
    for (other, pairs) in others.iter().zip(copies.elements.chunks(ids.len().max(1))) {
        keep_groups(&mut doc.model, (source, element(&before, other.at)?), pairs)?;
        let pairs: BTreeMap<ElementId, ElementId> = pairs.iter().copied().collect();
        pair_parts(&before, &doc.model, other, from, &pairs, &mut parts);
        let new = pairs.get(&from).and_then(|copy| owner.get(copy)).copied();
        if let Some(new) = new {
            doc.assemblies.take_contents(other.assembly, new)?;
        }
    }
    carried(doc, &before, &parts);
    let new: BTreeSet<ElementId> = copies.elements.iter().map(|(_, copy)| *copy).collect();
    let (count, gone, made) = (others.len(), old.len(), new.len());
    outcome.notes.push(Message::new(
        format!(
            "{count} {} made alike: {gone} {} replaced by {made}.",
            plural(count, "assembly", "assemblies"),
            plural(gone, "timber", "timbers")
        ),
        format!(
            "{count} {} angeglichen: {gone} {} durch {made} ersetzt.",
            plural(count, "Baugruppe", "Baugruppen"),
            plural(gone, "Holz", "Hölzer")
        ),
    ));
    let lost = outward(&before, &old).saturating_sub(outward(&doc.model, &new));
    if lost > 0 {
        outcome.notes.push(Message::new(
            format!(
                "{lost} {} of the replaced timbers to others {} gone. Look there.",
                plural(lost, "joint", "joints"),
                plural(lost, "is", "are")
            ),
            format!(
                "{lost} {} der ersetzten Hölzer mit anderen {} weggefallen. Sieh dort nach.",
                plural(lost, "Verbindung", "Verbindungen"),
                plural(lost, "ist", "sind")
            ),
        ));
    }
    if let Some(value) = outcome.value.as_object_mut() {
        let changed: Vec<u64> = others.iter().map(|other| other.assembly).collect();
        value.insert("assemblies".to_owned(), json!(changed));
    }
    Ok(())
}
