//! A plan in the place of the model: going there and back, and which commands and keys belong to which of the two.

use std::collections::HashMap;

use egui::{Context, Key, Modifiers, Rect, UiBuilder, Vec2, vec2};
use frato_command::{CommandHost, CommandSpec, DrawingView, Message, Outcome, Text};
use frato_geom::DVec3;
use serde_json::{Value, json};

use super::running::{Source, Task, from};
use super::{Pick, Running, Ui, Wanted};
use crate::drawing::{Act, Around, Asked, Board};
use crate::folding::Entry;
use crate::input::{self, PLAN_OF, THINGS};
use crate::lists::{Done, ListTab};
use crate::notices::Level;
use crate::prompt::Request;
use crate::snapshot::{PlanCommand, Snapshot, Target};
use crate::theme::Theme;
use crate::{view_tabs, window};

/// What the empty command line says about the mouse on a plan.
const MOUSE: Text = Text::new(
    "Click: choose, pull: move, wheel: zoom, middle button: push the sheet, double click: go to the part",
    "Klick: wählen, ziehen: verschieben, Rad: zoomen, mittlere Taste: Blatt schieben, Doppelklick: zum Teil",
);
const NO_PLAN: Text = Text::new(
    "There is no plan in this drawing yet.",
    "In dieser Zeichnung ist noch kein Plan.",
);
const NAME_TARGET: Text = Text::new(
    "Go to the model to see what is selected. Or name the parts with # or give the construction or joint number.",
    "Das geht im Modell: Dort siehst du, was gewählt ist. Oder nenne die Hölzer mit # oder die Nummer des Bauteils oder der Verbindung.",
);
const OF_MODEL: Text = Text::new(
    "This belongs to the model: first “model”.",
    "Das gehört zum Modell: erst „modell“.",
);

const CHOOSE_CHAIN: Text = Text::new(
    "Click first on the plan the dimension chain in which you want to add or take out places.",
    "Klick zuerst auf dem Plan die Maßkette an, in die Stellen hinein oder aus der welche heraus sollen.",
);
const POINTS_ENDED: Text = Text::new(
    "The plan or the model is another one now, so the points that were clicked count no more. Begin again.",
    "Plan oder Modell sind jetzt anders, die angeklickten Punkte gelten nicht mehr. Fang noch einmal an.",
);
/// Gives a chain another place, or takes one out.
pub(super) const CHAIN: &str = "drawing.chain";
pub(super) const COPY_THINGS: &str = "drawing.copy_things";
/// The parameter for several plans at once.
const SEVERAL: &str = "drawings";

/// What moves, hides and shows in the model, and what does the same on a plan.
const COUNTERPARTS: [(&str, &str); 4] = [
    ("modify.move", "drawing.move"),
    ("window.hide", "drawing.hide"),
    ("window.show_all", "drawing.show"),
    (window::SHOW, "drawing.show"),
];

const ARROWS: [Key; 4] = [
    Key::ArrowRight,
    Key::ArrowLeft,
    Key::ArrowUp,
    Key::ArrowDown,
];

/// Whether a command leaves the plan open. All others change or show the model, and nobody should do that without
/// seeing it.
fn stays_on_plan(id: &str) -> bool {
    /// What is brought into the model as parts.
    const PARTS: [&str; 6] = [
        "file.insert",
        "file.import_btlx",
        "file.import_cadwork",
        "file.import_dxf",
        "file.import_ifc",
        "file.import_step",
    ];
    let (area, _) = id.split_once('.').unwrap_or((id, ""));
    match area {
        "file" => !PARTS.contains(&id),
        "window" => !window::shows(id),
        // These change the parts that are chosen in the model.
        "field" => !matches!(id, "field.set" | "field.value"),
        "list" => !matches!(id, "list.assign" | "list.number"),
        "agents" | "drawing" | "help" | "material" | "project" | "settings" | "sheet" => true,
        _ => matches!(
            id,
            "edit.undo" | "edit.redo" | "edit.select" | "model.check" | "load.sheets"
        ),
    }
}

