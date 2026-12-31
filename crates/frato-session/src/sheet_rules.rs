//! The rules of fastening that single sheets have, before that of their layer, and what becomes of rules
//! when walls, floors and roofs change. Specification: `docs/specs/sheathing-fasteners.md`, sections 2 and 3.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{CommandError, Language, Message, plural};
use frato_timber::{ElementId, Kind};
use frato_wall::{Fixing, Layer, LayerRole};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::commands::refused;
use crate::constructions::Constructions;
use crate::detail_groups::Group;
use crate::doc::{Doc, listed};
use crate::layer_slots::Slot;
use crate::sheathing::{both, fixing_text, plain};
use crate::specs::t;
use crate::wall_layers::{side_of, successors};

/// Most sheets with a rule of their own.
const MAX_SHEETS: usize = 100_000;
/// So many sheets are named in a remark.
const NAMED: usize = 5;

/// `None` for a sheet that is not fastened whatever its layer says.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SheetRules(BTreeMap<ElementId, Option<Fixing>>);

#[derive(Serialize, Deserialize)]
struct Stored {
    sheet: ElementId,
    rule: Option<Fixing>,
}

impl SheetRules {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What the sheet says itself; the inner `None` says that it is not fastened.
    pub fn get(&self, sheet: ElementId) -> Option<Option<&Fixing>> {
        self.0.get(&sheet).map(Option::as_ref)
    }

    pub fn iter(&self) -> impl Iterator<Item = (ElementId, Option<&Fixing>)> {
        self.0.iter().map(|(id, rule)| (*id, rule.as_ref()))
    }

    pub fn set(&mut self, sheet: ElementId, rule: Option<Fixing>) -> Result<(), CommandError> {
        self.0.insert(sheet, rule);
        if self.0.len() > MAX_SHEETS {
            return Err(refused(
                format!("At most {MAX_SHEETS} sheets can have a fastening of their own."),
                format!("Höchstens {MAX_SHEETS} Platten können eine eigene Befestigung haben."),
            ));
        }
        Ok(())
    }

    pub fn forget(&mut self, sheet: ElementId) {
        self.0.remove(&sheet);
    }

    pub fn prune(&mut self, exists: impl Fn(ElementId) -> bool) {
        self.0.retain(|id, _| exists(*id));
    }

    /// Null without any, so that such a drawing is written as before.
    pub fn to_file(&self) -> Value {
        let stored = self.iter().map(|(sheet, rule)| Stored {
            sheet,
            rule: rule.cloned(),
        });
        listed(stored.collect::<Vec<_>>().iter())
    }

    /// Those for sheets of the drawing, and how many were left out because no such fastener can be.
    pub fn from_file(value: &Value, is_sheet: impl Fn(ElementId) -> bool) -> (Self, usize) {
        let (mut own, mut lost) = (Self::default(), 0);
        for entry in value.as_array().into_iter().flatten().take(MAX_SHEETS) {
            let stored = Stored::deserialize(entry).ok();
            let stored = stored.filter(|own| is_sound(own.rule.as_ref()));
            match stored {
                Some(stored) if is_sheet(stored.sheet) => {
                    own.0.insert(stored.sheet, stored.rule);
                }
                Some(_) => {}
                None => lost += 1,
            }
        }
        (own, lost)
    }
}

fn is_sound(rule: Option<&Fixing>) -> bool {
    rule.is_none_or(|rule| rule.check().is_ok())
}

/// Takes rules of a file away that no fastener can have, or that stand at a layer without sheets.
fn clear_unsound<'a>(layers: impl IntoIterator<Item = &'a mut Layer>) -> usize {
    let mut lost = 0;
    for layer in layers {
        let is_fit = layer.role == LayerRole::Panel && is_sound(layer.fixing.as_ref());
        if layer.fixing.is_some() && !is_fit {
            layer.fixing = None;
            lost += 1;
        }
    }
    lost
}

/// The same for groups of details.
pub(crate) fn clear_groups(groups: &mut [Group]) -> usize {
    let own = groups.iter_mut().map(|group| {
        let layers = group.layers.iter_mut().chain(&mut group.inner_layers);
        clear_unsound(layers)
    });
    own.sum()
}

