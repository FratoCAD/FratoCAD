//! Running commands: at once or beside the window, and what is said about how they ended.

use std::path::PathBuf;
use std::rc::Rc;

use frato_command::{CommandError, CommandHost, CommandSpec, Language, Message, Outcome, Text};
use serde_json::{Map, Value, json};

use super::files::{Written, file_of, save};
use super::plan::{CHAIN, COPY_THINGS};
use super::{MATERIALS, Ui, around};
use crate::at_point::AtPoint;
use crate::carried::{ActivePoint, Carried, Trail};
use crate::clipboard::COPY as CLIP_COPY;
use crate::dialogs::{self};
use crate::drawing::CHOOSE_FIRST;
use crate::input;
use crate::inspector::Edit;
use crate::layout::{Content, WorkArea};
use crate::lessons::Told;
use crate::lists::{Done, ListTab};
use crate::notices::{Act, Level, Way};
use crate::palette::StartWord;
use crate::prompt::Request;
use crate::settings::SettingGroup;
use crate::snapshot::{self, PlanCommand, Snapshot};
use crate::theme::Shade;
use crate::{sheets, texts, window};

const OTHER_SHEETS: Text = Text::new(
    "The other sheets are in the lists (F4), tab “Views”, button “Plans”.",
    "Die anderen Blätter stehen in den Listen (F4), Reiter „Ansichten“, Knopf „Pläne“.",
);
const MIRROR: &str = "modify.mirror";
const MIRROR_AGAIN: &str = "window.mirror_again";

/// Who started a command and hears about its result.
#[derive(Debug)]
pub(super) enum Source {
    Bar,
    Inspector(Option<Box<Edit>>),
    /// The button of a message, which says what it does.
    Answer,
    Other,
}

#[derive(Debug)]
pub(super) struct Task {
    pub(super) request: Request,
    pub(super) source: Source,
    /// Asks for a file name even if the model has one.
    pub(super) new_name: bool,
}

/// What follows once the model is saved or given up.
#[derive(Debug)]
pub(super) enum Next {
    Run(Task),
    Close,
}

/// What the window waits for. Until then it takes no other command.
#[derive(Debug)]
pub(super) enum Waiting {
    /// Save the changes first?
    Decision(Next),
    /// A file name for the command.
    File(Task, Option<Next>),
    /// The solids of the drawing, which the command measures, and the revision that it was meant for.
    Solids(Task, u64),
}

/// The command that the session works out beside the window.
const CHECK: &str = "model.check";

/// A check that goes on while the window can be used. It keeps to the parts it was meant for.
pub(super) struct Beside {
    request: Request,
    /// All parts, also those that are drawn while it goes on.
    is_whole: bool,
    /// The state of the drawing whose parts it names.
    content: u64,
    drawing: u64,
    /// What was chosen when it began.
    selection: Vec<u64>,
}

impl Beside {
    fn new(request: Request, snapshot: &Snapshot) -> Self {
        let given = request.params.get("elements").and_then(Value::as_array);
        let count = given.map_or(snapshot.selection.len(), Vec::len);
        let is_whole = count == 0 || count == snapshot.elements.len();
        let is_named = given.is_some();
        let mut beside = Self {
            request,
            is_whole,
            content: snapshot.document.content,
            drawing: snapshot.document.drawing,
            selection: snapshot.selection.clone(),
        };
        if is_whole {
            beside.name_all(snapshot);
        } else if !is_named {
            beside.name(snapshot.selection.iter().copied());
        }
        beside
    }

    fn name(&mut self, elements: impl Iterator<Item = u64>) {
        if let Some(params) = self.request.params.as_object_mut() {
            params.insert("elements".to_owned(), elements.collect());
        }
    }

    fn name_all(&mut self, snapshot: &Snapshot) {
        self.name(snapshot.elements.iter().map(|element| element.id));
    }

    /// Goes along with a change of the drawing. False if nothing is left to check.
    fn follow(&mut self, snapshot: &Snapshot) -> bool {
        if self.drawing != snapshot.document.drawing {
            return false;
        }
        if self.content == snapshot.document.content {
            return true;
        }
        self.content = snapshot.document.content;
        if self.is_whole {
            self.name_all(snapshot);
        } else if let Some(given) = self.request.params.get_mut("elements") {
            let is_there =
                |id: &Value| id.as_u64().is_some_and(|id| snapshot.element(id).is_some());
            if let Some(given) = given.as_array_mut() {
                given.retain(is_there);
            }
        }
        let left = self
            .request
            .params
            .get("elements")
            .and_then(Value::as_array);
        left.is_some_and(|left| !left.is_empty())
    }
}

