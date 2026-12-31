//! A roof as a construction: the outline with the values of every side, and the rules for its timbers.
//! What `frato-roof` works out from them becomes elements and joints with the words a carpenter uses.
//! See `recipe.rs`.

pub(crate) mod ties;
mod trimmers;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use frato_command::{Language, Message};
use frato_geom::{DVec2, DVec3, Frame};
use frato_roof::{
    Abutment, Around, Break, Connection, Cover, CutReason, Dormer, Eaves, End, Face, Framing,
    FramingRules, Gap, Key, LineKind, Loop, MAX_ABUTMENTS, Member, Note, Opening, OpeningKind,
    PurlinPlace, RidgeTimber, Role, Roof, RoofError, RoofLayers, Side, What, eaves_height,
    frame_around, solve,
};
use frato_timber::{
    Birdsmouth, Element, ElementId, HalfLap, JointParams, Model, ModelError, Notch, PlaneCut,
    Recess, RecessSide, RidgeCut, Section, Trim,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::dormers::DormerPlan;
use crate::element_numbers::ElementNumbers;
use crate::elements::{BuiltElement, Densities};
use crate::recipe::{Built, BuiltJoint, BuiltPart, Motion, Numbers, renumber, say_as};
use crate::rectangle;
use crate::roof_elements::RoofDivision;
use crate::roof_joins::{Covered, Join, MAX_COVERED};
use crate::roof_layers::Supports;
use crate::roof_openings::surface_at;
use crate::specs::t;
use crate::wall_outline::{BEND, LEVEL};

/// The longest name and material, in characters.
pub(crate) const MAX_WORD: usize = 80;
/// A side of a new outline can only be an old one if it runs the same way, within 45 degrees.
const ALONGSIDE: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// The values of one roof.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoofPlan {
    pub number: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    /// Of the names that parts get. They are data of the drawing, not of the window.
    #[serde(default)]
    pub language: Language,
    /// Of the outer edge of the wall plates, anticlockwise, beginning with the side of the lowest
    /// number. Side `k` runs from corner `k` to the next one.
    pub corners: Vec<DVec2>,
    pub sides: Vec<RoofSide>,
    /// The number for the next new side; none is used twice.
    pub next_side: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dormers: Vec<DormerPlan>,
    /// The main roofs it ends at.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joins: Vec<Join>,
    /// What lies under its side roofs; follows from their joins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covered: Vec<Covered>,
    pub rules: FramingRules,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_ties: Vec<String>,
    /// Relative keys from the construction, never a second record in the file.
    #[serde(skip)]
    pub deleted_timbers: BTreeSet<String>,
    /// On, between and below the rafters.
    #[serde(default, skip_serializing_if = "RoofLayers::is_empty")]
    pub layers: RoofLayers,
    /// How it is taken apart into elements that are built and carried one by one.
    #[serde(default, skip_serializing_if = "RoofDivision::is_empty")]
    pub division: RoofDivision,
    pub material: String,
    /// What the drawing says of the weight of its materials.
    #[serde(default, skip_serializing_if = "Densities::is_empty")]
    pub densities: Densities,
    /// Typed for energy advice, W/(m²K); goes before what the layers give.
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub u_value: Option<f64>,
    /// Typed for energy advice, kg/m².
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub mass: Option<f64>,
    /// Without timbers there are only the surfaces.
    pub timbers: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct RoofSide {
    /// Stays with the side while the outline changes.
    pub id: u32,
    /// A plumb end without a surface. The other values wait for the day it is no gable any more.
    pub gable: bool,
    pub level: Level,
    /// Radians.
    pub pitch: f64,
    /// Over the eaves of this side.
    pub overhang: f64,
    /// Over this gable, for the surfaces beside it.
    pub verge: f64,
    #[serde(default, rename = "break", skip_serializing_if = "Option::is_none")]
    pub bend: Option<Bend>,
}

/// The height of a side, by what it was given.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Level {
    /// The top of the wall, or of the floor on it; the plate lies on it.
    Wall(f64),
    /// The top of the plate.
    Plate(f64),
    /// The upper edge of the rafters over the outer edge of the plate.
    Rafter(f64),
}

impl Level {
    pub fn raised(self, by: f64) -> Self {
        match self {
            Self::Wall(z) => Self::Wall(z + by),
            Self::Plate(z) => Self::Plate(z + by),
            Self::Rafter(z) => Self::Rafter(z + by),
        }
    }

    /// Whether two sides lie at one height, so that the one can go on in the other.
    pub fn goes_on(self, other: Self) -> bool {
        let height = |level| match level {
            Self::Wall(z) | Self::Plate(z) | Self::Rafter(z) => z,
        };
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
            && (height(self) - height(other)).abs() <= LEVEL
    }
}

/// From a height upwards the side has another pitch: a mansard, or with a steeper one a sprocket.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Bend {
    /// How much higher the upper edge of the rafters is at the break than over the edge of the plate.
    pub above: f64,
    pub pitch: f64,
}

/// A word of `frato-roof` as the lists show it.
pub(crate) fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

fn unfit(error: &ModelError) -> Message {
    Message::from(error)
}

/// What a line of the roof is called in answers and views.
pub(crate) fn line_key(kind: LineKind) -> &'static str {
    match kind {
        LineKind::Eaves => "eaves",
        LineKind::Verge => "verge",
        LineKind::Ridge => "ridge",
        LineKind::TopEdge => "top_edge",
        LineKind::Hip => "hip",
        LineKind::RidgeHip => "ridge_hip",
        LineKind::Valley => "valley",
        LineKind::Break => "break",
        LineKind::Wall => "wall",
    }
}

/// Part of the keys of joints, which are kept in files.
fn reason_key(reason: CutReason) -> &'static str {
    match reason {
        CutReason::Eaves => "eaves",
        CutReason::Ridge => "ridge",
        CutReason::Break => "break",
        CutReason::Verge => "verge",
        CutReason::Wall => "wall",
        CutReason::Jack => "jack",
        CutReason::Junction => "junction",
        CutReason::Backing => "backing",
        CutReason::Mitre => "mitre",
        CutReason::Opening => "opening",
        CutReason::Roof => "roof",
    }
}

