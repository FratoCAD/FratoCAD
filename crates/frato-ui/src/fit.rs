//! Sizes that follow the window. The window can have any size, also none at all, and `f32::clamp` ends the
//! program when the room is smaller than the least that is wanted. Nothing here can fail.

use egui::{Pos2, Rect, pos2};

/// The value between the two ends. Where there is no room for both, `least` counts; what is no number
/// becomes `most`.
pub fn within(value: f32, least: f32, most: f32) -> f32 {
    value.min(most).max(least)
}

/// The place in the rectangle that is nearest to `at`; the middle where the rectangle has no room.
pub fn place_within(rect: Rect, at: Pos2) -> Pos2 {
    let along = |at: f32, from: f32, to: f32| {
        if from < to {
            within(at, from, to)
        } else {
            from.midpoint(to)
        }
    };
    pos2(
        along(at.x, rect.min.x, rect.max.x),
        along(at.y, rect.min.y, rect.max.y),
    )
}

/// As wide or high as wanted, or as the room is. Never less than something that can be drawn.
pub(crate) fn up_to(wanted: f32, room: f32) -> f32 {
    within(wanted, 40.0, room)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_found_in_a_rectangle_without_room() {
        let rect = |x: f32, y: f32| Rect::from_min_max(pos2(10.0, 10.0), pos2(x, y));
        let at = pos2(500.0, -5.0);
        assert_eq!(place_within(rect(110.0, 60.0), at), pos2(110.0, 10.0));
        // It ends before it begins, as one does that was shrunk by more than it is wide.
        assert_eq!(place_within(rect(-30.0, 0.0), at), pos2(-10.0, 5.0));
        assert_eq!(within(5.0, 900.0, 875.0), 900.0);
        assert_eq!(within(f32::NAN, 1.0, 2.0), 2.0);
    }
}
