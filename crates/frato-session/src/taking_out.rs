//! Taking parts out of a drawing: what was chosen becomes a small drawing of its own, for the clipboard and for
//! the catalogue. `bringing_in.rs` is the way back. Specification: `docs/specs/catalogue.md`, section 1.

use std::collections::BTreeSet;

use frato_command::{CommandError, Message, plural};
use frato_geom::DVec3;
use frato_materials::{Material, Materials};
use frato_timber::ElementId;
use serde_json::Value;

use crate::commands::nothing_selected;
use crate::constructions::leave_only;
use crate::detail_groups::DetailGroups;
use crate::detail_use::{roofs_with, walls_with};
use crate::doc::{Doc, PartData};
use crate::modelling::counted;

/// Most joints that a remark names by their numbers.
const MOST_NAMED: usize = 10;

/// A drawing of these elements and all that belongs to them. `materials` are the rows that a file of the drawing
/// would have.
pub(crate) fn take_out(
    doc: &Doc,
    elements: &BTreeSet<ElementId>,
    materials: &Materials,
    part: PartData,
    notes: &mut Vec<Message>,
) -> Result<Doc, CommandError> {
    if elements.is_empty() {
        return Err(nothing_selected());
    }
    let mut out = Doc {
        model: doc.model.clone(),
        assemblies: doc.assemblies.clone(),
        names: doc.names.clone(),
        constructions: doc.constructions.clone(),
        building: doc.building.clone(),
        element_screws: doc.element_screws.clone(),
        details: doc.details.clone(),
        fixings: doc.fixings.clone(),
        part,
        ..Doc::default()
    };
    // With everything the parts stay as they are, and a roof without timbers goes along.
    if doc.model.elements().any(|(id, _)| !elements.contains(&id)) {
        say_left_joints(doc, elements, notes);
        out.assemblies.keep_whole(elements);
        leave_only(&mut out, elements, notes)?;
        // What stayed behind is still in the drawing, so nothing of it is told as lost.
        out.keep_fixings(doc, &mut Vec::new())?;
    }
    let all: BTreeSet<ElementId> = out.model.elements().map(|(id, _)| id).collect();
    out.assemblies.keep_whole(&all);
    let parts = out.model.elements();
    out.names
        .keep_for(parts.map(|(id, element)| (id, &element.attributes)));
    let plans = out.constructions.plans();
    let groups = std::mem::take(&mut out.details.groups).into_iter();
    out.details = DetailGroups {
        groups: groups
            .filter(|group| {
                let own = [walls_with(&plans, group), roofs_with(&plans, group)];
                own.iter().any(|own| !own.all.is_empty())
            })
            .collect(),
        chosen: None,
    };
    out.materials = travelling(&out, materials, true, false).map_err(CommandError::Refused)?;
    out.prune();
    out.settle_marks(doc)?;
    out.element_screws.prune(&out.model, &out.constructions);
    Ok(out)
}

/// Resolve before flattening the layers. In particular a selection need not carry the
/// other parts' rows, even when the drawing itself has reached the row limit.
pub(crate) fn travelling(
    doc: &Doc,
    table: &Materials,
    selected: bool,
    template: bool,
) -> Result<Vec<Material>, Message> {
    use frato_materials::Layer;
    let names = material_names(doc);
    let used: BTreeSet<_> = names
        .iter()
        .filter_map(|name| table.find(name))
        .map(|(row, layer)| (layer, row.name.to_lowercase()))
        .collect();
    let mut rows = if selected {
        Vec::new()
    } else {
        doc.materials.clone()
    };
    if template {
        for row in &mut rows {
            row.price = None;
        }
    }
    for (row, layer) in table.rows(false) {
        if !selected && layer == Layer::Drawing {
            continue;
        }
        if !used.contains(&(layer, row.name.to_lowercase())) {
            continue;
        }
        let mut copy = row.clone();
        // In one layer the last alias wins. Do not copy a lower layer's
        // competing alias over the one that actually supplied the timber.
        copy.aliases.retain(|alias| {
            alias.contains('*')
                || table
                    .find_exact(alias)
                    .is_some_and(|(winner, _)| std::ptr::eq(winner, row))
        });
        if template || layer != Layer::Drawing {
            copy.price = None;
        }
        rows.push(copy);
    }
    if rows.len() > frato_materials::MAX_ROWS {
        return Err(Message::new(
            "More than 1,000 materials would have to travel with the drawing.",
            "Die Zeichnung müsste mehr als 1.000 Materialien mitnehmen.",
        ));
    }
    // Word and pattern precedence cannot always be expressed in one layer.
    // Check the actual names against what a reader without the sources gets.
    let away = Materials::new(&rows, &[]);
    for name in names {
        let same = match (table.find(&name), away.find(&name)) {
            (None, None) => true,
            (Some((before, layer)), Some((after, _))) => {
                let mut expected = before.clone();
                expected.aliases.clone_from(&after.aliases);
                if layer != Layer::Own && (template || layer != Layer::Drawing) {
                    expected.price = None;
                }
                expected.says_the_same(after)
            }
            _ => false,
        };
        if !same {
            return Err(Message::new(
                format!(
                    "The file would give “{name}” a different material. Give “{name}” its own material row before saving."
                ),
                format!(
                    "In der Datei hätte „{name}“ ein anderes Material. Lege vor dem Speichern eine eigene Materialzeile für „{name}“ an."
                ),
            ));
        }
    }
    Ok(rows)
}