pub(crate) fn end(end: End) -> frato_timber::End {
    match end {
        End::Start => frato_timber::End::Start,
        End::End => frato_timber::End::End,
    }
}

fn face(face: Face) -> frato_timber::Face {
    match face {
        Face::YMin => frato_timber::Face::YMin,
        Face::YMax => frato_timber::Face::YMax,
        Face::ZMin => frato_timber::Face::ZMin,
        Face::ZMax => frato_timber::Face::ZMax,
    }
}

/// Openings up to and including 2.5 square metres each are measured
/// over when a roof is measured by area, and larger ones are taken off: VOB part C, DIN 18338,
/// section 5; the wording of the standard was not opened for this.
pub fn measured_over(area: f64) -> bool {
    // In mm²: allow 0.001 m² in favour of measuring over, including round-off
    // from projecting the corners at the limit.
    area <= 2_500_000.0 + 1000.0 + 1e-6
}

/// What an opening takes from the roof surface it lies in, in square millimetres. A window is measured on
/// the surface; a chimney is measured level, so it takes more of a sloping one.
pub fn opening_area(opening: &Opening, pitch: f64) -> f64 {
    let level = opening.width * opening.length;
    match opening.kind {
        OpeningKind::Window => level,
        OpeningKind::Chimney => level / pitch.cos().max(f64::EPSILON),
    }
}

/// Height at the high end of a roof line, on a face offset normally by `face`.
/// At the ridge the finished planes meet beside the bare ridge: weight each
/// vertical offset by the opposite slope.
pub(crate) fn line_height(roof: &Roof, line: &frato_roof::Line, face: f64) -> Option<f64> {
    let a = roof.surfaces.get(line.surface)?.pitch;
    let rise = |pitch: f64| face / pitch.cos().max(1e-3);
    let mut above = rise(a);
    if line.kind == LineKind::Ridge
        && let Some(other) = line.other.and_then(|i| roof.surfaces.get(i))
    {
        let b = other.pitch;
        let sum = a.tan() + b.tan();
        if a != b && sum > 1e-10 {
            above = (b.tan() * above + a.tan() * rise(b)) / sum;
        }
    }
    Some(line.start.z.max(line.end.z) + above)
}

impl RoofPlan {
    /// The name the user gave the roof, or its number.
    pub fn title(&self, language: Language) -> String {
        if self.name.is_empty() {
            format!("{} {}", t("Roof", "Dach").get(language), self.number)
        } else {
            self.name.clone()
        }
    }

    /// Whether another plan of this roof makes the same timbers and layers and only calls them something else.
    pub fn is_alike(&self, other: &Self) -> bool {
        let mut same = self.clone();
        same.name.clone_from(&other.name);
        same.storey.clone_from(&other.storey);
        same.material.clone_from(&other.material);
        same.densities.clone_from(&other.densities);
        same.language = other.language;
        let (own, others) = (&mut same.layers, &other.layers);
        say_as(&mut own.above, &others.above);
        say_as(&mut own.between, &others.between);
        say_as(&mut own.below, &others.below);
        for (dormer, other) in same.dormers.iter_mut().zip(&other.dormers) {
            say_as(&mut dormer.layers, &other.layers);
        }
        same == *other
    }

    /// The number of the side at this place of the outline.
    pub fn side_id(&self, index: usize) -> u32 {
        self.sides.get(index).map_or(0, |side| side.id)
    }

    /// `frato-roof` counts the sides from 0 and names them from 1.
    fn named_from_one(&self, index: usize) -> usize {
        (self.side_id(index) as usize).saturating_sub(1)
    }

    pub fn refusal(&self, error: RoofError) -> Message {
        if let RoofError::OverhangSwallowsSide { side } = &error
            && let Some(message) = self.halves_apart(*side)
        {
            return message;
        }
        let error = error.renumbered(|side| self.named_from_one(side));
        Message::new(error.to_string(), error.german())
    }

    /// Why the roof does not close where a side goes on in the next one with a slight bend: the two halves lie at different
    /// heights, or only one of them is a gable.
    fn halves_apart(&self, side: usize) -> Option<Message> {
        let count = self.corners.len().max(1);
        let at = |index: usize| self.corners.get(index % count).copied().unwrap_or_default();
        let run = |index: usize| (at(index + 1) - at(index)).normalize_or_zero();
        let of = |index: usize| self.sides.get(index % count);
        [side + count - 1, side].into_iter().find_map(|index| {
            let (one, other) = (of(index)?, of(index + 1)?);
            let (way, next) = (run(index), run(index + 1));
            let is_bend = way.perp_dot(next).abs() < BEND && way.dot(next) > 0.0;
            let is_level = one.level.goes_on(other.level);
            if !is_bend || is_level && one.gable == other.gable {
                return None;
            }
            let [(en, de), (remedy, remedy_de)] = if is_level {
                [
                    ("only one of them is a gable", "nur eine davon ist ein Giebel"),
                    ("Make both eaves or both gables", "Beide als Traufe oder beide als Giebel wählen"),
                ]
            } else {
                [
                    ("they lie at different heights", "sie liegen verschieden hoch"),
                    (
                        "Give the walls below them one height, or make a roof of its own over each part",
                        "Den Wänden darunter eine Höhe geben oder über jeden Teil ein eigenes Dach setzen",
                    ),
                ]
            };
            let (a, b) = (one.id, other.id);
            Some(Message::new(
                format!("sides {a} and {b} go on in each other with a slight bend, but {en}, so the roof does not close there. {remedy}"),
                format!("Die Seiten {a} und {b} gehen mit einem leichten Knick ineinander über, aber {de}. Dort schließt sich das Dach nicht. {remedy_de}."),
            ))
        })
    }

    pub(crate) fn remark(&self, note: Note) -> Message {
        let note = note.renumbered(|side| self.named_from_one(side));
        Message::new(capital(&note.to_string()), note.german())
    }

    /// The depth of the rafter above the plate ("Obholz"), square to the rafter. Without a plate the
    /// rafter lies on the wall as a whole.
    pub fn above_plate(&self, pitch: f64) -> f64 {
        if self.rules.plate.is_some() {
            self.rules.above_plate(pitch)
        } else {
            self.rules.rafter.height
        }
    }

