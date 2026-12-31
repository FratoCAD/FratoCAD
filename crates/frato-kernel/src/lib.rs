//! Exact solids: builds the shapes and cuts of `frato-geom`, measures, meshes and exchanges them.
//!
//! This is the only crate that names SolidCore, and none of its types appear in the interface.
//! Model each part in its own frame with the beam axis on X, cut it there and place it last.

mod brep;
mod cut;
mod error;
mod flat;
mod mesh;
mod shape;
mod solid;
mod step;
mod step_shapes;
mod worker;

pub use brep::{MOST_REPAIRED, Skin, mesh_brep};
pub use error::{KernelError, Result};
pub use mesh::MeshQuality;
pub use solid::{Common, Counts, Face, Solid};
pub use step::{StepHead, StepPart, from_step, to_step};
pub use step_shapes::{StepShape, StepShapes, step_shapes};
