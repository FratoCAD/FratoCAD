//! The command bar. Its upper strip is a folding rule with one segment for each value the command
//! needs: the ones already given, the one asked for now in yellow, the ones still to come. Below it
//! is the line to type into. What happens on each key stands in [`prompt`](crate::prompt).

use std::ops::Range;

use egui::{
    Align2, Area, Color32, CursorIcon, Event, EventFilter, FontId, Frame, Id, Key, Margin, Order,
    Rect, Role, Sense, Shape, Stroke, StrokeKind, TextBuffer, TextEdit, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
    text_edit::TextEditState,
    vec2,
};
use frato_command::{
    CommandGroup, CommandSpec, Language, Message, ParamKind, ParamSpec, Text, typed_name,
};
use frato_geom::DVec3;
use serde_json::Value;

use crate::{
    Hold, Wanted,
    activity::{Activity, Choice, Progress},
    fit, format,
    icons::{self, Icon},
    input::{self, Axis, Slot},
    keys::{self, Job, Keys, Strokes},
    prompt::{Cursor, Prompt, Question, Request, Run, Suggestion, Trouble},
    snapshot::Snapshot,
    texts,
    theme::{self, Theme, size, space, stroke},
    widgets::{self, CORNER},
    window,
};

/// The line to type into.
pub(crate) fn id() -> Id {
    Id::unique("frato command line")
}

#[derive(Debug, Default)]
pub(crate) struct Bar {
    /// What was typed after a key that changes the question. It belongs to the next question, so it
    /// waits for the next frame. This is how fast typing survives a slow command.
    held: Vec<Event>,
    /// Somebody ended the [`Activity`].
    pub ended: bool,
    /// Somebody took back the last click for it.
    pub taken_back: bool,
    /// The point that was typed for it.
    pub point: Option<DVec3>,
    /// The answer to one of its choices.
    pub chosen: Option<(&'static str, usize)>,
    /// What somebody clicked to copy.
    pub copied: Option<String>,
    /// Esc was pressed with nothing here to leave.
    pub steps_out: bool,
    pub cancelled: bool,
    /// Somebody clicked into the empty line to write there.
    pub is_clicked: bool,
}

/// What the bar shows and where.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub snapshot: &'a Snapshot,
    /// The space the list of suggestions may cover.
    pub viewport: Rect,
    /// What the clicks in the viewport are for. A command that is typed or asks for its values goes before.
    pub activity: Option<&'a Activity>,
    /// What the mouse buttons do while no command runs.
    pub mouse: Option<&'a Message>,
    /// What was pressed so far of several keys.
    pub strokes: &'a Strokes,
    pub theme: &'a Theme,
    pub language: Language,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Press {
    Submit,
    Finish,
    DropPoint,
    Back,
    Complete,
    Up,
    Down,
    List,
}

/// `takes_points`: points are collected and nothing is typed, so that Backspace is free.
fn press_of(event: &Event, takes_points: bool) -> Option<Press> {
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    match key {
        Key::Enter if modifiers.command => Some(Press::Finish),
        Key::Enter => Some(Press::Submit),
        Key::Backspace if takes_points => Some(Press::DropPoint),
        Key::Escape => Some(Press::Back),
        Key::Tab if modifiers.is_none() => Some(Press::Complete),
        Key::ArrowUp if modifiers.is_none() => Some(Press::Up),
        Key::ArrowDown if modifiers.is_none() => Some(Press::Down),
        Key::ArrowDown if modifiers.command_only() => Some(Press::List),
        _ => None,
    }
}

impl Bar {
    /// Puts back what waited for this frame. Before anything else looks at the keyboard.
    pub fn give_back(&mut self, ctx: &egui::Context) {
        if !self.held.is_empty() {
            let mut events = std::mem::take(&mut self.held);
            ctx.input_mut(|input| {
                events.append(&mut input.events);
                input.events = events;
            });
        }
    }

    /// One step out of what the clicks are for: the last click first, then the whole.
    pub fn leave(&mut self, activity: &Activity) {
        if activity.goes_back {
            self.taken_back = true;
        } else {
            self.ended = true;
        }
    }

    pub fn cancel(&mut self, prompt: &mut Prompt) {
        prompt.cancel();
        self.cancelled = true;
    }

    /// Keeps what came after a key that starts something, like [`Bar::held`].
    pub fn hold(&mut self, events: Vec<Event>) {
        self.held.splice(0..0, events);
    }

