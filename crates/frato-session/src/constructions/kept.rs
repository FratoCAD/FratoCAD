//! What the document keeps of a construction: its values and which element each part became.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use frato_command::{CommandError, Message};
use frato_geom::DVec3;
use frato_timber::{Element, ElementId, JointId, Model};
use frato_wall::Fixing;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{MAX_CONSTRUCTIONS, MAX_UNITS};
use crate::element_numbers::ElementNumbers;
use crate::elements::{BuiltElement, PieceOf};
use crate::former::{self, Former, beginning};
use crate::former_elements::{self, KnownElements};
use crate::layer_slots::LayerAt;
use crate::named::AllNamed;
use crate::recipe::{Built, Planned, Plans, Recipe};
use crate::screw_wants::Want;
use crate::stair_plan::{around_wedge, is_wedge};
use crate::wall_plan::WallPlan;

/// Most parts and joints that are worked out while a file is read; what is beyond them comes in as plain
/// parts.
const MAX_PARTS_READ: usize = 240_000;
/// What a construction that cannot be worked out counts towards that.
const COST_OF_FAILURE: usize = 10_000;
/// What a surface of a roof counts, which takes time even without timbers.
const COST_OF_OUTLINE: usize = 10;
/// Longest name of a construction and longest key of a part, in characters.
const MAX_NAME: usize = 200;
/// The entry of a construction in a file that says what of it was changed by hand.
const BY_HAND: &str = "by_hand";
/// Pieces of a timber that lie apart by no more than this lie as the saw left them (mm).
const SAME_PLACE: f64 = 0.01;
/// The same of their directions.
const SAME_DIRECTION: f64 = 1e-9;
/// Most entries of a file that are looked at.
const MOST_READ: usize = 10_000;

/// Which element each part became, and which joint each joint.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Made {
    pub parts: BTreeMap<String, ElementId>,
    /// Parts that the user deleted and that must not come back.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) deleted: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub joints: BTreeMap<String, JointId>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) deleted_joints: BTreeSet<String>,
    /// Joints that were changed by hand and stayed when the recipe had none there any more.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) freed_joints: BTreeMap<String, JointId>,
}

impl Made {
    /// What of this has a key that fits.
    pub(super) fn only(&self, fits: impl Fn(&str) -> bool) -> Self {
        fn some<T: Copy>(
            map: &BTreeMap<String, T>,
            fits: &impl Fn(&str) -> bool,
        ) -> BTreeMap<String, T> {
            let own = map.iter().filter(|(key, _)| fits(key));
            own.map(|(key, value)| (key.clone(), *value)).collect()
        }
        let keys = |set: &BTreeSet<String>| set.iter().filter(|key| fits(key)).cloned().collect();
        Self {
            parts: some(&self.parts, &fits),
            deleted: keys(&self.deleted),
            joints: some(&self.joints, &fits),
            deleted_joints: keys(&self.deleted_joints),
            freed_joints: some(&self.freed_joints, &fits),
        }
    }

    /// Gives the parts of layers that moved in their list the keys they have now.
    pub(super) fn follow_layers(&mut self, moved: &HashMap<String, Option<String>>) {
        fn values<T>(map: &mut BTreeMap<String, T>, moved: &HashMap<String, Option<String>>) {
            let old = std::mem::take(map).into_iter();
            map.extend(old.map(|(key, value)| (in_new_layer(&key, moved), value)));
        }
        values(&mut self.parts, moved);
        values(&mut self.joints, moved);
        values(&mut self.freed_joints, moved);
        for keys in [&mut self.deleted, &mut self.deleted_joints] {
            *keys = keys.iter().map(|key| in_new_layer(key, moved)).collect();
        }
    }

    /// Whether a part with this key is there, or was and is not to come back.
    pub fn has_part(&self, key: &str) -> bool {
        self.parts.contains_key(key) || self.deleted.contains(key)
    }

    /// The same of a joint.
    pub fn has_joint(&self, key: &str) -> bool {
        self.joints.contains_key(key) || self.deleted_joints.contains(key)
    }

    /// Whether somebody took out the part with this key.
    pub fn lacks_part(&self, key: &str) -> bool {
        self.deleted.contains(key)
    }

    /// The same of a joint, or of what it is made for.
    pub fn lacks_joint(&self, key: &str) -> bool {
        self.deleted_joints.contains(key) || self.lacks_reason(key, None)
    }

