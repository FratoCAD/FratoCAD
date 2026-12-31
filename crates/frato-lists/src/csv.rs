use frato_command::{Cell, Language, Table};

use crate::table::ListTable;

use crate::error::{ListError, Result};

/// How a table becomes CSV bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CsvSettings {
    pub separator: char,
    pub decimal: char,
    pub language: Language,
    /// Write the UTF-8 byte order mark that Excel needs to read umlauts.
    pub bom: bool,
    /// End lines with CR LF instead of LF.
    pub crlf: bool,
}

impl CsvSettings {
    /// Semicolon, decimal comma, German headings: opens correctly in German Excel.
    pub const fn german() -> Self {
        Self {
            separator: ';',
            decimal: ',',
            language: Language::German,
            bom: true,
            crlf: true,
        }
    }

    /// Comma, decimal point, English headings.
    pub const fn international() -> Self {
        Self {
            separator: ',',
            decimal: '.',
            language: Language::English,
            bom: true,
            crlf: true,
        }
    }

    fn check(&self) -> Result<()> {
        let forbidden = |c: char| {
            c == '"' || c == '\r' || c == '\n' || c == '\0' || c.is_ascii_digit() || c == '-'
        };
        if forbidden(self.separator) || self.separator == self.decimal {
            return Err(ListError::BadSetting("csv separator"));
        }
        if forbidden(self.decimal) {
            return Err(ListError::BadSetting("csv decimal sign"));
        }
        Ok(())
    }
}

/// Writes the heading, the rows and the totals row. Text that Excel could take for a formula
/// (first character `=`, `+`, `-`, `@`, tab or carriage return, ignoring leading spaces) gets a
/// leading apostrophe. Behind a sign inside the text that separates cells in some program, `+` and `-`
/// get it only if the piece holds `(`, `|` or `!`: `EG, +2,80 m` is no formula. Numbers are never touched.
pub fn to_csv(table: &Table, settings: &CsvSettings) -> Result<Vec<u8>> {
    list_to_csv(&ListTable::from(table), settings)
}

/// The same for a list with layout, subtotals and its own heading language.
pub fn list_to_csv(table: &ListTable, settings: &CsvSettings) -> Result<Vec<u8>> {
    settings.check()?;
    let eol = if settings.crlf { "\r\n" } else { "\n" };
    let mut out = String::new();
    if settings.bom {
        out.push('\u{feff}');
    }
    // As many fields as every other line has.
    let line_of = |text: &str| {
        let mut fields = vec![String::new(); table.columns.len().max(1)];
        if let Some(first) = fields.first_mut() {
            *first = escape_text(text, settings);
        }
        fields
    };
    for line in &table.head {
        push_line(
            &mut out,
            &line_of(line.get(settings.language)),
            settings,
            eol,
        );
    }
    let heading: Vec<String> = table
        .columns
        .iter()
        .map(|column| escape_text(&column.heading(settings.language), settings))
        .collect();
    push_line(&mut out, &heading, settings, eol);
    for row in table.all_rows() {
        let fields: Vec<String> = row.iter().map(|cell| cell_text(cell, settings)).collect();
        push_line(&mut out, &fields, settings, eol);
    }
    for note in &table.notes {
        push_line(
            &mut out,
            &line_of(note.get(settings.language)),
            settings,
            eol,
        );
    }
    Ok(out.into_bytes())
}

fn push_line(out: &mut String, fields: &[String], settings: &CsvSettings, eol: &str) {
    let mut separator = [0u8; 4];
    out.push_str(&fields.join(settings.separator.encode_utf8(&mut separator)));
    out.push_str(eol);
}

fn cell_text(cell: &Cell, settings: &CsvSettings) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(text) => escape_text(text, settings),
        Cell::Integer(value) => value.to_string(),
        Cell::Number { value, decimals } => {
            if !value.is_finite() {
                return String::new();
            }
            let mut text = format!("{:.*}", usize::from(*decimals), value);
            if text.starts_with('-') && !text.chars().any(|c| c.is_ascii_digit() && c != '0') {
                text.remove(0);
            }
            if settings.decimal != '.' {
                text = text.replace('.', &settings.decimal.to_string());
            }
            if text.contains(settings.separator) {
                // Only possible for an exotic separator; keep the field intact.
                format!("\"{text}\"")
            } else {
                text
            }
        }
    }
}

/// What separates cells or lines in one program or another, whatever this file uses.
const SEPARATORS: [char; 5] = [',', ';', '\t', '\r', '\n'];

fn escape_text(text: &str, settings: &CsvSettings) -> String {
    let mut protected = String::with_capacity(text.len() + 1);
    let separators = |c: char| c == settings.separator || SEPARATORS.contains(&c);
    for piece in text.split_inclusive(separators) {
        let bare = piece.trim_start_matches(' ');
        let is_first = protected.is_empty();
        let can_reckon = is_first || piece.contains(['(', '|', '!']);
        if bare.starts_with(['=', '@'])
            || can_reckon && bare.starts_with(['+', '-'])
            || is_first && bare.starts_with(['\t', '\r'])
        {
            protected.push('\'');
        }
        protected.push_str(piece);
    }
    if protected.contains(separators) || protected.contains('"') {
        format!("\"{}\"", protected.replace('"', "\"\""))
    } else {
        protected
    }
}