    /// Takes the first key that means something to the bar, and keeps what came after it.
    fn take_press(&mut self, ui: &Ui, prompt: &Prompt, goes_back: bool) -> Option<Press> {
        let takes_points = prompt.text.is_empty() && (prompt.has_points() || goes_back);
        // Esc closes an open menu first.
        let has_menu = egui::Popup::is_any_open(ui.ctx());
        ui.input_mut(|input| {
            let events = input.events.iter();
            let typed = events.take_while(|event| !matches!(event, Event::Text(_)));
            let before_text = typed.count();
            let press = |(at, event): (usize, &Event)| {
                let press = press_of(event, takes_points && at < before_text)?;
                (!has_menu || !matches!(press, Press::Back)).then_some(press)
            };
            let mut events = input.events.iter().enumerate();
            let (at, press) = events.find_map(|(at, event)| Some((at, press((at, event))?)))?;
            let later = input.events.split_off(at + 1);
            self.held.splice(0..0, later);
            input.events.pop();
            Some(press)
        })
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        prompt: &mut Prompt,
        mut view: View<'_>,
    ) -> Option<Request> {
        let takes_points = view.activity.is_some_and(|activity| activity.takes_points);
        let is_free = |prompt: &Prompt| {
            let is_open = prompt.text.is_empty() || takes_points;
            prompt.run.is_none() && is_open && !prompt.lists_fields()
        };
        view.activity = view.activity.filter(|_| is_free(prompt));
        let area = ui.max_rect();
        let strip = area.with_max_y(area.top() + size::RULE);
        let line = area.with_min_y(strip.bottom());
        ui.painter().rect_filled(area, 0, view.theme.panel);
        ui.painter().rect_filled(line, 0, view.theme.field);

        let has_focus = ui.memory(|memory| memory.has_focus(id()));
        let goes_back = view.activity.is_some_and(|activity| activity.goes_back);
        let mut press = if has_focus {
            self.take_press(ui, prompt, goes_back)
        } else {
            None
        };
        let mut is_left = false;
        let (mut request, trouble_at, is_clicked) =
            input_line(ui, line, prompt, view, (&mut is_left, &mut self.chosen));
        if is_left && prompt.run.is_some() {
            self.cancel(prompt);
            press = None;
        }
        if let Some(activity) = view.activity.filter(|_| is_left) {
            self.leave(activity);
        }
        self.is_clicked = is_clicked;
        let (snapshot, language) = (view.snapshot, view.language);
        // It may have been typed into in this frame.
        view.activity = view.activity.filter(|_| is_free(prompt));
        match press {
            Some(Press::Submit | Press::Finish)
                if view.activity.is_some() && prompt.text.trim().is_empty() =>
            {
                self.ended = true;
            }
            Some(Press::Back | Press::DropPoint)
                if let Some(activity) = view.activity
                    && prompt.text.trim().is_empty() =>
            {
                self.leave(activity);
            }
            Some(Press::Submit | Press::Finish)
                if let Some(activity) = view.activity
                    && prompt.says_point() =>
            {
                self.point = prompt.take_point(activity.from, snapshot.square);
            }
            Some(Press::Submit) => request = prompt.submit(snapshot, language),
            Some(Press::Finish) => request = prompt.finish(snapshot, language),
            Some(Press::DropPoint) => prompt.drop_point(),
            Some(Press::Back) => self.steps_out |= !prompt.back(language),
            Some(Press::Complete) => prompt.complete(snapshot, language),
            Some(Press::Up) => prompt.up(snapshot, language),
            Some(Press::Down) => prompt.down(snapshot, language),
            Some(Press::List) => prompt.list_fields(snapshot, language),
            None => {}
        }
        let twins = strip.with_min_x(strip.right() - twins_width(ui, prompt, view));
        match rule(ui, strip.with_max_x(twins.left()), prompt, view) {
            Some(Click::Field(index)) => prompt.open_field(index, snapshot, language),
            Some(Click::More) => prompt.list_fields(snapshot, language),
            Some(Click::Copy(step)) => {
                let step = view.activity.and_then(|doing| doing.steps.get(step));
                self.copied = step.and_then(|step| step.copies.clone());
            }
            None => {}
        }
        match print_or_keep(ui, twins, prompt, view) {
            Some(Twin::Print) => request = prompt.finish(snapshot, language),
            Some(Twin::Keep) => request = prompt.keep_plans(snapshot, language),
            None => {}
        }
        if let Some(entry) = above(ui, area, line, trouble_at, prompt, view) {
            request = prompt.choose(entry, snapshot, language);
        }
        if press.is_some() || prompt.cursor.is_some() {
            ui.ctx().request_repaint();
        }
        request
    }
}

/// The question, the field and what the keys do. Also returns where the error is on screen, and whether
/// somebody clicked into the empty line.
fn input_line(
    ui: &mut Ui,
    line: Rect,
    prompt: &mut Prompt,
    view: View<'_>,
    (is_left, chosen): (&mut bool, &mut Option<(&'static str, usize)>),
) -> (Option<Request>, Option<f32>, bool) {
    let View {
        snapshot,
        activity,
        theme,
        language,
        ..
    } = view;
    let mut request = None;
    let question = prompt.run.as_ref().and_then(Run::current).cloned();
    // While a name is typed for the list, the question waits.
    let is_list = prompt.lists_fields();
    let question = question.filter(|_| !is_list);
    let doing = activity.and_then(|activity| snapshot.spec(activity.command));
    let label = match &question {
        Some(question) => match label_of(prompt) {
            Some(label) => label.get(language),
            None => texts::short_label(&question.param, language),
        },
        None if is_list => texts::GO_TO.get(language),
        None => doing
            .map_or(texts::COMMAND, |spec| spec.label)
            .get(language),
    };
    let place = line.with_min_x(line.left() + space::L);
    let place = place.with_max_x(place.left() + line.width() * 0.3);
    let choices = activity.map_or(&[][..], |activity| &activity.choices);
    // What is chosen says already what is done.
    let label = if choices.is_empty() {
        let font = theme::strong(theme::text::TITLE);
        widgets::text_in(
            ui.painter(),
            place,
            Align2::LEFT_CENTER,
            label,
            font,
            theme.ink,
        )
    } else {
        place.with_max_x(place.left() - space::L)
    };

    let mut right = line.right() - space::L;
    if let Some(run) = &prompt.run {
        let asked = run.questions.iter().take(run.at).any(Question::is_asked);
        let is_inside = prompt.anchor().is_some() || prompt.marked_axis().is_some();
        let back = if asked || !prompt.text.is_empty() || is_inside {
            texts::BACK
        } else {
            texts::CANCEL
        };
        let buttons = line.with_max_x(right).with_min_x(line.center().x);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let builder = UiBuilder::new().max_rect(buttons).layout(layout);
        ui.scope_builder(builder, |ui| {
            let cancel = texts::CANCEL_NOW.get(language);
            *is_left = widgets::icon_button(ui, theme, Icon::Close, cancel, line.height())
                .on_hover_text(cancel)
                .clicked();
            let key = if prompt.is_ready() {
                "Enter"
            } else {
                "Ctrl+Enter"
            };
            let finish = format::shortcut(key, language);
            let label = texts::RUN.get(language);
            if widgets::text_button(ui, theme, label, Some(&finish), false).clicked() {
                request = prompt.finish(snapshot, language);
            }
            if widgets::text_button(ui, theme, back.get(language), Some("Esc"), false).clicked() {
                prompt.back(language);
            }
            right = ui.min_rect().left() - space::L;
        });
    } else if let Some(activity) = activity {
        let buttons = line.with_max_x(right).with_min_x(line.center().x);
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let builder = UiBuilder::new().max_rect(buttons).layout(layout);
        ui.scope_builder(builder, |ui| {
            let label = if activity.goes_back {
                texts::BACK
            } else {
                texts::END
            };
            let label = label.get(language);
            *is_left |= widgets::text_button(ui, theme, label, Some("Esc"), false).clicked();
            right = ui.min_rect().left() - space::L;
        });
    }
    let mut left = label.right() + space::L;
    if !choices.is_empty() {
        let place = line.with_min_x(left).with_max_x(right);
        let (answer, end) = answers(ui, place, choices, theme, language);
        *chosen = answer.or(*chosen);
        left = end + space::L;
    }
    if let Some(shown) = prompt.marked_axis() {
        let shown = prompt
            .shown_axis(snapshot)
            .filter(|_| !prompt.text.is_empty())
            .or(Some(shown));
        let (clicked, end) = ways(ui, line.with_min_x(left), shown, prompt, view);
        if let Some(clicked) = clicked {
            request = match clicked {
                WayButton::Axis(axis) => prompt.choose_way(axis, snapshot, language),
                WayButton::Pointer => prompt.choose_pointer_way(snapshot, language),
            };
            ui.ctx().request_repaint();
        }
        left = end + space::L;
    }
    if let Some(quarter) = prompt.quarter(language) {
        let (is_clicked, end) = quarter_on(ui, line.with_min_x(left), &quarter, view);
        if is_clicked {
            prompt.turn_on();
            ui.ctx().request_repaint();
        }
        left = end + space::L;
    }
    // In a narrow window the strip has them.
    if right - left > 520.0
        && let Some((stays, _)) = prompt.tips(snapshot)
    {
        let (chosen, end) = stays_buttons(ui, line.with_min_x(left), stays, view);
        if let Some(chosen) = chosen {
            prompt.keep(chosen, language);
            ui.ctx().request_repaint();
        }
        left = end + space::L;
    }
    let is_held = matches!(prompt.held(), (Some(_), None));
    let told = question
        .as_ref()
        .and_then(|_| prompt.length_told(snapshot, language));
    if let Some(told) = told {
        let place = ui.interact(line, id().with("told"), Sense::hover());
        place.widget_info(|| WidgetInfo::labeled(Role::Label, true, &told));
        if right - left > 330.0 {
            right = key_hint(ui, line.with_max_x(right), "Enter", &told, theme) - space::L;
        }
    } else if prompt.text.is_empty() || is_held {
        let run = prompt.run.as_ref();
        // What Enter does stands on the button then.
        let goes_on = prompt.is_ready() && run.is_some_and(Run::has_others);
        let taken = run.zip(question.as_ref());
        let taken = taken.and_then(|(run, own)| prompt.taken(run, &own.param, snapshot));
        let hint = match &question {
            Some(_) if is_held => Some(texts::TAKES_POINTER.get(language).to_owned()),
            Some(question) if goes_on => Some(tab_hint(question, taken, view)),
            // The buttons and the field say it.
            Some(_) if prompt.tips(snapshot).is_some() => None,
            Some(question) => run.and_then(|run| enter_hint(run, question, taken, view)),
            None if is_list || activity.is_some() => None,
            None => prompt
                .repeat_word(snapshot, language)
                .map(|word| format!("{} {word}", texts::REPEATS.get(language))),
        };
        if let Some(hint) = hint
            && right - left > 330.0
        {
            let key = if goes_on { "Tab" } else { "Enter" };
            right = key_hint(ui, line.with_max_x(right), key, &hint, theme) - space::L;
        }
    }
    let unit = question
        .as_ref()
        .filter(|_| prompt.marked_axis().is_none())
        .map_or("", |question| format::unit(question.param.kind));
    if !unit.is_empty() {
        let place = line.with_max_x(right).with_min_x(left);
        let align = Align2::RIGHT_CENTER;
        let font = theme::body();
        let place = widgets::text_in(ui.painter(), place, align, unit, font, theme.ink_quiet);
        right = place.left() - space::M;
    }
    let inside = Rect::from_x_y_ranges(left..=right.max(left + 40.0), line.y_range());
    let (trouble_at, is_clicked) = field(ui, inside, prompt, question.as_ref(), view);
    (request, trouble_at, is_clicked)
}

/// What is asked while a timber is drawn, where the name of the value says less.
fn label_of(prompt: &Prompt) -> Option<Text> {
    let run = prompt.run.as_ref()?;
    if prompt.marked_axis().is_some() {
        return Some(texts::WAY);
    }
    if run.asks_timber_end() {
        return Some(texts::END_OR_LENGTH);
    }
    input::asked_in_turn(&run.spec, &run.current()?.param)
}

/// So much room is left for what one types and what to do next.
const LEAST_FIELD: f32 = 240.0;
/// How wide a folded choice is.
const FOLDED: f32 = 150.0;

/// The choices of what the clicks are for. Returns what was clicked, and where they end.
fn answers(
    ui: &mut Ui,
    place: Rect,
    choices: &[Choice],
    theme: &Theme,
    language: Language,
) -> (Option<(&'static str, usize)>, f32) {
    let words = |choice: &Choice| -> Vec<&'static str> {
        let words = choice.answers.iter();
        words.map(|answer| answer.get(language)).collect()
    };
    let width = |choice| widgets::segments_width(ui, &words(choice), theme) + space::L;
    let is_narrow = choices.iter().map(width).sum::<f32>() > place.width() - LEAST_FIELD;
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let builder = UiBuilder::new().max_rect(place).layout(layout);
    let mut clicked = None;
    let used = ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.x = space::L;
        for choice in choices {
            let (name, words) = (choice.label.get(language), words(choice));
            let answer = if choice.folds && is_narrow {
                widgets::dropdown(ui, theme, name, &words, choice.on, FOLDED)
            } else {
                widgets::segments(ui, theme, name, &words, choice.on)
            };
            clicked = answer.map(|answer| (choice.name, answer)).or(clicked);
        }
        ui.min_rect().right()
    });
    (clicked, used.inner)
}

enum WayButton {
    Axis(Axis),
    Pointer,
}

/// The directions of a length. Returns the one that was clicked, and where the buttons end.
fn ways(
    ui: &mut Ui,
    place: Rect,
    shown: Option<Axis>,
    prompt: &mut Prompt,
    view: View<'_>,
) -> (Option<WayButton>, f32) {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let builder = UiBuilder::new().max_rect(place).layout(layout);
    let mut clicked = None;
    let used = ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        for &axis in prompt.way_axes() {
            let is_shown = shown == Some(axis);
            let label = if axis == Axis::Square {
                texts::SQUARE_TO_LAST_SIDE.get(view.language)
            } else {
                prompt.way_button_name(axis, view.snapshot)
            };
            let button = widgets::text_button(ui, view.theme, label, None, is_shown);
            if button.clicked() {
                clicked = Some(WayButton::Axis(axis));
            }
            // Only a pointer that moves: one that lies there must not take back what the arrow keys marked.
            let moves = ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO);
            if button.hovered() && moves && prompt.text.is_empty() {
                prompt.mark(axis);
            }
        }
        if prompt.has_pointer_way()
            && widgets::text_button(
                ui,
                view.theme,
                texts::TO_POINTER.get(view.language),
                None,
                false,
            )
            .clicked()
        {
            clicked = Some(WayButton::Pointer);
        }
        ui.min_rect().right()
    });
    (clicked, used.inner)
}

