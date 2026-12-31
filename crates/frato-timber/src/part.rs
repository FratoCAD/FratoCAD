use frato_geom::{Cut, DVec3, Shape};

use crate::body::Body;
use crate::element::{ElementId, Kind, Section};
use crate::joint::{End, Face, JointId};

/// A usual screw that would hold where another one does not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HoldingScrew {
    pub diameter: f64,
    pub length: f64,
}

/// In whole millimetres, but what differs only in the last digits is no more.
pub(crate) fn at_least(size: f64) -> f64 {
    (size - 1e-6).ceil()
}

pub(crate) fn at_most(size: f64) -> f64 {
    (size + 1e-6).floor()
}

/// A size next to another one: with a decimal place only if both would read the same without.
pub(crate) fn apart(size: f64, other: f64) -> String {
    let whole = format!("{size:.0}");
    if whole == format!("{other:.0}") {
        format!("{size:.1}").trim_end_matches(".0").to_owned()
    } else {
        whole
    }
}

/// Rounded so that what is too little never reads as enough.
fn thread_too_short(sits: f64, needed: f64, holds: Option<HoldingScrew>) -> String {
    let what = match holds {
        Some(HoldingScrew { diameter, length }) => {
            format!("a screw of {diameter} mm in diameter and {length} mm long would hold")
        }
        None => "the timber is too thin for any usual screw".to_owned(),
    };
    format!(
        "only {:.0} mm of the thread sit in the last timber, it takes {:.0} mm; {what}",
        at_most(sits),
        at_least(needed)
    )
}

fn too_deep(most: f64) -> String {
    if most < 1.0 {
        return "the tenon is too narrow for this slope, at least 10 mm of its end have to stay"
            .to_owned();
    }
    format!(
        "the tenon is too deep for this slope, its end would run to a point; up to {most:.0} mm will do"
    )
}

