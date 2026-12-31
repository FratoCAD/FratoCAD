//! Timber stairs between two heights, straight, with a landing or with winding steps: the number and the size of the steps, and
//! the closed or cut strings, treads, risers, posts, landings and railings with their places and housings.
//!
//! [`measures`] works out the steps of a [`Stair`], [`build`] all of its parts, [`headroom`] the height
//! under a ceiling, [`needed_opening`] what a floor has to leave open. Pure calculation in millimetres, Z up. Behaviour and decisions are in `docs/specs/stair.md`. The crate knows neither the
//! timber model nor the kernel, the session or the window. [`Guard`] is a railing along the edge of a floor
//! (`docs/specs/railing.md`).
//!
//! The same input always gives the same parts in the same order, each with a key that says what it is
//! (`flight1/left`, `tread3`, `riser3`, `exit`, `landing1/post/inner`).

mod build;
mod edge;
mod error;
mod even;
mod footprint;
mod guard;
mod landing;
mod output;
mod plan;
mod rail;
mod room;
mod steps;
mod winding;
mod wound;

pub use build::{build, measures};
pub use error::{Measure, Note, Result, StairError, Tight, Works};
pub use guard::{
    Guard, GuardError, GuardMeasure, GuardMeasures, GuardNote, GuardOutput, GuardPart, GuardRole,
    GuardRules, Infill, LineEnd, clean_line, inner_hand,
};
pub use output::{Body, Cut, Loose, Measures, Member, Role, Seat, SeatKind, StairOutput, Unit};
pub use plan::{
    Form, Goings, Hand, Limits, MAX_RISES, Position, Railing, Rises, Rules, Side, Stair, Strings,
    Turn, Winders,
};
pub use room::{Ceiling, Reach, Stretch, headroom, is_in_the_way, needed_opening};
