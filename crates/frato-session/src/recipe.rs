//! What a construction is made from. This is the one place that lists the kinds; the mechanism in
//! `constructions.rs` works on what stands here and knows neither walls nor roofs nor floors.
//!
//! A new kind brings a variant of [`Recipe`], an answer in each function below and, if objects of its
//! kind join each other or follow others, a part in [`settled`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::{Deref, DerefMut, RangeInclusive};

use frato_command::{Language, Message};
use frato_geom::{DVec2, DVec3, Frame, GeomError};
use frato_materials::Materials;
use frato_roof::RoofLayers;
use frato_timber::{Element, ElementId, JointParams, Model, ModelError, Spread};
use frato_wall::{Layer, LayerRole, LengthBy, Wall};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canopies;
use crate::canopy_plan::CanopyPlan;
use crate::dormers::DormerPlan;
use crate::element_numbers::ElementNumbers;
use crate::elements::{BuiltElement, Densities};
use crate::floor_edge;
use crate::floor_girders;
use crate::floor_plan::FloorPlan;
use crate::floor_walls;
use crate::foot_battens;
use crate::gables;
use crate::hang::HandLift;
use crate::lifting::LeftBehind;
use crate::named::AllNamed;
use crate::neighbours;
use crate::railing_plan::RailingPlan;
use crate::roof_elements::TooLarge;
use crate::roof_joins;
use crate::roof_layers;
use crate::roof_plan::{RoofPlan, is_word};
use crate::screw_wants::Want;
use crate::stair_plan::StairPlan;
use crate::storey_lap;
use crate::storey_names;
use crate::storeys;
use crate::timberwall_plan::TimberwallPlan;
use crate::u_value::said;
use crate::wall_layers;
use crate::wall_plan::UnderFloor::{Automatic, Manual};
use crate::wall_plan::{self, WallPlan};
use crate::walls::next_number;
use crate::window_follow;
use crate::window_plan::WindowPlan;

/// The values a construction is worked out from. The same recipe always gives the same parts with the
/// same keys.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Recipe {
    Walls(WallPlan),
    Roof(Box<RoofPlan>),
    Floor(Box<FloorPlan>),
    Stair(Box<StairPlan>),
    Canopy(Box<CanopyPlan>),
    Railing(Box<RailingPlan>),
    Timberwall(Box<TimberwallPlan>),
    Window(Box<WindowPlan>),
}

/// A part as the recipe wants it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BuiltPart {
    /// Says what the part is, not where it stands, for example `w2/l1/stud5`. No two parts of a drawing
    /// share a key, so it begins with the number of the wall or roof. Keys are kept in files.
    pub key: String,
    pub element: Element,
    /// The place of the wall or roof the part belongs to. A part that was moved by hand keeps its
    /// place in it. With a [`BuiltPart::hold`] it is the place of the part alone.
    pub anchor: Frame,
    /// Which point of the section says where the part is, as shares of its width and height. It stays where it is when the
    /// section changes: (0, 0) the corner of the frame, (0.5, 0.5) the middle.
    pub hold: DVec2,
    /// Of a batten that is laid on timbers changed by hand: where it would begin and end, along itself, if they were as
    /// the recipe wants them. None if that is where it does.
    pub run: Option<[f64; 2]>,
}

/// A joint as the recipe wants it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BuiltJoint {
    /// As for a part.
    pub key: String,
    /// Names the elements by their place in [`Built::parts`]: `ElementId(0)` is the first one.
    pub params: JointParams,
}

/// Everything a recipe makes.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Built {
    pub parts: Vec<BuiltPart>,
    pub joints: Vec<BuiltJoint>,
    /// Before appending: the original oblique cut for each replaceable roof tenon.
    pub shoulders: BTreeMap<String, BuiltJoint>,
    /// Compare identities, not totals: one opening may replace another.
    pub bare_ends: BTreeMap<String, [String; 2]>,
    /// Opening contacts before rework, including those refused by the fit trial.
    pub trimmer_ends: BTreeMap<String, ([String; 2], Option<Message>)>,
    /// Remarks for the user.
    pub notes: Vec<Message>,
    /// Remarks that are not repeated as long as they stay the same.
    pub said_once: Vec<Message>,
    /// Closed lines that show the construction where it has no parts: the surfaces of a roof.
    pub outlines: Vec<Vec<DVec3>>,
    /// The elements of walls, floors and roofs. A wall or a floor that is not taken apart is an element itself.
    pub elements: Vec<BuiltElement>,
    /// Of a roof those that are too large, in [`Built::said_once`].
    pub large: Vec<TooLarge>,
    /// Only if each timber fills the room between others: the bay of each that stands between two posts, by its key. One that was
    /// made shorter by hand, or by a thicker one beside it, then keeps that difference and not its length.
    pub bays: Option<BTreeMap<String, usize>>,
    /// Which timbers of its walls are to be screwed to others by a rule. [`Built::append`] leaves them out: they are
    /// read where the recipe is worked out, see `element_screws.rs`.
    pub screws: Vec<Want>,
}

/// A construction before its parts are worked out.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Planned {
    pub name: String,
    pub recipe: Recipe,
}

impl Planned {
    /// Gives the parts, and the construction if it has no name of its own, names in this language.
    pub fn speak(&mut self, language: Language) {
        let title = self.recipe.title();
        self.recipe.set_language(language);
        if self.name == title {
            self.name = self.recipe.title();
        }
    }
}

/// Gives layers the words of others, and how they are fastened: neither moves a part.
pub(crate) fn say_as(layers: &mut [Layer], others: &[Layer]) {
    for (layer, other) in layers.iter_mut().zip(others) {
        layer.name.clone_from(&other.name);
        layer.material.clone_from(&other.material);
        layer.fill.clone_from(&other.fill);
        layer.fixing.clone_from(&other.fixing);
    }
}

