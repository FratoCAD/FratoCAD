//! What to do about volumes that are not known.

/// What to show for a part whose net volume is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MissingVolume {
    /// The volume of the blank, which is too large if the part has cuts.
    #[default]
    Gross,
    /// Nothing; sums then leave such parts out.
    Empty,
}
