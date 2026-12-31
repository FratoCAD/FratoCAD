//! The dialog with everything that is kept for the person and not for the drawing: groups at the left, the
//! settings of one group at the right, and a search over all of them. Every change counts at once. What there
//! is to set stands in the [`table`].

mod key_page;
mod table;

use std::collections::BTreeMap;

use egui::{
    Align2, Context, CursorIcon, Event, Id, Rect, Response, Role, ScrollArea, Sense, Stroke, Ui,
    UiBuilder, WidgetInfo, pos2, vec2,
};
use frato_command::{CommandHost, CuttingChoice, Language, Message, ParamKind};
use serde_json::{Value, json};

use crate::{
    Settings, defaults, dialogs, fit,
    icons::Icon,
    input,
    notices::{Level, Said},
    prompt::{Prompt, Request},
    sheets,
    snapshot::Snapshot,
    suggest, swatch, texts,
    theme::{self, Theme, size, space, stroke as lines},
    widgets::{self, FieldLook},
    window,
};
use key_page::KeyPage;
use table::plain;
pub use table::{
    OF_BARS, SettingAction, SettingChoice, SettingControl, SettingGroup, SettingRow, SettingTaker,
};

/// The dialog grows with the window up to this size.
const LARGEST: [f32; 2] = [920.0, 680.0];
/// The groups at the left, and the narrowest page beside them.
const GROUPS: f32 = 172.0;
const NARROWEST: f32 = 300.0;
/// Where the text of a setting begins; before it stands the mark.
const GUTTER: f32 = 14.0;
/// With less room for the words the control stands below them.
const WORDS: f32 = 236.0;
/// The least height of the list of keys. In a low window the page is scrolled instead.
const KEY_LIST: f32 = 260.0;

/// What the dialog shows and changes.
pub(crate) struct World<'a> {
    pub settings: &'a mut Settings,
    pub snapshot: &'a mut Snapshot,
    pub prompt: &'a mut Prompt,
    /// The rows of the program around the window.
    pub rows: &'a [SettingRow],
    /// Says what cannot be, and has the sheets.
    pub host: &'a dyn CommandHost,
    /// The last message of the window, which lies behind the dialog.
    pub said: Option<&'a Said>,
}

/// What the controls need for drawing.
#[derive(Clone, Copy)]
struct View<'a> {
    host: &'a dyn CommandHost,
    prompt: &'a Prompt,
    snapshot: &'a Snapshot,
    theme: &'a Theme,
    language: Language,
}

