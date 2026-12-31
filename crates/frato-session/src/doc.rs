//! The undoable document and the file that stores it.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use frato_command::{CommandError, Message, plural};
use frato_drawing::Language;
use frato_geom::DVec3;
use frato_io_native::{Format, Package, UpgradeStep};
use frato_materials::Material;
use frato_timber::{
    Element, ElementId, Joint, JointId, JointParams, Kind, MAX_COORDINATE, Model, RidgeCut, Role,
    SpliceKind, TenonDirection, TenonShape,
};
use frato_wall::{Details, Wall};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::aids::Aids;
use crate::along::{self, Tie};
use crate::assemblies::Assemblies;
use crate::building::Building;
use crate::commands::model_error;
use crate::constructions::{Constructions, Sawn};
use crate::detail_groups::{DetailGroups, Group};
use crate::drawings::Drawings;
use crate::element_numbers::ElementNumbers;
use crate::element_screws::ElementScrews;
use crate::energy::EnergySettings;
use crate::former_elements::say_unsure;
use crate::lifting::Aloft;
use crate::loads::LoadPlan;
use crate::names::Names;
use crate::plan_data::Plans;
use crate::plan_sheets::{PrintedPlan, plans_from_file, plans_to_file};
use crate::presets::Presets;
use crate::project::Project;
use crate::recipe::Recipe;
use crate::room_names::{RoomName, names_from_file};
use crate::sheet_rules::SheetRules;
use crate::views::Views;

/// What undo and redo take back and forth: the model, the part numbers, the presets, the
/// assemblies, the saved views, the construction aids and the walls. The selection and what is hidden
/// are not part of it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Doc {
    pub model: Model,
    /// Only on the working copy, taken out before history sees the result.
    pub receipts: crate::commands::Receipts,
    /// Bolts set at crossings, until positioned by hand. Undo knows their origin,
    /// a file does not: even a hand-set bolt can be exactly on the centre line.
    pub centred_bolts: BTreeSet<JointId>,
    /// Which timbers came from sawing. Undo knows that too and a file does not: the timbers alone do not tell a
    /// sawn piece from one that somebody drew in the same line.
    pub sawn: Sawn,
    /// Part numbers by purpose: `production`, `order`, and any purpose a later version adds.
    pub numbers: BTreeMap<String, BTreeMap<ElementId, u32>>,
    /// Whose number was given by hand, by purpose: automatic numbering leaves these alone.
    pub by_hand: BTreeMap<String, BTreeSet<ElementId>>,
    pub presets: Presets,
    pub assemblies: Assemblies,
    pub views: Views,
    pub aids: Aids,
    /// The fingerprint of the part sheet last printed for each production part number. It lives in
    /// the document, so that undo, redo and saving treat it like the model it describes.
    pub printed: BTreeMap<u32, String>,
    /// The language in which each of them was printed last, as far as this session printed it: a file does not say it.
    pub printed_in: BTreeMap<u32, Language>,
    /// The plans printed, by their name: what they were drawn from and their fingerprint.
    pub printed_plans: BTreeMap<String, PrintedPlan>,
    /// The plans that are kept with what was changed on them by hand.
    pub drawings: Drawings,
    pub names: Names,
    pub constructions: Constructions,
    /// The number of every element of the walls, floors and roofs.
    pub element_numbers: ElementNumbers,
    /// Which joints are the screws between elements that the rules of the walls set.
    pub element_screws: ElementScrews,
    /// The groups of construction details that walls are built with.
    pub details: DetailGroups,
    pub plans: Plans,
    /// The rows of the list of materials that belong to this drawing, see `materials.rs`.
    pub materials: Vec<Material>,
    /// What the drawing is about, and its index of changes.
    pub project: Project,
    pub energy: EnergySettings,
    pub building: Building,
    /// How this drawing is brought into others.
    pub part: PartData,
    /// The names of its rooms, the last given at the end.
    pub rooms: Vec<RoomName>,
    /// What stayed where it was when the wall under it went aside, see `along.rs`.
    pub strays: Vec<Tie>,
    /// The floors that were lifted by a wall that is gone, see `lifting.rs`.
    pub aloft: Vec<Aloft>,
    /// Which element goes on which lorry.
    pub loads: LoadPlan,
    /// How single sheets are fastened; what holds for a whole layer stands in its recipe.
    pub fixings: SheetRules,
}

