//! The input: walls, their build-up, openings and the rules for framing, sheets and battens.
//! All lengths are millimetres. Everything is plain data that serialises.

use std::collections::BTreeMap;

use frato_geom::DVec2;
use serde::{Deserialize, Serialize};

use crate::detail::{Chosen, Details, GroupMark};
use crate::fixing::Fixing;

/// The number of a wall, chosen by the caller and stable over edits. It is part of every part key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WallId(pub u32);

/// The number of an opening, chosen by the caller and stable over edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OpeningId(pub u32);

/// Which side of the base line (seen from start to end) the wall body lies on. The base line is
/// the inside face of the wall: the first layer touches it, the last layer is the outermost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// What a layer is made of. Only a framing layer, layers of sheets or boards and batten layers make parts;
/// a membrane or insulation layer only takes up thickness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerRole {
    /// Continuous building material, not a row of sheets.
    Solid,
    Framing,
    Panel,
    /// Boards side by side, square to the timbers or battens under them.
    Boards,
    BattensHorizontal,
    BattensVertical,
    Membrane,
}

/// Transverse cut of a solid head. A single rise refers to the lower edge;
/// at a ridge or under timbers the profile bounds the blank and each face
/// gives z = a*u + b*t + c, with t measured from the near side of the layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RoofCut {
    Rise(f64),
    Faces(Vec<[f64; 3]>),
}

impl RoofCut {
    pub fn is_flat(&self) -> bool {
        matches!(self, Self::Rise(rise) if *rise == 0.0)
    }
}

/// One layer of the build-up, listed from the inside (at the base line) to the outside.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    #[serde(skip_serializing_if = "RoofCut::is_flat")]
    pub cross_slope: RoofCut,
    pub name: String,
    pub thickness: f64,
    pub material: String,
    /// What is between the timbers of a layer that has some: insulation or air. Empty if nobody said. It makes
    /// no part.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fill: String,
    pub role: LayerRole,
    /// How far the lower edge lies above the wall's foot. Positive shortens, negative projects.
    pub bottom: f64,
    /// How far the upper edge lies below the wall's top. Positive shortens, negative projects.
    pub top: f64,
    /// How far the start end lies inside the wall's start. Positive shortens, negative projects.
    /// It comes on top of what a junction with another wall does.
    pub start: f64,
    /// The same for the end.
    pub end: f64,
    /// The upper edge of this layer by itself, given as [`Wall::line`]; empty if it is that of the wall.
    /// Under a roof the layers do not all reach equally high. `top` counts from here.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub line: Vec<DVec2>,
    /// How the sheets of a panel layer are fastened; nothing is reckoned without it. One that cannot be read is
    /// [`Fixing::unreadable`], so that the wall is not lost with it.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "Fixing::read"
    )]
    pub fixing: Option<Fixing>,
}

impl Layer {
    /// Battens with something between them.
    pub fn has_filled_battens(&self) -> bool {
        let has_battens = matches!(
            self.role,
            LayerRole::BattensHorizontal | LayerRole::BattensVertical
        );
        has_battens && !self.fill.trim().is_empty()
    }

    /// What is between its timbers, as a layer without parts.
    #[must_use]
    pub fn filling(&self) -> Self {
        Self {
            role: LayerRole::Membrane,
            material: self.fill.trim().to_owned(),
            ..self.clone()
        }
    }
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            name: String::new(),
            thickness: 0.0,
            cross_slope: RoofCut::Rise(0.0),
            material: String::new(),
            fill: String::new(),
            role: LayerRole::Membrane,
            bottom: 0.0,
            top: 0.0,
            start: 0.0,
            end: 0.0,
            line: Vec::new(),
            fixing: None,
        }
    }
}

impl Layer {
    pub fn new(name: &str, thickness: f64, material: &str, role: LayerRole) -> Self {
        Self {
            name: name.to_owned(),
            thickness,
            material: material.to_owned(),
            role,
            ..Self::default()
        }
    }

    /// The same layer with this between its timbers.
    pub fn filled(mut self, with: &str) -> Self {
        with.clone_into(&mut self.fill);
        self
    }

    /// The framing layer with the usual softwood.
    pub fn framing(thickness: f64) -> Self {
        Self::new("Ständerwerk", thickness, "C24", LayerRole::Framing)
    }

    pub fn panel(name: &str, thickness: f64, material: &str) -> Self {
        Self::new(name, thickness, material, LayerRole::Panel)
    }
}

