//! What stands at one height. Two walls that meet are asked at the place where they meet, by [`is_one_level`]; to which
//! storey a wall belongs says [`storey_height`]. All other files come here, so that a floor out of level
//! (`docs/specs/as-measured.md`, 2B) changes the answers here. Who compares the height of a floor hands in another one
//! then as well.
//!
//! The tolerances differ, and each shows in some drawing: walls 0.8 apart make a corner and have one ground plan, but a
//! new one does not take over the name of the storey.

use frato_wall::Wall;

pub(crate) use frato_wall::{at_junction, foot_at, is_one_level};

// Walls that meet, beside `at_junction` for corners and tees.

/// A new wall ends at one that is there and gets the layers of an inner wall.
pub(crate) const ENDS_INSIDE: f64 = 1.0;
/// A wall ends at the side of another one and is only as long as up to its face.
pub(crate) const AT_SIDE: f64 = 1.0;
/// Walls on a floor go around their corner by themselves.
pub(crate) const ON_FLOOR: f64 = 0.5;
/// A wall stands before the edge of the floor under another one and hides it; less than this, not this itself.
pub(crate) const BEFORE_EDGE: f64 = 50.0_f64.next_down();

/// A wall stands over another one already, with its foot where the new one would have it.
pub(crate) const STANDS_OVER: f64 = 0.5;

// The storey of a wall.

/// The name of a storey goes over to what is new in it.
pub(crate) const ONE_STOREY: f64 = 0.5;
/// Walls on one ground plan and in one storey of a permit; less than this, not this itself.
pub(crate) const PLAN: f64 = 1.0_f64.next_down();
/// Below the uppermost of the walls at one side of a roof: less than this, and it carries the roof too.
pub(crate) const UNDER_ROOF: f64 = 1.0;
/// A wall stands on the floor along whose edge a railing goes.
pub(crate) const AT_RAILING: f64 = 50.0;
/// What was drawn at a wall that is gone goes to the next one of the storey.
pub(crate) const NEXT_ONE: f64 = 500.0;

/// The height by which a wall belongs to its storey: that of its foot. The floor under it would say the same as long as
/// floors lie level, but for walls on one floor whose feet differ by more than the tolerance; those stay apart.
pub(crate) fn storey_height(wall: &Wall) -> f64 {
    wall.base
}

/// Whether a wall belongs to the storey that begins at this height.
pub(crate) fn is_in_storey(wall: &Wall, height: f64, tolerance: f64) -> bool {
    (storey_height(wall) - height).abs() <= tolerance
}
