//! How a command begins: by its name, a key or a preset, and what it is given at the start.

use std::f64::consts::FRAC_PI_2;

use frato_command::{CommandGroup, CommandSpec, Fallback, Language, Message, ParamKind, ParamSpec};
use serde_json::{Value, json};

use super::run::{Answer, Asks, KeyLine, Part, Places, Question, Request, Run, extend, follow_up};
use super::{Cursor, FROM, Prompt, TO};
use crate::defaults;
use crate::drawing::CHOOSE_FIRST;
use crate::input;
use crate::keys::Job;
use crate::lists::{BOARDS, CUTTING};
use crate::snapshot::{PlanCommand, Snapshot, Target};
use crate::texts;

const INSERT: &str = "file.insert";

fn command_target(
    spec: &CommandSpec,
    slots: &[input::Slot],
    given: &[input::Given],
    text: &str,
) -> Target {
    // A joint given by its pair, or a construction by number, does not take
    // the alternative route through the selected parts.
    let alternative = input::way_of(spec, "elements") == Some(1);
    let mut target = Target::Omitted;
    for value in given {
        let Some(slot) = slots.get(value.index).filter(|slot| !slot.inner) else {
            continue;
        };
        let param = &slot.param;
        if matches!(param.kind, ParamKind::Element | ParamKind::Elements) {
            let text = text.get(value.at.clone()).unwrap_or_default().trim();
            if input::names_all(text) {
                return Target::All;
            }
            if input::is_selection(text) {
                return Target::Selection;
            }
        }
        let placed = spec.group == CommandGroup::Create
            && matches!(param.kind, ParamKind::Point | ParamKind::Points);
        if input::follows_selection(param)
            || input::number_of(spec) == Some(param)
            || placed
            || alternative && input::way_of(spec, param.name) == Some(0)
            || spec.id == "joint.delete" && matches!(param.name, "joint" | "joints")
        {
            target = Target::Named;
        }
    }
    target
}

impl Prompt {
    pub fn start(&mut self, spec: CommandSpec, snapshot: &Snapshot) -> Option<Request> {
        self.start_with(spec, None, snapshot)
    }

    pub(super) fn start_with(
        &mut self,
        spec: CommandSpec,
        asks: Option<Asks>,
        snapshot: &Snapshot,
    ) -> Option<Request> {
        self.clear();
        let way = input::usual_way(&spec, snapshot.selection.len());
        self.begin(spec, (Vec::new(), Vec::new()), (way, asks), snapshot)
    }

    /// Lets parts hang at the cursor: a command that places them, with all it has been told but the place.
    pub fn hold(&mut self, spec: CommandSpec, told: &Value, snapshot: &Snapshot) {
        // It asks for the place, so nothing is handed out.
        self.start_told(spec, told, snapshot);
        if let Some(run) = &mut self.run {
            run.is_held = true;
        }
    }

    /// Starts a command that was told these values already.
    pub fn start_told(
        &mut self,
        spec: CommandSpec,
        told: &Value,
        snapshot: &Snapshot,
    ) -> Option<Request> {
        self.start_told_with(spec, told, Asks::Needed, snapshot)
    }

    pub(super) fn start_told_with(
        &mut self,
        spec: CommandSpec,
        told: &Value,
        asks: Asks,
        snapshot: &Snapshot,
    ) -> Option<Request> {
        let told = told.as_object();
        let slots = spec.params.iter().map(|param| input::Slot {
            param: *param,
            inner: false,
        });
        let slots: Vec<input::Slot> = slots.collect();
        let given = slots.iter().enumerate().filter_map(|(index, slot)| {
            let value = told?.get(slot.param.name)?.clone();
            (slot.param.name != TO).then_some(input::Given {
                index,
                at: 0..0,
                value,
                by_word: None,
            })
        });
        let given: Vec<input::Given> = given.collect();
        self.clear();
        self.begin(spec, (slots, given), (0, Some(asks)), snapshot)
    }