/// Where the grid of studs or sheet joints starts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartEdge {
    /// Measured from the start of the wall.
    WallStart,
    /// Measured from the end of the wall.
    WallEnd,
    /// A grid line at this distance from the start of the wall; the grid repeats both ways.
    Grid(f64),
}

/// What happens to a grid stud that would stand closer to its neighbour than the minimum clear
/// distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TooCloseAction {
    Drop,
    /// Pushed away from the neighbour; dropped if there is no room left.
    Move,
}

/// Rules for the framing layer. The defaults are usual in German timber frame construction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FramingRules {
    /// The side of a stud along the wall.
    pub stud_width: f64,
    /// The side across the wall; `None` takes the thickness of the layer.
    pub stud_depth: Option<f64>,
    /// Axis to axis.
    pub spacing: f64,
    pub start_edge: StartEdge,
    /// The thickness of bottom and top plates, which lie flat.
    pub plate_height: f64,
    pub bottom_plate: bool,
    /// One or two top plates.
    pub top_plates: u8,
    pub end_studs: bool,
    /// A full-height stud beside every opening.
    pub king_studs: bool,
    /// A stud beside every opening that carries the lintel.
    pub trimmer_studs: bool,
    /// The thin side of the lintel timber.
    pub lintel_small: f64,
    /// The wide side of the lintel timber.
    pub lintel_large: f64,
    /// On edge: the wide side stands upright. Otherwise the timber lies flat.
    pub lintel_on_edge: bool,
    /// One or two timbers.
    pub lintel_pieces: u8,
    /// The thickness of the sill timber, which lies flat under the opening.
    pub sill_thickness: f64,
    /// Short studs above and below openings in the places where the grid has a stud.
    pub cripples: bool,
    /// Heights above the foot of the wall, to the middle of a blocking row.
    pub blocking_heights: Vec<f64>,
    /// Also put blocking where two rows of sheets meet.
    pub blocking_at_sheet_joints: bool,
    /// An extra stud at a corner that gives the inner lining something to be nailed to.
    pub corner_nailing: bool,
    /// Grid studs with less clear distance to a neighbour than this are dropped or moved.
    pub min_clear: f64,
    pub too_close: TooCloseAction,
}

impl Default for FramingRules {
    fn default() -> Self {
        Self {
            stud_width: 60.0,
            stud_depth: None,
            spacing: 625.0,
            start_edge: StartEdge::WallStart,
            plate_height: 60.0,
            bottom_plate: true,
            top_plates: 2,
            end_studs: true,
            king_studs: true,
            trimmer_studs: true,
            lintel_small: 60.0,
            lintel_large: 160.0,
            lintel_on_edge: true,
            lintel_pieces: 2,
            sill_thickness: 60.0,
            cripples: true,
            blocking_heights: Vec::new(),
            blocking_at_sheet_joints: true,
            corner_nailing: true,
            min_clear: 50.0,
            too_close: TooCloseAction::Move,
        }
    }
}

/// Who says how long the sheets are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LengthBy {
    /// Nobody did, and the wall is older than the choice: [`PanelRules::sheet_length`] counts.
    #[default]
    Unsaid,
    /// Each layer of standing sheets takes the shortest one that covers it.
    Wall,
    /// Somebody gave [`PanelRules::sheet_length`].
    Hand,
}

impl LengthBy {
    fn is_unsaid(&self) -> bool {
        *self == Self::Unsaid
    }
}

/// Rules for sheet layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelRules {
    pub sheet_width: f64,
    pub sheet_length: f64,
    #[serde(skip_serializing_if = "LengthBy::is_unsaid")]
    pub length_by: LengthBy,
    /// The lengths that there are of a material, by its name, where they are not the usual ones.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub lengths: BTreeMap<String, Vec<f64>>,
    /// Standing: the long side runs up. Otherwise it runs along the wall.
    pub standing: bool,
    pub start_edge: StartEdge,
    /// The joints of every second row move by this much.
    pub row_offset: f64,
    /// No strip narrower than this is left over at an edge.
    pub smallest_strip: f64,
    /// Vertical joints lie on studs of the framing layer, if the wall has one.
    pub joints_on_studs: bool,
}

impl Default for PanelRules {
    fn default() -> Self {
        Self {
            sheet_width: 1250.0,
            sheet_length: 2500.0,
            length_by: LengthBy::Unsaid,
            lengths: BTreeMap::new(),
            standing: true,
            start_edge: StartEdge::WallStart,
            row_offset: 625.0,
            smallest_strip: 100.0,
            joints_on_studs: true,
        }
    }
}

