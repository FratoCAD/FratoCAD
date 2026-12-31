//! Distances in the view: the way to the point that a command asks for, and measuring between two
//! points. The points are corners and edges of the solids, so the numbers are those of the parts.

use egui::{Align2, FontId, Stroke, vec2};
use frato_command::{CommandGroup, CommandHost, CommandSpec, Language, Message, Text};
use frato_geom::{DVec2, DVec3};
use frato_session::Session;
use frato_ui::theme::Theme;
use frato_ui::{Activity, Progress, Step, place_within};
use frato_viewport::{
    ItemId, ResolvedPoint, Scene, SnapKind, SnapQuery, ViewportState, face_under,
};
use serde_json::{Map, Value, json};

use crate::angles::{self, decimals, vector};

pub const COMMAND: CommandSpec = CommandSpec {
    id: "view.measure",
    word: Text::new("measure", "messen"),
    label: Text::new("Measure", "Messen"),
    help: Text::new(
        "Shows the distance between two points, clicked or typed like 0;0;0. The same command again ends it.",
        "Zeigt den Abstand zweier Punkte, angeklickt oder getippt wie 0;0;0. Derselbe Befehl noch einmal beendet das Messen.",
    ),
    group: CommandGroup::Edit,
    shortcut: Some("Alt+M"),
    params: &[],
};

/// Two points that were measured.
type Ends = (DVec3, DVec3);

/// What a click or what was typed means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// Typed, or clicked where no part is. It counts as it is.
    Open(DVec3),
    /// A corner, a middle or another certain point that was clicked.
    Mark(DVec3),
    /// Somewhere on an edge or a face of a part, which is meant as a whole.
    Side(DVec3, ItemId),
}

impl Place {
    /// What a click means at the point that the view marks there.
    pub fn clicked(
        found: &ResolvedPoint,
        (viewport, scene): (&ViewportState, &Scene),
        (cursor, size): (DVec2, DVec2),
    ) -> Self {
        if found.locked_to.is_some() {
            return Self::Open(found.point);
        }
        if found.snap.is_some_and(|snap| snap.kind.is_point()) {
            return Self::Mark(found.point);
        }
        let snapped = found.snap.filter(|snap| snap.kind == SnapKind::OnEdge);
        let on_edge = snapped.and_then(|snap| snap.item);
        let query = SnapQuery::new(cursor, size, 1.0);
        let face = || {
            let hit = face_under(scene, &viewport.camera, &query)?;
            let item = scene.get(hit.item)?;
            (!item.unfinished).then_some(hit.item)
        };
        let side = on_edge.or_else(face);
        side.map_or(Self::Open(found.point), |side| {
            Self::Side(found.point, side)
        })
    }

    fn at(&self) -> DVec3 {
        let (Self::Open(at) | Self::Mark(at) | Self::Side(at, _)) = self;
        *at
    }
}

/// How two places were measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// From one point to the other.
    Points,
    /// Square between two parallel edges or faces, or square from a point to one.
    Square,
    /// From one point to the other, because the edges or faces there are not parallel.
    Askew,
}

impl How {
    fn label(self) -> Text {
        match self {
            Self::Points | Self::Askew => DISTANCE,
            Self::Square => Text::new("Square distance", "Rechtwinklig"),
        }
    }
}

/// What was measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub ends: Ends,
    pub how: How,
}

/// Measuring goes on from pair to pair until it is ended or a command starts. The last result stays until
/// there is another one.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Measure {
    #[default]
    Off,
    /// Asks for the first point.
    First(Option<Found>),
    Second {
        first: Place,
        last: Option<Found>,
        /// What lies under the pointer, and what a click there gives.
        ahead: Option<(Place, Found)>,
    },
}

const DISTANCE: Text = Text::new("Distance", "Abstand");

impl Measure {
    pub fn begin(&mut self) {
        *self = Self::First(None);
    }

    pub fn is_on(&self) -> bool {
        *self != Self::Off
    }

    /// Two places make a pair. What counts between two edges or faces the solids say.
    pub fn take(&mut self, place: Place, session: &mut Session) {
        *self = match *self {
            Self::Off => Self::Off,
            Self::First(last) => Self::Second {
                first: place,
                last,
                ahead: None,
            },
            Self::Second { first, .. } => Self::First(Some(between(session, first, place))),
        };
    }

