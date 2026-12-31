//! Builds small Firebird files page by page for the tests, from the description of the pages in
//! `docs/specs/cadwork-file.md` and not from the code of the reader.

use std::collections::BTreeMap;

pub const PAGE: usize = 1024;
/// (1024 - 28) / 17 record numbers belong to one data page of this size.
pub const RECORDS_PER_PAGE: u64 = 58;
/// This transaction never finished; all others did.
pub const UNFINISHED: i32 = 9;

pub const DELETED: u16 = 1;
pub const OLD_VERSION: u16 = 2;
pub const FRAGMENT: u16 = 4;
pub const INCOMPLETE: u16 = 8;
pub const BLOB: u16 = 16;
pub const STREAM: u16 = 32;

#[derive(Clone, Copy)]
pub enum Type {
    Int,
    Real,
    /// UTF-8 text of up to this many bytes.
    Text(u16),
    Guid,
    TextBlob,
    Blob,
}

#[derive(Clone)]
pub enum Cell {
    Null,
    Int(i64),
    Real(f64),
    Text(&'static str),
    Guid([u8; 16]),
    Blob(Vec<u8>),
}

struct Pages {
    pointer: u32,
    data: Vec<u32>,
}

pub struct Image {
    pub pages: Vec<Vec<u8>>,
    tables: BTreeMap<u16, Pages>,
    next_table: u16,
    /// Length of a row of `RDB$RELATIONS`.
    relation: usize,
}

pub fn put(page: &mut [u8], at: usize, bytes: &[u8]) {
    page[at..at + bytes.len()].copy_from_slice(bytes);
}

fn u16_at(page: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes([page[at], page[at + 1]]))
}

/// The run-length code: runs of three and more as (-count, byte), the rest as (count, bytes).
pub fn pack(data: &[u8]) -> Vec<u8> {
    let run = |at: usize| {
        let same = data[at..].iter().take_while(|&&b| b == data[at]).count();
        same.min(127)
    };
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let length = run(at);
        if length >= 3 {
            out.extend([(-(length as i8)) as u8, data[at]]);
            at += length;
        } else {
            let start = at;
            while at < data.len() && at - start < 127 && run(at) < 3 {
                at += 1;
            }
            out.push((at - start) as u8);
            out.extend(&data[start..at]);
        }
    }
    out
}

pub fn record(transaction: i32, flags: u16, format: u8, packed: &[u8]) -> Vec<u8> {
    let mut out = transaction.to_le_bytes().to_vec();
    out.extend([0; 6]); // no older version
    out.extend(flags.to_le_bytes());
    out.push(format);
    out.extend(packed);
    out
}

/// A record or a piece of one that goes on in the slot `line` of `page`.
pub fn incomplete(flags: u16, format: u8, page: u32, line: u16, packed: &[u8]) -> Vec<u8> {
    let mut out = record(1, flags | INCOMPLETE, format, &[0; 3]);
    out.extend(page.to_le_bytes());
    out.extend(line.to_le_bytes());
    out.extend(packed);
    out
}

/// `data` is the content (level 0) or the list of pages (levels 1 and 2).
pub fn blob(flags: u16, level: u8, lead: u32, length: usize, data: &[u8]) -> Vec<u8> {
    let mut out = vec![0; 28];
    put(&mut out, 0, &lead.to_le_bytes());
    put(&mut out, 10, &(BLOB | flags).to_le_bytes());
    out[12] = level;
    put(&mut out, 20, &(length as u32).to_le_bytes());
    out.extend(data);
    out
}

impl Image {
    /// In structure 11.2, as Firebird 2.5 writes it.
    pub fn new() -> Self {
        Self::in_structure(2, 450)
    }

    /// In structure 11.1, as Firebird 2.1 writes it.
    pub fn older() -> Self {
        Self::in_structure(1, 442)
    }

    fn in_structure(minor: u16, relation: usize) -> Self {
        let mut header = vec![0; PAGE];
        header[0] = 1;
        put(&mut header, 16, &(PAGE as u16).to_le_bytes());
        put(&mut header, 18, &0x800B_u16.to_le_bytes());
        put(&mut header, 20, &2_u32.to_le_bytes());
        put(&mut header, 62, &minor.to_le_bytes());
        let mut transactions = vec![0xFF; PAGE];
        transactions[..20].fill(0);
        transactions[0] = 3;
        // Four transactions share a byte: number 9 has bits 2 and 3 of the third byte.
        transactions[20 + 2] = 0b1111_0011;
        let mut image = Self {
            pages: vec![header, transactions],
            tables: BTreeMap::new(),
            next_table: 128,
            relation,
        };
        let system = [
            (0, "RDB$PAGES"),
            (5, "RDB$RELATION_FIELDS"),
            (6, "RDB$RELATIONS"),
            (8, "RDB$FORMATS"),
        ];
        for (id, _) in system {
            image.add_pointer_page(id);
        }
        for (id, name) in system {
            image.add_relation(id, name, 1);
        }
        image.add_page_entry(1, 0, 0, 3);
        image
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.pages.concat()
    }

