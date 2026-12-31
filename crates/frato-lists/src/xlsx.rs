//! `.xlsx` output with real numbers, widths, a frozen header row and subtotal formulas.

use std::collections::{HashMap, HashSet};

use frato_command::{Cell, Language};
use rust_xlsxwriter::{
    Color, DocProperties, Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet,
    XlsxError,
};

use crate::error::{ListError, Result};
use crate::table::{Align, ListTable, RowKind};

const MAX_ROWS: usize = 1_000_000;
const MAX_COLUMNS: usize = 200;
/// Longest text an Excel cell holds.
const MAX_TEXT: usize = 32_767;

fn xlsx_error(error: XlsxError) -> ListError {
    ListError::Xlsx(error.to_string())
}

/// Column letters of a zero based column: 0 is `A`, 27 is `AB`.
fn letters(mut column: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(char::from(b'A' + (column % 26) as u8));
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    out.iter().rev().collect()
}

fn align(a: Align) -> FormatAlign {
    match a {
        Align::Left => FormatAlign::Left,
        Align::Right => FormatAlign::Right,
        Align::Center => FormatAlign::Center,
    }
}

fn number_format(decimals: Option<u8>) -> Option<String> {
    decimals.map(|d| {
        if d == 0 {
            "0".to_owned()
        } else {
            format!("0.{}", "0".repeat(usize::from(d)))
        }
    })
}

fn format(a: Align, number: &Option<String>, bold: bool, top: bool) -> Format {
    let mut f = Format::new().set_align(align(a));
    if let Some(n) = number {
        f = f.set_num_format(n);
    }
    if bold {
        f = f.set_bold();
    }
    if top {
        f = f.set_border_top(FormatBorder::Thin);
    }
    f
}

fn sheet_name(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        .take(MOST_IN_NAME)
        .collect();
    let cleaned = cleaned.trim_matches('\'').trim().to_owned();
    if cleaned.is_empty() {
        "List".to_owned()
    } else {
        cleaned
    }
}

fn truncated(text: &str) -> String {
    text.chars().take(MAX_TEXT).collect()
}

fn shown_len(cell: &Cell) -> usize {
    match cell {
        Cell::Empty => 0,
        Cell::Text(t) => t.chars().count(),
        Cell::Integer(i) => i.to_string().len(),
        Cell::Number { value, decimals } => format!("{:.*}", usize::from(*decimals), value).len(),
    }
}

/// Most characters of the name of a sheet.
const MOST_IN_NAME: usize = 31;

/// The names of the sheets of one file. Excel takes none twice, whatever the case, nor its own `History`.
fn sheet_names<'a>(titles: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut taken = HashSet::from(["history".to_owned()]);
    let mut names = Vec::new();
    for title in titles {
        let first = sheet_name(title);
        let mut name = first.clone();
        let mut count = 1_usize;
        while !taken.insert(name.to_lowercase()) {
            count += 1;
            let tail = format!(" ({count})");
            let room = MOST_IN_NAME.saturating_sub(tail.chars().count());
            name = first.chars().take(room).chain(tail.chars()).collect();
        }
        names.push(name);
    }
    names
}

/// Writes the table as an xlsx file. Numbers are numbers, text is always text (also `=1+1`), the
/// header row is frozen, and subtotal and total rows of summing columns are `SUBTOTAL` formulas
/// with their value stored. There are no macros, links or external references.
pub fn to_xlsx(table: &ListTable, language: Language) -> Result<Vec<u8>> {
    let title = table.title.get(language);
    to_xlsx_book(title, &[(title.to_owned(), table)], language)
}

/// The same for several tables, each on a sheet of its own with the name before it.
pub fn to_xlsx_book(
    title: &str,
    tables: &[(String, &ListTable)],
    language: Language,
) -> Result<Vec<u8>> {
    let mut book = Workbook::new();
    book.set_properties(&DocProperties::new().set_title(truncated(title)));
    let names = sheet_names(tables.iter().map(|(name, _)| name.as_str()));
    for ((_, table), name) in tables.iter().zip(names) {
        let sheet = book.add_worksheet();
        sheet.set_name(name).map_err(xlsx_error)?;
        write_sheet(sheet, table, language)?;
    }
    book.save_to_buffer().map_err(xlsx_error)
}