    /// Whether a part of the catalogue is asked for.
    pub fn asks_for_part(&self) -> bool {
        let run = self.run.as_ref();
        run.is_some_and(|run| {
            input::is_catalog_part(&run.spec, run.current().map(|own| &own.param))
        })
    }

    /// Whether the command that was handed out places parts, and somebody pointed to the place rather than
    /// writing a whole line.
    pub fn goes_on_placing(&self) -> bool {
        let pending = self.pending.as_ref();
        pending.is_some_and(|run| input::places(run.spec.id) && run.line.is_none())
    }

    /// The line of a key as it is understood now, or what is wrong with it.
    pub fn read_key(
        &self,
        job: &Job,
        snapshot: &Snapshot,
        language: Language,
    ) -> Result<KeyLine, Message> {
        if job.values().is_empty() {
            return Ok(KeyLine::default());
        }
        let context = snapshot.context(language, self.last_point);
        let text = job.typed(&snapshot.specs, language).unwrap_or_default();
        let read = input::line_of_key(&snapshot.specs, text, &context);
        let (text, line) = read.map_err(|error| error.message)?;
        if line.spec.id != job.id() {
            return Err(texts::NO_MATCH.into());
        }
        Ok(KeyLine {
            text,
            slots: line.slots,
            given: line.given,
            way: line.way,
        })
    }

    /// Starts the command of a key with the values that the key says.
    pub fn start_by_key(
        &mut self,
        spec: CommandSpec,
        job: &Job,
        line: KeyLine,
        snapshot: &Snapshot,
    ) -> Option<Request> {
        let asks = if job.asks() {
            Some(Asks::All)
        } else {
            // A joint is made as usual, and another key asks for its values.
            (spec.group == CommandGroup::Joint).then_some(Asks::Needed)
        };
        if line.given.is_empty() {
            return self.start_with(spec, asks, snapshot);
        }
        self.clear();
        self.set_text(line.text, Cursor::End);
        let values = (line.slots, line.given);
        self.begin(spec, values, (line.way, asks), snapshot)
    }

    /// The same for a button: whatever ran before is over.
    pub fn start_word(
        &mut self,
        spec: CommandSpec,
        word: &str,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        self.clear();
        self.start_by(spec, word, snapshot, language)
    }

    /// A named beam in an empty drawing, a setting of the roof otherwise.
    pub(super) fn paired_ties(&mut self, snapshot: &Snapshot) -> Option<Request> {
        let spec = *snapshot.spec("roof.frame")?;
        let mut selected = snapshot.roofs.iter().filter(|roof| {
            roof.elements
                .iter()
                .any(|id| snapshot.selection.contains(id))
        });
        let roof = match snapshot.roofs.as_slice() {
            [one] => Some(one),
            _ => selected.next().filter(|_| selected.next().is_none()),
        };
        let mut slots = Vec::new();
        let mut given = Vec::new();
        for param in spec.params {
            let value = match param.name {
                "roof" => roof.map(|one| json!([one.number])),
                "tie" => Some(json!("pair")),
                _ => None,
            };
            if let Some(value) = value {
                given.push(input::Given {
                    index: slots.len(),
                    at: 0..0,
                    value,
                    by_word: None,
                });
                slots.push(input::Slot {
                    param: *param,
                    inner: false,
                });
            }
        }
        self.clear();
        let way = input::way_of(&spec, "roof").unwrap_or_default();
        self.begin(spec, (slots, given), (way, Some(Asks::All)), snapshot);
        if let Some(run) = &mut self.run {
            run.questions.retain(|q| {
                matches!(
                    q.param.name,
                    "roof"
                        | "tie"
                        | "every"
                        | "collar_height"
                        | "collar_width"
                        | "collar_depth"
                        | "setback"
                        | "bolts"
                        | "diameter"
                )
            });
            run.questions.sort_by_key(|q| match q.param.name {
                "roof" => 0,
                "tie" => 1,
                "collar_height" => 2,
                _ => 3,
            });
            run.at = run
                .questions
                .iter()
                .position(|q| run.is_open(q))
                .unwrap_or_default();
            run.told = run.asked();
        }
        None
    }

