//! A timber-framed wall as a construction: its values, and where posts, rails, braces and openings lie because of them.
//! `timberwall_build.rs` makes timbers and joints of that. Specification: `docs/specs/timber-frame-wall.md`.
//!
//! Each side has its own axes: `x` along the outer face from left to right as seen from outside, `y` into the wall, `z` up from
//! its foot. The square of a corner belongs to both sides, so `x` begins at the outer face of the side before.

use std::collections::BTreeMap;

use frato_command::{Language, Message, number};
use frato_geom::DVec2;
use frato_timber::ElementId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::recipe::{Motion, Numbers};
use crate::specs::t;
use crate::timberwall_rules::TimberwallRules;
use crate::usual::Usual;

/// Most timbers, openings, points and values in a row.
const MOST_TIMBERS: usize = 2_000;
pub(crate) const MOST_POINTS: usize = 40;
const MOST_OPENINGS: usize = 200;
const MOST_VALUES: usize = 200;
/// Longer than this is no wall, in mm.
const LARGEST: f64 = 200_000.0;
const HIGHEST: f64 = 20_000.0;
/// What stays clear at least, in mm: between two posts at the ends of a side, between sill and plate, and between a row of rails
/// and what belongs to an opening.
pub(crate) const ROOM: f64 = 100.0;
/// Two places that are nearer than this are the same.
const SAME: f64 = 1.0;
pub(crate) const EPS: f64 = 1e-6;
/// How steep a brace over the whole height and one of two crossed ones may be, in degrees.
const BRACE_LEAN: (f64, f64) = (45.0, 80.0);
const CROSS_LEAN: (f64, f64) = (20.0, 70.0);
/// The wood that stays beside the lap of two crossed braces and beside a tenon in a splice, in mm.
const BESIDE_LAP: f64 = 10.0;
const BESIDE_TENON: f64 = 20.0;

/// An opening for a window or a door.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Gap {
    /// Of this wall.
    pub number: u32,
    /// Counted from 1.
    pub side: u32,
    /// From the left end of the side to the near edge, on the outer face.
    pub position: f64,
    pub width: f64,
    pub height: f64,
    /// Above the floor.
    #[serde(default)]
    pub sill: f64,
}

/// A bay by its place: a side and a distance from its left end. Another post in front of it does not change it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Spot {
    pub side: u32,
    pub at: f64,
}

/// The rows of rails.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Rails {
    /// As many as the greatest height between them asks for.
    #[default]
    Spaced,
    Rows(u32),
    /// The heights of their upper edges above the foot; none for no rails.
    At(Vec<f64>),
}

/// Which bays have a brace over the whole height.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Braces {
    /// The first and the last one without an opening on each side.
    #[default]
    Ends,
    All,
    None,
    At(Vec<Spot>),
}

/// Which openings have two crossed braces below them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Crosses {
    #[default]
    None,
    All,
    At(Vec<Spot>),
}

/// What fills the fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Infill {
    pub material: String,
    /// As given; without one it fills the wall behind its inset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
    /// Behind the outer face.
    #[serde(default)]
    pub inset: f64,
}

impl Infill {
    /// How thick it is in a wall of this thickness.
    pub fn thickness(&self, wall: f64) -> f64 {
        self.thickness.unwrap_or(wall - self.inset)
    }
}

/// The values of one timber-framed wall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct TimberwallPlan {
    pub number: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    /// Of the names that parts get. They are data of the drawing, not of the window.
    #[serde(default)]
    pub language: Language,
    /// The corners of the outer face in plan. The wall lies to the left of the line.
    pub points: Vec<DVec2>,
    /// Whether they go against the line as it was drawn, because the inside is to the right of that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub backward: bool,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub base: f64,
    pub height: f64,
    /// The middles of the posts between corners and openings, by the side; one without them has them spread evenly.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "read_posts"
    )]
    pub posts: BTreeMap<u32, Vec<f64>>,
    #[serde(default)]
    pub rails: Rails,
    #[serde(default)]
    pub braces: Braces,
    #[serde(default)]
    pub crosses: Crosses,
    /// Whether braces stand in a step instead of having tenons.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stepped: bool,
    /// Whether the sill runs through below doors.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sill_through: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Gap>,
    /// Longer sills and plates are spliced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longest: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infill: Option<Infill>,
    #[serde(default)]
    pub rules: TimberwallRules,
}

/// The tagged Recipe buffers its fields before reading the plan. That loses the JSON
/// reader's conversion of object keys like "1" to numbers. Keep writing the same map.
fn read_posts<'de, D: serde::Deserializer<'de>>(
    source: D,
) -> Result<BTreeMap<u32, Vec<f64>>, D::Error> {
    #[derive(Deserialize, PartialEq, Eq, PartialOrd, Ord)]
    #[serde(untagged)]
    enum Key {
        Number(u32),
        Text(String),
    }

    let mut posts = BTreeMap::new();
    for (key, positions) in BTreeMap::<Key, Vec<f64>>::deserialize(source)? {
        let side = match key {
            Key::Number(n) => n,
            Key::Text(text) => text
                .parse::<u32>()
                .ok()
                .filter(|n| n.to_string() == text)
                .ok_or_else(|| serde::de::Error::custom("invalid post side"))?,
        };
        if posts.insert(side, positions).is_some() {
            return Err(serde::de::Error::custom("duplicate post side"));
        }
    }
    Ok(posts)
}

/// How a side ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    Free,
    /// The next side turns inwards, as at the corner of a house.
    Outer,
    /// It turns outwards.
    Inner,
}

/// One straight side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Side {
    /// Counted from 1.
    pub number: u32,
    pub origin: DVec2,
    pub along: DVec2,
    /// The place of its drawn left end.
    pub lead: f64,
    pub run: f64,
    pub start: Edge,
    pub end: Edge,
}

/// What a post stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PostIs {
    /// At the end of the wall or of the side that ends at a corner.
    End,
    /// That of the side before, seen from this one.
    OfNeighbour,
    /// Beside an opening.
    Beside,
    Between,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Post {
    /// Its name within the side, which says what it belongs to.
    pub name: String,
    pub from: f64,
    pub to: f64,
    pub is: PostIs,
}

impl Post {
    pub fn middle(&self) -> f64 {
        f64::midpoint(self.from, self.to)
    }
}

/// A leaning timber, by the middles of its section where it meets what is below and above it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Strut {
    pub foot: f64,
    pub head: f64,
    pub low: f64,
    pub high: f64,
    /// Above the level, in radians.
    pub angle: f64,
    /// Half of its width along the level.
    pub half: f64,
}