/// The turning arrow and by how much it turns now. Returns whether one of them was clicked, and where they end.
fn quarter_on(ui: &mut Ui, place: Rect, angle: &str, view: View<'_>) -> (bool, f32) {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let builder = UiBuilder::new().max_rect(place).layout(layout);
    let used = ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        let label = texts::QUARTER.get(view.language);
        let arrow =
            widgets::icon_button(ui, view.theme, Icon::Rotate, label, size::ICON + space::L);
        let button = widgets::text_button(ui, view.theme, angle, Some("O"), false);
        let is_clicked = arrow.clicked() || button.on_hover_text(label).clicked();
        (is_clicked, ui.min_rect().right())
    });
    used.inner
}

/// What stays when timbers tip, with the button of what is chosen marked. Returns the one that was clicked, and where they
/// end.
fn stays_buttons(
    ui: &mut Ui,
    place: Rect,
    stays: &str,
    view: View<'_>,
) -> (Option<&'static str>, f32) {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let builder = UiBuilder::new().max_rect(place).layout(layout);
    let used = ui.scope_builder(builder, |ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        let mut clicked = None;
        for (key, label) in texts::STAYS {
            let label = label.get(view.language);
            if widgets::text_button(ui, view.theme, label, None, key == stays).clicked() {
                clicked = Some(key);
            }
        }
        (clicked, ui.min_rect().right())
    });
    used.inner
}

/// What Tab does with the empty field.
fn tab_hint(question: &Question, taken: Option<&Value>, view: View<'_>) -> String {
    let next = |value| {
        let value = format::shown(question.param.kind, value, view.language, view.snapshot);
        format!("{} {value}", texts::NEXT_WITH.get(view.language))
    };
    let offer = question.offer.as_ref().or(taken);
    offer.map_or_else(|| texts::NEXT.get(view.language).to_owned(), next)
}

/// Whether the points of an angle on a plan are asked for. How many there are says what is measured.
fn is_angle(run: &Run, question: &Question) -> bool {
    run.spec.id == "drawing.angle" && question.param.kind == ParamKind::Points
}

/// What the next point of such an angle is.
fn angle_hint(run: &Run, question: &Question) -> Option<Text> {
    let next = match run.points.len() {
        0 => texts::ANGLE_FIRST,
        1 => texts::ANGLE_SECOND,
        2 => texts::ANGLE_THIRD,
        3 => texts::ANGLE_FOURTH,
        _ => texts::ANGLE_FULL,
    };
    is_angle(run, question).then_some(next)
}

/// What Enter does with the empty field.
fn enter_hint(
    run: &Run,
    question: &Question,
    taken: Option<&Value>,
    view: View<'_>,
) -> Option<String> {
    let kind = question.param.kind;
    if is_angle(run, question) {
        let is_plumb = run.questions.iter().any(|own| {
            let value = own.answer.as_ref().and_then(|answer| answer.value.as_ref());
            own.param.name == "against" && value.is_some_and(|value| value == "plumb")
        });
        let gives = match run.points.len() {
            2 if is_plumb => texts::ANGLE_TO_PLUMB,
            2 => texts::ANGLE_TO_LEVEL,
            3 => texts::ANGLE_AT_TIP,
            4 => texts::ANGLE_OF_EDGES,
            _ => return None,
        };
        return Some(gives.get(view.language).to_owned());
    }
    if run.needs_second_dimension_point() {
        return None;
    }
    if !run.points.is_empty() {
        let count = texts::points(run.points.len(), view.language);
        return Some(format!("{}, {count}", texts::DONE.get(view.language)));
    }
    let taken = taken.filter(|_| !run.needs(question));
    match question.offer.as_ref().or(taken) {
        Some(value) => {
            let value = format::shown(kind, value, view.language, view.snapshot);
            Some(format!("{} {value}", texts::DEFAULT.get(view.language)))
        }
        None if run.needs(question) => {
            let other = run.other_way().filter(|_| run.is_at_fork());
            let other = run.questions.get(other?)?;
            let name = other_name(run, other, view.language);
            Some(texts::instead(&name, view.language))
        }
        // What stands in the empty field of these is what is taken: the middle, or the end that was clicked.
        None if input::is_moving(&run.spec) => {
            let is_plane = input::goes_on_without_direction(&run.spec, &question.param);
            if let Some(is_plane) = is_plane {
                let other = if is_plane {
                    texts::POINT_AND_NORMAL
                } else {
                    texts::TWO_POINTS
                };
                return Some(texts::instead(other.get(view.language), view.language));
            }
            let usual = texts::placeholder(&question.param, false);
            let (takes, usual) = (texts::DEFAULT, usual.get(view.language));
            Some(format!("{} {usual}", takes.get(view.language)))
        }
        None => Some(texts::SKIP.get(view.language).to_owned()),
    }
}

/// What the field expects where that depends on what was said or clicked before: whose length, width and height
/// the directions are, that a point does as well as a distance, and what Enter means at a yes or no.
fn hint_of(prompt: &Prompt, question: &Question, view: View<'_>) -> String {
    let (param, language) = (&question.param, view.language);
    if let Some((stays, are_several)) = prompt.tips(view.snapshot) {
        return texts::tips_about(stays, are_several)
            .get(language)
            .to_owned();
    }
    if prompt.took_side() {
        return texts::TOOK_SIDE.get(language).to_owned();
    }
    // Not where the timber has just begun and the pointer still lies there.
    let is_at_origin = prompt.hold == Hold::Origin
        && prompt.starts_at() != Some(DVec3::ZERO)
        && param.kind == ParamKind::Point
        && prompt.wanted() == Wanted::Point;
    let hint = if is_at_origin {
        texts::CLICK_TAKES_ORIGIN.get(language).to_owned()
    } else {
        usual_hint(prompt, question, view)
    };
    let id = prompt.run.as_ref().map(|run| run.spec.id);
    if id == Some(input::ROUND_BEAM) && param.name == "start" {
        return format!("{}; {hint}", texts::CORNER_OF_SQUARE.get(language));
    }
    if id == Some(input::WALL_CREATE) && matches!(param.name, "start" | "end") {
        let run = prompt.run.as_ref();
        let side = run.and_then(|run| run.meant("side"));
        let is_left = side.is_some_and(|side| side == "left");
        return format!("{}; {hint}", texts::line_of_wall(is_left).get(language));
    }
    hint
}

fn usual_hint(prompt: &Prompt, question: &Question, view: View<'_>) -> String {
    let (param, language) = (&question.param, view.language);
    if view.snapshot.has_plan
        && let Some(run) = prompt
            .run
            .as_ref()
            .filter(|run| input::is_of_plan(run.spec.id))
        && let Some(hint) = texts::sheet_points(param.kind, input::is_put_on_plan(run.spec.id))
    {
        return hint.get(language).to_owned();
    }
    let is_relative = prompt.reference().is_some();
    // The label may say what is meant without a point, but here the active point is.
    let usual = if param.kind == ParamKind::Point && question.offer.is_some() {
        texts::how_to_give(param, is_relative)
    } else {
        texts::placeholder(param, is_relative)
    };
    let usual = usual.get(language);
    if prompt.asks_end_of_axis() {
        return format!("{}: {usual}", texts::END_OF_AXIS.get(language));
    }
    if prompt.marked_axis().is_some() {
        return if prompt.wall_way() {
            texts::WALL_WAY.get(language)
        } else {
            texts::WAY_OR_MINUS.get(language)
        }
        .to_owned();
    }
    if prompt.wall_way() {
        return texts::WALL_END.get(language).to_owned();
    }
    if let Some(hint) = hint_of_timber(prompt, question, view) {
        return hint;
    }
    let spec = prompt.run.as_ref().map(|run| &run.spec);
    if let Some(part) = prompt.part_for_direction(view.snapshot) {
        let part = view.snapshot.element_name(part);
        return texts::directions(param.name, &part, language).unwrap_or(usual.to_owned());
    }
    if let Some(side) = prompt.width_side() {
        return side.get(language).to_owned();
    }
    if param.kind == ParamKind::Flag {
        let hint = texts::split_label(param.label.get(language)).1;
        let is_yes = question.offer.as_ref().and_then(serde_json::Value::as_bool);
        return texts::yes_or_no(is_yes, hint, language);
    }
    // The label of a stretch says so itself.
    if param.name != "change" && spec.is_some_and(|spec| input::takes_point(spec, param)) {
        return format!("{usual}{}", texts::OR_A_POINT.get(language));
    }
    usual.to_owned()
}

