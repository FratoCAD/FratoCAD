use std::rc::Rc;

use egui::{
    Align2, ComboBox, CursorIcon, Id, Painter, Popup, Rect, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use frato_command::{
    Choice, ElementKind, ElementView, Fallback, JointView, Language, Message, ParamKind, ParamSpec,
    Text,
};
use frato_geom::DVec3;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    at_point::{Held, Moving},
    chosen::{self, Chosen},
    fit, format,
    icons::{self, Icon},
    input,
    lists::ConstructionKey,
    prompt::Request,
    snapshot::Snapshot,
    suggest, swatch, texts,
    theme::{self, Theme, size, space, stroke},
    widgets,
};

/// What several elements have in common.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Shared<T> {
    Nothing,
    Same(T),
    Different,
}

pub(crate) fn shared<T: PartialEq>(values: impl IntoIterator<Item = T>) -> Shared<T> {
    let mut values = values.into_iter();
    let Some(first) = values.next() else {
        return Shared::Nothing;
    };
    if values.all(|value| value == first) {
        Shared::Same(first)
    } else {
        Shared::Different
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Key {
    Attribute(&'static str),
    /// Of the finished part.
    Length,
    Width,
    Height,
    /// Of round timber.
    Diameter,
    /// Of panels.
    Thickness,
    /// Of steel beams.
    Profile,
    /// An own field of the drawing.
    Own(String),
    Joint(u64, &'static str),
}

/// A field in which somebody typed something that has not reached the model yet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edit {
    key: Key,
    /// The elements that were selected when typing began. The change is meant for them, even if the
    /// selection moves on before the field is left.
    targets: Vec<u64>,
    original: String,
    text: String,
    trouble: Option<Message>,
    /// The point that stays when this measure changes, if the choosers follow it.
    held: Option<Rc<Held>>,
}

impl From<Request> for Change {
    fn from(request: Request) -> Self {
        Self {
            request,
            edit: None,
        }
    }
}

/// How a length or a section changes that is typed in the properties. The window remembers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Changing {
    /// The end of the timber that moves: a value of `end` of `modify.length`.
    pub end: String,
    /// What stays where it is: a value of `keep` of `modify.section`.
    pub keep: String,
}

impl Default for Changing {
    fn default() -> Self {
        Self {
            end: "end".to_owned(),
            keep: "axis".to_owned(),
        }
    }
}

const TO_LENGTH: &str = "modify.length";
const TO_SECTION: &str = "modify.section";
const TO_PROFILE: &str = "modify.profile";
/// Takes every measure, and the point that stays.
const TO_MEASURES: &str = "edit.attributes";

impl Edit {
    /// Whether there is something the session has not seen yet.
    fn is_new(&self) -> bool {
        self.trouble.is_none() && self.text != self.original
    }
}

/// A change for the session.
#[derive(Debug)]
pub(crate) struct Change {
    pub request: Request,
    /// Comes back with [`Inspector::refused`] if the session says no. `None` if there is no field any
    /// more in which the text could be corrected.
    pub edit: Option<Edit>,
}

#[derive(Debug, Default)]
pub(crate) struct Inspector {
    edit: Option<Edit>,
    pub linked_construction: Option<ConstructionKey>,
    /// The first field drawn, for whoever goes here with the keyboard.
    pub entry: Option<Id>,
    /// Why a change could not be read whose field is not shown any more.
    pub missed: Vec<Message>,
    /// The point that somebody overruled with an answer of their own, for the end and for the section. It
    /// counts again with the next click.
    overruled: [Option<DVec3>; 2],
}

/// Which of the two choosers.
#[derive(Clone, Copy)]
enum Side {
    End = 0,
    Section = 1,
}

#[derive(Clone, Copy)]
struct View<'a> {
    snapshot: &'a Snapshot,
    changing: &'a Changing,
    held: Option<&'a Rc<Held>>,
    theme: &'a Theme,
    language: Language,
}

struct Attribute {
    name: &'static str,
    label: Text,
    read: fn(&ElementView) -> &str,
}

/// What a carpenter looks at first stands above everything else, so that it is seen without scrolling: the
/// name, the measures, the material and the colour.
const NAME: Attribute = Attribute {
    name: "name",
    label: texts::NAME,
    read: |element| &element.name,
};
const OF_MATERIAL: Attribute = Attribute {
    name: MATERIAL,
    label: texts::MATERIAL,
    read: |element| &element.material,
};

const ATTRIBUTES: [Attribute; 4] = [
    Attribute {
        name: "group",
        label: texts::GROUP,
        read: |element| &element.group,
    },
    Attribute {
        name: "subgroup",
        label: texts::SUBGROUP,
        read: |element| &element.subgroup,
    },
    Attribute {
        name: STOREY,
        label: texts::STOREY,
        read: |element| &element.storey,
    },
    Attribute {
        name: "comment",
        label: texts::COMMENT,
        read: |element| &element.comment,
    },
];

/// This one has a command of its own: of a wall or a floor it is given to the whole.
const STOREY: &str = "storey";
/// The colour stands below it.
const MATERIAL: &str = "material";

/// Where the values begin beside their names. In a narrow column the values need the room more.
fn label_width(ui: &Ui) -> f32 {
    const USUAL: f32 = 134.0;
    let room = ui.available_width();
    if room < 290.0 {
        USUAL.min(room * 0.42)
    } else {
        USUAL
    }
}

const LEAST_FIELD: f32 = 44.0;
/// For the sign between two measures in one row.
const BETWEEN: f32 = 14.0;

impl Inspector {
    /// The session refused the change: the text stays in the field, with the reason below it.
    pub fn refused(&mut self, edit: Edit, reason: Message) {
        self.edit = Some(Edit {
            trouble: Some(reason),
            ..edit
        });
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        (snapshot, held): (&Snapshot, Option<&Rc<Held>>),
        chosen: &Chosen,
        changing: &mut Changing,
        column: bool,
        (theme, language): (&Theme, Language),
    ) -> Vec<Change> {
        let present = changing.clone();
        let view = View {
            snapshot,
            changing: &present,
            held,
            theme,
            language,
        };
        let mut changes = Vec::new();
        self.entry = None;
        for overruled in &mut self.overruled {
            overruled.take_if(|point| held.is_none_or(|held| held.point != *point));
        }
        // The selection moved on while a field was still open. What was refused before is dropped;
        // its reason was read, or the person would not have gone on.
        if let Some(edit) = self
            .edit
            .take_if(|edit| edit.targets != snapshot.selection)
            .filter(Edit::is_new)
        {
            match request(&edit, view) {
                Ok(change) => changes.extend(change),
                Err(reason) => self.missed.push(reason),
            }
        }
        let selected: Vec<&ElementView> = snapshot
            .selection
            .iter()
            .filter_map(|id| snapshot.element(*id))
            .collect();
        if selected.is_empty() && *chosen != Chosen::Nothing {
            ui.spacing_mut().item_spacing = vec2(space::M, space::S);
            ScrollArea::vertical()
                .id_salt("inspector")
                .auto_shrink([false, false])
                .show(ui, |ui| match chosen {
                    Chosen::Joint(joint) => self.chosen_joint(ui, *joint, view, &mut changes),
                    Chosen::Roof(roof) => chosen_roof(ui, *roof, view, &mut changes),
                    _ => chosen_aids(ui, chosen, view, &mut changes),
                });
            return changes;
        }
        if selected.is_empty() {
            head(ui, texts::NOTHING_SELECTED.get(language), None, theme);
            widgets::empty_state(ui, texts::HOW_TO_SELECT.get(language), theme);
            return changes;
        }
        ui.spacing_mut().item_spacing = vec2(space::M, space::S);
        if column {
            ScrollArea::vertical()
                .id_salt("inspector")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.first(ui, &selected, changing, view, &mut changes);
                    self.attributes(ui, &selected, view, &mut changes);
                    self.joints(ui, &selected, view, &mut changes);
                    ui.add_space(space::XL);
                });
            return changes;
        }
        let height = ui.available_height();
        let joints_width = fit::within(ui.available_width() - 640.0, 340.0, 560.0);
        let part = |ui: &mut Ui, name: &str, width: f32, add: &mut dyn FnMut(&mut Ui)| {
            let layout = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
                ui.set_min_size(vec2(width, height));
                ui.spacing_mut().item_spacing = vec2(space::M, space::S);
                ScrollArea::vertical()
                    .id_salt(name)
                    .auto_shrink([false, false])
                    .show(ui, |ui| add(ui));
            });
        };
        ScrollArea::horizontal()
            .id_salt("inspector")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    part(ui, "facts", 320.0, &mut |ui| {
                        self.first(ui, &selected, changing, view, &mut changes);
                    });
                    part(ui, "attributes", 320.0, &mut |ui| {
                        self.attributes(ui, &selected, view, &mut changes);
                    });
                    part(ui, "joints", joints_width, &mut |ui| {
                        self.joints(ui, &selected, view, &mut changes);
                    });
                });
            });
        changes
    }

    /// Turns a finished field into a change, or keeps it open with the reason why not.
    fn commit(&mut self, mut edit: Edit, view: View<'_>, changes: &mut Vec<Change>) {
        if edit.trouble.is_some() {
            // It was refused already, and nobody changed it since.
            self.edit = Some(edit);
            return;
        }
        if !edit.is_new() {
            return;
        }
        match request(&edit, view) {
            Ok(change) => changes.extend(change.map(|change| Change {
                edit: Some(edit),
                ..change
            })),
            Err(reason) => {
                edit.trouble = Some(reason);
                self.edit = Some(edit);
            }
        }
    }

    fn attribute(
        &mut self,
        ui: &mut Ui,
        attribute: &Attribute,
        selected: &[&ElementView],
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let value = shared(selected.iter().map(|element| (attribute.read)(element)));
        let (text, hint) = match value {
            Shared::Same(text) => (text, ""),
            Shared::Nothing | Shared::Different => ("", texts::DIFFERENT.get(view.language)),
        };
        let field = Field {
            key: Key::Attribute(attribute.name),
            label: attribute.label.get(view.language),
            text,
            hint,
            unit: "",
        };
        self.field(ui, &field, view, changes);
    }

    /// What is selected, and what one wants to know and change first.
    fn first(
        &mut self,
        ui: &mut Ui,
        selected: &[&ElementView],
        changing: &mut Changing,
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let kind = title(ui, selected, view);
        if let Some((key, name, number)) = view.snapshot.construction_link {
            let name = name.get(view.language);
            let label = match view.language {
                Language::German => format!("{name} {number} bearbeiten …"),
                Language::English => format!("Edit {name} {number} …"),
            };
            if widgets::link(ui, &label, (&label, &label), size::ROW, view.theme) {
                self.linked_construction = Some(key);
            }
        }
        let unsure = &view.snapshot.unsure;
        if selected.iter().any(|own| unsure.contains(&own.id)) {
            note(ui, texts::UNSURE_PART.get(view.language), view.theme);
        }
        self.attribute(ui, &NAME, selected, view, changes);
        self.length(ui, selected, changing, view, changes);
        self.section(ui, selected, &kind, changing, view, changes);
        self.attribute(ui, &OF_MATERIAL, selected, view, changes);
        colour_field(ui, selected, view, changes);
        if let [only] = selected
            && !(only.auxiliary || only.bought)
        {
            changes.extend(keep_sheet(ui, only.id, view));
        }
    }

    /// The length of the finished part, and small below it the one that was drawn. The line below stands
    /// there even while both are the same: the finished length is known a moment later, and the fields must not
    /// move then.
    fn length(
        &mut self,
        ui: &mut Ui,
        selected: &[&ElementView],
        changing: &mut Changing,
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let View {
            snapshot,
            theme,
            language,
            ..
        } = view;
        let label = texts::LENGTH.get(language);
        let lengths = selected.iter();
        let lengths = lengths.map(|element| snapshot.finished_length(element.id).map(tenths));
        let lengths: Option<Vec<i64>> = lengths.collect();
        // While one of them is being worked out, nothing can be said about all.
        let (different, hint) = if lengths.is_none() {
            (texts::NOT_KNOWN_YET, texts::WORKING)
        } else {
            (texts::DIFFERENT, texts::DIFFERENT_SHORT)
        };
        let (different, hint) = (different.get(language), hint.get(language));
        let shown = match shared(lengths.into_iter().flatten()) {
            Shared::Same(tenths) => of_tenths(tenths, language),
            _ => String::new(),
        };
        let is_body = |element: &&ElementView| element.kind == ElementKind::Body;
        if selected.iter().all(is_body) {
            let value = if shown.is_empty() {
                different.to_owned()
            } else {
                format!("{shown} mm")
            };
            fact(ui, label, &value, theme);
        } else {
            let field = Field {
                key: Key::Length,
                label,
                text: &shown,
                hint: if shown.is_empty() { hint } else { "" },
                unit: if shown.is_empty() { "" } else { "mm" },
            };
            let ends = choices_of(snapshot, TO_LENGTH, "end");
            if selected.iter().all(|own| own.kind.is_bar()) && !ends.is_empty() {
                let by_point = self.by_point(Side::End, view);
                let agreed = view.held.and_then(|held| held.agreed());
                let (key, moves) = match agreed {
                    Some(Moving::Start) => ("start", None),
                    Some(Moving::End) => ("end", None),
                    Some(Moving::Both) => ("", Some(texts::BOTH_ENDS)),
                    None => ("", Some(texts::AWAY_FROM_POINT)),
                };
                let chooser = Chooser {
                    asks: texts::END_THAT_MOVES.get(language),
                    choices: ends,
                    is_picture: false,
                    by_point: by_point.map(|follows| ByPoint {
                        follows,
                        key,
                        says: moves.map(|moves| moves.get(language)),
                    }),
                };
                let mut picked = None;
                self.fields(ui, &[field], 63.0, view, changes, &mut |ui| {
                    picked = chooser.show(ui, &mut changing.end, theme, language);
                });
                self.answered(Side::End, picked, view);
            } else {
                self.field(ui, &field, view, changes);
            }
        }
        let drawn = shared(selected.iter().map(|element| tenths(element.length)));
        let drawn = match drawn {
            Shared::Same(drawn) => {
                let drawn = of_tenths(drawn, language);
                format!("({} {drawn})", texts::DRAWN_AS.get(language))
            }
            _ => String::new(),
        };
        let longer: Vec<u64> = selected
            .iter()
            .map(|element| element.id)
            .filter(|id| snapshot.is_drawn_longer(*id))
            .collect();
        let is_plain = drawn.is_empty() && longer.is_empty();
        let height = if is_plain { 1.0 } else { 14.0 };
        let (line, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let place = line.with_min_x(line.left() + label_width(ui) + space::L + 4.0);
        let place = place.translate(vec2(0.0, -2.0));
        let (font, ink) = (theme::small(), theme.ink_quiet);
        widgets::text_in(ui.painter(), place, Align2::LEFT_CENTER, &drawn, font, ink);
        let says = if shown.is_empty() { different } else { &shown };
        let says = format!("{label}: {says} {drawn}");
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, says.trim_end()));
        let about = if longer.is_empty() {
            texts::ABOUT_LENGTHS
        } else {
            texts::ABOUT_DRAWN_LONGER
        };
        response.on_hover_text(about.get(language));
        if longer.is_empty() {
            return;
        }
        // Below the name of the row, where nothing else stands.
        let place = line.with_min_x(line.left() + space::L - 4.0);
        let builder = UiBuilder::new().id_salt("visible length").max_rect(place);
        let words = texts::TO_VISIBLE_LENGTH.get(language);
        let tip = texts::ABOUT_VISIBLE_LENGTH.get(language);
        let link = |ui: &mut Ui| widgets::link(ui, words, (words, tip), height, theme);
        if ui.scope_builder(builder, link).inner {
            changes.push(Change {
                request: Request {
                    id: TO_LENGTH,
                    params: json!({"elements": longer, "visible": true}),
                },
                edit: None,
            });
        }
    }

    fn section(
        &mut self,
        ui: &mut Ui,
        selected: &[&ElementView],
        kind: &Shared<ElementKind>,
        changing: &mut Changing,
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let View {
            snapshot,
            theme,
            language,
            ..
        } = view;
        let different = texts::DIFFERENT.get(language);
        let hint = texts::DIFFERENT_SHORT.get(language);
        let widths = shared(selected.iter().map(|element| tenths(element.width)));
        let heights = shared(selected.iter().map(|element| tenths(element.height)));
        let is_of = |own: ElementKind| *kind == Shared::Same(own);
        let measures = if is_of(ElementKind::RoundBeam) {
            vec![(Key::Diameter, texts::DIAMETER, widths)]
        } else if is_of(ElementKind::Panel) {
            vec![
                (Key::Width, texts::WIDTH, widths),
                (Key::Thickness, texts::THICKNESS, heights),
            ]
        } else {
            vec![
                (Key::Width, texts::WIDTH, widths),
                (Key::Height, texts::HEIGHT, heights),
            ]
        };
        let shown = |measure: &Shared<i64>| match measure {
            Shared::Same(tenths) => of_tenths(*tenths, language),
            _ => String::new(),
        };
        if is_of(ElementKind::SteelBeam) {
            let profile = shared(selected.iter().map(|element| element.profile.as_str()));
            let field = Field {
                key: Key::Profile,
                label: texts::PROFILE.get(language),
                text: match profile {
                    Shared::Same(name) => name,
                    _ => "",
                },
                hint: match profile {
                    Shared::Same(_) => "",
                    _ => hint,
                },
                unit: "",
            };
            self.field(ui, &field, view, changes);
        }
        if is_of(ElementKind::Body) || is_of(ElementKind::SteelBeam) {
            for (_, label, measure) in &measures {
                let value = match measure {
                    Shared::Same(_) => format!("{} mm", shown(measure)),
                    _ => different.to_owned(),
                };
                fact(ui, label.get(language), &value, theme);
            }
            return;
        }
        let sides = choices_of(snapshot, TO_SECTION, "keep");
        const CHOOSER: f32 = 40.0;
        // Both in one row, if two numbers have room beside the chooser: the colour is to be in sight, too.
        let room = ui.available_width() - label_width(ui) - 2.0 * space::L - CHOOSER;
        let rows = if room >= 2.0 * LEAST_FIELD + BETWEEN {
            vec![measures]
        } else {
            measures.into_iter().map(|measure| vec![measure]).collect()
        };
        let mut picked = None;
        for (place, row) in rows.into_iter().enumerate() {
            let is_one = row.len() == 1;
            let texts: Vec<String> = row.iter().map(|(.., measure)| shown(measure)).collect();
            let fields = row.into_iter().zip(&texts);
            let fields = fields.map(|((key, label, _), text)| Field {
                key,
                label: label.get(language),
                text,
                hint: if text.is_empty() { hint } else { "" },
                unit: if text.is_empty() || !is_one { "" } else { "mm" },
            });
            let fields: Vec<Field<'_>> = fields.collect();
            // Without a point a panel stays with the middle of its width and the face it was drawn on.
            if !selected.iter().all(is_timber) || sides.is_empty() {
                self.fields(ui, &fields, 0.0, view, changes, &mut |_| {});
                continue;
            }
            let chooser = Chooser {
                asks: texts::WHAT_STAYS.get(language),
                choices: sides,
                is_picture: true,
                by_point: self.by_point(Side::Section, view).map(|follows| ByPoint {
                    follows,
                    key: "",
                    says: Some(texts::CLICKED_POINT.get(language)),
                }),
            };
            // One answer for both.
            self.fields(ui, &fields, CHOOSER, view, changes, &mut |ui| {
                if place == 0 {
                    picked = chooser.show(ui, &mut changing.keep, theme, language);
                }
            });
        }
        self.answered(Side::Section, picked, view);
    }

    /// Whether this chooser follows the active point. None if there is none on what is chosen.
    fn by_point(&self, side: Side, view: View<'_>) -> Option<bool> {
        let overruled = self.overruled.get(side as usize).copied().flatten();
        view.held.map(|held| overruled != Some(held.point))
    }

    /// Somebody answered a chooser: with the point, or with an answer of its own.
    fn answered(&mut self, side: Side, picked: Option<Picked>, view: View<'_>) {
        if let Some((picked, overruled)) = picked.zip(self.overruled.get_mut(side as usize)) {
            let point = view.held.map(|held| held.point);
            *overruled = point.filter(|_| picked == Picked::Own);
        }
    }

    fn attributes(
        &mut self,
        ui: &mut Ui,
        selected: &[&ElementView],
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        section(ui, texts::PROPERTIES.get(view.language), view.theme);
        numbers(ui, selected, view);
        for attribute in &ATTRIBUTES {
            self.attribute(ui, attribute, selected, view, changes);
        }
        let mark = |ui: &mut Ui,
                    name: &str,
                    label: &Text,
                    changes: &mut Vec<Change>,
                    state: Shared<bool>| {
            let state = match state {
                Shared::Same(on) => Some(on),
                Shared::Nothing | Shared::Different => None,
            };
            ui.horizontal(|ui| {
                ui.add_space(space::L);
                let label = label.get(view.language);
                let mut response = widgets::checkbox(ui, view.theme, label, state, true);
                if state.is_none() {
                    response = response.on_hover_text(texts::DIFFERENT.get(view.language));
                }
                if response.clicked() {
                    let on = state != Some(true);
                    changes.push(Change {
                        request: Request {
                            id: "edit.attributes",
                            params: json!({"elements": view.snapshot.selection, name: on}),
                        },
                        edit: None,
                    });
                }
            });
        };
        let auxiliary = shared(selected.iter().map(|element| element.auxiliary));
        mark(ui, "auxiliary", &texts::AUXILIARY, changes, auxiliary);
        let bought = shared(selected.iter().map(|element| element.bought));
        mark(ui, "bought", &texts::BOUGHT, changes, bought);
        if let [element] = selected
            && let Some(fastening) = &element.fastening
        {
            let label = texts::HELD_BY.get(view.language);
            fact(ui, label, fastening.get(view.language), view.theme);
        }
        self.own_fields(ui, selected, view, changes);
        // Attributes that came with a file and have no field.
        let own = shared(selected.iter().map(|element| &element.user));
        if let Shared::Same(own) = own {
            let has_field = |key: &String| view.snapshot.fields.iter().any(|own| own.key == *key);
            let mut rest = own.iter().filter(|(key, _)| !has_field(key)).peekable();
            if rest.peek().is_some() {
                section(ui, texts::OWN_ATTRIBUTES.get(view.language), view.theme);
            }
            for (name, value) in rest {
                fact(ui, name, value, view.theme);
            }
        }
    }

    /// The fields somebody gave the drawing, to fill in like the others.
    fn own_fields(
        &mut self,
        ui: &mut Ui,
        selected: &[&ElementView],
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let language = view.language;
        if view.snapshot.fields.is_empty() {
            return;
        }
        section(ui, texts::OWN_FIELDS.get(language), view.theme);
        for own in &view.snapshot.fields {
            let value = |element: &&ElementView| {
                let value = element.user.get(&own.key);
                value.cloned().unwrap_or_default()
            };
            let (text, hint) = match shared(selected.iter().map(value)) {
                Shared::Same(text) => (text, ""),
                Shared::Nothing | Shared::Different => {
                    (String::new(), texts::DIFFERENT.get(language))
                }
            };
            let label = own.title.get(language);
            if own.fill.is_some() {
                let said = if text.is_empty() { hint } else { &text };
                fact(ui, label, said, view.theme);
                continue;
            }
            if own.allowed.is_empty() {
                let field = Field {
                    key: Key::Own(own.key.clone()),
                    label,
                    text: &text,
                    hint,
                    unit: "",
                };
                self.field(ui, &field, view, changes);
                continue;
            }
            // The first entry takes the value away.
            let has_none = text.is_empty() && hint.is_empty();
            let none = (has_none, texts::TAKE_AWAY.get(language));
            let allowed = own.allowed.iter();
            let allowed = allowed.map(|value| (*value == text, value.as_str()));
            let entries = std::iter::once(none).chain(allowed);
            let shown = if hint.is_empty() { &text } else { hint };
            if let Some(chosen) = choice_box(ui, label, shown, entries, view.theme) {
                let value = chosen.checked_sub(1);
                let value = value.and_then(|index| own.allowed.get(index));
                let value = value.map_or("", String::as_str);
                changes.push(Change {
                    request: own_value(&view.snapshot.selection, &own.key, value),
                    edit: None,
                });
            }
        }
    }

    fn joints(
        &mut self,
        ui: &mut Ui,
        selected: &[&ElementView],
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        section(ui, texts::JOINTS.get(view.language), view.theme);
        let [element] = selected else {
            note(ui, texts::JOINTS_OF_ONE.get(view.language), view.theme);
            return;
        };
        let joints: Vec<_> = view
            .snapshot
            .joints
            .iter()
            .filter(|joint| joint.elements.contains(&element.id))
            .collect();
        if joints.is_empty() {
            note(ui, texts::NO_JOINTS.get(view.language), view.theme);
        }
        for joint in joints {
            ui.push_id(joint.id, |ui| {
                self.joint(ui, joint, Some(element.id), view, changes);
            });
        }
    }

    /// A joint without an element, as one gets it by a click on its bolt.
    fn chosen_joint(&mut self, ui: &mut Ui, joint: u64, view: View<'_>, changes: &mut Vec<Change>) {
        let Some(joint) = view.snapshot.joint(joint) else {
            return;
        };
        let language = view.language;
        let title = format!("{} #{}", texts::JOINT.get(language), joint.id);
        head(ui, &title, None, view.theme);
        ui.push_id(joint.id, |ui| self.joint(ui, joint, None, view, changes));
        if chosen::delete_button(ui, view.snapshot, view.theme, language) {
            changes.push(Change {
                request: Request {
                    id: "joint.delete",
                    params: json!({"joint": joint.id}),
                },
                edit: None,
            });
        }
    }

    /// `element` is the one that is selected; the others are named.
    fn joint(
        &mut self,
        ui: &mut Ui,
        joint: &JointView,
        element: Option<u64>,
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let View {
            snapshot,
            theme,
            language,
            ..
        } = view;
        let spec = snapshot.spec(joint.edit_command);
        ui.horizontal(|ui| {
            ui.add_space(space::L);
            let (square, _) = ui.allocate_exact_size(Vec2::splat(size::ICON), Sense::hover());
            let word = spec.map_or("?", |spec| spec.word.get(language));
            let icon = Icon::of(joint.edit_command, word);
            icons::paint(ui.painter(), square, icon, theme.ink);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.set_width((ui.available_width() - 82.0).max(80.0));
                let label = joint.label.get(language);
                // With its number, which commands ask for. Chosen by itself it has that above it.
                let title = match element {
                    Some(_) => format!("#{} {label}", joint.id),
                    None => label.to_owned(),
                };
                let title = egui::RichText::new(title)
                    .font(theme::strong(theme::text::BODY))
                    .color(theme.ink);
                // Where the panel is too narrow for it, it is whole on hover.
                ui.add(egui::Label::new(title).truncate());
                for partner in joint.elements.iter().filter(|id| Some(**id) != element) {
                    if partner_link(ui, *partner, view) {
                        changes.push(select(*partner));
                    }
                }
            });
            let label = texts::ACTIVE.get(language);
            let state = Some(joint.enabled);
            if widgets::checkbox(ui, theme, label, state, true).clicked() {
                changes.push(Change {
                    request: Request {
                        id: "joint.edit",
                        params: json!({"joint": joint.id, "enabled": !joint.enabled}),
                    },
                    edit: None,
                });
            }
        });
        if let Some(issue) = &joint.issue {
            trouble(ui, issue.get(language), space::L, theme);
        }
        if let Some(by) = &joint.by_rule {
            let said = by.said.get(language);
            widgets::paragraph(ui, None, said, theme.ink_quiet, space::L);
            if let Some((id, params)) = &by.follow {
                ui.horizontal(|ui| {
                    ui.add_space(space::L);
                    let label = texts::FOLLOW_RULE.get(language);
                    if widgets::text_button(ui, theme, label, None, false).clicked() {
                        changes.push(Change {
                            request: Request {
                                id,
                                params: params.clone(),
                            },
                            edit: None,
                        });
                    }
                });
            }
        }
        for param in spec.map_or(&[][..], |spec| spec.params) {
            self.joint_param(ui, joint, param, view, changes);
        }
        ui.add_space(space::S);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        let line = line.shrink2(vec2(space::L, 0.0));
        let stroke = Stroke::new(stroke::LINE, theme.line);
        ui.painter().hline(line.x_range(), line.center().y, stroke);
        ui.add_space(space::S);
    }

    fn joint_param(
        &mut self,
        ui: &mut Ui,
        joint: &JointView,
        param: &ParamSpec,
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let language = view.language;
        let (label, remark) = texts::split_label(param.label.get(language));
        let present = joint.params.get(param.name);
        let mut changed = None;
        // Work without a reference has nothing to show.
        if input::is_tie(param) && present.is_none() {
            return;
        }
        match param.kind {
            ParamKind::Element
            | ParamKind::Elements
            | ParamKind::Joint
            | ParamKind::Points
            | ParamKind::PointLists
            | ParamKind::Choices(_)
            | ParamKind::Keys
            | ParamKind::Object => return,
            ParamKind::Flag => {
                let on = present.and_then(Value::as_bool).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.add_space(space::L);
                    if widgets::checkbox(ui, view.theme, label, Some(on), true).clicked() {
                        changed = Some(json!(!on));
                    }
                });
            }
            ParamKind::Choice(choices) => {
                let mut references = joint.references.iter();
                let shown = references
                    .find(|(name, _)| *name == param.name)
                    .map(|(_, word)| word.get(language).to_owned())
                    .or_else(|| present.map(|value| format::typed(param.kind, value, language)))
                    .unwrap_or_default();
                let entries = choices.iter().map(|choice| {
                    let here = present.and_then(Value::as_str) == Some(choice.key);
                    (here, choice.label.get(language))
                });
                let chosen = choice_box(ui, label, &shown, entries, view.theme);
                let chosen = chosen.and_then(|chosen| choices.get(chosen));
                changed = chosen.map(|choice| json!(choice.key));
            }
            ParamKind::Text if input::is_preset(param) => {
                let presets = view.snapshot.presets.iter();
                let presets = presets.filter(|preset| preset.command == joint.edit_command);
                let names: Vec<&str> = presets.map(|preset| preset.name.as_str()).collect();
                if names.is_empty() {
                    return;
                }
                let entries = names.iter().map(|name| (false, *name));
                let shown = texts::TAKE_PRESET.get(language);
                let chosen = choice_box(ui, label, shown, entries, view.theme);
                changed = chosen
                    .and_then(|chosen| names.get(chosen))
                    .map(|name| json!(name));
            }
            _ => {
                let text = present
                    .map(|value| format::typed(param.kind, value, language))
                    .unwrap_or_default();
                let field = Field {
                    key: Key::Joint(joint.id, param.name),
                    label,
                    text: &text,
                    hint: if remark.is_empty() {
                        texts::AUTOMATIC.get(language)
                    } else {
                        remark
                    },
                    unit: format::unit(param.kind),
                };
                self.field(ui, &field, view, changes);
            }
        }
        if let Some(value) = changed {
            changes.push(Change {
                request: edit_joint(joint, param.name, &value),
                edit: None,
            });
        }
    }

    fn field(&mut self, ui: &mut Ui, field: &Field<'_>, view: View<'_>, changes: &mut Vec<Change>) {
        let fields = std::slice::from_ref(field);
        self.fields(ui, fields, 0.0, view, changes, &mut |_| {});
    }

    /// One field or several in one row, with something beside them that is so wide.
    fn fields(
        &mut self,
        ui: &mut Ui,
        fields: &[Field<'_>],
        aside: f32,
        view: View<'_>,
        changes: &mut Vec<Change>,
        beside: &mut dyn FnMut(&mut Ui),
    ) {
        let theme = view.theme;
        let names: Vec<&str> = fields.iter().map(|field| field.label).collect();
        labelled(ui, &names.join(" × "), theme, |ui| {
            let count = f32::from(u8::try_from(fields.len()).unwrap_or(1).max(1));
            let room = ui.available_width() - space::L - aside - BETWEEN * (count - 1.0);
            let width = (room / count).max(LEAST_FIELD);
            for (place, field) in fields.iter().enumerate() {
                if place > 0 {
                    let (sign, _) =
                        ui.allocate_exact_size(vec2(BETWEEN, size::FIELD), Sense::hover());
                    let (font, ink) = (theme::body(), theme.ink_quiet);
                    let align = Align2::CENTER_CENTER;
                    widgets::text_in(ui.painter(), sign, align, "×", font, ink);
                }
                ui.push_id(place, |ui| self.enter(ui, field, width, view, changes));
            }
            if aside > 0.0 {
                ui.add_space(space::S);
                beside(ui);
            }
        });
        let open = self.edit.as_ref();
        let open = open.filter(|edit| fields.iter().any(|field| field.key == edit.key));
        if let Some(reason) = open.and_then(|edit| edit.trouble.as_ref()) {
            let indent = label_width(ui) + space::M;
            trouble(ui, reason.get(view.language), indent, theme);
        }
    }

    /// The field itself. What was typed goes to the session when it is left.
    fn enter(
        &mut self,
        ui: &mut Ui,
        field: &Field<'_>,
        width: f32,
        view: View<'_>,
        changes: &mut Vec<Change>,
    ) {
        let side = match field.key {
            Key::Length => Some(Side::End),
            Key::Width | Key::Height | Key::Diameter | Key::Thickness => Some(Side::Section),
            _ => None,
        };
        let follows = side.and_then(|side| self.by_point(side, view)) == Some(true);
        let held = view.held.filter(|_| follows).cloned();
        let open = self.edit.take_if(|edit| edit.key == field.key);
        let mut text = open
            .as_ref()
            .map_or_else(|| field.text.to_owned(), |edit| edit.text.clone());
        let look = widgets::FieldLook {
            name: field.label,
            hint: field.hint,
            unit: field.unit,
            failed: open.as_ref().is_some_and(|edit| edit.trouble.is_some()),
        };
        let response = widgets::text_field(ui, &mut text, width, look, view.theme);

        self.entry.get_or_insert(response.id);
        let mut edit = open.unwrap_or_else(|| Edit {
            key: field.key.clone(),
            targets: view.snapshot.selection.clone(),
            original: field.text.to_owned(),
            text: String::new(),
            trouble: None,
            held: None,
        });
        edit.held = held;
        if response.changed() {
            edit.trouble = None;
        }
        let words = if response.has_focus() {
            offered(field, &text, view)
        } else {
            Vec::new()
        };
        let side = suggest::Side::Left;
        let offer = suggest::show(ui, &response, &mut text, &words, side, view.theme);
        edit.text = text;
        if offer.taken {
            self.edit = Some(edit);
        } else if response.lost_focus() {
            let cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
            if !cancelled {
                self.commit(edit, view, changes);
            }
        } else if response.has_focus() || edit.trouble.is_some() {
            self.edit = Some(edit);
        }
    }
}