    /// The parts for whose sake a joint is there although it does not name them.
    pub(super) fn made_for(&self, joint: &str) -> Vec<String> {
        let Some(([riser, below, above, exit], _)) = around_wedge(joint) else {
            return Vec::new();
        };
        let above = if self.has_part(&above) { above } else { exit };
        let mut parts = vec![riser, below, above];
        parts.retain(|part| self.has_part(part));
        parts
    }

    /// Whether one of these parts is gone, or its housing in the timber that the joint names.
    pub(super) fn lacks_reason(&self, joint: &str, model: Option<&Model>) -> bool {
        // A free bolt can lose one layer. A roof bolt needs both boards and the rafter.
        if joint.contains("/tie/") && joint.contains("/bolt/") {
            return model
                .and_then(|m| m.joint(*self.joints.get(joint)?))
                .is_some_and(|j| j.params.elements().len() != 3);
        }
        let Some((_, host)) = around_wedge(joint) else {
            return false;
        };
        let is_gone = |part: &String| {
            let own = self.parts.get(part);
            own.is_none_or(|id| model.is_some_and(|model| model.element(*id).is_none()))
        };
        let is_free = |part: &String| {
            let housing = format!("{part}/{host}");
            let own = self.joints.get(&housing);
            self.deleted_joints.contains(&housing)
                || own.is_some_and(|id| model.is_some_and(|model| model.joint(*id).is_none()))
        };
        let mut parts = self.made_for(joint).into_iter();
        parts.any(|part| is_gone(&part) || is_free(&part))
    }

    fn is_whole(&self, model: &Model) -> bool {
        self.parts.values().all(|id| model.element(*id).is_some())
            && self.joints.values().all(|id| model.joint(*id).is_some())
    }

    /// Whether this joint, which the recipe made for the parts with these keys, has lost some of them by hand and goes on in
    /// the others. One for which there are new parts now is another matter.
    pub(super) fn is_reduced(&self, model: &Model, id: JointId, wanted: &[String]) -> bool {
        if wanted.iter().all(|key| self.parts.contains_key(key)) {
            return false;
        }
        let joint = model.joint(id);
        joint.is_some_and(|joint| {
            let left = joint.params.elements();
            let is_own = |id: &ElementId| self.parts.values().any(|own| own == id);
            left.len() < wanted.len() && left.iter().all(is_own)
        })
    }

    /// Remembers what is gone as deleted. A joint that does not name what it is made for goes with it here.
    pub(super) fn prune(&mut self, model: &mut Model) {
        for (key, id) in &self.joints {
            if self.lacks_reason(key, Some(model)) {
                // It may be gone already.
                model.remove_joint(*id).ok();
            }
        }
        let deleted = &mut self.deleted;
        self.parts.retain(|key, id| {
            let there = model.element(*id).is_some();
            if !there {
                deleted.insert(key.clone());
            }
            there
        });
        self.freed_joints.retain(|_, id| model.joint(*id).is_some());
        let deleted = &mut self.deleted_joints;
        self.joints.retain(|key, id| {
            let there = model.joint(*id).is_some();
            if !there {
                deleted.insert(key.clone());
            }
            there
        });
    }

    pub(super) fn append(&mut self, more: Self) {
        self.parts.extend(more.parts);
        self.deleted.extend(more.deleted);
        self.joints.extend(more.joints);
        self.deleted_joints.extend(more.deleted_joints);
        self.freed_joints.extend(more.freed_joints);
    }
}

/// The pieces that were sawn off timbers, for [`Constructions::hand_on`].
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Sawn {
    /// By each piece but the first, which keeps the number of the timber.
    pieces: BTreeMap<ElementId, Piece>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    /// The number of the timber as it was before the first cut.
    line: ElementId,
    /// From the end of the piece before it to its own start: the kerf, or less than nothing where the blanks of a
    /// slanting cut lie side by side.
    gap: f64,
}

impl Sawn {
    /// Remembers what a saw made of one timber, its pieces from the start on.
    pub fn note(&mut self, model: &Model, pieces: &[ElementId]) {
        let Some(line) = pieces.first().map(|id| self.line_of(*id)) else {
            return;
        };
        for (first, second) in pieces.iter().zip(pieces.iter().skip(1)) {
            if let Some((a, b)) = model.element(*first).zip(model.element(*second)) {
                let gap = a.frame.point_to_local(b.frame.origin()).x - a.length();
                self.pieces.insert(*second, Piece { line, gap });
            }
        }
    }

