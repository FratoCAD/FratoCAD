//! Read rows independently, then check hosts; file order has no meaning.
use frato_command::Message;
use serde_json::{Value, json};

use super::{Building, Mark, Target, Targets, kinds};
use crate::doc::Doc;
use crate::params::shorten;

fn read(row: &Value) -> Option<(Target, Mark)> {
    let kind = row.get("kind")?.as_str()?;
    let kind = kinds()
        .map(|p| p.name)
        .chain(["part"])
        .find(|&k| k == kind)?;
    let id = row.get("id")?.as_u64().filter(|id| *id != 0)?;
    let mark = match row.get("mark")?.as_str()? {
        "existing" => Mark::Existing,
        "demolished" => Mark::Demolished,
        _ => return None,
    };
    Some(((kind, id), mark))
}

impl Building {
    pub fn to_file(&self) -> Option<Value> {
        if self.is_empty() {
            return None;
        }
        let rows = self.0.iter().map(|(&(kind, id), mark)| {
            let word = match mark {
                Mark::Existing => "existing",
                Mark::Demolished => "demolished",
            };
            json!({"kind":kind,"id":id,"mark":word})
        });
        Some(Value::Array(rows.collect()))
    }

    pub fn from_file(value: Option<Value>, doc: &Doc) -> (Self, Vec<Message>) {
        let Some(value) = value else {
            return (Self::default(), Vec::new());
        };
        let Value::Array(rows) = value else {
            return (
                Self::default(),
                vec![Message::new(
                    "Invalid building_state list in the file; left out.",
                    "Ungültige Liste building_state in der Datei weggelassen.",
                )],
            );
        };
        let targets = Targets::of(doc);
        let mut building = Self::default();
        let mut notes = Vec::new();
        let mut skipped = 0usize;
        let mut skip = |name: String| {
            skipped += 1;
            if skipped <= 12 {
                notes.push(Message::new(
                    format!("Invalid or repeated building state, left out: {name}."),
                    format!("Ungültigen oder doppelten Bauzustand weggelassen: {name}."),
                ));
            }
        };
        for (index, row) in rows.iter().enumerate() {
            if let Some((key, mark)) = read(row)
                && targets.all.contains(&key)
                && let std::collections::btree_map::Entry::Vacant(slot) = building.0.entry(key)
            {
                slot.insert(mark);
                continue;
            }
            let word = |key| shorten(row.get(key).and_then(Value::as_str).unwrap_or("?"));
            let id = match row.get("id") {
                Some(v @ (Value::Number(_) | Value::String(_))) => shorten(&v.to_string()),
                _ => "?".into(),
            };
            skip(format!(
                "{}: {} {id} ({})",
                index + 1,
                word("kind"),
                word("mark")
            ));
        }
        for (opening, wall) in targets.host {
            if let Some(mark) = building.0.get(&opening)
                && building.0.get(&wall) != Some(mark)
            {
                building.0.remove(&opening);
                skip(format!("opening {} / wall {}", opening.1, wall.1));
            }
        }
        if skipped > 12 {
            notes.push(Message::new(
                format!("Building state rows left out: {skipped}."),
                format!("Weggelassene Zeilen zum Bauzustand: {skipped}."),
            ));
        }
        (building, notes)
    }
}
