//! Which keys go to the command bar, to a command or to the next area.

use egui::{Context, Id, Key, Modifiers, Rect};
use frato_command::{CommandHost, CommandSpec, Language, Message, ParamKind};
use serde_json::Value;

use super::Ui;
use super::running::{Source, Task, from};
use crate::bar;
use crate::chosen::Chosen;
use crate::clipboard::{self, COPY as CLIP_COPY, PASTE as CLIP_PASTE};
use crate::input;
use crate::keys::{Order, Place, begins_a_word};
use crate::layout::Content;
use crate::notices::Level;
use crate::prompt::Request;
use crate::{sheets, window};

pub(super) fn typing(ctx: &Context) -> bool {
    ctx.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, egui::Event::Text(s) if !s.trim().is_empty()))
    })
}

impl Ui {
    /// Whoever types letters with a list or a button in hand means the command bar. The space bar
    /// presses buttons.
    pub(super) fn letters_to_bar(&self, ctx: &Context) {
        if typing(ctx) && !self.is_busy() && !ctx.text_edit_focused() {
            ctx.memory_mut(|memory| memory.request_focus(bar::id()));
        }
    }

    /// Typing always arrives in the command bar unless somebody is busy elsewhere.
    pub(super) fn keep_focus(&self, ctx: &Context) {
        if !self.is_busy() && ctx.memory(|memory| memory.focused()).is_none() {
            ctx.memory_mut(|memory| memory.request_focus(bar::id()));
            ctx.request_repaint();
        }
    }

    /// Ctrl+C and Ctrl+V act on parts unless somebody writes. egui says them with events of their own.
    pub(super) fn clipboard(&mut self, ctx: &Context, host: &mut dyn CommandHost) -> Vec<Task> {
        let focus = ctx.memory(|memory| memory.focused());
        let is_elsewhere = ctx.text_edit_focused() && focus != Some(bar::id());
        let is_model = self.board.open().is_none();
        let is_free = !is_elsewhere && !self.is_busy() && self.prompt.text.is_empty();
        let is_idle = is_free && self.prompt.run.is_none() && !self.prompt.lists_fields();
        if !is_model && is_idle {
            let tasks = self.copy_on_plan(ctx);
            if !tasks.is_empty() {
                return tasks;
            }
        }
        let (is_free, is_idle) = (is_free && is_model, is_idle && is_model);
        let taken = clipboard::take(ctx, is_idle);
        let mut wanted = taken.copies.then_some(CLIP_COPY);
        if let Some(parts) = taken.pasted.filter(|_| is_free) {
            match host.set_clipboard(&parts) {
                Ok(()) => wanted = Some(CLIP_PASTE),
                Err(message) => self.notices.add(Level::Error, message),
            }
            self.snapshot.expire();
        }
        self.snapshot.refresh(host, &self.own_commands);
        let spec = wanted.and_then(|id| self.snapshot.spec(id)).copied();
        spec.into_iter().flat_map(|spec| self.begin(spec)).collect()
    }