    pub fn prune(&mut self, model: &Model) {
        self.pieces.retain(|id, _| model.element(*id).is_some());
    }

    fn line_of(&self, id: ElementId) -> ElementId {
        self.pieces.get(&id).map_or(id, |piece| piece.line)
    }

    /// The pieces by the timber that they come from.
    fn lines(&self) -> HashMap<ElementId, Vec<(ElementId, f64)>> {
        let mut lines: HashMap<_, Vec<_>> = HashMap::new();
        for (id, piece) in &self.pieces {
            lines.entry(piece.line).or_default().push((*id, piece.gap));
        }
        lines
    }
}

/// Whether the second timber goes on where the first ends, as the saw left them, and is called the same.
fn goes_on(first: &Element, second: &Element, gap: f64) -> bool {
    let at = first.frame.point_to_local(second.frame.origin());
    let (a, b) = (&first.attributes, &second.attributes);
    first.section().is_some()
        && first.section() == second.section()
        && first.frame.x().distance(second.frame.x()) <= SAME_DIRECTION
        && first.frame.y().distance(second.frame.y()) <= SAME_DIRECTION
        && at.y.hypot(at.z) <= SAME_PLACE
        && (at.x - first.length() - gap).abs() <= SAME_PLACE
        // Each one lies further on, so that a search along the line has an end.
        && at.x > SAME_PLACE
        && (&a.name, &a.group) == (&b.name, &b.group)
}

/// Before the key of a part whose layer went.
pub(super) const GONE: &str = "gone/";