    /// Starts the command that is listed by this word.
    pub(super) fn start_by(
        &mut self,
        spec: CommandSpec,
        word: &str,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        if input::said(&spec, word).is_none() {
            let asked = input::asked_on_plan(spec.id, &self.text);
            return self.start_asking(spec, asked, snapshot);
        }
        self.set_text(word.to_owned(), Cursor::End);
        self.run_line(snapshot, language)
    }

    pub(crate) fn start_sheet_word(
        &mut self,
        spec: CommandSpec,
        word: &str,
        snapshot: &Snapshot,
    ) -> Option<Request> {
        self.start_asking(spec, input::asked_on_plan(spec.id, word), snapshot)
    }

    fn start_asking(
        &mut self,
        spec: CommandSpec,
        asked: Option<&str>,
        snapshot: &Snapshot,
    ) -> Option<Request> {
        let request = self.start(spec, snapshot);
        // The word was for one of the sheet settings; ask for it first.
        let run = self.run.as_ref().filter(|_| snapshot.has_plan);
        let index = run.zip(asked).and_then(|(run, name)| {
            run.questions
                .iter()
                .position(|question| question.param.name == name)
        });
        if let Some(index) = index {
            self.go_to(index);
        }
        request
    }

    /// `slots` and `given` are those of an [`input::Line`].
    pub(super) fn begin(
        &mut self,
        spec: CommandSpec,
        (slots, mut given): (Vec<input::Slot>, Vec<input::Given>),
        (way, asks): (usize, Option<Asks>),
        snapshot: &Snapshot,
    ) -> Option<Request> {
        self.is_typed = false;
        let is_given = |param: &ParamSpec| {
            let mut slots = given.iter().filter_map(|given| slots.get(given.index));
            slots.any(|slot| !slot.inner && slot.param.name == param.name)
        };
        let target = if snapshot.has_plan || snapshot.previewing {
            command_target(&spec, &slots, &given, &self.text)
        } else {
            Target::Omitted
        };
        if let Some(reason) = snapshot.preview_refusal(&spec, &target) {
            self.complain(reason);
            return None;
        }
        match snapshot.plan_command(&spec, target) {
            PlanCommand::Delete => {
                self.clear();
                return Some(Request {
                    id: crate::window::DELETE_ON_PLAN,
                    params: json!({}),
                });
            }
            PlanCommand::Ask(reason) => {
                self.complain(reason);
                return None;
            }
            PlanCommand::Run => {}
        }
        if let Some(reason) = snapshot.unavailable_for(&spec) {
            self.complain(reason.clone());
            return None;
        }
        let mut things = spec
            .params
            .iter()
            .filter(|param| param.name == input::THINGS);
        // Before anybody is asked for the other values.
        if input::needs_things(&spec) && !snapshot.has_things && !things.any(is_given) {
            self.complain(CHOOSE_FIRST.into());
            return None;
        }
        // Without a wall a roof or a floor can only stand on corners.
        let names_walls = |given: &input::Given| {
            let slot = slots.get(given.index);
            slot.is_some_and(|slot| slot.param.kind == ParamKind::Elements)
        };
        let has_walls = !snapshot.walls.is_empty() || given.iter().any(names_walls);
        let on_corners = input::stands_on_walls(&spec) && !has_walls;
        let way = if on_corners { 0 } else { way };
        let kind = input::kind_of(&spec).filter(|_| input::needs_no_choice(&spec));
        let is_only = kind.is_some_and(|kind| snapshot.count_of(kind) == 1);
        let params = spec.params.iter().filter(|param| {
            let is_idle = input::is_preset(param) && !snapshot.has_presets(spec.id)
                || is_only && input::way_of(&spec, param.name).is_some();
            // Some values are told and never asked, as that changes are to be thrown away.
            let is_told = is_given(param);
            is_told
                || input::is_only_typed(&spec, param.name)
                || input::is_asked(&spec, param) && !is_idle
        });
        let mut questions: Vec<Question> = params
            .map(|param| Question {
                param: *param,
                answer: None,
                offer: self.offer(&spec, param, snapshot),
                part: Part::Command,
                way: input::way_of(&spec, param.name),
                or_all: input::takes_all(&spec) && input::follows_selection(param),
                can_be_left_out: input::can_be_left_out(&spec, param),
            })
            .collect();
        // `tür` alone is no more than the command, and its other values are asked for. `fenster alle` says enough.
        let says_all = |given: &input::Given| {
            let slot = slots.get(given.index);
            slot.is_some_and(|slot| matches!(slot.param.name, "all" | "all_doors"))
        };
        let with_values = given
            .iter()
            .any(|given| given.by_word.is_none() || says_all(given));
        let repeats = matches!(asks, Some(Asks::Repeat));
        let variant = given.iter().find_map(|given| {
            given.by_word?;
            let slot = slots.get(given.index)?;
            let typed = self.text.get(given.at.clone())?;
            let (word, (name, _)) = input::variant(&spec, typed)?;
            // `fenster alle` chooses targets now; Enter must not choose them again.
            (slot.param.name == name && !says_all(given)).then_some((word, name))
        });
        let from_line = !given.is_empty();
        let mut places = Vec::new();
        self.answer_given(&mut questions, &slots, &mut given, &mut places);
        for question in &mut questions {
            let selection_answers = input::follows_selection(&question.param)
                && question.answer.is_none()
                && !snapshot.selection.is_empty()
                && !(repeats && input::takes_all(&spec));
            if selection_answers {
                question.answer = Some(Answer {
                    text: String::new(),
                    value: None,
                    implicit: true,
                    by_word: false,
                });
            }
        }
        let mut run = Run {
            spec,
            variant,
            repeats,
            questions,
            at: 0,
            way,
            anchor: None,
            length: None,
            points: Vec::new(),
            line: None,
            told: 0,
            back_steps: 0,
            is_held: false,
            lacks_end: false,
            guest_at: None,
            took_side: false,
            took_edge: false,
        };
        self.settle(&mut run, snapshot);
        extend(&mut run, snapshot);
        // Timbers that a joint takes in say enough as well.
        let has_inner =
            !given.is_empty() || run.spec.id == input::JOINT_EDIT && run.said("add").is_some();
        let inner = given.iter().filter_map(|given| slots.get(given.index));
        let is_silent = |param| input::is_preset(param) || input::is_tie(param);
        for slot in inner.filter(|slot| slot.inner && is_silent(&slot.param)) {
            // Without a preset or a reference nobody is asked for one. The session says why there is none.
            if !run
                .questions
                .iter()
                .any(|q| q.param.name == slot.param.name)
            {
                run.questions
                    .push(follow_up(Part::Joint, &slot.param, None));
            }
        }
        self.answer_given(&mut run.questions, &slots, &mut given, &mut places);
        let repeat_at = if repeats && run.is_ready() {
            // An empty Enter never means the old target, or all parts by default.
            let open = |question: &Question| run.is_open(question);
            let number = input::number_of(&spec).map(|param| param.name);
            let target = |question: &Question| {
                open(question)
                    && (Some(question.param.name) == number
                        || matches!(
                            question.param.kind,
                            ParamKind::Element | ParamKind::Elements | ParamKind::Joint
                        ))
            };
            let questions = &run.questions;
            let first = questions
                .iter()
                .position(target)
                .or_else(|| questions.iter().position(open))?;
            let question = run.questions.get_mut(first)?;
            question.or_all = false;
            question.offer = None;
            if question.param.kind != ParamKind::Elements {
                question.param.fallback = Fallback::Required;
            }
            Some(first)
        } else {
            None
        };
        let open = |question: &Question| run.is_open(question);
        let must_ask = |question: &Question| {
            let is_inner = question.part != Part::Command && !has_inner;
            open(question) && (run.needs(question) || is_inner)
        };
        // A named setting applies like an explicitly typed value. Only a bare sheet command opens its dialog.
        let sets_sheet = from_line && crate::sheets::Tab::of(spec.id).is_some();
        let asks = asks.unwrap_or(if with_values || sets_sheet || input::runs_at_once(&spec) {
            Asks::Needed
        } else {
            Asks::All
        });
        let asks = match asks {
            Asks::Needed => run.questions.iter().any(must_ask),
            Asks::All | Asks::Repeat => run.questions.iter().any(open),
        };
        // What hangs at the cursor has to be known before anybody says where it goes.
        let asks_for_file = spec.id == INSERT && run.said("path").is_none();
        let asks = asks && !asks_for_file;
        if !asks {
            // What is left out on a line is taken from the strip that shows it.
            let left_out: Vec<bool> = run.questions.iter().map(open).collect();
            for (question, left_out) in run.questions.iter_mut().zip(left_out) {
                if left_out && defaults::cover(&spec, &question.param) {
                    let value = self.defaults.get(question.param.name);
                    question.answer = value.map(|value| Answer::accepted(Some(value)));
                }
            }
            run.line = from_line.then(|| (self.text.clone(), places));
            return Some(self.hand_out(run, snapshot));
        }
        let first = repeat_at.or_else(|| run.questions.iter().position(open));
        run.at = first.unwrap_or_default();
        run.told = run.asked();
        self.set_text(String::new(), Cursor::End);
        self.run = Some(run);
        None
    }