/// What a drawing says about itself for others that it is brought into.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PartData {
    /// The point by which it is held; without one it is the lowest corner.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<DVec3>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub remark: String,
}

impl PartData {
    /// Longest remark, in characters.
    pub const MAX_REMARK: usize = 500;

    /// What of a file makes sense.
    pub fn from_file(value: &Value) -> Self {
        let base = value
            .get("base")
            .and_then(|base| DVec3::deserialize(base).ok());
        let is_sound =
            |base: &DVec3| base.is_finite() && base.abs().max_element() <= MAX_COORDINATE;
        let remark = value
            .get("remark")
            .and_then(Value::as_str)
            .unwrap_or_default();
        Self {
            base: base.filter(is_sound),
            remark: Self::remark(remark),
        }
    }

    /// The text in one line and not too long.
    pub fn remark(text: &str) -> String {
        let plain = text
            .trim()
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c });
        plain.take(Self::MAX_REMARK).collect()
    }

    pub fn to_file(&self) -> Value {
        if *self == Self::default() {
            return Value::Null;
        }
        serde_json::to_value(self).unwrap_or_default()
    }
}

pub(crate) const PRODUCTION: &str = "production";
pub(crate) const ORDER: &str = "order";

/// The longest fingerprint and the most of them that a file may bring.
const MAX_PRINT: usize = 64;
const MOST_PRINTED: usize = 1_000_000;

impl Doc {
    /// Lets nothing new get a number that a kept plan names.
    pub fn know_named(&mut self) {
        let mut named = self.drawings.named();
        for wall in self
            .printed_plans
            .values()
            .flat_map(PrintedPlan::remembered_walls)
        {
            named.unit("wall", wall);
        }
        let named = Arc::new(named);
        self.constructions.named = Arc::clone(&named);
        self.assemblies.named = named;
    }

    /// Forgets the numbers of elements that are gone.
    pub fn prune(&mut self) {
        let model = &self.model;
        self.centred_bolts.retain(|id| model.joint(*id).is_some());
        self.sawn.prune(model);
        for map in self.numbers.values_mut() {
            map.retain(|id, _| model.element(*id).is_some());
        }
        self.numbers.retain(|_, map| !map.is_empty());
        for (purpose, ids) in &mut self.by_hand {
            let numbers = self.numbers.get(purpose);
            ids.retain(|id| numbers.is_some_and(|map| map.contains_key(id)));
        }
        self.by_hand.retain(|_, ids| !ids.is_empty());
        self.assemblies.prune(|id| model.element(id).is_some());
        self.views.prune(|id| model.element(id).is_some());
        // A sheet is of no interest once no part carries its number.
        let used: BTreeSet<u32> = self
            .numbers
            .get(PRODUCTION)
            .map(|map| map.values().copied().collect())
            .unwrap_or_default();
        self.printed.retain(|number, _| used.contains(number));
        self.printed_in.retain(|number, _| used.contains(number));
        self.names.prune(|id| model.element(id).is_some());
        self.fixings.prune(|id| model.element(id).is_some());
        self.constructions.prune(&mut self.model);
        self.aids.prune(&self.model);
        self.number_elements();
    }

    /// Lets what is drawn of a view hang on something else if its part was there `before` and is gone.
    pub fn pieces_let_go(&mut self, before: &Self) {
        let mut drawings = std::mem::take(&mut self.drawings);
        drawings.let_go(before, self);
        self.drawings = drawings;
    }

    pub fn number(&self, purpose: &str, id: ElementId) -> Option<u32> {
        self.numbers.get(purpose)?.get(&id).copied()
    }

    /// The numbers given by hand.
    pub fn given_numbers(&self, purpose: &str) -> BTreeMap<u64, u32> {
        let ids = self.by_hand.get(purpose).into_iter().flatten();
        ids.filter_map(|id| Some((id.0, self.number(purpose, *id)?)))
            .collect()
    }