impl PanelRules {
    /// For rough boards, 160 wide and at most 5000 long. They lie across the timbers under them; the joints of
    /// one row are not beside those of the next.
    pub fn boards() -> Self {
        Self {
            sheet_width: 160.0,
            sheet_length: 5000.0,
            length_by: LengthBy::Unsaid,
            lengths: BTreeMap::new(),
            standing: false,
            start_edge: StartEdge::WallStart,
            row_offset: 2500.0,
            smallest_strip: 40.0,
            joints_on_studs: true,
        }
    }
}

/// Rules for batten layers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BattenRules {
    /// The side across the batten's length, along the wall for vertical battens.
    pub width: f64,
    /// Axis to axis of vertical battens.
    pub vertical_spacing: f64,
    /// Axis to axis of horizontal battens.
    pub horizontal_spacing: f64,
    pub start_edge: StartEdge,
    /// Pieces shorter than this are not made.
    pub smallest_piece: f64,
}

impl Default for BattenRules {
    fn default() -> Self {
        Self {
            width: 60.0,
            vertical_spacing: 625.0,
            horizontal_spacing: 500.0,
            start_edge: StartEdge::WallStart,
            smallest_piece: 100.0,
        }
    }
}

/// How far the layers outside the studs reach below the foot of a wall. It is a rule for the caller, who
/// knows the floor on which the wall stands and puts the length into [`Layer::bottom`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Skirt {
    /// Down over the edge of the floor.
    pub over_floor: bool,
    /// So much further, or without a floor so much in all.
    pub below: f64,
    /// Somebody said that they are not to go over the floor, so walls put on this one do not either.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub declined: bool,
}

impl Skirt {
    fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// What the layers outside the studs leave free where they reach below the foot of their wall, as something stands
/// there. Like [`Layer::bottom`] it is worked out by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Notch {
    /// From the start of the wall; both may lie beyond its ends.
    pub from: f64,
    pub to: f64,
    /// Up to this height above the foot.
    pub top: f64,
}

/// How the layers inside of the studs lap over the joint with the wall on which this one stands directly. It is a rule for
/// the caller, who knows that wall and puts what follows into [`Wall::inner`] of both.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreyLap {
    /// Zero for none.
    pub lap: f64,
    /// Those of this wall stand over, not those of the wall below.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on_upper: bool,
}

impl StoreyLap {
    fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// Where the layers inside of the studs end at the foot and the head of a wall, on top of what each one says itself.
/// Like [`Notch`] it is worked out by the caller.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InnerEnds {
    /// As [`Layer::bottom`].
    pub foot: f64,
    /// As [`Layer::top`].
    pub head: f64,
    /// From where to where along the wall they do not project.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<(f64, f64)>,
}

impl InnerEnds {
    fn is_none(&self) -> bool {
        *self == Self::default()
    }
}

/// What the timber beside the bottom plate lies on, and what is in its way that is no wall. Like [`Notch`] it is worked
/// out by the caller.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stand {
    /// The raw floor below the wall. They follow each other from the start; between them nothing carries a timber.
    pub parts: Vec<StandPart>,
    /// From where to where along the wall there is no room, each with a name that stays the same.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<(f64, f64, String)>,
}

/// A stretch along a wall below which the floor has one height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StandPart {
    pub from: f64,
    pub to: f64,
    /// Above the foot of the wall.
    pub height: f64,
    /// What ends the stretch before it, by a name that stays the same.
    pub name: String,
}

/// What stands or lies against the outer face of a wall, if somebody says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Neighbour {
    /// A heated building next door.
    Heated,
    /// The ground.
    Ground,
    /// A word of a file that means nothing here.
    #[serde(skip)]
    Unknown,
}

impl frato_geom::Unfit for Neighbour {
    const UNFIT: Self = Self::Unknown;
}

