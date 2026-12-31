//! Vectors, frames, profiles and shape descriptions. Millimetres and radians, Z is up.
//!
//! This crate knows neither the geometry kernel nor the user interface. The timber model describes
//! its parts with [`Shape`] and [`Cut`]; the kernel adapter turns them into exact solids.

mod areas;
pub mod brep;
mod carving;
mod convex;
mod drawn;
mod error;
mod frame;
mod mesh;
mod parting;
mod plane_text;
mod region;
mod shape;
mod shared;
mod unfit;

pub use areas::{Areas, nearest_on};
pub use brep::Brep;
pub use carving::Carving;
pub use convex::Convex;
pub use drawn::Ring;
pub use error::{GeomError, Result, finite, positive};
pub use frame::{Frame, Plane};
pub use glam::{DVec2, DVec3};
pub use mesh::{Aabb, Mesh};
pub use plane_text::PlaneText;
pub use region::{OutlineWork, Region, narrow_side};
pub use shape::{Cut, Shape};
pub use shared::SharedBrep;
pub use unfit::{Unfit, or_unfit};

/// Two points closer than this are the same point in the model, in millimetres.
pub const POINT_TOLERANCE: f64 = 1e-6;
