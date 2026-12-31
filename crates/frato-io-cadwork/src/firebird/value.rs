//! Record formats, rows and column values.

use super::Table;
use super::bytes::{f32_at, f64_at, i16_at, i32_at, i64_at, u8_at, u16_at, u32_at};

/// Type numbers of the record formats.
mod dtype {
    pub const CHAR: u8 = 1;
    pub const C_STRING: u8 = 2;
    pub const VARYING: u8 = 3;
    pub const SHORT: u8 = 8;
    pub const LONG: u8 = 9;
    pub const FLOAT: u8 = 11;
    pub const DOUBLE: u8 = 12;
    pub const DATE: u8 = 14;
    pub const TIME: u8 = 15;
    pub const TIMESTAMP: u8 = 16;
    pub const BLOB: u8 = 17;
    pub const INT64: u8 = 19;
}

/// The column types of the four schema tables.
#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    Char(u16),
    Varying(u16),
    Short,
    Long,
    Blob,
}

/// Where a column lies in the unpacked record.
#[derive(Debug, Clone, Copy)]
struct Field {
    dtype: u8,
    scale: i8,
    length: usize,
    sub_type: i16,
    offset: usize,
}

/// The layout of an unpacked record. A table that was altered has several.
#[derive(Debug, Clone)]
pub(super) struct Format {
    fields: Vec<Field>,
    /// Length of an unpacked record.
    pub length: usize,
}

/// No record is longer than this.
const MAX_RECORD: usize = 64 * 1024;

impl Format {
    /// Reads the descriptor blob: twelve bytes per column.
    pub fn parse(descriptor: &[u8]) -> Option<Self> {
        let (entries, rest) = descriptor.as_chunks::<12>();
        if !rest.is_empty() {
            return None;
        }
        let fields: Option<Vec<Field>> = entries
            .iter()
            .map(|entry| {
                Some(Field {
                    dtype: u8_at(entry, 0)?,
                    scale: u8_at(entry, 1)?.cast_signed(),
                    length: usize::from(u16_at(entry, 2)?),
                    sub_type: i16_at(entry, 4)?,
                    offset: usize::try_from(u32_at(entry, 8)?).ok()?,
                })
            })
            .collect();
        Self::new(fields?)
    }

    fn new(fields: Vec<Field>) -> Option<Self> {
        // Type 0 marks a column that did not exist in this format.
        let end = fields
            .iter()
            .filter(|field| field.dtype != 0)
            .map(|field| field.offset.saturating_add(field.length))
            .max()
            .unwrap_or(0)
            .max(null_flags(fields.len()));
        (end <= MAX_RECORD).then_some(Self {
            fields,
            length: end,
        })
    }

    /// The layout of a table whose columns follow each other, each on its natural boundary.
    pub fn packed(kinds: &[Kind]) -> Self {
        let mut offset = null_flags(kinds.len());
        let fields = kinds
            .iter()
            .map(|kind| {
                let (dtype, length, boundary) = match *kind {
                    Kind::Char(length) => (dtype::CHAR, usize::from(length), 1),
                    Kind::Varying(length) => (dtype::VARYING, usize::from(length) + 2, 2),
                    Kind::Short => (dtype::SHORT, 2, 2),
                    Kind::Long => (dtype::LONG, 4, 4),
                    Kind::Blob => (dtype::BLOB, 8, 8),
                };
                let start = offset.next_multiple_of(boundary);
                offset = start + length;
                Field {
                    dtype,
                    scale: 0,
                    length,
                    // Names are stored as UTF-8 (character set 3).
                    sub_type: 3,
                    offset: start,
                }
            })
            .collect();
        Self {
            fields,
            length: offset,
        }
    }
}

/// Bytes of the null flags in front of the columns: one bit each, in whole 32-bit words.
fn null_flags(columns: usize) -> usize {
    columns.div_ceil(32) * 4
}

/// The value of one column.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    /// An exact number: the integer times ten to the power of the scale.
    Decimal(i64, i8),
    Real(f64),
    Text(String),
    /// Binary text (character set OCTETS), or text in a character set this reader does not know.
    Bytes(Vec<u8>),
    /// Days since 17 November 1858.
    Date(i32),
    /// Ten-thousandths of a second since midnight.
    Time(u32),
    Timestamp(i32, u32),
    Blob(BlobId),
    /// A column type this reader does not know.
    Unknown(u8),
}

/// Where a blob is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlobId {
    pub(super) table: u16,
    pub(super) record: u64,
    pub(super) charset: u8,
}

/// One unpacked row. Columns are decoded when asked for.
#[derive(Debug)]
pub struct Row<'d> {
    pub(super) table: &'d Table,
    format: &'d Format,
    data: Vec<u8>,
}