    /// Runs what the keys of this frame stand for and leaves the others to whoever has the keyboard.
    pub(super) fn keys(&mut self, ctx: &Context) -> Vec<Task> {
        if self.is_busy() {
            self.strokes.close();
            return Vec::new();
        }
        if ctx.input(|input| input.pointer.any_pressed()) {
            self.strokes.forget();
        }
        if self.lists.lets_go(ctx) {
            ctx.request_repaint();
        }
        let focus = ctx.memory(|memory| memory.focused());
        let in_line = focus.is_none_or(|focus| focus == bar::id());
        let is_elsewhere = !in_line && ctx.text_edit_focused();
        if self.prompt.run.is_some()
            && !is_elsewhere
            && ctx.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::Escape))
        {
            self.bar.cancel(&mut self.prompt);
            ctx.request_repaint();
            return Vec::new();
        }
        let is_empty = self.prompt.text.is_empty();
        self.strokes.words |= std::mem::take(&mut self.bar.is_clicked);
        self.strokes.words &= self.prompt.run.is_none() && focus == Some(bar::id());
        let has_selection = !self.snapshot.selection.is_empty();
        let place = Place {
            // While points are asked for, a digit begins one and no command.
            is_idle: !(self.activity.as_ref()).is_some_and(|activity| activity.takes_points)
                && self.prompt.run.is_none()
                && !self.prompt.lists_fields()
                && is_empty
                && !is_elsewhere,
            writes: is_elsewhere || in_line && !is_empty,
            in_line,
            asks_value: in_line
                && self
                    .prompt
                    .kind()
                    .is_some_and(|kind| kind != ParamKind::Elements),
            in_rows: focus == Some(self.settings.list_tab.entry()),
            has_selection,
            has_chosen: has_selection || self.chosen != Chosen::Nothing,
            esc_is_taken: egui::Popup::is_any_open(ctx)
                || self.activity.is_some()
                // Esc has just taken the keyboard from the field.
                || self.wrote_elsewhere,
            language: self.settings.language,
        };
        if !place.is_idle {
            self.strokes.close();
        }
        let mut tasks = self.steps_on_plan(ctx);
        if self.board.open().is_some() && place.is_idle && place.in_line {
            tasks.extend(self.plan_keys(ctx, !place.esc_is_taken));
        }
        // Esc ends one thing after the other: what is typed, what is chosen, a check, and then the messages.
        if place.is_idle
            && place.in_line
            && !place.esc_is_taken
            && !place.has_chosen
            && !self.strokes.is_open()
            && self.beside.is_none()
            && !ctx.input(|input| input.pointer.any_down())
            && self.notices.can_close() > 0
            && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.notices.close_all();
            ctx.request_repaint();
        }
        let events = ctx.input_mut(|input| std::mem::take(&mut input.events));
        let taken = self
            .strokes
            .take(events, &self.snapshot, place, &self.prompt);
        ctx.input_mut(|input| input.events = taken.kept);
        self.bar.hold(taken.rest);
        if let Some(word) = taken.word {
            self.prompt.write(word);
            ctx.memory_mut(|memory| memory.request_focus(bar::id()));
        }
        if let Some(job) = taken.taken_back
            && let Some(spec) = self.snapshot.spec(job.id())
        {
            tasks.extend(self.begin(*spec));
        }
        if let Some(order) = taken.order {
            tasks.extend(self.begin_by_key(order));
            if self.prompt.run.is_some() && !is_elsewhere {
                ctx.memory_mut(|memory| memory.request_focus(bar::id()));
            }
            ctx.request_repaint();
        }
        tasks
    }

    /// Runs the job of a key, or lets it wait in the list for Enter: its letters could be the beginning
    /// of a word, and a command that asks nothing could not be dropped any more.
    pub(super) fn begin_by_key(&mut self, order: Order) -> Vec<Task> {
        let Order {
            job,
            keys,
            is_certain,
        } = order;
        let Some(spec) = self.snapshot.spec(job.id()).copied() else {
            return Vec::new();
        };
        let language = self.settings.language;
        let letters = keys.written().filter(|letters| {
            !is_certain && begins_a_word(&self.snapshot.specs, letters, language)
        });
        if self.is_dropped_on_plan(spec.id, letters.is_none()) {
            // The letters can still be the beginning of a word.
            if letters.is_some() {
                self.strokes.wait(keys);
            }
            return Vec::new();
        }
        let line = match self.prompt.read_key(&job, &self.snapshot, language) {
            Ok(line) => line,
            Err(_) if letters.is_some() => {
                self.strokes.wait(keys);
                return Vec::new();
            }
            Err(message) => {
                let says =
                    |language| format!("{}: {}", keys.shown(language), message.get(language));
                let message = Message::new(says(Language::English), says(Language::German));
                self.notices.add(Level::Error, message);
                return Vec::new();
            }
        };
        // These change what is chosen, and what is being asked can go on.
        if spec.id.starts_with("edit.select") {
            let values = line.given.iter().filter_map(|given| {
                let slot = line.slots.get(given.index)?;
                Some((slot.param.name.to_owned(), given.value.clone()))
            });
            let params = Value::Object(values.collect());
            let says_all = params.as_object().is_some_and(|params| !params.is_empty());
            if says_all && letters.is_some() {
                self.strokes.wait(keys);
                return Vec::new();
            }
            if params.get("mode").and_then(Value::as_str) == Some("none") {
                self.choose_nothing();
            }
            if says_all {
                let id = spec.id;
                return vec![from(Request { id, params }, Source::Other)];
            }
        }
        let says_nothing = job.line == spec.id;
        if says_nothing && self.goes_past_the_bar(&spec) {
            if letters.is_some() && spec.id != window::MEASURE {
                self.strokes.wait(keys);
                return Vec::new();
            }
            self.strokes.can_take_back = letters.map(|letters| (letters, job));
            return self.begin(spec);
        }
        let request = self.prompt.start_by_key(spec, &job, line, &self.snapshot);
        // Where a text is asked for, the rest of a word would be taken for it.
        let takes_words = self.prompt.run.is_none() || self.prompt.asks_for_text();
        if letters.is_some() && takes_words {
            self.prompt.clear();
            self.strokes.wait(keys);
            return Vec::new();
        }
        self.strokes.started = letters;
        let task = request.map(|request| from(request, Source::Bar));
        task.into_iter().collect()
    }

    /// F6 goes round: command bar, attribute selection, lists, properties, defaults.
    pub(super) fn next_area(&self, ctx: &Context) {
        let layout = &self.settings.layout;
        let lists = layout
            .is_visible(&Content::Lists)
            .then(|| self.settings.list_tab.entry());
        let fields = self
            .inspector
            .entry
            .filter(|_| layout.is_visible(&Content::Inspector));
        let defaults = self
            .defaults
            .entry
            .filter(|_| layout.is_visible(&Content::Defaults));
        let panel = (self.attributes.is_some() && self.board.open().is_none())
            .then(super::attributes::focus_id);
        let stops: Vec<Id> = [Some(bar::id()), panel, lists, fields, defaults]
            .into_iter()
            .flatten()
            .collect();
        ctx.memory_mut(|memory| {
            let focused = memory.focused();
            let at = stops.iter().position(|stop| Some(*stop) == focused);
            let next = at.map_or(0, |at| (at + 1) % stops.len());
            if let Some(stop) = stops.get(next) {
                memory.request_focus(*stop);
            }
        });
    }

    /// Whether the command needs nothing from the bar, so that whatever is being asked there can go on.
    pub(super) fn goes_past_the_bar(&self, spec: &CommandSpec) -> bool {
        if sheets::Tab::of(spec.id).is_some() {
            return true;
        }
        let mut params = spec.params.iter();
        params.all(|param| param.kind == ParamKind::Path || !input::is_asked(spec, param))
            // Checking again and again should not take more than one click.
            || input::runs_at_once(spec)
            || spec.id == window::JOIN_MODE
            || self.chosen.is_deleted_by(spec)
    }

    /// A right click beside the drawing is Esc for a command that asks something. The drawing sees to its
    /// own right button, and an open menu closes first.
    pub(super) fn step_back(&mut self, ctx: &Context, drawing: Rect) {
        if self.is_busy() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let at = ctx.input(|input| {
            let is_clicked = input.pointer.secondary_clicked();
            is_clicked.then(|| input.pointer.interact_pos()).flatten()
        });
        let is_beside = |at: egui::Pos2| {
            let layer = ctx.layer_id_at(at);
            !drawing.contains(at)
                || layer.is_some_and(|layer| layer.order != egui::Order::Background)
        };
        if !at.is_some_and(is_beside) {
            return;
        }
        if let Some(activity) = &self.activity {
            self.bar.leave(activity);
        } else if self.prompt.run.is_some() {
            self.prompt.back(self.settings.language);
        }
    }
}