    /// The top of the plate of a side.
    pub fn plate_top(&self, side: &RoofSide) -> f64 {
        match side.level {
            Level::Wall(z) => z + self.rules.plate.map_or(0.0, |plate| plate.height),
            Level::Plate(z) => z,
            Level::Rafter(z) => z - eaves_height(0.0, self.above_plate(side.pitch), side.pitch),
        }
    }

    /// The upper edge of the rafters over the outer edge of the plate of a side.
    pub fn rafter_top(&self, side: &RoofSide) -> f64 {
        match side.level {
            Level::Rafter(z) => z,
            _ => {
                let above = self.above_plate(side.pitch);
                eaves_height(self.plate_top(side), above, side.pitch)
            }
        }
    }

    /// The outline as `frato-roof` knows it, without other roofs.
    pub fn outline(&self) -> frato_roof::RoofPlan {
        let sides = self.sides.iter().map(|side| {
            if side.gable {
                return Side::Gable {
                    overhang: side.verge,
                };
            }
            let height = self.rafter_top(side);
            let bend = side.bend.iter().map(|bend| Break {
                height: height + bend.above,
                pitch: bend.pitch,
            });
            Side::Eaves(Eaves {
                height,
                pitch: side.pitch,
                overhang: side.overhang,
                breaks: bend.collect(),
            })
        });
        frato_roof::RoofPlan {
            outline: Loop {
                corners: self.corners.clone(),
                sides: sides.collect(),
            },
            courtyards: Vec::new(),
        }
    }

    /// The surfaces the timbers are laid under: those of a side roof run on under the main roof, those of a
    /// main roof go through under its side roofs.
    pub fn whole(&self) -> Result<Roof, Message> {
        let outline = self.outline().running_on(&self.abutments());
        let roof = outline.and_then(|outline| solve(&outline));
        roof.map_err(|error| self.refusal(error))
    }

    /// The places in the outline of the sides where a surface ends at its top with none behind it: the
    /// high side of a shed roof.
    pub fn high_sides(&self) -> Result<BTreeSet<usize>, Message> {
        let roof = self.whole()?;
        let tops = roof.lines.iter().filter(|l| l.kind == LineKind::TopEdge);
        Ok(tops.filter_map(|line| line.plumb_side).collect())
    }

    /// A shed may end in a sloping verge instead of a level edge over the high wall.
    pub fn missing_ridge_purlin(&self, whole: &Roof) -> Option<Message> {
        let wanted = self.timbers && matches!(self.rules.ridge, RidgeTimber::Purlin(_));
        let shed = self.sides.iter().filter(|side| !side.gable).count() == 1;
        if !wanted
            || !shed
            || whole
                .lines
                .iter()
                .any(|line| line.kind == LineKind::TopEdge)
        {
            return None;
        }
        let n = self.number;
        Some(Message::new(
            format!(
                "Roof {n}: no ridge purlin was laid. The shed roof has no level edge at the top."
            ),
            format!(
                "Dach {n}: Keine Firstpfette verlegt. Das Pultdach hat oben keine waagerechte Kante."
            ),
        ))
    }

    /// The surfaces and lines that one sees.
    pub fn roof(&self) -> Result<Roof, Message> {
        self.seen(self.whole()?)
    }

    /// What one sees of the whole surfaces.
    fn seen(&self, whole: Roof) -> Result<Roof, Message> {
        if self.joins.is_empty() && self.covered.is_empty() {
            return Ok(whole);
        }
        let roof = whole.ending_at(&self.abutments());
        let roof = roof.and_then(|roof| roof.below(&self.covers()));
        roof.map_err(|error| self.refusal(error))
    }

    /// The timbers under the whole surfaces in one piece; none if the roof is to have none.
    pub fn framing(&self, whole: &Roof) -> Result<Framing, Message> {
        if self.timbers {
            self.framing_of(whole)
        } else {
            Ok(Framing::default())
        }
    }

    fn relative(&self, key: Key) -> String {
        key.text(|side| self.side_id(side))
    }

    pub(crate) fn loose(model: &Model, owned: impl Iterator<Item = ElementId>) -> Vec<&Element> {
        let owned: BTreeSet<_> = owned.collect();
        model
            .elements()
            .filter_map(|(id, e)| (!owned.contains(&id) && e.section().is_some()).then_some(e))
            .collect()
    }

