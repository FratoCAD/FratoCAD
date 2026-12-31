//! Reads the bodies of a binary ACIS stream (`ACIS BinaryFile`), as timber CAD files hold them.
//!
//! [`read`] understands the frame of the stream and turns every body into a plain
//! [`Brep`](frato_geom::Brep) in millimetres. It builds no solids: hand the boundary of each body to
//! `frato-kernel`, body by body and from as many threads as you like. What the stream looks like is
//! written down in `docs/specs/acis-stream.md`.

mod body;
mod error;
mod geometry;
mod model;
mod stream;
mod token;

pub use error::{AcisError, Result};
pub use model::{AcisBody, AcisModel, read};

/// Largest stream that is read.
pub const MOST_BYTES: usize = 512 << 20;
/// Most bodies in one stream.
pub const MOST_BODIES: usize = 100_000;