/// The key of a part after layers moved. Where the layer is gone it is one that no recipe knows, so the
/// part goes, and what was deleted is forgotten.
pub(super) fn in_new_layer(key: &str, moved: &HashMap<String, Option<String>>) -> String {
    // Those of a wall lie in the wall, those of a roof on one of its sides or on a dormer.
    // A batten can also be renamed on its own. Its complete key may
    // include both a dormer side and a roof element.
    let mut layers = (2..=5).map(|steps| beginning(key, steps)).chain([key]);
    match layers.find_map(|layer| Some((layer, moved.get(layer)?))) {
        None => key.to_owned(),
        Some((layer, Some(new))) => {
            format!("{new}{}", key.get(layer.len()..).unwrap_or_default())
        }
        Some((_, None)) => format!("{GONE}{key}"),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Construction {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    pub recipe: Recipe,
    #[serde(default)]
    pub(super) made: Made,
    /// Where the parts were worked out in another way than the recipe is today.
    #[serde(skip)]
    pub(super) former: Former,
    /// Reproduce the last layout when comparing it to hand edits. A file already
    /// keeps the previous geometry of changed parts through `former`.
    #[serde(skip)]
    pub(crate) supports: crate::roof_layers::Supports,
    /// As the recipe gave them last.
    #[serde(skip)]
    pub outlines: Vec<Vec<DVec3>>,
    #[serde(skip)]
    pub elements: Vec<BuiltElement>,
    #[serde(skip)]
    pub screws: Vec<Want>,
}

impl Construction {
    pub(super) fn planned(&self) -> Planned {
        Planned {
            name: self.name.clone(),
            recipe: self.recipe.clone(),
        }
    }

    /// The number of a roof with parts of another version.
    pub(super) fn aged_roof(&self) -> Option<u32> {
        let is_aged = !self.former.is_empty() && self.recipe.kind() == "roof";
        self.recipe.units().first().copied().filter(|_| is_aged)
    }

    /// What the recipe gave when the parts were worked out last.
    pub(super) fn built(&self) -> Result<Built, CommandError> {
        let built = match &self.recipe {
            Recipe::Roof(roof) if !self.supports.is_empty() => {
                let built = roof.build_on(|_, _| Ok(self.supports.clone()));
                built.and_then(|built| self.recipe.in_storeys(built))
            }
            _ => self.former.build(&self.recipe),
        };
        let mut built = built.map_err(CommandError::Refused)?;
        // A joint made independently may have prevented the recipe tenon.
        built.restore_shoulders(
            |key, cut| self.made.deleted_joints.contains(key) || self.made.joints.contains_key(cut),
            &BTreeSet::new(),
        );
        self.former.restore(&mut built, &self.made);
        if self.former.has_former_elements() {
            built.elements.clone_from(&self.elements);
        }
        Ok(built)
    }

    fn to_file(&self, model: &Model) -> Option<Value> {
        let mut value = serde_json::to_value(self).ok()?;
        if let (Some(entries), Ok(built)) = (value.as_object_mut(), self.built()) {
            let mut note = former::note(&built, &self.made, model);
            self.former.say_elements(&mut note, &self.recipe);
            former_elements::note(&mut note, &self.recipe, &self.elements, &self.made);
            entries.insert(BY_HAND.to_owned(), note);
        }
        Some(value)
    }

    /// True if it has parts or can do without.
    fn is_something(&self) -> bool {
        !self.made.parts.is_empty() || self.recipe.needs_parts().is_none()
    }

    /// The parts of the unit that a key belongs to.
    pub fn parts(&self) -> impl Iterator<Item = (u32, ElementId)> {
        let parts = self.made.parts.iter();
        parts.filter_map(|(key, element)| Some((self.recipe.unit_of(key)?, *element)))
    }

    /// The units that these elements belong to; without any, all that have parts.
    pub(super) fn units_with(&self, elements: Option<&BTreeSet<ElementId>>) -> BTreeSet<u32> {
        let parts = self.parts();
        let own = parts.filter(|(_, id)| elements.is_none_or(|elements| elements.contains(id)));
        own.map(|(unit, _)| unit).collect()
    }

    /// The elements of walls, a floor or a roof that are taken apart as they are shown, with what they are pieces of.
    pub fn element_views(
        &self,
        numbers: &ElementNumbers,
    ) -> impl Iterator<Item = (PieceOf, Value)> {
        let own = self.elements.iter().filter(|element| !element.is_whole);
        own.map(|element| (element.of, element.view(&self.made.parts, numbers)))
    }

    /// What the part with this key became.
    pub fn part(&self, key: &str) -> Option<ElementId> {
        self.made.parts.get(key).copied()
    }

    /// The key of each part of the construction.
    pub fn part_keys(&self) -> impl Iterator<Item = (&str, ElementId)> {
        self.made
            .parts
            .iter()
            .map(|(key, element)| (key.as_str(), *element))
    }

    /// The keys of its parts, also of those that the user deleted.
    pub fn all_keys(&self) -> impl Iterator<Item = &str> {
        let keys = self.made.parts.keys().chain(&self.made.deleted);
        keys.map(String::as_str)
    }

    /// The joints and cuts that its values want.
    pub fn joints(&self) -> impl Iterator<Item = JointId> {
        self.made.joints.values().copied()
    }

    /// What the joint with this key became.
    pub fn joint(&self, key: &str) -> Option<JointId> {
        self.made.joints.get(key).copied()
    }

    /// Whether somebody deleted the part with this key.
    pub fn lacks_part(&self, key: &str) -> bool {
        self.made.lacks_part(key)
    }

    /// The parts that are no framing: the sheets, battens and membranes in the layers of a wall or a
    /// floor.
    pub fn cladding(&self) -> impl Iterator<Item = (ElementId, Side)> {
        let parts = self.made.parts.iter();
        let dormers = match &self.recipe {
            Recipe::Roof(plan) => plan.cladding(),
            _ => Vec::new(),
        };
        parts.filter_map(move |(key, element)| {
            let side = match &self.recipe {
                Recipe::Walls(plan) => {
                    let (inside, outward) = plan.layer_side(key)?;
                    Side { inside, outward }
                }
                Recipe::Floor(plan) => match plan.layer_side(key)? {
                    false => Side {
                        inside: false,
                        outward: DVec3::Z,
                    },
                    true => Side {
                        inside: true,
                        outward: DVec3::NEG_Z,
                    },
                },
                Recipe::Roof(plan) if plan.layer_side(key).is_some() => Side {
                    inside: plan.layer_side(key)?,
                    outward: DVec3::Z,
                },
                Recipe::Roof(_) => {
                    let own = |(prefix, walls): &(String, WallPlan)| {
                        walls.layer_side(key.strip_prefix(prefix)?)
                    };
                    let (inside, outward) = dormers.iter().find_map(own)?;
                    Side { inside, outward }
                }
                Recipe::Stair(_)
                | Recipe::Canopy(_)
                | Recipe::Railing(_)
                | Recipe::Timberwall(_)
                | Recipe::Window(_) => {
                    return None;
                }
            };
            Some((*element, side))
        })
    }

    /// The units of which every part that is left fits the question.
    pub(crate) fn whole_units(&self, fits: impl Fn(ElementId) -> bool) -> BTreeSet<u32> {
        let mut whole: BTreeMap<u32, bool> = BTreeMap::new();
        for (unit, element) in self.parts() {
            *whole.entry(unit).or_insert(true) &= fits(element);
        }
        let whole = whole.into_iter().filter(|(_, whole)| *whole);
        whole.map(|(unit, _)| unit).collect()
    }
}

/// Where a layer lies in a construction.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    /// On the inner side of the framing.
    pub inside: bool,
    /// Towards the outside of the construction.
    pub outward: DVec3,
}

/// All constructions of the drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Constructions {
    pub(super) items: BTreeMap<u64, Arc<Construction>>,
    /// What kept plans name. [`Session::bring`](crate::Session::bring) sets it.
    pub(crate) named: AllNamed,
}

