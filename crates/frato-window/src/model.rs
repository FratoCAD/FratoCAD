//! The input: the bought window, the rules of its installation and the wall around it. All lengths are
//! millimetres, angles radians. Everything is plain data that serialises.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Window,
    /// A leaf without a pane, no sills, and nothing below the frame.
    Door,
}

/// How the window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opens {
    Fixed,
    Turn,
    Tilt,
    #[default]
    TiltTurn,
    /// One leaf slides beside a fixed one.
    Slide,
    /// The same, and the leaf is lifted before it slides. Only the order says so.
    LiftSlide,
}

/// How glazing bars are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarKind {
    /// On both faces of one pane.
    #[default]
    Glued,
    /// Between panes of their own.
    Dividing,
}

/// Where the glazing bars are in a pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarLayout {
    /// So many equal panes beside each other and above each other.
    Panes([u8; 2]),
    /// The middle of each bar: the upright ones from the left edge of the pane, seen from inside, and the level ones
    /// from its lower edge.
    At { upright: Vec<f64>, level: Vec<f64> },
}

/// The glazing bars of every pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bars {
    pub layout: BarLayout,
    /// Seen from the front.
    pub width: f64,
    #[serde(default)]
    pub kind: BarKind,
}

impl Bars {
    pub const USUAL_WIDTH: f64 = 25.0;
    /// In one direction.
    pub const MOST_PANES: f64 = 12.0;
}

impl BarLayout {
    /// The panes across and up.
    pub fn panes(&self) -> [f64; 2] {
        match self {
            Self::Panes(panes) => panes.map(f64::from),
            Self::At { upright, level } => [upright, level].map(|places| places.len() as f64 + 1.0),
        }
    }
}

/// Seen from inside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    #[default]
    Left,
    Right,
}

/// The bought window, as on the order for the joiner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Unit {
    pub kind: Kind,
    /// Outer size of the frame.
    pub width: f64,
    pub height: f64,
    /// Thickness of the frame across the wall.
    pub depth: f64,
    /// One or two casements beside each other.
    pub leaves: u8,
    pub opens: Opens,
    /// Where the hinges are; of two casements those of the one that opens first. Of a sliding window it is the leaf that
    /// moves.
    pub hinge: Hand,
    /// The height of the frame below, if it is flat enough to walk over. A door with one has panes, like a window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bars: Option<Bars>,
}

impl Unit {
    /// The threshold of a sliding door, unless another one is given.
    pub const FLAT: f64 = 20.0;

    pub fn slides(&self) -> bool {
        matches!(self.opens, Opens::Slide | Opens::LiftSlide)
    }

    /// Whether it has panes. A house door has a leaf without one; a terrace door is one that slides or has a threshold.
    pub fn is_glazed(&self) -> bool {
        self.kind == Kind::Window || self.slides() || self.threshold.is_some()
    }

    /// The threshold that is built, typed or not.
    pub fn built_threshold(&self) -> Option<f64> {
        let flat = self.kind == Kind::Door && self.slides();
        self.threshold.or(flat.then_some(Self::FLAT))
    }

    /// Whether one walks through it.
    pub fn is_door(&self) -> bool {
        self.kind == Kind::Door || self.threshold.is_some()
    }

    /// The leaves beside each other, the fixed one of a sliding window too.
    pub fn leaves_across(&self) -> u8 {
        if self.slides() { 2 } else { self.leaves }
    }
}

impl Default for Unit {
    fn default() -> Self {
        Self {
            kind: Kind::default(),
            width: 1170.0,
            height: 1155.0,
            depth: 78.0,
            leaves: 1,
            opens: Opens::default(),
            hinge: Hand::default(),
            threshold: None,
            bars: None,
        }
    }
}

/// The thickness of a board or a sill.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Board {
    /// The build-up of the wall decides whether there is one, now and when its layers change. It has the usual
    /// thickness.
    #[default]
    ByWall,
    /// This thickness; nought for none.
    Thick(f64),
}

/// Whether something is made that has no thickness of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wanted {
    /// Where the wall and the place of the window ask for it.
    #[default]
    ByWall,
    Yes,
    No,
}

/// The room between the frame and the timbers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gaps {
    /// At each side.
    pub sides: f64,
    pub top: f64,
    /// None: as large as the sills need, and at least the usual size.
    pub bottom: Option<f64>,
}

impl Default for Gaps {
    fn default() -> Self {
        Self {
            sides: 15.0,
            top: 15.0,
            bottom: None,
        }
    }
}

