//! The parts of a stair.

use frato_geom::{DVec2, DVec3, Frame};

use crate::error::Note;
use crate::plan::Hand;
use crate::room::{Reach, Stretch};

/// What a part is there for. Left and right are those of a person who goes up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    LeftString,
    RightString,
    Tread,
    Riser,
    /// The last tread, level with the upper floor.
    Exit,
    /// Stands on the lower floor and carries the landing and the strings that end there.
    Post,
    /// Lies between two posts.
    LandingBeam,
    /// What people step on.
    Landing,
    /// Stands on the lower floor in front of the stair.
    FootPost,
    /// Stands on the upper floor behind it.
    HeadPost,
    Handrail,
    Baluster,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::LeftString => "left string",
            Self::RightString => "right string",
            Self::Tread => "tread",
            Self::Riser => "riser",
            Self::Exit => "exit tread",
            Self::Post => "post",
            Self::LandingBeam => "landing beam",
            Self::Landing => "landing",
            Self::FootPost => "post at the foot",
            Self::HeadPost => "post at the head",
            Self::Handrail => "handrail",
            Self::Baluster => "baluster",
        }
    }

    pub fn german(self) -> &'static str {
        match self {
            Self::LeftString => "Wange links",
            Self::RightString => "Wange rechts",
            Self::Tread => "Trittstufe",
            Self::Riser => "Setzstufe",
            Self::Exit => "Austrittsstufe",
            Self::Post => "Pfosten",
            Self::LandingBeam => "Podestbalken",
            Self::Landing => "Podestplatte",
            Self::FootPost => "Antrittspfosten",
            Self::HeadPost => "Austrittspfosten",
            Self::Handrail => "Handlauf",
            Self::Baluster => "Geländerstab",
        }
    }
}

/// What a part belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Counted from 1. A stair with winding steps is one flight.
    Flight(u32),
    Landing,
    /// On this side of somebody who goes up.
    Railing(Hand),
}

/// A plane cut through a part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    /// `front`, `floor`, `level`, `top`, `foot` or `head`; unique in the part.
    pub key: &'static str,
    /// A point of the cut, in the frame of the part.
    pub point: DVec3,
    /// Points away from what stays, in the frame of the part.
    pub normal: DVec3,
}

/// A piece of the stair.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// What the part is, not where it lies. Unique in the stair.
    pub key: String,
    pub role: Role,
    pub unit: Unit,
    /// Strings and handrails: X rises along them, Y points to the left and Z is square to the pitch. Treads and
    /// risers: X points from the left to the right, Y the way up. Posts and balusters stand along X.
    pub frame: Frame,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// With a rectangular section. It runs along the X of its frame, whose origin is the corner from which
    /// the section grows: `width` along Y, `height` along Z.
    Timber {
        /// Before the cuts.
        length: f64,
        width: f64,
        height: f64,
        cuts: Vec<Cut>,
    },
    /// Sawn to an outline in the XY plane of its frame; it grows along Z.
    Board { outline: Vec<DVec2>, thickness: f64 },
}

/// How a part sits in or on another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatKind {
    /// The host loses the room that the guest takes.
    Housed,
    /// The host is a cut string. It loses everything above the underside of the tread and before its back.
    Lying,
}

/// One part sits in or on another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seat {
    /// Unique in the stair: `tread3/left`, `riser3/groove`.
    pub key: String,
    /// The places in [`StairOutput::members`].
    pub host: usize,
    pub guest: usize,
    pub kind: SeatKind,
}

/// A wedge of a post or a string that the housings around it leave without hold. The host loses it too.
#[derive(Debug, Clone, PartialEq)]
pub struct Loose {
    /// Unique in the stair: `riser5/turn1/wedge`.
    pub key: String,
    /// The place in [`StairOutput::members`].
    pub host: usize,
    /// It lies in front of all three: a point of each plane and the way into the wedge, in the frame of the
    /// host.
    pub sides: [(DVec3, DVec3); 3],
}

/// The sizes of a stair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    /// How many rises.
    pub rises: u32,
    /// How many of them lead to a landing.
    pub first: Option<u32>,
    pub rise: f64,
    pub going: f64,
    /// All goings together.
    pub run: f64,
    /// The least depth of winding steps at the inner strings.
    pub inner: Option<f64>,
    /// The least depth of a winding step that ends at a post in the corner, if it is less than `inner`.
    pub clear: Option<f64>,
    /// Two rises and a going.
    pub stride: f64,
    /// In radians.
    pub pitch: f64,
    /// The width of the boards for the strings, square to the pitch.
    pub string_width: f64,
    /// Of a flight, over the strings, the treads or the posts at its end.
    pub outer_width: f64,
    /// Of the whole in plan, the way the first flight runs, and square to it.
    pub length: f64,
    pub breadth: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StairOutput {
    pub members: Vec<Member>,
    pub seats: Vec<Seat>,
    /// Only winding steps have any.
    pub loose: Vec<Loose>,
    pub measures: Measures,
    /// The place of the stair: its start at the lower floor, X the way up, Y to the left.
    pub frame: Frame,
    /// Each flight, of a stair with winding steps the first and the last one: the middle of its first front edge on the floor or landing it begins at, X the way
    /// up, Y to the left.
    pub flights: Vec<Frame>,
    /// Where the upper floor begins: in the middle of the stair behind its last riser, X the way on.
    pub exit: Frame,
    /// The way up, from the first front edge to the last one.
    pub way: Vec<Stretch>,
    /// The handrails beside the flights and the posts between them.
    pub railing: Vec<Reach>,
    pub notes: Vec<Note>,
}
