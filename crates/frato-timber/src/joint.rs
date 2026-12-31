use std::fmt;

use frato_geom::DVec3;
use serde::{Deserialize, Serialize};

use crate::anchor::{Anchor, validate_direction};
use crate::bound::Binding;
use crate::edge_profile::EdgeProfile;
use crate::element::{ElementId, MAX_COORDINATE, MAX_DIMENSION};
use crate::error::{ModelError, Result, bounded, limits, positive_bounded};
use crate::fastener::Fastener;
use crate::head::Head;
use crate::pieces::FurtherPiece;
use crate::recess::Recess;
use crate::steel::{Bracket, Hanger};

/// The id of a joint. Numbers are never reused within one model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JointId(pub u64);

/// As messages write it and the command line reads it: `#3`.
impl fmt::Display for JointId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

impl JointId {
    /// `J3`, for files of other programs, see [`ElementId::code`].
    pub fn code(self) -> String {
        format!("J{}", self.0)
    }
}

/// An end of a beam: `Start` at local X = 0, `End` at X = length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Start,
    End,
}

impl End {
    pub(crate) fn opposite(self) -> Self {
        match self {
            Self::Start => Self::End,
            Self::End => Self::Start,
        }
    }
}

/// A face of a beam with a rectangular section, named by its local normal: `YMin` is the face at
/// Y = 0 (normal -Y), `YMax` at Y = width, `ZMin` at Z = 0, `ZMax` at Z = height, `XMin` the start
/// face and `XMax` the end face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    XMin,
    XMax,
    YMin,
    YMax,
    ZMin,
    ZMax,
}

impl Face {
    pub fn opposite(self) -> Self {
        match self {
            Self::XMin => Self::XMax,
            Self::XMax => Self::XMin,
            Self::YMin => Self::YMax,
            Self::YMax => Self::YMin,
            Self::ZMin => Self::ZMax,
            Self::ZMax => Self::ZMin,
        }
    }

    /// True if both faces are normal to the same local axis.
    pub(crate) fn same_axis(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::XMin | Self::XMax, Self::XMin | Self::XMax)
                | (Self::YMin | Self::YMax, Self::YMin | Self::YMax)
                | (Self::ZMin | Self::ZMax, Self::ZMin | Self::ZMax)
        )
    }
}

/// Largest angle an end plane may be tilted from the square end, in radians (80 degrees).
pub const MAX_END_ANGLE: f64 = 80.0 * std::f64::consts::PI / 180.0;
/// The flank of a dovetail stands off by 1 to 45 degrees, in radians.
pub const FLANK_ANGLES: std::ops::RangeInclusive<f64> =
    std::f64::consts::PI / 180.0..=std::f64::consts::FRAC_PI_4;

/// Cuts one end of a beam with a plane. Decision: the plane is the square end face turned about
/// local Z by `mitre`, then about local Y by `plumb`, and it passes through the corner of the end
/// face that stays longest, so only a wedge goes. `inset` moves it towards the beam, never away.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EndCut {
    pub element: ElementId,
    pub end: End,
    pub mitre: f64,
    pub plumb: f64,
    pub inset: f64,
}

/// A guest end cut flush with a side face of the host. Decision: the face plane is infinite; the
/// blank grows to reach the face if the guest stops short, by at most 1000 mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Trim {
    pub guest: ElementId,
    pub guest_end: End,
    pub host: ElementId,
    pub host_face: Face,
}

/// What a tenon looks like from its tip.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum TenonShape {
    /// With four sharp edges.
    #[default]
    Square,
    /// Half round on both of its narrow sides.
    Round,
    /// Its edges have this radius, or that of [`Self::Round`] where there is not room for so much.
    Radius(f64),
}

impl TenonShape {
    fn is_square(&self) -> bool {
        matches!(self, Self::Square)
    }
}

/// Which way a tenon goes from its shoulder, where the guest leans. All three are the same at a right angle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TenonDirection {
    /// Along the guest, with an end square to that.
    #[default]
    Axis,
    /// Along the guest, with an end parallel to the shoulder and the toe cut off square to it, so that the mortise is
    /// equally deep everywhere.
    Flat,
    /// Square to the shoulder.
    Square,
}

impl TenonDirection {
    /// For a new tenon, if nobody chose. Those that are there keep their own, whatever this says.
    pub const USUAL: Self = Self::Flat;
}

