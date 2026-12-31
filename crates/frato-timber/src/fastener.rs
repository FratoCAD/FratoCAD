//! Bolts, screws, dowels, threaded rods and plain bores that go through every timber on their axis.
//! The behaviour is described in `docs/specs/fasteners.md`.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};
use std::rc::Rc;

use frato_geom::{Cut, DVec2, DVec3, Frame, Region, Shape};
use serde::{Deserialize, Serialize};

use crate::anchor::shapes;
use crate::element::{Element, ElementId, Kind, MAX_COORDINATE, MAX_DIMENSION, Section};
use crate::error::{ModelError, Result, bounded, limits, positive_bounded};
use crate::fastener_sizes::{
    ScrewSize, ThreadSize, WasherSize, usual_at_least, usual_at_most, whole_centimetres,
};
use crate::geometry::{MAX_END_GAP, OVERSHOOT, Solve, blank_corners};
use crate::joint::{Flip, Joint, JointId, JointParams};
use crate::model::Model;
use crate::part::{CutPlace, HoldingScrew, IssueKind, Part, at_least};
use crate::solve::{Contribution, round_in_box, round_tool, segment_meets_box};
use crate::spans::{Line, Span, through_part};
use crate::steel::PlacedSteel;
use crate::tenon::strokes;

#[path = "fastener_plate.rs"]
mod shared;

/// Most fasteners one joint may have.
pub const MAX_GROUP: u32 = 500;
/// So many kinds of holes one fastener can make in a timber, see [`HoleKind`].
const HOLE_KINDS: u32 = 4;
/// The slot for a steel plate has the first [`CutPlace::role`] behind those of all holes.
const SLOT_ROLE: u32 = HOLE_KINDS * MAX_GROUP * MAX_GROUP;
const MAX_DIAMETER: f64 = 1000.0;
/// The axis goes through a timber if it runs at least this far inside it, in millimetres.
const LEAST_WOOD: f64 = 1.0;
/// A seat may be this much too shallow, and a length this much too short, without a word.
const TOLERANCE: f64 = 0.5;
/// Allow a tenth on the diameter for rounded hex corners: the ideal sharp hexagon
/// with 13 mm flats spans 15.011 mm, but fits a nominal 15 mm recess.
const CORNER_ALLOWANCE: f64 = 0.1;
/// Places on the axis closer than this are the same.
const EPS: f64 = 1e-6;
/// A screw of a length found by the program holds in the last timber with this many diameters at least, if no
/// usual one reaches the 6 that are wanted. Our own limit, and for shear only.
pub(crate) const LEAST_THREAD: f64 = 4.0;
/// The diameters among which another screw is looked for.
pub(crate) const SCREW_DIAMETERS: [f64; 9] = [12.0, 10.0, 8.0, 6.0, 5.0, 4.5, 4.0, 3.5, 3.0];
/// A plate reaches this many diameters past the axis of a fastener, on every side.
const PLATE_EDGE: f64 = 2.0;
/// Slots that differ by less than this, in millimetres, are filled by one plate.
const ONE_PLATE: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FastenerKind {
    /// With a head, a nut and washers.
    Bolt,
    /// Holds with its thread in the last timber.
    Screw,
    /// A smooth steel pin.
    Dowel,
    /// A wooden peg, cut to the thickness of the wood.
    Peg,
    /// Threaded all along, with a nut at both ends.
    Rod,
    /// Only the hole.
    Bore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Washers {
    Both,
    Head,
    Nut,
    None,
}

/// A round recess for the head or the nut, measured on the axis from the face of the timber.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Sink {
    /// 0 for none.
    pub depth: f64,
    /// `None`: wide enough for the washer, or for the head or nut if there is none.
    pub diameter: Option<f64>,
}

/// A steel plate that the fasteners go through, square to them, let into slots of the timbers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Plate {
    pub thickness: f64,
    /// `None`: right through the timber.
    pub width: Option<f64>,
    /// How far it reaches in from the end of the timber. `None`: two diameters past the last fastener.
    /// In timbers that meet otherwise than end to end, with a bend of 10 degrees at most, the plate has this length and width in all.
    pub depth: Option<f64>,
    /// From the face where the fastener enters to the middle of the plate. `None`: in the middle.
    pub at: Option<f64>,
    /// One plate is laid around the fasteners and all timbers are slotted for it. Not so in a drawing from before that rule:
    /// there each timber has a slot of these sizes from its own end or side, until somebody changes the joint.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_shared: bool,
}

/// Which timbers get a slotted hole, in the order in which the axis goes through them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotIn {
    #[default]
    All,
    /// The first one, where the head is.
    Head,
    /// The last one, where the nut or the tip is.
    Nut,
    /// Every one but the first and the last.
    Middle,
}

/// A hole that is longer than wide, so that the timbers can move on the fastener.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// Of the whole hole, from round end to round end. The fastener sits in its middle.
    pub length: f64,
    pub timbers: SlotIn,
}

impl Slot {
    fn is_in(self, timber: ElementId, pieces: &[Piece]) -> bool {
        let is_first = pieces.first().is_some_and(|p| p.element == timber);
        let is_last = pieces.last().is_some_and(|p| p.element == timber);
        match self.timbers {
            SlotIn::All => true,
            SlotIn::Head => is_first,
            SlotIn::Nut => is_last,
            SlotIn::Middle => !is_first && !is_last,
        }
    }
}

/// The head of a screw as it is bought. It is part of the article and changes no hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrewHead {
    /// It ends level with the wood.
    Countersunk,
    /// A wide flange that lies on the wood.
    Flange,
}

/// What a fastener consists of. What is `None` follows from the kind and the diameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FastenerParts {
    pub kind: FastenerKind,
    /// The nominal one.
    pub diameter: f64,
    /// From below the head to the end; the depth of a bore. `None`: long enough for the timbers.
    pub length: Option<f64>,
    /// The hole in the timbers it goes through, 0 for none.
    pub hole: Option<f64>,
    /// The hole for the thread of a screw in the timber where it ends, 0 for none.
    pub thread_hole: Option<f64>,
    pub washers: Option<Washers>,
    pub head: Sink,
    pub nut: Sink,
    pub plate: Option<Plate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<Slot>,
    /// Of a screw, if somebody said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screw_head: Option<ScrewHead>,
}

/// Where the fasteners of one joint run: `count` of them `step` apart, in `rows` rows `row_step`
/// apart, all in the same direction. The first one goes through `start`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Axes {
    pub start: DVec3,
    /// From the head to the nut or the tip.
    pub direction: DVec3,
    /// Timbers further from the start than this were not meant.
    pub reach: Option<f64>,
    pub step: DVec3,
    pub count: u32,
    pub row_step: DVec3,
    pub rows: u32,
    /// Along which slotted holes run. `None`: along the row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<DVec3>,
}

/// Equal fasteners through one or more timbers.
///
/// Decision: the first element carries the axes, which are given in its frame, so they move with it.
/// The timbers were found when the fastener was placed; one that is no longer met is an issue, and
/// the others keep their holes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fastener {
    pub elements: Vec<ElementId>,
    pub axes: Axes,
    pub parts: FastenerParts,
    /// Every one of them goes through at least this many timbers. 0: some hold in none but the first one, and that is meant.
    pub least: u32,
    /// Only timbers that were chosen beforehand are meant, not every one on the axis.
    pub limited: bool,
}

/// Where new fasteners are to go, in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub start: DVec3,
    pub direction: DVec3,
    pub reach: Option<f64>,
    /// `None`: along the first timber.
    pub along: Option<DVec3>,
    /// From row to row. `None`: square to the fasteners and to `along`.
    pub across: Option<DVec3>,
    pub count: u32,
    /// `None`: by the usual minimum distances.
    pub spacing: Option<f64>,
    pub rows: u32,
    pub row_spacing: Option<f64>,
    /// Along which slotted holes run. `None`: along the row.
    pub slot: Option<DVec3>,
}

impl Placement {
    /// The axes in the world, for fasteners whose first timber lies in `carrier`. Not checked.
    pub fn axes(&self, parts: &FastenerParts, carrier: &Frame) -> Axes {
        let direction = self.direction.normalize_or_zero();
        let usual = if carrier.x().dot(direction).abs() < 0.9 {
            carrier.x()
        } else {
            carrier.y()
        };
        let along = self.along.unwrap_or(usual).normalize_or_zero();
        let across = self.across.unwrap_or(direction.cross(along));
        let (spacing, row_spacing) = parts.usual_spacing();
        Axes {
            start: self.start,
            direction: self.direction,
            reach: self.reach,
            step: along * self.spacing.unwrap_or(spacing),
            count: self.count,
            row_step: across.normalize_or_zero() * self.row_spacing.unwrap_or(row_spacing),
            rows: self.rows,
            slot: self.slot,
        }
    }
}

/// One fastener in its place.
#[derive(Debug, Clone, PartialEq)]
pub struct Shaft {
    /// The tenon crossed by this peg or empty hole, if any. Not stored in the drawing.
    pub tenon: Option<JointId>,
    pub kind: FastenerKind,
    pub diameter: f64,
    pub length: f64,
    /// Of a screw, if somebody said it.
    pub screw_head: Option<ScrewHead>,
    /// The shank starts at the origin, below the head if there is one, and runs `length` along Z.
    pub frame: Frame,
    /// The timbers it goes through, from the head on.
    pub elements: Vec<ElementId>,
    /// Where on Z the axis goes into each timber that the shank reaches, and where it comes out of it, which can lie beyond the
    /// tip.
    pub wood: Vec<(ElementId, f64, f64)>,
    pub head_washer: Option<WasherSize>,
    pub nut_washer: Option<WasherSize>,
    /// Where on Z the seat in the wood is on the side of the head.
    pub head_seat: f64,
    /// The same on the side of the nut, if there is one.
    pub nut_seat: Option<f64>,
    /// How much air there is between its timbers, all gaps together.
    pub air: f64,
}

/// A steel plate in its place: from the origin along the axes of the frame, Z along the fasteners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedPlate {
    pub frame: Frame,
    /// Depth, width and thickness.
    pub size: DVec3,
}

impl PlacedPlate {
    /// Whether something round of this radius that goes through the plate at `centre` lies within its edges.
    fn holds(&self, centre: DVec3, radius: f64) -> bool {
        let at = self.frame.point_to_local(centre).truncate();
        at.min(self.size.truncate() - at).min_element() > radius
    }
}

/// The fasteners of one joint as they sit in the model, or its hangers or brackets.
#[derive(Debug, Clone, PartialEq)]
pub struct FastenerGroup {
    pub joint: JointId,
    pub shafts: Vec<Shaft>,
    /// For each of the shafts the number of its line, or for each of the hangers and brackets its own. It keeps that when
    /// others miss their timbers or the rows grow.
    pub lines: Vec<u32>,
    pub plate: Option<PlacedPlate>,
    pub steel: Vec<PlacedSteel>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Head,
    Nut,
}

fn not_negative(value: f64, limit: f64, name: &'static str) -> Result<()> {
    if bounded(value, limit, name)? < 0.0 {
        return Err(limits(name, value, (0.0, limit), false));
    }
    Ok(())
}

impl FastenerParts {
    /// The usual parts for a kind and a diameter.
    pub fn new(kind: FastenerKind, diameter: f64) -> Self {
        Self {
            kind,
            diameter,
            length: None,
            hole: None,
            thread_hole: None,
            washers: None,
            head: Sink::default(),
            nut: Sink::default(),
            plate: None,
            slot: None,
            screw_head: None,
        }
    }

    /// The hole through the timbers. EN 1995-1-1, 10.4.3 to 10.4.5: at most 1 mm more than a bolt, as
    /// tight as a dowel, as wide as the shank of a screw, which up to 6 mm needs no hole.
    pub fn hole(&self) -> f64 {
        self.hole.unwrap_or(match self.kind {
            FastenerKind::Bolt | FastenerKind::Rod => self.diameter + 1.0,
            FastenerKind::Screw if self.diameter <= 6.0 => 0.0,
            FastenerKind::Screw | FastenerKind::Dowel | FastenerKind::Peg | FastenerKind::Bore => {
                self.diameter
            }
        })
    }

    /// The hole for the thread of a screw: 70 percent of the diameter, to half a millimetre. None if
    /// the screw goes in without a hole.
    pub fn thread_hole(&self) -> f64 {
        self.thread_hole.unwrap_or(if self.hole() > 0.0 {
            (self.diameter * 1.4).round() / 2.0
        } else {
            0.0
        })
    }