/// A wall: a base line in plan, a height and a build-up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    /// Zero-based index of the bearing course. Missing in older drawings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<usize>,
    #[serde(default, skip_serializing_if = "Cross::is_empty")]
    pub cross: Cross,
    pub id: WallId,
    pub name: String,
    /// The name of the storey, for the caller.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    pub start: DVec2,
    pub end: DVec2,
    /// The height of the foot above the world origin; walls of one storey share it.
    pub base: f64,
    pub height: f64,
    /// The upper edge, if it is not level at `height`: points of which X is the distance from the start
    /// of the wall and Y the height above its foot, in the order of X. Two points at one place make a
    /// step. Beyond the first and the last point the edge goes on as it comes there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line: Vec<DVec2>,
    /// The lower edge, if it is not level at the foot: two places as in `line`. It is one straight slope
    /// from end to end, as that of a wall on a rafter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot: Option<(DVec2, DVec2)>,
    /// The framing ends level at `height` even so, and what is between that and the line stands on it as
    /// a part of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gable_apart: bool,
    #[serde(default, skip_serializing_if = "Skirt::is_none")]
    pub skirt: Skirt,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notches: Vec<Notch>,
    #[serde(default, skip_serializing_if = "StoreyLap::is_none")]
    pub storey_lap: StoreyLap,
    #[serde(default, skip_serializing_if = "InnerEnds::is_none")]
    pub inner: InnerEnds,
    /// Only if a timber lies beside its bottom plate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<Stand>,
    pub side: Side,
    pub layers: Vec<Layer>,
    pub framing: FramingRules,
    pub panels: PanelRules,
    pub battens: BattenRules,
    /// Rules for single situations; they go before those of `framing`.
    #[serde(default, skip_serializing_if = "Details::is_empty")]
    pub details: Details,
    /// Rules for what is at the start and at the end of this wall alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_detail: Option<Chosen>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_detail: Option<Chosen>,
    /// Rules for the joints between the elements of this wall alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub joint_detail: Option<Chosen>,
    /// The joints that somebody put somewhere. There may be more of them for the limits of
    /// [`JointRules`](crate::JointRules).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<WallJoint>,
    /// Where the rules come from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupMark>,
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
    /// Of the outer face.
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub neighbour: Option<Neighbour>,
}

/// A joint between two elements of a wall.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallJoint {
    /// Of the joints of one wall.
    pub id: u32,
    /// From the start of the wall.
    pub position: f64,
}

/// Rise across a wall in the direction of increasing layer depth.
/// Some(0) distinguishes a measured foot from a rafter bearing.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Cross {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
}

impl Cross {
    pub fn is_empty(&self) -> bool {
        self.foot.is_none() && self.top.is_none()
    }
}

impl Wall {
    pub fn has_solid(&self) -> bool {
        self.layers.iter().any(|l| l.role == LayerRole::Solid)
    }

    /// The bearing faces need not be the faces of timber.
    pub fn bearing(&self) -> Option<usize> {
        self.core.filter(|&i| i < self.layers.len()).or_else(|| {
            self.layers
                .iter()
                .position(|l| l.role == LayerRole::Framing)
        })
    }

    pub fn solid_core(&self) -> bool {
        self.bearing()
            .and_then(|i| self.layers.get(i))
            .is_some_and(|l| l.role == LayerRole::Solid)
    }

    /// Lower and upper heights across a layer, relative to the inside face.
    pub fn across_layer(&self, layer: usize, top: bool) -> (f64, f64) {
        let rise = if top { self.cross.top } else { self.cross.foot };
        let Some(rise) = rise else {
            return (0.0, 0.0);
        };
        let start: f64 = self.layers.iter().take(layer).map(|l| l.thickness).sum();
        let end = start + self.layers.get(layer).map_or(0.0, |l| l.thickness);
        let (a, b) = (start * rise, end * rise);
        (a.min(b), a.max(b))
    }

    /// The layers outside the studs; none without studs.
    pub fn outer_layers(&mut self) -> impl Iterator<Item = &mut Layer> {
        let skip = self.bearing().map_or(self.layers.len(), |i| i + 1);
        self.layers.iter_mut().skip(skip)
    }

    /// How far the lower edge of a layer lies above the foot of the wall and its upper edge below the top, as [`Layer::bottom`] and
    /// [`Layer::top`] and with what a joint between storeys adds.
    pub fn offsets(&self, layer: usize) -> (f64, f64) {
        let own = self.layers.get(layer);
        let (bottom, top) = own.map_or((0.0, 0.0), |own| (own.bottom, own.top));
        if self.is_inside(layer) {
            (bottom + self.inner.foot, top + self.inner.head)
        } else {
            (bottom, top)
        }
    }

    /// Whether the layer lies inside of the studs; none does without studs.
    pub(crate) fn is_inside(&self, layer: usize) -> bool {
        let framing = self.bearing();
        framing.is_some_and(|framing| layer < framing)
    }

    /// A wall with the usual rules.
    pub fn new(
        id: WallId,
        start: DVec2,
        end: DVec2,
        height: f64,
        side: Side,
        layers: Vec<Layer>,
    ) -> Self {
        Self {
            id,
            core: None,
            name: String::new(),
            storey: String::new(),
            start,
            end,
            base: 0.0,
            height,
            line: Vec::new(),
            foot: None,
            cross: Cross::default(),
            gable_apart: false,
            skirt: Skirt::default(),
            notches: Vec::new(),
            storey_lap: StoreyLap::default(),
            inner: InnerEnds::default(),
            stand: None,
            side,
            layers,
            framing: FramingRules::default(),
            panels: PanelRules::default(),
            battens: BattenRules::default(),
            details: Details::default(),
            start_detail: None,
            end_detail: None,
            joint_detail: None,
            joints: Vec::new(),
            group: None,
            u_value: None,
            mass: None,
            neighbour: None,
        }
    }