impl Snapshot {
    /// Decide before changing tabs or letting the selection answer an omitted question.
    pub(crate) fn plan_command(&self, spec: &CommandSpec, target: Target) -> PlanCommand {
        if !self.has_plan || matches!(target, Target::Named) {
            return PlanCommand::Run;
        }
        if spec.id == "edit.delete" && matches!(target, Target::Omitted) {
            return PlanCommand::Delete;
        }
        if let Some(reason) = self.on_plan.get(spec.id) {
            return PlanCommand::Ask(reason.clone());
        }
        let implicit = !self.selection.is_empty()
            && !matches!(spec.id, "assembly.alike" | "joint.edit")
            && spec.params.iter().any(input::follows_selection);
        if !stays_on_plan(spec.id)
            && (implicit || matches!(target, Target::Selection | Target::All))
        {
            return PlanCommand::Ask(NAME_TARGET.into());
        }
        PlanCommand::Run
    }
}

impl Ui {
    /// Check the model-only choices too, before a tool or search hit can leave paper.
    pub(super) fn plan_start(&self, spec: &CommandSpec) -> PlanCommand {
        let action = self.snapshot.plan_command(spec, Target::Omitted);
        if matches!(action, PlanCommand::Run)
            && self.board.open().is_some()
            && self.chosen.is_deleted_by(spec)
        {
            return PlanCommand::Ask(NAME_TARGET.into());
        }
        action
    }

    pub(super) fn delete_on_plan(&mut self) -> Vec<Task> {
        self.board
            .hide()
            .into_iter()
            .flat_map(|act| self.act(act))
            .collect()
    }

    /// The plan that is open in the place of the model.
    pub fn open_plan(&self) -> Option<u64> {
        self.board.open()
    }

    /// Whether the picture of the open plan is still being worked out.
    pub fn is_drawing(&self) -> bool {
        self.board.is_working()
    }

    /// Goes to a plan. Whatever the model was asked for is over.
    pub(super) fn go_to_plan(&mut self, plan: u64) {
        let run = self.prompt.run.as_ref().map(|run| run.spec.id);
        if run.is_some_and(|id| !stays_on_plan(id)) {
            self.prompt.clear();
        }
        if self.activity.is_some() {
            self.bar.ended = true;
        }
        self.sheet_tabs.insert(plan);
        self.board.go(Some(plan));
    }

    /// The plans that have a tab. A sheet of a set has one only while it is open, or hundreds would stand there. Those of
    /// a set stand together, in its order.
    pub(super) fn plans_with_tabs(&self) -> Vec<&DrawingView> {
        let has_tab = |plan: &&DrawingView| {
            !view_tabs::is_in_set(plan)
                || self.sheet_tabs.contains(&plan.id)
                || self.board.open() == Some(plan.id)
        };
        let entries = self.snapshot.plan_entries().into_iter();
        let ids = entries.flat_map(|entry| match entry {
            Entry::Group { items, .. } => items,
            Entry::Single(id) => vec![id],
        });
        let plans = self.snapshot.drawings.iter();
        let plans: HashMap<u64, &DrawingView> = plans.map(|plan| (plan.id, plan)).collect();
        let ids = ids.filter_map(|id| plans.get(&id).copied());
        ids.filter(has_tab).collect()
    }

    /// Shows the model before a command works on it.
    pub(super) fn leave_plan_for(&mut self, id: &str) {
        if !stays_on_plan(id) {
            self.board.go(None);
        }
    }

    /// The same for a command that asks for its values, and for a place that somebody wants to see. A command that
    /// needs clicks on a plan gets one.
    pub(super) fn leave_plan_if_needed(&mut self) {
        let run = self.prompt.run.as_ref().map(|run| run.spec.id);
        let is_for_clicks = run.is_some_and(|id| input::is_put_on_plan(id) || id == CHAIN);
        if is_for_clicks && self.board.open().is_none() {
            let said = self.prompt.answers(&self.snapshot);
            let said = said.get(PLAN_OF).and_then(Value::as_u64);
            let Some(plan) = said.or(self.snapshot.drawings.first().map(|plan| plan.id)) else {
                self.prompt.clear();
                self.notices.add(Level::Remark, NO_PLAN.into());
                return;
            };
            self.go_to_plan(plan);
        }
        if run == Some(CHAIN) && self.prompt.is_untouched() {
            self.prompt.clear();
            self.change_places(false);
        }
        if self.look_at.is_some() || run.is_some_and(|id| !stays_on_plan(id)) {
            self.board.go(None);
        }
    }

    /// The next clicks add places to the chain that is chosen or take out some that it has, or with `drops` only take out.
    pub(super) fn change_places(&mut self, drops: bool) {
        if !self.board.change_places(drops) {
            self.last = Some(CHOOSE_CHAIN.into());
        }
    }

