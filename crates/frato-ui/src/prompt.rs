//! What happens behind the command bar: finding a command, asking for its parameters one after the
//! other, going back, history. It knows nothing about drawing; the bar shows what stands here.

mod answering;
mod matching;
mod picking;
mod run;
mod starting;
mod timber;
mod turning;

use std::collections::HashMap;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, ParamKind,
    ParamSpec,
};
use frato_geom::DVec3;
use serde_json::Value;

use crate::at_point::AtPoint;
use crate::defaults::{self, NewElements};
use crate::input::{self, Axis};
use crate::snapshot::Snapshot;
use crate::{Hold, format};
use matching::{line_of, shorter};
use run::{Answer, Part, extend, forget_values, last_place, points_of};

pub(crate) use matching::search;
pub(crate) use run::{Question, Request, Run, Trouble};

/// Where the parts go that hang at the cursor.
const TO: &str = "to";
/// Where a way along a direction starts.
const FROM: &str = "from";
const HISTORY_LENGTH: usize = 200;

/// One entry of the list above the bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Suggestion {
    /// With the word it is listed by, see [`input::listed`].
    Command(CommandSpec, &'static str),
    Choice(Choice),
    /// By its place in [`Snapshot::presets`].
    Preset(usize),
    /// By its place in [`Snapshot::groups`].
    Group(usize),
    /// By the place of its group there and its own in that group.
    Detail(usize, usize),
    /// The name of a wall, a window and so on, by its place in [`Snapshot::named_units`].
    Unit(usize),
    /// By its place in [`Snapshot::parts`].
    Part(usize),
    /// By its place in [`Snapshot::views`].
    View(usize),
    /// A steel profile, by its place in [`Snapshot::steel_profiles`].
    Profile(usize),
    /// A value of the command, by the place of its question or in [`input::Line::slots`].
    Field(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cursor {
    End,
    /// Everything selected, so that typing replaces it.
    All,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Prompt {
    pub text: String,
    pub trouble: Option<Trouble>,
    pub run: Option<Run>,
    /// Which suggestion the arrow keys chose.
    highlight: Option<usize>,
    /// The bar lies at the top of the window, so its list opens downwards.
    pub list_below: bool,
    /// Where the text cursor belongs after the text was changed from here.
    pub cursor: Option<Cursor>,
    /// What was typed before Tab completed it, and which match Tab put in.
    completing: Option<(String, usize)>,
    /// The text is an earlier answer nobody has touched yet.
    restored: bool,
    history: Vec<String>,
    browsing: Option<usize>,
    draft: String,
    /// The list of all values is open, and the text is how the name of one begins. This is the text from
    /// before.
    listing: Option<String>,
    /// The command that waits, with its text, while the clicks belong to something else.
    aside: Option<(Run, String)>,
    /// The command that was handed out and has not been confirmed yet.
    pending: Option<Run>,
    last_command: Option<&'static str>,
    last_variant: Option<&'static str>,
    /// What its word said besides, such as the end of an arrow.
    last_told: Value,
    last_point: Option<DVec3>,
    /// Where the pointer is in the model.
    pub pointer: Option<DVec3>,
    /// What it has hold of there.
    pub hold: Hold,
    active_point: Option<DVec3>,
    /// What lies at the active point.
    at_point: AtPoint,
    /// The element that was clicked last.
    clicked: Option<u64>,
    last_used: HashMap<(&'static str, &'static str), Value>,
    /// What the caller's settings say, for a command and its parameter.
    usual: HashMap<(&'static str, &'static str), Value>,
    /// What a command takes by itself where nothing is said. It is only shown: whatever is offered would be taken for the
    /// word of the user and go before a preset or a group of details.
    taken: HashMap<(&'static str, &'static str), Value>,
    pub defaults: NewElements,
    /// The command that began last was typed, and not chosen with a button or a key.
    is_typed: bool,
    /// Somebody said it, see `answering::is_saying`, and no command has begun since.
    pub foams: bool,
}

impl Prompt {
    pub fn is_typed(&self) -> bool {
        self.is_typed
    }

    pub fn clear(&mut self) {
        self.run = None;
        self.pending = None;
        self.browsing = None;
        self.set_text(String::new(), Cursor::End);
    }

    pub(crate) fn cancel(&mut self) {
        self.close_list();
        self.clear();
    }

    /// Lets the open command wait until [`Prompt::take_up`].
    pub fn put_aside(&mut self) {
        self.close_list();
        if let Some(run) = self.run.take() {
            self.aside = Some((run, std::mem::take(&mut self.text)));
        }
        self.set_text(String::new(), Cursor::End);
    }

    /// Goes on with the command that waits, unless another one has begun.
    pub fn take_up(&mut self) {
        if let Some((run, text)) = self.aside.take()
            && self.run.is_none()
        {
            self.run = Some(run);
            self.set_text(text, Cursor::End);
        }
    }

    fn set_text(&mut self, text: String, cursor: Cursor) {
        self.text = text;
        self.cursor = Some(cursor);
        self.trouble = None;
        self.highlight = None;
        self.completing = None;
        self.restored = false;
        self.listing = None;
    }

    /// The person typed.
    pub fn edited(&mut self) {
        self.trouble = None;
        self.highlight = None;
        self.completing = None;
        self.restored = false;
        self.browsing = None;
        // Two of them can come in one frame.
        let quarters = self.text.chars().count();
        if quarters > 0 && self.text.chars().all(|own| own.eq_ignore_ascii_case(&'o')) {
            let turned = (0..quarters).filter(|_| self.turn_on()).count();
            if turned > 0 {
                return;
            }
        }
        // The letter of an axis once more releases it, and another one takes its place.
        let mut letters = self.text.trim().chars().map(Axis::of);
        if let (Some(Some(before)), Some(Some(axis)), None) =
            (letters.next(), letters.next(), letters.next())
            && (self.is_at_place() || self.asks_way())
        {
            let text = if axis == before { "" } else { axis.name() };
            self.set_text(text.to_lowercase(), Cursor::End);
        }
    }

    /// The command that Enter on an empty line starts again.
    pub fn repeatable<'a>(&self, snapshot: &'a Snapshot) -> Option<&'a CommandSpec> {
        let spec = snapshot.spec(self.last_command?)?;
        (!snapshot.has_plan || input::is_of_plan(spec.id)).then_some(spec)
    }

    pub fn repeat_word(&self, snapshot: &Snapshot, language: Language) -> Option<&'static str> {
        let spec = self.repeatable(snapshot)?;
        Some(self.last_variant.unwrap_or_else(|| spec.word.get(language)))
    }

    pub fn forget_repeat(&mut self) {
        self.last_command = None;
        self.last_variant = None;
        self.last_told = Value::Null;
    }

    pub(crate) fn complain(&mut self, message: Message) {
        self.trouble = Some(Trouble { at: None, message });
    }

    // The list of all values

    pub fn lists_fields(&self) -> bool {
        self.listing.is_some()
    }

    /// The line as far as it can be read; its last word may still grow, unless the list is open. None before
    /// the first value and while a command asks.
    pub fn line_so_far<'a>(
        &self,
        snapshot: &'a Snapshot,
        language: Language,
    ) -> Option<input::Line<'a>> {
        if self.run.is_some() {
            return None;
        }
        let text = self.listing.as_deref().unwrap_or(&self.text);
        let (spec, end) = input::command(&snapshot.specs, text, language)?;
        if end == text.len() {
            return None;
        }
        let context = snapshot.context(language, self.reference());
        let whole = self.listing.as_deref().or_else(|| shorter(&text));
        std::iter::successors(whole, shorter)
            .take(16)
            .find_map(|text| input::line(&snapshot.specs, text, &context).ok())
            // `x 0;0;0 500;0;0`: with the second point it is clear that the first one is where it starts.
            .map(|line| {
                if !line.wants_start() {
                    return line;
                }
                let whole = input::line(&snapshot.specs, text, &context).ok();
                whole.filter(|whole| !whole.wants_start()).unwrap_or(line)
            })
            .filter(|line| line.spec.id == spec.id)
            .or_else(|| input::line(&snapshot.specs, text.get(..end)?, &context).ok())
    }

    /// Whether any word would be an answer to the open question.
    pub fn asks_for_text(&self) -> bool {
        let question = self.run.as_ref().and_then(Run::current);
        question.is_some_and(|question| question.param.kind == ParamKind::Text)
    }

    /// Whether nobody has told the running command anything yet.
    pub fn is_untouched(&self) -> bool {
        self.listing.is_none()
            && self.run.as_ref().is_some_and(|run| {
                run.anchor.is_none() && run.points.is_empty() && run.asked() == run.told
            })
    }

    pub fn is_bare(&self) -> bool {
        self.is_untouched()
            && self
                .run
                .as_ref()
                .is_some_and(|run| run.told == 0 && !run.repeats)
    }

    /// Whether letters can be the beginning of an answer to the running command, here or at another
    /// of its questions.
    pub fn may_answer(&self, letters: &str) -> bool {
        let Some(run) = &self.run else {
            return false;
        };
        if letters.eq_ignore_ascii_case("o") && self.turned_by().is_some() {
            return true;
        }
        let mut questions = run.questions.iter().enumerate();
        questions.any(|(index, question)| {
            // Any text could be a name, but only where a name is asked for.
            let is_open = question.answer.is_none()
                && (index == run.at || question.param.kind != ParamKind::Text);
            is_open && input::may_begin(question.param.kind, letters)
        })
    }

    /// Puts the beginning of a line there, as if it had been typed.
    pub fn write(&mut self, text: String) {
        self.clear();
        self.set_text(text, Cursor::End);
    }

    /// Changes what new elements get. A command that is asking already offers it at once.
    pub fn set_default(&mut self, name: &str, value: Option<&Value>, snapshot: &Snapshot) {
        self.defaults.set(name, value);
        let depends = |spec: &CommandSpec, param: &ParamSpec| {
            param.name == name && defaults::cover(spec, param)
        };
        self.offer_again(snapshot, depends);
    }

    pub fn set_usual(&mut self, command: &'static str, param: &'static str, value: Option<Value>) {
        // A new setting goes before what was typed until now.
        if self.usual.get(&(command, param)) != value.as_ref() {
            self.last_used.remove(&(command, param));
        }
        match value {
            Some(value) => self.usual.insert((command, param), value),
            None => self.usual.remove(&(command, param)),
        };
    }

    pub fn usual(&self, command: &'static str, param: &'static str) -> Option<&str> {
        self.usual.get(&(command, param))?.as_str()
    }

    pub(crate) fn timber_material_hint(&self) -> Option<&str> {
        self.taken.get(&("beam.create", "material"))?.as_str()
    }

    /// Everything that [`Self::taken`] knows.
    pub fn set_taken(
        &mut self,
        values: impl IntoIterator<Item = (&'static str, &'static str, Value)>,
    ) {
        let values = values.into_iter();
        let taken: HashMap<_, _> = values
            .map(|(command, param, value)| ((command, param), value))
            .collect();
        // A new setting goes before what was typed until now.
        self.last_used
            .retain(|key, _| self.taken.get(key) == taken.get(key));
        self.taken = taken;
    }

    /// What the command takes for a question that is passed over, as far as that is known before.
    pub(crate) fn taken(
        &self,
        run: &Run,
        param: &ParamSpec,
        snapshot: &Snapshot,
    ) -> Option<&Value> {
        let command = run.spec.id;
        let value = self.taken.get(&(command, param.name))?;
        // What stands in a preset goes before, and so does a group of details.
        let mut presets = run
            .questions
            .iter()
            .filter(|own| input::is_preset(&own.param));
        if presets.any(|own| own.answer.as_ref().is_some_and(|own| own.value.is_some())) {
            return None;
        }
        let is_so = match (command, param.name) {
            // The other panel goes before.
            ("panel.create", _) => run.said("like").is_none(),
            ("joint.tenon", _) => run.said("existing").and_then(Value::as_str) != Some("change"),
            (input::WALL_CREATE, "details") => value
                .as_str()
                .is_some_and(|name| snapshot.group_named(name).is_some()),
            (input::WALL_CREATE, _) => {
                let said = run.said("details").and_then(Value::as_str);
                let usual = || self.taken.get(&(command, "details"))?.as_str();
                let group = match said {
                    Some(name) => snapshot.group_named(name),
                    None => snapshot
                        .chosen_group()
                        .or_else(|| snapshot.group_named(usual()?)),
                };
                group.is_none_or(|group| group.layers.is_none())
            }
            (input::WALL_DIVIDE, _) => {
                let mut walls = snapshot.walls.iter();
                !snapshot.walls.is_empty()
                    && walls.all(|wall| wall.group.is_none() && wall.joints().is_none())
            }
            (input::FLOOR_DIVIDE, _) => {
                let mut floors = snapshot.floors.iter();
                floors.all(|floor| floor.limits().is_none())
            }
            (input::ROOF_DIVIDE, _) => {
                let mut roofs = snapshot.roofs.iter();
                roofs.all(|roof| roof.group().is_none() && roof.limits().is_none())
            }
            _ => true,
        };
        // One for each kind, such as the diameter of a bolt and of a screw.
        let value = match value.as_object() {
            Some(by_kind) => {
                let mut params = run.spec.params.iter();
                let kind = params.find(|param| param.name == "kind")?;
                let usual = match kind.fallback {
                    Fallback::Text(usual) => Some(usual),
                    _ => None,
                };
                let said = run.said("kind").and_then(Value::as_str);
                by_kind.get(said.or(usual)?)?
            }
            None => value,
        };
        is_so.then_some(value)
    }

    pub fn active_point(&self) -> Option<DVec3> {
        self.active_point
    }

    /// Returns true if it is another one. What lies there has to be found out then, see [`Self::set_at_point`].
    pub fn set_active_point(&mut self, point: Option<DVec3>) -> bool {
        let point = point.filter(|point| point.is_finite());
        let is_new = self.active_point != point;
        if is_new {
            self.active_point = point;
            self.at_point = AtPoint::default();
        }
        is_new
    }

    /// The command that is asking shows at once which end is meant now.
    pub fn set_at_point(&mut self, at_point: AtPoint, snapshot: &Snapshot) {
        self.at_point = at_point;
        if let Some(mut run) = self.run.take() {
            self.settle(&mut run, snapshot);
            self.run = Some(run);
        }
    }

    pub fn clicked(&self) -> Option<u64> {
        self.clicked
    }

    pub fn at_point(&self) -> &AtPoint {
        &self.at_point
    }

    pub fn set_clicked(&mut self, element: Option<u64>) {
        self.clicked = element;
    }

    /// Whether the open question is which end of the timbers is meant.
    pub fn asks_for_end(&self) -> bool {
        let run = self.run.as_ref();
        run.is_some_and(|run| {
            let asked = run.current();
            asked.is_some_and(|asked| {
                input::asks_for_end(&run.spec, &asked.param)
                    || input::offers_end(&run.spec, &asked.param)
            })
        })
    }

    /// Whether the point lies on one of the elements that the command works on.
    pub fn is_at_chosen(&self, at_point: &AtPoint, snapshot: &Snapshot) -> bool {
        let run = self.run.as_ref();
        run.is_some_and(|run| at_point.on_one_of(&run.elements(snapshot)).is_some())
    }

    /// The command ran.
    pub fn succeeded(&mut self, language: Language) {
        let Some(run) = self.pending.take() else {
            return;
        };
        let line = match &run.line {
            Some((line, _)) => line.trim().to_owned(),
            None => line_of(&run, language),
        };
        if self.history.last() != Some(&line) {
            self.history.push(line);
            if self.history.len() > HISTORY_LENGTH {
                self.history.remove(0);
            }
        }
        // Only drawing work is worth repeating; nobody wants to delete with a stray Enter.
        let repeats = matches!(
            run.spec.group,
            CommandGroup::Create | CommandGroup::Modify | CommandGroup::Joint
        );
        if repeats || input::is_put_on_plan(run.spec.id) {
            self.last_command = Some(run.spec.id);
            self.last_variant = run.variant.and_then(|(word, name)| {
                let question = run.questions.iter().find(|q| q.param.name == name)?;
                question.answer.as_ref()?.by_word.then_some(word)
            });
            let told = run.questions.iter().filter_map(|question| {
                let own = question.answer.as_ref().filter(|own| own.by_word)?;
                Some((question.param.name.to_owned(), own.value.clone()?))
            });
            self.last_told = Value::Object(told.collect());
        }
        // The measures of new timbers and constructions are kept. What joins belongs to these timbers alone: a tenon moved up
        // once must not make the next ones narrow. A tolerance is for this one outline too.
        let draws = run.spec.group == CommandGroup::Create;
        for question in run.questions.iter().filter(|question| run.takes(question)) {
            let Some(value) = question
                .answer
                .as_ref()
                .and_then(|answer| answer.value.as_ref())
            else {
                continue;
            };
            let by_word = question
                .answer
                .as_ref()
                .is_some_and(|answer| answer.by_word);
            self.last_point = last_place(&question.param, value).or(self.last_point);
            let is_size = matches!(question.param.fallback, Fallback::Number(_))
                && !matches!(
                    question.param.kind,
                    ParamKind::Count | ParamKind::CountFromZero
                )
                && question.param.name != "join_tolerance";
            if defaults::cover(&run.spec, &question.param) {
                let without_material = question.param.name == "material"
                    && value.as_str().is_some_and(|text| {
                        let text = text.trim();
                        text.is_empty()
                            || text.eq_ignore_ascii_case("none")
                            || text.eq_ignore_ascii_case("ohne")
                    });
                // One brace of another wood says nothing about the next timbers.
                let is_new = run.spec.group == CommandGroup::Create;
                if is_new && !by_word && !without_material {
                    self.defaults.set(question.param.name, Some(value));
                }
            } else if draws && is_size && question.part == Part::Command {
                self.last_used
                    .insert((run.spec.id, question.param.name), value.clone());
            }
        }
        self.clear();
    }

    /// The command was refused. Goes back to where it can be corrected. Returns false if the bar
    /// has nothing to correct, so that the message must be shown elsewhere.
    pub fn refused(&mut self, error: &CommandError, message: Message) -> bool {
        let Some(mut run) = self.pending.take() else {
            return false;
        };
        let name = match error {
            CommandError::BadParameter { name, .. } => {
                Some(name.strip_prefix("params.").unwrap_or(name))
            }
            _ => None,
        };
        let named = run
            .questions
            .iter()
            .position(|question| Some(question.param.name) == name);
        if let Some((line, places)) = run.line.take() {
            let mut places = places.into_iter();
            let at = places.find(|(index, _)| Some(*index) == named);
            self.set_text(line, Cursor::End);
            self.trouble = Some(Trouble {
                at: at.map(|(_, at)| at),
                message,
            });
            return true;
        }
        let asked = |question: &Question| question.is_asked() && run.takes(question);
        let last = run.questions.iter().rposition(asked);
        let Some(index) = named.or(last) else {
            return false;
        };
        self.reopen(run, index);
        self.trouble = Some(Trouble {
            at: (!self.text.is_empty()).then_some(0..self.text.len()),
            message,
        });
        true
    }

    // Moving between questions

    fn reopen(&mut self, mut run: Run, index: usize) {
        run.at = index;
        run.anchor = None;
        run.length = None;
        let question = run.questions.get_mut(index);
        let is_list = question.as_ref().map(|question| question.param.kind);
        let is_list = is_list == Some(ParamKind::Points);
        let answer = question.and_then(|question| question.answer.take());
        // A list of points goes on where it ended.
        let points = answer.as_ref().filter(|_| is_list);
        let points = points.and_then(|answer| answer.value.as_ref());
        run.points = points.map(points_of).unwrap_or_default();
        self.run = Some(run);
        let answer = answer.filter(|_| !is_list);
        let text = answer.map(|answer| answer.text).unwrap_or_default();
        self.set_text(text, Cursor::All);
        self.restored = true;
    }

    /// Opens an answered question again, or one that would come up later or is only offered: the other way to
    /// say the same, or the element that the new one is to be like. What is passed over comes up
    /// afterwards.
    fn go_to(&mut self, index: usize) {
        if let Some(mut run) = self.run.take_if(|run| run.can_go_to(index)) {
            run.back_steps = 0;
            let way = run.questions.get(index).and_then(|question| question.way);
            run.way = way.unwrap_or(run.way);
            forget_values(&mut run, index);
            self.reopen(run, index);
        }
    }

    /// Esc: one step back, and out of the command before the first question. Returns false if there
    /// was nothing to leave.
    pub fn back(&mut self, language: Language) -> bool {
        if self.close_list() {
            return true;
        }
        let Some(mut run) = self.run.take() else {
            let had_something = !self.text.is_empty() || self.trouble.is_some();
            self.clear();
            return had_something;
        };
        if !self.text.is_empty() && !self.restored {
            self.run = Some(run);
            self.set_text(String::new(), Cursor::End);
            return true;
        }
        if run.back_steps == 10 {
            self.clear();
            return true;
        }
        // The number comes back, to be changed.
        if let Some(length) = run.length.take() {
            run.back_steps += 1;
            self.run = Some(run);
            let text = format::typed(ParamKind::Length, &length.value.into(), language);
            self.set_text(text, Cursor::All);
            self.restored = true;
            return true;
        }
        if input::is_put_on_plan(run.spec.id) {
            // Without a point it is over: the form was said by a button or a word, and nobody wants to be asked for it.
            if run.takes_points_back() {
                self.run = Some(run);
                self.set_text(String::new(), Cursor::End);
            } else {
                self.clear();
            }
            return true;
        }
        if run.anchor.take().is_some() || run.points.pop().is_some() {
            self.run = Some(run);
            return true;
        }
        if run.is_held {
            self.clear();
            return true;
        }
        let asked = |question: &Question| question.is_asked() && run.takes(question);
        let before = run.questions.iter().take(run.at).rposition(asked);
        let is_edge = before.and_then(|before| run.questions.get(before));
        let is_edge = is_edge.is_some_and(|own| own.param.name == TO);
        if std::mem::take(&mut run.took_edge)
            && is_edge
            && let Some(axis) =
                (run.questions.iter()).position(|own| input::asks_turn_axis(&run.spec, &own.param))
        {
            run.back_steps += 1;
            forget_values(&mut run, axis);
            for question in &mut run.questions {
                if matches!(question.param.name, FROM | TO) {
                    question.answer = None;
                }
            }
            self.reopen(run, axis);
            self.set_text(String::new(), Cursor::End);
            return true;
        }
        match before {
            Some(before) => {
                run.back_steps += 1;
                forget_values(&mut run, before);
                self.reopen(run, before);
            }
            None => self.clear(),
        }
        true
    }

    /// Leaves the open question as it is and goes on to the next one. After the last one those come
    /// up again that were left before. The command never runs from here.
    fn skip(&mut self, snapshot: &Snapshot) {
        let can_skip = |run: &mut Run| {
            let question = run.current();
            let is_answered =
                question.is_some_and(|question| question.offer.is_some() || !run.needs(question));
            is_answered && run.has_others() && run.anchor.is_none() && run.points.is_empty()
        };
        let Some(mut run) = self.run.take_if(can_skip) else {
            return;
        };
        run.back_steps = 0;
        if let Some(question) = run.questions.get_mut(run.at)
            && question.answer.is_none()
        {
            question.answer = Some(Answer::accepted(question.offer.clone()));
        }
        extend(&mut run, snapshot);
        if !run.questions.iter().any(|question| run.is_open(question)) {
            let left = run.questions.iter().map(|question| run.is_left(question));
            let left: Vec<bool> = left.collect();
            for (question, left) in run.questions.iter_mut().zip(left) {
                if left {
                    question.answer = None;
                }
            }
        }
        let open = |question: &Question| run.is_open(question);
        let ahead = run.questions.iter().skip(run.at + 1).position(open);
        let next = ahead
            .map(|steps| run.at + 1 + steps)
            .or_else(|| run.questions.iter().position(open));
        run.at = next.unwrap_or(run.at);
        self.run = Some(run);
        self.set_text(String::new(), Cursor::End);
    }
}