/// By the number of the construction.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Plans {
    own: BTreeMap<u64, Planned>,
    /// Only while editing: automatic bearings and attachments see the finished house.
    pub building: crate::building::Building,
    /// What gets no new number because a kept plan names it.
    pub named: AllNamed,
}

impl Plans {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn of(own: impl Iterator<Item = (u64, Planned)>, named: AllNamed) -> Self {
        Self {
            own: own.collect(),
            building: Default::default(),
            named,
        }
    }

    /// The number of a new construction.
    pub fn next_id(&self) -> u64 {
        let last = self.own.last_key_value().map_or(0, |(id, _)| *id);
        last.max(self.named.last_construction()).saturating_add(1)
    }

    /// The number of something new of this kind, of which these are there.
    pub fn next_number(&self, kind: &str, present: impl Iterator<Item = u32>) -> u32 {
        next_number(present.chain([self.named.highest(kind)]))
    }
}

impl Deref for Plans {
    type Target = BTreeMap<u64, Planned>;

    fn deref(&self) -> &Self::Target {
        &self.own
    }
}

impl DerefMut for Plans {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.own
    }
}

impl IntoIterator for Plans {
    type Item = (u64, Planned);
    type IntoIter = std::collections::btree_map::IntoIter<u64, Planned>;

    fn into_iter(self) -> Self::IntoIter {
        self.own.into_iter()
    }
}

impl<'a> IntoIterator for &'a Plans {
    type Item = (&'a u64, &'a Planned);
    type IntoIter = std::collections::btree_map::Iter<'a, u64, Planned>;

    fn into_iter(self) -> Self::IntoIter {
        self.own.iter()
    }
}

/// The new number of what has one, by its kind and the number it has now, as in [`Recipe::numbers`].
pub(crate) type Numbers = BTreeMap<(&'static str, u32), u32>;

/// Gives a step of a key such as `o3` or `junction-stud2-a` the new number of what follows the prefix;
/// none if that is something else or gets none.
pub(crate) fn renumber(
    step: &str,
    prefix: &str,
    kind: &'static str,
    numbers: &Numbers,
) -> Option<String> {
    let rest = step.strip_prefix(prefix)?;
    let digits = rest.find(|letter: char| !letter.is_ascii_digit());
    let (number, rest) = rest.split_at_checked(digits.unwrap_or(rest.len()))?;
    let new = numbers.get(&(kind, number.parse().ok()?))?;
    Some(format!("{prefix}{new}{rest}"))
}

/// Something by its kind and number, and what it leans on.
pub(crate) type Leans = ((&'static str, u32), (&'static str, u32));

/// How elements were moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Motion {
    Move(DVec3),
    Turn {
        centre: DVec3,
        axis: DVec3,
        angle: f64,
    },
    /// What lay in the one frame lies in the other one now.
    Place {
        from: Frame,
        to: Frame,
    },
}

impl Motion {
    pub fn frame(&self, frame: &Frame) -> Result<Frame, GeomError> {
        match *self {
            Self::Move(by) => frame.moved(by),
            Self::Turn {
                centre,
                axis,
                angle,
            } => frame.rotated(centre, axis, angle),
            Self::Place { from, to } => to.compose(&from.relative(frame)?),
        }
    }

    /// Lets elements go this way.
    pub fn apply(&self, model: &mut Model, ids: &[ElementId]) -> Result<(), ModelError> {
        match *self {
            Self::Move(by) => model.move_elements(ids, by),
            Self::Turn {
                centre,
                axis,
                angle,
            } => model.rotate_elements(ids, centre, axis, angle),
            Self::Place { from, to } => model.place_elements(ids, &from, &to),
        }
    }

    /// How the copy lies that went this way.
    pub fn spread(&self) -> Spread {
        match *self {
            Self::Move(by) => Spread::Steps(by),
            Self::Turn {
                centre,
                axis,
                angle,
            } => Spread::Turns {
                centre,
                axis,
                angle,
            },
            Self::Place { from, to } => Spread::Placed { from, to },
        }
    }

    /// How much higher everything is afterwards. Only what stays upright is asked.
    pub fn up(&self) -> f64 {
        match self {
            Self::Move(by) => by.z,
            Self::Turn { .. } => 0.0,
            Self::Place { from, to } => to.point_to_world(from.point_to_local(DVec3::ZERO)).z,
        }
    }

    /// Where a point of the plan goes; none if what stood upright does not stand upright any more.
    pub fn in_plan(&self, point: DVec2) -> Option<DVec2> {
        match *self {
            Self::Move(by) => Some(point + by.truncate()),
            Self::Turn {
                centre,
                axis,
                angle,
            } => {
                let axis = axis.normalize_or_zero();
                if axis.x.hypot(axis.y) > 1e-9 || axis.z == 0.0 {
                    return None;
                }
                let centre = centre.truncate();
                let turn = DVec2::from_angle(angle * axis.z.signum());
                Some(centre + turn.rotate(point - centre))
            }
            Self::Place { from, to } => {
                let up = to.vector_to_world(from.vector_to_local(DVec3::Z));
                let is_upright = up.x.hypot(up.y) <= 1e-9 && up.z > 0.0;
                let there = to.point_to_world(from.point_to_local(point.extend(0.0)));
                is_upright.then(|| there.truncate())
            }
        }
    }
}

impl Built {
    pub fn append(&mut self, more: Self) {
        let offset = self.parts.len() as u64;
        self.parts.extend(more.parts);
        let shifted = |id: ElementId| ElementId(id.0 + offset);
        self.joints
            .extend(more.joints.into_iter().map(|joint| BuiltJoint {
                key: joint.key,
                params: joint.params.remapped(&shifted),
            }));
        self.bare_ends.extend(more.bare_ends);
        self.notes.extend(more.notes);
        self.said_once.extend(more.said_once);
        self.outlines.extend(more.outlines);
        self.elements.extend(more.elements);
        if let Some(bays) = more.bays {
            self.bays.get_or_insert_default().extend(bays);
        }
    }

