//! An uncommitted selection. Only the session knows what a tick means.
use egui::{
    Align2, Button, Color32, Rect, Sense, Ui, UiBuilder, WidgetInfo, accesskit::Role, vec2,
};
use egui::{Context, Event, Id, Key};
use frato_command::{
    CommandHost, CommandSpec, DocumentState, Language, Message, SelectionAttribute,
    SelectionPreview, SelectionValue, Text,
};
use serde_json::{Map, Value, json};

use super::running::{Source, Task, from};
use crate::input;
use crate::prompt::Request;
use crate::snapshot::{Snapshot, Target};
use crate::theme::{self, Theme};
use crate::widgets::{self, Rows};

const HEIGHT: f32 = 25.0;
const ADD: Text = Text::new("Add", "Dazu");
const NARROW: Text = Text::new("Only these", "Nur davon");
const REMOVE: Text = Text::new("Take out", "Weg davon");
const OPERATIONS: [(&str, Text); 3] = [("add", ADD), ("narrow", NARROW), ("remove", REMOVE)];

struct Clause {
    attribute: SelectionAttribute,
    ticks: Vec<SelectionValue>,
    bounds: Bounds,
}

#[derive(Default, Clone)]
struct Bounds {
    from: String,
    to: String,
}

impl Bounds {
    fn blank(&self) -> bool {
        self.from.trim().is_empty() && self.to.trim().is_empty()
    }

    fn range(&self, lang: Language) -> Result<Option<Value>, Message> {
        if self.blank() {
            return Ok(None);
        }
        let mm = |text: &str| {
            let text = text.trim();
            if text.is_empty() {
                return Ok(None);
            }
            if let Some(error) = input::two_readings(text, lang) {
                return Err(error.message);
            }
            if !text
                .chars()
                .all(|c| c.is_ascii_digit() || "., cCmM".contains(c))
                || text.matches([',', '.']).count() > 1
            {
                return Err(Message::new(
                    format!("“{text}” is not a length. Example: 2.5 mm."),
                    format!("„{text}“ ist keine Länge. Beispiel: 2,5 mm."),
                ));
            }
            let value = input::number(text, input::Measure::Length).map_err(|e| e.message)?;
            if !(0.0..=20_000_000.0).contains(&value) {
                return Err(Message::new(
                    "Use 0 to 20000000 mm.",
                    "0 bis 20000000 mm angeben.",
                ));
            }
            Ok(Some(value))
        };
        let (Some(min), Some(max)) = (mm(&self.from)?, mm(&self.to)?) else {
            return Err(Message::new(
                "Enter both From and To, or clear both.",
                "Von und Bis ausfüllen oder beide leeren.",
            ));
        };
        if min > max {
            return Err(Message::new(
                "From is greater than To. Enter the smaller length first.",
                "Von ist größer als Bis. Die kleinere Länge zuerst angeben.",
            ));
        }
        Ok(Some(json!({"min":min,"max":max})))
    }
}

struct Round {
    how: &'static str,
    clauses: Vec<Clause>,
}

impl Default for Round {
    fn default() -> Self {
        Self {
            how: "add",
            clauses: Vec::new(),
        }
    }
}

impl Round {
    fn clause(&self, key: &str) -> Option<&Clause> {
        self.clauses.iter().find(|c| c.attribute.key == key)
    }

    fn json(&self, lang: Language) -> Value {
        let mut terms = Map::new();
        for c in &self.clauses {
            let mut keys: Vec<_> = c.ticks.iter().map(|v| v.key.clone()).collect();
            if let Ok(Some(range)) = c.bounds.range(lang) {
                keys.push(range);
            }
            terms.insert(c.attribute.key.clone(), Value::Array(keys));
        }
        json!({"how": self.how, "where": terms})
    }

    fn describe(&self, lang: Language, first: bool) -> String {
        let prefix = match self.how {
            "narrow" => format!("; {} ", NARROW.get(lang).to_lowercase()),
            "remove" => format!("; {} ", REMOVE.get(lang).to_lowercase()),
            _ if first => String::new(),
            _ => Text::new(" plus ", " dazu ").get(lang).into(),
        };
        let mut parts = Vec::new();
        if self.how == "narrow" && self.clause("kind").is_none() {
            parts.push(Text::new("all kinds", "alle Arten").get(lang).into());
        }
        for c in &self.clauses {
            let mut values: Vec<_> = c.ticks.iter().map(|v| v.label.as_str()).collect();
            let range = format!("{} … {}", c.bounds.from, c.bounds.to);
            if !c.bounds.blank() {
                values.push(&range);
            }
            let words = values.join(Text::new(" or ", " oder ").get(lang));
            parts.push(match c.attribute.key.as_str() {
                "colour" | "kind" | "storey" | "section"
                    if !c.ticks.iter().any(|v| v.key.is_null()) =>
                {
                    words
                }
                _ => format!("{}: {words}", c.attribute.label),
            });
        }
        format!("{prefix}({})", parts.join(", "))
    }
}

