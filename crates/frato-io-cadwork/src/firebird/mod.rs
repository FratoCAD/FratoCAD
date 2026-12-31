//! A read-only reader for the pages of a Firebird 2.1 or 2.5 database file (on-disk structures
//! 11.1 and 11.2).
//!
//! It knows just enough to list the tables and to decode their rows and blobs: header, transaction
//! inventory, pointer pages, data pages, records with fragments and run-length code, record formats
//! and blobs. Indices, generators, views and everything that writes are left out. What the
//! structures look like is written down in `docs/specs/cadwork-file.md`.
//!
//! The file is hostile input. Every page is checked for its type, its table and its sequence number
//! before it is used, so no page is visited twice in one walk and no reference can loop. All
//! unpacked bytes are paid from one budget ([`Limits::max_unpacked`]).

mod blob;
mod bytes;
mod record;
#[cfg(test)]
mod tests;
mod value;

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};

use bytes::{i32_at, u8_at, u16_at, u32_at};
use value::{Format, Kind};

pub use record::Rows;
pub use value::{BlobId, Row, Value};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DatabaseError {
    #[error("not a Firebird database")]
    NotFirebird,
    #[error("Firebird on-disk structure {0}.{1} is not supported")]
    Version(u16, u16),
    #[error("page {page} {what}")]
    Page { page: u32, what: &'static str },
    #[error("record {record} {what}")]
    Record { record: u64, what: &'static str },
    /// The newest version of the row was written by a transaction that never finished.
    #[error("record {record} was never committed")]
    Uncommitted { record: u64 },
    #[error("table {table} {what}")]
    Schema { table: String, what: &'static str },
    #[error("the database exceeds a limit: {0}")]
    Limit(&'static str),
}

pub type Result<T> = std::result::Result<T, DatabaseError>;

/// Bounds for reading a database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of unpacked records and blobs over the life of one [`Database`].
    pub max_unpacked: u64,
    /// Fragments of one record.
    pub max_fragments: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_unpacked: 4 * 1024 * 1024 * 1024,
            max_fragments: 256,
        }
    }
}

const PAGE_HEADER: u8 = 1;
const PAGE_TRANSACTIONS: u8 = 3;
const PAGE_POINTER: u8 = 4;
const PAGE_DATA: u8 = 5;
const PAGE_BLOB: u8 = 8;

/// The structure version carries this bit when Firebird, not InterBase, wrote the file.
const FIREBIRD: u16 = 0x8000;
/// First entry of a pointer page, of the slot list of a data page and of a transaction inventory.
const POINTERS_AT: usize = 32;
const SLOTS_AT: usize = 24;
const TRANSACTIONS_AT: usize = 20;

/// The tables that must be read before any other can be.
const PAGES: u16 = 0;
const RELATION_FIELDS: u16 = 5;
const RELATIONS: u16 = 6;
const FORMATS: u16 = 8;

/// A stored table. Views have no pages and are not listed, nor are the tables Firebird keeps for
/// itself, except for the four that hold the schema.
#[derive(Debug, Clone)]
pub struct Table {
    pub name: String,
    pub id: u16,
    /// Column names in the order of the record formats.
    pub columns: Vec<String>,
    /// Column name to position in the record formats.
    positions: HashMap<String, usize>,
    formats: BTreeMap<u16, Format>,
    pointer_pages: Vec<u32>,
}

/// An opened database. It borrows the file and decodes on demand.
#[derive(Debug)]
pub struct Database<'a> {
    bytes: &'a [u8],
    page_size: usize,
    /// Second number of the on-disk structure, 1 or 2.
    minor: u16,
    limits: Limits,
    unpacked: Cell<u64>,
    /// Pages of the transaction inventory by their place in it.
    transactions: BTreeMap<usize, u32>,
    tables: Vec<Table>,
    damage: Vec<DatabaseError>,
}