    /// Whether the other one has the same parts and joints at the same places, taken apart in the same way.
    pub fn is_like(&self, other: &Self) -> bool {
        let place = |part: &BuiltPart| {
            (
                part.key.clone(),
                part.element.frame,
                part.element.kind.clone(),
            )
        };
        let parts = |built: &Self| built.parts.iter().map(place).collect::<Vec<_>>();
        let own = |built: &Self| -> Vec<(String, Vec<String>)> {
            let own = built.elements.iter();
            own.map(|own| (own.key.clone(), own.parts.clone()))
                .collect()
        };
        self.joints == other.joints && own(self) == own(other) && parts(self) == parts(other)
    }

    /// Restore the end cuts of hand-deleted tenons without losing their deletion keys.
    pub fn restore_shoulders(
        &mut self,
        omitted: impl Fn(&str, &str) -> bool,
        reset: &BTreeSet<String>,
    ) {
        for (key, cut) in &self.shoulders {
            if !omitted(key, &cut.key) {
                continue;
            }
            let restored = self
                .joints
                .iter()
                .find(|j| j.key == *key)
                .is_some_and(|joint| {
                    joint.params.elements().into_iter().any(|id| {
                        self.parts
                            .get(id.0 as usize)
                            .is_some_and(|p| reset.contains(&p.key))
                    })
                });
            if !restored && !self.joints.iter().any(|j| j.key == cut.key) {
                self.joints.push(cut.clone());
            }
        }
    }

    /// Leaves out all parts and joints with other keys, and the joints of parts that are left out.
    pub fn only(&mut self, parts: impl Fn(&str) -> bool, joints: impl Fn(&str) -> bool) {
        let mut places: HashMap<ElementId, ElementId> = HashMap::new();
        let mut kept = Vec::with_capacity(self.parts.len());
        for (place, part) in std::mem::take(&mut self.parts).into_iter().enumerate() {
            if parts(&part.key) {
                places.insert(ElementId(place as u64), ElementId(kept.len() as u64));
                kept.push(part);
            }
        }
        self.parts = kept;
        self.bare_ends
            .retain(|_, pair| pair.iter().all(|key| parts(key)));
        self.trimmer_ends
            .retain(|_, (pair, _)| pair.iter().all(|key| parts(key)));
        self.shoulders.retain(|_, joint| {
            if !joint
                .params
                .elements()
                .iter()
                .all(|id| places.contains_key(id))
            {
                return false;
            }
            joint.params = joint
                .params
                .remapped(&|id| places.get(&id).copied().unwrap_or(id));
            true
        });
        self.joints.retain_mut(|joint| {
            let elements = joint.params.elements();
            let is_whole = elements.iter().all(|id| places.contains_key(id));
            if is_whole {
                let place = |id: ElementId| places.get(&id).copied().unwrap_or(id);
                joint.params = joint.params.remapped(&place);
            }
            is_whole && joints(&joint.key)
        });
    }

    /// Moves the parts whose key is meant. The joints keep up by themselves: they are given in the
    /// frames of their parts, except for bores, which no recipe makes.
    pub fn shift(
        &mut self,
        meant: impl Fn(&str) -> bool,
        motion: &Motion,
    ) -> Result<(), GeomError> {
        for part in self.parts.iter_mut().filter(|part| meant(&part.key)) {
            part.element.frame = motion.frame(&part.element.frame)?;
            part.anchor = motion.frame(&part.anchor)?;
        }
        Ok(())
    }
}

/// Sheets of other lengths no wall takes, in mm.
const LENGTHS: RangeInclusive<f64> = 100.0..=10_000.0;

/// How long the sheets of a wall can be, of materials to which somebody gave sizes. Those as wide as the wall
/// wants them count.
fn own_lengths(wall: &Wall, table: &Materials) -> BTreeMap<String, Vec<f64>> {
    let sheets = wall.layers.iter().filter(|l| l.role == LayerRole::Panel);
    let own = sheets.filter_map(|layer| {
        let name = layer.material.trim();
        let (row, _) = table
            .find(name)
            .filter(|(row, _)| !row.has_shipped_sheets())?;
        let width = wall.panels.sheet_width;
        let along = row.sheets.iter().filter_map(|[a, b]| {
            let is_wide = |side: &f64| (side - width).abs() < 0.5;
            is_wide(b).then_some(*a).or(is_wide(a).then_some(*b))
        });
        let lengths: Vec<f64> = along.filter(|own| LENGTHS.contains(own)).collect();
        (!lengths.is_empty()).then(|| (name.to_owned(), lengths))
    });
    own.collect()
}

/// A construction consists of units: the walls of a house. A roof is one unit, and so is a floor or a window.
impl Recipe {
    /// Takes over what the materials in it weigh, if its elements may only be so heavy.
    pub fn weigh_by(&mut self, table: &Materials) {
        let of = |layers: &[&[Layer]], timber: &str| {
            let layers = layers.iter().flat_map(|own| own.iter());
            let names = layers.flat_map(|own| [said(own), own.fill.as_str()]);
            Densities::of(names.chain([timber]), table)
        };
        match self {
            Self::Walls(plan) => {
                let limited = plan.set.walls.iter().filter(|wall| {
                    let rules = wall.joint_rules();
                    rules.is_some_and(|rules| rules.heaviest > 0.0)
                });
                let layers: Vec<&[Layer]> = limited.map(|wall| wall.layers.as_slice()).collect();
                plan.densities = of(&layers, "");
                for wall in &mut plan.set.walls {
                    if wall.panels.length_by == LengthBy::Wall {
                        wall.panels.lengths = own_lengths(wall, table);
                    }
                }
            }
            Self::Floor(plan) => {
                let is_limited = plan.division.limits.is_some_and(|own| own.heaviest > 0.0);
                let layers = [&plan.above[..], &plan.below, &plan.between];
                plan.densities = if is_limited {
                    of(&layers, &plan.material)
                } else {
                    Densities::default()
                };
            }
            Self::Roof(plan) => {
                let rules = plan.division.rules;
                let is_limited = rules.is_some_and(|own| own.limits.heaviest > 0.0);
                let own = &plan.layers;
                let layers = [&own.above[..], &own.below, &own.between];
                plan.densities = if is_limited {
                    of(&layers, &plan.material)
                } else {
                    Densities::default()
                };
            }
            Self::Stair(_)
            | Self::Canopy(_)
            | Self::Railing(_)
            | Self::Timberwall(_)
            | Self::Window(_) => {}
        }
    }

