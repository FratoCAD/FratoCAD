//! The strip that says what the next element gets: name, material and cross section.
//!
//! It shows the same values the command bar offers. Whoever answers differently there changes them
//! here as well, so the strip is always true.

use egui::{Align, Align2, Id, Layout, Ui};
use frato_command::{
    CommandGroup, CommandSpec, Fallback, Language, Message, ParamSpec, Text, colour,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    format,
    icons::Icon,
    input,
    prompt::Prompt,
    snapshot::Snapshot,
    suggest, swatch, texts,
    theme::{self, Theme, space},
    widgets,
};

const NAME: &str = "name";
const MATERIAL: &str = "material";
const COLOUR: &str = "colour";
const WIDTH: &str = "width";
const HEIGHT: &str = "height";

/// Whether a command that creates something takes this parameter from the defaults. A size without
/// a default of its own, such as the width of a panel, is no cross section, and neither is the height
/// of a wall or another construction. A brace is a new timber as well, but has its section from the settings.
pub(crate) fn cover(spec: &CommandSpec, param: &ParamSpec) -> bool {
    if spec.id == "joint.brace" {
        return param.name == MATERIAL;
    }
    let is_covered = match param.name {
        NAME | MATERIAL | COLOUR => param.fallback != Fallback::Required,
        WIDTH | HEIGHT => matches!(param.fallback, Fallback::Number(_)),
        _ => false,
    };
    let is_construction = input::kind_of(spec).is_some();
    spec.group == CommandGroup::Create && !is_construction && is_covered
}

/// What new elements get unless a command is told otherwise, as part of
/// [`Settings`](crate::Settings). What is missing comes from the command itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewElements {
    #[serde(deserialize_with = "crate::ui::or_default")]
    pub name: Option<String>,
    #[serde(deserialize_with = "crate::ui::or_default")]
    pub material: Option<String>,
    /// `#rrggbb`.
    #[serde(deserialize_with = "crate::ui::or_default")]
    pub colour: Option<String>,
    /// In millimetres.
    #[serde(deserialize_with = "crate::ui::or_default")]
    pub width: Option<f64>,
    /// In millimetres.
    #[serde(deserialize_with = "crate::ui::or_default")]
    pub height: Option<f64>,
}

impl NewElements {
    /// They may come from a damaged file.
    pub(crate) fn repaired(self) -> Self {
        const LONGEST: usize = 200;
        const LARGEST: f64 = 100_000.0;
        let word = |text: Option<String>| {
            let text = text?.trim().to_owned();
            let is_fit = !text.is_empty()
                && text.chars().count() <= LONGEST
                && !text.chars().any(char::is_control);
            is_fit.then_some(text)
        };
        let size = |size: Option<f64>| size.filter(|size| *size > 0.0 && *size <= LARGEST);
        Self {
            name: word(self.name),
            material: word(self.material),
            colour: self.colour.filter(|text| colour::from_hex(text).is_some()),
            width: size(self.width),
            height: size(self.height),
        }
    }

    pub(crate) fn get(&self, param: &str) -> Option<Value> {
        match param {
            NAME => self.name.clone().map(Value::from),
            MATERIAL => self.material.clone().map(Value::from),
            COLOUR => self.colour.clone().map(Value::from),
            WIDTH => self.width.map(Value::from),
            HEIGHT => self.height.map(Value::from),
            _ => None,
        }
    }

