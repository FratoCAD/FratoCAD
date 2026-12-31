//! Shows how a cadwork 2D file is built, to find out what its parts mean.
//!
//! ```text
//! dump_2d file.2d                      the sections with their sizes
//! dump_2d file.2d FROM [COUNT]         older form: single records by number, as whole and
//!                                      floating point numbers
//! dump_2d file.2d NAME [FROM [COUNT]]  newer form: a section by its name, the numbers at each of
//!                                      COUNT bytes from the byte FROM
//! ```
//!
//! Records with letters are shown by their length only: they hold names of clients, paths and the
//! licence of the program. Do not copy such texts into the repository.

use std::error::Error;
use std::io::{self, Write};

use frato_io_cadwork2d::{Limits, Record, drawing_data, records, sections};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1).peekable();
    let path = arguments
        .next()
        .ok_or("usage: dump_2d file.2d [NAME] [FROM [COUNT]]")?;
    let name = arguments.next_if(|a| a.parse::<usize>().is_err());
    let from = arguments.next().map(|n| n.parse::<usize>()).transpose()?;
    let count = arguments.next().map(|n| n.parse::<usize>()).transpose()?;
    let bytes = std::fs::read(path)?;
    let bytes = drawing_data(&bytes, &Limits::default())?;
    let mut out = io::stdout().lock();

    if let Ok(sections) = sections(&bytes) {
        for section in &sections {
            let first = section.data.first_chunk().map(|&b| i32::from_le_bytes(b));
            match &name {
                None => writeln!(
                    out,
                    "{:24} from byte {:9}: {:9} bytes, first number {first:?}",
                    section.name,
                    section.offset,
                    section.data.len()
                )?,
                Some(name) if *name == section.name => {
                    let from = from.unwrap_or(0);
                    let places = section.data.windows(8).enumerate().skip(from);
                    for (at, place) in places.take(count.unwrap_or(64)) {
                        writeln!(out, "{at:9}  {}", numbers(place))?;
                    }
                }
                Some(_) => {}
            }
        }
        return Ok(());
    }

    let records = records(&bytes, Limits::default().max_records)?;
    if let Some(from) = from {
        let chosen = records.iter().enumerate().skip(from);
        for (number, record) in chosen.take(count.unwrap_or(1)) {
            writeln!(out, "{number:7} {:9}  {}", record.offset, value(record))?;
        }
        return Ok(());
    }

    writeln!(out, "{} bytes, {} records", bytes.len(), records.len())?;
    let mut name = "(head)";
    let mut first = 0;
    for (number, record) in records.iter().enumerate() {
        if let Some(marker) = record.marker() {
            section(&mut out, name, first, records.get(first..number))?;
            (name, first) = (marker, number + 1);
        }
    }
    section(&mut out, name, first, records.get(first..))?;
    Ok(())
}

/// What the bytes are as a number of 4 and as one of 8 bytes, the low byte first.
fn numbers(place: &[u8]) -> String {
    let whole = place.first_chunk().map(|&b| i32::from_le_bytes(b));
    let real = place.first_chunk().map(|&b| f64::from_le_bytes(b));
    format!("{} or {:e}", whole.unwrap_or(0), real.unwrap_or(0.0))
}

fn section(
    out: &mut impl Write,
    name: &str,
    first: usize,
    records: Option<&[Record<'_>]>,
) -> io::Result<()> {
    let records = records.unwrap_or_default();
    let sizes: Vec<usize> = records.iter().map(|r| r.data.len()).take(12).collect();
    let bytes: usize = records.iter().map(|r| r.data.len()).sum();
    writeln!(
        out,
        "{name:10} from record {first:6}: {:6} records, {bytes:9} bytes, sizes {sizes:?}",
        records.len()
    )
}

/// The record as the numbers it may be.
fn value(record: &Record<'_>) -> String {
    let data = record.data;
    if let Ok(two) = data.try_into() {
        format!("2 bytes: {}", i16::from_be_bytes(two))
    } else if let Ok(four) = data.try_into() {
        let (whole, real) = (i32::from_be_bytes(four), f32::from_be_bytes(four));
        format!("4 bytes: {whole} or {real:e}")
    } else if let Ok(eight) = data.try_into() {
        format!("8 bytes: {:e}", f64::from_be_bytes(eight))
    } else {
        format!("{} bytes", data.len())
    }
}