    /// Takes the numbers that were worked out for the parts of the lists. What has a number by hand and
    /// is in no list at the moment keeps it.
    pub fn take_numbers(&mut self, purpose: &str, mut numbers: BTreeMap<ElementId, u32>) {
        for (id, number) in self.given_numbers(purpose) {
            numbers.entry(ElementId(id)).or_insert(number);
        }
        self.numbers.insert(purpose.to_owned(), numbers);
    }

    /// What a part counts as: what somebody said of it, else what its name decides.
    pub fn role(&self, element: &Element) -> Role {
        if element.is_role_given {
            return element.role;
        }
        self.names.role_of(&element.attributes.name, element.role)
    }

    /// The parts that come from the joiner. Those of a window are known by it, those of a file say so themselves.
    pub fn bought(&self) -> HashSet<ElementId> {
        let elements = self.model.elements();
        let of_windows = self.constructions.bought();
        // Whoever makes the frame themselves takes it into the lists, and then it is timber.
        let bought = elements.filter(|(id, own)| {
            (own.is_bought || of_windows.contains(id)) && self.role(own) == Role::Auxiliary
        });
        bought.map(|(id, _)| id).collect()
    }

    /// Says of parts that they come from the joiner, for when no window says it.
    pub fn mark_bought(
        &mut self,
        ids: impl IntoIterator<Item = ElementId>,
    ) -> Result<(), CommandError> {
        for id in ids {
            let Some(element) = self.model.element(id).filter(|own| !own.is_bought) else {
                continue;
            };
            let mut element = element.clone();
            element.is_bought = true;
            let done = self.model.replace_element(id, element);
            done.map_err(model_error)?;
        }
        Ok(())
    }

    /// The copies of bought parts are bought, also of a pane without its window.
    pub fn copy_bought(&mut self, copies: &[(ElementId, ElementId)]) -> Result<(), CommandError> {
        let bought = self.bought();
        let lost = copies.iter().filter(|(from, _)| bought.contains(from));
        let lost = lost.map(|(_, copy)| *copy);
        self.mark_bought(
            lost.filter(|copy| !bought.contains(copy))
                .collect::<Vec<_>>(),
        )
    }

    /// Whether a part is there in the building: everything but auxiliary parts, and what is `bought`, see
    /// [`Self::bought`].
    pub fn is_built(&self, id: ElementId, bought: &HashSet<ElementId>) -> bool {
        let is_own = |element: &Element| self.role(element) != Role::Auxiliary;
        bought.contains(&id) || self.model.element(id).is_some_and(is_own)
    }

    /// The model with the role that every name decides written into its part, for those who read
    /// nothing but the model.
    pub fn model_with_roles(&self) -> Model {
        let mut model = self.model.clone();
        for (id, element) in self.model.elements() {
            let role = self.role(element);
            if role != element.role {
                let mut element = element.clone();
                element.role = role;
                // The element was valid and its role cannot change that.
                let _ = model.replace_element(id, element);
            }
        }
        model
    }

    pub fn contains(&self, id: ElementId) -> bool {
        self.model.element(id).is_some()
    }

    /// Whether a tenon has a level mortise, also a suspended one, or a construction would make one. A construction with thinner
    /// pins, and a carport whose braces have square tenons, count as well: 0.6.0 would lose those values.
    fn has_level_mortises(&self) -> bool {
        let makes_one = |recipe: &Recipe| match recipe {
            Recipe::Canopy(canopy) => canopy.rules.tenon_direction != TenonDirection::Axis,
            Recipe::Timberwall(wall) => {
                let own = &wall.rules;
                own.tenon_direction == TenonDirection::Flat || own.thinner_pins.is_some()
            }
            _ => false,
        };
        let mut joints = self.model.joints();
        joints.any(|joint| matches!(&joint.params, JointParams::Tenon(tenon) if tenon.direction == TenonDirection::Flat))
            || self.constructions.count(makes_one) > 0
    }

    /// The format to write this drawing in.
    pub fn format(&self) -> Format {
        self.format_with(&self.materials)
    }