impl Strut {
    /// Its middle at this height.
    pub fn at(&self, z: f64) -> f64 {
        self.foot + (self.head - self.foot) * (z - self.low) / (self.high - self.low)
    }
}

/// Whether two crossed braces, each the mirror image of the other, lap in one place with wood around it.
fn laps(one: &Strut, other: &Strut) -> bool {
    let (sin, cos) = one.angle.sin_cos();
    let way = one.high - one.low;
    let meets = f64::midpoint(one.foot, other.foot) - one.foot;
    // The lap is a rhombus around the place where the middles meet.
    let up = meets * sin / cos;
    let high = one.half * sin / cos;
    up - high >= BESIDE_LAP && way - up - high >= BESIDE_LAP
}

/// An opening in its place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hole {
    pub number: u32,
    pub from: f64,
    pub to: f64,
    pub bottom: f64,
    pub top: f64,
    /// The undersides of the rails below and above it.
    pub sill: Option<f64>,
    pub head: Option<f64>,
}

/// What lies between two posts.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bay {
    /// Over the whole wall.
    pub number: usize,
    /// The posts beside it, by their place in [`LaidSide::posts`].
    pub left: usize,
    pub right: usize,
    pub from: f64,
    pub to: f64,
    pub hole: Option<Hole>,
    /// The undersides of its rails, from below, with the number of the row.
    pub rows: Vec<(usize, f64)>,
    pub brace: Option<Strut>,
    pub cross: Option<[Strut; 2]>,
}

/// A field between the timbers of a bay.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Field {
    pub bay: usize,
    /// In `x` and `z`.
    pub corners: Vec<DVec2>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LaidSide {
    pub side: Side,
    pub posts: Vec<Post>,
    pub bays: Vec<Bay>,
    /// From where to where the sill goes, without what doors take.
    pub sills: Vec<(f64, f64)>,
}

/// What follows from the values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Laid {
    pub sides: Vec<LaidSide>,
    pub notes: Vec<Message>,
}

pub(crate) fn refused(en: impl Into<String>, de: impl Into<String>) -> Message {
    Message::new(en, de)
}

pub(crate) fn unfit() -> Message {
    refused(
        "The values of the timber-framed wall do not fit together.",
        "Die Werte der Fachwerkwand passen nicht zusammen.",
    )
}

/// A length for a text in English and German, without a decimal that says nothing.
pub(crate) fn both(value: f64) -> [String; 2] {
    let decimals = usize::from((value - value.round()).abs() > 0.05);
    [Language::English, Language::German].map(|language| number(value, decimals, language))
}

/// The leaning timber that fills a space of this width and height, its foot at the left. A flatter one than allowed is made as flat
/// as allowed and ends before the right side.
fn strut(width: f64, clear: f64, wide: f64, (least, most): (f64, f64)) -> Option<(f64, f64, f64)> {
    let reach = width.hypot(clear);
    if width <= wide || reach <= wide {
        return None;
    }
    let angle = clear.atan2(width) + (wide / reach).asin();
    let angle = angle.max(least.to_radians());
    if angle > most.to_radians() {
        return None;
    }
    Some((angle, clear / angle.tan(), wide / 2.0 / angle.sin()))
}

