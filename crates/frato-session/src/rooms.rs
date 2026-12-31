//! The rooms of a drawing. Nobody draws them: a room is what the walls of a storey close in, under a roof that comes
//! down to the floor together with that (`attics.rs`). Its floor area, its
//! clear height and how much of it lies under a slope follow from the walls, floors, roofs and stairs as they are.
//! The names that people give them are in `room_names.rs`. Specification: `docs/specs/rooms.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{Language, Message, number};
use frato_floor::OpeningKind;
use frato_geom::{Areas, DVec2, DVec3, nearest_on};
use frato_timber::{Kind, Section};
use frato_wall::covered;

mod open;

pub(crate) use open::findings;

use crate::attics::{Attic, Hollow, hollows, under_roofs};
use crate::doc::Doc;
use crate::floor_openings::corners_of;
use crate::floor_plan::{FloorPlan, Surface};
use crate::floors::{EVEN, floors_of};
use crate::ground_plan::{AT_FLOOR, FILLED, Lie, treads};
use crate::plan_sheets::Scope;
use crate::recipe::{Plans, Recipe};
use crate::roofs::roofs_of;
use crate::room_names::RoomName;
use crate::session::Session;
use crate::stairs::stairs_of;
use crate::storey_names::{Levels, is_same, storeys};
use crate::timberwall_plan::TimberwallPlan;
use crate::wall_lines::key_of;
use crate::wall_plan::inward;

/// What is smaller is no room but a hollow between walls, in mm².
pub(crate) const SMALLEST: f64 = 100_000.0;
/// Nothing has to be above so much of a room for it to have a volume.
const SMALL_PART: f64 = 0.01;
/// In mm²; written in m² with two decimals it is nothing.
pub(crate) const NO_AREA: f64 = 5000.0;
/// Allow for intersections on the plan grid after a turn, in mm².
pub(crate) const AREA_EPSILON: f64 = 1.0;
/// A gap up to this width is none: walls that end so near to each other are drawn to meet, in mm.
const CLOSED: f64 = 5.0;
/// A joint up to this width continues the neighbouring deck for room heights, in mm.
const DECK_JOINT: f64 = 20.0;
/// Wider gaps are not named, in mm.
const WIDEST_GAP: f64 = 1000.0;
const GAP_ROUNDING: f64 = 1e-6;
/// A narrower one is no passage: a wall that ends so near to another one was meant to divide the room, in mm.
pub(crate) const NO_PASSAGE: f64 = 600.0;
/// What a gap has to keep open to be named, in mm².
const WORTH_NAMING: f64 = 1.0e6;
/// So many of the narrowest gaps of a storey are looked at.
const MOST_GAPS: usize = 60;
/// Half the width of what closes a gap while it is looked at, in mm.
pub(crate) const THREAD: f64 = 1.0;
/// Under these heights an area counts half and not at all, in mm.
pub(crate) const HEIGHTS: [f64; 2] = [2000.0, 1000.0];
/// A floor or a roof that is no higher than 500 over the feet of the walls is not above the room, in mm. The rest is
/// for rounding: 512.2 - 12.2 is a little more than 500.
pub(crate) const OVERHEAD: f64 = 500.0 + 1e-6;
/// What stands in a room takes from its floor area if it is higher and larger than this, in mm and mm².
pub(crate) const HIGH: f64 = 1500.0;
const LARGE: f64 = 100_000.0;
/// So does a stair with more rises than this.
const FEW_RISES: u32 = 3;
/// A name further from the height of a floor than this belongs to another storey, in mm.
pub(crate) const NEAR_FLOOR: f64 = 1500.0;
/// A name whose point lies in no room, because a wall stands there now, goes to a room that is so near, in mm.
const NEAR_NAME: f64 = 300.0;
/// A shorter piece of a line at which a height is passed says nothing, such as a step between two roofs, in mm.
const SHORT: f64 = 100.0;
/// So far beside a line at which a height is passed it has to be passed, in mm.
const BESIDE: f64 = 5.0;
/// What is narrower on the average is no room, in mm.
const NARROWEST: f64 = 10.0;
/// Two lines that are no further apart than this are one, in mm.
const TOUCH: f64 = 0.1;

/// The rooms of all storeys.
#[derive(Debug, Default)]
pub(crate) struct Rooms {
    /// From the lowest one up. One without walls is among them only as an attic that a roof alone closes in.
    pub storeys: Vec<Storey>,
    /// In the order of their numbers.
    pub rooms: Vec<Room>,
    /// The names that no room has, because their place lies in none or in one with another name, by their place in
    /// the drawing.
    pub astray: Vec<(usize, RoomName)>,
    pub wall_ends: HashMap<WallKey, [DVec2; 2]>,
}

#[derive(Debug)]
pub(crate) struct Storey {
    pub name: Message,
    /// None for an attic without walls: no ground plan shows it.
    pub scope: Option<Scope>,
    /// The height at which it begins.
    foot: f64,
    /// What keeps an area from being a room.
    pub gaps: Vec<Gap>,
    opened: Areas,
    wrong_storey: Vec<open::WrongStorey>,
    /// There is no room, though a roof comes down to the floor between the walls or nearly so.
    pub is_under_roof: bool,
    /// There would be one if a floor lay there.
    pub is_short_of_floor: bool,
    /// What an attic is called that is closed but too low for a room, and how high it is at the most.
    pub too_low: Option<(Message, f64)>,
}

impl Storey {
    /// Why rooms are missing.
    pub fn say(&self) -> impl Iterator<Item = Message> + '_ {
        let gaps = self.gaps.iter().map(|gap| gap.say(&self.name));
        let low = self.too_low.iter().map(|(name, height)| {
            // What is hardly too low must not read as high enough.
            let height = (height / 10.0).round().min(149.0) / 100.0;
            let [en, de] = [Language::English, Language::German].map(|own| number(height, 2, own));
            Message::new(
                format!("{}: at most {en} m high, no room.", name.en),
                format!("{}: höchstens {de} m hoch, kein Raum.", name.de),
            )
        });
        let wrong = self.wrong_storey.iter().map(|own| own.say(&self.name));
        gaps.chain(wrong).chain(low).chain(self.is_under_roof.then(|| {
            if self.is_short_of_floor {
                return Message::new(
                    format!(
                        "{}: under the roof there is no floor, or only where it is low, so there is no room. A larger floor makes one.",
                        self.name.en
                    ),
                    format!(
                        "{}: Unter dem Dach liegt keine Decke oder nur dort, wo es niedrig ist, deshalb entsteht kein Raum. Eine größere Decke schafft ihn.",
                        self.name.de
                    ),
                );
            }
            Message::new(
                format!(
                    "{}: it is open along the eaves, so there is no room. Neither the roof nor its wall plate lies on the floor there, or the gables end more than 600 mm before it. Longer gables or low walls under the rafters close one in.",
                    self.name.en
                ),
                format!(
                    "{}: An den Traufseiten bleibt es offen, deshalb entsteht kein Raum. Weder das Dach noch seine Fußpfette liegt dort auf dem Boden, oder die Giebel enden mehr als 600 mm davor. Längere Giebel oder niedrige Wände unter den Sparren schließen ihn.",
                    self.name.de
                ),
            )
        }))
    }
}

/// An opening between two walls that end short of each other.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Gap {
    pub walls: [WallKey; 2],
    pub width: f64,
    /// It does not leave a room open but lets two be one.
    pub is_across: bool,
    ends: [DVec2; 2],
    /// The ends meet in plan, but the higher wall begins above the lower one.
    vertical: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Room {
    /// Through the whole house.
    pub number: usize,
    /// Its place among [`Rooms::storeys`].
    pub storey: usize,
    /// Empty if nobody gave it one.
    pub name: String,
    /// Between the inner faces of the walls. A room in it is a hole.
    pub outline: Areas,
    /// The height of its floor.
    pub foot: f64,
    /// The numbers of the walls around it; of an attic without walls those around the rooms below.
    pub walls: BTreeSet<WallKey>,
    /// No wall is around it: a roof alone closes it in.
    pub is_under_roof_alone: bool,
    /// Which name of the drawing it has.
    pub given: Option<usize>,
    /// The corners of the rectangle around it.
    bounds: (DVec2, DVec2),
}

/// Local vertical limits for choosing a room by a point, not for following saved names.
pub(crate) enum RoomPick {
    Unknown,
    Inside(usize),
    Outside(Vec<RoomAir>),
}

pub(crate) struct RoomAir {
    pub number: usize,
    foot: f64,
    pub bottom: f64,
    pub top: Option<f64>,
}

/// Where to report that heights are measured from the foot of the walls.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum FootNote {
    #[default]
    None,
    Whole,
    Partial,
}

/// What a room measures.
#[derive(Debug, Clone, Default)]
pub(crate) struct Measured {
    /// What of the outline counts as floor.
    pub floor: Areas,
    /// The least and the greatest height below a floor or a roof; none if there is neither.
    pub clear: Option<[f64; 2]>,
    /// The parts of the floor that are lower than each of [`HEIGHTS`].
    pub low: [Areas; 2],
    /// The space over it.
    pub volume: Volume,
    /// The height it is measured from: the top of the floor in the room, or the foot of the walls.
    pub bottom: f64,
    /// A floor at the middle may cover only that part of the room.
    pub middle_height: f64,
    /// A raised part may be inside the room even when we measure from its top.
    pub has_platform: bool,
    pub foot_note: FootNote,
}

/// The space in a room from its floor up to what is above.
#[derive(Debug, Clone, Default)]
pub(crate) struct Volume {
    /// In mm³, over all that is under something.
    under: f64,
    /// The area of the room, in mm².
    area: f64,
    /// Over how much of it nothing is, in mm².
    pub open: f64,
    /// Where it is open, before checking for another room above.
    pub uncovered: Areas,
    /// A place in the largest part of that.
    pub open_at: Option<DVec2>,
    /// Whether nothing at all is over the room.
    pub is_open: bool,
    /// What it goes up to.
    lids: Vec<Cover>,
    /// Loose panels crossing the air, not a ceiling construction.
    pub panels: Vec<String>,
}

/// Compare with the unsmoothed area, never with the rounded value in the list.
pub(crate) fn area_tolerance(limit: f64) -> f64 {
    (limit * 1.0e-6).max(AREA_EPSILON)
}

impl Volume {
    /// In mm³; none with a large gap above or a possible loose ceiling in the way.
    pub fn whole(&self) -> Option<f64> {
        (!self.is_open && self.panels.is_empty() && !self.too_much_missing(self.open))
            .then_some(self.under)
    }

    /// The same tolerance for the room volume and either face of its envelope.
    pub fn too_much_missing(&self, area: f64) -> bool {
        let limit = (self.area * SMALL_PART).max(NO_AREA);
        area > limit + area_tolerance(limit)
    }

    /// Over how much of the plan the space goes on up through a room above, in mm²: no floor lies between them.
    /// `bottom` is the height that one is measured from.
    pub fn through(&self, above: &Room, bottom: f64) -> f64 {
        self.higher_than(bottom)
            .map(|part| part.within(&above.outline).area())
            .sum()
    }

    /// The room air that reaches beyond a storey level, including uncovered parts.
    pub fn air_above(&self, bottom: f64) -> Areas {
        self.higher_than(bottom)
            .fold(self.uncovered.clone(), |all, part| all.with(&part))
    }

    fn higher_than(&self, bottom: f64) -> impl Iterator<Item = Areas> {
        self.lids
            .iter()
            .map(move |lid| lid.area.without(&lid.lower_than(bottom + EVEN)))
            .filter(|part| !part.is_empty())
    }
}

impl Room {
    /// The place with the most room around it.
    pub fn middle(&self) -> DVec2 {
        let (low, high) = self.bounds;
        let widest = self.outline.middle();
        widest.map_or_else(|| low.midpoint(high), |(middle, _)| middle)
    }

    /// Whether a place on the plan is so near to it or in it.
    fn is_near(&self, at: DVec2, away: f64) -> bool {
        let (low, high) = self.bounds;
        at.cmpge(low - away).all() && at.cmple(high + away).all()
    }

    pub fn contains(&self, at: DVec2) -> bool {
        self.is_near(at, 0.0) && self.outline.contains(at)
    }