/// Says that so many rules of a file were left out.
pub(crate) fn unusable(lost: usize) -> Option<Message> {
    (lost > 0).then(|| {
        Message::new(
            format!(
                "{lost} {} for the fastening of sheets could not be used and {} left out.",
                plural(lost, "rule", "rules"),
                plural(lost, "was", "were")
            ),
            format!(
                "{lost} {} für die Befestigung von Platten {} unbrauchbar und {} weggelassen.",
                plural(lost, "Regel", "Regeln"),
                plural(lost, "war", "waren"),
                plural(lost, "wurde", "wurden")
            ),
        )
    })
}

impl Constructions {
    /// The rule of the layer of each sheet that a recipe made, whether it is in force or not.
    pub fn layer_rules(&self) -> HashMap<ElementId, &Fixing> {
        let mut rules = HashMap::new();
        for construction in self.iter() {
            let recipe = &construction.recipe;
            let mut layers = recipe.build_ups().into_iter().flat_map(|own| own.2);
            if layers.all(|layer| layer.fixing.is_none()) {
                continue;
            }
            for (key, element) in construction.part_keys() {
                let layer = recipe.layer_at(key).and_then(|at| recipe.layer(at));
                if let Some(rule) = layer.and_then(|layer| layer.fixing.as_ref()) {
                    rules.insert(element, rule);
                }
            }
        }
        rules
    }

    pub fn has_rules(&self) -> bool {
        let layers = self.iter().flat_map(|own| own.recipe.build_ups());
        layers
            .flat_map(|(_, _, layers)| layers)
            .any(|layer| layer.fixing.is_some())
    }
}

/// Whether a group of details brings a rule.
pub(crate) fn has_rule(group: &Group) -> bool {
    let mut layers = group.layers.iter().chain(&group.inner_layers);
    layers.any(|layer| layer.fixing.is_some())
}

impl Doc {
    /// Whether anything in the drawing says how sheets are fastened.
    pub fn has_fixings(&self) -> bool {
        !self.fixings.is_empty()
            || self.constructions.has_rules()
            || self.details.groups.iter().any(has_rule)
    }

    /// Leaves out what a file says and no fastener can be.
    pub fn check_fixings(&mut self, value: &Value) -> Option<Message> {
        let model = &self.model;
        let is_sheet = |id| {
            let element = model.element(id);
            element.is_some_and(|own| matches!(own.kind, Kind::Panel { .. }))
        };
        let (own, mut lost) = SheetRules::from_file(value, is_sheet);
        self.fixings = own;
        lost += self.constructions.clear_rules(|recipe| {
            let layers = recipe.build_ups_mut().into_iter();
            clear_unsound(layers.flat_map(|(_, _, layers)| layers))
        });
        lost += clear_groups(&mut self.details.groups);
        unusable(lost)
    }

    /// Copies of sheets are fastened as those they were made from, which are in `from` or in this drawing. A sheet of
    /// a new wall follows its layer.
    pub fn copy_fixings(
        &mut self,
        from: Option<&Self>,
        copies: impl IntoIterator<Item = (ElementId, ElementId)>,
    ) -> Result<(), CommandError> {
        let source = from.unwrap_or(self);
        if !source.has_fixings() {
            return Ok(());
        }
        let by_layer = source.constructions.layer_rules();
        let owned = self.constructions.owners();
        let mut new = Vec::new();
        for (from, copy) in copies {
            let own = source.fixings.get(from).map(Option::<&Fixing>::cloned);
            let of_layer = || {
                let rule = by_layer.get(&from).filter(|_| !owned.contains_key(&copy));
                rule.map(|rule| Some((*rule).clone()))
            };
            new.extend(own.or_else(of_layer).map(|rule| (copy, rule)));
        }
        for (copy, rule) in new {
            self.fixings.set(copy, rule)?;
        }
        Ok(())
    }

    /// Fastens sheets as another one is. One that its layer fastens so already needs no rule of its own.
    pub fn hand_on_fixing(
        &mut self,
        from: ElementId,
        to: &[ElementId],
    ) -> Result<(), CommandError> {
        let by_layer = self.constructions.layer_rules();
        let rule = |id: ElementId| {
            let layer = by_layer.get(&id).copied();
            self.fixings.get(id).unwrap_or(layer).cloned()
        };
        let wanted = rule(from);
        let is_sheet = |id: &ElementId| {
            let own = self.model.element(*id);
            own.is_some_and(|own| matches!(own.kind, Kind::Panel { .. }))
        };
        let new: Vec<(ElementId, bool)> = to
            .iter()
            .filter(|id| is_sheet(id))
            .map(|id| (*id, by_layer.get(id).copied() == wanted.as_ref()))
            .collect();
        for (id, is_usual) in new {
            if is_usual {
                self.fixings.forget(id);
            } else {
                self.fixings.set(id, wanted.clone())?;
            }
        }
        Ok(())
    }

