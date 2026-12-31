/// Bounds that are checked before anything large is allocated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Size of the archive file.
    pub max_archive_bytes: u64,
    /// Number of entries, directories included.
    pub max_entries: usize,
    /// Sum of all unpacked entry sizes (also the bound for an unpacked folder).
    pub max_unpacked_bytes: u64,
    /// Size of `model.json` in any archive. The pictures of a drawing alone may take 69 MB of it.
    pub free_model_bytes: u64,
    /// How many times larger than the archive a `model.json` beyond that may be.
    pub max_model_ratio: u64,
    /// Size of `model.json` at most, also in an unpacked folder. Imported bodies take about 410
    /// bytes for each face: 700,000 faces are 273 MiB, in a file of 75 MB.
    pub max_model_bytes: u64,
    /// How many times larger than the archive all its entries together may be. Up to 32 MiB they
    /// are exempt, because models with many equal parts compress very well.
    pub max_ratio: u64,
    /// Nesting depth of arrays and objects in `model.json`.
    pub max_json_depth: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_archive_bytes: 1 << 30,
            max_entries: 10_000,
            max_unpacked_bytes: 4 << 30,
            free_model_bytes: 256 << 20,
            max_model_ratio: 40,
            max_model_bytes: 1 << 30,
            max_ratio: 200,
            max_json_depth: 64,
        }
    }
}

impl Limits {
    /// The largest `model.json` in an archive of `length` bytes.
    pub(crate) fn model_bytes_in(&self, length: u64) -> u64 {
        length
            .saturating_mul(self.max_model_ratio)
            .max(self.free_model_bytes)
            .min(self.max_model_bytes)
    }
}

/// Files whose entries are smaller than this together are not checked against the ratio.
pub(crate) const RATIO_FLOOR: u64 = 32 << 20;