/// A tenon on the guest end with its mortise in the host.
///
/// Decisions: the shoulder is the host face plane, whatever angle the guest meets it at. The
/// tenon runs along the guest axis; `length` is measured from the shoulder at the section centre.
/// `thickness` lies along the guest's local Y, `width` along local Z; the offsets move the tenon
/// from the section centre. The blank grows by the tenon, or by the toe of an oblique shoulder if that
/// lies further out. `play` enlarges the mortise on every side and at the bottom.
///
/// With [`TenonDirection::Square`] the tenon stands square on the shoulder: `length` is the depth of the mortise, and
/// `width` lies along the shoulder. It stands in the middle of the strip that has wood over the whole
/// length; the offsets count from there. With [`TenonDirection::Flat`] the sizes are those along the guest, but `length`
/// is the depth of the mortise too. For both the guest has to lean towards one of its own sides.
///
/// One with round edges always stands square, as the machines that make it know no other. The radius of the mortise is
/// larger by the play.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "TenonInFile", into = "TenonInFile")]
pub struct Tenon {
    pub guest: ElementId,
    pub guest_end: End,
    pub host: ElementId,
    pub host_face: Face,
    pub thickness: f64,
    pub width: f64,
    pub length: f64,
    pub offset_y: f64,
    pub offset_z: f64,
    pub play: f64,
    pub direction: TenonDirection,
    pub shape: TenonShape,
}

/// A tenon as files have it. One that says nothing about its direction goes along its guest, whatever is usual now.
#[derive(Serialize, Deserialize)]
struct TenonInFile {
    guest: ElementId,
    guest_end: End,
    host: ElementId,
    host_face: Face,
    thickness: f64,
    width: f64,
    length: f64,
    offset_y: f64,
    offset_z: f64,
    play: f64,
    /// Files from before there was a choice do not have it. Only written if it is set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    square: bool,
    /// The same; from version 7 on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    flat: bool,
    /// Files from before there was a choice do not have it. Only written if it is not square.
    #[serde(default, skip_serializing_if = "TenonShape::is_square")]
    shape: TenonShape,
}

impl From<Tenon> for TenonInFile {
    fn from(p: Tenon) -> Self {
        Self {
            guest: p.guest,
            guest_end: p.guest_end,
            host: p.host,
            host_face: p.host_face,
            thickness: p.thickness,
            width: p.width,
            length: p.length,
            offset_y: p.offset_y,
            offset_z: p.offset_z,
            play: p.play,
            square: p.direction == TenonDirection::Square,
            flat: p.direction == TenonDirection::Flat,
            shape: p.shape,
        }
    }
}

impl TryFrom<TenonInFile> for Tenon {
    type Error = ModelError;

    fn try_from(p: TenonInFile) -> Result<Self> {
        let direction = match (p.square, p.flat) {
            (false, false) => TenonDirection::Axis,
            (false, true) => TenonDirection::Flat,
            (true, false) => TenonDirection::Square,
            (true, true) => {
                return Err(ModelError::Invalid("a tenon is either square or flat"));
            }
        };
        Ok(Self {
            guest: p.guest,
            guest_end: p.guest_end,
            host: p.host,
            host_face: p.host_face,
            thickness: p.thickness,
            width: p.width,
            length: p.length,
            offset_y: p.offset_y,
            offset_z: p.offset_z,
            play: p.play,
            direction,
            shape: p.shape,
        })
    }
}

/// Two crossing beams of rectangular section. Decision: the overlap is split along the common
/// normal of both axes; `first` loses `ratio` of the overlap depth on the side facing `second`,
/// `second` loses the rest on the side facing `first`. At exactly equal height `second` is taken
/// to lie on the positive side of `first_axis x second_axis`, or with `opposite` on the other one.
/// `clearance` is left between the bases of the notches, which both go deeper by their share of it, and
/// at each side of both.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HalfLap {
    pub first: ElementId,
    pub second: ElementId,
    pub ratio: f64,
    /// Files from before there was one do not have it.
    #[serde(default)]
    pub clearance: f64,
    /// Set by mirroring, and where a timber drawn from its other end took the place of one: both turn
    /// the product of the axes round, but not what lies above. Only written if it is set.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opposite: bool,
    /// Left at each side of both notches instead of `clearance`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side_clearance: Option<f64>,
    /// A beam that ends at the other one ends so far before its far side. `None`: it ends as drawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_cut: Option<f64>,
}