/// A share of a dimension in whole 10 mm.
pub(crate) fn share(size: f64, share: f64) -> f64 {
    let whole = (share * size / 10.0).floor() * 10.0;
    if whole > 0.0 { whole } else { size * share }
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// The corners of a line without those that lie in it, or why it cannot be the line of a wall.
pub(crate) fn line_of(points: &[DVec2], closed: bool) -> Result<(Vec<DVec2>, bool), Message> {
    let mut line: Vec<DVec2> = Vec::with_capacity(points.len());
    for point in points {
        if line.last().is_none_or(|last| last.distance(*point) > SAME) {
            line.push(*point);
        }
    }
    let meets = line.len() > 3
        && matches!((line.first(), line.last()), (Some(a), Some(b)) if a.distance(*b) <= SAME);
    if meets {
        line.pop();
    }
    let closed = closed || meets;
    if line.len() < if closed { 4 } else { 2 } {
        return Err(if closed {
            refused(
                "A closed timber-framed wall needs four corners at least.",
                "Eine geschlossene Fachwerkwand braucht mindestens vier Ecken.",
            )
        } else {
            refused(
                "A timber-framed wall needs two points that lie apart.",
                "Eine Fachwerkwand braucht zwei Punkte, die auseinander liegen.",
            )
        });
    }
    let is_straight = |a: &DVec2, b: &DVec2, c: &DVec2| {
        let (u, v) = ((*b - *a).normalize_or_zero(), (*c - *b).normalize_or_zero());
        u.dot(v) > 0.0 && cross(u, v).abs() < 1e-3
    };
    let count = line.len();
    let kept = (0..count).filter(|at| {
        let is_end = !closed && (*at == 0 || at + 1 == count);
        let of = |by: usize| line.get((at + by) % count);
        let own = (of(count - 1), of(0), of(1));
        let (Some(a), Some(b), Some(c)) = own else {
            return true;
        };
        is_end || !is_straight(a, b, c)
    });
    let line = kept.filter_map(|at| line.get(at).copied()).collect();
    Ok((line, closed))
}

/// The line so that the wall lies to its left: a closed one goes round against the clock, an open one with corners keeps the inside
/// of them on its left. A straight one stays as it is.
pub(crate) fn turned_in(mut line: Vec<DVec2>, closed: bool) -> Vec<DVec2> {
    let next = |at: usize| line.get((at + 1) % line.len().max(1)).copied();
    let turns: f64 = if closed {
        let pairs = line.iter().enumerate();
        pairs.filter_map(|(at, a)| Some(cross(*a, next(at)?))).sum()
    } else {
        let ways: Vec<DVec2> = line
            .iter()
            .zip(line.iter().skip(1))
            .map(|(a, b)| (*b - *a).normalize_or_zero())
            .collect();
        ways.iter()
            .zip(ways.iter().skip(1))
            .map(|(u, v)| cross(*u, *v).round())
            .sum()
    };
    if turns < 0.0 {
        line.reverse();
    }
    line
}

impl TimberwallPlan {
    /// The name the user gave it, or what it is and its number.
    pub fn title(&self, language: Language) -> String {
        if self.name.is_empty() {
            let kind = t("Timber-framed wall", "Fachwerkwand").get(language);
            format!("{kind} {}", self.number)
        } else {
            self.name.clone()
        }
    }

    /// The key of a part in the drawing.
    pub fn key(&self, side: u32, part: &str) -> String {
        format!("tw{}/s{side}/{part}", self.number)
    }

    /// True if a key such as `tw1/s2/post/start` is one of this wall.
    pub fn owns(&self, key: &str) -> bool {
        let unit = key.split_once('/').and_then(|(unit, _)| {
            let number = unit.strip_prefix("tw")?;
            number.parse::<u32>().ok()
        });
        unit == Some(self.number)
    }

    /// The clear height between sill and plate goes from here to there.
    pub fn heights(&self) -> (f64, f64) {
        (
            self.rules.sill_height,
            self.height - self.rules.plate_height,
        )
    }

    /// The width of the tenons of posts between corners. Some wood stays beside them, for the tenon of a brace may stand next.
    pub fn post_tenon(&self) -> f64 {
        let wide = self.rules.post_width;
        share(wide, 0.7).min(wide - 20.0).max(wide / 2.0)
    }

    /// How long a sill or a plate of this height laps in a splice: the tenon of the post above goes into one timber as a whole.
    pub fn splice(&self, high: f64) -> f64 {
        (2.0 * high).max(self.post_tenon() + 2.0 * BESIDE_TENON)
    }

    /// The same wall with its inside on the other side of its line. What is in it stays where it is.
    pub fn turned_over(&mut self) -> Result<(), Message> {
        let sides = self.sides()?;
        let count = sides.len() as u32;
        let lengths: BTreeMap<u32, f64> = sides
            .iter()
            .map(|side| (side.number, self.length_of(side)))
            .collect();
        let length = |side: u32| lengths.get(&side).copied().unwrap_or_default();
        let other = |side: u32| (count + 1).saturating_sub(side);
        for gap in &mut self.openings {
            gap.position = length(gap.side) - gap.position - gap.width;
            gap.side = other(gap.side);
        }
        let posts = std::mem::take(&mut self.posts).into_iter();
        let posts = posts.map(|(side, own)| {
            let own = own.iter().rev().map(|at| length(side) - at);
            (other(side), own.collect())
        });
        self.posts = posts.collect();
        let turn = |spots: &mut Vec<Spot>| {
            for spot in spots {
                spot.at = length(spot.side) - spot.at;
                spot.side = other(spot.side);
            }
        };
        if let Braces::At(spots) = &mut self.braces {
            turn(spots);
        }
        if let Crosses::At(spots) = &mut self.crosses {
            turn(spots);
        }
        self.points.reverse();
        self.backward = !self.backward;
        Ok(())
    }

    pub fn sides(&self) -> Result<Vec<Side>, Message> {
        let thick = self.rules.thickness;
        let count = self.points.len();
        let all = if self.closed {
            count
        } else {
            count.saturating_sub(1)
        };
        if all == 0 || count > MOST_POINTS {
            return Err(unfit());
        }
        let at = |index: usize| self.points.get(index % count).copied().unwrap_or_default();
        let way = |index: usize| (at(index + 1) - at(index)).normalize_or_zero();
        let edge = |index: usize| -> Result<Edge, Message> {
            let (before, after) = (way(index), way(index + 1));
            if before.dot(after).abs() > 2e-3 || before == DVec2::ZERO || after == DVec2::ZERO {
                return Err(refused(
                    "The corners of a timber-framed wall must have 90 degrees.",
                    "Die Ecken einer Fachwerkwand müssen 90 Grad haben.",
                ));
            }
            Ok(if cross(before, after) > 0.0 {
                Edge::Outer
            } else {
                Edge::Inner
            })
        };
        let mut sides = Vec::with_capacity(all);
        for index in 0..all {
            let start = if self.closed || index > 0 {
                edge((index + all - 1) % all)?
            } else {
                Edge::Free
            };
            let end = if self.closed || index + 1 < all {
                edge(index)?
            } else {
                Edge::Free
            };
            let more = |edge| if edge == Edge::Inner { thick } else { 0.0 };
            let along = way(index);
            let lead = more(start);
            sides.push(Side {
                number: index as u32 + 1,
                origin: at(index) - along * lead,
                along,
                lead,
                run: at(index).distance(at(index + 1)) + lead + more(end),
                start,
                end,
            });
        }
        Ok(sides)
    }

    fn check(&self) -> Result<(), Message> {
        self.rules.check()?;
        let is_sane = |value: &f64| value.is_finite() && value.abs() <= 1e7;
        let places = self.points.iter().flat_map(|point| [&point.x, &point.y]);
        let gaps = self.openings.iter();
        let gaps = gaps.flat_map(|gap| [&gap.position, &gap.width, &gap.height, &gap.sill]);
        let spots = |spots: &[Spot]| {
            spots.len() <= MOST_VALUES && spots.iter().all(|spot| is_sane(&spot.at))
        };
        let braces = match &self.braces {
            Braces::At(own) => spots(own),
            _ => true,
        };
        let crosses = match &self.crosses {
            Crosses::At(own) => spots(own),
            _ => true,
        };
        let posts = self.posts.len() <= MOST_POINTS
            && self.posts.values().all(|own| own.len() <= MOST_VALUES);
        let rails = match &self.rails {
            Rails::At(own) => own.len() <= MOST_VALUES && own.iter().all(is_sane),
            _ => true,
        };
        let sizes = self.openings.iter().all(|gap| {
            gap.width > 0.0 && gap.height > 0.0 && gap.sill >= 0.0 && gap.position >= 0.0
        });
        let infill = self.infill.as_ref().is_none_or(|own| {
            own.thickness.is_none_or(f64::is_finite) && own.inset.is_finite() && own.inset >= 0.0
        });
        if !places.chain([&self.base]).chain(gaps).all(is_sane)
            || !(braces && crosses && posts && rails && sizes && infill)
            || !self.posts.values().flatten().all(is_sane)
            || self.openings.len() > MOST_OPENINGS
            || self
                .longest
                .is_some_and(|longest| longest.is_nan() || longest <= 0.0)
        {
            return Err(unfit());
        }
        let (low, high) = self.heights();
        if !self.height.is_finite() || high - low < ROOM {
            let [en, de] = both(self.rules.sill_height + self.rules.plate_height + ROOM);
            return Err(refused(
                format!("This is too low: with sill and plate the wall takes at least {en} mm."),
                format!(
                    "Das ist zu niedrig: Mit Schwelle und Rähm braucht die Wand mindestens {de} mm."
                ),
            ));
        }
        if self.height > HIGHEST {
            let [en, de] = both(HIGHEST);
            return Err(refused(
                format!("A timber-framed wall is at most {en} mm high."),
                format!("Eine Fachwerkwand ist höchstens {de} mm hoch."),
            ));
        }
        let wall = self.rules.thickness;
        if let Some(infill) = &self.infill
            && (infill.thickness(wall) <= 0.0 || infill.inset + infill.thickness(wall) > wall + EPS)
        {
            let [en, de] = both(wall);
            let name = match infill.thickness {
                Some(_) => "infill_thickness",
                None => "infill_inset",
            };
            return Err(refused(
                format!(
                    "The infill does not fit into the wall: with what it stands back it may take {en} mm. `{name}` changes it."
                ),
                format!(
                    "Die Ausfachung passt nicht in die Wand: Mit dem Rücksprung sind {de} mm möglich. „{name}“ ändert das."
                ),
            ));
        }
        Ok(())
    }

    /// Works out where everything lies, or says what does not go together.
    pub fn lay(&self) -> Result<Laid, Message> {
        self.check()?;
        let sides = self.sides()?;
        let thick = self.rules.thickness;
        if self.rules.corner_width < thick - EPS && sides.iter().any(|side| side.end != Edge::Free)
        {
            let ([en, de], [least, ab]) = (both(self.rules.corner_width), both(thick));
            return Err(refused(
                format!(
                    "Corner posts of {en} mm are too narrow: at a corner they are at least as wide as the wall is thick, {least} mm."
                ),
                format!(
                    "Eckstiele von {de} mm sind zu schmal: An einer Ecke sind sie mindestens so breit, wie die Wand dick ist, {ab} mm."
                ),
            ));
        }
        self.apart(&sides)?;
        if let Some(lost) = self.openings.iter().find(|gap| {
            let side = usize::try_from(gap.side).unwrap_or(usize::MAX);
            side == 0 || side > sides.len()
        }) {
            return Err(no_side(lost.side, sides.len()));
        }
        let rows = self.rows()?;
        let mut notes = Vec::new();
        let mut laid = Vec::with_capacity(sides.len());
        let mut bays = 0;
        let mut timbers = 0;
        for side in sides {
            let own = self.lay_side(side, &rows, &mut bays, &mut notes)?;
            timbers += own.posts.len() + own.bays.len() * (rows.len() + 1);
            if timbers > MOST_TIMBERS {
                return Err(refused(
                    format!("This would be more than {MOST_TIMBERS} timbers."),
                    format!("Das wären mehr als {MOST_TIMBERS} Hölzer."),
                ));
            }
            laid.push(own);
        }
        self.brace(&mut laid, &mut notes);
        Ok(Laid { sides: laid, notes })
    }

    /// Refuses sides that are too short, too long or run into each other.
    fn apart(&self, sides: &[Side]) -> Result<(), Message> {
        let own = &self.rules;
        for side in sides {
            let first = if side.start == Edge::Free {
                own.corner_width
            } else {
                own.thickness
            };
            let least = first + own.corner_width + ROOM;
            if side.run < least - EPS {
                let spare = side.run - self.length_of(side);
                let ([en, de], [is, ist]) = (both(least - spare), both(self.length_of(side)));
                let number = side.number;
                return Err(refused(
                    format!(
                        "Side {number} is {is} mm long. For its two outer posts it takes at least {en} mm."
                    ),
                    format!(
                        "Seite {number} ist {ist} mm lang. Für ihre beiden äußeren Stiele braucht sie mindestens {de} mm."
                    ),
                ));
            }
            if side.run > LARGEST {
                return Err(unfit());
            }
        }
        let Some(axis) = sides.first().map(|side| side.along) else {
            return Err(unfit());
        };
        let around = |side: &Side| {
            let inward = side.along.perp() * own.thickness;
            let far = side.origin + side.along * side.run + inward;
            let [a, b] = [side.origin, far].map(|p| DVec2::new(p.dot(axis), p.dot(axis.perp())));
            (a.min(b), a.max(b))
        };
        for (at, one) in sides.iter().enumerate() {
            for (to, other) in sides.iter().enumerate().skip(at + 1) {
                let is_next = to == at + 1 || (self.closed && at == 0 && to + 1 == sides.len());
                let ((low, high), (from, end)) = (around(one), around(other));
                let meets = low.x < end.x - SAME
                    && from.x < high.x - SAME
                    && low.y < end.y - SAME
                    && from.y < high.y - SAME;
                if !is_next && meets {
                    let (a, b) = (one.number, other.number);
                    return Err(refused(
                        format!("Sides {a} and {b} of the wall run into each other."),
                        format!("Die Seiten {a} und {b} der Wand laufen ineinander."),
                    ));
                }
            }
        }
        Ok(())
    }

    /// The length of a side as it is drawn, over the outer face.
    pub fn length_of(&self, side: &Side) -> f64 {
        let end = if side.end == Edge::Inner {
            self.rules.thickness
        } else {
            0.0
        };
        side.run - side.lead - end
    }

    /// The undersides of the rows of rails, from below.
    fn rows(&self) -> Result<Vec<f64>, Message> {
        let own = &self.rules;
        let (low, high) = self.heights();
        let clear = high - low;
        let count = match &self.rails {
            Rails::At(tops) => {
                let mut tops = tops.clone();
                tops.sort_by(f64::total_cmp);
                let mut under = low;
                let mut rows = Vec::with_capacity(tops.len());
                for top in tops {
                    let foot = top - own.rail_height;
                    if foot < under - EPS || top > high + EPS {
                        let ([en, de], [least, ab], [most, bis]) =
                            (both(top), both(under + own.rail_height), both(high));
                        return Err(refused(
                            format!(
                                "A rail with its upper edge at {en} mm does not fit: it takes {least} to {most} mm."
                            ),
                            format!(
                                "Ein Riegel mit der Oberkante auf {de} mm passt nicht: Möglich sind {ab} bis {bis} mm."
                            ),
                        ));
                    }
                    rows.push(foot);
                    under = top;
                }
                return Ok(rows);
            }
            Rails::Rows(count) => f64::from(*count),
            Rails::Spaced => (clear / own.rail_spacing - EPS).ceil().max(1.0) - 1.0,
        };
        let space = (clear - count * own.rail_height) / (count + 1.0);
        if space < ROOM && count > 0.0 {
            let most = ((clear - ROOM) / (own.rail_height + ROOM)).floor().max(0.0);
            return Err(refused(
                format!("There is no room for {count} rows of rails, at most {most} fit."),
                format!("Für {count} Riegelreihen ist kein Platz, es passen höchstens {most}."),
            ));
        }
        let row = |at: usize| low + space + (space + own.rail_height) * at as f64;
        Ok((0..count as usize).map(row).collect())
    }

    /// The openings of a side in their places, from left to right.
    fn holes(&self, side: &Side) -> Result<Vec<Hole>, Message> {
        let own = &self.rules;
        let (low, high) = self.heights();
        let mut holes = Vec::new();
        for gap in self.openings.iter().filter(|gap| gap.side == side.number) {
            let is_door = gap.sill == 0.0;
            let bottom = if is_door && self.sill_through {
                low
            } else {
                gap.sill
            };
            let top = bottom + gap.height;
            let number = gap.number;
            if !is_door && bottom < low - EPS {
                let [en, de] = both(low);
                return Err(refused(
                    format!(
                        "Opening {number} would end within the sill. It begins at 0 like a door, or at {en} mm or more."
                    ),
                    format!(
                        "Öffnung {number} würde in der Schwelle enden. Sie beginnt bei 0 wie eine Tür oder ab {de} mm."
                    ),
                ));
            }
            let below = bottom - low;
            let sill = (below > SAME).then_some(bottom - own.rail_height);
            if below > SAME && below < own.rail_height - EPS {
                let ([en, de], [least, ab]) = (both(low), both(low + own.rail_height));
                return Err(refused(
                    format!(
                        "Below opening {number} there is no room for its rail. It begins at {en} mm on the sill, or at {least} mm or more."
                    ),
                    format!(
                        "Unter Öffnung {number} ist kein Platz für den Riegel. Sie beginnt bei {de} mm auf der Schwelle oder ab {ab} mm."
                    ),
                ));
            }
            let above = high - top;
            if above < -EPS || (above > SAME && above < own.rail_height - EPS) {
                let ([en, de], [most, bis]) =
                    (both(high - bottom), both(high - bottom - own.rail_height));
                return Err(refused(
                    format!(
                        "Opening {number} is too high. It is {en} mm high up to the plate, or at most {most} mm with a rail above."
                    ),
                    format!(
                        "Öffnung {number} ist zu hoch. Bis zum Rähm sind es {de} mm, mit einem Riegel darüber höchstens {bis} mm."
                    ),
                ));
            }
            let from = side.lead + gap.position;
            holes.push(Hole {
                number,
                from,
                to: from + gap.width,
                bottom,
                top,
                sill,
                head: (above > SAME).then_some(top),
            });
        }
        holes.sort_by(|a, b| a.from.total_cmp(&b.from));
        Ok(holes)
    }

    /// The posts at the ends and beside the openings.
    fn anchors(&self, side: &Side, holes: &[Hole]) -> Result<Vec<Post>, Message> {
        let own = &self.rules;
        let mut posts = vec![match side.start {
            Edge::Free => Post {
                name: "start".to_owned(),
                from: 0.0,
                to: own.corner_width,
                is: PostIs::End,
            },
            _ => Post {
                name: "start".to_owned(),
                from: 0.0,
                to: own.thickness,
                is: PostIs::OfNeighbour,
            },
        }];
        let end = Post {
            name: "end".to_owned(),
            from: side.run - own.corner_width,
            to: side.run,
            is: PostIs::End,
        };
        for hole in holes {
            let last = posts.last().map_or(0.0, |post| post.to);
            let is_shared = (hole.from - last).abs() <= SAME;
            if !is_shared && hole.from - own.post_width < last - EPS {
                let number = hole.number;
                let ([at, auf], [least, ab]) = (
                    both(last - side.lead),
                    both(last - side.lead + own.post_width),
                );
                return Err(refused(
                    format!(
                        "Opening {number} is too near to the post or the opening to its left. Its near edge can lie at {at} mm, at that post, or at {least} mm or more."
                    ),
                    format!(
                        "Öffnung {number} liegt zu nah am Stiel oder an der Öffnung links von ihr. Ihre linke Kante kann bei {auf} mm liegen, an diesem Stiel, oder ab {ab} mm."
                    ),
                ));
            }
            let rest = end.from - hole.to;
            if rest < -SAME || (rest > SAME && rest < own.post_width - EPS) {
                let number = hole.number;
                let width = hole.to - hole.from;
                let ([at, auf], [most, bis]) = (
                    both(end.from - width - side.lead),
                    both(end.from - width - side.lead - own.post_width),
                );
                return Err(refused(
                    format!(
                        "Opening {number} is too near to the right end of side {}. Its near edge can lie at {at} mm, at the outer post, or at {most} mm or less.",
                        side.number
                    ),
                    format!(
                        "Öffnung {number} liegt zu nah am rechten Ende von Seite {}. Ihre linke Kante kann bei {auf} mm liegen, am äußeren Stiel, oder bis {bis} mm.",
                        side.number
                    ),
                ));
            }
            if !is_shared {
                posts.push(Post {
                    name: format!("o{}.l", hole.number),
                    from: hole.from - own.post_width,
                    to: hole.from,
                    is: PostIs::Beside,
                });
            }
            if rest > SAME {
                posts.push(Post {
                    name: format!("o{}.r", hole.number),
                    from: hole.to,
                    to: hole.to + own.post_width,
                    is: PostIs::Beside,
                });
            }
        }
        posts.push(end);
        Ok(posts)
    }

    /// Puts the posts between those at the ends and beside the openings.
    fn fill(
        &self,
        side: &Side,
        anchors: Vec<Post>,
        holes: &[Hole],
        notes: &mut Vec<Message>,
    ) -> Result<Vec<Post>, Message> {
        let wide = self.rules.post_width;
        let is_hole = |from: f64, to: f64| {
            let middle = f64::midpoint(from, to);
            holes
                .iter()
                .any(|hole| (hole.from..=hole.to).contains(&middle))
        };
        let Some(typed) = self.posts.get(&side.number) else {
            let mut posts: Vec<Post> = Vec::with_capacity(anchors.len());
            for post in anchors {
                if let Some(last) = posts.last().map(|last| (last.to, last.name.clone()))
                    && !is_hole(last.0, post.from)
                {
                    let gap = post.from - last.0;
                    let count = ((gap + wide) / self.rules.post_spacing - EPS)
                        .ceil()
                        .max(1.0)
                        - 1.0;
                    // Posts that are wider than their distance would not leave any room.
                    let count = count.min((gap / (wide + ROOM)).floor());
                    let clear = (gap - count * wide) / (count + 1.0);
                    let name = last.1.replace(".r", "");
                    posts.extend((0..count as usize).map(|at| {
                        let from = last.0 + clear + (clear + wide) * at as f64;
                        Post {
                            name: format!("{name}.{}", at + 1),
                            from,
                            to: from + wide,
                            is: PostIs::Between,
                        }
                    }));
                }
                posts.push(post);
            }
            return Ok(posts);
        };
        let mut posts = anchors;
        for (at, middle) in typed.iter().enumerate() {
            let from = side.lead + middle - wide / 2.0;
            let to = from + wide;
            let [en, de] = both(*middle);
            let number = side.number;
            let hits = |post: &&Post| post.from < to - EPS && from < post.to - EPS;
            if let Some(PostIs::Between) = posts.iter().find(hits).map(|post| post.is) {
                return Err(refused(
                    format!("The post at {en} mm on side {number} would stand in another one."),
                    format!("Der Stiel bei {de} mm auf Seite {number} stünde in einem anderen."),
                ));
            }
            let is_in = holes
                .iter()
                .any(|hole| hole.from < to - EPS && from < hole.to - EPS);
            if is_in || posts.iter().any(|post| hits(&post)) || from < 0.0 || to > side.run {
                notes.push(Message::new(
                    format!("The post at {en} mm on side {number} is left out: an opening or an outer post is there."),
                    format!("Der Stiel bei {de} mm auf Seite {number} fehlt: Dort ist eine Öffnung oder ein äußerer Stiel."),
                ));
                continue;
            }
            posts.push(Post {
                name: format!("p{}", at + 1),
                from,
                to,
                is: PostIs::Between,
            });
        }
        posts.sort_by(|a, b| a.from.total_cmp(&b.from));
        Ok(posts)
    }

    /// The sill of a side without what its doors take.
    fn sills(
        &self,
        side: &Side,
        posts: &[Post],
        holes: &[Hole],
    ) -> Result<Vec<(f64, f64)>, Message> {
        let mut sills = Vec::new();
        let mut from = 0.0;
        let doors = holes.iter().filter(|hole| hole.bottom == 0.0);
        for (door, end) in doors
            .map(|door| (Some(door), door.from))
            .chain([(None, side.run)])
        {
            let stand = posts
                .iter()
                .filter(|post| post.from > from - SAME && post.to < end + SAME);
            if stand.count() < 2 {
                let near = door.or_else(|| holes.iter().rev().find(|hole| hole.bottom == 0.0));
                let number = near.map_or(0, |hole| hole.number);
                return Err(refused(
                    format!(
                        "Beside opening {number} only one post would stand on what is left of the sill. Move it away from the corner or the other door, or let the sill run through below it with `door_sill=through`."
                    ),
                    format!(
                        "Neben Öffnung {number} stünde nur ein Stiel auf dem Rest der Schwelle. Rücke sie weiter von der Ecke oder der anderen Tür weg, oder lass die Schwelle mit „türschwelle=läuft“ darunter durchlaufen."
                    ),
                ));
            }
            sills.push((from, end));
            from = door.map_or(end, |door| door.to);
        }
        Ok(sills)
    }

    fn lay_side(
        &self,
        side: Side,
        rows: &[f64],
        bays: &mut usize,
        notes: &mut Vec<Message>,
    ) -> Result<LaidSide, Message> {
        let high = self.rules.rail_height;
        let holes = self.holes(&side)?;
        let posts = self.anchors(&side, &holes)?;
        let posts = self.fill(&side, posts, &holes, notes)?;
        let sills = self.sills(&side, &posts, &holes)?;
        let mut own = Vec::with_capacity(posts.len());
        for (left, (a, b)) in posts.iter().zip(posts.iter().skip(1)).enumerate() {
            *bays += 1;
            let (from, to) = (a.to, b.from);
            let hole = holes
                .iter()
                .find(|hole| (hole.from - from).abs() <= SAME && (hole.to - to).abs() <= SAME);
            let is_clear = |row: f64| {
                hole.is_none_or(|hole| {
                    row + high + ROOM <= hole.sill.unwrap_or(hole.bottom) + EPS
                        || row >= hole.head.map_or(hole.top, |head| head + high) + ROOM - EPS
                })
            };
            let rows = rows.iter().enumerate();
            let rows = rows.filter(|(_, row)| to - from >= ROOM && is_clear(**row));
            own.push(Bay {
                number: *bays,
                left,
                right: left + 1,
                from,
                to,
                hole: hole.copied(),
                rows: rows.map(|(at, row)| (at + 1, *row)).collect(),
                brace: None,
                cross: None,
            });
        }
        Ok(LaidSide {
            side,
            posts,
            bays: own,
            sills,
        })
    }

    /// The bay in which a spot lies, by its place in the wall.
    fn bay_at(laid: &[LaidSide], spot: &Spot) -> Option<(usize, usize)> {
        let at = usize::try_from(spot.side).ok()?.checked_sub(1)?;
        let own = laid.get(at)?;
        let x = own.side.lead + spot.at;
        let far = |bay: &Bay| (bay.from - x).max(x - bay.to).max(0.0);
        let bays = own.bays.iter().enumerate();
        let near = bays.min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)))?;
        Some((at, near.0))
    }

    /// The place of a bay that somebody means by its number.
    pub fn spot_of(&self, number: usize) -> Result<Spot, Message> {
        let laid = self.lay()?;
        let count: usize = laid.sides.iter().map(|side| side.bays.len()).sum();
        let mut all = laid.sides.iter().flat_map(|own| {
            let bays = own.bays.iter();
            bays.map(move |bay| (own.side, bay))
        });
        let found = all.find(|(_, bay)| bay.number == number);
        found
            .map(|(side, bay)| Spot {
                side: side.number,
                at: f64::midpoint(bay.from, bay.to) - side.lead,
            })
            .ok_or_else(|| {
                refused(
                    format!("There is no bay {number}, the wall has {count}."),
                    format!("Es gibt kein Feld {number}, die Wand hat {count}."),
                )
            })
    }

    /// Puts the braces in.
    fn brace(&self, laid: &mut [LaidSide], notes: &mut Vec<Message>) {
        let own = &self.rules;
        let (low, high) = self.heights();
        let mut wanted: Vec<(usize, usize)> = Vec::new();
        let mut taken: Vec<usize> = Vec::new();
        match &self.braces {
            Braces::None => {}
            Braces::Ends | Braces::All => {
                for (side, own) in laid.iter().enumerate() {
                    let bays = own.bays.iter().enumerate();
                    let free: Vec<usize> = bays
                        .filter(|(_, bay)| bay.hole.is_none())
                        .map(|(at, _)| at)
                        .collect();
                    let last = free.len().saturating_sub(1);
                    let meant = free.iter().enumerate();
                    let meant = meant
                        .filter(|(at, _)| self.braces == Braces::All || *at == 0 || *at == last);
                    wanted.extend(meant.map(|(_, bay)| (side, *bay)));
                }
            }
            Braces::At(spots) => {
                wanted = spots
                    .iter()
                    .filter_map(|spot| Self::bay_at(laid, spot))
                    .collect();
            }
        }
        let mut without: Vec<usize> = Vec::new();
        for (side, at) in wanted {
            let Some(own_side) = laid.get_mut(side) else {
                continue;
            };
            let run = own_side.side.run;
            let Some(bay) = own_side.bays.get_mut(at) else {
                continue;
            };
            if bay.hole.is_some() {
                taken.push(bay.number);
                continue;
            }
            let (from, to) = (bay.from + own.brace_gap, bay.to - own.brace_gap);
            let Some((angle, way, half)) =
                strut(to - from, high - low, own.brace_width, BRACE_LEAN)
            else {
                without.push(bay.number);
                continue;
            };
            let leans_left = f64::midpoint(bay.from, bay.to) <= run / 2.0 + EPS;
            let (foot, head) = if leans_left {
                (from + half + way, from + half)
            } else {
                (to - half - way, to - half)
            };
            bay.brace = Some(Strut {
                foot,
                head,
                low,
                high,
                angle,
                half,
            });
        }
        let below = match &self.crosses {
            Crosses::None => Vec::new(),
            Crosses::All => {
                let sides = laid.iter().enumerate();
                sides
                    .flat_map(|(side, own)| {
                        let bays = own.bays.iter().enumerate();
                        let bays = bays
                            .filter(|(_, bay)| bay.hole.is_some_and(|hole| hole.sill.is_some()));
                        bays.map(move |(at, _)| (side, at))
                    })
                    .collect()
            }
            Crosses::At(spots) => spots
                .iter()
                .filter_map(|spot| Self::bay_at(laid, spot))
                .collect(),
        };
        let mut flat: Vec<usize> = Vec::new();
        for (side, at) in below {
            let bay = laid.get_mut(side).and_then(|own| own.bays.get_mut(at));
            let Some(bay) = bay else { continue };
            let under = bay.hole.and_then(|hole| hole.sill);
            let (from, to) = (bay.from + own.brace_gap, bay.to - own.brace_gap);
            let made = under.and_then(|high| {
                let (angle, way, half) = strut(to - from, high - low, own.brace_width, CROSS_LEAN)?;
                let one = Strut {
                    foot: from + half,
                    head: from + half + way,
                    low,
                    high,
                    angle,
                    half,
                };
                let other = Strut {
                    foot: to - half,
                    head: to - half - way,
                    ..one
                };
                laps(&one, &other).then_some((high, one, other))
            });
            let Some((high, one, other)) = made else {
                flat.push(bay.number);
                continue;
            };
            bay.rows.retain(|(_, row)| *row > high);
            bay.cross = Some([one, other]);
        }
        let list = |bays: &[usize]| {
            let all: Vec<String> = bays.iter().map(usize::to_string).collect();
            all.join(", ")
        };
        for (bays, en, de) in [
            (
                &without,
                "There is no brace in bay {}: it would stand steeper than 80 degrees or has no room.",
                "In Feld {} fehlt die Strebe: Sie stünde steiler als 80 Grad oder hat keinen Platz.",
            ),
            (
                &taken,
                "There is no brace in bay {}, because an opening is there.",
                "In Feld {} fehlt die Strebe, weil dort eine Öffnung ist.",
            ),
            (
                &flat,
                "There are no crossed braces in bay {}: they go below a window, between 20 and 70 degrees steep, and lap each other there.",
                "In Feld {} fehlen die gekreuzten Streben: Sie gehen unter ein Fenster, stehen dort zwischen 20 und 70 Grad steil und überblatten sich.",
            ),
        ] {
            if !bays.is_empty() {
                let bays = list(bays);
                notes.push(Message::new(
                    en.replace("{}", &bays),
                    de.replace("{}", &bays),
                ));
            }
        }
    }

    /// The fields between the timbers of a side.
    pub fn fields(&self, laid: &LaidSide) -> Vec<Field> {
        let (low, high) = self.heights();
        let rail = self.rules.rail_height;
        let mut all = Vec::new();
        for bay in &laid.bays {
            let whole = |from: f64, to: f64| {
                vec![
                    DVec2::new(bay.from, from),
                    DVec2::new(bay.to, from),
                    DVec2::new(bay.to, to),
                    DVec2::new(bay.from, to),
                ]
            };
            // The levels at which something lies across the bay.
            let mut across: Vec<(f64, f64)> = Vec::new();
            if bay.brace.is_none() {
                across.extend(bay.rows.iter().map(|(_, row)| (*row, row + rail)));
            }
            if let Some(hole) = &bay.hole {
                let from = hole.sill.unwrap_or(hole.bottom);
                let to = hole.head.map_or(hole.top, |head| head + rail);
                across.push((from, to));
            }
            across.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut pieces = Vec::new();
            let mut from = low;
            for (start, end) in across.into_iter().chain([(high, high)]) {
                if start > from {
                    pieces.push(whole(from, start));
                }
                from = from.max(end);
            }
            // Crossed braces divide only the field below the window.
            for strut in bay.cross.iter().flatten().chain(&bay.brace) {
                let is_there =
                    |piece: &[DVec2]| piece.iter().all(|corner| corner.y <= strut.high + EPS);
                pieces = pieces
                    .iter()
                    .flat_map(|piece| {
                        if is_there(piece) {
                            beside(piece, strut).to_vec()
                        } else {
                            vec![piece.clone()]
                        }
                    })
                    .collect();
            }
            if let Some(brace) = &bay.brace {
                for (_, row) in &bay.rows {
                    let [left, right] = self.beside_brace(bay, brace, *row);
                    pieces = pieces
                        .iter()
                        .flat_map(|piece| {
                            let middle = piece.iter().map(|p| p.x - brace.at(p.y)).sum::<f64>();
                            let has_rail = if middle < 0.0 { left } else { right };
                            if has_rail.is_some() {
                                vec![
                                    kept(piece, DVec2::NEG_Y, -row),
                                    kept(piece, DVec2::Y, row + rail),
                                ]
                            } else {
                                vec![piece.clone()]
                            }
                        })
                        .collect();
                }
            }
            all.extend(
                pieces
                    .into_iter()
                    .filter(|own| area(own) >= 100.0)
                    .map(|corners| Field {
                        bay: bay.number,
                        corners,
                    }),
            );
        }
        all
    }

    /// From where to where a row of rails goes left and right of a brace; none where hardly anything would be left.
    pub fn beside_brace(&self, bay: &Bay, brace: &Strut, row: f64) -> [Option<(f64, f64)>; 2] {
        const SHORTEST: f64 = 50.0;
        let middle = row + self.rules.rail_height / 2.0;
        let ends = [row, row + self.rules.rail_height].map(|z| brace.at(z));
        let [a, b] = ends;
        let left = a.min(b) - brace.half - bay.from >= SHORTEST;
        let right = bay.to - a.max(b) - brace.half >= SHORTEST;
        [
            left.then(|| (bay.from, brace.at(middle) - brace.half)),
            right.then(|| (brace.at(middle) + brace.half, bay.to)),
        ]
    }

    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let number = numbers.get(&("timberwall", self.number)).copied();
        Self {
            number: number.unwrap_or(self.number),
            ..self.clone()
        }
    }

    pub fn moved(&self, motion: &Motion) -> Option<Self> {
        let points = self.points.iter().map(|point| motion.in_plan(*point));
        Some(Self {
            points: points.collect::<Option<Vec<_>>>()?,
            base: self.base + motion.up(),
            ..self.clone()
        })
    }

    /// What a carpenter wants to know of it: its sides, its bays and what lies between the timbers.
    pub fn measures(&self) -> Result<Map<String, Value>, Message> {
        let laid = self.lay()?;
        Ok(self.measured(&laid))
    }

    fn measured(&self, laid: &Laid) -> Map<String, Value> {
        let round = |value: f64| (value * 10.0).round() / 10.0;
        let mut out = Map::new();
        let mut fields = Vec::new();
        let (mut sides, mut bays) = (Vec::new(), Vec::new());
        for own in &laid.sides {
            sides.push(json!({
                "side": own.side.number,
                "length": round(self.length_of(&own.side)),
                "posts": own.posts.iter().map(|post| round(post.middle() - own.side.lead)).collect::<Vec<_>>(),
            }));
            for bay in &own.bays {
                bays.push(json!({
                    "bay": bay.number,
                    "side": own.side.number,
                    "from": round(bay.from - own.side.lead),
                    "width": round(bay.to - bay.from),
                    "opening": bay.hole.map(|hole| hole.number),
                }));
            }
            fields.extend(self.fields(own));
        }
        let square_metres = |field: &Field| (area(&field.corners) / 1e6 * 1e4).round() / 1e4;
        let total: f64 = fields.iter().map(|field| area(&field.corners) / 1e6).sum();
        let rows = fields.iter().enumerate().map(|(at, field)| {
            json!({ "field": at + 1, "bay": field.bay, "area": square_metres(field) })
        });
        out.insert("fields".into(), rows.collect());
        out.insert("field_area".into(), json!((total * 1e3).round() / 1e3));
        out.insert("sides".into(), json!(sides));
        out.insert("bays".into(), json!(bays));
        out
    }

    /// The values as they are stored, with the measures.
    pub fn view(&self, parts: &BTreeMap<String, ElementId>) -> Value {
        let mut view = json!(self);
        let Some(object) = view.as_object_mut() else {
            return view;
        };
        object.insert("name".into(), json!(self.title(self.language)));
        object.insert("language".into(), json!(t("en", "de").get(self.language)));
        if let Ok(laid) = self.lay() {
            object.extend(self.measured(&laid));
            let mut side_parts: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
            for (key, id) in parts {
                let side = key
                    .split('/')
                    .nth(1)
                    .and_then(|side| side.strip_prefix('s'));
                if let Some(side) = side.and_then(|side| side.parse::<u32>().ok()) {
                    side_parts.entry(side).or_default().push(id.0);
                }
            }
            object.insert("side_parts".into(), json!(side_parts));
            let mut targets = Vec::new();
            for own in &laid.sides {
                let side = own.side;
                let part = |name: &str| parts.get(&self.key(side.number, name)).map(|id| id.0);
                for bay in &own.bays {
                    let Some(hole) = bay.hole else { continue };
                    let posts = [bay.left, bay.right].into_iter();
                    let posts = posts.filter_map(|index| {
                        let post = own.posts.get(index)?;
                        if post.is == PostIs::OfNeighbour {
                            let before = usize::try_from(side.number).ok()?.checked_sub(2);
                            let before = before.and_then(|at| laid.sides.get(at));
                            let before = before.or_else(|| laid.sides.last())?;
                            return parts
                                .get(&self.key(before.side.number, "post/end"))
                                .map(|id| id.0);
                        }
                        part(&format!("post/{}", post.name))
                    });
                    let rails = ["sill", "head"].into_iter();
                    let rails =
                        rails.filter_map(|end| part(&format!("rail/o{}/{end}", hole.number)));
                    let timbers: Vec<_> = posts.chain(rails).collect();
                    let start = side.origin + side.along * hole.from;
                    targets.push(json!({
                        "number": hole.number,
                        "side": side.number,
                        "origin": start.extend(self.base + hole.bottom).to_array(),
                        "along": side.along.to_array(),
                        "width": hole.to - hole.from,
                        "height": hole.top - hole.bottom,
                        "depth": self.rules.thickness,
                        "timbers": timbers,
                    }));
                }
            }
            object.insert("opening_targets".into(), json!(targets));
        }
        view
    }
}