    /// Finds the plan by its name, its number on the paper or its id. Without a word the next one.
    pub(super) fn go_to_named_plan(&mut self, params: &Value) {
        // The list says the id itself; a word can be the name of another plan.
        if let Some(id) = params.get(window::PLAN).and_then(Value::as_u64) {
            self.go_to_plan(id);
            return;
        }
        let plans = &self.snapshot.drawings;
        let word = params.get(window::PLAN).and_then(Value::as_str);
        let word = word.map(str::trim).filter(|word| !word.is_empty());
        let found = match word {
            Some(word) => {
                let same = |text: &str| text.trim().to_lowercase() == word.to_lowercase();
                let named = plans.iter().find(|plan| same(&plan.name));
                let numbered = || plans.iter().find(|plan| same(&plan.number));
                let by_id = || plans.iter().find(|plan| plan.id.to_string() == word);
                named.or_else(numbered).or_else(by_id)
            }
            None => {
                let open = self.board.open();
                let here = plans.iter().position(|plan| Some(plan.id) == open);
                let next = here.map_or(0, |here| here + 1);
                plans.get(next).or(plans.first())
            }
        };
        let found = found.map(|plan| plan.id);
        match (found, word) {
            (Some(plan), _) => self.go_to_plan(plan),
            (None, Some(word)) if !plans.is_empty() => {
                let names: Vec<&str> = plans.iter().map(|plan| plan.name.as_str()).collect();
                let names = names.join(", ");
                let message = Message::new(
                    format!("There is no plan “{word}”. There are: {names}"),
                    format!("Einen Plan „{word}“ gibt es nicht. Es gibt: {names}"),
                );
                self.notices.add(Level::Error, message);
            }
            _ => self.notices.add(Level::Remark, NO_PLAN.into()),
        }
    }

    /// Draws the plan and turns into tasks what somebody does on it.
    pub(super) fn plan(
        &mut self,
        root: &mut egui::Ui,
        host: &mut dyn CommandHost,
        place: Rect,
        theme: &Theme,
    ) -> Vec<Task> {
        let (bar, place) = Board::beside_bar(place);
        let builder = UiBuilder::new().id_salt("plan").max_rect(place);
        let around = Around {
            theme,
            language: self.settings.language,
        };
        let mut tasks = Vec::new();
        if self.has_all_points() {
            tasks.extend(self.act(Act::End));
        }
        let run = self.running();
        let run = run.filter(|run| input::is_put_on_plan(run.command));
        self.board
            .begun((run.as_ref()).map(|run| (run.command, run.params.clone())));
        let is_text = |run: &Running| run.asked == Some("text");
        let run = run.filter(|run| run.wanted == Wanted::Point || is_text(run));
        let takes_points = run.as_ref().is_some_and(|run| !is_text(run));
        let asked = run.and_then(|run| {
            Some(Asked {
                command: run.command,
                name: run.asked?,
                params: run.params,
            })
        });
        let board = &mut self.board;
        board.ask(asked, &self.prompt.text);
        let mut acts = root.scope_builder(builder, |ui| {
            ui.set_clip_rect(place);
            board.show(ui, host, around)
        });
        let symbols = &self.snapshot.symbols;
        let builder = UiBuilder::new().id_salt("bar of a plan").max_rect(bar);
        let begun = root.scope_builder(builder, |ui| {
            ui.set_clip_rect(bar);
            board.bar(ui, symbols, around)
        });
        acts.inner.extend(begun.inner);
        let at = board.aimed_at().filter(|_| takes_points);
        self.prompt.pointer = at.map(DVec3::from_array);
        let acts = acts.inner.into_iter();
        tasks.extend(acts.flat_map(|act| self.act(act)));
        tasks
    }

    /// Whether a shape has as many points as it can have, clicked or typed.
    fn has_all_points(&self) -> bool {
        let Some(run) = self.running().filter(|run| run.command == "drawing.shape") else {
            return false;
        };
        let count = run.params.get("points").and_then(Value::as_array);
        let is_arc = run.params.get("form").and_then(Value::as_str) == Some("arc");
        count.map_or(0, Vec::len) >= if is_arc { 3 } else { 2 }
    }