#[derive(Default, PartialEq, Clone, Copy)]
enum Focus {
    Operation,
    #[default]
    Attributes,
    Values,
}

mod editor;
use editor::Editor;

#[derive(Default)]
pub(super) struct Panel {
    focus: Focus,
    cursor: usize,
    editor: Option<Editor>,
    search: String,
    matches: Vec<usize>,
    range_error: Option<Message>,
    opener: Option<Id>,
    rect: Option<(Rect, Rect)>,
    focused: bool,
    finish: Action,
    drawing: u64,
    stamp: Option<(u64, u64, bool, Language)>,
    frozen: Vec<Round>,
    current: Round,
    active: String,
    preview: SelectionPreview,
    glow: Option<std::sync::Arc<[u64]>>,
    summary: String,
    empty_model: bool,
    attributes: Rows,
    values: Rows,
}

#[derive(Default)]
enum Action {
    #[default]
    None,
    Close,
    Apply,
    Next,
    Previous,
    Operation(&'static str),
    Attribute(String),
    Tick(SelectionValue),
}

impl Panel {
    pub(super) fn open(panel: &mut Option<Self>, doc: &DocumentState) {
        if panel.as_ref().is_none_or(|p| p.drawing != doc.drawing) {
            *panel = Some(Self {
                drawing: doc.drawing,
                active: "kind".into(),
                ..Self::default()
            });
        }
        if let Some(panel) = panel {
            panel.editor = None;
            panel.rect = None; // Take focus once on the next frame, keeping the rounds.
        }
    }

    fn rounds(&self, preview: bool, lang: Language) -> Value {
        let last = (preview || !self.current.clauses.is_empty()).then_some(&self.current);
        let items: Vec<_> = self
            .frozen
            .iter()
            .chain(last)
            .map(|r| r.json(lang))
            .collect();
        json!({"items":items})
    }

    fn refresh(&mut self, host: &mut dyn CommandHost, doc: &DocumentState, lang: Language) {
        let joins = host.joins();
        let stamp = (doc.revision, doc.content, joins, lang);
        // A finished solid changes only content, a selection only revision. Neither
        // changes what is offered. A change to the model or visibility moves both.
        if let Some((revision, content, joined, language)) = self.stamp.replace(stamp)
            && (revision == doc.revision || content == doc.content)
            && joined == joins
            && language == lang
        {
            return;
        }
        host.speak(lang);
        self.range_error = self
            .frozen
            .iter()
            .chain([&self.current])
            .flat_map(|r| &r.clauses)
            .find_map(|c| c.bounds.range(lang).err());
        let draft = self.rounds(true, lang);
        self.preview = host.selection_preview(&draft, &self.active);
        let p = &mut self.preview;
        self.empty_model = p.attributes.is_empty();
        // Keep even the last tick of a vanished column reachable.
        for clause in &self.current.clauses {
            let key = &clause.attribute.key;
            if !p.attributes.iter().any(|a| a.key == *key) {
                p.attributes.push(clause.attribute.clone());
            }
            if *key == self.active && p.refusal.is_some() {
                for tick in &clause.ticks {
                    if !p.values.iter().any(|v| v.key == tick.key) {
                        p.values.push(SelectionValue {
                            count: 0,
                            ..tick.clone()
                        });
                    }
                }
            }
        }
        if !p.attributes.iter().any(|a| a.key == self.active) && !self.empty_model {
            self.active = "kind".into();
            self.preview = host.selection_preview(&draft, &self.active);
        }
        self.summary = self
            .frozen
            .iter()
            .chain([&self.current])
            .filter(|round| !round.clauses.is_empty())
            .enumerate()
            .map(|(i, r)| r.describe(lang, i == 0))
            .collect();
        self.glow = self
            .valid()
            .then(|| self.preview.selected.as_slice().into());
        self.filter();
    }

