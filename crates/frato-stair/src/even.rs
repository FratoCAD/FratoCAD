//! Uprights between two posts with the same room everywhere.

/// The fewest uprights of this size that leave no more than `gap` between two of them and beside the posts.
pub(crate) fn fewest(clear: f64, size: f64, gap: f64) -> u32 {
    ((clear - gap) / (gap + size) - 1e-9).ceil().max(0.0) as u32
}

/// The middles of so many uprights between two posts whose faces are at `from` and `to`.
pub(crate) fn evenly(from: f64, to: f64, size: f64, count: u32) -> impl Iterator<Item = f64> {
    let step = (to - from + size) / f64::from(count + 1);
    (1..=count).map(move |n| from - size / 2.0 + step * f64::from(n))
}