    /// The usual distances in a row along the grain and from row to row: the largest values of
    /// EN 1995-1-1, tables 8.2, 8.4 and 8.5. They do not replace a proof.
    fn usual_spacing(&self) -> (f64, f64) {
        let (along, across) = match self.kind {
            FastenerKind::Dowel | FastenerKind::Peg => (5.0, 3.0),
            FastenerKind::Screw if self.thread_hole() == 0.0 => (12.0, 5.0),
            _ => (5.0, 4.0),
        };
        (along * self.diameter, across * self.diameter)
    }

    fn has_nut(&self) -> bool {
        matches!(self.kind, FastenerKind::Bolt | FastenerKind::Rod)
    }

    fn washer(&self, side: Side) -> Option<WasherSize> {
        let usual = if self.has_nut() {
            Washers::Both
        } else {
            Washers::None
        };
        let wanted = match self.washers.unwrap_or(usual) {
            Washers::Both => true,
            Washers::Head => side == Side::Head,
            Washers::Nut => side == Side::Nut,
            Washers::None => false,
        };
        match self.kind {
            FastenerKind::Bolt | FastenerKind::Rod if wanted => {
                Some(ThreadSize::of(self.diameter).washer)
            }
            FastenerKind::Screw if wanted && side == Side::Head => {
                Some(ScrewSize::of(self.diameter).washer)
            }
            _ => None,
        }
    }

    fn washer_thickness(&self, side: Side) -> f64 {
        self.washer(side).map_or(0.0, |washer| washer.thickness)
    }

    /// The flats of what turns on this side, a head or a nut.
    fn flats(&self, side: Side) -> f64 {
        match self.kind {
            FastenerKind::Bolt | FastenerKind::Rod => ThreadSize::of(self.diameter).flats,
            FastenerKind::Screw if side == Side::Head => ScrewSize::of(self.diameter).flats,
            _ => 0.0,
        }
    }

    fn across_corners(&self, side: Side) -> f64 {
        const TO_CORNERS: f64 = 1.154_700_538_379_251_5; // 2 / sqrt(3)
        self.flats(side) * TO_CORNERS
    }

    /// The radius of what presses on the wood on this side; 0 if nothing does.
    fn seat_radius(&self, side: Side) -> f64 {
        self.washer(side)
            .map_or_else(|| self.flats(side), |washer| washer.diameter)
            / 2.0
    }

    fn sink(&self, side: Side) -> &Sink {
        match side {
            Side::Head => &self.head,
            Side::Nut => &self.nut,
        }
    }

    /// Without a given diameter there are 2 mm to spare, rounded up to whole 5 mm. A pin that is
    /// driven in deeper needs no wider hole.
    fn sink_diameter(&self, side: Side) -> f64 {
        let widest = match (self.washer(side), self.kind) {
            (Some(washer), _) => washer.diameter,
            (None, FastenerKind::Dowel | FastenerKind::Peg) => {
                return self.sink(side).diameter.unwrap_or(self.hole());
            }
            (None, FastenerKind::Bore) => ThreadSize::of(self.diameter).washer.diameter,
            (None, _) => self.across_corners(side),
        };
        let usual = ((widest + 2.0) / 5.0).ceil() * 5.0;
        self.sink(side).diameter.unwrap_or(usual)
    }

    /// What the length needs besides the wood between the seats: washers, nuts, and one turn of the
    /// thread in front of each nut.
    fn extra_length(&self) -> f64 {
        let washers = self.washer_thickness(Side::Head) + self.washer_thickness(Side::Nut);
        let size = ThreadSize::of(self.diameter);
        let nut = size.nut_height + size.pitch;
        match self.kind {
            FastenerKind::Bolt => washers + nut,
            FastenerKind::Rod => washers + 2.0 * nut,
            _ => washers,
        }
    }

    /// Whether a length given by hand decides how deep the fastener goes.
    fn ends_in_wood(&self) -> bool {
        !self.has_nut()
    }

    fn validate(&self) -> Result<()> {
        positive_bounded(self.diameter, MAX_DIAMETER, "diameter")?;
        if let Some(length) = self.length {
            positive_bounded(length, MAX_DIMENSION, "length")?;
        }
        for hole in [self.hole, self.thread_hole].into_iter().flatten() {
            not_negative(hole, MAX_DIAMETER, "diameter")?;
        }
        for side in [Side::Head, Side::Nut] {
            let sink = self.sink(side);
            not_negative(sink.depth, MAX_DIMENSION, "countersink")?;
            if let Some(diameter) = sink.diameter {
                positive_bounded(diameter, MAX_DIMENSION, "countersink")?;
            }
            let least = (2.0 * self.seat_radius(side)).max(self.hole());
            if sink.depth > 0.0 && self.sink_diameter(side) < least {
                return Err(ModelError::Invalid(
                    "a countersink must be wide enough for the washer, the head or the nut",
                ));
            }
        }
        if let Some(plate) = &self.plate {
            positive_bounded(plate.thickness, MAX_DIMENSION, "plate")?;
            for size in [plate.width, plate.depth, plate.at].into_iter().flatten() {
                positive_bounded(size, MAX_DIMENSION, "plate")?;
            }
        }
        if let Some(slot) = &self.slot {
            positive_bounded(slot.length, MAX_DIMENSION, "slot")?;
            if self.hole() <= 0.0 {
                return Err(ModelError::Invalid("a slotted hole needs a hole"));
            }
            if slot.length <= self.hole() {
                return Err(ModelError::Invalid(
                    "a slotted hole must be longer than the hole is wide",
                ));
            }
            if self.kind == FastenerKind::Screw && slot.timbers == SlotIn::Nut {
                return Err(ModelError::Invalid(
                    "where the thread of a screw holds there is no slotted hole",
                ));
            }
        }
        Ok(())
    }
}

impl Axes {
    pub(crate) fn mapped(
        &self,
        point: impl Fn(DVec3) -> DVec3,
        vector: impl Fn(DVec3) -> DVec3,
    ) -> Self {
        Self {
            start: point(self.start),
            direction: vector(self.direction),
            step: vector(self.step),
            row_step: vector(self.row_step),
            slot: self.slot.map(&vector),
            ..*self
        }
    }

    /// Given in `frame`, as seen in the world.
    pub fn to_world(&self, frame: &Frame) -> Self {
        self.mapped(|p| frame.point_to_world(p), |v| frame.vector_to_world(v))
    }

    /// Given in the world, as seen in `frame`.
    pub fn to_local(&self, frame: &Frame) -> Self {
        self.mapped(|p| frame.point_to_local(p), |v| frame.vector_to_local(v))
    }

    pub(crate) fn mirrored(&self, flip: Flip) -> Self {
        match flip {
            Flip::Y(width) => self.mapped(
                |p| DVec3::new(p.x, width - p.y, p.z),
                |v| DVec3::new(v.x, -v.y, v.z),
            ),
            Flip::Z(height) => self.mapped(
                |p| DVec3::new(p.x, p.y, height - p.z),
                |v| DVec3::new(v.x, v.y, -v.z),
            ),
        }
    }

    pub(crate) fn lines(&self) -> Vec<Line> {
        let direction = self.direction.normalize_or_zero();
        (0..self.rows)
            .flat_map(|row| (0..self.count).map(move |place| (row, place)))
            .map(|(row, place)| Line {
                origin: self.start + self.step * f64::from(place) + self.row_step * f64::from(row),
                direction,
            })
            .collect()
    }

    /// For each of the [`lines`](Self::lines) the number that it has whatever the others are: every row counts on from its own.
    fn numbers(&self) -> impl Iterator<Item = u32> {
        let count = self.count;
        (0..self.rows).flat_map(move |row| {
            let first = row.saturating_mul(MAX_GROUP);
            (0..count).map(move |place| first.saturating_add(place))
        })
    }

    fn validate(&self) -> Result<()> {
        for v in [self.start, self.step, self.row_step] {
            for c in v.to_array() {
                bounded(c, MAX_COORDINATE, "position")?;
            }
        }
        if !self.direction.is_finite() || self.direction.length() < 1e-9 {
            return Err(ModelError::OutOfRange("direction"));
        }
        if let Some(reach) = self.reach {
            positive_bounded(reach, 4.0 * MAX_COORDINATE, "position")?;
        }
        let all = u64::from(self.count) * u64::from(self.rows);
        if all == 0 || all > u64::from(MAX_GROUP) {
            return Err(limits(
                "count",
                all as f64,
                (1.0, f64::from(MAX_GROUP)),
                false,
            ));
        }
        let along = self.direction.normalize();
        let mut taken = vec![along];
        for (count, step) in [(self.count, self.step), (self.rows, self.row_step)] {
            if count == 1 {
                continue;
            }
            if step.length() < 0.1 {
                return Err(limits(
                    "spacing",
                    step.length(),
                    (0.1, MAX_DIMENSION),
                    false,
                ));
            }
            let step = step.normalize();
            if taken.iter().any(|other| other.cross(step).length() < 0.05) {
                return Err(ModelError::Invalid(
                    "a row must not run along the fasteners or along the other row",
                ));
            }
            taken.push(step);
        }
        if let Some(slot) = self.slot {
            let is_across = |slot: DVec3| slot.cross(along).length() > 0.05;
            if !slot.try_normalize().is_some_and(is_across) {
                return Err(ModelError::Invalid(
                    "a slotted hole must not run along the fasteners",
                ));
            }
        }
        Ok(())
    }

    /// The direction of slotted holes, square to the fasteners.
    fn slot_way(&self) -> DVec3 {
        let along = self.direction.normalize_or_zero();
        let way = self.slot.unwrap_or(self.step).reject_from_normalized(along);
        way.try_normalize()
            .unwrap_or_else(|| along.any_orthonormal_vector())
    }
}

impl Fastener {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.elements.is_empty() {
            return Err(ModelError::Invalid("a fastener needs an element"));
        }
        let mut sorted = self.elements.clone();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != self.elements.len() {
            return Err(ModelError::Invalid("an element is named twice"));
        }
        self.axes.validate()?;
        self.parts.validate()
    }

    /// The axes in the world, or `None` if the first element is gone.
    pub fn world_axes(&self, model: &Model) -> Option<Axes> {
        let carrier = model.element(*self.elements.first()?)?;
        Some(self.axes.to_world(&carrier.frame))
    }
}

impl Model {
    /// The timbers actually slotted for the plate, not every timber along the bolt.
    pub fn plate_hosts(&self, fastener: &Fastener) -> Vec<ElementId> {
        let plate = layout(&Bodies::new(self), fastener)
            .ok()
            .and_then(|placed| placed.plate);
        plate
            .into_iter()
            .flat_map(|plate| plate.slots)
            .map(|(id, _)| id)
            .collect()
    }

    /// The steel plate of a fastener that need not be in the model.
    pub(crate) fn placed_plate(&self, fastener: &Fastener) -> Option<PlacedPlate> {
        let layout = layout(&Bodies::new(self), fastener).ok()?;
        layout.plate.map(|plate| plate.placed)
    }

    /// The plate of a fastener by the rule of one plate for all timbers. One from before that rule stays as it lies: sizes that
    /// were given for the slot in each timber become those of the whole plate where these count now.
    pub fn plate_taken_over(&self, fastener: &Fastener) -> Option<Plate> {
        let old = fastener.parts.plate?;
        let new = Plate {
            is_shared: true,
            ..old
        };
        if old.is_shared || old.depth.is_none() && old.width.is_none() {
            return Some(new);
        }
        let mut taken = fastener.clone();
        taken.parts.plate = Some(new);
        let bodies = Bodies::new(self);
        let plate = |fastener| layout(&bodies, fastener).ok()?.plate;
        let (Some(lay), Some(lies)) = (plate(fastener), plate(&taken)) else {
            return Some(new);
        };
        if !lies.is_whole {
            return Some(new);
        }
        // Without the last digits of the calculation.
        let given = |size: Option<f64>, lay: f64| size.map(|_| (lay * 1e4).round() / 1e4);
        let depth = given(old.depth, lay.placed.size.x);
        let width = given(old.width, lay.placed.size.y);
        let is_along = lay.placed.frame.x().dot(lies.placed.frame.x()).abs() > 0.7;
        let (depth, width) = if is_along {
            (depth, width)
        } else {
            (width, depth)
        };
        Some(Plate {
            depth,
            width,
            ..new
        })
    }
}

// ---- the timbers without fasteners and bores ----

