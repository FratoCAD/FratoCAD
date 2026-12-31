//! How a step of a lesson is known to be done: conditions on the drawing, never on how it came about. Each one that
//! does not hold can say in a sentence what still differs.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    CommandHost, ElementView, JointView, Language, Message, ParamKind, Text, typed_name,
};
use frato_geom::DVec3;
use serde_json::Value;

use super::built::{Built, Kind, Site};
use crate::{format, lists::ListTab, snapshot::Snapshot};

/// Lengths and places, in millimetres.
pub(super) const NEAR: f64 = 1.0;
/// Directions: 0.1 degrees.
const TURNED: f64 = 0.001_745;

/// The parts that goals have found, by the names that later steps use.
pub(crate) type Found = BTreeMap<&'static str, u64>;

#[derive(Debug, PartialEq)]
pub(crate) enum Goal {
    Part(Part),
    Joints(Joints),
    /// Each of these is there.
    Built(&'static [Built]),
    /// Every timber has a production number.
    Numbered,
    /// These were done one after the other since the step began. For what leaves nothing in the drawing.
    Told(&'static [Told]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Told {
    /// The view was turned.
    Turned,
    /// It was turned and does not look straight down now.
    Slanted,
    /// One of the parts with these names was chosen, and nothing else.
    Chosen(&'static [&'static str]),
    /// This command was run.
    Ran(&'static str),
    /// This list came to the front.
    Opened(ListTab),
}

/// So many timbers as `finds` has names.
#[derive(Debug, PartialEq)]
pub(crate) struct Part {
    pub finds: &'static [&'static str],
    pub lies: Lies,
    /// Width and height.
    pub section: [f64; 2],
    /// Width and height may be exchanged.
    pub may_turn: bool,
    pub length: f64,
    /// Each of them stands against all of these.
    pub against: &'static [Against],
    /// Where the lowest corner of each one lies, which is where the line draws it: a lying one along x from there. Across,
    /// one that stands against another part has the room that this part gives. Empty if it may be anywhere.
    pub at: &'static [[f64; 3]],
    /// What is said of the second one instead of its place, by `{is}` and `{want}` between the two.
    pub apart: Option<Text>,
    /// No other timber may be like these and stand where they could.
    pub only: bool,
    pub thing: Text,
    /// Before a number: what asks for it.
    pub needs: Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the lessons to come are data that uses all of it")
)]
pub(crate) enum Lies {
    Lying,
    Standing,
    Any,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Against {
    pub side: Side,
    /// The name of the other part.
    pub of: &'static str,
    /// What is said if it does not touch it: `{is}` and `{want}` are the heights, at an end the distances from it.
    pub height: Text,
    /// What is said if it reaches out beside it, by `{is}`.
    pub beside: Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the lessons to come are data that uses all of it")
)]
pub(crate) enum Side {
    /// At height zero, whatever else is there.
    Ground,
    On,
    Under,
    AtEnd,
}

/// A joint of this kind works between each of these pairs. The first one is the timber that is cut to a tenon.
#[derive(Debug, PartialEq)]
pub(crate) struct Joints {
    pub command: &'static str,
    pub between: &'static [[&'static str; 2]],
    /// What is said if the pair is joined the other way round.
    pub turned: Text,
    /// What is said if somebody names a pair where all of them are asked for.
    pub at_once: Option<Text>,
    /// What is said if only one or only some are there.
    pub fewer: [Text; 2],
    /// What is said if there are more. Without it they do not count.
    pub more: Option<Text>,
}

/// What still differs, as far as somebody has begun.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Miss {
    text: Text,
    more: Box<More>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct More {
    is: Vec<f64>,
    want: Vec<f64>,
    /// Values that are a point, not a width and a height.
    are_points: bool,
    /// For the words that belong to one part: what it is called, and what asks for the value.
    of: Option<[Text; 2]>,
    /// The parts that are named.
    names: Vec<String>,
    /// What the program itself says about it.
    why: Option<Message>,
    mend: Option<Mend>,
}