    /// The materials that its elements weigh something by, for every unit, and whether these may only be so heavy. The name
    /// is empty if there is none.
    pub fn weighty(&self) -> Vec<(u32, bool, BTreeSet<&str>)> {
        fn of<'a>(layers: &[&'a [Layer]], timber: Option<&'a str>) -> BTreeSet<&'a str> {
            let layers = layers.iter().flat_map(|own| own.iter());
            let layers = layers.filter(|own| own.role != LayerRole::Membrane);
            let names = layers.map(|own| own.material.as_str()).chain(timber);
            names.map(str::trim).collect()
        }
        match self {
            Self::Walls(plan) => {
                let walls = plan.set.walls.iter().map(|wall| {
                    let rules = wall.joint_rules();
                    let is_limited = rules.is_some_and(|rules| rules.heaviest > 0.0);
                    (wall.id.0, is_limited, of(&[&wall.layers], None))
                });
                walls.collect()
            }
            Self::Floor(plan) => {
                let is_limited = plan.division.limits.is_some_and(|own| own.heaviest > 0.0);
                let names = of(&[&plan.above, &plan.below], Some(&plan.material));
                vec![(plan.number, is_limited, names)]
            }
            Self::Roof(plan) => {
                let rules = plan.division.rules;
                let is_limited = rules.is_some_and(|own| own.limits.heaviest > 0.0);
                let names = of(
                    &[&plan.layers.above, &plan.layers.below],
                    Some(&plan.material),
                );
                vec![(plan.number, is_limited, names)]
            }
            Self::Stair(_)
            | Self::Canopy(_)
            | Self::Railing(_)
            | Self::Timberwall(_)
            | Self::Window(_) => Vec::new(),
        }
    }

    /// The materials for which something is divided with [`TO_DIVIDE_WITH`](crate::elements::TO_DIVIDE_WITH).
    pub fn guessed(&self) -> BTreeSet<String> {
        let densities = match self {
            Self::Walls(plan) => &plan.densities,
            Self::Floor(plan) => &plan.densities,
            Self::Roof(plan) => &plan.densities,
            _ => return BTreeSet::new(),
        };
        let limited = self.weighty().into_iter().filter(|(_, own, _)| *own);
        let names = limited.flat_map(|(.., names)| names);
        let names = names.filter(|name| densities.material(name).is_none());
        names.map(str::to_owned).collect()
    }

    pub fn build(&self) -> Result<Built, Message> {
        let built = match self {
            Self::Walls(plan) => plan.build(),
            Self::Roof(plan) => plan.build(),
            Self::Floor(plan) => plan.build(),
            Self::Stair(plan) => plan.build(),
            Self::Canopy(plan) => plan.build(),
            Self::Railing(plan) => plan.build(),
            Self::Timberwall(plan) => plan.build(),
            Self::Window(plan) => plan.build(),
        }?;
        self.in_storeys(built)
    }

    /// The parts with the names of their storeys, which the plan of a single construction does not
    /// give them: for whoever builds a plan in another way than [`Self::build`].
    pub fn in_storeys(&self, mut built: Built) -> Result<Built, Message> {
        let storeys = self.storeys();
        if !storeys.values().all(|name| is_word(name)) {
            return Err(Message::new(
                "The name of the storey cannot be used.",
                "Der Name des Geschosses ist unbrauchbar.",
            ));
        }
        for part in built.parts.iter_mut().filter(|_| !storeys.is_empty()) {
            let unit = self.unit_of(&part.key);
            if let Some(storey) = unit.and_then(|unit| storeys.get(&unit)) {
                (*storey).clone_into(&mut part.element.attributes.storey);
            }
        }
        Ok(built)
    }

    /// The recipe that gives what versions up to 0.2.0 made of a roof in elements; none for anything else.
    pub fn former(&self) -> Option<Self> {
        let Self::Roof(plan) = self else { return None };
        let is_divided = !plan.division.joints.is_empty() || plan.division.rules.is_some();
        is_divided.then(|| {
            let mut plan = plan.clone();
            plan.division.is_former = true;
            Self::Roof(plan)
        })
    }

    /// The storeys of its units, of those that have one.
    pub fn storeys(&self) -> BTreeMap<u32, &str> {
        let mut all: BTreeMap<u32, &str> = match self {
            Self::Walls(plan) => {
                let walls = plan.set.walls.iter();
                walls
                    .map(|wall| (wall.id.0, wall.storey.as_str()))
                    .collect()
            }
            Self::Roof(plan) => BTreeMap::from([(plan.number, plan.storey.as_str())]),
            Self::Floor(plan) => BTreeMap::from([(plan.number, plan.storey.as_str())]),
            Self::Stair(plan) => BTreeMap::from([(plan.number, plan.storey.as_str())]),
            Self::Canopy(plan) => BTreeMap::from([(plan.number, plan.storey.as_str())]),
            Self::Railing(plan) => BTreeMap::from([(plan.number, plan.storey.as_str())]),
            Self::Timberwall(plan) => BTreeMap::from([(plan.number, plan.storey.as_str())]),
            Self::Window(plan) => BTreeMap::from([(plan.number, plan.storey.as_str())]),
        };
        all.retain(|_, name| !name.is_empty());
        all
    }

    pub fn set_storey(&mut self, units: &BTreeSet<u32>, name: &str) {
        let set = |unit: u32, storey: &mut String| {
            if units.contains(&unit) {
                name.clone_into(storey);
            }
        };
        match self {
            Self::Walls(plan) => {
                let walls = plan.set.walls.iter_mut();
                walls.for_each(|wall| set(wall.id.0, &mut wall.storey));
            }
            Self::Roof(plan) => set(plan.number, &mut plan.storey),
            Self::Floor(plan) => set(plan.number, &mut plan.storey),
            Self::Stair(plan) => set(plan.number, &mut plan.storey),
            Self::Canopy(plan) => set(plan.number, &mut plan.storey),
            Self::Railing(plan) => set(plan.number, &mut plan.storey),
            Self::Timberwall(plan) => set(plan.number, &mut plan.storey),
            Self::Window(plan) => set(plan.number, &mut plan.storey),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::Walls(_) => "walls",
            Self::Roof(_) => "roof",
            Self::Floor(_) => "floor",
            Self::Stair(_) => "stair",
            Self::Canopy(_) => "canopy",
            Self::Railing(_) => "railing",
            Self::Timberwall(_) => "timberwall",
            Self::Window(_) => "windows",
        }
    }

    /// What one unit of it is, as [`Self::numbers`] calls it.
    pub fn unit_kind(&self) -> &'static str {
        match self {
            Self::Walls(_) => "wall",
            Self::Window(_) => "window",
            other => other.kind(),
        }
    }

    /// Whether there is nothing of it without parts, and what to say then.
    pub fn needs_parts(&self) -> Option<Message> {
        match self {
            Self::Walls(_) => Some(Message::new(
                "Nothing of this makes any parts. A wall needs a layer of studs, sheets or battens.",
                "Daraus entstehen keine Teile. Eine Wand braucht eine Schicht aus Ständern, Platten oder Latten.",
            )),
            Self::Roof(plan) => plan.timbers.then(|| {
                Message::new(
                    "These values give no timbers; the roof is too small for them.",
                    "Aus diesen Werten entstehen keine Hölzer; das Dach ist zu klein dafür.",
                )
            }),
            Self::Floor(_) => Some(Message::new(
                "These values give no timbers; the floor is too small for them.",
                "Aus diesen Werten entstehen keine Hölzer; die Decke ist zu klein dafür.",
            )),
            Self::Stair(_) => Some(Message::new(
                "These values give no parts of a stair.",
                "Aus diesen Werten entstehen keine Teile einer Treppe.",
            )),
            Self::Canopy(_) => Some(Message::new(
                "These values give no timbers of a carport.",
                "Aus diesen Werten entstehen keine Hölzer eines Carports.",
            )),
            Self::Railing(_) => Some(Message::new(
                "These values give no parts of a railing.",
                "Aus diesen Werten entstehen keine Teile einer Umwehrung.",
            )),
            Self::Timberwall(_) => Some(Message::new(
                "These values give no timbers of a wall.",
                "Aus diesen Werten entstehen keine Hölzer einer Wand.",
            )),
            Self::Window(_) => Some(Message::new(
                "These values give no window.",
                "Aus diesen Werten entsteht kein Fenster.",
            )),
        }
    }

    pub fn units(&self) -> BTreeSet<u32> {
        match self {
            Self::Walls(plan) => plan.set.walls.iter().map(|wall| wall.id.0).collect(),
            Self::Roof(plan) => BTreeSet::from([plan.number]),
            Self::Floor(plan) => BTreeSet::from([plan.number]),
            Self::Stair(plan) => BTreeSet::from([plan.number]),
            Self::Canopy(plan) => BTreeSet::from([plan.number]),
            Self::Railing(plan) => BTreeSet::from([plan.number]),
            Self::Timberwall(plan) => BTreeSet::from([plan.number]),
            Self::Window(plan) => BTreeSet::from([plan.number]),
        }
    }

    /// Everything in the recipe that has a number of its own. No two constructions share one.
    pub fn numbers(&self) -> BTreeSet<(&'static str, u32)> {
        match self {
            Self::Walls(plan) => {
                let walls = plan.set.walls.iter().map(|wall| ("wall", wall.id.0));
                let openings = plan.set.openings.iter().map(|o| ("opening", o.id.0));
                walls.chain(openings).collect()
            }
            Self::Roof(plan) => BTreeSet::from([("roof", plan.number)]),
            Self::Floor(plan) => BTreeSet::from([("floor", plan.number)]),
            Self::Stair(plan) => BTreeSet::from([("stair", plan.number)]),
            Self::Canopy(plan) => BTreeSet::from([("canopy", plan.number)]),
            Self::Railing(plan) => BTreeSet::from([("railing", plan.number)]),
            Self::Timberwall(plan) => BTreeSet::from([("timberwall", plan.number)]),
            Self::Window(plan) => BTreeSet::from([("window", plan.number)]),
        }
    }

    /// Its units with the others that give them their shape or carry them, each by kind and number.
    pub fn leans_on(&self) -> BTreeSet<Leans> {
        match self {
            Self::Walls(plan) => {
                let junctions = frato_wall::junctions(&plan.set).unwrap_or_default();
                let meets = junctions.iter().flat_map(|own| {
                    let pair = [own.butts.0, own.runs_through.0].map(|id| ("wall", id));
                    [(pair[0], pair[1]), (pair[1], pair[0])]
                });
                let ends = plan.under.iter();
                let ends = ends.map(|link| (("wall", link.wall), ("roof", link.roof)));
                let floors = plan.under_floor.iter().map(
                    |(Automatic(wall, floor) | Manual { wall, floor })| {
                        (("wall", *wall), ("floor", *floor))
                    },
                );
                meets.chain(ends).chain(floors).collect()
            }
            Self::Roof(plan) => {
                let joins = plan.joins.iter();
                joins
                    .map(|join| (("roof", plan.number), ("roof", join.roof)))
                    .collect()
            }
            Self::Floor(plan) => {
                let walls = plan.walls.iter();
                walls
                    .map(|wall| (("floor", plan.number), ("wall", wall.id)))
                    .collect()
            }
            Self::Window(plan) => {
                let opening = plan
                    .opening
                    .map(|id| (("window", plan.number), ("opening", id)));
                opening.into_iter().collect()
            }
            Self::Canopy(plan) => {
                let wall = plan.wall;
                let wall = wall.map(|id| (("canopy", plan.number), ("wall", id)));
                wall.into_iter().collect()
            }
            // A railing around the opening of a stair stands without it as well.
            Self::Stair(_) | Self::Railing(_) | Self::Timberwall(_) => BTreeSet::new(),
        }
    }

    /// The unit a part belongs to; none if the key can be no part of this construction.
    pub fn unit_of(&self, key: &str) -> Option<u32> {
        match self {
            Self::Walls(plan) => plan.wall_of(key),
            Self::Roof(plan) => plan.owns(key).then_some(plan.number),
            Self::Floor(plan) => plan.owns(key).then_some(plan.number),
            Self::Stair(plan) => plan.owns(key).then_some(plan.number),
            Self::Canopy(plan) => plan.owns(key).then_some(plan.number),
            Self::Railing(plan) => plan.owns(key).then_some(plan.number),
            Self::Timberwall(plan) => plan.owns(key).then_some(plan.number),
            Self::Window(plan) => plan.owns(key).then_some(plan.number),
        }
    }

    /// Where slings go by hand.
    pub fn lifts(&self) -> &[HandLift] {
        match self {
            Self::Walls(plan) => &plan.lifts,
            Self::Floor(plan) => &plan.lifts,
            Self::Roof(plan) => &plan.division.lifts,
            Self::Stair(_)
            | Self::Canopy(_)
            | Self::Railing(_)
            | Self::Timberwall(_)
            | Self::Window(_) => &[],
        }
    }

    /// The same, to be changed.
    pub fn lifts_mut(&mut self) -> Option<&mut Vec<HandLift>> {
        match self {
            Self::Walls(plan) => Some(&mut plan.lifts),
            Self::Floor(plan) => Some(&mut plan.lifts),
            Self::Roof(plan) => Some(&mut plan.division.lifts),
            Self::Stair(_)
            | Self::Canopy(_)
            | Self::Railing(_)
            | Self::Timberwall(_)
            | Self::Window(_) => None,
        }
    }

    /// The same with other numbers, for a copy. Whatever `numbers` does not mention keeps its own.
    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        match self {
            Self::Walls(plan) => Self::Walls(plan.renumbered(numbers)),
            Self::Roof(plan) => Self::Roof(Box::new(plan.renumbered(numbers))),
            Self::Floor(plan) => Self::Floor(Box::new(plan.renumbered(numbers))),
            Self::Stair(plan) => Self::Stair(Box::new(plan.renumbered(numbers))),
            Self::Canopy(plan) => Self::Canopy(Box::new(plan.renumbered(numbers))),
            Self::Railing(plan) => Self::Railing(Box::new(plan.renumbered(numbers))),
            Self::Timberwall(plan) => Self::Timberwall(Box::new(plan.renumbered(numbers))),
            Self::Window(plan) => Self::Window(Box::new(plan.renumbered(numbers))),
        }
    }

    /// What the key of a part or joint becomes with these numbers; none if its unit gets none.
    pub fn renamed(&self, key: &str, numbers: &Numbers) -> Option<String> {
        let first = |prefix, kind| {
            let (unit, rest) = key.split_once('/')?;
            Some(format!("{}/{rest}", renumber(unit, prefix, kind, numbers)?))
        };
        match self {
            Self::Walls(_) => WallPlan::renamed(key, numbers),
            Self::Roof(_) => first("r", "roof"),
            Self::Floor(_) => FloorPlan::renamed(key, numbers),
            Self::Stair(_) => first("st", "stair"),
            Self::Canopy(_) => first("c", "canopy"),
            Self::Railing(_) => first("rl", "railing"),
            Self::Timberwall(_) => first("tw", "timberwall"),
            Self::Window(_) => first("win", "window"),
        }
    }

    /// Whether the other recipe differs in nothing but words, such as names, storeys and materials. A material may
    /// still move parts where its weight counts: see [`Built::is_like`].
    pub fn says_the_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Roof(roof), Self::Roof(other)) => roof.is_alike(other),
            (Self::Walls(plan), Self::Walls(other)) => {
                let mut same = plan.clone();
                same.language = other.language;
                same.densities.clone_from(&other.densities);
                for (wall, other) in same.set.walls.iter_mut().zip(&other.set.walls) {
                    wall.name.clone_from(&other.name);
                    wall.storey.clone_from(&other.storey);
                    say_as(&mut wall.layers, &other.layers);
                }
                same == *other
            }
            (Self::Floor(plan), Self::Floor(other)) => {
                let mut same = plan.clone();
                same.language = other.language;
                same.name.clone_from(&other.name);
                same.storey.clone_from(&other.storey);
                same.material.clone_from(&other.material);
                same.densities.clone_from(&other.densities);
                say_as(&mut same.above, &other.above);
                say_as(&mut same.between, &other.between);
                say_as(&mut same.below, &other.below);
                same == *other
            }
            _ => false,
        }
    }

    /// The language of the names of its parts.
    pub fn language(&self) -> Language {
        match self {
            Self::Walls(plan) => plan.language,
            Self::Roof(plan) => plan.language,
            Self::Floor(plan) => plan.language,
            Self::Stair(plan) => plan.language,
            Self::Canopy(plan) => plan.language,
            Self::Railing(plan) => plan.language,
            Self::Timberwall(plan) => plan.language,
            Self::Window(plan) => plan.language,
        }
    }

    fn set_language(&mut self, language: Language) {
        match self {
            Self::Walls(plan) => {
                let walls = plan.set.walls.iter_mut();
                walls.for_each(|wall| wall_layers::translate(&mut wall.layers, language));
                plan.language = language;
            }
            Self::Roof(plan) => {
                let dormers = plan.dormers.iter_mut();
                dormers.for_each(|dormer| wall_layers::translate(&mut dormer.layers, language));
                let RoofLayers {
                    above,
                    between,
                    below,
                    ..
                } = &mut plan.layers;
                let layers = above.iter_mut().chain(between).chain(below);
                wall_layers::translate(layers, language);
                plan.language = language;
            }
            Self::Floor(plan) => {
                let layers = plan.above.iter_mut().chain(&mut plan.between);
                wall_layers::translate(layers.chain(&mut plan.below), language);
                plan.language = language;
            }
            Self::Stair(plan) => plan.language = language,
            Self::Canopy(plan) => plan.language = language,
            Self::Railing(plan) => plan.language = language,
            Self::Timberwall(plan) => plan.language = language,
            Self::Window(plan) => plan.language = language,
        }
    }

    /// The name of the construction.
    pub fn title(&self) -> String {
        match self {
            Self::Walls(plan) => plan.title(),
            Self::Roof(plan) => plan.title(plan.language),
            Self::Floor(plan) => plan.title(plan.language),
            Self::Stair(plan) => plan.title(plan.language),
            Self::Canopy(plan) => plan.title(plan.language),
            Self::Railing(plan) => plan.title(plan.language),
            Self::Timberwall(plan) => plan.title(plan.language),
            Self::Window(plan) => plan.title(plan.language),
        }
    }

    /// The name of a unit, for example `Wall 3`.
    pub fn unit_name(&self, unit: u32) -> Message {
        match self {
            Self::Walls(plan) => Message::new(
                plan.wall_name(unit, Language::English),
                plan.wall_name(unit, Language::German),
            ),
            Self::Roof(plan) => {
                Message::new(plan.title(Language::English), plan.title(Language::German))
            }
            Self::Floor(plan) => {
                Message::new(plan.title(Language::English), plan.title(Language::German))
            }
            Self::Canopy(plan) => {
                Message::new(plan.title(Language::English), plan.title(Language::German))
            }
            Self::Stair(plan) => {
                Message::new(plan.title(Language::English), plan.title(Language::German))
            }
            Self::Railing(plan) => {
                Message::new(plan.title(Language::English), plan.title(Language::German))
            }
            Self::Timberwall(plan) => {
                Message::new(plan.title(Language::English), plan.title(Language::German))
            }
            Self::Window(plan) => {
                Message::new(plan.title(Language::English), plan.title(Language::German))
            }
        }
    }

    /// The recipe after some units were moved; none if it cannot say where they are now.
    pub fn moved(&self, units: &BTreeSet<u32>, motion: &Motion) -> Option<Self> {
        match self {
            Self::Walls(plan) => plan.moved(units, motion).map(Self::Walls),
            Self::Roof(plan) => plan.moved(motion).map(|plan| Self::Roof(Box::new(plan))),
            Self::Floor(plan) => plan.moved(motion).map(|plan| Self::Floor(Box::new(plan))),
            Self::Stair(plan) => plan.moved(motion).map(|plan| Self::Stair(Box::new(plan))),
            Self::Canopy(plan) => plan.moved(motion).map(|plan| Self::Canopy(Box::new(plan))),
            Self::Railing(plan) => plan.moved(motion).map(|plan| Self::Railing(Box::new(plan))),
            Self::Timberwall(plan) => plan
                .moved(motion)
                .map(|plan| Self::Timberwall(Box::new(plan))),
            Self::Window(plan) => plan.moved(motion).map(|plan| Self::Window(Box::new(plan))),
        }
    }

    /// The recipe without some units; none if nothing is left.
    pub fn without(&self, units: &BTreeSet<u32>) -> Option<Self> {
        match self {
            Self::Walls(plan) => plan.without(units).map(Self::Walls),
            Self::Roof(plan) => (!units.contains(&plan.number)).then(|| self.clone()),
            Self::Floor(plan) => (!units.contains(&plan.number)).then(|| self.clone()),
            Self::Stair(plan) => (!units.contains(&plan.number)).then(|| self.clone()),
            Self::Canopy(plan) => (!units.contains(&plan.number)).then(|| self.clone()),
            Self::Railing(plan) => (!units.contains(&plan.number)).then(|| self.clone()),
            Self::Timberwall(plan) => (!units.contains(&plan.number)).then(|| self.clone()),
            Self::Window(plan) => (!units.contains(&plan.number)).then(|| self.clone()),
        }
    }

    /// The layers of its units: what each is, and how the keys of its parts begin.
    fn layers(&self) -> Vec<(LayerIs, String)> {
        match self {
            Self::Walls(plan) => {
                // The part of a wall above a level plate has its own keys for the same layers.
                let of = |wall: &Wall, half: char| {
                    told_apart(&format!("w{}/{half}", wall.id.0), &wall.layers)
                };
                let walls = plan.set.walls.iter();
                walls
                    .flat_map(|wall| ['l', 'g'].into_iter().flat_map(|half| of(wall, half)))
                    .collect()
            }
            Self::Roof(plan) => {
                let walls = |dormer: &DormerPlan| {
                    let key = plan.dormer_key(dormer);
                    let of = |wall: u32| told_apart(&format!("{key}w{wall}/l"), &dormer.layers);
                    (1..=3).flat_map(of).collect::<Vec<_>>()
                };
                let layers = plan.layer_units().into_iter();
                let layers = layers.flat_map(|(unit, layers)| told_apart(&unit, layers));
                let walls = plan.dormers.iter().flat_map(walls);
                walls.chain(layers).collect()
            }
            Self::Stair(_)
            | Self::Canopy(_)
            | Self::Railing(_)
            | Self::Timberwall(_)
            | Self::Window(_) => Vec::new(),
            Self::Floor(plan) => [('a', &plan.above), ('u', &plan.below)]
                .into_iter()
                .flat_map(|(side, layers)| told_apart(&format!("f{}/{side}", plan.number), layers))
                .collect(),
        }
    }

    /// The values for the window. `parts` says which element each key became.
    pub fn view(
        &self,
        parts: &BTreeMap<String, ElementId>,
        apart: &[BuiltElement],
        numbers: &ElementNumbers,
    ) -> Value {
        match self {
            Self::Walls(plan) => plan.view(parts, apart, numbers),
            Self::Roof(plan) => plan.view(parts, apart, numbers),
            Self::Floor(plan) => plan.view(parts, apart, numbers),
            Self::Stair(plan) => plan.view(),
            Self::Canopy(plan) => plan.view(),
            Self::Railing(plan) => plan.view(),
            Self::Timberwall(plan) => plan.view(parts),
            Self::Window(plan) => plan.view(),
        }
    }
}

