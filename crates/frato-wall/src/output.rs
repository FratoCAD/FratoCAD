//! The result: members, panels, connections, junctions and sums per wall.

use frato_geom::{DVec2, DVec3, Frame, Plane, Region};

use crate::model::{OpeningId, WallId};

/// What a member is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberRole {
    BottomPlate,
    TopPlate,
    Stud,
    EndStud,
    /// The extra stud at a corner that carries the nailing for the inner lining.
    CornerStud,
    /// A stud behind the end of a wall that butts against this one.
    JunctionStud,
    /// The post under a purlin that lies in the wall.
    Post,
    /// The full-height stud beside an opening.
    King,
    /// The stud beside an opening that carries the lintel.
    Jack,
    Lintel,
    /// A board between a lintel and the sheets, which holds nothing but them.
    Packing,
    Sill,
    CrippleAbove,
    CrippleBelow,
    Blocking,
    BattenVertical,
    BattenHorizontal,
    /// Parts of a detail that somebody drew; they have names of their own.
    DrawnUpright,
    Drawn,
}

impl MemberRole {
    pub fn german(self) -> &'static str {
        match self {
            Self::BottomPlate => "Schwelle",
            Self::TopPlate => "Rähm",
            Self::Stud => "Ständer",
            Self::EndStud => "Randständer",
            Self::CornerStud => "Eckständer (Nagelbasis)",
            Self::JunctionStud => "Anschlussständer",
            Self::Post => "Pfosten unter Pfette",
            Self::King => "Öffnungsständer",
            Self::Jack => "Sturzständer",
            Self::Lintel => "Sturz",
            Self::Packing => "Futterholz",
            Self::Sill => "Brüstungsriegel",
            Self::CrippleAbove => "Kurzständer über Öffnung",
            Self::CrippleBelow => "Kurzständer unter Öffnung",
            Self::Blocking => "Riegel",
            Self::BattenVertical => "Lattung senkrecht",
            Self::BattenHorizontal => "Lattung waagerecht",
            Self::DrawnUpright => "Ständer im Detail",
            Self::Drawn => "Holz im Detail",
        }
    }

    pub fn english(self) -> &'static str {
        match self {
            Self::BottomPlate => "Bottom plate",
            Self::TopPlate => "Top plate",
            Self::Stud => "Stud",
            Self::EndStud => "End stud",
            Self::CornerStud => "Corner stud (nailing base)",
            Self::JunctionStud => "Junction stud",
            Self::Post => "Post under a purlin",
            Self::King => "King stud",
            Self::Jack => "Jack stud",
            Self::Lintel => "Lintel",
            Self::Packing => "Packing",
            Self::Sill => "Sill timber",
            Self::CrippleAbove => "Short stud above opening",
            Self::CrippleBelow => "Short stud below opening",
            Self::Blocking => "Blocking",
            Self::BattenVertical => "Vertical batten",
            Self::BattenHorizontal => "Horizontal batten",
            Self::DrawnUpright => "Stud of a detail",
            Self::Drawn => "Timber of a detail",
        }
    }

    /// True for members that stand upright.
    pub fn is_vertical(self) -> bool {
        matches!(
            self,
            Self::Stud
                | Self::EndStud
                | Self::CornerStud
                | Self::JunctionStud
                | Self::Post
                | Self::King
                | Self::Jack
                | Self::CrippleAbove
                | Self::CrippleBelow
                | Self::BattenVertical
                | Self::DrawnUpright
        )
    }
}

/// A rectangular section: `width` along local Y, `height` along local Z.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectSection {
    pub width: f64,
    pub height: f64,
}

/// A plane that takes a wedge off one end of a member.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberCut {
    pub end: MemberEnd,
    /// In the world. What its normal points to goes.
    pub plane: Plane,
    /// The key of the plate the member ends at, if the plane is a side of one: the underside of a top
    /// plate, or the upper side of a bottom plate.
    pub plate: Option<String>,
}

/// An upright plane that takes the slanting end off a part where the wall meets another one at an angle that
/// is not square.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bevel {
    /// At the start of the wall, not at its end.
    pub at_start: bool,
    /// In the world. What its normal points to goes.
    pub plane: Plane,
    /// The same plane seen from above, in the wall's own coordinates: the place along the wall and the depth,
    /// at both faces of the layer.
    pub line: [DVec2; 2],
}