    /// How much of the plan both cover, in mm². Nothing if they are in different storeys.
    pub fn shared(&self, other: &Self) -> f64 {
        let ((low, high), (from, to)) = (self.bounds, other.bounds);
        let is_apart = (self.foot - other.foot).abs() > NEAR_FLOOR
            || low.cmpge(to).any()
            || from.cmpge(high).any();
        if is_apart {
            return 0.0;
        }
        self.outline.within(&other.outline).area()
    }

    /// Its name, or its number in words.
    pub fn title(&self, language: Language) -> String {
        match (self.name.is_empty(), language) {
            (false, _) => self.name.clone(),
            (true, Language::German) => format!("Raum {}", self.number),
            (true, Language::English) => format!("Room {}", self.number),
        }
    }
}

impl Measured {
    /// At least 2 m high, from 1 to 2 m, and lower, in mm². Where nothing is above, nothing is low.
    pub fn by_height(&self) -> [f64; 3] {
        let [low, lowest] = [&self.low[0], &self.low[1]].map(Areas::area);
        let all = self.floor.area();
        [(all - low).max(0.0), (low - lowest).max(0.0), lowest]
    }
}

/// Wall numbers are independent across construction kinds. A bent half-timber wall has several sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum WallKey {
    Wall(u32),
    Timberwall(u32, u32),
}

impl WallKey {
    pub fn label(self) -> Message {
        match self {
            Self::Wall(number) => Message::new(format!("Wall {number}"), format!("Wand {number}")),
            Self::Timberwall(number, _) => Message::new(
                format!("Timber-framed wall {number}"),
                format!("Fachwerkwand {number}"),
            ),
        }
    }

    pub fn value(self) -> serde_json::Value {
        match self {
            Self::Wall(number) => serde_json::json!(number),
            Self::Timberwall(number, side) => serde_json::json!({
                "kind": "timberwall", "number": number, "side": side
            }),
        }
    }
}

/// Keep old plan note keys exactly; list half-timber sides separately so the numbers cannot collide.
pub(crate) fn boundary_key(walls: &BTreeSet<WallKey>) -> String {
    let ordinary = walls.iter().filter_map(|wall| match wall {
        WallKey::Wall(number) => Some(*number),
        WallKey::Timberwall(..) => None,
    });
    let mut key = key_of(&ordinary.collect());
    for wall in walls {
        if let WallKey::Timberwall(number, side) = wall {
            use std::fmt::Write as _;
            let _ = write!(key, "-tw{number}s{side}");
        }
    }
    // Like key_of, use a stable sum when the explicit key would not fit in a plan note.
    if key.len() > 100
        && walls
            .iter()
            .any(|wall| matches!(wall, WallKey::Timberwall(..)))
    {
        let hash = key.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
        return format!("mixed-{}-{hash:016x}", walls.len());
    }
    key
}

impl Gap {
    fn width_text(&self) -> String {
        let decimals = [CLOSED, WIDEST_GAP]
            .into_iter()
            .find_map(|limit| {
                (1..=6)
                    .find(|digits| {
                        let scale = 10_f64.powi(*digits);
                        (self.width - limit).abs() * scale >= 0.5
                    })
                    .filter(|_| (self.width - limit).abs() <= 0.5 + GAP_ROUNDING)
            })
            .unwrap_or(0) as usize;
        format!("{:.decimals$}", self.width)
    }

    pub fn say(&self, storey: &Message) -> Message {
        let [a, b] = self.walls;
        let width = self.width_text();
        let german_width = width.replace('.', ",");
        let en = match (a, b) {
            (WallKey::Wall(a), WallKey::Wall(b)) => format!("the walls {a} and {b}"),
            _ => format!("{} and {}", a.label().en, b.label().en),
        };
        let de = format!("{} und {}", a.label().de, b.label().de);
        let (why_en, why_de) = if self.is_across {
            (
                "the room is not divided there",
                "ist der Raum dort nicht geteilt",
            )
        } else {
            ("there is no room", "entsteht dort kein Raum")
        };
        if self.vertical && self.width < 0.5 {
            return Message::new(
                format!("{}: {en} do not overlap in height, so {why_en}.", storey.en),
                format!(
                    "{}: {de} überlappen sich in der Höhe nicht, deshalb {why_de}.",
                    storey.de
                ),
            );
        }
        if self.vertical {
            return Message::new(
                format!(
                    "{}: {en} are {width} mm apart in height, so {why_en}.",
                    storey.en
                ),
                format!(
                    "{}: Zwischen {de} bleiben in der Höhe {german_width} mm frei, deshalb {why_de}.",
                    storey.de
                ),
            );
        }
        Message::new(
            format!(
                "{}: {en} leave a gap of {width} mm, so {why_en}.",
                storey.en
            ),
            format!(
                "{}: Zwischen {de} ist eine Lücke von {german_width} mm, deshalb {why_de}.",
                storey.de
            ),
        )
    }

    /// A thread from one wall to the other, a little into both.
    fn thread(&self) -> [DVec2; 4] {
        let [from, to] = self.ends;
        let way = (to - from).normalize_or(DVec2::X) * THREAD;
        let (from, to, side) = (from - way, to + way, way.perp());
        [from - side, to - side, to + side, from + side]
    }
}

/// What each wall covers of the ground, layer by layer.
pub(crate) struct Footprint {
    pub key: WallKey,
    pub base: f64,
    pub height: f64,
    pub start: DVec2,
    pub end: DVec2,
    pub inward: DVec2,
    pub thickness: f64,
    pub layers: Vec<[DVec2; 4]>,
    low: DVec2,
    high: DVec2,
}

impl Footprint {
    fn sides(&self) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
        let layers = self.layers.iter();
        layers.flat_map(|[a, b, c, d]| [(*a, *b), (*b, *c), (*c, *d), (*d, *a)])
    }

    fn distance(&self, at: DVec2) -> f64 {
        let sides = self.sides();
        let away = sides.map(|(a, b)| at.distance(nearest_on(a, b, at)));
        away.fold(f64::MAX, f64::min)
    }

    /// One above the other along the same stretch of wall, not two ends meeting.
    fn stacked(&self, other: &Self) -> bool {
        let (along, length) = self.way();
        if along.perp_dot(other.way().0).abs() > GAP_ROUNDING {
            return false;
        }
        let [a, b] = other.ends().map(|p| along.dot(p - self.start));
        a.max(b).min(length) - a.min(b).max(0.0) > GAP_ROUNDING
    }

    fn rise(&self, other: &Self) -> f64 {
        let top = (self.base + self.height).min(other.base + other.height);
        self.base.max(other.base) - top
    }

    /// The nearest points in plan. A contact in plan alone can still be a gap in height.
    fn nearest(&self, other: &Self) -> Option<(f64, [DVec2; 2])> {
        let is_far = (self.low - WIDEST_GAP).cmpgt(other.high).any()
            || (other.low - WIDEST_GAP).cmpgt(self.high).any();
        if is_far {
            return None;
        }
        let mut best = (WIDEST_GAP, [DVec2::ZERO; 2]);
        for (a, b) in self.sides() {
            for (c, d) in other.sides() {
                if cross(a, b, c, d) {
                    let share = (c - a).perp_dot(d - c) / (b - a).perp_dot(d - c);
                    return Some((0.0, [a.lerp(b, share); 2]));
                }
                let ends = [
                    [a, nearest_on(c, d, a)],
                    [b, nearest_on(c, d, b)],
                    [nearest_on(a, b, c), c],
                    [nearest_on(a, b, d), d],
                ];
                for ends in ends {
                    let width = ends[0].distance(ends[1]);
                    if width < best.0 {
                        best = (width, ends);
                    }
                }
            }
        }
        Some(best)
    }

    fn gap(&self, other: &Self) -> Option<Gap> {
        let (width, ends) = self.nearest(other)?;
        let rise = self.rise(other);
        let vertical = rise >= 0.0 && width <= CLOSED + GAP_ROUNDING;
        (vertical || width > GAP_ROUNDING && width < WIDEST_GAP - GAP_ROUNDING).then_some(Gap {
            walls: [self.key, other.key],
            width: if vertical { rise } else { width },
            is_across: false,
            ends,
            vertical,
        })
    }
}

fn cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |a: DVec2, b: DVec2, at: DVec2| (b - a).perp_dot(at - a);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

pub(crate) fn all_of(outlines: &[[DVec2; 4]]) -> Areas {
    Areas::of(outlines.iter().map(|outline| outline.as_slice()))
}

fn threads(gaps: &[Gap]) -> Areas {
    all_of(&gaps.iter().map(Gap::thread).collect::<Vec<_>>())
}

/// The walls of a storey on the plan, those that are meant to meet as one, and the wider gaps between them, the
/// narrowest first.
fn joined(prints: &[&Footprint]) -> (Areas, Vec<Gap>) {
    let mut by_x: Vec<_> = prints.iter().copied().enumerate().collect();
    by_x.sort_by(|(_, a), (_, b)| a.low.x.total_cmp(&b.low.x));
    let mut gaps = Vec::new();
    let mut stacks: HashMap<WallKey, Vec<&Footprint>> = HashMap::new();
    for (index, &(one, print)) in by_x.iter().enumerate() {
        let others = by_x
            .iter()
            .skip(index + 1)
            .take_while(|(_, other)| other.low.x <= print.high.x + WIDEST_GAP);
        for &(two, other) in others {
            if (print.low.y - WIDEST_GAP > other.high.y)
                || (other.low.y - WIDEST_GAP > print.high.y)
            {
                continue;
            }
            let (a, b, first, last) = if one < two {
                (one, two, print, other)
            } else {
                (two, one, other, print)
            };
            if let Some(gap) = first.gap(last) {
                if gap.vertical && first.stacked(last) {
                    stacks.entry(first.key).or_default().push(last);
                    stacks.entry(last.key).or_default().push(first);
                } else {
                    gaps.push((a, b, first, last, gap));
                }
            }
        }
    }
    gaps.sort_by(|(a, b, _, _, gap), (c, d, _, _, other)| {
        gap.width.total_cmp(&other.width).then((a, b).cmp(&(c, d)))
    });
    let mut wide = Vec::new();
    let mut close = Vec::new();
    let mut apart: HashMap<WallKey, Vec<&Footprint>> = HashMap::new();
    // At a stacked corner it takes only one real meeting. A cross-pair
    // of lower and upper pieces must neither open it nor use a gap slot.
    let joined_above_or_below = |wall: &Footprint, other: &Footprint| {
        stacks.get(&wall.key).into_iter().flatten().any(|piece| {
            piece.rise(other) < 0.0
                && piece
                    .nearest(other)
                    .is_some_and(|(width, _)| width <= CLOSED + GAP_ROUNDING)
        })
    };
    for (_, _, one, other, gap) in gaps {
        if gap.vertical {
            if joined_above_or_below(one, other) || joined_above_or_below(other, one) {
                continue;
            }
            let (low, high) = if one.base < other.base {
                (one, other)
            } else {
                (other, one)
            };
            apart.entry(high.key).or_default().push(low);
        } else if gap.width <= CLOSED + GAP_ROUNDING {
            close.push(gap);
            continue;
        }
        wide.push(gap);
    }
    let mut layers = Vec::new();
    let mut raised = Areas::default();
    for wall in prints {
        let Some(lower) = apart.get(&wall.key) else {
            layers.extend_from_slice(&wall.layers);
            continue;
        };
        // Open a hairline in the plan at the false contact. Narrower than a
        // thread, so the usual check for which gaps matter can close it again.
        let mut own = all_of(&wall.layers);
        for low in lower {
            let strips: Vec<_> = low
                .sides()
                .map(|(a, b)| {
                    let along = (b - a).normalize_or_zero() * (THREAD / 4.0);
                    let side = along.perp();
                    let (a, b) = (a - along, b + along);
                    [a - side, b - side, b + side, a + side]
                })
                .collect();
            own = own.without(&all_of(&low.layers)).without(&all_of(&strips));
        }
        raised = raised.with(&own);
    }
    let mut ground = all_of(&layers).with(&threads(&close));
    if !raised.is_empty() {
        ground = ground.with(&raised);
    }
    (ground, wide)
}

