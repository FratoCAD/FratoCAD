//! Where slings are fixed to the elements of walls, floors and roofs: what an element weighs with everything in it, the
//! points that are proposed or put by hand, and what each of them carries. The arithmetic is in `balance.rs`,
//! the list of all elements in `element_list.rs`. Specification: `docs/specs/elements.md`, section 5.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use frato_command::{
    BalanceView, CommandError, CommandGroup, CommandSpec, Fallback, Language, LiftView, Message,
    Outcome, ParamKind, Text, number, plural,
};
use frato_drawing::{PlanSpot, SpotKind};
use frato_geom::{Aabb, DVec3, Frame, Shape};
use frato_timber::{Element, ElementId, Kind, Section};
use frato_wall::is_over;
use serde_json::{Value, json};

use crate::balance::{
    Carrier, LEAST, Lie, Mass, NoPoints, centre, proposal, uneven_proposal, up, why_none,
};
use crate::checks::guarded;
use crate::commands::{busy, geometry_error, refused};
use crate::constructions::Construction;
use crate::doc::Doc;
use crate::elements::{BuiltElement, NEAR_JOINT, PieceOf};
use crate::engine::Key;
use crate::former_elements::why_unsure;
use crate::geometry::Evaluated;
use crate::hang::{
    DormerOn, DormerRoom, HandLift, Hang, NEAR_TIMBER, Spread, THROUGH, Tape, on_carriers,
};
use crate::insulation::Filled;
use crate::lists::ToEnter;
use crate::modules::Module;
use crate::params::{Args, bad, shorten};
use crate::recipe::Recipe;
use crate::session::Session;
use crate::slings::{Hanging, Loads, as_built, hanging};
use crate::specs::{p, spec, t};
use crate::walls::{count, flag};
use crate::window_plan::{WindowPlan, WindowWeight};
use crate::wood;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "element.lift" => session.element_lift(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| {
        if session.pieces().next().is_some() {
            return Ok(());
        }
        Err(CommandError::NotAvailable(Message::new(
            "There is no wall with studs, no floor and no roof in elements.",
            "Es gibt keine Wand mit Ständern, keine Decke und kein Dach in Elementen.",
        )))
    },
};

static SPECS: &[CommandSpec] = &[spec(
    "element.lift",
    t("liftingpoint", "anschlagpunkt"),
    t("Move lifting point", "Anschlagpunkt versetzen"),
    t(
        "Experimental. Puts a sling of the element of a wall, floor or roof over the stud or on the joist or rafter at this place. Of the points that the element has the nearest one goes there, or the one with the number. A wall or floor that is not taken apart is one element. The points are a proposal and no proof of strength.",
        "Experimentell. Setzt eine Schlinge des Wand-, Decken- oder Dachelements über den Ständer oder auf den Balken oder Sparren an dieser Stelle. Von den Anschlagpunkten des Elements kommt der nächste dorthin, oder der mit der Nummer. Eine ungeteilte Wand oder Decke ist ein Element. Die Punkte sind ein Vorschlag und kein Nachweis der Tragfähigkeit.",
    ),
    CommandGroup::Modify,
    None,
    &[
        p(
            "at",
            "Stud, joist or rafter",
            "Ständer, Balken oder Sparren",
            ParamKind::Point,
            Fallback::Optional,
        ),
        count(
            "point",
            "Number of the point that goes there",
            "Nummer des Punkts, der dorthin kommt",
        ),
        flag("remove", "Back to the proposal", "Zurück zum Vorschlag"),
    ],
)];

/// So many parts of unknown density are named.
const MOST_LACKING: usize = 5;

/// An element with lifting points put by hand is said to weigh something else from so many kilograms on, or from this
/// share of its weight.
const HEAVIER: f64 = 1.0;
const HEAVIER_SHARE: f64 = 0.01;

/// Who points at a timber is no further from its middle than this; otherwise the place in plan counts.
const AT_TIMBER: f64 = 200.0;
/// Under a point there is timber so far down: from the upper side of a joist, but no more than half of it, and into a
/// stud from its head.
const DEEP: f64 = 100.0;
/// So much below the point it begins, as a plate may slope.
const SKIN: f64 = 5.0;
/// It counts as solid if so much of that place is filled.
const FULL: f64 = 0.95;
/// Points lie at different heights if these differ by more, in millimetres.
const SLOPING: f64 = 10.0;

/// In which way an element is lifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pose {
    /// As it is built, which is level.
    Level,
    /// One of a roof as it lies on the lorry.
    Lying,
    /// One of a roof as steep as it is built in.
    Pitched,
}

/// How an element hangs when it is lifted in one way.
#[derive(Debug, Clone)]
pub(crate) struct Way {
    pose: Pose,
    hanging: Hanging,
    /// By so much the sling of each point is shorter than the longest one, in millimetres.
    shorter: Vec<f64>,
    /// Shares that the loads and pulls are of: the weight of the element.
    weight: f64,
}

impl Way {
    fn known(&self) -> Option<&Loads> {
        match &self.hanging {
            Hanging::Known(loads) => Some(loads),
            Hanging::Unequal | Hanging::Unsteady => None,
        }
    }

    /// The greatest share that one sling pulls. More than any other if nobody knows.
    fn worst(&self) -> f64 {
        let pulls = self.known().map(|loads| loads.pulls.iter().copied());
        pulls.map_or(f64::INFINITY, |pulls| pulls.fold(0.0, f64::max))
    }

    /// Which way it is, beside a number.
    fn short(&self) -> Option<Text> {
        match self.pose {
            Pose::Level => None,
            Pose::Lying => Some(t("lying", "liegend")),
            Pose::Pitched => Some(t("in the pitch", "geneigt")),
        }
    }

    /// Which way it is, with what the slings have to be like. `points`: where they are fixed.
    pub fn name(&self, points: &[DVec3]) -> Option<Message> {
        match self.pose {
            Pose::Level => None,
            Pose::Lying => Some(Message::new("Lying", "Liegend")),
            Pose::Pitched => Some(both(|language| {
                let name = t("In the pitch", "In der Dachneigung").get(language);
                format!("{name}, {}", self.slings(points, language))
            })),
        }
    }

    fn slings(&self, points: &[DVec3], language: Language) -> String {
        let count = points.len().max(1) as f64;
        let middle = points.iter().map(|point| point.z).sum::<f64>() / count;
        let short: Vec<(usize, f64, bool)> = (1..)
            .zip(self.shorter.iter().zip(points))
            .filter(|(_, (by, _))| **by > 0.0)
            .map(|(number, (by, point))| (number, *by, point.z > middle))
            .collect();
        let upper = points.iter().filter(|point| point.z > middle).count();
        let Some((_, first, _)) = short.first() else {
            return t("slings of one length", "gleich lange Schlingen")
                .get(language)
                .to_owned();
        };
        let is_upper = |own: &(usize, f64, bool)| own.2 && own.1 == *first;
        if short.len() == upper && short.iter().all(is_upper) {
            let by = number(*first, 0, language);
            return match language {
                Language::English => format!("upper slings {by} mm shorter"),
                Language::German => format!("obere Schlingen {by} mm kürzer"),
            };
        }
        let each = short.iter().map(|(place, by, _)| {
            let by = number(*by, 0, language);
            match language {
                Language::English => format!("{place} by {by} mm"),
                Language::German => format!("{place} um {by} mm"),
            }
        });
        let each = each.collect::<Vec<_>>().join(", ");
        match language {
            Language::English => format!("shorter slings: {each}"),
            Language::German => format!("kürzere Schlingen: {each}"),
        }
    }

    /// What a table says beside the pulls in a few words: why there are none although it has points, or what to mind.
    pub fn warning(&self) -> Option<Text> {
        match self.hanging {
            Hanging::Unequal => Some(t("one may carry everything", "einer kann alles tragen")),
            Hanging::Unsteady => Some(t("it may turn over", "kann umschlagen")),
            Hanging::Known(ref loads) if loads.is_top_heavy => Some(t(
                "centre of gravity above the points, guide it",
                "Schwerpunkt über den Punkten, führen",
            )),
            Hanging::Known(_) => None,
        }
    }

    /// What each point carries straight down and what its sling pulls, both at most, in kilograms and rounded up to so
    /// many decimals. Nothing if that is not known.
    pub fn loads(&self, decimals: i32) -> impl Iterator<Item = (f64, f64)> {
        let loads = self.known().into_iter();
        let loads = loads.flat_map(|loads| loads.loads.iter().zip(&loads.pulls));
        loads.map(move |(load, pull)| {
            [load, pull]
                .map(|part| up(part * self.weight, decimals))
                .into()
        })
    }

    /// All numbers of one of the ways of an element of a roof in one line, behind its name.
    fn line(&self, name: &str, language: Language) -> Option<String> {
        let [along, aside] = self.tilt()?.map(|own| number(own, 1, language));
        let say = |load: fn((f64, f64)) -> f64| {
            let mut all = self.loads(0).map(load);
            let first = all.next().unwrap_or_default();
            if all.all(|own| own == first) {
                let word = t("at each point", "je Punkt").get(language);
                format!("{} kg {word}", number(first, 0, language))
            } else {
                self.say_each(load, language)
            }
        };
        let (loads, pulls) = (say(|(load, _)| load), say(|(_, pull)| pull));
        Some(match (language, self.pose) {
            (Language::English, Pose::Pitched) => format!(
                "{name}: straight down at most {loads}; pull at most {pulls}; out of the pitch by up to {along}° along the eaves and {aside}° up the slope"
            ),
            (Language::English, _) => format!(
                "{name}: straight down at most {loads}; pull at most {pulls}; out of level by up to {along}° across the rafters and {aside}° along them"
            ),
            (Language::German, Pose::Pitched) => format!(
                "{name}: senkrecht höchstens {loads}; Zug höchstens {pulls}; Abweichung von der Neigung bis {along}° längs der Traufe und {aside}° die Schräge hinauf"
            ),
            (Language::German, _) => format!(
                "{name}: senkrecht höchstens {loads}; Zug höchstens {pulls}; Schieflage bis {along}° quer zu den Sparren und {aside}° längs"
            ),
        })
    }

    /// Each point with a load, such as `1: 156 kg`.
    fn say_each(&self, load: impl Fn((f64, f64)) -> f64, language: Language) -> String {
        let all = (1..).zip(self.loads(0)).map(|(point, own)| {
            let weight = number(load(own), 0, language);
            format!("{point}: {weight} kg")
        });
        all.collect::<Vec<_>>().join(", ")
    }

    /// Out of level, or out of the pitch, at most: along the wall and across it, across the joists and along them, or
    /// along the eaves and up the slope, in degrees.
    pub fn tilt(&self) -> Option<[f64; 2]> {
        Some(self.known()?.tilt.map(f64::to_degrees))
    }

    /// Why there are no loads.
    fn lacks(&self) -> Option<Message> {
        match self.hanging {
            Hanging::Unequal if self.pose == Pose::Pitched => Some(Message::new(
                "No loads at the points: they lie so close together over a deep centre of gravity that one of them can come to carry everything. Put them further apart.",
                "Keine Lasten an den Punkten: Sie liegen über einem tiefen Schwerpunkt so nah beieinander, dass einer allein alles tragen kann. Setze sie weiter auseinander.",
            )),
            Hanging::Unequal => Some(Message::new(
                "No loads at the points: they lie at such different heights or so close together that one of them can come to carry everything, even on slings of one length. Put them at one height or further apart. Otherwise it takes slings of different length, and whoever lifts has to work out the forces.",
                "Keine Lasten an den Punkten: Sie liegen so verschieden hoch oder so nah beieinander, dass einer allein alles tragen kann, auch an gleich langen Schlingen. Setze sie auf eine Höhe oder weiter auseinander. Sonst braucht es verschieden lange Schlingen, und die Kräfte muss ausrechnen, wer hebt.",
            )),
            Hanging::Unsteady => Some(Message::new(
                "No loads at the points: the centre of gravity lies above them or hardly below, and the element can turn over or tip into another position. Do not lift it like this. Put the points higher, or put heavy layers on top only when it is in its place.",
                "Keine Lasten an den Punkten: Der Schwerpunkt liegt über ihnen oder kaum darunter, und das Element kann umschlagen oder in eine andere Lage kippen. Hebe es so nicht an. Setze die Punkte höher, oder bringe schwere Schichten oben erst auf, wenn es an seinem Platz liegt.",
            )),
            Hanging::Known(_) => None,
        }
    }

    /// What is to be said about it, line by line. `is_by_hand`: somebody put the points.
    fn lines(&self, balance: &Balance) -> Vec<Message> {
        let name = self.name(&balance.points);
        if let Some(lacks) = self.lacks() {
            return vec![match name {
                Some(name) => Message::new(
                    format!("{}: {}", name.en, lacks.en),
                    format!("{}: {}", name.de, lacks.de),
                ),
                None => lacks,
            }];
        }
        let mut lines = Vec::new();
        if self.known().is_some_and(|loads| loads.is_top_heavy) {
            lines.push(Message::new(
                "The centre of gravity lies above the lifting points: the element hangs steadily only as long as nobody pushes it. Put the points higher, or guide it while it is lifted.",
                "Der Schwerpunkt liegt über den Anschlagpunkten: Das Element hängt nur ruhig, wenn es niemand anstößt. Setze die Punkte höher, oder führe es beim Heben.",
            ));
        }
        if let Some(name) = &name {
            lines.insert(
                0,
                both(|language| self.line(name.get(language), language).unwrap_or_default()),
            );
            return lines;
        }
        lines.push(both(|language| {
            let word = if balance.is_by_hand {
                t(
                    "Vertical load of each point put by hand, at most",
                    "Senkrechte Last je Punkt, von Hand gesetzt, höchstens",
                )
            } else {
                t(
                    "Vertical load of each lifting point, at most",
                    "Senkrechte Last je Anschlagpunkt, höchstens",
                )
            };
            let loads = self.say_each(|(load, _)| load, language);
            format!("{}: {loads}", word.get(language))
        }));
        lines.push(both(|language| {
            let word = t(
                "Pull in the sling, at most",
                "Zug in der Schlinge, höchstens",
            );
            let pulls = self.say_each(|(_, pull)| pull, language);
            format!("{}: {pulls}", word.get(language))
        }));
        if let Some([along, aside]) = self.tilt() {
            lines.push(both(|language| {
                self.say_tilt([along, aside], balance, language)
            }));
        }
        lines
    }