fn write_sheet(sheet: &mut Worksheet, table: &ListTable, language: Language) -> Result<()> {
    // Under the head one line stays free.
    let top = match table.head.len() {
        0 => 0,
        lines => lines + 1,
    };
    if top + table.rows.len() + table.notes.len() + 3 > MAX_ROWS {
        return Err(ListError::TooLarge("rows for xlsx"));
    }
    let line = |row: usize| u32::try_from(row).map_err(|_| ListError::TooLarge("rows for xlsx"));
    if table.columns.len() > MAX_COLUMNS {
        return Err(ListError::TooLarge("columns for xlsx"));
    }
    let all: Vec<&[Cell]> = table.all_rows().collect();
    for (row, text) in table.head.iter().enumerate() {
        let bold = Format::new().set_bold();
        sheet
            .write_string_with_format(line(row)?, 0, truncated(text.get(language)), &bold)
            .map_err(xlsx_error)?;
    }
    let header_fill = Color::RGB(0x00E8_E8E8);
    for (c, column) in table.columns.iter().enumerate() {
        let col = u16::try_from(c).map_err(|_| ListError::TooLarge("columns for xlsx"))?;
        let decimals = all
            .iter()
            .filter_map(|row| row.get(c))
            .filter_map(|cell| match cell {
                Cell::Number { decimals, .. } => Some(*decimals),
                _ => None,
            })
            .max();
        let integers = all
            .iter()
            .filter_map(|row| row.get(c))
            .any(|cell| matches!(cell, Cell::Integer(_)));
        let usual = decimals.or(integers.then_some(0));
        let format_of = |cell: &Cell, summary: bool| {
            // Each number has its own decimals; a whole one stands like the others of its column.
            let decimals = match cell {
                Cell::Number { decimals, .. } => Some(*decimals),
                _ => usual,
            };
            format(column.align, &number_format(decimals), summary, summary)
        };
        let mut formats: HashMap<(Option<u8>, bool), Format> = HashMap::new();
        let head = format(column.align, &None, true, false)
            .set_border_bottom(FormatBorder::Thin)
            .set_background_color(header_fill);

        let heading = column.heading(language);
        let width = column.width.unwrap_or_else(|| {
            let content = all
                .iter()
                .filter_map(|row| row.get(c))
                .map(shown_len)
                .max()
                .unwrap_or(0);
            (heading.chars().count().max(content) as f64 + 2.0).clamp(6.0, 60.0)
        });
        sheet.set_column_width(col, width).map_err(xlsx_error)?;
        sheet
            .write_string_with_format(line(top)?, col, truncated(&heading), &head)
            .map_err(xlsx_error)?;

        let letter = letters(c);
        let mut write = |row_index: usize, cell: &Cell, kind: Option<RowKind>| -> Result<()> {
            let r = line(top + row_index + 1)?;
            let summary = kind.is_none_or(|k| k != RowKind::Data);
            let decimals = match cell {
                Cell::Number { decimals, .. } => Some(*decimals),
                _ => None,
            };
            let f = &*formats
                .entry((decimals, summary))
                .or_insert_with(|| format_of(cell, summary));
            // Excel rows count from 1 and the header takes row 1.
            let range = match kind {
                Some(RowKind::Subtotal { first, .. }) => {
                    Some((top + first + 2, top + row_index + 1))
                }
                None => Some((top + 2, top + row_index + 1)),
                Some(RowKind::Data) => None,
            };
            match cell {
                Cell::Empty if summary => {
                    sheet.write_blank(r, col, f).map_err(xlsx_error)?;
                }
                Cell::Empty => {}
                Cell::Text(t) => {
                    sheet
                        .write_string_with_format(r, col, truncated(t), f)
                        .map_err(xlsx_error)?;
                }
                Cell::Integer(_) | Cell::Number { .. } => {
                    let value = match cell {
                        Cell::Integer(i) => *i as f64,
                        Cell::Number { value, .. } => *value,
                        _ => 0.0,
                    };
                    if !value.is_finite() {
                        sheet.write_blank(r, col, f).map_err(xlsx_error)?;
                    } else if let (true, Some((a, b))) = (column.sums && summary, range)
                        && b >= a
                    {
                        let formula = Formula::new(format!("SUBTOTAL(9,{letter}{a}:{letter}{b})"))
                            .set_result(value.to_string());
                        sheet
                            .write_formula_with_format(r, col, formula, f)
                            .map_err(xlsx_error)?;
                    } else {
                        sheet
                            .write_number_with_format(r, col, value, f)
                            .map_err(xlsx_error)?;
                    }
                }
            }
            Ok(())
        };
        for (i, row) in table.rows.iter().enumerate() {
            if let Some(cell) = row.cells.get(c) {
                write(i, cell, Some(row.kind))?;
            }
        }
        if let Some(cell) = table.totals.get(c) {
            write(table.rows.len(), cell, None)?;
        }
    }
    // One line free after the header, the rows and the totals. A note runs over the empty cells beside it.
    for (place, note) in table.notes.iter().enumerate() {
        let row = line(top + table.rows.len() + 3 + place)?;
        sheet
            .write_string(row, 0, truncated(note.get(language)))
            .map_err(xlsx_error)?;
    }
    sheet
        .set_freeze_panes(line(top + 1)?, 0)
        .map_err(xlsx_error)?;
    if top > 0 {
        // Head and headings on every page that is printed.
        sheet.set_repeat_rows(0, line(top)?).map_err(xlsx_error)?;
    }
    Ok(())
}
