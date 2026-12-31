//! How a window or a house door that a joiner makes is built into a timber wall: the gaps, its place in the
//! depth of the wall, where the layers of the wall end, and the boards, sills and supports around it.
//!
//! [`Installation`] holds the rules, [`Unit`] is the bought window, [`Host`] the wall with the opening.
//! [`frame_for`] and [`opening_for`] turn one size into the other, [`build`] makes the parts. Pure calculation in millimetres.
//! Behaviour and decisions are in `docs/specs/window.md`. The crate knows neither `frato-wall` nor the timber
//! model, the session or the window of the program.
//!
//! Everything is counted from one corner: that of the rough opening which is at the lower left for a person
//! **inside** who looks out, on the inner face of the wall. X runs to the right, Y outwards, Z up.
//!
//! The same input always gives the same parts in the same order, each with a key that says what it is
//! (`frame`, `sash1`, `outside/left`, `inside/sill`).

mod build;
mod error;
mod model;
mod output;
mod sizes;
#[cfg(test)]
mod tests;
mod unit;

pub use build::build;
pub use error::{Measure, Result, WindowError};
pub use model::{
    BarKind, BarLayout, Bars, Board, BoxPlace, Gaps, Hand, Host, HostLayer, Inside, Installation,
    Kind, LayerIs, Opens, Outside, Place, Shutter, SillEnds, Support, SupportKind, Surround, Unit,
    Wanted,
};
pub use output::{Body, Cut, Member, Output, Reach, Role, Subject};
pub use sizes::{Fit, USUAL_GAPS, fit, frame_for, gaps_for, opening_for};