    pub(crate) fn set(&mut self, param: &str, value: Option<&Value>) {
        let word = || Some(value?.as_str()?.to_owned());
        let size = || value?.as_f64();
        match param {
            NAME => self.name = word(),
            MATERIAL => self.material = word(),
            COLOUR => {
                let rgb = word().and_then(|word| colour::read(&word).ok().flatten());
                self.colour = rgb.map(colour::to_hex);
            }
            WIDTH => self.width = size(),
            HEIGHT => self.height = size(),
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Name,
    Material,
    Colour,
    Section,
}

impl Field {
    const ALL: [Self; 4] = [Self::Name, Self::Material, Self::Colour, Self::Section];

    fn params(self) -> &'static [&'static str] {
        match self {
            Self::Name => &[NAME],
            Self::Material => &[MATERIAL],
            Self::Colour => &[COLOUR],
            Self::Section => &[WIDTH, HEIGHT],
        }
    }

    pub fn label(self) -> Text {
        match self {
            Self::Name => texts::NAME,
            Self::Material => texts::MATERIAL,
            Self::Colour => texts::COLOUR,
            Self::Section => texts::SECTION,
        }
    }

    /// How much of its width a field gives when the window is narrow, the first one first.
    fn gives(self) -> f32 {
        match self {
            Self::Name => 100.0,
            Self::Material => 30.0,
            Self::Colour => 25.0,
            Self::Section => 0.0,
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::Name => 160.0,
            Self::Material | Self::Colour => 90.0,
            Self::Section => 116.0,
        }
    }
}

/// A field somebody is typing in, or whose text could not be read.
#[derive(Debug)]
struct Edit {
    field: Field,
    text: String,
    trouble: Option<Message>,
}

#[derive(Debug, Default)]
pub(crate) struct Defaults {
    edit: Option<Edit>,
    /// The first field, for whoever goes here with the keyboard.
    pub entry: Option<Id>,
}

/// The first command that takes the parameter from here.
fn source<'a>(snapshot: &'a Snapshot, name: &str) -> Option<(&'a CommandSpec, &'a ParamSpec)> {
    snapshot.specs.iter().find_map(|spec| {
        let mut params = spec.params.iter();
        let param = params.find(|param| param.name == name && cover(spec, param))?;
        Some((spec, param))
    })
}

pub(crate) fn is_used(snapshot: &Snapshot, field: Field) -> bool {
    let mut params = field.params().iter();
    params.all(|name| source(snapshot, name).is_some())
}

/// Without a command that creates something, there is nothing to set.
pub(crate) fn has_content(snapshot: &Snapshot) -> bool {
    Field::ALL.iter().any(|field| is_used(snapshot, *field))
}

impl Defaults {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        prompt: &mut Prompt,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) {
        self.entry = None;
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            ui.add_space(space::L);
            let title = texts::NEW_ELEMENTS.get(language);
            words(ui, title, theme::strong(theme::text::BODY), theme.ink);
            let fields = Field::ALL.into_iter();
            let fields: Vec<Field> = fields.filter(|field| is_used(snapshot, *field)).collect();
            let needs = |field: &Field| {
                let label = field.label().get(language);
                let (font, ink) = (theme::body(), theme.ink);
                let label = widgets::cut_text(ui.painter(), label, font, ink, f32::INFINITY);
                label.size().x + field.width() + space::M + 2.0 * space::S
            };
            let needs: f32 = fields.iter().map(needs).sum();
            let mut short = (needs + space::S - ui.available_width()).max(0.0);
            for field in fields {
                let given = short.min(field.gives());
                short -= given;
                ui.add_space(space::M);
                let width = field.width() - given;
                self.field(ui, (field, width), prompt, snapshot, theme, language);
            }
            let trouble = self.edit.as_ref().and_then(|edit| edit.trouble.as_ref());
            if let Some(trouble) = trouble {
                let sign = Some((Icon::Error, theme.error));
                let text = trouble.get(language);
                widgets::paragraph(ui, sign, text, theme.error, space::S);
            }
        });
    }

    fn field(
        &mut self,
        ui: &mut Ui,
        (field, width): (Field, f32),
        prompt: &mut Prompt,
        snapshot: &Snapshot,
        theme: &Theme,
        language: Language,
    ) {
        let label = field.label().get(language);
        words(ui, label, theme::body(), theme.ink_quiet);
        let present = present(field, prompt, snapshot, language);
        let name = format!("{}: {label}", texts::NEW_ELEMENTS.get(language));
        if field == Field::Colour {
            let shown = swatch::Shown {
                name: &name,
                colour: &present,
                hint: texts::COLOUR_OF_MATERIAL_SHORT.get(language),
            };
            let (response, chosen) = ui
                .push_id(label, |ui| swatch::field(ui, shown, width, theme, language))
                .inner;
            self.entry.get_or_insert(response.id);
            if let Some(colour) = chosen {
                let colour = Some(Value::from(colour)).filter(|colour| *colour != "");
                prompt.set_default(COLOUR, colour.as_ref(), snapshot);
            }
            return;
        }
        let open = self.edit.take_if(|edit| edit.field == field);
        let mut text = open
            .as_ref()
            .map_or_else(|| present.clone(), |edit| edit.text.clone());
        let mut trouble = open.and_then(|edit| edit.trouble);
        let look = widgets::FieldLook {
            name: &name,
            hint: if field == Field::Material {
                prompt.timber_material_hint().unwrap_or_default()
            } else {
                ""
            },
            unit: if field == Field::Section { "mm" } else { "" },
            failed: trouble.is_some(),
        };
        let response = ui
            .push_id(label, |ui| {
                widgets::text_field(ui, &mut text, width, look, theme)
            })
            .inner;
        widgets::mark_on_click(ui, &response, &text);
        self.entry.get_or_insert(response.id);
        if response.changed() {
            trouble = None;
        }
        // The material offers the names of the list, the section the usual ones of the material.
        let words = offered(field, &text, prompt, snapshot, language);
        let offer = suggest::show(
            ui,
            &response,
            &mut text,
            &words,
            suggest::Side::Below,
            theme,
        );
        if offer.taken {
            self.edit = Some(Edit {
                field,
                text,
                trouble: None,
            });
            return;
        }
        if response.lost_focus() {
            let cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
            if cancelled || text == present {
                return;
            }
            let taken = take(field, &text, prompt, snapshot, language);
            match taken {
                Ok(()) => return,
                Err(message) => trouble = Some(message),
            }
        }
        if response.has_focus() || trouble.is_some() {
            self.edit = Some(Edit {
                field,
                text,
                trouble,
            });
        }
    }
}