    fn valid(&self) -> bool {
        self.range_error.is_none() && !self.summary.is_empty() && self.preview.refusal.is_none()
    }

    fn change(&mut self, action: Action) {
        match action {
            Action::Operation(how) if !self.frozen.is_empty() => {
                self.focus = Focus::Operation;
                if self.current.how == how {
                    return;
                }
                self.current.how = how;
            }
            Action::Next
                if self.valid() && !self.current.clauses.is_empty() && self.frozen.len() < 31 =>
            {
                self.frozen.push(std::mem::take(&mut self.current));
                self.active = "kind".into();
                self.search.clear();
                self.focus = Focus::Attributes;
                self.cursor = 0;
                self.attributes.reveal(0);
                self.values.reveal(0);
            }
            Action::Previous if self.current.clauses.is_empty() => {
                let Some(last) = self.frozen.pop() else {
                    return;
                };
                self.current = last;
                self.search.clear();
                self.cursor = 0;
                self.values.reveal(0);
                self.focus = Focus::Attributes;
            }
            Action::Attribute(key) => {
                self.focus = Focus::Attributes;
                if self.active == key {
                    return;
                }
                self.active = key;
                self.search.clear();
                self.cursor = 0;
                self.values.reveal(0);
            }
            Action::Tick(value) => {
                self.focus = Focus::Values;
                let clauses = &mut self.current.clauses;
                if let Some(c) = clauses.iter_mut().find(|c| c.attribute.key == self.active) {
                    if let Some(i) = c.ticks.iter().position(|v| v.key == value.key) {
                        c.ticks.remove(i);
                    } else {
                        c.ticks.push(value);
                    }
                    clauses.retain(|c| !c.ticks.is_empty() || !c.bounds.blank());
                } else if let Some(a) = self
                    .preview
                    .attributes
                    .iter()
                    .find(|a| a.key == self.active)
                {
                    clauses.push(Clause {
                        attribute: a.clone(),
                        ticks: vec![value],
                        bounds: Bounds::default(),
                    });
                }
            }
            _ => return,
        }
        self.stamp = None;
    }

    fn key(&mut self, key: Key, shift: bool) -> Action {
        if self.editor.is_some() {
            self.end_edit(key, shift);
            return Action::None;
        }
        let back = key == Key::ArrowUp;
        let step = |at: usize, n: usize| {
            if back {
                at.saturating_sub(1)
            } else {
                (at + 1).min(n.saturating_sub(1))
            }
        };
        match key {
            Key::Enter if self.valid() => return Action::Apply,
            Key::Escape if self.focus == Focus::Values => self.focus = Focus::Attributes,
            Key::Escape => return Action::Close,
            Key::Tab if shift => return Action::Previous,
            Key::Tab => return Action::Next,
            Key::ArrowLeft => {
                self.focus = match self.focus {
                    Focus::Values => Focus::Attributes,
                    _ => Focus::Operation,
                }
            }
            Key::ArrowRight | Key::Space
                if self.focus == Focus::Values && self.cursor < self.fields() =>
            {
                self.edit(self.cursor);
            }
            Key::ArrowRight => {
                self.focus = match self.focus {
                    Focus::Operation => Focus::Attributes,
                    _ => Focus::Values,
                }
            }
            Key::ArrowUp | Key::ArrowDown => match self.focus {
                Focus::Operation => {
                    let at = OPERATIONS
                        .iter()
                        .position(|(how, _)| *how == self.current.how)
                        .unwrap_or_default();
                    if let Some((how, _)) = OPERATIONS.get(step(at, OPERATIONS.len())) {
                        return Action::Operation(how);
                    }
                }
                Focus::Attributes => {
                    let columns = &self.preview.attributes;
                    let at = columns
                        .iter()
                        .position(|a| a.key == self.active)
                        .unwrap_or_default();
                    let index = step(at, columns.len());
                    if let Some(a) = columns.get(index) {
                        self.attributes.reveal(index);
                        return Action::Attribute(a.key.clone());
                    }
                }
                Focus::Values => {
                    let fields = self.fields();
                    self.cursor = step(self.cursor, fields + self.matches.len());
                    self.values.reveal(self.cursor.saturating_sub(fields));
                }
            },
            Key::Space if self.focus == Focus::Values => {
                if let Some(v) = self
                    .matches
                    .get(self.cursor.saturating_sub(self.fields()))
                    .and_then(|i| self.preview.values.get(*i))
                {
                    return Action::Tick(v.clone());
                }
            }
            Key::Space if self.focus == Focus::Attributes => self.focus = Focus::Values,
            _ => {}
        }
        Action::None
    }

