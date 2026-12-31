//! A text that lies in a plane of the world, such as a room name on a plan.

use glam::DVec3;

/// A text with a place, a reading direction and a height, in millimetres of the world. Shared by
/// the session, which makes it from a plan, and the viewport, which draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaneText {
    /// The place the text is attached to, see `align`.
    pub at: DVec3,
    /// A unit vector along the line of letters.
    pub direction: DVec3,
    /// A unit vector at right angles to `direction` in the plane, from the foot of the letters
    /// towards their top.
    pub up: DVec3,
    /// Height of a capital letter.
    pub height: f64,
    /// Which point of the text stands at `at`: across from 0 (left) to 1 (right), up from 0
    /// (bottom or baseline) to 1 (top).
    pub align: [f32; 2],
    pub text: String,
}