    /// Only the first piece keeps the key. A remaining rafter may have been
    /// shifted sideways; without the first piece require the original line.
    pub(crate) fn continuations<'a>(
        free: &'a [&Element],
        member: &'a Member,
        first: Option<&'a Element>,
        length: f64,
    ) -> impl Iterator<Item = (DVec3, Member)> + 'a {
        let frame = first.map_or(member.frame, |e| e.frame);
        let start = first.map_or(0., Element::length);
        free.iter().filter_map(move |other| {
            let at = frame.point_to_local(other.frame.origin());
            if at.x < start - 0.001
                || at.x >= length - 0.001
                || at.x + other.length() > length + 0.001
                || at.z.abs() > 0.001
            {
                return None;
            }
            let piece = Self::support(member, other)?;
            let fits = match first {
                Some(is) => {
                    other.attributes.name == is.attributes.name
                        && other.attributes.group == is.attributes.group
                        && other.attributes.subgroup == is.attributes.subgroup
                        && other.section() == is.section()
                }
                None => at.y.abs() <= 0.001 && piece.section == member.section,
            };
            fits.then_some((at, piece))
        })
    }

    /// Keep the roof number out of these keys: a copy gets a new number.
    pub(crate) fn remember_deletions<'a>(
        &mut self,
        keys: impl Iterator<Item = &'a str>,
        model: &Model,
        owned: impl Iterator<Item = ElementId>,
    ) -> bool {
        let prefix = format!("r{}/", self.number);
        let mut deleted: BTreeSet<_> = keys
            .filter_map(|key| {
                let local = key.strip_prefix(&prefix)?;
                self.layer_side(key).is_none().then(|| local.to_owned())
            })
            .collect();
        if !deleted.is_empty()
            && self.check().is_ok()
            && let Ok(framing) = self.whole().and_then(|roof| self.framing(&roof))
        {
            let loose = Self::loose(model, owned);
            for member in &framing.members {
                let key = self.relative(member.key);
                let mut pieces = Self::continuations(&loose, member, None, member.length);
                if deleted.contains(&key) && pieces.next().is_some() {
                    deleted.remove(&key);
                }
            }
        }
        if self.deleted_timbers == deleted {
            return false;
        }
        self.deleted_timbers = deleted;
        true
    }

    /// What is absent from the job but must stay in the design for joints and numbering.
    pub(crate) fn missing_members(&self, framing: &Framing) -> HashSet<Key> {
        let blocked: BTreeSet<_> = self.blocked_ties.iter().collect();
        let mut missing: HashSet<_> = framing
            .tie_sites
            .iter()
            .filter(|site| blocked.contains(&self.relative(site.key)))
            .flat_map(|site| site.boards.iter().copied())
            .collect();
        if !self.deleted_timbers.is_empty() {
            let keys = framing.members.iter().map(|member| member.key);
            missing.extend(keys.filter(|key| self.deleted_timbers.contains(&self.relative(*key))));
        }
        missing
    }

    /// The way that its length is measured: along the ridge, which runs with the eaves if there are none across it, else
    /// square to the gables. A roof without such a ridge, as a hipped one, has none; there the first side counts.
    pub fn lengthways(&self) -> Option<DVec2> {
        let nexts = self.corners.iter().cycle().skip(1);
        let sides = self.corners.iter().zip(nexts).zip(&self.sides);
        let sides = sides.map(|((from, to), side)| (side.gable, (*to - *from).normalize_or_zero()));
        let sides: Vec<(bool, DVec2)> = sides.collect();
        let one_way = |gable: bool| {
            let mut ways = sides.iter().filter(|own| own.0 == gable).map(|own| own.1);
            let first = ways.next()?;
            ways.all(|way| way.perp_dot(first).abs() < 1e-3)
                .then_some(first)
        };
        one_way(false).or_else(|| Some(one_way(true)?.perp()))
    }

    /// Whether two rafters stand side by side under it; nothing if it cannot be framed.
    pub fn has_rafters(&self) -> Option<bool> {
        let framing = self.framing_of(&self.whole().ok()?).ok()?;
        let is_rafter = |member: &&Member| matches!(member.role, Role::Rafter | Role::HipJack);
        let rafters = framing.members.iter().filter(is_rafter);
        let rafters =
            rafters.map(|own| (own.frame, own.length, own.section.width, own.section.height));
        Some(rectangle::are_side_by_side(&self.corners, rafters))
    }

    /// The least width of the ridge purlin with a seat for both sides, if one has none or a short one now.
    pub fn wider_ridge(&self) -> Option<f64> {
        let framing = self.framing(&self.whole().ok()?).ok()?;
        framing.notes.iter().find_map(|note| match note {
            Note::ShortSeats { width, .. } => *width,
            _ => None,
        })
    }

    fn framing_of(&self, whole: &Roof) -> Result<Framing, Message> {
        let dormers = self.dormers_in_roof();
        let (abutments, covers) = (self.abutments(), self.covers());
        let around = self.around(&dormers, &abutments, &covers);
        let framing = frame_around(whole, &self.rules, &around);
        framing.map_err(|error| self.unframed(error, whole))
    }

    /// Why there are no timbers or layers.
    pub(crate) fn unframed(&self, error: RoofError, whole: &Roof) -> Message {
        let low = match error {
            RoofError::DormerTooLow { dormer, .. } => self.too_low(dormer, whole),
            _ => None,
        };
        low.unwrap_or_else(|| self.refusal(error))
    }

    /// What there is in the roof and beside it.
    pub fn around<'a>(
        &'a self,
        dormers: &'a [Dormer],
        abutments: &'a [Abutment],
        covers: &'a [Cover],
    ) -> Around<'a> {
        Around {
            openings: &self.openings,
            dormers,
            abutments,
            covers,
            joints: None,
            rafter_at: None,
        }
    }

    /// Whether the openings and dormers fit into the roof and its timbers, even if it is to have none yet.
    pub fn check_openings(&self) -> Result<(), Message> {
        self.framing_of(&self.whole()?).map(drop)
    }

    /// A file may hold anything.
    fn check(&self) -> Result<(), Message> {
        let ids: BTreeSet<u32> = self.sides.iter().map(|side| side.id).collect();
        let numbered = ids.len() == self.sides.len()
            && !ids.contains(&0)
            && ids.last().is_none_or(|last| *last < self.next_side);
        let openings: BTreeSet<u32> = self.openings.iter().map(|opening| opening.id).collect();
        let numbered = numbered && openings.len() == self.openings.len() && !openings.contains(&0);
        let dormers: BTreeSet<u32> = self.dormers.iter().map(|dormer| dormer.id).collect();
        let numbered = numbered && dormers.len() == self.dormers.len() && !dormers.contains(&0);
        let numbered = numbered && self.division.is_sound();
        let is_small = self.joins.len() <= MAX_ABUTMENTS && self.covered.len() <= MAX_COVERED;
        let layers = [&self.layers.above, &self.layers.between, &self.layers.below];
        let layers = layers.into_iter().flatten();
        let mut words = [&self.name, &self.material]
            .into_iter()
            .chain(layers.flat_map(|layer| [&layer.name, &layer.material, &layer.fill]));
        if numbered && is_small && words.all(|word| is_word(word)) {
            return Ok(());
        }
        Err(Message::new(
            "The values of the roof do not fit together.",
            "Die Werte des Daches passen nicht zusammen.",
        ))
    }

    pub fn build(&self) -> Result<Built, Message> {
        self.build_on(|_, _| Ok(Supports::new()))
    }

    /// Keep the recipe's members as the reference for hand edits. Only the layers
    /// see the rafters as they will stand after the edit.
    pub fn build_on(
        &self,
        retained: impl FnOnce(&[Member], &[BuiltPart]) -> Result<Supports, Message>,
    ) -> Result<Built, Message> {
        self.check()?;
        self.check_ceiling()?;
        let whole = self.whole()?;
        let mut output = self.output(&whole)?;
        let framing = &output.framing;
        let missing = self.missing_ridge_purlin(&whole);
        let roof = self.seen(whole.clone())?;
        // Along the side, into the house, and up from the plate. Where a rafter stands is said anew
        // for every pitch, but not from which corner and height it is measured.
        let nexts = self.corners.iter().cycle().skip(1);
        let mut anchors = Vec::with_capacity(self.sides.len());
        for ((side, from), to) in self.sides.iter().zip(&self.corners).zip(nexts) {
            let along = (*to - *from).normalize_or_zero();
            let origin = from.extend(self.plate_top(side));
            let anchor = Frame::new(origin, along.extend(0.0), along.perp().extend(0.0))
                .map_err(|error| unfit(&ModelError::Geometry(error)))?;
            anchors.push(anchor);
        }
        let fronts = self.fronts(&roof);
        let group = self.title(self.language);
        let mut keys = Vec::with_capacity(framing.members.len());
        let mut parts = Vec::with_capacity(framing.members.len());
        for member in &framing.members {
            let key = member.key.text(|side| self.side_id(side));
            let section = Section::Rect {
                width: member.section.width,
                height: member.section.height,
            };
            let mut element =
                Element::beam(member.frame, section, member.length).map_err(|e| unfit(&e))?;
            let attributes = &mut element.attributes;
            attributes.name = if matches!(member.key.what, What::PairedTie(..)) {
                self.subgroup(&member.key)
            } else {
                match self.language {
                    Language::English => capital(member.role.name()),
                    Language::German => member.role.german().to_owned(),
                }
            };
            attributes.group.clone_from(&group);
            attributes.subgroup = self.subgroup(&member.key);
            attributes.material.clone_from(&self.material);
            let anchor = match member.key.dormer {
                Some(dormer) => fronts.get(&dormer),
                None => anchors.get(member.key.side.0),
            };
            let Some(anchor) = anchor else {
                return Err(self.refusal(RoofError::Unsolved));
            };
            parts.push(BuiltPart {
                key: format!("r{}/{key}", self.number),
                element,
                anchor: *anchor,
                // A section changed about its centre was not moved by hand.
                hold: if matches!(member.key.what, What::PairedTie(..)) {
                    DVec2::splat(0.5)
                } else {
                    DVec2::ZERO
                },
                run: None,
            });
            keys.push(key);
        }
        let changed = retained(&framing.members, &parts)?;
        let whole_battens = output.covering.battens.clone();
        let omitted = self.lay_on(&whole, &mut output, &changed)?;
        let elements = self.built_elements(&whole, &output);
        let framing = &output.framing;
        let mut seen: HashMap<String, u32> = HashMap::new();
        let mut joints = Vec::with_capacity(framing.connections.len());
        for connection in &framing.connections {
            let Some((key, params)) = joint(connection, &framing.members, &keys) else {
                return Err(self.refusal(RoofError::Unsolved));
            };
            // A timber may be cut several times for the same reason.
            let count = seen.entry(key.clone()).or_insert(0);
            *count += 1;
            let again = if *count > 1 {
                format!("+{count}")
            } else {
                String::new()
            };
            joints.push(BuiltJoint {
                key: format!("r{}/{key}{again}", self.number),
                params,
            });
        }
        let notes = roof.notes.iter().chain(&framing.notes);
        let dormers = self.placed(&roof).flat_map(|dormer| dormer.outlines());
        let outlines = roof.surfaces.iter().map(|s| s.polygon.clone());
        let outlines = outlines.chain(dormers);
        let mut built = Built {
            parts,
            joints,
            notes: notes.map(|note| self.remark(note.clone())).collect(),
            elements,
            outlines: outlines.collect(),
            ..Built::default()
        };
        if self.timbers {
            self.build_dormers(&roof, framing, &mut built)?;
            let around = (&anchors[..], &fronts);
            self.build_layers(&output.covering, around, &whole_battens, &mut built)?;
            built.notes.extend(omitted);
            (built.said_once, built.large) = (output.said, output.large);
            self.join_trimmers(framing, &mut built)?;
            self.join_ties(framing, &mut built)?;
            built.said_once.extend(missing);
        }
        Ok(built)
    }

    /// The fronts of the dormers: what was moved by hand on one goes with it.
    fn fronts(&self, roof: &Roof) -> BTreeMap<u32, Frame> {
        let fronts = self.placed(roof).filter_map(|dormer| {
            let shape = &dormer.shape;
            let (right, uphill) = (shape.right.extend(0.0), shape.uphill.extend(0.0));
            let front = Frame::new(shape.foot, right, uphill).ok()?;
            Some((dormer.plan.id, front))
        });
        fronts.collect()
    }

    /// Rafters go with their side, the rest by what it is.
    fn subgroup(&self, key: &Key) -> String {
        let dormer = key.dormer.map(Gap::Dormer);
        let of_gap = |gap: Gap| {
            let (word, number) = match gap {
                Gap::Opening(number) => (t("Opening", "Öffnung"), number),
                Gap::Dormer(number) => (t("Dormer", "Gaube"), number),
            };
            format!("{} {number}", word.get(self.language))
        };
        if let Some(dormer) = dormer {
            return of_gap(dormer);
        }
        let name = match key.what {
            What::Opening(gap, _) => return of_gap(gap),
            What::Rafter(_) | What::RafterAbove(..) => {
                let side = t("Side", "Seite").get(self.language);
                return format!("{side} {}", self.side_id(key.side.0));
            }
            What::Hip | What::Valley | What::ValleyBoard => {
                t("Hips and valleys", "Grate und Kehlen")
            }
            What::CollarTie(_) => t("Collar ties", "Kehlbalken"),
            What::PairedTie(..) => t("Paired tie", "Zange"),
            _ => t("Purlins", "Pfetten"),
        };
        name.get(self.language).to_owned()
    }

    /// True if a key such as `r1/s2/rafter/1.4`, `r1/s2-3/hip`, `r1/s2/o1/header-below` or
    /// `r1/d1/w1/l0/stud1` is one of this roof and of sides, openings and dormers that it has. A side that
    /// is taken out and a new one never share a number.
    pub fn owns(&self, key: &str) -> bool {
        let mut steps = key.split('/').peekable();
        let mut number = |letter: char| steps.next()?.strip_prefix(letter);
        let is_own = number('r').and_then(|text| text.parse().ok()) == Some(self.number);
        let known = |side: &str| {
            let id = side.split('.').next().and_then(|id| id.parse().ok());
            id.is_some_and(|id: u32| self.sides.iter().any(|side| side.id == id))
        };
        let dormer = |step: &str| Some(Gap::Dormer(step.strip_prefix('d')?.parse().ok()?));
        if let Some(own) = steps.peek().copied().and_then(dormer) {
            // What follows is the key of a part of its walls, with a window of their own.
            return is_own && self.has(own);
        }
        // A shared ceiling has no slope or dormer of its own.
        if steps.peek() == Some(&"ceiling") {
            return is_own && self.layers.ceiling.is_some() && self.layer_side(key) == Some(true);
        }
        let has_sides = steps.next().and_then(|step| step.strip_prefix('s'));
        let has_sides = has_sides.is_some_and(|sides| sides.split('-').all(known));
        let opening = |step: &str| Some(Gap::Opening(step.strip_prefix('o')?.parse().ok()?));
        let mut gaps = steps.filter_map(|step| opening(step).or_else(|| dormer(step)));
        is_own && has_sides && gaps.all(|gap| self.has(gap))
    }

    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let number = numbers.get(&("roof", self.number)).copied();
        let mut next = Self {
            number: number.unwrap_or(self.number),
            ..self.clone()
        };
        next.renumber_joins(numbers);
        next.division.lifts.retain_mut(|lift| {
            let own = lift.element.split_once('/');
            let name = own.and_then(|(roof, rest)| {
                Some(format!("{}/{rest}", renumber(roof, "r", "roof", numbers)?))
            });
            name.map(|name| lift.element = name).is_some()
        });
        next
    }

    pub fn moved(&self, motion: &Motion) -> Option<Self> {
        let mut next = self.clone();
        for corner in &mut next.corners {
            *corner = motion.in_plan(*corner)?;
        }
        for opening in &mut next.openings {
            opening.middle = motion.in_plan(opening.middle)?;
        }
        for dormer in &mut next.dormers {
            dormer.place = motion.in_plan(dormer.place)?;
        }
        for corner in next.layers.walls.iter_mut().flatten() {
            *corner = motion.in_plan(*corner)?;
        }
        next.division.moved(motion)?;
        let up = motion.up();
        if let Some(frato_roof::Ceiling::Level(z)) = &mut next.layers.ceiling {
            *z += up;
        }
        for side in &mut next.sides {
            side.level = side.level.raised(up);
        }
        for place in &mut next.rules.middle_purlins {
            if let PurlinPlace::Top(height) = place {
                *height += up;
            }
        }
        if let Some(ties) = &mut next.rules.collar_ties
            && let frato_roof::TieHeight::Fixed(height) = &mut ties.height
        {
            *height += up;
        }
        Some(next)
    }

    /// Turns the outline anticlockwise and lets it begin with the side of the lowest number: from
    /// there the rafters are counted.
    pub fn in_order(&mut self) {
        anticlockwise(&mut self.corners, &mut self.sides);
        let numbers = self.sides.iter().map(|side| side.id).enumerate();
        let first = numbers.min_by_key(|(_, id)| *id).map_or(0, |(at, _)| at);
        self.sides.rotate_left(first);
        if first < self.corners.len() {
            self.corners.rotate_left(first);
        }
    }

    /// Gives the roof another outline. A side that lies where an old one did, or nearest to it in the
    /// same direction, keeps its number and its values; the others are new and get the values of the
    /// first eaves. `levels` are the heights of the sides, where they are known.
    pub fn set_outline(&mut self, mut corners: Vec<DVec2>, mut levels: Vec<Option<Level>>) {
        anticlockwise(&mut corners, &mut levels);
        let known = same_sides(&corners, &self.corners);
        let sides = known.into_iter().map(|old| self.sides.get(old?).cloned());
        let sides: Vec<Option<RoofSide>> = sides.collect();
        let is_eaves = |side: &&RoofSide| !side.gable;
        let usual = self.sides.iter().find(is_eaves).or(self.sides.first());
        let usual = usual.cloned();
        self.sides = sides
            .into_iter()
            .zip(levels)
            .filter_map(|(side, level)| {
                let mut side = match side {
                    Some(side) => side,
                    None => {
                        let id = self.next_side;
                        self.next_side = id.saturating_add(1);
                        RoofSide {
                            id,
                            gable: false,
                            ..usual.clone()?
                        }
                    }
                };
                side.level = level.unwrap_or(side.level);
                Some(side)
            })
            .collect();
        self.corners = corners;
        self.in_order();
    }

    /// The place in the outline of the side nearest to a point.
    pub fn side_near(&self, point: DVec2) -> Option<usize> {
        let nexts = self.corners.iter().cycle().skip(1);
        let distances = self.corners.iter().zip(nexts).map(|(from, to)| {
            let along = *to - *from;
            let share = (point - *from).dot(along) / along.length_squared().max(1e-9);
            point.distance(*from + along * share.clamp(0.0, 1.0))
        });
        let nearest = distances.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
        nearest.map(|(index, _)| index)
    }

    /// The area of every surface without what lies under a dormer and under an opening that is not
    /// measured over, in square millimetres.
    pub fn covered(&self, roof: &Roof) -> Vec<f64> {
        let mut areas: Vec<f64> = roof.surfaces.iter().map(|surface| surface.area()).collect();
        for opening in &self.openings {
            let Some(own) = surface_at(roof, opening.middle) else {
                continue;
            };
            let taken = opening_area(opening, own.pitch);
            if measured_over(taken) {
                continue;
            }
            for (surface, area) in roof.surfaces.iter().zip(&mut areas) {
                if std::ptr::eq(own, surface) {
                    *area -= taken;
                }
            }
        }
        for dormer in self.placed(roof) {
            let own = surface_at(roof, dormer.plan.place);
            for (surface, area) in roof.surfaces.iter().zip(&mut areas) {
                if own.is_some_and(|own| std::ptr::eq(own, surface)) {
                    *area -= dormer.areas().taken;
                }
            }
        }
        areas
    }

    /// Areas in square metres and lengths in millimetres, for the roofer.
    pub fn measures(&self, roof: &Roof, list_dormers: bool) -> Map<String, Value> {
        let mut lengths = Map::new();
        for line in &roof.lines {
            let sum = lengths.entry(line_key(line.kind)).or_insert(json!(0.0));
            *sum = json!(sum.as_f64().unwrap_or(0.0) + line.length());
        }
        let dormers: Vec<_> = self.placed(roof).collect();
        for dormer in &dormers {
            for (kind, _, length) in dormer.lines() {
                let sum = lengths.entry(line_key(kind)).or_insert(json!(0.0));
                *sum = json!(sum.as_f64().unwrap_or(0.0) + length);
            }
        }
        let areas = self.covered(roof);
        let surfaces = roof.surfaces.iter().zip(&areas).map(|(surface, area)| {
            json!({
                "sides": self.ids_of(&surface.sides),
                "part": surface.band,
                "pitch": surface.pitch,
                "area_m2": area / 1.0e6,
            })
        });
        let dormer_areas = dormers.iter().map(|dormer| dormer.areas().roof);
        let area = areas.iter().copied().chain(dormer_areas).sum::<f64>();
        let mut out = Map::new();
        out.insert("area_m2".into(), json!(area / 1.0e6));
        if let Some(sizes) = rectangle::sizes(&self.corners, self.lengthways()) {
            out.insert("rectangle".into(), sizes);
        }
        out.insert("lengths".into(), Value::Object(lengths));
        let mut surfaces: Vec<_> = surfaces.collect();
        if list_dormers {
            surfaces.extend(dormers.iter().flat_map(|own| own.roof_surfaces()));
        }
        out.insert("surfaces".into(), Value::Array(surfaces));
        out
    }

    pub fn ids_of(&self, sides: &[usize]) -> Vec<u32> {
        sides.iter().map(|side| self.side_id(*side)).collect()
    }

    /// The values as they are stored, with the elements, the measures, the corners of every surface and all lines.
    pub fn view(
        &self,
        parts: &BTreeMap<String, ElementId>,
        apart: &[BuiltElement],
        numbers: &ElementNumbers,
    ) -> Value {
        let mut view = json!(self);
        let Some(object) = view.as_object_mut() else {
            return view;
        };
        object.insert("name".into(), json!(self.title(self.language)));
        let language = t("en", "de").get(self.language);
        object.insert("language".into(), json!(language));
        if let Some(ceiling) = self.layers.ceiling {
            object.insert("ceiling".into(), json!(ceiling));
        }
        for (name, layers) in self.layer_texts() {
            object.insert(name.into(), json!(layers));
        }
        if !apart.is_empty() {
            let apart: Vec<Value> = apart
                .iter()
                .map(|element| element.view(parts, numbers))
                .collect();
            object.insert("apart".into(), json!(apart));
        }
        // Where exactly they meet shows in the lines.
        let (joins, side_roofs) = self.join_views();
        object.remove("covered");
        object.insert("joins".into(), json!(joins));
        object.insert("side_roofs".into(), json!(side_roofs));
        // A roof of the drawing was worked out before.
        let Ok(roof) = self.roof() else {
            return view;
        };
        // This geometric view has separate dormers; line indices refer to the main roof only.
        let mut measures = self.measures(&roof, false);
        let surfaces = measures.get_mut("surfaces").and_then(Value::as_array_mut);
        for (view, surface) in surfaces.into_iter().flatten().zip(&roof.surfaces) {
            if let Some(view) = view.as_object_mut() {
                view.insert("corners".into(), json!(surface.polygon));
            }
        }
        let lines = roof.lines.iter().map(|line| {
            let surfaces = [Some(line.surface), line.other];
            let surfaces: Vec<usize> = surfaces.into_iter().flatten().collect();
            json!({
                "kind": line_key(line.kind),
                "start": line.start,
                "end": line.end,
                "length": line.length(),
                "slope": line.slope(),
                "surfaces": surfaces,
            })
        });
        object.insert("lines".into(), lines.collect());
        object.insert("openings".into(), json!(self.opening_views(&roof)));
        object.insert("dormers".into(), json!(self.dormer_views(&roof)));
        object.extend(measures);
        view
    }
}