/// What somebody did with a setting.
enum Act {
    Set(&'static str, Value),
    Back(&'static str),
    Run(Request),
}

#[derive(Debug, Default)]
pub(crate) struct Dialog {
    pub open: Option<SettingGroup>,
    /// It was open in the frame before.
    is_shown: bool,
    search: String,
    /// The fields that take what is typed without a field in hand: the search, and the filter of the keys.
    fields: [Option<Id>; 2],
    keys: KeyPage,
    /// What stands in the fields while somebody writes.
    written: BTreeMap<&'static str, String>,
    /// Why it cannot be taken.
    wrong: BTreeMap<&'static str, Message>,
    /// The page is to be put back, and nobody has said yes yet.
    asks: bool,
    /// The last message when somebody did something here. A newer one is the answer.
    heard: Option<Said>,
    /// What a field sent to a command that may still refuse it.
    sent: Option<(&'static str, String)>,
    /// A message that can be read here and need not be shown anywhere else.
    pub told: Option<Message>,
}

impl Dialog {
    pub fn show(&mut self, ctx: &Context, world: World<'_>, theme: &Theme) -> Vec<Request> {
        let World {
            settings,
            snapshot,
            prompt,
            rows,
            host,
            said,
        } = world;
        let Some(group) = self.open else {
            return Vec::new();
        };
        let is_fresh = !std::mem::replace(&mut self.is_shown, true);
        if is_fresh {
            self.heard = said.cloned();
        }
        if let Some(said) = said.filter(|said| self.heard.as_ref() != Some(*said)) {
            self.told = Some(said.message.clone());
            if let Some((id, text)) = self.sent.take()
                && said.level == Level::Error
            {
                self.written.insert(id, text);
                self.wrong.insert(id, said.message.clone());
                self.heard = Some(said.clone());
            }
        }
        let language = settings.language;
        let was_capturing = self.keys.is_capturing();
        self.keys.capture_keys(ctx, snapshot);
        self.letters_to_search(ctx, group);
        let sheets = host.sheet_view();
        let mut table = table::of_window(settings, prompt, snapshot, &sheets);
        table.extend_from_slice(rows);
        table.sort_by_key(|row| (row.group as u8, row.place));

        let mut acts = Vec::new();
        let screen = ctx.content_rect();
        let [width, height] = LARGEST;
        let width = fit::up_to(width, screen.width() - 60.0);
        let height = fit::up_to(height, screen.height() - 76.0);
        let shown = dialogs::modal("frato settings", theme).show(ctx, |ui| {
            ui.set_width(width);
            ui.set_height(height);
            let whole = ui.max_rect();
            let head = whole.with_max_y(whole.top() + size::BUTTON);
            let foot = whole.with_min_y((whole.bottom() - size::BUTTON).max(head.bottom()));
            let body = whole
                .with_min_y(head.bottom() + space::L)
                .with_max_y((foot.top() - space::L).max(head.bottom() + space::L));
            let field = self.head(ui, head, theme, language);
            if is_fresh && group != SettingGroup::Keys {
                field.request_focus();
            }
            let view = View {
                host,
                prompt,
                snapshot,
                theme,
                language,
            };
            let is_wide = whole.width() >= GROUPS + NARROWEST;
            let page = if is_wide {
                let left = body.with_max_x(body.left() + GROUPS);
                self.groups(ui, left, group, view);
                let line = Stroke::new(lines::LINE, theme.line);
                let between = left.right() + space::M;
                ui.painter().vline(between, body.y_range(), line);
                body.with_min_x(between + space::M)
            } else {
                let above = body.with_max_y(body.top() + size::FIELD);
                self.group_list(ui, above, group, view);
                body.with_min_y((above.bottom() + space::M).min(body.bottom()))
            };
            self.fields[1] = None;
            let builder = UiBuilder::new().id_salt("page").max_rect(page);
            ui.scope_builder(builder, |ui| {
                let is_search = !self.search.trim().is_empty();
                let area = ScrollArea::vertical()
                    .id_salt(if is_search { "found" } else { group.title().en })
                    .auto_shrink([false, false]);
                let room = ui.available_height();
                area.show(ui, |ui| {
                    // The list of keys changes the snapshot below, so the look at it ends before.
                    let view = View {
                        host,
                        prompt,
                        snapshot,
                        theme,
                        language,
                    };
                    if is_search {
                        let found = table::found(&table, &self.search, view.snapshot);
                        self.list(ui, &found, true, view, &mut acts);
                        return;
                    }
                    let own: Vec<_> = table.iter().filter(|row| row.group == group).collect();
                    let top = ui.cursor().top();
                    self.list(ui, &own, false, view, &mut acts);
                    if group == SettingGroup::Keys {
                        ui.add_space(space::M);
                        let left = room - (ui.cursor().top() - top) - space::M;
                        let list = vec2(ui.available_width(), left.max(KEY_LIST));
                        let (list, _) = ui.allocate_exact_size(list, Sense::hover());
                        // In line with the settings above it.
                        let (left, right) = (list.left() + GUTTER, list.right() - space::M);
                        let list = list.with_min_x(left).with_max_x(right.max(left));
                        let builder = UiBuilder::new().id_salt("keys").max_rect(list);
                        let filter = ui.scope_builder(builder, |ui| {
                            self.keys.show(ui, snapshot, theme, language)
                        });
                        let filter = filter.inner;
                        if is_fresh {
                            filter.request_focus();
                        }
                        self.fields[1] = Some(filter.id);
                    }
                });
            });
            let changed: Vec<&SettingRow> = table
                .iter()
                .filter(|row| row.group == group && row.is_changed())
                .collect();
            let has_own = group == SettingGroup::Keys && !snapshot.keys.choice.own.is_empty();
            self.foot(
                ui,
                foot,
                (&changed, has_own),
                (theme, language),
                said,
                &mut acts,
            )
        });
        if shown.inner {
            let mut choice = snapshot.keys.choice.clone();
            choice.own.clear();
            snapshot.set_keys(choice);
        }

        let mut requests = Vec::new();
        if !acts.is_empty() {
            self.heard = said.cloned();
            self.sent = None;
        }
        for act in acts {
            self.carry_out(act, &table, (settings, prompt, snapshot), &mut requests);
        }
        if shown.should_close() && !was_capturing && !std::mem::take(&mut self.asks) {
            self.open = None;
        }
        // What was asked for lies behind this dialog otherwise.
        let opens = |request: &Request| {
            let is_empty = request
                .params
                .as_object()
                .is_none_or(serde_json::Map::is_empty);
            request.id == window::LAYOUT || is_empty && sheets::Tab::of(request.id).is_some()
        };
        if requests.iter().any(opens) {
            self.open = None;
        }
        if self.open.is_none() {
            *self = Self::default();
        }
        if settings.keys != snapshot.keys.choice {
            settings.keys = snapshot.keys.choice.clone();
        }
        requests
    }

    /// Whoever types with no field in hand looks for something.
    fn letters_to_search(&self, ctx: &Context, group: SettingGroup) {
        let is_letter =
            |event: &Event| matches!(event, Event::Text(text) if !text.trim().is_empty());
        let is_typed = ctx.input(|input| input.events.iter().any(is_letter));
        if !is_typed || self.keys.is_capturing() || ctx.text_edit_focused() {
            return;
        }
        let [search, filter] = self.fields;
        let is_key = group == SettingGroup::Keys && self.search.is_empty();
        if let Some(field) = filter.filter(|_| is_key).or(search) {
            ctx.memory_mut(|memory| memory.request_focus(field));
        }
    }

    /// The title and the search.
    fn head(&mut self, ui: &mut Ui, place: Rect, theme: &Theme, language: Language) -> Response {
        let title = texts::SETTINGS.get(language);
        let font = theme::strong(theme::text::INPUT);
        let title = widgets::cut_text(ui.painter(), title, font, theme.ink, place.width());
        let words = Rect::from_min_size(place.min, vec2(title.size().x, place.height()));
        let at = pos2(words.left(), words.center().y - title.size().y / 2.0);
        ui.painter().galley(at, title, theme.ink);
        let label = ui.allocate_rect(words, Sense::hover());
        let title = texts::SETTINGS.get(language);
        label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));

        let look = FieldLook {
            name: texts::FIND_SETTING.get(language),
            hint: texts::FIND_SETTING.get(language),
            unit: "",
            failed: false,
        };
        let has_text = !self.search.is_empty();
        let room = place.right() - words.right() - space::XL;
        let width = fit::up_to(320.0, room);
        let field = place.with_min_x(place.right() - width);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let builder = UiBuilder::new()
            .id_salt("search")
            .max_rect(field)
            .layout(layout);
        let field = ui.scope_builder(builder, |ui| {
            if has_text {
                let label = texts::EMPTY_SEARCH.get(language);
                if widgets::icon_button(ui, theme, Icon::Close, label, size::TOOL).clicked() {
                    self.search.clear();
                }
            }
            let width = ui.available_width();
            ui.push_id("text", |ui| {
                widgets::text_field(ui, &mut self.search, width, look, theme)
            })
            .inner
        });
        self.fields[0] = Some(field.inner.id);
        field.inner
    }

    /// Goes to another group.
    fn turn_to(&mut self, group: SettingGroup) {
        self.open = Some(group);
        self.search.clear();
        self.asks = false;
        self.keys.leave();
    }

    /// The groups, one below the other.
    fn groups(&mut self, ui: &mut Ui, place: Rect, group: SettingGroup, view: View<'_>) {
        let View {
            theme, language, ..
        } = view;
        let is_search = !self.search.trim().is_empty();
        // All of them are in sight in the least window too.
        let height = (place.height() / SettingGroup::ALL.len() as f32).clamp(23.0, 30.0);
        let builder = UiBuilder::new().id_salt("groups").max_rect(place);
        ui.scope_builder(builder, |ui| {
            let area = ScrollArea::vertical().auto_shrink([false, false]);
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for own in SettingGroup::ALL {
                    let wanted = vec2(ui.available_width(), height);
                    let (rect, response) = ui.allocate_exact_size(wanted, Sense::click());
                    let is_on = own == group && !is_search;
                    let painter = ui.painter();
                    if is_on {
                        widgets::selected_ground(painter, rect, theme);
                    } else if response.hovered() {
                        painter.rect_filled(rect, widgets::CORNER, theme.raised);
                    }
                    if response.has_focus() {
                        widgets::focus_frame(painter, rect, theme);
                    }
                    let font = if is_on {
                        theme::strong(theme::text::BODY)
                    } else {
                        theme::body()
                    };
                    let title = own.title().get(language);
                    let words = rect.shrink2(vec2(space::L, 0.0));
                    let align = Align2::LEFT_CENTER;
                    widgets::text_in(painter, words, align, title, font, theme.ink);
                    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, is_on, title));
                    widgets::shown_to_keyboard(ui, &response);
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.turn_to(own);
                    }
                }
            });
        });
    }

    /// The groups as one field, where there is no room beside the page.
    fn group_list(&mut self, ui: &mut Ui, place: Rect, group: SettingGroup, view: View<'_>) {
        let titles = SettingGroup::ALL.map(|own| own.title().get(view.language));
        let is_search = !self.search.trim().is_empty();
        let on = SettingGroup::ALL.iter().position(|own| *own == group);
        let on = on.filter(|_| !is_search);
        let builder = UiBuilder::new().id_salt("groups").max_rect(place);
        let name = texts::SETTINGS.get(view.language);
        let picked = ui.scope_builder(builder, |ui| {
            widgets::dropdown(ui, view.theme, name, &titles, on, place.width())
        });
        let picked = picked.inner.and_then(|index| SettingGroup::ALL.get(index));
        if let Some(own) = picked {
            self.turn_to(*own);
        }
    }

    /// The button that ends the dialog, the way back to the usual values, and what the window said last.
    /// Returns whether the own keys are to go as well.
    fn foot(
        &mut self,
        ui: &mut Ui,
        place: Rect,
        (changed, has_own_keys): (&[&SettingRow], bool),
        (theme, language): (&Theme, Language),
        said: Option<&Said>,
        acts: &mut Vec<Act>,
    ) -> bool {
        let is_search = !self.search.trim().is_empty();
        let can_go_back = !is_search && (has_own_keys || !changed.is_empty());
        self.asks &= can_go_back;
        let mut goes_back = false;
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let builder = UiBuilder::new()
            .id_salt("foot")
            .max_rect(place)
            .layout(layout);
        ui.scope_builder(builder, |ui| {
            let button = |ui: &mut Ui, text: frato_command::Text, keys, primary| {
                widgets::text_button(ui, theme, text.get(language), keys, primary).clicked()
            };
            let mut told = (String::new(), theme.ink);
            if self.asks {
                if button(ui, texts::CANCEL, Some("Esc"), false) {
                    self.asks = false;
                }
                goes_back = button(ui, texts::PUT_BACK_NOW, None, true);
                let names = changed.iter().map(|row| row.name.get(language));
                let keys = has_own_keys.then(|| texts::OWN_KEYS.get(language));
                let names: Vec<&str> = names.chain(keys).collect();
                let asks = texts::PUT_BACK_ASKS.get(language);
                told.0 = format!("{asks} {}", names.join(", "));
            } else {
                if button(ui, texts::DONE, Some("Esc"), true) {
                    self.open = None;
                }
                if can_go_back && button(ui, texts::PUT_PAGE_BACK, None, false) {
                    self.asks = true;
                }
                if let Some(said) = said.filter(|said| self.heard.as_ref() != Some(*said)) {
                    let is_error = said.level == Level::Error;
                    let ink = if is_error { theme.error } else { theme.ink };
                    told = (said.message.get(language).to_owned(), ink);
                }
            }
            let (text, ink) = told;
            if !text.is_empty() {
                let rest = ui.available_rect_before_wrap();
                let room = (rest.width() - space::M).max(0.0);
                let painter = ui.painter();
                let mut job =
                    egui::text::LayoutJob::simple(text.clone(), theme::small(), ink, room);
                job.wrap.max_rows = 2;
                let words = painter.layout_job(job);
                let at = pos2(rest.left(), rest.center().y - words.size().y / 2.0);
                let taken = Rect::from_min_size(at, words.size());
                painter.galley(at, words, ink);
                let label = ui.allocate_rect(taken, Sense::hover());
                label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
                label.on_hover_text(text);
            }
        });
        if goes_back {
            self.asks = false;
            acts.extend(changed.iter().map(|row| Act::Back(row.id)));
        }
        goes_back && has_own_keys
    }

    /// Settings one below the other, with headings between them.
    fn list(
        &mut self,
        ui: &mut Ui,
        rows: &[&SettingRow],
        is_search: bool,
        view: View<'_>,
        acts: &mut Vec<Act>,
    ) {
        let View {
            theme, language, ..
        } = view;
        ui.spacing_mut().item_spacing.y = 0.0;
        if is_search && rows.is_empty() {
            let reason = if table::is_of_units(&self.search) {
                texts::ONLY_MILLIMETRES
            } else {
                texts::NO_SETTING_FOUND
            };
            widgets::empty_state(ui, reason.get(language), theme);
        }
        let mut last = "";
        for row in rows {
            let part = if is_search {
                row.group.title()
            } else {
                row.part
            };
            let part = part.get(language);
            if part != last && !part.is_empty() {
                let above = if row.id == rows.first().map_or("", |first| first.id) {
                    0.0
                } else {
                    space::L
                };
                ui.add_space(above);
                let wanted = vec2(ui.available_width(), size::ROW);
                let (rect, label) = ui.allocate_exact_size(wanted, Sense::hover());
                let words = rect.with_min_x(rect.left() + GUTTER);
                let (font, align) = (theme::strong(theme::text::TITLE), Align2::LEFT_CENTER);
                widgets::text_in(ui.painter(), words, align, part, font, theme.ink);
                label.widget_info(|| WidgetInfo::labeled(Role::Heading, true, part));
            }
            last = part;
            ui.push_id(row.id, |ui| self.row(ui, row, view, acts));
        }
        ui.add_space(space::M);
    }

    /// One setting: its name and explanation, and the control beside or below them.
    fn row(&mut self, ui: &mut Ui, row: &SettingRow, view: View<'_>, acts: &mut Vec<Act>) {
        const PAD: f32 = 9.0;
        let View {
            theme, language, ..
        } = view;
        let width = (ui.available_width() - space::M).max(GUTTER + 1.0);
        let inner = width - GUTTER;
        let control = control_width(ui, row, view).min(inner);
        let is_beside = control > 0.0 && inner - control - space::XL >= WORDS;
        let room = if is_beside {
            inner - control - space::XL
        } else {
            inner
        };
        let mut lines = vec![(row.help.get(language), theme.ink_quiet)];
        let note = row.note.get(language);
        if !note.is_empty() {
            lines.push((note, theme.ink));
        }
        let is_written = self.written.contains_key(row.id);
        let unused = if is_written { None } else { unused(row, view) };
        if let Some(wrong) = self.wrong.get(row.id).or(unused.as_ref()) {
            lines.push((wrong.get(language), theme.error));
        }
        let said: Vec<&str> = lines.iter().map(|(text, _)| *text).collect();
        let says = format!("{}. {}", row.name.get(language), said.join(" "));
        let lines: Vec<_> = lines
            .into_iter()
            .map(|(text, ink)| {
                let painter = ui.painter();
                (
                    painter.layout(text.to_owned(), theme::small(), ink, room),
                    ink,
                )
            })
            .collect();
        const NAME: f32 = 20.0;
        let texts: f32 = lines.iter().map(|(line, _)| line.size().y + 1.0).sum();
        let words = NAME + texts;
        let height = if is_beside || control <= 0.0 {
            words.max(size::FIELD)
        } else {
            words + space::S + size::FIELD
        };
        let whole = vec2(width, height + 2.0 * PAD);
        let (rect, label) = ui.allocate_exact_size(whole, Sense::hover());
        label.widget_info(|| WidgetInfo::labeled(Role::Label, true, &says));
        let line = Stroke::new(lines::LINE, theme.line);
        let painter = ui.painter();
        painter.hline(rect.x_range(), rect.bottom(), line);

        let left = rect.left() + GUTTER;
        let top = rect.top() + PAD;
        let line = Rect::from_min_size(pos2(left, top), vec2(room, NAME));
        let is_changed = row.is_changed();
        let back = texts::PUT_BACK.get(language);
        let back_width = if is_changed { 86.0 } else { 0.0 };
        let (font, align) = (theme::body(), Align2::LEFT_CENTER);
        let name = row.name.get(language);
        let place = line.with_max_x((line.right() - back_width).max(line.left()));
        let taken = widgets::text_in(painter, place, align, name, font, theme.ink);
        let mut below = top + NAME;
        for (words, ink) in lines {
            let next = below + words.size().y + 1.0;
            painter.galley(pos2(left, below), words, ink);
            below = next;
        }
        if is_changed {
            // Blue stands for what somebody has chosen; the words beside the name say the same.
            let dot = pos2(rect.left() + 5.0, line.center().y);
            painter.circle_filled(dot, 3.0, theme.selection_mark);
            let to = texts::PUT_BACK_TO.get(language);
            let says = format!("{name}: {to} „{}“", row.usual_shown(language));
            let place = Rect::from_min_max(
                pos2(taken.right() + space::S, line.top() - 1.0),
                pos2(line.right().max(taken.right() + back_width), line.bottom()),
            );
            let builder = UiBuilder::new().id_salt("back").max_rect(place);
            let link = |ui: &mut Ui| widgets::link(ui, back, (&says, &says), 22.0, theme);
            let is_back = ui.scope_builder(builder, link);
            if is_back.inner {
                acts.push(Act::Back(row.id));
            }
        }
        if control <= 0.0 {
            return;
        }
        let at = if is_beside {
            pos2(rect.right() - control, top)
        } else {
            pos2(left, below + space::S)
        };
        let place = Rect::from_min_size(at, vec2(control, size::FIELD));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let builder = UiBuilder::new()
            .id_salt("control")
            .max_rect(place)
            .layout(layout);
        ui.scope_builder(builder, |ui| self.control(ui, row, view, acts));
    }

    fn control(&mut self, ui: &mut Ui, row: &SettingRow, view: View<'_>, acts: &mut Vec<Act>) {
        let View {
            theme, language, ..
        } = view;
        let name = row.name.get(language);
        let width = ui.available_width();
        match &row.control {
            SettingControl::Switch { off, on } => {
                let is_on = row.value == *on;
                let response = widgets::switch(ui, theme, name, is_on, language);
                widgets::shown_to_keyboard(ui, &response);
                if response.clicked() {
                    let value = if is_on { off } else { on };
                    acts.push(Act::Set(row.id, value.clone()));
                }
            }
            SettingControl::Choice(choices) => {
                let labels = labels_of(choices, language);
                let on = choices.iter().position(|own| own.value == row.value);
                let is_list = is_list(ui, &labels, theme, width);
                let picked = if is_list {
                    widgets::dropdown(ui, theme, name, &labels, on, width)
                } else {
                    widgets::segments(ui, theme, name, &labels, on)
                };
                if let Some(choice) = picked.and_then(|index| choices.get(index)) {
                    acts.push(Act::Set(row.id, choice.value.clone()));
                }
            }
            SettingControl::Slider {
                low, high, step, ..
            } => {
                let now = row.value.as_f64().unwrap_or(*low);
                let range = (*low, *high, *step);
                let beside = (width - NUMBER - space::M).max(1.0);
                let moved = widgets::slider(ui, theme, name, now, range, beside);
                if let Some(value) = moved {
                    self.written.remove(row.id);
                    self.wrong.remove(row.id);
                    acts.push(Act::Set(row.id, json!(value)));
                }
                self.field(ui, row, NUMBER, view, acts);
            }
            SettingControl::Field { .. } => self.field(ui, row, width, view, acts),
            SettingControl::Colour => {
                let now = plain(&row.value);
                let shown = swatch::Shown {
                    name,
                    colour: &now,
                    hint: texts::COLOUR_OF_MATERIAL_SHORT.get(language),
                };
                let (response, chosen) = swatch::field(ui, shown, width, theme, language);
                widgets::shown_to_keyboard(ui, &response);
                if let Some(colour) = chosen {
                    acts.push(Act::Set(row.id, Value::from(colour)));
                }
            }
            SettingControl::Place(label) => {
                let label = label.get(language);
                let response = widgets::text_button(ui, theme, label, None, false);
                widgets::shown_to_keyboard(ui, &response);
                if let (true, SettingTaker::Command(id, _)) = (response.clicked(), row.taker) {
                    let params = json!({});
                    acts.push(Act::Run(Request { id, params }));
                }
            }
            SettingControl::Actions(actions) => {
                for action in actions {
                    let label = action.label.get(language);
                    let response = widgets::text_button(ui, theme, label, None, false);
                    widgets::shown_to_keyboard(ui, &response);
                    if response.clicked() {
                        acts.push(Act::Run(Request {
                            id: action.command,
                            params: action.params.clone(),
                        }));
                    }
                }
            }
            SettingControl::Fact => {}
        }
    }

    /// A field whose text counts once somebody leaves it.
    fn field(
        &mut self,
        ui: &mut Ui,
        row: &SettingRow,
        width: f32,
        view: View<'_>,
        acts: &mut Vec<Act>,
    ) {
        let View {
            theme, language, ..
        } = view;
        let (hint, unit) = match &row.control {
            SettingControl::Field { hint, unit, .. } => (hint.get(language), *unit),
            SettingControl::Slider { unit, .. } => ("", *unit),
            _ => ("", ""),
        };
        let now = plain(&row.value);
        let written = self.written.get(row.id);
        let mut text = written.cloned().unwrap_or_else(|| now.clone());
        let look = FieldLook {
            name: row.name.get(language),
            hint,
            unit,
            failed: self.wrong.contains_key(row.id),
        };
        let field = ui.push_id("field", |ui| {
            widgets::text_field(ui, &mut text, width, look, theme)
        });
        let field = field.inner;
        widgets::shown_to_keyboard(ui, &field);
        if !unit.is_empty() {
            widgets::mark_on_click(ui, &field, &text);
        }
        if field.changed() {
            self.written.insert(row.id, text.clone());
            self.wrong.remove(row.id);
        }
        let words = table::new_field(row.id).map_or_else(Vec::new, |own| {
            defaults::offered(own, &text, view.prompt, view.snapshot, language)
        });
        if suggest::show(ui, &field, &mut text, &words, suggest::Side::Below, theme).taken {
            self.written.insert(row.id, text);
            return;
        }
        if !field.lost_focus() {
            return;
        }
        let is_given_up = ui.input(|input| input.key_pressed(egui::Key::Escape));
        if is_given_up || text.trim() == now {
            self.written.remove(row.id);
            self.wrong.remove(row.id);
            return;
        }
        match read(row, &text, view) {
            Ok(value) => {
                self.written.remove(row.id);
                acts.push(Act::Set(row.id, value));
            }
            Err(message) => {
                self.wrong.insert(row.id, message);
            }
        }
    }

    fn carry_out(
        &mut self,
        act: Act,
        table: &[SettingRow],
        (settings, prompt, snapshot): (&mut Settings, &mut Prompt, &mut Snapshot),
        requests: &mut Vec<Request>,
    ) {
        let of = |id: &str| table.iter().find(|row| row.id == id);
        let (row, value) = match act {
            Act::Run(request) => {
                requests.push(request);
                return;
            }
            Act::Back(id) => {
                let Some(row) = of(id) else {
                    return;
                };
                self.written.remove(id);
                self.wrong.remove(id);
                if let Some(id) = row.back {
                    let params = json!({});
                    requests.push(Request { id, params });
                    return;
                }
                (row, table::usual_kept(row))
            }
            Act::Set(id, value) => match of(id) {
                Some(row) => (row, value),
                None => return,
            },
        };
        match row.taker {
            SettingTaker::Command(id, "") => {
                // It only turns over.
                if value != row.value {
                    let params = json!({});
                    requests.push(Request { id, params });
                }
            }
            SettingTaker::Command(id, param) => {
                if matches!(row.control, SettingControl::Field { .. }) {
                    self.sent = Some((row.id, plain(&value)));
                }
                let params = json!({ param: value });
                requests.push(Request { id, params });
            }
            SettingTaker::Window => {
                if let Err(message) = table::keep(row.id, &value, settings, prompt, snapshot) {
                    self.written.insert(row.id, plain(&value));
                    self.wrong.insert(row.id, message);
                }
            }
        }
    }
}