/// What puts the drawing right as it stands, where doing the step once more would put one timber into another.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Mend {
    /// A timber that is right but for its place.
    Move(u64, DVec3),
    Delete(u64),
    /// This joint is not one of those that are asked for, or it does not work.
    Release(u64),
    /// The thing with this number gets these values.
    Change(Kind, u64, Vec<(&'static str, Put)>),
    /// This thing is one too many, or changing it would not help.
    Remove(Kind, u64),
    /// The timbers of this construction go back to where its values put them.
    Reset(u64),
}

/// A value as a line has it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Put {
    /// More than one is a point.
    Numbers(Vec<f64>),
    Word(&'static str),
    Yes,
}

/// The first word of what the choice is called, or its key.
fn choice(kind: ParamKind, key: &str, language: Language) -> String {
    let all = match kind {
        ParamKind::Choice(all) => all,
        _ => &[],
    };
    let label = all.iter().find(|own| own.key == key).map(|own| own.label);
    let word = label.and_then(|label| label.get(language).split(' ').next());
    word.unwrap_or(key).to_lowercase()
}

impl Mend {
    pub fn line(&self, snapshot: &Snapshot, language: Language) -> Option<String> {
        let word = |command| Some(snapshot.spec(command)?.word.get(language));
        let called = |command, key| {
            let spec = snapshot.spec(command)?;
            let param = spec.params.iter().find(|param| param.name == key)?;
            Some((typed_name(spec, param, language), param.kind))
        };
        let number = |value| format::decimal(value, 3, language);
        let yes = Text::new("yes", "ja").get(language);
        Some(match self {
            Self::Move(id, by) => {
                let [x, y, z] = by.to_array().map(number);
                format!("{} #{id} @{x};{y};{z}", word("modify.move")?)
            }
            Self::Delete(id) => format!("{} #{id}", word("edit.delete")?),
            Self::Release(id) => format!("{} #{id}", word("joint.delete")?),
            Self::Change(kind, id, puts) => {
                let command = kind.edits();
                let mut line = word(command)?.to_owned();
                line += &if *kind == Kind::Opening {
                    format!(" {}={id}", called(command, "opening")?.0)
                } else {
                    format!(" {id}")
                };
                for (key, put) in puts {
                    let (name, of) = called(command, key)?;
                    let value = match put {
                        Put::Numbers(all) => {
                            let all: Vec<String> = all.iter().copied().map(number).collect();
                            all.join(";")
                        }
                        Put::Word(word) => choice(of, word, language),
                        Put::Yes => yes.to_owned(),
                    };
                    line += &format!(" {name}={value}");
                }
                line
            }
            Self::Remove(kind, id) => {
                let command = kind.deletes();
                let word = word(command)?;
                if *kind == Kind::Opening {
                    let [opening, remove] = ["opening", "remove"].map(|key| called(command, key));
                    format!("{word} {}={id} {}={yes}", opening?.0, remove?.0)
                } else {
                    format!("{word} {id}")
                }
            }
            Self::Reset(id) => {
                let command = "construction.reset";
                format!(
                    "{} {}={id}",
                    word(command)?,
                    called(command, "construction")?.0
                )
            }
        })
    }

    /// What stands above the line.
    pub fn says(&self) -> Text {
        match self {
            Self::Move(..) => Text::new(
                "This line moves it to its place:",
                "Diese Zeile schiebt es an seinen Platz:",
            ),
            Self::Change(..) | Self::Reset(_) => {
                Text::new("This line puts it right:", "Diese Zeile stellt es richtig:")
            }
            Self::Delete(_) | Self::Remove(..) => {
                Text::new("This line takes it away:", "Diese Zeile nimmt es weg:")
            }
            Self::Release(_) => Text::new("This line releases it:", "Diese Zeile löst sie wieder:"),
        }
    }
}

impl Miss {
    fn new(text: Text, is: f64, want: f64) -> Self {
        Self::with(text, &[is], &[want])
    }

    pub(super) fn with(text: Text, is: &[f64], want: &[f64]) -> Self {
        Self {
            text,
            more: Box::new(More {
                is: is.to_vec(),
                want: want.to_vec(),
                ..More::default()
            }),
        }
    }

    fn of(part: &Part, text: Text, is: &[f64], want: &[f64]) -> Self {
        let mut miss = Self::with(text, is, want);
        miss.more.of = Some([part.thing, part.needs]);
        miss
    }

    /// Fewer than are asked for.
    fn fewer([one, some]: [Text; 2], is: u32, want: u32) -> Option<Self> {
        let text = if is == 1 { one } else { some };
        (is > 0).then(|| Self::new(text, is.into(), want.into()))
    }

    fn naming(mut self, timbers: &[&Timber]) -> Self {
        let names = timbers.iter().map(|timber| timber.name.clone());
        self.more.names = names.collect();
        self
    }

    pub(super) fn of_points(mut self) -> Self {
        self.more.are_points = true;
        self
    }

    pub(super) fn mended_by(mut self, mend: Mend) -> Self {
        self.more.mend = Some(mend);
        self
    }

    pub fn mend(&self) -> Option<Mend> {
        self.more.mend.clone()
    }

    pub fn say(&self, language: Language) -> String {
        let More {
            is,
            want,
            are_points,
            of,
            names,
            why,
            ..
        } = &*self.more;
        let between = if *are_points { ";" } else { " × " };
        let numbers = |values: &[f64]| {
            let values = values.iter();
            let values = values.map(|value| format::decimal(*value, 1, language));
            values.collect::<Vec<_>>().join(between)
        };
        let mut said = self.text.get(language).to_owned();
        if let Some([thing, needs]) = of {
            said = said.replace("{thing}", thing.get(language));
            said = said.replace("{needs}", needs.get(language));
        }
        if let Some(why) = why {
            said = said.replace("{why}", why.get(language));
        }
        said = said
            .replace("{is}", &numbers(is))
            .replace("{want}", &numbers(want));
        // Last, because somebody can have written anything into a name.
        for (place, name) in ["{name}", "{other}"].iter().zip(names) {
            said = said.replacen(place, name, 1);
        }
        said
    }
}

const STANDS: Text = Text::new(
    "The new timber stands. {thing} should lie.",
    "Das neue Holz steht. {thing} soll liegen.",
);
const LIES: Text = Text::new(
    "The new timber does not stand straight. {thing} should.",
    "Das neue Holz steht nicht senkrecht. {thing} soll senkrecht stehen.",
);
const ACROSS: Text = Text::new(
    "{thing} should lie along x, not across it.",
    "{thing} soll in Richtung x liegen, nicht quer dazu.",
);
const PLACE: Text = Text::new(
    "{thing} is right, but it begins at {is}. In this lesson its place is {want}.",
    "{thing} stimmt, beginnt aber bei {is}. In dieser Übung ist der Platz {want}.",
);
const TOO_MANY: Text = Text::new(
    "{name} is too many, only {want} of them are needed here.",
    "{name} ist zu viel, davon brauchst du hier nur {want}.",
);
const INSIDE: Text = Text::new(
    "{name} is inside {other}. Two timbers cannot be in the same place.",
    "{name} steckt in {other}. Zwei Hölzer können nicht am selben Platz sein.",
);
const IN_THE_WAY: Text = Text::new(
    "{thing} belongs where {name} is.",
    "{thing} gehört dahin, wo {name} ist.",
);
const SECTION: Text = Text::new(
    "{thing} is {is}, {needs} {want}.",
    "{thing} ist {is}, {needs} {want}.",
);
const LONG: Text = Text::new(
    "{thing} is {is} long, {needs} {want}.",
    "{thing} ist {is} lang, {needs} {want}.",
);
const HIGH: Text = Text::new(
    "{thing} is {is} high, {needs} {want}.",
    "{thing} ist {is} hoch, {needs} {want}.",
);
const NO_EFFECT: Text = Text::new(
    "The joint is there but has no effect: {why}",
    "Die Verbindung ist da, wirkt aber nicht: {why}",
);
const NUMBERS: [Text; 2] = [
    Text::new(
        "1 timber has a production number, there are {want}.",
        "1 Holz hat eine Fertigungsnummer, da sind {want}.",
    ),
    Text::new(
        "{is} timbers have a production number, there are {want}.",
        "{is} Hölzer haben eine Fertigungsnummer, da sind {want}.",
    ),
];

/// The drawing, and which of its parts can be meant by the step that is due.
#[derive(Clone, Copy)]
pub(crate) struct Model<'a> {
    pub snapshot: &'a Snapshot,
    /// All timbers of it, from [`timbers`].
    pub timbers: &'a [Timber],
    pub found: &'a Found,
    /// The parts drawn since the step began, and those that were found for it before they were changed.
    pub tried: &'a BTreeSet<u64>,
    /// This step is the one that somebody works at. What gets into the parts later is told at a later step.
    pub is_due: bool,
    pub site: Site<'a>,
}