/// A connection as a joint of the timber model, with its key. The elements are named by their place in
/// the list of members.
fn joint(
    connection: &Connection,
    members: &[Member],
    keys: &[String],
) -> Option<(String, JointParams)> {
    let id = |member: usize| ElementId(member as u64);
    Some(match connection {
        Connection::Birdsmouth {
            rafter,
            purlin,
            seat,
            heel,
            ..
        } => (
            format!("{}/birdsmouth/{}", keys.get(*rafter)?, keys.get(*purlin)?),
            JointParams::Birdsmouth(Birdsmouth {
                rafter: id(*rafter),
                purlin: id(*purlin),
                seat: face(*seat),
                heel: face(*heel),
                max_depth: None,
            }),
        ),
        Connection::RidgePair {
            first,
            first_end,
            second,
            second_end,
        } => (
            format!("{}/pair", keys.get(*first)?),
            JointParams::RidgeCut(RidgeCut::Pair {
                first: id(*first),
                first_end: end(*first_end),
                second: id(*second),
                second_end: end(*second_end),
                gap: 0.0,
            }),
        ),
        Connection::Trim {
            guest,
            guest_end,
            host,
            host_face,
        } => {
            let at = match guest_end {
                End::Start => "start",
                End::End => "end",
            };
            (
                format!("{}/trim/{at}", keys.get(*guest)?),
                JointParams::Trim(Trim {
                    guest: id(*guest),
                    guest_end: end(*guest_end),
                    host: id(*host),
                    host_face: face(*host_face),
                }),
            )
        }
        Connection::PlaneCut {
            member,
            plane,
            reason,
        } => {
            let frame = members.get(*member)?.frame;
            let normal = frame.vector_to_local(plane.normal());
            let point = frame.point_to_local(plane.origin());
            (
                format!("{}/cut/{}", keys.get(*member)?, reason_key(*reason)),
                JointParams::PlaneCut(PlaneCut {
                    element: id(*member),
                    point,
                    normal,
                    keep: point - normal * 100.0,
                }),
            )
        }
        Connection::Notch { host, guests } => (
            format!("{}/notch", keys.get(*host)?),
            JointParams::Notch(Notch {
                hosts: vec![id(*host)],
                guests: guests.iter().map(|guest| id(*guest)).collect(),
                clearance: 0.0,
            }),
        ),
        Connection::HipFoot { member, sides } => (
            format!("{}/foot", keys.get(*member)?),
            JointParams::Recess(Recess {
                element: id(*member),
                sides: sides.iter().map(RecessSide::from).collect(),
                counted: None,
            }),
        ),
        Connection::Lap { first, second } => (
            format!("{}/lap/{}", keys.get(*first)?, keys.get(*second)?),
            JointParams::HalfLap(HalfLap {
                first: id(*first),
                second: id(*second),
                ratio: 0.5,
                clearance: 0.0,
                opposite: false,
                side_clearance: None,
                back_cut: None,
            }),
        ),
    })
}