    /// Lets sheets that no longer belong to a layer keep its rule as their own, and says which rules went.
    pub fn keep_fixings(
        &mut self,
        before: &Self,
        notes: &mut Vec<Message>,
    ) -> Result<(), CommandError> {
        if before.fixings.is_empty() && !before.constructions.has_rules() {
            return Ok(());
        }
        let owned = self.constructions.owners();
        let rules = before.constructions.layer_rules();
        let freed = rules.into_iter().filter(|(id, _)| {
            let is_there = self.model.element(*id).is_some();
            is_there && !owned.contains_key(id) && self.fixings.get(*id).is_none()
        });
        let freed: BTreeMap<ElementId, Fixing> =
            freed.map(|(id, rule)| (id, rule.clone())).collect();
        for (id, rule) in freed {
            self.fixings.set(id, Some(rule))?;
        }
        notes.extend(lost_sheets(before, self));
        notes.extend(changed_layers(before, self));
        Ok(())
    }
}

/// Names the sheets with a rule of their own that a change of their wall took away. Who deletes one knows it.
fn lost_sheets(before: &Doc, after: &Doc) -> Option<Message> {
    let gone = before.fixings.iter().map(|(id, _)| id);
    let gone: BTreeSet<ElementId> = gone
        .filter(|id| after.model.element(*id).is_none())
        .collect();
    if gone.is_empty() {
        return None;
    }
    let mut names = Vec::new();
    for old in before.constructions.iter() {
        let new = after.constructions.iter().find(|own| own.id == old.id);
        for (key, id) in old.part_keys().filter(|(_, id)| gone.contains(id)) {
            if new.is_some_and(|new| !new.lacks_part(key)) {
                names.push(before.model.called(id));
            }
        }
    }
    let n = names.len();
    if n == 0 {
        return None;
    }
    names.truncate(NAMED);
    let names = names.join(", ");
    let (more_en, more_de) = match n.saturating_sub(NAMED) {
        0 => (String::new(), String::new()),
        more => (format!(" and {more} more"), format!(" und {more} weitere")),
    };
    Some(Message::new(
        format!(
            "Not there any more, and with {} the fastening of {} own: {names}{more_en}.",
            plural(n, "it", "them"),
            plural(n, "its", "their")
        ),
        format!(
            "Nicht mehr da und damit auch {} eigene Befestigung: {names}{more_de}.",
            plural(n, "ihre", "deren")
        ),
    ))
}

/// The layers of a wall, floor or roof, by its kind, number and build-up.
type LayersOf<'a> = BTreeMap<(&'static str, u32, Slot), &'a [Layer]>;

fn layers_of(constructions: &Constructions) -> LayersOf<'_> {
    let own = constructions.iter().flat_map(|own| {
        let kind = own.recipe.kind();
        let all = own.recipe.build_ups().into_iter();
        all.map(move |(unit, slot, layers)| ((kind, unit, slot), layers))
    });
    own.collect()
}

/// `OSB 15 inside`: a layer as a note calls it.
fn layer_called(layers: &[Layer], index: usize, slot: Slot) -> Message {
    let side = match (slot, side_of(layers, index)) {
        (Slot::Above, _) => t(" above", " oben"),
        (Slot::Below, _) => t(" below", " unten"),
        (_, Ordering::Less) => t(" inside", " innen"),
        (_, Ordering::Greater) => t(" outside", " außen"),
        _ => t("", ""),
    };
    both(|language| {
        let layer = layers.get(index);
        let name = layer.map(|own| format!("{} {}", own.material, plain(own.thickness, language)));
        let name = name.unwrap_or_default();
        format!("{}{}", name.trim(), side.get(language))
    })
}

