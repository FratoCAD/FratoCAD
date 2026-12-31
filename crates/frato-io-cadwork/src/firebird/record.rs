//! Data pages, record headers, fragments and the run-length code.

use super::bytes::{i32_at, u16_at, u32_at};
use super::{Database, DatabaseError, PAGE_DATA, Result, Row, SLOTS_AT, Table};

const DELETED: u16 = 1;
/// An older version of a row, reached only through the newer one.
const OLD_VERSION: u16 = 2;
/// The continuation of a record that began on another page.
const FRAGMENT: u16 = 4;
/// The record goes on in a fragment.
pub(super) const INCOMPLETE: u16 = 8;
pub(super) const BLOB: u16 = 16;

/// Record data starts here, or behind the reference to the next fragment.
const DATA_AT: usize = 13;
const DATA_AT_INCOMPLETE: usize = 22;

/// The bytes of one slot of a data page; `None` for an empty or impossible slot.
pub(super) fn slot(page: &[u8], line: usize) -> Option<&[u8]> {
    if line >= usize::from(u16_at(page, 22)?) {
        return None;
    }
    let at = SLOTS_AT + line * 4;
    let start = usize::from(u16_at(page, at)?);
    let length = usize::from(u16_at(page, at + 2)?);
    if start == 0 || length == 0 {
        return None;
    }
    page.get(start..start + length)
}

/// Undoes the run-length code: a count above zero is followed by that many plain bytes, a count
/// below zero by one byte to repeat. Zero counts are padding. `None` if the result is not exactly
/// `length` bytes long or the code ends in the middle.
pub(super) fn unpack(packed: &[u8], length: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(length);
    let mut rest = packed;
    while let Some((&count, tail)) = rest.split_first() {
        let count = count.cast_signed();
        let run = usize::from(count.unsigned_abs());
        if out.len() + run > length {
            return None;
        }
        if count >= 0 {
            let (plain, tail) = tail.split_at_checked(run)?;
            out.extend_from_slice(plain);
            rest = tail;
        } else {
            let (&byte, tail) = tail.split_first()?;
            out.resize(out.len() + run, byte);
            rest = tail;
        }
    }
    (out.len() == length).then_some(out)
}

/// Iterator over the current rows of a table.
#[derive(Debug)]
pub struct Rows<'d, 'a> {
    db: &'d Database<'a>,
    table: &'d Table,
    /// Look the writing transaction up, and refuse rows of an unfinished one.
    check_transaction: bool,
    page: Option<&'a [u8]>,
    position: usize,
    line: usize,
}

impl<'d, 'a> Rows<'d, 'a> {
    pub(super) fn new(db: &'d Database<'a>, table: &'d Table, check_transaction: bool) -> Self {
        Self {
            db,
            table,
            check_transaction,
            page: None,
            position: 0,
            line: 0,
        }
    }

    fn row(&self, record: &'a [u8]) -> Result<Row<'d>> {
        let number = self.position as u64 * self.db.records_per_page() as u64 + self.line as u64;
        let bad = |what| DatabaseError::Record {
            record: number,
            what,
        };
        let (Some(transaction), Some(flags), Some(&format)) =
            (i32_at(record, 0), u16_at(record, 10), record.get(12))
        else {
            return Err(bad("has no header"));
        };
        if self.check_transaction && !self.db.is_committed(transaction) {
            return Err(DatabaseError::Uncommitted { record: number });
        }
        let format = self
            .table
            .formats
            .get(&u16::from(format))
            .ok_or_else(|| bad("has an unknown format"))?;
        self.db.pay(format.length)?;
        let data = if flags & INCOMPLETE == 0 {
            unpack(record.get(DATA_AT..).unwrap_or_default(), format.length)
        } else {
            unpack(&self.joined(record, number)?, format.length)
        };
        let data = data.ok_or_else(|| bad("does not unpack to its format"))?;
        Ok(Row::new(self.table, format, data))
    }

    /// The packed data of a record that is spread over several pages.
    fn joined(&self, record: &'a [u8], number: u64) -> Result<Vec<u8>> {
        let lost = || DatabaseError::Record {
            record: number,
            what: "has lost a fragment",
        };
        let mut packed = Vec::new();
        let mut piece = record;
        for _ in 0..self.db.limits.max_fragments {
            let complete = u16_at(piece, 10).ok_or_else(lost)? & INCOMPLETE == 0;
            let start = if complete {
                DATA_AT
            } else {
                DATA_AT_INCOMPLETE
            };
            packed.extend_from_slice(piece.get(start..).ok_or_else(lost)?);
            if complete {
                return Ok(packed);
            }
            let page = self
                .db
                .page(u32_at(piece, 16).ok_or_else(lost)?, PAGE_DATA)?;
            let line = usize::from(u16_at(piece, 20).ok_or_else(lost)?);
            piece = slot(page, line)
                .filter(|_| u16_at(page, 20) == Some(self.table.id))
                .filter(|next| u16_at(next, 10).is_some_and(|flags| flags & FRAGMENT != 0))
                .ok_or_else(lost)?;
        }
        Err(DatabaseError::Limit("fragments of one record"))
    }
}

impl<'d> Iterator for Rows<'d, '_> {
    type Item = Result<Row<'d>>;

    fn next(&mut self) -> Option<Self::Item> {
        let positions = self.table.pointer_pages.len() * self.db.pointers_per_page();
        while self.position < positions {
            let page = match self.page {
                Some(page) => page,
                None => match self.db.data_page(self.table, self.position) {
                    Ok(Some(page)) => page,
                    Ok(None) => {
                        self.position += 1;
                        continue;
                    }
                    Err(error) => {
                        self.position += 1;
                        return Some(Err(error));
                    }
                },
            };
            self.page = Some(page);
            let lines = usize::from(u16_at(page, 22).unwrap_or(0)).min(self.db.records_per_page());
            while self.line < lines {
                let item = slot(page, self.line)
                    .filter(|record| {
                        let flags = u16_at(record, 10).unwrap_or(0);
                        flags & (DELETED | OLD_VERSION | FRAGMENT | BLOB) == 0
                    })
                    .map(|record| self.row(record));
                self.line += 1;
                if item.is_some() {
                    return item;
                }
            }
            self.page = None;
            self.line = 0;
            self.position += 1;
        }
        None
    }
}