    /// Finds out what a click at this place would give. True if that is something else than before.
    pub fn look(&mut self, place: Option<Place>, session: &mut Session) -> bool {
        let Self::Second { first, ahead, .. } = self else {
            return false;
        };
        if place == ahead.map(|(place, _)| place) {
            return false;
        }
        *ahead = place.map(|place| {
            // The pointer does not wait for solids that are being worked out.
            let found = if session.lists_ready() {
                between(session, *first, place)
            } else {
                straight(*first, place)
            };
            (place, found)
        });
        true
    }

    /// Whether a first point was clicked that can be taken back.
    pub fn goes_back(&self) -> bool {
        matches!(self, Self::Second { .. })
    }

    pub fn take_back(&mut self) {
        if let Self::Second { last, .. } = *self {
            *self = Self::First(last);
        }
    }

    /// What was measured is gone. Measuring itself goes on.
    pub fn forget(&mut self) {
        if self.is_on() {
            self.begin();
        }
    }

    fn last(&self) -> Option<Found> {
        match *self {
            Self::Off => None,
            Self::First(last) | Self::Second { last, .. } => last,
        }
    }

    /// The first point, while the second one is asked for.
    pub fn from(&self) -> Option<DVec3> {
        match self {
            Self::Second { first, .. } => Some(first.at()),
            _ => None,
        }
    }

    /// What to draw: the last result, or while the second point is asked for what a click would give.
    pub fn shown(&self) -> Option<Found> {
        match *self {
            Self::Off => None,
            Self::First(last) => last,
            Self::Second { ahead, .. } => ahead.map(|(_, found)| found),
        }
    }

    /// What the command bar shows: the last result, and the point that is asked for.
    pub fn activity(&self, language: Language) -> Option<Activity> {
        let step = |label, value, progress| Step {
            label,
            value,
            progress,
            copies: None,
        };
        let (points, hint) = match *self {
            Self::Off => return None,
            Self::First(last) => (
                [(None, Progress::Now), (None, Progress::ToCome)],
                if last.is_some_and(|last| last.how == How::Askew) {
                    Message::new(
                        "The two sides are not parallel: measured from click to click",
                        "Beide Seiten sind nicht parallel: gemessen von Klick zu Klick",
                    )
                } else {
                    Message::new(
                        "Click the first point or type it",
                        "Ersten Punkt anklicken oder eintippen",
                    )
                },
            ),
            Self::Second { first, .. } => (
                [(Some(first.at()), Progress::Done), (None, Progress::Now)],
                Message::new(
                    "Click the second point or type it",
                    "Zweiten Punkt anklicken oder eintippen",
                ),
            ),
        };
        let mut steps = Vec::new();
        if let Some(found) = self.last() {
            let names = PARTS.map(|name| Text::new(name, name));
            let names = std::iter::once(found.how.label()).chain(names);
            for (index, (label, value)) in names.zip(results(found.ends)).enumerate() {
                let is_first = index == 0;
                let shown = |language| format!("{} mm", millimetres(value, language));
                steps.push(Step {
                    label,
                    value: Message::new(shown(Language::English), shown(Language::German)),
                    progress: if is_first {
                        Progress::Result
                    } else {
                        Progress::Done
                    },
                    copies: Some(millimetres(value, language)),
                });
            }
        }
        let labels = [
            Text::new("First point", "Erster Punkt"),
            Text::new("Second point", "Zweiter Punkt"),
        ];
        for (label, (point, progress)) in labels.into_iter().zip(points) {
            let place = |language| {
                let numbers = |point: DVec3| point.to_array().map(|c| millimetres(c, language));
                point.map(|point| numbers(point).join("; "))
            };
            let [en, de] = [Language::English, Language::German].map(place);
            let place = Message::new(en.unwrap_or_default(), de.unwrap_or_default());
            steps.push(step(label, place, progress));
        }
        Some(Activity {
            command: COMMAND.id,
            steps,
            choices: vec![angles::what(false)],
            hint,
            takes_points: true,
            goes_back: self.goes_back(),
            from: self.from().or(self.last().map(|last| last.ends.1)),
        })
    }