/// Why a joint gives no cut, or a doubtful one. Issues are warnings: they never fail a part.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum IssueKind {
    #[error("element {0} does not exist")]
    MissingElement(ElementId),
    #[error("element {0} is not a beam")]
    NotABeam(ElementId),
    #[error("the joint needs a rectangular section")]
    UnsupportedSection,
    #[error("the elements no longer meet")]
    DoNotMeet,
    /// The axis meets the other timber `gap` beyond this end, too far for a joint.
    #[error("the beam ends {gap:.0} mm before the timber")]
    EndsBefore { end: End, gap: f64 },
    /// The axis meets the other timber, but the beam goes on `by` beyond that, too far for a joint at its end.
    #[error(
        "the beam goes on {by:.0} mm beyond the timber; this joint needs an end that is no more than 1000 mm from it"
    )]
    GoesPast { end: End, by: f64 },
    /// The axis comes out of the end of the host, where nothing can cut the part that is to stay.
    #[error(
        "the part that is to stay begins at the end of element {0} and not at one of its sides, so it cannot be cut there; only the other part can end at this timber"
    )]
    OutOfEnd(ElementId),
    #[error("the timbers only touch, so the joint would take no wood")]
    OnlyTouch,
    #[error(
        "timber {guest} has been cut short of its seat on timber {host}; the work for this pair is left out"
    )]
    SawnOff { guest: ElementId, host: ElementId },
    #[error("another cut takes part of the tenon away; the socket stays at full depth")]
    ShortTenon,
    /// A rafter that lies beside its purlin, `gap` from where that ends; `by` moves it over that, or is zero if it does not fit
    /// on it or cannot be moved alone.
    #[error("nothing of the {of:.0} mm of element {guest} lies on element {host}")]
    Beside {
        guest: ElementId,
        host: ElementId,
        of: f64,
        gap: f64,
        by: DVec3,
    },
    #[error("the axes are parallel")]
    ParallelAxes,
    #[error("the cut plane is too steep or parallel to the beam")]
    AngleTooSteep,
    /// At a slant the wide tip of a dovetail does not go far enough into the host on one side.
    #[error(
        "the dovetail is too wide for this slant; width={width:.0} and length={length:.0} would fit"
    )]
    DovetailTooWide { width: f64, length: f64 },
    #[error("the beam cannot be put in from this side, only from the two beside the face it meets")]
    EntryClosed,
    #[error("the end is more than 1000 mm from the cut")]
    FarFromEnd,
    #[error("the cut would remove the whole element")]
    CutsAwayPart,
    #[error("the tenon does not fit into the section")]
    TenonOutsideSection,
    #[error("the tenon is {} mm wide instead of {}, the wood has no room for more", apart(*.width, *.wanted), apart(*.wanted, *.width))]
    TenonNarrower { width: f64, wanted: f64 },
    #[error("{}", too_deep(*most))]
    TenonTooDeep { most: f64 },
    #[error("the beams do not overlap in depth")]
    NoOverlap,
    #[error("the notch does not touch the rafter")]
    NoContact,
    #[error("the bore does not go through {0}")]
    BoreMisses(ElementId),
    #[error("the cut is {depth:.1} mm deep, the limit is {limit:.1} mm")]
    DepthLimitExceeded { depth: f64, limit: f64 },
    #[error("the geometry is degenerate")]
    Degenerate,
    #[error("the cut plane does not touch the part")]
    PlaneMissesPart,
    #[error("the notch does not touch the part")]
    RecessMissesPart,
    #[error("the notch would cut the timber in two; use \"cutthrough\" instead")]
    RecessCutsThrough,
    #[error("the rafter is level or plumb, so seat and heel cannot be told apart")]
    NoPitch,
    #[error("the beams stand askew: this joint needs their side faces parallel to each other")]
    Askew,
    #[error("the beam leans at {degrees:.1} degrees; a step joint needs 10 to 80 degrees")]
    StepAngle { degrees: f64 },
    #[error("a cut {depth:.1} mm deep is too deep here, it must stay below {limit:.1} mm")]
    TooDeep { depth: f64, limit: f64 },
    #[error("no wood is left for the joint to push against")]
    NoBearingWood,
    #[error("the beams do not lie end to end in one line with the same section")]
    NotInLine,
    #[error("the fastener does not go through any element")]
    FastenerHitsNothing,
    /// `off` are the numbers of those that lie outside their timber.
    #[error(
        "the whole work waits and is missing from hardware and lists until one timber holds all of it (screws or bores: {of}, outside this timber: number {off})"
    )]
    Waits { off: String, of: usize },
    #[error("the fastener does not go through element {0} any more")]
    FastenerMisses(ElementId),
    #[error("{missing} of {of} fasteners do not go through the elements they are meant for")]
    FastenersShort { missing: usize, of: usize },
    #[error("the fastener is {length:.0} mm long, it takes {needed:.0} mm")]
    FastenerTooShort { length: f64, needed: f64 },
    /// `is_made` if it is made all the same: with a length by hand, or if it holds with four diameters.
    #[error("{}", thread_too_short(*sits, *needed, *holds))]
    ThreadTooShort {
        sits: f64,
        needed: f64,
        holds: Option<HoldingScrew>,
        is_made: bool,
    },
    #[error("the fastener stands out by {by:.0} mm at its end")]
    FastenerSticksOut { by: f64 },
    #[error(
        "head or nut do not lie flat on the wood; a countersink {needed:.0} mm deep gives them a seat"
    )]
    FastenerNotFlat { needed: f64 },
    #[error(
        "the countersink is too narrow for the corners of the head or nut; use a diameter of {:.0} mm or more",
        at_least(*.needed)
    )]
    SinkTooNarrow { needed: f64 },
    #[error(
        "the slotted hole reaches from side to side of {0} and saws it in two; make it shorter"
    )]
    SlotSaws(ElementId),
    #[error("a slotted hole runs out of the edge of {0} and is open there")]
    SlotOpen(ElementId),
    #[error(
        "the slotted holes run into one another, as they are longer than the distance between the fasteners"
    )]
    SlotsMeet,
    #[error("the steel plate does not reach all fasteners from an end or a side of the beam")]
    PlateMisses,
    #[error(
        "the steel plate is too small: with two diameters from every fastener to its edges it has to be {:.0} mm wide and {:.0} mm deep",
        at_least(*.width), at_least(*.depth)
    )]
    PlateTooSmall { width: f64, depth: f64 },
    #[error(
        "the steel plate does not fill the slot in element {id}: {missing} of {of} fasteners there miss the steel"
    )]
    PlateLeavesSlot {
        id: ElementId,
        missing: usize,
        of: usize,
    },
    #[error(
        "the steel plate does not reach {missing} of {of} fasteners in element {id}, they go past it"
    )]
    FastenersPassPlate {
        id: ElementId,
        missing: usize,
        of: usize,
    },
    #[error("the beam ends {by:.0} mm before the face its hanger is fixed to")]
    HangerGap { by: f64 },
    #[error("the beam meets the face at a slope; a joist hanger needs it square to that in height")]
    HangerSlopes,
    #[error("the hanger is {} mm wide inside, the beam {} mm", apart(*.width, *.timber), apart(*.timber, *.width))]
    HangerWidth { width: f64, timber: f64 },
    #[error(
        "the beam stands askew to the face by more than 45 degrees, the most there is a joist hanger for"
    )]
    HangerAskew,
    #[error(
        "the bottom of the hanger is {depth:.0} mm deep; for a beam that stands this askew it needs more than {least:.0} mm"
    )]
    HangerShallow { depth: f64, least: f64 },
    #[error("the bottom of the joist hanger does not point down, so it does not carry the beam")]
    HangerTurned,
    #[error("the hanger is {height:.0} mm high, more than the {timber:.0} mm of the beam")]
    HangerTooHigh { height: f64, timber: f64 },
    #[error("{name} is {value}, outside the allowed range {low} to {high}")]
    SizeOutside {
        name: &'static str,
        value: f64,
        low: f64,
        high: f64,
    },
    /// Of two brackets on opposite sides the one that is not there any more.
    #[error("there is no bracket on the {} of element {id}, as the two do not meet there", side_en(*.side))]
    BracketGone { id: ElementId, side: Face },
    #[error("the two faces do not stand at a right angle to each other")]
    FacesNotSquare,
    /// Of one flange, cheek or leg, the one that has the least.
    #[error("only {percent:.0} % of a side of the steel lies on element {id}")]
    SteelStandsOut { id: ElementId, percent: f64 },
    #[error("element {id} is a finished body; a joint cannot make it {by:.1} mm longer")]
    CannotGrow { id: ElementId, by: f64 },
    #[error("element {0} is an open surface without an inside, so nothing can be cut from it")]
    NoSolid(ElementId),
    #[error("only a cut without clearance can follow the shape of element {0}")]
    NoClearance(ElementId),
}

