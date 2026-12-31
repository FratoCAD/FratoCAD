//! Tipping and turning by quarters: `o` goes on by 90°, and the drawing shows where the timbers will lie.

use std::f64::consts::{FRAC_PI_2, TAU};

use frato_command::{Language, ParamKind};
use frato_geom::DVec3;
use serde_json::{Value, json};

use super::matching::answer_with;
use super::run::{Answer, Part, Question, Request, Run};
use super::{Cursor, Prompt, TO};
use crate::input;
use crate::snapshot::Snapshot;
use crate::{Pick, format, texts};

/// Whether this is by how much the command turns.
fn is_angle(question: &Question) -> bool {
    question.part == Part::Command && question.param.name == "angle"
}

impl Prompt {
    /// By how much the timbers turn with what is said or offered now. `None` if the open command does not turn by an
    /// angle, or asks for the timbers, whose names can begin with any letter.
    pub fn turned_by(&self) -> Option<f64> {
        let run = self.run.as_ref()?;
        let asks_timbers = |own: &Question| own.param.kind == ParamKind::Elements;
        if !input::turns_by_quarters(&run.spec)
            || self.listing.is_some()
            || run.current().is_none_or(asks_timbers)
        {
            return None;
        }
        let mut questions = run.questions.iter();
        let angle = questions.find(|own| is_angle(own) && run.takes(own))?;
        let said = angle.answer.as_ref().and_then(|own| own.value.as_ref());
        said.or(angle.offer.as_ref()).and_then(Value::as_f64)
    }

    /// Turns by 90° more; after 270° everything lies as before. False if the open command does not turn.
    pub fn turn_on(&mut self) -> bool {
        let Some(angle) = self.turned_by() else {
            return false;
        };
        let next = (angle + FRAC_PI_2).rem_euclid(TAU);
        let value = json!(if TAU - next < 1e-9 { 0.0 } else { next });
        if let Some(run) = &mut self.run {
            // An angle that is asked for stays open, and Enter takes it.
            let is_asked = run.spec.id != input::TIP;
            if let Some(own) = run.questions.iter_mut().find(|own| is_angle(own)) {
                if is_asked && own.answer.is_none() {
                    own.offer = Some(value);
                } else {
                    let text = format::typed(own.param.kind, &value, Language::English);
                    own.answer = Some(Answer::typed(text, value));
                }
            }
        }
        self.set_text(String::new(), Cursor::End);
        true
    }

    /// What stays where it is, at the question about what the timbers tip: `axis`, `bottom` or `top`, and whether there are
    /// several of them. `None` anywhere else.
    pub fn tips(&self, snapshot: &Snapshot) -> Option<(&str, bool)> {
        let run = self.run.as_ref().filter(|run| run.spec.id == input::TIP)?;
        let is_asked = run.current().is_some_and(|own| own.param.name == "centre");
        let stays = run.said("keep").and_then(Value::as_str);
        let is_open = is_asked && self.listing.is_none();
        is_open.then(|| (stays.unwrap_or("axis"), run.elements(snapshot).len() > 1))
    }

    /// Says what stays where it is when the timbers tip.
    pub fn keep(&mut self, stays: &str, language: Language) {
        self.trouble = None;
        let Some(run) = &mut self.run else { return };
        let mut questions = run.questions.iter();
        let kind = questions.find(|own| own.param.name == "keep");
        if let Some(ParamKind::Choice(choices)) = kind.map(|own| own.param.kind) {
            let choice = choices.iter().find(|choice| choice.key == stays);
            let answer = choice.map(|choice| answer_with(choice, language));
            run.put("keep", answer);
        }
    }

    /// Whether the point that was clicked last made a side of what is stretched, and the open question is how far that goes.
    pub fn took_side(&self) -> bool {
        let run = self.run.as_ref().filter(|run| run.took_side);
        run.and_then(Run::current)
            .is_some_and(|own| own.param.name == TO)
    }

    /// The command with all that Enter would tell it now, if it tips or turns timbers. What is typed counts as soon as
    /// it can be read, the place of the pointer for the point that they turn to, and the edge under it for the axis.
    pub fn turns_ahead(
        &self,
        edge: Option<[DVec3; 2]>,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        let spec = match &self.run {
            Some(run) => &run.spec,
            None if self.text.trim().is_empty() => return None,
            None => input::command(&snapshot.specs, &self.text, language)?.0,
        };
        if !(input::turns_by_quarters(spec) || spec.id == "modify.mirror") || self.listing.is_some()
        {
            return None;
        }
        let mut next = self.clone();
        next.highlight = None;
        if let Some(edge) = edge.filter(|_| self.asks_turn_axis()) {
            let (is_taken, request) = next.pick(Pick::Edge(edge), snapshot, language);
            if !is_taken || request.is_some() {
                return request;
            }
        }
        next.turn_to_pointer(language);
        let request = next.finish(snapshot, language);
        if request.is_some() || self.run.is_none() || self.text.trim().is_empty() {
            return request;
        }
        let mut next = self.clone();
        next.set_text(String::new(), Cursor::End);
        next.finish(snapshot, language)
    }

    /// Whether the open question is about which axis something turns.
    pub fn asks_turn_axis(&self) -> bool {
        let run = self.run.as_ref();
        run.and_then(|run| Some(input::asks_turn_axis(&run.spec, &run.current()?.param)))
            .unwrap_or_default()
    }

    /// Whether the first of two points of such an axis was clicked, and the second one is asked for.
    pub fn asks_end_of_axis(&self) -> bool {
        self.run.as_ref().is_some_and(|run| {
            run.said("about").is_some_and(|about| about == "points")
                && run.current().is_some_and(|own| own.param.name == TO)
        })
    }

    /// Whether the point is asked for that something turns to, and nobody types: then the pointer says where it goes.
    fn asks_pointer(&self) -> bool {
        let run = self.run.as_ref().filter(|_| self.text.trim().is_empty());
        run.and_then(|run| Some(input::asks_towards(&run.spec, &run.current()?.param)))
            .unwrap_or_default()
    }

    /// Takes the place of the pointer for the point that something turns to.
    fn turn_to_pointer(&mut self, language: Language) {
        if !self.asks_pointer() {
            return;
        }
        if let (Some(run), Some(point)) = (&mut self.run, self.pointer) {
            let name = run.current().map(|own| own.param.name);
            let value = json!(point.to_array());
            let text = format::typed(ParamKind::Point, &value, language);
            run.answer_as(name, Answer::typed(text, value), language);
        }
    }

    /// What stands on the button for the next quarter: by how much it turns now.
    pub fn quarter(&self, language: Language) -> Option<String> {
        let angle = json!(self.turned_by()?);
        Some(texts::turned_by(
            &format::typed(ParamKind::Angle, &angle, language),
            language,
        ))
    }
}
