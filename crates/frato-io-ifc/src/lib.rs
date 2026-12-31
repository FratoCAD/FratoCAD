//! IFC export and import of timber elements (IFC4 out; IFC4 and IFC2x3 in), millimetres.
//!
//! Like `frato-lists`, the crate takes its own plain rows and knows neither the timber model, the
//! session nor the geometry kernel; it uses `frato-geom` for [`Frame`](frato_geom::Frame),
//! [`Mesh`](frato_geom::Mesh) and [`Region`](frato_geom::Region). The Part 21 text is read by a
//! small reader of our own with hard [`Limits`] (see `docs/dependencies.md` for why not
//! `step-p21`); what is written and read is described in `docs/specs/file-interop.md`.
//!
//! # What the session fills in for `file.export_ifc`
//!
//! One [`ExportElement`] per timber element:
//!
//! - `id`: the element id (at most `i64::MAX`); with [`ExportSettings::document_id`] it fixes
//!   every GlobalId, so a second export carries the same ids.
//! - `frame`: the element's world frame. Local X runs along the length, Y is the width, Z the
//!   height (the convention of `frato-lists`).
//! - `section` and `length`: the blank. It spans local X from 0 to `length`. A rectangle or
//!   circle has its corner (the corner of its bounding box) at the local origin; an outline is
//!   given as (Y, Z) points exactly where they are. A panel is a `Rect` with the extent across
//!   the length as `width` and the thickness as `height`.
//! - `body`: [`Body::Blank`] for an uncut part, or [`Body::Mesh`] with the triangles of the cut
//!   part **in the local frame** (convert the kernel's world mesh with `Frame::point_to_local`).
//! - `source`: the program that made a shape that is no blank with cuts. Such an element comes back
//!   with its shape ([`ImportedElement::shape`]) and not as a blank.
//! - `class`: [`ElementClass::Plate`] for plates, otherwise `Bar`; the exporter chooses beam,
//!   column or member from the direction of local X.
//! - `entity`: the IFC class to write (beam, column, member, plate, covering), or `None` for the
//!   rule above.
//! - `name`, `group`, `subgroup`, `material`, `comment`, `part_number`, `attributes`, and the
//!   exact `net_volume` from the kernel when known.
//!
//! and one [`ExportWhole`] for each thing that is made of elements, such as a stair with its flights, whose
//! place in their list the elements give as `whole`.
//!
//! One [`ExportHardware`] per fastener or steel plate: its place, its bodies along Z and the elements
//! it goes through. It becomes an `IfcMechanicalFastener` or an `IfcDiscreteAccessory`, so that no
//! reader takes it for a timber, and `IfcRelConnectsWithRealizingElements` says what it holds together.
//!
//! The command writes to any `impl Write` through [`export_ifc`] and reads through
//! [`import_ifc`]; the rows it gets back are [`ImportedElement`] in the same frame convention,
//! with [`Import::notes`] to show to the user. Programmatic calls open no dialog.
//!
//! What a file says about the building comes along: storeys, wholes such as a wall with its studs
//! ([`Whole`]), what each element is for ([`Purpose`]) and where the house lies ([`Location`]).
//!
//! Openings, notches and unions of a file are worked out by the geometry kernel, which this crate
//! does not know: the caller lends it as a function, see [`Carve`].

mod advanced;
mod colours;
mod curve;
mod element;
mod error;
mod export;
mod faces;
mod geometry;
mod hardware;
mod holes;
mod import;
mod limits;
mod location;
mod model;
mod notes;
mod p21;
mod plain;
mod profile;
mod quantities;
mod recognise;
mod round;
mod shape;
mod solid;
mod structure;
mod text;

pub use error::{IfcError, Result};
pub use export::{ExportSettings, ONLY_STOREY, PSET_ATTRIBUTES, PSET_OWN, export_ifc};
pub use holes::wood_along;
pub use import::{Import, import_ifc, import_ifc_bytes};
pub use limits::Limits;
pub use model::{
    Attribute, AttributeValue, Body, Bore, Drill, ElementClass, ExportElement, ExportHardware,
    ExportKind, ExportWhole, Extrusion, Fastening, HardwareKind, IfcClass, ImportedElement,
    ImportedKind, Layer, Location, MapPlace, Outline, Purpose, Role, Section, Sliding, StairKind,
    Storey, WallCourses, WallOpening, Whole,
};
pub use notes::Gaps;
pub use solid::{Carve, Carved};

/// The axes in which the box around a body is smallest. X runs along its longest edge, or along what it is round about.
pub fn smallest_box(body: &frato_geom::Brep) -> Option<frato_geom::Frame> {
    recognise::lying(body)
}

/// The normals of the flat faces with their areas, the largest first.
pub fn flat_faces(body: &frato_geom::Brep) -> Vec<(frato_geom::DVec3, f64)> {
    shape::largest_faces(body)
}

/// The directions of the straight edges, that of the longest one first, each once and at most 512 of them.
pub fn straight_edges(body: &frato_geom::Brep) -> Vec<frato_geom::DVec3> {
    shape::directions(body, 512)
}

/// The round holes of a body of flat faces, in its own coordinates, and the body without them. Their sides may be as
/// uneven as older versions of FratoCAD made them. `None` if none is
/// found, or if one of them would not be the same as a drilling.
pub fn round_holes(body: &frato_geom::Brep) -> Option<(frato_geom::Brep, Vec<Drill>)> {
    holes::filled(
        body,
        recognise::MOST_DRILLS,
        &holes::Round::Older(Vec::new()),
    )
}