/// What the field expects while a timber is drawn: its first point if one is offered, its end or its length, and its
/// section, with which Enter draws it.
fn hint_of_timber(prompt: &Prompt, question: &Question, view: View<'_>) -> Option<String> {
    let language = view.language;
    let run = prompt.run.as_ref()?;
    let offer = question.offer.as_ref();
    let offer =
        offer.map(|value| format::shown(question.param.kind, value, language, view.snapshot));
    let side = prompt.width_side().map(|side| side.get(language));
    let hint = if run.asks_timber_end() {
        texts::LENGTH_OR_CLICK.get(language).to_owned()
    } else if prompt.enter_draws() {
        let is_length = question.param.kind == ParamKind::Length;
        match offer.filter(|_| is_length) {
            Some(offer) => {
                let takes_click = prompt.measured().is_some();
                texts::enter_draws_with(&offer, takes_click, language)
            }
            None => {
                let other = texts::placeholder(&question.param, prompt.reference().is_some());
                texts::enter_draws(other.get(language), language)
            }
        }
    } else if input::draws_timber(&run.spec) && question.param.name == "start" {
        format!("{} {}", offer?, texts::ENTER_OR_CLICK.get(language))
    } else {
        return None;
    };
    Some(match side {
        Some(side) => format!("{hint}; {side}"),
        None => hint,
    })
}

/// The name of the way that starts with this question.
fn other_name(run: &Run, question: &Question, language: Language) -> String {
    let param = &question.param;
    match param.kind {
        ParamKind::Elements if run.spec.group == CommandGroup::Joint => {
            texts::BY_CONTACT.get(language).to_owned()
        }
        ParamKind::Element => texts::AS_PAIR.get(language).to_owned(),
        ParamKind::Point if !input::is_distance(param) => {
            texts::TWO_POINTS.get(language).to_owned()
        }
        _ => {
            let label = texts::short_label(param, language);
            match language {
                Language::English => label.to_lowercase(),
                Language::German => label.to_owned(),
            }
        }
    }
}

/// A key and what it does, at the right end of the rectangle. Returns its left edge.
fn key_hint(ui: &Ui, rect: Rect, key: &str, hint: &str, theme: &Theme) -> f32 {
    let painter = ui.painter();
    let (font, color) = (theme::body(), theme.ink_quiet);
    let place = widgets::text_in(painter, rect, Align2::RIGHT_CENTER, hint, font, color);
    let name = widgets::cut_text(painter, key, theme::small(), color, f32::INFINITY);
    let left = place.left() - name.size().x - 10.0 - space::M;
    let centre = pos2(left, rect.center().y);
    widgets::key_cap(painter, centre, key, theme, theme.ink_quiet);
    left
}

fn field(
    ui: &mut Ui,
    inside: Rect,
    prompt: &mut Prompt,
    question: Option<&Question>,
    view: View<'_>,
) -> (Option<f32>, bool) {
    let View {
        theme, language, ..
    } = view;
    let run = prompt.run.as_ref();
    let is_list = prompt.lists_fields();
    let doing = view.activity.filter(|_| question.is_none() && !is_list);
    let mut own = String::new();
    let hint = match question {
        None if is_list => texts::TYPE_A_NAME,
        None => view.strokes.hint(&view.snapshot.keys),
        Some(_) if run.is_some_and(|run| run.anchor.is_some()) => texts::SECOND_POINT,
        Some(question) if let Some(hint) = run.and_then(|run| angle_hint(run, question)) => hint,
        Some(_) if run.is_some_and(Run::needs_second_dimension_point) => texts::SECOND_POINT,
        Some(_) if prompt.has_points() && prompt.marked_axis().is_none() => texts::NEXT_POINT,
        Some(question)
            if question.or_all && run.is_some_and(|run| input::stands_on_walls(&run.spec)) =>
        {
            texts::WALLS_OR_ALL
        }
        Some(question) if question.or_all => texts::ELEMENTS_OR_ALL,
        Some(question) => {
            own = hint_of(prompt, question, view);
            texts::NONE
        }
    };
    // What to click counts more than that a command could be typed.
    let hint = doing.map_or(hint.get(language), |doing| doing.hint.get(language));
    let hint = if own.is_empty() { hint } else { &own };
    let spec = doing.and_then(|doing| view.snapshot.spec(doing.command));
    let name = match question {
        Some(question) => label_of(prompt).unwrap_or(question.param.label),
        None if is_list => texts::NAME_OF_VALUE,
        None => spec.map_or(texts::COMMAND_LINE, |spec| spec.label),
    };
    if let Some(cursor) = prompt.cursor.take() {
        let mut state = TextEditState::load(ui.ctx(), id()).unwrap_or_default();
        let end = CCursor::new(prompt.text.chars().count());
        let start = match cursor {
            Cursor::End => end,
            Cursor::All => CCursor::new(0),
        };
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(start, end)));
        state.store(ui.ctx(), id());
    }
    let error = prompt
        .trouble
        .as_ref()
        .and_then(|trouble| trouble.at.clone());
    let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _wrap: f32| {
        let job = marked(text.as_str(), error.clone(), theme);
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    // On an empty line, Tab goes on to the next area. Otherwise it completes.
    let tab = prompt.run.is_some() || !prompt.text.is_empty();
    let edit = TextEdit::singleline(&mut prompt.text)
        .id(id())
        .font(FontId::proportional(theme::text::INPUT))
        .text_color(theme.ink)
        .hint_text(egui::RichText::new(hint).color(theme.ink_quiet))
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .desired_width(f32::INFINITY)
        .min_size(vec2(0.0, inside.height()))
        .align(Align2::LEFT_CENTER)
        .char_limit(input::LONGEST_INPUT)
        .return_key(None)
        .event_filter(EventFilter {
            tab,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        })
        .layouter(&mut layouter);
    let shown = ui
        .scope_builder(UiBuilder::new().max_rect(inside), |ui| edit.show(ui))
        .inner;
    let response = shown.response.response.accessible_name(name.get(language));
    if response.changed() {
        prompt.edited();
        if prompt.cursor.is_some() {
            // The text was changed once more.
            ui.ctx().request_repaint();
        }
    }
    if response.has_focus() {
        // The yellow edge stands for the keyboard, like the frame around other fields.
        let row = ui.max_rect().with_min_y(inside.top());
        let bar = row.with_max_x(row.left() + 5.0);
        ui.painter().rect_filled(bar, 0, theme.rule);
        let edge = Stroke::new(stroke::LINE, theme.rule_ink);
        ui.painter().vline(bar.right(), bar.y_range(), edge);
    }

    let asked = prompt.run.as_ref().and_then(Run::current);
    let told = asked.and_then(|question| texts::told_on_hover(&question.param));
    let response = match told {
        Some(told) => response.on_hover_text(told.get(view.language)),
        None => response,
    };
    let is_clicked = response.clicked() && prompt.run.is_none() && prompt.text.is_empty();
    let error = prompt
        .trouble
        .as_ref()
        .and_then(|trouble| trouble.at.as_ref());
    let before = error.and_then(|at| Some((at, prompt.text.get(..at.start)?.chars().count())));
    let Some((at, before)) = before else {
        return (None, is_clicked);
    };
    let place = shown.galley.pos_from_cursor(CCursor::new(before));
    let x = shown.galley_pos.x + place.left();
    if at.is_empty() {
        let tip = pos2(x, shown.galley_pos.y + place.bottom() - 1.0);
        let wedge = vec![tip, tip + vec2(5.0, 6.0), tip + vec2(-5.0, 6.0)];
        ui.painter()
            .add(Shape::convex_polygon(wedge, theme.error, Stroke::NONE));
    }
    (Some(x), is_clicked)
}

/// The typed text with the wrong part underlined.
fn marked(text: &str, error: Option<Range<usize>>, theme: &Theme) -> LayoutJob {
    let font = FontId::proportional(theme::text::INPUT);
    let plain = TextFormat::simple(font, theme.ink);
    let wrong = TextFormat {
        underline: Stroke::new(2.0, theme.error),
        ..plain.clone()
    };
    let mut job = LayoutJob::default();
    let parts = error.and_then(|at| {
        let (before, after) = (text.get(..at.start)?, text.get(at.end..)?);
        Some((before, text.get(at)?, after))
    });
    match parts {
        Some((before, part, after)) => {
            for (part, format) in [(before, &plain), (part, &wrong), (after, &plain)] {
                job.append(part, 0.0, format.clone());
            }
        }
        None => job.append(text, 0.0, plain),
    }
    job
}

// The folding rule

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Command,
    /// What was found out, with room before all that is given.
    Result,
    Given,
    Now,
    ToCome,
    /// Never asked for by itself, only on a click.
    Offered,
}

/// What somebody clicked in the strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Click {
    /// A value, by the place of its question or in the slots of the line.
    Field(usize),
    /// The number of those that have no room.
    More,
    /// A result, by its place among the steps.
    Copy(usize),
}

#[derive(Debug, Clone, PartialEq)]
struct Segment {
    icon: Option<Icon>,
    label: String,
    /// What is typed for it, where that is not the label: `umriss=`.
    typed: String,
    value: String,
    state: State,
    click: Option<Click>,
}