/// An element with the cuts of its other joints: what a fastener meets.
pub(crate) struct Body {
    pub frame: Frame,
    pub part: Part,
    /// Of the box around the blank, in the element's frame.
    pub corners: Vec<DVec3>,
}

impl Body {
    fn local(&self, line: &Line) -> Line {
        Line {
            origin: self.frame.point_to_local(line.origin),
            direction: self.frame.vector_to_local(line.direction),
        }
    }

    /// Where a line in the world runs through the wood.
    pub(crate) fn spans(&self, line: &Line) -> Vec<Span> {
        let cuts: Vec<Cut> = self.part.cuts.iter().map(|c| c.cut.clone()).collect();
        let mut spans = through_part(&self.part.blank, &cuts, &self.local(line));
        spans.retain(|span| span.length() >= LEAST_WOOD);
        spans
    }

    pub(crate) fn is_cut(&self) -> bool {
        !self.part.cuts.is_empty()
    }

    /// The box around the blank, in the frame of the element.
    pub(crate) fn around(&self) -> (DVec3, DVec3) {
        let start = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        let corners = self.corners.iter();
        corners.fold(start, |(low, high), corner| {
            (low.min(*corner), high.max(*corner))
        })
    }

    /// Whether this stretch of a line in the world touches the box around the blank.
    pub(crate) fn is_near(&self, line: &Line, span: (f64, f64)) -> bool {
        let (line, (low, high)) = (self.local(line), self.around());
        segment_meets_box(line.origin, line.direction, span, low, high)
    }

    /// From where to where a round tool about a local line can touch the blank.
    fn way(&self, line: &Line, radius: f64) -> Option<(f64, f64)> {
        round_in_box(line.origin, line.direction, radius, self.around())
    }

    /// The extent of the blank in a direction, seen from a point; both local.
    fn extent(&self, from: DVec3, direction: DVec3) -> (f64, f64) {
        self.corners
            .iter()
            .map(|corner| direction.dot(*corner - from))
            .fold((f64::MAX, f64::MIN), |(l, h), t| (l.min(t), h.max(t)))
    }
}

/// Remembers bodies and layouts while the parts of one model are worked out.
pub(crate) struct Bodies<'a> {
    pub model: &'a Model,
    /// Only joints that shape the ends of a timber cut it.
    is_outside: bool,
    pub(crate) seats: crate::seats::Seats,
    outside: OnceCell<Box<Self>>,
    joints: OnceCell<BTreeMap<ElementId, Vec<&'a Joint>>>,
    bodies: RefCell<BTreeMap<ElementId, Rc<Solve<Body>>>>,
    layouts: RefCell<BTreeMap<JointId, Rc<Solve<Layout>>>>,
}

impl<'a> Bodies<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self {
            model,
            is_outside: false,
            seats: Default::default(),
            outside: OnceCell::new(),
            joints: OnceCell::new(),
            bodies: RefCell::default(),
            layouts: RefCell::default(),
        }
    }

    /// The timbers with nothing but what shapes their ends: this is what bores begin at.
    pub fn outside(&self) -> &Self {
        self.outside.get_or_init(|| {
            let model = self.model;
            Box::new(Self {
                is_outside: true,
                ..Self::new(model)
            })
        })
    }

    pub fn body(&self, id: ElementId) -> Rc<Solve<Body>> {
        let known = self.bodies.borrow().get(&id).map(Rc::clone);
        known.unwrap_or_else(|| {
            let made = Rc::new(self.make(id));
            self.bodies.borrow_mut().insert(id, Rc::clone(&made));
            made
        })
    }

    fn make(&self, id: ElementId) -> Solve<Body> {
        let element = self
            .model
            .element(id)
            .ok_or(IssueKind::MissingElement(id))?;
        let joints = self.joints_of(id);
        let part = self
            .model
            .part_with(id, joints, self)
            .map_err(|_| IssueKind::Degenerate)?;
        let range = match &element.kind {
            Kind::Beam { length, .. } => (-part.extension.0, length + part.extension.1),
            Kind::Panel { .. } | Kind::Body(_) => (0.0, 0.0),
        };
        Ok(Body {
            frame: element.frame,
            corners: blank_corners(element, range),
            part,
        })
    }

    pub(crate) fn joints_of(&self, id: ElementId) -> &[&Joint] {
        let joints = self.joints.get_or_init(|| {
            let mut by_element: BTreeMap<ElementId, Vec<&Joint>> = BTreeMap::new();
            for joint in self.model.joints().filter(|joint| joint.enabled) {
                // Other holes would hide the wood, and fasteners must not depend on each other.
                if joint.params.is_hardware() || matches!(joint.params, JointParams::Drilling(_)) {
                    continue;
                }
                for element in joint.elements() {
                    let name = joint.name_of(element);
                    if !self.is_outside || shapes(self.model, &joint.params, name) {
                        by_element.entry(element).or_default().push(joint);
                    }
                }
            }
            by_element
        });
        joints.get(&id).map_or(&[][..], Vec::as_slice)
    }

    fn layout(&self, joint: JointId, fastener: &Fastener) -> Rc<Solve<Layout>> {
        let known = self.layouts.borrow().get(&joint).map(Rc::clone);
        known.unwrap_or_else(|| {
            let waits = self.model.joint(joint).and_then(|j| j.waits(self.model));
            let made = Rc::new(waits.map_or_else(|| layout(self, fastener), Err));
            self.layouts.borrow_mut().insert(joint, Rc::clone(&made));
            made
        })
    }

    /// The round holes of a joint: the axis of each, from where to where on it, and the radius.
    pub fn holes(&self, joint: JointId, fastener: &Fastener) -> Vec<(Line, (f64, f64), f64)> {
        let layout = self.layout(joint, fastener);
        let routes = (*layout).as_ref().map_or(&[][..], |layout| &layout.routes);
        let holes = routes.iter().flat_map(|route| {
            let holes = route.holes.iter();
            holes.map(|hole| (route.line, (hole.from, hole.to), hole.radius))
        });
        holes.collect()
    }

    /// The peg belongs to a tenon it actually crosses. Use the full seat of
    /// an unmeasured pin here, before choosing a steel stock length.
    fn peg_tenon(
        &self,
        parts: &FastenerParts,
        line: &Line,
        pieces: &[Piece],
        seats: &Seats,
    ) -> Option<JointId> {
        if parts.plate.is_some()
            || (parts.kind == FastenerKind::Bore && (parts.slot.is_some() || parts.hole() <= 0.0))
            || !matches!(
                parts.kind,
                FastenerKind::Dowel | FastenerKind::Peg | FastenerKind::Bore
            )
        {
            return None;
        }
        let elements = timbers(pieces);
        let start = seats.below_head(parts);
        let reach = (
            start,
            parts.length.map_or(seats.nut, |length| start + length),
        );
        // Every pierced timber must belong to this mortise. Another sill
        // can lie flush with a cheek without ever having been part of it.
        let mut crossed: Vec<&Joint> = Vec::new();
        for id in &elements {
            for joint in self.joints_of(*id) {
                let JointParams::Tenon(t) = &joint.params else {
                    continue;
                };
                if joint.name_of(*id) != t.guest || crossed.iter().any(|j| j.id == joint.id) {
                    continue;
                }
                if !elements.iter().any(|id| joint.name_of(*id) == t.host)
                    || !self
                        .model
                        .crosses_tenon(joint, line, reach, parts.diameter / 2.0)
                {
                    continue;
                }
                // A saw through the mortise makes one joint per cheek.
                // Count them together only at the very same shoulder.
                if let Some(first) = crossed.first()
                    && !self.model.same_tenon(first, joint)
                {
                    return None;
                }
                crossed.push(joint);
            }
        }
        let first = crossed.first()?;
        let belongs = |id: &ElementId| {
            crossed.iter().any(|joint| {
                matches!(&joint.params, JointParams::Tenon(t)
                if [t.guest, t.host].contains(&joint.name_of(*id)))
            })
        };
        elements.iter().all(belongs).then_some(first.id)
    }

    /// The fasteners of a joint in their places, if they go through any timber.
    pub fn group(&self, joint: JointId, fastener: &Fastener) -> Option<FastenerGroup> {
        let layout = self.layout(joint, fastener);
        let layout = (*layout).as_ref().ok()?;
        let shafts = layout.routes.iter().map(|route| route.shaft.clone());
        Some(FastenerGroup {
            joint,
            shafts: shafts.collect(),
            lines: layout.numbers.clone(),
            plate: layout.plate.as_ref().map(|plate| plate.placed),
            steel: Vec::new(),
        })
    }
}

// ---- where a fastener goes ----

/// A stretch of the axis inside one timber.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Piece {
    pub element: ElementId,
    pub span: Span,
}

/// All stretches in these timbers, in the order in which the axis enters them.
pub(crate) fn pieces(
    bodies: &Bodies<'_>,
    elements: &[ElementId],
    line: &Line,
) -> Solve<Vec<Piece>> {
    let mut found = Vec::new();
    for id in elements {
        let body = bodies.body(*id);
        let body = (*body).as_ref().map_err(Clone::clone)?;
        found.extend(
            body.spans(line)
                .into_iter()
                .map(|span| Piece { element: *id, span }),
        );
    }
    found.sort_by(|a, b| a.span.from.total_cmp(&b.span.from));
    Ok(found)
}

/// Each element once, in the order of the pieces.
pub(crate) fn timbers(pieces: &[Piece]) -> Vec<ElementId> {
    let mut found = Vec::new();
    for piece in pieces {
        if !found.contains(&piece.element) {
            found.push(piece.element);
        }
    }
    found
}

/// Where the head and the nut of one fastener sit, as places on its axis.
#[derive(Debug, Clone, Copy)]
struct Seats {
    /// The faces where the axis goes in and comes out.
    enter: f64,
    leave: f64,
    /// Below the washers, or the head and the nut.
    head: f64,
    nut: f64,
    /// Where the timber starts in which the thread of a screw holds.
    last: f64,
    /// How deep a recess would have to be so that everything lies flat; 0 if it does.
    slanting: f64,
}

impl Seats {
    fn find(parts: &FastenerParts, pieces: &[Piece]) -> Option<Self> {
        let first = pieces.first()?.span;
        let last = pieces
            .iter()
            .max_by(|a, b| a.span.to.total_cmp(&b.span.to))?
            .span;
        let seat = |side: Side, needed: f64| {
            let depth = parts.sink(side).depth;
            // On a slanting face the washer rests on the edge that touches first.
            if depth > 0.0 { depth } else { -needed }
        };
        let head = first.enter.seat_depth(parts.seat_radius(Side::Head));
        let nut = last.leave.seat_depth(parts.seat_radius(Side::Nut));
        let slanting = [(Side::Head, head), (Side::Nut, nut)]
            .into_iter()
            .filter(|(side, needed)| *needed > parts.sink(*side).depth + TOLERANCE)
            .map(|(_, needed)| needed)
            .fold(0.0, f64::max);
        Some(Self {
            enter: first.from,
            leave: last.to,
            head: first.from + seat(Side::Head, head),
            nut: last.to - seat(Side::Nut, nut),
            last: last.from,
            slanting,
        })
    }

    /// Where a fastener of this length starts, below its head.
    fn below_head(&self, parts: &FastenerParts) -> f64 {
        match parts.kind {
            FastenerKind::Bore => self.enter,
            _ => self.head - parts.washer_thickness(Side::Head),
        }
    }

    /// What a length must be at least, or for a pin at most.
    fn needed_length(&self, parts: &FastenerParts) -> f64 {
        match parts.kind {
            FastenerKind::Bolt | FastenerKind::Rod | FastenerKind::Dowel | FastenerKind::Peg => {
                self.nut - self.head + parts.extra_length()
            }
            // EN 1995-1-1, 8.7.2 (3): the thread holds in at least 6 diameters.
            FastenerKind::Screw => self.last - self.below_head(parts) + thread_needed(parts),
            FastenerKind::Bore => self.leave - self.enter,
        }
    }

    /// The longest screw whose tip still has a diameter of wood in front of it.
    fn room(&self, parts: &FastenerParts) -> f64 {
        self.leave - parts.diameter - self.below_head(parts)
    }
}

/// EN 1995-1-1, 8.7.2 (3): the thread of a screw holds in at least 6 diameters.
fn thread_needed(parts: &FastenerParts) -> f64 {
    6.0 * parts.diameter
}

