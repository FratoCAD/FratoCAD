//! Handing on the attributes of one element to others. The rules are in `docs/specs/names.md`, "Handing attributes on".

use std::collections::BTreeSet;
use std::sync::Arc;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_timber::{Attributes, Element, ElementId, ModelError};

use crate::changing::{Keep, Measures, change_measures};
use crate::commands::{model_error, nothing_selected, refused};
use crate::doc::Doc;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{ELEMENTS, PRESET, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, _, args| session.inherit(args),
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

static SPECS: &[CommandSpec] = &[spec(
    "edit.inherit",
    t("inherit", "übernehmen"),
    t("Take over attributes", "Attribute übernehmen"),
    t(
        "Gives the chosen elements the attributes of another one: name, group, subgroup, material and colour, as far as it has them, or what `by` names.",
        "Gibt den gewählten Hölzern die Attribute eines anderen: Name, Gruppe, Untergruppe, Material und Farbe, soweit es sie hat, oder was in `by` steht.",
    ),
    CommandGroup::Edit,
    None,
    &[
        p(
            "from",
            "Element that has them",
            "Holz, das sie hat",
            ParamKind::Element,
            Fallback::Required,
        ),
        ELEMENTS,
        p(
            "by",
            "What is taken over (what it has of name, group, subgroup, material and colour)",
            "Übernommene Attribute (Name, Gruppe, Untergruppe, Material und Farbe, soweit vorhanden)",
            ParamKind::Choices(&KEYS),
            Fallback::Optional,
        ),
        PRESET,
    ],
)];

static KEYS: [Choice; 11] = [
    choice("name", "Name", "Name"),
    choice("group", "Group", "Gruppe"),
    choice("subgroup", "Subgroup", "Untergruppe"),
    choice("material", "Material", "Material"),
    choice("colour", "Colour", "Farbe"),
    choice("comment", "Comment", "Bemerkung"),
    choice("section", "Section", "Querschnitt"),
    choice(
        "role",
        "In lists, auxiliary or bought",
        "In Listen, Hilfsholz oder Kaufteil",
    ),
    choice("fields", "Own fields", "Eigene Felder"),
    choice("oversize", "Oversize of its own", "Eigenes Übermaß"),
    choice(
        "sheathing",
        "Fastening of a sheet",
        "Befestigung einer Platte",
    ),
];

/// What goes along if nobody says what.
fn usual(of: &Attributes) -> Vec<&'static str> {
    let texts = [
        ("name", !of.name.is_empty()),
        ("group", !of.group.is_empty()),
        ("subgroup", !of.subgroup.is_empty()),
        ("material", !of.material.is_empty()),
        ("colour", of.colour.is_some()),
    ];
    let has = texts.into_iter().filter(|(_, has)| *has);
    has.map(|(key, _)| key).collect()
}

/// Makes the element like its model in these respects.
fn take_over(own: &mut Element, model: &Element, is_bought: bool, by: &[&str]) {
    let (to, from) = (&mut own.attributes, &model.attributes);
    for key in by {
        match *key {
            "name" => to.name.clone_from(&from.name),
            "group" => to.group.clone_from(&from.group),
            "subgroup" => to.subgroup.clone_from(&from.subgroup),
            "material" => to.material.clone_from(&from.material),
            "colour" => to.colour = from.colour,
            "comment" => to.comment.clone_from(&from.comment),
            "fields" => to.user.clone_from(&from.user),
            _ => {}
        }
    }
    let is_other = own.role != model.role || own.is_bought != is_bought;
    if by.contains(&"role") && is_other {
        own.role = model.role;
        own.is_bought = is_bought;
        own.is_role_given = true;
    }
}

impl Session {
    fn inherit(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let from = need(args.element("from"), "from")?;
        let chosen = need(args.elements("elements"), "elements")?;
        let ids: BTreeSet<ElementId> = chosen.iter().copied().filter(|id| *id != from).collect();
        if ids.is_empty() {
            return Err(refused(
                format!("Choose the elements that are to become like {from}."),
                format!("Wähle die Hölzer, die wie {from} werden sollen."),
            ));
        }
        let ids: Vec<ElementId> = ids.into_iter().collect();
        let doc = self.history.state();
        let model = doc.model.element(from).cloned();
        let model = model.ok_or_else(|| model_error(ModelError::UnknownElement(from)))?;
        let by =
            (args.choices("by").map(<[&str]>::to_vec)).unwrap_or_else(|| usual(&model.attributes));
        if by.is_empty() {
            return Err(refused(
                format!("{from} has no name, group, material or colour to take over."),
                format!("{from} hat weder Name noch Gruppe, Material oder Farbe zum Übernehmen."),
            ));
        }
        let section = by.contains(&"section").then(|| {
            Measures::section_of(&model.kind).ok_or_else(|| {
                bad(
                    "from",
                    format!("the shape of {from} was made in another program, it has no section"),
                    format!("Die Form von {from} stammt aus einem anderen Programm, es hat keinen Querschnitt"),
                )
            })
        });
        let section = section.transpose()?;
        let is_bought = doc.bought().contains(&from);
        let before = self.history.snapshot();
        let name = Message::new("Take over attributes", "Attribute übernehmen");
        let mut outcome = self.edit(name, None, move |doc: &mut Doc, outcome| {
            let has_other = |section: &Measures| {
                let mut own = ids.iter().filter_map(|id| doc.model.element(*id));
                own.any(|own| section.applied(&own.kind).as_ref() != Some(&own.kind))
            };
            if let Some(section) = section.as_ref().filter(|section| has_other(section)) {
                change_measures(doc, &ids, section, Keep::Named("axis"), outcome)?;
            }
            for id in &ids {
                let mut own = (doc.model.element(*id).cloned())
                    .ok_or_else(|| model_error(ModelError::UnknownElement(*id)))?;
                take_over(&mut own, &model, is_bought, &by);
                doc.model.replace_element(*id, own).map_err(model_error)?;
            }
            if by.contains(&"oversize") {
                doc.names.hand_on_oversize(from, &ids)?;
            }
            if by.contains(&"sheathing") {
                doc.hand_on_fixing(from, &ids)?;
            }
            Ok(())
        })?;
        if Arc::ptr_eq(&before, &self.history.snapshot()) && outcome.notes.is_empty() {
            outcome.notes.push(Message::new(
                format!("Nothing changed: they are like {from} already."),
                format!("Nichts geändert: Sie sind schon wie {from}."),
            ));
        }
        Ok(outcome)
    }
}