impl<'a> Model<'a> {
    fn timber(&self, id: u64) -> Option<&'a Timber> {
        self.timbers.iter().find(|timber| timber.id == id)
    }

    fn is_found(&self, id: u64) -> bool {
        self.found.values().any(|found| *found == id)
    }
}

pub(crate) fn timbers(snapshot: &Snapshot, host: &dyn CommandHost) -> Vec<Timber> {
    let elements = snapshot.elements.iter();
    let timbers = elements.filter(|element| !element.auxiliary);
    let timbers = timbers.filter_map(|element| Timber::of(element, host));
    timbers.collect()
}

/// A timber as it is drawn, before joints change its ends.
#[derive(Debug)]
pub(crate) struct Timber {
    pub(super) id: u64,
    /// As the messages name it.
    name: String,
    pub(super) axis: DVec3,
    up: DVec3,
    corners: [DVec3; 8],
    /// As it lies: the height is what goes up.
    section: [f64; 2],
    length: f64,
}

impl Timber {
    fn of(element: &ElementView, host: &dyn CommandHost) -> Option<Self> {
        let place = host.place(element.id)?;
        let [start, end, axis, up] =
            [place.start, place.end, place.axis, place.up].map(DVec3::from);
        let along = end - start;
        let [width, height] = [element.width, element.height];
        let side = up.cross(axis) * width;
        let corner = |bits: u8| {
            let part = |bit: u8, way: DVec3| if bits & bit == 0 { DVec3::ZERO } else { way };
            start + part(1, along) + part(2, side) + part(4, up * height)
        };
        let lies_flat = axis.z.abs() < TURNED && up.z.abs() < TURNED;
        let name = format!("#{} {}", element.id, element.name);
        Some(Self {
            id: element.id,
            name: name.trim_end().to_owned(),
            axis,
            up,
            corners: [0, 1, 2, 3, 4, 5, 6, 7].map(corner),
            section: if lies_flat {
                [height, width]
            } else {
                [width, height]
            },
            length: along.length(),
        })
    }

