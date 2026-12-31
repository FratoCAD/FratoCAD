//! Reads DXF drawings (floor plans, sections) into plain geometry, in millimetres.
//!
//! The crate knows no session and no window; it depends on `frato-geom` for vectors only. The
//! tokenizer, the entity readers and the block resolution are our own (see `docs/dependencies.md`
//! for why not the `dxf` crate); what is read and what is left out is described in
//! `docs/specs/dxf-import.md`.
//!
//! # Use
//!
//! ```no_run
//! use frato_io_dxf::{Options, read_dxf_file};
//! # fn main() -> Result<(), frato_io_dxf::DxfError> {
//! let drawing = read_dxf_file(std::path::Path::new("plan.dxf"), &Options::default())?;
//! for note in &drawing.notes {
//!     println!("{}", note.de);
//! }
//! let walls = drawing.layer_index("A-WALL").unwrap_or(0);
//! let outlines = drawing.outlines(walls, 1.0, 0.5);
//! println!("{} closed outlines", outlines.closed.len());
//! # Ok(()) }
//! ```
//!
//! Programmatic calls never open a dialog; the caller shows [`Drawing::notes`] and
//! [`Drawing::units`] to the user.

mod assemble;
mod color;
mod curves;
mod encoding;
mod entities;
mod error;
mod limits;
mod model;
mod note;
mod outlines;
mod parse;
mod text;
mod token;
mod units;
mod xform;

use std::path::Path as FsPath;

pub use assemble::PlanParts;
pub use color::Color;
pub use encoding::Encoding;
pub use error::{DxfError, Result};
pub use frato_geom::DVec3;
pub use limits::{Limits, Options, OriginChoice, UnitChoice};
pub use model::{
    Anchor, Arc, Circle, Drawing, Ellipse, Entity, Hatch, Layer, Line, Path, Polyline, Shape,
    SnapKind, SnapPoint, Spline, Text, Vertex,
};
pub use note::Note;
pub use outlines::{Outlines, outlines_from};
pub use units::{Unit, UnitBasis, UnitReport, propose_unit};

use assemble::assemble;
use entities::{Ctx, Layers, Linetypes};
use note::{Skips, Why};
use parse::Instantiator;

/// Reads a DXF file from disk. The size is checked before the file is read into memory.
pub fn read_dxf_file(path: &FsPath, options: &Options) -> Result<Drawing> {
    let len = std::fs::metadata(path)?.len();
    if len > options.limits.max_bytes {
        return Err(DxfError::Limit("file size"));
    }
    let bytes = std::fs::read(path)?;
    read_dxf(&bytes, options)
}

/// Reads ASCII or binary DXF, versions R10 to 2018 (and later files that keep the format).
///
/// A damaged single element is left out and counted in [`Drawing::notes`]; a file that is
/// not DXF, is damaged as a whole or exceeds [`Limits`] is an error. The time is linear in the
/// size of the file.
pub fn read_dxf(bytes: &[u8], options: &Options) -> Result<Drawing> {
    let limits = &options.limits;
    if bytes.len() as u64 > limits.max_bytes {
        return Err(DxfError::Limit("file size"));
    }
    if bytes.starts_with(b"AC1") {
        return Err(DxfError::Dwg);
    }
    let header = parse::read_header(bytes, limits.max_pairs)?;
    let mut notes: Vec<Note> = Vec::new();
    let legacy = match options.encoding {
        Some(e) => e,
        None => match header.codepage.as_deref() {
            None => Encoding::Windows1252,
            Some(name) => Encoding::from_dwg_name(name).unwrap_or_else(|| {
                notes.push(Note::new(
                    format!("The text code page {name} is not supported; umlauts may be wrong."),
                    format!("Die Zeichensatz-Seite {name} wird nicht unterstützt; Umlaute können falsch sein."),
                ));
                Encoding::Windows1252
            }),
        },
    };
    let dec = encoding::Decoder::new(legacy, limits.max_text);
    let mut ctx = Ctx {
        dec: &dec,
        layers: Layers::new(limits.max_layers),
        linetypes: Linetypes::new(),
        skips: Skips::default(),
        limits,
        vertices: 0,
    };
    let parsed = parse::parse(bytes, limits, &mut ctx)?;
    if parsed.truncated {
        notes.push(Note::new(
            "The end of the file is missing, it may have been cut off; the elements that are whole are used.",
            "Das Ende der Datei fehlt, vielleicht wurde sie abgeschnitten; verwendet werden die vollständigen Elemente.",
        ));
    }

    let layer_colors: Vec<Color> = ctx
        .layers
        .list
        .iter()
        .map(|l| match l.color {
            color::ColorSpec::Fixed(c) => c,
            _ => Color::WHITE,
        })
        .collect();
    let layer_lts: Vec<usize> = ctx.layers.list.iter().map(|l| l.linetype).collect();
    let mut skips = std::mem::take(&mut ctx.skips);
    let entities = {
        let mut inst =
            Instantiator::new(&parsed.blocks, layer_colors, layer_lts, limits, &mut skips);
        inst.run(&parsed.model)?;
        inst.out
    };
    drop(parsed);

    let layers: Vec<Layer> = ctx
        .layers
        .list
        .iter()
        .map(|l| Layer {
            name: l.name.clone(),
            color: match l.color {
                color::ColorSpec::Fixed(c) => c,
                _ => Color::WHITE,
            },
            visible: l.visible,
            linetype: l.linetype,
            count: 0,
            offset: DVec3::ZERO,
        })
        .collect();
    skips.add_n(Why::TextCut, "", dec.cut_count());

    let parts = PlanParts {
        layers,
        sheets: Vec::new(),
        linetypes: ctx.linetypes.list.clone(),
        entities,
        declared: header.insunits.and_then(Unit::from_insunits),
        metric: header.measurement.map(|m| m == 1),
        version: header.version,
        notes,
    };
    Ok(assemble(parts, skips, options.unit, options.origin))
}
