//! What is asked while a timber is drawn step by step: its end or its length, the direction of a length, and its width
//! and height by a click. A whole line never comes here.

use frato_command::{Language, Message, ParamKind, ParamSpec};
use frato_geom::{DVec3, POINT_TOLERANCE};
use serde_json::{Value, json};

use super::run::{Answer, Part, Read, Request, Run};
use super::{Cursor, Prompt};
use crate::input::{self, Axis, Measure, vector};
use crate::snapshot::Snapshot;
use crate::{Hold, Pick, format, texts};

/// Timbers of these names stand.
const UPRIGHT: [&str; 7] = [
    "Stiel", "Ständer", "Pfosten", "Stütze", "Post", "Stud", "Column",
];

/// A length that was told where the end of a timber is asked for. Its direction is the next question.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Length {
    pub(super) value: f64,
    /// The direction that Enter takes.
    pub marked: Axis,
    /// Available only for a wall: a perpendicular to the previous side, and the free pointer direction.
    across: Option<DVec3>,
    towards: Option<DVec3>,
}

impl Length {
    fn end(self, start: DVec3, way: DVec3) -> DVec3 {
        // Adding zero turns -0 into 0.
        start + way * self.value + DVec3::ZERO
    }
}

/// The unit vector of an axis of the drawing.
fn unit(axis: Axis) -> DVec3 {
    match axis {
        Axis::X => DVec3::X,
        Axis::Y => DVec3::Y,
        Axis::Z | Axis::Square => DVec3::Z,
    }
}

/// The axis that the way runs along, and whether it runs against it.
fn axis_of(way: DVec3) -> Option<(Axis, bool)> {
    [Axis::X, Axis::Y, Axis::Z].into_iter().find_map(|axis| {
        let along = way.dot(unit(axis));
        let is_beside = (way - unit(axis) * along).length() > POINT_TOLERANCE;
        (!is_beside).then_some((axis, along < 0.0))
    })
}

/// The axis that the way is nearest to.
fn nearest_axis(way: DVec3) -> (Axis, bool) {
    let along = |axis: Axis| way.dot(unit(axis));
    let mut nearest = Axis::X;
    for axis in [Axis::Y, Axis::Z] {
        if along(axis).abs() > along(nearest).abs() {
            nearest = axis;
        }
    }
    (nearest, along(nearest) < 0.0)
}

impl Run {
    /// Whether the end of a new timber is asked for.
    pub fn asks_timber_end(&self) -> bool {
        input::draws_timber(&self.spec)
            && self
                .current()
                .is_some_and(|own| own.part == Part::Command && own.param.name == "end")
    }

    fn asks_wall_end(&self) -> bool {
        input::draws_wall(&self.spec)
            && self.current().is_some_and(|own| {
                own.param.name == "end" && self.said("start").is_some()
                    || own.param.name == "points" && !self.points.is_empty()
            })
    }

    pub(super) fn asks_wall_points(&self) -> bool {
        input::draws_wall(&self.spec)
            && self
                .current()
                .is_some_and(|own| own.param.kind == ParamKind::Points)
    }

    fn along_length(&self) -> bool {
        self.asks_timber_end() || self.asks_wall_end()
    }

    /// The direction that a timber of this name has most of the time.
    pub(super) fn usual_axis(&self) -> Axis {
        let mut questions = self.questions.iter();
        let name = questions.find(|own| own.param.name == "name");
        let name = name.and_then(|own| match &own.answer {
            Some(answer) => answer.value.as_ref(),
            None => own.offer.as_ref(),
        });
        let name = name.and_then(Value::as_str).unwrap_or_default();
        if UPRIGHT.iter().any(|own| input::same(own, name)) {
            Axis::Z
        } else {
            Axis::X
        }
    }
}

impl Prompt {
    /// The axis that is marked while the direction of a length is asked for.
    pub fn marked_axis(&self) -> Option<Axis> {
        let length = self.run.as_ref()?.length?;
        self.listing.is_none().then_some(length.marked)
    }