    fn lowest(&self) -> DVec3 {
        self.corners.iter().copied().fold(DVec3::MAX, DVec3::min)
    }

    /// Whether they are partly in the same place. Touching is not enough.
    fn is_in(&self, other: &Self) -> bool {
        Solid::of(self).is_in(&Solid::of(other))
    }

    /// From where to where it reaches in a direction.
    pub(super) fn reach(&self, way: DVec3) -> [f64; 2] {
        let along = self.corners.iter().map(|corner| corner.dot(way));
        along.fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], at| {
            [low.min(at), high.max(at)]
        })
    }

    pub(super) fn centre(&self) -> DVec3 {
        self.corners.iter().sum::<DVec3>() / 8.0
    }

    /// Two level directions, the first one along it if it lies.
    fn level(&self) -> [DVec3; 2] {
        let flat = |way: DVec3| way.with_z(0.0).try_normalize();
        let first = if self.axis.z.abs() < 0.7 {
            flat(self.axis)
        } else {
            flat(self.up)
        };
        let first = first.unwrap_or(DVec3::X);
        [first, DVec3::Z.cross(first)]
    }

    /// How far it reaches out beside another one. Where they cross, neither lies wholly on the other.
    fn beside(&self, other: &Self, ways: &[DVec3]) -> f64 {
        let out =
            |[low, high]: [f64; 2], [from, to]: [f64; 2]| (from - low).max(high - to).max(0.0);
        let ways = ways.iter().map(|way| {
            let (own, its) = (self.reach(*way), other.reach(*way));
            out(own, its).min(out(its, own))
        });
        ways.fold(0.0, f64::max)
    }
}