    /// Puts the values of a line to their questions, and keeps those that have none yet.
    fn answer_given(
        &self,
        questions: &mut [Question],
        slots: &[input::Slot],
        given: &mut Vec<input::Given>,
        places: &mut Places,
    ) {
        given.retain(|value| {
            let Some(slot) = slots.get(value.index) else {
                return false;
            };
            let fits = |question: &Question| {
                let is_inner = matches!(question.part, Part::Joint | Part::Preset);
                question.param.name == slot.param.name && is_inner == slot.inner
            };
            let Some(index) = questions.iter().position(fits) else {
                return true;
            };
            if let Some(question) = questions.get_mut(index) {
                let typed = self.text.get(value.at.clone()).unwrap_or_default();
                let text = value.by_word.unwrap_or(typed);
                let mut answer = Answer::typed(text, value.value.clone());
                answer.by_word = value.by_word.is_some();
                question.answer = Some(answer);
                places.push((index, value.at.clone()));
            }
            false
        });
    }

    pub(super) fn offer_again(
        &mut self,
        snapshot: &Snapshot,
        depends: impl Fn(&CommandSpec, &ParamSpec) -> bool,
    ) {
        let Some(mut run) = self.run.take() else {
            return;
        };
        for question in &mut run.questions {
            if depends(&run.spec, &question.param) {
                question.offer = self.offer(&run.spec, &question.param, snapshot);
            }
        }
        self.run = Some(run);
    }