/// Leaves only those gaps that it takes for the same `count`, without the widest first.
fn needed(mut gaps: Vec<Gap>, is_enough: impl Fn(&[Gap]) -> bool) -> Vec<Gap> {
    for at in (0..gaps.len()).rev() {
        let mut fewer = gaps.clone();
        fewer.remove(at);
        if is_enough(&fewer) {
            gaps = fewer;
        }
    }
    gaps
}

/// The gaps that keep an area open or let two rooms be one.
fn missing(prints: &[&Footprint], walls: &Areas, inside: &Areas, wide: Vec<Gap>) -> Vec<Gap> {
    if wide.is_empty() {
        return Vec::new();
    }
    // A building that is closed by itself does not close an opening in a separate building.
    let groups: Vec<(Areas, bool)> = walls
        .pieces()
        .map(|group| {
            let is_closed = group.closed_in().area() >= SMALLEST;
            (group, is_closed)
        })
        .collect();
    let closed: HashMap<WallKey, usize> = prints
        .iter()
        .filter_map(|print| {
            let [a, _, c, _] = print.layers.first()?;
            let middle = a.midpoint(*c);
            let mut all = groups.iter();
            let own = all.position(|(group, is_closed)| *is_closed && group.contains(middle))?;
            Some((print.key, own))
        })
        .collect();
    let is_between = |gap: &Gap| {
        let [one, other] = gap.walls.map(|wall| closed.get(&wall));
        one != other && (!gap.vertical || one.is_some() && other.is_some())
    };
    let directions: HashMap<_, _> = prints.iter().map(|wall| (wall.key, wall.way().0)).collect();
    let is_missing_side = |gap: &Gap| {
        let [from, to] = gap.ends;
        let across = (to - from).normalize_or_zero();
        // Two parallel walls do not meet end-to-end across their width. A return there would be a new wall.
        gap.walls.iter().all(|wall| {
            directions
                .get(wall)
                .is_some_and(|way| way.dot(across).abs() < 0.1)
        })
    };
    let wide: Vec<Gap> = wide
        .into_iter()
        .filter(|gap| !is_between(gap) && (gap.vertical || !is_missing_side(gap)))
        .take(MOST_GAPS)
        .collect();

    // What would be closed as well if the gaps were not there.
    let more = |gaps: &[Gap]| {
        let all = walls.with(&threads(gaps)).closed_in().without(inside);
        let areas = all.pieces().map(|piece| piece.area());
        areas.filter(|area| *area >= WORTH_NAMING).sum::<f64>()
    };
    let whole = more(&wide);
    let open = if whole < WORTH_NAMING {
        Vec::new()
    } else {
        let is_enough = |gaps: &[Gap]| more(gaps) >= whole - WORTH_NAMING / 2.0;
        needed(wide.clone(), is_enough)
    };

    // How many rooms there would be if the narrow ones were not there either.
    let walls = walls.with(&threads(&open));
    let rooms = |gaps: &[Gap]| {
        let all = walls.with(&threads(gaps)).closed_in();
        let rooms = all.pieces().filter(|piece| piece.area() >= WORTH_NAMING);
        rooms.count()
    };
    let narrow = wide
        .into_iter()
        .filter(|gap| gap.vertical || gap.width < NO_PASSAGE);
    let across = narrow.filter(|gap| !open.contains(gap)).map(|gap| Gap {
        is_across: true,
        ..gap
    });
    let across: Vec<Gap> = across.collect();
    if across.is_empty() {
        return open;
    }
    let count = rooms(&across);
    let across = if count > rooms(&[]) {
        needed(across, |gaps| rooms(gaps) >= count)
    } else {
        Vec::new()
    };
    open.into_iter().chain(across).collect()
}

/// The places in the order in which rooms are counted: in rows from the front to the back, in a row from left to
/// right.
fn in_rows(boxes: &[(DVec2, DVec2)]) -> Vec<usize> {
    let mut rest: Vec<(usize, DVec2, DVec2)> = Vec::new();
    rest.extend(boxes.iter().enumerate().map(|(at, own)| (at, own.0, own.1)));
    // What differs by less than a millimetre is level.
    rest.sort_by(|a, b| {
        let front = a.1.y.round().total_cmp(&b.1.y.round());
        front.then(a.1.x.total_cmp(&b.1.x))
    });
    let mut order = Vec::new();
    while let Some((_, low, high)) = rest.first().copied() {
        let middle = f64::midpoint(low.y, high.y);
        let (mut row, others): (Vec<_>, Vec<_>) =
            rest.into_iter().partition(|own| own.1.y <= middle);
        row.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
        order.extend(row.into_iter().map(|own| own.0));
        rest = others;
    }
    order
}

/// A plane over a part of the plan, from below.
#[derive(Debug, Clone)]
pub(crate) struct Cover {
    pub area: Areas,
    /// A point of it.
    pub at: DVec3,
    /// How much it rises with every millimetre in X and in Y.
    pub slope: DVec2,
}

impl Cover {
    fn level(corners: &[DVec2], height: f64) -> Self {
        Self {
            area: Areas::of([corners]),
            at: DVec2::ZERO.extend(height),
            slope: DVec2::ZERO,
        }
    }

    /// Under a surface of a roof with these corners, so much lower square to it.
    pub fn under(corners: &[DVec3], deep: f64) -> Option<Self> {
        let first = *corners.first()?;
        let nexts = corners.iter().cycle().skip(1);
        let normal: DVec3 = corners
            .iter()
            .zip(nexts)
            .map(|(a, b)| (*a - first).cross(*b - first))
            .sum();
        let normal = normal.try_normalize()?;
        if normal.z.abs() < 1e-3 {
            return None;
        }
        let ring: Vec<DVec2> = corners.iter().map(|corner| corner.truncate()).collect();
        Some(Self {
            area: Areas::of([ring.as_slice()]),
            at: first - DVec3::Z * (deep / normal.z.abs()),
            slope: -normal.truncate() / normal.z,
        })
    }

    pub fn height(&self, at: DVec2) -> f64 {
        self.at.z + self.slope.dot(at - self.at.truncate())
    }

    /// The lowest one over a place in a room with its floor at this height.
    pub fn over(covers: &[Self], at: DVec2, foot: f64) -> Option<f64> {
        let here = covers.iter().filter(|cover| cover.area.contains(at));
        let heights = here.map(|cover| cover.height(at));
        heights
            .filter(|height| *height > foot + OVERHEAD)
            .reduce(f64::min)
    }

    /// The part of it that is lower than this.
    pub fn lower_than(&self, height: f64) -> Areas {
        below(&self.area, |at| self.height(at) - height, self.slope)
    }

    /// Its highest place over a part of the plan.
    pub fn highest_over(&self, part: &Areas) -> f64 {
        let rings = self.area.within(part).rings();
        let heights = rings.iter().flatten().map(|at| self.height(*at));
        heights.fold(f64::MIN, f64::max)
    }
}

/// Where in a piece of the plan a value is less than 0 that is `value` at the middle of it and changes by `slope`.
pub(crate) fn below(area: &Areas, value: impl Fn(DVec2) -> f64, slope: DVec2) -> Areas {
    let Some((low, high)) = area.bounds() else {
        return Areas::default();
    };
    let middle = low.midpoint(high);
    let value = value(middle);
    let reach = low.distance(high) + 1.0;
    let steep = slope.length();
    if steep * reach <= value.abs() {
        return if value < 0.0 {
            area.clone()
        } else {
            Areas::default()
        };
    }
    let down = -slope / steep;
    let edge = middle + down * (value / steep);
    let side = down.perp() * 2.0 * reach;
    let far = down * 4.0 * reach;
    area.within(&all_of(&[[
        edge - side,
        edge + side,
        edge + side + far,
        edge - side + far,
    ]]))
}

/// All floors and roofs from below.
pub(crate) fn all_covers(plans: &Plans) -> Vec<Cover> {
    covers_and_dormers(plans).0
}

/// All floors and roofs from below, and the roofs once more where the walls of dormers stand on them.
fn covers_and_dormers(plans: &Plans) -> (Vec<Cover>, Vec<Cover>) {
    let (mut covers, mut dormers) = (Vec::new(), Vec::new());
    for floor in floors_of(plans) {
        let mut cover = Cover::level(&floor.corners, floor.lowest(Surface::Ceiling));
        if let Some(slope) = floor.slope {
            cover.at = slope.at.extend(floor.height_at(Surface::Ceiling, slope.at));
            cover.slope = slope.by;
        }
        covers.push(cover);
    }
    for plan in roofs_of(plans) {
        let attic = Attic::of(plan, plans);
        covers.extend(attic.covers);
        dormers.extend(attic.dormers);
    }
    (covers, dormers)
}

pub(crate) fn area_of(outline: &[DVec2]) -> Areas {
    Areas::of([outline])
}

/// The storeys that have a ground plan, from the lowest one up: those with a name and the levels over them on which only
/// walls without one stand. Without any names, all levels on which walls stand.
pub(crate) fn storeys_of(doc: &Doc) -> Vec<(Message, Scope)> {
    let named = storeys(doc);
    let levels = Levels::of(doc);
    let nameless = (!named.is_empty()).then(|| levels.nameless(doc));
    let [en, de] = [Language::English, Language::German].map(|own| levels.named(own));
    let names = en.into_iter().zip(de).enumerate();
    let names = names.filter(|(at, _)| nameless.as_ref().is_none_or(|levels| levels.contains(at)));
    let levels = names.map(|(at, ((en, foot), (de, _)))| {
        let name = Message::new(en, de);
        (foot, name, Scope::Level(at))
    });
    let named = named.into_iter().map(|(name, foot)| {
        let own = Message::new(name.clone(), name.clone());
        (foot, own, Scope::Storey(name))
    });
    let mut all: Vec<(f64, Message, Scope)> = named.chain(levels).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter()
        .map(|(_, name, scope)| (name, scope))
        .collect()
}

/// The wall footprints of each of these storeys: those of which something is built there.
fn prints_by_storey<'a>(
    doc: &Doc,
    storeys: &[(Message, Scope)],
    built: &'a [((u64, u32), Footprint)],
) -> Vec<Vec<&'a Footprint>> {
    let bought = doc.bought();
    let owners = doc.constructions.owners();
    let levels = Levels::of(doc);
    let mut units: Vec<BTreeSet<(u64, u32)>> = vec![BTreeSet::new(); storeys.len()];
    for (id, element) in doc.model.elements() {
        let Some(unit) = owners.get(&id) else {
            continue;
        };
        let is_in = |scope: &Scope| match scope {
            Scope::Storey(name) => element.attributes.storey == *name,
            Scope::Level(level) => levels.is_in(*level, id, element),
            _ => false,
        };
        let own = storeys.iter().position(|(_, scope)| is_in(scope));
        if let Some(own) = own.and_then(|own| units.get_mut(own))
            && !own.contains(unit)
            && doc.is_built(id, &bought)
        {
            own.insert(*unit);
        }
    }
    units
        .iter()
        .map(|units| {
            built
                .iter()
                .filter(|(unit, _)| units.contains(unit))
                .map(|(_, print)| print)
                .collect()
        })
        .collect()
}

impl Footprint {
    pub(crate) fn timberwall(wall: &TimberwallPlan) -> impl Iterator<Item = Self> {
        let thickness = wall.rules.thickness;
        let (base, height, number) = (wall.base, wall.height, wall.number);
        wall.sides()
            .unwrap_or_default()
            .into_iter()
            .map(move |side| {
                let start = side.origin;
                let end = start + side.along * side.run;
                let inward = side.along.perp();
                let depth = inward * thickness;
                let corners = [start, end, end + depth, start + depth];
                Self {
                    key: WallKey::Timberwall(number, side.number),
                    base,
                    height,
                    start,
                    end,
                    inward,
                    thickness,
                    layers: vec![corners],
                    low: corners.into_iter().fold(DVec2::MAX, DVec2::min),
                    high: corners.into_iter().fold(DVec2::MIN, DVec2::max),
                }
            })
    }

    pub fn ends(&self) -> [DVec2; 2] {
        [self.start, self.end]
    }

    pub fn way(&self) -> (DVec2, f64) {
        let along = self.end - self.start;
        (along.normalize_or(DVec2::X), along.length())
    }
}

