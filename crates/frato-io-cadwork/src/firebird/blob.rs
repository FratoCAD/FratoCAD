//! Blobs: the data directly in the slot (level 0), on pages listed there (level 1), or on pages
//! listed on further pages (level 2).

use super::bytes::{u8_at, u16_at, u32_at};
use super::record::{BLOB, INCOMPLETE, slot};
use super::value::decode_text;
use super::{BlobId, Database, DatabaseError, PAGE_BLOB, Result, Row, Table, Value, index_at};

/// The blob is one stream. Without this flag it is a list of segments, each with its length.
const STREAM: u16 = 32;
/// First byte behind the header of a blob, and of a blob page.
const DATA_AT: usize = 28;

impl Database<'_> {
    /// The content of a blob column; `None` if the column is empty or holds no blob.
    pub fn blob(&self, row: &Row<'_>, column: &str) -> Result<Option<Vec<u8>>> {
        match row.value(column) {
            Value::Blob(id) => self.read_blob(row.table, id).map(Some),
            _ => Ok(None),
        }
    }

    /// Like [`Self::blob`], decoded with the character set of the column.
    pub fn blob_text(&self, row: &Row<'_>, column: &str) -> Result<Option<String>> {
        let Value::Blob(id) = row.value(column) else {
            return Ok(None);
        };
        let bytes = self.read_blob(row.table, id)?;
        Ok(Some(decode_text(id.charset, &bytes).unwrap_or_else(|| {
            String::from_utf8_lossy(&bytes).into_owned()
        })))
    }

    fn read_blob(&self, table: &Table, id: BlobId) -> Result<Vec<u8>> {
        let bad = |what| DatabaseError::Record {
            record: id.record,
            what,
        };
        let missing = || bad("is not a blob of this table");
        if id.table != table.id {
            return Err(missing());
        }
        let per_page = self.records_per_page() as u64;
        let position = usize::try_from(id.record / per_page).map_err(|_| missing())?;
        let line = usize::try_from(id.record % per_page).map_err(|_| missing())?;
        let head = self
            .data_page(table, position)?
            .and_then(|page| slot(page, line))
            .ok_or_else(missing)?;
        let (Some(lead), Some(flags), Some(level), Some(length), Some(data)) = (
            u32_at(head, 0),
            u16_at(head, 10),
            u8_at(head, 12),
            index_at(head, 20),
            head.get(DATA_AT..),
        ) else {
            return Err(missing());
        };
        if flags & (BLOB | INCOMPLETE) != BLOB {
            return Err(missing());
        }
        // A blob uses each of its pages once, so it cannot be longer than the file.
        if length > self.bytes.len() {
            return Err(bad("has an impossible length"));
        }
        self.pay(length)?;
        let mut stored = Vec::new();
        match level {
            0 => stored.extend_from_slice(data),
            1 => self.blob_pages(lead, &numbers(data), 0, &mut stored)?,
            2 => {
                let mut sequence = 0;
                for number in numbers(data) {
                    let (_, list) = self.blob_page(number)?;
                    let list = numbers(list);
                    if list.is_empty() {
                        return Err(bad("has an empty page list"));
                    }
                    self.blob_pages(lead, &list, sequence, &mut stored)?;
                    sequence += list.len();
                }
            }
            _ => return Err(bad("has an unknown blob level")),
        }
        let content = if flags & STREAM == 0 {
            join_segments(&stored)
        } else {
            Some(stored)
        };
        content
            .filter(|content| content.len() == length)
            .ok_or_else(|| bad("has a length that does not fit its content"))
    }

    /// Appends the content of data pages. Each names the first page of its blob (`lead`) and its
    /// own place in the blob, counted from `first` in this list.
    fn blob_pages(&self, lead: u32, pages: &[u32], first: usize, out: &mut Vec<u8>) -> Result<()> {
        for (sequence, &number) in (first..).zip(pages) {
            let (page, content) = self.blob_page(number)?;
            if u32_at(page, 16) != Some(lead) || index_at(page, 20) != Some(sequence) {
                return Err(DatabaseError::Page {
                    page: number,
                    what: "is not the next page of its blob",
                });
            }
            out.extend_from_slice(content);
        }
        Ok(())
    }

    /// The whole page and its content.
    fn blob_page(&self, number: u32) -> Result<(&[u8], &[u8])> {
        let page = self.page(number, PAGE_BLOB)?;
        u16_at(page, 24)
            .and_then(|length| page.get(DATA_AT..DATA_AT + usize::from(length)))
            .map(|content| (page, content))
            .ok_or(DatabaseError::Page {
                page: number,
                what: "is not a blob page",
            })
    }
}

/// A list of page numbers. The slot can be longer than the list; what is unused is zero.
fn numbers(data: &[u8]) -> Vec<u32> {
    data.as_chunks()
        .0
        .iter()
        .map(|&word| u32::from_le_bytes(word))
        .take_while(|&number| number != 0)
        .collect()
}

/// Joins segments that each start with their length.
fn join_segments(stored: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(stored.len());
    let mut rest = stored;
    while !rest.is_empty() {
        let length = usize::from(u16_at(rest, 0)?);
        let (segment, tail) = rest.get(2..)?.split_at_checked(length)?;
        out.extend_from_slice(segment);
        rest = tail;
    }
    Some(out)
}
