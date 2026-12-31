//! What the properties say about dimensions that somebody put on a plan, and about how lengths are written on all of it.
//! The session is asked by a command, so there is one place that knows what a dimension has.

use std::mem;

use egui::{Ui, vec2};
use frato_command::{CommandHost, Text};
use serde_json::{Map, Value, json};

use super::fasteners::is_fastener;
use super::{Act, Around, Board, Place};
use crate::format;
use crate::inspector::{fact, labelled, note, section};
use crate::prompt::Request;
use crate::theme::{size, space};
use crate::widgets::{self, FieldLook};

const VALUES: Text = Text::new("Values of the dimension", "Werte des Maßes");
const BEFORE: Text = Text::new("Before", "Davor");
const AFTER: Text = Text::new("After", "Dahinter");
const ROUND: Text = Text::new("Rounded to", "Gerundet auf");
const UNIT: Text = Text::new("Unit", "Einheit");
const SHOWS: Text = Text::new("Shows", "Zeigt");
const MEASURES: Text = Text::new("Measures", "Misst");
const ALONG: Text = Text::new("Along", "Entlang");
const FROM_MODEL: Text = Text::new(
    "The number always comes from the model.",
    "Die Zahl kommt immer aus dem Modell.",
);
const ON_TIMBER: Text = Text::new("On the timber", "Am Holz");
const IS_SHORTENED: Text = Text::new(
    "In this view it is seen at a slant and so shorter. The number on the plan is that of the view.",
    "In dieser Ansicht ist es schräg zu sehen und deshalb verkürzt. Die Zahl auf dem Plan ist die der Ansicht.",
);
const PULL: Text = Text::new(
    "Pull a white square to put its point elsewhere.",
    "Zieh an einem weißen Quadrat, um den Punkt zu versetzen.",
);
const ADD_PLACE: Text = Text::new("Add places …", "Stellen dazunehmen …");
const DROP_PLACE: Text = Text::new("Take out places …", "Stellen herausnehmen …");
const TAKE_OFF: Text = Text::new("Take off the plan", "Vom Plan nehmen");
const DIMENSIONS: Text = Text::new("Dimensions on this plan", "Maße auf diesem Plan");
const PUT: [(Text, &str); 4] = [
    (Text::new("Dimension", "Maß"), "drawing.dimension"),
    (Text::new("Angle", "Winkel"), "drawing.angle"),
    (Text::new("Diameter", "Durchmesser"), "drawing.diameter"),
    (Text::new("Height", "Höhenkote"), "drawing.level"),
];
/// The text of a field where the chosen ones differ.
const MANY: Text = Text::new("differs", "verschieden");

/// An answer to choose from: what the session calls it, and how it reads.
pub(super) type Answers = &'static [(&'static str, Text)];

const UNITS: Answers = &[
    ("usual", Text::new("as usual", "wie üblich")),
    ("mm", Text::new("mm", "mm")),
    ("cm", Text::new("cm", "cm")),
    ("m", Text::new("m", "m")),
];
const SHOW: Answers = &[
    ("each", Text::new("Single values", "Einzelmaße")),
    ("running", Text::new("Running sum", "Laufende Summe")),
    ("both", Text::new("Both", "Beides")),
];
const KINDS: Answers = &[
    ("chain", Text::new("Each distance", "Jeden Abstand")),
    ("overall", Text::new("End to end", "Von Ende zu Ende")),
];
const WAYS: Answers = &[
    ("level", Text::new("Level", "Waagerecht")),
    ("upright", Text::new("Upright", "Senkrecht")),
    (
        "straight",
        Text::new("First to last point", "Vom ersten zum letzten Punkt"),
    ),
    (
        "square",
        Text::new("Square to the edge", "Rechtwinklig zur Kante"),
    ),
];
/// What a length can be rounded to, in mm. 0 leaves it to the rule above.
const STEPS: [(f64, Text); 6] = [
    (0.0, Text::new("as usual", "wie üblich")),
    (0.1, Text::new("0.1 mm", "0,1 mm")),
    (0.5, Text::new("0.5 mm", "0,5 mm")),
    (1.0, Text::new("1 mm", "1 mm")),
    (5.0, Text::new("5 mm", "5 mm")),
    (10.0, Text::new("10 mm", "10 mm")),
];