    fn say_tilt(&self, tilt: [f64; 2], balance: &Balance, language: Language) -> String {
        let [along, aside] = tilt.map(|own| number(own, 1, language));
        let mut said = match (language, balance.is_flat()) {
            (Language::English, false) => {
                format!("Hangs out of level by up to {along}° along and {aside}° across")
            }
            (Language::English, true) => format!(
                "Hangs out of level by up to {along}° across the joists and {aside}° along them"
            ),
            (Language::German, false) => {
                format!("Schieflage bis {along}° längs, {aside}° quer")
            }
            (Language::German, true) => {
                format!("Schieflage bis {along}° quer zu den Balken, {aside}° längs")
            }
        };
        if balance.is_sloping() {
            let why = t(
                ": the points lie at different heights, so slings of different length would hang it more level",
                ": Die Punkte liegen verschieden hoch, mit verschieden langen Schlingen hinge es gerader",
            );
            said.push_str(why.get(language));
        }
        said
    }
}

/// How an element hangs.
#[derive(Debug, Clone)]
pub(crate) struct Balance {
    of: PieceOf,
    /// In kilograms, as it was worked out. [`Balance::weight`] gives what is shown.
    weight: f64,
    pub centre: DVec3,
    start: Start,
    /// From left to right; none if nothing can carry it.
    pub points: Vec<DVec3>,
    /// The way in which a sling has to pull most comes first. None without points, and two for an element of a roof.
    pub ways: Vec<Way>,
    is_by_hand: bool,
    /// Somebody put points that do not hold it any more.
    gave_way: bool,
    /// Layers that are not in the weight.
    left_out: Vec<String>,
    pub loose: Option<Message>,
    /// Which parts have no solid, and what they are weighed by.
    without_solid: Option<Message>,
    windows: Fitted,
    /// How many windows of a roof are not in the weight.
    roof_windows: usize,
    /// In kilograms.
    insulation: f64,
    /// Some of it lies over the timbers and not between them.
    has_layers: bool,
    /// The dormers on it, and those that somebody put into its assembly.
    dormers: Vec<DormerWeight>,
    /// Nobody said whether there is any.
    is_unsaid: bool,
    /// What it may weigh; zero for any weight.
    heaviest: f64,
    /// Why there are no points if there are none.
    why_none: NoPoints,
    level_only: Option<Message>,
}

/// What a dormer weighs that stands on an element or belongs to it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DormerWeight {
    id: u32,
    title: Message,
    /// In kilograms: all of it, or what of it is not in the weight of the element. None if a density is not known.
    weight: Option<f64>,
    /// Insulation already counted in the estimate, not an extra load.
    insulation: f64,
    share: DormerShare,
    /// What else is not in it.
    lacks: Vec<Message>,
    /// The element over which it stands if it is another one.
    over: Option<String>,
}

/// How much of a dormer somebody put into the assembly of its element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DormerShare {
    /// So it is in the weight.
    All,
    Some,
    None,
}

impl DormerWeight {
    /// The name with the weight, after “including” or “without”. `is_long`: with the name of the roof.
    fn say(&self, is_long: bool, language: Language) -> String {
        let name = if is_long {
            self.title.get(language).to_owned()
        } else {
            format!("{} {}", t("dormer", "Gaube").get(language), self.id)
        };
        let name = match (language, self.share) {
            (_, DormerShare::All | DormerShare::None) => name,
            (Language::English, DormerShare::Some) => format!("the rest of {name}"),
            (Language::German, DormerShare::Some) => format!("Rest von {name}"),
        };
        let weight = self.weight.map(|own| number(up(own, 0), 0, language));
        let mut said = match (language, weight) {
            (Language::English, Some(weight)) => format!("about {weight} kg"),
            (Language::German, Some(weight)) => format!("etwa {weight} kg"),
            (Language::English, None) => "weight not known".to_owned(),
            (Language::German, None) => "Gewicht nicht bekannt".to_owned(),
        };
        let show_fill = self.share != DormerShare::All && self.insulation > 0.0;
        if self.weight.is_some() && show_fill {
            let kg = number(self.insulation, 2, language);
            said.push_str(&match language {
                Language::English => format!(", including {kg} kg of insulation"),
                Language::German => format!(", davon {kg} kg Dämmung"),
            });
        }
        if let Some(lacks) = self.say_lacks(language) {
            if show_fill {
                said.push(',');
            }
            let without = t("without", "ohne").get(language);
            said.push_str(&format!(" {without} {lacks}"));
        }
        if let Some(over) = &self.over {
            let word = t("stands over", "steht über").get(language);
            said.push_str(&format!(", {word} {over}"));
        }
        format!("{name} ({said})")
    }

    /// What is not in its weight. Of one without a weight that need not be said.
    fn say_lacks(&self, language: Language) -> Option<String> {
        self.weight?;
        let mut lacks: Vec<&str> = self.lacks.iter().map(|own| own.get(language)).collect();
        let last = lacks.pop()?;
        let and = t("and", "und").get(language);
        Some(match lacks.join(", ") {
            own if own.is_empty() => last.to_owned(),
            own => format!("{own} {and} {last}"),
        })
    }

    /// What of it is not in the weight of the element, for a sentence that begins with “without”. None if all of it is.
    fn missing(&self, language: Language) -> Option<String> {
        if self.share != DormerShare::All || self.weight.is_none() {
            return Some(self.say(true, language));
        }
        let of = t("of", "von").get(language);
        let lacks = self.say_lacks(language)?;
        Some(format!("{lacks} {of} {}", self.title.get(language)))
    }
}

/// Where the places in an element are counted from, and in which two directions.
#[derive(Debug, Clone, Copy)]
struct Start {
    /// Up in a wall, else level or up the slope.
    ways: [DVec3; 2],
    /// Where each of them begins: in a floor or a roof at a corner of a finished timber.
    at: [DVec3; 2],
    tape: Tape,
    /// How high in a wall the timber is that the tape is put on.
    tape_at: f64,
}

impl Start {
    /// The two are one place, unless the first timber on the left ends further up than another one, as at a valley.
    fn is_one(&self) -> bool {
        let [first, second] = self.at;
        first.distance(second) < 2.0 * SAME_PLACE
    }
}

/// Corners that differ by less along the way that is measured lie side by side, in millimetres.
const SAME_PLACE: f64 = 0.01;

/// Of these corners the first one along the first of these ways, of those beside each other there the first one along the
/// second, and so on.
fn first_corner(mut corners: Vec<DVec3>, ways: [DVec3; 3]) -> Option<DVec3> {
    for way in ways {
        let along = corners.iter().map(|corner| corner.dot(way));
        let least = along.fold(f64::INFINITY, f64::min) + SAME_PLACE;
        corners.retain(|corner| corner.dot(way) <= least);
    }
    corners.first().copied()
}

/// What comes to a point at most, in kilograms, and in which way if there is more than one.
#[derive(Debug, Clone, Copy)]
struct Lifted {
    load: f64,
    pull: f64,
    way: Option<Text>,
}

/// The windows and doors in an element, and what they weigh by estimate.
#[derive(Debug, Clone, Copy, Default)]
struct Fitted {
    windows: usize,
    doors: usize,
    weight: f64,
    /// They are put in when it stands, and are not in its weight.
    is_later: bool,
    /// The box of a shutter is not in the estimate, as nobody knows what it is made of.
    lacks_box: bool,
    /// The density of something else in those that are put in later is not known, so there is no estimate.
    lacks_some: bool,
}

impl Fitted {
    fn say(&self, language: Language) -> Option<String> {
        let (windows, doors) = (self.windows, self.doors);
        let (window, door, and) = match language {
            Language::English => (
                plural(windows, "window", "windows"),
                plural(doors, "door", "doors"),
                "and",
            ),
            Language::German => ("Fenster", plural(doors, "Tür", "Türen"), "und"),
        };
        let all = match (windows, doors) {
            (0, 0) => return None,
            (_, 0) => format!("{windows} {window}"),
            (0, _) => format!("{doors} {door}"),
            _ => format!("{windows} {window} {and} {doors} {door}"),
        };
        let weight = number(up(self.weight, 0), 0, language);
        let lacks = if self.lacks_box {
            t("handles and shutter boxes", "Griffe und Rollladenkästen")
        } else {
            t("handles", "Griffe")
        };
        let lacks = lacks.get(language);
        if self.is_later && self.lacks_some {
            let without = t("without", "ohne").get(language);
            return Some(format!("{without} {all}"));
        }
        Some(match (language, self.is_later) {
            (Language::English, false) => {
                format!("including {all} of about {weight} kg (estimated, without {lacks})")
            }
            (Language::English, true) => format!("without {all} of about {weight} kg"),
            (Language::German, false) => {
                format!("davon {all} etwa {weight} kg (geschätzt, ohne {lacks})")
            }
            (Language::German, true) => format!("ohne {all} von etwa {weight} kg"),
        })
    }
}

/// A text in both languages.
pub(crate) fn both(said: impl Fn(Language) -> String) -> Message {
    Message::new(said(Language::English), said(Language::German))
}

fn without_load(place: DVec3) -> LiftView {
    LiftView {
        place: place.to_array(),
        weight: None,
        pull: None,
        way: None,
    }
}

/// Why an element has no weight, no centre of gravity and no lifting points.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NoWeight {
    pub why: Message,
    /// What to do about it if `why` does not say so.
    pub enter: Option<ToEnter>,
}

impl NoWeight {
    /// All of it, with the way to where it is done.
    pub fn whole(&self) -> Message {
        let Some(enter) = &self.enter else {
            return self.why.clone();
        };
        let [en, de] = enter.how();
        let (why_en, why_de) = (&self.why.en, &self.why.de);
        Message::new(format!("{why_en}{en}"), format!("{why_de}{de}")).going_on(enter.next())
    }
}

/// What stands wherever a weight and a centre of gravity are shown without loads.
pub(crate) fn experimental() -> Message {
    Message::new(
        "Experimental. Planning aid. Have it checked by a professional before work begins.",
        "Experimentell. Planungshilfe. Vor der Ausführung von einer Fachperson prüfen lassen.",
    )
}

/// The same with loads and pulls, and what they hold for.
pub(crate) fn assumed() -> Message {
    Message::new(
        "Experimental. Planning aid, no proof of strength. Have it checked by a professional before work begins. The proposal holds for one hook and a sling of its own for each point, all equally long to within 10 mm and at 60° to the horizontal or steeper at every point while the element lies level.",
        "Experimentell. Planungshilfe, kein Nachweis der Tragfähigkeit. Vor der Ausführung von einer Fachperson prüfen lassen. Der Vorschlag gilt für einen Haken und je Punkt eine eigene Schlinge, alle bis auf 10 mm gleich lang und an jedem Punkt 60° zur Waagerechten oder steiler, solange das Element waagerecht liegt.",
    )
}

/// The same for an element of a roof that hangs as steeply as it is built in.
pub(crate) fn assumed_in_pitch() -> Message {
    Message::new(
        "In the pitch the slings differ in length by what is named here, also to within 10 mm. On longer slings that differ by the same it hangs flatter; that is counted.",
        "In der Dachneigung sind die Schlingen um das genannte Maß verschieden lang, auch das bis auf 10 mm. An längeren Schlingen mit demselben Unterschied hängt es flacher; das ist eingerechnet.",
    )
}

/// What the weights of several elements leave out or guess, without the numbers of each.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Gaps {
    /// Nobody said whether there is insulation.
    pub is_unsaid: bool,
    pub has_roof_windows: bool,
    /// Windows and doors that are put in when the wall stands.
    pub has_later: bool,
    /// Layers that are not in the weight.
    pub left_out: BTreeSet<String>,
    pub loose: Loose,
    /// Windows and doors that are in the weight by estimate.
    pub has_fitted: bool,
    /// Parts without a solid.
    pub has_guessed: bool,
    /// The dormers whose weight is said with the elements, also those that are in it: something of them may not be.
    pub dormers: Vec<DormerWeight>,
}

impl Gaps {
    pub fn add(&mut self, other: &Self) {
        self.is_unsaid |= other.is_unsaid;
        self.has_roof_windows |= other.has_roof_windows;
        self.has_later |= other.has_later;
        self.left_out.extend(other.left_out.iter().cloned());
        self.loose.0.extend(
            other
                .loose
                .0
                .iter()
                .map(|(id, parts)| (*id, Arc::clone(parts))),
        );
        self.has_fitted |= other.has_fitted;
        self.has_guessed |= other.has_guessed;
        self.dormers.extend(other.dormers.iter().cloned());
    }

    /// What is missing of the dormers, for a sentence that begins with “without”.
    pub fn dormers(&self, language: Language) -> impl Iterator<Item = String> {
        let dormers = self.dormers.iter();
        dormers.filter_map(move |own| own.missing(language))
    }
}

impl Balance {
    pub fn gaps(&self) -> Gaps {
        let has_windows = self.windows.windows + self.windows.doors > 0;
        Gaps {
            is_unsaid: self.is_unsaid,
            has_roof_windows: self.roof_windows > 0,
            has_later: has_windows && self.windows.is_later,
            left_out: self.left_out.iter().cloned().collect(),
            loose: Loose::default(),
            has_fitted: has_windows && !self.windows.is_later,
            has_guessed: self.without_solid.is_some(),
            dormers: self.dormers.clone(),
        }
    }

    /// The dormers that are not in the weight, or not all of them.
    fn dormers_without(&self) -> impl Iterator<Item = &DormerWeight> {
        self.dormers
            .iter()
            .filter(|own| own.share != DormerShare::All)
    }

    /// What the weight leaves out or guesses.
    pub fn remarks(&self) -> Message {
        both(|language| {
            let weight = number(up(self.insulation, 0), 0, language);
            // Next to what is said to be missing between the timbers this must not sound like the same.
            let insulation = match (language, self.has_layers || self.is_unsaid) {
                (Language::English, false) => {
                    format!("including {weight} kg of insulation between the timbers")
                }
                (Language::English, true) => format!("including {weight} kg of insulation"),
                (Language::German, false) => {
                    format!("davon Dämmung zwischen den Hölzern {weight} kg")
                }
                (Language::German, true) => format!("davon Dämmung {weight} kg"),
            };
            let insulation = (self.insulation > 0.0).then_some(insulation);
            let unsaid = t(
                "insulation between the timbers",
                "Dämmung zwischen den Hölzern",
            );
            let always = [t("screws", "Schrauben"), t("fittings", "Beschläge")];
            let missing = self.is_unsaid.then_some(unsaid).into_iter().chain(always);
            let missing = missing.map(|own| own.get(language).to_owned());
            let windows = (self.roof_windows > 0).then(|| {
                let count = self.roof_windows;
                match language {
                    Language::English => {
                        format!("{count} {}", plural(count, "roof window", "roof windows"))
                    }
                    Language::German => format!("{count} Dachfenster"),
                }
            });
            // All of it is one list, so that nothing at its end reads as if it were in the weight.
            let missing = missing.chain(self.left_out.iter().cloned()).chain(windows);
            let dormers = self.dormers_without();
            let missing = missing.chain(dormers.map(|own| own.say(false, language)));
            let mut missing: Vec<String> = missing.collect();
            let last = missing.pop().unwrap_or_default();
            let missing = missing.join(", ");
            let without = match language {
                Language::English => format!("without {missing} and {last}"),
                Language::German => format!("ohne {missing} und {last}"),
            };
            let dormers = self.dormers.iter();
            let dormers = dormers.filter(|own| own.share == DormerShare::All);
            let dormers = dormers.map(|own| {
                let including = t("including", "davon").get(language);
                format!("{including} {}", own.say(false, language))
            });
            let said = self.windows.say(language).into_iter().chain(insulation);
            let said = said.chain(dormers);
            let mut said = said.chain([without]).collect::<Vec<_>>().join(", ");

            if let Some(lacks) = &self.without_solid {
                said.push_str("; ");
                said.push_str(lacks.get(language));
            }
            if is_over(self.weight, self.heaviest) {
                let most = number(self.heaviest, 0, language);
                said.push_str(&match language {
                    Language::English => format!("; more than the {most} kg that are allowed"),
                    Language::German => format!("; mehr als die erlaubten {most} kg"),
                });
            }
            if self.is_by_hand && self.ways.is_empty() {
                said.push_str(t(
                    "; no sling loads: a lifting point put by hand is on auxiliary timber",
                    "; keine Schlingenlasten: Ein von Hand gesetzter Anschlagpunkt liegt auf einem Hilfsholz",
                ).get(language));
            }
            if let Some(loose) = &self.loose {
                said.push_str("; ");
                said.push_str(loose.get(language));
            }
            said
        })
    }