    /// The same for a file that carries these rows of materials, some of them from outside the drawing.
    pub(crate) fn format_with(&self, materials: &[Material]) -> Format {
        let mut elements = self.model.elements();
        let has_joint = |is_new: fn(&Joint) -> bool| self.model.joints().any(is_new);
        let is_steel = |joint: &Joint| {
            matches!(
                joint.params,
                JointParams::Hanger(_) | JointParams::Bracket(_)
            )
        };
        // An older program would leave these out, or refuse the drawing without a reason that helps.
        let is_newest = |joint: &Joint| match &joint.params {
            JointParams::Bridle(_) | JointParams::Head(_) | JointParams::EdgeProfile(_) => true,
            JointParams::Tenon(tenon) => tenon.shape != TenonShape::Square,
            JointParams::Fastener(fastener) => fastener.parts.slot.is_some(),
            JointParams::HalfLap(lap) => lap.back_cut.or(lap.side_clearance).is_some(),
            JointParams::RidgeCut(RidgeCut::Pair { gap, .. }) => *gap != 0.0,
            JointParams::Splice(splice) => {
                splice.kind == SpliceKind::HookedScarf
                    || splice.step.is_some()
                    || splice.wedge != 0.0
                    || splice.face_clearance != 0.0
            }
            _ => false,
        };
        // It would open these without a word and lose them when it saves.
        let loses = self.aids.count_dimensions() > 0
            || self.assemblies.iter().any(|own| !own.prefix.is_empty())
            || self.names.fields().iter().any(|own| own.fill.is_some());
        let says_head = |joint: &Joint| matches!(&joint.params, JointParams::Fastener(row) if row.parts.screw_head.is_some());
        // Version 7 is for what 0.6.0 does not know.
        let is_seventh = !self.drawings.is_empty()
            || !self.element_screws.is_empty()
            || self.has_screw_rules()
            || self.has_fixings()
            || self.has_level_mortises()
            || self.has_inner_laps()
            || self.has_foot_battens()
            || has_joint(says_head);
        Format::new(if self.needs_ninth(materials) {
            &UPGRADES
        } else if self.needs_eighth() {
            &UPGRADES[..7]
        } else if is_seventh {
            &UPGRADES[..6]
        } else if has_joint(is_newest) || loses {
            &UPGRADES[..5]
        } else if has_joint(is_steel) {
            &UPGRADES[..4]
        } else if has_joint(|joint| !joint.pieces.is_empty()) {
            &UPGRADES[..3]
        } else if has_joint(|joint| matches!(joint.params, JointParams::Recess(_))) {
            &UPGRADES[..2]
        } else if elements.any(|(_, element)| matches!(element.kind, Kind::Body(_))) {
            &UPGRADES[..1]
        } else {
            &[]
        })
    }

    /// Version 9 is for what version 8 does not know and would lose when it saves. Every key that needs it puts its
    /// condition here, and nowhere else.
    fn needs_ninth(&self, materials: &[Material]) -> bool {
        use crate::building::Stage;
        self.model.joints().any(frato_timber::Joint::tied)
            || !self.building.is_empty()
            || self
                .printed_plans
                .values()
                .any(|plan| Stage::saved_in(&plan.request))
            || self
                .drawings
                .iter()
                .any(|plan| plan.recipes().any(|(_, recipe)| Stage::saved_in(recipe)))
            || self.drawings.sets().iter().any(|set| {
                set.permit
                    .as_ref()
                    .is_some_and(|ask| !ask.stage.is_change())
                    || set.without.iter().any(Stage::saved_in)
            })
            || materials.iter().any(|row| row.kind.continuous())
            || self.details.groups.iter().any(|group| {
                group
                    .layers
                    .iter()
                    .chain(&group.inner_layers)
                    .any(|l| l.role == frato_wall::LayerRole::Solid || !l.cross_slope.is_flat())
            })
            || self.model.elements().any(|(_, part)| part.is_solid)
            || self.constructions.iter().any(|own| match &own.recipe {
                Recipe::Roof(roof) => {
                    roof.layers.ceiling.is_some() || roof.rules.trimmer_joint.is_some()
                }
                Recipe::Floor(floor) => floor.trimmer_joint.is_some() || floor.slope.is_some(),
                Recipe::Walls(plan) => {
                    !plan.under_floor.is_empty()
                        || plan.set.walls.iter().any(|wall| {
                            !wall.cross.is_empty() || wall.core.is_some() || wall.has_solid()
                        })
                }
                _ => false,
            })
    }