/// Where the frame lies in the depth of the wall.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Its outer face is level with the outer face of the studs.
    #[default]
    Flush,
    /// In the middle of the studs.
    Middle,
    /// In front of the studs: its inner face is level with their outer face.
    Front,
    /// From the outer face of the studs in to the outer face of the frame; negative in front of it.
    Setback(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportKind {
    None,
    /// Under the uprights of the frame.
    #[default]
    Blocks,
    /// All along the frame.
    Rail,
}

/// What carries the frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Support {
    pub kind: SupportKind,
    /// Of a block, along the wall.
    pub length: f64,
    pub material: String,
}

impl Default for Support {
    fn default() -> Self {
        Self {
            kind: SupportKind::default(),
            length: 100.0,
            material: "C24".to_owned(),
        }
    }
}

/// Battens or boards around the opening, on the outer face of the studs. They carry a frame in front of
/// the studs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Surround {
    pub made: Wanted,
    /// Seen from the front.
    pub width: f64,
    pub material: String,
}

impl Default for Surround {
    fn default() -> Self {
        Self {
            made: Wanted::default(),
            width: 60.0,
            material: "C24".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoxPlace {
    /// On the frame, in the opening, which gets higher for it.
    #[default]
    OverFrame,
    /// In front of the lintel, in the outer layers.
    BeforeLintel,
}

/// The room for the box of a roller shutter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shutter {
    pub height: f64,
    /// Across the wall.
    pub depth: f64,
    #[serde(default)]
    pub place: BoxPlace,
}

/// The ends of the outer sill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SillEnds {
    /// With end pieces.
    #[default]
    Caps,
    TurnedUp,
    Plain,
}

/// What lies outside the frame. A cover is how far something reaches over the frame, seen from the front.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outside {
    /// To the edge that one sees, at the sides and at the top.
    pub cover: f64,
    /// Of the layers up to the first battens, if they have a measure of their own.
    pub sheets: Option<f64>,
    /// Of everything from the first battens on.
    pub facade: Option<f64>,
    /// The boards that line the reveal.
    pub reveal: Board,
    /// Between the sill and the boards at the sides.
    pub clear: f64,
    pub sill: Board,
    pub slope: f64,
    /// In front of the face of the wall.
    pub overhang: f64,
    /// Under the frame.
    pub tuck: f64,
    pub ends: SillEnds,
    /// The sloped timber under the sill.
    pub wedge: Wanted,
    pub reveal_material: String,
    pub sill_material: String,
    pub wedge_material: String,
}

impl Default for Outside {
    fn default() -> Self {
        Self {
            cover: 30.0,
            sheets: None,
            facade: None,
            reveal: Board::default(),
            clear: 5.0,
            sill: Board::default(),
            slope: 5_f64.to_radians(),
            overhang: 40.0,
            tuck: 20.0,
            ends: SillEnds::default(),
            wedge: Wanted::default(),
            reveal_material: "Lärche".to_owned(),
            sill_material: "Aluminium".to_owned(),
            wedge_material: "C24".to_owned(),
        }
    }
}

/// What lies inside the frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inside {
    pub cover: f64,
    /// Of the layers from the studs to the first battens.
    pub sheets: Option<f64>,
    /// Of everything from the first battens on.
    pub lining: Option<f64>,
    pub reveal: Board,
    pub sill: Board,
    /// In front of the face of the wall.
    pub overhang: f64,
    /// How much longer the sill is there, at each side.
    pub ears: f64,
    pub reveal_material: String,
    pub sill_material: String,
}

impl Default for Inside {
    fn default() -> Self {
        Self {
            cover: 10.0,
            sheets: None,
            lining: None,
            reveal: Board::default(),
            sill: Board::default(),
            overhang: 40.0,
            ears: 30.0,
            reveal_material: "Fichte".to_owned(),
            sill_material: "Fichte".to_owned(),
        }
    }
}

/// The rules by which a window is built into a wall. They name no size of the window and no wall, so one
/// value serves for many windows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Installation {
    pub gaps: Gaps,
    pub place: Place,
    pub support: Support,
    pub surround: Surround,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shutter: Option<Shutter>,
    pub outside: Outside,
    pub inside: Inside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerIs {
    /// The framing. Of several the first one carries the window.
    Studs,
    Sheet,
    Battens,
    /// Insulation, membranes and whatever else makes no parts.
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HostLayer {
    pub thickness: f64,
    pub is: LayerIs,
}

/// The wall around the window and its rough opening.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Host {
    /// From the inside to the outside.
    pub layers: Vec<HostLayer>,
    /// Between the timbers.
    pub width: f64,
    pub height: f64,
}
