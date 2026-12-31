//! Many assemblies in one go: one for each group, subgroup or storey, or one for whatever touches. The rules are in
//! `docs/specs/assemblies-and-views.md`, section 1.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind, plural,
};
use frato_geom::{Aabb, DVec3, Frame};
use frato_timber::{Attributes, ElementId, Model};
use serde_json::json;

use crate::assemblies::Assemblies;
use crate::checks::{boxes_meet, candidate_pairs};
use crate::commands::{nothing_selected, refused};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};

/// Bodies that are no further apart touch, in millimetres.
const TOUCH: f64 = 0.1;
/// Most pairs of close boxes that are looked at.
const MOST_PAIRS: usize = 400_000;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, _, args| session.assemblies_by(args),
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static SPECS: &[CommandSpec] = &[spec(
    "assembly.create_by",
    t("assembliesby", "baugruppennach"),
    t(
        "Make assemblies in one go",
        "Baugruppen in einem Zug bilden",
    ),
    t(
        "Makes an assembly for each group, subgroup or storey among the chosen elements, or one for all that touch each other. Those that are an assembly already stay as they are.",
        "Bildet je Gruppe, Untergruppe oder Geschoss der gewählten Hölzer eine Baugruppe, oder eine aus allem, was sich berührt. Was schon eine Baugruppe ist, bleibt, wie es ist.",
    ),
    CommandGroup::Edit,
    None,
    &[
        p(
            "by",
            "One for each",
            "Je",
            ParamKind::Choice(&WAYS),
            Fallback::Text("group"),
        ),
        ELEMENTS,
        p(
            "name",
            "Name (with a number behind it; only for what touches)",
            "Name (mit einer Nummer dahinter; nur bei Berührung)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "joined",
            "Move together",
            "Gemeinsam bewegen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
)];

static WAYS: [Choice; 4] = [
    choice("group", "Group", "Gruppe"),
    choice("subgroup", "Subgroup", "Untergruppe"),
    choice("storey", "Storey", "Geschoss"),
    choice("contact", "What touches", "Berührung"),
];

/// Elements that become one assembly, and its name.
type Heap = (String, BTreeSet<ElementId>);

/// The name of the assembly that an element belongs in. None if it has no such attribute.
fn name_by(by: &str, own: &Attributes) -> Option<String> {
    let (group, subgroup) = (own.group.trim(), own.subgroup.trim());
    let name = match by {
        "group" => group.to_owned(),
        "storey" => own.storey.trim().to_owned(),
        _ if subgroup.is_empty() => String::new(),
        _ if group.is_empty() => subgroup.to_owned(),
        _ => format!("{group} / {subgroup}"),
    };
    (!name.is_empty()).then_some(name)
}

/// The elements by their attribute. Capitals do not count, as in the saved views; the first one says how it is written.
fn by_attribute(by: &str, ids: &BTreeSet<ElementId>, model: &Model) -> Vec<Heap> {
    let mut heaps: BTreeMap<String, Heap> = BTreeMap::new();
    for id in ids {
        let own = model.element(*id);
        if let Some(name) = own.and_then(|own| name_by(by, &own.attributes)) {
            let heap = heaps.entry(name.to_lowercase());
            let (_, held) = heap.or_insert_with(|| (name, BTreeSet::new()));
            held.insert(*id);
        }
    }
    heaps.into_values().collect()
}

/// Puts together what is linked, directly or by others. Each heap begins with its lowest number, and so do they among
/// each other. What is linked to nothing is in none.
fn linked(links: impl Iterator<Item = (ElementId, ElementId)>) -> Vec<BTreeSet<ElementId>> {
    let mut next: BTreeMap<ElementId, Vec<ElementId>> = BTreeMap::new();
    for (a, b) in links.filter(|(a, b)| a != b) {
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    let mut heaps = Vec::new();
    while let Some((first, _)) = next.first_key_value() {
        let mut open = vec![*first];
        let mut heap = BTreeSet::new();
        while let Some(id) = open.pop() {
            heap.insert(id);
            open.extend(next.remove(&id).unwrap_or_default());
        }
        heaps.push(heap);
    }
    heaps
}

/// The assembly that holds exactly these elements, if there is one.
fn is_one(all: &Assemblies, ids: &BTreeSet<ElementId>) -> bool {
    let (owner, parent) = all.owners();
    let first = ids.first().copied();
    let above = first.map(|id| all.ancestors(id, &owner, &parent));
    let mut above = above.into_iter().flatten();
    above.any(|own| all.leaves(own) == *ids)
}

impl Session {
    /// Which of the elements touch: two with a joint or a fastener between them, or whose finished bodies are in boxes
    /// that do.
    fn touching(
        &self,
        ids: &BTreeSet<ElementId>,
    ) -> Result<Vec<(ElementId, ElementId)>, CommandError> {
        let model = &self.history.state().model;
        let ids: Vec<ElementId> = ids.iter().copied().collect();
        let own = self.boxes_in(&ids, |_| Some(Frame::WORLD));
        let grown = own.iter().map(|own| {
            let (low, high) = (own.as_ref()?.min, own.as_ref()?.max);
            Aabb::around([
                low - DVec3::splat(TOUCH / 2.0),
                high + DVec3::splat(TOUCH / 2.0),
            ])
        });
        let grown: Vec<Option<Aabb>> = grown.collect();
        let place = |n: usize| {
            let frame = &model.element(*ids.get(n)?)?.frame;
            Some((frame, grown.get(n)?.as_ref()?))
        };
        let around = (0..ids.len()).filter_map(|n| {
            let (frame, own) = place(n)?;
            let corners = (0..8u8).map(|corner| {
                let pick =
                    |bit: u8, low: f64, high: f64| if corner & bit == 0 { low } else { high };
                frame.point_to_world(DVec3::new(
                    pick(1, own.min.x, own.max.x),
                    pick(2, own.min.y, own.max.y),
                    pick(4, own.min.z, own.max.z),
                ))
            });
            Some((n, Aabb::around(corners)?))
        });
        let around: Vec<(usize, Aabb)> = around.collect();
        let meet = |a: usize, b: usize| {
            place(a)
                .zip(place(b))
                .is_some_and(|(a, b)| boxes_meet(a, b))
        };
        let (pairs, is_cut_short) = candidate_pairs(&around, meet, MOST_PAIRS);
        if is_cut_short {
            return Err(refused(
                "Too many elements touch each other. Choose fewer of them.",
                "Zu viele Hölzer berühren sich. Wähle weniger davon.",
            ));
        }
        let pairs = pairs.into_iter();
        let touching = pairs.filter_map(|(a, b)| Some((*ids.get(a)?, *ids.get(b)?)));
        let mut links: Vec<_> = touching.collect();
        for joint in model.joints() {
            let mut of_joint = joint.params.elements();
            of_joint.retain(|id| ids.binary_search(id).is_ok());
            links.extend(
                of_joint
                    .iter()
                    .zip(of_joint.iter().skip(1))
                    .map(|(a, b)| (*a, *b)),
            );
        }
        Ok(links)
    }

    fn assemblies_by(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?;
        let ids: BTreeSet<ElementId> = ids.iter().copied().collect();
        if ids.is_empty() {
            return Err(nothing_selected());
        }
        let by = need(args.choice("by"), "by")?;
        let joined = args.flag("joined") == Some(true);
        let name = args
            .text("name")
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let heaps: Vec<Heap> = if by == "contact" {
            let heaps = linked(self.touching(&ids)?.into_iter()).into_iter();
            let named = heaps.enumerate().map(|(n, heap)| {
                let name = name.map(|name| format!("{name} {}", n + 1));
                (name.unwrap_or_default(), heap)
            });
            named.collect()
        } else {
            if name.is_some() {
                return Err(bad(
                    "name",
                    "the assemblies are called after the group, subgroup or storey",
                    "Die Baugruppen heißen nach der Gruppe, der Untergruppe oder dem Geschoss",
                ));
            }
            by_attribute(by, &ids, &self.history.state().model)
        };
        let left = ids.len() - heaps.iter().map(|(_, heap)| heap.len()).sum::<usize>();
        let (why_en, why_de) = match by {
            "group" => ("have no group", "haben keine Gruppe"),
            "subgroup" => ("have no subgroup", "haben keine Untergruppe"),
            "storey" => ("have no storey", "haben kein Geschoss"),
            _ => ("touch no other one", "berühren kein anderes"),
        };
        if heaps.is_empty() {
            return Err(refused(
                format!("There is nothing to put together: the chosen elements {why_en}."),
                format!("Es gibt nichts zusammenzufassen: Die gewählten Hölzer {why_de}."),
            ));
        }
        let title = Message::new(
            "Make assemblies in one go",
            "Baugruppen in einem Zug bilden",
        );
        self.edit(title, None, move |doc, outcome| {
            let (mut made, mut kept) = (Vec::new(), 0);
            for (name, heap) in heaps {
                if is_one(&doc.assemblies, &heap) {
                    kept += 1;
                    continue;
                }
                let heap: Vec<ElementId> = heap.into_iter().collect();
                made.push(doc.assemblies.create(&heap, &name, "", joined)?);
            }
            let n = made.len();
            if n > 0 {
                outcome.notes.push(Message::new(
                    format!("{n} {} made.", plural(n, "assembly", "assemblies")),
                    format!("{n} {} gebildet.", plural(n, "Baugruppe", "Baugruppen")),
                ));
            }
            if kept > 0 {
                outcome.notes.push(Message::new(
                    format!("{kept} {} there already.", plural(kept, "was", "were")),
                    format!("{kept} gab es schon."),
                ));
            }
            if left > 0 {
                outcome.notes.push(Message::new(
                    format!("Left out, because they {why_en}: {left}."),
                    format!("Ausgelassen, denn sie {why_de}: {left}."),
                ));
            }
            outcome.value = json!({ "assemblies": made, "left_out": left });
            Ok(())
        })
    }
}
