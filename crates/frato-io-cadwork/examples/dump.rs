//! Looks into the database of a cadwork file, to find out what its tables mean.
//!
//! ```text
//! dump file.3d                 tables that have rows, with their columns
//! dump file.3d TABLE [ROWS]    the rows of one table
//! dump file.3d elements        the elements as this crate understands them
//! ```
//!
//! The output holds the texts of the file. Do not copy names, paths or product texts from it into
//! the repository. The tables that say who saved the file, when and on which computer are not
//! shown at all.

use std::error::Error;
use std::io::{self, Write};

use frato_io_cadwork::firebird::{Database, Limits, Row, Value};

/// User and computer names, network addresses and working hours.
const PERSONAL: [&str; 2] = ["CW3D_SAVE_HISTORY", "CW_PROJECT_WORKING_TIME"];

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let path = arguments
        .next()
        .ok_or("usage: dump file.3d [TABLE [ROWS] | elements]")?;
    let table = arguments.next();
    let limit = match arguments.next() {
        Some(rows) => rows.parse()?,
        None => usize::MAX,
    };
    let bytes = std::fs::read(path)?;
    let mut out = io::BufWriter::new(io::stdout().lock());

    if table.as_deref() == Some("elements") {
        let file = frato_io_cadwork::read(&bytes)?;
        for element in &file.elements {
            writeln!(out, "{element:?}")?;
        }
        for note in &file.notes {
            writeln!(out, "note: {}", note.en)?;
        }
        writeln!(
            out,
            "{:?}, database {:?}, {} elements, {} materials",
            file.program,
            file.database_version,
            file.elements.len(),
            file.materials.len()
        )?;
        return Ok(());
    }

    let content = frato_io_cadwork::database(&bytes)?;
    let database = Database::open(&content, Limits::default())?;
    let Some(name) = table else {
        for table in database.tables() {
            let (good, bad): (Vec<_>, Vec<_>) = database.rows(table).partition(Result::is_ok);
            if good.len() + bad.len() > 0 {
                writeln!(
                    out,
                    "{}: {} rows, {} unreadable\n    {}",
                    table.name,
                    good.len(),
                    bad.len(),
                    table.columns.join(" ")
                )?;
            }
        }
        return Ok(());
    };
    if PERSONAL.contains(&name.as_str()) {
        return Err("this table holds personal data and is not shown".into());
    }
    let table = database.table(&name).ok_or("no such table")?;
    for row in database.rows(table).take(limit) {
        match row {
            Ok(row) => print(&mut out, &database, &row)?,
            Err(error) => writeln!(out, "{error}")?,
        }
    }
    Ok(())
}

/// One line per row; columns without a value are left out.
fn print(out: &mut impl Write, database: &Database<'_>, row: &Row<'_>) -> io::Result<()> {
    for column in row.columns() {
        match row.value(column) {
            Value::Null => {}
            Value::Blob(_) => match database.blob(row, column) {
                Ok(content) => {
                    let size = content.map_or(0, |content| content.len());
                    write!(out, "{column}=<{size} bytes> ")?;
                }
                Err(error) => write!(out, "{column}=<{error}> ")?,
            },
            value => write!(out, "{column}={value:?} ")?,
        }
    }
    writeln!(out)
}