/// Shows the colour of the chosen elements and lets one choose another.
fn colour_field(ui: &mut Ui, selected: &[&ElementView], view: View<'_>, changes: &mut Vec<Change>) {
    let View {
        snapshot,
        theme,
        language,
        ..
    } = view;
    let label = texts::COLOUR.get(language);
    let (colour, hint) = match shared(selected.iter().map(|element| &element.colour)) {
        Shared::Same(colour) => (colour.as_str(), texts::COLOUR_OF_MATERIAL),
        Shared::Nothing | Shared::Different => ("", texts::DIFFERENT),
    };
    let shown = swatch::Shown {
        name: label,
        colour,
        hint: hint.get(language),
    };
    let chosen = labelled(ui, label, theme, |ui| {
        let width = (ui.available_width() - space::L).max(LEAST_FIELD);
        swatch::field(ui, shown, width, theme, language).1
    });
    if let Some(colour) = chosen {
        changes.push(Change {
            request: Request {
                id: "edit.attributes",
                params: json!({"elements": snapshot.selection, "colour": colour}),
            },
            edit: None,
        });
    }
}

/// A roof without timbers. What can be changed stands in the list.
fn chosen_roof(ui: &mut Ui, number: u64, view: View<'_>, changes: &mut Vec<Change>) {
    let View {
        snapshot,
        theme,
        language,
        ..
    } = view;
    let Some(roof) = snapshot.roof(number) else {
        return;
    };
    head(ui, &roof.name, Some(Icon::Roof), theme);
    for (label, value) in roof.facts(language) {
        fact(ui, label, &value, theme);
    }
    ui.add_space(space::M);
    if chosen::delete_button(ui, snapshot, theme, language) {
        changes.push(Change {
            request: Request {
                id: "roof.delete",
                params: json!({"roof": number}),
            },
            edit: None,
        });
    }
}