/// A rafter notched over a purlin. Decision: `seat` and `heel` are faces of the purlin, on
/// different axes; the notch is the part of the rafter behind both planes, as far as the side of the
/// purlin opposite the heel: a flat rafter would lie on the seat far beyond it. The purlin is taken
/// as long enough. `max_depth` is the deepest cut allowed, measured square to the rafter's
/// underside; going deeper keeps the cut and reports a warning.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Birdsmouth {
    pub rafter: ElementId,
    pub purlin: ElementId,
    pub seat: Face,
    pub heel: Face,
    pub max_depth: Option<f64>,
}

/// The top of a roof. Decision: `Pair` trims both rafters at the bisecting plane through the
/// point where their upper edges meet; the upper edge is the side face most turned towards the
/// sum of both end directions. `Plumb` trims one rafter with a plane through its longest corner
/// that contains the world vertical.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RidgeCut {
    Pair {
        first: ElementId,
        first_end: End,
        second: ElementId,
        second_end: End,
        /// Between both cuts, square to them; each timber gives half of it.
        #[serde(default, skip_serializing_if = "is_zero")]
        gap: f64,
    },
    Plumb {
        element: ElementId,
        end: End,
    },
}

/// A round hole along a line in world coordinates. Decision: `origin` lies on the face the hole
/// enters by; `depth` is counted from it and `None` means through every named element.
///
/// `origin` and `direction` say where somebody drills. From then on the bore belongs to its anchor, and they
/// only repeat what follows from that: see [`crate::Model::place_bores`]. Whoever puts a bore elsewhere takes the
/// anchor away, and the model gives it another one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Drilling {
    pub elements: Vec<ElementId>,
    pub origin: DVec3,
    pub direction: DVec3,
    pub diameter: f64,
    pub depth: Option<f64>,
    /// Files from before there was one do not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
}

/// A plane cut through one element, given in the element's own frame so that it moves with it. The
/// material on the side of the plane that does not hold `keep` goes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlaneCut {
    pub element: ElementId,
    /// A point on the plane, in the element's local frame.
    pub point: DVec3,
    /// The direction of the plane's normal, in the local frame; either side may be meant.
    pub normal: DVec3,
    /// A point on the side that stays, in the local frame; it must not lie in the plane.
    pub keep: DVec3,
}

/// The hosts lose the shape of the guests, each guest made larger by `clearance` on every side.
/// Decision: the guests are taken as the element blanks, without their own cuts; a panel guest grows
/// by the clearance in thickness only. The joint is linked: it follows when a guest moves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notch {
    pub hosts: Vec<ElementId>,
    pub guests: Vec<ElementId>,
    pub clearance: f64,
}

/// Which corner of a step joint carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// One notch, carrying at the front of the guest ("Stirnversatz").
    Toe,
    /// One notch, carrying at the back of the guest ("Fersenversatz").
    Heel,
    /// Both, the heel behind the toe ("doppelter Versatz").
    Double,
}

/// A step joint ("Versatz"): the end of a leaning guest stands in a notch of the host.
///
/// Decisions: the front face of the toe halves the outer angle between the guest and the host; the
/// face of the heel is square to the guest. `depth` is measured square to the host face and is the
/// toe's in a double step; `heel_depth` is the heel's there, by default a quarter more than `depth`.
/// The faces that carry fit tightly; the others are cut back on the guest by `gap`. The notch is as
/// wide as the guest, or with `full_width` as the host.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub guest: ElementId,
    pub guest_end: End,
    pub host: ElementId,
    pub host_face: Face,
    pub kind: StepKind,
    pub depth: f64,
    pub heel_depth: Option<f64>,
    pub gap: f64,
    pub full_width: bool,
}