    /// Version 8 is for what 0.7.0 does not know and would lose when it saves.
    fn needs_eighth(&self) -> bool {
        let peg = |joint: &Joint| {
            matches!(&joint.params, JointParams::Fastener(row)
                if row.parts.kind == frato_timber::FastenerKind::Peg)
        };
        self.has_typed()
            || !self.aloft.is_empty()
            || self.drawings.needs_eighth()
            || self
                .printed_plans
                .values()
                .any(PrintedPlan::remembers_frame)
            || !self.energy.is_empty()
            || self.constructions.iter().any(|own| match &own.recipe {
                Recipe::Roof(roof) => {
                    !roof.blocked_ties.is_empty()
                        || roof
                            .rules
                            .collar_ties
                            .is_some_and(frato_roof::CollarTies::is_new)
                }
                _ => false,
            })
            || self.model.joints().any(peg)
    }

    /// Whether elements are screwed together by rule anywhere.
    fn has_screw_rules(&self) -> bool {
        let has_rule = |details: &Details| !details.screws.is_empty();
        let is_wall = |wall: &Wall| {
            let chosen = [&wall.joint_detail, &wall.start_detail, &wall.end_detail];
            let mut chosen = chosen.into_iter().flatten();
            has_rule(&wall.details) || chosen.any(|own| has_rule(&own.details))
        };
        let mut groups = self.details.groups.iter();
        groups.any(Group::has_screws)
            || self.constructions.iter().any(|own| match &own.recipe {
                Recipe::Walls(plan) => plan.set.walls.iter().any(is_wall),
                _ => false,
            })
    }
}

/// Version 2 brought bodies, version 3 notches without another timber, version 4 joints at several pieces of a split
/// timber, version 5 joist hangers and angle brackets and version 6 bridle joints, profiles at ends and edges, tenons with
/// round edges, slotted holes, slanting splices with a hook, splices with a step, a wedge or room between their faces,
/// half laps with a back cut or a clearance of their own at the sides, mitres with a gap, dimensions in the model, texts
/// before the numbers of assemblies and fields that fill themselves. Version 7 brought plans that are kept in the drawing,
/// rules for the fastening of sheets, tenons with a level mortise, layers inside that lap over joints, the timber beside the
/// bottom plate, screws between elements by rule and screws that say what head they have. Version 8 brought what an energy
/// adviser types: heated rooms, U-values, masses and neighbours; more than 500 plans, rows of sheathing fasteners
/// on plans, half-timber wall numbers remembered by kept or printed plans, and `side` points.
/// Version 0.7.0 keeps such a point but can give its opening number to a different opening.
/// Version 9 adds a ceiling to the roof layers, the joints at openings, measured floors, continuous courses, bearing
/// cores, their material kinds and building states.
/// A drawing without them is the same in all, and is written in the lowest version that has all it holds, so that older
/// programs read it; they refuse a higher one and say why.
const UPGRADES: [UpgradeStep; 8] = [Ok, Ok, Ok, Ok, Ok, Ok, Ok, Ok];

/// The format that this program reads.
pub(crate) fn newest_format() -> Format {
    Format::new(&UPGRADES)
}

/// The format of files of this version, to write one again as it was.
pub(crate) fn version_of(version: u32) -> Format {
    let steps = usize::try_from(version)
        .unwrap_or_default()
        .saturating_sub(1);
    Format::new(UPGRADES.get(..steps).unwrap_or(&UPGRADES))
}

