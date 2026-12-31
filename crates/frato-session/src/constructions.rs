//! Constructions ("Konstruktionen"): walls, roofs and floors that stay what they are after they were drawn. The
//! document keeps the values they are made from (`recipe.rs`) and which element each part became. When
//! the values change, the same part keeps its element, and with it its number, its joints, its assembly
//! and its place in the selection.
//!
//! **What the user did by hand stays.** A recipe always gives the same parts, so working out the old
//! one again shows what a part was. Whatever of a part differs from that was changed by hand and is
//! left alone; the rest follows the new values. Deleted parts stay deleted. For files of other versions
//! see `former.rs`.
//!
//! Every change goes through [`rework`]: it gets the recipes of the whole drawing as they shall be
//! and works out what that means for the elements. Specification: `docs/specs/constructions.md`.

mod copying;
pub(crate) mod gable_seats;
mod kept;
mod plates;
mod rework;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    CommandError, CommandGroup, CommandSpec, ConstructionView, Fallback, Message, Outcome,
    ParamKind, ParamSpec, plural,
};
use frato_timber::ElementId;
use serde_json::json;

use crate::commands::{not_available, nothing_selected, refused};
use crate::doc::Doc;
use crate::elements::BuiltElement;
use crate::former_elements::ask_for_handwork;
use crate::modules::Module;
use crate::params::Args;
use crate::recipe::Recipe;
use crate::roof_joins::joined_roofs;
use crate::session::Session;
use crate::sheathing;
use crate::sheathing_rows::FastenerCounts;
use crate::specs::{ELEMENTS, p, spec, t};
use crate::storey_lap;
use crate::u_value;
use crate::walls::flag;

pub(crate) use copying::{
    copy_along, drop_deleted, follow, leave_only, note_copies, settle_edges, take_in,
};
pub(crate) use kept::{Construction, Constructions, Made, Sawn, Side};
pub(crate) use rework::{Change, edges, named, rework, tie};

/// Most constructions in a drawing.
const MAX_CONSTRUCTIONS: usize = 1_000;
/// Most walls, roofs and floors in all constructions together.
const MAX_UNITS: usize = 2_000;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "construction.dissolve" => session.construction_dissolve(args),
        "construction.reset" => session.construction_reset(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| {
        if session.history.state().constructions.is_empty() {
            Err(not_available(
                "There are no constructions such as walls or roofs yet.",
                "Es gibt noch keine Konstruktionen wie Wände oder Dächer.",
            ))
        } else {
            Ok(())
        }
    },
};

const CONSTRUCTION: ParamSpec = p(
    "construction",
    "Construction",
    "Konstruktion",
    ParamKind::Count,
    Fallback::Optional,
);

/// Only works a drawing of an older version out anew.
const RULES_ONLY: &str = "rules";

static SPECS: &[CommandSpec] = &[
    spec(
        "construction.dissolve",
        t("makeplain", "freigeben"),
        t("Turn into plain parts", "In einfache Hölzer auflösen"),
        t(
            "Turns constructions such as walls and roofs into plain parts: they stay where they are, but no longer follow the values of the construction. Walls that touch each other are turned together. Without a number, those of the chosen elements are meant.",
            "Löst Konstruktionen wie Wände und Dächer in einfache Hölzer auf: Die Hölzer bleiben, wo sie sind, folgen aber nicht mehr den Werten der Konstruktion. Wände, die aneinanderstoßen, werden zusammen aufgelöst. Ohne Nummer sind die der gewählten Hölzer gemeint.",
        ),
        CommandGroup::Edit,
        None,
        &[CONSTRUCTION, ELEMENTS],
    ),
    spec(
        "construction.reset",
        t("resetparts", "rücksetzen"),
        t("Undo changes by hand", "Handänderungen zurücknehmen"),
        t(
            "Makes the chosen parts of a wall, roof or floor what its values want them to be, wherever they were moved, cut, renamed or given another material by hand. With the number of a construction, all its parts are meant, and those that were deleted come back. A wall, roof or floor from an older version of the program can also be worked out by the rules of today without losing changes by hand.",
            "Macht die gewählten Hölzer einer Wand, eines Daches oder einer Decke wieder so, wie deren Werte sie vorsehen, auch wenn sie von Hand verschoben, gekürzt, umbenannt oder aus anderem Material sind. Mit der Nummer einer Konstruktion sind alle ihre Teile gemeint, und gelöschte kommen zurück. Eine Wand, ein Dach oder eine Decke aus einer älteren Version des Programms lässt sich auch nur nach heutigen Regeln neu ausrechnen, ohne dass Handänderungen verloren gehen.",
        ),
        CommandGroup::Edit,
        None,
        &[
            CONSTRUCTION,
            ELEMENTS,
            flag(
                RULES_ONLY,
                "By the rules of today, changes by hand stay",
                "Nach heutigen Regeln, Handänderungen bleiben",
            ),
        ],
    ),
];