    fn show(&mut self, ui: &mut Ui, theme: &Theme, lang: Language) -> Action {
        let id = focus_id();
        let held = ui.memory(|m| m.has_focus(id));
        ui.interact(ui.max_rect(), id, Sense::FOCUSABLE);
        if self.focused && self.editor.is_none() {
            ui.memory_mut(|m| {
                // egui drops focus on a viewport click and on the first frame after a
                // modal closes. Keep it only if this widget lost it to nobody.
                if held && m.focused().is_none() {
                    m.request_focus(id);
                }
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
        let mut action = Action::None;
        let number = self.frozen.len() + 1;
        ui.horizontal(|ui| {
            let title = Text::new("By attribute", "Nach Attribut").get(lang);
            let round = Text::new("Round", "Runde").get(lang);
            ui.strong(format!("{title}   ·   {round} {number}"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(Text::new("Close", "Schließen").get(lang))
                    .clicked()
                {
                    action = Action::Close;
                }
            });
        });
        ui.horizontal(|ui| {
            for (how, name) in OPERATIONS {
                let button = Button::selectable(self.current.how == how, name.get(lang));
                let response = ui.add_enabled(number > 1 || how == "add", button);
                if self.focused && self.focus == Focus::Operation && how == self.current.how {
                    widgets::focus_frame(ui.painter(), response.rect, theme);
                }
                if response.clicked() {
                    action = Action::Operation(how);
                }
            }
        });
        ui.separator();
        let size = ui.available_size();
        let height = (size.y - 126.0).max(size.y * 0.46);
        let (lists, _) = ui.allocate_exact_size(vec2(size.x, height), Sense::hover());
        let x = lists.left() + lists.width() * 0.41;
        let left = lists.with_max_x(x - 4.0);
        let right = lists.with_min_x(x + 4.0);
        ui.painter().vline(x, lists.y_range(), (1.0, theme.line));
        if self.empty_model && self.preview.attributes.is_empty() {
            ui.scope_builder(UiBuilder::new().max_rect(lists), |ui| {
                widgets::empty_state(
                    ui,
                    Text::new("No visible parts", "Keine sichtbaren Teile").get(lang),
                    theme,
                );
            });
        } else {
            ui.scope_builder(UiBuilder::new().max_rect(left), |ui| {
                let columns = &self.preview.attributes;
                self.attributes
                    .show(ui, "attributes", HEIGHT, columns.len(), |ui, i| {
                        let Some(a) = columns.get(i) else { return };
                        let used = self.current.clause(&a.key).is_some();
                        let active = self.active == a.key;
                        let focus = active && self.focused && self.focus == Focus::Attributes;
                        if row(ui, theme, &a.label, active, focus, used, None) {
                            action = Action::Attribute(a.key.clone());
                        }
                    });
            });
            ui.scope_builder(UiBuilder::new().max_rect(right), |ui| {
                let fields = self.fields();
                self.show_fields(ui, theme, lang);
                if self.matches.is_empty() {
                    ui.label(Text::new("No matching values", "Keine passenden Werte").get(lang));
                    return;
                }
                let values = &self.preview.values;
                let clause = self.current.clause(&self.active);
                self.values
                    .show(ui, "values", HEIGHT, self.matches.len(), |ui, i| {
                        let Some(v) = self.matches.get(i).and_then(|index| values.get(*index))
                        else {
                            return;
                        };
                        let yes = clause.is_some_and(|c| c.ticks.iter().any(|t| t.key == v.key));
                        let focus = self.focused
                            && self.focus == Focus::Values
                            && self.cursor == fields + i;
                        if row(ui, theme, &v.label, false, focus, yes, Some(v)) {
                            self.cursor = fields + i;
                            action = Action::Tick(v.clone());
                        }
                    });
            });
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let blank = self.current.clauses.is_empty();
            let previous = Button::new(Text::new("Previous round", "Vorige Runde").get(lang));
            if ui.add_enabled(blank && number > 1, previous).clicked() {
                action = Action::Previous;
            }
            let next = Button::new(Text::new("Next round", "Nächste Runde").get(lang));
            if ui
                .add_enabled(self.valid() && !blank && number < 32, next)
                .clicked()
            {
                action = Action::Next;
            }
        });
        ui.horizontal(|ui| {
            let apply = Button::new(Text::new("Apply", "Übernehmen").get(lang));
            if ui.add_enabled(self.valid(), apply).clicked() {
                action = Action::Apply;
            }
            if self.range_error.is_none() && self.preview.refusal.is_none() {
                let label = Text::new("Preview · Parts", "Vorschau · Teile").get(lang);
                ui.strong(format!("{label}: {}", self.preview.selected.len()));
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("summary")
            .show(ui, |ui| {
                if let Some(error) = self.range_error.as_ref().or(self.preview.refusal.as_ref()) {
                    ui.colored_label(theme.error, error.get(lang));
                }
                ui.add(egui::Label::new(&self.summary).wrap());
            });
        action
    }
}

fn row(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    active: bool,
    focus: bool,
    yes: bool,
    value: Option<&SelectionValue>,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    let p = ui.painter();
    if active || response.hovered() {
        p.rect_filled(
            rect.shrink(1.0),
            3,
            if active {
                theme.selection
            } else {
                theme.raised
            },
        );
    }
    let mut text = rect.shrink2(vec2(5.0, 0.0));
    if focus {
        widgets::focus_frame(p, rect.shrink(1.0), theme);
    }
    if yes || value.is_some() {
        let mark = Rect::from_center_size(text.left_center() + vec2(7.0, 0.0), vec2(13.0, 13.0));
        p.rect_stroke(mark, 2, (1.0, theme.outline), egui::StrokeKind::Inside);
        if yes {
            let at = mark.center();
            p.add(egui::Shape::line(
                vec![
                    at + vec2(-4.0, 0.0),
                    at + vec2(-1.0, 3.0),
                    at + vec2(5.0, -4.0),
                ],
                (2.0, theme.ink),
            ));
        }
        text.min.x += 19.0;
    }
    let mut name = label.to_owned();
    if let Some(v) = value {
        if let Some([r, g, b]) = v.colour {
            let square =
                Rect::from_center_size(text.left_center() + vec2(7.0, 0.0), vec2(14.0, 14.0));
            p.rect_filled(square, 2, Color32::from_rgb(r, g, b));
            p.rect_stroke(square, 2, (1.0, theme.outline), egui::StrokeKind::Inside);
            text.min.x += 20.0;
        }
        let count = widgets::text_in(
            p,
            text,
            Align2::RIGHT_CENTER,
            &v.count.to_string(),
            theme::small(),
            theme.ink_quiet,
        );
        text.max.x = count.left() - 6.0;
        name = format!("{label} ({})", v.count);
    }
    widgets::text_in(
        p,
        text,
        Align2::LEFT_CENTER,
        label,
        theme::body(),
        theme.ink,
    );
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, yes || active, &name));
    response.on_hover_text(label).clicked()
}

pub(super) fn focus_id() -> Id {
    Id::unique("attribute selection")
}

impl Snapshot {
    /// Before a command can silently take the parts hidden by the preview.
    pub(crate) fn preview_refusal(&self, spec: &CommandSpec, target: &Target) -> Option<Message> {
        if !self.previewing
            || self.has_plan
            || self.selection.is_empty()
            || matches!(target, Target::Named | Target::All)
            || matches!(spec.id, "edit.select" | "assembly.alike" | "joint.edit")
            // The section box reads the choice directly, without an elements parameter.
            || !(spec.id == "view.section_box" || spec.params.iter().any(input::follows_selection))
        {
            return None;
        }
        Some(Message::new(
            "In the panel, Enter or “Apply” selects the striped parts. Esc drops the preview.",
            "In der Leiste wählt Enter oder „Übernehmen“ die schraffierten Teile. Esc verwirft die Vorschau.",
        ))
    }
}

impl super::Ui {
    pub(super) fn attribute_preview(&self) -> Option<&std::sync::Arc<[u64]>> {
        self.attributes
            .as_ref()
            .filter(|p| self.board.open().is_none() && p.drawing == self.snapshot.document.drawing)
            .and_then(|p| p.glow.as_ref())
    }

    // Before the command bar, shortcuts, or egui's pending Tab traversal.
    pub(super) fn attribute_keys(&mut self, ctx: &Context, host: &mut dyn CommandHost) {
        let busy = self.is_busy() || self.board.open().is_some();
        let Some(panel) = self.attributes.as_mut() else {
            return;
        };
        let doc = &self.snapshot.document;
        if doc.drawing != panel.drawing {
            return;
        }
        let focus = ctx.memory(|m| m.focused());
        let press = ctx.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()));
        if busy {
            panel.focused = false;
        } else if panel.rect.is_none() {
            panel.opener = focus;
            panel.focused = true;
            ctx.memory_mut(|m| m.request_focus(focus_id()));
        } else if let Some(((rect, _), pos)) = panel
            .rect
            .zip(press)
            .filter(|((_, model), p)| !model.contains(*p))
        {
            panel.focused = rect.contains(pos);
            if panel.focused {
                panel.editor = None;
                ctx.memory_mut(|m| m.request_focus(focus_id()));
            }
        } else if let Some(id) = focus {
            panel.focused = panel.owns(id);
        }
        if !panel.focused {
            if let Some(id) = focus.filter(|id| panel.owns(*id)) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
            panel.editor = None;
            return;
        }
        if self.dragging {
            return;
        }
        let editing = panel.editor.is_some();
        // Route the entire first keystroke (key and text) before shortcut matching.
        if !editing && super::keyboard::typing(ctx) {
            panel.focused = false;
            self.strokes.words = true;
            ctx.memory_mut(|m| m.request_focus(crate::bar::id()));
            return;
        }
        let mut keys = Vec::new();
        ctx.input_mut(|input| {
            input.events.retain(|e| match e {
                Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } if !modifiers.command
                    && !modifiers.ctrl
                    && !modifiers.alt
                    && (matches!(key, Key::Tab | Key::Escape | Key::Enter)
                        || !editing
                            && matches!(
                                key,
                                Key::ArrowUp
                                    | Key::ArrowDown
                                    | Key::ArrowLeft
                                    | Key::ArrowRight
                                    | Key::Space
                            )) =>
                {
                    if *pressed {
                        keys.push((*key, modifiers.shift));
                    }
                    false
                }
                Event::Text(s) if !editing && s == " " => false,
                _ => true,
            })
        });
        if keys.is_empty() {
            return;
        }
        ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        ctx.request_repaint();
        let lang = self.settings.language;
        for (key, shift) in keys {
            panel.refresh(host, doc, lang);
            let action = panel.key(key, shift);
            if matches!(action, Action::Close | Action::Apply) {
                panel.finish = action;
                break;
            }
            panel.change(action);
        }
        panel.refresh(host, doc, lang);
        panel.focus_editor(ctx);
    }