    /// The weight of all of it in kilograms, rounded up to so many decimals. [`Self::remarks`] say what it leaves out.
    pub fn weight(&self, decimals: i32) -> f64 {
        up(self.weight, decimals)
    }

    /// Whether it lies on the lorry, and does not stand.
    pub fn is_flat(&self) -> bool {
        !matches!(self.of, PieceOf::Wall(_))
    }

    /// Each point, and what comes to it in the way in which its sling pulls most: straight down and along the sling. No
    /// loads if they are not known in one of the ways.
    fn each(&self, decimals: i32) -> impl Iterator<Item = (DVec3, Option<Lifted>)> {
        let is_known = self.ways.iter().all(|way| way.known().is_some());
        let points = self.points.iter().copied().enumerate();
        points.map(move |(place, point)| {
            let ways = self.ways.iter().filter(|_| is_known);
            let own = ways.filter_map(|way| {
                let (load, pull) = way.loads(decimals).nth(place)?;
                let way = way.short();
                Some(Lifted { load, pull, way })
            });
            // Of equal ones the first.
            let most = own.reduce(|most, own| if own.pull > most.pull { own } else { most });
            (point, most)
        })
    }

    /// Whether slings of one length pull it out of level because of the points alone.
    fn is_sloping(&self) -> bool {
        let heights = self.points.iter().map(|point| point.z);
        let highest = heights.clone().fold(f64::NEG_INFINITY, f64::max);
        highest - heights.fold(f64::INFINITY, f64::min) > SLOPING
    }

    /// What is said wherever its loads are shown, line by line. The first line has the weight and what it leaves out.
    pub fn lines(&self) -> Vec<Message> {
        let remarks = self.remarks();
        let mut lines = vec![both(|language| {
            let word = t("Weight", "Gewicht").get(language);
            let weight = number(self.weight(0), 0, language);
            format!("{word} {weight} kg, {}", remarks.get(language))
        })];
        if self.ways.is_empty() {
            if self.points.is_empty() {
                lines.push(self.no_points());
            }
            lines.push(self.measured());
            lines.push(experimental());
            return lines;
        }
        lines.extend(self.ways.iter().flat_map(|way| way.lines(self)));
        lines.push(self.measured());
        if self.ways.iter().all(|way| way.known().is_none()) {
            lines.push(experimental());
            return lines;
        }
        if self.ways.len() > 1 && self.is_by_hand {
            lines.push(Message::new(
                "The points were put by hand.",
                "Die Punkte sind von Hand gesetzt.",
            ));
        }
        lines.push(assumed());
        if self.ways.len() > 1 {
            lines.push(assumed_in_pitch());
        }
        if self.points.len() > 2 {
            lines.push(Message::new(
                "Of four slings one or two may be slack. That is counted, so the loads together are more than the weight.",
                "Von vier Schlingen können eine oder zwei schlaff sein. Das ist eingerechnet, darum sind die Lasten zusammen mehr als das Gewicht.",
            ));
        }
        if self.gave_way {
            lines.push(Message::new(
                "The points that were put by hand do not hold it any more, so this is the proposal.",
                "Die von Hand gesetzten Punkte tragen es nicht mehr, darum gilt hier der Vorschlag.",
            ));
        }
        lines
    }

    /// How far a place is from the start: along the wall and up from its foot, across the joists and along them, or along
    /// the eaves and up the slope.
    pub fn distances(&self, place: DVec3) -> [f64; 2] {
        let ([first, second], [along, up]) = (self.start.at, self.start.ways);
        [(place - first).dot(along), (place - second).dot(up)]
    }

    /// Where a `0` is marked, and in which ways one measures from there. How high something is in a wall is not said.
    fn starts(&self) -> Vec<(DVec3, Vec<DVec3>)> {
        let ([first, second], [along, up]) = (self.start.at, self.start.ways);
        if !self.is_flat() {
            vec![(first + up * self.start.tape_at, vec![along])]
        } else if self.start.is_one() {
            vec![(first, vec![along, up])]
        } else {
            vec![(first, vec![along]), (second, vec![up])]
        }
    }

    /// What is written of that wherever it is shown.
    pub fn said_distances(&self, place: DVec3, language: Language) -> String {
        let [first, second] = self.distances(place).map(|own| number(own, 0, language));
        if self.is_flat() {
            format!("{first} × {second}")
        } else {
            first
        }
    }

    fn measured(&self) -> Message {
        let start = match (self.of, self.start.tape, self.start.is_one()) {
            (PieceOf::Wall(_), Tape::Plate, _) => {
                t("the end of the top plate", "dem Ende des Rähms")
            }
            (PieceOf::Wall(_), Tape::Sill, _) => {
                t("the end of the bottom plate", "dem Ende der Schwelle")
            }
            (PieceOf::Wall(_), Tape::Timbers, _) => t("the first timber", "dem ersten Holz"),
            (PieceOf::Floor(_), _, true) => t(
                "the first corner of the timbers, across the joists × along them",
                "der ersten Ecke der Hölzer, quer zu den Balken × längs",
            ),
            (PieceOf::Floor(_), _, false) => t(
                "across the joists from the first timber × along them from the foremost end",
                "quer zu den Balken vom ersten Holz × längs vom vordersten Ende",
            ),
            (PieceOf::Roof(_), _, true) => t(
                "the lower left corner of the rafters, along the eaves × up the slope",
                "der unteren linken Ecke der Sparren, längs der Traufe × die Schräge hinauf",
            ),
            (PieceOf::Roof(_), _, false) => t(
                "along the eaves from the left edge of the first rafter × up the slope from the foot of the lowest one",
                "längs der Traufe von der linken Kante des ersten Sparrens × die Schräge hinauf vom Fuß des tiefsten",
            ),
        };
        both(|language| {
            let (measured, centre) = match language {
                Language::English => ("Measured from 0,", "centre of gravity"),
                Language::German => ("Gemessen ab 0,", "Schwerpunkt"),
            };
            let place = |place: DVec3| self.said_distances(place, language);
            let points = (1..).zip(&self.points);
            let points = points.map(|(point, at)| format!(", {point}: {}", place(*at)));
            format!(
                "{measured} {}: {centre} {}{}",
                start.get(language),
                place(self.centre),
                points.collect::<String>()
            )
        })
    }

    /// Why there are no points, in a few words for a cell of a list. None if there are some.
    pub fn why_no_points(&self) -> Option<Message> {
        if let Some(reason) = &self.level_only {
            return Some(reason.clone());
        }
        if !self.points.is_empty() {
            return None;
        }
        let timbers = match self.of {
            PieceOf::Wall(_) => t(
                "studs from the foot to the top plate",
                "Ständer von unten bis zum Rähm",
            ),
            PieceOf::Floor(_) => t("joists from end to end", "durchgehende Balken"),
            PieceOf::Roof(_) => t(
                "rafters that no opening cuts",
                "Sparren, die keine Öffnung unterbricht",
            ),
        };
        Some(both(|language| {
            let timbers = timbers.get(language);
            match (language, self.why_none) {
                (Language::English, NoPoints::TooFew) => format!("none: fewer than two {timbers}"),
                (Language::German, NoPoints::TooFew) => {
                    format!("keine: weniger als zwei {timbers}")
                }
                (Language::English, NoPoints::OneSide) => {
                    format!("none: all {timbers} on one side of the centre of gravity")
                }
                (Language::German, NoPoints::OneSide) => {
                    format!("keine: alle {timbers} auf einer Seite des Schwerpunkts")
                }
                (Language::English, NoPoints::NoPlace) => {
                    format!("none: no places on the {timbers} that hold it")
                }
                (Language::German, NoPoints::NoPlace) => {
                    format!("keine: keine Stellen, die es halten ({timbers})")
                }
            }
        }))
    }

    fn no_points(&self) -> Message {
        if let Some(reason) = &self.level_only {
            return reason.clone();
        }
        // One, several, and what they have to do.
        let (one, all, which) = match self.of {
            PieceOf::Wall(_) => (
                t("stud", "Ständer"),
                t("studs", "Ständer"),
                t("from the foot to the top plate", "von unten bis zum Rähm"),
            ),
            PieceOf::Floor(_) => (
                t("joist", "Balken"),
                t("joists", "Balken"),
                t("from end to end", "die durchgehen"),
            ),
            PieceOf::Roof(_) => (
                t("rafter", "Sparren"),
                t("rafters", "Sparren"),
                t("that no opening cuts", "die keine Öffnung unterbricht"),
            ),
        };
        both(|language| {
            let [one, all, which] = [one, all, which].map(|own| own.get(language));
            match (language, self.why_none) {
                (Language::English, NoPoints::TooFew) => {
                    format!("No lifting points: it takes two {all} {which}, and there are not two.")
                }
                (Language::German, NoPoints::TooFew) => format!(
                    "Keine Anschlagpunkte: Es braucht zwei {all}, {which}, und so viele gibt es hier nicht."
                ),
                (Language::English, NoPoints::OneSide) => format!(
                    "No lifting points: all {all} {which} are on one side of the centre of gravity. It has to lie between two of them."
                ),
                (Language::German, NoPoints::OneSide) => format!(
                    "Keine Anschlagpunkte: Alle {all}, {which}, liegen auf einer Seite des Schwerpunkts. Er muss zwischen zweien liegen."
                ),
                (Language::English, NoPoints::NoPlace) => format!(
                    "No lifting points: the centre of gravity lies between two {all} {which}, but they have no places for the slings that hold it. That takes solid timber under each point, 200 mm from point to point, and the centre of gravity between them. A {one} may be too short or cut away there."
                ),
                (Language::German, NoPoints::NoPlace) => format!(
                    "Keine Anschlagpunkte: Der Schwerpunkt liegt zwischen zwei {all}, {which}, aber auf ihnen gibt es keine Stellen, an denen Schlingen es halten. Es braucht volles Holz unter jedem Punkt, 200 mm von Punkt zu Punkt und den Schwerpunkt dazwischen. Vielleicht ist ein {one} zu kurz oder dort ausgeschnitten."
                ),
            }
        })
    }

    fn view(&self) -> BalanceView {
        let points = self.each(0).map(|(place, own)| LiftView {
            place: place.to_array(),
            weight: own.map(|own| own.load),
            pull: own.map(|own| own.pull),
            way: own.and_then(|own| own.way),
        });
        BalanceView {
            name: String::new(),
            number: None,
            weight: Some(self.weight(0)),
            centre: Some(self.centre.to_array()),
            starts: self.starts().iter().map(|(at, _)| at.to_array()).collect(),
            points: points.collect(),
            lines: self.lines(),
        }
    }

    /// The points, the centre of gravity and the start of the measure as a sheet marks them.
    pub fn spots(&self, language: Language) -> Vec<PlanSpot> {
        let weight = |value: f64| format!("{} kg", number(value, 0, language));
        let word = t("pull", "Zug").get(language);
        let points = (1..).zip(self.each(0)).map(|(point, (at, own))| PlanSpot {
            at,
            text: match own {
                // There is room for one number.
                Some(Lifted {
                    pull,
                    way: Some(way),
                    ..
                }) => {
                    format!("{point}: {word} {} {}", weight(pull), way.get(language))
                }
                Some(Lifted { load, pull, .. }) => {
                    format!("{point}: {}, {word} {}", weight(load), weight(pull))
                }
                None => format!("{point}"),
            },
            kind: SpotKind::Sling,
        });
        let sign = t("CG", "S").get(language);
        let centre = PlanSpot {
            at: self.centre,
            text: format!("{sign} {}", weight(self.weight(0))),
            kind: SpotKind::Centre,
        };
        let starts = self.starts().into_iter().map(|(at, ways)| PlanSpot {
            at,
            text: "0".to_owned(),
            kind: SpotKind::Start(ways),
        });
        points.chain([centre]).chain(starts).collect()
    }

    /// For the AI interface: loads rounded up to a tenth of a kilogram, and all that is to be said about them.
    pub fn value(&self) -> Value {
        let tenth = |value: f64| (value * 10.0).round() / 10.0;
        let points = self.each(1).map(|(place, own)| {
            let mut point = json!({
                "at": place.to_array().map(tenth),
                "from_start": self.distances(place).map(tenth),
                "weight": own.map(|own| own.load),
                "pull": own.map(|own| own.pull),
            });
            if let (Some(way), Some(point)) = (own.and_then(|own| own.way), point.as_object_mut()) {
                point.insert("way".into(), json!(way.en));
            }
            point
        });
        let notes = self.lines().into_iter().map(|line| line.en);
        let tilt = |way: &Way| way.tilt().map(|tilt| tilt.map(tenth));
        let starts = self.starts().into_iter();
        let mut starts = starts.map(|(at, _)| at.to_array().map(tenth));
        let mut value = json!({
            "weight": self.weight(1),
            "without": self.remarks().en,
            "centre": self.centre.to_array().map(tenth),
            "centre_from_start": self.distances(self.centre).map(tenth),
            "start": starts.next(),
            "points": points.collect::<Vec<_>>(),
            "tilt": self.ways.first().and_then(tilt),
            "notes": notes.collect::<Vec<_>>(),
        });
        if let (Some(start), Some(value)) = (starts.next(), value.as_object_mut()) {
            value.insert("second_start".into(), json!(start));
        }
        if let (2.., Some(value)) = (self.ways.len(), value.as_object_mut()) {
            let ways = self.ways.iter().map(|way| {
                let (loads, pulls): (Vec<f64>, Vec<f64>) = way.loads(1).unzip();
                json!({
                    "way": way.short().map(|way| way.en),
                    "shorter": way.shorter,
                    "weights": loads,
                    "pulls": pulls,
                    "tilt": tilt(way),
                })
            });
            value.insert("ways".into(), json!(ways.collect::<Vec<_>>()));
        }
        value
    }
}