impl<'a> Database<'a> {
    pub fn open(bytes: &'a [u8], limits: Limits) -> Result<Self> {
        let no = DatabaseError::NotFirebird;
        let (Some(PAGE_HEADER), Some(page_size), Some(version), Some(first), Some(minor)) = (
            u8_at(bytes, 0),
            u16_at(bytes, 16),
            u16_at(bytes, 18),
            u32_at(bytes, 20),
            u16_at(bytes, 62),
        ) else {
            return Err(no);
        };
        if !page_size.is_power_of_two() || !(1024..=32768).contains(&page_size) {
            return Err(no);
        }
        if version != FIREBIRD | 11 || !matches!(minor, 1 | 2) {
            return Err(DatabaseError::Version(version & !FIREBIRD, minor));
        }
        let mut db = Self {
            bytes,
            page_size: usize::from(page_size),
            minor,
            limits,
            unpacked: Cell::new(0),
            transactions: BTreeMap::new(),
            tables: Vec::new(),
            damage: Vec::new(),
        };
        db.read_schema(first)?;
        Ok(db)
    }

    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    pub fn table(&self, name: &str) -> Option<&Table> {
        self.tables.iter().find(|table| table.name == name)
    }

    /// What could not be read of the description of the tables. Tables that suffer from it are
    /// missing, or have rows or columns that are.
    pub fn damage(&self) -> &[DatabaseError] {
        &self.damage
    }

