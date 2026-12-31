use frato_geom::DVec3;

use crate::{Encoding, Unit};

/// Bounds for reading. A file beyond one of the global bounds is refused as a whole with
/// [`DxfError::Limit`](crate::DxfError::Limit); a single element beyond a per-element bound is cut
/// or left out and counted in the notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Size of the file in bytes.
    pub max_bytes: u64,
    /// Number of group code and value pairs in the whole file.
    pub max_pairs: usize,
    /// Number of elements in the result, after blocks are resolved.
    pub max_entities: usize,
    /// Number of points over all elements of the result.
    pub max_vertices: usize,
    /// Depth of blocks inserted into blocks.
    pub max_nesting: usize,
    /// Number of blocks in the file.
    pub max_blocks: usize,
    /// Number of layers.
    pub max_layers: usize,
    /// Length of one text in characters; longer texts are cut.
    pub max_text: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: 512 * 1024 * 1024,
            max_pairs: 80_000_000,
            max_entities: 4_000_000,
            max_vertices: 40_000_000,
            max_nesting: 16,
            max_blocks: 200_000,
            max_layers: 100_000,
            max_text: 4096,
        }
    }
}

/// Which unit the numbers of the file are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnitChoice {
    /// The unit the file declares if the plan size is plausible in it, otherwise a proposal from
    /// the plan size (a plan 12 units wide is in metres).
    #[default]
    Auto,
    /// The user's decision.
    Fixed(Unit),
}

/// Where the origin goes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum OriginChoice {
    /// Plans far from the origin (survey coordinates) are moved to their corner, in whole metres;
    /// near plans stay where they are.
    #[default]
    Auto,
    /// Never move anything.
    Keep,
    /// Subtract this offset in millimetres (the reported [`Layer::offset`](crate::Layer::offset) of an
    /// earlier read, to put two files in the same place).
    Offset(DVec3),
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub limits: Limits,
    pub unit: UnitChoice,
    pub origin: OriginChoice,
    /// Code page of old files (before 2007) if the file does not say or says it wrongly. Text that
    /// is valid UTF-8 is always read as UTF-8.
    pub encoding: Option<Encoding>,
}
