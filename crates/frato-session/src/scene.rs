//! What the viewport draws.

use std::sync::Arc;

use frato_geom::{DVec3, Frame, Mesh};

use frato_materials::Look;

use crate::hardware::FastenerItem;

/// One element to draw.
#[derive(Debug, Clone)]
pub struct SceneItem {
    pub id: u64,
    /// In the element's local frame. Elements with the same geometry share one mesh.
    pub mesh: Arc<Mesh>,
    pub frame: Frame,
    pub selected: bool,
    /// Grain and colour of the material, from the list of materials.
    pub look: Look,
    /// The colour that was given to the element or to its name. Without one the material decides.
    pub paint: Option<[u8; 3]>,
    /// The mesh is from an earlier shape of the element: the newest one is still being built or
    /// could not be built.
    pub stale: bool,
}

/// What a construction aid is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidKind {
    /// Two points; with `endless` the line goes on both ways.
    Line,
    /// One point.
    Point,
    /// Four corners in order; the last joins the first.
    Rectangle,
    /// One axis of a building grid: two points and its name in `label`.
    GridAxis,
}

/// A construction aid for display and snapping. Never part of a list or an export.
#[derive(Debug, Clone)]
pub struct SceneAid {
    /// The aid; the axes of one grid share it.
    pub id: u64,
    pub kind: AidKind,
    /// World points in millimetres.
    pub points: Vec<DVec3>,
    pub endless: bool,
    /// The name of a grid axis, otherwise empty.
    pub label: String,
}

/// One piece of a dimension, between two neighbouring points of the chain. In the world, millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimensionPiece {
    /// What is measured.
    pub points: [DVec3; 2],
    /// The line of the dimension: square to it the points lie.
    pub line: [DVec3; 2],
    /// To be written on the line.
    pub distance: Option<f64>,
    /// From the first point of the chain on, to be written at the end of the piece.
    pub sum: Option<f64>,
}

/// A dimension that is kept in the drawing. Nothing snaps to it.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneDimension {
    /// Its number among the construction aids.
    pub id: u64,
    pub pieces: Vec<DimensionPiece>,
}

/// An edge around a surface that a construction has besides its elements, such as a side of a roof. A
/// roof without timbers shows nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneOutline {
    /// The construction it belongs to.
    pub construction: u64,
    /// Its corners in order, in millimetres; the last joins the first.
    pub corners: Vec<DVec3>,
    /// To be drawn: nothing else shows the construction, as it has no elements, or the line says something of its own, such as
    /// how a window opens.
    pub is_drawn: bool,
}

/// The chains of one layer and colour of a plan, in the world, millimetres. The viewport draws them
/// as one `AidShape::Plan` under the id `aid`; the lines are shared with the session, which makes
/// them again only when the plan changes.
#[derive(Debug, Clone)]
pub struct ScenePlanGroup {
    pub aid: u64,
    /// The colour in the file; the viewport makes it readable on its background.
    pub colour: [u8; 3],
    pub lines: Arc<Vec<Vec<DVec3>>>,
}

/// A text of a plan, in the world: where it is attached, how high its letters are and along which
/// way it runs.
pub type ScenePlanText = frato_geom::PlaneText;

/// The texts of one layer of a plan, drawn as one `AidShape::Texts` under the id `aid`, in the colour
/// of the layer. Like the lines, they are shared with the session, which makes them again only
/// when the plan changes.
#[derive(Debug, Clone)]
pub struct ScenePlanTextGroup {
    pub aid: u64,
    pub colour: [u8; 3],
    pub texts: Arc<Vec<ScenePlanText>>,
}

/// A plan that lies under the model. Only plans that are switched on are in the scene.
#[derive(Debug, Clone)]
pub struct ScenePlan {
    pub id: u64,
    pub name: String,
    pub groups: Arc<Vec<ScenePlanGroup>>,
    /// The texts of the plan on layers that are shown, one group for each layer.
    pub texts: Arc<Vec<ScenePlanTextGroup>>,
}

/// A few words at an element.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneLabel {
    pub element: u64,
    /// The middle of the element before its cuts, in the world, millimetres.
    pub place: DVec3,
    /// From there to the middle of its end, its side and its top, as it lies in the world.
    pub reach: [DVec3; 3],
    pub text: String,
    /// To be shown only while the element is selected. The scene has it either way, so that a choice changes no label.
    pub only_selected: bool,
}

/// All visible elements that have a mesh. Elements whose first mesh is not ready are in `blanks` instead
/// and counted in `pending`.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    /// Changes whenever anything in the scene changes; equal revisions mean equal scenes.
    pub revision: u64,
    /// Changes with everything but the choice: scenes with the same number differ in `SceneItem::selected`
    /// and in `sheathing` alone.
    pub content: u64,
    pub items: Vec<SceneItem>,
    /// Elements that are still being built, without their cuts, so that a large drawing is there at once.
    /// Only to look at: nothing is counted or measured by them.
    pub blanks: Vec<SceneItem>,
    pub pending: usize,
    /// The construction aids, always visible.
    pub aids: Vec<SceneAid>,
    /// The dimensions whose parts are all visible.
    pub dimensions: Vec<SceneDimension>,
    /// Of the constructions that are not hidden with all their elements.
    pub outlines: Vec<SceneOutline>,
    /// Fasteners and steel plates that hold at least one visible element.
    pub fasteners: Vec<FastenerItem>,
    /// The plans that are shown, to draw and to snap to.
    pub plans: Vec<ScenePlan>,
    /// What is written at the visible elements, if the drawing asks for it.
    pub labels: Vec<SceneLabel>,
    /// The fasteners of sheets: many short lines, only to look at. The same `Arc` means the same lines.
    pub sheathing: Arc<Vec<[DVec3; 2]>>,
}
