//! Views whose parts all stand askew to them, so that nothing level in them has its true length.

use frato_geom::DVec3;

use super::block::Frame;
use super::input::{Dimensions, Direction, PlanPart};
use crate::view::ONE_VALUE;

/// How far a level direction may lie off the view and still count as along it or square to it, as the sine of the angle.
const TURNED: f64 = 1e-3;
/// A length that is drawn shorter by more than this is not what one reads.
const SHORTER: f64 = 0.5;

/// How a part stands in a view.
enum Stand {
    /// It has nothing level that is longer than a value, such as an upright round post.
    Any,
    Square,
    /// Its longest level length that the view shows is drawn shorter by this much.
    Askew(f64),
}

fn stand(part: &PlanPart, right: DVec3) -> Stand {
    let size = part.blank.bounds().size();
    let axes = [part.frame.x(), part.frame.y(), part.frame.z()];
    let is_round = matches!(part.blank, crate::Blank::Round { .. });
    let count = if is_round { 1 } else { axes.len() };
    let level = axes.into_iter().zip(size.to_array()).take(count);
    let level = level.filter_map(|(axis, long)| {
        let flat = axis.with_z(0.0) * long;
        (flat.length() > ONE_VALUE).then(|| (flat.length(), flat.normalize().dot(right).abs()))
    });
    let mut shorter: Option<f64> = None;
    for (long, along) in level {
        let across = (1.0 - along * along).max(0.0).sqrt();
        if along < TURNED || across < TURNED {
            return Stand::Square;
        }
        // What runs away from the viewer rather than across the view is no length in it.
        let lost = if along > across {
            long * (1.0 - along)
        } else {
            0.0
        };
        shorter = Some(shorter.unwrap_or_default().max(lost));
    }
    shorter.map_or(Stand::Any, Stand::Askew)
}

impl Frame<'_> {
    /// Whether every part that this view dimensions lies askew to it, so that level lengths are drawn shorter. That one
    /// brace, a rafter or a wing of the house does among square ones is no news.
    pub(crate) fn is_askew(&self) -> bool {
        let (view, viewer) = (self.view, &self.picture.viewer);
        let has_none = view.dimensions == Dimensions::None && view.marks.is_none();
        let is_upright = viewer.up.z > 1.0 - 1e-9;
        if has_none || !is_upright || view.direction == Direction::Isometric {
            return false;
        }
        let mut most: f64 = 0.0;
        for seen in &self.picture.seen {
            let is_measured = |list: &Vec<usize>| list.contains(&seen.index);
            let part = self.input.parts.get(seen.index);
            let part = part.filter(|part| !part.around && part.id != 0);
            let Some(part) = part.filter(|_| view.measured.as_ref().is_none_or(is_measured)) else {
                continue;
            };
            match stand(part, viewer.right) {
                Stand::Any => {}
                Stand::Square => return false,
                Stand::Askew(shorter) => most = most.max(shorter),
            }
        }
        most > SHORTER
    }
}