/// What a layer is, wherever it stands in the list: how the keys of all layers of its unit begin, whether
/// it lies inside the framing, its role, and the how many-th of these it is, counted from the framing.
type LayerIs = (String, bool, LayerRole, usize);

fn told_apart(unit: &str, layers: &[Layer]) -> Vec<(LayerIs, String)> {
    let is_framing = |layer: &Layer| layer.role == LayerRole::Framing;
    let framing = layers.iter().position(is_framing).unwrap_or(0);
    let mut inner = Vec::new();
    let mut rest = Vec::new();
    for (place, layer) in layers.iter().enumerate() {
        let side = if place < framing {
            &mut inner
        } else {
            &mut rest
        };
        side.push((place, layer.role));
    }
    inner.reverse();
    let mut all = Vec::with_capacity(layers.len());
    for (is_inner, side) in [(true, inner), (false, rest)] {
        for (count, (place, role)) in side.iter().enumerate() {
            let same = side.iter().take(count).filter(|(_, other)| other == role);
            let is = (unit.to_owned(), is_inner, *role, same.count());
            all.push((is, format!("{unit}{place}")));
        }
    }
    all
}

/// How the keys of a layer began before a change, and how they begin now; none for a layer that is gone.
/// Layers that have nothing new are not mentioned. So the studs of a wall stay the same studs when it
/// gets another lining.
pub(crate) fn moved_layers<'a>(
    before: impl Iterator<Item = &'a Recipe>,
    after: impl Iterator<Item = &'a Recipe>,
) -> HashMap<String, Option<String>> {
    let now: HashMap<LayerIs, String> = after.flat_map(Recipe::layers).collect();
    let pairs = before.flat_map(Recipe::layers).filter_map(|(is, was)| {
        let now = now.get(&is);
        (now != Some(&was)).then(|| (was, now.cloned()))
    });
    pairs.collect()
}