/// The name for typing with its sign, or nothing if it is the label.
fn typed_as(spec: &CommandSpec, param: &ParamSpec, language: Language) -> String {
    let name = typed_name(spec, param, language);
    let label = texts::short_label(param, language);
    if input::same(&name, label) {
        return String::new();
    }
    format!("{name}=")
}

fn head(spec: &CommandSpec, language: Language) -> Segment {
    let word = spec.word.get(language);
    Segment {
        icon: Some(Icon::of(spec.id, word)),
        label: word.to_owned(),
        typed: String::new(),
        value: String::new(),
        state: State::Command,
        click: None,
    }
}

fn segments_of_run(run: &Run, prompt: &Prompt, view: View<'_>) -> Vec<Segment> {
    let View {
        snapshot, language, ..
    } = view;
    let of_question = |(index, question): (usize, &Question)| {
        let kind = question.param.kind;
        let answer = question.answer.as_ref();
        let taken = prompt.taken(run, &question.param, snapshot);
        let is_group =
            input::named_details(&run.spec, Some(&question.param)) == Some(input::Named::Group);
        let show = |value: &Value| {
            let group = value.as_str().filter(|_| is_group);
            let group = group.and_then(|name| snapshot.group_named(name));
            match group {
                Some(group) => group.name.get(language).to_owned(),
                None => format::shown(kind, value, language, snapshot),
            }
        };
        let value = match answer {
            Some(answer) if answer.implicit && input::asks_for_end(&run.spec, &question.param) => {
                let each = || texts::EACH_NEAREST.get(language).to_owned();
                answer.value.as_ref().map_or_else(each, show)
            }
            Some(answer) if answer.implicit => texts::elements(snapshot.selection.len(), language),
            Some(answer) => {
                let value = answer.value.as_ref().or(taken);
                value.map_or_else(|| "–".to_owned(), show)
            }
            None if index == run.at => {
                let count = run.points.len();
                let points = (count > 0).then(|| texts::points(count, language));
                let axis = prompt.held().0.map(|axis| texts::on_axis(axis, language));
                let axis = prompt.length_told(snapshot, language).or(axis);
                let offer = question.offer.as_ref();
                let offer = offer.filter(|_| kind == ParamKind::Point && prompt.text.is_empty());
                let shown = [points, axis, offer.map(show)];
                shown.into_iter().flatten().collect::<Vec<_>>().join(" ")
            }
            None if run.is_filled(question) => String::new(),
            None => {
                let value = question.offer.as_ref().or(taken);
                value.map(show).unwrap_or_default()
            }
        };
        let state = if index == run.at {
            State::Now
        } else if answer.is_some() {
            State::Given
        } else if input::is_by_the_way(&run.spec, &question.param) {
            State::Offered
        } else {
            State::ToCome
        };
        // The angle itself stays short here: what else says it stands behind it.
        let point = input::asked_in_turn(&run.spec, &question.param);
        let point = point.filter(|_| kind == ParamKind::Point);
        let label = point.map_or_else(
            || texts::short_label(&question.param, language),
            |point| point.get(language),
        );
        Segment {
            icon: None,
            label: label.to_owned(),
            typed: typed_as(&run.spec, &question.param, language),
            value,
            state,
            click: run.can_go_to(index).then_some(Click::Field(index)),
        }
    };
    let mut segments = vec![head(&run.spec, language)];
    let questions = run.questions.iter().enumerate();
    let keeps_view = run.spec.id == "view.save";
    let in_more = run.view_filter_in_more();
    let taken: Vec<_> = questions
        .filter(|(_, question)| run.takes(question))
        .filter(|(index, question)| {
            if !keeps_view || *index == run.at {
                return true;
            }
            match question.param.name {
                "by" => !in_more,
                "text" => run.meant("by").is_some_and(|by| by != "hidden"),
                _ => true,
            }
        })
        .collect();
    let last_of_way = taken
        .iter()
        .rposition(|(_, question)| question.way.is_some());
    for (order, (index, question)) in taken.into_iter().enumerate() {
        segments.push(of_question((index, question)));
        // Two points say the angle as well.
        let points = run
            .by_points()
            .filter(|_| input::clicked_at(&run.spec, &question.param) == Some(input::FACING));
        if let Some(points) = points {
            segments.push(Segment {
                icon: None,
                label: texts::OR_FROM_TO.get(language).to_owned(),
                typed: String::new(),
                value: String::new(),
                state: State::Offered,
                click: Some(Click::Field(points)),
            });
        }
        // The other way to say the same stands behind the one that is taken.
        let other = run.other_way().filter(|_| Some(order) == last_of_way);
        if let Some(question) = other.and_then(|other| run.questions.get(other)) {
            segments.push(Segment {
                icon: None,
                label: texts::or(&other_name(run, question, language), language),
                typed: String::new(),
                value: String::new(),
                state: State::Offered,
                click: other.map(Click::Field),
            });
        }
    }
    segments
}

fn segments_of_activity(activity: &Activity, view: View<'_>) -> Vec<Segment> {
    let spec = view.snapshot.spec(activity.command);
    let steps = activity.steps.iter().enumerate();
    let steps = steps.map(|(index, step)| Segment {
        icon: None,
        label: step.label.get(view.language).to_owned(),
        typed: String::new(),
        value: step.value.get(view.language).to_owned(),
        state: match step.progress {
            Progress::Done => State::Given,
            Progress::Result => State::Result,
            Progress::Now => State::Now,
            Progress::ToCome => State::ToCome,
        },
        click: step.copies.as_ref().map(|_| Click::Copy(index)),
    });
    let head = spec.map(|spec| head(spec, view.language));
    head.into_iter().chain(steps).collect()
}

/// While a whole line is typed, the rule shows which value comes next.
fn segments_of_line(prompt: &Prompt, view: View<'_>) -> Option<Vec<Segment>> {
    let View {
        snapshot, language, ..
    } = view;
    let line = prompt.line_so_far(snapshot, language)?;
    let selection_answers =
        |param: &ParamSpec| input::follows_selection(param) && !snapshot.selection.is_empty();
    let params = line.values().map(|(index, Slot { param, .. })| {
        let given = line.given(index);
        let is_selected = selection_answers(param);
        let shown = match given {
            Some(value) => format::shown(param.kind, &value.value, language, snapshot),
            None if is_selected => texts::elements(snapshot.selection.len(), language),
            None => String::new(),
        };
        let state = if Some(index) == line.next {
            State::Now
        } else if given.is_some() || is_selected {
            State::Given
        } else {
            State::ToCome
        };
        Segment {
            icon: None,
            label: texts::short_label(param, language).to_owned(),
            typed: typed_as(line.spec, param, language),
            value: shown,
            state,
            click: given.is_none().then_some(Click::Field(index)),
        }
    });
    Some(
        std::iter::once(head(line.spec, language))
            .chain(params)
            .collect(),
    )
}

const PAD: f32 = 10.0;
const GAP: f32 = 7.0;
const LEAST_SEGMENT: f32 = 30.0;
/// A longer value is cut, so that there is room for the names of the others.
const LONGEST_VALUE: f32 = 160.0;

/// Which segments stand in the strip if there is no room for the full names of all: the command, the result and the
/// open value, the one that comes next, those given from the last one back, and then all others in the
/// order in which they come up. Behind them is room for the number of the rest.
fn unfolded(segments: &[(State, f32)], width: f32, rest: f32) -> Vec<usize> {
    let all = 0..segments.len();
    if segments.iter().map(|(_, width)| width).sum::<f32>() <= width {
        return all.collect();
    }
    let find = |from: usize, state: State| {
        let found = segments.iter().enumerate().skip(from);
        found.filter(move |(_, (own, _))| *own == state)
    };
    let now = find(0, State::Now).map(|(index, _)| index).next();
    let from = now.unwrap_or_default();
    let next = find(from, State::ToCome).map(|(index, _)| index).next();
    let command = find(0, State::Command).map(|(index, _)| index);
    let result = find(0, State::Result).map(|(index, _)| index);
    let always: Vec<usize> = command.chain(result).chain(now).collect();
    let mut given: Vec<usize> = find(0, State::Given).map(|(index, _)| index).collect();
    given.reverse();
    let mut order = always.clone();
    for index in next
        .into_iter()
        .chain(given)
        .chain(from..segments.len())
        .chain(all)
    {
        if !order.contains(&index) {
            order.push(index);
        }
    }
    let mut left = width - rest;
    let mut shown: Vec<usize> = Vec::new();
    for index in order {
        left -= segments.get(index).map_or(0.0, |(_, width)| *width);
        if left < 0.0 && !always.contains(&index) {
            break;
        }
        shown.push(index);
    }
    shown.sort_unstable();
    shown
}

/// Long segments give way first, until all of them fit.
fn fit(natural: &[f32], width: f32) -> Vec<f32> {
    let total: f32 = natural.iter().sum();
    if total <= width {
        return natural.to_vec();
    }
    let (mut low, mut high) = (LEAST_SEGMENT, natural.iter().copied().fold(0.0, f32::max));
    for _ in 0..20 {
        let most = f32::midpoint(low, high);
        if natural.iter().map(|width| width.min(most)).sum::<f32>() > width {
            high = most;
        } else {
            low = most;
        }
    }
    natural.iter().map(|width| width.min(low)).collect()
}

