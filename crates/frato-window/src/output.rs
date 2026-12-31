//! The parts around a window.

use frato_geom::{DVec2, DVec3, Frame, Region};

/// What a part is there for. Left and right are those of a person inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Frame,
    Casement,
    Pane,
    /// Between panes or on one.
    Bar,
    Handle,
    /// Of a door.
    Leaf,
    ShutterBox,
    OuterReveal,
    OuterSill,
    Wedge,
    InnerReveal,
    InnerSill,
    Support,
    Surround,
}

/// To what a part belongs in lists and views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// The bought window and the shutter box: nothing that a carpenter cuts.
    Bought,
    Outside,
    Inside,
    /// What carries the window.
    Fixing,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Frame => "window frame",
            Self::Casement => "casement",
            Self::Pane => "pane",
            Self::Bar => "glazing bar",
            Self::Handle => "handle",
            Self::Leaf => "door leaf",
            Self::ShutterBox => "shutter box",
            Self::OuterReveal => "outer reveal board",
            Self::OuterSill => "outer sill",
            Self::Wedge => "wedge under the sill",
            Self::InnerReveal => "inner reveal board",
            Self::InnerSill => "inner sill",
            Self::Support => "support block",
            Self::Surround => "surround batten",
        }
    }

    pub fn german(self) -> &'static str {
        match self {
            Self::Frame => "Blendrahmen",
            Self::Casement => "Flügel",
            Self::Pane => "Scheibe",
            Self::Bar => "Sprosse",
            Self::Handle => "Griff",
            Self::Leaf => "Türblatt",
            Self::ShutterBox => "Rollladenkasten",
            Self::OuterReveal => "Laibungsbrett außen",
            Self::OuterSill => "Fensterbank außen",
            Self::Wedge => "Keilbrett",
            Self::InnerReveal => "Laibungsbrett innen",
            Self::InnerSill => "Fensterbank innen",
            Self::Support => "Tragklotz",
            Self::Surround => "Montagerahmen",
        }
    }

    pub fn subject(self) -> Subject {
        match self {
            Self::Frame
            | Self::Casement
            | Self::Pane
            | Self::Bar
            | Self::Handle
            | Self::Leaf
            | Self::ShutterBox => Subject::Bought,
            Self::OuterReveal | Self::OuterSill | Self::Wedge => Subject::Outside,
            Self::InnerReveal | Self::InnerSill => Subject::Inside,
            Self::Support | Self::Surround => Subject::Fixing,
        }
    }
}

/// A plane cut through a part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    /// A point of the cut, in the frame of the part.
    pub point: DVec3,
    /// Points away from what stays, in the frame of the part.
    pub normal: DVec3,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Runs along the X of its frame, whose origin is the corner from which the section grows: `width` along Y,
    /// `height` along Z. The length is that before the cut.
    Timber {
        length: f64,
        width: f64,
        height: f64,
        /// To the slope of the outer sill.
        cut: Option<Cut>,
    },
    /// An outline in the XY plane of its frame; it grows along Z.
    Board { outline: Region, thickness: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    /// What the part is, not where it lies. Unique in the window.
    pub key: String,
    pub role: Role,
    /// In the frame of the opening, see the crate.
    pub frame: Frame,
    pub body: Body,
    pub material: String,
}

/// How far a layer of the wall reaches into the rough opening; negative stays back from it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reach {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub members: Vec<Member>,
    /// Of every layer of the host, in its order. That of the studs is nought.
    pub ends: Vec<Reach>,
    /// How the window opens, as lines in the outer face of the frame: for each way two sides of a triangle with the tip at
    /// the handle, or an arrow the way that a leaf slides.
    pub symbols: Vec<Vec<DVec3>>,
}

pub(crate) fn rectangle(low: DVec2, high: DVec2) -> Vec<DVec2> {
    vec![
        low,
        DVec2::new(high.x, low.y),
        high,
        DVec2::new(low.x, high.y),
    ]
}