pub(crate) fn no_side(number: u32, count: usize) -> Message {
    refused(
        format!("There is no side {number}, the wall has {count}."),
        format!("Es gibt keine Seite {number}, die Wand hat {count}."),
    )
}

/// What is left of a convex outline on the side of a line to which `out` points, from the distance `least` on.
fn kept(corners: &[DVec2], out: DVec2, least: f64) -> Vec<DVec2> {
    let far = |point: DVec2| point.dot(out) - least;
    let mut left = Vec::with_capacity(corners.len() + 1);
    for (a, b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
        let (from, to) = (far(*a), far(*b));
        if from >= 0.0 {
            left.push(*a);
        }
        if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
            left.push(*a + (*b - *a) * (from / (from - to)));
        }
    }
    left.dedup_by(|a, b| a.distance(*b) < 1e-6);
    left
}

/// What a leaning timber leaves of a convex outline on both of its sides.
fn beside(corners: &[DVec2], strut: &Strut) -> [Vec<DVec2>; 2] {
    let (foot, head) = (
        DVec2::new(strut.foot, strut.low),
        DVec2::new(strut.head, strut.high),
    );
    let out = -(head - foot).normalize_or_zero().perp();
    let half = strut.half * strut.angle.sin();
    [
        kept(corners, -out, half - foot.dot(out)),
        kept(corners, out, foot.dot(out) + half),
    ]
}

pub(crate) fn area(corners: &[DVec2]) -> f64 {
    let pairs = corners.iter().zip(corners.iter().cycle().skip(1));
    pairs.map(|(a, b)| cross(*a, *b)).sum::<f64>().abs() / 2.0
}