    pub(super) fn act(&mut self, act: Act) -> Vec<Task> {
        match act {
            Act::Run(request) => vec![from(request, Source::Other)],
            Act::Begin(id) => {
                let spec = self.snapshot.spec(id).copied();
                spec.into_iter().flat_map(|spec| self.begin(spec)).collect()
            }
            Act::Say(message) => {
                self.last = Some(message);
                Vec::new()
            }
            Act::Point(point) => {
                let pick = Pick::Point(DVec3::from_array(point));
                let language = self.settings.language;
                let (_, request) = self.prompt.pick(pick, &self.snapshot, language);
                let task = request.map(|request| from(request, Source::Bar));
                task.into_iter().collect()
            }
            Act::End => {
                let language = self.settings.language;
                let request = self.prompt.finish(&self.snapshot, language);
                let task = request.map(|request| from(request, Source::Bar));
                task.into_iter().collect()
            }
            Act::Text(text) => {
                let request = self.prompt.take_text(&text, &self.snapshot);
                let task = request.map(|request| from(request, Source::Bar));
                task.into_iter().collect()
            }
            Act::Leave => {
                self.prompt.clear();
                Vec::new()
            }
            Act::Tool(word) => {
                self.strokes.started = None;
                let language = self.settings.language;
                let spec = input::find(&self.snapshot.specs, word, language).copied();
                let request = spec.and_then(|spec| {
                    let prompt = &mut self.prompt;
                    prompt.start_word(spec, word, &self.snapshot, language)
                });
                let task = request.map(|request| from(request, Source::Bar));
                task.into_iter().collect()
            }
            Act::Symbol(name) => {
                self.strokes.started = None;
                let spec = self.snapshot.spec("drawing.symbol_put").copied();
                let told = json!({ "name": name });
                let request = spec.and_then(|spec| {
                    let prompt = &mut self.prompt;
                    prompt.start_told(spec, &told, &self.snapshot)
                });
                let task = request.map(|request| from(request, Source::Bar));
                task.into_iter().collect()
            }
            Act::Parts(parts) => {
                self.board.go(None);
                self.choose_nothing();
                let done = Done::show(&parts, None, &self.snapshot);
                self.look_at = done.look_at;
                let requests = done.requests.into_iter();
                let tasks = requests.map(|request| from(request, Source::Other));
                tasks.collect()
            }
        }
    }

    pub(super) fn follow_tab(&mut self, clicked: view_tabs::Clicked) -> Vec<Task> {
        use view_tabs::Clicked;
        let (id, params) = match clicked {
            Clicked::Model => {
                let run = self.prompt.run.as_ref();
                if run.is_some_and(|run| input::is_put_on_plan(run.spec.id)) {
                    self.prompt.clear();
                }
                self.board.go(None);
                return Vec::new();
            }
            Clicked::Plan(plan) => {
                self.go_to_plan(plan);
                return Vec::new();
            }
            Clicked::Close(plan) => {
                self.sheet_tabs.remove(&plan);
                if self.board.open() == Some(plan) {
                    return self.follow_tab(Clicked::Model);
                }
                return Vec::new();
            }
            Clicked::NewPlan => return self.act(Act::Begin("drawing.new")),
            Clicked::Others(has_plans) => {
                self.show_list(if has_plans {
                    ListTab::Drawings
                } else {
                    ListTab::Views
                });
                return Vec::new();
            }
            Clicked::Rename(plan, name) => ("drawing.edit", json!({ PLAN_OF: plan, "name": name })),
            Clicked::Do(id, plan) => (id, json!({ PLAN_OF: plan })),
            Clicked::PrintSet(set) => ("drawing.print", json!({ "set": set.to_string() })),
            Clicked::View(name) => ("view.restore", json!({ "name": name })),
            Clicked::RenameView(name, to) => ("view.rename", json!({ "name": name, "to": to })),
            Clicked::DoView(id, name) => (id, json!({ "name": name })),
        };
        vec![from(Request { id, params }, Source::Other)]
    }

    /// The command for an arrow key that is let go, or before anything else happens.
    pub(super) fn steps_on_plan(&mut self, ctx: &Context) -> Vec<Task> {
        let is_held = ctx.input(|input| {
            let goes_on = |event: &egui::Event| match event {
                egui::Event::Key { key, pressed, .. } => !pressed || ARROWS.contains(key),
                egui::Event::PointerButton { .. } | egui::Event::Text(_) => false,
                _ => true,
            };
            ARROWS.iter().any(|key| input.key_down(*key)) && input.events.iter().all(goes_on)
        });
        let act = (!is_held).then(|| self.board.end_steps()).flatten();
        act.into_iter().flat_map(|act| self.act(act)).collect()
    }

    /// Ctrl+C and Ctrl+V on an open plan.
    pub(super) fn copy_on_plan(&mut self, ctx: &Context) -> Vec<Task> {
        let acts = self.board.copy_keys(ctx).into_iter();
        acts.flat_map(|act| self.act(act)).collect()
    }

