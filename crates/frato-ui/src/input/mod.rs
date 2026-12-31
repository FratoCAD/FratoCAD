//! Reads what people type: numbers with units and sums, points, directions, choices and whole
//! command lines. This module knows nothing about the window. Every error says where it is.
//!
//! Values come back as the JSON the session expects: millimetres and radians.

mod args;
mod line;
mod meant;
mod moving;
mod number;
mod point;
mod units;
mod value;
mod ways;
mod words;

use std::ops::Range;

use frato_command::{Language, Message};
use frato_geom::DVec3;

pub use line::{Given, Line, Slot, line};
pub(crate) use line::{
    is_for_a_key, is_plane_cut_angle, line_of_key, plane_cut_angle_message, vector,
};
pub(crate) use meant::meant;
pub(crate) use moving::{
    AXES_OF, END, FACING, GUEST, NEAR, TRIM, asked_in_turn, asks_direction, asks_for_end,
    asks_towards, asks_turn_axis, clicked_at, forgets, goes_on_without_direction, has_no_usual_end,
    is_facing, is_moving, is_needed, is_of_mirror, is_of_part, is_of_window, is_off, is_only_typed,
    is_side_usual, joined, lacks_start, new_measure, offers_end, place_of, says_direction,
    says_end, takes_axis, takes_point, wants_near, wants_start, way_with, with_sign,
};
pub(crate) use number::two_readings;
pub use number::{Measure, number};
pub use point::{Axis, direction, point};
pub(crate) use point::{goes_by_plane, held, says_point};
pub use units::Unit;
pub(crate) use value::{
    FieldKind, field_value, is_selection, may_begin, names_all, names_elements, names_ids, told,
};
pub use value::{pair, param_value, value};
pub use ways::places;
pub(crate) use ways::{
    ASSEMBLY, BEAM, DISCARD, FLOOR_DIVIDE, JOINT_EDIT, Named, ON_FACE, PLAN_OF, PRESET_SAVE, ROOF,
    ROOF_DIVIDE, ROUND_BEAM, STOCK, THINGS, TIMBERS, TIP, WALL_CREATE, WALL_DIVIDE, WALL_OPENING,
    can_be_left_out, draws_timber, draws_wall, follows_selection, is_asked, is_bare, is_by_name,
    is_by_the_way, is_catalog_part, is_distance, is_extra, is_face, is_language, is_of_plan,
    is_preset, is_put_on_plan, is_saved_view, is_spared, is_start, is_steel_profile, is_storable,
    is_tie, is_typed, kept_by, kind_of, named_details, needs_no_choice, needs_things, number_of,
    runs_at_once, stands_on_walls, takes_all, takes_over, takes_stock, turns_by_quarters,
    usual_way, way_of,
};
#[cfg(test)]
pub(crate) use words::ON_PLAN;
pub use words::{FURTHER, command, find, fold, is_final, is_pasting, matches_start, nearest};
pub(crate) use words::{
    USUAL, asked_on_plan, further_begins, further_starts, is_called, line_on_plan, listed, on_plan,
    plan_word, said, same, variant,
};

/// Longer texts are refused before any work is done on them.
pub const LONGEST_INPUT: usize = 4_096;

/// Why typed text was refused, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputError {
    /// Bytes of the text, always on character borders. Empty where something is missing.
    pub at: Range<usize>,
    pub message: Message,
}

impl InputError {
    pub fn new(at: Range<usize>, en: impl Into<String>, de: impl Into<String>) -> Self {
        Self {
            at,
            message: Message::new(en, de),
        }
    }

    /// The same error inside a longer text in which this one starts at `offset`.
    fn shifted(mut self, offset: usize) -> Self {
        self.at = self.at.start + offset..self.at.end + offset;
        self
    }
}

/// What the text may refer to.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    /// Its words win if a word means different things in two languages.
    pub language: Language,
    /// Relative points start here.
    pub reference: Option<DVec3>,
    /// Where the pointer is in the model, while somebody answers the question for a point. In a
    /// whole line it means nothing.
    pub pointer: Option<DVec3>,
    /// The normal of the work plane, if there is one.
    pub square: Option<DVec3>,
    pub selection: &'a [u64],
    /// The ids of all elements, in rising order.
    pub elements: &'a [u64],
    /// The walls, windows and so on that can be named.
    pub units: &'a [Unit],
    /// The ids of all joints, and the command that each was made with.
    pub joints: &'a [(u64, &'static str)],
}

/// The first existing joint of a range supplies the fields to edit. The
/// session still checks the entire list, including gaps and mixed kinds.
pub(crate) fn edit_example(
    value: &serde_json::Value,
    ids: impl Iterator<Item = u64>,
) -> Option<u64> {
    if let Some(id) = value.as_u64() {
        return Some(id);
    }
    let first = value.as_str()?.split([',', ';']).next()?;
    let number = |s: &str| s.trim().trim_start_matches('#').parse::<u64>().ok();
    let Some((a, b)) = first.split_once(['-', '–']) else {
        return number(first);
    };
    let (a, b) = (number(a)?, number(b)?);
    ids.filter(|id| (a.min(b)..=a.max(b)).contains(id)).min()
}