/// A dovetail ("Schwalbenschwanz") on the guest end, hung or slid into the side of the host.
///
/// Decisions: `entry` is the host face the mortise is open to; the guest comes in from there and
/// stands on the lower end of the dovetail. `length` is measured along the guest axis from the host
/// face, `width` at the tip, where it is widest, `height` from the side of the guest that looks to
/// `entry`; each flank widens by `flank` towards the tip. The dovetail is straight: it is as wide at
/// its foot as at the top. `clearance` enlarges the mortise at the flanks and the tip, not at the foot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dovetail {
    pub guest: ElementId,
    pub guest_end: End,
    pub host: ElementId,
    pub host_face: Face,
    pub entry: Face,
    pub length: f64,
    pub width: f64,
    pub height: f64,
    pub flank: f64,
    pub clearance: f64,
}

/// How two spliced beams share the overlap. Every kind takes half of it from each beam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpliceKind {
    /// Straight, half the height each ("gerades Blatt").
    HalfLap,
    /// Slanting between blunt ends of a sixth of the height ("schräges Blatt").
    Scarf,
    /// Straight with a hook in the middle, a sixth of the height ("Hakenblatt").
    Hooked,
    /// Slanting between blunt ends, with a hook of the same height in the middle ("schräges Hakenblatt").
    HookedScarf,
}

impl SpliceKind {
    /// Whether it holds against pulling apart.
    pub fn has_hook(self) -> bool {
        matches!(self, Self::Hooked | Self::HookedScarf)
    }
}

/// For what is only written if it is set.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde hands over a reference"
)]
fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

/// A splice ("Längsstoß") of two beams that lie in one line.
///
/// Decisions: the middle of the joint is the middle between both ends as drawn; each beam is
/// lengthened or cut back so that they overlap by `length`. `open` is the side face of `first` from
/// which it loses its half, so `second` lies on that side. `clearance` is left in front of both
/// ends, `face_clearance` between the faces that lie on each other, and `wedge` at the hook.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Splice {
    pub first: ElementId,
    pub first_end: End,
    pub second: ElementId,
    pub second_end: End,
    pub open: Face,
    pub kind: SpliceKind,
    pub length: f64,
    pub clearance: f64,
    /// How high the blunt ends and the hook are. `None`: a sixth of the height of the beams.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    /// Files from before there was one do not have it. Only written if it is set.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub face_clearance: f64,
    /// Room along the beams between the faces of the hook, for wedges.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wedge: f64,
}

/// A bridle joint ("Scherzapfen") of two timbers that meet at their ends at an angle: an open tenon at the end of the
/// first in a slot through the end of the second.
///
/// Decisions: the tenon stands in the middle of the wood that both have in common square to the plane of the joint, and
/// is `thickness` thick there. It goes right through the second timber and ends with its far side, as the cheeks of the
/// slot end with the far side of the first. `clearance` is left on both sides of the tenon and at the bottom of the
/// slot; the shoulders fit tightly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bridle {
    pub first: ElementId,
    pub first_end: End,
    pub second: ElementId,
    pub second_end: End,
    pub thickness: f64,
    pub clearance: f64,
}

/// What a joint does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JointParams {
    EndCut(EndCut),
    Trim(Trim),
    Tenon(Tenon),
    HalfLap(HalfLap),
    Birdsmouth(Birdsmouth),
    RidgeCut(RidgeCut),
    Drilling(Drilling),
    PlaneCut(PlaneCut),
    Notch(Notch),
    Recess(Recess),
    Head(Head),
    EdgeProfile(EdgeProfile),
    Step(Step),
    Dovetail(Dovetail),
    Splice(Splice),
    Bridle(Bridle),
    Fastener(Box<Fastener>),
    Hanger(Hanger),
    Bracket(Bracket),
}

/// A joint is an object of its own. It refers to elements by id and holds no geometry of theirs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub id: JointId,
    pub enabled: bool,
    pub params: JointParams,
    /// A construction may size a pocket to the sawn ends rather than the drawn
    /// blank. Derived from the construction, never a setting of a plain notch.
    #[serde(skip)]
    pub sawn_guests: bool,
    /// Other pieces of the timbers that the parameters name, where one was split at the joint. Only written if there are
    /// any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<FurtherPiece>,
    /// A later change of its timbers made it so deep that less than half of one is left there. It does not fit any more,
    /// also after the drawing was saved and opened. See `strain.rs`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub strained: bool,
    /// How much wood was left when a deep joint was drawn or last edited by hand, in mm. Absent for joints that were
    /// not drawn deep and in older files. See `strain.rs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_left: Option<f64>,
    /// What a cut or a notch at a rafter belongs to. Absent in older files and where it makes no difference: then it is told
    /// from where the joint lies.
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub bound: Option<Binding>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde asks for a reference
fn is_false(value: &bool) -> bool {
    !*value
}

