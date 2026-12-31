//! Enter: what was typed is read as the answer to a question, and a finished command is handed out.

use frato_command::{Language, Message, ParamKind, ParamSpec};
use frato_geom::DVec3;
use serde_json::{Map, Value, json};

use super::matching::{answer_of, pasting, waits_for_more};
use super::run::{Answer, Asks, Part, Question, Read, Request, Run, extend, points_of};
use super::{Cursor, FROM, Prompt, Suggestion, TO};
use crate::input::{self, JOINT_EDIT, PRESET_SAVE};
use crate::snapshot::Snapshot;
use crate::{format, texts};

/// What a carpenter says about a joint that is good enough.
fn is_saying(text: &str) -> bool {
    let text = text.to_lowercase();
    let words = text.split(|sign: char| !sign.is_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.eq(["passt", "wackelt", "und", "hat", "luft"])
}

impl Run {
    pub(crate) fn needs_second_dimension_point(&self) -> bool {
        self.spec.id == "drawing.dimension" && self.points.len() == 1
    }

    fn missing_point(&self) -> Option<Message> {
        if self.needs_second_dimension_point() {
            Some(texts::SECOND_POINT.into())
        } else if self.asks_wall_points() && self.points.len() < 2 {
            Some(texts::WALL_NEEDS_TWO_POINTS.into())
        } else {
            None
        }
    }
}

impl Prompt {
    /// Whether Enter runs the command: nothing is typed, chosen or collected for the open question,
    /// and nothing that is needed is missing. Going through all the values that could be given is
    /// for those who want to change one.
    pub fn is_ready(&self) -> bool {
        let run = self.run.as_ref();
        self.text.trim().is_empty()
            && self.highlight.is_none()
            && self.listing.is_none()
            && run
                .is_some_and(|run| run.anchor.is_none() && run.points.is_empty() && run.is_ready())
    }

    /// Enter.
    pub fn submit(&mut self, snapshot: &Snapshot, language: Language) -> Option<Request> {
        if self.listing.is_some() {
            self.take_field(snapshot, language);
            return None;
        }
        let Some(run) = &self.run else {
            return self.submit_line(snapshot, language);
        };
        if run.is_held && run.said(TO).is_none() && self.text.trim().is_empty() {
            let is_at_place = run.current().is_some_and(|own| own.param.name == TO);
            if is_at_place && self.highlight.is_none() {
                self.clear();
                return None;
            }
        }
        if self.is_ready() {
            return self.finish(snapshot, language);
        }
        match self.answer_typed(snapshot, language) {
            Read::Answered => self.advance(snapshot),
            Read::More | Read::Refused => None,
        }
    }

    /// Ctrl+Enter: runs the command with everything still open left at its default.
    pub fn finish(&mut self, snapshot: &Snapshot, language: Language) -> Option<Request> {
        self.close_list();
        if self.run.is_none() {
            let repeats = self.text.trim().is_empty();
            let request = self.submit_line(snapshot, language);
            if repeats || request.is_some() || self.run.is_none() {
                return request;
            }
        }
        let empty = self.text.trim().is_empty() && self.highlight.is_none() && !self.asks_way();
        if !empty && self.answer_typed(snapshot, language) == Read::Refused || self.asks_way() {
            return None;
        }
        if let Some(message) = self.run.as_ref().and_then(Run::missing_point) {
            self.complain(message);
            return None;
        }
        self.end_points(language);
        let mut run = self.run.take()?;
        self.settle(&mut run, snapshot);
        extend(&mut run, snapshot);
        let repeat_without_answer = run.repeats && run.asked() <= run.told;
        let missing = run.questions.iter().position(|question| {
            run.is_open(question) && question.offer.is_none() && run.needs(question)
        });
        let missing = missing.or_else(|| {
            repeat_without_answer
                .then(|| {
                    run.questions
                        .iter()
                        .position(|question| run.is_open(question))
                })
                .flatten()
        });
        if let Some(missing) = missing
            && let Some(question) = run.questions.get(missing)
        {
            let needed = texts::needed(&question.param, run.sheet_click());
            run.at = missing;
            self.run = Some(run);
            self.set_text(String::new(), Cursor::End);
            let needed = self.needed().unwrap_or(needed);
            self.complain(needed);
            return None;
        }
        if repeat_without_answer {
            self.run = Some(run);
            return None;
        }
        let open = |question: &Question| run.is_open(question);
        let open: Vec<bool> = run.questions.iter().map(open).collect();
        for (question, open) in run.questions.iter_mut().zip(open) {
            if open {
                question.answer = Some(Answer::accepted(question.offer.clone()));
            }
        }
        Some(self.hand_out(run, snapshot))
    }

    /// Runs the command that keeps the plans, with what was said for printing them.
    pub fn keep_plans(&mut self, snapshot: &Snapshot, language: Language) -> Option<Request> {
        let run = self.run.as_ref()?;
        let is_of_parts = run.spec.id == "sheet.part";
        let spec = *snapshot.spec(input::kept_by(run.spec.id)?)?;
        let known = |name: &str| spec.params.iter().find(|own| own.name == name);
        let mut request = self.finish(snapshot, language)?;
        request.id = spec.id;
        // Whoever has to mend a value goes on keeping. No file is asked for any more.
        let is_file = |question: &Question| question.param.kind == ParamKind::Path;
        let run = self.pending.as_mut()?;
        if let Some(params) = request.params.as_object_mut() {
            // What a print leaves out would be kept all the same, and nobody should get more than what is ticked.
            let is_lost = |question: &&Question| {
                let name = question.param.name;
                known(name).is_none() && params.get(name) == Some(&json!(true))
            };
            if let Some(question) = run.questions.iter().find(is_lost) {
                let label = question.param.label;
                let only = Message::new(
                    format!(
                        "“{}” counts for printing only. Set it to no, or choose the parts and keep those.",
                        label.get(Language::English)
                    ),
                    format!(
                        "„{}“ gilt nur beim Drucken. Stell es auf Nein, oder wähle die Teile und behalte diese.",
                        label.get(Language::German)
                    ),
                );
                self.run = self.pending.take();
                self.complain(only);
                return None;
            }
            if is_of_parts {
                // The sheets of single parts are asked for by naming the parts; none are all of them.
                let parts = params.remove("elements");
                let parts = parts.unwrap_or_else(|| json!(snapshot.selection));
                params.insert("parts".to_owned(), parts);
            } else {
                // Printing takes every storey, whatever is selected; keeping has to be told so.
                let asks = |own: &ParamSpec| own.kind == ParamKind::Elements;
                for own in spec.params.iter().filter(|own| asks(own)) {
                    params.entry(own.name).or_insert_with(|| json!([]));
                }
            }
            params.retain(|name, _| known(name).is_some());
        }
        if is_of_parts {
            // The two commands ask for different things. If it is refused, both ways are open again: print, or choose fewer.
            return Some(request);
        }
        run.questions
            .retain(|question| !is_file(question) && known(question.param.name).is_some());
        run.spec = spec;
        Some(request)
    }

    fn submit_line(&mut self, snapshot: &Snapshot, language: Language) -> Option<Request> {
        let request = self.read_line(snapshot, language);
        self.is_typed = true;
        request
    }

    fn read_line(&mut self, snapshot: &Snapshot, language: Language) -> Option<Request> {
        if is_saying(&self.text) {
            self.clear();
            self.foams = true;
            return None;
        }
        let text = self.text.trim();
        if text.is_empty() {
            let spec = *self.repeatable(snapshot)?;
            if let Some(word) = self.last_variant {
                self.set_text(word.to_owned(), Cursor::End);
                return self.run_line_with(snapshot, language, Some(Asks::Repeat));
            }
            let is_told = self
                .last_told
                .as_object()
                .is_some_and(|own| !own.is_empty());
            if is_told && input::is_put_on_plan(spec.id) {
                let told = self.last_told.clone();
                return self.start_told_with(spec, &told, Asks::Repeat, snapshot);
            }
            return self.start_with(spec, Some(Asks::Repeat), snapshot);
        }
        if self.highlight.is_none()
            && let Some(paste) = pasting(text, snapshot)
        {
            return self.start(paste, snapshot);
        }
        let exact = input::find(&snapshot.specs, text, language).is_some();
        if snapshot.has_plan && self.highlight.is_none() {
            if let Some((word, id)) = input::plan_word(text)
                && let Some(spec) = snapshot.spec(id)
            {
                return self.start_sheet_word(*spec, word, snapshot);
            }
            let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
            let (meant, is_word) = input::on_plan(&snapshot.specs, word);
            // `maß nehmen` is a word of its own.
            let known = input::command(&snapshot.specs, text, language);
            let is_longer = known.is_some_and(|(_, end)| end > word.len());
            if let Some(spec) = meant.first().filter(|_| is_word && !is_longer || !exact) {
                if rest.is_empty() {
                    return self.start_by(*spec, "", snapshot, language);
                }
                let has_other = known.is_some();
                let line = (is_word && !is_longer)
                    .then(|| {
                        let typed = (word, rest);
                        input::line_on_plan(spec, typed, has_other, &snapshot.specs, language)
                    })
                    .flatten();
                if let Some(line) = line {
                    self.set_text(line, Cursor::End);
                    return self.run_line(snapshot, language);
                }
            }
        }
        if !exact || self.highlight.is_some() {
            let chosen = self.highlight.unwrap_or(0);
            let suggestions = self.suggestions(snapshot, language);
            match suggestions.get(chosen) {
                Some(Suggestion::Command(spec, word)) => {
                    let waits = || waits_for_more(spec, text, &snapshot.specs, language);
                    if self.highlight.is_none()
                        && let Some(message) = waits()
                    {
                        self.complain(message);
                        return None;
                    }
                    return self.start_by(*spec, word, snapshot, language);
                }
                Some(entry @ Suggestion::Unit(_)) if self.highlight.is_some() => {
                    return self.choose(*entry, snapshot, language);
                }
                _ => {}
            }
        }
        let means_roof = ["neigung", "slope"].contains(&input::fold(text).as_str());
        let request = self.run_line(snapshot, language);
        let roof = snapshot.specs.iter().find(|spec| spec.id == "roof.edit");
        // The word measures an angle; who wants another pitch of the roof is told where that is.
        if means_roof && let Some(why) = roof.and_then(|spec| snapshot.blocked(spec)) {
            self.complain(why.clone());
        }
        request
    }

    /// Reads the text as a command with its values.
    pub(super) fn run_line(&mut self, snapshot: &Snapshot, language: Language) -> Option<Request> {
        self.run_line_with(snapshot, language, None)
    }

    fn run_line_with(
        &mut self,
        snapshot: &Snapshot,
        language: Language,
        asks: Option<Asks>,
    ) -> Option<Request> {
        if !snapshot.roofs.is_empty()
            && matches!(
                self.text.trim().to_lowercase().as_str(),
                "zange" | "paired ties"
            )
        {
            return self.paired_ties(snapshot);
        }
        let context = snapshot.context(language, self.last_point);
        match input::line(&snapshot.specs, &self.text, &context) {
            Ok(line) => {
                let (spec, way) = (*line.spec, line.way);
                self.begin(spec, (line.slots, line.given), (way, asks), snapshot)
            }
            Err(error) => {
                self.trouble = Some(error.into());
                None
            }
        }
    }

    /// Reads the text as the answer to the open question.
    pub(super) fn answer_typed(&mut self, snapshot: &Snapshot, language: Language) -> Read {
        let chosen = self
            .highlight
            .and_then(|chosen| self.suggestions(snapshot, language).get(chosen).copied());
        if let (Some(Suggestion::Choice(choice)), Some(ParamKind::Choices(_))) =
            (chosen, self.kind())
        {
            self.toggle_choice(&choice, language);
            return Read::More;
        }
        if let Some(entry @ Suggestion::Unit(_)) = chosen {
            self.choose(entry, snapshot, language);
            return Read::More;
        }
        let context = input::Context {
            pointer: self.pointer,
            ..snapshot.context(language, self.reference())
        };
        let is_empty = self.text.trim().is_empty();
        if self.gives_length_for_start() {
            self.complain(Message::new(
                "The start needs a point, not a length. Click it or type its coordinates.",
                "Der Anfang braucht einen Punkt, keine Länge. Klick ihn an oder gib seine Koordinaten ein.",
            ));
            return Read::Refused;
        }
        if let Some(read) = self.answer_length(snapshot, language) {
            return read;
        }
        if self.pointer.is_none() && matches!(self.held(), (None, Some(_))) {
            self.complain(texts::SHOW_THE_WAY.into());
            return Read::Refused;
        }
        if let Some(message) = self.negative(&context) {
            self.complain(message);
            return Read::Refused;
        }
        if chosen.is_none() && self.answer_elsewhere(&context, snapshot) {
            return Read::Answered;
        }
        if self.kind() == Some(ParamKind::Points) {
            if is_empty
                && let Some(run) = &self.run
                && !run.points.is_empty()
                && let Some(message) = run.missing_point()
            {
                self.complain(message);
                return Read::Refused;
            }
            if is_empty && self.end_points(language) {
                return Read::Answered;
            }
            if is_empty
                && let Some(run) = &self.run
                && run.asks_wall_points()
                && let Some(offer) = run.current().and_then(|own| own.offer.as_ref())
            {
                return self.add_points(&points_of(offer), language);
            }
            if !is_empty {
                return match input::value(ParamKind::Points, &self.text, &context) {
                    Ok(value) => self.add_points(&points_of(&value), language),
                    Err(error) => {
                        self.trouble = Some(error.into());
                        Read::Refused
                    }
                };
            }
        }
        let Some(run) = &mut self.run else {
            return Read::Refused;
        };
        let other_way = run.other_way().filter(|_| run.is_at_fork());
        let is_clicked = self.at_point.on_one_of(&run.elements(snapshot)).is_some();
        let asked = run.current().map(|own| own.param);
        let keeps_end = is_clicked
            && input::has_no_usual_end(&run.spec)
            && asked.is_some_and(|asked| input::asks_for_end(&run.spec, &asked));
        let is_plane_cut = run.spec.id == JOINT_EDIT
            && run
                .questions
                .first()
                .and_then(|q| q.answer.as_ref()?.value.as_ref()?.as_u64())
                .and_then(|id| snapshot.joint(id))
                .is_some_and(|joint| joint.edit_command == "joint.plane_cut");
        let needs = run.current().is_some_and(|question| run.needs(question));
        let sheet_click = run.sheet_click();
        let Some((question, rest)) = run
            .questions
            .get_mut(run.at..)
            .and_then(<[Question]>::split_first_mut)
        else {
            return Read::Refused;
        };
        let is_values = question.part == Part::Joint;
        let param = question.param;
        let kind = param.kind;
        if let Some(answer) = chosen.and_then(|entry| answer_of(entry, snapshot, language)) {
            question.answer = Some(answer);
            return Read::Answered;
        }
        let typed = self.text.trim();
        // The end that was clicked stays.
        if typed.is_empty() && keeps_end {
            return Read::Answered;
        }
        if typed.is_empty() {
            if question.offer.is_none() && needs {
                match other_way {
                    Some(other) => self.go_to(other),
                    None => {
                        let needed = self.needed();
                        self.complain(needed.unwrap_or_else(|| texts::needed(&param, sheet_click)));
                    }
                }
                return Read::Refused;
            }
            question.answer = Some(Answer::accepted(question.offer.clone()));
            return Read::Answered;
        }
        // `80x200` answers this question and the next one.
        let next = rest
            .first_mut()
            .filter(|next| next.param.kind == ParamKind::Length && next.answer.is_none());
        if kind == ParamKind::Length
            && let Some(next) = next
            && let Some((first, second)) = input::pair(typed)
        {
            for (question, at) in [(question, first), (next, second)] {
                let part = typed.get(at).unwrap_or_default().trim();
                match input::value(kind, part, &context) {
                    Ok(value) => question.answer = Some(Answer::typed(part, value)),
                    Err(_) => return Read::Refused,
                }
            }
            return Read::Answered;
        }
        let text = input::new_measure(&run.spec, &self.text).unwrap_or(&self.text);
        match input::told(&snapshot.specs, &run.spec, &param, text, &context) {
            Ok(value) => {
                let by_pointer = matches!(input::held(typed), (Some(_), None) | (None, Some(_)));
                let is_moment =
                    kind == ParamKind::Point && by_pointer || input::goes_by_plane(kind, typed);
                let text = if is_moment {
                    // The pointer and the work plane can be others when the line is run again.
                    format::typed(kind, &value, language)
                } else {
                    typed.to_owned()
                };
                question.answer = Some(Answer::typed(text, value));
                Read::Answered
            }
            Err(error) => {
                if is_plane_cut && is_values && input::is_plane_cut_angle(typed) {
                    self.complain(input::plane_cut_angle_message());
                } else {
                    self.trouble = Some(error.into());
                }
                Read::Refused
            }
        }
    }

    /// Takes a word that is for another question than the open one, see [`input::meant`].
    fn answer_elsewhere(&mut self, context: &input::Context<'_>, snapshot: &Snapshot) -> bool {
        let typed = self.text.trim();
        let run = self.run.as_ref();
        let has_start = run.is_some_and(|run| self.start_on(&run.elements(snapshot)).is_some());
        let Some(run) = &mut self.run else {
            return false;
        };
        let asked = run.current();
        let asked = asked.filter(|asked| asked.part == Part::Command && !typed.is_empty());
        let end = asked.and_then(|asked| input::says_end(&run.spec, &asked.param, typed));
        if let Some(end) = end {
            let mut params = run.spec.params.iter();
            let param = params.find(|param| param.name == end);
            let value = param.and_then(|param| input::param_value(param, typed, context).ok());
            if let Some(value) = value {
                run.put(end, Some(Answer::typed(typed, value)));
                return true;
            }
        }
        if input::is_moving(&run.spec) {
            // At a place that has to be shown, a number and an axis lead to that place.
            let is_place = |asked: &&Question| match asked.param.kind {
                ParamKind::Point => run.needs(asked),
                ParamKind::Elements => input::names_elements(typed) || input::names_ids(typed),
                // A number is as good for how many.
                ParamKind::Length => asked.param.name == "spacing",
                _ => false,
            };
            // That it goes along an axis can still turn out to be from one point to another.
            let is_free = asked.is_some_and(|asked| asked.param.name == "along")
                && run.said("way").is_some_and(|way| way == "distance");
            let said = |name: &str| run.said(name).filter(|_| !is_free || name != "way");
            // `l-625` answers two questions.
            if asked.is_some_and(|asked| !is_place(&asked))
                && let Some(([letters, numbers], letter)) = input::joined(&run.spec, typed, said)
                && let Some((letter, number)) = typed.split_at_checked(letter)
            {
                let answers = [(letters, letter), (numbers, number)];
                let answers = answers.into_iter().filter_map(|(name, word)| {
                    let mut questions = run.questions.iter();
                    let question = questions.find(|question| question.param.name == name)?;
                    let value = input::param_value(&question.param, word, context).ok()?;
                    let value = input::with_sign(&run.spec, &question.param, word, value);
                    Some((name, Answer::typed(word, value)))
                });
                for (name, answer) in answers.collect::<Vec<_>>() {
                    run.answer_as(Some(name), answer, context.language);
                }
                return true;
            }
            let direction =
                asked.and_then(|asked| input::says_direction(&run.spec, &asked.param, typed));
            let place = asked.filter(|asked| !is_place(asked)).and_then(|asked| {
                let name = input::place_of(&run.spec, typed, said)?;
                let name = if name == TO && !has_start && input::lacks_start(&run.spec, said) {
                    FROM
                } else {
                    name
                };
                (name != asked.param.name).then_some(name)
            });
            let place = direction.or(place);
            let mut questions = run.questions.iter();
            let Some(question) = questions.find(|question| Some(question.param.name) == place)
            else {
                return false;
            };
            let word = input::new_measure(&run.spec, typed).unwrap_or(typed);
            let Ok(value) = input::param_value(&question.param, word, context) else {
                return false;
            };
            let answer = Answer::typed(typed, value);
            run.answer_as(place, answer, context.language);
            return true;
        }
        let name = asked.and_then(|asked| {
            input::meant(
                &run.spec,
                Some(&asked.param),
                typed,
                context.pointer.is_some(),
            )
        });
        let mut questions = run.questions.iter_mut();
        let question = questions.find(|question| {
            question.part == Part::Command
                && Some(question.param.name) == name
                && (!question.is_asked() || question.param.kind == ParamKind::Angle)
        });
        let Some(question) = question else {
            return false;
        };
        let Ok(value) = input::value(question.param.kind, typed, context) else {
            return false;
        };
        question.answer = Some(Answer::typed(typed, value));
        run.way = question.way.unwrap_or(run.way);
        true
    }

    /// Goes to the next open question, or hands the command out.
    pub(super) fn advance(&mut self, snapshot: &Snapshot) -> Option<Request> {
        let mut run = self.run.take()?;
        run.anchor = None;
        run.length = None;
        run.back_steps = 0;
        self.settle(&mut run, snapshot);
        extend(&mut run, snapshot);
        let open = |question: &Question| run.is_open(question);
        let ahead = run.questions.iter().skip(run.at).position(open);
        let next = ahead
            .map(|steps| run.at + steps)
            .or_else(|| run.questions.iter().position(open));
        let Some(next) = next else {
            return Some(self.hand_out(run, snapshot));
        };
        run.at = next;
        self.run = Some(run);
        self.set_text(String::new(), Cursor::End);
        None
    }

    /// Where the timber was clicked that a joint cuts. A number that was typed says no place.
    fn guest_at(&self, run: &Run) -> Option<DVec3> {
        let mut questions = run.questions.iter();
        let guest = questions.find(|question| question.param.name == input::GUEST)?;
        let answer = guest.answer.as_ref()?;
        let id = answer.value.as_ref()?.as_u64()?;
        let clicked = run.guest_at.filter(|(own, _)| *own == id);
        let chosen = || {
            self.at_point
                .on_one_of(&[id])
                .filter(|_| answer.text.is_empty())
        };
        clicked.map(|(_, at)| at).or_else(chosen)
    }

    pub(super) fn hand_out(&mut self, run: Run, snapshot: &Snapshot) -> Request {
        let mut params = Map::new();
        // The values of a joint or of a preset.
        let mut nested = Map::new();
        for question in &run.questions {
            let answer = question.answer.as_ref();
            let is_by_click = answer.is_some_and(|answer| answer.implicit);
            if !run.takes(question) || run.is_filled(question) || is_by_click {
                continue;
            }
            let name = question.param.name.to_owned();
            let Some(value) = answer.and_then(|answer| answer.value.clone()) else {
                continue;
            };
            // A value that is typed counts, even if it is the present one: a bolt looks for its timbers again then.
            let is_typed = answer.is_some_and(|answer| !answer.text.is_empty());
            let is_new = is_typed || question.offer.as_ref() != Some(&value);
            match question.part {
                Part::Command => {
                    params.insert(name, value);
                }
                // Of a joint only what is different or typed is sent: that is what one step back takes back.
                Part::Joint if is_new => {
                    nested.insert(name, value);
                }
                Part::Preset => {
                    nested.insert(name, value);
                }
                Part::Switch if is_new => {
                    params.insert(name, value);
                }
                Part::Joint | Part::Switch => {}
            }
        }
        // Which end of the timber somebody clicked last.
        if run.wants_near()
            && let Some(point) = self.at_point.on_one_of(&run.elements(snapshot))
        {
            params.insert(input::NEAR.to_owned(), json!([point.x, point.y, point.z]));
        }
        // Which part of the timber stays: the one that was clicked, for the question or to choose the timber.
        if run.keeps_clicked()
            && let Some(point) = self.guest_at(&run)
        {
            params.insert(input::NEAR.to_owned(), json!([point.x, point.y, point.z]));
        }
        if input::is_of_part(|name| run.said(name))
            && run.said(input::AXES_OF).is_none()
            && let Some(id) = self.part_of_axes(&run, snapshot)
        {
            params.insert(input::AXES_OF.to_owned(), json!(id));
        }
        if matches!(run.spec.id, JOINT_EDIT | PRESET_SAVE) {
            params.insert("params".to_owned(), Value::Object(nested));
        }
        let request = Request {
            id: run.spec.id,
            params: Value::Object(params),
        };
        self.pending = Some(run);
        request
    }
}