fn chosen_aids(ui: &mut Ui, chosen: &Chosen, view: View<'_>, changes: &mut Vec<Change>) {
    let View {
        snapshot,
        theme,
        language,
        ..
    } = view;
    let aids = chosen.aids().iter();
    let aids: Vec<_> = aids.filter_map(|id| snapshot.aid(*id)).collect();
    let (title, icon) = match aids.as_slice() {
        [only] => {
            let name = chosen::aid_name(only).get(language).to_owned();
            (name, Some(chosen::aid_icon(only)))
        }
        _ => (texts::aids(aids.len(), language), None),
    };
    head(ui, &title, icon, theme);
    let line = |ui: &mut Ui, label: &str, value: &str| fact(ui, label, value, theme);
    if chosen::aid_facts(ui, &aids, snapshot, line, theme, language) {
        changes.extend(aids.iter().map(|aid| Change {
            request: Request {
                id: "aid.delete",
                params: json!({"aid": aid.id}),
            },
            edit: None,
        }));
    }
}

struct Field<'a> {
    key: Key,
    label: &'a str,
    /// The present value.
    text: &'a str,
    /// Shown while the field is empty.
    hint: &'a str,
    unit: &'static str,
}

/// What is shown is rounded to tenths, and so is what counts as the same.
#[expect(clippy::cast_possible_truncation)]
fn tenths(value: f64) -> i64 {
    // A cast keeps to the limits of the type, and what is no number becomes 0.
    (value * 10.0).round() as i64
}