/// All values of the command that runs or is typed, with the command itself.
fn segments_of(prompt: &Prompt, view: View<'_>) -> Vec<Segment> {
    match &prompt.run {
        Some(run) => segments_of_run(run, prompt, view),
        None => match view.activity {
            Some(activity) => segments_of_activity(activity, view),
            None => segments_of_line(prompt, view).unwrap_or_default(),
        },
    }
}

/// Draws the strip. Returns what somebody clicked.
fn rule(ui: &mut Ui, strip: Rect, prompt: &Prompt, view: View<'_>) -> Option<Click> {
    let View {
        theme, language, ..
    } = view;
    let painter = ui.painter_at(strip);
    let edge = Stroke::new(stroke::LINE, theme.line);
    painter.rect_filled(strip, 0, theme.ground);
    let mut segments = segments_of(prompt, view);
    ticks(&painter, strip, strip, theme.line);
    if segments.is_empty() {
        let place = strip
            .shrink2(vec2(space::L, 0.0))
            .with_max_y(strip.bottom() - 5.0);
        let (font, color) = (theme::small(), theme.ink_quiet);
        let all = view.snapshot.spec(window::PALETTE);
        let all = all.and_then(|spec| view.snapshot.shortcut(spec, language));
        let keys = if view.strokes.begun.0.is_empty() {
            let how = texts::HOW_TO_TYPE.get(language);
            all.map_or(how.to_owned(), |all| {
                format!("{how}   ·   {all} {}", texts::ALL_COMMANDS.get(language))
            })
        } else {
            texts::HOW_KEYS_WORK.get(language).to_owned()
        };
        let keys = keys.as_str();
        let (left, right) = (Align2::LEFT_CENTER, Align2::RIGHT_CENTER);
        if let Some(mouse) = view.mouse {
            let mouse = mouse.get(language);
            let used = widgets::text_in(&painter, place, left, mouse, font.clone(), theme.ink);
            let keys_width = widgets::cut_text(&painter, keys, font.clone(), color, f32::INFINITY);
            if used.right() + keys_width.size().x + 2.0 * space::XL <= place.right() {
                widgets::text_in(&painter, place, right, keys, font, color);
            }
        } else {
            widgets::text_in(&painter, place, left, keys, font, color);
        }
        painter.hline(strip.x_range(), strip.top() + 0.5, edge);
        return None;
    }

    let measure = |text: &str, font: FontId| {
        if text.is_empty() {
            return 0.0;
        }
        let galley = widgets::cut_text(&painter, text, font, theme.ink, f32::INFINITY);
        galley.size().x.ceil() + GAP
    };
    let natural = |segment: &Segment| {
        let icon = segment.icon.map_or(0.0, |_| 18.0 + GAP);
        let label = measure(&segment.label, label_font(segment.state));
        let font = theme::strong(theme::text::BODY);
        let value = measure(&segment.value, font).min(LONGEST_VALUE);
        icon + label + value - GAP + 2.0 * PAD + 2.0
    };
    let more = |count: usize| Segment {
        icon: None,
        label: texts::more_values(count, language),
        typed: String::new(),
        value: String::new(),
        state: State::Offered,
        click: Some(Click::More),
    };
    let room = strip.width() - 2.0 * space::S;
    let sizes = segments.iter();
    let sizes: Vec<_> = sizes
        .map(|segment| (segment.state, natural(segment)))
        .collect();
    let shown = unfolded(&sizes, room, natural(&more(segments.len())));
    let more_on_purpose = prompt.run.as_ref().is_some_and(Run::view_filter_in_more);
    let folded = segments.len() - shown.len() + usize::from(more_on_purpose);
    if folded > 0 {
        let mut index = 0..;
        segments.retain(|_| index.next().is_some_and(|index| shown.contains(&index)));
        segments.push(more(folded));
    }
    let widths: Vec<f32> = segments.iter().map(natural).collect();
    let widths = fit(&widths, room);

    let mut clicked = None;
    let mut left = strip.left() + space::S;
    let mut rivets = Vec::new();
    for (index, (segment, width)) in segments.iter().zip(widths).enumerate() {
        let place = Rect::from_min_max(
            pos2(left, strip.top() + 4.0),
            pos2(left + width, strip.bottom()),
        );
        left = place.right();
        rivets.push((place.right_center(), segment.state));
        if draw_segment(ui, place, index, segment, view) {
            clicked = segment.click;
        }
    }
    rivets.pop();
    for (centre, _) in rivets {
        painter.circle(centre, 3.0, theme.ground, Stroke::new(1.2, theme.outline));
    }
    painter.hline(strip.x_range(), strip.top() + 0.5, edge);
    clicked
}

/// What becomes of plans whose values are asked for.
#[derive(Debug, Clone, Copy)]
enum Twin {
    Print,
    Keep,
}

const TWINS: [(Twin, Text, Icon); 2] = [
    (
        Twin::Print,
        Text::new("Print …", "Drucken …"),
        Icon::PrintDrawing,
    ),
    (
        Twin::Keep,
        Text::new("Keep as a plan", "Als Plan behalten"),
        Icon::KeepDrawing,
    ),
];

/// The two buttons, if what runs can be printed and kept, with their widths.
fn twins(ui: &Ui, prompt: &Prompt, view: View<'_>) -> Vec<(Twin, &'static str, Icon, f32)> {
    let run = prompt.run.as_ref();
    let kept = run.and_then(|run| input::kept_by(run.spec.id));
    if kept.and_then(|id| view.snapshot.spec(id)).is_none() {
        return Vec::new();
    }
    let all = TWINS.into_iter().map(|(twin, label, icon)| {
        let label = label.get(view.language);
        let ink = view.theme.ink;
        let words = widgets::cut_text(ui.painter(), label, theme::body(), ink, f32::INFINITY);
        (twin, label, icon, words.size().x + 2.0 * PAD + 18.0 + GAP)
    });
    all.collect()
}

fn twins_width(ui: &Ui, prompt: &Prompt, view: View<'_>) -> f32 {
    let all = twins(ui, prompt, view).into_iter();
    let width: f32 = all.map(|(.., width)| width + space::S).sum();
    if width > 0.0 { width + space::S } else { 0.0 }
}

/// Print and keep at the end of the strip. Both take what was said for the plans so far.
fn print_or_keep(ui: &mut Ui, place: Rect, prompt: &Prompt, view: View<'_>) -> Option<Twin> {
    let theme = view.theme;
    if place.width() <= 0.0 {
        return None;
    }
    let painter = ui.painter_at(place);
    painter.rect_filled(place, 0, theme.ground);
    let edge = Stroke::new(stroke::LINE, theme.line);
    painter.hline(place.x_range(), place.top() + 0.5, edge);
    let mut left = place.left() + space::S;
    let mut clicked = None;
    for (twin, label, icon, width) in twins(ui, prompt, view) {
        let own = Rect::from_min_max(
            pos2(left, place.top() + 4.0),
            pos2(left + width, place.bottom() - 3.0),
        );
        left += width + space::S;
        let response = ui.interact(own, id().with(label), Sense::click());
        let fill = if response.hovered() {
            theme.line
        } else {
            theme.raised
        };
        painter.rect(own, CORNER, fill, edge, StrokeKind::Inside);
        if response.has_focus() {
            widgets::focus_frame(&painter, own, theme);
        }
        let inside = own.shrink2(vec2(PAD, 0.0));
        let centre = pos2(inside.left() + 9.0, inside.center().y);
        let square = Rect::from_center_size(centre, Vec2::splat(18.0));
        icons::paint(&painter, square, icon, theme.ink);
        let words = inside.with_min_x(square.right() + GAP);
        let font = theme::body();
        widgets::text_in(&painter, words, Align2::LEFT_CENTER, label, font, theme.ink);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            clicked = Some(twin);
        }
    }
    clicked
}

fn label_font(state: State) -> FontId {
    match state {
        State::Command | State::Now => theme::strong(theme::text::BODY),
        State::Result | State::Given | State::ToCome | State::Offered => theme::body(),
    }
}