/// Says which rules hold sheets of another thickness now, and which are gone and why, after a build-up was changed.
fn changed_layers(before: &Doc, after: &Doc) -> Vec<Message> {
    let now = layers_of(&after.constructions);
    // Several walls that were changed alike are told together.
    let mut said: Vec<([Message; 2], Vec<Message>)> = Vec::new();
    for (at, old) in layers_of(&before.constructions) {
        // A rule that somebody took off leaves its layer behind.
        let Some(new) = now.get(&at) else { continue };
        for (place, next) in successors(old, new).into_iter().enumerate() {
            let Some((layer, rule)) = old
                .get(place)
                .and_then(|own| Some((own, own.fixing.as_ref()?)))
            else {
                continue;
            };
            let was = layer_called(old, place, at.2);
            let text = match next.and_then(|index| Some((index, new.get(index)?))) {
                Some((index, own)) => {
                    let is_as_thick = (own.thickness - layer.thickness).abs() < 0.01;
                    if is_as_thick || own.fixing.as_ref() != Some(rule) {
                        continue;
                    }
                    let own = layer_called(new, index, at.2);
                    [
                        Message::new(
                            format!("The fastening of {} now holds {}", was.en, own.en),
                            format!("Die Befestigung von {} gilt jetzt für {}", was.de, own.de),
                        ),
                        Message::new(
                            "as the new build-up has no sheets of the old thickness there",
                            "weil der neue Aufbau dort keine Platten der alten Dicke hat",
                        ),
                    ]
                }
                None => {
                    let rule = both(|language| fixing_text(rule, language));
                    [
                        Message::new(
                            format!("The fastening went with its layer {} ({})", was.en, rule.en),
                            format!(
                                "Die Befestigung entfiel mit ihrer Schicht {} ({})",
                                was.de, rule.de
                            ),
                        ),
                        why_gone(old, place, new, at.2),
                    ]
                }
            };
            let unit = after.constructions.iter();
            let unit = unit.filter(|own| own.recipe.kind() == at.0);
            let mut unit = unit.filter(|own| own.recipe.units().contains(&at.1));
            let unit = unit.next().map(|own| own.recipe.unit_name(at.1));
            let units = unit.unwrap_or_else(|| Message::new("", ""));
            match said.iter_mut().find(|own| own.0 == text) {
                Some(own) => own.1.push(units),
                None => said.push((text, vec![units])),
            }
        }
    }
    let told = said.into_iter().map(|([what, why], units)| {
        both(|language| {
            let mut names: Vec<&str> = units.iter().map(|own| own.get(language)).collect();
            names.dedup();
            let more = match names.len().saturating_sub(NAMED) {
                0 => String::new(),
                more => match language {
                    Language::English => format!(" and {more} more"),
                    Language::German => format!(" und {more} weitere"),
                },
            };
            names.truncate(NAMED);
            let (what, why) = (what.get(language), why.get(language));
            format!("{}{more}: {what}, {why}.", names.join(", "))
        })
    });
    told.collect()
}

/// Why no layer of the new build-up takes the rule of this one.
fn why_gone(old: &[Layer], place: usize, new: &[Layer], slot: Slot) -> Message {
    let side = side_of(old, place);
    let material = old.get(place).map(|own| own.material.as_str());
    let sheets = new.iter().enumerate();
    let sheets = sheets.filter(|(_, own)| own.role == LayerRole::Panel);
    let find = |is_alike: bool, is_here: bool| {
        let mut all = sheets.clone();
        let own = all.find(|(index, own)| {
            (Some(own.material.as_str()) == material) == is_alike
                && (side_of(new, *index) == side) == is_here
        });
        own.map(|(index, _)| layer_called(new, index, slot))
    };
    if let Some(own) = find(true, true) {
        return Message::new(
            format!("as only {} is left of this material there", own.en),
            format!("weil dort aus diesem Material nur {} übrig ist", own.de),
        );
    }
    if let Some(own) = find(true, false) {
        return Message::new(
            format!("as {} lies on the other side of the studs", own.en),
            format!("weil {} auf der anderen Seite der Ständer liegt", own.de),
        );
    }
    if let Some(own) = find(false, true) {
        return Message::new(
            format!("as {} there is of another material", own.en),
            format!("weil {} dort aus einem anderen Material ist", own.de),
        );
    }
    Message::new(
        "as the new build-up has no sheets there",
        "weil der neue Aufbau dort keine Platten hat",
    )
}