    /// The current rows of a table in storage order. Deleted rows and older versions are skipped.
    /// A row that cannot be read is an error item; the walk goes on behind it.
    pub fn rows<'d>(&'d self, table: &'d Table) -> Rows<'d, 'a> {
        Rows::new(self, table, true)
    }

    /// The page with this number, if it has the expected type.
    fn page(&self, page: u32, kind: u8) -> Result<&'a [u8]> {
        let bytes = usize::try_from(page)
            .ok()
            .and_then(|number| number.checked_mul(self.page_size))
            .and_then(|at| self.bytes.get(at..at.checked_add(self.page_size)?))
            .ok_or(DatabaseError::Page {
                page,
                what: "lies outside the file",
            })?;
        if u8_at(bytes, 0) != Some(kind) {
            return Err(DatabaseError::Page {
                page,
                what: "has an unexpected type",
            });
        }
        Ok(bytes)
    }

    /// Takes `bytes` from the budget.
    fn pay(&self, bytes: usize) -> Result<()> {
        let sum = self.unpacked.get().saturating_add(bytes as u64);
        self.unpacked.set(sum);
        if sum > self.limits.max_unpacked {
            return Err(DatabaseError::Limit("unpacked size"));
        }
        Ok(())
    }

    /// Entries of one pointer page.
    fn pointers_per_page(&self) -> usize {
        (self.page_size - POINTERS_AT) * 8 / 34
    }

    /// Record numbers reserved for one data page.
    fn records_per_page(&self) -> usize {
        (self.page_size - 28) / 17
    }

    /// Follows the chain of pointer pages as far as it is sound. Their sequence numbers rule out a
    /// loop.
    fn pointer_chain(&self, table: u16, first: u32, damage: &mut Vec<DatabaseError>) -> Vec<u32> {
        let mut chain = Vec::new();
        let mut next = first;
        while next != 0 {
            let page = self.page(next, PAGE_POINTER).and_then(|page| {
                if index_at(page, 16) == Some(chain.len()) && u16_at(page, 26) == Some(table) {
                    return Ok(page);
                }
                Err(DatabaseError::Page {
                    page: next,
                    what: "is not the next pointer page of its table",
                })
            });
            match page {
                Ok(page) => {
                    chain.push(next);
                    next = u32_at(page, 20).unwrap_or(0);
                }
                Err(error) => {
                    note(damage, error);
                    break;
                }
            }
        }
        chain
    }

    /// The data page at this position of the table, or `None` for a gap.
    fn data_page(&self, table: &Table, position: usize) -> Result<Option<&'a [u8]>> {
        let per_page = self.pointers_per_page();
        let Some(&pointer) = table.pointer_pages.get(position / per_page) else {
            return Ok(None);
        };
        let list = self.page(pointer, PAGE_POINTER)?;
        let entry = position % per_page;
        if entry >= usize::from(u16_at(list, 24).unwrap_or(0)) {
            return Ok(None);
        }
        let number = u32_at(list, POINTERS_AT + 4 * entry).unwrap_or(0);
        if number == 0 {
            return Ok(None);
        }
        let page = self.page(number, PAGE_DATA)?;
        if index_at(page, 16) != Some(position) || u16_at(page, 20) != Some(table.id) {
            return Err(DatabaseError::Page {
                page: number,
                what: "is not the listed data page of its table",
            });
        }
        Ok(Some(page))
    }

    /// Whether the transaction that wrote a row has finished. Number 0 is the system's own. Where
    /// the inventory is damaged nobody can tell, and the row counts: a file that was closed properly
    /// has no others.
    fn is_committed(&self, transaction: i32) -> bool {
        const COMMITTED: u8 = 3;
        let Ok(number) = usize::try_from(transaction) else {
            return false;
        };
        // Four transactions share a byte.
        let per_page = (self.page_size - TRANSACTIONS_AT) * 4;
        number == 0
            || self
                .transactions
                .get(&(number / per_page))
                .and_then(|&page| self.page(page, PAGE_TRANSACTIONS).ok())
                .and_then(|page| u8_at(page, TRANSACTIONS_AT + number % per_page / 4))
                .is_none_or(|states| (states >> (number % 4 * 2)) & 3 == COMMITTED)
    }

    /// Reads the description of all tables. A record or page of it that cannot be read is noted and
    /// costs only what it describes.
    fn read_schema(&mut self, first: u32) -> Result<()> {
        let mut damage = Vec::new();
        // This table also says where the transaction inventory is, so its rows cannot be checked
        // against it. The system writes them itself.
        let pages = self.system_table(PAGES, first, &mut damage);
        let mut pointers: BTreeMap<u16, u32> = BTreeMap::new();
        let mut inventory: BTreeMap<usize, u32> = BTreeMap::new();
        self.each(&pages, false, &mut damage, |row| {
            let number = row
                .int("RDB$PAGE_NUMBER")
                .and_then(|n| u32::try_from(n).ok());
            let sequence = row.int("RDB$PAGE_SEQUENCE");
            let sequence = sequence.and_then(|n| usize::try_from(n).ok());
            let kind = row.int("RDB$PAGE_TYPE").and_then(|n| u8::try_from(n).ok());
            match (kind, id_of(row), number, sequence) {
                (Some(PAGE_POINTER), Some(table), Some(number), Some(0)) => {
                    pointers.insert(table, number);
                }
                (Some(PAGE_TRANSACTIONS), _, Some(number), Some(sequence)) => {
                    self.page(number, PAGE_TRANSACTIONS)?;
                    inventory.insert(sequence, number);
                }
                _ => {}
            }
            Ok(())
        })?;
        let last = inventory.keys().last().copied().unwrap_or(0);
        if inventory.len() <= last {
            let what = "has a gap in the transaction inventory";
            note(&mut damage, schema("RDB$PAGES", what));
        }
        self.transactions = inventory;
        if !damage.is_empty() {
            // The first pointer page of a table can also be told by what it says about itself.
            for (number, page) in (0..).zip(self.bytes.chunks_exact(self.page_size)) {
                if let (Some(&PAGE_POINTER), Some(0), Some(table)) =
                    (page.first(), u32_at(page, 16), u16_at(page, 26))
                {
                    pointers.entry(table).or_insert(number);
                }
            }
        }

        let mut system = BTreeMap::from([(PAGES, pages)]);
        for id in [RELATION_FIELDS, FORMATS, RELATIONS] {
            let first = pointers
                .get(&id)
                .ok_or_else(|| schema("RDB$PAGES", "does not list the system tables"))?;
            system.insert(id, self.system_table(id, *first, &mut damage));
        }
        let mut columns: HashMap<String, Vec<(usize, String)>> = HashMap::new();
        if let Some(fields) = system.get(&RELATION_FIELDS) {
            self.each(fields, true, &mut damage, |row| {
                let position = row.int("RDB$FIELD_ID");
                if let (Some(table), Some(name), Some(position)) = (
                    row.text("RDB$RELATION_NAME"),
                    row.text("RDB$FIELD_NAME"),
                    position.and_then(|n| usize::try_from(n).ok()),
                ) {
                    columns.entry(table).or_default().push((position, name));
                }
                Ok(())
            })?;
        }
        let mut layouts: HashMap<u16, BTreeMap<u16, Format>> = HashMap::new();
        if let Some(formats) = system.get(&FORMATS) {
            self.each(formats, true, &mut damage, |row| {
                let number = row.int("RDB$FORMAT").and_then(|n| u16::try_from(n).ok());
                if let (Some(table), Some(number), Some(descriptor)) =
                    (id_of(row), number, self.blob(row, "RDB$DESCRIPTOR")?)
                {
                    let format = Format::parse(&descriptor)
                        .ok_or_else(|| schema("RDB$FORMATS", "holds a broken record format"))?;
                    layouts.entry(table).or_default().insert(number, format);
                }
                Ok(())
            })?;
        }
        let mut names = Vec::new();
        if let Some(relations) = system.get(&RELATIONS) {
            self.each(relations, true, &mut damage, |row| {
                names.extend(row.text("RDB$RELATION_NAME").zip(id_of(row)));
                Ok(())
            })?;
        }
        if names.is_empty() {
            let nothing = || schema("RDB$RELATIONS", "names no tables");
            return Err(damage.into_iter().next().unwrap_or_else(nothing));
        }
        for (name, id) in names {
            if let Some(table) = system.remove(&id) {
                self.tables.push(table);
            } else if let Some(formats) = layouts.remove(&id) {
                // Without a pointer page it is a view or a table that exists in memory only.
                let Some(&first) = pointers.get(&id) else {
                    continue;
                };
                let pages = self.pointer_chain(id, first, &mut damage);
                let columns = columns.remove(&name).unwrap_or_default();
                self.tables
                    .push(Table::new(columns, name, id, formats, pages));
            }
        }
        self.damage = damage;
        Ok(())
    }

    /// Hands every readable row to `take`. What goes wrong with a row is noted; only an exceeded
    /// limit ends the walk.
    fn each(
        &self,
        table: &Table,
        check_transaction: bool,
        damage: &mut Vec<DatabaseError>,
        mut take: impl FnMut(&Row<'_>) -> Result<()>,
    ) -> Result<()> {
        for row in Rows::new(self, table, check_transaction) {
            match row.and_then(|row| take(&row)) {
                Ok(()) => {}
                Err(limit @ DatabaseError::Limit(_)) => return Err(limit),
                Err(error) => note(damage, error),
            }
        }
        Ok(())
    }

    /// The four tables that hold the schema. Their layout belongs to the on-disk structure; they
    /// also describe themselves in `RDB$RELATION_FIELDS`, which a test compares.
    fn system_table(&self, id: u16, first: u32, damage: &mut Vec<DatabaseError>) -> Table {
        let (name, layout) = system_layout(id, self.minor);
        let kinds: Vec<Kind> = layout.iter().map(|(_, kind)| *kind).collect();
        let columns = layout.iter().map(|(name, _)| format!("RDB${name}"));
        Table::new(
            columns.enumerate().collect(),
            name.to_owned(),
            id,
            BTreeMap::from([(0, Format::packed(&kinds))]),
            self.pointer_chain(id, first, damage),
        )
    }
}

