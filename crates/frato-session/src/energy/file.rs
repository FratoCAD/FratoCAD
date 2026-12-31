use frato_command::Message;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::{EnergySettings, INPUTS};
use crate::params::shorten;

/// Keeps an explicit null distinguishable from the absent key of an older drawing.
pub(crate) fn present<'de, D: Deserializer<'de>>(source: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(source).map(Some)
}

impl EnergySettings {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn to_file(&self) -> Option<Value> {
        (!self.is_empty()).then(|| json!(self.0))
    }

    pub fn from_file(value: Option<Value>) -> (Self, Vec<Message>) {
        let mut settings = Self::default();
        let mut notes = Vec::new();
        let Some(value) = value else {
            return (settings, notes);
        };
        let Value::Object(object) = value else {
            notes.push(Message::new(
                "The energy inputs in the file are not an object and were left out.",
                "Die Energiewerte in der Datei sind kein Objekt und wurden weggelassen.",
            ));
            return (settings, notes);
        };
        let mut extra = 0_usize;
        for (key, value) in object {
            let input = INPUTS.iter().find(|input| input.key() == key);
            if let Some(input) = input {
                if let Some(value) = value.as_f64().filter(|value| input.limits.contains(value)) {
                    settings.0.insert(input.key(), value);
                } else {
                    notes.push(Message::new(
                        format!("Energy input {key} in the file is invalid and was left out."),
                        format!(
                            "Der Energiewert {key} in der Datei ist ungültig und wurde weggelassen."
                        ),
                    ));
                }
            } else {
                if extra < 12 {
                    let key = shorten(&key);
                    notes.push(Message::new(
                        format!("Unknown energy input {key} in the file was left out."),
                        format!("Der unbekannte Energiewert {key} in der Datei wurde weggelassen."),
                    ));
                }
                extra += 1;
            }
        }
        let more = extra.saturating_sub(12);
        if more > 0 {
            notes.push(Message::new(
                format!("{more} further unknown energy inputs were left out."),
                format!("{more} weitere unbekannte Energiewerte wurden weggelassen."),
            ));
        }
        (settings, notes)
    }
}