impl JointParams {
    /// Whether the joint is made of steel that takes its place from the timbers as all other joints shape them.
    pub fn is_hardware(&self) -> bool {
        matches!(self, Self::Fastener(_) | Self::Hanger(_) | Self::Bracket(_))
    }

    /// The elements the joint refers to, in the order of its parameters.
    pub fn elements(&self) -> Vec<ElementId> {
        match self {
            Self::EndCut(p) => vec![p.element],
            Self::Trim(p) => vec![p.guest, p.host],
            Self::Tenon(p) => vec![p.guest, p.host],
            Self::Step(p) => vec![p.guest, p.host],
            Self::Dovetail(p) => vec![p.guest, p.host],
            Self::Hanger(p) => vec![p.guest, p.host],
            Self::Bracket(p) => vec![p.guest, p.host],
            Self::HalfLap(p) => vec![p.first, p.second],
            Self::Splice(p) => vec![p.first, p.second],
            Self::Bridle(p) => vec![p.first, p.second],
            Self::Birdsmouth(p) => vec![p.rafter, p.purlin],
            Self::RidgeCut(RidgeCut::Pair { first, second, .. }) => vec![*first, *second],
            Self::RidgeCut(RidgeCut::Plumb { element, .. }) => vec![*element],
            Self::Drilling(p) => p.elements.clone(),
            Self::Fastener(p) => p.elements.clone(),
            Self::PlaneCut(p) => vec![p.element],
            Self::Recess(p) => vec![p.element],
            Self::Head(p) => vec![p.element],
            Self::EdgeProfile(p) => vec![p.element],
            Self::Notch(p) => {
                let mut all = p.hosts.clone();
                all.extend(p.guests.iter().filter(|g| !p.hosts.contains(g)));
                all
            }
        }
    }

    pub fn remapped(&self, map: &dyn Fn(ElementId) -> ElementId) -> Self {
        let mut next = self.clone();
        match &mut next {
            Self::EndCut(p) => p.element = map(p.element),
            Self::Trim(p) => {
                p.guest = map(p.guest);
                p.host = map(p.host);
            }
            Self::Tenon(p) => {
                p.guest = map(p.guest);
                p.host = map(p.host);
            }
            Self::Step(p) => {
                p.guest = map(p.guest);
                p.host = map(p.host);
            }
            Self::Dovetail(p) => {
                p.guest = map(p.guest);
                p.host = map(p.host);
            }
            Self::Hanger(p) => {
                p.guest = map(p.guest);
                p.host = map(p.host);
            }
            Self::Bracket(p) => {
                p.guest = map(p.guest);
                p.host = map(p.host);
            }
            Self::Bridle(p) => {
                p.first = map(p.first);
                p.second = map(p.second);
            }
            Self::HalfLap(p) => {
                p.first = map(p.first);
                p.second = map(p.second);
            }
            Self::Splice(p) => {
                p.first = map(p.first);
                p.second = map(p.second);
            }
            Self::Birdsmouth(p) => {
                p.rafter = map(p.rafter);
                p.purlin = map(p.purlin);
            }
            Self::RidgeCut(RidgeCut::Pair { first, second, .. }) => {
                *first = map(*first);
                *second = map(*second);
            }
            Self::RidgeCut(RidgeCut::Plumb { element, .. }) => *element = map(*element),
            Self::Drilling(p) => {
                p.elements.iter_mut().for_each(|e| *e = map(*e));
                if let Some(anchor) = &mut p.anchor {
                    anchor.remapped(&map);
                }
            }
            Self::Fastener(p) => p.elements.iter_mut().for_each(|e| *e = map(*e)),
            Self::PlaneCut(p) => p.element = map(p.element),
            Self::Recess(p) => p.element = map(p.element),
            Self::Head(p) => p.element = map(p.element),
            Self::EdgeProfile(p) => p.element = map(p.element),
            Self::Notch(p) => {
                p.hosts.iter_mut().for_each(|e| *e = map(*e));
                p.guests.iter_mut().for_each(|e| *e = map(*e));
            }
        }
        next
    }