    /// What Enter accepts: the value used last, the default, or the selected element.
    pub fn offer(
        &self,
        spec: &CommandSpec,
        param: &ParamSpec,
        snapshot: &Snapshot,
    ) -> Option<Value> {
        if matches!(param.kind, ParamKind::Element | ParamKind::Elements) {
            // What is selected can only be meant for the first question about elements.
            let asks = |param: &&ParamSpec| {
                matches!(param.kind, ParamKind::Element | ParamKind::Elements)
                    && !input::follows_selection(param)
                    && !input::is_extra(param)
            };
            let first = spec.params.iter().find(asks);
            return match snapshot.selection.as_slice() {
                _ if first.map(|first| first.name) != Some(param.name) => None,
                [only] if param.kind == ParamKind::Element => Some(json!(only)),
                [_, ..] if param.kind == ParamKind::Elements => Some(json!(snapshot.selection)),
                _ => None,
            };
        }
        // The one that is shown; which one comes next nobody can know.
        if input::is_saved_view(spec, Some(param)) {
            let shown = snapshot.view_here.to_lowercase();
            let mut views = snapshot.views.iter();
            let view = views.find(|view| view.name.to_lowercase() == shown)?;
            return (spec.id != "view.restore").then(|| json!(view.name));
        }
        if input::turns_by_quarters(spec)
            && param.kind == ParamKind::Angle
            && param.fallback == Fallback::Optional
        {
            return Some(json!(FRAC_PI_2));
        }
        if input::is_start(spec, param) {
            return self.starts_from(spec, param, &snapshot.selection, snapshot);
        }
        // All parts of a wall at once get no other length, but the wall can go along.
        if input::is_side_usual(spec, param) && snapshot.has_whole_selected() {
            return Some(json!("side"));
        }
        if spec.id == input::WALL_CREATE
            && let Some(group) = snapshot.chosen_group()
        {
            match param.name {
                "details" => return Some(json!(group.name.de)),
                // The group knows better which of its two build-ups this wall gets.
                "build_up" if group.layers.is_some() => return None,
                _ => {}
            }
        }
        // Whatever is offered would go before the layers of the settings.
        if (spec.id, param.name) == (input::WALL_CREATE, "build_up")
            && self.has_usual_layers(snapshot)
        {
            return None;
        }
        // These sizes are shown, but the session chooses them after explicit words and presets.
        let key = (spec.id, param.name);
        if matches!(spec.id, "joint.tenon" | "joint.brace" | "joint.pegs")
            && self.taken.contains_key(&key)
        {
            return None;
        }
        let used = if defaults::cover(spec, param) {
            self.defaults.get(param.name)
        } else {
            let usual = self.usual.get(&key);
            // The session knows what the settings say for the plans. Whatever is offered here would be taken for the word of
            // the user and go before it.
            let is_set = |own: &(&str, &str)| own.0 == spec.id;
            if matches!(spec.id, CUTTING | BOARDS) && self.usual.keys().any(is_set) {
                return None;
            }
            self.last_used.get(&key).or(usual).cloned()
        };
        if used.is_some() {
            return used;
        }
        // The settings go before the value that the command has of its own, and the session knows them.
        if self.taken.contains_key(&key) {
            return None;
        }
        match param.fallback {
            Fallback::Required | Fallback::Optional => None,
            Fallback::Number(value)
                if matches!(param.kind, ParamKind::Count | ParamKind::CountFromZero) =>
            {
                let context = input::Context::default();
                input::value(param.kind, &value.to_string(), &context).ok()
            }
            Fallback::Number(value) => Some(json!(value)),
            Fallback::Text(value) => Some(json!(value)),
            Fallback::Flag(value) => Some(json!(value)),
        }
    }

