//! BTLx export and import of timber parts with their processings, millimetres and degrees.
//!
//! BTLx is the open XML format of design2machine for the exchange between timber CAD programs
//! and machines. This crate writes our timbers with their processings so that another program can
//! take them over as real beams with joints, not as dumb solids. It is a file for exchange: feeds,
//! tools and nesting are out of scope. The rules we follow are in `docs/specs/btlx.md`.
//!
//! # What the session fills in
//!
//! [`export_btlx`] takes the model and the parts (`Model::part` for each element). The model is
//! needed for the joints a part's cuts come from: a tenon is written as a tenon, not as the cuts
//! beside it. Every cut that has a BTLx processing is written with exact, editable parameters;
//! what has none is left out and named in the returned notes, in German and English, each kind once
//! with its count and the names of the parts. Programmatic calls open no dialog.
//!
//! [`Positions`] has the part numbers and which parts are the same workpiece. The lists decide both,
//! so that the file has the positions of the production list.
//!
//! [`finished`] makes a part as long as the finished timber is. The lists have that length, so the file has to have it too: hand
//! over all timbers like that whose solid is known.
//!
//! [`read_btlx`] goes the other way: the parts of a file, each with the wood that its processings take away.

mod along;
mod bounds;
mod boxes;
mod cuts;
mod drill;
mod error;
mod export;
mod finished;
mod guid;
mod jack;
mod left;
mod nails;
mod pocket;
mod processing;
mod read;
mod reason;
mod scarf;
mod side;
mod step;
mod tenon;
mod wedge;
mod xml;

pub use error::{BtlxError, Result};
pub use export::{BTLX_VERSION, BtlxProject, Equal, MAX_PARTS, Note, Positions, export_btlx};
pub use finished::finished;
pub use nails::{NailKind, NailRow};
pub use read::{BtlxImport, Gone, ReadError, ReadPart, Unread, read_btlx};