/// Windows sends the letter of Alt+M as text as well, and it would stand in the command line or in the field
/// one writes in. AltGr, which writes signs such as @ and €, comes without Alt and without Ctrl.
pub(super) fn drop_letters_of_alt(input: &mut egui::InputState) {
    let is_alt = |modifiers: &egui::Modifiers| modifiers.alt && !modifiers.ctrl;
    let is_change = |event: &egui::Event| matches!(event, egui::Event::ModifiersChanged(_));
    // The state of the input is that after all events. A key says itself what was held.
    let mut held = is_alt(&input.modifiers) && !input.events.iter().any(is_change);
    input.events.retain(|event| match event {
        egui::Event::ModifiersChanged(modifiers) | egui::Event::Key { modifiers, .. } => {
            held = is_alt(modifiers);
            true
        }
        egui::Event::Text(_) => !held,
        _ => true,
    });
}

/// Keys that say nothing by themselves, such as Alt on the way to another window.
pub(super) fn is_alone(event: &egui::Event) -> bool {
    matches!(event, egui::Event::Key { pressed: false, .. })
}

pub(super) fn is_key(event: &egui::Event) -> bool {
    use egui::Event;
    matches!(
        event,
        Event::Key { .. }
            | Event::Text(_)
            | Event::Ime(_)
            | Event::Copy
            | Event::Cut
            | Event::Paste(_)
    )
}