/// Says what became plain parts. `chosen` is how many walls, roofs and the like were chosen by
/// their parts, 0 if none were.
fn say_dissolved(gone: &[&Recipe], parts: usize, chosen: usize) -> Message {
    let kinds = [
        ("walls", ["wall", "walls"], ["Wand", "Wände"]),
        ("roof", ["roof", "roofs"], ["Dach", "Dächer"]),
        ("floor", ["floor", "floors"], ["Decke", "Decken"]),
        ("stair", ["stair", "stairs"], ["Treppe", "Treppen"]),
        (
            "canopy",
            ["carport or terrace roof", "carports and terrace roofs"],
            ["Carport oder Terrassendach", "Carports und Terrassendächer"],
        ),
        (
            "railing",
            ["guardrail", "guardrails"],
            ["Umwehrung", "Umwehrungen"],
        ),
        (
            "timberwall",
            ["timber-framed wall", "timber-framed walls"],
            ["Fachwerkwand", "Fachwerkwände"],
        ),
        (
            "windows",
            ["window or door", "windows and doors"],
            ["Fenster oder Tür", "Fenster und Türen"],
        ),
    ];
    let (mut en, mut de, mut count) = (Vec::new(), Vec::new(), 0);
    for (kind, [one_en, more_en], [one_de, more_de]) in kinds {
        let own = gone.iter().filter(|recipe| recipe.kind() == kind);
        let names = own.flat_map(|recipe| {
            let units = recipe.units().into_iter();
            units.map(|unit| recipe.unit_name(unit))
        });
        let names: Vec<(String, String)> = names.map(|name| (name.en, name.de)).collect();
        let n = names.len();
        if n > 0 {
            let (list_en, list_de) = named(names.into_iter());
            en.push(format!("{n} {} ({list_en})", plural(n, one_en, more_en)));
            de.push(format!("{n} {} ({list_de})", plural(n, one_de, more_de)));
            count += n;
        }
    }
    let mut said = Message::new(
        format!(
            "Taken apart into {parts} plain parts, which follow no values any more: {}.",
            en.join(", ")
        ),
        format!(
            "In {parts} einfache Hölzer aufgelöst, die keinen Werten mehr folgen: {}.",
            de.join(", ")
        ),
    );
    if count > chosen && chosen > 0 {
        said.en += &format!(
            " Only {chosen} {} chosen, the rest is joined to that.",
            plural(chosen, "was", "were")
        );
        said.de += &format!(
            " Gewählt {} nur {chosen}, der Rest hängt damit zusammen.",
            plural(chosen, "war", "waren")
        );
    }
    said.en += " `undo` brings them back.";
    said.de += " „zurück“ stellt sie wieder her.";
    said
}

/// Site rows can have closer spacing than workshop rows. Compare the same sheets, or their copies.
/// Count after the edit: only then has keep_fixings given the plain sheets their layer rules.
pub(crate) fn no_longer_on_site(
    before: Option<FastenerCounts>,
    doc: &Doc,
    sheets: &BTreeSet<ElementId>,
) -> Option<Message> {
    let before = before?;
    let after = FastenerCounts::of(doc, sheets);
    let site = after.site - before.site;
    let total = after.total - before.total;
    let workshop = total - site;
    (site < 0).then(|| Message::new(
        format!("Fasteners compared with the original sheets: workshop {workshop:+}, building site {site:+}, total {total:+}."),
        format!("Befestigungsmittel im Vergleich zu den ursprünglichen Platten: Halle {workshop:+}, Baustelle {site:+}, insgesamt {total:+}."),
    ))
}

impl Session {
    /// How many walls, roofs and the like the chosen elements belong to.
    fn chosen_units(&self, args: &Args) -> usize {
        let owners = self.history.state().constructions.owners();
        let elements = args.elements("elements").unwrap_or_default();
        let units = elements.iter().filter_map(|element| owners.get(element));
        units.collect::<BTreeSet<_>>().len()
    }

    /// The constructions a command means: the one with the number, or those of the elements.
    fn meant_constructions(&self, args: &Args) -> Result<BTreeSet<u64>, CommandError> {
        let all = &self.history.state().constructions;
        if let Some(id) = args.count("construction") {
            let id = id as u64;
            return if all.items.contains_key(&id) {
                Ok(BTreeSet::from([id]))
            } else {
                Err(refused(
                    format!("There is no construction {id}."),
                    format!("Es gibt keine Konstruktion {id}."),
                ))
            };
        }
        let owners = all.owners();
        let elements = args.elements("elements").unwrap_or_default();
        let found: BTreeSet<u64> = elements
            .iter()
            .filter_map(|element| owners.get(element).map(|(id, _)| *id))
            .collect();
        if found.is_empty() {
            return Err(refused(
                "Choose parts of a wall, roof or floor, or give the number of a construction.",
                "Hölzer einer Wand, eines Daches oder einer Decke wählen oder die Nummer einer Konstruktion nennen.",
            ));
        }
        Ok(found)
    }