/// Whether a command measures solids of the whole drawing and would stand still until these are built.
fn measures(request: &Request) -> bool {
    request.id == "roof.join" && request.params.get("remove") != Some(&Value::Bool(true))
}

/// The name of the saved view that stands there on its own after this command. A supplement or just its camera is none.
fn shows_view<'a>(request: &Request, outcome: &'a Outcome) -> Option<&'a str> {
    let said = |name: &str| outcome.value.get(name).and_then(Value::as_str);
    let is_shown = match request.id {
        "view.restore" => said("mode") == Some("replace"),
        "view.save" => {
            let by = request.params.get("by");
            by.is_none_or(|by| by.is_null() || by == "hidden")
        }
        _ => false,
    };
    said("name").filter(|_| is_shown)
}

fn is_same_view(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Ui {
    /// Runs the command of a button, with the value that the word on it says: the one for the order list.
    pub(super) fn begin_button(&mut self, button: CommandSpec) -> Vec<Task> {
        let Some(spec) = self.snapshot.spec(button.id).copied() else {
            return Vec::new();
        };
        let language = self.settings.language;
        let word = button.word.get(language);
        let start = input::variant(&spec, word)
            .map_or(StartWord::Bare, |(word, _)| StartWord::Variant(word));
        self.begin_with(spec, start)
    }

    /// Somebody chose a command by button, key or palette.
    pub(super) fn begin(&mut self, spec: CommandSpec) -> Vec<Task> {
        self.begin_with(spec, StartWord::Bare)
    }

    pub(super) fn begin_with(&mut self, spec: CommandSpec, word: StartWord) -> Vec<Task> {
        self.strokes.started = None;
        if let Some(reason) = self
            .snapshot
            .preview_refusal(&spec, &snapshot::Target::Omitted)
        {
            self.prompt.complain(reason);
            return Vec::new();
        }
        if spec.id == super::energy::LIST {
            self.energy.open();
            return Vec::new();
        }
        if matches!(spec.id, "wall.opening" | "timberwall.opening")
            && self.board.open().is_none()
            && let Some((wall, opening)) = self.snapshot.timber_opening()
        {
            self.open_construction_form(crate::lists::ConstructionKey::TimberOpening(
                wall, opening,
            ));
            return Vec::new();
        }
        if self.lacks_things(&spec) {
            self.last = Some(CHOOSE_FIRST.into());
            return Vec::new();
        }
        if spec.id == CHAIN && self.board.open().is_some() {
            self.change_places(false);
            return Vec::new();
        }
        match self.plan_start(&spec) {
            PlanCommand::Delete if self.board.chosen().is_empty() => {
                self.prompt.complain(CHOOSE_FIRST.into());
                return Vec::new();
            }
            PlanCommand::Delete => return self.delete_on_plan(),
            PlanCommand::Ask(reason) => {
                self.prompt.complain(reason);
                return Vec::new();
            }
            PlanCommand::Run => {}
        }
        self.leave_plan_for(spec.id);
        let deleted = self.chosen.deleted_by(&spec);
        if !deleted.is_empty() {
            let tasks = deleted.into_iter();
            return tasks.map(|request| from(request, Source::Other)).collect();
        }
        if spec.id == window::JOIN_MODE {
            let request = Request {
                id: spec.id,
                params: serde_json::json!({"on": !self.snapshot.joins}),
            };
            return vec![from(request, Source::Other)];
        }
        if matches!(word, StartWord::Bare)
            && (self.goes_past_the_bar(&spec) || self.taken_over.contains(&spec.id))
        {
            if let Some(reason) = self.snapshot.blocked(&spec) {
                self.notices.add(Level::Remark, reason.clone());
                return Vec::new();
            }
            let request = Request {
                id: spec.id,
                params: Value::Object(Map::new()),
            };
            return vec![from(request, Source::Other)];
        }
        let request = word.start(
            spec,
            &mut self.prompt,
            &self.snapshot,
            self.settings.language,
        );
        let task = request.map(|request| from(request, Source::Bar));
        task.into_iter().collect()
    }

    pub(super) fn start(&mut self, host: &mut dyn CommandHost, mut task: Task) {
        if self.waiting.is_some() {
            return;
        }
        if task.request.id == window::DELETE_ON_PLAN {
            for task in self.delete_on_plan() {
                self.start(host, task);
            }
            return;
        }
        let spec = self.snapshot.spec(task.request.id).copied();
        if task.request.params.get(input::THINGS).is_none()
            && let Some(spec) = spec.filter(|spec| self.lacks_things(spec))
        {
            let error = CommandError::NotAvailable(CHOOSE_FIRST.into());
            self.refuse(error, Some(&spec), task.source);
            return;
        }
        self.leave_plan_for(task.request.id);
        let is_bare = task.request.params.as_object().is_some_and(Map::is_empty);
        if is_bare && self.taken_over.contains(&task.request.id) {
            self.done(&task);
            self.invoked.push((task.request.id, task.request.params));
            return;
        }
        match task.request.id {
            window::SAVE_AS => {
                self.done(&task);
                let path = task.request.params.get(window::PATH).cloned();
                task = save(true);
                if let (Some(path), Some(params)) = (path, task.request.params.as_object_mut()) {
                    params.insert(window::PATH.to_owned(), path);
                }
            }
            window::PALETTE => self.palette.open(),
            window::ATTRIBUTES => {
                if self.board.open().is_some() {
                    self.last = Some(Message::new(
                        "Switch to the model first.",
                        "Zuerst zum Modell wechseln.",
                    ));
                } else {
                    super::attributes::Panel::open(&mut self.attributes, &host.document());
                }
            }
            window::SHADE => {
                self.settings.shade = match self.settings.shade {
                    Shade::Dark => Shade::Light,
                    Shade::Light => Shade::Dark,
                };
                self.settings.keeps_shade = true;
            }
            window::LANGUAGE => {
                let named = task.request.params.get(window::NAMED);
                self.settings.language = match named.and_then(Value::as_str) {
                    Some("de") => Language::German,
                    Some("en") => Language::English,
                    _ => match self.settings.language {
                        Language::German => Language::English,
                        Language::English => Language::German,
                    },
                };
            }
            window::INSPECTOR => self.settings.layout.toggle(&Content::Inspector),
            window::LISTS => self.settings.layout.toggle(&Content::Lists),
            window::MESSAGES => self.show_list(ListTab::Messages),
            window::CATALOG => self.show_list(ListTab::Catalog),
            window::LIST => {
                let tab = task.request.params.get(window::TAB).cloned();
                if let Some(Ok(tab)) = tab.map(serde_json::from_value) {
                    self.show_list(tab);
                }
            }
            window::DRAWING => self.go_to_named_plan(&task.request.params),
            window::MODEL => self.board.go(None),
            window::LAYOUT => self.arranging = true,
            window::SETTINGS => self.dialog.open = Some(SettingGroup::General),
            window::KEYS => self.dialog.open = Some(SettingGroup::Keys),
            window::DROP_PLACES => {
                // Its message is the answer to the line.
                self.done(&task);
                self.change_places(true);
                return;
            }
            window::NEXT_AREA => self.goes_on = true,
            window::LESSONS if task.request.params.get(window::LESSON).is_none() => {
                self.lessons.is_choosing = true;
                self.dialog.open = None;
                self.done(&task);
                return;
            }
            window::ANSWER => {
                self.done(&task);
                match self.notices.answer() {
                    Some(act) => {
                        for task in self.follow(act) {
                            self.start(host, task);
                        }
                    }
                    None => self.last = Some(texts::NO_ANSWER.into()),
                }
                return;
            }
            id => {
                if let Some(area) = WorkArea::of_command(id) {
                    self.settings.work_area = area;
                }
            }
        }
        let discard = task.request.params.get(input::DISCARD);
        let is_agreed = discard.and_then(Value::as_bool) == Some(true);
        let replaces = matches!(
            task.request.id,
            "file.new" | "file.open" | window::EXAMPLE | window::LESSONS
        );
        if replaces && !is_agreed && host.document().modified {
            self.waiting = Some(Waiting::Decision(Next::Run(task)));
            return;
        }
        let id = task.request.id;
        if window::session_command(id) == id && self.own_commands.iter().any(|spec| spec.id == id) {
            let spec = self.snapshot.spec(id).copied();
            let path = spec
                .filter(|_| !id.starts_with("window."))
                .and_then(file_of);
            if let (Some(spec), Some(path)) = (spec, path)
                && task.request.params.get(path.name).is_none()
            {
                let request = self.file_request(host, &spec, &task.request.params);
                self.dialogs.ask(request);
                self.waiting = Some(Waiting::File(task, None));
                return;
            }
            if window::looks_from(id) {
                // Also if the view is that one already.
                self.lessons.tell(Told::Turned);
            }
            self.lessons.tell(Told::Ran(id));
            if !id.starts_with("window.") {
                self.place_file(&mut task.request);
                self.invoked.push((id, task.request.params.clone()));
            }
            self.done(&task);
            return;
        }
        let is_empty = task.request.params.as_object();
        let is_empty = is_empty.is_none_or(Map::is_empty);
        if let Some(tab) = sheets::Tab::of(id).filter(|_| is_empty) {
            self.sheets.open = Some(tab);
            self.done(&task);
            return;
        }
        self.run(host, task, None);
    }

    /// Does what the button of a message says.
    pub(super) fn follow(&mut self, act: Act) -> Vec<Task> {
        match act {
            Act::Run(request) => vec![from(request, Source::Answer)],
            Act::Type(line) => {
                self.prompt.clear();
                self.prompt.write(line);
                let request = self.prompt.submit(&self.snapshot, self.settings.language);
                let task = request.map(|request| from(request, Source::Bar));
                task.into_iter().collect()
            }
            Act::Show(parts) => {
                let done = Done::show(&parts, None, &self.snapshot);
                self.look_at = done.look_at;
                let requests = done.requests.into_iter();
                requests
                    .map(|request| from(request, Source::Other))
                    .collect()
            }
            Act::Read(number) => {
                self.lists.message_to_reveal = Some(number);
                self.show_list(ListTab::Messages);
                Vec::new()
            }
        }
    }

    /// A command that never reached the session is over.
    fn done(&mut self, task: &Task) {
        if matches!(task.source, Source::Bar) {
            self.prompt.succeeded(self.settings.language);
        }
    }

    /// Runs the command, or asks for the file name it needs. `next` follows only if it succeeds.
    pub(super) fn run(&mut self, host: &mut dyn CommandHost, mut task: Task, next: Option<Next>) {
        let mirror_again = task.request.id == MIRROR_AGAIN;
        if mirror_again {
            let document = host.document();
            let guard = &task.request.params;
            if guard.get("drawing").and_then(Value::as_u64) != Some(document.drawing)
                || guard.get("revision").and_then(Value::as_u64) != Some(document.revision)
                || !matches!(task.source, Source::Answer)
            {
                return;
            }
            let Some(params) = guard.get("mirror").cloned() else {
                return;
            };
            task.request = Request { id: MIRROR, params };
        }
        if matches!(task.request.id, window::EXAMPLE | window::LESSONS) {
            // The question about unsaved changes is answered; the caller does the rest.
            self.invoked
                .push((task.request.id, task.request.params.clone()));
            self.done(&task);
            return;
        }
        let is_placed = self.place_file(&mut task.request);
        let spec = self.snapshot.spec(task.request.id).copied();
        let path = spec.and_then(file_of);
        if let (Some(spec), Some(path)) = (spec, path) {
            let is_given = task.request.params.get(path.name).is_some();
            let is_known =
                task.request.id == "file.save" && !task.new_name && host.document().path.is_some();
            if !is_given && !is_known && !dialogs::answers_without_file(task.request.id) {
                self.dialogs
                    .ask(self.file_request(host, &spec, &task.request.params));
                self.waiting = Some(Waiting::File(task, next));
                return;
            }
        }
        if let Some(spec) = spec.filter(|spec| input::places(spec.id))
            && task.request.params.get("to").is_none()
        {
            self.prompt.hold(spec, &task.request.params, &self.snapshot);
            return;
        }
        if measures(&task.request) && !host.is_worked_out() {
            self.waiting = Some(Waiting::Solids(task, host.document().revision));
            return;
        }
        // Whoever types a line has said what they want, and hears the same in the answer.
        let is_agreed = match task.source {
            Source::Bar => self.prompt.is_typed(),
            Source::Answer => true,
            Source::Inspector(_) | Source::Other => false,
        };
        if !is_agreed && let Some(question) = host.question(task.request.id, &task.request.params) {
            let (label, request) = (texts::DO_IT, task.request.clone());
            let way = Way { label, request };
            self.notices.ask_before(question, way, &host.document());
            self.done(&task);
            return;
        }
        self.notices.went(task.request.id);
        if next.is_none() && self.goes_beside(host, &task) {
            self.done(&task);
            return;
        }
        let Task {
            request, source, ..
        } = task;
        let (id, mut params) = window::translated(request.id, request.params.clone());
        self.fill_in_plan(spec.as_ref(), &mut params);
        if id == "view.save"
            && !self.view.is_null()
            && let Some(params) = params.as_object_mut()
        {
            let mut scene = self.view.clone();
            if let Some(scene) = scene.as_object_mut().filter(|_| self.look.is_object()) {
                // A plan can show the saved view from there.
                scene.insert("look".to_owned(), self.look.clone());
            }
            params.insert("scene".to_owned(), scene);
        }
        if id == "view.restore" {
            self.snapshot.refresh(host, &self.own_commands);
            self.keep_chosen(&mut params);
        }
        if id == "sheet.view"
            && let (Some(params), Some(look)) = (params.as_object_mut(), self.look.as_object())
        {
            for (name, value) in look {
                params.entry(name).or_insert_with(|| value.clone());
            }
        }
        if id == CLIP_COPY
            && let Some(params) = params.as_object_mut()
            && !params.contains_key("base")
            && let Some(held) = {
                self.look_at_point(host);
                self.held.as_ref()
            }
        {
            let point = held.point.to_array();
            params.insert("base".to_owned(), serde_json::json!(point));
        }
        self.prompt.foams = false;
        host.speak(self.settings.language);
        let points = (self.clicked_at.take(), self.prompt.active_point());
        let clicked = self.prompt.clicked();
        self.snapshot.refresh(host, &self.own_commands);
        if id == "catalog.save"
            && let Some(map) = params.as_object_mut()
            && !map.contains_key("base")
        {
            let explicit = map.get("elements").and_then(Value::as_array);
            let ids = explicit.into_iter().flatten().filter_map(Value::as_u64);
            let chosen = explicit.is_none().then(|| host.chosen());
            let chosen = chosen.into_iter().flatten();
            let mut bars = ids.chain(chosen).filter(|id| {
                self.snapshot
                    .element(*id)
                    .is_some_and(|own| own.kind.is_bar())
            });
            let base = bars
                .find_map(|id| host.place(id))
                .map(|place| place.start)
                .or_else(|| {
                    self.look_at_point(host);
                    self.held.as_ref().map(|held| held.point.to_array())
                });
            if let Some(base) = base {
                map.insert("base".to_owned(), json!(base));
            }
        }
        let mirror = params.as_object().filter(|_| id == MIRROR).map(|map| {
            let mut retry = map.clone();
            retry
                .entry("elements")
                .or_insert_with(|| json!(self.snapshot.selection));
            retry
        });
        let carried = (!mirror_again)
            .then(|| Carried::before((id, &params), points, clicked, &self.snapshot, host))
            .flatten();
        let before = host.document().state;
        let taken = self.taken_for_plan(id, &params);
        let written = spec.and_then(|spec| Written::before(&request, &spec));
        let result = if mirror_again {
            host.execute("edit.undo", &json!({})).and_then(|_| {
                let result = host.execute(id, &params);
                if result.is_err() {
                    // A change of mind must not leave the original mirror undone if the other way fails.
                    host.execute("edit.redo", &json!({}))?;
                }
                result
            })
        } else {
            host.execute(id, &params)
        };
        let document = host.document();
        (self.notices).ran(&request, before, &document, result.is_ok());
        self.snapshot.expire_after_command(host);
        self.sheets.expire();
        match result {
            Ok(mut outcome) => {
                self.sheets.answer(None);
                self.lessons.tell(Told::Ran(id));
                outcome.notes.splice(0..0, taken);
                self.drop_what_the_plan_says(host, &request, &mut outcome);
                // The title of the window names the file of the drawing.
                if is_placed || id != "file.save" {
                    outcome.notes.extend(written.and_then(|own| own.said()));
                }
                if id == "detail.sample" {
                    // It stands beside everything, and somebody wants to draw on it.
                    self.look_at = around(host, &outcome.created);
                }
                if id == CLIP_COPY {
                    self.copied = host.clipboard();
                }
                self.report(&request, spec.as_ref(), &outcome);
                if let Some(retry) = mirror.filter(|_| before != document.state) {
                    self.report_mirror(retry, &outcome, &document);
                }
                if shows_view(&request, &outcome).is_some() {
                    self.snapshot.refresh(host, &self.own_commands);
                    self.view_left = Some(self.snapshot.visible_parts());
                }
                if input::is_put_on_plan(id) || id == COPY_THINGS {
                    self.board.choose_made(&outcome.value);
                }
                if let Some(carried) = carried {
                    self.snapshot.refresh(host, &self.own_commands);
                    let goal = carried.after(&outcome.value, &mut self.trail, &self.snapshot, host);
                    self.take_along(goal);
                } else if mirror_again && points.1.is_some() {
                    // The button undid and replaced a reflection, so the old corner can now lie in air.
                    self.take_along(Some(ActivePoint::Gone));
                }
                if matches!(source, Source::Bar) {
                    let goes_on = self.prompt.goes_on_placing();
                    self.prompt.succeeded(self.settings.language);
                    if let Some(spec) = spec.filter(|_| goes_on) {
                        self.snapshot.refresh(host, &self.own_commands);
                        self.prompt.hold(spec, &params, &self.snapshot);
                    }
                }
                match next {
                    Some(Next::Run(task)) => self.run(host, task, None),
                    Some(Next::Close) => self.closing = true,
                    None => {}
                }
            }
            Err(error) => {
                if id == "file.open" {
                    self.lessons.file_failed(&mut self.settings.lessons);
                }
                self.lists.timberwall_refused(id);
                self.lessons.refused(id, &params);
                if input::is_of_plan(request.id) {
                    self.board.put_down();
                }
                self.refuse(error, spec.as_ref(), source);
            }
        }
    }

    fn report_mirror(
        &mut self,
        mut other: Map<String, Value>,
        outcome: &Outcome,
        document: &frato_command::DocumentState,
    ) {
        let Some(count) = outcome
            .value
            .get("elements")
            .and_then(Value::as_array)
            .map(Vec::len)
        else {
            return;
        };
        let copy = other
            .get("copy")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| other.contains_key("along"));
        let (en, de, label) = if copy {
            (
                "mirrored; the originals stay",
                "gespiegelt, die Originale bleiben",
                Text::new("Remove originals", "Originale entfernen"),
            )
        } else {
            (
                "mirrored; the originals are replaced",
                "gespiegelt, die Originale werden ersetzt",
                Text::new("Keep originals", "Originale behalten"),
            )
        };
        let message = Message::new(format!("{count} {en}"), format!("{count} {de}"));
        other.insert("copy".to_owned(), json!(!copy));
        let request = Request {
            id: MIRROR_AGAIN,
            params: json!({"drawing": document.drawing, "revision": document.revision, "mirror": other}),
        };
        self.last = Some(message.clone());
        self.notices
            .ask_before(message, Way { label, request }, document);
    }

    /// Lets the session work beside the window on a check that would hold it up. False if there is nothing
    /// to wait for.
    fn goes_beside(&mut self, host: &mut dyn CommandHost, task: &Task) -> bool {
        if task.request.id != CHECK {
            return false;
        }
        self.snapshot.refresh(host, &self.own_commands);
        let beside = Beside::new(task.request.clone(), &self.snapshot);
        // A new check takes the place of the one before.
        self.beside = (host.prepare(CHECK, &beside.request.params)).then_some(beside);
        self.lists.findings.is_running = self.beside.is_some();
        if self.beside.is_some() {
            self.show_list(ListTab::Findings);
        }
        self.beside.is_some()
    }

    /// Ends the check beside the window.
    pub(super) fn stop_check(&mut self, host: &mut dyn CommandHost) {
        if self.beside.take().is_some() {
            host.stop_preparing();
            self.lists.findings.stop();
        }
    }

    /// Shows what the check beside the window has found, once it is through with the drawing as it is.
    pub(super) fn look_beside(&mut self, host: &mut dyn CommandHost) {
        let Some(mut beside) = self.beside.take() else {
            return;
        };
        self.snapshot.refresh(host, &self.own_commands);
        let is_wanted = beside.follow(&self.snapshot);
        if is_wanted && host.prepare(CHECK, &beside.request.params) {
            self.beside = Some(beside);
            return;
        }
        self.lists.findings.is_running = false;
        if !is_wanted {
            host.stop_preparing();
            return;
        }
        let mut request = beside.request;
        let is_at_work = self.prompt.run.is_some() || self.activity.is_some();
        if is_at_work || self.snapshot.selection != beside.selection {
            // The choice belongs to what the user does by now.
            if let Some(params) = request.params.as_object_mut() {
                params.remove("select");
            }
        }
        let is_in_front = self.settings.list_tab == ListTab::Findings
            && self.settings.layout.is_visible(&Content::Lists);
        let spec = self.snapshot.spec(CHECK).copied();
        let result = host.execute(CHECK, &request.params);
        self.snapshot.expire_after_command(host);
        self.sheets.expire();
        if result.is_ok() {
            self.lessons.tell(Told::Ran(CHECK));
        }
        match result {
            // The user has turned to something else, so the list only waits there.
            Ok(outcome) if !is_in_front && self.lists.findings.take(&request, &outcome) => {}
            Ok(outcome) => self.report(&request, spec.as_ref(), &outcome),
            Err(error) => self.refuse(error, spec.as_ref(), Source::Other),
        }
    }

    /// Where a command took the active point. None if it stays.
    pub(super) fn take_along(&mut self, active: Option<ActivePoint>) {
        let point = match active {
            Some(ActivePoint::At(_, point)) => Some(point),
            Some(ActivePoint::Gone) => None,
            None => return,
        };
        self.set_active_point(point);
        self.carried = active;
    }

    /// Finds the elements that lie at the active point, once for each point and each state of the drawing.
    pub(super) fn look_at_point(&mut self, host: &dyn CommandHost) {
        let point = self.prompt.active_point();
        let now = (point, self.snapshot.generation);
        if self.looked_at == Some(now) {
            return;
        }
        let is_same_point = self.looked_at.is_some_and(|(before, _)| before == point);
        let before = is_same_point.then(|| self.prompt.at_point());
        let at_point = point.map(|point| AtPoint::of(point, before, &self.snapshot, host));
        self.prompt
            .set_at_point(at_point.unwrap_or_default(), &self.snapshot);
        let held = self.prompt.at_point().held(&self.snapshot.selection);
        self.held = held.map(Rc::new);
        self.looked_at = Some(now);
    }

    fn refuse(&mut self, error: CommandError, spec: Option<&CommandSpec>, source: Source) {
        let message = snapshot::reason(error.clone(), spec, &self.snapshot.specs);
        self.sheets.answer(Some(&message));
        match source {
            Source::Bar => {
                if self.prompt.refused(&error, message.clone()) {
                    return;
                }
            }
            Source::Inspector(Some(edit)) => {
                self.inspector.refused(*edit, message);
                return;
            }
            Source::Inspector(None) | Source::Answer | Source::Other => {}
        }
        // That there is nothing to do is no failure.
        let level = match error {
            CommandError::NotAvailable(_) => Level::Remark,
            _ => Level::Error,
        };
        self.notices.add(level, message);
    }

    /// Shows the remarks of a command: one message for all, but one each for warnings and for those that know the way on.
    fn tell(&mut self, notes: &[Message], details: &[Message]) {
        /// More would push each other off the screen.
        const MOST_WAYS: usize = 3;
        let is_warning = |note: &Message| note.is_warning;
        let (warnings, notes): (Vec<Message>, Vec<Message>) =
            notes.iter().cloned().partition(is_warning);
        let has_way = |note: &Message| note.next.is_some();
        let split = |list: &[Message]| -> (Vec<Message>, Vec<Message>) {
            list.iter().cloned().partition(has_way)
        };
        let ((ways, notes), (other_ways, details)) = (split(&notes), split(details));
        let shown = notes.len().min(texts::SHORT_REMARKS);
        let omitted = notes.len() - shown;
        let remark = notes.get(..shown).and_then(texts::whole);
        let whole = texts::whole(&[notes, details].concat());
        match (remark, whole) {
            (Some(remark), Some(whole)) => {
                self.notices
                    .add_short(Level::Remark, remark, whole, omitted);
            }
            // The status line says that they are there.
            (None, Some(whole)) => {
                self.notices.keep(Level::Remark, &whole);
            }
            (_, None) => {}
        }
        let shown = ways.len().min(MOST_WAYS);
        let (shown, more) = ways.split_at(shown);
        for note in other_ways.iter().chain(more).rev() {
            self.notices.keep(Level::Remark, note);
        }
        // The last one is the newest and stands in front, and the first is the most important.
        for note in shown.iter().rev() {
            self.notices.add(Level::Remark, note.clone());
        }
        for warning in warnings.into_iter().rev() {
            self.notices.add(Level::Warning, warning);
        }
    }

    /// Whoever goes to another view by hand keeps in sight what they have chosen. Asked for once more, a view stands
    /// alone, unless something else was shown or hidden since.
    fn keep_chosen(&self, params: &mut Value) {
        let Some(params) = params.as_object_mut() else {
            return;
        };
        let said = |name: &str| params.get(name).and_then(Value::as_str);
        let is_alone = said("mode").is_none_or(|mode| mode == "replace");
        let is_here = said("name").is_some_and(|name| is_same_view(name, &self.snapshot.view_here));
        let is_as_left = || self.view_left.as_ref() == Some(&self.snapshot.visible_parts());
        let is_other = !(is_here && is_as_left());
        if is_alone && is_other && said("keep").is_none() && !self.snapshot.selection.is_empty() {
            params.insert("keep".to_owned(), "chosen".into());
        }
    }

    /// What was about the drawing before.
    fn forget_drawing(&mut self) {
        self.prompt.forget_repeat();
        self.beside = None;
        self.lists.findings.is_running = false;
        self.lists.findings.is_stopped = false;
        self.trail = Trail::default();
        self.snapshot.view_here.clear();
        self.view_left = None;
        self.told_kept = None;
        self.sheet_tabs.clear();
        self.lists.forget_plans();
    }

    /// The application puts a new drawing there by itself for the example and for a lesson. It has nothing of the one
    /// before, not the file that this one was made from either.
    pub(super) fn follow_drawing(&mut self) {
        let drawing = self.snapshot.document.drawing;
        let before = self.drawing.replace(drawing);
        if before.is_some_and(|before| before != drawing) {
            self.forget_drawing();
            self.snapshot.origin = None;
        }
    }

    /// Says what a command did: numbers in the status line, remarks in the corner.
    fn report(&mut self, request: &Request, spec: Option<&CommandSpec>, outcome: &Outcome) {
        let remark = texts::joined(&outcome.notes);
        if self.lists.findings.take(request, outcome) {
            // The answer is a list, and its summary stands above it.
            self.show_list(ListTab::Findings);
            return;
        }
        let is_new = matches!(request.id, "file.open" | "file.new");
        self.is_untouched |= is_new;
        self.opened |= is_new;
        if is_new {
            self.forget_drawing();
            // The new one is known here.
            self.drawing = None;
        }
        // The snapshot still shows what was there before the command.
        if is_new || (dialogs::brings_drawing(request.id) && self.snapshot.is_empty()) {
            let path = request.params.get("path").and_then(Value::as_str);
            self.snapshot.origin = path.map(PathBuf::from);
        }
        if request.id == MATERIALS {
            self.show_list(ListTab::Materials);
        }
        let mode = outcome.value.get("mode").and_then(Value::as_str);
        let view = shows_view(request, outcome);
        if let Some(name) = view {
            name.clone_into(&mut self.snapshot.view_here);
        }
        // Whatever is shown or hidden now, that chosen parts stayed visible was said about what was there before.
        if (view.is_some() || matches!(request.id, "edit.show" | "edit.delete"))
            && let Some(told) = self.told_kept.take()
        {
            self.notices.close(&told);
        }
        if request.id == "edit.show" {
            // Also where everything was visible before: somebody wanted to see something else than the view.
            self.view_left = None;
        }
        if request.id == "view.restore" && view.is_some() {
            self.told_kept = outcome.notes.first().cloned();
        }
        if request.id == "view.restore" {
            let scene = outcome.value.get("scene");
            let scene = scene.filter(|scene| !scene.is_null()).cloned();
            (self.restored, self.restored_camera) = if mode == Some("camera") {
                (None, scene)
            } else {
                (scene, None)
            };
        }
        let mut notes = outcome.notes.clone();
        if matches!(
            request.id,
            "drawing.new"
                | "drawing.ground_plan"
                | "drawing.keep"
                | "drawing.permit"
                | "drawing.copy"
        ) {
            // Of the plans of a set the first one is opened.
            let of_set = outcome.value.get("drawings").and_then(|all| all.get(0));
            let plan = outcome.value.get(input::PLAN_OF).or(of_set);
            if let Some(plan) = plan.and_then(Value::as_u64) {
                self.go_to_plan(plan);
            }
            let sheets = outcome.value.get("drawings").and_then(Value::as_array);
            let has_others = sheets.is_some_and(|all| all.len() > 1);
            if has_others {
                // Behind what was made, since only the first few are shown.
                notes.insert(notes.len().min(1), OTHER_SHEETS.into());
            }
        }
        let changes_model = !matches!(request.id, "edit.select" | "file.save")
            && [&outcome.created, &outcome.changed, &outcome.removed]
                .iter()
                .any(|list| !list.is_empty());
        self.lists.findings.is_old |= changes_model;
        if matches!(request.id, "edit.undo" | "edit.redo") && remark.is_some() {
            // What the step had said is not so any more.
            self.notices.take_back();
            // The remark is the result.
            self.last = remark;
            return;
        }
        self.tell(&notes, &outcome.details);
        // Selecting is not worth a line, it can be seen.
        if request.id == "edit.select" {
            return;
        }
        let Some(spec) = spec else { return };
        if request.id == "file.save" {
            self.last = Some(texts::SAVED.into());
            return;
        }
        let line = |language| {
            let label = spec.label.get(language);
            let effect = if request.id == "file.open" {
                texts::contents(&outcome.created, language)
            } else if request.id == "edit.select_like" {
                let count = outcome.changed.len();
                match language {
                    Language::English => format!("{count} added to the selection"),
                    Language::German => format!("{count} dazugewählt"),
                }
            } else {
                texts::effect(outcome, language)
            };
            if effect.is_empty() {
                label.to_owned()
            } else {
                format!("{label}: {effect}")
            }
        };
        self.last = Some(Message::new(
            line(Language::English),
            line(Language::German),
        ));
        // Everything else is meant for programs.
        let Value::String(answer) = &outcome.value else {
            return;
        };
        let line = |language| format!("{}: {answer}", spec.label.get(language));
        let answer = Message::new(line(Language::English), line(Language::German));
        self.notices.add(Level::Remark, answer);
    }
}

pub(super) fn from(request: Request, source: Source) -> Task {
    Task {
        request,
        source,
        new_name: false,
    }
}