/// A box anywhere: its corners and the directions of its edges.
struct Solid {
    corners: [DVec3; 8],
    edges: [DVec3; 3],
}

impl Solid {
    fn of(timber: &Timber) -> Self {
        let (axis, up) = (timber.axis, timber.up);
        Self {
            corners: timber.corners,
            edges: [axis, up, axis.cross(up)],
        }
    }

    /// Along the axes, from its lowest corner.
    fn at(lowest: DVec3, size: DVec3) -> Self {
        let corner = |bits: u8| {
            let part = |bit: u8, way: DVec3| if bits & bit == 0 { DVec3::ZERO } else { way };
            lowest
                + part(1, size.with_y(0.0).with_z(0.0))
                + part(2, size.with_x(0.0).with_z(0.0))
                + part(4, size.with_x(0.0).with_y(0.0))
        };
        Self {
            corners: [0, 1, 2, 3, 4, 5, 6, 7].map(corner),
            edges: DVec3::AXES,
        }
    }

    /// Two boxes are apart if there is a gap between them along an edge of one or square to an edge of each.
    fn is_in(&self, other: &Self) -> bool {
        let overlaps = |way: DVec3| {
            let reach = |corners: &[DVec3; 8]| {
                let along = corners.iter().map(|corner| corner.dot(way));
                along.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                    (low.min(at), high.max(at))
                })
            };
            let ((low, high), (from, to)) = (reach(&self.corners), reach(&other.corners));
            high.min(to) - low.max(from) > NEAR
        };
        let own = DVec3::AXES.iter().chain(&self.edges).chain(&other.edges);
        if !own.copied().all(overlaps) {
            return false;
        }
        let crossed =
            (self.edges.iter()).flat_map(|edge| other.edges.iter().map(|other| edge.cross(*other)));
        // Edges along each other give no direction.
        let mut crossed =
            crossed.filter_map(|way| way.try_normalize().filter(|_| way.length() > TURNED));
        crossed.all(overlaps)
    }
}

impl Lies {
    fn holds(self, axis: DVec3) -> bool {
        match self {
            Self::Lying => axis.z.abs() < TURNED,
            Self::Standing => axis.x.hypot(axis.y) < TURNED,
            Self::Any => true,
        }
    }
}

impl Part {
    /// What is wrong with a timber itself, wherever it is.
    fn differs(&self, timber: &Timber) -> Option<Miss> {
        if !self.lies.holds(timber.axis) {
            let text = if self.lies == Lies::Lying {
                STANDS
            } else {
                LIES
            };
            return Some(Miss::of(self, text, &[], &[]));
        }
        if !self.at.is_empty() && self.lies == Lies::Lying && timber.axis.y.abs() > TURNED {
            return Some(Miss::of(self, ACROSS, &[], &[]));
        }
        let [width, height] = self.section;
        let is_like = |[a, b]: [f64; 2]| (a - width).abs() < 1e-6 && (b - height).abs() < 1e-6;
        let [a, b] = timber.section;
        if !is_like([a, b]) && !(self.may_turn && is_like([b, a])) {
            return Some(Miss::of(self, SECTION, &timber.section, &self.section));
        }
        if (timber.length - self.length).abs() > NEAR {
            let text = if self.lies == Lies::Standing {
                HIGH
            } else {
                LONG
            };
            return Some(Miss::of(self, text, &[timber.length], &[self.length]));
        }
        None
    }

