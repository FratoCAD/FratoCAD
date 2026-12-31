/// Bounds that are checked before anything large is allocated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Size of the archive file.
    pub max_archive_bytes: u64,
    /// Number of entries, directories included.
    pub max_entries: usize,
    /// Sum of all unpacked entry sizes (also the bound for an unpacked folder).
    pub max_unpacked_bytes: u64,
    /// Largest allowed unpacked/packed ratio of one entry. Entries under 32 MiB are
    /// exempt, because models with many equal parts compress very well.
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
            max_ratio: 200,
            max_json_depth: 64,
        }
    }
}

/// Entries smaller than this are not checked against the compression ratio.
pub(crate) const RATIO_FLOOR: u64 = 32 << 20;