/// A beam of the wall as the shortest square-ended blank it can be cut from. The frame has its origin
/// at the start reference corner, X along the length, Y across the width, Z up the height of the
/// section, as `frato-timber` expects.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// Stable over edits: wall, layer, role and place, for example `w2/l1/stud5` or
    /// `w2/l1/o3/jack-left`. Two members never share a key.
    pub key: String,
    pub wall: WallId,
    /// The index of the layer in the wall's build-up.
    pub layer: usize,
    pub role: MemberRole,
    pub opening: Option<OpeningId>,
    pub frame: Frame,
    pub section: RectSection,
    pub length: f64,
    /// Under a slope or on one; empty if both ends are square.
    pub cuts: Vec<MemberCut>,
    /// At a corner that is not square; the blank reaches out to the furthest edge.
    pub bevels: Vec<Bevel>,
    /// It belongs to the gable that stands on a level wall as a part of its own.
    pub in_gable: bool,
    /// The element of the wall that it belongs to, counted from the start. None for a plate that is put on
    /// when the elements stand.
    pub segment: Option<usize>,
    pub material: String,
    /// As it is called in a drawn detail; empty for the name of its role.
    pub name: String,
    /// What it looks like seen square to the wall, with its cuts but before the bevels: X along the base
    /// line, Y up from the foot of the wall, anticlockwise.
    pub shape: Vec<DVec2>,
    /// The box around the member in the wall's own coordinates: `x` along the base line from its
    /// start, `y` from the base line into the wall body, `z` up from the foot of the wall.
    pub wall_min: DVec3,
    pub wall_max: DVec3,
}

impl Member {
    pub fn volume(&self) -> f64 {
        let depth = (self.wall_min.y, self.wall_max.y);
        crate::oblique::volume(&self.shape, depth, &self.bevels)
    }
}

/// A sheet. The frame has X along the wall and Y up; the thickness grows along Z, which points
/// into the wall body or out of it depending on the side, as `Element::panel` expects: the
/// sheet always fills the layer.
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    /// Upper bevel of an unbroken course; its blank reaches the high edge.
    pub head: Vec<Plane>,
    pub key: String,
    pub wall: WallId,
    pub layer: usize,
    pub frame: Frame,
    /// Before the bevels.
    pub outline: Region,
    pub thickness: f64,
    /// As for a member.
    pub bevels: Vec<Bevel>,
    /// As for a member.
    pub in_gable: bool,
    pub segment: Option<usize>,
    pub material: String,
    /// As for a member; empty for that of the layer.
    pub name: String,
    /// The box around the sheet in the wall's own coordinates, as for [`Member`].
    pub wall_min: DVec3,
    pub wall_max: DVec3,
}

/// Which end of a member's length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberEnd {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionKind {
    /// The end of the guest lies against a face of the host; both stay whole.
    Butt,
    /// The end of the guest reaches into the host; one of them must be cut away.
    Notch,
}

/// Two members that touch. Indices refer to [`WallOutput::members`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub host: usize,
    pub guest: usize,
    pub guest_end: MemberEnd,
    pub kind: ConnectionKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JunctionKind {
    /// Two wall ends meet.
    Corner,
    /// The end of one wall meets the side of another.
    Tee,
}

/// What at a junction could be meant in another way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doubt {
    /// Each of the walls ends in the body of the other.
    EndInEachOther,
    /// More than two walls end at one point, and others of them could be the corner.
    SeveralEnds,
    /// It is where the wall that is hit has this opening, so it gets no studs there.
    AtOpening(OpeningId),
}

/// A junction that was found between two walls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Junction {
    pub kind: JunctionKind,
    /// The wall whose framing layer runs through; at a tee the wall that is hit.
    pub runs_through: WallId,
    /// The wall that butts against it.
    pub butts: WallId,
    pub at: DVec2,
    /// A corner whose bodies lie away from each other, as in the corner of a room. Otherwise
    /// the bodies overlap (an inner corner of an L-shaped house) and the butting wall is
    /// shortened.
    pub room_corner: bool,
    /// Which end of the wall that runs through is at the corner, true for its start; none at a tee.
    pub runs_at_start: Option<bool>,
    /// The same of the wall that butts.
    pub butts_at_start: bool,
    /// Neither runs through: both end in the plane that halves the corner.
    pub is_halved: bool,
    pub doubt: Option<Doubt>,
}

/// Sums of one layer.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerSums {
    pub layer: usize,
    pub name: String,
    pub member_count: usize,
    pub panel_count: usize,
    /// Running length of all timber of the layer, mm.
    pub timber_length: f64,
    pub timber_volume: f64,
    /// Area of all sheets of the layer, mm².
    pub panel_area: f64,
}