#[expect(clippy::cast_precision_loss)]
fn of_tenths(tenths: i64, language: Language) -> String {
    format::decimal(tenths as f64 / 10.0, 1, language)
}

/// The values a command offers for one of its parameters. None if it does not exist.
fn choices_of(snapshot: &Snapshot, command: &str, param: &str) -> &'static [Choice] {
    let params = snapshot.spec(command).map_or(&[][..], |spec| spec.params);
    let param = params.iter().find(|own| own.name == param);
    match param.map(|param| param.kind) {
        Some(ParamKind::Choice(choices)) => choices,
        _ => &[],
    }
}

/// The answer that was remembered, if the command knows it, else the first one.
fn answer(choices: &'static [Choice], remembered: &str) -> &'static str {
    let known = choices.iter().find(|choice| choice.key == remembered);
    known.or(choices.first()).map_or("", |choice| choice.key)
}

fn is_timber(element: &&ElementView) -> bool {
    matches!(element.kind, ElementKind::Beam | ElementKind::RoundBeam)
}

/// Whether the edit is meant for timbers only.
fn is_for_timbers(edit: &Edit, snapshot: &Snapshot) -> bool {
    let targets = edit.targets.iter();
    let mut targets = targets.filter_map(|id| snapshot.element(*id));
    targets.all(|element| is_timber(&element))
}

/// The same measure for all of them, and the point that stays.
fn new_measures(edit: &Edit, elements: &[u64], measures: &[(&str, f64)]) -> Request {
    let mut params = Map::new();
    params.insert("elements".to_owned(), json!(elements));
    for (name, value) in measures {
        params.insert((*name).to_owned(), json!(value));
    }
    if let Some(held) = &edit.held {
        params.insert("at".to_owned(), json!(held.point.to_array()));
    }
    Request {
        id: TO_MEASURES,
        params: Value::Object(params),
    }
}

/// A typed length is that of the finished part, and the command gives it to all of them in one step.
fn new_length(edit: &Edit, view: View<'_>) -> Result<Option<Change>, Message> {
    let View {
        snapshot, changing, ..
    } = view;
    let wanted = measure(TO_LENGTH, "length", &edit.text, view)?;
    if wanted <= 0.0 {
        return Err(texts::ABOVE_ZERO.into());
    }
    let end = answer(choices_of(snapshot, TO_LENGTH, "end"), &changing.end);
    let mut elements: Vec<u64> = Vec::new();
    let mut bodies: Vec<u64> = Vec::new();
    for id in &edit.targets {
        let Some(element) = snapshot.element(*id) else {
            continue;
        };
        if element.kind == ElementKind::Body {
            // The session says that these stay as they are.
            bodies.push(*id);
            continue;
        }
        let Some(finished) = snapshot.finished_length(*id) else {
            return Err(texts::LENGTH_COMES.into());
        };
        // A solid is exact to a thousandth of a millimetre, so less is no change.
        if (wanted - finished).abs() < 1e-3 {
            continue;
        }
        let moving = match &edit.held {
            Some(held) => held.moving(*id),
            None if end == "start" => Some(Moving::Start),
            None => Some(Moving::End),
        };
        let ends = [(true, Moving::Start), (false, Moving::End)].into_iter();
        let mut ends = ends.filter(|(_, own)| [Some(*own), Some(Moving::Both)].contains(&moving));
        if let Some(joint) = ends.find_map(|(is_start, _)| snapshot.held_end(*id, is_start)) {
            return Err(texts::held_end(&snapshot.element_name(*id), joint));
        }
        elements.push(*id);
    }
    if elements.is_empty() {
        return Ok(None);
    }
    let targets = edit.targets.iter();
    let mut targets = targets.filter_map(|id| snapshot.element(*id));
    if edit.held.is_some() || !targets.all(|element| element.kind.is_bar()) {
        elements.extend(bodies);
        let request = new_measures(edit, &elements, &[("length", wanted)]);
        return Ok(Some(Change::from(request)));
    }
    Ok(Some(Change::from(Request {
        id: TO_LENGTH,
        params: json!({"elements": elements, "end": end, "length": wanted}),
    })))
}

/// Reads one measure as the command would.
fn measure(command: &str, param: &str, text: &str, view: View<'_>) -> Result<f64, Message> {
    let gone = || Message::from(texts::NO_MATCH);
    let spec = view.snapshot.spec(command).ok_or_else(gone)?;
    let mut params = spec.params.iter();
    let param = params.find(|own| own.name == param).ok_or_else(gone)?;
    let context = view.snapshot.context(view.language, None);
    let field = input::FieldKind::Param(command, param);
    let value = input::field_value(field, text, &context).map_err(|error| error.message)?;
    value.as_f64().ok_or_else(gone)
}

/// One measure, or in the field of the width both: `80x200`, `80 × 200`, `80/200`, and `x200` for the height only.
fn new_section(edit: &Edit, view: View<'_>) -> Result<Option<Change>, Message> {
    let text = edit.text.trim();
    let parts = text
        .split_once(['x', 'X', '×'])
        .or_else(|| text.split_once('/'));
    let typed = match (&edit.key, parts) {
        (Key::Width, Some((width, height))) => vec![("width", width), ("height", height)],
        (Key::Width, None) => vec![("width", text)],
        (Key::Height, _) => vec![("height", text)],
        (Key::Diameter, _) => vec![("diameter", text)],
        _ => vec![("thickness", text)],
    };
    let mut measures = Vec::new();
    for (name, text) in typed {
        if parts.is_none() || !text.trim().is_empty() {
            measures.push((name, measure(TO_SECTION, name, text, view)?));
        }
    }
    if measures.is_empty() {
        return Err(texts::BOTH_MEASURES.into());
    }
    let is_thickness = edit.key == Key::Thickness;
    let is_for_section = is_thickness || is_for_timbers(edit, view.snapshot);
    if edit.held.is_some() || !is_for_section {
        for (name, _) in &mut measures {
            *name = match *name {
                "diameter" => "width",
                "thickness" => "height",
                name => name,
            };
        }
        let request = new_measures(edit, &edit.targets, &measures);
        return Ok(Some(Change::from(request)));
    }
    let mut params = Map::new();
    params.insert("elements".to_owned(), json!(edit.targets));
    for (name, value) in &measures {
        params.insert((*name).to_owned(), json!(value));
    }
    let is_round = |id: &u64| {
        let element = view.snapshot.element(*id);
        element.is_some_and(|element| element.kind == ElementKind::RoundBeam)
    };
    // Round timber among the others is as thick as they get wide, or high.
    if let [(_, value)] = measures[..]
        && edit.targets.iter().any(is_round)
    {
        params.insert("diameter".to_owned(), json!(value));
    }
    if !is_thickness {
        let sides = choices_of(view.snapshot, TO_SECTION, "keep");
        params.insert("keep".to_owned(), json!(answer(sides, &view.changing.keep)));
    }
    Ok(Some(Change::from(Request {
        id: TO_SECTION,
        params: Value::Object(params),
    })))
}

/// A question beside a field whose answer stays until somebody changes it.
struct Chooser<'a> {
    asks: &'a str,
    choices: &'static [Choice],
    /// The answers are places in a section and have pictures.
    is_picture: bool,
    /// If there is an active point on what is chosen.
    by_point: Option<ByPoint<'a>>,
}