/// `model.json` of a `.frato` file, below the header: the document and which of its elements were
/// hidden, but not the selection. Keys this version does not know are kept.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct FileDoc {
    pub model: Model,
    #[serde(default)]
    pub numbers: BTreeMap<String, Vec<(u64, u32)>>,
    /// The elements whose number was given by hand. A program that does not know them may change these.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub numbers_by_hand: BTreeMap<String, Vec<u64>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub presets: Presets,
    /// Lists of assemblies, saved views, construction aids and constructions; an item that cannot be
    /// read is dropped, not the file refused.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub assemblies: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub views: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub aids: Value,
    /// Part number to the fingerprint of the sheet printed for it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub printed: BTreeMap<u32, String>,
    /// Name of a plan to what it was drawn from and its fingerprint; what cannot be read is dropped.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub printed_plans: Value,
    /// The plans that are kept in the drawing. What cannot be read of them is dropped, and it is said.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub drawings: Value,
    /// The table of names, own fields and oversize of single parts.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub names: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub constructions: Value,
    /// The number of every element by its key. A program that does not know them numbers the elements anew.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub element_numbers: Value,
    /// The rows of screws between elements by their key. A program that does not know them has plain joints.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub element_screws: Value,
    /// Groups of construction details and which of them new walls get.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub detail_groups: Value,
    /// The plans under the model; their points are entries of the archive.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub plans: Value,
    /// The rows of the list of materials of this drawing. A row that cannot be read is dropped.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub materials: Value,
    /// Project, client and so on, for title blocks and lists.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub project: Value,
    #[serde(
        default,
        deserialize_with = "crate::energy::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub energy: Option<Value>,
    #[serde(
        default,
        deserialize_with = "crate::energy::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub building_state: Option<Value>,
    /// What older versions kept here: a weight for a material name. Read, never written.
    #[serde(default, skip_serializing)]
    pub densities: BTreeMap<String, f64>,
    /// The numbers of the hidden elements. A program that does not know them shows everything.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub hidden: Value,
    /// The base point and the remark for drawings that this one is brought into.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub part: Value,
    /// The names of rooms, each with the point it belongs to. A program that does not know them keeps them.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub rooms: Value,
    /// What stayed behind when a wall went aside. A program that does not know it keeps it.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub left_behind: Value,
    /// Which element goes on which lorry, by the keys of the elements.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub loads: Value,
    /// How single sheets are fastened.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub sheet_fixings: Value,
    #[serde(flatten)]
    pub rest: BTreeMap<String, Value>,
}

/// A drawing as a file brings it.
#[derive(Debug, Default)]
pub(crate) struct Opened {
    pub doc: Doc,
    /// What to say of elements that have another number than in the file, or of which too little is known.
    pub remarks: Vec<Message>,
    /// What was hidden when it was saved.
    pub hidden: BTreeSet<ElementId>,
    /// Keys of `model.json` and entries of the archive that this version does not know.
    pub rest: BTreeMap<String, Value>,
    pub extras: BTreeMap<String, Vec<u8>>,
}

impl Opened {
    /// The answer also says which plans could not be read.
    pub fn of(package: Package<FileDoc>) -> (Self, Vec<Message>) {
        let mut opened = package.document.into_opened();
        opened.extras = package.extras;
        let mut notes = opened.doc.plans.attach(&mut opened.extras);
        notes.extend(unchecked(&opened.doc.model));
        (opened, notes)
    }

    /// The same for somebody who asked for the file: the answer names all that could not be read as it was meant.
    pub fn with_remarks(package: Package<FileDoc>) -> (Self, Vec<Message>) {
        let listed = package.document.constructions.as_array();
        let listed = listed.map_or(0, Vec::len);
        let (mut opened, mut notes) = Self::of(package);
        let mended = opened.doc.model.take_mended();
        if !mended.is_empty() {
            let n = mended.len();
            let bores: Vec<String> = mended.iter().take(10).map(ToString::to_string).collect();
            let bores = bores.join(", ");
            notes.push(Message::new(
                format!("What the file says about the timber of {n} {} was of no use and was worked out anew from where they are: {bores}.", plural(n, "bore", "bores")),
                format!("Was die Datei über das Holz von {n} {} sagt, war unbrauchbar und wurde aus ihrer Lage neu bestimmt: {bores}.", plural(n, "Bohrung", "Bohrungen")),
            ));
        }
        let unstopped = opened.doc.model.take_unstopped();
        if !unstopped.is_empty() {
            let named: Vec<String> = unstopped.iter().take(10).map(ToString::to_string).collect();
            let (n, named) = (unstopped.len(), named.join(", "));
            notes.push(Message::new(
                format!("The stop that the file has for {n} {} does not fit and was left out. The work stays where it is: {named}.", plural(n, "joint", "joints")),
                format!("Der Anschlag, den die Datei zu {n} {} nennt, passt nicht und entfällt. Die Bearbeitung bleibt, wo sie ist: {named}.", plural(n, "Verbindung", "Verbindungen")),
            ));
        }
        let lost = listed.saturating_sub(opened.doc.constructions.len());
        if lost > 0 {
            notes.push(Message::new(
                format!(
                    "{lost} {} could not be read; {} parts are plain parts now.",
                    plural(lost, "construction", "constructions"),
                    plural(lost, "its", "their")
                ),
                format!(
                    "{lost} {} nicht lesbar; {} Teile sind jetzt einfache Hölzer.",
                    plural(lost, "Konstruktion war", "Konstruktionen waren"),
                    plural(lost, "die", "ihre")
                ),
            ));
        }
        (opened, notes)
    }
}