/// Every material that a part has or a layer of a construction, also one that makes no parts.
pub(crate) fn material_names(doc: &Doc) -> BTreeSet<String> {
    fn collect(value: &Value, is_material: bool, names: &mut BTreeSet<String>) {
        match value {
            Value::String(name) if is_material && !name.trim().is_empty() => {
                names.insert(name.trim().to_owned());
            }
            Value::Array(list) => list.iter().for_each(|own| collect(own, is_material, names)),
            Value::Object(map) => map.iter().for_each(|(key, own)| {
                collect(own, is_material || key.contains("material"), names)
            }),
            _ => {}
        }
    }
    let parts = doc.model.elements();
    let parts = parts.map(|(_, element)| element.attributes.material.trim());
    let parts = parts.filter(|name| !name.is_empty());
    let mut names: BTreeSet<String> = parts.map(str::to_owned).collect();
    for construction in doc.constructions.iter() {
        if let Ok(recipe) = serde_json::to_value(&construction.recipe) {
            collect(&recipe, false, &mut names);
        }
    }
    names
}

/// Names the joints that cannot go along because one of their timbers does not.
fn say_left_joints(doc: &Doc, elements: &BTreeSet<ElementId>, notes: &mut Vec<Message>) {
    let left = doc.model.joints().filter(|joint| {
        let mut own = joint.elements().into_iter();
        own.any(|id| elements.contains(&id)) && doc.model.joint_among(joint, elements).is_none()
    });
    let left: Vec<_> = left.map(|joint| joint.id).collect();
    let (n, en, de) = counted(&doc.model, left.iter());
    if n == 0 {
        return;
    }
    let mut numbers: Vec<String> = left
        .iter()
        .take(MOST_NAMED)
        .map(ToString::to_string)
        .collect();
    if n > MOST_NAMED {
        numbers.push("…".to_owned());
    }
    let numbers = numbers.join(", ");
    notes.push(Message::new(
        format!(
            "{n} {} behind, because not all of {} timbers were chosen: {en} ({numbers}).",
            plural(n, "joint stays", "joints stay"),
            plural(n, "its", "their")
        ),
        format!(
            "{n} {} zurück, weil nicht alle {} Hölzer gewählt waren: {de} ({numbers}).",
            plural(n, "Verbindung bleibt", "Verbindungen bleiben"),
            plural(n, "ihrer", "ihrer")
        ),
    ));
}

/// The point by which the drawing is held: its own, else the lowest corner of the box around all that is in it.
pub(crate) fn base_of(doc: &Doc) -> DVec3 {
    let lowest = || {
        let boxes = doc.model.elements().filter_map(|(_, own)| own.bounds());
        let outlines = doc.constructions.iter().flat_map(|own| &own.outlines);
        let points = boxes.map(|own| own.min).chain(outlines.flatten().copied());
        points.reduce(DVec3::min)
    };
    doc.part.base.or_else(lowest).unwrap_or_default()
}
