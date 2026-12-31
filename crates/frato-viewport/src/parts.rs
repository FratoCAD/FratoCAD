//! Small solids that belong to an element or a joint: bolts, screws, washers. Many of them share a
//! few meshes, and the graphics card draws all copies of a mesh in one go.

use std::sync::Arc;

use frato_geom::{Frame, Mesh};

use crate::scene::{Bounds, Highlight};

/// Identifies a small part. The caller chooses it; it has nothing to do with the ids of elements.
pub type PartId = u64;

/// The mesh is local to `frame`.
#[derive(Debug, Clone)]
pub struct Part {
    pub id: PartId,
    /// The element or joint it belongs to, as the caller counts them. The view only hands it back.
    pub owner: u64,
    pub mesh: Arc<Mesh>,
    pub frame: Frame,
    /// Red, green, blue in 0..1 (sRGB encoded), as for elements.
    pub color: [f32; 3],
    pub visible: bool,
    pub selected: bool,
    pub highlight: Option<Highlight>,
}

impl Part {
    pub fn new(id: PartId, owner: u64, mesh: Arc<Mesh>, frame: Frame, color: [f32; 3]) -> Self {
        Self {
            id,
            owner,
            mesh,
            frame,
            color,
            visible: true,
            selected: false,
            highlight: None,
        }
    }
}

/// A part with the bounds the viewport keeps for it.
#[derive(Debug, Clone)]
pub(crate) struct PlacedPart {
    pub part: Part,
    pub bounds: Bounds,
}

impl PlacedPart {
    pub fn new(part: Part) -> Self {
        let bounds = Bounds::of(&part.mesh, &part.frame);
        Self { part, bounds }
    }
}