    /// Moves what lives in world coordinates; `point` maps positions, `vector` directions.
    pub(crate) fn transformed(
        &self,
        point: &dyn Fn(DVec3) -> DVec3,
        vector: &dyn Fn(DVec3) -> DVec3,
    ) -> Self {
        match self {
            Self::Drilling(p) => Self::Drilling(Drilling {
                origin: point(p.origin),
                direction: vector(p.direction),
                ..p.clone()
            }),
            other => other.clone(),
        }
    }

    /// Checks numbers and the relations between the named elements; existence is the model's job.
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::EndCut(p) => {
                angle(p.mitre, "mitre")?;
                angle(p.plumb, "plumb")?;
                bounded(p.inset, MAX_DIMENSION, "inset")?;
                if p.inset < 0.0 {
                    return Err(limits("inset", p.inset, (0.0, MAX_DIMENSION), false));
                }
            }
            Self::Trim(p) => distinct(p.guest, p.host)?,
            Self::Tenon(p) => {
                distinct(p.guest, p.host)?;
                positive_bounded(p.thickness, MAX_DIMENSION, "tenon thickness")?;
                positive_bounded(p.width, MAX_DIMENSION, "tenon width")?;
                positive_bounded(p.length, MAX_DIMENSION, "tenon length")?;
                bounded(p.offset_y, MAX_DIMENSION, "tenon offset")?;
                bounded(p.offset_z, MAX_DIMENSION, "tenon offset")?;
                if let TenonShape::Radius(radius) = p.shape {
                    positive_bounded(radius, MAX_DIMENSION, "tenon radius")?;
                }
                gap(p.play, "play")?;
            }
            Self::HalfLap(p) => {
                distinct(p.first, p.second)?;
                if !(p.ratio.is_finite() && (0.0..=1.0).contains(&p.ratio)) {
                    return Err(limits("ratio", p.ratio, (0.0, 1.0), false));
                }
                gap(p.clearance, "clearance")?;
                gap(p.side_clearance.unwrap_or(0.0), "side_clearance")?;
                let back_cut = p.back_cut.unwrap_or(0.0);
                if bounded(back_cut, MAX_DIMENSION, "back_cut")? < 0.0 {
                    return Err(limits("back_cut", back_cut, (0.0, MAX_DIMENSION), false));
                }
            }
            Self::Birdsmouth(p) => {
                distinct(p.rafter, p.purlin)?;
                if p.seat.same_axis(p.heel) {
                    return Err(ModelError::Invalid("seat and heel need different axes"));
                }
                if let Some(depth) = p.max_depth {
                    positive_bounded(depth, MAX_DIMENSION, "depth limit")?;
                }
            }
            Self::RidgeCut(RidgeCut::Pair {
                first,
                second,
                gap: between,
                ..
            }) => {
                distinct(*first, *second)?;
                gap(*between, "gap")?;
            }
            Self::RidgeCut(RidgeCut::Plumb { .. }) => {}
            Self::Drilling(p) => {
                if p.elements.is_empty() {
                    return Err(ModelError::Invalid("a drilling needs an element"));
                }
                let mut sorted = p.elements.clone();
                sorted.sort();
                sorted.dedup();
                if sorted.len() != p.elements.len() {
                    return Err(ModelError::Invalid("an element is named twice"));
                }
                for v in [p.origin.x, p.origin.y, p.origin.z] {
                    bounded(v, MAX_COORDINATE, "drilling origin")?;
                }
                validate_direction(p.direction)?;
                positive_bounded(p.diameter, MAX_DIMENSION, "diameter")?;
                if let Some(anchor) = &p.anchor {
                    anchor.validate()?;
                }
                if let Some(depth) = p.depth {
                    positive_bounded(depth, MAX_DIMENSION, "depth")?;
                }
            }
            Self::PlaneCut(p) => {
                for v in [p.point, p.keep] {
                    for c in [v.x, v.y, v.z] {
                        bounded(c, MAX_COORDINATE, "cut plane")?;
                    }
                }
                if !p.normal.is_finite() || p.normal.length() < 1e-9 {
                    return Err(ModelError::OutOfRange("cut plane direction"));
                }
                if p.normal.normalize().dot(p.keep - p.point).abs() < 1e-9 {
                    return Err(ModelError::Invalid(
                        "the kept side must not lie in the plane",
                    ));
                }
            }
            Self::Notch(p) => {
                if p.hosts.is_empty() || p.guests.is_empty() {
                    return Err(ModelError::Invalid("a notch needs a host and a guest"));
                }
                for list in [&p.hosts, &p.guests] {
                    let mut sorted = list.clone();
                    sorted.sort();
                    sorted.dedup();
                    if sorted.len() != list.len() {
                        return Err(ModelError::Invalid("an element is named twice"));
                    }
                }
                gap(p.clearance, "clearance")?;
            }
            Self::Step(p) => {
                distinct(p.guest, p.host)?;
                positive_bounded(p.depth, MAX_DIMENSION, "depth")?;
                if let Some(depth) = p.heel_depth {
                    positive_bounded(depth, MAX_DIMENSION, "depth")?;
                }
                gap(p.gap, "clearance")?;
            }
            Self::Dovetail(p) => {
                distinct(p.guest, p.host)?;
                if p.entry.same_axis(p.host_face) {
                    return Err(ModelError::Invalid(
                        "a dovetail opens to a face beside the one it sits in",
                    ));
                }
                positive_bounded(p.length, MAX_DIMENSION, "tenon length")?;
                positive_bounded(p.width, MAX_DIMENSION, "tenon width")?;
                positive_bounded(p.height, MAX_DIMENSION, "tenon height")?;
                if !FLANK_ANGLES.contains(&p.flank) {
                    let (low, high) = (*FLANK_ANGLES.start(), *FLANK_ANGLES.end());
                    return Err(limits("flank", p.flank, (low, high), false));
                }
                gap(p.clearance, "clearance")?;
            }
            Self::Splice(p) => {
                distinct(p.first, p.second)?;
                if p.open.same_axis(Face::XMin) {
                    return Err(ModelError::Invalid("a splice opens to a side face"));
                }
                positive_bounded(p.length, MAX_DIMENSION, "length")?;
                gap(p.clearance, "clearance")?;
                gap(p.face_clearance, "face_clearance")?;
                gap(p.wedge, "wedge")?;
                if let Some(step) = p.step {
                    positive_bounded(step, MAX_DIMENSION, "step")?;
                }
                if p.wedge >= p.length {
                    return Err(ModelError::Invalid("the wedge is shorter than the splice"));
                }
            }
            Self::Bridle(p) => {
                distinct(p.first, p.second)?;
                positive_bounded(p.thickness, MAX_DIMENSION, "tenon thickness")?;
                gap(p.clearance, "clearance")?;
            }
            Self::Recess(p) => p.validate()?,
            Self::Head(p) => p.validate()?,
            Self::EdgeProfile(p) => p.validate()?,
            Self::Fastener(p) => p.validate()?,
            Self::Hanger(p) => {
                distinct(p.guest, p.host)?;
                p.validate()?;
            }
            Self::Bracket(p) => {
                distinct(p.guest, p.host)?;
                p.validate()?;
            }
        }
        Ok(())
    }
}