/// Wall faces at their built ends, ignoring openings as for ordinary walls.
fn wall_prints(doc: &Doc) -> Vec<((u64, u32), Footprint)> {
    let mut prints = Vec::new();
    for own in doc.constructions.iter() {
        match &own.recipe {
            Recipe::Walls(plan) => {
                let mut built: HashMap<_, _> =
                    covered(&plan.set).unwrap_or_default().into_iter().collect();
                for wall in &plan.set.walls {
                    if let Some(layers) = built.remove(&wall.id) {
                        let corners = || layers.iter().flatten().copied();
                        let low = corners().fold(DVec2::MAX, DVec2::min);
                        let high = corners().fold(DVec2::MIN, DVec2::max);
                        prints.push((
                            (own.id, wall.id.0),
                            Footprint {
                                key: WallKey::Wall(wall.id.0),
                                base: crate::storey_names::datum(doc, wall),
                                height: wall.highest(),
                                start: wall.start,
                                end: wall.end,
                                inward: inward(wall),
                                thickness: wall.thickness(),
                                layers,
                                low,
                                high,
                            },
                        ));
                    }
                }
            }
            Recipe::Timberwall(wall) => {
                prints.extend(
                    Footprint::timberwall(wall).map(|print| ((own.id, wall.number), print)),
                );
            }
            _ => {}
        }
    }
    prints
}

/// Whether an area is large and wide enough for a room.
pub(crate) fn is_room(area: &Areas) -> bool {
    let size = area.area();
    size >= SMALLEST && 2.0 * size >= NARROWEST * area.girth()
}

/// Whether a roof comes down to the feet of the walls between them.
fn comes_down(prints: &[&Footprint], covers: &[Cover]) -> bool {
    let feet = prints.iter().map(|print| print.base);
    let Some(foot) = feet.reduce(f64::min) else {
        return false;
    };
    let low = prints
        .iter()
        .map(|own| own.low)
        .fold(DVec2::MAX, DVec2::min);
    let high = prints
        .iter()
        .map(|own| own.high)
        .fold(DVec2::MIN, DVec2::max);
    let corners = [
        low,
        DVec2::new(high.x, low.y),
        high,
        DVec2::new(low.x, high.y),
    ];
    let between = area_of(&corners);
    covers.iter().any(|cover| {
        let rings = cover.area.within(&between).rings();
        let heights = rings.iter().flatten().map(|at| cover.height(*at) - foot);
        let (least, most) = heights.fold((f64::MAX, f64::MIN), |(least, most), height| {
            (least.min(height), most.max(height))
        });
        least <= OVERHEAD && most > HIGH
    })
}

/// What lies in the storey directly below a height, whose walls begin at `below`: rooms, and floors with their openings left
/// out of account. Over a lower building, such as a garage, there is open air in that storey.
fn all_below(rooms: &[Room], floors: &[&FloorPlan], below: f64, foot: f64) -> Areas {
    let is_there = |height: f64| (below - AT_FLOOR..foot - AT_FLOOR).contains(&height);
    let rooms = rooms.iter().filter(|room| is_there(room.foot));
    let rooms = rooms.fold(Areas::default(), |all, room| all.with(&room.outline));
    let floors = floors
        .iter()
        .filter(|floor| is_there(floor.lowest(Surface::Top)));
    rooms.with(&Areas::of(floors.map(|floor| floor.corners.as_slice())))
}

/// All rooms of a drawing with their numbers and names; if wanted also why others are none.
pub(crate) fn rooms_of(doc: &Doc, with_reasons: bool) -> Rooms {
    let projected = doc.after_change();
    let doc = projected.as_ref();
    let built = wall_prints(doc);
    let plans = doc.constructions.plans();
    let floors: Vec<&FloorPlan> = floors_of(&plans).collect();
    let mut covers = None;
    let attics = Attic::all(&plans);
    let mut found = Rooms {
        wall_ends: built
            .iter()
            .map(|(_, print)| (print.key, [print.start, print.end]))
            .collect(),
        ..Rooms::default()
    };
    // What was found too low for a room, with the height of its floor.
    let mut low: Vec<(f64, Areas)> = Vec::new();
    let storeys = storeys_of(doc);
    let all_prints = prints_by_storey(doc, &storeys, &built);
    let foot_of = |prints: &[&Footprint]| prints.iter().map(|wall| wall.base).reduce(f64::min);
    let feet: Vec<f64> = all_prints
        .iter()
        .filter_map(|prints| foot_of(prints))
        .collect();
    for (at, ((name, scope), prints)) in storeys.iter().zip(&all_prints).enumerate() {
        if prints.is_empty() {
            continue;
        }
        let (mut ground, wide) = joined(prints);
        let mut inside = ground.closed_in();
        let mut outlines: Vec<Areas> = inside.pieces().filter(is_room).collect();
        let mut is_short_of_floor = false;
        let mut too_low = None;
        let foot = foot_of(prints).unwrap_or_default();
        let below = || {
            let lower = feet.iter().copied().filter(|own| *own < foot - AT_FLOOR);
            let below = lower.reduce(f64::max)?;
            Some(all_below(&found.rooms, &floors, below, foot))
        };
        let close = |least: f64| under_roofs(&attics, &floors, prints, &inside, foot, below, least);
        let is_new =
            |room: &Areas| is_room(room) && room.within(&inside).area() < room.area() / 2.0;
        if let Some(closing) = close(OVERHEAD).filter(|_| with_reasons) {
            let whole = ground.with(&closing.edge).closed_in();
            let new = whole.pieces().filter(is_new);
            for room in new.flat_map(|room| closing.on_floor(room)) {
                let height = closing.height_over(&room);
                let height = height.filter(|own| (OVERHEAD..=HIGH).contains(own));
                if let Some(height) = height.filter(|_| closing.is_of_storey(&room)) {
                    let most = too_low.get_or_insert(height);
                    *most = most.max(height);
                    low.push((foot, room));
                }
            }
        }
        if let Some(closing) = close(HIGH) {
            ground = ground.with(&closing.edge);
            let whole = ground.closed_in();
            let is_high = |room: &Areas| closing.height_over(room).is_some_and(|own| own > HIGH);
            for room in whole.pieces().filter(|room| is_new(room) && is_high(room)) {
                let own = closing.on_floor(room).into_iter();
                let own = own.filter(|room| is_high(room) && closing.is_of_storey(room));
                let count = outlines.len();
                outlines.extend(own);
                is_short_of_floor |= closing.has_floors() && outlines.len() == count;
            }
            inside = whole;
        }
        let lie = Lie::by(prints.iter().map(|print| print.way()));
        let boxes: Vec<(DVec2, DVec2)> = outlines
            .iter()
            .map(|outline| {
                let corners = outline.rings().into_iter().flatten();
                let corners = corners.map(|corner| lie.flat(corner));
                corners.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
                    (low.min(at), high.max(at))
                })
            })
            .collect();
        let storey = found.storeys.len();
        for at in in_rows(&boxes) {
            let Some(outline) = outlines.get(at) else {
                continue;
            };
            let (foot, walls) = around(outline, prints);
            found.rooms.push(Room {
                number: found.rooms.len() + 1,
                storey,
                name: String::new(),
                foot,
                walls,
                is_under_roof_alone: false,
                given: None,
                bounds: outline.bounds().unwrap_or_default(),
                outline: outline.clone(),
            });
        }
        let (gaps, opened, wrong_storey) = if with_reasons {
            let gaps = missing(prints, &ground, &inside, wide);
            let opened = if gaps.iter().any(|gap| !gap.is_across) {
                ground.with(&threads(&gaps)).closed_in().without(&inside)
            } else {
                Areas::default()
            };
            let other = storeys.iter().zip(&all_prints).enumerate();
            let other = other.filter(|(other, _)| *other != at);
            let wrong = open::wrong_storeys(prints, &ground, &inside, other.map(|(_, pair)| pair));
            (gaps, opened, wrong)
        } else {
            Default::default()
        };
        let is_under_roof =
            with_reasons && outlines.is_empty() && gaps.is_empty() && wrong_storey.is_empty() && {
                let all = covers.get_or_insert_with(|| all_covers(&plans));
                comes_down(prints, all)
            };
        let too_low = too_low.map(|height| (found.attic_over(foot, None), height));
        found.storeys.push(Storey {
            name: name.clone(),
            scope: Some(scope.clone()),
            foot,
            gaps,
            opened,
            wrong_storey,
            is_under_roof,
            is_short_of_floor,
            too_low,
        });
    }
    let standing: Vec<&Footprint> = built.iter().map(|(_, print)| print).collect();
    // A room stays one, however low what else is closed there may be.
    for least in [HIGH, OVERHEAD] {
        if least < HIGH && !with_reasons {
            break;
        }
        for hollow in hollows(&attics, &floors, &standing, least) {
            // As a room it would have been found before.
            if least < HIGH && hollow.height > HIGH {
                continue;
            }
            let known = found.rooms.iter().map(|room| (room.foot, &room.outline));
            let known = known.chain(low.iter().map(|(foot, area)| (*foot, area)));
            let near = known.filter(|(foot, _)| (foot - hollow.foot).abs() < AT_FLOOR);
            let shared = near.map(|(_, area)| area.within(&hollow.outline).area());
            if shared.sum::<f64>() < hollow.outline.area() / 2.0 {
                if hollow.height <= HIGH {
                    low.push((hollow.foot, hollow.outline.clone()));
                }
                found.add_attic(hollow);
            }
        }
    }
    found.count();
    found.give(&doc.rooms);
    found
}

impl Doc {
    /// The half-timber walls that have built parts in the plan's scope.
    pub(crate) fn timber_prints_among(
        &self,
        parts: impl FnOnce() -> BTreeSet<frato_timber::ElementId>,
    ) -> Vec<Footprint> {
        let timber = self
            .constructions
            .iter()
            .filter_map(|own| match &own.recipe {
                Recipe::Timberwall(wall) => Some((own, wall)),
                _ => None,
            });
        let mut timber = timber.peekable();
        if timber.peek().is_none() {
            return Vec::new();
        }
        let parts = parts();
        timber
            .filter(|(own, _)| own.parts().any(|(_, id)| parts.contains(&id)))
            .flat_map(|(_, wall)| Footprint::timberwall(wall))
            .collect()
    }
}

impl Session {
    /// The finished floor here matters even if it covers only part of the room.
    /// Use the same covers as for volumes, including low slopes and dormers.
    pub(crate) fn air_at(&self, rooms: &Rooms, point: DVec3) -> RoomPick {
        let at = point.truncate();
        let plans = self.history.state().after_change().constructions.plans();
        // Use the same local faces for both the air interval and the slab veto.
        let floors: Vec<_> = floors_of(&plans)
            .map(|floor| Laid {
                under: floor.height_at(Surface::Ceiling, at),
                top: floor.height_at(Surface::Top, at),
                area: area_of(&floor.corners),
            })
            .collect();
        let (mut covers, mut dormers) = covers_and_dormers(&plans);
        covers.retain(|lid| lid.area.contains(at));
        dormers.retain(|lid| lid.area.contains(at));
        let candidates = rooms.rooms.iter().filter(|room| room.contains(at));
        let mut known = false;
        let mut levels = Vec::new();
        for room in candidates {
            // The room datum can be higher than the floor on its downhill side.
            let (bases, _) = lower_faces(&plans, room);
            let foot = height_here(&bases, at).unwrap_or(room.foot);
            let floor = floor_at(&floors, foot, at);
            let bottom = foot.max(floor.unwrap_or(foot));
            let lids = above(&covers, &room.outline, &bases, bottom, OVERHEAD);
            let walls = above(&dormers, &room.outline, &bases, bottom, 0.0);
            let top = lids
                .iter()
                .chain(&walls)
                .map(|lid| lid.height(at))
                .reduce(f64::min);
            known |= floor.is_some() || top.is_some();
            levels.push(RoomAir {
                number: room.number,
                foot,
                bottom,
                top,
            });
        }
        if !known {
            return RoomPick::Unknown;
        }
        // A floor level typed from the list (one decimal place) must work.
        // Never extend a ceiling upwards: its underside is already in the slab.
        let z = point.z;
        let reaches = |floor: f64| z >= floor - 0.1;
        let here = levels
            .iter()
            .filter(|room| room.top.is_none_or(|top| z < top));
        let in_air = here.clone().filter(|room| reaches(room.bottom));
        if let Some(room) = in_air.max_by(|a, b| a.bottom.total_cmp(&b.bottom)) {
            return RoomPick::Inside(room.number);
        }
        // A finish or platform belongs to its room, but never pick through
        // a slab that is itself the ceiling of a lower room.
        let in_slab = floors.iter().any(|floor| {
            floor.under <= z
                && z < floor.top
                && floor.area.contains(at)
                && levels.iter().any(|room| room.top == Some(floor.under))
        });
        if !in_slab
            && let Some(room) = here
                .filter(|room| reaches(room.foot))
                .max_by(|a, b| a.foot.total_cmp(&b.foot))
        {
            return RoomPick::Inside(room.number);
        }
        RoomPick::Outside(levels)
    }

