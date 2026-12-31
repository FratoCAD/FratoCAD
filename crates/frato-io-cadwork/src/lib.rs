//! Opens cadwork 3D files (`.3d`) and catalogues (`.3dc`), read only.
//!
//! [`read`] takes the bytes of a file and returns its elements with their names, materials,
//! numbers, sizes and axes, the project data, and the solids as an untouched binary ACIS stream.
//! The crate does not interpret that stream; [`Element::body`] says which body in it belongs to an
//! element. It knows no other FratoCAD type than the bilingual [`frato_command::Message`].
//!
//! What cannot be told is left empty or given as the stored number, and mentioned in
//! [`CadworkFile::notes`]. The file format is described in `docs/specs/cadwork-file.md`.
//!
//! The file is hostile input: sizes, references and compression are bounded. The parent links of
//! elements are passed on as stored, so whoever follows them must expect loops.

pub mod archive;
mod container;
mod elements;
mod error;
pub mod firebird;
mod model;
mod notes;
mod storey;
#[cfg(test)]
mod testdb;
#[cfg(test)]
mod tests;

use elements::Tables;
use firebird::Row;

pub use error::{CadworkError, Result};
pub use model::{
    Auxiliary, Axis, AxisEnd, Bore, CadworkFile, Counterbore, Drilling, Element, ElementKind,
    EndMeasures, EndShape, EndType, EndTypeUse, Fastener, FastenerKind, FileKind, Frame, Guid,
    Material, OtherAttribute, Parent, Program, Project, ProjectField, Relation, Section,
    SectionShape, UserAttribute, Vector, Visibility,
};

/// Reads a whole `.3d` or `.3dc` file; see [`FileKind`] for what differs.
pub fn read(bytes: &[u8]) -> Result<CadworkFile> {
    let container = container::unpack(bytes)?;
    let mut tables = Tables::new(firebird::Database::open(
        &container.database,
        firebird::Limits::default(),
    )?);

    let mut database_version = None;
    let mut language = None;
    tables.each("CW_SYSTEM", |_, row| {
        database_version = row
            .int("CURRENT_MAIN_VERSION")
            .zip(row.int("CURRENT_SUB_VERSION"));
        language = row.text("CURRENT_LANGUAGE");
    })?;
    tables.set_language(language.as_deref());
    let mut project = Project::default();
    tables.each("CW_PROJECTS", |db, row| {
        project = read_project(row);
        // The second is the name of the column in older versions, which fill it up with blanks.
        let text = |column| db.blob_text(row, column).ok().flatten();
        let description = text("DESCRIPTION_BLOB").or_else(|| text("DESCRIPTION"));
        project.description = description.unwrap_or_default().trim_end().to_owned();
    })?;

    let found = elements::read(&mut tables)?;
    let notes = notes::collect(
        &mut tables,
        &found.elements,
        database_version,
        container.solids.is_some(),
    )?;
    Ok(CadworkFile {
        program: container.program,
        database_version,
        project,
        solids: container.solids,
        elements: found.elements,
        materials: found.materials,
        notes,
    })
}

/// Unpacks only the database of a `.3d` file, to look into it with [`firebird::Database`].
pub fn database(bytes: &[u8]) -> Result<Vec<u8>> {
    Ok(container::unpack(bytes)?.database)
}

fn read_project(row: &Row<'_>) -> Project {
    let text = |column: &str| row.text(column).unwrap_or_default();
    // An unset place is stored as 1000 degrees.
    let degrees = |column, limit: f64| {
        let value: f64 = row.text(column)?.trim().parse().ok()?;
        (value.abs() <= limit).then_some(value)
    };
    Project {
        guid: row.bytes("GUID").and_then(|guid| Guid::from_windows(&guid)),
        name: text("NAME"),
        number: text("NUMBER"),
        part: text("PART"),
        architect: text("ARCHITECT"),
        customer: text("CUSTOMER"),
        designer: text("DESIGNER"),
        deadline: text("DEADLINE"),
        description: String::new(),
        address: text("ADDRESS"),
        postal_code: text("POSTAL_CODE"),
        city: text("CITY"),
        state: text("STATE_NAME"),
        country: text("COUNTRY"),
        elevation: row.real("ELEVATION"),
        location: degrees("LATITUDE", 90.0).zip(degrees("LONGITUDE", 180.0)),
        fields: (1..=10)
            .map(|number| ProjectField {
                title: text(&format!("USERTITLE_{number}")),
                text: text(&format!("USERTEXT_{number}")),
            })
            .filter(|field| !field.title.is_empty() || !field.text.is_empty())
            .collect(),
    }
}
