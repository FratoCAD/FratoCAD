//! The frame of the first form: records with their length before and after the data, all numbers
//! with the high byte first.

use crate::error::{Limit, PlanError, Result};

/// One record of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    /// Where the data begin in the file.
    pub offset: usize,
    pub data: &'a [u8],
}

impl Record<'_> {
    pub(crate) fn int(&self) -> Option<i32> {
        self.data.try_into().ok().map(i32::from_be_bytes)
    }

    pub(crate) fn double(&self) -> Option<f64> {
        self.data.try_into().ok().map(f64::from_be_bytes)
    }

    pub(crate) fn damaged(&self, what: &'static str) -> PlanError {
        PlanError::Damaged {
            offset: self.offset,
            what,
        }
    }

    /// `POINTS` for the record `***** POINTS *****` that opens a section.
    pub fn marker(&self) -> Option<&str> {
        let inner = self.data.strip_prefix(b"***** ")?.strip_suffix(b" *****")?;
        std::str::from_utf8(inner).ok()
    }
}

/// Cuts a file into its records, or says why it is not one of these files.
pub fn records(bytes: &[u8], max_records: usize) -> Result<Vec<Record<'_>>> {
    // The first record is a single whole number, the version.
    let four = 4u32.to_be_bytes();
    if !bytes.starts_with(&four) || bytes.get(8..12) != Some(&four) {
        return Err(PlanError::NotAPlan);
    }
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < bytes.len() {
        if out.len() >= max_records {
            return Err(PlanError::Limit(Limit::Records));
        }
        let damaged = PlanError::Damaged {
            offset: at,
            what: "record length",
        };
        let Some((record, next)) = record_at(bytes, at) else {
            return Err(damaged);
        };
        out.push(record);
        at = next;
    }
    Ok(out)
}

fn record_at(bytes: &[u8], at: usize) -> Option<(Record<'_>, usize)> {
    let start = at.checked_add(4)?;
    let before = bytes.get(at..start)?;
    let length = usize::try_from(u32::from_be_bytes(before.try_into().ok()?)).ok()?;
    let end = start.checked_add(length)?;
    let next = end.checked_add(4)?;
    if bytes.get(end..next)? != before {
        return None;
    }
    let data = bytes.get(start..end)?;
    Some((
        Record {
            offset: start,
            data,
        },
        next,
    ))
}

/// A row of a table, addressed in steps of two bytes as the file does. The tables check the width
/// of their rows once, so a place outside is not reached; it would read as zero.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Row<'a>(pub(crate) &'a [u8]);

impl Row<'_> {
    fn bytes<const N: usize>(self, at: usize) -> [u8; N] {
        let start = at.saturating_mul(2);
        self.0
            .get(start..start.saturating_add(N))
            .and_then(|b| b.try_into().ok())
            .unwrap_or([0; N])
    }

    pub(crate) fn short(self, at: usize) -> i16 {
        i16::from_be_bytes(self.bytes(at))
    }

    pub(crate) fn int(self, at: usize) -> i32 {
        i32::from_be_bytes(self.bytes(at))
    }

    pub(crate) fn real(self, at: usize) -> f32 {
        f32::from_be_bytes(self.bytes(at))
    }

    /// A count or length; negative numbers have no meaning as one.
    pub(crate) fn count(self, at: usize) -> Option<usize> {
        usize::try_from(self.int(at)).ok()
    }
}