/// What the active point answers instead of the person.
struct ByPoint<'a> {
    /// Nobody has overruled it.
    follows: bool,
    /// One of the choices, or nothing if `says` says it.
    key: &'static str,
    says: Option<&'a str>,
}

/// What was clicked in the list of a chooser.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Picked {
    Point,
    Own,
}

impl Chooser<'_> {
    fn show(
        &self,
        ui: &mut Ui,
        answered: &mut String,
        theme: &Theme,
        language: Language,
    ) -> Option<Picked> {
        const CHEVRON: f32 = 6.0;
        let own = answer(self.choices, answered);
        let point = self.by_point.as_ref().filter(|point| point.follows);
        let present = point.map_or(own, |point| point.key);
        let mut choices = self.choices.iter();
        let label = choices.find(|choice| choice.key == present);
        let label = label.map_or("", |choice| choice.label.get(language));
        let label = point.and_then(|point| point.says).unwrap_or(label);
        let mut picked = None;
        let room = vec2((ui.available_width() - space::L).max(24.0), size::FIELD);
        let (rect, response) = ui.allocate_exact_size(room, Sense::click());
        let painter = ui.painter();
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
        if response.hovered() || is_open {
            painter.rect_filled(rect, widgets::CORNER, theme.raised);
        }
        let line = Stroke::new(stroke::LINE, theme.outline);
        painter.rect_stroke(rect, widgets::CORNER, line, StrokeKind::Inside);
        if response.has_focus() {
            widgets::focus_frame(painter, rect, theme);
        }
        let inside = rect.shrink2(vec2(6.0, 0.0));
        let tip = pos2(inside.right() - CHEVRON / 2.0, rect.center().y + 1.5);
        let icon = Stroke::new(stroke::ICON, theme.ink);
        for side in [-1.0, 1.0] {
            let end = pos2(tip.x + side * CHEVRON / 2.0, tip.y - CHEVRON / 2.0);
            painter.line_segment([end, tip], icon);
        }
        let place = inside.with_max_x((inside.right() - CHEVRON - 3.0).max(inside.left()));
        if self.is_picture {
            staying(painter, place, present, theme);
        } else {
            let font = theme::narrow(theme::text::SMALL);
            let align = Align2::LEFT_CENTER;
            widgets::text_in(painter, place, align, label, font, theme.ink);
        }
        let mut says = format!("{}: {label}", self.asks);
        if point.is_some_and(|point| point.says.is_none()) {
            let why = texts::BY_POINT.get(language);
            says = format!("{says} ({why})");
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &says));
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        Popup::menu(&response)
            .align(egui::RectAlign::BOTTOM_END)
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let asks = egui::RichText::new(self.asks).color(theme.ink_quiet);
                ui.label(asks.font(theme::small()));
                if self.by_point.is_some() {
                    let label = texts::BY_POINT.get(language);
                    if self.entry(ui, ("", label), point.is_some(), theme) {
                        picked = Some(Picked::Point);
                    }
                }
                for choice in self.choices {
                    let is_present = point.is_none() && choice.key == present;
                    let label = choice.label.get(language);
                    if self.entry(ui, (choice.key, label), is_present, theme) {
                        choice.key.clone_into(answered);
                        picked = Some(Picked::Own);
                    }
                }
            });
        if !is_open {
            response.on_hover_text(says);
        }
        picked
    }

    fn entry(
        &self,
        ui: &mut Ui,
        (key, label): (&str, &str),
        is_present: bool,
        theme: &Theme,
    ) -> bool {
        let (rect, response) = ui.allocate_exact_size(vec2(150.0, size::BUTTON), Sense::click());
        let painter = ui.painter();
        if is_present {
            painter.rect_filled(rect, widgets::CORNER, theme.selection);
        } else if response.hovered() {
            painter.rect_filled(rect, widgets::CORNER, theme.raised);
        }
        if response.has_focus() {
            widgets::focus_frame(painter, rect, theme);
        }
        let mut words = rect.shrink2(vec2(space::M, 0.0));
        if self.is_picture {
            let square = words.with_max_x(words.left() + 16.0);
            staying(painter, square, key, theme);
            words.min.x = square.right() + space::M;
        }
        let (align, font) = (Align2::LEFT_CENTER, theme::body());
        widgets::text_in(painter, words, align, label, font, theme.ink);
        response.widget_info(|| WidgetInfo::selected(Role::MenuItem, true, is_present, label));
        response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
}