/// The usual screw that holds in the last timber and does not come out of it, if there is one.
fn screw_length(parts: &FastenerParts, seats: &[Seats]) -> Option<f64> {
    let needed = seats.iter().map(|s| s.needed_length(parts));
    let wanted = usual_at_least(needed.fold(0.0, f64::max));
    let room = seats.iter().map(|s| s.room(parts)).fold(f64::MAX, f64::min);
    (wanted <= room + EPS).then_some(wanted)
}

/// A usual screw for the same place: of the same diameter, or of the thickest one below it.
fn screw_that_holds(
    parts: &FastenerParts,
    met: &[(Line, Vec<Piece>, Seats)],
) -> Option<HoldingScrew> {
    let thinner = SCREW_DIAMETERS.into_iter().filter(|d| *d < parts.diameter);
    let mut diameters = std::iter::once(parts.diameter).chain(thinner);
    diameters.find_map(|diameter| {
        let parts = FastenerParts {
            diameter,
            length: None,
            ..parts.clone()
        };
        let seats = met
            .iter()
            .filter_map(|(_, pieces, _)| Seats::find(&parts, pieces));
        let length = screw_length(&parts, &seats.collect::<Vec<_>>())?;
        Some(HoldingScrew { diameter, length })
    })
}

/// How long a fastener has to be that goes through these pieces, and one that is sold and holds in them.
pub(crate) fn enough(
    parts: &FastenerParts,
    pieces: &[Piece],
) -> Option<(f64, Option<HoldingScrew>)> {
    let free = FastenerParts {
        length: None,
        ..parts.clone()
    };
    let seats = Seats::find(&free, pieces)?;
    Some(match parts.kind {
        FastenerKind::Screw => {
            let line = Line {
                origin: DVec3::ZERO,
                direction: DVec3::Z,
            };
            let met = [(line, pieces.to_vec(), seats)];
            (
                at_least(seats.needed_length(&free)),
                screw_that_holds(&free, &met),
            )
        }
        FastenerKind::Dowel | FastenerKind::Peg | FastenerKind::Bore => {
            // The least that `doubts` lets pass: more than LEAST_WOOD into the last timber.
            let from = pieces.iter().map(|p| p.span.from).fold(f64::MIN, f64::max);
            let bare = from - seats.below_head(&free) + LEAST_WOOD;
            let least = (bare + EPS).floor() + 1.0;
            let length = usual_at_least(least);
            let is_sold = free.kind == FastenerKind::Dowel;
            let holds = is_sold && length <= seats.needed_length(&free) + EPS;
            let diameter = parts.diameter;
            (least, holds.then_some(HoldingScrew { diameter, length }))
        }
        FastenerKind::Bolt | FastenerKind::Rod => {
            let length = length_for(&free, &[seats]);
            let diameter = parts.diameter;
            (length, Some(HoldingScrew { diameter, length }))
        }
    })
}

/// The length that does for all these places.
fn length_for(parts: &FastenerParts, seats: &[Seats]) -> f64 {
    let most = |value: fn(&Seats, &FastenerParts) -> f64| {
        seats.iter().map(|s| value(s, parts)).fold(0.0, f64::max)
    };
    let least = |value: fn(&Seats, &FastenerParts) -> f64| {
        seats
            .iter()
            .map(|s| value(s, parts))
            .fold(f64::MAX, f64::min)
    };
    if let Some(length) = parts.length {
        return length;
    }
    match parts.kind {
        FastenerKind::Bolt => usual_at_least(most(Seats::needed_length)),
        FastenerKind::Rod => whole_centimetres(most(Seats::needed_length)),
        // A pin must not stand out, so it is the one a little shorter than the wood.
        FastenerKind::Dowel => usual_at_most(least(Seats::needed_length)),
        FastenerKind::Screw => {
            // If none reaches 6 diameters, it is the longest that fits. `doubts` says so, and whether it will do.
            screw_length(parts, seats).unwrap_or_else(|| usual_at_most(least(Seats::room)))
        }
        FastenerKind::Bore | FastenerKind::Peg => most(Seats::needed_length),
    }
}

/// What a hole of a fastener is for. The holes are named by it, so the values stay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoleKind {
    Shank = 0,
    /// The thread of a screw holds in it. Such a hole is round in any case.
    Thread = 1,
    HeadSink = 2,
    NutSink = 3,
}

/// A round hole on the axis from one place to another.
#[derive(Debug, Clone, Copy)]
struct Hole {
    from: f64,
    to: f64,
    radius: f64,
    /// How far the tool goes past the wood. Tools on one axis must not end in one plane, which the
    /// kernel would have to sort out.
    beyond: f64,
    kind: HoleKind,
}

impl Hole {
    /// The [`CutPlace::role`] of the hole on the line with this number.
    fn role(&self, line: u32) -> u32 {
        let first = line.saturating_mul(HOLE_KINDS);
        first.saturating_add(self.kind as u32)
    }
}

/// One fastener with all that is known about it.
#[derive(Debug)]
struct Route {
    line: Line,
    pieces: Vec<Piece>,
    holes: Vec<Hole>,
    shaft: Shaft,
}

#[derive(Debug)]
struct Layout {
    routes: Vec<Route>,
    /// The number of the line of each route, see [`Axes::numbers`].
    numbers: Vec<u32>,
    /// Along which slotted holes run, in the world.
    slot_way: DVec3,
    plate: Option<Slotted>,
    warnings: Vec<IssueKind>,
}

fn layout(bodies: &Bodies<'_>, fastener: &Fastener) -> Solve<Layout> {
    let parts = &fastener.parts;
    let carrier = fastener
        .elements
        .first()
        .copied()
        .ok_or(IssueKind::FastenerHitsNothing)?;
    let frame = bodies
        .model
        .element(carrier)
        .ok_or(IssueKind::MissingElement(carrier))?
        .frame;
    let axes = fastener.axes.to_world(&frame);
    let lines = axes.lines();
    let mut met = Vec::new();
    let mut numbers = Vec::new();
    for (line, number) in lines.iter().zip(axes.numbers()) {
        let mut pieces = pieces(bodies, &fastener.elements, line)?;
        if let Some(mut seats) = Seats::find(parts, &pieces) {
            // A notch farther down the same timber does not start a new thread
            // seat. Keep other timbers, even unreachable ones, for the warnings.
            if parts.kind == FastenerKind::Screw
                && let Some(length) = parts.length
            {
                let tip = seats.below_head(parts) + length;
                if let Some(last) = pieces
                    .iter()
                    .find(|p| p.span.from < tip && tip + EPS < p.span.to)
                    && pieces
                        .iter()
                        .any(|p| p.element == last.element && p.span.from > tip)
                {
                    let id = last.element;
                    pieces.retain(|p| p.element != id || p.span.from < tip);
                    seats = Seats::find(parts, &pieces).ok_or(IssueKind::FastenerHitsNothing)?;
                }
            }
            met.push((*line, pieces, seats));
            numbers.push(number);
        }
    }
    if met.is_empty() {
        return Err(IssueKind::FastenerHitsNothing);
    }
    let mut warnings: Vec<IssueKind> = fastener
        .elements
        .iter()
        .filter(|id| {
            !met.iter()
                .any(|(_, p, _)| p.iter().any(|p| p.element == **id))
        })
        .map(|id| IssueKind::FastenerMisses(*id))
        .collect();
    let least = usize::try_from(fastener.least).unwrap_or(usize::MAX);
    let missing = lines.len()
        - met
            .iter()
            .filter(|(_, p, _)| timbers(p).len() >= least)
            .count();
    if warnings.is_empty() && missing > 0 {
        warnings.push(IssueKind::FastenersShort {
            missing,
            of: lines.len(),
        });
    }
    // Report missing timbers first. A size issue refuses a new placement but keeps
    // older joints readable. Both named screw heads are round, as are washers.
    let round_head = parts.kind == FastenerKind::Screw
        && matches!(
            parts.screw_head,
            Some(ScrewHead::Countersunk | ScrewHead::Flange)
        );
    for side in [Side::Head, Side::Nut] {
        if parts.sink(side).depth <= 0.0 || round_head || parts.washer(side).is_some() {
            continue;
        }
        let needed = parts.across_corners(side) - CORNER_ALLOWANCE;
        if parts.sink_diameter(side) + EPS < needed {
            warnings.push(IssueKind::SinkTooNarrow { needed });
            break;
        }
    }
    if met.iter().any(|(_, _, s)| s.nut - s.head < LEAST_WOOD) {
        return Err(IssueKind::NoBearingWood);
    }
    // A line that has lost a timber says nothing about how long the others are; that it is short is told already.
    let mut whole = met.clone();
    whole.retain(|(_, p, _)| timbers(p).len() >= if least == 0 { 2 } else { least });
    let meant = if whole.is_empty() { &met } else { &whole };
    let seats: Vec<Seats> = meant.iter().map(|(_, _, seats)| *seats).collect();
    let length = length_for(parts, &seats);
    if (least > 0 || !whole.is_empty())
        && (parts.kind != FastenerKind::Peg || parts.length.is_some())
    {
        warnings.extend(doubts(bodies, parts, length, meant));
    }
    // A bolt, rod or wooden peg is as long as its own timbers need. The holes do not depend on it.
    let own_length = |seats: &Seats| match parts.has_nut() || parts.kind == FastenerKind::Peg {
        true => length_for(parts, std::slice::from_ref(seats)),
        false => length,
    };
    let plate = parts
        .plate
        .map(|plate| slotted(bodies, fastener, &plate, axes.step, &met, &mut warnings));
    let routes = met
        .into_iter()
        .map(|(line, pieces, seats)| {
            let tenon = bodies.peg_tenon(parts, &line, &pieces, &seats);
            // Before version 8 a wooden peg was stored as a dowel. Only the
            // placed article changes, not the joint in the file.
            let peg = tenon.is_some() && parts.kind == FastenerKind::Dowel;
            let length = if peg && parts.length.is_none() {
                seats.needed_length(parts)
            } else {
                own_length(&seats)
            };
            let mut shaft = shaft(parts, length, axes.step, &line, &pieces, &seats)?;
            shaft.tenon = tenon;
            if peg {
                shaft.kind = FastenerKind::Peg;
            }
            Ok(Route {
                holes: holes(parts, length, &pieces, &seats, least == 0),
                shaft,
                line,
                pieces,
            })
        })
        .collect::<Solve<Vec<Route>>>()?;
    let slot_way = axes.slot_way();
    warnings.extend(slot_doubts(bodies, fastener, &routes, slot_way)?);
    Ok(Layout {
        routes,
        numbers,
        slot_way,
        plate: plate.transpose()?,
        warnings,
    })
}

/// A slotted hole in one timber, as it is seen along its axis.
#[derive(Debug, Clone, Copy)]
struct Mouth {
    /// Its middle: along the slotted holes, and across them.
    at: DVec2,
    /// The same place in the frame of the timber.
    local: DVec3,
    is_through: bool,
}

/// What slotted holes do to the timbers: one that reaches from side to side saws a timber in two. Holes that run into one
/// another are one long hole.
fn slot_doubts(
    bodies: &Bodies<'_>,
    fastener: &Fastener,
    routes: &[Route],
    way: DVec3,
) -> Solve<Vec<IssueKind>> {
    let mut found = Vec::new();
    let Some(slot) = fastener.parts.slot else {
        return Ok(found);
    };
    let radius = fastener.parts.hole() / 2.0;
    let half = (slot.length / 2.0 - radius).max(0.0);
    let mut is_joined = false;
    for id in &fastener.elements {
        let body = bodies.body(*id);
        let body = (*body).as_ref().map_err(Clone::clone)?;
        let mut mouths = Vec::new();
        for route in routes.iter().filter(|route| slot.is_in(*id, &route.pieces)) {
            let own = route.pieces.iter().filter(|piece| piece.element == *id);
            let (from, to) = own.fold((f64::MAX, f64::MIN), |(from, to), piece| {
                (from.min(piece.span.from), to.max(piece.span.to))
            });
            // The first one goes through the timbers; the others are for the thread and for heads.
            let hole = route.holes.first().filter(|hole| {
                hole.kind != HoleKind::Thread && hole.from < to - EPS && hole.to > from + EPS
            });
            let Some(hole) = hole else { continue };
            let line = &route.line;
            let across = line.direction.cross(way);
            mouths.push(Mouth {
                at: DVec2::new(line.origin.dot(way), line.origin.dot(across)),
                local: body.frame.point_to_local(line.origin),
                is_through: hole.from < from + EPS && hole.to > to - EPS,
            });
        }
        let Some(first) = routes.first().filter(|_| !mouths.is_empty()) else {
            continue;
        };
        let axis = body.frame.vector_to_local(first.line.direction);
        let way = body.frame.vector_to_local(way);
        // Square to the axis: across the timber and along it. If the axis goes along the timber, both are across it.
        let side = axis.cross(DVec3::X);
        let side = if side.length() < 0.05 {
            DVec3::Y.reject_from_normalized(axis).normalize_or_zero()
        } else {
            side.normalize_or_zero()
        };
        let clusters = joined(&mouths, 2.0 * half, 2.0 * radius);
        is_joined |= clusters.iter().any(|cluster| cluster.len() > 1);
        let (mut is_sawn, mut is_open) = (false, false);
        for side in [side, axis.cross(side)] {
            let reach = way.dot(side).abs() * half + radius;
            for cluster in &clusters {
                let mut room = (f64::MAX, f64::MAX);
                for mouth in cluster {
                    let (low, high) = body.extent(mouth.local, side);
                    room = (room.0.min(-low - reach), room.1.min(high - reach));
                }
                let is_out = [room.0 < 0.05, room.1 < 0.05];
                is_sawn |= is_out == [true; 2] && cluster.iter().all(|mouth| mouth.is_through);
                is_open |= is_out.contains(&true);
            }
        }
        if is_sawn {
            found.push(IssueKind::SlotSaws(*id));
        } else if is_open {
            found.push(IssueKind::SlotOpen(*id));
        }
    }
    if is_joined {
        found.push(IssueKind::SlotsMeet);
    }
    Ok(found)
}

