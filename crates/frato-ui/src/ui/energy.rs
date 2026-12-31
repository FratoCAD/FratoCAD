//! The small heat-loss window, reached through the lists' “more” menu.
use egui::{Context, Grid, Id, ScrollArea, TextEdit};
use frato_command::{CommandError, CommandHost, Language, Message, Text, number};
use serde_json::{Map, Value, json};

pub(super) const LIST: &str = "list.energy";
const SET: &str = "energy.set";

#[derive(Default)]
pub(super) struct Window {
    is_open: bool,
    state: Option<(u64, u64, Language)>,
    fields: Vec<Field>,
    result: Value,
    notes: Vec<Message>,
    list_error: Option<CommandError>,
    edit_error: Option<CommandError>,
}

struct Field {
    key: &'static str,
    label: Text,
    saved: String,
    edit: String,
    hint: String,
}

impl Window {
    pub fn open(&mut self) {
        self.is_open = true;
    }

    fn refresh(&mut self, host: &mut dyn CommandHost, language: Language) {
        let doc = host.document();
        let state = (doc.drawing, doc.state, language);
        if self.state == Some(state) {
            return;
        }
        let same_drawing = self
            .state
            .is_some_and(|(drawing, _, _)| drawing == doc.drawing);
        self.state = Some(state);
        let settings = host
            .execute(SET, &json!({}))
            .map_or(Value::Null, |outcome| outcome.value);
        let values = settings.get("values").unwrap_or(&Value::Null);
        let preset = values.get("preset").and_then(Value::as_array);
        let fields = host
            .specs()
            .iter()
            .find(|spec| spec.id == SET)
            .into_iter()
            .flat_map(|spec| spec.params);
        let fields = fields.map(|param| {
            let value =
                values
                    .get(param.name)
                    .and_then(Value::as_f64)
                    .map_or_else(String::new, |value| {
                        let value = value.to_string();
                        if language == Language::German {
                            value.replace('.', ",")
                        } else {
                            value
                        }
                    });
            let is_preset = preset.is_some_and(|keys| keys.iter().any(|key| key == param.name));
            let (saved, hint) = if is_preset {
                (String::new(), value)
            } else {
                (value, String::new())
            };
            let draft = same_drawing
                .then(|| self.fields.iter().find(|field| field.key == param.name))
                .flatten();
            let edit = draft
                .filter(|field| field.edit != field.saved)
                .map_or_else(|| saved.clone(), |field| field.edit.clone());
            Field {
                key: param.name,
                label: param.label,
                saved,
                edit,
                hint,
            }
        });
        self.fields = fields.collect();
        self.notes.clear();
        match host.execute(LIST, &json!({})) {
            Ok(outcome) => {
                self.result = outcome.value;
                self.notes = outcome.notes;
                self.list_error = None;
            }
            Err(error) => {
                self.result = Value::Null;
                self.list_error = Some(error);
            }
        }
        if !same_drawing {
            self.edit_error = None;
        }
    }

