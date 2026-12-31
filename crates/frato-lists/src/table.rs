use frato_command::{Cell, Language, Message, Table, number};

/// How a column is aligned in output that has alignment (xlsx, PDF, the window).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Right,
    Center,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableColumn {
    /// Stable key for exports and settings.
    pub key: String,
    pub label: Message,
    /// For example `mm`, or empty.
    pub unit: String,
    pub align: Align,
    /// The column adds up: subtotal and total rows may be formulas over it.
    pub sums: bool,
    /// Width in characters; `None` lets the writer decide from the content.
    pub width: Option<f64>,
}

impl TableColumn {
    /// The heading with its unit, in one language: `Length [mm]`.
    pub fn heading(&self, language: Language) -> String {
        let label = self.label.get(language);
        if self.unit.is_empty() {
            label.to_owned()
        } else {
            format!("{label} [{}]", self.unit)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Data,
    /// The sum of the summing columns over the rows from index `first` up to this row. Subtotals of
    /// deeper `level`s lie inside and are not counted twice.
    Subtotal {
        first: usize,
        level: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableRow {
    pub kind: RowKind,
    pub cells: Vec<Cell>,
    /// The parts this row stands for; empty if the table does not say.
    pub elements: Vec<u64>,
}

/// A plain table: what the CSV and xlsx writers take, and what a PDF writer or the window can use
/// later. Cells hold unrounded values; `decimals` tells how to show them.
#[derive(Debug, Clone, PartialEq)]
pub struct ListTable {
    pub title: Message,
    /// What the list belongs to, such as the project; each is a line of its own over the headings.
    pub head: Vec<Message>,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<TableRow>,
    /// One cell per column, or empty if the list has no totals.
    pub totals: Vec<Cell>,
    /// What holds for the whole list; each is a line of its own under it.
    pub notes: Vec<Message>,
}

impl Default for ListTable {
    fn default() -> Self {
        Self {
            title: Message::new("List", "Liste"),
            head: Vec::new(),
            columns: Vec::new(),
            rows: Vec::new(),
            totals: Vec::new(),
            notes: Vec::new(),
        }
    }
}

impl ListTable {
    /// The table for a window or on paper: a weight that leaves parts out says so itself, `mind. 551,7`, and the column
    /// that counts them for the files is gone. Such a weight has at most so many decimals.
    #[must_use]
    pub fn for_reading(mut self, language: Language, decimals: u8) -> Self {
        let place = |key: &str| self.columns.iter().position(|column| column.key == key);
        let (Some(weight), Some(lacks)) = (place("weight"), place("unweighed")) else {
            return self;
        };
        let least = match language {
            Language::English => "at least",
            Language::German => "mind.",
        };
        let cells = self.rows.iter_mut().map(|row| &mut row.cells);
        for cells in cells.chain([&mut self.totals]) {
            let is_partly = matches!(cells.get(lacks), Some(Cell::Integer(count)) if *count > 0);
            if let Some(cell) = cells.get_mut(weight).filter(|_| is_partly)
                && let Cell::Number {
                    value,
                    decimals: own,
                } = cell
            {
                let shown = number(*value, usize::from(decimals.min(*own)), language);
                *cell = Cell::Text(format!("{least} {shown}"));
            }
            if lacks < cells.len() {
                cells.remove(lacks);
            }
        }
        self.columns.remove(lacks);
        self
    }

    /// Data and subtotal rows, then the totals row if there is one.
    pub(crate) fn all_rows(&self) -> impl Iterator<Item = &[Cell]> {
        self.rows
            .iter()
            .map(|row| row.cells.as_slice())
            .chain((!self.totals.is_empty()).then_some(self.totals.as_slice()))
    }
}

/// Whether the total of a column is what its rows add up to, as far as it shows, and not a largest value or a sum of
/// something else: only then may Excel add it up anew.
fn is_sum(table: &Table, index: usize) -> bool {
    let number = |cell: &Cell| match cell {
        Cell::Integer(value) => Some(*value as f64),
        Cell::Number { value, .. } => Some(*value),
        _ => None,
    };
    let cell = table.totals.get(index);
    let Some(total) = cell.and_then(number) else {
        return false;
    };
    let shown = match cell {
        Some(Cell::Number { decimals, .. }) => 0.5 * 10_f64.powi(-i32::from(*decimals)),
        _ => 0.0,
    };
    let rows = table.rows.iter().filter_map(|row| number(row.get(index)?));
    (rows.sum::<f64>() - total).abs() <= shown.max(1e-9 * total.abs())
}

impl From<&Table> for ListTable {
    fn from(table: &Table) -> Self {
        let columns = table
            .columns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                let numeric = table
                    .rows
                    .iter()
                    .filter_map(|row| row.get(index))
                    .find(|cell| !matches!(cell, Cell::Empty))
                    .is_some_and(|cell| matches!(cell, Cell::Integer(_) | Cell::Number { .. }));
                TableColumn {
                    key: column.key.to_owned(),
                    label: Message::from(column.label),
                    unit: column.unit.to_owned(),
                    align: if numeric { Align::Right } else { Align::Left },
                    sums: is_sum(table, index),
                    width: None,
                }
            })
            .collect();
        Self {
            title: Message::new("List", "Liste"),
            head: Vec::new(),
            columns,
            rows: table
                .rows
                .iter()
                .map(|cells| TableRow {
                    kind: RowKind::Data,
                    cells: cells.clone(),
                    elements: Vec::new(),
                })
                .collect(),
            totals: table.totals.clone(),
            notes: Vec::new(),
        }
    }
}
