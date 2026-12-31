//! Reads cadwork 2D plans (`.2d`) into the same [`Drawing`] as DXF plans, in millimetres.
//!
//! The reader is written from the study of data files only; what is known of the format, from how
//! many files, and what is still open stands in `docs/specs/cadwork-2d-file.md`. It reads the
//! file versions 40, 42 and 43 of the older programs and 29, 30 and 33 of the newer ones, and
//! tries others.
//!
//! # Use
//!
//! ```no_run
//! use frato_io_cadwork2d::{Options, read_plan_file};
//! # fn main() -> Result<(), frato_io_cadwork2d::PlanError> {
//! let plan = read_plan_file(std::path::Path::new("plan.2d"), &Options::default())?;
//! for note in &plan.drawing.notes {
//!     println!("{}", note.de);
//! }
//! for (view, layer) in plan.views.iter().zip(&plan.drawing.layers) {
//!     println!("{}: {} elements", view.title(), layer.count);
//! }
//! # Ok(()) }
//! ```
//!
//! A plan holds several views, each with its own scale, that lie side by side on the paper. Every
//! view is a layer here and has its true size, so views can lie over each other: show one layer at
//! a time. The views of each scale are moved to an origin of their own: a coordinate plus the offset
//! of its layer, times [`View::scale`], is the place on the paper.

mod color;
mod error;
mod file;
mod left_out;
mod plan;
mod record;
mod shapes;
mod stream;
mod tables;
mod text;

use std::borrow::Cow;
use std::path::Path;

pub use error::{Limit, PlanError, Result};
pub use frato_io_dxf::{Drawing, Note, OriginChoice};
pub use record::{Record, records};
pub use stream::{Section, sections};

/// Bounds for reading. A file beyond them is refused, only a long text is cut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Size of the file in bytes, and of the drawing in it when unpacked.
    pub max_bytes: u64,
    pub max_records: usize,
    /// Lines, texts and dimensions together.
    pub max_elements: usize,
    /// Length of one text in characters.
    pub max_text: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: 512 * 1024 * 1024,
            max_records: 10_000_000,
            max_elements: 4_000_000,
            max_text: 4096,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub limits: Limits,
    pub origin: OriginChoice,
}

/// A view of the plan, such as a floor plan or a section, or the sheet with its title block.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// The number the file gives it.
    pub number: i32,
    pub name: String,
    /// Paper over reality: 0.02 for 1:50. `None` if the file does not say.
    pub scale: Option<f64>,
}

impl View {
    /// Name and scale, such as `Schnitt 1:50`; the name of the layer.
    pub fn title(&self) -> String {
        let name = if self.name.is_empty() {
            self.number.to_string()
        } else {
            self.name.clone()
        };
        let ratio = |value: f64| {
            let text = format!("{value:.2}");
            let short = text.trim_end_matches('0').trim_end_matches('.');
            short.to_owned()
        };
        match self.scale {
            Some(scale) if scale <= 1.0 => format!("{name} 1:{}", ratio(1.0 / scale)),
            Some(scale) => format!("{name} {}:1", ratio(scale)),
            None => name,
        }
    }
}

/// A plan as read from a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// One layer for each view that has elements, in true size.
    pub drawing: Drawing,
    /// The view of each layer, by the same index.
    pub views: Vec<View>,
    /// The small picture of the whole sheet that the file carries, a PNG file.
    pub preview: Option<Vec<u8>>,
}

/// Reads a plan from disk. The size is checked before the file is read into memory.
pub fn read_plan_file(path: &Path, options: &Options) -> Result<Plan> {
    if std::fs::metadata(path)?.len() > options.limits.max_bytes {
        return Err(PlanError::Limit(Limit::Bytes));
    }
    read_plan(&std::fs::read(path)?, options)
}

/// Reads a plan. A broken single element is left out and counted in the notes of the drawing; a
/// file that is not a cadwork plan, is damaged as a whole or exceeds [`Limits`] is an error.
pub fn read_plan(bytes: &[u8], options: &Options) -> Result<Plan> {
    let file = file::open(bytes, &options.limits)?;
    if stream::is_stream(&file.drawing) {
        return stream::read(&file.drawing, options, file.preview);
    }
    let records = records(&file.drawing, options.limits.max_records)?;
    let tables = tables::Tables::read(&records, &options.limits)?;
    let preview = file.preview.or(tables.preview.map(<[u8]>::to_vec));
    Ok(tables.build(options, preview))
}

/// The drawing in a file, unpacked where it is packed: [`records`] in the older form, [`sections`]
/// in the newer one. For tools that look into files.
pub fn drawing_data<'a>(bytes: &'a [u8], limits: &Limits) -> Result<Cow<'a, [u8]>> {
    file::open(bytes, limits).map(|file| file.drawing)
}