    /// Adds a page with its type and the two numbers at bytes 16 and 20.
    pub fn add_page(&mut self, kind: u8, first: u32, second: u32) -> u32 {
        let mut page = vec![0; PAGE];
        page[0] = kind;
        put(&mut page, 16, &first.to_le_bytes());
        put(&mut page, 20, &second.to_le_bytes());
        self.pages.push(page);
        self.pages.len() as u32 - 1
    }

    pub fn add_blob_page(&mut self, lead: u32, sequence: u32, content: &[u8]) -> u32 {
        let number = self.add_page(8, lead, sequence);
        let page = &mut self.pages[number as usize];
        put(page, 24, &(content.len() as u16).to_le_bytes());
        put(page, 28, content);
        number
    }

    pub fn pointer_page(&mut self, table: u16) -> &mut Vec<u8> {
        let number = self.tables[&table].pointer;
        &mut self.pages[number as usize]
    }

    fn add_pointer_page(&mut self, table: u16) {
        let pointer = self.add_page(4, 0, 0);
        put(self.pages.last_mut().unwrap(), 26, &table.to_le_bytes());
        let data = Vec::new();
        self.tables.insert(table, Pages { pointer, data });
        self.add_page_entry(pointer, table, 0, 4);
    }

    /// Stores a record and returns its page, its line there and its number in the table.
    pub fn add_record(&mut self, table: u16, record: &[u8]) -> (u32, u16, u64) {
        let fits = |page: &[u8]| {
            let count = u16_at(page, 22);
            let used = (0..count).map(|line| u16_at(page, 24 + 4 * line)).min();
            24 + 4 * (count + 1) + record.len() <= used.unwrap_or(PAGE)
        };
        let last = self.tables[&table].data.last().copied();
        let number = match last.filter(|&page| fits(&self.pages[page as usize])) {
            Some(page) => page,
            None => {
                let position = self.tables[&table].data.len();
                let page = self.add_page(5, position as u32, u32::from(table));
                let list = self.pointer_page(table);
                put(list, 24, &(position as u16 + 1).to_le_bytes());
                put(list, 32 + 4 * position, &page.to_le_bytes());
                self.tables.get_mut(&table).unwrap().data.push(page);
                page
            }
        };
        let page = &mut self.pages[number as usize];
        let line = u16_at(page, 22);
        let used = (0..line).map(|line| u16_at(page, 24 + 4 * line)).min();
        let start = used.unwrap_or(PAGE) - record.len();
        put(page, start, record);
        put(page, 24 + 4 * line, &(start as u16).to_le_bytes());
        put(page, 26 + 4 * line, &(record.len() as u16).to_le_bytes());
        put(page, 22, &(line as u16 + 1).to_le_bytes());
        let position = self.tables[&table].data.len() as u64 - 1;
        (
            number,
            line as u16,
            position * RECORDS_PER_PAGE + line as u64,
        )
    }

    // The offsets in the rows of the system tables follow from the column types: null flags first,
    // then the columns in order, each on its boundary. The totals of 18, 410, 450 (442 in the older
    // structure) and 16 bytes are those of real files.

    fn add_page_entry(&mut self, page: u32, table: u16, sequence: i32, kind: u16) {
        let mut row = [0; 18];
        put(&mut row, 4, &page.to_le_bytes());
        put(&mut row, 8, &table.to_le_bytes());
        put(&mut row, 12, &sequence.to_le_bytes());
        put(&mut row, 16, &kind.to_le_bytes());
        self.add_record(0, &record(0, 0, 0, &pack(&row)));
    }

    fn add_relation(&mut self, id: u16, name: &str, system: u16) {
        let mut row = vec![b' '; self.relation];
        // Null: everything but the columns 3 (id), 4 (system) and 8 (name).
        put(
            &mut row,
            0,
            &(!(1_u32 << 3 | 1 << 4 | 1 << 8)).to_le_bytes(),
        );
        put(&mut row, 32, &id.to_le_bytes());
        put(&mut row, 34, &system.to_le_bytes());
        put(&mut row, 42, name.as_bytes());
        self.add_record(6, &record(1, 0, 0, &pack(&row)));
    }