    /// The units of one kind that a command means: the one whose number stands in the parameter that is
    /// called like the kind, those of the elements, or with `or_only` the only one of the drawing.
    pub(crate) fn meant_units(
        &self,
        args: &Args,
        kind: &str,
        or_only: bool,
        unknown: fn(u32) -> CommandError,
        foreign: Message,
    ) -> Result<BTreeSet<u32>, CommandError> {
        let constructions = &self.history.state().constructions;
        let of_kind = |id: &u64| {
            let construction = constructions.items.get(id);
            construction.is_some_and(|c| c.recipe.kind() == kind)
        };
        let all = constructions.items.values();
        let all = all.filter(|c| c.recipe.kind() == kind);
        let all: BTreeSet<u32> = all.flat_map(|c| c.recipe.units()).collect();
        if let Some(numbers) = args.numbers_of(kind) {
            let numbers: BTreeSet<u32> = numbers.into_iter().collect();
            return match numbers.difference(&all).next() {
                Some(missing) => Err(unknown(*missing)),
                None => Ok(numbers),
            };
        }
        let owners = constructions.owners();
        let elements = args.elements("elements").unwrap_or_default();
        let found: BTreeSet<u32> = elements
            .iter()
            .filter_map(|element| owners.get(element))
            .filter(|(construction, _)| of_kind(construction))
            .map(|(_, unit)| *unit)
            .collect();
        if !found.is_empty() {
            return Ok(found);
        }
        // With one there is no doubt which is meant, unless other timbers were named.
        if or_only && all.len() == 1 && !args.given("elements") {
            return Ok(all);
        }
        if elements.is_empty() {
            return Err(nothing_selected());
        }
        Err(CommandError::Refused(foreign))
    }

    fn construction_dissolve(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut meant = self.meant_constructions(args)?;
        let chosen = if args.given("construction") {
            0
        } else {
            self.chosen_units(args)
        };
        let doc = self.history.state();
        joined_roofs(&doc.constructions.plans(), &mut meant);
        // A fitted window has its opening's mark. Without the host only plain
        // parts can keep it; dissolve them together, including the bought parts.
        let openings: BTreeSet<_> = doc
            .constructions
            .iter()
            .filter(|c| meant.contains(&c.id))
            .flat_map(|c| c.recipe.numbers())
            .filter(|&(kind, n)| kind == "opening" && doc.building.mark(kind, n).is_some())
            .collect();
        for own in doc.constructions.iter() {
            if let Recipe::Window(w) = &own.recipe
                && w.opening
                    .is_some_and(|n| openings.contains(&("opening", n)))
            {
                meant.insert(own.id);
            }
        }
        let own = doc.constructions.iter().filter(|c| meant.contains(&c.id));
        let own: BTreeSet<ElementId> = own
            .flat_map(Construction::parts)
            .map(|(_, id)| id)
            .collect();
        let counts = FastenerCounts::before(doc, &own);
        let mut outcome = self.edit(
            Message::new("Turn into plain parts", "In einfache Hölzer auflösen"),
            None,
            |doc, outcome| {
                // Without its window nobody else knows that a pane comes from the joiner.
                let bought = doc.bought().into_iter();
                doc.mark_bought(bought.filter(|id| own.contains(id)))?;
                let was = doc.constructions.plans();
                let gone = doc.constructions.iter().filter(|c| meant.contains(&c.id));
                let gone: Vec<&Recipe> = gone.map(|c| &c.recipe).collect();
                outcome.notes.push(say_dissolved(&gone, own.len(), chosen));
                gable_seats::release(doc, &own);
                doc.constructions.items.retain(|id, _| !meant.contains(id));
                outcome.value = json!({ "constructions": meant });
                // Others may have followed what is gone.
                rework(
                    doc,
                    Change::to(doc.constructions.plans()),
                    &mut outcome.notes,
                )?;
                let now = doc.constructions.plans();
                outcome.notes.extend(storey_lap::torn(&was, &now));
                Ok(())
            },
        )?;
        outcome
            .notes
            .extend(no_longer_on_site(counts, self.history.state(), &own));
        Ok(outcome)
    }