/// A chosen thing as `drawing.things` says it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Row {
    pub key: String,
    kind: String,
    /// What it measures, on the paper.
    pub points: Vec<Place>,
    /// The places on the line of a chain that were taken out of it.
    pub dropped: Vec<Place>,
    /// What it measures on the timber, if it is seen shortened.
    true_sizes: Vec<f64>,
    /// Null for what the program draws.
    pub values: Value,
    /// How the plan shows it, if these are fasteners or their label.
    pub look: Option<String>,
}

impl Row {
    fn of(value: &Value) -> Option<Self> {
        let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
        let places = |name: &str| {
            let places = value.get(name).and_then(Value::as_array);
            let places = places.into_iter().flatten();
            let places = places.map(|own| serde_json::from_value::<Place>(own.clone()));
            places.filter_map(Result::ok).collect::<Vec<Place>>()
        };
        let sizes = value.get("true_sizes").and_then(Value::as_array);
        Some(Self {
            key: text("key")?,
            kind: text("kind").unwrap_or_default(),
            points: places("points"),
            dropped: places("dropped"),
            true_sizes: sizes
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect(),
            values: value.get("values").cloned().unwrap_or_default(),
            look: text("fasteners"),
        })
    }

    pub fn is_by_hand(&self) -> bool {
        self.values.is_object()
    }

    pub fn is(&self, kind: &str) -> bool {
        self.values.get("kind").and_then(Value::as_str) == Some(kind)
    }

    /// Whether places can be added and taken out.
    pub fn is_chain(&self) -> bool {
        self.is("dimension") || self.kind == "chain"
    }

    pub fn word<'a>(&'a self, path: &str, usual: &'a str) -> &'a str {
        let value = self.values.pointer(path);
        value.and_then(Value::as_str).unwrap_or(usual)
    }

    fn step(&self) -> f64 {
        let step = self.values.pointer("/text/step");
        step.and_then(Value::as_f64).unwrap_or_default()
    }
}

/// What the session said about the chosen things, and what somebody types about them.
#[derive(Default)]
pub(super) struct About {
    /// The plan, the revision of its sheet and the keys that it is about.
    of: Option<(u64, u64, Vec<String>)>,
    pub rows: Vec<Row>,
    /// How lengths are written on the whole plan.
    step: f64,
    unit: Option<String>,
    /// How it shows its fasteners, and which of their distances.
    pub look: Option<String>,
    pub measured: Option<String>,
    pub sheathing: Option<String>,
    /// The texts before and after the number, as they stand in the fields.
    typed: [String; 2],
}

/// What is said alike of all, if it is.
pub(super) fn common<T: PartialEq>(mut all: impl Iterator<Item = T>) -> Option<T> {
    let first = all.next()?;
    all.all(|other| other == first).then_some(first)
}

impl About {
    pub fn look(
        &mut self,
        host: &mut dyn CommandHost,
        (open, revision): (u64, u64),
        keys: &[String],
    ) {
        let now = (open, revision, keys.to_vec());
        if self.of.as_ref() == Some(&now) {
            return;
        }
        self.of = Some(now);
        self.rows.clear();
        // The keys of a few, and otherwise only what was put there by hand.
        let find = match keys {
            [key] => key.as_str(),
            [_, ..] if keys.iter().all(|key| is_fastener(key)) => "/fasten",
            _ => "own/",
        };
        let asked = json!({ "drawing": open, "find": find });
        let Ok(outcome) = host.execute("drawing.things", &asked) else {
            return;
        };
        let rows = outcome.value.get("things").and_then(Value::as_array);
        let rows = rows.into_iter().flatten().filter_map(Row::of);
        self.rows = rows.filter(|row| keys.contains(&row.key)).collect();
        let said = |name: &str| outcome.value.get(name);
        self.step = said("round").and_then(Value::as_f64).unwrap_or_default();
        let text = |name: &str| said(name).and_then(Value::as_str).map(str::to_owned);
        self.unit = text("unit");
        self.look = text("fasteners");
        self.measured = text("fasteners_measured");
        self.sheathing = text("sheathing");
        self.typed = self.texts().map(Option::unwrap_or_default);
    }

    /// Whether the rows are those of these things. They are read a little after something is chosen.
    pub fn is_of(&self, keys: &[String]) -> bool {
        self.of.as_ref().is_some_and(|of| of.2 == keys)
    }

    /// The texts before and after the number, as far as all have the same.
    fn texts(&self) -> [Option<String>; 2] {
        ["/text/before", "/text/after"].map(|path| {
            let texts = self.rows.iter().map(|row| row.word(path, ""));
            common(texts).map(str::to_owned)
        })
    }
}

