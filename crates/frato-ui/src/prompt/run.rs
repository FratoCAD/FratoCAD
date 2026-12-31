//! What a command that is being asked for has got so far: its questions, their answers and what still
//! follows.

use std::ops::Range;

use frato_command::{
    CommandSpec, ElementKind, Fallback, JointView, Language, Message, ParamKind, ParamSpec,
};
use frato_geom::DVec3;
use serde_json::{Value, json};

use super::matching::answer_with;
use super::timber::Length;
use crate::defaults;
use crate::input::{self, InputError, JOINT_EDIT, PRESET_SAVE, vector};
use crate::snapshot::Snapshot;

const PRESET_DELETE: &str = "preset.delete";

/// A command ready to run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Request {
    pub id: &'static str,
    pub params: Value,
}

/// Something the person has to correct.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Trouble {
    /// Where in the typed text, if it is about one place.
    pub at: Option<Range<usize>>,
    pub message: Message,
}

impl From<InputError> for Trouble {
    fn from(error: InputError) -> Self {
        Self {
            at: Some(error.at),
            message: error.message,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Answer {
    /// As typed; it comes back when one steps back to the question.
    pub text: String,
    /// `None` leaves the parameter out.
    pub value: Option<Value>,
    /// The selection or the last click answered, not the person.
    pub implicit: bool,
    /// The word of the command said it, such as `pfette` for a name: it belongs to that one command and
    /// is not what new elements get from now on.
    pub by_word: bool,
}

impl Answer {
    pub(super) fn typed(text: impl Into<String>, value: Value) -> Self {
        Self {
            text: text.into(),
            value: Some(value),
            implicit: false,
            by_word: false,
        }
    }

    /// Enter on an empty field.
    pub(super) fn accepted(offer: Option<Value>) -> Self {
        Self {
            text: String::new(),
            value: offer,
            implicit: false,
            by_word: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Question {
    pub param: ParamSpec,
    pub answer: Option<Answer>,
    /// What Enter accepts.
    pub offer: Option<Value>,
    pub(super) part: Part,
    /// Which of the two [`input::ways`] of the command it belongs to.
    pub way: Option<usize>,
    /// Without an answer all elements are meant.
    pub or_all: bool,
    /// Whether it can stay open although its way is taken.
    pub(super) can_be_left_out: bool,
}

/// What an answer is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Command,
    /// A present value of the joint that is being changed.
    Joint,
    /// Whether that joint is switched on.
    Switch,
    /// A value that a preset is to hold.
    Preset,
}

impl Question {
    /// Whether a person answered, rather than the selection.
    pub fn is_asked(&self) -> bool {
        self.answer.as_ref().is_some_and(|answer| !answer.implicit)
    }

    /// Without this the command cannot run, unless another answer says it as well: see
    /// [`Run::needs`]. An empty list of elements is refused by every session, and one of two ways
    /// has to be taken.
    fn is_needed(&self) -> bool {
        self.param.fallback == Fallback::Required
            || self.param.kind == ParamKind::Elements && !self.or_all
            || self.way.is_some() && !self.or_all && !self.can_be_left_out
    }
}

/// What came of reading the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Read {
    /// The question is answered.
    Answered,
    /// It was taken, and the question stays open for more.
    More,
    Refused,
}

/// Which questions come up before a command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asks {
    /// Those without a usual answer.
    Needed,
    All,
    /// An empty Enter starts another command, but never runs it.
    Repeat,
}

/// The line of a key, read.
#[derive(Debug, Default)]
pub(crate) struct KeyLine {
    pub(super) text: String,
    pub slots: Vec<input::Slot>,
    pub given: Vec<input::Given>,
    pub(super) way: usize,
}

/// Which question was answered by which part of a line.
pub(super) type Places = Vec<(usize, Range<usize>)>;

/// A command whose parameters are being collected.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run {
    pub spec: CommandSpec,
    /// The trade word and the parameter it supplied, if it set a variant rather than a target.
    pub(super) variant: Option<(&'static str, &'static str)>,
    pub(super) repeats: bool,
    pub questions: Vec<Question>,
    /// The question that is open.
    pub at: usize,
    /// Which of the two [`input::ways`] is taken.
    pub(super) way: usize,
    /// The first of the two points that make a direction.
    pub anchor: Option<DVec3>,
    /// The length of a timber, while its direction is asked for.
    pub(super) length: Option<Length>,
    /// The points so far, while a list of them is asked for.
    pub points: Vec<DVec3>,
    /// The line, if the command came complete on one, and where its values stand in it.
    pub(super) line: Option<(String, Places)>,
    /// How many questions the line or the key answered that started it.
    pub(super) told: usize,
    /// Consecutive questions taken back with Esc, not points within a question.
    pub(super) back_steps: u8,
    /// It places parts that hang at the cursor, one after the other: there is nothing to go back to.
    pub(super) is_held: bool,
    /// The point that was clicked last lies at none of the timbers, so somebody has to say which end is meant.
    pub(super) lacks_end: bool,
    /// Where the timber was clicked that a joint cuts.
    pub(super) guest_at: Option<(u64, DVec3)>,
    /// A click at the first question of stretching made a side of it, and nobody chose that.
    pub(super) took_side: bool,
    /// One click on an edge gave both points of the axis, so one step back takes both.
    pub(super) took_edge: bool,
}

impl Run {
    pub(super) fn sheet_click(&self) -> Option<bool> {
        input::is_of_plan(self.spec.id).then(|| input::is_put_on_plan(self.spec.id))
    }

    pub fn current(&self) -> Option<&Question> {
        self.questions.get(self.at)
    }

    pub(super) fn asked(&self) -> usize {
        let questions = self.questions.iter();
        questions.filter(|question| question.is_asked()).count()
    }

    /// Whether the answer goes to the session: not if the other way was taken.
    pub fn takes(&self, question: &Question) -> bool {
        let is_off = question.part == Part::Command
            && input::is_off(&self.spec, question.param.name, |name| self.said(name));
        let is_now = || {
            let now = self.current().map(|own| own.param.name);
            question.answer.is_some() || now == Some(question.param.name)
        };
        let is_silent = input::is_only_typed(&self.spec, question.param.name) && !is_now();
        question.way.is_none_or(|way| way == self.way) && !is_off && !is_silent
    }

    /// Whether a place was put, or a list of them begun.
    pub fn has_places(&self) -> bool {
        let is_place = |question: &Question| {
            let is_place = matches!(question.param.kind, ParamKind::Point | ParamKind::Points);
            is_place && question.answer.is_some()
        };
        !self.points.is_empty() || self.questions.iter().any(is_place)
    }

    /// Takes back all places that were put, and asks for the first one again. False if there are none.
    pub(super) fn takes_points_back(&mut self) -> bool {
        if !self.has_places() {
            return false;
        }
        self.points.clear();
        let mut first = None;
        for (index, question) in self.questions.iter_mut().enumerate() {
            if matches!(question.param.kind, ParamKind::Point | ParamKind::Points) {
                question.answer = None;
                first = first.or(Some(index));
            }
        }
        self.at = first.unwrap_or(self.at);
        true
    }

    /// The elements it works on so far.
    pub(super) fn elements(&self, snapshot: &Snapshot) -> Vec<u64> {
        if let Some(only) = self.said("element").and_then(Value::as_u64) {
            return vec![only];
        }
        let said = self.said("elements").and_then(Value::as_array);
        said.map_or_else(
            || snapshot.selection.clone(),
            |ids| ids.iter().filter_map(Value::as_u64).collect(),
        )
    }

    /// Puts an answer to a parameter of the command itself, or takes it back.
    pub(super) fn put(&mut self, name: &str, answer: Option<Answer>) {
        let mut questions = self.questions.iter_mut();
        let question = questions
            .find(|question| question.param.name == name && question.part == Part::Command);
        if let Some(question) = question {
            question.answer = answer;
        }
    }

    /// The answer to the question for this parameter of the command itself.
    pub(super) fn said(&self, name: &str) -> Option<&Value> {
        let mut questions = self.questions.iter();
        let question = questions
            .find(|question| question.param.name == name && question.part == Part::Command)?;
        question.answer.as_ref()?.value.as_ref()
    }

    /// The value that counts so far: the answer, else what is offered.
    pub fn meant(&self, name: &str) -> Option<&Value> {
        let offer = || {
            let mut questions = self.questions.iter();
            let question = questions.find(|question| question.param.name == name)?;
            question.offer.as_ref()
        };
        self.said(name).or_else(offer)
    }

    /// The same as [`Self::said`], if a person said it.
    fn told(&self, name: &str) -> Option<&Value> {
        let mut questions = self.questions.iter();
        let is_told = |question: &Question| question.param.name == name && question.is_asked();
        questions.any(is_told).then(|| self.said(name))?
    }

    /// Whether the last click says which end is meant.
    pub(super) fn wants_near(&self) -> bool {
        input::wants_near(&self.spec, |name| self.told(name))
    }

    /// Whether the click on the timber says which part of it stays.
    pub(super) fn keeps_clicked(&self) -> bool {
        self.spec.id == input::TRIM && self.said(input::NEAR).is_none()
    }

    /// Answers the question for this parameter instead of the open one, and with it the question which way
    /// is taken.
    pub(super) fn answer_as(&mut self, name: Option<&str>, answer: Answer, language: Language) {
        let is_free = self.current().is_some_and(|own| own.param.name == "along")
            && self.said("way").is_some_and(|way| way == "distance");
        for question in &mut self.questions {
            if Some(question.param.name) == name {
                question.answer = Some(answer.clone());
            } else if is_free && question.param.name == "way" {
                question.answer = None;
            }
        }
        let Some((name, key)) = input::way_with(&self.spec, |name| self.said(name)) else {
            return;
        };
        let mut questions = self.questions.iter_mut();
        if let Some(question) = questions.find(|question| question.param.name == name)
            && let ParamKind::Choice(choices) = question.param.kind
            && let Some(choice) = choices.iter().find(|choice| choice.key == key)
        {
            question.answer = Some(answer_with(choice, language));
        }
    }

    /// Whether the command cannot run without an answer to this question.
    pub fn needs(&self, question: &Question) -> bool {
        let is_needed = question.is_needed()
            || input::is_needed(&self.spec, question.param.name)
            || matches!(
                (self.spec.id, question.param.name),
                ("view.save", "text") | ("timberwall.create", "points")
            )
            || self.lacks_end && input::asks_for_end(&self.spec, &question.param);
        is_needed && !self.is_spared(question)
    }

    fn is_spared(&self, question: &Question) -> bool {
        // What is selected answers as well, although nobody typed it.
        let is_implicit = |own: &&Question| own.answer.as_ref().is_some_and(|own| own.implicit);
        let selected = self.questions.iter().find(is_implicit);
        let answer = |name: &str| {
            let is_it = selected.is_some_and(|own| own.param.name == name);
            self.said(name).or(is_it.then_some(&Value::Null))
        };
        question.part == Part::Command && input::is_spared(&self.spec, question.param.name, answer)
    }

    /// Whether the value comes from a preset or from the element that the new one is to be like.
    /// Only what was typed goes before those.
    pub fn is_filled(&self, question: &Question) -> bool {
        let said = |question: &Question| {
            let answer = question.answer.as_ref();
            answer.is_some_and(|answer| !answer.text.is_empty())
        };
        let mut extras = self.questions.iter();
        let mut extras = extras
            .by_ref()
            .filter(|extra| input::is_extra(&extra.param));
        !said(question)
            && extras.any(|extra| {
                let gives = if input::is_preset(&extra.param) {
                    input::is_storable(&question.param)
                } else {
                    defaults::cover(&self.spec, &question.param)
                };
                gives && said(extra)
            })
    }

    /// Whether the command could run now: what is still open can stay as it is.
    pub fn is_ready(&self) -> bool {
        let mut questions = self.questions.iter();
        !questions.any(|question| self.is_open(question) && self.needs(question))
    }

    /// Whether the question was left as it is, and could come up once more.
    pub(super) fn is_left(&self, question: &Question) -> bool {
        let answer = question.answer.as_ref();
        self.takes(question)
            && !self.needs(question)
            && answer.is_some_and(|answer| !answer.implicit && answer.text.is_empty())
    }

    /// Whether there is another question to go to from the open one without answering it.
    pub fn has_others(&self) -> bool {
        let mut others = self.questions.iter().enumerate();
        others.any(|(index, question)| {
            index != self.at && (self.is_open(question) || self.is_left(question))
        })
    }

    /// Whether it still has to come up. Files are asked for in a dialog afterwards, not here.
    pub(super) fn is_open(&self, question: &Question) -> bool {
        question.answer.is_none()
            && question.param.kind != ParamKind::Path
            && self.takes(question)
            && !self.is_spared(question)
            && !input::is_by_the_way(&self.spec, &question.param)
            && !self.is_filled(question)
    }

    /// Whether one can go to this question from the open one, whether it was answered or not. A file is
    /// asked for in a dialog.
    pub fn can_go_to(&self, index: usize) -> bool {
        let Some(question) = self.questions.get(index).filter(|_| index != self.at) else {
            return false;
        };
        if !self.takes(question) {
            return self.other_way() == Some(index) || self.by_points() == Some(index);
        }
        let is_left_out = question.param.kind == ParamKind::Path || self.is_spared(question);
        let is_answer = question.is_asked() || input::asks_for_end(&self.spec, &question.param);
        is_answer && question.answer.is_some() || question.answer.is_none() && !is_left_out
    }

    pub fn view_filter_in_more(&self) -> bool {
        self.spec.id == "view.save"
            && self.questions.iter().enumerate().any(|(index, question)| {
                question.param.name == "by" && question.answer.is_none() && self.can_go_to(index)
            })
    }

    /// The first of two points that can say the angle of a turn instead, as long as neither of both is said.
    pub fn by_points(&self) -> Option<usize> {
        let is_free = |question: &Question| {
            let name = question.param.name;
            question.part == Part::Command
                && input::is_facing(&self.spec, name)
                && !self.takes(question)
                && !input::is_off(&self.spec, name, |name| self.said(name))
        };
        self.questions.iter().position(is_free)
    }

    /// The first question of the way that is not taken.
    pub fn other_way(&self) -> Option<usize> {
        let mut questions = self.questions.iter();
        questions.position(|question| question.way.is_some_and(|way| way != self.way))
    }

    /// Whether the open question decides which way is taken.
    pub fn is_at_fork(&self) -> bool {
        let is_first = |question: &Question| question.way == Some(self.way);
        self.questions.iter().position(is_first) == Some(self.at)
    }
}

/// The points of a finished list.
pub(super) fn points_of(value: &Value) -> Vec<DVec3> {
    let points = value.as_array().into_iter().flatten();
    points.filter_map(vector).collect()
}

pub(super) fn list_of(points: &[DVec3]) -> Value {
    let points = points
        .iter()
        .map(|point| json!([point.x, point.y, point.z]));
    Value::Array(points.collect())
}

/// The place an answer leaves the pointer at, for relative points after it.
pub(super) fn last_place(param: &ParamSpec, value: &Value) -> Option<DVec3> {
    match param.kind {
        ParamKind::Point if !input::is_distance(param) => vector(value),
        ParamKind::Points => vector(value.as_array()?.last()?),
        _ => None,
    }
}

/// The value of the first question, on which those that follow may depend.
fn first_value(run: &Run) -> Option<&Value> {
    run.questions
        .first()?
        .answer
        .as_ref()
        .and_then(|answer| answer.value.as_ref())
        .or_else(|| run.said("joints"))
}

/// The command whose presets fit the open question.
pub(super) fn preset_command<'a>(run: &'a Run, snapshot: &'a Snapshot) -> Option<&'a str> {
    let param = &run.current()?.param;
    match run.spec.id {
        PRESET_SAVE | PRESET_DELETE if param.name == "name" => first_value(run)?.as_str(),
        _ if !input::is_preset(param) => None,
        JOINT_EDIT => Some(
            snapshot
                .joint(input::edit_example(
                    first_value(run)?,
                    snapshot.joints.iter().map(|joint| joint.id),
                )?)?
                .edit_command,
        ),
        id => Some(id),
    }
}

/// Which values follow depends on the first question, so they go when that is asked again. What was said for
/// one way of moving goes when the way is asked again.
pub(super) fn forget_values(run: &mut Run, index: usize) {
    if input::is_moving(&run.spec) {
        let asked = run.questions.get(index).map(|question| question.param.name);
        for question in run.questions.iter_mut().skip(index + 1) {
            if asked.is_some_and(|asked| input::forgets(&run.spec, asked, question.param.name)) {
                question.answer = None;
            }
        }
        let is_way = |question: &Question| question.param.name == "way";
        if run.questions.get(index).is_some_and(is_way) {
            for question in run.questions.iter_mut().skip(index + 1) {
                if question.param.name != "count" {
                    question.answer = None;
                }
            }
        }
        return;
    }
    if index == 0 {
        run.questions
            .retain(|question| question.part == Part::Command);
    }
}

/// Changing a joint asks for the values of that joint and offers its present ones; a preset asks
/// for the values that its command takes.
pub(super) fn extend(run: &mut Run, snapshot: &Snapshot) {
    let is_extended = |question: &Question| question.part != Part::Command;
    if run.questions.iter().any(is_extended) {
        return;
    }
    let more = match (run.spec.id, first_value(run)) {
        (JOINT_EDIT, Some(joint)) => {
            input::edit_example(joint, snapshot.joints.iter().map(|joint| joint.id))
                .and_then(|id| snapshot.joint(id))
                .and_then(|joint| values_of_joint(&run.spec, joint, snapshot))
        }
        (PRESET_SAVE, Some(command)) => command
            .as_str()
            .and_then(|id| snapshot.spec(id))
            .map(|spec| values_of_preset(spec, snapshot)),
        _ => None,
    };
    run.questions.extend(more.into_iter().flatten());
}

pub(super) fn follow_up(part: Part, param: &ParamSpec, offer: Option<Value>) -> Question {
    Question {
        param: ParamSpec {
            fallback: Fallback::Optional,
            ..*param
        },
        answer: None,
        // An empty value stands for none.
        offer: offer.filter(|value| !value.is_null()),
        part,
        way: None,
        or_all: false,
        can_be_left_out: false,
    }
}

/// What one selected element has already is offered, so that a preset is made from an example.
fn values_of_preset(spec: &CommandSpec, snapshot: &Snapshot) -> Vec<Question> {
    let example = match snapshot.selection.as_slice() {
        [only] => snapshot.element(*only),
        _ => None,
    };
    let joint = example.and_then(|element| {
        let mut joints = snapshot.joints.iter();
        joints.find(|joint| joint.edit_command == spec.id && joint.elements.contains(&element.id))
    });
    let element = example.filter(|element| match element.kind {
        ElementKind::Beam => spec.id == "beam.create",
        ElementKind::Panel => spec.id == "panel.create",
        ElementKind::SteelBeam => spec.id == "beam.steel",
        ElementKind::RoundBeam | ElementKind::Body => false,
    });
    let present = |param: &ParamSpec| {
        if let Some(joint) = joint {
            return joint.params.get(param.name).cloned();
        }
        let element = element?;
        let text = |text: &str| (!text.is_empty()).then(|| json!(text));
        match param.name {
            "name" => text(&element.name),
            "material" => text(&element.material),
            "colour" => text(&element.colour),
            "profile" => text(&element.profile),
            "width" if element.kind == ElementKind::Beam => Some(json!(element.width)),
            "height" if element.kind == ElementKind::Beam => Some(json!(element.height)),
            _ => None,
        }
    };
    let params = spec.params.iter().filter(|param| input::is_storable(param));
    params
        .map(|param| follow_up(Part::Preset, param, present(param)))
        .collect()
}

fn values_of_joint(
    edit: &CommandSpec,
    joint: &JointView,
    snapshot: &Snapshot,
) -> Option<Vec<Question>> {
    let spec = snapshot.spec(joint.edit_command)?;
    let has_presets = snapshot.has_presets(spec.id);
    let values = spec.params.iter().filter(|param| {
        input::takes_over(edit, param)
            && (has_presets || !input::is_preset(param))
            && !input::is_tie(param)
    });
    let values = values.map(|param| {
        let present = joint.params.get(param.name).cloned();
        follow_up(Part::Joint, param, present)
    });
    let switch = edit.params.iter().filter(|param| param.name == "enabled");
    let switch = switch.map(|param| follow_up(Part::Switch, param, Some(json!(joint.enabled))));
    Some(values.chain(switch).collect())
}