fn draw_segment(ui: &Ui, place: Rect, index: usize, segment: &Segment, view: View<'_>) -> bool {
    let theme = view.theme;
    let response = segment
        .click
        .map(|_| ui.interact(place, id().with(("segment", index)), Sense::click()));
    let hovered = response.as_ref().is_some_and(egui::Response::hovered);
    let painter = ui.painter_at(place);
    let (fill, label_ink, value_ink, tick) = match segment.state {
        State::Now => {
            let ink = theme.on_rule;
            (theme.rule, ink, ink, ink.gamma_multiply(0.55))
        }
        State::Command => (theme.panel, theme.ink, theme.ink, theme.outline),
        State::Result | State::Given | State::Offered if hovered => {
            (theme.line, theme.ink, theme.ink, theme.outline)
        }
        State::Result | State::Given => (theme.panel, theme.ink_quiet, theme.ink, theme.outline),
        State::ToCome if hovered => (theme.line, theme.ink, theme.ink, theme.outline),
        State::ToCome | State::Offered => {
            let ink = theme.ink_quiet;
            (Color32::TRANSPARENT, ink, ink, theme.line)
        }
    };
    let shape = place.shrink2(vec2(0.5, 0.0));
    painter.rect_filled(shape, 0, fill);
    let outline = Stroke::new(stroke::LINE, theme.line);
    painter.rect_stroke(shape, 0, outline, StrokeKind::Inside);
    ticks(&painter, shape, shape, tick);
    if response.as_ref().is_some_and(egui::Response::has_focus) {
        widgets::focus_frame(&painter, shape, theme);
    }

    let mut inside = place
        .shrink2(vec2(PAD, 0.0))
        .with_max_y(place.bottom() - 4.0);
    if let Some(icon) = segment.icon {
        let centre = pos2(inside.left() + 9.0, inside.center().y);
        let square = Rect::from_center_size(centre, Vec2::splat(18.0));
        icons::paint(&painter, square, icon, label_ink);
        inside.min.x = square.right() + GAP;
    }
    let font = label_font(segment.state);
    let align = Align2::LEFT_CENTER;
    let label = widgets::text_in(&painter, inside, align, &segment.label, font, label_ink);
    if segment.state == State::Offered {
        let line = Stroke::new(stroke::LINE, label_ink);
        painter.hline(label.x_range(), label.bottom() - 1.0, line);
    }
    let rest = inside.with_min_x(label.right() + GAP);
    if !segment.value.is_empty() && rest.width() > 8.0 {
        let font = if segment.state == State::Result {
            theme::strong(theme::text::BODY)
        } else {
            theme::body()
        };
        widgets::text_in(&painter, rest, align, &segment.value, font, value_ink);
    }
    let Some(response) = response else {
        return false;
    };
    let name = format!("{} {}", segment.label, segment.value);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name.trim_end()));
    let told = match segment.click {
        Some(Click::More) => {
            let keys = format::shortcut("Ctrl+Down", view.language);
            format!("{} ({keys})", texts::ALL_VALUES.get(view.language))
        }
        Some(Click::Copy(_)) => texts::CLICK_COPIES.get(view.language).to_owned(),
        _ => name,
    };
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(told)
        .clicked()
}

/// The marks of the rule along the lower edge, every tenth one longer.
fn ticks(painter: &egui::Painter, scale: Rect, part: Rect, color: Color32) {
    const STEP: f32 = 6.0;
    let mark = Stroke::new(stroke::LINE, color);
    let mut x = scale.left() + STEP;
    let mut index = 1_u32;
    while x < scale.right() - 1.0 {
        let length = match index % 10 {
            0 => 6.0,
            5 => 4.5,
            _ => 3.0,
        };
        if part.x_range().contains(x) {
            painter.vline(x, part.bottom() - length..=part.bottom(), mark);
        }
        x += STEP;
        index += 1;
    }
}

// Suggestions and errors

/// A model lower than this would be covered for the most part by a list of nine lines.
const LOW: f32 = 450.0;

/// What floats between the bar and the model: suggestions, and what is wrong with the input.
/// Returns the suggestion somebody clicked.
fn above(
    ui: &Ui,
    area: Rect,
    line: Rect,
    trouble_at: Option<f32>,
    prompt: &Prompt,
    view: View<'_>,
) -> Option<Suggestion> {
    let theme = view.theme;
    let mut entries = prompt.suggestions(view.snapshot, view.language);
    // Where the axis of a turn is asked for, the answer lies in the model: in a low window the list waits for a letter or
    // an arrow key.
    let is_waiting = prompt.text.is_empty() && prompt.highlighted().is_none();
    if prompt.asks_turn_axis() && is_waiting && view.viewport.height() < LOW {
        entries.clear();
    }
    let chosen_keys = prompt.chosen_keys();
    let several = matches!(prompt.kind(), Some(ParamKind::Choices(_)));
    let highlighted = prompt
        .highlighted()
        .and_then(|index| entries.get(index).copied());
    if prompt.best_is_last() {
        entries.reverse();
    }
    if entries.is_empty() && prompt.trouble.is_none() {
        return None;
    }
    let (corner, pivot) = if prompt.list_below {
        (
            area.left_bottom() + vec2(space::S, space::S),
            Align2::LEFT_TOP,
        )
    } else {
        (
            area.left_top() + vec2(space::S, -space::S),
            Align2::LEFT_BOTTOM,
        )
    };
    // It may cover the areas beside the model, but nothing beyond the bar.
    let free = area.union(view.viewport);
    let room = if prompt.list_below {
        free.bottom() - area.bottom()
    } else {
        area.top() - free.top()
    };
    let fields = if prompt.lists_fields() {
        segments_of(prompt, view)
    } else {
        Vec::new()
    };
    let marks = Id::unique("frato marked suggestion");
    let mark = prompt.highlighted();
    let was_marked = ui.data(|data| data.get_temp::<Option<usize>>(marks).flatten());
    ui.data_mut(|data| data.insert_temp(marks, mark));
    let mut chosen = None;
    Area::new(Id::unique("frato suggestions"))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(corner)
        .constrain_to(free)
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, space::S);
            let is_wide = matches!(
                entries.first(),
                Some(Suggestion::Command(..) | Suggestion::Field(_))
            );
            // Not wider than what is seen: beside the list a click means the model.
            let is_slim = !is_wide && prompt.trouble.is_none();
            let widest = if is_slim { 330.0 } else { 460.0 };
            let width = fit::up_to(widest, area.width() - 2.0 * space::S);
            ui.set_width(width);
            let trouble = |ui: &mut Ui| {
                if let Some(trouble) = &prompt.trouble {
                    let from = trouble_at.unwrap_or(line.left() + space::L);
                    error_note(ui, trouble, from, area, view);
                }
            };
            if prompt.list_below {
                trouble(ui);
            }
            if !entries.is_empty() {
                Frame::new()
                    .fill(theme.panel)
                    .stroke(Stroke::new(stroke::LINE, theme.outline))
                    .corner_radius(CORNER)
                    .inner_margin(Margin::same(1))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        if !is_wide {
                            ui.set_max_width(width.min(330.0));
                        }
                        // Some commands have more values than the window is high. The least height is
                        // said as well, because the area offers no more than its last list needed.
                        let most = (room - 60.0).max(4.0 * size::TOOL);
                        egui::ScrollArea::vertical()
                            .max_height(most)
                            .min_scrolled_height(most)
                            .show(ui, |ui| {
                                for entry in entries {
                                    let checked = match entry {
                                        Suggestion::Choice(choice) if several => {
                                            Some(chosen_keys.contains(&choice.key))
                                        }
                                        _ => None,
                                    };
                                    let here = Some(entry) == highlighted;
                                    let place = ui.next_widget_position();
                                    if suggestion(ui, entry, here, checked, &fields, view) {
                                        chosen = Some(entry);
                                    }
                                    if here && mark != was_marked {
                                        let row = vec2(1.0, size::TOOL);
                                        ui.scroll_to_rect(Rect::from_min_size(place, row), None);
                                    }
                                }
                            });
                    });
            }
            if !prompt.list_below {
                trouble(ui);
            }
        });
    chosen
}

/// The list of the keys that can follow the ones pressed. Returns what somebody clicked.
pub(crate) fn key_list(
    ctx: &egui::Context,
    area: Rect,
    below: bool,
    view: View<'_>,
) -> Option<(Job, Keys)> {
    let View {
        snapshot,
        theme,
        language,
        strokes,
        ..
    } = view;
    let rows = strokes.list(&snapshot.keys);
    if rows.is_empty() {
        return None;
    }
    let (corner, pivot) = if below {
        (
            area.left_bottom() + vec2(space::S, space::S),
            Align2::LEFT_TOP,
        )
    } else {
        (
            area.left_top() + vec2(space::S, -space::S),
            Align2::LEFT_BOTTOM,
        )
    };
    let mut picked = None;
    Area::new(Id::unique("frato key list"))
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(corner)
        .constrain_to(area.union(view.viewport))
        .fade_in(false)
        .show(ctx, |ui| {
            let frame = Frame::new()
                .fill(theme.panel)
                .stroke(Stroke::new(stroke::LINE, theme.outline))
                .corner_radius(CORNER)
                .inner_margin(Margin::same(1));
            frame.show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let caps = rows.iter().map(|(_, keys)| {
                    let keys = keys.iter().map(|rest| keys::shown(rest, language));
                    keys.collect::<Vec<_>>().join(", ")
                });
                let caps: Vec<String> = caps.collect();
                let measure = |cap: &String| {
                    let font = theme::small();
                    let galley =
                        widgets::cut_text(ui.painter(), cap, font, theme.ink, f32::INFINITY);
                    galley.size().x
                };
                let column = caps.iter().map(measure).fold(0.0, f32::max) + 10.0 + space::L;
                ui.set_width(fit::up_to(360.0, area.width() - 2.0 * space::S));
                for (index, ((job, keys), cap)) in rows.iter().zip(&caps).enumerate() {
                    let is_marked = index == strokes.marked;
                    if key_row(ui, (job, cap), is_marked, column, view) {
                        picked = keys.first().map(|rest| (job.clone(), strokes.with(rest)));
                    }
                }
            });
        });
    picked
}