/// Sums of one wall. Areas in mm², lengths in mm, volumes in mm³.
#[derive(Debug, Clone, PartialEq)]
pub struct WallSums {
    pub wall: WallId,
    /// Between the lower and the upper edge, along the base line.
    pub gross_area: f64,
    pub opening_area: f64,
    pub net_area: f64,
    /// Space occupied by the first framing layer, timber and fill together, between its built
    /// ends and down to stud depth, without openings. None for a wall without framing.
    pub framing_volume: Option<f64>,
    pub timber_length: f64,
    pub timber_volume: f64,
    pub member_count: usize,
    pub panel_count: usize,
    pub layers: Vec<LayerSums>,
}

/// An element of a wall that is taken apart.
#[derive(Debug, Clone, PartialEq)]
pub struct WallSegment {
    pub wall: WallId,
    pub in_gable: bool,
    /// Counted from the start of the wall.
    pub index: usize,
    /// The joint at its start, by the name that the keys of its parts have; empty for the first element. It
    /// stays the same for a joint that somebody put there while others come and go.
    pub joint: String,
    /// From the joint, or the end of the wall, to the next one.
    pub from: f64,
    pub to: f64,
    /// In kilograms.
    pub weight: f64,
}

/// What is to be said about the elements of a wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SegmentNote {
    /// This element is larger than the limits allow.
    TooLarge {
        wall: WallId,
        index: usize,
        length: f64,
        weight: f64,
        /// Whether one more joint could lie in it.
        has_room: bool,
    },
    /// The edge of the sheets that reach over this joint lies on no stud, or too near to its side.
    LapBeside {
        wall: WallId,
        at: f64,
        is_inside: bool,
        lap: f64,
    },
    /// The limits need more than [`crate::MAX_BY_LIMIT`] joints, so all elements are larger.
    TooManyJoints { wall: WallId },
    /// A joint cannot be where it was put: it is somewhere else, or nowhere.
    NoRoom {
        wall: WallId,
        joint: u32,
        from: f64,
        to: Option<f64>,
    },
}

/// The edge of a wall or of a sheet has less behind it than it should.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdgeNote {
    /// Where another wall ends at this one there is no room for the stud behind one of its corners.
    NoTeeStud { wall: WallId, other: WallId },
    /// Two battens of this layer lie so far apart, which is more than the grid, and there is no room for another one.
    WideField {
        wall: WallId,
        layer: usize,
        width: f64,
    },
    /// At an end of the wall a sheet stands so far past the last timber, because the other wall has a thick soft layer.
    Overhang {
        wall: WallId,
        at_start: bool,
        by: f64,
    },
}

/// What is to be said about a drawn detail.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum DrawnNote {
    /// Two parts of it are in each other's way here, and both stay.
    Overlap {
        wall: WallId,
        opening: Option<OpeningId>,
        parts: [String; 2],
    },
    /// The two walls do not meet at a right angle, so their corner is built by the rules.
    NotSquare { wall: WallId, other: WallId },
}

/// Everything that was built. The same input always gives the same output in the same order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WallOutput {
    pub members: Vec<Member>,
    pub panels: Vec<Panel>,
    /// Unpartitioned courses, kept apart from workshop sheets and lifting loads.
    pub solids: Vec<Panel>,
    /// No parts: the room of each layer with [`crate::Layer::fill`], as one sheet of that material without the openings.
    /// What stands in it is not taken away.
    pub fillings: Vec<Panel>,
    /// No parts either: how far each layer goes that makes none, in the same way.
    pub spread: Vec<Panel>,
    pub connections: Vec<Connection>,
    pub junctions: Vec<Junction>,
    pub sums: Vec<WallSums>,
    /// The elements of the walls that are taken apart, by wall and from their start.
    pub segments: Vec<WallSegment>,
    pub notes: Vec<SegmentNote>,
    pub drawn_notes: Vec<DrawnNote>,
    pub edge_notes: Vec<EdgeNote>,
}

impl WallOutput {
    pub fn members_of(&self, wall: WallId) -> impl Iterator<Item = &Member> {
        self.members
            .iter()
            .filter(move |member| member.wall == wall)
    }

    pub fn panels_of(&self, wall: WallId) -> impl Iterator<Item = &Panel> {
        self.panels.iter().filter(move |panel| panel.wall == wall)
    }

    pub fn sums_of(&self, wall: WallId) -> Option<&WallSums> {
        self.sums.iter().find(|sums| sums.wall == wall)
    }

    /// The member with this key.
    pub fn member(&self, key: &str) -> Option<&Member> {
        self.members.iter().find(|member| member.key == key)
    }
}