    /// Ends it. The result for the status line, if there is one.
    pub fn end(&mut self) -> Option<Message> {
        let found = std::mem::take(self).last()?;
        let line = |language| {
            let text = in_words(found.ends, language, "   ");
            format!("{}: {text}", found.how.label().get(language))
        };
        Some(Message::new(
            line(Language::English),
            line(Language::German),
        ))
    }
}

/// How far it is along each axis.
const PARTS: [&str; 3] = ["dx", "dy", "dz"];

/// The distance and its parts along the axes.
fn results((from, to): Ends) -> [f64; 4] {
    let way = to - from;
    [way.length(), way.x, way.y, way.z]
}

fn straight(first: Place, second: Place) -> Found {
    Found {
        ends: (first.at(), second.at()),
        how: How::Points,
    }
}

/// Two parallel edges or faces are as far apart as the way square between them, wherever they were clicked, and a corner
/// from one of them as well. Between all others the places count.
fn between(session: &mut Session, first: Place, second: Place) -> Found {
    let points = straight(first, second);
    let square = |ends| Found {
        ends,
        how: How::Square,
    };
    let found = match (first, second) {
        (Place::Side(..), Place::Side(..)) => gap(session, first, second).map(|gap| match gap {
            Some(ends) => square(ends),
            None => Found {
                how: How::Askew,
                ..points
            },
        }),
        (Place::Mark(at), side) => foot(session, at, side).map(|foot| square((at, foot))),
        (side, Place::Mark(at)) => foot(session, at, side).map(|foot| square((foot, at))),
        _ => None,
    };
    // Of two places on one side the way along it counts.
    let is_apart = |found: &Found| found.ends.0.distance(found.ends.1) > 1e-3;
    found.filter(is_apart).unwrap_or(points)
}

/// What `measure.angle` says about these places. None where one of them is no edge and no flat face.
fn ask(session: &mut Session, places: &[Place]) -> Option<Value> {
    let mut params = Map::new();
    for (name, place) in ["first", "second"].iter().zip(places) {
        let Place::Side(at, element) = place else {
            return None;
        };
        if !session.is_built(*element) {
            return None;
        }
        params.insert((*name).to_owned(), json!(at.to_array()));
        params.insert(format!("{name}_element"), json!(element));
    }
    let done = session.execute(angles::COMMAND, &Value::Object(params));
    let said = done.ok()?.value;
    let is_axis = |side| said.pointer(side).and_then(Value::as_str) == Some("axis");
    let has_axis = ["/first/kind", "/second/kind"].into_iter().any(is_axis);
    (!has_axis).then_some(said)
}

/// The way square across from one side to the other. None inside if they are not parallel.
fn gap(session: &mut Session, first: Place, second: Place) -> Option<Option<Ends>> {
    let said = ask(session, &[first, second])?;
    let end = |path: &str| said.pointer(path).and_then(vector);
    Some(end("/gap/0").zip(end("/gap/1")))
}

/// Where the way from a point meets a side square.
fn foot(session: &mut Session, point: DVec3, side: Place) -> Option<DVec3> {
    let said = ask(session, &[side])?;
    let of = |path: &str| said.pointer(path).and_then(vector);
    if let Some(normal) = of("/first/normal") {
        return Some(point - normal * (point - of("/first/point")?).dot(normal));
    }
    let (from, to) = (of("/first/ends/0")?, of("/first/ends/1")?);
    let way = (to - from).try_normalize()?;
    Some(from + way * (point - from).dot(way))
}

/// `5000,0 mm`, and behind the gap `dx 3000,0   dy 4000,0   dz 0,0`.
fn in_words((from, to): Ends, language: Language, gap: &str) -> String {
    let way = to - from;
    let parts = PARTS.into_iter().zip(way.to_array());
    let parts: Vec<String> = parts
        .map(|(name, part)| format!("{name} {}", millimetres(part, language)))
        .collect();
    let distance = millimetres(way.length(), language);
    format!("{distance} mm{gap}{}", parts.join("   "))
}

/// With one digit: `1234.5`, in German `1234,5`.
fn millimetres(value: f64, language: Language) -> String {
    decimals(value, 1, language)
}

