//! What somebody put on a plan, as the document and the file hold it. The points of dimensions, angles, diameters and
//! heights hang on parts, and no number is kept; all else is in [`drawn`]. A kind that only a newer version knows stays
//! as it is in the file.

pub(super) mod copying;
pub(super) mod drawn;
pub(super) mod drawn_specs;
pub(super) mod holding;
pub(super) mod placing;
pub(crate) mod symbols;

use frato_drawing::{
    LineFrom, OwnAngle, OwnContent, OwnDimension, OwnForm, OwnLegs, OwnLevel, OwnPoint, OwnRound,
    OwnShows, OwnWay, ValueText, Writing,
};
use frato_geom::{DVec2, DVec3, OutlineWork};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::anchor::{Anchor, Away, On, Scene};
use super::kept::{Kept, give_back, unknown};
use super::stored::{FARTHEST, is_near, is_no, one_line};
use crate::params::MAX_KEY;
use crate::tied::MAX_POINTS;
use drawn::{Area, Around, Drawn, MOST_POINTS, Noted, Pictured, Shape, Sign, SignOf, Written};
use holding::Hold;

/// Most things that somebody put on one plan.
pub(super) const MOST_OWN: usize = 5000;
/// No thing has a higher number, whether it is read or given.
const LAST: u64 = 100_000_000;
/// What a length can be rounded to, in mm.
pub(super) const STEPS: [f64; 5] = [0.1, 0.5, 1.0, 5.0, 10.0];
/// And no point of a dimension.
const LAST_POINT: usize = 1_000_000;
/// Longest text beside a number, in characters.
const MAX_BESIDE: usize = 60;
/// Of so many numbers it remembers what they were.
pub(super) const MOST_NUMBERS: usize = 10;
/// What this version knows.
const KINDS: [&str; 10] = [
    "dimension",
    "angle",
    "round",
    "level",
    "shape",
    "area",
    "text",
    "note",
    "sign",
    "picture",
];
/// The points of all things of one plan that are not measured, at most.
const MOST_PLACES: usize = 200_000;

/// Something that somebody put on a plan. Further kinds come as further [`Kind`]s.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Own {
    pub id: u64,
    /// The key of the view that it goes along with. Empty for the sheet itself.
    pub view: String,
    pub kind: Kind,
    /// What was written on it when the plan was changed last, to name it when it cannot be drawn.
    pub numbers: Vec<String>,
    /// What it goes along with in its view.
    pub hold: Option<Kept<Hold>>,
    /// Things with the same number are chosen as one.
    pub group: Option<u64>,
    /// What only a newer version knows of it, also inside its values. Of a kind that only that one knows it is all.
    rest: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Kind {
    Dimension(Dimension),
    Angle(Angle),
    Round(Round),
    Level(Level),
    Shape(Shape),
    Area(Area),
    Text(Written),
    Note(Noted),
    Sign(Sign),
    Picture(Pictured),
    /// All of it is in the rest, as it stands in the file.
    #[serde(skip)]
    Newer,
}