/// The slotted holes that hang together. Each is `length` long between the middles of its ends and `width` wide.
fn joined(mouths: &[Mouth], length: f64, width: f64) -> Vec<Vec<Mouth>> {
    let mut left: Vec<Mouth> = mouths.to_vec();
    let meets = |a: &Mouth, b: &Mouth| {
        let by = (a.at - b.at).abs();
        DVec2::new((by.x - length).max(0.0), by.y).length() < width - 0.05
    };
    let mut found = Vec::new();
    while let Some(first) = left.pop() {
        let mut cluster = vec![first];
        let mut next = 0;
        while let Some(mouth) = cluster.get(next).copied() {
            let (near, rest): (Vec<_>, Vec<_>) =
                left.into_iter().partition(|other| meets(&mouth, other));
            cluster.extend(near);
            left = rest;
            next += 1;
        }
        found.push(cluster);
    }
    found
}

impl Shaft {
    /// A screw can enter a second plate tight against the first without a pilot hole there.
    pub fn tip_in(&self, model: &Model, id: ElementId) -> bool {
        let leave = self.wood.iter().map(|(_, _, to)| *to).fold(0., f64::max);
        if self.kind != FastenerKind::Screw || self.wood.is_empty() || self.length <= leave {
            return false;
        }
        let line = Line {
            origin: self.frame.origin(),
            direction: self.frame.z(),
        };
        let (end, met) = covered_end(&Bodies::new(model), &line, leave, self.length, Some(id));
        met && end + TOLERANCE >= self.length
    }
}

/// For a tip to sit in a further timber, that timber must touch the preceding
/// timber along this axis; it contributes neither thread nor a new hole.
fn covered_end(
    bodies: &Bodies<'_>,
    line: &Line,
    leave: f64,
    tip: f64,
    wanted: Option<ElementId>,
) -> (f64, bool) {
    let mut spans = Vec::new();
    for (id, element) in bodies.model.elements() {
        if element.role != crate::Role::Production || !matches!(element.kind, Kind::Beam { .. }) {
            continue;
        }
        let Some(bounds) = element.bounds() else {
            continue;
        };
        if !segment_meets_box(
            line.origin,
            line.direction,
            (leave, tip),
            bounds.min,
            bounds.max,
        ) {
            continue;
        }
        if let Ok(body) = bodies.body(id).as_ref() {
            let cuts: Vec<_> = body.part.cuts.iter().map(|c| c.cut.clone()).collect();
            let wood = crate::spans::inside_part(&body.part.blank, &cuts, &body.local(line));
            spans.extend(
                wood.into_iter()
                    .filter(|span| {
                        span.length() >= LEAST_WOOD && span.to > leave && span.from < tip
                    })
                    .map(|span| (span, id)),
            );
        }
    }
    spans.sort_by(|(a, _), (b, _)| a.from.total_cmp(&b.from));
    let mut end = leave;
    let mut met = false;
    for (span, id) in spans {
        if span.from > end + EPS {
            break;
        }
        met |= Some(id) == wanted && span.from >= leave - EPS;
        end = end.max(span.to);
        if end >= tip {
            break;
        }
    }
    (end, met)
}

/// What the user should know about lengths and seats although the holes are made.
fn doubts(
    bodies: &Bodies<'_>,
    parts: &FastenerParts,
    length: f64,
    met: &[(Line, Vec<Piece>, Seats)],
) -> Vec<IssueKind> {
    let mut found = Vec::new();
    let needed = met
        .iter()
        .map(|(_, _, seats)| seats.needed_length(parts))
        .fold(0.0, f64::max);
    let is_short = if parts.ends_in_wood() {
        met.iter().any(|(_, pieces, seats)| {
            let tip = seats.below_head(parts) + length;
            pieces.iter().any(|p| p.span.from >= tip - LEAST_WOOD + EPS)
        })
    } else {
        length + TOLERANCE < needed
    };
    if is_short {
        found.push(IssueKind::FastenerTooShort { length, needed });
    } else if parts.kind == FastenerKind::Screw {
        let sits = met.iter().map(|(_, _, seats)| {
            let tip = seats.below_head(parts) + length;
            tip.min(seats.leave) - seats.last
        });
        let (sits, needed) = (sits.fold(f64::MAX, f64::min), thread_needed(parts));
        if sits + TOLERANCE < needed {
            found.push(IssueKind::ThreadTooShort {
                sits,
                needed,
                holds: screw_that_holds(parts, met),
                is_made: parts.length.is_some() || sits >= LEAST_THREAD * parts.diameter - EPS,
            });
        }
    }
    let by = met
        .iter()
        .map(|(line, _, seats)| {
            let tip = seats.below_head(parts) + length;
            let leave = if parts.kind == FastenerKind::Screw && tip > seats.leave + TOLERANCE {
                covered_end(bodies, line, seats.leave, tip, None).0
            } else {
                seats.leave
            };
            tip - leave
        })
        .fold(f64::MIN, f64::max);
    if matches!(
        parts.kind,
        FastenerKind::Screw | FastenerKind::Dowel | FastenerKind::Peg
    ) && by > TOLERANCE
    {
        found.push(IssueKind::FastenerSticksOut { by });
    }
    let needed = met
        .iter()
        .map(|(_, _, seats)| seats.slanting)
        .fold(0.0, f64::max);
    if parts.has_nut() && needed > 0.0 {
        found.push(IssueKind::FastenerNotFlat { needed });
    }
    found
}

/// `goes_on`: what is in one timber only goes on through something that is none.
fn holes(
    parts: &FastenerParts,
    length: f64,
    pieces: &[Piece],
    seats: &Seats,
    goes_on: bool,
) -> Vec<Hole> {
    let Seats { enter, leave, .. } = *seats;
    let tip = seats.below_head(parts) + length;
    let hole = |from: f64, to: f64, diameter: f64| Hole {
        from,
        to,
        radius: diameter / 2.0,
        beyond: OVERSHOOT,
        kind: HoleKind::Shank,
    };
    let is_blind = parts.ends_in_wood() && parts.length.is_some() && tip < leave - EPS;
    let end = if is_blind { tip } else { leave };
    let mut found = Vec::new();
    if parts.kind == FastenerKind::Screw && goes_on && timbers(pieces).len() < 2 {
        found.push(hole(enter, leave.min(tip), parts.hole()));
    } else if parts.kind == FastenerKind::Screw {
        let reached = pieces.iter().filter(|p| p.span.from < tip - LEAST_WOOD);
        let last = reached.map(|p| p.span.from).fold(enter, f64::max);
        found.push(hole(enter, last, parts.hole()));
        found.push(Hole {
            kind: HoleKind::Thread,
            ..hole(last, tip, parts.thread_hole())
        });
    } else {
        found.push(hole(enter, end, parts.hole()));
    }
    found.retain(|h| h.radius > 0.0 && h.to - h.from > EPS);
    let mut widen = |side: Side, from: f64, to: f64| {
        let recess = hole(from, to, parts.sink_diameter(side));
        // Only a real bore covering the entire recess can replace it. A thread hole
        // is always round, even when the head has to travel along a slot.
        let covers = |h: &Hole| {
            (h.kind == HoleKind::Shank || (h.kind == HoleKind::Thread && parts.slot.is_none()))
                && h.from <= from + EPS
                && h.to >= to - EPS
                && h.radius + EPS >= recess.radius
        };
        if to - from > EPS && recess.radius > 0.0 && !found.iter().any(covers) {
            found.push(Hole {
                beyond: 2.0 * OVERSHOOT,
                kind: match side {
                    Side::Head => HoleKind::HeadSink,
                    Side::Nut => HoleKind::NutSink,
                },
                ..recess
            });
        }
    };
    widen(Side::Head, enter, enter + parts.head.depth);
    if parts.kind != FastenerKind::Screw && !is_blind {
        widen(Side::Nut, leave - parts.nut.depth, leave);
    }
    found
}

fn shaft(
    parts: &FastenerParts,
    length: f64,
    step: DVec3,
    line: &Line,
    pieces: &[Piece],
    seats: &Seats,
) -> Solve<Shaft> {
    let grip = seats.nut - seats.head;
    let start = match parts.kind {
        FastenerKind::Bore | FastenerKind::Bolt | FastenerKind::Screw => seats.below_head(parts),
        // What it is longer than needed stands out evenly at both ends.
        FastenerKind::Rod => {
            seats.head
                - parts.washer_thickness(Side::Head)
                - ThreadSize::of(parts.diameter).nut_height
                - (length - grip - parts.extra_length()) / 2.0
                - ThreadSize::of(parts.diameter).pitch
        }
        FastenerKind::Dowel | FastenerKind::Peg if parts.length.is_some() => seats.head,
        FastenerKind::Dowel | FastenerKind::Peg => seats.head + (grip - length) / 2.0,
    };
    let across = step.reject_from_normalized(line.direction);
    let x = if across.length() > 1e-6 {
        across
    } else {
        line.direction.any_orthonormal_vector()
    };
    let reached = |span: &Span| span.to > start + EPS && span.from < start + length - EPS;
    // Include the gap to a partner no longer reached by the tip. Layout
    // already discarded later spans beyond a notch in the tip timber.
    let (air, _) = pieces.iter().fold((0.0, seats.enter), |(air, to), piece| {
        let gap = (piece.span.from - to).max(0.0);
        (air + gap, piece.span.to.max(to))
    });
    let wood = timbers(pieces).into_iter().filter_map(|id| {
        let own = pieces.iter().filter(|piece| piece.element == id);
        let mut own = own.map(|piece| piece.span).filter(reached);
        let first = own.next()?;
        let to = own.map(|span| span.to).fold(first.to, f64::max);
        Some((id, first.from - start, to - start))
    });
    Ok(Shaft {
        tenon: None,
        kind: parts.kind,
        diameter: parts.diameter,
        length,
        screw_head: parts.screw_head,
        frame: Frame::new(
            line.origin + line.direction * start,
            x,
            line.direction.cross(x),
        )?,
        elements: timbers(pieces),
        wood: wood.collect(),
        head_washer: parts.washer(Side::Head),
        nut_washer: parts.washer(Side::Nut),
        head_seat: seats.head - start,
        nut_seat: parts.has_nut().then_some(seats.nut - start),
        air,
    })
}

/// From where to where the tool runs that makes a hole in one timber, whose own stretches of the
/// axis are `own`. In the wood it stops where the hole does, outside it goes on until its round is
/// out of the timber, which is there from `low` to `high`.
fn tool(hole: &Hole, own: &[Span], (low, high): (f64, f64)) -> Option<(f64, f64)> {
    let touches = |span: &Span| span.from < hole.to - EPS && span.to > hole.from + EPS;
    let first = own.iter().position(touches)?;
    let last = own.iter().rposition(touches)?;
    let start = own.get(first)?.from;
    let end = own.get(last)?.to;
    let before = first.checked_sub(1).and_then(|i| own.get(i));
    let after = own.get(last + 1);
    let from = if hole.from > start + EPS {
        hole.from
    } else {
        // In a gap of the timber, for example a mortise, it stays inside the gap.
        before.map_or(low - hole.beyond, |b| b.to + (start - b.to) / 4.0)
    };
    let to = if hole.to < end - EPS {
        hole.to
    } else {
        after.map_or(high + hole.beyond, |a| end + (a.from - end) / 2.0)
    };
    (to - from > EPS).then_some((from, to))
}