    /// Whether the settings say what a new wall is built up of, by themselves or with a group of details.
    fn has_usual_layers(&self, snapshot: &Snapshot) -> bool {
        let of = |name| self.taken.get(&(input::WALL_CREATE, name));
        let group = of("details").and_then(Value::as_str);
        let group = group.and_then(|name| snapshot.group_named(name));
        of("build_up").is_some() || group.is_some_and(|group| group.layers.is_some())
    }

    /// The active point if it lies on one of these elements: commands that work on them start there.
    pub(super) fn start_on(&self, elements: &[u64]) -> Option<Value> {
        let point = self.at_point.start_on(elements)?;
        Some(json!(point.to_array()))
    }

    /// The same for the first point of this command. A timber can always start at the origin,
    /// and so can a wall in an empty drawing.
    fn starts_from(
        &self,
        spec: &CommandSpec,
        param: &ParamSpec,
        elements: &[u64],
        snapshot: &Snapshot,
    ) -> Option<Value> {
        let starts_at_origin =
            input::draws_timber(spec) || input::draws_wall(spec) && snapshot.elements.is_empty();
        let origin = starts_at_origin.then(|| json!([0.0, 0.0, 0.0]));
        let start = self.start_on(elements).or(origin)?;
        Some(if param.kind == ParamKind::Points {
            json!([start])
        } else {
            start
        })
    }