/// Names the parts whose outlines were too much work to check.
fn unchecked(model: &Model) -> Option<Message> {
    /// So many are named.
    const NAMED: usize = 5;
    let all: Vec<ElementId> = model
        .elements()
        .filter(|(_, element)| !element.is_checked())
        .map(|(id, _)| id)
        .collect();
    let more = all.len().saturating_sub(NAMED);
    let mut names: Vec<String> = all.iter().take(NAMED).map(|id| model.called(*id)).collect();
    if names.is_empty() {
        return None;
    }
    let mut german = names.clone();
    if more > 0 {
        names.push(format!("{more} more"));
        german.push(format!("{more} weitere"));
    }
    Some(Message::new(
        format!(
            "The outline has too many corners to be checked: {}. Look whether it crosses itself.",
            names.join(", ")
        ),
        format!(
            "Der Umriss hat zu viele Ecken, um ihn zu prüfen: {}. Schau nach, ob er sich kreuzt.",
            german.join(", ")
        ),
    ))
}

impl FileDoc {
    pub fn of(doc: &Doc, hidden: &BTreeSet<ElementId>, rest: &BTreeMap<String, Value>) -> Self {
        Self {
            model: doc.model.clone(),
            numbers: doc
                .numbers
                .iter()
                .map(|(purpose, map)| {
                    (
                        purpose.clone(),
                        map.iter().map(|(id, n)| (id.0, *n)).collect(),
                    )
                })
                .collect(),
            numbers_by_hand: {
                let all = doc.by_hand.iter();
                all.map(|(purpose, ids)| (purpose.clone(), ids.iter().map(|id| id.0).collect()))
                    .collect()
            },
            presets: doc.presets.clone(),
            assemblies: doc.assemblies.to_file(),
            views: doc.views.to_file(),
            aids: doc.aids.to_file(),
            printed: doc.printed.clone(),
            printed_plans: plans_to_file(&doc.printed_plans),
            drawings: doc.drawings.to_file(),
            names: doc.names.to_file(),
            constructions: doc.constructions.to_file(&doc.model),
            element_numbers: doc.element_numbers.to_file(),
            element_screws: doc.element_screws.to_file(),
            detail_groups: doc.details.to_file(),
            plans: doc.plans.to_file(),
            materials: listed(doc.materials.iter()),
            project: doc.project.to_file(),
            energy: doc.energy.to_file(),
            building_state: doc.building.to_file(),
            densities: BTreeMap::new(),
            hidden: listed(hidden.iter()),
            part: doc.part.to_file(),
            rooms: listed(doc.rooms.iter()),
            left_behind: along::to_file(&doc.strays, &doc.aloft),
            loads: doc.loads.to_file(),
            sheet_fixings: doc.fixings.to_file(),
            rest: rest.clone(),
        }
    }