/// Removes a hole whose round ends have their middles `half` before and behind the axis. The ends go in straight strokes
/// like the edges of a round tenon.
fn slotted_tool(
    axis: &Line,
    along: DVec3,
    (from, to): (f64, f64),
    (half, radius): (f64, f64),
) -> Solve<Cut> {
    let strokes = 2 * strokes(radius);
    let end = |middle: f64, first: f64| {
        (0..=strokes).map(move |i| {
            let angle = first + PI * f64::from(i) / f64::from(strokes);
            DVec2::new(middle, 0.0) + DVec2::from_angle(angle) * radius
        })
    };
    let outline = end(half, -FRAC_PI_2).chain(end(-half, FRAC_PI_2)).collect();
    let direction = axis.direction;
    let frame = Frame::new(
        axis.origin + direction * from,
        along,
        direction.cross(along),
    )?;
    let region = Region::new(outline, Vec::new())?;
    Ok(Cut::Remove(Shape::prism(frame, region, to - from)?))
}

/// The holes and the slot in one timber.
pub(crate) fn contribution(
    bodies: &Bodies<'_>,
    joint: JointId,
    fastener: &Fastener,
    target: ElementId,
) -> Solve<Contribution> {
    let layout = bodies.layout(joint, fastener);
    let layout = (*layout).as_ref().map_err(Clone::clone)?;
    let body = bodies.body(target);
    let body = (*body).as_ref().map_err(Clone::clone)?;
    let mut out = Contribution {
        warnings: layout.warnings.clone(),
        ..Contribution::default()
    };
    for (route, number) in layout.routes.iter().zip(&layout.numbers) {
        let own = route.pieces.iter().filter(|p| p.element == target);
        let own: Vec<Span> = own.map(|p| p.span).collect();
        let line = body.local(&route.line);
        let slot = fastener.parts.slot;
        let slot = slot.filter(|slot| slot.is_in(target, &route.pieces));
        for hole in &route.holes {
            // How far the round ends of a slotted hole are from the axis. A countersink goes along with its washer.
            let half = slot.filter(|_| hole.kind != HoleKind::Thread);
            let half = half.map(|slot| (slot.length - fastener.parts.hole()) / 2.0);
            let way = body.way(&line, hole.radius + half.unwrap_or(0.0));
            let Some(range) = way.and_then(|way| tool(hole, &own, way)) else {
                continue;
            };
            out.next_at(CutPlace {
                partner: None,
                role: hole.role(*number),
            });
            out.cuts.push(match half {
                Some(half) => {
                    let along = body.frame.vector_to_local(layout.slot_way);
                    slotted_tool(&line, along, range, (half, hole.radius))?
                }
                None if hole.kind == HoleKind::Thread && line.direction.x.abs() > 1.0 - EPS => {
                    // A trip through the roof frame can turn a 66 mm end-grain
                    // tool into 65.99999999999953. The kernel can then reject
                    // the cylindrical face. Only remove roundoff (< 1e-9 mm)
                    // on tools placed and dimensioned in whole millimetres.
                    let at = line.origin + line.direction * range.0;
                    let length = range.1 - range.0;
                    if at.abs_diff_eq(at.round(), 1e-9) && (length - length.round()).abs() < 1e-9 {
                        round_tool(
                            at.round(),
                            line.direction,
                            (0.0, length.round()),
                            hole.radius,
                        )?
                    } else {
                        round_tool(line.origin, line.direction, range, hole.radius)?
                    }
                }
                None => round_tool(line.origin, line.direction, range, hole.radius)?,
            });
        }
    }
    let slots = layout.plate.iter().flat_map(|plate| &plate.slots);
    out.next_at(CutPlace {
        partner: None,
        role: SLOT_ROLE,
    });
    out.cuts.extend(
        slots
            .filter(|(id, _)| *id == target)
            .map(|(_, cut)| cut.clone()),
    );
    Ok(out)
}

// ---- when a timber goes ----

/// Whether the head and the end of one fastener go with a timber although others of its timbers stay.
fn ends_in(route: &Route, gone: ElementId) -> (bool, bool) {
    let shaft = &route.shaft;
    let start = (shaft.frame.origin() - route.line.origin).dot(route.line.direction);
    let tip = start + shaft.length;
    let reached = || {
        let pieces = route.pieces.iter();
        pieces.filter(|piece| piece.span.from < tip - LEAST_WOOD)
    };
    // Timbers can reach into each other, so the tip can be in two.
    let mut around = reached()
        .filter(|piece| piece.span.to >= tip - EPS)
        .peekable();
    let has_end_gone = if around.peek().is_some() {
        around.all(|piece| piece.element == gone)
    } else {
        let last = reached().max_by(|a, b| a.span.to.total_cmp(&b.span.to));
        last.is_some_and(|last| last.element == gone)
    };
    let first = route.pieces.first();
    (first.is_some_and(|p| p.element == gone), has_end_gone)
}

impl Fastener {
    /// `next` is this one without the timber `gone`. Nothing of it is seated anew: a screw keeps its head and its tip where
    /// they are, a blind hole ends where it did, a steel plate stays where it is, a countersink goes with its timber. `None` if that is not to be had.
    pub(crate) fn seated_as_it_was(
        &self,
        mut next: Self,
        gone: ElementId,
        bodies: &Bodies<'_>,
    ) -> Option<Self> {
        let Ok(was) = layout(bodies, self) else {
            return Some(next);
        };
        let is_left = |route: &&Route| route.pieces.iter().any(|piece| piece.element != gone);
        let left: Vec<&Route> = was.routes.iter().filter(is_left).collect();
        let ends: Vec<(bool, bool)> = left.iter().map(|route| ends_in(route, gone)).collect();
        let heads = ends.iter().filter(|(head, _)| *head).count();
        let tips = ends.iter().filter(|(_, tip)| *tip).count();
        let is_blind = self.parts.ends_in_wood() && self.parts.length.is_some();
        match self.parts.kind {
            FastenerKind::Screw => {
                // One of a row whose tip is in the air now is told, if it has fewer timbers than the others.
                let is_told = |route: &&Route| {
                    let rest = timbers(&route.pieces).into_iter().filter(|id| *id != gone);
                    u32::try_from(rest.count()).is_ok_and(|rest| rest < next.least)
                };
                let mut tipless = left.iter().zip(&ends).filter(|(_, (_, tip))| *tip);
                if heads > 0 || tips == left.len() || !tipless.all(|(route, _)| is_told(route)) {
                    return None;
                }
                // The others of a row are not longer or shorter for it.
                let length = left.first().map(|route| route.shaft.length);
                let now = layout(bodies, &next).ok();
                let now = now.and_then(|now| now.routes.first().map(|route| route.shaft.length));
                if now
                    .zip(length)
                    .is_some_and(|(now, was)| (now - was).abs() > EPS)
                {
                    next.parts.length = length;
                }
            }
            FastenerKind::Dowel | FastenerKind::Peg if is_blind && heads > 0 => return None,
            FastenerKind::Bore if is_blind && heads > 0 => {
                let mut lengths = left.iter().map(|route| {
                    let mut rest = route.pieces.iter().filter(|piece| piece.element != gone);
                    let (was, is) = (route.pieces.first()?, rest.next()?);
                    Some(self.parts.length? - (is.span.from - was.span.from))
                });
                let length = lengths.next()??;
                let is_same = |other: Option<f64>| other.is_some_and(|l| (l - length).abs() < EPS);
                if length < LEAST_WOOD || !lengths.all(is_same) {
                    return None;
                }
                next.parts.length = Some(length);
            }
            _ => {}
        }
        for (sink, lost) in [(&mut next.parts.head, heads), (&mut next.parts.nut, tips)] {
            if sink.depth > 0.0 && lost > 0 {
                if lost < left.len() {
                    return None;
                }
                sink.depth = 0.0;
            }
        }
        // The same for a slotted hole in the first or in the last timber.
        let lost = match self.parts.slot.map(|slot| slot.timbers) {
            Some(SlotIn::Head) => heads,
            Some(SlotIn::Nut) => tips,
            _ => 0,
        };
        if lost > 0 {
            if lost < left.len() {
                return None;
            }
            next.parts.slot = None;
        }
        next.parts.plate = self.parts.plate.and_then(|plate| {
            let placed = was.plate.as_ref()?;
            let first = left.first()?;
            let rest = first.pieces.iter().filter(|piece| piece.element != gone);
            let start = (f64::MAX, f64::MIN);
            let (enter, leave) = rest.fold(start, |(from, to), piece| {
                (from.min(piece.span.from), to.max(piece.span.to))
            });
            let middle = placed.placed.frame.origin()
                + placed.placed.frame.z() * (placed.placed.size.z / 2.0);
            let at = (middle - first.line.origin).dot(first.line.direction) - enter;
            let mut slots = placed.slots.iter();
            let is_gone = !placed.slots.is_empty() && slots.all(|(id, _)| *id == gone);
            let is_middle = plate.at.is_none() && (at - (leave - enter) / 2.0).abs() < EPS;
            let at = if is_middle { None } else { Some(at) };
            let is_in = at.is_none_or(|at| at > 0.0 && at < leave - enter);
            (is_in && !is_gone).then_some(Plate { at, ..plate })
        });
        Some(next)
    }
}

// ---- the steel plate ----

#[derive(Debug)]
struct Slotted {
    placed: PlacedPlate,
    slots: Vec<(ElementId, Cut)>,
    /// Whether the depth and the width of the plate are its sizes in all, and not those in each timber from its end.
    is_whole: bool,
}

/// The plate and the slots for it. A timber loses the slot if the plate reaches into it; between two
/// timbers that leave room for it, nothing is cut.
fn slotted(
    bodies: &Bodies<'_>,
    fastener: &Fastener,
    plate: &Plate,
    step: DVec3,
    met: &[(Line, Vec<Piece>, Seats)],
    warnings: &mut Vec<IssueKind>,
) -> Solve<Slotted> {
    let (first, _, seats) = met.first().ok_or(IssueKind::FastenerHitsNothing)?;
    let normal = first.direction;
    let diameter = fastener.parts.diameter;
    let at = plate.at.unwrap_or((seats.leave - seats.enter) / 2.0) + seats.enter;
    let level = normal.dot(first.origin) + at;
    let flat = Flat {
        normal,
        level,
        half: plate.thickness / 2.0,
        met,
        marks: met
            .iter()
            .map(|(line, _, _)| line.origin + normal * (level - normal.dot(line.origin)))
            .collect(),
    };
    let marks = &flat.marks;
    let touched = fastener.elements.iter().copied();
    let touched: Vec<ElementId> = touched
        .filter(|id| flat.touches(*id).next().is_some())
        .collect();
    let (slotted, doubts) = match touched.as_slice() {
        [] => {
            let (placed, doubt) = loose_plate(plate, diameter, step, marks, normal)?;
            let slots = Vec::new();
            let slotted = Slotted {
                placed,
                slots,
                is_whole: true,
            };
            (slotted, Vec::from_iter(doubt))
        }
        [_] => one_by_one(bodies, fastener, plate, step, &flat)?,
        [_, _, ..] if !plate.is_shared => one_by_one(bodies, fastener, plate, step, &flat)?,
        many => {
            let shapes = many.iter().map(|id| bodies.body(*id));
            let shapes: Vec<Rc<Solve<Body>>> = shapes.collect();
            let shapes = shapes.iter().map(|body| (**body).as_ref());
            let shapes: Vec<&Body> = shapes
                .collect::<std::result::Result<_, _>>()
                .map_err(Clone::clone)?;
            let butt = match shapes.as_slice() {
                [a, b] => shared::Butt::find([a, b], normal, marks),
                _ => None,
            };
            if let Some(butt) = butt.filter(|butt| butt.is_for(plate)) {
                let (placed, is_through, doubt) = butt.plate(plate, diameter, marks)?;
                let (slotted, mut doubts) = shared::slots(bodies, fastener, placed, is_through)?;
                doubts.extend(doubt);
                (slotted, doubts)
            } else {
                let axes = shapes.iter().map(|body| body.frame.x());
                let (placed, doubt) = shared::around(plate, diameter, marks, normal, axes)?;
                let (slotted, mut doubts) = shared::slots(bodies, fastener, placed, false)?;
                doubts.extend(doubt);
                let slotted = Slotted {
                    is_whole: true,
                    ..slotted
                };
                (slotted, doubts)
            }
        }
    };
    let doubts = if doubts.is_empty() {
        flat.past(&slotted.placed, diameter / 2.0)
    } else {
        doubts
    };
    for doubt in doubts {
        if !warnings.contains(&doubt) {
            warnings.push(doubt);
        }
    }
    Ok(slotted)
}