fn words(ui: &mut Ui, text: &str, font: egui::FontId, color: egui::Color32) {
    let galley = widgets::cut_text(ui.painter(), text, font, color, f32::INFINITY);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    let place = Align2::LEFT_CENTER.align_size_within_rect(galley.size(), rect);
    ui.painter().galley(place.min, galley, color);
}

/// What the field shows as long as nobody has said anything.
pub(crate) fn delivered(field: Field, snapshot: &Snapshot, language: Language) -> String {
    let values = field.params().iter().filter_map(|name| {
        let (_, param) = source(snapshot, name)?;
        let value = match param.fallback {
            Fallback::Number(value) => Value::from(value),
            Fallback::Text(value) => Value::from(value),
            _ => return None,
        };
        Some(format::typed(param.kind, &value, language))
    });
    values.collect::<Vec<_>>().join(" × ")
}

/// Takes over what somebody wrote for the field. An empty text goes back to the command's own values.
pub(crate) fn take(
    field: Field,
    text: &str,
    prompt: &mut Prompt,
    snapshot: &Snapshot,
    language: Language,
) -> Result<(), Message> {
    for (name, value) in field.params().iter().zip(read(field, text, language)?) {
        prompt.set_default(name, value.as_ref(), snapshot);
    }
    Ok(())
}

/// The words to offer while somebody writes in the field: names in use, names of materials, or the usual sections.
pub(crate) fn offered(
    field: Field,
    text: &str,
    prompt: &Prompt,
    snapshot: &Snapshot,
    language: Language,
) -> Vec<String> {
    match field {
        Field::Material => suggest::names(&snapshot.materials, text, language, suggest::MOST),
        Field::Section => {
            let material = present(Field::Material, prompt, snapshot, language);
            let material = if material.is_empty() {
                prompt.timber_material_hint().unwrap_or_default()
            } else {
                &material
            };
            suggest::sections(&snapshot.materials, material, text)
        }
        Field::Name => suggest::used(snapshot.used_names(), text, suggest::MOST),
        Field::Colour => Vec::new(),
    }
}

pub(crate) fn present(
    field: Field,
    prompt: &Prompt,
    snapshot: &Snapshot,
    language: Language,
) -> String {
    let values = field.params().iter().filter_map(|name| {
        let (spec, param) = source(snapshot, name)?;
        let value = prompt.offer(spec, param, snapshot)?;
        Some(format::typed(param.kind, &value, language))
    });
    values.collect::<Vec<_>>().join(" × ")
}

/// The values for the parameters of the field. An empty field goes back to the command's default.
fn read(field: Field, text: &str, language: Language) -> Result<Vec<Option<Value>>, Message> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(vec![None; field.params().len()]);
    }
    if field != Field::Section {
        return Ok(vec![Some(Value::from(text))]);
    }
    let (width, height) = input::pair(text).ok_or(texts::SECTION_NEEDED)?;
    let size = |at| -> Result<Option<Value>, Message> {
        let part = text.get(at).unwrap_or_default();
        let context = input::Context {
            language,
            ..Default::default()
        };
        let value = input::field_value(input::FieldKind::Length, part, &context);
        let value = value.map_err(|error| error.message)?;
        if value.as_f64().is_some_and(|size| size > 0.0) {
            Ok(Some(value))
        } else {
            Err(texts::SECTION_NEEDED.into())
        }
    };
    Ok(vec![size(width)?, size(height)?])
}