    /// All rooms with their numbers and names, and why others are none.
    pub(crate) fn rooms(&self) -> Rooms {
        rooms_of(self.history.state(), true)
    }

    pub(crate) fn timber_prints_in(&self, scope: &Scope) -> Vec<Footprint> {
        self.history
            .state()
            .timber_prints_among(|| self.plan_scope(scope))
    }

    /// What some of the rooms measure, in their order.
    pub(crate) fn measured<'a>(&self, rooms: impl IntoIterator<Item = &'a Room>) -> Vec<Measured> {
        self.history.state().after_change().measured(rooms)
    }
}

impl Doc {
    pub(crate) fn measured<'a>(&self, rooms: impl IntoIterator<Item = &'a Room>) -> Vec<Measured> {
        let doc = self;
        let plans = doc.constructions.plans();
        let (covers, dormers) = covers_and_dormers(&plans);
        let taken = Taken::of(doc, &plans);
        let floors = Laid::all(&plans);
        let rooms = rooms.into_iter();
        rooms
            .map(|room| {
                // A deck covers its openings too. Pick the floor before taking anything off it.
                let (bottom, has_platform) = bottom_of(room, &floors);
                let space = room.outline.without(&taken.posts_in(room, bottom));
                let floor = space.without(&taken.of_floor(room, bottom));
                let (bases, partial) = lower_faces(&plans, room);
                let note = if partial {
                    FootNote::Partial
                } else if has_platform && bases.is_empty() {
                    FootNote::Whole
                } else {
                    FootNote::None
                };
                let mut measured = measure(
                    (bottom, has_platform, note),
                    floor,
                    &space,
                    &covers,
                    &dormers,
                    &bases,
                );
                measured.volume.panels = taken.across(&measured.volume, &bases, bottom);
                if !measured.volume.panels.is_empty() {
                    measured.clear = None;
                }
                if !bases.is_empty() {
                    measured.middle_height = height_here(&bases, room.middle()).unwrap_or(bottom);
                } else if has_platform && let Some(z) = floor_at(&floors, room.foot, room.middle())
                {
                    measured.middle_height = room.foot.max(z);
                }
                measured
            })
            .collect()
    }
}

/// The nearest face at each wall end, independent of which rooms still close.
#[derive(Default)]
pub(crate) struct WallEnds(BTreeMap<(u32, bool), Gap>);

impl WallEnds {
    pub(crate) fn of(doc: &Doc) -> Self {
        let doc = doc.after_change();
        let built = wall_prints(&doc);
        let mut ends = Self::default();
        for mut walls in prints_by_storey(&doc, &storeys_of(&doc), &built) {
            walls.sort_by(|a, b| a.low.x.total_cmp(&b.low.x));
            for (i, &one) in walls.iter().enumerate() {
                for &two in walls
                    .iter()
                    .skip(i + 1)
                    .take_while(|w| w.low.x <= one.high.x + WIDEST_GAP)
                {
                    if one.rise(two) >= 0.0 {
                        continue;
                    }
                    if let Some((width, [a, b])) = one.nearest(two)
                        && width < WIDEST_GAP
                    {
                        ends.record(one, two, width, [a, b]);
                        ends.record(two, one, width, [b, a]);
                    }
                }
            }
        }
        ends
    }

    fn record(&mut self, wall: &Footprint, other: &Footprint, width: f64, ends: [DVec2; 2]) {
        let WallKey::Wall(id) = wall.key else { return };
        let [at, to] = ends;
        // An end against a face, not two ends forming a corner. The
        // neighbour command already accounts for corners that come apart.
        let (across, span) = other.way();
        let y = (to - other.start).dot(across);
        if y.min(span - y) <= CLOSED {
            return;
        }
        let (along, length) = wall.way();
        let x = (at - wall.start).dot(along);
        let start = x < length / 2.0;
        // A drawn end can lie inside the wall it meets. A gap across the broad
        // face, on the other hand, cannot be closed by lengthening this wall.
        let reach = if width <= GAP_ROUNDING {
            other.thickness + CLOSED
        } else {
            CLOSED
        };
        let outward = if start { -along } else { along };
        if x.min(length - x) > reach
            || width > GAP_ROUNDING && (to - at).dot(outward) <= GAP_ROUNDING
        {
            return;
        }
        if self.0.get(&(id, start)).is_none_or(|old| width < old.width) {
            self.0.insert(
                (id, start),
                Gap {
                    walls: [wall.key, other.key],
                    width,
                    ends,
                    is_across: false,
                    vertical: false,
                },
            );
        }
    }

    fn affected(gap: &Gap, moved: &BTreeSet<WallKey>) -> bool {
        let [a, b] = gap.walls;
        gap.width < NO_PASSAGE && moved.contains(&a) != moved.contains(&b)
    }

    pub(crate) fn has_contact(&self, moved: &BTreeSet<WallKey>) -> bool {
        self.0.values().any(|g| Self::affected(g, moved))
    }

    pub(crate) fn opened(&self, after: &Self, moved: &BTreeSet<WallKey>) -> Vec<Message> {
        let mut notes = Vec::new();
        for (&(id, start), was) in &self.0 {
            if !Self::affected(was, moved) {
                continue;
            }
            let (side, seite, punkt) = if start {
                ("start", "Anfang", "Anfangspunkt")
            } else {
                ("end", "Ende", "Endpunkt")
            };
            let Some(gap) = after.0.get(&(id, start)) else {
                let [_, old] = was.walls;
                let to = old.label();
                notes.push(Message::new(
                    format!("Wall {id}: check the {side} formerly at {} with `walldata {id}`. The gap could not be measured.", to.en),
                    format!("Wand {id}: Den {punkt} an {} mit „wanddaten {id}“ prüfen. Die Lücke ließ sich nicht messen.", to.de),
                ));
                continue;
            };
            if gap.width <= CLOSED + GAP_ROUNDING || gap.width - was.width < 1.0 - GAP_ROUNDING {
                continue;
            }
            let [_, other] = gap.walls;
            let width = gap.width_text();
            let de = width.replace('.', ",");
            let to = other.label();
            notes.push(Message::new(
                format!("Wall {id}: {width} mm gap at the {side} to {}. Use `walldata {id}` to set the {side} point on the other wall. Check the foot and top against the floor and ceiling.", to.en),
                format!("Wand {id}: Am {seite} bleiben {de} mm Lücke zu {}. Mit „wanddaten {id}“ den {punkt} auf die andere Wand setzen. Fuß und Kopf an Boden und Decke prüfen.", to.de),
            ));
        }
        notes
    }
}

impl Rooms {
    /// Those between the walls of a storey.
    pub fn between(&self, scope: &Scope) -> impl Iterator<Item = &Room> {
        let of = |room: &&Room| self.scope_of(room) == Some(scope);
        self.rooms.iter().filter(of)
    }

    /// The storey between whose walls a room is; none for an attic that a roof alone closes in.
    pub fn scope_of(&self, room: &Room) -> Option<&Scope> {
        self.storeys.get(room.storey)?.scope.as_ref()
    }

    /// What the attic over the storey below a height is called; over one of its rooms if an area is given.
    fn attic_over(&self, foot: f64, area: Option<&Areas>) -> Message {
        let is_below = |own: f64| own < foot - AT_FLOOR;
        let rooms = self.rooms.iter();
        let rooms = rooms.filter(|room| !room.is_under_roof_alone && is_below(room.foot));
        let under = rooms
            .filter(|room| area.is_some_and(|area| room.outline.within(area).area() >= SMALLEST));
        let under = under.max_by(|a, b| a.foot.total_cmp(&b.foot));
        let under = under.and_then(|room| self.storeys.get(room.storey));
        let walled = || self.storeys.iter().filter(|own| own.scope.is_some());
        let highest = walled().filter(|own| is_below(own.foot));
        let highest = highest.max_by(|a, b| a.foot.total_cmp(&b.foot));
        // One storey that nobody named needs no name.
        let is_only = matches!(walled().next(), Some(own) if own.scope == Some(Scope::Level(0)))
            && walled().nth(1).is_none();
        match under.or(highest).filter(|_| !is_only) {
            Some(Storey { name, .. }) => Message::new(
                format!("Attic over {}", name.en),
                format!("Dachraum über {}", name.de),
            ),
            None => Message::new("Attic", "Dachraum"),
        }
    }

    /// Adds an attic that a roof alone closes in: as a room or, if it is too low for that, as a storey that says so.
    fn add_attic(&mut self, hollow: Hollow) {
        let has_walls = |own: &Storey| own.scope.is_some() && is_same(&own.name.en, &hollow.storey);
        let name = if hollow.storey.is_empty() || self.storeys.iter().any(has_walls) {
            self.attic_over(hollow.foot, Some(&hollow.outline))
        } else {
            Message::new(hollow.storey.clone(), hollow.storey.clone())
        };
        let is_low = hollow.height <= HIGH;
        let mut same = self.storeys.iter();
        let same = same.position(|own| {
            own.scope.is_none()
                && own.name == name
                && own.too_low.is_some() == is_low
                && (own.foot - hollow.foot).abs() < AT_FLOOR
        });
        let storey = same.unwrap_or(self.storeys.len());
        if same.is_none() {
            self.storeys.push(Storey {
                name: name.clone(),
                scope: None,
                foot: hollow.foot,
                gaps: Vec::new(),
                opened: Areas::default(),
                wrong_storey: Vec::new(),
                is_under_roof: false,
                is_short_of_floor: false,
                too_low: is_low.then_some((name, hollow.height)),
            });
        }
        if is_low {
            let own = self.storeys.get_mut(storey);
            if let Some((_, height)) = own.and_then(|own| own.too_low.as_mut()) {
                *height = height.max(hollow.height);
            }
            return;
        }
        let below = self.rooms.iter().filter(|room| {
            room.foot < hollow.foot - AT_FLOOR
                && room.outline.within(&hollow.outline).area() >= SMALLEST
        });
        self.rooms.push(Room {
            number: 0,
            storey,
            name: String::new(),
            foot: hollow.foot,
            walls: below.flat_map(|room| room.walls.iter().copied()).collect(),
            is_under_roof_alone: true,
            given: None,
            bounds: hollow.outline.bounds().unwrap_or_default(),
            outline: hollow.outline,
        });
    }

    /// Puts the storeys in order by their height and numbers the rooms through them.
    fn count(&mut self) {
        if self.storeys.iter().all(|own| own.scope.is_some()) {
            return;
        }
        let mut order: Vec<usize> = (0..self.storeys.len()).collect();
        let foot = |at: &usize| self.storeys.get(*at).map_or(0.0, |own| own.foot);
        order.sort_by(|a, b| foot(a).total_cmp(&foot(b)));
        let place = |storey: usize| order.iter().position(|own| *own == storey);
        for room in &mut self.rooms {
            room.storey = place(room.storey).unwrap_or(room.storey);
        }
        let mut storeys: Vec<Option<Storey>> = std::mem::take(&mut self.storeys)
            .into_iter()
            .map(Some)
            .collect();
        let ordered = order.iter();
        let ordered = ordered.filter_map(|at| storeys.get_mut(*at).and_then(Option::take));
        self.storeys = ordered.collect();
        self.rooms.sort_by_key(|room| room.storey);
        for (room, number) in self.rooms.iter_mut().zip(1..) {
            room.number = number;
        }
    }