/// Points of which nobody knows what they carry, as a sheet marks them.
pub(crate) fn spots_by_hand(points: &[DVec3]) -> Vec<PlanSpot> {
    let points = (1..).zip(points).map(|(point, at)| PlanSpot {
        at: *at,
        text: format!("{point}"),
        kind: SpotKind::Sling,
    });
    points.collect()
}

/// A stud, a joist or a rafter of an element that can take a sling.
#[derive(PartialEq)]
struct Timber {
    /// Its middle, from end to end.
    axis: [DVec3; 2],
    carrier: Carrier,
    /// Half as thick as it is: so much of it has to be there under a point, along the wall or across the joist and
    /// square to that.
    column: f64,
    /// It has to be there from the point down to this height, square to the slope in a roof.
    low: f64,
    /// What fills that place: the timber itself, and the plates on the head of a stud.
    parts: Vec<ElementId>,
}

impl Timber {
    fn away(&self, place: DVec3) -> f64 {
        let [from, to] = self.axis;
        let way = to - from;
        let along = (place - from).dot(way) / way.length_squared().max(1.0);
        from.lerp(to, along.clamp(0.0, 1.0)).distance(place)
    }
}

/// The middle of a straight timber, that of its upper side, and how thick and how high it is.
fn lines_of(element: &Element) -> Option<([DVec3; 2], [DVec3; 2], [f64; 2])> {
    let Kind::Beam {
        section: Section::Rect { width, height },
        length,
    } = element.kind
    else {
        return None;
    };
    let frame = &element.frame;
    let start = frame.point_to_world(DVec3::new(0.0, width / 2.0, height / 2.0));
    let axis = [start, start + frame.x() * length];
    let (y, z) = (frame.y() * width / 2.0, frame.z() * height / 2.0);
    let up = [y, -y, z, -z]
        .into_iter()
        .max_by(|a, b| a.z.total_cmp(&b.z))?;
    Some((
        axis,
        axis.map(|end| end + up),
        [width.min(height), 2.0 * up.length()],
    ))
}

/// A plate on studs: its middle and that of its upper side, from end to end.
struct Plate {
    id: ElementId,
    axis: [DVec3; 2],
    top: [DVec3; 2],
}

impl Plate {
    /// Its underside and its upper side over a place, if it lies there: along `across`, the way of the wall, it has to
    /// reach over the place itself.
    fn over(&self, place: DVec3, across: DVec3) -> Option<[f64; 2]> {
        let [low, high] = self.axis.map(|end| (end - place).dot(across));
        let is_there = low.min(high) <= 1.0 && low.max(high) >= -1.0;
        let other = DVec3::Z.cross(across);
        let is_beside = (self.axis[0] - place).dot(other).abs() <= NEAR_TIMBER;
        let height = |[from, to]: [DVec3; 2]| {
            let share = (place - from).dot(across) / (to - from).dot(across);
            from.z + (to.z - from.z) * share
        };
        let (middle, top) = (height(self.axis), height(self.top));
        let is_fine = is_there && is_beside && middle.is_finite() && top.is_finite();
        is_fine.then_some([2.0 * middle - top, top])
    }
}

/// How high the plates reach that lie on the head of a stud, one on the other without a gap; none if nothing does.
fn top_over(head: DVec3, plates: &[Plate], across: DVec3) -> Option<f64> {
    let mut top = None;
    // Each of them lies on the last one, so there are no more steps than plates.
    for _ in plates {
        let under = top.unwrap_or(head.z);
        let own = plates.iter().filter_map(|plate| plate.over(head, across));
        let own = own.filter(|[low, high]| *low <= under + 1.0 && *high > under + 1.0);
        let next = own.map(|[_, high]| high).max_by(f64::total_cmp);
        if next.is_none() {
            break;
        }
        top = next;
    }
    top
}

/// Seen from above.
fn apart(a: DVec3, b: DVec3) -> f64 {
    (a - b).with_z(0.0).length()
}

/// An element, and what it belongs to.
pub(crate) type Piece<'a> = (&'a Construction, &'a BuiltElement);

/// The parts whose corners say from where the places in a floor or a roof are counted; none in a wall, which is counted
/// from its line. If somebody took all of them away, the rest counts.
fn tape_on((home, element): Piece<'_>, all: &BTreeSet<ElementId>) -> BTreeSet<ElementId> {
    if matches!(element.of, PieceOf::Wall(_)) {
        return BTreeSet::new();
    }
    let own = element.hang.tape_on.iter().filter_map(|key| home.part(key));
    let own: BTreeSet<ElementId> = own.filter(|id| all.contains(id)).collect();
    if own.is_empty() { all.clone() } else { own }
}

/// A dormer whose weight is said with an element.
#[derive(PartialEq)]
struct DormerHere {
    dormer: DormerOn,
    parts: BTreeSet<ElementId>,
    /// Those that are in no element.
    rest: BTreeSet<ElementId>,
    /// The element over which it stands if it is another one.
    over: Option<String>,
}

/// A dormer that somebody put into the assembly of an element with all its parts.
pub(crate) struct HeldDormer {
    roof: u64,
    dormer: DormerOn,
    /// The key of the element, and what to call it.
    element: (String, String),
}

/// What an element with lifting points put by hand weighs before a command.
pub(crate) struct Hung {
    key: String,
    weight: f64,
}

/// What the weight and the points of an element come from. As long as it is the same they are.
#[derive(PartialEq)]
struct WeighedBy {
    element: BuiltElement,
    /// Its parts in the order of their keys, and all of them with what somebody put into its assembly.
    own: Vec<Option<ElementId>>,
    parts: BTreeSet<ElementId>,
    placed: Vec<(ElementId, Key, Frame)>,
    /// What may reach into its insulation.
    near: BTreeSet<ElementId>,
    in_way: Vec<(ElementId, Key, Frame)>,
    /// The dormers whose weight is said.
    dormers: Vec<DormerHere>,
    /// The densities of all materials in it that are known.
    materials: Vec<Option<f64>>,
    /// Which of the rooms in it and in the dormers are insulation. The list of materials can change that alone.
    insulating: Vec<bool>,
    /// Whether it is a door, and what it weighs.
    windows: Vec<(bool, WindowWeight)>,
    timbers: Vec<Timber>,
    without_solid: Option<Message>,
}

/// An element as it was weighed last.
pub(crate) struct Kept {
    by: WeighedBy,
    balance: Balance,
    around: Option<Aabb>,
}

/// An element that is lifted, with its centre of gravity.
struct Lifting<'a> {
    element: &'a BuiltElement,
    centre: DVec3,
    /// Where one of a roof lies flat. All others lie level where they are.
    flat: Option<Frame>,
}

impl<'a> Lifting<'a> {
    fn new(element: &'a BuiltElement, centre: DVec3) -> Result<Self, CommandError> {
        let hang = &element.hang;
        let flat = hang.slope.map(|_| hang.frame()).transpose();
        Ok(Self {
            element,
            centre,
            flat: flat.map_err(geometry_error)?,
        })
    }

    fn lying(&self, place: DVec3) -> DVec3 {
        self.flat.map_or(place, |flat| flat.point_to_local(place))
    }

    fn built(&self, place: DVec3) -> DVec3 {
        self.flat.map_or(place, |flat| flat.point_to_world(place))
    }

    fn size(&self) -> f64 {
        self.element.to - self.element.from
    }

    /// How it lies while it is level.
    fn lie(&self) -> Lie {
        Lie {
            across: self.flat.map_or(self.element.hang.across, |_| DVec3::X),
            size: self.size(),
            out: None,
        }
    }

    /// All ways in which it is lifted by these points, the one first in which a sling has to pull most. None if they do
    /// not hold it in one of them.
    fn ways(&self, points: &[DVec3], weight: f64) -> Option<Vec<Way>> {
        let lying: Vec<DVec3> = points.iter().map(|point| self.lying(*point)).collect();
        let hanging_level = hanging(&lying, self.lying(self.centre), &[], self.lie())?;
        let level = Way {
            pose: self.flat.map_or(Pose::Level, |_| Pose::Lying),
            hanging: hanging_level,
            shorter: vec![0.0; points.len()],
            weight,
        };
        let Some(flat) = self.flat else {
            return Some(vec![level]);
        };
        let across = self.element.hang.across;
        let lengths = as_built(points, self.centre, across);
        let longest = lengths.iter().copied().fold(0.0, f64::max);
        let lie = Lie {
            across,
            size: self.size(),
            out: Some(flat.z()),
        };
        let pitched = Way {
            pose: Pose::Pitched,
            hanging: hanging(points, self.centre, &lengths, lie)?,
            shorter: lengths.iter().map(|own| (longest - own).round()).collect(),
            weight,
        };
        Some(if level.worst() > pitched.worst() {
            vec![level, pitched]
        } else {
            vec![pitched, level]
        })
    }
}

/// Resolve at presentation, not when the weight is cached.
#[derive(Default)]
struct LiftLabel {
    name: String,
    number: Option<u32>,
}