/// The field beside a slider.
const NUMBER: f32 = 62.0;

fn labels_of(choices: &[SettingChoice], language: Language) -> Vec<&str> {
    let labels = choices.iter().map(|choice| choice.label.get(language));
    labels.collect()
}

/// Whether the answers are a list to open rather than buttons side by side.
fn is_list(ui: &Ui, labels: &[&str], theme: &Theme, room: f32) -> bool {
    labels.len() > 3 || widgets::segments_width(ui, labels, theme) > room + 0.5
}

/// How much room the control wants; nothing if there is none.
fn control_width(ui: &Ui, row: &SettingRow, view: View<'_>) -> f32 {
    let View {
        theme, language, ..
    } = view;
    let button = |label: &str| {
        let words = widgets::cut_text(ui.painter(), label, theme::body(), theme.ink, f32::INFINITY);
        words.size().x + 2.0 * space::L
    };
    match &row.control {
        SettingControl::Switch { .. } => widgets::SWITCH,
        SettingControl::Choice(choices) => {
            let labels = labels_of(choices, language);
            if labels.len() > 3 {
                220.0
            } else {
                widgets::segments_width(ui, &labels, theme)
            }
        }
        SettingControl::Slider { .. } => 220.0,
        SettingControl::Field { unit, like, .. } => {
            let kind = like.and_then(|like| param_of(like, view.snapshot));
            match kind.map(|param| param.kind) {
                Some(ParamKind::Length) => 90.0,
                _ if unit.is_empty() => 240.0,
                _ => 180.0,
            }
        }
        SettingControl::Colour => 180.0,
        SettingControl::Place(label) => button(label.get(language)),
        SettingControl::Actions(actions) => {
            let widths = actions.iter().map(|own| button(own.label.get(language)));
            let gaps = actions.len().saturating_sub(1);
            widths.sum::<f32>() + space::M * f32::from(u8::try_from(gaps).unwrap_or(u8::MAX))
        }
        SettingControl::Fact => 0.0,
    }
}

