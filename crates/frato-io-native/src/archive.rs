//! The zip container.

use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::error::{Error, Result};
use crate::limits::{Limits, RATIO_FLOOR};
use crate::names::Collector;

pub const MODEL: &str = "model.json";

fn le_u16(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(slice.try_into().ok()?))
}

fn le_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(slice.try_into().ok()?))
}

fn le_u64(bytes: &[u8], at: usize) -> Option<u64> {
    let slice = bytes.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(slice.try_into().ok()?))
}

/// Reads the declared entry count from the end of the archive, before any allocation by the
/// zip reader. `None` if no end record is found (the reader then reports the damage).
fn declared_entries<R: Read + Seek>(reader: &mut R, length: u64) -> std::io::Result<Option<u64>> {
    const EOCD: u32 = 0x0605_4b50;
    const LOCATOR: u32 = 0x0706_4b50;
    const EOCD64: u32 = 0x0606_4b50;
    let tail_len = length.min(65_557 + 22);
    reader.seek(SeekFrom::Start(length - tail_len))?;
    let mut tail = Vec::new();
    reader.by_ref().take(tail_len).read_to_end(&mut tail)?;
    let Some(position) = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&i| le_u32(&tail, i) == Some(EOCD))
    else {
        return Ok(None);
    };
    let count = u64::from(le_u16(&tail, position + 10).unwrap_or(0));
    if count != 0xFFFF {
        return Ok(Some(count));
    }
    let Some(locator) = position.checked_sub(20) else {
        return Ok(Some(count));
    };
    if le_u32(&tail, locator) != Some(LOCATOR) {
        return Ok(Some(count));
    }
    let Some(offset) = le_u64(&tail, locator + 8) else {
        return Ok(Some(count));
    };
    if offset >= length {
        return Ok(Some(count));
    }
    reader.seek(SeekFrom::Start(offset))?;
    let mut record = Vec::new();
    reader.by_ref().take(56).read_to_end(&mut record)?;
    if le_u32(&record, 0) != Some(EOCD64) {
        return Ok(Some(count));
    }
    Ok(le_u64(&record, 32).or(Some(count)))
}

/// Reads every entry of an archive of `length` bytes. Returns `model.json` and all other files.
pub(crate) fn read<R: Read + Seek>(
    mut reader: R,
    length: u64,
    limits: &Limits,
) -> Result<Collector> {
    if length > limits.max_archive_bytes {
        return Err(Error::limit(
            format!(
                "The archive is larger than {} bytes",
                limits.max_archive_bytes
            ),
            format!(
                "Das Archiv ist größer als {} Bytes",
                limits.max_archive_bytes
            ),
        ));
    }
    let declared = declared_entries(&mut reader, length).map_err(|_| Error::damaged())?;
    if let Some(count) = declared
        && count > limits.max_entries as u64
    {
        return Err(Error::limit(
            format!(
                "The archive declares {count} entries; the limit is {}",
                limits.max_entries
            ),
            format!(
                "Das Archiv gibt {count} Einträge an; erlaubt sind {}",
                limits.max_entries
            ),
        ));
    }
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|_| Error::damaged())?;
    catch_unwind(AssertUnwindSafe(|| {
        read_entries(reader, length, limits, declared)
    }))
    .unwrap_or_else(|_| Err(Error::damaged()))
}

fn read_entries<R: Read + Seek>(
    reader: R,
    length: u64,
    limits: &Limits,
    declared: Option<u64>,
) -> Result<Collector> {
    let mut archive = ZipArchive::new(reader).map_err(|_| Error::damaged())?;
    let count = archive.len();
    // The reader merges entries with the same name; fewer entries than declared means duplicates.
    if declared.is_some_and(|d| d != count as u64) {
        return Err(Error::name(
            "(central directory)",
            "duplicate or inconsistent entries",
            "doppelte oder widersprüchliche Einträge",
        ));
    }
    if count > limits.max_entries {
        return Err(Error::limit(
            format!("The archive has more than {} entries", limits.max_entries),
            format!("Das Archiv hat mehr als {} Einträge", limits.max_entries),
        ));
    }
    // Against the length of the archive, not against what its entries say of themselves.
    let mut collector = Collector::new(Limits {
        max_model_bytes: limits.model_bytes_in(length),
        ..*limits
    });
    // First pass: names and declared sizes only. Nothing is decompressed yet.
    let mut plan: Vec<(usize, String, u64)> = Vec::new();
    for index in 0..count {
        let entry = archive.by_index_raw(index).map_err(|_| Error::damaged())?;
        let raw_name = entry.name().map_err(|_| Error::damaged())?.into_owned();
        let is_dir = entry.is_dir() || raw_name.ends_with('/');
        let name = raw_name.strip_suffix('/').unwrap_or(&raw_name).to_owned();
        collector.register(&name)?;
        if is_dir {
            continue;
        }
        if entry.encrypted() {
            return Err(Error::invalid(
                format!("Entry '{name}' is encrypted, which is not supported"),
                format!("Der Eintrag „{name}“ ist verschlüsselt; das wird nicht unterstützt"),
            ));
        }
        let size = entry.size();
        collector.reserve(&name, size)?;
        if collector.total() > RATIO_FLOOR.max(length.saturating_mul(limits.max_ratio)) {
            return Err(Error::limit(
                format!("The content is compressed more than {}:1", limits.max_ratio),
                format!(
                    "Der Inhalt ist stärker als {}:1 komprimiert",
                    limits.max_ratio
                ),
            ));
        }
        plan.push((index, name, size));
    }
    // Second pass: decompress, never reading more than declared.
    for (index, name, size) in plan {
        let entry = archive.by_index(index).map_err(|_| Error::damaged())?;
        let mut data = Vec::new();
        entry
            .take(size.saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|_| Error::damaged())?;
        if data.len() as u64 != size {
            return Err(Error::damaged());
        }
        collector.insert(name, data);
    }
    crate::names::check_conflicts(collector.files.keys().map(String::as_str))?;
    Ok(collector)
}

/// Writes a deterministic archive: `model.json` first, then the other entries by name.
pub(crate) fn write<'a>(
    model: &[u8],
    extras: impl IntoIterator<Item = (&'a String, &'a Vec<u8>)>,
) -> Result<Vec<u8>> {
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .compression_level(Some(6))
        .last_modified_time(DateTime::default())
        .unix_permissions(0o644)
        .large_file(false);
    let write_error = |error: &dyn std::fmt::Display| {
        Error::new(
            crate::error::ErrorKind::Serialize,
            frato_command::Message::new(
                format!("The archive could not be written: {error}"),
                format!("Das Archiv konnte nicht geschrieben werden: {error}"),
            ),
        )
    };
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(MODEL, options)
        .map_err(|e| write_error(&e))?;
    zip.write_all(model).map_err(|e| write_error(&e))?;
    for (name, data) in extras {
        zip.start_file(name.as_str(), options)
            .map_err(|e| write_error(&e))?;
        zip.write_all(data).map_err(|e| write_error(&e))?;
    }
    let cursor = zip.finish().map_err(|e| write_error(&e))?;
    Ok(cursor.into_inner())
}