    /// What is wrong with where it is. Without the other part nothing can be said.
    fn is_off(&self, timber: &Timber, model: &Model<'_>) -> Result<(), Option<Miss>> {
        let [low, high] = timber.reach(DVec3::Z);
        for against in self.against {
            let other = || model.timber(*model.found.get(against.of)?);
            let check = |is: f64, want: f64, out: f64| {
                if (is - want).abs() > NEAR {
                    Err(Some(Miss::new(against.height, is, want)))
                } else if out > NEAR {
                    Err(Some(Miss::new(against.beside, out, 0.0)))
                } else {
                    Ok(())
                }
            };
            if against.side == Side::Ground {
                check(low, 0.0, 0.0)?;
                continue;
            }
            let other = other().ok_or(None)?;
            let [its_low, its_high] = other.reach(DVec3::Z);
            match against.side {
                Side::Ground => {}
                Side::On => check(low, its_high, timber.beside(other, &other.level()))?,
                Side::Under => check(high, its_low, timber.beside(other, &other.level()))?,
                Side::AtEnd => {
                    let ([from, to], [start, end]) =
                        (timber.reach(other.axis), other.reach(other.axis));
                    let gap = (from - end).abs().min((start - to).abs());
                    let across = [other.up, other.axis.cross(other.up)];
                    check(gap, 0.0, timber.beside(other, &across))?;
                }
            }
        }
        Ok(())
    }

    /// Whether another part gives the room across, and not the place alone.
    fn has_room(&self) -> bool {
        self.against.iter().any(|own| own.side != Side::Ground)
    }

    /// How far a timber that stands as it should against the others is from one of the places.
    fn way_to(&self, place: [f64; 3], timber: &Timber) -> DVec3 {
        let way = DVec3::from(place) - timber.lowest();
        let way = if self.has_room() {
            way.with_y(0.0).with_z(0.0)
        } else {
            way
        };
        near_zero(way)
    }

