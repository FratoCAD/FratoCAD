//! Points and parts that are picked in the drawing as answers, and what the drawing shows for them.

use frato_command::{Choice, Language, ParamKind, Text};
use frato_geom::DVec3;
use serde_json::{Map, Value, json};

use super::run::{Answer, Question, Read, Request, Run, last_place, list_of};
use super::{Cursor, FROM, Prompt, TO};
use crate::input::{self, Axis, vector};
use crate::snapshot::Snapshot;
use crate::{Pick, Wanted, format, texts};

impl Prompt {
    /// Whether a point is typed, rather than a command.
    pub fn says_point(&self) -> bool {
        input::says_point(self.text.trim())
    }

    /// Takes the point that is typed for something else than a command, counted from this one or from the last point of
    /// a command. `square` is the normal of the work plane.
    pub fn take_point(&mut self, from: Option<DVec3>, square: Option<DVec3>) -> Option<DVec3> {
        match input::point(&self.text, from.or(self.last_point), self.pointer, square) {
            Ok(point) => {
                self.last_point = Some(point);
                self.set_text(String::new(), Cursor::End);
                Some(point)
            }
            Err(error) => {
                self.trouble = Some(error.into());
                None
            }
        }
    }

    /// Whether a list of points has been started.
    pub fn has_points(&self) -> bool {
        self.run.as_ref().is_some_and(|run| !run.points.is_empty())
    }

    /// What the open question asks for.
    pub fn kind(&self) -> Option<ParamKind> {
        let question = self.run.as_ref()?.current()?;
        Some(question.param.kind)
    }

    /// Adds points to the list that is asked for. The first one again closes the outline.
    pub(super) fn add_points(&mut self, points: &[DVec3], language: Language) -> Read {
        let Some(run) = &mut self.run else {
            return Read::Refused;
        };
        for point in points {
            let same = |other: &DVec3| other.distance(*point) < frato_geom::POINT_TOLERANCE;
            if run.points.len() >= 3 && run.points.first().is_some_and(same) {
                self.end_points(language);
                return Read::Answered;
            }
            // Not if it was clicked twice.
            if !run.points.last().is_some_and(same) {
                run.points.push(*point);
            }
        }
        self.set_text(String::new(), Cursor::End);
        Read::More
    }

    /// Makes the points so far the answer. Returns false if there are none.
    pub(super) fn end_points(&mut self, language: Language) -> bool {
        let Some(run) = self.run.as_mut().filter(|run| !run.points.is_empty()) else {
            return false;
        };
        let value = list_of(&std::mem::take(&mut run.points));
        let text = format::typed(ParamKind::Points, &value, language);
        if let Some(question) = run.questions.get_mut(run.at) {
            question.answer = Some(Answer::typed(text, value));
        }
        true
    }

    /// Takes the last point back.
    pub fn drop_point(&mut self) {
        if let Some(run) = &mut self.run {
            run.points.pop();
        }
    }

    /// Adds a choice to the typed list or takes it out again.
    pub(super) fn toggle_choice(&mut self, choice: &Choice, language: Language) {
        let Some(kind @ ParamKind::Choices(choices)) = self.kind() else {
            return;
        };
        let mut keys = self.chosen_keys();
        if keys.contains(&choice.key) {
            keys.retain(|key| *key != choice.key);
        } else {
            keys.push(choice.key);
        }
        let in_order = choices.iter().map(|choice| choice.key);
        let keys: Vec<_> = in_order.filter(|key| keys.contains(key)).collect();
        self.set_text(format::typed(kind, &json!(keys), language), Cursor::End);
    }

