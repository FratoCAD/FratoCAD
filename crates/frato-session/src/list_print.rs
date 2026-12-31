//! Lists as PDF pages (`docs/specs/lists.md`, "On paper"), in every command that writes a table.

use std::path::Path;

use frato_command::{Cell, CommandError, Language, number};
use frato_drawing::{Paper, PrintedColumn, PrintedRow, PrintedTable, Side, table_sheets, to_pdf};
use frato_lists::{Align, ListTable, RowKind, TableColumn};

use crate::commands::refused;
use crate::session::Session;
use crate::sheets::drawing_message;

/// Whether a list goes onto pages to print.
pub(crate) fn is_pdf(path: &Path) -> bool {
    let ending = path.extension();
    ending.is_some_and(|ending| ending.eq_ignore_ascii_case("pdf"))
}

fn written(cell: &Cell, language: Language) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(text) => text.clone(),
        Cell::Integer(value) => value.to_string(),
        Cell::Number { value, .. } if !value.is_finite() => String::new(),
        Cell::Number { value, decimals } => {
            let text = number(*value, usize::from(*decimals), language);
            let is_zero = !text.contains(|c: char| c.is_ascii_digit() && c != '0');
            match text.strip_prefix('-') {
                Some(zero) if is_zero => zero.to_owned(),
                _ => text,
            }
        }
    }
}

fn printed(table: &ListTable, language: Language) -> PrintedTable {
    let table = &table.clone().for_reading(language, u8::MAX);
    // The name of a sum runs over the empty cells beside it. A weight with a word in front is no name.
    let is_name = |(cell, column): (&Cell, &TableColumn)| {
        matches!(cell, Cell::Text(_)) && column.key != "weight"
    };
    let of = |message: &frato_command::Message| message.get(language).to_owned();
    let row = |cells: &[Cell], is_sum| PrintedRow {
        cells: cells.iter().map(|cell| written(cell, language)).collect(),
        is_sum,
        label: (cells.iter().zip(&table.columns))
            .position(is_name)
            .filter(|_| is_sum),
    };
    let rows = table.rows.iter();
    let rows = rows.map(|own| row(&own.cells, matches!(own.kind, RowKind::Subtotal { .. })));
    let totals = (!table.totals.is_empty()).then(|| row(&table.totals, true));
    let columns = table.columns.iter().map(|column| PrintedColumn {
        heading: column.heading(language),
        side: match column.align {
            Align::Left => Side::Left,
            Align::Center => Side::Middle,
            Align::Right => Side::Right,
        },
    });
    PrintedTable {
        title: of(&table.title),
        head: table.head.iter().map(of).collect(),
        columns: columns.collect(),
        rows: rows.chain(totals).collect(),
        notes: table.notes.iter().map(of).collect(),
    }
}

impl Session {
    /// The tables as one PDF, each on pages of its own.
    pub(crate) fn list_pages<'a>(
        &self,
        tables: impl Iterator<Item = &'a ListTable>,
        language: Language,
    ) -> Result<Vec<u8>, CommandError> {
        let paper = match language {
            Language::English => frato_drawing::Language::English,
            Language::German => frato_drawing::Language::German,
        };
        let settings = self.sheet_settings(Paper::A4, paper);
        let tables: Vec<PrintedTable> = tables.map(|table| printed(table, language)).collect();
        let pages = table_sheets(&tables, &settings).and_then(|pages| to_pdf(&pages));
        pages.map_err(|error| {
            let message = drawing_message(&error);
            refused(
                format!("The PDF could not be made: {}", message.en),
                format!("Die PDF-Datei ließ sich nicht erzeugen: {}", message.de),
            )
        })
    }
}