    /// The timbers with these names in their order, and none where one is missing.
    fn row<'t>(&self, fitting: &[&'t Timber]) -> Vec<Option<&'t Timber>> {
        if self.at.is_empty() {
            let places = 0..self.finds.len();
            return places.map(|at| fitting.get(at).copied()).collect();
        }
        let places = self.at.iter();
        let row = places.map(|place| {
            let mut all = fitting.iter().copied();
            all.find(|timber| self.way_to(*place, timber) == DVec3::ZERO)
        });
        row.collect()
    }

    /// The box in which the line would draw it.
    fn solid(&self, place: [f64; 3]) -> Solid {
        let [width, height] = self.section;
        let size = if self.lies == Lies::Standing {
            DVec3::new(width, height, self.length)
        } else {
            DVec3::new(self.length, width, height)
        };
        Solid::at(place.into(), size)
    }

    fn holds(&self, model: &Model<'_>) -> Result<Found, Option<Miss>> {
        let timbers = model.timbers.iter();
        let fits =
            |timber: &&Timber| self.differs(timber).is_none() && self.is_off(timber, model).is_ok();
        let fitting: Vec<&Timber> = timbers.filter(fits).collect();
        let row = self.row(&fitting);
        let all: Vec<&Timber> = row.iter().copied().flatten().collect();
        if all.len() == self.finds.len() {
            if let Some(miss) = self.is_too_much(&all, &fitting, model) {
                return Err(Some(miss));
            }
            let ids = all.iter().map(|timber| timber.id);
            return Ok(self.finds.iter().copied().zip(ids).collect());
        }
        let is_free = |timber: &&Timber| {
            // What was found for an earlier step is no try at this one.
            !model.is_found(timber.id) && all.iter().all(|own| own.id != timber.id)
        };
        let places = self.at.iter().zip(&row);
        let places = places.filter(|(_, timber)| timber.is_none());
        let places: Vec<[f64; 3]> = places.map(|(place, _)| *place).collect();
        let is_in_place = |timber: &Timber| {
            let own = Solid::of(timber);
            places.iter().any(|place| own.is_in(&self.solid(*place)))
        };
        let is_try = |timber: &Timber| model.tried.contains(&timber.id);
        let tries = model.timbers.iter().filter(is_free).filter(|timber| {
            // Of the last of its kind there is one too many wherever it came from.
            is_try(timber) || self.only && fitting.iter().any(|own| own.id == timber.id)
        });
        // Rather one that lies as it should, and of those the newest.
        let tried =
            tries.max_by_key(|timber| (is_try(timber), self.lies.holds(timber.axis), timber.id));
        let mut others = model.timbers.iter().filter(is_free);
        let blocks = others
            .find(|timber| tried.is_none_or(|tried| tried.id != timber.id) && is_in_place(timber));
        if let Some(blocks) = blocks {
            let miss = Miss::of(self, IN_THE_WAY, &[], &[]).naming(&[blocks]);
            return Err(Some(miss.mended_by(Mend::Delete(blocks.id))));
        }
        let Some(timber) = tried else {
            return Err(None);
        };
        if let Some(miss) = self.differs(timber) {
            return Err(Some(if is_in_place(timber) {
                miss.mended_by(Mend::Delete(timber.id))
            } else {
                miss
            }));
        }
        let off = self.is_off(timber, model);
        let is_against = off.is_ok();
        let lowest = timber.lowest();
        let ways = places.iter().map(|place| {
            let way = if is_against {
                self.way_to(*place, timber)
            } else {
                near_zero(DVec3::from(*place) - lowest)
            };
            (place, way)
        });
        let nearest = ways.min_by(|(_, a), (_, b)| a.length().total_cmp(&b.length()));
        let Some((place, way)) = nearest else {
            // It may be anywhere, so only the other part can be wrong.
            return Err(off.err().flatten());
        };
        let miss = match (off, self.apart, all.first()) {
            (Err(miss), ..) => miss,
            (Ok(()), Some(text), Some(first)) => {
                let is = (timber.centre() - first.centre()).with_z(0.0).length();
                let want = (DVec3::from(*place) - first.lowest()).x.abs();
                Some(Miss::new(text, is, want))
            }
            _ => {
                let want = (lowest + way).to_array();
                let mut miss = Miss::of(self, PLACE, &lowest.to_array(), &want);
                miss.more.are_points = true;
                Some(miss)
            }
        };
        Err(miss.map(|miss| miss.mended_by(Mend::Move(timber.id, way))))
    }

    /// Every timber has its place. Is there one that does not belong there?
    fn is_too_much(&self, row: &[&Timber], like: &[&Timber], model: &Model<'_>) -> Option<Miss> {
        let is_other = |timber: &&Timber| row.iter().all(|own| own.id != timber.id);
        let shares = |timber: &&Timber| row.iter().any(|own| own.is_in(timber));
        let like = like.iter().copied().filter(is_other);
        let like = like.filter(|timber| self.only || shares(timber));
        if let Some(newest) = like.max_by_key(|timber| timber.id) {
            let want = u32::try_from(row.len()).unwrap_or(u32::MAX);
            let miss = Miss::new(TOO_MANY, 0.0, want.into()).naming(&[newest]);
            return Some(miss.mended_by(Mend::Delete(newest.id)));
        }
        model.is_due.then(|| is_inside(row, model))?
    }

    /// Whether a timber is what this goal asks for, wherever it is.
    pub fn is_like(&self, id: u64, model: &Model<'_>) -> bool {
        let timber = model.timber(id);
        timber.is_some_and(|timber| self.differs(timber).is_none())
    }
}

/// Without what is not worth a move.
fn near_zero(way: DVec3) -> DVec3 {
    let near = |by: f64| if by.abs() <= NEAR { 0.0 } else { by };
    DVec3::new(near(way.x), near(way.y), near(way.z))
}

/// The newest timber that the lesson has not found and that is inside one of these.
fn is_inside(own: &[&Timber], model: &Model<'_>) -> Option<Miss> {
    let others = model.timbers.iter().rev();
    let mut others = others
        .filter(|timber| !model.is_found(timber.id) && own.iter().all(|own| own.id != timber.id));
    others.find_map(|timber| {
        let within = own.iter().find(|own| own.is_in(timber))?;
        let miss = Miss::with(INSIDE, &[], &[]).naming(&[timber, within]);
        Some(miss.mended_by(Mend::Delete(timber.id)))
    })
}