impl Constructions {
    /// The first wall, roof or the like of which all parts are among these.
    pub(crate) fn whole_among(&self, elements: &BTreeSet<ElementId>) -> Option<Message> {
        self.iter().find_map(|construction| {
            let whole = construction.whole_units(|id| elements.contains(&id));
            let first = whole.first()?;
            Some(construction.recipe.unit_name(*first))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// In id order.
    pub fn iter(&self) -> impl Iterator<Item = &Construction> {
        self.items.values().map(AsRef::as_ref)
    }

    /// How many recipes are like that. [`Self::plans`] copies all of them, too much for what is asked for every
    /// command after every change.
    pub fn count(&self, is_meant: impl Fn(&Recipe) -> bool) -> usize {
        self.iter().filter(|c| is_meant(&c.recipe)).count()
    }

    /// The keys of the parts that somebody deleted.
    pub fn deleted(&self) -> BTreeSet<&str> {
        let keys = self.iter().flat_map(|c| &c.made.deleted);
        keys.map(String::as_str).collect()
    }

    /// Keep a read-only subset of the units, including individual walls of a set.
    pub fn retain_units(
        &mut self,
        keep: impl Fn(&Recipe, u32) -> bool,
        has_opening: impl Fn(u32) -> bool,
    ) {
        self.items.retain(|_, own| {
            let gone: BTreeSet<_> = own
                .recipe
                .units()
                .into_iter()
                .filter(|&unit| !keep(&own.recipe, unit))
                .collect();
            if !gone.is_empty() {
                let Some(recipe) = own.recipe.without(&gone) else {
                    return false;
                };
                let own = Arc::make_mut(own);
                own.elements
                    .retain(|element| !gone.contains(&element.of.number()));
                own.recipe = recipe;
            }
            if let Recipe::Walls(plan) = &own.recipe
                && plan.set.openings.iter().any(|o| !has_opening(o.id.0))
                && let Recipe::Walls(plan) = &mut Arc::make_mut(own).recipe
            {
                plan.set.openings.retain(|o| has_opening(o.id.0));
            }
            true
        });
    }

    /// The recipes, to be changed and handed to [`rework`].
    pub fn plans(&self) -> Plans {
        let own = self.iter().map(|c| (c.id, c.planned()));
        Plans::of(own, Arc::clone(&self.named))
    }

    /// The construction and the unit of each element that belongs to one.
    pub fn owners(&self) -> HashMap<ElementId, (u64, u32)> {
        let all = self.iter();
        all.flat_map(|c| c.parts().map(|(unit, element)| (element, (c.id, unit))))
            .collect()
    }

    /// What unit each element belongs to, by its kind and number. No two constructions share one.
    pub fn units(&self) -> HashMap<ElementId, (&'static str, u32)> {
        let all = self.iter();
        all.flat_map(|c| {
            let kind = c.recipe.unit_kind();
            c.parts()
                .map(move |(unit, element)| (element, (kind, unit)))
        })
        .collect()
    }

    /// These elements, and those of the windows in every wall of which all parts are among them.
    pub fn with_windows(&self, elements: &BTreeSet<ElementId>) -> BTreeSet<ElementId> {
        let mut openings = BTreeSet::new();
        for construction in self.iter() {
            if let Recipe::Walls(plan) = &construction.recipe {
                let whole = construction.whole_units(|id| elements.contains(&id));
                let own = plan.set.openings.iter();
                let own = own.filter(|opening| whole.contains(&opening.wall.0));
                openings.extend(own.map(|opening| opening.id.0));
            }
        }
        let windows = self.iter().filter(|construction| {
            let opening = match &construction.recipe {
                Recipe::Window(window) => window.opening,
                _ => None,
            };
            opening.is_some_and(|opening| openings.contains(&opening))
        });
        let windows = windows.flat_map(|window| window.parts().map(|(_, element)| element));
        elements.iter().copied().chain(windows).collect()
    }

    /// Lets `clear` take rules of fastening off the layers of every recipe; answers how many it took.
    pub fn clear_rules(&mut self, clear: impl Fn(&mut Recipe) -> usize) -> usize {
        let mut count = 0;
        for construction in self.items.values_mut() {
            let mut recipe = construction.recipe.clone();
            let own = clear(&mut recipe);
            if own > 0 {
                Arc::make_mut(construction).recipe = recipe;
            }
            count += own;
        }
        count
    }

    /// Says how the sheets of a layer are fastened. No part changes with that.
    pub fn set_rule(&mut self, id: u64, at: LayerAt, rule: Option<Fixing>) {
        if let Some(construction) = self.items.get_mut(&id)
            && let Some(layer) = Arc::make_mut(construction).recipe.layer_mut(at)
        {
            layer.fixing = rule;
        }
    }

    /// The parts that come from the joiner, such as the frame of a window. No list of timbers has them.
    pub fn bought(&self) -> HashSet<ElementId> {
        let windows = self.iter().filter_map(|c| match &c.recipe {
            Recipe::Window(window) => Some((c, window)),
            _ => None,
        });
        let bought = windows.flat_map(|(construction, window)| {
            let parts = construction.part_keys();
            parts.filter(|(key, _)| window.is_bought(key))
        });
        bought.map(|(_, element)| element).collect()
    }

    /// Generated infill can carry the bought mark for weight, but is not a hardware order.
    pub fn timberwall_infill(&self) -> impl Iterator<Item = ElementId> {
        self.iter()
            .filter(|wall| matches!(wall.recipe, Recipe::Timberwall(_)))
            .flat_map(Construction::part_keys)
            // Part keys are tw<number>/s<side>/fill/<post>/<panel>.
            .filter(|(key, _)| {
                key.splitn(3, '/')
                    .nth(2)
                    .is_some_and(|part| part.starts_with("fill/"))
            })
            .map(|(_, element)| element)
    }

    /// Before these elements are deleted: a part that was sawn through hands its place in the construction on to the piece
    /// that goes on where it ends, which is then a part changed by hand. A wall or roof of which all parts go goes.
    pub fn hand_on(&mut self, sawn: &Sawn, model: &Model, gone: &[ElementId]) {
        if sawn.pieces.is_empty() {
            return;
        }
        let gone: BTreeSet<ElementId> = gone.iter().copied().collect();
        let lines = sawn.lines();
        let mut owned: HashSet<ElementId> = self
            .iter()
            .flat_map(|c| c.made.parts.values().copied())
            .collect();
        for construction in self.items.values_mut() {
            let whole = construction.whole_units(|id| gone.contains(&id));
            let parts = construction.made.parts.iter();
            let lost = parts.filter(|(key, id)| {
                let unit = construction.recipe.unit_of(key);
                gone.contains(id) && unit.is_some_and(|unit| !whole.contains(&unit))
            });
            let mut heirs = Vec::new();
            for (key, id) in lost {
                let line = lines.get(&sawn.line_of(*id));
                let next = |at: ElementId| {
                    let is = model.element(at)?;
                    let mut all = line?.iter().filter(|(piece, gap)| {
                        let piece = model.element(*piece).filter(|_| !owned.contains(piece));
                        piece.is_some_and(|piece| goes_on(is, piece, *gap))
                    });
                    let (heir, _) = all.next()?;
                    all.next().is_none().then_some(*heir)
                };
                // Of several pieces that go at once each hands on what it would have got.
                let mut heir = next(*id);
                while let Some(gone) = heir.filter(|heir| gone.contains(heir)) {
                    heir = next(gone);
                }
                heirs.extend(heir.map(|heir| (key.clone(), heir)));
            }
            if !heirs.is_empty() {
                owned.extend(heirs.iter().map(|(_, heir)| *heir));
                Arc::make_mut(construction).made.parts.extend(heirs);
            }
        }
    }

    /// Remembers which parts and joints are gone although their recipe wants them. A construction of
    /// which nothing is left goes too.
    pub fn prune(&mut self, model: &mut Model) {
        for construction in self.items.values_mut() {
            if !construction.made.is_whole(model) {
                Arc::make_mut(construction).made.prune(model);
            }
        }
        self.items.retain(|_, c| c.is_something());
    }

    pub fn tie_bolts(&self) -> impl Iterator<Item = JointId> {
        self.iter()
            .flat_map(|own| &own.made.joints)
            .filter(|(key, _)| key.contains("/tie/") && key.contains("/bolt/"))
            .map(|(_, id)| *id)
    }

    /// Called in the same edit as joint.delete, before prune records the deletion.
    pub fn restore_shoulders(&mut self, model: &mut Model) -> Result<(), CommandError> {
        for own in self.items.values_mut() {
            if !matches!(own.recipe, Recipe::Roof(_)) {
                continue;
            }
            let lost = own
                .made
                .joints
                .iter()
                .filter(|(key, id)| key.contains("/hold/") && model.joint(**id).is_none());
            let keys: Vec<_> = lost.map(|(key, _)| key.clone()).collect();
            if keys.is_empty() {
                continue;
            }
            let built = own.built()?;
            let made = &mut Arc::make_mut(own).made;
            for key in keys {
                let Some(cut) = built.shoulders.get(&key) else {
                    continue;
                };
                if made.has_joint(&cut.key) {
                    continue;
                }
                let part = |id: ElementId| {
                    made.parts
                        .get(&built.parts.get(id.0 as usize)?.key)
                        .copied()
                };
                if !cut
                    .params
                    .elements()
                    .into_iter()
                    .all(|id| part(id).is_some())
                {
                    continue;
                }
                let params = cut.params.remapped(&|id| part(id).unwrap_or(ElementId(0)));
                let id = model
                    .add_joint(params)
                    .map_err(crate::commands::model_error)?;
                made.joints.insert(cut.key.clone(), id);
            }
        }
        Ok(())
    }

    pub fn end_grain_screws(&self, model: &Model) -> BTreeSet<u64> {
        self.iter()
            .flat_map(|own| &own.made.joints)
            .filter(|(key, _)| {
                key.contains("/tie/") && key.contains("/screw/") || key.contains("/hold/")
            })
            .filter(|(_, id)| {
                model.joint(**id).is_some_and(|joint| {
                    matches!(&joint.params, frato_timber::JointParams::Fastener(row)
                        if row.parts.kind == frato_timber::FastenerKind::Screw)
                })
            })
            .map(|(_, id)| id.0)
            .collect()
    }

    /// The joints that take a loose wedge off beside a riser.
    pub fn wedges(&self) -> BTreeSet<JointId> {
        let joints = self.iter().flat_map(|own| &own.made.joints);
        let wedges = joints.filter(|(key, _)| is_wedge(key));
        wedges.map(|(_, id)| *id).collect()
    }

    /// Drops the points that somebody put on these elements, each with its construction. What is in one piece keeps a mark
    /// that it is carried.
    pub fn forget_lifts(&mut self, lost: &BTreeSet<(u64, String)>) {
        for (id, construction) in &mut self.items {
            let is_lost = |element: &String| lost.contains(&(*id, element.clone()));
            if !construction
                .recipe
                .lifts()
                .iter()
                .any(|lift| is_lost(&lift.element))
            {
                continue;
            }
            let construction = Arc::make_mut(construction);
            let whole = construction.elements.iter().filter(|own| own.is_whole);
            let whole: BTreeSet<String> = whole.map(|own| own.key.clone()).collect();
            if let Some(lifts) = construction.recipe.lifts_mut() {
                lifts.retain(|lift| !is_lost(&lift.element) || whole.contains(&lift.element));
                for lift in lifts.iter_mut().filter(|lift| is_lost(&lift.element)) {
                    lift.points.clear();
                }
            }
            for element in &mut construction.elements {
                if is_lost(&element.key) {
                    element.hang.by_hand.clear();
                }
            }
        }
    }

    pub fn to_file(&self, model: &Model) -> Value {
        let list: Vec<Value> = self.iter().filter_map(|c| c.to_file(model)).collect();
        if list.is_empty() {
            Value::Null
        } else {
            Value::Array(list)
        }
    }

    /// Reads the constructions of a file. One that cannot be read or worked out is dropped, and its
    /// parts are plain parts then.
    pub fn from_file(value: &Value, model: &Model, elsewhere: KnownElements<'_>) -> Self {
        let mut all = Self::default();
        let mut elements = BTreeSet::new();
        let mut joints = BTreeSet::new();
        let mut numbers = BTreeSet::new();
        let mut cost = 0;
        let entries = value.as_array().into_iter().flatten().take(MOST_READ);
        for entry in entries {
            let Ok(mut construction) = Construction::deserialize(entry) else {
                continue;
            };
            let own = construction.recipe.numbers();
            let taken = construction.id == 0
                || all.items.contains_key(&construction.id)
                || own.iter().any(|number| numbers.contains(number));
            let full = all.len() >= MAX_CONSTRUCTIONS
                || numbers.len() + own.len() > 4 * MAX_UNITS
                || cost > MAX_PARTS_READ;
            if taken || full {
                continue;
            }
            if let Recipe::Roof(roof) = &mut construction.recipe {
                let made = &construction.made;
                roof.remember_deletions(
                    made.deleted.iter().map(String::as_str),
                    model,
                    made.parts.values().copied(),
                );
            }
            // Recognise the saved keys of an unsupported combination without
            // replacing the recipe or a single saved body by the level version.
            let recognised = match &construction.recipe {
                Recipe::Floor(f)
                    if crate::floor_limits::alone(f).is_some() && f.check().is_ok() =>
                {
                    let mut keys = f.clone();
                    keys.slope = None;
                    Recipe::Floor(keys).build()
                }
                recipe => recipe.build(),
            };
            let Ok(mut built) = recognised else {
                cost += COST_OF_FAILURE;
                continue;
            };
            cost += built.parts.len() + built.joints.len();
            cost += COST_OF_OUTLINE * built.outlines.len();
            let recipe = &construction.recipe;
            let made = &mut construction.made;
            let known = |key: &String| key.len() <= MAX_NAME && recipe.unit_of(key).is_some();
            // With the note, parts that only the version that saved the file made are no strangers.
            let note = entry.get(BY_HAND).and_then(Value::as_object);
            built.restore_shoulders(
                |key, cut| made.deleted_joints.contains(key) || made.joints.contains_key(cut),
                &BTreeSet::new(),
            );
            let (former, mut built) = Former::begin(note, recipe, built);
            construction.former = former;
            let noted = |key: &String| note.is_some() && known(key);
            let keys: BTreeSet<&str> = built.parts.iter().map(|part| part.key.as_str()).collect();
            made.parts.retain(|key, id| {
                (keys.contains(key.as_str()) || noted(key))
                    && model.element(*id).is_some()
                    && elements.insert(*id)
            });
            let keys: BTreeSet<&str> = built.joints.iter().map(|j| j.key.as_str()).collect();
            made.joints.retain(|key, id| {
                (keys.contains(key.as_str()) || noted(key))
                    && model.joint(*id).is_some()
                    && joints.insert(*id)
            });
            if let Some(note) = note {
                // Pick the original division first. A rafter placed differently
                // by an older recipe must not re-lay the roof on opening it.
                let hand = former::hand_parts(note);
                if let Recipe::Roof(roof) = recipe
                    && !roof.layers.is_empty()
                    && !construction.former.has_former_elements()
                    && (hand.is_some() || !made.deleted.is_empty())
                {
                    let mut supports = crate::roof_layers::Supports::new();
                    let laid = roof.build_on(|members, parts| {
                        let edited = members.iter().zip(parts).filter(|(_, part)| {
                            made.lacks_part(&part.key)
                                || hand.is_some_and(|parts| parts.contains_key(&part.key))
                        });
                        supports = super::rework::retained_rafters(
                            model,
                            made,
                            &BTreeSet::new(),
                            None,
                            edited,
                        )?;
                        Ok(supports.clone())
                    });
                    if let Ok(laid) = laid.and_then(|laid| recipe.in_storeys(laid)) {
                        construction.supports = supports;
                        built = laid;
                    }
                }
                construction.former.read(note, &built, made, model);
            }
            let former = &mut construction.former;
            former.find_elements(note, recipe, &built, made, (model, elsewhere));
            construction.outlines = built.outlines;
            construction.screws = built.screws;
            construction.elements = former.shown(built.elements, recipe.lifts());
            // A deleted part may be one that the recipe does not want at the moment.
            made.deleted.retain(known);
            made.deleted_joints.retain(known);
            made.freed_joints
                .retain(|key, id| known(key) && model.joint(*id).is_some());
            if !construction.is_something() {
                continue;
            }
            let name = construction.name.chars().filter(|c| !c.is_control());
            construction.name = name.take(MAX_NAME).collect();
            numbers.extend(own);
            all.items.insert(construction.id, Arc::new(construction));
        }
        all
    }
}