    /// The keys of the choices in the typed list, as far as it can be read.
    pub fn chosen_keys(&self) -> Vec<&'static str> {
        let Some(ParamKind::Choices(choices)) = self.kind() else {
            return Vec::new();
        };
        let context = input::Context::default();
        let read = |part: &str| input::value(ParamKind::Choice(choices), part, &context).ok();
        let read: Vec<Value> = self.text.split([',', ';']).filter_map(read).collect();
        let keys = choices.iter().map(|choice| choice.key);
        keys.filter(|key| read.contains(&json!(key))).collect()
    }

    /// Whether whole choices are ticked and nothing else is being typed or marked. Then Tab goes on.
    pub(super) fn has_whole_ticks(&self, language: Language) -> bool {
        let Some(ParamKind::Choices(choices)) = self.kind() else {
            return false;
        };
        let last = self.text.rsplit([',', ';']).next().unwrap_or_default();
        let is_whole = choices.iter().any(|choice| {
            let label = texts::split_label(choice.label.get(language)).0;
            input::same(label, last.trim())
        });
        is_whole && self.highlight.is_none() && self.completing.is_none()
    }

    /// Whoever goes to another question keeps what is ticked here.
    pub(super) fn keep_ticks(&mut self, language: Language) {
        let keys = self.chosen_keys();
        let Some(kind) = self.kind().filter(|_| !keys.is_empty()) else {
            return;
        };
        let Some(run) = &mut self.run else { return };
        let Some(question) = run.questions.get_mut(run.at) else {
            return;
        };
        let value = json!(keys);
        let text = format::typed(kind, &value, language);
        question.answer = Some(Answer::typed(text, value));
    }

    /// Relative points start here: the last point of this command, else of the one before.
    pub fn reference(&self) -> Option<DVec3> {
        let in_run = self.run.as_ref().and_then(|run| {
            let before = run.questions.iter().take(run.at).rev();
            let mut before = before.filter(|question| run.takes(question));
            let answered = |question: &Question| {
                last_place(&question.param, question.answer.as_ref()?.value.as_ref()?)
            };
            let last = run.points.last().copied();
            last.or_else(|| before.find_map(answered))
        });
        in_run.or(self.last_point)
    }

    /// Whether the open question asks for a place, and there is one to start from.
    pub(super) fn is_at_place(&self) -> bool {
        let question = self.run.as_ref().and_then(Run::current);
        let is_place = question.is_some_and(|question| match question.param.kind {
            ParamKind::Point => !input::is_distance(&question.param),
            kind => kind == ParamKind::Points,
        });
        let is_open = self.listing.is_none() && !self.asks_way();
        // A number is by how much a timber is tipped, not how far away the point lies.
        let tips = (self.run.as_ref()).is_some_and(|run| run.spec.id == input::TIP);
        is_place && !tips && is_open && self.reference().is_some()
    }

    /// The axis that the typed text holds the next point to, and how far away it is.
    pub fn held(&self) -> (Option<Axis>, Option<f64>) {
        if self.is_at_place() {
            input::held(&self.text)
        } else {
            (None, None)
        }
    }

    /// The point that Enter takes with what is typed now.
    pub fn target(&self, snapshot: &Snapshot) -> Option<DVec3> {
        let kind = self.kind()?;
        let wants_place = matches!(kind, ParamKind::Point | ParamKind::Points);
        let is_open = self.asks_way() || self.leaves_way_open();
        if !wants_place
            || is_open
            || self.gives_length_for_start()
            || self.wanted() != Wanted::Point
        {
            return None;
        }
        let context = input::Context {
            pointer: self.pointer,
            ..snapshot.context(Language::default(), self.reference())
        };
        let value = input::value(kind, &self.text, &context).ok()?;
        match kind {
            ParamKind::Points => vector(value.as_array()?.last()?),
            _ => vector(&value),
        }
    }

    pub fn wanted(&self) -> Wanted {
        let question = self.run.as_ref().and_then(Run::current);
        if self.measured().is_some() {
            return Wanted::Point;
        }
        if question.is_some_and(|question| input::is_distance(&question.param)) {
            return Wanted::Direction;
        }
        if question.is_some_and(|question| {
            let spec = self.run.as_ref().map(|run| &run.spec);
            spec.is_some_and(|spec| input::clicked_at(spec, &question.param).is_some())
        }) {
            return Wanted::Point;
        }
        if question.is_some_and(|question| input::is_face(&question.param)) {
            return Wanted::Face;
        }
        if question.is_some_and(|question| question.param.name == "aid") {
            return Wanted::Aid;
        }
        if question.is_some_and(|question| question.param.name == input::ASSEMBLY) {
            return Wanted::Element;
        }
        match question.map(|question| question.param.kind) {
            Some(ParamKind::Point | ParamKind::Points) => Wanted::Point,
            Some(ParamKind::Direction) => Wanted::Direction,
            Some(ParamKind::Element) => Wanted::Element,
            Some(ParamKind::Elements) => Wanted::Elements,
            Some(ParamKind::Joint) => Wanted::Joint,
            _ => Wanted::Nothing,
        }
    }

    /// Takes something clicked in the model as the answer. Returns false if nobody asked for it.
    pub fn pick(
        &mut self,
        pick: Pick,
        snapshot: &Snapshot,
        language: Language,
    ) -> (bool, Option<Request>) {
        self.close_list();
        // A click that shows the way takes the length in the field, as Enter does.
        if matches!(pick, Pick::Point(_) | Pick::Axis(_)) && self.is_two_ways(language) {
            return (true, None);
        }
        if let Some(request) = self.pick_for_timber(pick, snapshot, language) {
            return (true, request);
        }
        let wanted = self.wanted();
        if let Pick::Point(point) = pick
            && self.kind() == Some(ParamKind::Points)
            && point.is_finite()
        {
            let is_closed = self.add_points(&[point], language) == Read::Answered;
            let request = if is_closed {
                self.advance(snapshot)
            } else {
                None
            };
            return (true, request);
        }
        if let Pick::Axis(axis) = pick {
            return self.pick_axis(axis, snapshot, language);
        }
        let Some(run) = &mut self.run else {
            return (false, None);
        };
        if let Pick::Edge(ends) = pick {
            let asked = run.current().map(|own| own.param);
            let is_axis = asked.is_some_and(|own| input::asks_turn_axis(&run.spec, &own));
            let [start, end] = ends;
            let way = end - start;
            if !is_axis || !way.is_finite() || way.length() < frato_geom::POINT_TOLERANCE {
                return (false, None);
            }
            // An edge has no beginning. So that a turn goes the same way on every edge, its axis points along X, Y or Z,
            // whichever it follows most: seen from above, upright edges turn anticlockwise.
            let most = way.to_array().into_iter().rev();
            let most = most.fold(0.0, |most: f64, own| {
                if own.abs() > most.abs() + frato_geom::POINT_TOLERANCE {
                    own
                } else {
                    most
                }
            });
            let ends = if most < 0.0 { [end, start] } else { ends };
            for (name, point) in [FROM, TO].into_iter().zip(ends) {
                let value = json!(point.to_array());
                let text = format::typed(ParamKind::Point, &value, language);
                run.answer_as(Some(name), Answer::typed(text, value), language);
            }
            run.took_edge = true;
            self.set_text(String::new(), Cursor::End);
            return (true, self.advance(snapshot));
        }
        if let Pick::Construction(id) = pick {
            let roof = snapshot.roof_of(id).filter(|_| run.is_at_fork());
            let numbers = roof.and_then(|roof| {
                let is_number = |question: &&mut Question| question.param.name == input::ROOF;
                let question = run.questions.iter_mut().find(is_number)?;
                Some((question, roof.number))
            });
            let Some((question, number)) = numbers else {
                return (false, None);
            };
            question.answer = Some(Answer::typed(number.to_string(), json!(number)));
            run.way = question.way.unwrap_or(run.way);
            return (true, self.advance(snapshot));
        }
        if let Pick::Point(point) = pick
            && point.is_finite()
            && let Some(name) =
                (run.current()).and_then(|own| input::clicked_at(&run.spec, &own.param))
        {
            if name == input::NEAR {
                // If it lies at a timber that is meant, the window has made it the active point.
                let is_there = self.at_point.on_one_of(&run.elements(snapshot)).is_some();
                if self.active_point != Some(point) || !is_there {
                    self.complain(texts::AT_NONE.into());
                    return (true, None);
                }
                let asked = run.current().map(|own| own.param);
                if asked.is_some_and(|asked| input::offers_end(&run.spec, &asked)) {
                    let end = self.at_point.agreed(&run.elements(snapshot));
                    let end = end.map(|end| json!(end.key()));
                    run.put(input::END, Some(Answer::accepted(end)));
                } else if !input::has_no_usual_end(&run.spec) {
                    run.put(input::END, Some(Answer::accepted(None)));
                }
                return (true, self.advance(snapshot));
            }
            let has_start = self.at_point.start_on(&run.elements(snapshot)).is_some();
            let lacks_start = !has_start && input::lacks_start(&run.spec, |name| run.said(name));
            let name = if name == TO && lacks_start {
                FROM
            } else {
                name
            };
            // The first of two points, whatever was asked.
            let value = json!([point.x, point.y, point.z]);
            let text = format::typed(ParamKind::Point, &value, language);
            let asked = run.current().map(|own| own.param);
            run.took_side = asked.is_some_and(|asked| input::is_side_usual(&run.spec, &asked));
            run.answer_as(Some(name), Answer::typed(text, value), language);
            return (true, self.advance(snapshot));
        }
        if let (Pick::Face(point, normal), Wanted::Face) = (pick, wanted) {
            let answer = |kind, at: DVec3| {
                let value = json!([at.x, at.y, at.z]);
                Answer::typed(format::typed(kind, &value, language), value)
            };
            run.put(input::ON_FACE, Some(answer(ParamKind::Point, point)));
            let direction = answer(ParamKind::Direction, normal);
            if let Some(question) = run.questions.get_mut(run.at) {
                question.answer = Some(direction);
            }
            return (true, self.advance(snapshot));
        }
        // Which part of the timber stays depends on where it was clicked.
        let pick = match pick {
            Pick::ElementAt(id, at) => {
                let asks_guest = run
                    .current()
                    .is_some_and(|question| question.param.name == input::GUEST);
                if asks_guest && at.is_finite() {
                    run.guest_at = Some((id, at));
                }
                Pick::Element(id)
            }
            other => other,
        };
        let asks_assembly = run
            .current()
            .is_some_and(|question| question.param.name == input::ASSEMBLY);
        let value = match (pick, wanted) {
            (Pick::Point(point), Wanted::Point) if point.is_finite() => {
                json!([point.x, point.y, point.z])
            }
            (Pick::Point(point), Wanted::Direction) if point.is_finite() => {
                let Some(anchor) = run.anchor else {
                    run.anchor = Some(point);
                    self.set_text(String::new(), Cursor::End);
                    return (true, None);
                };
                let step = point - anchor;
                if step.length() < frato_geom::POINT_TOLERANCE {
                    return (true, None);
                }
                json!([step.x, step.y, step.z])
            }
            (Pick::Element(id), Wanted::Element) if asks_assembly => {
                let Some(assembly) = snapshot.assembly_of(id) else {
                    self.complain(texts::NOT_IN_ASSEMBLY.into());
                    return (true, None);
                };
                json!(assembly)
            }
            (Pick::Element(id), Wanted::Element) if snapshot.element(id).is_some() => json!(id),
            (Pick::Joint(id), Wanted::Joint) if snapshot.joint(id).is_some() => json!(id),
            (Pick::Aid(id), Wanted::Aid) if snapshot.aid(id).is_some() => json!(id),
            (Pick::Element(id), Wanted::Elements) if snapshot.element(id).is_some() => {
                self.toggle(id, snapshot, language);
                return (true, None);
            }
            _ => return (false, None),
        };
        if let Some(question) = run.questions.get_mut(run.at) {
            let text = format::typed(question.param.kind, &value, language);
            question.answer = Some(Answer::typed(text, value));
        }
        (true, self.advance(snapshot))
    }

    /// Takes a text that was written on a plan as the answer.
    pub fn take_text(&mut self, text: &str, snapshot: &Snapshot) -> Option<Request> {
        let run = self.run.as_mut()?;
        let question = run.questions.get_mut(run.at);
        let question = question.filter(|own| own.param.kind == ParamKind::Text)?;
        // A line of the history has no room for a second one.
        question.answer = Some(Answer::typed(text.replace('\n', "\\n"), json!(text)));
        self.advance(snapshot)
    }

    /// The letter of the axis, typed by a click: the answer where it can be one, else the next point is held
    /// to it.
    fn pick_axis(
        &mut self,
        axis: Axis,
        snapshot: &Snapshot,
        language: Language,
    ) -> (bool, Option<Request>) {
        let letter = axis.name().to_lowercase();
        let run = self.run.as_ref();
        let answers = run.is_some_and(|run| {
            let asked = run.current().map(|own| &own.param);
            asked.is_some_and(|own| {
                own.kind == ParamKind::Direction || input::takes_axis(&run.spec, own)
            })
        });
        if !answers && !self.is_at_place() {
            return (false, None);
        }
        self.set_text(letter, Cursor::End);
        let is_answer = answers && self.answer_typed(snapshot, language) == Read::Answered;
        let request = if is_answer {
            self.advance(snapshot)
        } else {
            None
        };
        (true, request)
    }

    /// Adds an element to the typed list or takes it out again.
    fn toggle(&mut self, id: u64, snapshot: &Snapshot, language: Language) {
        let context = snapshot.context(language, None);
        let mut ids: Vec<Value> = input::value(ParamKind::Elements, &self.text, &context)
            .ok()
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default();
        let before = ids.len();
        ids.retain(|other| *other != json!(id));
        if ids.len() == before {
            ids.push(json!(id));
        }
        let text = format::typed(ParamKind::Elements, &Value::Array(ids), language);
        self.set_text(text, Cursor::End);
    }

    /// The point the next one is drawn from: the first of two, or the last one of a list.
    pub fn anchor(&self) -> Option<DVec3> {
        let run = self.run.as_ref()?;
        run.anchor.or(run.points.last().copied())
    }

    /// The command with what Enter would tell it now: the answers, what is typed at this moment, and for the rest what
    /// is offered. With it the parameter that is still asked for. Only for a timber that is being drawn.
    pub fn ahead(
        &self,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<(Request, Option<&'static str>)> {
        let is_empty = self.text.trim().is_empty();
        let id = match &self.run {
            Some(run) => run.spec.id,
            None if is_empty => return None,
            None => input::command(&snapshot.specs, &self.text, language)?.0.id,
        };
        if !input::TIMBERS.contains(&id) {
            return None;
        }
        let mut next = self.clone();
        next.highlight = None;
        let request = if next.run.is_none() {
            next.run_line(snapshot, language)
        } else if next.answer_ahead(is_empty, snapshot, language) {
            next.advance(snapshot)
        } else {
            None
        };
        if let Some(request) = request {
            return Some((request, None));
        }
        let mut params = next.answers(snapshot);
        let run = next.run?;
        let offered = run
            .questions
            .iter()
            .filter(|own| own.answer.is_none() && run.takes(own) && !run.is_filled(own));
        for question in offered {
            if let (Some(all), Some(offer)) = (params.as_object_mut(), &question.offer) {
                all.insert(question.param.name.to_owned(), offer.clone());
            }
        }
        let asked = run.current().map(|question| question.param.name);
        Some((Request { id, params }, asked))
    }

    /// Takes what is typed at this moment, with the direction that is marked for a length.
    fn answer_ahead(&mut self, is_empty: bool, snapshot: &Snapshot, language: Language) -> bool {
        let had_way = self.asks_way();
        if is_empty && !had_way {
            return false;
        }
        let mut read = self.answer_typed(snapshot, language);
        if read != Read::Answered && self.asks_way() {
            self.text.clear();
            read = self.answer_typed(snapshot, language);
        }
        read == Read::Answered
    }

    /// Where the width of the timber goes that is being drawn, and how it goes to the other side.
    pub fn width_side(&self) -> Option<Text> {
        let run = self.run.as_ref()?;
        let asked = run.current()?.param.name;
        if run.spec.id != input::BEAM
            || !matches!(asked, "end" | "width")
            || run.said("up").is_some()
        {
            return None;
        }
        let point = |name: &str| run.said(name).and_then(vector);
        let way = point("start").zip(point("end"));
        let way = way.map(|(start, end)| end - start);
        let upright = way.filter(|way| way.truncate().length() < frato_geom::POINT_TOLERANCE);
        Some(match upright {
            Some(way) if way.z < 0.0 => texts::WIDTH_OF_POST_DOWN,
            Some(_) => texts::WIDTH_OF_POST,
            None if way.is_none() && run.usual_axis() == Axis::Z => texts::WIDTH_OF_POST,
            None => texts::WIDTH_LEFT,
        })
    }

    /// The answers so far, as the session would get them. Of the open question, the elements and
    /// points that are collected already.
    pub fn answers(&self, snapshot: &Snapshot) -> Value {
        let Some(run) = &self.run else {
            return json!({});
        };
        let questions = run.questions.iter().filter(|question| run.takes(question));
        let given = questions.filter_map(|question| {
            let answer = question.answer.as_ref().filter(|answer| !answer.implicit)?;
            let value = answer.value.clone()?;
            Some((question.param.name.to_owned(), value))
        });
        let mut given: Map<String, Value> = given.collect();
        if let Some(question) = run.current() {
            let context = snapshot.context(Language::default(), None);
            let collected = match question.param.kind {
                ParamKind::Points if !run.points.is_empty() => Some(list_of(&run.points)),
                kind @ ParamKind::Elements => input::value(kind, &self.text, &context).ok(),
                _ => None,
            };
            if let Some(value) = collected {
                given.insert(question.param.name.to_owned(), value);
            }
        }
        Value::Object(given)
    }
}