    fn construction_reset(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_constructions(args)?;
        let whole = args.count("construction").is_some();
        let rules_only = args.flag(RULES_ONLY);
        let keeps_handwork = rules_only == Some(true);
        let elements: BTreeSet<ElementId> = args
            .elements("elements")
            .unwrap_or_default()
            .iter()
            .copied()
            .collect();
        // The question may have been left open, and nobody loses work to that.
        let all = &self.history.state().constructions;
        let is_old = meant.iter().filter_map(|id| all.items.get(id)).any(|own| {
            let units = own.units_with((!whole).then_some(&elements));
            own.former.knows(|key| own.recipe.unit_of(key), &units)
        });
        if is_old && rules_only.is_none() {
            return Err(CommandError::Refused(ask_for_handwork()));
        }
        let title = if keeps_handwork {
            Message::new("Work out anew", "Neu ausrechnen")
        } else {
            Message::new("Undo changes by hand", "Handänderungen zurücknehmen")
        };
        self.edit(title, None, move |doc, outcome| {
            let mut change = Change::to(doc.constructions.plans());
            for construction in doc.constructions.iter().filter(|c| meant.contains(&c.id)) {
                let made = &construction.made;
                if keeps_handwork {
                    let units = construction.units_with((!whole).then_some(&elements));
                    change.anew.insert(construction.id, units);
                    continue;
                }
                if whole {
                    change.reset.extend(made.deleted.iter().cloned());
                }
                let parts = made.parts.iter();
                let parts = parts.filter(|(_, id)| whole || elements.contains(id));
                change.reset.extend(parts.map(|(key, _)| key.clone()));
            }
            rework(doc, change, &mut outcome.notes)
        })
    }

    /// What the window and the AI interface show.
    pub(crate) fn construction_views(&self) -> Vec<ConstructionView> {
        let numbers = &self.history.state().element_numbers;
        let plans = self.history.state().constructions.plans();
        let on_walls = storey_lap::on_walls(&plans);
        let rooms = self.rooms_for_heat(&plans);
        let all = self.history.state().constructions.iter();
        let shares = u_value::as_built(self.history.state(), None);
        all.map(|c| ConstructionView {
            id: c.id,
            name: c.name.clone(),
            kind: c.recipe.kind(),
            params: {
                let elements = self.as_shown(c);
                let mut params = c.recipe.view(&c.made.parts, &elements, numbers);
                u_value::add_to_view(
                    &c.recipe,
                    &self.materials,
                    rooms.as_ref(),
                    &shares,
                    &mut params,
                );
                sheathing::add_to_view(c, &mut params);
                storey_lap::add_to_view(&on_walls, &c.recipe, &mut params);
                // Also of one that is not taken apart, of which nothing else says so.
                let unsure = c.elements.iter().filter(|own| own.is_unsure);
                let unsure = unsure.flat_map(|own| &own.parts);
                let unsure = unsure.filter_map(|key| c.made.parts.get(key));
                let unsure: BTreeSet<u64> = unsure.map(|id| id.0).collect();
                if let Some(params) = params.as_object_mut().filter(|_| !unsure.is_empty()) {
                    params.insert("unsure".into(), json!(unsure));
                }
                params
            },
            elements: c.made.parts.values().map(|element| element.0).collect(),
        })
        .collect()
    }

    /// The elements of a construction as they are shown: without a weight where the density of something in them is not
    /// known.
    fn as_shown<'a>(&self, construction: &'a Construction) -> Cow<'a, [BuiltElement]> {
        let mut known: BTreeMap<String, bool> = BTreeMap::new();
        let mut is_unknown = |name: &str| {
            if let Some(is_known) = known.get(name) {
                return !is_known;
            }
            let is_known = self.materials.weigh(name).is_some();
            known.insert(name.to_owned(), is_known);
            !is_known
        };
        let weighty = construction.recipe.weighty().into_iter();
        let unknown = weighty.filter(|(.., names)| names.iter().any(|name| is_unknown(name)));
        let unknown: BTreeSet<u32> = unknown.map(|(unit, ..)| unit).collect();
        let model = &self.history.state().model;
        let mut elements = Cow::Borrowed(construction.elements.as_slice());
        for (index, own) in construction.elements.iter().enumerate() {
            let unit = construction.recipe.unit_of(&own.key);
            let mut parts = own.parts.iter().filter_map(|key| construction.part(key));
            let mut lacks = |id| {
                let part = model.element(id);
                part.is_some_and(|part| is_unknown(&part.attributes.material))
            };
            if (unit.is_some_and(|unit| unknown.contains(&unit)) || parts.any(&mut lacks))
                && let Some(own) = elements.to_mut().get_mut(index)
            {
                own.weight = f64::NAN;
            }
        }
        elements
    }
}
