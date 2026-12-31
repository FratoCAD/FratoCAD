use std::time::Duration;

/// Bounds for reading a file. A file that goes beyond one is refused as a whole, or, for the
/// per-element bounds, the element is left out and mentioned in a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Size of the file in bytes.
    pub max_bytes: u64,
    /// Number of entity instances (`#12=...`).
    pub max_entities: usize,
    /// Number of attribute values in the whole file.
    pub max_values: usize,
    /// Depth of nested lists and of chains of placements, mapped items and booleans within
    /// booleans.
    pub max_nesting: usize,
    /// Length of one string in bytes.
    pub max_string: usize,
    /// Number of elements taken over.
    pub max_elements: usize,
    /// Number of points of one outline of a profile with its holes.
    pub max_points: usize,
    /// Number of pairs of such points in the whole file. Checking an outline takes all its pairs.
    pub max_point_pairs: usize,
    /// Number of solids that one body is put together from, and of the steps that do it: a beam with a
    /// thousand notches takes two thousand.
    pub max_solids: usize,
    /// Number of such solids in the whole file.
    pub max_solids_in_all: usize,
    /// Number of faces of one element that is given by its faces.
    pub max_faces: usize,
    /// Number of such faces in the whole file.
    pub max_faces_in_all: usize,
    /// Number of properties taken over per element.
    pub max_properties: usize,
    /// Bytes of the names and properties that are taken over from the whole file. A small file can
    /// give the same long text to every element. What goes beyond is left out.
    pub max_text: usize,
    /// So long the geometry kernel may work on one file. The elements that are left then come
    /// without the cuts that only the kernel can make. A call that has begun is not broken off.
    /// Round faces of bodies that need no cut are only made in the first quarter of it.
    pub kernel_time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: 256 * 1024 * 1024,
            max_entities: 5_000_000,
            max_values: 30_000_000,
            max_nesting: 32,
            max_string: 1 << 20,
            max_elements: 200_000,
            max_points: 4_000,
            max_point_pairs: 4_000_000_000,
            max_solids: 5_000,
            max_solids_in_all: 2_000_000,
            max_faces: 50_000,
            max_faces_in_all: 3_000_000,
            max_properties: 1000,
            max_text: 1 << 29,
            kernel_time: Duration::from_secs(60),
        }
    }
}