fn key_row(
    ui: &mut Ui,
    (job, cap): (&Job, &str),
    is_marked: bool,
    column: f32,
    view: View<'_>,
) -> bool {
    let View {
        snapshot,
        theme,
        language,
        ..
    } = view;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), size::TOOL), Sense::CLICK);
    let painter = ui.painter_at(rect);
    if is_marked {
        widgets::selected_ground(&painter, rect, theme);
    } else if response.hovered() {
        painter.rect_filled(rect, 0, theme.raised);
    }
    let spec = snapshot.spec(job.id());
    let is_blocked = spec.is_some_and(|spec| snapshot.blocked(spec).is_some());
    let ink = if is_blocked {
        theme.ink_quiet
    } else {
        theme.ink
    };
    let inside = rect.shrink2(vec2(space::L, 0.0));
    widgets::key_cap(&painter, inside.left_center(), cap, theme, ink);
    let square = Rect::from_center_size(
        pos2(inside.left() + column + size::ICON / 2.0, inside.center().y),
        Vec2::splat(size::ICON),
    );
    let word = spec.map_or("", |spec| spec.word.get(language));
    icons::paint(&painter, square, Icon::of(job.id(), word), ink);
    let label = job.label(&snapshot.specs, language);
    let place = inside.with_min_x(square.right() + space::M);
    widgets::text_in(
        &painter,
        place,
        Align2::LEFT_CENTER,
        &label,
        theme::body(),
        ink,
    );
    let said = format!("{cap} {label}");
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, is_marked, &said));
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// `checked` says whether one of several choices is taken, `fields` are the values of the command.
fn suggestion(
    ui: &mut Ui,
    entry: Suggestion,
    here: bool,
    checked: Option<bool>,
    fields: &[Segment],
    view: View<'_>,
) -> bool {
    let View {
        snapshot,
        theme,
        language,
        ..
    } = view;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), size::TOOL), Sense::CLICK);
    let painter = ui.painter_at(rect);
    if here {
        widgets::selected_ground(&painter, rect, theme);
    } else if response.hovered() {
        painter.rect_filled(rect, 0, theme.raised);
    }
    let inside = rect.shrink2(vec2(space::L, 0.0));
    let align = Align2::LEFT_CENTER;
    let name = match entry {
        Suggestion::Choice(choice) => {
            let label = choice.label.get(language);
            let mut place = inside;
            if let Some(checked) = checked {
                let centre = pos2(place.left() + 8.0, place.center().y);
                let square = Rect::from_center_size(centre, Vec2::splat(16.0));
                widgets::check(&painter, square, Some(checked), theme.outline, theme);
                place.min.x = square.right() + space::M;
            }
            let (name, remark) = texts::split_label(label);
            let font = theme::body();
            let name = widgets::text_in(&painter, place, align, name, font.clone(), theme.ink);
            if !remark.is_empty() {
                let rest = place.with_min_x(name.right() + space::M);
                widgets::text_in(&painter, rest, align, remark, font, theme.ink_quiet);
            }
            label
        }
        Suggestion::Field(index) => {
            let is_meant = |field: &&Segment| field.click == Some(Click::Field(index));
            let Some(field) = fields.iter().find(is_meant) else {
                return false;
            };
            let font = theme::body();
            let name = field.label.as_str();
            let said = widgets::text_in(&painter, inside, align, name, font.clone(), theme.ink);
            let rest = inside.with_min_x(said.right() + space::L);
            let align = Align2::RIGHT_CENTER;
            let more = if field.value.is_empty() {
                &field.typed
            } else {
                &field.value
            };
            widgets::text_in(&painter, rest, align, more, font, theme.ink_quiet);
            name
        }
        Suggestion::Unit(place) => {
            let Some(unit) = snapshot.named_units.get(place) else {
                return false;
            };
            let font = theme::body();
            let name =
                widgets::text_in(&painter, inside, align, &unit.name, font.clone(), theme.ink);
            let title = unit.title.get(language);
            if title != unit.name {
                let rest = inside.with_min_x(name.right() + space::M);
                widgets::text_in(&painter, rest, align, title, font, theme.ink_quiet);
            }
            &unit.name
        }
        Suggestion::Preset(place) => {
            let Some(preset) = snapshot.presets.get(place) else {
                return false;
            };
            let font = theme::body();
            let ink = theme.ink;
            let name = widgets::text_in(&painter, inside, align, &preset.name, font.clone(), ink);
            let rest = inside.with_min_x(name.right() + space::M);
            let values = snapshot.preset_values(preset, language);
            widgets::text_in(&painter, rest, align, &values, font, theme.ink_quiet);
            &preset.name
        }
        Suggestion::Group(place) => {
            let Some(group) = snapshot.groups.get(place) else {
                return false;
            };
            let font = theme::body();
            let name = group.name.get(language);
            let said = widgets::text_in(&painter, inside, align, name, font.clone(), theme.ink);
            let rest = inside.with_min_x(said.right() + space::M);
            let layers = group
                .layers
                .as_ref()
                .map_or("", |layers| layers.get(language));
            widgets::text_in(&painter, rest, align, layers, font, theme.ink_quiet);
            name
        }
        Suggestion::Profile(place) => {
            let Some(name) = snapshot.steel_profiles.get(place) else {
                return false;
            };
            widgets::text_in(&painter, inside, align, name, theme::body(), theme.ink);
            name
        }
        Suggestion::Part(place) => {
            let Some(part) = snapshot.parts().get(place) else {
                return false;
            };
            let font = theme::body();
            let said =
                widgets::text_in(&painter, inside, align, &part.name, font.clone(), theme.ink);
            let rest = inside.with_min_x(said.right() + space::M);
            widgets::text_in(&painter, rest, align, &part.group, font, theme.ink_quiet);
            &part.part
        }
        Suggestion::View(place) => {
            let Some(view) = snapshot.views.get(place) else {
                return false;
            };
            widgets::text_in(
                &painter,
                inside,
                align,
                &view.name,
                theme::body(),
                theme.ink,
            );
            &view.name
        }
        Suggestion::Detail(place, own) => {
            let group = snapshot.groups.get(place);
            let Some(detail) = group.and_then(|group| group.details.get(own)) else {
                return false;
            };
            let font = theme::body();
            let name = detail.name.get(language);
            let said = widgets::text_in(&painter, inside, align, name, font.clone(), theme.ink);
            let rest = inside.with_min_x(said.right() + space::M);
            let title = detail.title.get(language);
            widgets::text_in(&painter, rest, align, title, font, theme.ink_quiet);
            name
        }
        Suggestion::Command(spec, word) => {
            let blocked = snapshot.blocked(&spec).is_some();
            let ink = if blocked { theme.ink_quiet } else { theme.ink };
            let centre = pos2(inside.left() + size::ICON / 2.0, inside.center().y);
            let square = Rect::from_center_size(centre, Vec2::splat(size::ICON));
            icons::paint(&painter, square, Icon::of(spec.id, word), ink);
            let words = inside
                .with_min_x(square.right() + space::M)
                .with_max_x(square.right() + 130.0);
            let font = theme::strong(theme::text::BODY);
            widgets::text_in(&painter, words, align, word, font, ink);
            let rest = inside.with_min_x(words.right() + space::M);
            let label = spec.label.get(language);
            // Two commands have the same name for most people. What each of them does tells them apart.
            let said = texts::told_apart(spec.id).map_or(label, |said| said.get(language));
            widgets::text_in(&painter, rest, align, said, theme::body(), theme.ink_quiet);
            if let Some(keys) = snapshot.shortcut(&spec, language) {
                let (align, font) = (Align2::RIGHT_CENTER, theme::small());
                widgets::text_in(&painter, inside, align, &keys, font, theme.ink_quiet);
            }
            label
        }
    };
    let selected = checked.unwrap_or(here);
    response.widget_info(|| WidgetInfo::selected(Role::ListBoxOption, true, selected, name));
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// What is wrong, as close to the wrong place as the window allows.
fn error_note(ui: &mut Ui, trouble: &Trouble, from: f32, area: Rect, view: View<'_>) {
    let theme = view.theme;
    let message = trouble.message.get(view.language);
    let left = ui.max_rect().left();
    let font = theme::body();
    let words = widgets::cut_text(ui.painter(), message, font, theme.ink, f32::INFINITY);
    let wanted = (words.size().x + 56.0).min(ui.available_width());
    let indent = (from - 22.0 - left).min(area.right() - left - wanted - space::S);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(indent.max(0.0));
        Frame::new()
            .fill(theme.error_ground)
            .stroke(Stroke::new(stroke::LINE, theme.error))
            .corner_radius(CORNER)
            .inner_margin(Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.set_width((wanted - 20.0).max(0.0));
                let sign = Some((Icon::Error, theme.error));
                widgets::paragraph(ui, sign, message, theme.ink, 0.0);
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_keeps_what_was_said_and_what_comes_next() {
        use State::{Command, Given, Now, Offered, ToCome};
        let states = [Command, Given, Given, Given, Now, Offered, ToCome, ToCome];
        let segments = states.map(|state| (state, 100.0));
        for (width, expected) in [
            (800.0, vec![0, 1, 2, 3, 4, 5, 6, 7]),
            // The number of the rest takes 50 of the width.
            (799.0, vec![0, 1, 2, 3, 4, 5, 6]),
            (650.0, vec![0, 1, 2, 3, 4, 6]),
            (649.0, vec![0, 2, 3, 4, 6]),
            (350.0, vec![0, 4, 6]),
            (100.0, vec![0, 4]),
        ] {
            assert_eq!(unfolded(&segments, width, 50.0), expected, "{width}");
        }
    }
}
