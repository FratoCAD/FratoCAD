//! What the properties say about bolts, screws and steel parts on a plan: how they are shown, and which distances stand
//! beside them.

use egui::Ui;
use frato_command::Text;
use serde_json::{Map, Value, json};

use super::dimension_values::{Answers, choose, common};
use super::{Act, Around, Board};
use crate::inspector::{note, section};
use crate::prompt::Request;

const FASTENERS: Text = Text::new("Fasteners", "Verbindungsmittel");
const SHOWN: Text = Text::new("Shown as", "Darstellung");
const DISTANCES: Text = Text::new("Distances", "Abstände");
const OF_CHOSEN: Text = Text::new(
    "Shown as goes for the chosen ones, the distances for the whole plan.",
    "Die Darstellung gilt für die gewählten, die Abstände für den ganzen Plan.",
);
const LOOKS: Answers = &[
    ("symbol", Text::new("Symbols", "Zeichen")),
    ("true", Text::new("True shape", "Wahre Form")),
    ("none", Text::new("Not shown", "Aus")),
];
const SHEATHING: Text = Text::new("Sheathing", "Beplankung");
const ROWS: Answers = &[
    ("none", Text::new("Not shown", "Aus")),
    ("rows", Text::new("Rows", "Reihen")),
];
const MEASURES: Answers = &[
    ("no", Text::new("None", "Keine")),
    ("groups", Text::new("Groups", "Gruppen")),
    ("each", Text::new("Each one", "Jedes")),
];

/// Whether a key is that of the fasteners of a joint or of a label of theirs.
pub(super) fn is_fastener(key: &str) -> bool {
    key.contains("/fasten")
}

impl Board {
    /// How the plan shows its fasteners, or how the chosen ones are shown.
    pub(super) fn about_fasteners(&self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        let chosen = self.chosen();
        if !chosen.iter().all(|key| is_fastener(key)) {
            return;
        }
        section(ui, FASTENERS.get(around.language), around.theme);
        let mut set = |name: &str, value: &str, things: &[String]| {
            let mut params = Map::new();
            params.insert("drawing".to_owned(), json!(self.open));
            params.insert(name.to_owned(), json!(value));
            if !things.is_empty() {
                params.insert("things".to_owned(), json!(things));
            }
            acts.push(Act::Run(Request {
                id: "drawing.edit",
                params: Value::Object(params),
            }));
        };
        let about = &self.about;
        let look = if chosen.is_empty() {
            about.look.as_deref()
        } else {
            common(about.rows.iter().map(|row| row.look.as_deref())).flatten()
        };
        if let Some(look) = choose(ui, (SHOWN, LOOKS), look, around) {
            set("fasteners", look, chosen);
        }
        let measured = about.measured.as_deref();
        if let Some(measured) = choose(ui, (DISTANCES, MEASURES), measured, around) {
            set("fasteners_measured", measured, &[]);
        }
        if let Some(value) = choose(ui, (SHEATHING, ROWS), about.sheathing.as_deref(), around) {
            set("sheathing", value, &[]);
        }
        if !chosen.is_empty() {
            note(ui, OF_CHOSEN.get(around.language), around.theme);
        }
    }
}