fn angle(value: f64, name: &'static str) -> Result<()> {
    if value.is_finite() && value.abs() <= MAX_END_ANGLE {
        Ok(())
    } else {
        Err(limits(name, value, (-MAX_END_ANGLE, MAX_END_ANGLE), false))
    }
}

/// Room left between two parts: from nothing to 100 mm.
fn gap(value: f64, name: &'static str) -> Result<()> {
    if (0.0..=100.0).contains(&value) {
        Ok(())
    } else {
        Err(limits(name, value, (0.0, 100.0), false))
    }
}

fn distinct(a: ElementId, b: ElementId) -> Result<()> {
    if a == b {
        Err(ModelError::Invalid("a joint needs two different elements"))
    } else {
        Ok(())
    }
}

/// How the local frame of a mirrored element was chosen. The mirror image of a right-handed frame
/// is left-handed, so one section axis is turned round and the section is shifted back by its
/// extent: `Y(width)` or `Z(height)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Flip {
    Y(f64),
    Z(f64),
}

impl Face {
    /// The face on the other side of the axis that was turned round, as seen after mirroring.
    fn flipped(self, flip: Flip) -> Self {
        match (flip, self) {
            (Flip::Y(_), Self::YMin) => Self::YMax,
            (Flip::Y(_), Self::YMax) => Self::YMin,
            (Flip::Z(_), Self::ZMin) => Self::ZMax,
            (Flip::Z(_), Self::ZMax) => Self::ZMin,
            (_, other) => other,
        }
    }
}