    pub fn show(&mut self, ctx: &Context, host: &mut dyn CommandHost, language: Language) {
        if !self.is_open {
            return;
        }
        self.refresh(host, language);
        let mut open = true;
        egui::Window::new(Text::new("Energy", "Energie").get(language))
            .id(egui::Id::unique("building_energy"))
            .open(&mut open)
            .default_width(340.0)
            .show(ctx, |ui| {
                Grid::new("energy_values").show(ui, |ui| {
                    for field in &mut self.fields {
                        let label = ui.label(field.label.get(language));
                        let edit = ui.add(
                            TextEdit::singleline(&mut field.edit)
                                .id(field_id(field.key))
                                .min_size(egui::vec2(125.0, 0.0))
                                .hint_text(&field.hint),
                        )
                        .labelled_by(label.id);
                        if edit.changed()
                            && self.edit_error.as_ref().is_some_and(|error| {
                                !matches!(error, CommandError::BadParameter { name, .. } if name != field.key)
                            })
                        {
                            self.edit_error = None;
                        }
                        ui.end_row();
                    }
                });
                let change: Map<String, Value> = self
                    .fields
                    .iter()
                    .filter(|field| field.edit != field.saved)
                    .map(|field| (field.key.to_owned(), json!(field.edit)))
                    .collect();
                let apply = Text::new("Apply", "Übernehmen").get(language);
                if ui
                    .add_enabled(!change.is_empty(), egui::Button::new(apply))
                    .clicked()
                {
                    self.edit_error = host.execute(SET, &Value::Object(change)).err();
                    if self.edit_error.is_none() {
                        self.state = None;
                        self.refresh(host, language);
                    }
                }
                if let Some(error) = &self.edit_error {
                    let text = error_text(error, language);
                    let field = match error {
                        CommandError::BadParameter { name, .. } => self.fields.iter().find(|field| field.key == name),
                        _ => None,
                    };
                    if let Some(field) = field {
                        let label = field.label.get(language);
                        if ui.link(format!("{label}: {text}")).clicked() {
                            ui.memory_mut(|memory| memory.request_focus(field_id(field.key)));
                        }
                    } else {
                        ui.label(text);
                    }
                }
                ui.separator();
                if let Some(error) = &self.list_error {
                    ui.label(error_text(error, language));
                }
                ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    let state = self.result.pointer("/states/0").unwrap_or(&Value::Null);
                    for (key, label, decimals, unit) in [
                        ("h_t", Text::new("Transmission", "Transmission"), 2, "W/K"),
                        (
                            "h_t_per_m2",
                            Text::new("Transmission per m²", "Transmission je m²"),
                            3,
                            "W/(m²K)",
                        ),
                        ("h_v", Text::new("Ventilation", "Lüftung"), 2, "W/K"),
                        ("load_kw", Text::new("Heating load", "Heizlast"), 2, "kW"),
                    ] {
                        let value = state.get(key).and_then(Value::as_f64).map_or_else(
                            || "—".to_owned(),
                            |value| format!("{} {unit}", number(value, decimals, language)),
                        );
                        ui.label(format!("{}: {value}", label.get(language)));
                    }
                    let missing = self.result.get("missing").unwrap_or(&Value::Null);
                    // Keep the links to the input fields above potentially long lists.
                    if let Some(keys) = missing.get("values").and_then(Value::as_array) {
                        for field in &self.fields {
                            if keys.iter().any(|key| key == field.key) {
                                let label = Text::new("Please enter", "Bitte eintragen").get(language);
                                if ui.link(format!("{label}: {}", field.label.get(language))).clicked() {
                                    ui.memory_mut(|memory| memory.request_focus(field_id(field.key)));
                                }
                            }
                        }
                    }
                    if state.get("h_t").is_some_and(Value::is_null)
                        && let Some(known) = state.get("h_t_known").and_then(Value::as_f64) {
                        let label = Text::new("Known transmission", "Bekannte Transmission").get(language);
                        ui.label(format!("{label}: {} W/K", number(known, 2, language)));
                    }
                    let key = match language { Language::English => "en", Language::German => "de" };
                    if let Some(gaps) = missing.get("boundaries").and_then(Value::as_array) {
                        for gap in gaps {
                            if let Some(note) = gap.get(key).and_then(Value::as_str) {
                                ui.add(egui::Label::new(note).wrap());
                            }
                        }
                    }
                    if let Some(parts) = missing
                        .get("parts")
                        .and_then(Value::as_array)
                        .filter(|parts| !parts.is_empty())
                    {
                        ui.label(Text::new("U-values missing", "U-Werte fehlen").get(language));
                        for part in parts {
                            let Some(name) = part.get(key).and_then(Value::as_str) else { continue };
                            match part.get("elements").and_then(Value::as_array) {
                                Some(elements) if !elements.is_empty() => {
                                    if ui.link(name).clicked() {
                                        let _ = host.execute("edit.select", &json!({"elements": elements}));
                                    }
                                }
                                _ => { ui.label(name); }
                            }
                        }
                    }
                    if let Some(shares) = state.get("shares").and_then(Value::as_array) {
                        ui.separator();
                        for share in shares {
                            let (Some(key), Some(watts), Some(percent)) = (
                                share.get("of").and_then(Value::as_str),
                                share.get("w_per_k").and_then(Value::as_f64),
                                share.get("percent").and_then(Value::as_f64),
                            ) else {
                                continue;
                            };
                            let loss = format!(
                                "{}: {} W/K · {} %",
                                category(key).get(language),
                                number(watts, 2, language),
                                number(percent, 1, language)
                            );
                            ui.add(egui::ProgressBar::new((percent / 100.0) as f32).text(loss));
                        }
                    }
                    if !self.notes.is_empty() {
                        let details =
                            Text::new("Inputs and notes", "Eingaben und Hinweise").get(language);
                        ui.collapsing(details, |ui| {
                            for note in &self.notes {
                                ui.label(note.get(language));
                            }
                        });
                    }
                });
            });
        self.is_open = open;
    }
}

fn field_id(key: &str) -> Id {
    Id::unique(("energy input", key))
}

fn category(key: &str) -> Text {
    match key {
        "walls" => Text::new("Walls", "Wände"),
        "windows" => Text::new("Windows", "Fenster"),
        "doors" => Text::new("Doors", "Türen"),
        "roof" => Text::new("Roof", "Dach"),
        "ceilings" => Text::new("Ceilings", "Decken"),
        "floor" => Text::new("Floor", "Boden"),
        "thermal_bridges" => Text::new("Thermal bridges", "Wärmebrücken"),
        "air" => Text::new("Air", "Lüftung"),
        _ => Text::new("Other parts", "Andere Bauteile"),
    }
}

fn error_text(error: &CommandError, language: Language) -> String {
    match error {
        CommandError::BadParameter { message, .. }
        | CommandError::NotAvailable(message)
        | CommandError::Refused(message) => message.get(language).to_owned(),
        CommandError::Unknown(_) => {
            Text::new("Energy is not available.", "Energie ist nicht verfügbar.")
                .get(language)
                .to_owned()
        }
    }
}