    /// Gives the rooms their names. Of several in one room the last one counts, and one in the room more than one in the
    /// wall beside it.
    fn give(&mut self, names: &[RoomName]) {
        let places = names.iter().map(|name| self.place_of(name.place()));
        let places: Vec<Option<(usize, bool)>> = places.collect();
        let mut waiting: BTreeSet<usize> = (0..names.len()).collect();
        for is_inside in [true, false] {
            for (at, (name, place)) in names.iter().zip(&places).enumerate().rev() {
                let place = place.filter(|(_, own)| *own == is_inside);
                if let Some(room) = place.and_then(|(room, _)| self.rooms.get_mut(room))
                    && room.given.is_none()
                {
                    room.name.clone_from(&name.name);
                    room.given = Some(at);
                    waiting.remove(&at);
                }
            }
        }
        let names = names.iter().enumerate();
        let astray = names.filter(|(at, _)| waiting.contains(at));
        self.astray = astray.map(|(at, own)| (at, own.clone())).collect();
    }

    /// The room to which a place belongs, by its place in the list, and whether the place is in it: the one around it
    /// with its floor nearest to that height or, if the place is in a wall, a room beside that.
    pub fn place_of(&self, at: DVec3) -> Option<(usize, bool)> {
        let place = at.truncate();
        let rooms = self.rooms.iter().enumerate();
        let rated = rooms.filter_map(|(index, room)| {
            let away = (room.foot - at.z).abs();
            if away > NEAR_FLOOR || !room.is_near(place, NEAR_NAME) {
                return None;
            }
            let beside = if room.contains(place) {
                0.0
            } else {
                distance(&room.outline, place)
            };
            (beside <= NEAR_NAME).then_some((index, beside, away))
        });
        let best = rated.min_by(|a, b| {
            let first = (a.1 > 0.0).cmp(&(b.1 > 0.0));
            first.then(a.2.total_cmp(&b.2)).then(a.1.total_cmp(&b.1))
        });
        best.map(|(index, beside, _)| (index, beside <= 0.0))
    }

    /// The numbers of the rooms that a place lies in, seen from above.
    pub fn around(&self, at: DVec2) -> Vec<usize> {
        let rooms = self.rooms.iter();
        let rooms = rooms.filter(|room| room.contains(at));
        rooms.map(|room| room.number).collect()
    }

    /// Of rooms that lie over each other the one whose floor is nearest to a height.
    pub fn nearest(&self, at: DVec3) -> Option<usize> {
        let rooms = self.rooms.iter();
        let rooms = rooms.filter(|room| room.contains(at.truncate()));
        let nearest = rooms.min_by(|a, b| {
            let away = |room: &Room| (room.foot - at.z).abs();
            away(a).total_cmp(&away(b))
        });
        nearest.map(|room| room.number)
    }

    pub fn room(&self, number: usize) -> Option<&Room> {
        self.rooms.get(number.checked_sub(1)?)
    }

    /// Why rooms are missing in any storey.
    pub fn why_at(&self, doc: &Doc, at: DVec3, height_limit: Option<f64>) -> Vec<Message> {
        open::why_at(self, doc, at, height_limit)
    }

    /// Why rooms are missing.
    pub fn say_missing(&self) -> impl Iterator<Item = Message> + '_ {
        self.storeys.iter().flat_map(Storey::say)
    }
}

/// Include the border within a thread's width: turning the house must not
/// put an upright centred on an edge or corner outside the opening.
pub(crate) fn in_chimney_opening(hole: &Areas, middle: DVec2) -> bool {
    hole.contains(middle) || distance(hole, middle) <= THREAD
}

/// How far a place lies from the edge of an area.
fn distance(area: &Areas, at: DVec2) -> f64 {
    let rings = area.rings();
    let away = rings.iter().flat_map(|ring| {
        let nexts = ring.iter().cycle().skip(1);
        let sides = ring.iter().zip(nexts);
        sides.map(|(a, b)| at.distance(nearest_on(*a, *b, at)))
    });
    away.fold(f64::MAX, f64::min)
}

/// The lowest foot of the walls around a room, and their numbers.
fn around(outline: &Areas, prints: &[&Footprint]) -> (f64, BTreeSet<WallKey>) {
    let rings = outline.rings();
    let places: Vec<DVec2> = rings
        .iter()
        .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
        .flat_map(|(a, b)| [0.1, 0.5, 0.9].map(|share| a.lerp(*b, share)))
        .collect();
    let is_around = |print: &&Footprint| {
        let mut places = places.iter();
        places.any(|at| {
            let is_near = (print.low - 1.0).cmple(*at).all() && at.cmple(print.high + 1.0).all();
            is_near && print.distance(*at) < TOUCH
        })
    };
    let around: Vec<&Footprint> = prints.iter().copied().filter(is_around).collect();
    let foot = around.iter().map(|print| print.base).reduce(f64::min);
    let lowest = || prints.iter().map(|print| print.base).reduce(f64::min);
    (
        foot.or_else(lowest).unwrap_or_default(),
        around.iter().map(|print| print.key).collect(),
    )
}

/// What takes from the floor of a room, each with the heights between which it stands there.
struct Taken {
    stairs: Vec<(f64, Areas)>,
    openings: Vec<Laid>,
    /// Decks without their openings: only these areas hide openings below them.
    solid: Vec<Laid>,
    /// Loose timbers that stand upright, with their lowest and highest point and their section.
    posts: Vec<([f64; 2], f64, Areas)>,
    panels: Vec<(String, Cover)>,
    chimneys: Vec<Laid>,
}

/// Compare lengths and areas at their respective scales, allowing for roundoff after a turn.
fn exceeds(value: f64, limit: f64) -> bool {
    const RELATIVE_TOLERANCE: f64 = 1e-9;
    value - limit > limit * RELATIVE_TOLERANCE
}

impl Taken {
    fn of(doc: &Doc, plans: &Plans) -> Self {
        let stairs = stairs_of(plans).filter_map(|stair| {
            let output = stair.output().ok()?;
            let steps = treads(&output);
            let outlines = steps.iter().map(|step| step.outline.as_slice());
            (output.measures.rises > FEW_RISES).then(|| (stair.bottom, Areas::of(outlines)))
        });
        let mut chimneys = Vec::new();
        let mut openings = Vec::new();
        let mut solid = Vec::new();
        if floors_of(plans).any(|floor| !floor.openings.is_empty()) {
            for floor in floors_of(plans) {
                let cuts: Vec<_> = floor.openings.iter().map(corners_of).collect();
                let deck = area_of(&floor.corners);
                let closed = if cuts.is_empty() {
                    deck
                } else {
                    deck.without(&all_of(&cuts))
                };
                solid.push(Laid::new(floor, closed));
                for (own, corners) in floor.openings.iter().zip(cuts) {
                    let hole = || Laid::new(floor, area_of(&corners));
                    if own.kind != OpeningKind::Chimney {
                        openings.push(hole());
                    } else if exceeds(own.length * own.width, LARGE) {
                        // Use the given rectangle, not its polygon after rotation and clipping.
                        chimneys.push(hole());
                    }
                }
            }
        }
        let owners = doc.constructions.owners();
        let bought = doc.bought();
        let loose = || {
            doc.model
                .elements()
                .filter(|(id, _)| !owners.contains_key(id) && doc.is_built(*id, &bought))
        };
        let panels = loose().filter_map(|(id, element)| {
            let Kind::Panel { outline, thickness } = &element.kind else {
                return None;
            };
            let frame = &element.frame;
            let normal = frame.z();
            if normal.z.abs() < std::f64::consts::FRAC_1_SQRT_2 {
                return None;
            }
            let z = if normal.z < 0.0 { *thickness } else { 0.0 };
            let project = |ring: &[DVec2]| {
                let points = ring
                    .iter()
                    .map(|p| frame.point_to_world(p.extend(z)).truncate());
                area_of(&points.collect::<Vec<_>>())
            };
            let mut area = project(outline.outer());
            for hole in outline.holes() {
                area = area.without(&project(hole));
            }
            let face = Cover {
                area,
                at: frame.point_to_world(DVec3::Z * z),
                slope: -normal.truncate() / normal.z,
            };
            Some((doc.model.called(id), face))
        });
        let posts = loose().filter_map(|(_, element)| {
            let Kind::Beam { section, .. } = &element.kind else {
                return None;
            };
            let is_upright = element.frame.x().z.abs() > 0.999;
            if !is_upright {
                return None;
            }
            let bounds = element.bounds()?;
            let world = |y: f64, z: f64| {
                let at = DVec3::new(0.0, y, z);
                element.frame.point_to_world(at).truncate()
            };
            let ring: Vec<DVec2> = match section {
                Section::Rect { width, height } => {
                    let corners = [(0.0, 0.0), (*width, 0.0), (*width, *height), (0.0, *height)];
                    corners.map(|(y, z)| world(y, z)).to_vec()
                }
                Section::Round { diameter } => {
                    let half = diameter / 2.0;
                    let around = (0..64).map(|step| {
                        let at = DVec2::from_angle(std::f64::consts::TAU / 64.0 * f64::from(step));
                        world(half + at.x * half, half + at.y * half)
                    });
                    around.collect()
                }
            };
            Some(([bounds.min.z, bounds.max.z], section.area(), area_of(&ring)))
        });
        Self {
            stairs: stairs.collect(),
            openings,
            solid,
            posts: posts.collect(),
            panels: panels.collect(),
            chimneys,
        }
    }

    /// Count a place only once, even under several sheets. Ignore furniture
    /// below 1.50 m and anything above the actual local roof or ceiling.
    fn across(&self, volume: &Volume, bases: &[Cover], bottom: f64) -> Vec<String> {
        let mut covered = Areas::default();
        let mut parts = Vec::new();
        let mut panels = Vec::new();
        for (name, face) in &self.panels {
            let mut inside = Areas::default();
            for lid in &volume.lids {
                let overlap = face.area.within(&lid.area);
                let area = below(
                    &overlap,
                    |p| face.height(p) + EVEN - lid.height(p),
                    face.slope - lid.slope,
                );
                if area.is_empty() {
                    continue;
                }
                for gap in clearances(&Cover { area, ..*face }, bases, bottom) {
                    inside = inside.with(&gap.area.without(&gap.lower_than(HIGH)));
                }
            }
            if inside.area() >= SMALLEST {
                covered = covered.with(&inside);
                panels.push(Cover {
                    area: inside,
                    ..*face
                });
                parts.push(name.clone());
            }
        }
        let half = volume.area / 2.0;
        if panels.is_empty() || covered.area() + area_tolerance(half) < half {
            return Vec::new();
        }
        // Measure from the lowest sheet at each place to the local lid.
        // A thin lining alone must not cost the room its volume.
        let lowest = exposed(&panels, false);
        let gaps = volume
            .lids
            .iter()
            .flat_map(|lid| clearances(lid, &lowest, bottom));
        let lost: f64 = gaps
            .filter_map(|gap| Some(gap.area.area() * gap.height(gap.area.balance_point()?)))
            .sum();
        if !exceeds(lost, volume.under * SMALL_PART) {
            parts.clear();
        }
        parts
    }

    /// A step in the floor can run right across a hole. Only the part under a
    /// higher, closed deck disappears, even when the room has no single floor level.
    fn uncovered(&self, room: &Room, hole: &Laid) -> Areas {
        let mut open = hole.area.within(&room.outline);
        for deck in &self.solid {
            if open.is_empty() {
                break;
            }
            if deck.on_storey(room.foot) && deck.top > hole.top + EVEN {
                open = open.without(&deck.area);
            }
        }
        open
    }

    /// Stairs and openings: they take from the floor, but not from the space over it.
    fn of_floor(&self, room: &Room, bottom: f64) -> Areas {
        let stairs = self
            .stairs
            .iter()
            .filter(|(foot, _)| (foot - room.foot).abs().min((foot - bottom).abs()) < AT_FLOOR);
        let taken = stairs.fold(Areas::default(), |all, (_, area)| all.with(area));
        self.openings
            .iter()
            .filter(|hole| hole.on_storey(room.foot))
            .fold(taken, |all, hole| all.with(&self.uncovered(room, hole)))
    }