/// Whether a name or a material can be used.
pub(crate) fn is_word(word: &str) -> bool {
    word.chars().count() <= MAX_WORD && !word.contains(|letter: char| letter.is_control())
}

/// Which old side each side of a new outline is, by its place: the one that lies where it does, or
/// nearest to it in the same direction. No old side is taken twice.
pub(crate) fn same_sides(new: &[DVec2], old: &[DVec2]) -> Vec<Option<usize>> {
    let ends = |corners: &[DVec2]| -> Vec<(DVec2, DVec2)> {
        let nexts = corners.iter().copied().cycle().skip(1);
        corners.iter().copied().zip(nexts).collect()
    };
    let mut pairs = Vec::new();
    for (at, (from, to)) in ends(new).into_iter().enumerate() {
        for (before, (start, end)) in ends(old).into_iter().enumerate() {
            let directions = [to - from, end - start].map(DVec2::normalize_or_zero);
            if directions[0].dot(directions[1]) > ALONGSIDE {
                pairs.push((from.distance(start) + to.distance(end), at, before));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut known: Vec<Option<usize>> = vec![None; new.len()];
    let mut taken = BTreeSet::new();
    for (_, at, before) in pairs {
        if let Some(slot @ None) = known.get_mut(at)
            && taken.insert(before)
        {
            *slot = Some(before);
        }
    }
    known
}

/// The area of a closed line, positive if it runs anticlockwise.
fn area(corners: &[DVec2]) -> f64 {
    let nexts = corners.iter().cycle().skip(1);
    let twice: f64 = corners.iter().zip(nexts).map(|(a, b)| a.perp_dot(*b)).sum();
    twice / 2.0
}

/// Turns an outline and what belongs to its sides so that the house lies on the left. Side `k` runs
/// from corner `k` to the next one, before and after.
pub(crate) fn anticlockwise<T>(corners: &mut [DVec2], sides: &mut [T]) {
    let origin = corners.first().copied().unwrap_or_default();
    let near: Vec<DVec2> = corners.iter().map(|corner| *corner - origin).collect();
    if area(&near) < 0.0 {
        corners.reverse();
        sides.reverse();
        if !sides.is_empty() {
            sides.rotate_left(1);
        }
    }
}

/// The sine from which on two sides make a corner. With another height behind it the slightest bend is one.
pub(crate) fn least_turn(is_level: bool) -> f64 {
    if is_level { BEND } else { 1e-6 }
}

/// Which sides are gables if a house gets a roof with gables: the ends of its wings. Such an end has two
/// outer corners, the wing behind it is at least as long as the end is wide, and no two gables meet. A slight bend in a side
/// is no corner of a wing, if the side goes on there at the same height: `is_level` says it for every corner.
pub(crate) fn wing_ends(corners: &[DVec2], is_level: impl Fn(usize) -> bool) -> Vec<bool> {
    let count = corners.len();
    let at = |index: usize| {
        corners
            .get(index % count.max(1))
            .copied()
            .unwrap_or_default()
    };
    let side = |index: usize| at(index + 1) - at(index);
    let is_outer = |index: usize| {
        let (before, after) = (side(index + count - 1), side(index));
        before.perp_dot(after)
            > least_turn(is_level(index % count)) * before.length() * after.length()
    };
    // How deep the house is behind a side: to the next side straight ahead, at three places.
    let depth = |index: usize| {
        let (from, along) = (at(index), side(index));
        let ahead = along.normalize_or_zero().perp();
        let hit = |share: f64| {
            let eye = from + along * share;
            let others = (0..count).filter(|other| *other != index);
            others
                .filter_map(|other| {
                    let (start, run) = (at(other) - eye, side(other));
                    let cross = ahead.perp_dot(run);
                    let on_side = start.perp_dot(ahead) / cross;
                    let distance = start.perp_dot(run) / cross;
                    let hits = cross.abs() > 1e-9 * run.length()
                        && (-1e-9..=1.0 + 1e-9).contains(&on_side)
                        && distance > 1e-6;
                    hits.then_some(distance)
                })
                .fold(f64::MAX, f64::min)
        };
        [0.25, 0.5, 0.75]
            .map(hit)
            .into_iter()
            .fold(f64::MAX, f64::min)
    };
    let mut ends: Vec<(f64, usize)> = (0..count)
        .filter(|index| is_outer(*index) && is_outer(index + 1))
        .map(|index| (side(index).length(), index))
        .filter(|(length, index)| depth(*index) >= *length - 1.0)
        .collect();
    ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut out = vec![false; count];
    for (_, index) in ends {
        let beside = [index + 1, index + count - 1].map(|n| n % count);
        if beside.iter().all(|n| out.get(*n) == Some(&false))
            && let Some(slot) = out.get_mut(index)
        {
            *slot = true;
        }
    }
    out
}