    /// The keys that act on what is chosen on the plan: Esc, Del and the arrows, while nobody types.
    pub(super) fn plan_keys(&mut self, ctx: &Context, esc_is_free: bool) -> Vec<Task> {
        let mut tasks = Vec::new();
        let pressed = |key: Key, modifiers: Modifiers| {
            ctx.input_mut(|input| input.consume_key(modifiers, key))
        };
        if esc_is_free && self.board.has_something() && pressed(Key::Escape, Modifiers::NONE) {
            self.board.let_go();
        }
        if pressed(Key::Delete, Modifiers::NONE) {
            tasks.extend(self.delete_on_plan());
        }
        if self.board.chosen().is_empty() {
            return tasks;
        }
        let ways = [
            (Key::ArrowRight, vec2(1.0, 0.0)),
            (Key::ArrowLeft, vec2(-1.0, 0.0)),
            (Key::ArrowUp, vec2(0.0, 1.0)),
            (Key::ArrowDown, vec2(0.0, -1.0)),
        ];
        // One step for all presses of a frame, as a key that is held says many.
        for (is_long, modifiers) in [(true, Modifiers::SHIFT), (false, Modifiers::NONE)] {
            let mut way = Vec2::ZERO;
            for (key, step) in ways {
                let count = ctx.input_mut(|input| input.count_and_consume_key(modifiers, key));
                let count = u8::try_from(count).unwrap_or(u8::MAX);
                way += step * f32::from(count);
            }
            if way != Vec2::ZERO {
                let act = self.board.step(way, is_long);
                tasks.extend(act.into_iter().flat_map(|act| self.act(act)));
            }
        }
        tasks.extend(self.steps_on_plan(ctx));
        tasks
    }

    /// Ends putting something on a plan if its points were clicked on another one, or before the drawing changed: they
    /// would hang on what lies there now.
    fn end_old_points(&mut self) {
        let run = self.prompt.run.as_ref();
        let run = run.filter(|run| input::is_put_on_plan(run.spec.id) && run.has_places());
        let now = run.map(|_| (self.board.open(), self.snapshot.document.state));
        let before = std::mem::replace(&mut self.points_of, now);
        if before.is_some() && now.is_some() && before != now {
            self.prompt.clear();
            self.points_of = None;
            self.last = Some(POINTS_ENDED.into());
        }
    }

    /// Tells the command line what is there on the plan before it reads anything.
    pub(super) fn note_plan(&mut self) {
        self.end_old_points();
        self.snapshot.has_plan = self.board.open().is_some();
        let has_things = !self.board.chosen().is_empty();
        if self.snapshot.has_things == has_things {
            return;
        }
        self.snapshot.has_things = has_things;
        self.snapshot.on_plan.clear();
        for (id, counterpart) in COUNTERPARTS.iter().filter(|_| has_things) {
            if let Some(spec) = self.snapshot.spec(counterpart) {
                let message = Message::new(
                    format!("On the plan: “{}”", spec.word.en),
                    format!("Auf dem Plan: „{}“", spec.word.de),
                );
                self.snapshot.on_plan.insert(id, message);
            }
        }
    }

    /// Whether the job of a key is meant for the plan or for nothing while one is open. What works on the model never
    /// runs from there: nobody sees what is chosen in it. `is_certain` if the letters are not the beginning of a word.
    pub(super) fn is_dropped_on_plan(&mut self, id: &str, is_certain: bool) -> bool {
        if self.board.open().is_none() || stays_on_plan(id) && id != "edit.select" {
            return false;
        }
        if id == "view.fit" {
            self.board.show_all();
        } else if is_certain {
            let counterpart = self.snapshot.on_plan.get(id).cloned();
            self.last = Some(counterpart.unwrap_or_else(|| OF_MODEL.into()));
        }
        true
    }

    /// Whether a command is for things on a plan and nobody has chosen any.
    pub(super) fn lacks_things(&self, spec: &CommandSpec) -> bool {
        self.board.chosen().is_empty() && input::needs_things(spec)
    }

