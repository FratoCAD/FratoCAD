//! The room list: what every room measures, storey by storey. Specification: `docs/specs/rooms.md`, section 5.

use frato_command::{Cell, Column, CommandError, Language, Message, Table};
use frato_lists::ListTable;
use serde_json::{Value, json};

use crate::room_names::{
    cubic_metres, gap_values, room_value, say_astray, say_volumes, square_metres, volume_sum,
    volume_value,
};
use crate::rooms::{Measured, Room};
use crate::session::Session;
use crate::specs::t;
use crate::storey_names::is_same;

/// Its key among the lists.
pub(crate) const ROOM_LIST: &str = "rooms";

const COLUMNS: [Column; 11] = [
    column("storey", "Storey", "Geschoss", ""),
    column("number", "Number", "Nummer", ""),
    column("name", "Name", "Name", ""),
    column("area", "Area", "Fläche", "m²"),
    column("circumference", "Circumference", "Umfang", "m"),
    column("clear", "Clear height", "Lichte Höhe", "m"),
    column("clear_most", "Greatest height", "Größte Höhe", "m"),
    column("high", "2 m and higher", "Ab 2 m Höhe", "m²"),
    column("half", "From 1 to 2 m", "Von 1 bis 2 m", "m²"),
    column("low", "Below 1 m", "Unter 1 m", "m²"),
    column("volume", "Volume", "Volumen", "m³"),
];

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

fn hundredths(value: f64) -> Cell {
    Cell::Number { value, decimals: 2 }
}

fn volume(value: Option<f64>) -> Cell {
    value.map_or(Cell::Empty, hundredths)
}

fn row(storey: &str, room: &Room, measured: &Measured, language: Language) -> Vec<Cell> {
    let area = |area: f64| hundredths(square_metres(area));
    let height = |at: usize| {
        let height = measured.clear.and_then(|heights| heights.get(at).copied());
        height.map_or(Cell::Empty, |height| hundredths(height / 1000.0))
    };
    let [high, half, low] = measured.by_height();
    vec![
        Cell::Text(storey.to_owned()),
        Cell::Integer(i64::try_from(room.number).unwrap_or(i64::MAX)),
        Cell::Text(room.title(language)),
        area(measured.floor.area()),
        hundredths(room.outline.girth() / 1000.0),
        height(0),
        height(1),
        area(high),
        area(half),
        area(low),
        volume(measured.volume.whole().map(cubic_metres)),
    ]
}

impl Session {
    /// The rooms of a storey or of all, the same for a caller that reads no table, and what is to be said.
    pub(crate) fn room_table(
        &self,
        storey: Option<&str>,
        language: Language,
    ) -> Result<(ListTable, Value, Vec<Message>), CommandError> {
        let only = storey.map(str::trim).filter(|name| !name.is_empty());
        let rooms = self.rooms();
        // An attic without walls has a name in each language, and no parts.
        let is_meant = |room: &Room| {
            let storey = rooms.storeys.get(room.storey);
            only.is_none_or(|only| {
                storey.is_some_and(|own| is_same(&own.name.en, only) || is_same(&own.name.de, only))
            })
        };
        if !rooms.rooms.iter().any(is_meant) {
            // Says which storeys there are if this is none.
            self.parts_of_storey(storey)?;
        }
        let name = |room: &Room| {
            let storey = rooms.storeys.get(room.storey);
            storey.map_or("", |own| own.name.get(language))
        };
        let meant = rooms.rooms.iter();
        let meant: Vec<&Room> = meant.filter(|room| is_meant(room)).collect();
        let measured = self.measured(meant.iter().copied());
        let lines = || meant.iter().copied().zip(&measured);
        let mut sums = [0.0; 4];
        for (_, own) in lines() {
            let [high, half, low] = own.by_height();
            for (sum, area) in sums.iter_mut().zip([own.floor.area(), high, half, low]) {
                *sum += square_metres(area);
            }
        }
        let [all, high, half, low] = sums.map(hundredths);
        let rows = lines().map(|(room, own)| row(name(room), room, own, language));
        let none = || Cell::Empty;
        let totals = vec![
            Cell::Text(format!("Σ {}", meant.len())),
            none(),
            none(),
            all,
            none(),
            none(),
            none(),
            high,
            half,
            low,
            volume(volume_sum(&measured)),
        ];
        let table = Table {
            columns: COLUMNS.to_vec(),
            rows: rows.collect(),
            totals: if meant.is_empty() { Vec::new() } else { totals },
        };
        let mut table = ListTable::from(&table);
        table.title = Message::new("Rooms", "Räume");
        // Whoever has only the list in hand has to see which rooms the sum leaves out.
        table.notes = say_volumes(&lines().collect::<Vec<_>>());
        let mut notes = table.notes.clone();
        if meant.is_empty() {
            notes.push(Message::new(
                "No walls close in a room.",
                "Keine Wände umschließen einen Raum.",
            ));
        }
        notes.extend(rooms.say_missing());
        notes.extend(say_astray(&rooms));
        let values = lines().map(|(room, own)| room_value(&rooms, room, own));
        let value = json!({
            "rooms": values.collect::<Vec<_>>(),
            "volume": volume_value(&measured),
            "gaps": gap_values(&rooms),
        });
        Ok((table, value, notes))
    }
}