impl JointParams {
    /// The joint for the mirror image of its elements. `flip` says which elements are mirrored and
    /// how; `all` is true if every element of the joint is. `point` and `vector` map world positions and directions.
    pub(crate) fn mirrored(
        &self,
        flip: &dyn Fn(ElementId) -> Option<Flip>,
        all: bool,
        point: &dyn Fn(DVec3) -> DVec3,
        vector: &dyn Fn(DVec3) -> DVec3,
    ) -> Self {
        let mut next = self.clone();
        match &mut next {
            Self::EndCut(p) => match flip(p.element) {
                Some(Flip::Y(_)) => p.mitre = -p.mitre,
                Some(Flip::Z(_)) => p.plumb = -p.plumb,
                None => {}
            },
            Self::Trim(p) => {
                if let Some(f) = flip(p.host) {
                    p.host_face = p.host_face.flipped(f);
                }
            }
            Self::Tenon(p) => {
                match flip(p.guest) {
                    Some(Flip::Y(_)) => p.offset_y = -p.offset_y,
                    Some(Flip::Z(_)) => p.offset_z = -p.offset_z,
                    None => {}
                }
                if let Some(f) = flip(p.host) {
                    p.host_face = p.host_face.flipped(f);
                }
            }
            Self::Step(p) => {
                if let Some(f) = flip(p.host) {
                    p.host_face = p.host_face.flipped(f);
                }
            }
            Self::Dovetail(p) => {
                if let Some(f) = flip(p.host) {
                    p.host_face = p.host_face.flipped(f);
                    p.entry = p.entry.flipped(f);
                }
            }
            Self::Hanger(p) => {
                if let Some(f) = flip(p.host) {
                    p.host_face = p.host_face.flipped(f);
                }
                if let Some(f) = flip(p.guest) {
                    p.seat = p.seat.flipped(f);
                }
            }
            Self::Bracket(p) => {
                if let Some(f) = flip(p.host) {
                    p.host_face = p.host_face.flipped(f);
                }
                if let Some(f) = flip(p.guest) {
                    p.guest_face = p.guest_face.flipped(f);
                }
                if all {
                    // The way along the corner is the product of both normals, which a mirror turns round.
                    p.offset = -p.offset;
                }
            }
            Self::Splice(p) => {
                if let Some(f) = flip(p.first) {
                    p.open = p.open.flipped(f);
                }
            }
            Self::Birdsmouth(p) => {
                if let Some(f) = flip(p.purlin) {
                    p.seat = p.seat.flipped(f);
                    p.heel = p.heel.flipped(f);
                }
            }
            Self::Drilling(p) => {
                if all {
                    p.origin = point(p.origin);
                    p.direction = vector(p.direction);
                }
                if let Some(anchor) = &mut p.anchor {
                    anchor.mirror(flip);
                }
            }
            Self::PlaneCut(p) => match flip(p.element) {
                Some(Flip::Y(w)) => {
                    for q in [&mut p.point, &mut p.keep] {
                        q.y = w - q.y;
                    }
                    p.normal.y = -p.normal.y;
                }
                Some(Flip::Z(h)) => {
                    for q in [&mut p.point, &mut p.keep] {
                        q.z = h - q.z;
                    }
                    p.normal.z = -p.normal.z;
                }
                None => {}
            },
            Self::Recess(p) => {
                if let Some(flip) = flip(p.element) {
                    p.mirror(flip);
                }
            }
            Self::Head(p) => {
                if let Some(f) = flip(p.element) {
                    p.side = p.side.flipped(f);
                }
            }
            Self::EdgeProfile(p) => {
                if let Some(f) = flip(p.element) {
                    p.edge = p.edge.map(|face| face.flipped(f));
                }
            }
            Self::Fastener(p) => {
                if let Some(f) = p.elements.first().and_then(|e| flip(*e)) {
                    p.axes = p.axes.mirrored(f);
                }
            }
            Self::HalfLap(p) if all => p.opposite = !p.opposite,
            Self::HalfLap(_) | Self::Bridle(_) | Self::RidgeCut(_) | Self::Notch(_) => {}
        }
        next
    }
}