fn param_of(
    (command, name): (&str, &str),
    snapshot: &Snapshot,
) -> Option<frato_command::ParamSpec> {
    let params = snapshot.spec(command)?.params;
    params.iter().find(|param| param.name == name).copied()
}

/// What was written, as the value of the setting.
fn read(row: &SettingRow, text: &str, view: View<'_>) -> Result<Value, Message> {
    let text = text.trim();
    match &row.control {
        SettingControl::Slider { low, high, .. } => {
            let context = view.snapshot.context(view.language, None);
            let value = input::field_value(input::FieldKind::Whole, text, &context);
            let value = value.map_err(|error| error.message)?;
            let number = value.as_f64().unwrap_or(*low);
            Ok(json!(number.max(*low).min(*high).round()))
        }
        SettingControl::Field {
            like: Some(like), ..
        } if !text.is_empty() => {
            if let Some(param) = param_of(*like, view.snapshot) {
                let context = view.snapshot.context(view.language, None);
                let field = input::FieldKind::Param(like.0, &param);
                let value = input::field_value(field, text, &context);
                let value = value.map_err(|error| error.message)?;
                let choice = CuttingChoice::only(like.0, like.1, &value);
                let wrong = choice.map(|choice| view.host.check_cutting(&choice));
                if let Some((_, reason)) = wrong.into_iter().flatten().next() {
                    return Err(reason);
                }
                view.host.check_text(like.0, like.1, text)?;
                // The window keeps what was typed; a command gets the number that came of it.
                let is_sent = matches!(row.taker, SettingTaker::Command(..));
                if is_sent
                    && (param.kind == ParamKind::Length || *like == ("list.cutting", "stock"))
                {
                    return Ok(value);
                }
            }
            Ok(Value::from(text))
        }
        _ => Ok(Value::from(text)),
    }
}

/// Why a value that is kept does not count: from a file that somebody wrote by hand or that an older version left.
fn unused(row: &SettingRow, view: View<'_>) -> Option<Message> {
    match &row.control {
        SettingControl::Field { like: Some(_), .. } => {
            let reason = read(row, &plain(&row.value), view).err()?;
            Some(Message::new(
                format!("This is not used: {}", reason.en),
                format!("Das wird nicht benutzt: {}", reason.de),
            ))
        }
        SettingControl::Choice(choices) => {
            let is_known = choices.iter().any(|own| own.value == row.value);
            let is_unknown = !is_known && !plain(&row.value).is_empty();
            is_unknown.then(|| Message::from(texts::UNKNOWN_CHOICE))
        }
        _ => None,
    }
}