impl Joints {
    /// What to say if the program refused to join a pair: it was named the other way round, or all of them are due.
    pub fn refused(&self, command: &str, params: &Value, found: &Found) -> Option<Miss> {
        let named = |name| params.get(name).and_then(Value::as_u64);
        let (guest, host) = (named("guest")?, named("host")?);
        let mut pairs = self.between.iter();
        let is_turned = pairs.any(|[first, second]| {
            found.get(first) == Some(&host) && found.get(second) == Some(&guest)
        });
        let text = self.at_once.or(is_turned.then_some(self.turned));
        let text = text.filter(|_| command == self.command);
        text.map(|text| Miss::with(text, &[], &[]))
    }

    fn holds(&self, model: &Model<'_>) -> Result<(), Option<Miss>> {
        let pairs = self.between.iter().flatten();
        let own = pairs.filter_map(|name| model.timber(*model.found.get(name)?));
        let own: Vec<&Timber> = own.collect();
        let looks = model.is_due || self.more.is_some();
        if let Some(miss) = is_inside(&own, model).filter(|_| looks) {
            return Err(Some(miss));
        }
        let joints = model.snapshot.joints.iter();
        let all = joints.filter(|joint| joint.edit_command == self.command);
        let all: Vec<&JointView> = all.collect();
        let mut works = BTreeSet::new();
        let mut miss = None;
        for [guest, host] in self.between {
            let (Some(guest), Some(host)) = (model.found.get(guest), model.found.get(host)) else {
                return Err(None);
            };
            let own = all
                .iter()
                .filter(|own| [guest, host].iter().all(|id| own.elements.contains(id)));
            let mut fits = None;
            for joint in own {
                let named = joint.params.get("guest").and_then(Value::as_u64);
                let differs = if named.is_some_and(|named| named != *guest) {
                    Miss::with(self.turned, &[], &[])
                } else if let Some(issue) = joint.issue.as_ref().filter(|_| joint.enabled) {
                    let mut miss = Miss::with(NO_EFFECT, &[], &[]);
                    miss.more.why = Some(issue.clone());
                    miss
                } else {
                    fits = fits.or(joint.enabled.then_some(joint.id));
                    continue;
                };
                miss.get_or_insert(differs.mended_by(Mend::Release(joint.id)));
            }
            works.extend(fits);
        }
        let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        let wanted = count(self.between.len());
        if count(works.len()) < wanted {
            return Err(miss.or(Miss::fewer(self.fewer, count(works.len()), wanted)));
        }
        let extra = all.iter().rev().find(|joint| !works.contains(&joint.id));
        match self.more.zip(extra) {
            Some((text, extra)) => {
                let miss = Miss::new(text, count(all.len()).into(), wanted.into());
                Err(Some(miss.mended_by(Mend::Release(extra.id))))
            }
            None => Ok(()),
        }
    }
}

impl Goal {
    /// The parts it has found, or what still differs. What was told is not in the drawing, so it never holds here.
    pub fn holds(&self, model: &Model<'_>) -> Result<Found, Option<Miss>> {
        match self {
            Self::Part(part) => part.holds(model),
            Self::Joints(joints) => joints.holds(model).map(|()| Found::new()),
            Self::Built(all) => {
                let state = model.site.look(all);
                if state.missing.is_some() {
                    Err(state.miss)
                } else {
                    Ok(state.found)
                }
            }
            Self::Numbered => {
                let elements = model.snapshot.elements.iter();
                let timbers = elements.filter(|element| !element.auxiliary);
                let (mut numbered, mut all) = (0_u32, 0_u32);
                for timber in timbers {
                    all += 1;
                    numbered += u32::from(timber.part_number.is_some());
                }
                if all > 0 && numbered == all {
                    return Ok(Found::new());
                }
                Err(Miss::fewer(NUMBERS, numbered, all))
            }
            Self::Told(_) => Err(None),
        }
    }
}