    /// Columns, piers and chimneys: they take from the floor and from the space. A chimney is the one that was drawn or, where
    /// there is none, the opening that the floor has for it.
    fn posts_in(&self, room: &Room, bottom: f64) -> Areas {
        // A post can start below the room too. The finish is never lower
        // than the wall foot, so this also admits every start near that foot.
        let standing = || {
            self.posts.iter().filter(|([low, high], ..)| {
                !exceeds(*low - bottom, AT_FLOOR) && *high > bottom + HIGH
            })
        };
        let is_drawn = |chimney: &Areas| {
            // As on the ground plan: it need not stand in the middle.
            standing().any(|(_, size, area)| {
                let middle = area.bounds().map(|(low, high)| low.midpoint(high));
                *size > chimney.area() * FILLED
                    && middle.is_some_and(|at| in_chimney_opening(chimney, at))
            })
        };
        let chimneys = self
            .chimneys
            .iter()
            .filter(|hole| hole.on_storey(room.foot) && !is_drawn(&hole.area));
        let large = standing().filter(|(_, size, _)| exceeds(*size, LARGE));
        let taken = large.fold(Areas::default(), |all, (_, _, area)| all.with(area));
        chimneys.fold(taken, |all, hole| all.with(&self.uncovered(room, hole)))
    }
}

/// Keep lids in world coordinates for the storey above. Only the clearances
/// are sheared, each over its own part of the room.
fn clearances<'a>(
    lid: &'a Cover,
    bases: &'a [Cover],
    bottom: f64,
) -> impl Iterator<Item = Cover> + 'a {
    let level = bases.is_empty().then(|| Cover {
        area: lid.area.clone(),
        at: lid.at - DVec3::Z * bottom,
        slope: lid.slope,
    });
    level
        .into_iter()
        .chain(bases.iter().filter_map(move |base| {
            let area = lid.area.within(&base.area);
            (!area.is_empty()).then(|| Cover {
                area,
                at: lid.at - DVec3::Z * base.height(lid.at.truncate()),
                slope: lid.slope - base.slope,
            })
        }))
}

/// A low edge still belongs to the roof if it rises high enough elsewhere.
fn above(covers: &[Cover], part: &Areas, bases: &[Cover], bottom: f64, least: f64) -> Vec<Cover> {
    let mut above = Vec::new();
    for cover in covers {
        let lid = Cover {
            area: cover.area.within(part),
            ..*cover
        };
        if clearances(&lid, bases, bottom).any(|own| {
            own.area
                .rings()
                .iter()
                .flatten()
                .any(|at| own.height(*at) > least)
        }) {
            above.push(lid);
        }
    }
    above
}

/// Each ceiling only where it is lowest, each floor only where it is highest.
fn exposed(faces: &[Cover], highest: bool) -> Vec<Cover> {
    let mut visible: Vec<Cover> = Vec::new();
    for (at, cover) in faces.iter().enumerate() {
        let mut area = cover.area.clone();
        for (_, other) in faces.iter().enumerate().filter(|(other, _)| *other != at) {
            let shared = area.within(&other.area);
            if shared.is_empty() {
                continue;
            }
            let (a, b) = if highest {
                (cover, other)
            } else {
                (other, cover)
            };
            let differs = |place: DVec2| a.height(place) - b.height(place);
            area = area.without(&below(&shared, differs, a.slope - b.slope));
        }
        // Where two are equally high the first one is meant.
        for taken in &visible {
            area = area.without(&taken.area);
        }
        visible.push(Cover {
            area,
            at: cover.at,
            slope: cover.slope,
        });
    }
    visible
}

/// The space over a part of the plan at this height, up to these covers, which do not lie over each other.
fn volume(space: &Areas, bottom: f64, bases: &[Cover], lowest: Vec<Cover>) -> Volume {
    let (mut under, mut covered) = (0.0, 0.0);
    for cover in lowest.iter().flat_map(|lid| clearances(lid, bases, bottom)) {
        covered += cover.area.area();
        // Where it goes down below the floor there is no space.
        let higher = cover.area.without(&cover.lower_than(0.0));
        // Under a plane the space is the area times the height where the area balances.
        if let Some(middle) = higher.balance_point() {
            under += higher.area() * cover.height(middle).max(0.0);
        }
    }
    let area = space.area();
    let open = (area - covered).max(0.0);
    let uncovered = if open > NO_AREA {
        lowest
            .iter()
            .fold(space.clone(), |left, lid| left.without(&lid.area))
    } else {
        Areas::default()
    };
    let open_at = uncovered
        .pieces()
        .max_by(|a, b| a.area().total_cmp(&b.area()))
        .and_then(|piece| piece.middle())
        .map(|(at, _)| at);
    Volume {
        under,
        area,
        open,
        uncovered,
        open_at,
        is_open: covered <= 0.0,
        lids: lowest,
        panels: Vec::new(),
    }
}

fn height_here(bases: &[Cover], at: DVec2) -> Option<f64> {
    bases
        .iter()
        .filter(|base| base.area.contains(at))
        .map(|base| base.height(at))
        .reduce(f64::max)
}

/// Level rooms keep their rule for platforms. With a slope, the storey
/// datum may be at a corner well outside the walls: clip before measuring.
fn lower_faces(plans: &Plans, room: &Room) -> (Vec<Cover>, bool) {
    if !floors_of(plans).any(|floor| floor.slope.is_some()) {
        return (Vec::new(), false);
    }
    let mut tops = Vec::new();
    for floor in floors_of(plans) {
        let area = room.outline.within(&area_of(&floor.corners));
        let corners = area.rings();
        let heights = |face| {
            corners
                .iter()
                .flatten()
                .map(move |at| floor.height_at(face, *at))
        };
        let low = heights(Surface::Ceiling).fold(f64::MAX, f64::min);
        let high = heights(Surface::Top).fold(f64::MIN, f64::max);
        if !floor_in_room(low, high, room.foot) {
            continue;
        }
        let at = floor.low_corner();
        tops.push(Cover {
            area,
            at: at.extend(floor.height_at(Surface::Top, at)),
            slope: floor.rise(),
        });
    }
    if tops.iter().all(|top| top.slope == DVec2::ZERO) {
        return (Vec::new(), false);
    }
    let mut bases = exposed(&tops, true);
    bases.retain(|base| !base.area.is_empty());
    let left = bases
        .iter()
        .fold(room.outline.clone(), |area, base| area.without(&base.area));
    let mut partial = false;
    for area in left.pieces() {
        let Some((at, radius)) = area.middle() else {
            continue;
        };
        // A roof-only attic borrows the walls downstairs for naming, never
        // for its height. Continue its deck across the strips it retains.
        if (room.is_under_roof_alone || 2.0 * radius <= DECK_JOINT + TOUCH)
            && let Some(base) = tops
                .iter()
                .min_by(|a, b| distance(&a.area, at).total_cmp(&distance(&b.area, at)))
        {
            bases.push(Cover { area, ..*base });
            continue;
        }
        // Else use the foot of the nearest enclosing wall at this place.
        partial = true;
        let wall = crate::walls::walls_of(plans)
            .filter(|wall| room.walls.contains(&WallKey::Wall(wall.id.0)))
            .min_by(|a, b| {
                let gap = |w: &frato_wall::Wall| nearest_on(w.start, w.end, at).distance(at);
                gap(a).total_cmp(&gap(b))
            });
        let height = |p| wall.map_or(room.foot, |w| frato_wall::foot_at(w, p));
        let z = height(at);
        bases.push(Cover {
            area,
            at: at.extend(z),
            slope: DVec2::new(height(at + DVec2::X) - z, height(at + DVec2::Y) - z),
        });
    }
    (bases, partial)
}

/// A survey can use a single reference plane only.
pub(crate) fn lower_plane(
    plans: &Plans,
    space: &Areas,
    bottom: f64,
) -> Option<crate::floor_plan::Slope> {
    floors_of(plans).find_map(|own| {
        let slope = own.slope?;
        // A floor ending at the inside face covers the room, not its studs.
        // Such walls can still stand level at the high end of a falling floor.
        let at = own.corners.iter().copied().min_by(|a, b| {
            let gap = |p| (own.height_at(Surface::Top, p) - bottom).abs();
            gap(*a).total_cmp(&gap(*b))
        })?;
        ((own.height_at(Surface::Top, at) - bottom).abs() <= EVEN
            && space.without(&area_of(&own.corners)).area() < SMALLEST)
            .then_some(crate::floor_plan::Slope { at, ..slope })
    })
}

/// The footprint of a whole deck or one of its openings, with the levels of that deck.
struct Laid {
    under: f64,
    top: f64,
    area: Areas,
}

impl Laid {
    fn new(floor: &FloorPlan, area: Areas) -> Self {
        Self {
            under: floor.lowest(Surface::Ceiling),
            top: floor.lowest(Surface::Top),
            area,
        }
    }

    fn all(plans: &Plans) -> Vec<Self> {
        floors_of(plans)
            .map(|floor| Self::new(floor, area_of(&floor.corners)))
            .collect()
    }

    fn on_storey(&self, foot: f64) -> bool {
        floor_in_room(self.under, self.top, foot)
    }
}

/// A thick build-up can finish higher than the limit for its underside.
pub(crate) fn floor_in_room(under: f64, top: f64, foot: f64) -> bool {
    under <= foot + OVERHEAD && top > foot - AT_FLOOR
}

/// The highest floor or platform at a particular place on this storey.
fn floor_at(floors: &[Laid], foot: f64, at: DVec2) -> Option<f64> {
    floors
        .iter()
        .filter(|floor| floor.on_storey(foot) && floor.area.contains(at))
        .map(|floor| floor.top)
        .reduce(f64::max)
}

/// The height a room is measured from, and whether floors lie higher in it that do not settle it.
fn bottom_of(room: &Room, floors: &[Laid]) -> (f64, bool) {
    let space = &room.outline;
    // What lies higher is above the room, as in `above`.
    let is_in = |floor: &&Laid| floor.on_storey(room.foot) && floor.top > room.foot + EVEN;
    let floors = floors.iter().filter(is_in);
    let floors: Vec<(f64, Areas)> = floors
        .map(|floor| (floor.top, floor.area.within(space)))
        .filter(|(_, area)| area.area() >= SMALLEST)
        .collect();
    let Some(top) = floors.iter().map(|(top, _)| *top).reduce(f64::max) else {
        return (room.foot, false);
    };
    // One lies on the other: the upper one is the floor if it covers the room.
    let highest = floors.iter().filter(|(own, _)| top - own <= EVEN);
    let covered = highest.fold(Areas::default(), |all, (_, area)| all.with(area));
    if space.without(&covered).area() < SMALLEST {
        (top, false)
    } else {
        (room.foot, true)
    }
}

/// Works out how high a room is where, over its `floor` and over all of its `space`.
fn measure(
    (bottom, has_platform, foot_note): (f64, bool, FootNote),
    floor: Areas,
    space: &Areas,
    covers: &[Cover],
    dormers: &[Cover],
    bases: &[Cover],
) -> Measured {
    // The walls of a dormer fill it above the roof they stand on. They come last, with how many lie before them.
    let over = |part: &Areas| {
        let mut all = above(covers, part, bases, bottom, OVERHEAD);
        let count = all.len();
        all.extend(above(dormers, part, bases, bottom, 0.0));
        (exposed(&all, false), count)
    };
    let (lowest, count) = over(&floor);
    let volume = if floor == *space {
        volume(space, bottom, bases, lowest.clone())
    } else {
        volume(space, bottom, bases, over(space).0)
    };
    let mut low = [Areas::default(), Areas::default()];
    let mut clear: Option<[f64; 2]> = None;
    // Nobody stands in a wall: it is no place for the least or the greatest height.
    for (index, lid) in lowest.iter().enumerate() {
        for cover in clearances(lid, bases, bottom) {
            if index < count {
                for place in cover.area.rings().iter().flatten() {
                    let height = cover.height(*place).max(0.0);
                    let [least, most] = clear.unwrap_or([height, height]);
                    clear = Some([least.min(height), most.max(height)]);
                }
            }
            for (low, least) in low.iter_mut().zip(HEIGHTS) {
                *low = low.with(&cover.lower_than(least));
            }
        }
    }
    Measured {
        floor,
        clear,
        low,
        volume,
        bottom,
        middle_height: bottom,
        has_platform,
        foot_note,
    }
}