/// A section with a dot at what stays: its middle, a side or an edge. Without a key it is the active point,
/// a dot in a cross.
fn staying(painter: &Painter, place: Rect, key: &str, theme: &Theme) {
    if key.is_empty() {
        let (at, line) = (place.center(), Stroke::new(stroke::ICON, theme.ink_quiet));
        painter.line_segment([at - vec2(7.0, 0.0), at + vec2(7.0, 0.0)], line);
        painter.line_segment([at - vec2(0.0, 7.0), at + vec2(0.0, 7.0)], line);
        painter.circle_filled(at, 3.2, theme.ink);
        return;
    }
    let square = Rect::from_center_size(place.center(), Vec2::splat(12.0));
    let line = Stroke::new(stroke::ICON, theme.ink_quiet);
    painter.rect_stroke(square, 0, line, StrokeKind::Middle);
    let at = |low: &str, high: &str| {
        let is = |word: &str| key.split('_').any(|part| part == word);
        f32::from(u8::from(is(high))) - f32::from(u8::from(is(low)))
    };
    let (right, down) = (at("left", "right"), at("top", "bottom"));
    let dot = square.center() + vec2(right, down) * 6.0;
    painter.circle_filled(dot, 3.2, theme.ink);
}

/// The material offers the names of the list while one types it, the other attributes the values that parts of the
/// drawing have. As long as nobody typed, these are all of them but the one that is there.
fn offered(field: &Field<'_>, text: &str, view: View<'_>) -> Vec<String> {
    let snapshot = view.snapshot;
    let is_new = text != field.text;
    let typed = if is_new { text } else { "" };
    let elements = snapshot.elements.iter();
    let other = |value: &&str| is_new || value.trim() != field.text.trim();
    let most = suggest::MOST;
    match &field.key {
        Key::Attribute(MATERIAL) => suggest::names(&snapshot.materials, text, view.language, most),
        Key::Attribute("name") => suggest::used(snapshot.used_names().filter(other), typed, most),
        Key::Attribute(name) => {
            let mut all = ATTRIBUTES.iter();
            let Some(attribute) = all.find(|attribute| attribute.name == *name) else {
                return Vec::new();
            };
            suggest::used(elements.map(attribute.read).filter(other), typed, most)
        }
        Key::Own(key) => {
            let values = elements.filter_map(|element| element.user.get(key));
            suggest::used(values.map(String::as_str).filter(other), typed, most)
        }
        _ => Vec::new(),
    }
}