/// What stands at the line between two points: its length and its parts along the axes, or by how much something turns.
pub fn told((ends, how): (Ends, How), turned: Option<f64>, language: Language) -> String {
    if let Some(angle) = turned {
        return format!("{}°", millimetres(angle.to_degrees(), language));
    }
    let text = in_words(ends, language, "\n");
    match how {
        How::Points => text,
        How::Square => format!("{} {text}", how.label().get(language)),
        How::Askew => {
            let why = Text::new(
                "not parallel: from click to click",
                "nicht parallel: von Klick zu Klick",
            );
            format!("{text}\n{}", why.get(language))
        }
    }
}

/// The dashed line between two points with this text at its end, in the colour of the axis it is held to.
pub fn draw(
    ui: &egui::Ui,
    rect: egui::Rect,
    viewport: &ViewportState,
    (from, to): Ends,
    (text, held): (String, Option<[u8; 3]>),
    theme: &Theme,
) {
    let size = DVec2::new(f64::from(rect.width()), f64::from(rect.height()));
    let place = |point: DVec3| {
        let (at, _) = viewport.camera.project(point, size)?;
        Some(rect.min + vec2(at.x as f32, at.y as f32))
    };
    let (Some(start), Some(end)) = (place(from), place(to)) else {
        return;
    };
    let painter = ui.painter_at(rect);
    let ink = held.map_or(theme.rule_ink, |[r, g, b]| egui::Color32::from_rgb(r, g, b));
    let line = Stroke::new(2.0, ink);
    painter.extend(egui::Shape::dashed_line(&[start, end], line, 7.0, 5.0));
    painter.circle_filled(start, 4.0, theme.rule_ink);
    painter.circle_filled(end, 4.0, theme.rule_ink);
    let text = painter.layout_no_wrap(text, FontId::proportional(13.0), theme.on_rule);
    // Where the end is out of the picture, the label stays at its edge.
    let inner = rect.shrink2(vec2(12.0, 8.0) + text.size() / 2.0);
    let label = Align2::LEFT_BOTTOM.anchor_size(end + vec2(14.0, -10.0), text.size());
    let label = egui::Rect::from_center_size(place_within(inner, label.center()), text.size());
    painter.rect_filled(label.expand2(vec2(6.0, 3.0)), 2.0, theme.rule);
    painter.galley(label.min, text, theme.on_rule);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use frato_session::KernelGeometry;

    use super::*;

    /// The bar says which point is meant, and a result stays until the next one is there.
    #[test]
    fn the_bar_shows_the_point_that_is_asked_for_and_the_last_result() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let mut measure = Measure::default();
        assert_eq!(measure.activity(Language::German), None);
        measure.begin();
        // The value of each step that has one, and which step is open.
        let shown = |measure: &Measure| {
            let steps = measure
                .activity(Language::German)
                .map(|doing| doing.steps)
                .unwrap_or_default();
            let open = steps.iter().position(|step| step.progress == Progress::Now);
            let values = steps.into_iter().map(|step| step.value.de);
            let values: Vec<String> = values.filter(|value| !value.is_empty()).collect();
            (values, open)
        };
        assert_eq!(shown(&measure), (vec![], Some(0)));
        // 300 along X, 400 back along Y: the distance is 500.
        let first = Place::Mark(DVec3::new(100.0, 400.0, 0.0));
        for _ in 0..2 {
            // Clicked by mistake, taken back and clicked again.
            measure.take_back();
            assert_eq!(shown(&measure), (vec![], Some(0)));
            measure.take(first, &mut session);
            assert_eq!(shown(&measure), (vec!["100,0; 400,0; 0,0".into()], Some(1)));
        }
        measure.take(Place::Mark(DVec3::new(400.0, 0.0, -0.01)), &mut session);
        let result = ["500,0 mm", "300,0 mm", "-400,0 mm", "0,0 mm"].map(String::from);
        assert_eq!(shown(&measure), (result.to_vec(), Some(4)));
        measure.take(Place::Open(DVec3::X), &mut session);
        assert_eq!(shown(&measure).0[..4], result);
        // The timber is deleted that this was measured on.
        let mut gone = measure;
        gone.forget();
        assert_eq!(shown(&gone), (vec![], Some(0)));
        let line = "Abstand: 500,0 mm   dx 300,0   dy -400,0   dz 0,0";
        assert_eq!(measure.end().map(|message| message.de), Some(line.into()));
        assert!(!measure.is_on() && measure.end().is_none());
    }
}