    /// The part whose length, width and height are the directions `l`, `b` and `h`: the one at the active point, of
    /// several the one that was clicked, else the first one that is chosen.
    pub(super) fn part_of_axes(&self, run: &Run, snapshot: &Snapshot) -> Option<u64> {
        self.part_of_axes_among(&run.elements(snapshot))
    }

    /// The same if these parts are chosen.
    pub fn part_of_axes_among(&self, chosen: &[u64]) -> Option<u64> {
        let clicked = self.clicked.filter(|id| self.at_point.has(*id));
        let mut there = chosen.iter().copied().filter(|id| self.at_point.has(*id));
        clicked
            .filter(|id| chosen.contains(id))
            .or_else(|| there.next())
            .or(clicked)
            .or_else(|| self.at_point.only())
            .or_else(|| chosen.first().copied())
    }

    /// The same for the open question, if that asks for a direction.
    pub fn part_for_direction(&self, snapshot: &Snapshot) -> Option<u64> {
        let run = self.run.as_ref()?;
        let asked = run.current()?;
        let is_asked = input::asks_direction(&run.spec, &asked.param);
        is_asked.then(|| self.part_of_axes(run, snapshot))?
    }

    /// Settles what follows from what is said. From the active point it takes what nobody has to be asked for then:
    /// which end of a timber is meant, and where a way along a direction starts.
    pub(super) fn settle(&self, run: &mut Run, snapshot: &Snapshot) {
        run.lacks_end = false;
        let mut ends = run.questions.iter_mut();
        if let Some(question) =
            ends.find(|question| input::asks_for_end(&run.spec, &question.param))
            && !question.is_asked()
        {
            question.answer = None;
        }
        // The plane decides the initial proposal. Before then there is no proposal to change.
        let along = run.said("along").is_some();
        let has_point = run.said("point").is_some();
        let has_plane = along && (has_point || run.said("distance").is_some())
            || has_point && run.said("normal").is_some();
        let mirrors =
            |question: &&mut Question| input::is_of_mirror(&run.spec, question.param.name);
        if let Some(question) = run.questions.iter_mut().find(mirrors) {
            question.offer = has_plane.then(|| json!(along));
        }
        let chosen = run.elements(snapshot);
        for question in &mut run.questions {
            if input::is_start(&run.spec, &question.param) {
                question.offer = if run.points.is_empty() {
                    self.starts_from(&run.spec, &question.param, &chosen, snapshot)
                } else {
                    None
                };
            }
            if input::offers_end(&run.spec, &question.param) {
                let is_there = self.at_point.on_one_of(&chosen).is_some();
                let end = is_there.then(|| self.at_point.agreed(&chosen)).flatten();
                question.offer = end.map(|end| json!(end.key()));
            }
        }
        if input::wants_start(&run.spec, |name| run.said(name))
            && let Some(start) = self.start_on(&chosen)
        {
            run.put(FROM, Some(Answer::accepted(Some(start))));
        }
        if self.active_point.is_none() || !run.wants_near() {
            return;
        }
        let is_there = self.at_point.on_one_of(&chosen).is_some();
        if !input::has_no_usual_end(&run.spec) {
            run.lacks_end = !is_there;
        } else if is_there {
            // Without a value each of the timbers has another end that is nearer.
            let end = self.at_point.agreed(&chosen);
            let answer = Answer {
                implicit: true,
                ..Answer::accepted(end.map(|end| json!(end.key())))
            };
            run.put(input::END, Some(answer));
        }
    }
}
