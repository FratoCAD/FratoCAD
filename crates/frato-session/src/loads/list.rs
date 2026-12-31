//! The load plan as a list: every element with its place, and a sum for each load.

use frato_command::{Cell, Column, CommandError, Language, Message, Table};
use frato_lists::{ListTable, RowKind, TableRow};
use serde_json::Value;

use super::look::{LoadNow, basis};
use super::no_plan;
use crate::element_list::{at_least, without_elements};
use crate::session::Session;
use crate::specs::t;

/// By this name `list.export` knows it.
pub(crate) const LOAD_LIST: &str = "loads";

const fn column(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    unit: &'static str,
) -> Column {
    Column {
        key,
        label: t(en, de),
        unit,
    }
}

const COLUMNS: [Column; 15] = [
    column("load", "Load", "Ladung", ""),
    column("side", "Side", "Seite", ""),
    column("place", "Comes off as", "Kommt herunter als", ""),
    column("row", "Row or layer", "Reihe oder Lage", ""),
    column("element_number", "No.", "Nr.", ""),
    column("element", "Element", "Element", ""),
    column("length", "Along the platform", "Längs der Ladefläche", "mm"),
    column("width", "Height or width", "Höhe oder Breite", "mm"),
    column("thickness", "Thickness", "Dicke", "mm"),
    column("weight", "Weight", "Gewicht", "kg"),
    column("from_front", "From the headboard", "Ab Stirnwand", "mm"),
    column(
        "centre",
        "Centre of gravity from the headboard",
        "Schwerpunkt ab Stirnwand",
        "mm",
    ),
    column(
        "difference",
        "One side heavier by",
        "Eine Seite schwerer um",
        "kg",
    ),
    column(
        "height",
        "Height with platform",
        "Höhe mit Ladefläche",
        "mm",
    ),
    column("remark", "Remark", "Bemerkung", ""),
];

fn whole(value: f64) -> Cell {
    Cell::Number { value, decimals: 0 }
}

fn count(value: usize) -> Cell {
    Cell::Integer(i64::try_from(value).unwrap_or(i64::MAX))
}

fn text(text: impl Into<String>) -> Cell {
    let text = text.into();
    if text.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(text)
    }
}

impl LoadNow<'_> {
    fn rows(&self, number: usize, language: Language) -> Vec<TableRow> {
        let spots = self.stowed.spots.iter().zip(self.places());
        let rows = spots.filter_map(|(spot, place)| {
            let own = self.cargo.get(spot.item)?;
            let side = match (self.own.lies, spot.side) {
                (true, _) => t("lying", "liegend"),
                (_, 0) => t("left", "links"),
                _ => t("right", "rechts"),
            };
            let [long, other, thick] = own.size;
            let cells = vec![
                count(number),
                text(side.get(language)),
                count(place),
                count(spot.row + 1),
                Cell::Integer(own.number.into()),
                text(own.name.clone()),
                whole(long),
                whole(other),
                whole(thick),
                own.kg().map_or(Cell::Empty, whole),
                whole(spot.at[0]),
                Cell::Empty,
                Cell::Empty,
                Cell::Empty,
                Cell::Empty,
            ];
            Some(TableRow {
                kind: RowKind::Data,
                cells,
                elements: own.parts.iter().map(|id| id.0).collect(),
            })
        });
        rows.collect()
    }

    fn sum(&self, language: Language) -> Vec<Cell> {
        let vehicle = self.vehicle();
        let mut remarks = vec![vehicle.title(language).to_owned()];
        remarks.extend(self.remarks.iter().map(|own| own.get(language).to_owned()));
        let mut cells = vec![Cell::Empty; COLUMNS.len()];
        let sums = [
            ("load", text(format!("Σ {}", self.stowed.spots.len()))),
            // The first of the remarks says that it is the least if something in it is not known.
            ("weight", self.kg().map_or(Cell::Empty, whole)),
            ("centre", self.centre().map_or(Cell::Empty, whole)),
            (
                "difference",
                self.weight_difference().map_or(Cell::Empty, whole),
            ),
            ("height", whole(self.stowed.height)),
            ("remark", text(remarks.join("; "))),
        ];
        put(&mut cells, sums);
        cells
    }
}

fn put<const N: usize>(cells: &mut [Cell], sums: [(&str, Cell); N]) {
    for (key, cell) in sums {
        let at = COLUMNS.iter().position(|column| column.key == key);
        if let Some(slot) = at.and_then(|at| cells.get_mut(at)) {
            *slot = cell;
        }
    }
}

impl Session {
    /// The list, the plan as data, and what is to be said of it.
    pub(crate) fn load_table(
        &self,
        language: Language,
    ) -> Result<(ListTable, Value, Vec<Message>), CommandError> {
        let cargo = self.cargo_of_plan()?;
        let plan = &self.history.state().loads;
        let now = plan.now(&cargo, !self.history.state().building.is_empty());
        let mut rows = Vec::new();
        let (mut elements, mut weight) = (0, None);
        let mut unweighed: Vec<u32> = Vec::new();
        for (number, load) in (1..).zip(&now.loads) {
            let first = rows.len();
            rows.extend(load.rows(number, language));
            elements += load.stowed.spots.len();
            if let Some(own) = load.kg() {
                weight = Some(weight.unwrap_or(0.0) + own);
            }
            unweighed.extend(&load.unweighed);
            rows.push(TableRow {
                kind: RowKind::Subtotal { first, level: 0 },
                cells: load.sum(language),
                elements: Vec::new(),
            });
        }
        let mut totals = Vec::new();
        unweighed.sort_unstable();
        if !rows.is_empty() {
            totals = vec![Cell::Empty; COLUMNS.len()];
            let least = weight.and_then(|_| at_least(&unweighed, language));
            let sums = [
                ("remark", text(least.unwrap_or_default())),
                ("load", text(format!("Σ {elements}"))),
                ("weight", weight.map_or(Cell::Empty, whole)),
            ];
            put(&mut totals, sums);
        }
        // The kinds of the cells decide how the columns are set.
        let table = Table {
            columns: COLUMNS.to_vec(),
            rows: rows.iter().map(|row| row.cells.clone()).collect(),
            totals,
        };
        let mut table = ListTable::from(&table);
        table.title = Message::new("Load plan", "Verladeplan");
        let mut notes = now.notes();
        let omitted = self.history.state().purchases().1;
        table.notes.extend(omitted.clone());
        notes.extend(omitted);
        let kit = self.kit_note();
        table.notes.extend(kit.clone());
        notes.extend(kit);
        if plan.is_empty() {
            notes.push(no_plan());
        } else {
            table.notes.extend(without_elements(&unweighed));
            table.notes.extend(now.changes.iter().cloned());
            let basis = basis(&now.loads);
            table.notes.extend(basis.iter().cloned());
            notes.extend(basis);
        }
        table.rows = rows;
        Ok((table, now.value(), notes))
    }
}