impl Measured {
    /// The lines at which the clear height passes one of [`HEIGHTS`], without those along the walls and around what
    /// stands in the room. Where parts of it that lie under different roofs touch, nothing is passed.
    pub fn height_lines(&self, which: usize) -> Vec<(DVec2, DVec2)> {
        let Some(low) = self.low.get(which) else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        for ring in low.rings() {
            let nexts = ring.iter().cycle().skip(1);
            let sides = ring.iter().zip(nexts);
            let inner = sides.filter(|(a, b)| {
                let middle = a.midpoint(**b);
                // The inside is on the left.
                let beside = middle - (**b - **a).normalize_or_zero().perp() * BESIDE;
                a.distance(**b) >= SHORT
                    && distance(&self.floor, middle) > 1.0
                    && !low.contains(beside)
            });
            lines.extend(inner.map(|(a, b)| (*a, *b)));
        }
        lines
    }
}

#[cfg(all(test, feature = "kernel"))]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use crate::{KernelGeometry, Session};
    use frato_command::CommandHost;
    use serde_json::{Value, json};
    use std::sync::Arc;

    const INSIDE: [[i32; 3]; 4] = [[0, 0, 0], [8000, 0, 0], [8000, 6000, 0], [0, 6000, 0]];

    fn run(s: &mut Session, id: &str, args: Value) -> Value {
        s.execute(id, &args).unwrap().value
    }

    fn check_turned(s: &mut Session, check: impl Fn(&mut Session)) {
        check(s);
        let ids: Vec<_> = s.elements().into_iter().map(|element| element.id).collect();
        run(
            s,
            "modify.rotate",
            json!({"elements": ids, "centre": [0,0,0], "about":"z", "angle":23_f64.to_radians()}),
        );
        check(s);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("decks.frato");
        run(s, "file.save", json!({"path":path}));
        run(s, "file.open", json!({"path":path, "discard":true}));
        check(s);
    }

    #[test]
    fn adjoining_decks_bound_only_the_air_over_their_outline() {
        // Seam x=2.5+y/2 m. The left 24 m² have first moment 81 m³
        // (integral of y(2.5+y/2)), so 4% costs 3.24 m³. Up to y=2.5
        // they cover 7.8125 m². Two rising halves cost 48 × .12 m³.
        // Overhead the left rises from 1.9 to 2.14 instead: 24 × 4
        // + 3.24. A 4 mm gap there leaves .024 × 2.1 m³ open.
        for (above, both, gap, volume, full, clear) in [
            (false, true, 0, 95.04, 20.0, [1860., 2100.]),
            (false, true, 4, 95.04, 20.0, [1860., 2100.]),
            (false, false, 0, 97.56, 31.81, [1860., 2100.]),
            (true, false, 0, 99.24, 40.19, [1900., 2140.]),
            (true, false, 4, 99.19, 40.19, [1900., 2140.]),
        ] {
            let mut s = Session::with_workers(Arc::new(KernelGeometry), 1);
            walls(&mut s, 2600);
            let left = [[0, 0, 0], [2500, 0, 0], [5500, 6000, 0], [0, 6000, 0]];
            let right = [
                [2500 + gap, 0, 0],
                [8000, 0, 0],
                [8000, 6000, 0],
                [5500 + gap, 6000, 0],
            ];
            for (outline, rises) in [(left, true), (right, both)] {
                let heights = match (above, rises) {
                    (false, true) => "0;0;240;240",
                    (false, false) => "0",
                    (true, true) => "1900;1900;2140;2140",
                    (true, false) => "2100",
                };
                let face = if above { "bottom" } else { "top" };
                deck(&mut s, outline, heights, face);
            }
            if !above {
                run(
                    &mut s,
                    "floor.create",
                    json!({"outline":INSIDE,"height":2100,"above":"none"}),
                );
            }
            check_turned(&mut s, |s| {
                let result = run(s, "room.name", json!({}));
                let room = &result["rooms"][0];
                assert_eq!(room["volume"], volume, "{above} {both} {gap}: {room}");
                assert_eq!(room["clear_height"], json!(clear));
                assert_eq!(room["area_from_2_m"], full);
            });
        }
    }

    const OUTSIDE: [[i32; 3]; 4] = [
        [-240, -240, 0],
        [8240, -240, 0],
        [8240, 6240, 0],
        [-240, 6240, 0],
    ];

    fn deck(s: &mut Session, outline: [[i32; 3]; 4], heights: &str, face: &str) {
        run(
            s,
            "floor.create",
            json!({"outline":outline,"heights":heights,"measure":face,
            "above":"none","along":[0,1,0],"spacing":500,"lift_above":false}),
        );
    }

    fn walls(s: &mut Session, height: i32) {
        for (a, b) in INSIDE.iter().zip(INSIDE.iter().cycle().skip(1)) {
            run(
                s,
                "wall.create",
                json!({"start":a,"end":b,"height":height,"layers":"solid 240 Concrete","storey":"EG"}),
            );
        }
    }

    #[test]
    fn a_platform_inside_a_room_loses_no_heat_to_the_ground() {
        // Walls A=29.92 × 2.99, decks B=8.48 × 6.48. H_T =
        // A/.29 + B(.6/.17 + 1/.14) + .1(A+2B) = 914.87 W/K.
        // The extra 9 m² have heated air on both sides, whichever deck slopes.
        let platform = [
            [2000, 1000, 0],
            [5000, 1000, 0],
            [5000, 4000, 0],
            [2000, 4000, 0],
        ];
        for (base, step, volume) in [
            ("12.8;12.8;207.2;207.2", "400", 135.975),
            ("50", "380;380;470;470", 138.225),
        ] {
            let mut s = Session::with_workers(Arc::new(KernelGeometry), 1);
            deck(&mut s, OUTSIDE, base, "top");
            walls(&mut s, 2990);
            deck(&mut s, platform, step, "top");
            deck(&mut s, OUTSIDE, "3000", "bottom");
            check_turned(&mut s, |s| {
                let energy = run(s, "list.energy", json!({}));
                let loss = energy["states"][0]["h_t"].as_f64().unwrap();
                assert!((loss - 914.87).abs() < 0.005, "{base}: {loss}");
                // 48 × 2.89 - 9 × (.4 - .095); 48 × 2.95 - 9 × (.425 - .05).
                // Both are exactly halfway between two printed hundredths.
                let rooms = run(s, "room.name", json!({}));
                let air = rooms["rooms"][0]["volume"].as_f64().unwrap();
                assert!((air - volume).abs() < 0.005001, "{base}: {air}");
            });
        }
    }

    #[test]
    fn a_joint_continues_the_deck_without_borrowing_walls_downstairs() {
        // 45 degree hip: at the room edge 3150+240-40 sqrt(2)=3333.43.
        // Mean floor 2780. Volume 48 × .55343 + 6²(3 × 8 - 6)/12.
        // The ridge starts at x=3000, 6333.43 - 2760 = 3573.43.
        for gap in [300, 400] {
            let mut s = Session::with_workers(Arc::new(KernelGeometry), 1);
            deck(&mut s, OUTSIDE, "0", "top");
            walls(&mut s, 3000);
            run(
                &mut s,
                "roof.create",
                json!({"outline":OUTSIDE,"height":3150,"pitch":std::f64::consts::FRAC_PI_4,
                "shape":"hip","spacing":700}),
            );
            for (a, b) in [(0, 4000 - gap / 2), (4000 + gap / 2, 8000)] {
                let outline = [[a, 0, 0], [b, 0, 0], [b, 6000, 0], [a, 6000, 0]];
                let (lo, hi) = (2700.0 + 0.02 * f64::from(a), 2700.0 + 0.02 * f64::from(b));
                deck(&mut s, outline, &format!("{lo};{hi};{hi};{lo}"), "top");
            }
            check_turned(&mut s, |s| {
                let rooms = run(s, "room.name", json!({}));
                let attic = &rooms["rooms"][1];
                assert_eq!(attic["volume"], 80.56, "{gap}: {attic}");
                assert_eq!(attic["clear_height"][1], 3573.4);
                assert!((attic["middle"][2].as_f64().unwrap() - 2780.0).abs() < 0.01);
            });
        }
    }

    #[test]
    fn only_a_wider_joint_reaches_the_foot_of_the_wall() {
        // 48 × (2.3 - .16) = 102.72 m³. At 21 mm the gap adds
        // .021 × 6 × .16 m³, and the wall foot is 100 below the low edge.
        for (gap, volume, high, middle) in [
            (8, 102.72, 2200., 160.),
            (20, 102.72, 2200., 160.),
            (21, 102.74, 2300., 0.),
        ] {
            let mut s = Session::with_workers(Arc::new(KernelGeometry), 1);
            walls(&mut s, 3200);
            for (a, b) in [(-240, 4000 - gap / 2), (4000 + (gap + 1) / 2, 8240)] {
                let outline = [[a, -240, 0], [b, -240, 0], [b, 6240, 0], [a, 6240, 0]];
                deck(&mut s, outline, "95.2;95.2;224.8;224.8", "top");
            }
            deck(&mut s, OUTSIDE, "2300", "bottom");
            check_turned(&mut s, |s| {
                let said = s.execute("room.name", &json!({})).unwrap();
                let room = &said.value["rooms"][0];
                assert_eq!(room["volume"], volume, "{gap}: {room}");
                assert_eq!(room["clear_height"][1], high);
                assert!((room["middle"][2].as_f64().unwrap() - middle).abs() < 0.01);
                assert_eq!(
                    said.notes
                        .iter()
                        .any(|note| note.en.contains("foot of the wall")),
                    gap > 20
                );
            });
        }
    }

    #[test]
    fn envelope_measures_the_outside_foot_and_keeps_floor_area_in_plan() {
        // 4%: the joist top is 240 sqrt(1+.04²) above the readings.
        // At y=-240 and 6240 this gives -9.408 and 249.792.
        // 3%: the top is given directly as 20+.03y, so the outside
        // areas are 8.48 × 2.9872 and 8.48 × 2.7928 either way round.
        let mut clockwise = OUTSIDE;
        clockwise.reverse();
        for (outline, side, heights, face, z, rise, first, third) in [
            (
                INSIDE,
                "right",
                "-249.6;-249.6;9.6;9.6",
                "bottom",
                0.191923,
                0.04,
                25.52,
                23.32,
            ),
            (
                INSIDE,
                "right",
                "9.6;9.6;-249.6;-249.6",
                "bottom",
                240.191923,
                -0.04,
                23.32,
                25.52,
            ),
            (
                clockwise,
                "right",
                "12.8;12.8;207.2;207.2",
                "top",
                20.,
                0.03,
                23.68,
                25.33,
            ),
            (
                OUTSIDE,
                "left",
                "12.8;12.8;207.2;207.2",
                "top",
                20.,
                0.03,
                25.33,
                23.68,
            ),
        ] {
            let mut s = Session::with_workers(Arc::new(KernelGeometry), 1);
            run(&mut s, "project.data", json!({"north":"0"}));
            deck(&mut s, OUTSIDE, heights, face);
            for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
                let height = 3000.0 - z - rise * f64::from(a[1]);
                run(
                    &mut s,
                    "wall.create",
                    json!({"start":a,"end":b,"height":height,
                    "layers":"solid 240 Concrete","storey":"EG","on_floor":1,"side":side}),
                );
            }
            deck(&mut s, OUTSIDE, "3000", "bottom");
            check_turned(&mut s, |s| {
                let envelope = run(s, "list.envelope", json!({}));
                let parts = envelope["parts"].as_array().unwrap();
                let row = |name: &str| parts.iter().find(|row| row["part"] == name).unwrap();
                assert_eq!(row("wall 1")["net_m2"], first);
                assert_eq!(row("wall 3")["net_m2"], third);
                assert_eq!(row("floor 1")["pitch"], 2.0);
                assert!(row("floor 1")["compass"].is_null());
                assert_eq!(row("floor 1")["gross_m2"], 54.95);
            });
        }
    }
}