    pub(super) fn choose_by_attribute(
        &mut self,
        root: &mut Ui,
        host: &mut dyn CommandHost,
        model: &mut Rect,
        theme: &Theme,
    ) -> Option<Task> {
        let panel = self.attributes.as_mut()?;
        let doc = &self.snapshot.document;
        if doc.drawing != panel.drawing {
            self.attributes = None;
            return None;
        }
        if self.board.open().is_some() {
            return None;
        }
        let lang = self.settings.language;
        panel.refresh(host, doc, lang);
        let width = 386.0_f32.min(model.width() * 0.72);
        let rect = model.with_max_x(model.left() + width);
        model.min.x = rect.right();
        panel.rect = Some((rect, *model));
        root.painter().rect_filled(rect, 0, theme.panel);
        let inner = rect.shrink(8.0);
        let action = root
            .scope_builder(
                UiBuilder::new().id_salt("by attribute").max_rect(inner),
                |ui| {
                    ui.set_clip_rect(rect);
                    panel.show(ui, theme, lang)
                },
            )
            .inner;
        let action = if matches!(action, Action::None) {
            std::mem::take(&mut panel.finish)
        } else {
            action
        };
        if panel.stamp.is_none() {
            panel.refresh(host, doc, lang);
            root.ctx().request_repaint();
        }
        if matches!(action, Action::None) {
            return None;
        }
        root.ctx().request_repaint();
        let task = match action {
            Action::Apply if panel.valid() => {
                let params = json!({"rounds":panel.rounds(false, lang)});
                Some(from(
                    Request {
                        id: "edit.select",
                        params,
                    },
                    Source::Other,
                ))
            }
            Action::Close => None,
            _ => {
                panel.editor = None;
                panel.focus_editor(root.ctx());
                panel.change(action);
                panel.refresh(host, doc, lang);
                return None;
            }
        };
        root.memory_mut(|m| m.request_focus(panel.opener.unwrap_or_else(crate::bar::id)));
        self.attributes = None;
        task
    }
}