    pub(super) fn asks_way(&self) -> bool {
        self.marked_axis().is_some()
    }

    pub fn wall_way(&self) -> bool {
        self.run.as_ref().is_some_and(Run::asks_wall_end)
    }

    pub fn way_axes(&self) -> &'static [Axis] {
        if !self.wall_way() {
            return &[Axis::X, Axis::Y, Axis::Z];
        }
        let across = self.run.as_ref().and_then(|run| run.length?.across);
        if across.is_some() {
            &[Axis::X, Axis::Y, Axis::Square]
        } else {
            &[Axis::X, Axis::Y]
        }
    }

    pub fn has_pointer_way(&self) -> bool {
        self.run
            .as_ref()
            .and_then(|run| run.length?.towards)
            .is_some()
    }

    /// Marks another direction: the timber in the view goes there.
    pub fn mark(&mut self, axis: Axis) {
        if !self.way_axes().contains(&axis) {
            return;
        }
        let length = self.run.as_mut().and_then(|run| run.length.as_mut());
        if let Some(length) = length
            && length.marked != axis
        {
            length.marked = axis;
            self.set_text(String::new(), Cursor::End);
        }
    }

    /// Marks the direction after the marked one, or the one before it. False if none is asked for.
    pub(super) fn mark_next(&mut self, is_forward: bool) -> bool {
        let Some(marked) = self.marked_axis() else {
            return false;
        };
        let axes = self.way_axes();
        if let Some(at) = axes.iter().position(|axis| *axis == marked) {
            let step = if is_forward { 1 } else { axes.len() - 1 };
            if let Some(next) = axes.get((at + step) % axes.len()) {
                self.mark(*next);
            }
        }
        true
    }

    /// The number that is typed for the end of a timber: its length, as no axis was typed with it.
    fn bare_length(&self) -> Option<f64> {
        let run = self.run.as_ref()?;
        if !run.along_length() || !self.is_at_place() {
            return None;
        }
        match input::held(&self.text) {
            (None, length) => length,
            _ => None,
        }
    }

    /// Whether the typed number leaves the direction open. The pointer says it only where it is caught at a point:
    /// anywhere else the timber would lie askew.
    pub(super) fn leaves_way_open(&self) -> bool {
        self.bare_length().is_some() && self.caught_way().is_none()
    }

    pub(super) fn gives_length_for_start(&self) -> bool {
        self.run.as_ref().is_some_and(|run| {
            (input::draws_timber(&run.spec) || input::draws_wall(&run.spec))
                && run.points.is_empty()
                && run
                    .current()
                    .is_some_and(|own| input::is_start(&run.spec, &own.param))
                && matches!(input::held(&self.text), (None, Some(_)))
        })
    }

    fn is_caught(&self) -> bool {
        matches!(self.hold, Hold::Point | Hold::Origin)
    }

    /// From the start of the timber to the point where the pointer is caught.
    fn caught_way(&self) -> Option<DVec3> {
        let pointer = self.pointer.filter(|_| self.is_caught())?;
        self.way_to(pointer)
    }

    fn way_to(&self, point: DVec3) -> Option<DVec3> {
        let way = point - self.reference()?;
        (way.length() > POINT_TOLERANCE).then(|| way.normalize())
    }

    /// Reads the text where a length or its direction is asked for. `None` if it is something else.
    pub(super) fn answer_length(
        &mut self,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Read> {
        if self.is_two_ways(language) {
            return Some(Read::Refused);
        }
        if self.asks_way() {
            return Some(match self.way_said(snapshot) {
                Ok(way) => self.take_way(way, language),
                Err(trouble) => {
                    self.trouble = Some(trouble.into());
                    Read::Refused
                }
            });
        }
        if self.wall_way()
            && let Some((length, angle)) = self.text.split_once('<')
            && let (Ok(length), Ok(angle)) = (
                input::number(length, Measure::Length),
                input::number(angle, Measure::Angle),
            )
        {
            let way = DVec3::new(angle.cos(), angle.sin(), 0.0);
            if self.ask_way(length) == Read::More {
                return Some(self.take_way(way, language));
            }
            return Some(Read::Refused);
        }
        let value = self.bare_length().filter(|_| self.leaves_way_open())?;
        Some(self.ask_way(value))
    }

    /// Says both readings of `2.400` where a length is asked for, and leaves the question open.
    pub(super) fn is_two_ways(&mut self, language: Language) -> bool {
        let run = self.run.as_ref();
        let takes_length = run.is_some_and(|run| match self.kind() {
            Some(ParamKind::Length | ParamKind::Point | ParamKind::Points) => true,
            Some(ParamKind::Direction | ParamKind::Choice(_) | ParamKind::Elements) => {
                input::is_moving(&run.spec)
            }
            _ => false,
        });
        let is_typed = takes_length && self.highlight.is_none();
        let error = is_typed.then(|| input::two_readings(&self.text, language));
        let Some(error) = error.flatten() else {
            return false;
        };
        self.trouble = Some(error.into());
        true
    }

    fn ask_way(&mut self, value: f64) -> Read {
        if value.abs() < POINT_TOLERANCE {
            self.complain(texts::NO_LENGTH.into());
            return Read::Refused;
        }
        let wall = self.wall_way();
        let towards = if wall {
            self.pointer
                .zip(self.reference())
                .and_then(|(pointer, start)| (pointer - start).truncate().try_normalize())
                .map(|way| way.extend(0.0))
        } else {
            None
        };
        if let Some(run) = &mut self.run {
            let mut last = run.points.iter().rev();
            let across = last.next().zip(last.next()).and_then(|(end, start)| {
                let across = DVec3::Z.cross(end - start).try_normalize()?;
                let other_side = towards.is_some_and(|own| own.dot(across) < 0.0);
                Some(if other_side { -across } else { across })
            });
            let marked = if across.is_some() {
                Axis::Square
            } else if wall {
                nearest_axis(towards.unwrap_or(DVec3::X)).0
            } else {
                run.usual_axis()
            };
            run.length = Some(Length {
                value,
                marked,
                across,
                towards,
            });
        }
        self.set_text(String::new(), Cursor::End);
        Read::More
    }

    /// The axis whose button Enter presses now, with a letter that is typed.
    pub fn shown_axis(&self, snapshot: &Snapshot) -> Option<Axis> {
        if self.text.trim().is_empty() {
            return self.marked_axis();
        }
        self.marked_axis()?;
        axis_of(self.way_said(snapshot).ok()?).map(|(axis, _)| axis)
    }

    /// The direction that Enter takes now, as a unit vector.
    fn way_said(&self, snapshot: &Snapshot) -> Result<DVec3, input::InputError> {
        let length = self.run.as_ref().and_then(|run| run.length);
        let marked = self
            .marked_axis()
            .map_or(DVec3::X, |axis| self.way_axis(axis));
        match self.text.trim() {
            "" | "+" => Ok(marked),
            "-" | "−" => Ok(-marked),
            typed
                if self.wall_way()
                    && ["to pointer", "zum Zeiger"]
                        .iter()
                        .any(|name| input::same(name, typed)) =>
            {
                length.and_then(|own| own.towards).ok_or_else(|| {
                    input::InputError::new(
                        0..typed.len(),
                        texts::SHOW_THE_WAY.en,
                        texts::SHOW_THE_WAY.de,
                    )
                })
            }
            _ => {
                let direction = input::direction(&self.text, snapshot.square);
                if self.run.as_ref().is_some_and(Run::asks_wall_points)
                    && !matches!(&direction, Ok(way) if way.z.abs() <= POINT_TOLERANCE)
                {
                    return Err(input::InputError::new(
                        0..self.text.len(),
                        "Give X, Y or a horizontal direction such as 1;1;0",
                        "Gib X, Y oder eine waagerechte Richtung wie 1;1;0 an",
                    ));
                }
                let way = direction?;
                if self.wall_way() && way.z.abs() > POINT_TOLERANCE {
                    return Err(input::InputError::new(
                        0..self.text.len(),
                        "A wall needs a horizontal direction",
                        "Eine Wand braucht eine waagerechte Richtung",
                    ));
                }
                Ok(way.try_normalize().unwrap_or(marked))
            }
        }
    }

    /// Shows the wall segment that Enter will place, not the ray to the free pointer.
    pub(crate) fn wall_direction_line(&self, snapshot: &Snapshot) -> Option<(DVec3, DVec3)> {
        if !self.wall_way() || !self.asks_way() {
            return None;
        }
        let length = self.run.as_ref()?.length?;
        let start = self.reference()?;
        Some((start, length.end(start, self.way_said(snapshot).ok()?)))
    }

    /// Ends the timber at its length in this direction.
    fn take_way(&mut self, way: DVec3, language: Language) -> Read {
        let start = self.reference();
        let run = self.run.as_mut();
        let (Some(start), Some(run)) = (start, run) else {
            return Read::Refused;
        };
        let Some(length) = run.length.take() else {
            return Read::Refused;
        };
        let end = length.end(start, way);
        if run.asks_wall_end()
            && run
                .current()
                .is_some_and(|own| own.param.kind == ParamKind::Points)
        {
            return self.add_points(&[end], language);
        }
        let value = json!([end.x, end.y, end.z]);
        let text = match axis_of(way) {
            Some((axis, is_back)) => {
                let signed = if is_back { -length.value } else { length.value };
                let signed = format::typed(ParamKind::Length, &json!(signed), language);
                format!("{}{signed}", axis.name().to_lowercase())
            }
            None => format::typed(ParamKind::Point, &value, language),
        };
        if let Some(question) = run.questions.get_mut(run.at) {
            question.answer = Some(Answer::typed(text, value));
        }
        Read::Answered
    }

    /// Takes the direction whose button was clicked.
    pub fn choose_way(
        &mut self,
        axis: Axis,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        if !self.way_axes().contains(&axis) {
            return None;
        }
        self.take_and_advance(self.button_way(axis, snapshot), snapshot, language)
    }

    fn way_axis(&self, axis: Axis) -> DVec3 {
        let along = unit(axis);
        if let Some(length) = self.run.as_ref().and_then(|run| run.length) {
            if axis == Axis::Square {
                return length.across.unwrap_or(along);
            }
            if length.towards.is_some_and(|way| way.dot(along) < 0.0) {
                return -along;
            }
        }
        along
    }

    fn with_way_sign(&self, way: DVec3) -> DVec3 {
        if self.text.trim().starts_with(['-', '−']) {
            -way
        } else {
            way
        }
    }

    /// Only the button matching the typed direction takes its sign from Enter.
    fn button_way(&self, axis: Axis, snapshot: &Snapshot) -> DVec3 {
        if !self.text.trim().is_empty()
            && let Ok(way) = self.way_said(snapshot)
            && axis_of(way).is_some_and(|(typed, _)| typed == axis)
        {
            return way;
        }
        self.with_way_sign(self.way_axis(axis))
    }

    pub(crate) fn way_button_name(&self, axis: Axis, snapshot: &Snapshot) -> &'static str {
        let way = self.button_way(axis, snapshot);
        match (axis, way.dot(unit(axis)) < 0.0) {
            (Axis::X, true) => "−X",
            (Axis::Y, true) => "−Y",
            (Axis::Z, true) => "−Z",
            _ => axis.name(),
        }
    }

    pub fn choose_pointer_way(
        &mut self,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        let direction = self.run.as_ref()?.length?.towards?;
        self.take_and_advance(direction, snapshot, language)
    }

    fn take_and_advance(
        &mut self,
        way: DVec3,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Request> {
        match self.take_way(way, language) {
            Read::Answered => self.advance(snapshot),
            Read::More | Read::Refused => None,
        }
    }

    /// Takes a click while a length waits for its direction, or where a click measures the width or the height. `None` if
    /// it is for something else.
    pub(super) fn pick_for_timber(
        &mut self,
        pick: Pick,
        snapshot: &Snapshot,
        language: Language,
    ) -> Option<Option<Request>> {
        if let Pick::Axis(axis) = pick {
            if self.leaves_way_open() {
                self.answer_length(snapshot, language);
            }
            let is_fixed = self.asks_way() && self.way_axes().contains(&axis);
            return is_fixed.then(|| {
                // An axis on the viewport cross is an explicit choice, not the pointer preset.
                let way = if axis == Axis::Square {
                    self.way_axis(axis)
                } else {
                    unit(axis)
                };
                self.take_and_advance(self.with_way_sign(way), snapshot, language)
            });
        }
        let Pick::Point(point) = pick else {
            return None;
        };
        if !point.is_finite() {
            return None;
        }
        if self.asks_way() {
            let way = self.way_to(point).and_then(|way| {
                if self.wall_way() {
                    way.truncate().try_normalize().map(|one| one.extend(0.0))
                } else {
                    (self.is_caught() || axis_of(way).is_some()).then_some(way)
                }
            });
            let Some(way) = way else {
                self.complain(texts::CHOOSE_A_WAY.into());
                return Some(None);
            };
            return Some(self.take_and_advance(way, snapshot, language));
        }
        if self.leaves_way_open() {
            self.answer_length(snapshot, language);
            return Some(None);
        }
        let (start, way) = self.measured()?;
        // What is typed goes before where the pointer is, as at the end of a timber.
        if !self.text.trim().is_empty() {
            return Some(match self.answer_typed(snapshot, language) {
                Read::Answered => self.advance(snapshot),
                Read::More | Read::Refused => None,
            });
        }
        if self.hold == Hold::Blind {
            let asked = self.run.as_ref()?.current()?;
            self.complain(texts::looks_along(&asked.param));
            return Some(None);
        }
        let size = (point - start).dot(way);
        // Nobody clicks into the open to a hundredth of a millimetre.
        let size = if self.is_caught() {
            (size * 1e6).round() / 1e6
        } else {
            size.round()
        };
        if size <= 0.0 {
            let asked = self.run.as_ref()?.current()?.param;
            self.complain(self.beside(&asked, way, size < 0.0));
            return Some(None);
        }
        let run = self.run.as_mut()?;
        let question = run.questions.get_mut(run.at)?;
        let value = json!(size);
        let text = format::typed(ParamKind::Length, &value, language);
        question.answer = Some(Answer::typed(text, value));
        Some(self.advance(snapshot))
    }

    /// Where the width or the height that is asked for begins, and in which direction it goes. Both follow from the two
    /// ends just as in the session, where `beam_frame` says it.
    pub fn measured(&self) -> Option<(DVec3, DVec3)> {
        let asked = self.run.as_ref()?.current();
        self.measured_for(asked.filter(|own| own.part == Part::Command)?.param.name)
    }

    fn measured_for(&self, name: &str) -> Option<(DVec3, DVec3)> {
        let run = self.run.as_ref()?;
        let is_width = match name {
            "width" => true,
            "height" => false,
            _ => return None,
        };
        if run.spec.id != input::BEAM || self.listing.is_some() {
            return None;
        }
        let said = |name: &str| run.said(name).and_then(vector);
        let start = said("start")?;
        let along = (said("end")? - start).try_normalize()?;
        let along = match run.said("pitch").and_then(Value::as_f64) {
            Some(pitch) => along * pitch.cos() + DVec3::Z * pitch.sin(),
            None => along,
        };
        let up = said("up");
        let mut width = up.unwrap_or(DVec3::Z).cross(along);
        if up.is_none() && width.length() < 1e-9 {
            width = DVec3::Y.cross(along);
        }
        let width = width.try_normalize()?;
        let way = if is_width { width } else { along.cross(width) };
        Some((start, way))
    }

    /// What to say to a width or a height that leads nowhere, or to the wrong side: where it goes, and what to do.
    fn beside(&self, param: &ParamSpec, way: DVec3, is_behind: bool) -> Message {
        let run = self.run.as_ref();
        let has_up = run.is_some_and(|run| run.said("up").is_some());
        let side = match axis_of(way) {
            Some(axis) => texts::along_axis(axis),
            None if has_up => texts::roughly_along(nearest_axis(way)),
            None if param.name == "width" => texts::TO_THE_LEFT.into(),
            None => texts::UPWARDS.into(),
        };
        texts::beside(param, &side, is_behind)
    }

    /// What to say if a typed width or height is less than nothing, also as a part of `80x-160`.
    pub(super) fn negative(&self, context: &input::Context<'_>) -> Option<Message> {
        self.measured()?;
        let run = self.run.as_ref()?;
        let both = input::pair(&self.text);
        let parts = match &both {
            Some((first, second)) => [self.text.get(first.clone()), self.text.get(second.clone())],
            None => [Some(self.text.as_str()), None],
        };
        let mut asked = run.questions.iter().skip(run.at).zip(parts);
        asked.find_map(|(question, part)| {
            let (_, way) = self.measured_for(question.param.name)?;
            let value = input::value(ParamKind::Length, part?, context).ok()?;
            (value.as_f64()? < 0.0).then(|| self.beside(&question.param, way, true))
        })
    }

    /// The point that the next one goes out from in the view.
    pub fn starts_at(&self) -> Option<DVec3> {
        self.measured()
            .map(|(start, _)| start)
            .or_else(|| self.reference())
    }

    /// What Enter does with the length that is typed or told: `2400 nach Z`.
    pub fn length_told(&self, snapshot: &Snapshot, language: Language) -> Option<String> {
        let run = self.run.as_ref()?;
        let (value, way) = if let Some(length) = run.length.filter(|_| self.asks_way()) {
            let way = self.way_said(snapshot).ok()?;
            (length.value, Some(way))
        } else if let Some(length) = self.bare_length() {
            (length, self.caught_way())
        } else {
            let (Some(axis), Some(length)) = self.held() else {
                return None;
            };
            if !run.asks_timber_end() || !axis.is_fixed() {
                return None;
            }
            (length, Some(unit(axis)))
        };
        let goes = way.map(|way| axis_of(if value < 0.0 { -way } else { way }));
        let length = format::typed(ParamKind::Length, &json!(value.abs()), language);
        if self.asks_way() && goes == Some(None) {
            let way = way.filter(|_| self.wall_way())? * value.signum();
            let angle = way.y.atan2(way.x);
            let angle = format::typed(ParamKind::Angle, &json!(angle), language);
            return Some(format!("{length} ∠ {angle}°"));
        }
        Some(texts::length_goes(&length, goes, language))
    }

    /// Whether Enter on the empty field draws the timber with what is offered.
    pub fn enter_draws(&self) -> bool {
        let run = self.run.as_ref();
        run.is_some_and(|run| input::draws_timber(&run.spec)) && self.is_ready()
    }

    /// What is missing, in the words of the question.
    pub(super) fn needed(&self) -> Option<Message> {
        let run = self.run.as_ref()?;
        let question = run.current()?;
        Some(if run.asks_timber_end() {
            texts::NEEDS_LENGTH.into()
        } else {
            texts::needed(&question.param, run.sheet_click())
        })
    }
}