impl LiftLabel {
    fn say(&self, language: Language) -> String {
        match self.number {
            Some(number) => format!("{} ({} {number})", self.name, t("No.", "Nr.").get(language)),
            None => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct LoosePart {
    name: String,
    kg: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum LooseKey {
    Assembly(u64),
    Unassigned(ElementId),
}

type LooseWeights = BTreeMap<ElementId, LoosePart>;

#[derive(Debug, Default)]
struct LooseGroup {
    parts: BTreeSet<ElementId>,
    weighed: std::sync::OnceLock<Arc<LooseWeights>>,
}

/// Each element knows all the groups around it. Share their measurements and
/// combine them only after the user has selected the rows or loads to show.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Loose(BTreeMap<LooseKey, Arc<LooseWeights>>);

impl Loose {
    pub fn report(&self, balance: &mut Result<Balance, NoWeight>, seen: &mut BTreeSet<ElementId>) {
        let Some(note) = self.note(seen) else { return };
        match balance {
            Ok(own) => own.loose = Some(note),
            Err(none) => {
                none.why.en.push_str(&format!(" {}", note.en));
                none.why.de.push_str(&format!(" {}", note.de));
            }
        }
    }

    pub fn note(&self, seen: &mut BTreeSet<ElementId>) -> Option<Message> {
        let parts = self
            .0
            .values()
            .flat_map(|group| group.iter())
            .filter(|(id, _)| seen.insert(**id))
            .map(|(_, part)| part);
        Self::named(parts)
    }

    fn named<'a>(mut parts: impl Iterator<Item = &'a LoosePart>) -> Option<Message> {
        const MOST: usize = 5;
        let first: Vec<_> = parts.by_ref().take(MOST).collect();
        if first.is_empty() {
            return None;
        }
        let (mut count, mut unknown, mut total) = (0, 0, 0.0);
        for part in parts {
            count += 1;
            match part.kg {
                Some(kg) => total += kg,
                None => unknown += 1,
            }
        }
        Some(both(|language| {
            let why = t("not assigned to any element", "keinem Element zugeordnet").get(language);
            let named = first.iter().map(|part| {
                let name = &part.name;
                let weight = match part.kg {
                    Some(kg) => format!("{} kg", number(up(kg, 1), 1, language)),
                    None => t("weight not known", "Gewicht nicht bekannt")
                        .get(language)
                        .to_owned(),
                };
                format!("{name} ({weight}, {why})")
            });
            let mut text = named.collect::<Vec<_>>().join(", ");
            if count > 0 {
                let kg = number(up(total, 0), 0, language);
                text.push_str(&match (language, unknown) {
                    (Language::English, 0) => format!(" and {count} more, {kg} kg together"),
                    (Language::German, 0) => format!(" und {count} weitere, zusammen {kg} kg"),
                    (Language::English, _) => format!(" and {count} more, at least {kg} kg together (weight unknown for {unknown})"),
                    (Language::German, _) => format!(" und {count} weitere, zusammen mindestens {kg} kg (Gewicht bei {unknown} unbekannt)"),
                });
            }
            text
        }))
    }
}

/// One snapshot for an entire list or edit. A delivery can enclose many complete
/// assemblies. Store its loose parts once, not once per element inside it.
#[derive(Debug, Default)]
pub(crate) struct Carriers {
    pub stays: BTreeSet<String>,
    left_behind: BTreeSet<ElementId>,
    parts: HashMap<String, BTreeSet<ElementId>>,
    groups: HashMap<String, Vec<LooseKey>>,
    loose: HashMap<LooseKey, LooseGroup>,
}

impl Carriers {
    pub fn parts(&self, piece: Piece<'_>) -> BTreeSet<ElementId> {
        // A file without reliable historical membership uses today's keys for insulation.
        self.parts.get(&piece.1.key).cloned().unwrap_or_else(|| {
            piece
                .1
                .parts
                .iter()
                .filter_map(|key| piece.0.part(key))
                .collect()
        })
    }

    pub fn loose(&self, piece: Piece<'_>, session: &Session) -> Loose {
        let groups = self.groups.get(&piece.1.key).into_iter().flatten();
        let loose = groups.filter_map(|id| {
            let group = self.loose.get(id)?;
            let weighed = group.weighed.get_or_init(|| {
                Arc::new(
                    group
                        .parts
                        .iter()
                        .map(|part| (*part, session.loose_weight(*part)))
                        .collect(),
                )
            });
            Some((*id, Arc::clone(weighed)))
        });
        Loose(loose.collect())
    }

    fn holder(&self, parts: &BTreeSet<ElementId>) -> Option<&str> {
        let first = parts.first()?;
        self.parts.iter().find_map(|(key, own)| {
            (own.contains(first) && parts.is_subset(own)).then_some(key.as_str())
        })
    }
}

impl Doc {
    fn lift_label(&self, element: &BuiltElement) -> LiftLabel {
        LiftLabel {
            name: self
                .element_names()
                .remove(&element.key)
                .unwrap_or_else(|| element.name.clone()),
            number: self.element_numbers.get(&element.key),
        }
    }

    /// The elements of all walls, floors and roofs. A wall or floor that is not taken apart is one.
    pub(crate) fn pieces(&self) -> impl Iterator<Item = Piece<'_>> {
        let homes = self.constructions.iter();
        homes
            .flat_map(|home| home.elements.iter().map(move |own| (home, own)))
            .filter(move |(home, own)| !self.building.demolished(&home.recipe, own.of.number()))
    }

    pub(crate) fn parts_of(&self, piece: Piece<'_>) -> BTreeSet<ElementId> {
        self.carriers().parts(piece)
    }

    /// The first common ancestor of the original parts is the element assembly.
    /// Any ancestor further out is a delivery, not another lift.
    pub(crate) fn carriers(&self) -> Carriers {
        let mut result = Carriers::default();
        let marks = self.part_marks();
        let bought = self.bought();
        let (owner, parent) = self.assemblies.owners();
        let above = |id| self.assemblies.ancestors(id, &owner, &parent);
        let mut candidates: BTreeSet<_> = owner.keys().copied().collect();
        let mut inside: HashMap<u64, Vec<&str>> = HashMap::new();
        let mut lifts = HashMap::new();
        let mut complete = BTreeSet::new();
        let by_assembly = self.elements_by_assembly();
        let mut separate = BTreeSet::new();
        for (home, element) in self.pieces() {
            let ids = element.parts.iter().filter_map(|key| home.part(key));
            let mut ids: BTreeSet<_> = ids.filter(|id| self.model.element(*id).is_some()).collect();
            // Report loose parts of every delivery that touches this element. Only
            // the innermost complete assembly can carry extras, or, failing that,
            // the single assembly that gives the element its number and name.
            let mut common = ids.first().map(|id| above(*id)).unwrap_or_default();
            let mut touched = BTreeSet::new();
            for id in &ids {
                candidates.remove(id);
                let here = above(*id);
                common.retain(|group| here.contains(group));
                touched.extend(here);
            }
            let lift = common.first().or_else(|| {
                touched
                    .iter()
                    .find(|id| by_assembly.get(id) == Some(&element.key))
            });
            complete.extend(common.iter().copied());
            if let Some(group) = lift {
                complete.insert(*group);
                lifts.insert(element.key.as_str(), *group);
            }
            if element.is_whole {
                separate.extend(home.part_keys().map(|(_, id)| id));
            }
            for group in &touched {
                inside.entry(*group).or_default().push(&element.key);
            }
            let groups = touched.into_iter().map(LooseKey::Assembly).collect();
            result.groups.insert(element.key.clone(), groups);
            // Assembly membership is unchanged by the mark. Only what is actually
            // built can add weight, take a sling or enlarge the load.
            ids.retain(|id| self.is_built(*id, &bought));
            // Decide before adding kit extras. An auxiliary frame has no own built parts.
            if !ids.is_empty() && ids.iter().all(|id| marks.contains_key(id)) {
                result.stays.insert(element.key.clone());
            }
            result.parts.insert(element.key.clone(), ids);
        }
        self.note_unassigned(&mut result, &owner, &marks, &bought);
        if candidates.is_empty() {
            return result;
        }
        for id in self.of_windows() {
            candidates.remove(&id);
        }
        let mut under = HashMap::new();
        for ((roof, element), dormer) in self.dormers() {
            for (key, id) in roof.part_keys() {
                if candidates.contains(&id) && dormer.has_part(key) {
                    under.insert(id, element.key.as_str());
                }
            }
        }
        for id in candidates.into_iter().filter(|id| {
            self.is_built(*id, &bought) && marks.get(id) != Some(&crate::building::Mark::Demolished)
        }) {
            // A subassembly (e.g. two plates) does not hide the full kit around it.
            let groups = above(id);
            let group = groups
                .iter()
                .find(|id| complete.contains(id))
                .or_else(|| groups.iter().find(|id| inside.contains_key(id)));
            let Some((group, held)) = group.and_then(|id| Some((*id, inside.get(id)?))) else {
                continue;
            };
            if !marks.contains_key(&id) && held.iter().all(|key| result.stays.contains(*key)) {
                result.left_behind.insert(id);
            }
            let carrier = match held.as_slice() {
                [only] if !separate.contains(&id) => Some(*only),
                _ => under.get(&id).copied(),
            };
            let carrier = carrier.filter(|key| lifts.get(*key) == Some(&group));
            if let Some(parts) = carrier.and_then(|key| result.parts.get_mut(key)) {
                parts.insert(id);
            } else if !under.contains_key(&id) && !marks.contains_key(&id) {
                // A missing dormer is already named, with its insulation, by the element beneath.
                result
                    .loose
                    .entry(LooseKey::Assembly(group))
                    .or_default()
                    .parts
                    .insert(id);
            }
        }
        result
    }

    /// Files do not keep the saw history. A loose timber with the same group
    /// and name may be the other half, or a separately drawn timber. Report
    /// what is outside the load; neither its shape nor its name proves ownership.
    fn note_unassigned(
        &self,
        result: &mut Carriers,
        owner: &BTreeMap<ElementId, u64>,
        marks: &HashMap<ElementId, crate::building::Mark>,
        bought: &HashSet<ElementId>,
    ) {
        if result.parts.is_empty() {
            return;
        }
        let label = |id| {
            let part = self.model.element(id)?;
            let a = &part.attributes;
            (!a.group.is_empty() && !a.name.is_empty() && part.section().is_some())
                .then_some((&a.group, &a.name))
        };
        let mut free = HashMap::new();
        let built = OnceCell::new();
        for (id, _) in self.model.elements() {
            if marks.contains_key(&id) || owner.contains_key(&id) {
                continue;
            }
            let Some(name) = label(id) else { continue };
            if !self.is_built(id, bought)
                || built
                    .get_or_init(|| self.constructions.owners())
                    .contains_key(&id)
            {
                continue;
            }
            let key = *free.entry(name).or_insert(LooseKey::Unassigned(id));
            result.loose.entry(key).or_default().parts.insert(id);
        }
        if free.is_empty() {
            return;
        }
        for (key, parts) in &result.parts {
            let extras: BTreeSet<_> = parts
                .iter()
                .filter_map(|id| free.get(&label(*id)?).copied())
                .collect();
            if let Some(groups) = result.groups.get_mut(key) {
                groups.extend(extras);
            }
        }
    }

    /// Each dormer with its roof and the element over which it stands.
    fn dormers(&self) -> impl Iterator<Item = (Piece<'_>, &DormerOn)> {
        let pieces = self.pieces();
        pieces.flat_map(|piece| piece.1.hang.dormers.iter().map(move |own| (piece, own)))
    }

    fn of_windows(&self) -> impl Iterator<Item = ElementId> {
        let all = self.constructions.iter();
        let windows = all.filter(|own| matches!(own.recipe, Recipe::Window(_)));
        windows.flat_map(|own| own.part_keys().map(|(_, id)| id))
    }
}

impl Session {
    pub(crate) fn pieces(&self) -> impl Iterator<Item = Piece<'_>> {
        self.history.state().pieces()
    }

    pub(crate) fn parts_of(&self, piece: Piece<'_>) -> BTreeSet<ElementId> {
        self.history.state().parts_of(piece)
    }

    /// The parts of a dormer that are there.
    fn parts_of_dormer(&self, home: &Construction, dormer: &DormerOn) -> BTreeSet<ElementId> {
        let model = &self.history.state().model;
        let own = home.part_keys().filter(|(key, _)| dormer.has_part(key));
        let own = own.map(|(_, id)| id);
        own.filter(|id| model.element(*id).is_some()).collect()
    }

    pub(crate) fn holder_of<'a>(
        &self,
        home: &Construction,
        dormer: &DormerOn,
        carriers: &'a Carriers,
    ) -> Option<&'a str> {
        carriers.holder(&self.parts_of_dormer(home, dormer))
    }

    /// The dormers whose weight is said with an element that has these parts: those that belong to it, and those that
    /// stand on it and belong to no other.
    fn dormers_with(
        &self,
        (_, element): Piece<'_>,
        parts: &BTreeSet<ElementId>,
        carriers: &Carriers,
    ) -> Vec<DormerHere> {
        let mut all = Vec::new();
        for ((home, under), dormer) in self.history.state().dormers() {
            let own = self.parts_of_dormer(home, dormer);
            // One that somebody took away weighs nothing.
            if own.is_empty() {
                continue;
            }
            let is_under = under.key == element.key;
            let mut rest: BTreeSet<ElementId> = own.difference(parts).copied().collect();
            if !rest.is_empty() {
                if !is_under {
                    continue;
                }
                if carriers.holder(&own).is_some() {
                    continue;
                }
                rest.retain(|id| !carriers.parts.values().any(|theirs| theirs.contains(id)));
            }
            all.push(DormerHere {
                dormer: dormer.clone(),
                parts: own,
                rest,
                over: (!is_under).then(|| self.history.state().lift_label(under).name),
            });
        }
        all.sort_by_key(|own| own.dormer.id);
        all
    }

    /// The dormers that belong to an element, so that it can be said if that is gone.
    pub(crate) fn held_dormers(&self) -> Vec<HeldDormer> {
        let doc = self.history.state();
        let mut dormers = doc.dormers().peekable();
        if dormers.peek().is_none() {
            return Vec::new();
        }
        let carriers = doc.carriers();
        let names = OnceCell::new();
        let held = dormers.filter_map(|((home, _), dormer)| {
            let key = self.holder_of(home, dormer, &carriers)?;
            let name = names
                .get_or_init(|| doc.element_names())
                .get(key)
                .or_else(|| {
                    doc.pieces()
                        .find(|(_, e)| e.key == key)
                        .map(|(_, e)| &e.name)
                })?;
            Some(HeldDormer {
                roof: home.id,
                dormer: dormer.clone(),
                element: (key.to_owned(), name.clone()),
            })
        });
        held.collect()
    }

    /// Says of which dormers the element is gone to which they belonged, if they belong to no other now.
    pub(crate) fn say_let_go(&self, before: &[HeldDormer], notes: &mut Vec<Message>) {
        let carriers = OnceCell::new();
        for held in before {
            let (key, name) = &held.element;
            if self.pieces().any(|(_, own)| own.key == *key) {
                continue;
            }
            // It may be there still while its roof has no elements at all.
            let mut homes = self.history.state().constructions.iter();
            let is_loose = homes.find(|own| own.id == held.roof).is_some_and(|home| {
                !self.parts_of_dormer(home, &held.dormer).is_empty()
                    && self
                        .holder_of(
                            home,
                            &held.dormer,
                            carriers.get_or_init(|| self.history.state().carriers()),
                        )
                        .is_none()
            });
            if !is_loose {
                continue;
            }
            let Message { en, de, .. } = &held.dormer.title;
            notes.push(Message::new(
                format!("{name} is gone, so this dormer belongs to no element any more: {en}. Put it into the assembly of the element with which it is lifted."),
                format!("{name} gibt es nicht mehr, darum gehört diese Gaube zu keinem Element mehr: {de}. Nimm sie in die Baugruppe des Elements auf, mit dem sie gehoben wird."),
            ));
        }
    }

    /// The element whose parts these are, all of them and nothing else but windows.
    pub(crate) fn element_of(&self, parts: &BTreeSet<ElementId>) -> Option<Piece<'_>> {
        let doc = self.history.state();
        let windows: BTreeSet<ElementId> = doc.of_windows().collect();
        let bought = doc.bought();
        let parts: BTreeSet<_> = parts
            .difference(&windows)
            .copied()
            .filter(|id| doc.is_built(*id, &bought))
            .collect();
        let first = parts.first()?;
        let carriers = doc.carriers();
        self.pieces().find(|(_, element)| {
            carriers
                .parts
                .get(&element.key)
                .is_some_and(|own| own.contains(first) && own == &parts)
        })
    }

    /// The studs, joists or rafters that can take a sling. Only picking and
    /// locating existing hand marks need the original, unfiltered timbers.
    fn timbers_of(
        &self,
        (home, element): Piece<'_>,
        built: Option<&BTreeSet<ElementId>>,
    ) -> Vec<Timber> {
        let model = &self.history.state().model;
        let part = |key: &String| {
            let id = home.part(key)?;
            if built.is_some_and(|parts| !parts.contains(&id)) {
                return None;
            }
            Some((id, lines_of(model.element(id)?)?))
        };
        let across = element.hang.across;
        let plates = element.hang.plates.iter().filter_map(part);
        let plates = plates.map(|(id, (axis, top, _))| Plate { id, axis, top });
        let plates: Vec<Plate> = plates.collect();
        let timbers = element.hang.timbers.iter().filter_map(part);
        let timbers = timbers.filter_map(|(id, (axis, [from, to], [thickness, height]))| {
            let column = thickness / 2.0;
            if !matches!(element.of, PieceOf::Wall(_)) {
                let up = across.cross(element.hang.aside());
                return Some(Timber {
                    axis,
                    carrier: Carrier { from, to },
                    column,
                    low: from.dot(up).min(to.dot(up)) - (height / 2.0).min(DEEP),
                    parts: vec![id],
                });
            }
            let [from, to] = axis;
            let head = if from.z > to.z { from } else { to };
            let from = head.with_z(top_over(head, &plates, across)?);
            let over = plates.iter().filter(|own| own.over(head, across).is_some());
            Some(Timber {
                axis,
                carrier: Carrier { from, to: from },
                column,
                low: head.z - DEEP,
                parts: std::iter::once(id)
                    .chain(over.map(|plate| plate.id))
                    .collect(),
            })
        });
        timbers.collect()
    }

    /// Whether each of these places is on a timber that is still there under it when all is cut, and that still reaches
    /// from end to end in one piece.
    fn stand_on(&self, timbers: &[Timber], points: &[DVec3], hang: &Hang) -> bool {
        let is_there = |timber: &Timber, point: DVec3| {
            let is_on = timber.carrier.nearest(point).distance(point) < 1.0;
            is_on && self.fills(timber, point, hang) == Some(true)
        };
        let mut points = points.iter();
        points.all(|point| timbers.iter().any(|timber| is_there(timber, *point)))
    }

    /// Asks the finished solids. None if they cannot tell.
    fn fills(&self, timber: &Timber, point: DVec3, hang: &Hang) -> Option<bool> {
        let model = &self.history.state().model;
        let parts: BTreeSet<ElementId> = timber.parts.iter().copied().collect();
        let solids = self.solids(&parts).ok()?;
        let plan = self
            .with_engine(|engine| engine.plan().cloned())
            .flatten()?;
        let is_whole = |id: &ElementId| {
            let own = plan.part(*id);
            own.is_some_and(|own| own.part.cuts.is_empty())
        };
        if parts.iter().all(is_whole) {
            return Some(true);
        }
        let geometry = self.with_engine(|engine| Arc::clone(engine.geometry()))?;
        let own = *timber.parts.first()?;
        let (.., done) = solids.iter().find(|(id, ..)| *id == own)?;
        if !done.is_solid() {
            return Some(false);
        }
        let [from, to] = timber.axis;
        let carved = |id: ElementId| {
            let own = plan.part(id)?;
            self.with_engine(|engine| engine.carved(own)).flatten()
        };
        let simple = carved(own);
        let around = simple.as_ref().and_then(|own| {
            let (corners, is_all) = own.corners();
            Aabb::around(corners).filter(|_| is_all || own.is_in_one_piece())
        });
        let around = match around {
            Some(around) => around,
            None => guarded(|| geometry.bounds(&done.solid, &Frame::WORLD)).ok()?,
        };
        let is_long = around.size().x >= THROUGH * from.distance(to);
        let is_one = simple.is_some_and(|own| own.is_in_one_piece());
        if !is_long || !is_one && guarded(|| geometry.pieces(&done.solid)).ok()?.len() > 1 {
            return Some(false);
        }

        let (across, other) = (hang.across, hang.aside());
        let up = across.cross(other);
        let height = point.dot(up) - SKIN - timber.low;
        let foot = point - up * (point.dot(up) - timber.low);
        let corner = foot - (across + other) * timber.column / 2.0;
        let column = Frame::new(corner, across, other).ok()?;
        let size = DVec3::new(timber.column, timber.column, height);
        let shape = Shape::block(Frame::WORLD, size).ok()?;
        let wanted = OnceCell::new();
        let mut filled = 0.0;
        for (id, _, done) in solids.iter().filter(|(.., done)| done.is_solid()) {
            let at = column.relative(&model.element(*id)?.frame).ok()?;
            if let Some(own) = carved(*id).and_then(|own| own.shared(&shape, &at)) {
                filled += own;
                continue;
            }
            let joined = || guarded(|| geometry.joined(std::slice::from_ref(&shape), &[]));
            let wanted = wanted.get_or_init(joined).as_ref().ok()?;
            let shared = guarded(|| geometry.common(wanted, &done.solid, &at)).ok()?;
            filled += shared.map_or(0.0, |shared| shared.volume);
        }
        Some(filled >= FULL * size.element_product())
    }

    /// The solids of parts, for all of them.
    pub(crate) fn solids(
        &self,
        parts: &BTreeSet<ElementId>,
    ) -> Result<Vec<(ElementId, Key, Arc<Evaluated>)>, CommandError> {
        let found = self.with_engine(|engine| {
            if !engine.plan_is_current() {
                return Err(busy());
            }
            let plan = engine.plan().ok_or_else(busy)?;
            let parts = parts.iter().map(|id| {
                let planned = plan.part(*id).ok_or_else(busy)?;
                if engine.failure(&planned.key).is_some() {
                    let id = id.0;
                    return Err(refused(
                        format!("The solid of #{id} cannot be built, so its weight is not known."),
                        format!("Der Körper von #{id} lässt sich nicht berechnen, also ist sein Gewicht nicht bekannt."),
                    ));
                }
                let done = engine.evaluated(&planned.key).ok_or_else(busy)?;
                Ok((*id, planned.key.clone(), Arc::clone(done)))
            });
            parts.collect()
        });
        found.unwrap_or_else(|| Err(busy()))
    }

    pub(crate) fn kit_note(&self) -> Option<Message> {
        let doc = self.history.state();
        if doc.building.is_empty() {
            return None;
        }
        let ids = doc.carriers().left_behind;
        let parts: Vec<_> = ids.into_iter().map(|id| self.loose_weight(id)).collect();
        Loose::named(parts.iter())
    }

    pub(crate) fn with_kit_note(&self, mut why: Message) -> Message {
        if let Some(note) = self.kit_note() {
            why.en.push_str(&format!(" {}", note.en));
            why.de.push_str(&format!(" {}", note.de));
        }
        why
    }

    /// A loose part has no effect on a lift, even if its own weight is unknown.
    fn loose_weight(&self, id: ElementId) -> LoosePart {
        let model = &self.history.state().model;
        let mut name = model.called(id);
        if let Some((at, _)) = name.char_indices().nth(48) {
            name.truncate(at);
            name.push('…');
        }
        let kg = self
            .with_engine(|engine| {
                let planned = engine.plan()?.part(id)?;
                let done = engine.evaluated(&planned.key)?;
                let density = self
                    .materials
                    .weigh(&model.element(id)?.attributes.material)?;
                Some(wood::volume(&planned.part, done) * density * 1e-9)
            })
            .flatten();
        LoosePart { name, kg }
    }

    /// Everything that the weight and the points of an element depend on.
    /// Use the same selection as the box: a load leaves existing kit parts behind.
    fn weighed_by(
        &self,
        piece: Piece<'_>,
        carriers: &Carriers,
        parts: BTreeSet<ElementId>,
    ) -> Result<WeighedBy, CommandError> {
        let (home, element) = piece;
        let doc = self.history.state();
        let hang = &element.hang;
        let plan = self.with_engine(|engine| {
            let is_current = engine.plan_is_current();
            engine.plan().filter(|_| is_current).cloned()
        });
        let plan = plan.flatten().ok_or_else(busy)?;
        // Also timbers that are no part of the element are in the way of its insulation.
        let dormers = self.dormers_with(piece, &parts, carriers);
        let spread = hang.spread.iter().map(|own| &own.filled);
        let of_dormers = dormers
            .iter()
            .flat_map(|own| own.dormer.rooms.iter().map(|own| &own.filled));
        let rooms: Vec<Filled> = (hang.filled.iter().chain(spread).chain(of_dormers))
            .cloned()
            .collect();
        let mut near = Self::near_rooms(&plan, home, &rooms);
        if !rooms.is_empty() {
            near.extend(&parts);
        }
        near.extend(dormers.iter().flat_map(|own| &own.parts));
        let placed = |id: &ElementId| {
            let key = plan.part(*id)?.key.clone();
            Some((*id, key, doc.model.element(*id)?.frame))
        };
        let of_parts = parts
            .iter()
            .chain(dormers.iter().flat_map(|own| &own.parts));
        let of_parts = of_parts.filter_map(|id| doc.model.element(*id));
        let materials = of_parts.map(|own| &own.attributes.material);
        let materials = materials.chain(hang.unmade.iter().map(|own| &own.material));
        let materials = materials.chain(rooms.iter().map(|own| &own.material));
        let spread = hang.spread.iter();
        let spread = spread.map(|own| (&own.filled.material, Some(own.called)));
        let of_dormers = dormers.iter().flat_map(|own| &own.dormer.rooms);
        let of_dormers = of_dormers.map(|own| (&own.filled.material, own.layer));
        let insulating = spread.chain(of_dormers);
        let insulating = insulating.map(|(own, layer)| self.is_insulation(own, layer));
        let insulating = insulating.collect();
        let windows = self.windows_in(hang);
        let windows = windows.map(|window| (window.is_door(), window.weigh(&self.materials, None)));
        Ok(WeighedBy {
            element: element.clone(),
            own: element.parts.iter().map(|key| home.part(key)).collect(),
            materials: materials.map(|name| self.materials.weigh(name)).collect(),
            insulating,
            windows: windows.collect(),
            timbers: self.timbers_of(piece, Some(&parts)),
            without_solid: self.weighed_without_solid(&self.without_solid(&parts)),
            placed: parts.iter().filter_map(placed).collect(),
            in_way: near.iter().filter_map(placed).collect(),
            near,
            parts,
            dormers,
        })
    }

    /// The windows and doors in the openings of an element.
    fn windows_in(&self, hang: &Hang) -> impl Iterator<Item = &WindowPlan> {
        let all = self.history.state().constructions.iter();
        let windows = all.filter_map(|own| match &own.recipe {
            Recipe::Window(window) => Some(&**window),
            _ => None,
        });
        windows.filter(move |own| own.opening.is_some_and(|own| hang.openings.contains(&own)))
    }

    /// Why nobody can say what an element weighs: it is not certain what is in it, or the density of a part is not known.
    /// Layers without parts and insulation are left out of the weight instead, and named with it.
    fn why_no_weight(&self, piece: Piece<'_>, parts: &BTreeSet<ElementId>) -> Option<NoWeight> {
        let hang = &piece.1.hang;
        if parts.is_empty() {
            let label = self.history.state().lift_label(piece.1);
            return Some(NoWeight {
                why: Message::new(
                    format!(
                        "{} cannot be lifted: all its parts are auxiliary.",
                        label.say(Language::English)
                    ),
                    format!(
                        "{} kann nicht angehoben werden: Alle Teile sind Hilfshölzer.",
                        label.say(Language::German)
                    ),
                ),
                enter: None,
            });
        }
        if piece.1.is_unsure {
            return Some(NoWeight {
                why: why_unsure(),
                enter: None,
            });
        }
        let model = &self.history.state().model;
        let mut enter = ToEnter::default();
        let mut lacking: Vec<Message> = Vec::new();
        let mut add = |name: Message, material: &str, id: Option<ElementId>| {
            let none = t("no material", "ohne Material");
            let is_unnamed = material.is_empty();
            let of = |language| {
                if is_unnamed {
                    none.get(language)
                } else {
                    material
                }
            };
            lacking.push(both(|language| {
                format!("{} ({})", name.get(language), shorten(of(language)))
            }));
            match id {
                _ if !is_unnamed => {
                    enter.materials.insert(material.to_owned());
                }
                Some(id) => {
                    enter.unnamed.insert(id.0);
                }
                None => enter.is_more_unnamed = true,
            }
        };
        for &id in parts {
            let material = model.element(id).map(|own| own.attributes.material.trim());
            if let Some(material) = material.filter(|own| self.materials.weigh(own).is_none()) {
                let name = model.called(id);
                add(Message::new(name.clone(), name), material, Some(id));
            }
        }
        // Those that are put in later are not in the weight.
        for window in self.windows_in(hang).filter(|_| !hang.windows_later) {
            for material in window.weigh(&self.materials, None).unknown {
                add(both(|language| window.title(language)), &material, None);
            }
        }
        if lacking.is_empty() {
            return None;
        }
        let more = lacking.len().saturating_sub(MOST_LACKING);
        let why = both(|language| {
            let names = lacking.iter().take(MOST_LACKING);
            let names: Vec<&str> = names.map(|name| name.get(language)).collect();
            let names = names.join(", ");
            match (language, more) {
                (Language::English, 0) => format!(
                    "No weight, no centre of gravity and no proposal for lifting points, because the density is not known of {names}."
                ),
                (Language::English, _) => format!(
                    "No weight, no centre of gravity and no proposal for lifting points, because the density is not known of {names} and {more} more."
                ),
                (Language::German, 0) => format!(
                    "Kein Gewicht, kein Schwerpunkt und kein Vorschlag für Anschlagpunkte, weil die Rohdichte nicht bekannt ist von {names}."
                ),
                (Language::German, _) => format!(
                    "Kein Gewicht, kein Schwerpunkt und kein Vorschlag für Anschlagpunkte, weil die Rohdichte nicht bekannt ist von {names} und {more} weiteren."
                ),
            }
        });
        Some(NoWeight {
            why,
            enter: Some(enter),
        })
    }

    /// Weighs an element as [`Self::weighed_or_why`] does, for whoever cannot go on without its weight.
    pub(crate) fn weighed(&self, piece: Piece<'_>) -> Result<Balance, CommandError> {
        let balance = self.weighed_or_why(piece)?;
        balance.map_err(|none| CommandError::Refused(none.whole()))
    }

    /// Weighs an element with everything in it and hangs it up. The solids have to be ready. What came out is kept as
    /// long as nothing changes on which it depends. Or why it has no weight.
    pub(crate) fn weighed_or_why(
        &self,
        piece: Piece<'_>,
    ) -> Result<Result<Balance, NoWeight>, CommandError> {
        let carriers = self.history.state().carriers();
        let mut balance = self.weighed_from(piece, &carriers, &carriers.parts(piece))?;
        carriers
            .loose(piece, self)
            .report(&mut balance, &mut BTreeSet::new());
        Ok(balance)
    }

    pub(crate) fn weighed_from(
        &self,
        piece: Piece<'_>,
        carriers: &Carriers,
        parts: &BTreeSet<ElementId>,
    ) -> Result<Result<Balance, NoWeight>, CommandError> {
        let key = &piece.1.key;
        if let Some(none) = self.why_no_weight(piece, parts) {
            // The box that was kept with an earlier weight may be another one now.
            self.weights.borrow_mut().remove(key);
            return Ok(Err(none));
        }
        let by = self.weighed_by(piece, carriers, parts.clone())?;
        if let Some(kept) = self.weights.borrow().get(key)
            && kept.by == by
        {
            return Ok(Ok(kept.balance.clone()));
        }
        let balance = self.weigh_anew(piece, &by)?;
        let kept = Kept {
            by,
            balance: balance.clone(),
            around: None,
        };
        self.weights.borrow_mut().insert(key.clone(), kept);
        Ok(Ok(balance))
    }

    /// The box around the parts of an element that was kept when it was weighed last. What is not weighed may be another
    /// element than the one that is known by its key.
    pub(crate) fn kept_box(&self, element: &BuiltElement) -> Option<Aabb> {
        let weights = self.weights.borrow();
        let kept = weights.get(&element.key).filter(|_| !element.is_unsure);
        kept.and_then(|kept| kept.around)
    }

    /// Keeps it until something changes on which the weight depends.
    pub(crate) fn keep_box(&self, element: &BuiltElement, around: Aabb) {
        let mut weights = self.weights.borrow_mut();
        let kept = weights.get_mut(&element.key);
        if let Some(kept) = kept.filter(|_| !element.is_unsure) {
            kept.around = Some(around);
        }
    }

    /// Asks the kernel at once for what weighing these elements takes, which is much faster than one part after the other.
    /// What is not ready is left out here and refused when it is weighed.
    pub(crate) fn measure_ahead<'a>(
        &self,
        pieces: impl Iterator<Item = (Piece<'a>, &'a BTreeSet<ElementId>)>,
    ) {
        let plan = self.with_engine(|engine| {
            let is_current = engine.plan_is_current();
            engine.plan().filter(|_| is_current).cloned()
        });
        let Some(plan) = plan.flatten() else {
            return;
        };
        let (mut weighed, mut taped) = (BTreeSet::new(), BTreeSet::new());
        for (piece, parts) in pieces.filter(|(piece, _)| !piece.1.is_unsure) {
            weighed.extend(parts);
            taped.extend(tape_on(piece, parts));
        }
        let key = |id: &ElementId| plan.part(*id).map(|own| &own.key);
        let (middles, corners) = (weighed.iter(), taped.iter());
        self.with_engine(|engine| {
            engine.measure_ahead(middles.filter_map(key), corners.filter_map(key));
        });
    }

    /// Forgets what is known of elements that are gone.
    pub(crate) fn forget_weights(&self) {
        let keys: BTreeSet<&String> = self.pieces().map(|(_, own)| &own.key).collect();
        self.weights
            .borrow_mut()
            .retain(|key, _| keys.contains(key));
    }

    fn weigh_anew(&self, piece: Piece<'_>, by: &WeighedBy) -> Result<Balance, CommandError> {
        let (home, element) = piece;
        let doc = self.history.state();
        let hang = &element.hang;
        let parts = &by.parts;
        let mut masses: Vec<Mass> = Vec::with_capacity(parts.len());
        // Volume and middle in the world, for the layers beside them.
        let mut measured: HashMap<ElementId, (f64, DVec3)> = HashMap::new();
        let plan = self.with_engine(|engine| engine.plan().cloned());
        let plan = plan.flatten().ok_or_else(busy)?;
        self.measure_ahead(std::iter::once((piece, parts)));
        for (id, key, done) in self.solids(parts)? {
            let (Some(part), Some(planned)) = (doc.model.element(id), plan.part(id)) else {
                continue;
            };
            let middle = if done.is_solid() {
                let middle = self.with_engine(|engine| engine.middle(&key));
                let middle = middle.flatten().ok_or_else(busy)?;
                middle.map_err(CommandError::Refused)?
            } else {
                wood::middle(&planned.part, &done).ok_or_else(busy)?
            };
            let middle = part.frame.point_to_world(middle);
            let volume = wood::volume(&planned.part, &done);
            measured.insert(id, (volume, middle));
            let density = self.materials.weigh(&part.attributes.material);
            let Some(density) = density else {
                let why = self.why_no_weight(piece, parts).map(|none| none.whole());
                return Err(why.map_or_else(busy, CommandError::Refused));
            };
            masses.push((volume * density * 1e-9, middle));
        }
        let mut windows = Fitted {
            is_later: hang.windows_later,
            ..Fitted::default()
        };
        for (is_door, own) in &by.windows {
            if *is_door {
                windows.doors += 1;
            } else {
                windows.windows += 1;
            }
            windows.lacks_box |= own.lacks_box;
            windows.lacks_some |= !own.unknown.is_empty();
            windows.weight += own.masses.iter().map(|(mass, _)| mass).sum::<f64>();
            if !windows.is_later {
                masses.extend(&own.masses);
            }
        }
        let mut left_out: Vec<String> = Vec::new();
        let (mut insulation, mut has_layers) = (0.0, false);
        for (number, layer) in hang.unmade.iter().enumerate() {
            let rooms = hang.spread.iter().filter(|own| own.layer == number);
            let rooms: Vec<&Spread> = rooms.collect();
            let is_insulation =
                |own: &&Spread| self.is_insulation(&own.filled.material, Some(own.called));
            let is_insulation = rooms.first().is_some_and(is_insulation);
            // Insulation goes as far as it does in the list of what to order. A foil takes the area of the sheets that it
            // lies on.
            if is_insulation || !rooms.is_empty() && layer.beside.is_empty() {
                let mut is_known = true;
                for own in rooms {
                    let Some(density) = self.materials.weigh(&own.filled.material) else {
                        is_known = false;
                        continue;
                    };
                    if let Some((volume, middle)) = self.left_of(&own.filled, &by.near)? {
                        let mass = volume * density * 1e-9;
                        if is_insulation {
                            insulation += mass;
                            has_layers = true;
                        }
                        masses.push((mass, middle));
                    }
                }
                if !is_known && !left_out.contains(&layer.name) {
                    left_out.push(layer.name.clone());
                }
                continue;
            }
            let beside = layer.beside.iter();
            let beside = beside.filter_map(|key| measured.get(&home.part(key)?));
            // One of unknown density has none.
            let density = self.materials.weigh(&layer.material).unwrap_or_default();
            let own = beside.map(|(volume, middle)| {
                let mass = volume * layer.share * density * 1e-9;
                (mass, *middle + layer.shift)
            });
            let own: Vec<Mass> = own.filter(|(mass, _)| *mass > 0.0).collect();
            if !own.is_empty() {
                masses.extend(own);
            } else if !left_out.contains(&layer.name) {
                left_out.push(layer.name.clone());
            }
        }
        for room in &hang.filled {
            let Some(density) = self.materials.weigh(&room.material) else {
                if !left_out.contains(&room.material) {
                    left_out.push(room.material.clone());
                }
                continue;
            };
            if let Some((volume, middle)) = self.left_of(room, &by.near)? {
                let mass = volume * density * 1e-9;
                insulation += mass;
                masses.push((mass, middle));
            }
        }
        let mut dormers = Vec::with_capacity(by.dormers.len());
        for here in &by.dormers {
            let sums = (&mut insulation, &mut has_layers);
            dormers.extend(self.weigh_dormer(here, (by, &mut masses), sums)?);
        }
        let (weight, centre) = centre(masses.into_iter()).ok_or_else(|| {
            refused(
                "Nothing of it weighs anything.",
                "Nichts davon wiegt etwas.",
            )
        })?;

        if let Some(reason) = crate::floor_limits::lifting(piece) {
            return Ok(Balance {
                loose: None,
                of: element.of,
                weight,
                centre,
                start: self.measured_from(piece, parts)?,
                points: Vec::new(),
                ways: Vec::new(),
                is_by_hand: false,
                gave_way: false,
                left_out,
                without_solid: by.without_solid.clone(),
                windows,
                roof_windows: hang.roof_windows,
                insulation,
                has_layers,
                dormers,
                is_unsaid: hang.is_unsaid,
                heaviest: hang.heaviest,
                why_none: NoPoints::NoPlace,
                level_only: Some(reason),
            });
        }
        let lifting = Lifting::new(element, centre)?;
        let timbers = &by.timbers;
        let carriers: Vec<Carrier> = timbers.iter().map(|timber| timber.carrier).collect();
        // What somebody put counts as long as it holds the element.
        let by_hand = on_carriers(&hang.by_hand, &carriers);
        // An auxiliary mark can be removed. Keep existing hand marks in place,
        // but never put loads on them or show them as a valid proposal.
        let unsupported = if !hang.by_hand.is_empty() && by_hand.is_none() {
            self.put_by_hand(piece)
        } else {
            Vec::new()
        };
        // The last ones that were asked for are asked for again.
        type Asked = (Vec<DVec3>, Option<Vec<Way>>);
        let last: RefCell<Option<Asked>> = RefCell::default();
        let ways_of = |points: &[DVec3]| -> Option<Vec<Way>> {
            if let Some((_, ways)) = last.borrow().as_ref().filter(|(own, _)| own == points) {
                return ways.clone();
            }
            let ways = lifting.ways(points, weight);
            *last.borrow_mut() = Some((points.to_vec(), ways.clone()));
            ways
        };
        let holds =
            |points: &[DVec3]| ways_of(points).is_some() && self.stand_on(timbers, points, hang);
        let by_hand = by_hand.filter(|points| holds(points));
        let is_by_hand = by_hand.is_some() || !unsupported.is_empty();
        // Rather points a little off the middle whose loads are known.
        let is_known = |points: &[DVec3]| {
            let ways = ways_of(points);
            ways.is_some_and(|ways| ways.iter().all(|way| way.known().is_some()))
                && self.stand_on(timbers, points, hang)
        };
        // They are looked for as it lies level.
        let lying: Vec<Carrier> = carriers
            .iter()
            .map(|own| Carrier {
                from: lifting.lying(own.from),
                to: lifting.lying(own.to),
            })
            .collect();
        let (lie, middle) = (lifting.lie(), lifting.lying(centre));
        let built = |points: &[DVec3]| -> Vec<DVec3> {
            points.iter().map(|point| lifting.built(*point)).collect()
        };
        let proposed = |fit: &dyn Fn(&[DVec3]) -> bool| {
            let points = proposal(&lying, middle, lie, |points| fit(&built(points)));
            points.map(|points| built(&points))
        };
        let uneven = |fit: &dyn Fn(&[DVec3]) -> bool| {
            let points = uneven_proposal(&lying, middle, lie, |points| fit(&built(points)));
            points.map(|points| built(&points))
        };
        let keep_marks = !unsupported.is_empty();
        let points = by_hand
            .or_else(|| keep_marks.then_some(unsupported))
            .or_else(|| proposed(&is_known))
            .or_else(|| proposed(&holds))
            .or_else(|| uneven(&is_known))
            .or_else(|| uneven(&holds));
        let mut points = points.unwrap_or_default();
        // Whole millimetres, so that two points on one joist are in their order along it.
        let place = |point: &DVec3| {
            let whole = |way: DVec3| point.dot(way).round() as i64;
            (whole(hang.across), whole(hang.aside()))
        };
        points.sort_by_key(place);
        let ways = if keep_marks { None } else { ways_of(&points) };
        Ok(Balance {
            of: element.of,
            weight,
            centre,
            start: self.measured_from(piece, parts)?,
            points: if keep_marks || ways.is_some() {
                points
            } else {
                Vec::new()
            },
            ways: ways.unwrap_or_default(),
            is_by_hand,
            gave_way: !hang.by_hand.is_empty() && !is_by_hand,
            left_out,
            loose: None,
            without_solid: by.without_solid.clone(),
            windows,
            roof_windows: hang.roof_windows,
            insulation,
            has_layers,
            dormers,
            is_unsaid: hang.is_unsaid,
            heaviest: hang.heaviest,
            why_none: why_none(&lying, middle, lie),
            level_only: None,
        })
    }

    /// What a dormer weighs with everything in it. The parts of one that belongs to the element are weighed with the others,
    /// and here comes what lies between them. None if nothing is left of it that some element does not have.
    fn weigh_dormer(
        &self,
        here: &DormerHere,
        (by, masses): (&WeighedBy, &mut Vec<Mass>),
        (insulation, has_layers): (&mut f64, &mut bool),
    ) -> Result<Option<DormerWeight>, CommandError> {
        let DormerHere {
            dormer,
            parts,
            rest,
            over,
        } = here;
        let share = if parts.is_subset(&by.parts) {
            DormerShare::All
        } else if rest.len() < parts.len() {
            DormerShare::Some
        } else {
            DormerShare::None
        };
        let mut own = DormerWeight {
            id: dormer.id,
            title: dormer.title.clone(),
            weight: None,
            insulation: 0.0,
            share,
            lacks: Vec::new(),
            over: over.clone(),
        };
        let mut lacks: Vec<Message> = Vec::new();
        if dormer.has_window {
            lacks.push(Message::new("window", "Fenster"));
        }
        // A cheek may have no fill specified even though the roof insulation has a known weight.
        if dormer.is_unsaid {
            lacks.push(Message::new(
                "unspecified insulation",
                "nicht angegebene Dämmung",
            ));
        }
        let mut names = dormer.outside.clone();
        let mut weight = 0.0;
        for DormerRoom {
            layer,
            filled: room,
        } in &dormer.rooms
        {
            let Some(density) = self.materials.weigh(&room.material) else {
                names.insert(room.material.clone());
                continue;
            };
            let Some((volume, middle)) = self.left_of(room, &by.near)? else {
                continue;
            };
            let mass = volume * density * 1e-9;
            weight += mass;
            let is_insulation = self.is_insulation(&room.material, *layer);
            if is_insulation {
                own.insulation += mass;
            }
            if share == DormerShare::All {
                masses.push((mass, middle));
                if is_insulation {
                    *insulation += mass;
                    *has_layers |= layer.is_some();
                }
            }
        }
        lacks.extend(names.into_iter().map(|own| Message::new(own.clone(), own)));
        own.lacks = lacks;
        // One that cannot be built is not in the weight, so that is all there is to say.
        let is_whole = self.with_engine(|engine| {
            let mut parts = parts.iter().filter_map(|id| engine.plan()?.part(*id));
            parts.all(|own| engine.failure(&own.key).is_none())
        });
        if is_whole != Some(true) {
            return Ok(Some(own));
        }
        let plan = self.with_engine(|engine| engine.plan().cloned());
        let plan = plan.flatten().ok_or_else(busy)?;
        let model = &self.history.state().model;
        let meant = if share == DormerShare::All {
            parts
        } else {
            rest
        };
        for (id, _, done) in self.solids(meant)? {
            let (Some(part), Some(planned)) = (model.element(id), plan.part(id)) else {
                continue;
            };
            let Some(density) = self.materials.weigh(&part.attributes.material) else {
                return Ok(Some(own));
            };
            weight += wood::volume(&planned.part, &done) * density * 1e-9;
        }
        own.weight = Some(weight);
        let is_something = weight > 0.0 || !own.lacks.is_empty();
        Ok(is_something.then_some(own))
    }

    /// Where the places in an element are counted from: in a floor or a roof the corners of its finished timbers.
    fn measured_from(
        &self,
        piece: Piece<'_>,
        all: &BTreeSet<ElementId>,
    ) -> Result<Start, CommandError> {
        let (_, element) = piece;
        let hang = &element.hang;
        let (across, aside) = (hang.across, hang.aside());
        let mut start = Start {
            ways: [across, aside],
            at: [hang.origin; 2],
            tape: hang.tape,
            tape_at: hang.tape_at,
        };
        if matches!(element.of, PieceOf::Wall(_)) {
            start.ways = [across, DVec3::Z];
            return Ok(start);
        }
        let model = &self.history.state().model;
        let down = aside.cross(across);
        let mut corners = Vec::new();
        for (id, key, done) in self.solids(&tape_on(piece, all))? {
            let Some(part) = model.element(id).filter(|_| done.is_solid()) else {
                continue;
            };
            let own = self.with_engine(|engine| engine.corners(&key));
            let own = own.flatten().ok_or_else(busy)?;
            let own = own.map_err(CommandError::Refused)?;
            let own = own.iter().map(|at| part.frame.point_to_world(*at));
            let mut own: Vec<DVec3> = own.collect();
            if hang.slope.is_some() {
                // The tape lies on the rafters.
                let depths = own.iter().map(|corner| corner.dot(down));
                let least = depths.fold(f64::INFINITY, f64::min) + SAME_PLACE;
                own.retain(|corner| corner.dot(down) <= least);
            }
            corners.extend(own);
        }
        let first = first_corner(corners.clone(), [across, aside, down]);
        let second = first_corner(corners, [aside, across, down]);
        if let (Some(first), Some(second)) = (first, second) {
            start.at = [first, second];
        }
        Ok(start)
    }

    /// How the element hangs that is selected; none for anything else and while its solids are not ready.
    pub(crate) fn balance_view(&self) -> Option<BalanceView> {
        if self.selection.len() < 2 {
            return None;
        }
        let piece = self.element_of(&self.selection)?;
        let is_shown = piece.1.is_carried && !piece.1.is_unsure;
        let view = match self.weighed_or_why(piece).ok().filter(|_| is_shown)? {
            Ok(balance) => balance.view(),
            Err(none) => BalanceView {
                points: self
                    .put_by_hand(piece)
                    .into_iter()
                    .map(without_load)
                    .collect(),
                lines: vec![none.whole()],
                ..BalanceView::default()
            },
        };
        let label = self.history.state().lift_label(piece.1);
        Some(BalanceView {
            name: label.name,
            number: label.number,
            ..view
        })
    }

    /// The lifting points that somebody put, on the timbers as they lie now. Whether they hold it is not said.
    pub(crate) fn put_by_hand(&self, piece: Piece<'_>) -> Vec<DVec3> {
        let timbers = self.timbers_of(piece, None);
        let carriers: Vec<Carrier> = timbers.iter().map(|timber| timber.carrier).collect();
        on_carriers(&piece.1.hang.by_hand, &carriers).unwrap_or_default()
    }

    /// Waits until everything can be weighed.
    pub(crate) fn wait_for_solids(&self) -> Result<(), CommandError> {
        let waited = self.with_engine(|engine| engine.wait_for_parts());
        waited.ok_or_else(busy)
    }

    /// The element with the stud or joist that is meant by a place, and the place for a sling on it. A place at a
    /// timber means that one, and any other the timber that is nearest seen from above.
    fn pointed(&self, at: DVec3) -> Result<(Piece<'_>, DVec3), CommandError> {
        let timbers = self.pieces().flat_map(|piece| {
            let own = self.timbers_of(piece, None).into_iter();
            own.map(move |timber| (piece, timber))
        });
        let timbers = timbers.map(|(piece, timber)| {
            let place = timber.carrier.nearest(at);
            let away = timber.away(at).min(place.distance(at));
            let is_beside = away > AT_TIMBER;
            // Who points at a floor does not mean the roof over it.
            let is_over = is_beside && matches!(piece.1.of, PieceOf::Roof(_)) && away > NEAR_JOINT;
            let away = if is_beside { apart(place, at) } else { away };
            ((is_beside, is_over), away, piece, place)
        });
        let near = timbers.filter(|(_, away, ..)| *away <= NEAR_JOINT);
        let nearest = near.min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        nearest
            .map(|(_, _, piece, place)| (piece, place))
            .ok_or_else(|| {
                bad(
                    "at",
                    "there is no stud up to a top plate and no joist or rafter from end to end at this place",
                    "An dieser Stelle ist kein Ständer bis zum Rähm und kein durchgehender Balken oder Sparren",
                )
            })
    }

    /// The points that somebody put and that hold their element no longer: their construction, the element, and what to
    /// call them. `before` still knows an element that is gone. Without solids only timbers that are gone count.
    /// Also what is kept for an element without points if that element is gone.
    fn lost_lifts(&self, before: &Doc) -> Vec<(u64, HandLift, LiftLabel)> {
        let doc = self.history.state();
        let mut is_ready = None;
        let mut lost = Vec::new();
        for home in doc.constructions.iter() {
            for lift in home.recipe.lifts() {
                let own = |home: &'_ Construction| {
                    let mut all = home.elements.iter();
                    all.find(|own| own.key == lift.element).cloned()
                };
                let element = own(home);
                let holds = element.as_ref().is_some_and(|element| {
                    if crate::floor_limits::lifting((home, element)).is_some() {
                        return true;
                    }
                    if lift.points.is_empty() {
                        return true;
                    }
                    let mut ready =
                        || *is_ready.get_or_insert_with(|| self.wait_for_solids().is_ok());
                    let fails = || {
                        let balance = self.weighed((home, element));
                        balance.is_ok_and(|balance| balance.gave_way)
                    };
                    !element.hang.by_hand.is_empty() && !(ready() && fails())
                });
                if holds {
                    continue;
                }
                let was = || before.constructions.iter().find_map(own);
                let name = element
                    .map(|own| doc.lift_label(&own))
                    .or_else(|| was().map(|own| before.lift_label(&own)));
                lost.push((home.id, lift.clone(), name.unwrap_or_default()));
            }
        }
        lost
    }

    /// Points that somebody put and that do not hold their element after a change give way to the proposal, in the
    /// same step of the history, which has this name and key. An element in one piece is still one that is carried.
    pub(crate) fn settle_lifts(
        &mut self,
        (name, key): (Message, &str),
        before: &Doc,
        outcome: &mut Outcome,
    ) {
        let now = self.history.state();
        let has_lifts = now
            .constructions
            .iter()
            .any(|own| !own.recipe.lifts().is_empty());
        let is_same = before.model == now.model
            && before.constructions == now.constructions
            && before.assemblies == now.assemblies
            && before.materials == now.materials;
        if !has_lifts || is_same {
            return;
        }
        let lost = self.lost_lifts(before);
        if lost.is_empty() {
            return;
        }
        let gone = lost.iter().map(|(id, lift, _)| (*id, lift.element.clone()));
        let gone: BTreeSet<(u64, String)> = gone.collect();
        let settled = self.history.edit_merging(name, key, |doc: &mut Doc| {
            doc.constructions.forget_lifts(&gone);
            Ok::<(), CommandError>(())
        });
        if settled.is_err() {
            return;
        }
        self.document_changed();
        let named = lost.iter().filter(|(_, lift, _)| !lift.points.is_empty());
        if named.clone().next().is_none() {
            return;
        }
        outcome.notes.push(both(|language| {
            let own = named.clone().map(|(_, lift, name)| {
                let places = lift.points.iter().map(|at| format!("{:.0};{:.0}", at.x, at.y));
                format!("{} ({})", name.say(language), places.collect::<Vec<_>>().join(", "))
            });
            let own = own.collect::<Vec<_>>().join(", ");
            match language {
                Language::English => format!("Lifting points put by hand do not hold their element any more, the proposal counts again: {own}."),
                Language::German => format!("Anschlagpunkte von Hand tragen ihr Element nicht mehr, es gilt wieder der Vorschlag: {own}."),
            }
        }));
    }

    /// What the elements weigh whose lifting points somebody put.
    pub(crate) fn hung_by_hand(&self) -> Vec<Hung> {
        let homes = self.history.state().constructions.iter();
        let lifts = homes.flat_map(|home| home.recipe.lifts());
        let lifts = lifts.filter(|lift| !lift.points.is_empty());
        let keys: BTreeSet<&String> = lifts.map(|lift| &lift.element).collect();
        if keys.is_empty() || self.wait_for_solids().is_err() {
            return Vec::new();
        }
        let pieces = self.pieces().filter(|(_, own)| keys.contains(&own.key));
        let hung = pieces.filter_map(|piece| {
            Some(Hung {
                key: piece.1.key.clone(),
                weight: self.weighed_or_why(piece).ok()?.ok()?.weight,
            })
        });
        hung.collect()
    }

    /// Says which elements weigh something else than before on points that somebody put, and stay on them: whoever chose
    /// the slings has to know it.
    pub(crate) fn say_new_weights(&self, before: &[Hung], notes: &mut Vec<Message>) {
        if before.is_empty() || self.wait_for_solids().is_err() {
            return;
        }
        let mut changed: Vec<(f64, Balance, [f64; 2], LiftLabel)> = Vec::new();
        for (home, element) in self.pieces() {
            let Some(was) = before.iter().find(|own| own.key == element.key) else {
                continue;
            };
            let Ok(Ok(now)) = self.weighed_or_why((home, element)) else {
                continue;
            };
            let other = (now.weight - was.weight).abs();
            let least = HEAVIER.min(was.weight * HEAVIER_SHARE);
            if now.is_by_hand && other > 0.0 && other >= least {
                let loads = now.ways.iter().flat_map(|way| way.loads(0));
                let most = loads.fold([0.0; 2], |most: [f64; 2], (load, pull)| {
                    [most[0].max(load), most[1].max(pull)]
                });
                changed.push((
                    was.weight,
                    now,
                    most,
                    self.history.state().lift_label(element),
                ));
            }
        }
        // The highest loads come first, and those that nobody knows before them.
        let is_known = |own: &(f64, Balance, [f64; 2], LiftLabel)| own.2[1] > 0.0;
        changed.sort_by(|a, b| {
            let known = is_known(a).cmp(&is_known(b));
            known.then(b.2[1].total_cmp(&a.2[1]))
        });
        let more = changed.len().saturating_sub(MOST_LACKING);
        if changed.is_empty() {
            return;
        }
        notes.push(both(|language| {
            let own = changed.iter().take(MOST_LACKING).map(|(was, now, most, label)| {
                let weights = [up(*was, 1), now.weight(1)].map(|own| number(own, 1, language));
                let [was, weight] = weights;
                let [load, pull] = most.map(|own| number(own, 0, language));
                let name = label.say(language);
                match (language, most[1] > 0.0) {
                    (Language::English, true) => format!("{name} from {was} to {weight} kg, now at most {load} kg straight down at a point and {pull} kg of pull in a sling"),
                    (Language::English, false) => format!("{name} from {was} to {weight} kg, no loads known at the points"),
                    (Language::German, true) => format!("{name} von {was} auf {weight} kg, an einem Punkt jetzt höchstens {load} kg senkrecht und {pull} kg Zug in der Schlinge"),
                    (Language::German, false) => format!("{name} von {was} auf {weight} kg, Lasten an den Punkten nicht bekannt"),
                }
            });
            let own = own.collect::<Vec<_>>().join("; ");
            let more = match (language, more) {
                (_, 0) => String::new(),
                (Language::English, _) => format!("; and {more} more"),
                (Language::German, _) => format!("; und {more} weitere"),
            };
            match language {
                Language::English => format!("Another weight on lifting points put by hand, which stay: {own}{more}."),
                Language::German => format!("Anderes Gewicht an Anschlagpunkten von Hand, die bleiben: {own}{more}."),
            }
        }));
    }

    fn element_lift(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        self.wait_for_solids()?;
        let is_removed = args.flag("remove") == Some(true);
        let proposed = |element: &BuiltElement| HandLift {
            element: element.key.clone(),
            points: Vec::new(),
        };
        let wanted: Vec<HandLift> = match args.vector("at") {
            Some(at) => {
                let (piece, place) = self.pointed(at)?;
                if !is_removed && let Some(reason) = crate::floor_limits::lifting(piece) {
                    return Err(CommandError::Refused(reason));
                }
                vec![if is_removed {
                    proposed(piece.1)
                } else {
                    self.with_point(piece, place, args.count("point"))?
                }]
            }
            None if is_removed => {
                let all = self.pieces().map(|(_, element)| proposed(element));
                all.collect()
            }
            None => {
                return Err(bad(
                    "at",
                    "point at a stud, joist or rafter of the element",
                    "Auf einen Ständer, Balken oder Sparren des Elements zeigen",
                ));
            }
        };
        let title = Message::new("Move lifting point", "Anschlagpunkt versetzen");
        let meant: BTreeSet<String> = wanted.iter().map(|lift| lift.element.clone()).collect();
        let mut outcome = self.edit_plans(title, |plans| {
            for plan in plans.values_mut() {
                let own = wanted.iter().filter(|lift| {
                    !lift.points.is_empty() && plan.recipe.unit_of(&lift.element).is_some()
                });
                let own: Vec<HandLift> = own.cloned().collect();
                if let Some(lifts) = plan.recipe.lifts_mut() {
                    lifts.retain(|lift| !meant.contains(&lift.element));
                    lifts.extend(own);
                }
            }
            Ok(json!({}))
        })?;
        let mut only = self
            .pieces()
            .filter(|(_, element)| meant.contains(&element.key));
        if let (Some(piece), None) = (only.next(), only.next()) {
            let balance = self.wait_for_solids().and_then(|()| self.weighed(piece));
            match balance {
                Ok(balance) => {
                    let label = self.history.state().lift_label(piece.1);
                    outcome.value = balance.value();
                    if let Some(value) = outcome.value.as_object_mut() {
                        value.insert("element".into(), json!(label.name));
                        value.insert("number".into(), json!(label.number));
                    }
                    let mut said = balance.lines().into_iter();
                    outcome.notes.extend(said.next().map(|weight| {
                        let word = t("experimental", "experimentell");
                        both(|language| {
                            let (word, weight) = (word.get(language), weight.get(language));
                            format!("{} ({word}): {weight}", label.say(language))
                        })
                    }));
                    outcome.notes.extend(said);
                }
                // The points are changed already, so this is no failure of the command.
                Err(CommandError::Refused(why)) => outcome.notes.push(why),
                Err(_) => {}
            }
        }
        Ok(outcome)
    }

    /// The points of the element after one of them was put on another timber.
    fn with_point(
        &self,
        piece: Piece<'_>,
        place: DVec3,
        number: Option<usize>,
    ) -> Result<HandLift, CommandError> {
        let (_, element) = piece;
        let before = self.weighed(piece)?;
        let mut points = before.points.clone();
        let count = points.len();
        if count == 0 {
            return Err(CommandError::Refused(before.no_points()));
        }
        let own = match number {
            Some(number) => number.checked_sub(1),
            None => {
                let away = |own: &DVec3| apart(*own, place);
                let nearest = points.iter().enumerate();
                let nearest = nearest.min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
                nearest.map(|(own, _)| own)
            }
        };
        let own = own.and_then(|own| points.get_mut(own)).ok_or_else(|| {
            let label = self.history.state().lift_label(element);
            bad(
                "point",
                format!(
                    "{} has the points 1 to {count}",
                    label.say(Language::English)
                ),
                format!(
                    "{} hat die Punkte 1 bis {count}",
                    label.say(Language::German)
                ),
            )
        })?;
        *own = place;
        let mut nexts = points.iter().enumerate();
        if nexts.any(|(own, a)| points.iter().skip(own + 1).any(|b| a.distance(*b) < LEAST)) {
            return Err(refused(
                "Two lifting points have to be at least 200 mm apart, or they carry as one.",
                "Zwei Anschlagpunkte müssen mindestens 200 mm auseinander liegen, sonst tragen sie wie einer.",
            ));
        }
        let parts = self.parts_of(piece);
        if !self.stand_on(
            &self.timbers_of(piece, Some(&parts)),
            &[place],
            &element.hang,
        ) {
            return Err(refused(
                "A cut has taken the timber away there, or parted it. A sling needs solid timber under the point.",
                "Dort hat ein Schnitt das Holz weggenommen oder getrennt. Eine Schlinge braucht volles Holz unter dem Punkt.",
            ));
        }
        let lifting = Lifting::new(element, before.centre)?;
        if lifting.ways(&points, before.weight).is_none() {
            return Err(refused(
                "The centre of gravity is not between the lifting points. It lies at their edge, over one of them or beside them. Put the points further out.",
                "Der Schwerpunkt liegt nicht zwischen den Anschlagpunkten, sondern an ihrem Rand, über einem von ihnen oder daneben. Setze die Punkte weiter nach außen.",
            ));
        }
        Ok(HandLift {
            element: element.key.clone(),
            points: points.iter().map(|point| point.truncate()).collect(),
        })
    }
}