/// Builds the command for a finished field. `None` if the text only looks different.
fn request(edit: &Edit, view: View<'_>) -> Result<Option<Change>, Message> {
    let request = match &edit.key {
        Key::Length => return new_length(edit, view),
        Key::Width | Key::Height | Key::Diameter | Key::Thickness => {
            return new_section(edit, view);
        }
        _ => request_of(edit, view),
    };
    Ok(request?.map(Change::from))
}

fn request_of(edit: &Edit, view: View<'_>) -> Result<Option<Request>, Message> {
    match &edit.key {
        Key::Length | Key::Width | Key::Height | Key::Diameter | Key::Thickness => Ok(None),
        Key::Profile => {
            let sides = choices_of(view.snapshot, TO_PROFILE, "keep");
            let keep = answer(sides, &view.changing.keep);
            Ok(Some(Request {
                id: TO_PROFILE,
                params: json!({"elements": edit.targets, "profile": edit.text.trim(), "keep": keep}),
            }))
        }
        Key::Own(key) => Ok(Some(own_value(&edit.targets, key, edit.text.trim()))),
        Key::Attribute(STOREY) => Ok(Some(Request {
            id: "storey.name",
            params: json!({"elements": edit.targets, "name": edit.text.trim()}),
        })),
        Key::Attribute(name) => {
            let mut params = Map::new();
            params.insert("elements".to_owned(), json!(edit.targets));
            params.insert((*name).to_owned(), json!(edit.text.trim()));
            Ok(Some(Request {
                id: "edit.attributes",
                params: Value::Object(params),
            }))
        }
        Key::Joint(id, name) => {
            let (id, name) = (*id, *name);
            let gone = || Message::from(texts::JOINT_IS_GONE);
            let joint = view.snapshot.joint(id).ok_or_else(gone)?;
            let spec = view.snapshot.spec(joint.edit_command).ok_or_else(gone)?;
            let mut params = spec.params.iter();
            let param = params.find(|param| param.name == name).ok_or_else(gone)?;
            let value = if edit.text.trim().is_empty() {
                emptied(param)?
            } else {
                let context = view.snapshot.context(view.language, None);
                let open = ParamSpec {
                    fallback: Fallback::Optional,
                    ..*param
                };
                let field = input::FieldKind::Param(joint.edit_command, &open);
                let value = input::field_value(field, &edit.text, &context);
                value.map_err(|error| error.message)?
            };
            let present = joint.params.get(name).unwrap_or(&Value::Null);
            let is_same = match (present.as_f64(), value.as_f64()) {
                (Some(present), Some(value)) => (present - value).abs() < 1e-9,
                _ => *present == value,
            };
            Ok((!is_same).then(|| edit_joint(joint, name, &value)))
        }
    }
}

/// Without a value the field is taken away from the elements.
fn own_value(elements: &[u64], key: &str, value: &str) -> Request {
    let mut params = Map::new();
    params.insert("elements".to_owned(), json!(elements));
    params.insert("key".to_owned(), json!(key));
    if !value.is_empty() {
        params.insert("value".to_owned(), json!(value));
    }
    Request {
        id: "field.value",
        params: Value::Object(params),
    }
}

/// What a value of a joint becomes when its field is emptied.
fn emptied(param: &ParamSpec) -> Result<Value, Message> {
    match param.fallback {
        Fallback::Required => Err(texts::needed(param, None)),
        Fallback::Optional => Ok(Value::Null),
        Fallback::Number(value) => Ok(json!(value)),
        Fallback::Text(value) => Ok(json!(value)),
        Fallback::Flag(value) => Ok(json!(value)),
    }
}

/// `joint.edit` changes only what it gets, so one field is one step to undo.
fn edit_joint(joint: &JointView, name: &str, value: &Value) -> Request {
    Request {
        id: "joint.edit",
        params: json!({"joint": joint.id, "params": {name: value}}),
    }
}

fn select(id: u64) -> Change {
    Change {
        request: Request {
            id: "edit.select",
            params: json!({"elements": [id], "mode": "replace"}),
        },
        edit: None,
    }
}

pub(crate) fn kind_text(kind: ElementKind) -> Text {
    match kind {
        ElementKind::Beam => texts::BEAM,
        ElementKind::RoundBeam => texts::ROUND,
        ElementKind::Panel => texts::PANEL,
        ElementKind::SteelBeam => texts::STEEL_BEAM,
        ElementKind::Body => texts::BODY,
    }
}

pub(crate) fn kind_icon(kind: ElementKind) -> Icon {
    match kind {
        ElementKind::Beam => Icon::Beam,
        ElementKind::RoundBeam => Icon::RoundBeam,
        ElementKind::Panel => Icon::Panel,
        ElementKind::SteelBeam => Icon::SteelBeam,
        ElementKind::Body => Icon::Body,
    }
}