/// A list to choose from, with a label. Returns what was chosen anew.
pub(super) fn choose(
    ui: &mut Ui,
    (label, answers): (Text, &[(&'static str, Text)]),
    on: Option<&str>,
    Around { theme, language }: Around<'_>,
) -> Option<&'static str> {
    let labels: Vec<&str> = answers.iter().map(|(_, text)| text.get(language)).collect();
    let on = on.and_then(|on| answers.iter().position(|(key, _)| *key == on));
    let label = label.get(language);
    let clicked = labelled(ui, label, theme, |ui| {
        let width = (ui.available_width() - space::L).max(size::FIELD);
        widgets::dropdown(ui, theme, label, &labels, on, width)
    });
    answers.get(clicked?).map(|(key, _)| *key)
}

/// The rounding in the same way.
fn choose_step(ui: &mut Ui, on: Option<f64>, around: Around<'_>) -> Option<f64> {
    let Around { theme, language } = around;
    let labels = STEPS.map(|(_, text)| text.get(language));
    let on = on.and_then(|on| STEPS.iter().position(|(step, _)| (step - on).abs() < 1e-9));
    let label = ROUND.get(language);
    let clicked = labelled(ui, label, theme, |ui| {
        let width = (ui.available_width() - space::L).max(size::FIELD);
        widgets::dropdown(ui, theme, label, &labels, on, width)
    });
    STEPS.get(clicked?).map(|(step, _)| *step)
}

pub(super) fn with(mut params: Map<String, Value>, name: &str, value: Value) -> Value {
    params.insert(name.to_owned(), value);
    Value::Object(params)
}

/// Buttons one below the other. Returns the place of the one that was clicked.
pub(super) fn buttons(
    ui: &mut Ui,
    labels: &[Text],
    Around { theme, language }: Around<'_>,
) -> Option<usize> {
    let mut clicked = None;
    for (index, label) in labels.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.add_space(space::L - ui.spacing().item_spacing.x);
            if widgets::text_button(ui, theme, label.get(language), None, false).clicked() {
                clicked = Some(index);
            }
        });
    }
    clicked
}

impl Board {
    /// Whether everything that is chosen was put there by hand or belongs to such a dimension.
    fn by_hand(&self) -> bool {
        let count = self
            .about
            .rows
            .iter()
            .filter(|row| row.is_by_hand())
            .count();
        count > 0 && count == self.meant().len()
    }

    /// Whether a key is that of something that somebody put there, and not of one of its values.
    pub(super) fn is_own(key: &str) -> bool {
        let number = key.strip_prefix("own/");
        number.is_some_and(|number| !number.contains('/'))
    }

    /// The values of dimensions that somebody put there, and what can be done with them and with a chain of the
    /// program.
    pub(super) fn about_dimensions(
        &mut self,
        ui: &mut Ui,
        around: Around<'_>,
        acts: &mut Vec<Act>,
    ) {
        let Around { theme, language } = around;
        let is_chain = self.about.rows.iter().all(Row::is_chain) && self.about.rows.len() == 1;
        if self.by_hand() {
            let drawn = self.about.rows.iter().filter(|row| row.is_drawn());
            match drawn.count() {
                0 => {
                    section(ui, VALUES.get(language), theme);
                    self.values(ui, around, acts);
                    if let [row] = self.about.rows.as_slice()
                        && !row.true_sizes.is_empty()
                    {
                        let sign = if row.is("angle") { "°" } else { "" };
                        let sizes = row.true_sizes.iter().map(|size| {
                            let size = format::decimal(*size, 1, language);
                            format!("{size}{sign}")
                        });
                        let sizes = sizes.collect::<Vec<_>>().join(" / ");
                        fact(ui, ON_TIMBER.get(language), &sizes, theme);
                        note(ui, IS_SHORTENED.get(language), theme);
                    }
                    note(ui, FROM_MODEL.get(language), theme);
                    if self.about.rows.len() == 1 {
                        note(ui, PULL.get(language), theme);
                    }
                }
                count if count == self.about.rows.len() => self.about_drawn(ui, around, acts),
                // Dimensions and drawn things have nothing alike.
                _ => {}
            }
            ui.add_space(space::S);
            self.about_groups(ui, around, acts);
            if buttons(ui, &[TAKE_OFF], around).is_some() {
                let params = json!({ "drawing": self.open, "things": self.meant() });
                acts.push(Act::Run(Request {
                    id: "drawing.remove",
                    params,
                }));
            }
        }
        if is_chain {
            let clicked = buttons(ui, &[ADD_PLACE, DROP_PLACE], around);
            if let Some(clicked) = clicked {
                self.change_places(clicked == 1);
            }
            if let Some(hint) = self.hint() {
                note(ui, hint.get(language), theme);
            }
        }
    }

