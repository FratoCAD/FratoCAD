//! The parts of a floor.

use frato_geom::{Aabb, DVec3, Frame, Region};

use crate::error::Note;
use crate::plan::Section;

/// What a timber is there for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Joist,
    /// Along the edge of the floor.
    Edge,
    /// Beside an opening, over the full span.
    Trimmer,
    /// Across, at the end of an opening.
    Header,
    /// Ends at a header.
    Tail,
    /// On a wall that runs along it, or under one that stands on it.
    OnWall,
    /// Beside such a wall.
    BesideWall,
    /// Short, between two joists.
    Block,
    /// Across the ends of the joists.
    Rim,
    /// Across the joists.
    Batten,
    /// Along the joists.
    CounterBatten,
    /// Carries joists between the walls.
    Girder,
    /// Under a girder.
    Post,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Joist => "joist",
            Self::Edge => "edge joist",
            Self::Trimmer => "trimmer",
            Self::Header => "header",
            Self::Tail => "tail joist",
            Self::OnWall => "wall joist",
            Self::BesideWall => "joist beside a wall",
            Self::Block => "blocking",
            Self::Rim => "rim",
            Self::Batten => "batten",
            Self::CounterBatten => "counter batten",
            Self::Girder => "girder",
            Self::Post => "post",
        }
    }

    pub fn german(self) -> &'static str {
        match self {
            Self::Joist => "Deckenbalken",
            Self::Edge => "Randbalken",
            Self::Trimmer => "Wechselbalken",
            Self::Header => "Wechsel",
            Self::Tail => "Stichbalken",
            Self::OnWall => "Wandbalken",
            Self::BesideWall => "Streichbalken",
            Self::Block => "Füllholz",
            Self::Rim => "Randbohle",
            Self::Batten => "Lattung",
            Self::CounterBatten => "Konterlattung",
            Self::Girder => "Unterzug",
            Self::Post => "Stütze",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// A cut that follows a slanting side of the floor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndCut {
    pub end: End,
    /// A point of the cut, in the frame of the timber.
    pub point: DVec3,
    /// Points away from what stays, in the frame of the timber.
    pub normal: DVec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// What the timber is, not where it lies. Unique in the floor.
    pub key: String,
    pub role: Role,
    /// X runs along the timber, Z up. The origin is the corner from which the section grows.
    pub frame: Frame,
    /// Before the end cuts.
    pub length: f64,
    pub section: Section,
    pub cuts: Vec<EndCut>,
    /// Of battens.
    pub layer: Option<LayerPlace>,
    /// Its place in [`FloorOutput::elements`]; none for what is put up by itself, such as girders and posts.
    pub element: Option<usize>,
}

impl Member {
    /// In cubic millimetres, before the end cuts.
    pub fn volume(&self) -> f64 {
        self.length * self.section.width * self.section.height
    }

    /// The box around it in another frame, before the end cuts.
    pub fn around_in(&self, frame: &Frame) -> Option<Aabb> {
        let far = DVec3::new(self.length, self.section.width, self.section.height);
        let corners = (0..8u8).map(|n| {
            let pick = |bit: u8, size: f64| if n & bit == 0 { 0.0 } else { size };
            let corner = DVec3::new(pick(1, far.x), pick(2, far.y), pick(4, far.z));
            frame.point_to_local(self.frame.point_to_world(corner))
        });
        Aabb::around(corners)
    }
}

/// A layer of [`crate::Floor::above`] or [`crate::Floor::below`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerPlace {
    pub is_below: bool,
    pub index: usize,
}

/// A side of a timber, in its frame: `YMin` lies at the origin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    YMin,
    YMax,
}

/// A timber that hangs in another one, by their places in [`FloorOutput::members`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub guest: usize,
    pub guest_end: End,
    pub host: usize,
    pub host_face: Face,
    /// Whether the guest lies on this one with its whole width. Where a girder ends or two pieces of it meet behind a
    /// joist it does not.
    pub is_whole: bool,
}

/// Two pieces of a joist in one line that a splice joins, by their places in [`FloorOutput::members`]. The end of the
/// first one meets the start of the second in the middle of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spliced {
    pub first: usize,
    pub second: usize,
    /// Each piece is half of this longer than drawn.
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub key: String,
    pub layer: LayerPlace,
    /// The sheet grows from the outline along Z, which points up.
    pub frame: Frame,
    pub outline: Region,
    pub thickness: f64,
    pub element: Option<usize>,
}

/// A part of a floor that is built and carried by itself. All places are measured in the plan of
/// [`FloorOutput::frame`].
#[derive(Debug, Clone, PartialEq)]
pub struct FloorElement {
    /// The wall and the joint at which it begins, as the keys of its parts have them (`j2`, `w3-e1`); empty for
    /// the first one. It stays the same for a joint that somebody put while others come and go.
    pub name: String,
    /// The number of the joint at its first edge if somebody put it there.
    pub joint: Option<u32>,
    /// From joint to joint, across the joists.
    pub from: f64,
    pub to: f64,
    /// Along the joists.
    pub low: f64,
    pub high: f64,
    /// In kilograms.
    pub weight: f64,
}

/// The room for the joists of an element, or of the whole floor: its outlines without the openings, in the plan of
/// [`FloorOutput::frame`]. The timbers in it are not taken away.
#[derive(Debug, Clone, PartialEq)]
pub struct Bays {
    pub outlines: Vec<Region>,
    /// What the timbers leave of it, in square millimetres.
    pub free: f64,
    pub element: Option<usize>,
}

/// How far a layer goes that makes no parts, or whose battens have something between them, in an element or in the whole
/// floor. The battens are not taken away. What a divided floor has beyond its elements is in none.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerRoom {
    pub layer: LayerPlace,
    /// In the plan of [`FloorOutput::frame`], without the openings.
    pub outlines: Vec<Region>,
    /// Square millimetres.
    pub area: f64,
    /// Its underside over that of the joists.
    pub up: f64,
    pub thickness: f64,
    pub element: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloorOutput {
    pub members: Vec<Member>,
    pub panels: Vec<Panel>,
    pub bays: Vec<Bays>,
    pub rooms: Vec<LayerRoom>,
    pub connections: Vec<Connection>,
    pub splices: Vec<Spliced>,
    /// Those of a floor that is taken apart: row by row, and from the first edge on. Otherwise none.
    pub elements: Vec<FloorElement>,
    /// The place of the floor: its first corner at the underside of the joists, X across the joists,
    /// Y along them.
    pub frame: Frame,
    /// Square millimetres, without the openings.
    pub area: f64,
    /// The height of the uppermost surface.
    pub top: f64,
    /// The largest clear distance between two walls or girders that carry a joist, if there are any.
    pub span: Option<f64>,
    pub notes: Vec<Note>,
}