/// What is selected.
fn title(ui: &mut Ui, selected: &[&ElementView], view: View<'_>) -> Shared<ElementKind> {
    let View {
        theme, language, ..
    } = view;
    let kind = shared(selected.iter().map(|element| element.kind));
    let icon = match kind {
        Shared::Same(kind) => Some(kind_icon(kind)),
        _ => None,
    };
    let title = match selected {
        [only] => format!("{} #{}", kind_text(only.kind).get(language), only.id),
        _ => texts::elements(selected.len(), language),
    };
    let row = head(ui, &title, icon, theme);
    if let Some(held) = view.held {
        active_point(ui, held.point, row, view);
    }
    if kind == Shared::Different {
        note(ui, texts::DIFFERENT_KINDS.get(language), theme);
    }
    let hidden = selected.iter().filter(|element| !element.visible).count();
    if hidden > 0 {
        ui.horizontal(|ui| {
            ui.add_space(space::L);
            let (square, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            icons::paint(ui.painter(), square, Icon::EyeOff, theme.ink_quiet);
            let text = if selected.len() == 1 {
                texts::HIDDEN.get(language).to_owned()
            } else {
                texts::hidden(hidden, language)
            };
            ui.label(egui::RichText::new(text).color(theme.ink_quiet));
        });
    }
    kind
}

/// Makes a plan of the sheet of this part, or opens the one that there is.
fn keep_sheet(ui: &mut Ui, id: u64, view: View<'_>) -> Option<Change> {
    let label = texts::KEEP_PART_SHEET.get(view.language);
    let is_clicked = ui.horizontal(|ui| {
        ui.add_space(space::L);
        widgets::text_button(ui, view.theme, label, None, false).clicked()
    });
    is_clicked.inner.then(|| Change {
        request: Request {
            id: "drawing.new",
            params: json!({"parts": [id]}),
        },
        edit: None,
    })
}

/// The active point while it lies on what is chosen, to mark and copy. It stands at the right in the row of the
/// title.
fn active_point(ui: &mut Ui, point: DVec3, row: Rect, view: View<'_>) {
    let View {
        theme, language, ..
    } = view;
    let [x, y, z] = point.to_array().map(|at| of_tenths(tenths(at), language));
    let text = format!("{x};{y};{z}");
    let words = widgets::cut_text(ui.painter(), &text, theme::body(), theme.ink, f32::INFINITY);
    let width = (words.size().x + 18.0).min(row.width() * 0.66);
    let right = row.right() - space::L;
    let place = Rect::from_min_max(
        pos2(right - width, row.center().y - size::FIELD / 2.0),
        pos2(right, row.center().y + size::FIELD / 2.0),
    );
    let sign = place
        .with_min_x(place.left() - 22.0)
        .with_max_x(place.left());
    // A long title ends before it.
    let cover = sign.union(place).expand2(vec2(space::S, 0.0));
    ui.painter().rect_filled(cover, 0, theme.panel);
    staying(ui.painter(), sign, "", theme);
    let look = widgets::FieldLook {
        name: texts::POINT.get(language),
        hint: "",
        unit: "",
        failed: false,
    };
    let mut within = ui.new_child(egui::UiBuilder::new().max_rect(place).id_salt("point"));
    let response = widgets::text_field(&mut within, &mut text.as_str(), width, look, theme);
    response.on_hover_text(texts::ABOUT_POINT.get(language));
}

/// The numbers a part got in the lists.
fn numbers(ui: &mut Ui, selected: &[&ElementView], view: View<'_>) {
    let View {
        theme, language, ..
    } = view;
    let number = |number: fn(&ElementView) -> Option<u32>| match shared(
        selected.iter().map(|element| number(element)),
    ) {
        Shared::Same(Some(number)) => number.to_string(),
        Shared::Same(None) | Shared::Nothing => texts::NOT_NUMBERED.get(language).to_owned(),
        Shared::Different => texts::DIFFERENT.get(language).to_owned(),
    };
    let part_number = number(|element| element.part_number);
    fact(ui, texts::PART_NUMBER.get(language), &part_number, theme);
    if selected
        .iter()
        .any(|element| element.order_number.is_some())
    {
        let order_number = number(|element| element.order_number);
        fact(ui, texts::ORDER_NUMBER.get(language), &order_number, theme);
    }
}

/// Returns the row in which it stands.
pub(crate) fn head(ui: &mut Ui, title: &str, icon: Option<Icon>, theme: &Theme) -> Rect {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::hover());
    let mut place = rect.with_min_x(rect.left() + space::L);
    if let Some(icon) = icon {
        let square = Rect::from_center_size(
            pos2(place.left() + size::ICON / 2.0, rect.center().y),
            Vec2::splat(size::ICON),
        );
        icons::paint(ui.painter(), square, icon, theme.ink);
        place.min.x = square.right() + space::M;
    }
    let font = theme::strong(theme::text::TITLE);
    widgets::text_in(
        ui.painter(),
        place,
        Align2::LEFT_CENTER,
        title,
        font,
        theme.ink,
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
    rect
}

pub(crate) fn section(ui: &mut Ui, title: &str, theme: &Theme) {
    ui.add_space(space::M);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
    let place = rect.shrink2(vec2(space::L, 0.0));
    let font = theme::narrow(12.0);
    let words = widgets::text_in(
        ui.painter(),
        place,
        Align2::LEFT_CENTER,
        title,
        font,
        theme.ink_quiet,
    );
    let line = Stroke::new(stroke::LINE, theme.line);
    let from = words.right() + space::M;
    if from < place.right() {
        ui.painter()
            .hline(from..=place.right(), rect.center().y, line);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
}

pub(crate) fn note(ui: &mut Ui, text: &str, theme: &Theme) {
    widgets::paragraph(ui, None, text, theme.ink_quiet, space::L);
}

/// What is wrong, with a sign beside it and not only in red.
fn trouble(ui: &mut Ui, text: &str, indent: f32, theme: &Theme) {
    let sign = Some((Icon::Error, theme.error));
    widgets::paragraph(ui, sign, text, theme.error, indent);
}

/// A field to choose from a list. Returns the place of what was clicked; `true` marks the present
/// choice.
fn choice_box<'a>(
    ui: &mut Ui,
    label: &str,
    shown: &str,
    entries: impl Iterator<Item = (bool, &'a str)>,
    theme: &Theme,
) -> Option<usize> {
    labelled(ui, label, theme, |ui| {
        let list = ComboBox::from_id_salt("choice")
            .width((ui.available_width() - space::L).max(LEAST_FIELD))
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let clicked =
                    |(here, name): (bool, &str)| ui.selectable_label(here, name).clicked();
                entries.map(clicked).collect::<Vec<bool>>()
            });
        list.response.accessible_name(label);
        list.inner?.iter().position(|clicked| *clicked)
    })
}

pub(crate) fn labelled<R>(
    ui: &mut Ui,
    label: &str,
    theme: &Theme,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let label_width = label_width(ui);
    ui.horizontal(|ui| {
        ui.add_space(space::L);
        ui.spacing_mut().item_spacing.x = 0.0;
        let place = vec2(label_width - space::S, size::FIELD);
        let (rect, _) = ui.allocate_exact_size(place, Sense::hover());
        let (font, color) = (theme::body(), theme.ink_quiet);
        widgets::text_in(
            ui.painter(),
            rect.with_max_x(rect.right() - space::S),
            Align2::LEFT_CENTER,
            label,
            font,
            color,
        );
        ui.push_id(label, add).inner
    })
    .inner
}

pub(crate) fn fact(ui: &mut Ui, label: &str, value: &str, theme: &Theme) {
    let label_width = label_width(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let place = rect.shrink2(vec2(space::L, 0.0));
    // A long value begins further to the left, a long name ends further to the right, as far as the other one
    // leaves room.
    let wide = |text| {
        let words = widgets::cut_text(ui.painter(), text, theme::body(), theme.ink, f32::INFINITY);
        words.size().x + 1.0
    };
    let usual = place.left() + label_width + 3.0;
    let named = place.left() + wide(label) + space::S;
    let latest = place.right() - wide(value);
    let begins = if latest < usual {
        latest.max(named).min(usual)
    } else {
        usual.max(named).min(latest)
    };
    let left = place.with_max_x(begins - space::S);
    let right = place.with_min_x(begins);
    for (place, text, color) in [(left, label, theme.ink_quiet), (right, value, theme.ink)] {
        let align = Align2::LEFT_CENTER;
        widgets::text_in(ui.painter(), place, align, text, theme::body(), color);
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{label}: {value}")));
}

/// The other element of a joint. A click selects it.
fn partner_link(ui: &mut Ui, id: u64, view: View<'_>) -> bool {
    let text = format!(
        "{} {}",
        texts::WITH.get(view.language),
        view.snapshot.element_name(id)
    );
    let width = ui.available_width();
    let color = view.theme.selection_mark;
    let galley = widgets::cut_text(ui.painter(), &text, theme::body(), color, width);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::click());
    if response.has_focus() {
        widgets::focus_frame(ui.painter(), rect.expand(2.0), view.theme);
    }
    let line = Stroke::new(stroke::LINE, color);
    if response.hovered() {
        ui.painter()
            .hline(rect.x_range(), rect.bottom() - 1.0, line);
    }
    ui.painter().galley(rect.min, galley, color);
    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &text));
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