/// The plane in which a plate lies.
struct Flat<'a> {
    normal: DVec3,
    /// Of its middle, and half its thickness.
    level: f64,
    half: f64,
    met: &'a [(Line, Vec<Piece>, Seats)],
    /// Where each fastener goes through the middle of the plate.
    marks: Vec<DVec3>,
}

impl Flat<'_> {
    /// For each fastener that goes through this timber in the level of the plate: its mark, and whether the plate comes
    /// out of the timber there on either side.
    fn touches(&self, id: ElementId) -> impl Iterator<Item = (DVec3, (bool, bool))> {
        let each = self.met.iter().zip(&self.marks);
        each.filter_map(move |((line, pieces, _), mark)| {
            let at = self.level - self.normal.dot(line.origin);
            let (low, high) = (at - self.half, at + self.half);
            let own = pieces.iter().filter(|p| p.element == id);
            let span = own
                .map(|p| p.span)
                .find(|span| span.from < high - EPS && span.to > low + EPS)?;
            Some((*mark, (low <= span.from + EPS, high >= span.to - EPS)))
        })
    }

    /// The fasteners that go past the edges of the plate, told for the first timber that each of them goes through.
    fn past(&self, placed: &PlacedPlate, radius: f64) -> Vec<IssueKind> {
        let mut found = Vec::new();
        let first = |pieces: &[Piece]| pieces.first().map(|piece| piece.element);
        let each = || self.met.iter().zip(&self.marks);
        for id in each().filter_map(|((_, pieces, _), _)| first(pieces)) {
            let own = each().filter(|((_, pieces, _), _)| first(pieces) == Some(id));
            let held: Vec<bool> = own.map(|(_, mark)| placed.holds(*mark, radius)).collect();
            let missing = held.iter().filter(|is_held| !**is_held).count();
            let of = held.len();
            let kind = IssueKind::FastenersPassPlate { id, missing, of };
            if missing > 0 && !found.contains(&kind) {
                found.push(kind);
            }
        }
        found
    }
}

/// Each timber gets a slot of the size of the plate from its own end or side. Slots that lie in one rectangle hold one
/// plate; with others the plate is the one of the first timber.
fn one_by_one(
    bodies: &Bodies<'_>,
    fastener: &Fastener,
    plate: &Plate,
    step: DVec3,
    flat: &Flat<'_>,
) -> Solve<(Slotted, Vec<IssueKind>)> {
    let (normal, marks) = (flat.normal, &flat.marks);
    let mut seen: Vec<(ElementId, PlacedPlate)> = Vec::new();
    let mut slots = Vec::new();
    let mut doubts: Vec<IssueKind> = Vec::new();
    for id in &fastener.elements {
        let Some((_, open)) = flat.touches(*id).next() else {
            continue;
        };
        let body = bodies.body(*id);
        let body = (*body).as_ref().map_err(Clone::clone)?;
        match slot(*id, body, fastener, plate, marks, normal, open) {
            Ok((cut, plate, doubt)) => {
                slots.push((*id, cut));
                seen.push((*id, plate));
                doubts.extend(doubt);
            }
            Err(kind) => doubts.push(kind),
        }
    }
    let placed = match one_plate(&seen) {
        Some((placed, left_out)) => {
            for id in left_out {
                // Of the fasteners in this timber, those that go past the steel.
                let radius = fastener.parts.diameter / 2.0;
                let own = flat.touches(id);
                let held: Vec<bool> = own.map(|(mark, _)| placed.holds(mark, radius)).collect();
                let missing = held.iter().filter(|is_held| !**is_held).count();
                if missing > 0 {
                    let of = held.len();
                    doubts.push(IssueKind::PlateLeavesSlot { id, missing, of });
                }
            }
            placed
        }
        None => {
            let (placed, doubt) = loose_plate(plate, fastener.parts.diameter, step, marks, normal)?;
            doubts.extend(doubt.filter(|_| doubts.is_empty()));
            placed
        }
    };
    let slotted = Slotted {
        placed,
        slots,
        is_whole: false,
    };
    Ok((slotted, doubts))
}

/// The plate for all these slots, each given with the plate that would fill it. Slots of one width that open
/// towards each other hold one plate, from the ground of the first to that of the other. Beside it the timbers whose
/// slots are no part of that rectangle; the plate is the one of the first timber then.
fn one_plate(seen: &[(ElementId, PlacedPlate)]) -> Option<(PlacedPlate, Vec<ElementId>)> {
    let mut placed = seen.first()?.1;
    let mut far = None;
    let mut left_out = Vec::new();
    for (id, own) in seen.iter().skip(1) {
        // The ground of the other slot is at x = 0 of its own plate.
        let ground = placed.frame.point_to_local(own.frame.origin());
        let way = placed.frame.vector_to_local(own.frame.x());
        let side = ground.y + placed.frame.vector_to_local(own.frame.y()).y * own.size.y;
        let same = |a: f64, b: f64| (a - b).abs() < ONE_PLATE;
        let is_as_wide = same(ground.y.min(side), 0.0) && same(ground.y.max(side), placed.size.y);
        let is_filled = if way.x > 0.0 {
            same(ground.x, 0.0)
        } else {
            ground.x > ONE_PLATE && far.is_none_or(|far| same(far, ground.x))
        };
        if way.x.abs() < 1.0 - 1e-9 || !is_as_wide || !is_filled {
            left_out.push(*id);
        } else if way.x < 0.0 {
            far = Some(ground.x);
        }
    }
    placed.size.x = far.unwrap_or(placed.size.x);
    Some((placed, left_out))
}

fn spread(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)))
}

/// The slot in one beam, open to that end, or else that side, from which the plate gets to all
/// fasteners. Everything here is in the frame of the beam but the result of `PlacedPlate`. With it comes what
/// size the plate should have if it holds the fasteners too close to its edges.
fn slot(
    id: ElementId,
    body: &Body,
    fastener: &Fastener,
    plate: &Plate,
    marks: &[DVec3],
    normal: DVec3,
    (open_below, open_above): (bool, bool),
) -> Solve<(Cut, PlacedPlate, Option<IssueKind>)> {
    let Kind::Beam { section, length } = &body.part.kind else {
        return Err(IssueKind::NotABeam(id));
    };
    let radius = fastener.parts.diameter / 2.0;
    let edge = PLATE_EDGE * fastener.parts.diameter;
    let n = body.frame.vector_to_local(normal);
    let marks: Vec<DVec3> = marks
        .iter()
        .map(|p| body.frame.point_to_local(*p))
        .collect();
    let (start, end) = (-body.part.extension.0, length + body.part.extension.1);
    let mut sides = vec![(DVec3::NEG_X, -start), (DVec3::X, end)];
    if let Section::Rect { width, height } = section {
        sides.extend([
            (DVec3::Z, *height),
            (DVec3::NEG_Z, 0.0),
            (DVec3::Y, *width),
            (DVec3::NEG_Y, 0.0),
        ]);
    }
    // Each side with the way out in the plane of the plate, and how far the marks lie inside.
    let ways: Vec<(DVec3, f64, f64)> = sides
        .into_iter()
        .filter_map(|(outward, level)| {
            let way = outward.reject_from_normalized(n);
            let way = (way.length() > 0.7).then(|| way.normalize())?;
            let inside = |p: &DVec3| (level - outward.dot(*p)) / outward.dot(way);
            let (near, far) = spread(marks.iter().map(inside));
            Some((way, near, far))
        })
        .collect();
    let nearest = |a: &&(DVec3, f64, f64), b: &&(DVec3, f64, f64)| a.1.total_cmp(&b.1);
    let is_end = |way: &DVec3| way.x.abs() > 0.7;
    let reaches = |far: f64| plate.depth.is_none_or(|depth| far + radius <= depth);
    let of_kind = |wanted: bool| {
        let fits = ways
            .iter()
            .filter(|(way, _, far)| is_end(way) == wanted && reaches(*far));
        fits.min_by(nearest)
    };
    let extent = |way: DVec3| spread(marks.iter().map(|p| n.cross(way).dot(*p)));
    let wide = |way: DVec3| {
        let (left, right) = extent(way);
        right - left + 2.0 * edge
    };
    let Some((way, near, far)) = of_kind(true).or_else(|| of_kind(false)).copied() else {
        let least = ways.iter().min_by(|a, b| a.2.total_cmp(&b.2));
        let (way, _, far) = least.ok_or(IssueKind::PlateMisses)?;
        // One of that depth may reach them from an end already, and then has to go on from there.
        let ends = ways
            .iter()
            .filter(|(end, _, past)| is_end(end) && past + radius <= far + edge);
        let (way, _, far) = ends
            .min_by(nearest)
            .unwrap_or(&(*way, 0.0, *far))
            .to_owned();
        return Err(IssueKind::PlateTooSmall {
            width: wide(way),
            depth: far + edge,
        });
    };
    let depth = plate
        .depth
        .unwrap_or_else(|| ((far + edge) / 10.0 - EPS).ceil() * 10.0);
    let too_small = IssueKind::PlateTooSmall {
        width: wide(way),
        depth: far + edge,
    };
    let is_small = depth < far + edge - EPS || plate.width.is_some_and(|w| w < wide(way) - EPS);
    let across = n.cross(way);
    let (left, right) = extent(way);
    let whole = body.extent(DVec3::ZERO, across);
    let (left, right, spare) = match plate.width {
        Some(width) if (right - left) / 2.0 + radius > width / 2.0 => {
            return Err(too_small);
        }
        Some(width) => {
            let middle = (left + right) / 2.0;
            (middle - width / 2.0, middle + width / 2.0, 0.0)
        }
        None => (whole.0, whole.1, OVERSHOOT),
    };
    let face = marks.iter().map(|p| way.dot(*p)).fold(f64::MIN, f64::max) + near;
    let far_out = body.extent(DVec3::ZERO, way).1 + OVERSHOOT;
    let level = marks.first().map_or(0.0, |p| n.dot(*p));
    let half = plate.thickness / 2.0;
    let (low, high) = (level - half, level + half);
    let corner = |along: f64, side: f64, up: f64| way * along + across * side + n * up;
    let deepest = face - depth;
    let low_open = if open_below { low - OVERSHOOT } else { low };
    let high_open = if open_above { high + OVERSHOOT } else { high };
    let cut = Shape::block(
        Frame::new(corner(deepest, left - spare, low_open), way, across)?,
        DVec3::new(
            far_out - deepest,
            right - left + 2.0 * spare,
            high_open - low_open,
        ),
    )?;
    let seen = PlacedPlate {
        frame: body
            .frame
            .compose(&Frame::new(corner(deepest, left, low), way, across)?)?,
        size: DVec3::new(depth, right - left, plate.thickness),
    };
    Ok((Cut::Remove(cut), seen, is_small.then_some(too_small)))
}

/// A plate between two timbers: around the fasteners, with two diameters to its edges. With it comes what size
/// it should have if the given one is less.
fn loose_plate(
    plate: &Plate,
    diameter: f64,
    step: DVec3,
    marks: &[DVec3],
    normal: DVec3,
) -> Solve<(PlacedPlate, Option<IssueKind>)> {
    let way = step.reject_from_normalized(normal);
    let way = if way.length() > 1e-6 {
        way.normalize()
    } else {
        normal.any_orthonormal_vector()
    };
    let across = normal.cross(way);
    let sized = |direction: DVec3, given: Option<f64>| {
        let (low, high) = spread(marks.iter().map(|p| direction.dot(*p)));
        let needed = high - low + 2.0 * PLATE_EDGE * diameter;
        let size = given.unwrap_or(needed);
        ((low + high - size) / 2.0, size, needed)
    };
    let (along, depth, deep) = sized(way, plate.depth);
    let (side, width, wide) = sized(across, plate.width);
    let is_small = depth < deep - EPS || width < wide - EPS;
    let too_small = IssueKind::PlateTooSmall {
        width: wide,
        depth: deep,
    };
    let level = marks.first().map_or(0.0, |p| normal.dot(*p)) - plate.thickness / 2.0;
    let placed = PlacedPlate {
        frame: Frame::new(way * along + across * side + normal * level, way, across)?,
        size: DVec3::new(depth, width, plate.thickness),
    };
    Ok((placed, is_small.then_some(too_small)))
}