    /// The length of the base line.
    pub fn length(&self) -> f64 {
        self.start.distance(self.end)
    }

    /// The upper edge of a layer: its own, that of the wall, or none if it is level.
    pub fn line_of(&self, layer: usize) -> Option<&[DVec2]> {
        let own = self.layers.get(layer).map(|layer| &layer.line);
        let own = own.filter(|line| !line.is_empty()).unwrap_or(&self.line);
        (!own.is_empty()).then_some(own.as_slice())
    }

    /// The height of the highest place above the foot.
    pub fn highest(&self) -> f64 {
        let top = |line: &Vec<DVec2>| line.iter().map(|point| point.y).reduce(f64::max);
        let own = top(&self.line).unwrap_or(self.height);
        let layers = self.layers.iter().filter_map(|layer| top(&layer.line));
        layers.fold(own, f64::max)
    }

    /// The total thickness of all layers.
    pub fn thickness(&self) -> f64 {
        self.layers.iter().map(|layer| layer.thickness).sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Door,
    Window,
}

/// How far a layer reaches into an opening beyond its edges; negative stays back from them.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Reach {
    /// At the edge nearer the start of the wall.
    pub start: f64,
    pub end: f64,
    pub bottom: f64,
    pub top: f64,
}

/// A door or window in a wall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub id: OpeningId,
    pub wall: WallId,
    pub kind: OpeningKind,
    /// From the start of the wall to the edge of the opening that lies nearer the start.
    pub position: f64,
    pub width: f64,
    pub height: f64,
    /// From the foot of the wall to the lower edge of the opening; zero for a door that reaches
    /// the floor.
    pub sill: f64,
    /// Where the layers of the wall end around it, in their order. A layer for which there is nothing ends at
    /// the opening, and so does the framing whatever stands here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reaches: Vec<Reach>,
    /// The same for the second field and the others, if timbers in the opening divide it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub further: Vec<Vec<Reach>>,
    /// What the window or door in each field weighs, in kilograms, and zero where there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filled: Vec<f64>,
    /// Rules for this one alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Chosen>,
    /// Typed for energy advice, W/(m²K); the layers do not say it.
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub u_value: Option<f64>,
}

impl Opening {
    /// Where a layer ends around the window in one of its fields.
    pub(crate) fn reach(&self, field: usize, layer: usize) -> Reach {
        let own = match field.checked_sub(1) {
            None => Some(&self.reaches),
            Some(at) => self.further.get(at),
        };
        let own = own.and_then(|reaches| reaches.get(layer));
        own.copied().unwrap_or_default()
    }

    pub fn door(id: OpeningId, wall: WallId, position: f64, width: f64, height: f64) -> Self {
        Self {
            id,
            wall,
            kind: OpeningKind::Door,
            position,
            width,
            height,
            sill: 0.0,
            reaches: Vec::new(),
            further: Vec::new(),
            filled: Vec::new(),
            detail: None,
            u_value: None,
        }
    }

    pub fn window(
        id: OpeningId,
        wall: WallId,
        position: f64,
        width: f64,
        height: f64,
        sill: f64,
    ) -> Self {
        Self {
            id,
            wall,
            kind: OpeningKind::Window,
            position,
            width,
            height,
            sill,
            reaches: Vec::new(),
            further: Vec::new(),
            filled: Vec::new(),
            detail: None,
            u_value: None,
        }
    }
}

/// Decides which of two walls that meet in a corner runs through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunThrough {
    /// This wall's framing layer runs through the corner.
    pub runs_through: WallId,
    /// This wall butts against it.
    pub butts: WallId,
}

/// Everything the calculation needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallSet {
    pub walls: Vec<Wall>,
    pub openings: Vec<Opening>,
    /// Where nothing is given, the wall that comes first in `walls` runs through.
    pub run_through: Vec<RunThrough>,
    /// Wall ends closer than this to another wall's base line form a junction.
    pub junction_tolerance: f64,
}

impl Default for WallSet {
    fn default() -> Self {
        Self {
            walls: Vec::new(),
            openings: Vec::new(),
            run_through: Vec::new(),
            junction_tolerance: 5.0,
        }
    }
}