/// What a side of a beam is called, seen from its start.
fn side_en(side: Face) -> &'static str {
    match side {
        Face::XMin => "start",
        Face::XMax => "end",
        Face::YMin => "front",
        Face::YMax => "back",
        Face::ZMin => "underside",
        Face::ZMax => "top",
    }
}

impl IssueKind {
    /// True for a remark about something that can still be built as it is.
    pub fn is_advice(&self) -> bool {
        matches!(
            self,
            Self::ThreadTooShort { is_made: true, .. }
                | Self::FastenerTooShort { .. }
                | Self::FastenerSticksOut { .. }
                | Self::FastenerNotFlat { .. }
                | Self::SlotOpen(_)
                | Self::SlotsMeet
                | Self::ShortTenon
                | Self::TenonNarrower { .. }
                | Self::PlateLeavesSlot { .. }
                | Self::FastenersPassPlate { .. }
                | Self::SteelStandsOut { .. }
                | Self::HangerTurned
                | Self::HangerTooHigh { .. }
                | Self::BracketGone { .. }
        ) || matches!(self, Self::HangerWidth { width, timber } if width > timber)
    }

    /// True if a fastener lies where it is meant to and only its own sizes do not do.
    pub fn is_about_size(&self) -> bool {
        matches!(
            self,
            Self::PlateTooSmall { .. } | Self::ThreadTooShort { .. } | Self::SinkTooNarrow { .. }
        )
    }
}

impl From<frato_geom::GeomError> for IssueKind {
    fn from(_: frato_geom::GeomError) -> Self {
        Self::Degenerate
    }
}

/// A warning about one joint.
#[derive(Debug, Clone, PartialEq)]
pub struct JointIssue {
    pub joint: JointId,
    pub kind: IssueKind,
}

/// Which of the cuts of its joint on this part a cut is. It stays the same whatever else the joint makes or leaves out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutPlace {
    /// The element it is made for, if the joint makes the same for each of several.
    pub partner: Option<ElementId>,
    /// What the cut is to the joint, and no count of those that are there: what is left out keeps its number. Most joints
    /// number what they can make from 0 on. A fastener has numbers for the holes of each of its lines, whether that meets the
    /// timber or not, so that they are far apart.
    pub role: u32,
}

/// A cut and the joint it came from.
#[derive(Debug, Clone)]
pub struct PartCut {
    pub joint: JointId,
    pub place: CutPlace,
    pub cut: Cut,
}

/// The place is only a name: two parts with other partners are the same piece of wood.
impl PartialEq for PartCut {
    fn eq(&self, other: &Self) -> bool {
        self.joint == other.joint && self.cut == other.cut
    }
}

impl PartCut {
    /// The only cut of its joint.
    pub fn new(joint: JointId, cut: Cut) -> Self {
        Self {
            joint,
            place: CutPlace::default(),
            cut,
        }
    }
}

/// One element as the kernel builds it: the blank in the element's local frame, then the cuts in
/// order. Every cut only takes material away.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub element: ElementId,
    pub kind: Kind,
    pub blank: Shape,
    /// How far joints made the blank longer at the start and at the end (beams only).
    pub extension: (f64, f64),
    pub cuts: Vec<PartCut>,
    pub issues: Vec<JointIssue>,
}

impl Part {
    /// The length of the blank as sawn. For a panel, the extent of the outline along X; for a body
    /// from another program, that of the timber it is cut from.
    pub fn gross_length(&self) -> f64 {
        match &self.kind {
            Kind::Beam { length, .. } => length + self.extension.0 + self.extension.1,
            Kind::Panel { outline, .. } => {
                let (low, high) = outline
                    .outer()
                    .iter()
                    .fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p.x), h.max(p.x)));
                high - low
            }
            Kind::Body(body) => body.length,
        }
    }

    pub fn section(&self) -> Option<Section> {
        match &self.kind {
            Kind::Beam { section, .. } | Kind::Body(Body { section, .. }) => Some(*section),
            Kind::Panel { .. } => None,
        }
    }

    /// The volume of the blank before any cut, in cubic millimetres; see [`Shape::volume`].
    pub fn blank_volume(&self) -> f64 {
        self.blank.volume()
    }
}
