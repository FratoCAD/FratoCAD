//! The zip archives that cadwork packs its files into. Archives are hostile input: the number of
//! their entries and what comes out of each one are bounded.

use std::io::{Cursor, Read};

use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{CadworkError, Result};

const MAX_ENTRIES: usize = 100_000;
/// An entry may unpack to this size whatever its packed size, and to a hundred times its packed
/// size beyond that. An empty database of 23 MB packs to a tenth or less.
const FREE_SIZE: u64 = 64 * 1024 * 1024;
const MAX_RATIO: u64 = 100;

pub struct Archive<'a> {
    bytes: &'a [u8],
    zip: ZipArchive<Cursor<&'a [u8]>>,
}

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| CadworkError::NotAnArchive)?;
        if zip.len() > MAX_ENTRIES {
            return Err(CadworkError::TooLarge("the list of entries"));
        }
        Ok(Self { bytes, zip })
    }

    /// Unpacks the entry with this name, `None` if there is none. An entry with more than `limit`
    /// bytes is an error, and so is one that cannot be unpacked: [`CadworkError::Locked`] if it was
    /// made unreadable on purpose, else [`CadworkError::BrokenEntry`].
    pub fn entry(&mut self, name: &'static str, limit: u64) -> Result<Option<Vec<u8>>> {
        let file = match self.zip.by_name(name) {
            Ok(file) => file,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(_) => return Err(CadworkError::BrokenEntry(name)),
        };
        let unreadable = if is_renamed(self.bytes, file.header_start(), name) {
            CadworkError::Locked
        } else {
            CadworkError::BrokenEntry(name)
        };
        let packed = file.compressed_size();
        let limit = limit.min(FREE_SIZE.saturating_add(packed.saturating_mul(MAX_RATIO)));
        let mut out = Vec::new();
        // The size in the archive is a claim, so what counts is what really comes out.
        file.take(limit.saturating_add(1))
            .read_to_end(&mut out)
            .map_err(|_| unreadable)?;
        if out.len() as u64 > limit {
            return Err(CadworkError::TooLarge(name));
        }
        Ok(Some(out))
    }
}

/// Whether an entry has another name in front of its content than in the list of the archive.
fn is_renamed(bytes: &[u8], header: u64, name: &str) -> bool {
    /// Length of the header that the name follows.
    const HEADER: usize = 30;
    usize::try_from(header)
        .ok()
        .and_then(|start| bytes.get(start..)?.get(HEADER..)?.get(..name.len()))
        .is_some_and(|found| found != name.as_bytes())
}