    fn values(&mut self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        let Around { theme, language } = around;
        let mut params = Map::new();
        params.insert("drawing".to_owned(), json!(self.open));
        params.insert("things".to_owned(), json!(self.meant()));
        let mut set = |name: &str, value: Value| {
            acts.push(Act::Run(Request {
                id: "drawing.set",
                params: with(params.clone(), name, value),
            }));
        };
        let mut typed = mem::take(&mut self.about.typed);
        let before = self.about.texts();
        let fields = [(BEFORE, "before"), (AFTER, "after")];
        for ((label, name), (text, before)) in fields.into_iter().zip(typed.iter_mut().zip(before))
        {
            let label = label.get(language);
            let response = labelled(ui, label, theme, |ui| {
                let width = (ui.available_width() - space::L).max(size::FIELD);
                let look = FieldLook {
                    name: label,
                    hint: if before.is_none() {
                        MANY.get(language)
                    } else {
                        ""
                    },
                    ..FieldLook::default()
                };
                widgets::text_field(ui, text, width, look, theme)
            });
            if !response.lost_focus() {
                continue;
            }
            let before = before.unwrap_or_default();
            if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                *text = before;
            } else if text.trim() != before {
                set(name, json!(text.trim()));
            }
        }
        self.about.typed = typed;
        let rows = &self.about.rows;
        if !rows.iter().any(|row| row.is("angle")) {
            if let Some(step) = choose_step(ui, common(rows.iter().map(Row::step)), around) {
                set("round", json!(step));
            }
            let unit = common(rows.iter().map(|row| row.word("/text/unit", "usual")));
            if let Some(unit) = choose(ui, (UNIT, UNITS), unit, around) {
                set("unit", json!(unit));
            }
        }
        if rows.iter().all(|row| row.is("dimension")) {
            let kind = common(rows.iter().map(|row| {
                let is_overall = row.values.get("overall") == Some(&Value::Bool(true));
                if is_overall { "overall" } else { "chain" }
            }));
            if let Some(kind) = choose(ui, (MEASURES, KINDS), kind, around) {
                set("kind", json!(kind));
            }
            let shows = common(rows.iter().map(|row| row.word("/shows", "each")));
            if let Some(shows) = choose(ui, (SHOWS, SHOW), shows, around) {
                set("show", json!(shows));
            }
            let way = common(rows.iter().map(|row| row.word("/way", "level")));
            if let Some(way) = choose(ui, (ALONG, WAYS), way, around) {
                set("along", json!(way));
            }
        }
    }

    /// The commands that put a dimension on the plan.
    pub(super) fn put_dimensions(&self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        let Around { theme, language } = around;
        // Where a part is in the building its own sheet does not show.
        let is_of_part = self.is_of_part();
        let put = PUT
            .iter()
            .filter(|(_, id)| !(is_of_part && *id == "drawing.level"));
        let put: Vec<_> = put.collect();
        for pair in put.chunks(2) {
            ui.horizontal(|ui| {
                ui.add_space(space::L - ui.spacing().item_spacing.x);
                ui.spacing_mut().item_spacing = vec2(space::M, space::S);
                for (label, id) in pair {
                    if widgets::text_button(ui, theme, label.get(language), None, false).clicked() {
                        acts.push(Act::Begin(id));
                    }
                }
            });
        }
    }

    /// How lengths are written on all of the plan.
    pub(super) fn about_lengths(&self, ui: &mut Ui, around: Around<'_>, acts: &mut Vec<Act>) {
        section(ui, DIMENSIONS.get(around.language), around.theme);
        let mut params = Map::new();
        params.insert("drawing".to_owned(), json!(self.open));
        let mut set = |name: &str, value: Value| {
            acts.push(Act::Run(Request {
                id: "drawing.edit",
                params: with(params.clone(), name, value),
            }));
        };
        if let Some(step) = choose_step(ui, Some(self.about.step), around) {
            set("round", json!(step));
        }
        let unit = self.about.unit.as_deref().or(Some("usual"));
        if let Some(unit) = choose(ui, (UNIT, UNITS), unit, around) {
            set("unit", json!(unit));
        }
    }
}