    /// Whatever names an element that does not exist is dropped, and so is the part number zero.
    fn into_opened(self) -> Opened {
        let (drawings, unread) = Drawings::from_file(&self.drawings);
        let (rooms, unfit) = names_from_file(&self.rooms);
        let (energy, energy_notes) = EnergySettings::from_file(self.energy);
        let mut doc = Doc {
            receipts: Default::default(),
            centred_bolts: BTreeSet::new(),
            sawn: Sawn::default(),
            model: self.model,
            numbers: self
                .numbers
                .into_iter()
                .map(|(purpose, list)| {
                    (
                        purpose,
                        list.into_iter()
                            .filter(|(_, n)| *n > 0)
                            .map(|(id, n)| (ElementId(id), n))
                            .collect(),
                    )
                })
                .collect(),
            by_hand: {
                let all = self.numbers_by_hand.into_iter();
                all.map(|(purpose, ids)| (purpose, ids.into_iter().map(ElementId).collect()))
                    .collect()
            },
            presets: self.presets,
            assemblies: Assemblies::default(),
            views: Views::default(),
            aids: Aids::from_file(&self.aids),
            printed: self
                .printed
                .into_iter()
                .filter(|(number, print)| *number > 0 && print.len() <= MAX_PRINT)
                .take(MOST_PRINTED)
                .collect(),
            printed_in: BTreeMap::new(),
            printed_plans: plans_from_file(&self.printed_plans),
            drawings,
            names: Names::default(),
            constructions: Constructions::default(),
            element_numbers: ElementNumbers::from_file(&self.element_numbers),
            element_screws: ElementScrews::default(),
            details: DetailGroups::from_file(&self.detail_groups),
            plans: Plans::from_file(&self.plans),
            materials: materials_from_file(&self.materials, &self.densities),
            project: Project::from_file(&self.project),
            energy,
            building: Building::default(),
            part: PartData::from_file(&self.part),
            rooms,
            strays: along::from_file(&self.left_behind),
            aloft: along::aloft_from_file(&self.left_behind),
            loads: LoadPlan::from_file(&self.loads),
            fixings: SheetRules::default(),
        };
        let model = &doc.model;
        let exists = |id: ElementId| model.element(id).is_some();
        let assemblies = Assemblies::from_file(&self.assemblies, exists);
        let views = Views::from_file(&self.views, exists);
        let hidden = self.hidden.as_array().into_iter().flatten();
        let hidden = hidden.filter_map(Value::as_u64).map(ElementId);
        let hidden = hidden.filter(|id| exists(*id)).collect();
        doc.assemblies = assemblies;
        doc.views = views;
        doc.names = Names::from_file(&self.names, exists);
        doc.constructions =
            Constructions::from_file(&self.constructions, &doc.model, doc.known_elements());
        crate::constructions::gable_seats::read(&mut doc);
        let unsound = doc.check_fixings(&self.sheet_fixings);
        let untyped = doc.check_typed(unfit);
        let renumbered = doc.take_numbers_of_assemblies();
        let unsure = say_unsure(&doc.constructions);
        doc.prune();
        let (building, building_notes) = Building::from_file(self.building_state, &doc);
        doc.building = building;
        let (model, own) = (&doc.model, &doc.constructions);
        doc.element_screws = ElementScrews::from_file(&self.element_screws, model, own);
        Opened {
            doc,
            remarks: renumbered
                .into_iter()
                .chain(unsure)
                .chain(unread)
                .chain(unsound)
                .chain(untyped)
                .chain(energy_notes)
                .chain(building_notes)
                .collect(),
            hidden,
            rest: self.rest,
            extras: BTreeMap::new(),
        }
    }
}

/// The items of a list in a file that can be read; the others, and anything that is no list,
/// are dropped. At most as many as the limits allow anywhere.
pub(crate) fn lenient<T: serde::de::DeserializeOwned>(value: &Value) -> Vec<T> {
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    list.iter()
        .take(10_000)
        .filter_map(|item| T::deserialize(item).ok())
        .collect()
}

/// The rows of a drawing's table of materials: those in the file, then the weights that an older file
/// kept apart, as rows with nothing but a name and a density. At most as many as a table may hold.
fn materials_from_file(value: &Value, densities: &BTreeMap<String, f64>) -> Vec<Material> {
    let rows: Vec<Material> = lenient(value);
    let old = densities
        .iter()
        .map(|(name, density)| Material::bare(name, *density));
    let all = rows.into_iter().chain(old);
    let all = all.filter_map(|row| row.checked());
    all.take(frato_materials::MAX_ROWS).collect()
}

/// A list for a file; `null` if there is nothing in it.
pub(crate) fn listed<'a, T: Serialize + 'a>(items: impl Iterator<Item = &'a T>) -> Value {
    let list: Vec<Value> = items
        .filter_map(|item| serde_json::to_value(item).ok())
        .collect();
    if list.is_empty() {
        Value::Null
    } else {
        Value::Array(list)
    }
}