    pub fn add_column(&mut self, table: &str, id: u16, name: &str) {
        let mut row = [b' '; 410];
        // Null: everything but the columns 0 (name), 1 (table) and 9 (id).
        put(&mut row, 0, &(!(1_u32 | 1 << 1 | 1 << 9)).to_le_bytes());
        put(&mut row, 4, name.as_bytes());
        put(&mut row, 35, table.as_bytes());
        put(&mut row, 306, &id.to_le_bytes());
        self.add_record(5, &record(1, 0, 0, &pack(&row)));
    }

    /// One layout of the rows: type, scale, length, sub type and offset of every column.
    pub fn add_format(&mut self, table: u16, number: u16, fields: &[(u8, u8, u16, u16, u32)]) {
        let mut descriptor = Vec::new();
        for (kind, scale, length, sub_type, offset) in fields {
            descriptor.extend([*kind, *scale]);
            descriptor.extend(length.to_le_bytes());
            descriptor.extend(sub_type.to_le_bytes());
            descriptor.extend([0; 2]);
            descriptor.extend(offset.to_le_bytes());
        }
        let content = blob(STREAM, 0, 0, descriptor.len(), &descriptor);
        let (.., stored) = self.add_record(8, &content);
        let mut row = [0; 16];
        put(&mut row, 4, &table.to_le_bytes());
        put(&mut row, 6, &number.to_le_bytes());
        put(&mut row, 8, &blob_id(8, stored));
        self.add_record(8, &record(1, 0, 0, &pack(&row)));
    }

    /// An empty table without any format.
    pub fn add_table(&mut self, name: &str) -> u16 {
        let id = self.next_table;
        self.next_table += 1;
        self.add_pointer_page(id);
        self.add_relation(id, name, 0);
        id
    }

    /// Makes a record on the first page of a table unreadable: the first count of its run-length
    /// code asks for more bytes than there are.
    pub fn spoil(&mut self, table: u16, line: usize) {
        let page = self.tables[&table].data[0] as usize;
        let start = u16_at(&self.pages[page], 24 + 4 * line);
        self.pages[page][start + 13] = 0x81;
    }

    /// A table with rows in one layout, every column on a boundary of eight bytes. Returns its
    /// number.
    pub fn add_filled(&mut self, name: &str, columns: &[(&str, Type)], rows: &[Vec<Cell>]) -> u16 {
        let id = self.add_table(name);
        let mut fields = Vec::new();
        let mut offset = columns.len().div_ceil(32) as u32 * 4;
        for (position, (column, kind)) in columns.iter().enumerate() {
            self.add_column(name, position as u16, column);
            let (dtype, scale, length, sub_type) = match *kind {
                Type::Int => (19, 0, 8, 0),
                Type::Real => (12, 0, 8, 0),
                Type::Text(length) => (3, 0, length + 2, 4),
                Type::Guid => (1, 0, 16, 1),
                Type::TextBlob => (17, 4, 8, 1),
                Type::Blob => (17, 0, 8, 0),
            };
            offset = offset.next_multiple_of(8);
            fields.push((dtype, scale, length, sub_type, offset));
            offset += u32::from(length);
        }
        self.add_format(id, 1, &fields);
        for row in rows {
            assert_eq!(row.len(), columns.len(), "{name}");
            let mut data = vec![0; offset as usize];
            for (position, (cell, field)) in row.iter().zip(&fields).enumerate() {
                let at = field.4 as usize;
                match cell {
                    Cell::Null => data[position / 8] |= 1 << (position % 8),
                    Cell::Int(value) => put(&mut data, at, &value.to_le_bytes()),
                    Cell::Real(value) => put(&mut data, at, &value.to_le_bytes()),
                    Cell::Text(text) => {
                        put(&mut data, at, &(text.len() as u16).to_le_bytes());
                        put(&mut data, at + 2, text.as_bytes());
                    }
                    Cell::Guid(guid) => put(&mut data, at, guid),
                    Cell::Blob(content) => {
                        let content = blob(STREAM, 0, 0, content.len(), content);
                        let (.., stored) = self.add_record(id, &content);
                        put(&mut data, at, &blob_id(id, stored));
                    }
                }
            }
            self.add_record(id, &record(1, 0, 1, &pack(&data)));
        }
        id
    }
}

/// Table, an unused byte, bits 32 to 39 of the record number, bits 0 to 31.
pub fn blob_id(table: u16, record: u64) -> [u8; 8] {
    let [a, b] = table.to_le_bytes();
    let [c, d, e, f, g, ..] = record.to_le_bytes();
    [a, b, 0, g, c, d, e, f]
}
