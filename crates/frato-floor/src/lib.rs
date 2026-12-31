//! Joist floors over an outline: the joists with their trimmers, headers and tail joists around
//! openings, on and beside walls, with girders and their posts, blocking and rim, and the layers above and
//! below them, all in elements that can be carried if that is wanted.
//!
//! [`build`] takes a [`Floor`] and gives a [`FloorOutput`]: timbers and sheets with their places, and the
//! cuts at slanting sides. Pure calculation in millimetres, Z up. Behaviour and decisions are in
//! `docs/specs/floor.md`. The crate knows neither the timber model nor the kernel, the session or the
//! window. Build-ups and the joints of sheets are those of `frato-wall`. How a layer is laid on its field
//! ([`laying`]) is there for roofs too.
//!
//! The same input always gives the same parts in the same order, each with a key that says what it is
//! (`joist4`, `s2/joist`, `o1/header-start`, `g1/beam`, `a0/r1c2`).

mod area;
mod bearing;
mod beside;
mod blocking;
mod build;
mod division;
mod error;
mod fringe;
mod girders;
mod joists;
mod layers;
pub mod laying;
mod output;
mod plan;
mod rim;
mod sides;
mod walls;

pub use build::{build, build_sloping, build_with, free_lines};
pub use division::Density;
pub use error::{FloorError, Measure, Note, Result};
pub use girders::floor_over;
pub use output::{
    Bays, Connection, End, EndCut, Face, FloorElement, FloorOutput, LayerPlace, LayerRoom, Member,
    Panel, Role, Spliced,
};
pub use plan::{
    AlongWalls, AtJoint, Battens, Blocking, Division, Double, ElementJoint, Floor, Girder,
    GirderPlace, GridStart, JoistRules, Lap, MAX_EXTENT, MAX_GIRDERS, MAX_LAYERS, MAX_OPENINGS,
    MAX_PARTS, MAX_SIDES, MAX_WALLS, Opening, OpeningKind, PieceJoint, Posts, Section, SheetRules,
    Spacing, Support,
};