/// Sorts out which units belong to one construction, after every change of a recipe, and lets those
/// that lean on others follow them: walls their neighbours and their roof, windows their openings, joists on walls
/// the wall.
/// `before` are the recipes as they were, `aged` the roofs with parts of another version (see `former.rs`), `along`
/// says what went along with the change already. What stayed where it was over walls that went aside is in the notes, and
/// comes back so that more can be said of it.
pub(crate) fn settled(
    mut plans: Plans,
    building: &crate::building::Building,
    before: &[&Recipe],
    aged: &BTreeSet<u32>,
    along: Vec<Message>,
    notes: &mut Vec<Message>,
) -> Result<(Plans, Option<LeftBehind>), Message> {
    // A copy has its marks only once its new numbers have been assigned.
    plans.building = building.structure();
    // When the plane changes, decide whether neighbours still meet on their new feet.
    // In a horizontal move the neighbours must instead set the new endpoints first.
    let refit = before.iter().any(|r| {
        matches!(r, Recipe::Floor(f) if f.slope.is_some()
        && !crate::floors::floors_of(&plans).any(|now| now.number==f.number && now.slope==f.slope))
    });
    if refit {
        crate::floor_follow::follow(&mut plans, before, notes);
    }
    let left = neighbours::follow(&mut plans, before, notes);
    notes.extend(along);
    if !refit {
        crate::floor_follow::follow(&mut plans, before, notes);
    }
    if !building.is_empty() && plans.values().any(|p| matches!(&p.recipe, Recipe::Walls(plan) if
        plan.set.walls.iter().any(|w| building.mark("wall",w.id.0).is_none()
            && !before.iter().any(|r| matches!(r,Recipe::Walls(old) if old.wall(w.id.0).is_some()))))) {
        notes.push(Message::new(
            "Check the butt joints of the new walls against the old walls.",
            "Stöße der neuen Wände an den Bestand prüfen.",
        ));
    }
    let mut plans = wall_plan::regrouped(plans, before);
    storeys::line_up_changed(&mut plans, before);
    storey_names::settle_in(&mut plans, before);
    roof_joins::follow(&mut plans, notes);
    window_follow::follow(&mut plans, before, notes)?;
    gables::follow(&mut plans, before, aged, notes)?;
    floor_edge::hang_skirts(&mut plans);
    storey_lap::lap(&mut plans);
    canopies::off_the_wall(&mut plans, before, notes);
    floor_girders::settle(&mut plans, before, &BTreeSet::new(), notes)?;
    let plans = floor_walls::look_around(plans, before, None, notes);
    let mut plans = roof_layers::look_around(plans);
    foot_battens::settle(&mut plans);
    if let Some(message) = crate::floor_limits::conflict(&plans, before) {
        return Err(message);
    }
    Ok((plans, left))
}