// ---- placing ----

/// Where a line goes through a timber, measured from its start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    pub element: ElementId,
    pub from: f64,
    pub to: f64,
}

/// The timbers of `among` that each line, given by its two ends, goes through, in the order in which
/// it enters them. One that it leaves and enters again counts as one. `None` for a line that is
/// none, or that meets a timber whose cuts do not work.
pub fn crossings(
    model: &Model,
    lines: &[(DVec3, DVec3)],
    among: &[ElementId],
) -> Vec<Option<Vec<Crossing>>> {
    let bodies = Bodies::new(model);
    let with_box = among.iter().filter_map(|id| {
        let element = model.element(*id)?;
        Some((*id, element.frame, near_box(element)))
    });
    let boxes: Vec<(ElementId, Frame, (DVec3, DVec3))> = with_box.collect();
    let through = |(start, end): &(DVec3, DVec3)| {
        let length = (end - start).length();
        let direction = (end - start).try_normalize()?;
        let line = Line {
            origin: *start,
            direction,
        };
        let near = boxes.iter().filter(|(_, frame, (low, high))| {
            segment_meets_box(
                frame.point_to_local(line.origin),
                frame.vector_to_local(line.direction),
                (0.0, length),
                *low,
                *high,
            )
        });
        let near: Vec<ElementId> = near.map(|(id, ..)| *id).collect();
        let mut found: Vec<Crossing> = Vec::new();
        for Piece { element, span } in pieces(&bodies, &near, &line).ok()? {
            let (from, to) = (span.from, span.to);
            if to < LEAST_WOOD || from > length - LEAST_WOOD {
                continue;
            }
            match found.iter_mut().find(|known| known.element == element) {
                Some(known) => known.to = to,
                None => found.push(Crossing { element, from, to }),
            }
        }
        Some(found)
    };
    lines.iter().map(through).collect()
}

/// Whether the line comes near the element, joints included that make it longer.
pub(crate) fn is_near(element: &Element, line: &Line) -> bool {
    let (low, high) = near_box(element);
    segment_meets_box(
        element.frame.point_to_local(line.origin),
        element.frame.vector_to_local(line.direction),
        (f64::MIN, f64::MAX),
        low,
        high,
    )
}

/// The box in which the element lies, in its frame, joints included that make it longer.
fn near_box(element: &Element) -> (DVec3, DVec3) {
    let range = match &element.kind {
        Kind::Beam { length, .. } => (-MAX_END_GAP, length + MAX_END_GAP),
        Kind::Panel { .. } | Kind::Body(_) => (0.0, 0.0),
    };
    let corners = blank_corners(element, range);
    corners.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(l, h), c| (l.min(*c), h.max(*c)),
    )
}

/// The stretches a new fastener is meant to go through: from its start on, as far as it reaches.
pub(crate) fn meant(
    bodies: &Bodies<'_>,
    parts: &FastenerParts,
    reach: Option<f64>,
    candidates: &[(ElementId, &Element)],
    line: &Line,
) -> Solve<Vec<Piece>> {
    let near = candidates.iter().filter(|(_, e)| is_near(e, line));
    let near: Vec<ElementId> = near.map(|(id, _)| *id).collect();
    let mut found = pieces(bodies, &near, line)?;
    let reach = reach.unwrap_or(f64::MAX);
    found.retain(|p| p.span.to >= LEAST_WOOD && p.span.from <= reach - LEAST_WOOD);
    if let (true, Some(length), Some(seats)) = (
        parts.ends_in_wood(),
        parts.length,
        Seats::find(parts, &found),
    ) {
        let tip = seats.below_head(parts) + length;
        found.retain(|p| p.span.from < tip - LEAST_WOOD);
    }
    Ok(found)
}

/// Finds the timbers for new fasteners: every one on the axes, or those of `among`. A place where
/// they cannot work is refused; doubts about lengths and seats show up as issues of the joint.
pub fn place(
    model: &Model,
    parts: &FastenerParts,
    at: &Placement,
    among: Option<&[ElementId]>,
) -> Result<Fastener> {
    place_in(&Bodies::new(model), parts, at, among).map(|placed| placed.fastener)
}

/// The same for a fastener that is there already. What is wrong with its sizes, as a plate that is too small, does
/// not keep it from going to another place; it stays an issue of the joint.
pub fn place_anew(
    model: &Model,
    parts: &FastenerParts,
    at: &Placement,
    among: Option<&[ElementId]>,
) -> Result<Fastener> {
    let bodies = Bodies::new(model);
    let (fastener, trial) = tried(&bodies, parts, at, among)?;
    let mut warnings = trial.warnings.into_iter();
    match warnings.find(|kind| !kind.is_advice() && !kind.is_about_size()) {
        Some(kind) => Err(ModelError::Unfit(kind)),
        None => Ok(fastener),
    }
}

impl Model {
    /// Plain through drillings across a tenon that can take a peg without moving or extending the hole.
    /// A blind drilling keeps its own depth and anchor.
    pub fn peg_drillings(&self) -> Vec<(JointId, JointId, Fastener)> {
        let bodies = Bodies::new(self);
        self.joints()
            .filter(|joint| joint.enabled)
            .filter_map(|joint| {
                let JointParams::Drilling(bore) = &joint.params else {
                    return None;
                };
                let [first, _] = bore.elements.as_slice() else {
                    return None;
                };
                if bore.depth.is_some() {
                    return None;
                }
                let tenon = bodies.joints_of(*first).iter().find(|other| {
                    matches!(other.params, JointParams::Tenon(_))
                        && self.is_peg_of(joint, std::slice::from_ref(*other))
                })?;
                let (start, direction) = bore.place(&bodies);
                let at = Placement {
                    start,
                    direction,
                    reach: None,
                    along: None,
                    across: None,
                    count: 1,
                    spacing: None,
                    rows: 1,
                    row_spacing: None,
                    slot: None,
                };
                let parts = FastenerParts::new(FastenerKind::Peg, bore.diameter);
                let placed = place_in(&bodies, &parts, &at, Some(&bore.elements)).ok()?;
                (placed.fastener.elements.len() == 2).then_some((
                    tenon.id,
                    joint.id,
                    placed.fastener,
                ))
            })
            .collect()
    }
}

/// A new fastener with what is known about it.
pub(crate) struct Placed {
    pub fastener: Fastener,
    pub shafts: Vec<Shaft>,
    /// Doubts about lengths and seats.
    pub advice: Vec<IssueKind>,
}

/// The same for many fasteners in one model, whose bodies need to be found only once.
pub(crate) fn place_in(
    bodies: &Bodies<'_>,
    parts: &FastenerParts,
    at: &Placement,
    among: Option<&[ElementId]>,
) -> Result<Placed> {
    let (fastener, trial) = tried(bodies, parts, at, among)?;
    match trial.warnings.iter().find(|kind| !kind.is_advice()) {
        Some(kind) => Err(ModelError::Unfit(kind.clone())),
        None => Ok(Placed {
            shafts: trial.routes.into_iter().map(|route| route.shaft).collect(),
            advice: trial.warnings,
            fastener,
        }),
    }
}

/// The fastener that goes there, and how it would lie.
fn tried(
    bodies: &Bodies<'_>,
    parts: &FastenerParts,
    at: &Placement,
    among: Option<&[ElementId]>,
) -> Result<(Fastener, Layout)> {
    let model = bodies.model;
    parts.validate()?;
    let single = Axes {
        start: at.start,
        direction: at.direction,
        reach: at.reach,
        step: DVec3::ZERO,
        count: 1,
        row_step: DVec3::ZERO,
        rows: 1,
        slot: None,
    };
    single.validate()?;
    let candidates: Vec<(ElementId, &Element)> = match among {
        None => model.elements().collect(),
        Some(ids) => ids
            .iter()
            .map(|id| {
                Ok((
                    *id,
                    model.element(*id).ok_or(ModelError::UnknownElement(*id))?,
                ))
            })
            .collect::<Result<_>>()?,
    };
    let find =
        |line: &Line| meant(bodies, parts, at.reach, &candidates, line).map_err(ModelError::Unfit);
    if !at.direction.is_finite() || at.direction.length() < 1e-9 {
        return Err(ModelError::Invalid("a fastener needs a direction"));
    }
    let direction = at.direction.normalize();
    let first = find(&Line {
        origin: at.start,
        direction,
    })?;
    let carrier = first
        .first()
        .and_then(|piece| model.element(piece.element))
        .ok_or(ModelError::Unfit(IssueKind::FastenerHitsNothing))?;
    let frame = carrier.frame;
    let axes = at.axes(parts, &frame);
    axes.validate()?;
    let lines = axes.lines();
    let mut met = Vec::with_capacity(lines.len());
    for line in &lines {
        met.push(timbers(&find(line)?));
    }
    let missing = met.iter().filter(|list| list.is_empty()).count();
    if missing > 0 {
        return Err(ModelError::Unfit(IssueKind::FastenersShort {
            missing,
            of: lines.len(),
        }));
    }
    let least = met.iter().map(Vec::len).min().unwrap_or(1);
    let mut elements: Vec<ElementId> = Vec::new();
    for id in met.into_iter().flatten() {
        if !elements.contains(&id) {
            elements.push(id);
        }
    }
    let fastener = Fastener {
        elements,
        axes: axes.to_local(&frame),
        parts: parts.clone(),
        least: u32::try_from(least).unwrap_or(u32::MAX),
        limited: among.is_some(),
    };
    fastener.validate()?;
    let trial = layout(bodies, &fastener).map_err(ModelError::Unfit)?;
    let is_long = |slot: Slot| {
        let mut routes = trial.routes.iter();
        routes.any(|route| {
            let mut pieces = route.pieces.iter();
            pieces.any(|piece| slot.is_in(piece.element, &route.pieces))
        })
    };
    if parts.slot.is_some_and(|slot| !is_long(slot)) {
        return Err(ModelError::Invalid(
            "a slotted hole in the middle needs three timbers",
        ));
    }
    Ok((fastener, trial))
}

/// A fastener whose timbers were cut apart or joined: its axes, given in the world, stay where they
/// are, and it belongs to those of `among` that they go through, or to all if there is none.
pub fn refit(model: &Model, old: &Fastener, axes: &Axes, among: &[ElementId]) -> Fastener {
    refit_with_shafts(model, old, axes, among, None)
}

/// Like [`refit`], but when sawing under screws, stop at each old tip before sizing them anew.
pub fn refit_with_shafts(
    model: &Model,
    old: &Fastener,
    axes: &Axes,
    among: &[ElementId],
    previous: Option<&FastenerGroup>,
) -> Fastener {
    let bodies = Bodies::new(model);
    let met: Vec<Vec<ElementId>> = axes
        .lines()
        .iter()
        .zip(axes.numbers())
        .map(|(line, number)| {
            let mut found = pieces(&bodies, among, line).unwrap_or_default();
            if let Some(group) = previous
                && let Ok(i) = group.lines.binary_search(&number)
                && let Some(shaft) = group.shafts.get(i)
            {
                let start = (shaft.frame.origin() - line.origin).dot(line.direction);
                found.retain(|p| {
                    p.span.to > start + EPS && p.span.from < start + shaft.length - EPS
                });
            }
            timbers(&found)
        })
        .collect();
    let hit = among.iter().filter(|id| met.iter().any(|m| m.contains(id)));
    let hit: Vec<ElementId> = hit.copied().collect();
    let elements = if hit.is_empty() { among.to_vec() } else { hit };
    // Where some may hold in one timber only, that stays so.
    let fewest = old.least.min(1) as usize;
    let least = met.iter().map(Vec::len).min().unwrap_or(1).max(fewest);
    let least = if fewest == 0 { 0 } else { least };
    let carrier = elements.first().and_then(|id| model.element(*id));
    Fastener {
        axes: carrier.map_or(*axes, |carrier| axes.to_local(&carrier.frame)),
        elements,
        least: u32::try_from(least).unwrap_or(u32::MAX),
        ..old.clone()
    }
}