impl<'d> Row<'d> {
    pub(super) fn new(table: &'d Table, format: &'d Format, data: Vec<u8>) -> Self {
        Self {
            table,
            format,
            data,
        }
    }

    /// The value of a column. A column the table does not have, or that was added after the row was
    /// written, is [`Value::Null`].
    pub fn value(&self, column: &str) -> Value {
        self.table
            .positions
            .get(column)
            .and_then(|&position| self.at(position))
            .unwrap_or(Value::Null)
    }

    /// The columns of the table.
    pub fn columns(&self) -> &'d [String] {
        &self.table.columns
    }

    pub fn int(&self, column: &str) -> Option<i64> {
        match self.value(column) {
            Value::Int(value) => Some(value),
            _ => None,
        }
    }

    /// A floating-point column; infinities and NaN count as missing.
    pub fn real(&self, column: &str) -> Option<f64> {
        match self.value(column) {
            Value::Real(value) => Some(value).filter(|value| value.is_finite()),
            _ => None,
        }
    }

    pub fn text(&self, column: &str) -> Option<String> {
        match self.value(column) {
            Value::Text(value) => Some(value),
            _ => None,
        }
    }

    pub fn bytes(&self, column: &str) -> Option<Vec<u8>> {
        match self.value(column) {
            Value::Bytes(value) => Some(value),
            _ => None,
        }
    }

    fn at(&self, position: usize) -> Option<Value> {
        let field = self.format.fields.get(position)?;
        let is_null = u8_at(&self.data, position / 8)? >> (position % 8) & 1 == 1;
        if is_null || field.dtype == 0 {
            return None;
        }
        let data = self
            .data
            .get(field.offset..field.offset.checked_add(field.length)?)?;
        let number = |value: i64| match field.scale {
            0 => Value::Int(value),
            scale => Value::Decimal(value, scale),
        };
        // The low byte is the character set, the high byte the sort order.
        let [charset, _] = field.sub_type.to_le_bytes();
        let text = |bytes: &[u8]| match decode_text(charset, bytes) {
            Some(text) => Value::Text(text),
            None => Value::Bytes(bytes.to_vec()),
        };
        Some(match field.dtype {
            // Fixed width, filled up with blanks.
            dtype::CHAR => match text(data) {
                Value::Text(mut text) => {
                    text.truncate(text.trim_end_matches(' ').len());
                    Value::Text(text)
                }
                bytes => bytes,
            },
            dtype::C_STRING => text(data.split(|&byte| byte == 0).next()?),
            dtype::VARYING => {
                let length = usize::from(u16_at(data, 0)?);
                text(data.get(2..2 + length)?)
            }
            dtype::SHORT => number(i16_at(data, 0)?.into()),
            dtype::LONG => number(i32_at(data, 0)?.into()),
            dtype::INT64 => number(i64_at(data, 0)?),
            dtype::FLOAT => Value::Real(f32_at(data, 0)?.into()),
            dtype::DOUBLE => Value::Real(f64_at(data, 0)?),
            dtype::DATE => Value::Date(i32_at(data, 0)?),
            dtype::TIME => Value::Time(u32_at(data, 0)?),
            dtype::TIMESTAMP => Value::Timestamp(i32_at(data, 0)?, u32_at(data, 4)?),
            dtype::BLOB => {
                let record = u64::from(u8_at(data, 3)?) << 32 | u64::from(u32_at(data, 4)?);
                let table = u16_at(data, 0)?;
                if table == 0 && record == 0 {
                    return None;
                }
                Value::Blob(BlobId {
                    table,
                    record,
                    // For blobs the character set stands where numbers have their scale.
                    charset: field.scale.cast_unsigned(),
                })
            }
            other => Value::Unknown(other),
        })
    }
}

/// Decodes text by the number of its character set; `None` for binary and unknown sets.
pub(super) fn decode_text(charset: u8, bytes: &[u8]) -> Option<String> {
    match charset {
        // UNICODE_FSS and UTF8
        3 | 4 => Some(String::from_utf8_lossy(bytes).into_owned()),
        // NONE and ASCII promise nothing: UTF-8 if it is valid, else the usual Windows set.
        0 | 2 => Some(match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => bytes.iter().map(|&byte| windows_1252(byte)).collect(),
        }),
        // ISO8859_1 and WIN1252, which only adds signs
        21 | 53 => Some(bytes.iter().map(|&byte| windows_1252(byte)).collect()),
        _ => None,
    }
}

fn windows_1252(byte: u8) -> char {
    const SIGNS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    byte.checked_sub(0x80)
        .and_then(|sign| SIGNS.get(usize::from(sign)))
        .copied()
        .unwrap_or(char::from(byte))
}