impl Table {
    fn new(
        mut columns: Vec<(usize, String)>,
        name: String,
        id: u16,
        formats: BTreeMap<u16, Format>,
        pointer_pages: Vec<u32>,
    ) -> Self {
        columns.sort_unstable();
        Self {
            name,
            id,
            columns: columns.iter().map(|(_, name)| name.clone()).collect(),
            positions: columns.into_iter().map(|(at, name)| (name, at)).collect(),
            formats,
            pointer_pages,
        }
    }
}

fn system_layout(id: u16, minor: u16) -> (&'static str, Vec<(&'static str, Kind)>) {
    use Kind::{Blob, Char, Long, Short, Varying};
    const NAME: Kind = Char(31);
    // Structure 11.2 made two columns longer by two bytes.
    let grown = if minor < 2 { 0 } else { 2 };
    match id {
        PAGES => (
            "RDB$PAGES",
            vec![
                ("PAGE_NUMBER", Long),
                ("RELATION_ID", Short),
                ("PAGE_SEQUENCE", Long),
                ("PAGE_TYPE", Short),
            ],
        ),
        RELATION_FIELDS => (
            "RDB$RELATION_FIELDS",
            vec![
                ("FIELD_NAME", NAME),
                ("RELATION_NAME", NAME),
                ("FIELD_SOURCE", NAME),
                ("QUERY_NAME", NAME),
                ("BASE_FIELD", NAME),
                ("EDIT_STRING", Varying(125 + grown)),
                ("FIELD_POSITION", Short),
                ("QUERY_HEADER", Blob),
                ("UPDATE_FLAG", Short),
                ("FIELD_ID", Short),
                ("VIEW_CONTEXT", Short),
                ("DESCRIPTION", Blob),
                ("DEFAULT_VALUE", Blob),
                ("SYSTEM_FLAG", Short),
                ("SECURITY_CLASS", NAME),
                ("COMPLEX_NAME", NAME),
                ("NULL_FLAG", Short),
                ("DEFAULT_SOURCE", Blob),
                ("COLLATION_ID", Short),
            ],
        ),
        RELATIONS => (
            "RDB$RELATIONS",
            vec![
                ("VIEW_BLR", Blob),
                ("VIEW_SOURCE", Blob),
                ("DESCRIPTION", Blob),
                ("RELATION_ID", Short),
                ("SYSTEM_FLAG", Short),
                ("DBKEY_LENGTH", Short),
                ("FORMAT", Short),
                ("FIELD_ID", Short),
                ("RELATION_NAME", NAME),
                ("SECURITY_CLASS", NAME),
                ("EXTERNAL_FILE", Varying(253 + grown)),
                ("RUNTIME", Blob),
                ("EXTERNAL_DESCRIPTION", Blob),
                ("OWNER_NAME", NAME),
                ("DEFAULT_CLASS", NAME),
                ("FLAGS", Short),
                ("RELATION_TYPE", Short),
            ],
        ),
        _ => (
            "RDB$FORMATS",
            vec![
                ("RELATION_ID", Short),
                ("FORMAT", Short),
                ("DESCRIPTOR", Blob),
            ],
        ),
    }
}

fn id_of(row: &Row<'_>) -> Option<u16> {
    row.int("RDB$RELATION_ID")
        .and_then(|n| u16::try_from(n).ok())
}

fn index_at(page: &[u8], at: usize) -> Option<usize> {
    i32_at(page, at).and_then(|n| usize::try_from(n).ok())
}

/// Keeps the first errors; a file that is all damage would only fill the memory with them.
fn note(damage: &mut Vec<DatabaseError>, error: DatabaseError) {
    if damage.len() < 100 {
        damage.push(error);
    }
}

fn schema(table: &str, what: &'static str) -> DatabaseError {
    DatabaseError::Schema {
        table: table.to_owned(),
        what,
    }
}