fn is_no_text(text: &ValueText) -> bool {
    *text == ValueText::default()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Dimension {
    pub points: Vec<Point>,
    /// The two points that say along which way it measures, if it is a slanting one. They need not be measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<[Anchor; 2]>,
    #[serde(default)]
    pub way: OwnWay,
    #[serde(default)]
    pub from: LineFrom,
    pub off: f64,
    #[serde(default)]
    pub shows: OwnShows,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub overall: bool,
    #[serde(default, skip_serializing_if = "is_no_text")]
    pub text: ValueText,
}

/// A measured point. It keeps its number when others go, because the values are found by them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Point {
    pub number: usize,
    #[serde(flatten)]
    pub place: Anchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Between {
    /// The level and the edge through two points.
    Level,
    Plumb,
    /// Two edges through two points each.
    Edges,
    /// A point, the tip, and a point.
    Points,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Angle {
    pub between: Between,
    pub points: Vec<Anchor>,
    #[serde(default)]
    pub against: [bool; 2],
    pub radius: f64,
    #[serde(default, skip_serializing_if = "is_no_text")]
    pub text: ValueText,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Round {
    /// The hole that it tells the size of.
    pub at: Anchor,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_radius: bool,
    /// From the middle to that of the text, on the paper.
    pub place: [f64; 2],
    #[serde(default, skip_serializing_if = "is_no_text")]
    pub text: ValueText,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Level {
    pub at: Anchor,
    /// From the point to the tip of the triangle, on the paper.
    pub place: [f64; 2],
    #[serde(default, skip_serializing_if = "is_no_text")]
    pub text: ValueText,
}

/// The text beside a number in one line and not too long.
pub(super) fn beside(text: &str) -> String {
    one_line(text).chars().take(MAX_BESIDE).collect()
}

pub(super) fn is_sound_writing(writing: &Writing) -> bool {
    writing.step.is_none_or(|step| STEPS.contains(&step))
}

impl Dimension {
    /// Lets the points that are measured say along which way, if that is needed: for a straight one the first and the last,
    /// for a square one the first two.
    pub fn go_by_points(&mut self) {
        let places = |at: [Option<&Point>; 2]| {
            let [Some(from), Some(to)] = at else {
                return None;
            };
            Some([from.place.clone(), to.place.clone()])
        };
        self.edge = match self.way {
            OwnWay::Level | OwnWay::Upright => None,
            OwnWay::Straight => places([self.points.first(), self.points.last()]),
            OwnWay::Square => places([self.points.first(), self.points.get(1)]),
        };
    }

    /// Those of the edge that are not measured as well.
    pub fn beside_points(&self) -> impl Iterator<Item = &Anchor> {
        let edge = self.edge.iter().flatten();
        edge.filter(|own| self.points.iter().all(|point| point.place != **own))
    }

    /// Its points as far as what they hang on is there, or why it sleeps. A point whose part is gone drops out, and one
    /// that its wall does not have any more as long as two are left.
    pub(super) fn points_now(&self, scene: Scene<'_>) -> Result<Vec<(&Point, DVec3)>, Away> {
        self.points_with(|point| point.now(scene))
    }

    pub(super) fn points_with(
        &self,
        at: impl Fn(&Anchor) -> Result<DVec3, Away>,
    ) -> Result<Vec<(&Point, DVec3)>, Away> {
        let (mut points, mut lost) = (Vec::new(), None);
        for point in &self.points {
            match at(&point.place) {
                Ok(at) => points.push((point, at)),
                Err(Away::Part) if point.place.is_plain() => {}
                Err(why @ Away::Wall(_)) => lost = lost.or(Some(why)),
                Err(why) => return Err(why),
            }
        }
        match lost {
            Some(why) if points.len() < 2 => Err(why),
            _ => Ok(points),
        }
    }

    pub(super) fn edge_now(&self, scene: Scene<'_>) -> Result<Option<[DVec3; 2]>, Away> {
        self.edge_with(|point| point.now(scene))
    }

    pub(super) fn edge_with(
        &self,
        at: impl Fn(&Anchor) -> Result<DVec3, Away>,
    ) -> Result<Option<[DVec3; 2]>, Away> {
        let Some([from, to]) = &self.edge else {
            return Ok(None);
        };
        Ok(Some([at(from)?, at(to)?]))
    }

    /// The number for one more point. None if there is none left.
    pub fn next_number(&self) -> Option<usize> {
        let highest = self.points.iter().map(|own| own.number).max();
        let next = highest.unwrap_or_default().checked_add(1)?;
        (next <= LAST_POINT).then_some(next)
    }
}

impl Angle {
    pub(super) fn at_points(&self, points: &[DVec3]) -> Option<OwnAngle> {
        Some(OwnAngle {
            legs: Self::legs(self.between, points)?,
            against: self.against,
            radius: self.radius,
            text: self.text.clone(),
        })
    }

    /// What it lies between, of points in their order.
    pub fn legs(between: Between, points: &[DVec3]) -> Option<OwnLegs> {
        Some(match (between, points) {
            (Between::Level, &[a, b]) => OwnLegs::Level([a, b]),
            (Between::Plumb, &[a, b]) => OwnLegs::Plumb([a, b]),
            (Between::Points, &[a, tip, b]) => OwnLegs::Points([a, tip, b]),
            (Between::Edges, &[a, b, c, d]) => OwnLegs::Edges([[a, b], [c, d]]),
            _ => return None,
        })
    }
}

impl Round {
    /// How big the hole is now.
    pub(super) fn diameter(&self, scene: Scene<'_>) -> Result<f64, Away> {
        match &*self.at {
            On::Hole { hole } => match hole.now(scene)? {
                // The arrow would show the washer.
                round if round.is_covered => Err(Away::Unseen),
                round => Ok(round.diameter),
            },
            On::Newer(_) => Err(Away::Newer),
            _ => Err(Away::Piece),
        }
    }
}

impl Kind {
    pub fn text_mut(&mut self) -> Option<&mut ValueText> {
        match self {
            Self::Dimension(own) => Some(&mut own.text),
            Self::Angle(own) => Some(&mut own.text),
            Self::Round(own) => Some(&mut own.text),
            Self::Level(own) => Some(&mut own.text),
            _ => None,
        }
    }

    fn text(&self) -> Option<&ValueText> {
        match self {
            Self::Dimension(own) => Some(&own.text),
            Self::Angle(own) => Some(&own.text),
            Self::Round(own) => Some(&own.text),
            Self::Level(own) => Some(&own.text),
            _ => None,
        }
    }

    /// What has its points in a plane instead of on parts.
    pub fn drawn(&self) -> Option<Drawn<'_>> {
        Some(match self {
            Self::Shape(own) => Drawn::Shape(own),
            Self::Area(own) => Drawn::Area(own),
            Self::Text(own) => Drawn::Text(own),
            Self::Note(own) => Drawn::Note(own),
            Self::Sign(own) => Drawn::Sign(own),
            Self::Picture(own) => Drawn::Picture(own),
            _ => return None,
        })
    }

    /// Its points in the plane of the view or on the sheet, in their order. A tip that hangs on a part is none.
    pub fn points_mut(&mut self) -> Vec<&mut [f64; 2]> {
        match self {
            Self::Shape(own) => own.points.iter_mut().collect(),
            Self::Area(own) => own.outlines.iter_mut().flatten().collect(),
            Self::Text(own) => vec![&mut own.at],
            Self::Note(own) => vec![&mut own.at],
            Self::Sign(own) => std::iter::once(&mut own.at).chain(&mut own.to).collect(),
            Self::Picture(own) => vec![&mut own.at],
            _ => Vec::new(),
        }
    }

    pub fn picture(&self) -> Option<&Pictured> {
        match self {
            Self::Picture(own) => Some(own),
            _ => None,
        }
    }

    /// All that its points hang on.
    pub fn places(&self) -> Vec<&Anchor> {
        match self {
            Self::Dimension(own) => {
                let points = own.points.iter().map(|point| &point.place);
                points.chain(own.beside_points()).collect()
            }
            Self::Angle(own) => own.points.iter().collect(),
            Self::Round(own) => vec![&own.at],
            Self::Level(own) => vec![&own.at],
            Self::Note(own) => own.on.iter().collect(),
            _ => Vec::new(),
        }
    }

    /// The same, to be changed. A point of the edge that is measured as well comes twice.
    pub fn places_mut(&mut self) -> Vec<&mut Anchor> {
        match self {
            Self::Dimension(own) => {
                let points = own.points.iter_mut().map(|own| &mut own.place);
                points.chain(own.edge.iter_mut().flatten()).collect()
            }
            Self::Angle(own) => own.points.iter_mut().collect(),
            Self::Round(own) => vec![&mut own.at],
            Self::Level(own) => vec![&mut own.at],
            Self::Note(own) => own.on.iter_mut().collect(),
            _ => Vec::new(),
        }
    }

    fn is_sound(&self, on_sheet: bool) -> bool {
        let own = match self {
            Self::Dimension(own) => {
                let mut numbers: Vec<usize> = own.points.iter().map(|own| own.number).collect();
                numbers.sort_unstable();
                numbers.dedup();
                let count = own.points.len();
                own.off.abs() <= FARTHEST
                    && (2..=MAX_POINTS).contains(&count)
                    && numbers.len() == count
                    && numbers.iter().all(|own| (1..=LAST_POINT).contains(own))
            }
            Self::Angle(own) => {
                let needed = match own.between {
                    Between::Level | Between::Plumb => 2,
                    Between::Points => 3,
                    Between::Edges => 4,
                };
                own.points.len() == needed && (0.0..=FARTHEST).contains(&own.radius)
            }
            Self::Round(own) => is_near(&own.place),
            Self::Level(own) => is_near(&own.place),
            Self::Newer => true,
            drawn => drawn.drawn().is_some_and(|own| own.is_sound(on_sheet)),
        };
        own && self.places().into_iter().all(|own| own.is_sound())
            && self.text().is_none_or(|own| is_sound_writing(&own.writing))
    }

    /// What is measured, with its points where they are now, or why it sleeps.
    fn measured(&self, scene: Scene<'_>, around: &Around<'_>) -> Result<OwnContent, Away> {
        let all = |places: &[Anchor]| -> Result<Vec<DVec3>, Away> {
            places.iter().map(|place| place.now(scene)).collect()
        };
        Ok(match self {
            Self::Dimension(own) => {
                let mut points = Vec::new();
                for (point, at) in own.points_now(scene)? {
                    points.push(OwnPoint {
                        number: point.number,
                        at,
                    });
                }
                OwnContent::Dimension(OwnDimension {
                    points,
                    way: own.way,
                    edge: own.edge_now(scene)?,
                    from: own.from,
                    off: own.off,
                    shows: own.shows,
                    is_overall: own.overall,
                    text: own.text.clone(),
                })
            }
            Self::Angle(own) => {
                OwnContent::Angle(own.at_points(&all(&own.points)?).ok_or(Away::Piece)?)
            }
            Self::Round(own) => OwnContent::Round(OwnRound {
                at: own.at.now(scene)?,
                diameter: own.diameter(scene)?,
                is_radius: own.is_radius,
                place: DVec2::from_array(own.place),
                text: own.text.clone(),
            }),
            Self::Level(own) => OwnContent::Level(OwnLevel {
                at: own.at.now(scene)?,
                place: DVec2::from_array(own.place),
                zero: around.zero(),
                text: own.text.clone(),
            }),
            _ => return Err(Away::Newer),
        })
    }
}

impl Own {
    pub fn new(id: u64, view: &str, kind: Kind) -> Self {
        Self {
            id,
            view: view.to_owned(),
            kind,
            numbers: Vec::new(),
            hold: None,
            group: None,
            rest: None,
        }
    }

    pub fn key(&self) -> String {
        own_key(self.id)
    }

    /// The parts that its points hang on, as far as they are there.
    pub(super) fn parts(&self, scene: Scene<'_>) -> Vec<u64> {
        let places = self.kind.places().into_iter();
        let mut parts: Vec<u64> = places
            .flat_map(|place| place.parts())
            .filter(|id| scene.model.element(*id).is_some())
            .map(|id| id.0)
            .collect();
        parts.sort_unstable();
        parts.dedup();
        parts
    }

    pub fn has_cut(&self) -> bool {
        self.kind
            .places()
            .iter()
            .any(|place| matches!(&***place, On::Cut { .. }))
    }

    /// Whether it is a dimension with a point on a timber.
    pub fn may_be_loose(&self) -> bool {
        let Kind::Dimension(own) = &self.kind else {
            return false;
        };
        let mut points = own.points.iter();
        points.any(|point| point.place.is_plain() && !point.place.is_free())
    }

    /// How it is drawn now, or why it is not.
    pub(super) fn now(
        &self,
        scene: Scene<'_>,
        around: &Around<'_>,
    ) -> Result<frato_drawing::Own, Away> {
        Ok(frato_drawing::Own {
            id: self.id,
            view: self.view.clone(),
            parts: self.parts(scene),
            content: match self.kind.drawn() {
                Some(own) => {
                    let shift = around.shift_in(scene, &self.view, self.hold.as_deref())?;
                    own.now(scene, &self.view, shift, around)?
                }
                None => self.kind.measured(scene, around)?,
            },
        })
    }

    pub fn to_value(&self) -> Value {
        if let (Kind::Newer, Some(own)) = (&self.kind, &self.rest) {
            let mut own = own.clone();
            if let Some(map) = own.as_object_mut()
                && group_in(map) != self.group
            {
                match self.group {
                    Some(group) => map.insert("group".to_owned(), Value::from(group)),
                    None => map.remove("group"),
                };
            }
            return own;
        }
        let mut map = serde_json::Map::new();
        if let Ok(Value::Object(own)) = serde_json::to_value(&self.kind) {
            map = own;
        }
        if let Some(Ok(hold)) = self.hold.as_ref().map(serde_json::to_value) {
            map.insert("hold".to_owned(), hold);
        }
        if let Some(group) = self.group {
            map.insert("group".to_owned(), Value::from(group));
        }
        map.insert("id".to_owned(), Value::from(self.id));
        map.insert("view".to_owned(), Value::from(self.view.as_str()));
        if !self.numbers.is_empty() {
            map.insert("numbers".to_owned(), Value::from(self.numbers.clone()));
        }
        let mut own = Value::Object(map);
        if let Some(rest) = &self.rest {
            give_back(&mut own, rest);
        }
        own
    }

    /// None if it makes no sense.
    pub fn from_file(value: &Value) -> Option<Self> {
        let map = value.as_object()?;
        let id = map.get("id").and_then(Value::as_u64)?;
        let view = map.get("view").and_then(Value::as_str).unwrap_or_default();
        if !(1..=LAST).contains(&id) {
            return None;
        }
        let kind = map.get("kind")?.as_str()?;
        if !KINDS.contains(&kind) || has_newer_word(kind, map) {
            return Some(Self {
                group: group_in(map),
                rest: Some(value.clone()),
                ..Self::new(id, "", Kind::Newer)
            });
        }
        let most = if kind == "shape" {
            MOST_POINTS
        } else {
            MAX_POINTS
        };
        if view.chars().count() > MAX_KEY || has_more(map.get("points"), most) {
            return None;
        }
        let mut kind = Kind::deserialize(value).ok()?;
        if let Kind::Dimension(own) = &mut kind
            && own.edge.is_none()
        {
            own.go_by_points();
        }
        if !kind.is_sound(view.is_empty()) {
            return None;
        }
        let mut own = Self::new(id, view, kind);
        let hold = map.get("hold").map(Kept::<Hold>::deserialize);
        own.hold = hold.and_then(Result::ok).filter(|hold| hold.is_sound());
        own.group = group_in(map);
        if let Some(text) = own.kind.text_mut() {
            text.before = beside(&text.before);
            text.after = beside(&text.after);
        }
        let numbers = map.get("numbers").and_then(Value::as_array);
        let numbers = numbers.into_iter().flatten().filter_map(Value::as_str);
        own.numbers = numbers.take(MOST_NUMBERS).map(one_line).collect();
        own.rest = unknown(value, &own.to_value());
        Some(own)
    }
}

/// The number of the group of a thing in a file.
fn group_in(map: &serde_json::Map<String, Value>) -> Option<u64> {
    let group = map.get("group").and_then(Value::as_u64);
    group.filter(|group| (1..=LAST).contains(group))
}

/// Whether a thing of a file is of a form or a sign that only a newer version knows.
fn has_newer_word(kind: &str, map: &serde_json::Map<String, Value>) -> bool {
    let word = |name: &str| map.get(name).filter(|word| word.is_string());
    match kind {
        "shape" => word("form").is_some_and(|form| OwnForm::deserialize(form).is_err()),
        "sign" => word("sign").is_some_and(|sign| SignOf::deserialize(sign).is_err()),
        _ => false,
    }
}

fn has_more(points: Option<&Value>, most: usize) -> bool {
    let points = points.and_then(Value::as_array);
    points.is_some_and(|points| points.len() > most)
}

/// Whether a list of points of a file has more than what is measured can have. That is asked before they are read.
pub(super) fn is_too_long(points: Option<&Value>) -> bool {
    has_more(points, MAX_POINTS)
}

/// The key of such a thing on the sheet.
pub(super) fn own_key(id: u64) -> String {
    format!("own/{id}")
}

/// The number in such a key, also in that of one of its values.
pub(super) fn id_in(key: &str) -> Option<u64> {
    key.strip_prefix("own/")?.split('/').next()?.parse().ok()
}

/// Whether the key is that of the whole thing.
pub(super) fn whole_in(key: &str) -> Option<u64> {
    id_in(key).filter(|id| own_key(*id) == key)
}

pub(super) fn write<S: serde::Serializer>(own: &[Own], to: S) -> Result<S::Ok, S::Error> {
    to.collect_seq(own.iter().map(Own::to_value))
}

/// Gives things their pictures. Those without one go, and it says how many.
pub(super) fn give_pictures(things: &mut Vec<Own>, all: &super::pictures::Kept) -> usize {
    let count = things.len();
    things.retain_mut(|own| {
        let Kind::Picture(own) = &mut own.kind else {
            return true;
        };
        own.is = all.get(&own.picture).cloned();
        own.is.is_some()
    });
    count - things.len()
}

/// Whether there are numbers left for so many more after this one.
pub(super) fn has_numbers_after(last: u64, more: usize) -> bool {
    let more = u64::try_from(more).ok();
    let last = more.and_then(|more| last.checked_add(more));
    last.is_some_and(|last| last <= LAST)
}

/// The things of a file with the highest number that was given, and how much of both makes no sense.
///
/// `work` is what is left for checking faces.
pub(super) fn read(
    value: Option<&Value>,
    last: Option<&Value>,
    work: &mut OutlineWork,
) -> (Vec<Own>, u64, usize) {
    let is_number = |last: &Value| last.as_u64().is_some_and(|last| last <= LAST);
    let mut lost = usize::from(is_no(value, Value::is_array)) + usize::from(is_no(last, is_number));
    let mut all = Vec::new();
    let mut known = std::collections::BTreeSet::new();
    let mut left = MOST_PLACES;
    let items = value.and_then(Value::as_array).into_iter().flatten();
    for (at, item) in items.enumerate() {
        // Nothing of the rest is read.
        let own = if at < MOST_OWN {
            Own::from_file(item)
        } else {
            None
        };
        let own = own.and_then(|own| {
            left = left.checked_sub(own.kind.count())?;
            let is_whole = match &own.kind {
                Kind::Area(own) => own.is_face(work),
                _ => true,
            };
            is_whole.then_some(own)
        });
        match own.filter(|own| known.insert(own.id)) {
            Some(own) => all.push(own),
            None => lost += 1,
        }
    }
    let highest = known.last().copied().unwrap_or_default();
    let last = last.filter(|last| is_number(last)).and_then(Value::as_u64);
    (all, highest.max(last.unwrap_or_default()), lost)
}