    /// Tells a command which plan is open and what is chosen on it, if nobody said so.
    pub(super) fn fill_in_plan(&self, spec: Option<&CommandSpec>, params: &mut Value) {
        let (Some(spec), Some(plan)) = (spec, self.board.open()) else {
            return;
        };
        let view = self.board.view_for(params);
        let is_closed = spec.id == "drawing.line" && self.board.is_closed(params);
        let Some(params) = params
            .as_object_mut()
            .filter(|_| input::is_of_plan(spec.id))
        else {
            return;
        };
        let takes = |name: &str| spec.params.iter().any(|param| param.name == name);
        let says_all = |name: &str| params.get(name) == Some(&Value::Bool(true));
        let is_named = |name: &str| params.get(name).is_some_and(|value| !value.is_null());
        // Of a command for several plans `all` means the plans, of the others everything on the plan.
        let names_plans =
            takes(SEVERAL) && (is_named(SEVERAL) || is_named("set") || says_all("all"));
        let names_things = is_named(THINGS) || says_all("all") || says_all("lost");
        let view = view.filter(|_| takes("view") && !is_named("view"));
        let names_chain = !takes("chain") || is_named("chain");
        // `drawing.edit` sets up the whole plan. Things are only meant when it is about bolts and screws and some are chosen.
        let is_about_chosen = spec.id != "drawing.edit"
            || is_named("fasteners")
                && self
                    .board
                    .chosen()
                    .iter()
                    .any(|key| key.contains("/fasten"));
        if takes(PLAN_OF) && !is_named(PLAN_OF) && !names_plans {
            params.insert(PLAN_OF.to_owned(), json!(plan));
        }
        match view {
            // Beside all views it was the sheet.
            Some("") if takes("on") && !params.contains_key("on") => {
                params.insert("on".to_owned(), json!("sheet"));
            }
            Some("") | None => {}
            Some(view) => {
                params.insert("view".to_owned(), json!(view));
            }
        }
        if is_closed && !params.contains_key("closed") {
            params.insert("closed".to_owned(), json!(true));
        }
        // What is chosen here has other keys on another plan, or the same ones for something else.
        let is_open = params.get(PLAN_OF).and_then(Value::as_u64) == Some(plan);
        if !is_open || self.board.chosen().is_empty() {
            return;
        }
        // The values and the places are those of a dimension, also if one of its numbers is chosen.
        let is_whole = matches!(
            spec.id,
            "drawing.set"
                | "drawing.remove"
                | CHAIN
                | "drawing.group"
                | COPY_THINGS
                | "drawing.order"
                | "drawing.symbol_save"
        );
        let chosen = if is_whole {
            self.board.meant()
        } else {
            self.board.chosen().to_vec()
        };
        if let ([chain], false) = (chosen.as_slice(), names_chain) {
            params.insert("chain".to_owned(), json!(chain));
        }
        if takes(THINGS) && !names_things && is_about_chosen {
            params.insert(THINGS.to_owned(), json!(chosen));
        }
        if is_open {
            self.board.fill_in_view(spec.id, params);
        }
    }

    /// Of what a new plan is made, if that is chosen in the model and nobody sees it.
    pub(super) fn taken_for_plan(&self, id: &str, params: &Value) -> Option<Message> {
        self.board.open().filter(|_| id == "drawing.new")?;
        let is_said = ["elements", "all"].iter().any(|name| {
            let value = params.get(name);
            value.is_some_and(|value| !value.is_null() && value != &Value::Bool(false))
        });
        match self.snapshot.selection.len() {
            count if is_said || count == 0 => None,
            1 => Some(Message::new(
                "Plan of the one part that is chosen in the model.",
                "Plan aus dem einen Teil, das im Modell gewählt ist.",
            )),
            count => Some(Message::new(
                format!("Plan of the {count} parts that are chosen in the model."),
                format!("Plan aus {count} gewählten Teilen des Modells."),
            )),
        }
    }

    /// What stands above the paper is not said once more in the corner, where it would stay after it was mended.
    pub(super) fn drop_what_the_plan_says(
        &self,
        host: &mut dyn CommandHost,
        request: &Request,
        outcome: &mut Outcome,
    ) {
        if !input::is_of_plan(request.id) {
            return;
        }
        let made = outcome.value.get(PLAN_OF).and_then(Value::as_u64);
        let plan = made.or(self.board.open());
        let sheet = plan.and_then(|plan| host.drawing_sheet(plan)?.sheet);
        let Some(sheet) = sheet.filter(|_| self.board.open().is_some() || made.is_some()) else {
            return;
        };
        outcome.notes.retain(|note| !sheet.notices.contains(note));
    }

    pub(super) fn mouse_on_plan(&self) -> Option<Message> {
        let own = self.board.tool_hint().or_else(|| self.board.hint());
        self.board.open().map(|_| own.unwrap_or(MOUSE).into())
    }
}
