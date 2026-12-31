//! Fields below a list for the row that was chosen. What was typed counts for the row it was typed
//! for, also if a click on another row ends it.

use frato_command::{CommandSpec, ParamKind};

use super::*;
use crate::table::SIDEWAYS;
use crate::walls::Other;

#[derive(Debug, Default)]
pub(super) struct Fields {
    /// Which row they are about, and its values as the session has them and as they are typed.
    of: String,
    was: Vec<String>,
    draft: Vec<String>,
    /// How much room they take below the rows.
    pub height: f32,
}

pub(super) struct Field {
    pub key: &'static str,
    pub label: Text,
    pub unit: &'static str,
    pub width: f32,
    /// What the session has.
    pub value: String,
}

impl Field {
    /// `Auftritt 270 mm`
    pub fn said(&self, language: Language) -> String {
        let space = if self.unit == "mm" { " " } else { "" };
        let label = self.label.get(language);
        format!("{label} {}{space}{}", self.value, self.unit)
    }
}

/// A field for a text.
pub(super) fn text(key: &'static str, label: Text, width: f32, value: &str) -> Field {
    Field {
        key,
        label,
        unit: "",
        width,
        value: value.to_owned(),
    }
}

/// A field for a measure in millimetres. Without a value it says that there are several.
pub(super) fn measure(
    key: &'static str,
    label: Text,
    value: Option<f64>,
    language: Language,
) -> Field {
    let value = value.map(|value| format::decimal(value, 1, language));
    Field {
        key,
        label,
        unit: "mm",
        width: 84.0,
        value: value.unwrap_or_default(),
    }
}

/// A field for an angle in radians.
pub(super) fn angle(
    key: &'static str,
    label: Text,
    value: Option<f64>,
    language: Language,
) -> Field {
    Field {
        unit: "°",
        ..measure(key, label, value.map(f64::to_degrees), language)
    }
}

/// A field for each value that this command can change, as far as the session says what it is now. The
/// name comes first.
pub(super) fn of_other(edit: &CommandSpec, other: &Other, language: Language) -> Vec<Field> {
    let fields = edit
        .params
        .iter()
        .filter(|param| !input::is_language(param));
    let fields = fields.filter_map(|param| of_param(param, other.value(param.name)?, language));
    let mut fields: Vec<Field> = fields.collect();
    fields.sort_by_key(|field| field.key != "name");
    fields
}

/// A field for a value of a parameter, if one can type such a value.
pub(super) fn of_param(param: &ParamSpec, value: &Value, language: Language) -> Option<Field> {
    let short = |label| texts::split_label(label).0;
    let label = Text::new(short(param.label.en), short(param.label.de));
    Some(match param.kind {
        ParamKind::Length => measure(param.name, label, Some(value.as_f64()?), language),
        ParamKind::Angle => angle(param.name, label, Some(value.as_f64()?), language),
        ParamKind::Number | ParamKind::Amount => {
            let value = format::decimal(value.as_f64()?, 2, language);
            text(param.name, label, 60.0, &value)
        }
        ParamKind::Count | ParamKind::CountFromZero | ParamKind::Counts => {
            text(param.name, label, 50.0, &value.as_u64()?.to_string())
        }
        ParamKind::Text => text(param.name, label, 130.0, value.as_str()?),
        ParamKind::Choice(choices) => {
            let choice = choices.iter().find(|choice| *value == choice.key)?;
            let said = texts::split_label(choice.label.get(language)).0;
            text(param.name, label, 170.0, said)
        }
        _ => return None,
    })
}

impl Fields {
    /// The room below the rows of a table that begins here: all that the fields need, as long as the chosen row can still
    /// be read above them. They scroll in less.
    pub fn room(&self, ui: &Ui) -> f32 {
        const ROWS: f32 = 2.0 * size::ROW + SIDEWAYS;
        let free = ui.available_height();
        self.height.min((free - ROWS).max(free / 2.0)).max(0.0)
    }

    /// Draws what belongs to the chosen row, with a line above it. The rows get the room that is
    /// left, and must not move away between two clicks.
    pub fn below<R>(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        add: impl FnOnce(&mut Self, &mut Ui) -> R,
    ) -> R {
        let line = Stroke::new(stroke::LINE, theme.outline);
        ui.painter()
            .hline(ui.max_rect().x_range(), ui.cursor().top(), line);
        let area = ScrollArea::vertical()
            .id_salt("fields")
            .auto_shrink([false, true]);
        let shown = area.show(ui, |ui| bar(ui, |ui| add(self, ui)));
        let (height, result) = (shown.content_size.y, shown.inner);
        if (self.height - height).abs() > 0.5 {
            self.height = height;
            ui.request_discard("the fields below the list have another height");
            ui.ctx().request_repaint();
        }
        result
    }

    /// Returns the field that somebody left with another text in it. `owner` names the row, as the
    /// defaults and the properties have fields of the same names.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        (owner, id): (&str, impl std::fmt::Display),
        fields: &[Field],
        theme: &Theme,
        language: Language,
    ) -> Option<(&'static str, String)> {
        let of = format!("{owner} {id}");
        let is: Vec<String> = fields.iter().map(|field| field.value.clone()).collect();
        if self.of != of || self.was != is {
            self.draft.clone_from(&is);
            (self.of, self.was) = (of, is);
        }
        let mut left = None;
        for (field, draft) in fields.iter().zip(&mut self.draft) {
            let label = field.label.get(language);
            let name = format!("{owner}: {label}");
            let look = widgets::FieldLook {
                name: &name,
                hint: if field.value.is_empty() && !field.unit.is_empty() {
                    texts::SEVERAL.get(language)
                } else {
                    ""
                },
                unit: field.unit,
                failed: false,
            };
            let id = (&self.of, field.key);
            let width = fitting(ui, label, field.width);
            let response = with_label(ui, label, width, theme, |ui| {
                let field = |ui: &mut Ui| widgets::text_field(ui, draft, width, look, theme);
                ui.push_id(id, field).inner
            });
            // Whoever comes with Tab sees where.
            if response.gained_focus() {
                response.scroll_to_me(None);
            }
            if response.lost_focus() && *draft != field.value {
                left = Some((field.key, draft.trim().to_owned()));
            }
        }
        left
    }

    /// What was typed, as the command takes it. If it cannot be read, the field goes back to what
    /// it was, and `missed` says why.
    pub fn read(
        &mut self,
        (command, key): (&str, &str),
        text: &str,
        (snapshot, language): (&Snapshot, Language),
        missed: &mut Option<Message>,
    ) -> Option<Value> {
        let params = snapshot.spec(command)?.params;
        let param = params.iter().find(|param| param.name == key)?;
        let context = snapshot.context(language, None);
        let field = input::FieldKind::Param(command, param);
        match input::field_value(field, text, &context) {
            Ok(value) => Some(value),
            Err(error) => {
                self.forget();
                *missed = Some(error.message);
                None
            }
        }
    }

    /// Drops what was typed, because it cannot be read.
    pub fn forget(&mut self) {
        self.draft.clone_from(&self.was);
    }
}
