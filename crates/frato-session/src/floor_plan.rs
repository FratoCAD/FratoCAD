//! A joist floor as a construction: its outline, openings and rules. What `frato-floor` works out from
//! them becomes elements and joints with the words a carpenter uses. See `recipe.rs`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number, plural};
use frato_floor::{
    Battens, Connection, Division, Floor, FloorError, FloorOutput, Girder, GridStart, JoistRules,
    Lap, LayerPlace, Member, Note, Opening, Role, SheetRules, Spacing, Support,
};
use frato_geom::{DVec2, DVec3};
use frato_timber::{
    Dovetail, Element, ElementId, End, Face, Hanger, JointParams, PlaneCut, Section, Splice,
    SpliceKind, Tenon, TenonDirection, TenonShape,
};
use frato_wall::Layer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::element_numbers::ElementNumbers;
use crate::elements::{BuiltElement, Densities, TO_DIVIDE_WITH};
use crate::floor_elements::joint_in;
use crate::floor_girders::{with_edge_and_wall, with_the_edge};
use crate::hang::{HandLift, is_sound};
use crate::onward::Line;
use crate::recipe::{Built, BuiltJoint, BuiltPart, Motion, Numbers, renumber};
use crate::rectangle;
use crate::roof_plan::{anticlockwise, capital, is_word, same_sides};
use crate::specs::t;
use crate::u_value::as_said;
use crate::wall_layers;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Slope {
    pub at: DVec2,
    pub by: DVec2,
}

#[derive(Clone, Copy)]
pub(crate) enum Surface {
    Bottom,
    Joists,
    Top,
    Ceiling,
}

/// The values of one floor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FloorPlan {
    pub number: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    /// Of the names that parts get. They are data of the drawing, not of the window.
    #[serde(default)]
    pub language: Language,
    /// Of the edge of the joists, anticlockwise, beginning with the side of the lowest number. Side `k`
    /// runs from corner `k` to the next one.
    pub corners: Vec<DVec2>,
    /// The numbers of the sides.
    pub sides: Vec<u32>,
    /// The number for the next new side; none is used twice.
    pub next_side: u32,
    /// The direction of the joists.
    pub along: DVec2,
    pub level: Level,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slope: Option<Slope>,
    /// Where on a wall the joists end, when the outline is taken from walls.
    #[serde(default)]
    pub edge: Edge,
    /// They lie with the joists or square to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openings: Vec<Opening>,
    /// The walls it lies on and those that stand on it, with their numbers. See `floor_walls.rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walls: Vec<Support>,
    /// What else carries it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub girders: Vec<FloorGirder>,
    /// The height at which their posts stand: that of the walls that carry the floor.
    #[serde(default)]
    pub foot: f64,
    #[serde(default)]
    pub rules: JoistRules,
    #[serde(default)]
    pub joint: Hold,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trimmer_joint: Option<OpeningJoint>,
    /// From the joists upwards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub above: Vec<Layer>,
    /// From the joists downwards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub below: Vec<Layer>,
    /// Between the joists, from their underside upwards. It makes no parts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub between: Vec<Layer>,
    #[serde(default)]
    pub sheets: SheetRules,
    #[serde(default)]
    pub battens: Battens,
    /// Into elements.
    #[serde(default, skip_serializing_if = "is_in_one_piece")]
    pub division: Division,
    /// Where slings go by hand.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lifts: Vec<HandLift>,
    /// Of the timbers.
    pub material: String,
    /// What the drawing says of the weight of its materials.
    #[serde(default, skip_serializing_if = "Densities::is_empty")]
    pub densities: Densities,
    /// Typed for energy advice, W/(m²K); goes before what the layers give.
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub u_value: Option<f64>,
    /// Typed for energy advice, kg/m².
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub mass: Option<f64>,
    /// Ground against the free underside, only when typed.
    #[serde(
        default,
        deserialize_with = "frato_geom::or_unfit",
        skip_serializing_if = "Option::is_none"
    )]
    pub neighbour: Option<frato_wall::Neighbour>,
}

fn is_in_one_piece(division: &Division) -> bool {
    *division == Division::default()
}

/// A beam that carries the joists, with its posts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct FloorGirder {
    pub beam: Girder,
    /// Empty if it is that of the joists.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub material: String,
    /// What its ends belong to, `from` first. Absent in older drawings: then it is told from where they lie.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<[GirderEnd; 2]>,
}

/// What an end of a girder belongs to since somebody drew it or changed it by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GirderEnd {
    /// The edge of the floor, or the wall under it.
    Edge,
    /// The face of a wall further inside.
    Wall,
    /// Its place inside the floor.
    Inside,
}

/// The height of the joists, by what it was given.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Level {
    /// Their underside.
    Bottom(f64),
    /// Their upper side.
    Top(f64),
}

impl Level {
    pub fn raised(self, by: f64) -> Self {
        match self {
            Self::Bottom(z) => Self::Bottom(z + by),
            Self::Top(z) => Self::Top(z + by),
        }
    }
}

/// What holds a shortened joist at a header, and a header at a trimmer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Hold {
    /// The timbers end blunt, in hangers of sheet steel.
    #[default]
    Hanger,
    Tenon,
    Dovetail,
    /// Nobody said.
    Butt,
}

/// Separate from Hold: screws cannot be chosen for a flush girder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum OpeningJoint {
    None,
    Tenon,
    Dovetail,
    Screws,
    Hanger,
}

/// Where on a wall the joists end.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Edge {
    /// At the outer face of the studs.
    #[default]
    Outside,
    /// At the inner face of the studs: the joists lie between the walls.
    Inside,
    /// So far on the studs, seen from their inner face.
    Rest(f64),
}

/// The direction of joists, turned so that they are counted from left to right, or from the front to
/// the back.
pub(crate) fn counted_from_the_left(along: DVec2) -> DVec2 {
    let along = along.normalize_or(DVec2::Y);
    let is_right = along.y > 1e-9 || (along.y > -1e-9 && along.x < 0.0);
    if is_right { along } else { -along }
}

/// The way over the floor that is shorter: along the longest side or square to it.
pub(crate) fn shorter_way(corners: &[DVec2]) -> DVec2 {
    let nexts = corners.iter().cycle().skip(1);
    let sides = corners.iter().zip(nexts).map(|(from, to)| *to - *from);
    // Of sides that are equally long the first counts.
    let longest = sides.fold(DVec2::ZERO, |longest, side| {
        let is_longer = side.length() > longest.length() + 0.01;
        if is_longer { side } else { longest }
    });
    let longest = longest.normalize_or(DVec2::X);
    let extent = |way: DVec2| {
        let places = corners.iter().map(|corner| corner.dot(way));
        let ends = places.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        ends.1 - ends.0
    };
    let along = if extent(longest) < extent(longest.perp()) - 0.01 {
        longest
    } else {
        longest.perp()
    };
    counted_from_the_left(along)
}

/// The number behind a letter in a step of a key, such as `g1`.
fn numbered(step: Option<&str>, letter: char) -> Option<u32> {
    step?.strip_prefix(letter)?.parse().ok()
}

/// Sides by number and length that have no timber along them.
fn narrow_sides(sides: &[(u32, f64)]) -> Message {
    let text = |language: Language| {
        let sides = sides.iter().map(|(side, length)| {
            let long = t("long", "lang").get(language);
            format!("{side} ({} mm {long})", number(*length, 0, language))
        });
        sides.collect::<Vec<_>>().join(", ")
    };
    Message::new(
        format!(
            "The floor is too narrow for an edge joist along {} {}. Only noggings lie there, where they fit.",
            plural(sides.len(), "side", "sides"),
            text(Language::English),
        ),
        format!(
            "Für einen Randbalken ist die Decke an Seite {} zu schmal. Dort liegen nur Füllhölzer, wo sie Platz haben.",
            text(Language::German),
        ),
    )
}

/// Joists by the place of their middle, with what of them lies on their wall: those with the same are named together.
fn short_bearings(short: &[(f64, f64)]) -> Message {
    let mut groups: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    for (at, on) in short {
        groups.entry(on.round() as i64).or_default().push(*at);
    }
    let text = |language: Language| {
        let place = |at: &f64| number(*at, 0, language);
        let groups = groups.iter().map(|(on, places)| {
            let named = match places.as_slice() {
                [first, .., last] if places.len() > 4 => {
                    let to = t("to", "bis").get(language);
                    let (first, last) = (place(first), place(last));
                    format!("{first} {to} {last} ({})", places.len())
                }
                few => few.iter().map(place).collect::<Vec<_>>().join("; "),
            };
            format!("{on} mm {} {named}", t("at", "bei").get(language))
        });
        groups.collect::<Vec<_>>().join(", ")
    };
    let count = short.len();
    Message::new(
        format!(
            "{count} {} less than 40 mm on the wall and {} a hanger: {}. The places are those of the middles, measured from the first edge.",
            plural(count, "joist lies", "joists lie"),
            plural(count, "needs", "each need"),
            text(Language::English),
        ),
        format!(
            "{count} Balken {} weniger als 40 mm auf der Wand auf und {} einen Balkenschuh: {}. Gemessen ist von der ersten Kante bis Balkenmitte.",
            plural(count, "liegt", "liegen"),
            plural(count, "braucht", "brauchen je"),
            text(Language::German),
        ),
    )
}

/// Joists by the place of their middle whose pieces meet blunt although they are to be joined.
fn stay_blunt(places: &[f64]) -> Message {
    const MOST: usize = 6;
    let text = |language: Language| {
        let named = places.iter().take(MOST);
        let mut named: Vec<String> = named.map(|at| number(*at, 0, language)).collect();
        if places.len() > MOST {
            named.push("…".to_owned());
        }
        named.join("; ")
    };
    let count = places.len();
    Message::new(
        format!(
            "The pieces of {count} {} meet blunt over a wall, as they lie on another wall, the wall runs askew, a header ends there or there is no room beside them: {}. The places are those of the middles, measured from the first edge. Join them with straps or cleats.",
            plural(count, "joist", "joists"),
            text(Language::English),
        ),
        format!(
            "Bei {count} Balken stoßen die Stücke über einer Wand stumpf, weil sie auf einer anderen Wand liegen, die Wand schräg läuft, dort ein Wechsel anschließt oder daneben kein Platz ist: {}. Gemessen ist von der ersten Kante bis Balkenmitte. Mit Laschen verbinden.",
            text(Language::German),
        ),
    )
}

/// Joists by the place of their middle that have only a part of what should carry them behind their end.
fn half_behind(places: &BTreeSet<i64>, is_hanger: bool) -> Message {
    const MOST: usize = 6;
    let text = |language: Language| {
        let named = places.iter().take(MOST);
        let mut named: Vec<String> = named.map(|at| number(*at as f64, 0, language)).collect();
        if places.len() > MOST {
            named.push("…".to_owned());
        }
        named.join("; ")
    };
    let (en, de) = if is_hanger {
        (
            " They get no joist hanger there, only a remark.",
            " Dort gibt es keinen Balkenschuh, nur eine Bemerkung am Holz.",
        )
    } else {
        ("", "")
    };
    Message::new(
        format!(
            "The girder ends behind {} at {}, or two pieces of it meet there, so not the whole width is carried.{en} The places are those of the middles, measured from the first edge. Move the joists, or give the girder other posts.",
            plural(places.len(), "the joist", "the joists"),
            text(Language::English),
        ),
        format!(
            "Der Unterzug endet hinter {} bei {}, oder zwei Stücke von ihm stoßen dort, also trägt er nicht die ganze Breite.{de} Gemessen ist von der ersten Kante bis Balkenmitte. Balken versetzen oder dem Unterzug andere Stützen geben.",
            plural(places.len(), "dem Balken", "den Balken"),
            text(Language::German),
        ),
    )
}

pub(crate) fn refusal(error: &FloorError) -> Message {
    Message::new(error.to_string(), error.german())
}

fn is_opening(output: &FloorOutput, hung: &Connection) -> bool {
    [hung.guest, hung.host].into_iter().any(|i| {
        output
            .members
            .get(i)
            .is_some_and(|m| m.role == Role::Header)
    })
}

fn place_of(hung: &Connection) -> (End, Face) {
    let guest_end = match hung.guest_end {
        frato_floor::End::Start => End::Start,
        frato_floor::End::End => End::End,
    };
    let host_face = match hung.host_face {
        frato_floor::Face::YMin => Face::YMin,
        frato_floor::Face::YMax => Face::YMax,
    };
    (guest_end, host_face)
}

/// What a flange that is turned out takes beside the timber, with a little air.
const BESIDE: f64 = 42.0;

/// With so much of its end on a wall a timber needs no hanger.
const ENOUGH_ON_WALL: f64 = 40.0;
/// The bottom of a hanger reaches so far under the timber, and so far beside it.
const BOTTOM: [f64; 2] = [80.0, 2.0];
/// No hanger of a floor is less deep than this: 40 beside the timber, less the sheet of the next hanger.
const LEAST_DEPTH: f64 = 38.0;

/// How the end of a timber that meets another one lies on the walls below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OnWall {
    /// With its whole width: it does not hang.
    Carried,
    /// A wall is where the bottom of a hanger would be.
    Partly,
    Free,
}

/// Whether two rectangles in plan, corner after corner, have more than an edge in common.
fn meet(a: &[DVec2; 4], b: &[DVec2; 4]) -> bool {
    let sides = |of: &[DVec2; 4]| {
        let [first, second, third, _] = *of;
        [second - first, third - second].map(DVec2::normalize_or_zero)
    };
    let extent = |of: &[DVec2; 4], way: DVec2| {
        let places = of.map(|corner| corner.dot(way)).into_iter();
        places.fold((f64::MAX, f64::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    };
    let mut ways = sides(a).into_iter().chain(sides(b));
    ways.all(|way| {
        let (own, other) = (extent(a, way), extent(b, way));
        own.1.min(other.1) - own.0.max(other.0) > 0.01
    })
}

fn on_wall(guest: &Member, end: End, walls: &[Support]) -> OnWall {
    // The end of the timber in plan: so far into it, and so far beyond its sides.
    let foot = |into: f64, beside: f64| {
        let xs = match end {
            End::Start => [0.0, into],
            End::End => [guest.length, guest.length - into],
        };
        let ys = [-beside, guest.section.width + beside];
        let corners = [
            (xs[0], ys[0]),
            (xs[1], ys[0]),
            (xs[1], ys[1]),
            (xs[0], ys[1]),
        ];
        corners.map(|(x, y)| {
            let at = guest.frame.point_to_world(DVec3::new(x, y, 0.0));
            at.truncate()
        })
    };
    let [reach, sheet] = BOTTOM;
    let (least, bottom) = (foot(ENOUGH_ON_WALL, 0.0), foot(reach, sheet));
    let mut found = OnWall::Free;
    for wall in walls.iter().filter(|wall| !wall.on_top) {
        let along = (wall.to - wall.from).normalize_or_zero();
        let out = along.perp() * (wall.width / 2.0);
        let is_on = |at: &DVec2| {
            let from = *at - wall.from;
            let along_it = from.dot(along);
            along_it > -0.5
                && along_it < wall.from.distance(wall.to) + 0.5
                && from.perp_dot(along).abs() < wall.width / 2.0 + 0.5
        };
        if least.iter().all(is_on) {
            return OnWall::Carried;
        }
        let studs = [
            wall.from - out,
            wall.to - out,
            wall.to + out,
            wall.from + out,
        ];
        if meet(&bottom, &studs) {
            found = OnWall::Partly;
        }
    }
    found
}

/// How deep a hanger can be at this end of a timber until another one lies against its side: not at all for the second one
/// of a double timber, a little for the first tail joist beside a trimmer. That one may have a hanger of its own, whose
/// sheet needs its place too.
fn free_beside(output: &FloorOutput, hung: &Connection, end: End) -> Option<f64> {
    let guest = output.members.get(hung.guest)?;
    let [_, sheet] = BOTTOM;
    let others = output
        .members
        .iter()
        .enumerate()
        .filter(|(n, member)| *n != hung.guest && *n != hung.host && member.layer.is_none());
    let places = others.filter_map(|(_, member)| {
        let own = member.around_in(&guest.frame)?;
        let is_beside = own.min.y < guest.section.width + sheet - 0.5
            && own.max.y > 0.5 - sheet
            // And not in its line behind the one that carries.
            && own.min.x < guest.length - 0.5
            && own.max.x > 0.5
            && own.min.z < guest.section.height - 0.5
            && own.max.z > 0.5;
        let from_end = match end {
            End::Start => own.min.x,
            End::End => guest.length - own.max.x,
        };
        // A floor that was turned has the same hangers: 50 is not 49.99.
        is_beside.then_some((from_end + 0.01).floor() - sheet)
    });
    places.reduce(f64::min)
}

/// Why the end of a timber that hangs gets no hanger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bare {
    /// Another timber lies against its side.
    Beside,
    /// The one that carries ends behind it, or two pieces of that meet there.
    Apart,
}

/// What holds the end of a timber that meets another one, where joist hangers are wanted.
#[derive(Debug, Clone, Copy)]
enum Held {
    /// A wall.
    Rests,
    By(Hanger),
    Not(Bare),
}

/// How the end of a timber hangs, before anybody looks at the flanges.
#[derive(Debug, Clone, Copy)]
enum Hangs {
    Not,
    Bare(Bare),
    /// The depth of the bottom, if it is not the usual one, and whether that has to be let in.
    In {
        depth: Option<f64>,
        let_in: bool,
    },
}

fn hangs(plan: &FloorPlan, output: &FloorOutput, hung: &Connection) -> Hangs {
    if plan.joint_at(output, hung) != OpeningJoint::Hanger {
        return Hangs::Not;
    }
    let Some(guest) = output.members.get(hung.guest) else {
        return Hangs::Not;
    };
    let (end, _) = place_of(hung);
    let below = on_wall(guest, end, &plan.walls);
    if below == OnWall::Carried {
        return Hangs::Not;
    }
    if !hung.is_whole {
        return Hangs::Bare(Bare::Apart);
    }
    let [usual, _] = BOTTOM;
    let depth = free_beside(output, hung, end).filter(|free| *free < usual);
    if depth.is_some_and(|depth| depth < LEAST_DEPTH) {
        return Hangs::Bare(Bare::Beside);
    }
    Hangs::In {
        depth,
        let_in: below == OnWall::Partly || !plan.below.is_empty(),
    }
}

/// What holds the ends that meet another timber, in the order of [`FloorOutput::connections`].
fn held(plan: &FloorPlan, output: &FloorOutput) -> Vec<Held> {
    let all = output.connections.iter();
    let all: Vec<(&Connection, Hangs)> =
        all.map(|hung| (hung, hangs(plan, output, hung))).collect();
    let made = all.iter().map(|(hung, how)| match *how {
        Hangs::Not => Held::Rests,
        Hangs::Bare(why) => Held::Not(why),
        Hangs::In { depth, let_in } => {
            let is_inside = has_no_room_outside(output, hung, &all);
            Held::By(usual_hanger(hung, depth, let_in, is_inside))
        }
    });
    made.collect()
}

/// A joist hanger with the usual sizes. Where a wall or a layer below the joists is in the way of its bottom, that is let
/// into the timber.
fn usual_hanger(hung: &Connection, depth: Option<f64>, let_in: bool, is_inside: bool) -> Hanger {
    let (guest_end, host_face) = place_of(hung);
    Hanger {
        guest: ElementId(hung.guest as u64),
        guest_end,
        host: ElementId(hung.host as u64),
        host_face,
        seat: Face::ZMin,
        is_inside,
        let_in,
        width: None,
        height: None,
        depth,
        flange: None,
        sheet: None,
        nails_host: None,
        nails_guest: None,
    }
}

/// Whether the flanges have to be turned in: another timber or the steel of another hanger is where they would be, or the
/// timber that carries ends there.
fn has_no_room_outside(
    output: &FloorOutput,
    hung: &Connection,
    all: &[(&Connection, Hangs)],
) -> bool {
    let guest = output.members.get(hung.guest);
    let Some((guest, host)) = guest.zip(output.members.get(hung.host)) else {
        return false;
    };
    // Where a timber arrives, along the one that carries.
    let arrives = |hung: &Connection| {
        let guest = output.members.get(hung.guest)?;
        let x = match hung.guest_end {
            frato_floor::End::Start => 0.0,
            frato_floor::End::End => guest.length,
        };
        let middle = DVec3::new(x, guest.section.width / 2.0, 0.0);
        let at = host
            .frame
            .point_to_local(guest.frame.point_to_world(middle));
        Some((at.x, guest.section.width / 2.0))
    };
    let Some((at, half)) = arrives(hung) else {
        return false;
    };
    let flanges = [at - half - BESIDE, at + half + BESIDE];
    if flanges[0] < 0.0 || flanges[1] > host.length {
        return true;
    }
    let is_near = all.iter().any(|(other, how)| {
        let Hangs::In { depth, .. } = how else {
            return false;
        };
        if other.guest == hung.host {
            // The one that carries hangs as well, and the cheeks lie on both its sides.
            let depth = depth.unwrap_or(BOTTOM[0]);
            return match other.guest_end {
                frato_floor::End::Start => flanges[0] < depth,
                frato_floor::End::End => flanges[1] > host.length - depth,
            };
        }
        let is_there = (other.host, other.host_face) == (hung.host, hung.host_face);
        is_there
            && *other != hung
            && arrives(other).is_some_and(|(x, own)| (x - at).abs() < half + own + 2.0 * BESIDE)
    });
    let face = match hung.host_face {
        frato_floor::Face::YMin => [-2.0, 0.0],
        frato_floor::Face::YMax => [0.0, 2.0].map(|out| out + host.section.width),
    };
    let foot = host.frame.point_to_local(guest.frame.origin()).z;
    let room = [flanges, face, [foot, foot + guest.section.height]];
    let mut members = output.members.iter().enumerate();
    is_near
        || members.any(|(n, member)| {
            if n == hung.guest || n == hung.host || member.layer.is_some() {
                return false;
            }
            member.around_in(&host.frame).is_some_and(|own| {
                let own = own.min.to_array().into_iter().zip(own.max.to_array());
                own.zip(room)
                    .all(|((low, high), [from, to])| low < to - 0.5 && high > from + 0.5)
            })
        })
}

impl FloorPlan {
    /// The name the user gave the floor, or its number.
    pub fn title(&self, language: Language) -> String {
        if self.name.is_empty() {
            format!("{} {}", t("Floor", "Decke").get(language), self.number)
        } else {
            self.name.clone()
        }
    }

    /// The way that its length is measured: across the joists.
    pub fn lengthways(&self) -> Option<DVec2> {
        Some(self.along.perp())
    }

    /// Whether two joists lie side by side; nothing if the floor cannot be worked out.
    pub fn has_joists(&self) -> Option<bool> {
        let output = self.worked_out().ok()?;
        let joists = output.members.iter().filter(|member| {
            let is_below = matches!(member.role, Role::Girder | Role::Post);
            let along = member.frame.x().truncate().dot(self.along).abs();
            !is_below && member.layer.is_none() && along > 0.5
        });
        let joists =
            joists.map(|own| (own.frame, own.length, own.section.width, own.section.height));
        Some(rectangle::are_side_by_side(&self.corners, joists))
    }

    pub fn rise(&self) -> DVec2 {
        self.slope.map_or(DVec2::ZERO, |s| s.by)
    }

    pub fn factor(&self) -> f64 {
        self.rise().extend(1.0).length()
    }

    pub fn height_at(&self, face: Surface, at: DVec2) -> f64 {
        let q = self.factor();
        let depth = self.rules.joist.height * q;
        let bottom = match self.level {
            Level::Bottom(z) => z,
            Level::Top(z) => z - depth,
        };
        let level = match face {
            Surface::Bottom => bottom,
            Surface::Joists => bottom + depth,
            Surface::Top => {
                bottom + depth + self.above.iter().map(|l| l.thickness).sum::<f64>() * q
            }
            Surface::Ceiling => bottom - self.below.iter().map(|l| l.thickness).sum::<f64>() * q,
        };
        level + self.slope.map_or(0.0, |s| (at - s.at).dot(s.by))
    }

    /// The datum for a storey and its lists, never the first survey point.
    pub fn low_corner(&self) -> DVec2 {
        let by = self.rise();
        self.corners
            .iter()
            .copied()
            .min_by(|a, b| a.dot(by).total_cmp(&b.dot(by)))
            .unwrap_or_default()
    }

    pub fn lowest(&self, face: Surface) -> f64 {
        let at = if self.slope.is_some() {
            self.low_corner()
        } else {
            DVec2::ZERO
        };
        self.height_at(face, at)
    }

    pub fn heights(&self, face: Surface) -> [f64; 2] {
        self.corners
            .iter()
            .map(|p| self.height_at(face, *p))
            .fold([f64::MAX, f64::MIN], |[lo, hi], z| [lo.min(z), hi.max(z)])
    }

    pub(crate) fn floor(&self) -> Floor {
        Floor {
            corners: self.corners.clone(),
            sides: self.sides.clone(),
            along: self.along,
            level: self.height_at(
                Surface::Bottom,
                self.corners.first().copied().unwrap_or_default(),
            ),
            openings: self.openings.clone(),
            walls: self.walls.clone(),
            girders: self.girders.iter().map(|girder| girder.beam).collect(),
            foot: self.foot,
            rules: self.rules,
            above: self.above.clone(),
            below: self.below.clone(),
            between: self.between.iter().map(as_said).collect(),
            sheets: self.sheets,
            battens: self.battens,
            division: self.division.clone(),
        }
    }

    /// Its parts, in elements if they are wanted.
    pub(crate) fn worked_out(&self) -> Result<FloorOutput, Message> {
        if let Some(message) = crate::floor_limits::alone(self) {
            return Err(message);
        }
        let timber = self.densities.material(&self.material);
        let timber = timber.unwrap_or(TO_DIVIDE_WITH);
        let of = |layer: Option<&Layer>| layer.map_or(timber, |layer| self.densities.layer(layer));
        frato_floor::build_sloping(&self.floor(), &of, self.rise()).map_err(|error| refusal(&error))
    }

    /// A file may hold anything.
    pub(crate) fn check(&self) -> Result<(), Message> {
        let ids: BTreeSet<u32> = self.sides.iter().copied().collect();
        let numbered = ids.len() == self.sides.len()
            && !ids.contains(&0)
            && ids.last().is_none_or(|last| *last < self.next_side)
            && self.openings.iter().all(|opening| opening.id > 0)
            && self.girders.iter().all(|girder| girder.beam.id > 0)
            && self.division.joints.iter().all(|joint| joint.id > 0)
            && is_sound(&self.lifts, 4);
        let layers = self.above.iter().chain(&self.below).chain(&self.between);
        let mut words = [&self.name, &self.material]
            .into_iter()
            .chain(layers.flat_map(|l| [&l.name, &l.material, &l.fill]))
            .chain(self.girders.iter().map(|girder| &girder.material));
        let valid = self.slope.is_none_or(|s| {
            s.at.is_finite()
                && s.at.abs().max_element() <= 1e9
                && s.by.is_finite()
                && s.by.length() <= 0.05 + 1e-12
        });
        if valid && numbered && words.all(|word| is_word(word)) {
            return Ok(());
        }
        Err(Message::new(
            "The values of the floor do not fit together.",
            "Die Werte der Decke passen nicht zusammen.",
        ))
    }

    pub fn build(&self) -> Result<Built, Message> {
        self.check()?;
        let output = self.worked_out()?;
        let held = self.held(&output);
        let group = self.title(self.language);
        let mut built = Built::default();
        let mut add = |key: &str, mut element: Element, name: &str, subgroup: String, material| {
            let attributes = &mut element.attributes;
            name.clone_into(&mut attributes.name);
            attributes.group.clone_from(&group);
            attributes.subgroup = subgroup;
            attributes.material = material;
            built.parts.push(BuiltPart {
                key: format!("f{}/{key}", self.number),
                element,
                anchor: output.frame,
                hold: DVec2::ZERO,
                run: None,
            });
        };
        let mut joints = Vec::new();
        for (index, member) in output.members.iter().enumerate() {
            let section = Section::Rect {
                width: member.section.width,
                height: member.section.height,
            };
            let mut element = Element::beam(member.frame, section, member.length)
                .map_err(|error| Message::from(&error))?;
            element.attributes.comment = self.wanting(&output, index, &held);
            let usual = match self.language {
                Language::English => capital(member.role.name()),
                Language::German => member.role.german().to_owned(),
            };
            let (name, subgroup, material) = match member.layer {
                Some(place) => self.of_layer(place, usual),
                None => {
                    let subgroup = self.subgroup(&member.key, member.role);
                    let own = numbered(member.key.split('/').next(), 'g');
                    let mut girders = self.girders.iter();
                    let own = girders.find(|girder| Some(girder.beam.id) == own);
                    let own = own.map(|girder| &girder.material);
                    let of_girder = matches!(member.role, Role::Girder | Role::Post);
                    let own = own.filter(|own| of_girder && !own.is_empty());
                    (usual, subgroup, own.unwrap_or(&self.material).clone())
                }
            };
            add(&member.key, element, &name, subgroup, material);
            for (place, cut) in member.cuts.iter().enumerate() {
                let end = match cut.end {
                    frato_floor::End::Start => "start",
                    frato_floor::End::End => "end",
                };
                let earlier = member.cuts.iter().take(place);
                let again = match earlier.filter(|other| other.end == cut.end).count() {
                    0 => String::new(),
                    more => format!("+{}", more + 1),
                };
                joints.push(BuiltJoint {
                    key: format!("f{}/{}/cut/{end}{again}", self.number, member.key),
                    params: JointParams::PlaneCut(PlaneCut {
                        element: ElementId(index as u64),
                        point: cut.point,
                        normal: cut.normal,
                        keep: cut.point - cut.normal * 100.0,
                    }),
                });
            }
        }
        for panel in &output.panels {
            let element = Element::panel(panel.frame, panel.outline.clone(), panel.thickness)
                .map_err(|error| Message::from(&error))?;
            let usual = if panel.layer.is_below {
                t("Lower sheathing", "Beplankung unten")
            } else {
                t("Upper sheathing", "Beplankung oben")
            };
            let usual = usual.get(self.language).to_owned();
            let (name, subgroup, material) = self.of_layer(panel.layer, usual);
            add(&panel.key, element, &name, subgroup, material);
        }
        built.joints = joints;
        self.holds(&output, &held, &mut built)?;
        built.joints.extend(self.splices(&output));
        built.elements = self.elements(&output);
        built.notes.extend(self.say_elements(&output));
        let notes = output.notes.iter();
        let notes =
            notes.filter_map(|note| self.about_elements(note).or_else(|| self.remark(note)));
        built.notes.extend(notes);
        built.notes.extend(self.without_hangers(&output, &held));
        Ok(built)
    }

    /// Name, subgroup and material of what lies in a layer.
    fn of_layer(&self, place: LayerPlace, usual: String) -> (String, String, String) {
        let layers = if place.is_below {
            &self.below
        } else {
            &self.above
        };
        let layer = layers.get(place.index);
        let name = match layer {
            Some(layer) if !layer.name.is_empty() => layer.name.clone(),
            _ => usual,
        };
        let material = layer.map(|layer| layer.material.clone());
        (name.clone(), name, material.unwrap_or_default())
    }

    /// An absent override is deliberately not the same as "none": old floors
    /// take their joint from the same rule as flush girders.
    fn joint_at(&self, output: &FloorOutput, hung: &Connection) -> OpeningJoint {
        if is_opening(output, hung) {
            return self.opening_joint();
        }
        self.usual_joint()
    }

    /// The rule at openings, whether it is given for them or for the whole floor.
    pub(crate) fn opening_joint(&self) -> OpeningJoint {
        self.trimmer_joint.unwrap_or_else(|| self.usual_joint())
    }

    fn usual_joint(&self) -> OpeningJoint {
        match self.joint {
            Hold::Hanger => OpeningJoint::Hanger,
            Hold::Tenon => OpeningJoint::Tenon,
            Hold::Dovetail => OpeningJoint::Dovetail,
            Hold::Butt => OpeningJoint::None,
        }
    }

    fn held(&self, output: &FloorOutput) -> Vec<Held> {
        if self.joint == Hold::Hanger || self.trimmer_joint == Some(OpeningJoint::Hanger) {
            held(self, output)
        } else {
            Vec::new()
        }
    }

    /// The keys of opening ends stay the same even if their joint changes.
    fn holds(&self, output: &FloorOutput, held: &[Held], built: &mut Built) -> Result<(), Message> {
        use crate::trimmers::{Meeting, Wood, check_ends, no_room};
        let wood = |(i, m): (usize, &Member)| Wood {
            id: ElementId(i as u64),
            frame: m.frame,
            width: m.section.width,
            height: m.section.height,
            length: m.length,
        };
        let plies = output.members.iter().enumerate().filter(|(_, m)| {
            matches!(
                m.role,
                Role::Header
                    | Role::Joist
                    | Role::Trimmer
                    | Role::Tail
                    | Role::Edge
                    | Role::OnWall
                    | Role::BesideWall
            )
        });
        let boards: Vec<_> = if self.trimmer_joint == Some(OpeningJoint::Screws) {
            plies.map(wood).collect()
        } else {
            Vec::new()
        };
        let mut ends = std::collections::BTreeMap::new();
        let mut placed = Vec::new();
        for (n, hung) in output.connections.iter().enumerate() {
            let Some((guest, host)) = output
                .members
                .get(hung.guest)
                .zip(output.members.get(hung.host))
            else {
                continue;
            };
            let (at, face) = place_of(hung);
            let (end, de) = if at == End::Start {
                ("start", "Anfang")
            } else {
                ("end", "Ende")
            };
            let key = format!("f{}/{}/hold/{end}", self.number, guest.key);
            let opening = is_opening(output, hung);
            if opening {
                let pair = [guest, host].map(|m| format!("f{}/{}", self.number, m.key));
                built.trimmer_ends.insert(key.clone(), (pair, None));
            }
            let kind = self.joint_at(output, hung);
            let params = match (kind, held.get(n)) {
                (OpeningJoint::Hanger, Some(Held::By(hanger))) => JointParams::Hanger(*hanger),
                (OpeningJoint::Hanger, _) => continue,
                (OpeningJoint::None, _) => {
                    if opening && on_wall(guest, at, &self.walls) != OnWall::Carried {
                        let pair = [guest, host].map(|m| format!("f{}/{}", self.number, m.key));
                        built.bare_ends.insert(key, pair);
                    }
                    continue;
                }
                (OpeningJoint::Screws | OpeningJoint::Tenon, _)
                    if opening && self.trimmer_joint.is_some() =>
                {
                    if !hung.is_whole || on_wall(guest, at, &self.walls) == OnWall::Carried {
                        continue;
                    }
                    let contact =
                        Meeting::at(wood((hung.guest, guest)), at, wood((hung.host, host)));
                    let Some(contact) = contact.filter(|contact| contact.on(face)) else {
                        continue;
                    };
                    let result = if kind == OpeningJoint::Screws {
                        let opposite: Vec<_> = output
                            .connections
                            .iter()
                            .filter(|other| other.host == hung.host && place_of(other).1 != face)
                            .filter_map(|other| {
                                output
                                    .members
                                    .get(other.guest)
                                    .map(|g| wood((other.guest, g)))
                            })
                            .collect();
                        contact.screws(&boards, &mut placed, &opposite)
                    } else {
                        contact.tenon()
                    };
                    let omitted = |why: Message| {
                        let header = if guest.role == Role::Header {
                            guest
                        } else {
                            host
                        };
                        let opening = header
                            .key
                            .split('/')
                            .next()
                            .unwrap_or_default()
                            .trim_start_matches('o');
                        Message::new(
                            format!(
                                "Opening {opening}, {} {end} without joint. {}",
                                guest.role.name(),
                                why.en
                            ),
                            format!(
                                "Öffnung {opening}, {} am {de} ohne Verbindung. {}",
                                guest.role.german(),
                                why.de
                            ),
                        )
                    };
                    match result {
                        Ok(params) => {
                            ends.insert(key.clone(), omitted(no_room()));
                            params
                        }
                        Err(why) => {
                            let note = omitted(why);
                            if let Some((_, reason)) = built.trimmer_ends.get_mut(&key) {
                                *reason = Some(note.clone());
                            }
                            built.notes.push(note);
                            continue;
                        }
                    }
                }
                _ => {
                    let Some(params) = Self::hold(kind, hung, guest.section, host.section.width)
                    else {
                        continue;
                    };
                    params
                }
            };
            built.joints.push(BuiltJoint { key, params });
        }
        check_ends(built, ends)?;
        if self.trimmer_joint == Some(OpeningJoint::Screws)
            && built
                .joints
                .iter()
                .any(|j| matches!(j.params, JointParams::Fastener(_)))
        {
            built.notes.push(crate::roof_plan::ties::end_grain());
        }
        Ok(())
    }

    /// What joins the pieces of a joist that lie in one line over a wall, if they are to be spliced there.
    fn splices(&self, output: &FloorOutput) -> Vec<BuiltJoint> {
        let (kind, open) = match self.rules.lap {
            Lap::Level => (SpliceKind::HalfLap, Face::ZMax),
            Lap::Upright => (SpliceKind::HalfLap, Face::YMax),
            Lap::Slanted => (SpliceKind::Scarf, Face::ZMax),
        };
        let made = output.splices.iter().filter_map(|splice| {
            let second = output.members.get(splice.second)?;
            Some(BuiltJoint {
                key: format!("f{}/{}/splice", self.number, second.key),
                params: JointParams::Splice(Splice {
                    first: ElementId(splice.first as u64),
                    first_end: End::End,
                    second: ElementId(splice.second as u64),
                    second_end: End::Start,
                    open,
                    kind,
                    length: splice.length,
                    clearance: 0.0,
                    step: None,
                    face_clearance: 0.0,
                    wedge: 0.0,
                }),
            })
        });
        made.collect()
    }

    /// The remark on a timber some of whose ends hang without steel: it stands in the part list, so that somebody
    /// orders what they need.
    fn wanting(&self, output: &FloorOutput, member: usize, held: &[Held]) -> String {
        let ends = output.connections.iter().zip(held);
        let bare = ends.filter(|(hung, held)| hung.guest == member && matches!(held, Held::Not(_)));
        let section = output.members.get(member).map(|member| member.section);
        let (count, Some(section)) = (bare.count(), section) else {
            return String::new();
        };
        if count == 0 {
            return String::new();
        }
        let size = |value: f64| {
            let decimals = usize::from((value - value.round()).abs() > 0.05);
            number(value, decimals, self.language)
        };
        let (width, height) = (size(section.width), size(section.height));
        let (one, many) = match self.language {
            Language::English => ("joist hanger", "joist hangers"),
            Language::German => ("Balkenschuh", "Balkenschuhe"),
        };
        format!("{count} {} {width} × {height}", plural(count, one, many))
    }

    /// Which ends hang and get no hanger, and which ones have only a part of a girder behind them.
    fn without_hangers(&self, output: &FloorOutput, held: &[Held]) -> Vec<Message> {
        let mut notes = Vec::new();
        let beside = held.iter();
        let count = beside
            .filter(|held| matches!(held, Held::Not(Bare::Beside)))
            .count();
        if count > 0 {
            notes.push(Message::new(
                format!(
                    "{count} {} no joist hanger, as another timber lies against the side there. Double timbers need one for both together. It is not in the hardware list; a remark on the timber says so.",
                    plural(count, "end that hangs gets", "ends that hang get"),
                ),
                format!(
                    "{count} {} keinen Balkenschuh, weil dort seitlich ein anderes Holz anliegt. Doppelte Hölzer brauchen einen für beide zusammen. Er steht nicht in der Eisenteilliste, sondern als Bemerkung am Holz.",
                    plural(count, "eingehängtes Ende bekommt", "eingehängte Enden bekommen"),
                ),
            ));
        }
        let inside = held.iter();
        let count = inside
            .filter(|held| matches!(held, Held::By(hanger) if hanger.is_inside))
            .count();
        if count > 0 {
            // They are not drawn shorter: elements of older drawings would no longer be the same timbers.
            notes.push(Message::new(
                format!(
                    "The flanges of {count} {} are turned in, behind the end of the timber. Saw that end 2 mm shorter.",
                    plural(count, "joist hanger", "joist hangers"),
                ),
                format!(
                    "Bei {count} {} zeigen die Flansche nach innen, hinter das Balkenende. Säge das Holz dort 2 mm kürzer.",
                    plural(count, "Balkenschuh", "Balkenschuhen"),
                ),
            ));
        }
        if self.joint == Hold::Butt {
            return notes;
        }
        let apart = output.connections.iter().filter(|hung| !hung.is_whole);
        let places = apart.filter_map(|hung| {
            let guest = output.members.get(hung.guest)?;
            if on_wall(guest, place_of(hung).0, &self.walls) == OnWall::Carried {
                return None;
            }
            let middle = DVec3::new(0.0, guest.section.width / 2.0, 0.0);
            let middle = output
                .frame
                .point_to_local(guest.frame.point_to_world(middle));
            Some(middle.x.round() as i64)
        });
        let places: BTreeSet<i64> = places.collect();
        if !places.is_empty() {
            notes.push(half_behind(&places, self.joint == Hold::Hanger));
        }
        notes
    }

    /// The tenon or dovetail of a timber that hangs in another one.
    fn hold(
        kind: OpeningJoint,
        hung: &Connection,
        guest: frato_floor::Section,
        depth: f64,
    ) -> Option<JointParams> {
        let (id, host) = (ElementId(hung.guest as u64), ElementId(hung.host as u64));
        let (guest_end, host_face) = place_of(hung);
        // Another timber may come from the other side.
        let length = |usual: f64| usual.min((depth * 0.45).floor());
        // In whole centimetres where there are some.
        let share = |of: f64, part: f64| match (of * part / 10.0).floor() * 10.0 {
            0.0 => of * part,
            share => share,
        };
        match kind {
            OpeningJoint::Hanger | OpeningJoint::None | OpeningJoint::Screws => None,
            OpeningJoint::Tenon => Some(JointParams::Tenon(Tenon {
                guest: id,
                guest_end,
                host,
                host_face,
                thickness: guest.width,
                width: share(guest.height, 1.0 / 3.0),
                length: length(40.0),
                offset_y: 0.0,
                offset_z: 0.0,
                play: 0.0,
                direction: TenonDirection::Axis,
                shape: TenonShape::Square,
            })),
            OpeningJoint::Dovetail => Some(JointParams::Dovetail(Dovetail {
                guest: id,
                guest_end,
                host,
                host_face,
                entry: Face::ZMax,
                length: length(30.0),
                width: share(guest.width, 0.7),
                height: share(guest.height, 0.75),
                flank: std::f64::consts::PI / 12.0,
                clearance: 0.0,
            })),
        }
    }

    fn remark(&self, note: &Note) -> Option<Message> {
        let whole = |value| {
            let text = |language| number(value, 0, language);
            (text(Language::English), text(Language::German))
        };
        let said = match *note {
            Note::ShortJoists(count) => {
                let (shortest, shortest_de) = whole(self.rules.shortest);
                Message::new(
                    format!(
                        "{count} {} shorter than {shortest} mm {} left out.",
                        plural(count, "joist", "joists"),
                        plural(count, "is", "are"),
                    ),
                    format!(
                        "{count} Balken unter {shortest_de} mm Länge {} weggelassen.",
                        plural(count, "ist", "sind"),
                    ),
                )
            }
            Note::ShortBearings(ref short) => short_bearings(short),
            Note::NarrowSides(ref sides) => narrow_sides(sides),
            Note::Butted(ref places) => stay_blunt(places),
            Note::LongJoists(count) => self.too_long(count),
            Note::GirderEnds { girder, ends } => {
                let line = Line::new("floor.girder", t("Set posts", "Stützen stellen"));
                let line = line.with("girder", girder).with("posts", true);
                let (en, de) = line.quoted();
                Message::new(
                    format!(
                        "Girder {girder} lies on nothing at {ends} {}. {en} sets posts there.",
                        plural(ends, "end", "ends"),
                    ),
                    format!(
                        "Unterzug {girder} liegt an {ends} {} auf nichts. {de} stellt dort Stützen.",
                        plural(ends, "Ende", "Enden"),
                    ),
                )
                .going_on(line)
            }
            Note::GirderUnderOpening { girder, opening } => Message::new(
                format!("Girder {girder} crosses under opening {opening}."),
                format!("Unterzug {girder} läuft unter der Öffnung {opening} durch."),
            ),
            Note::NoGirderBearing(id) => Message::new(
                format!("Check girder {id}: it has no usable bearing under the joists."),
                format!("Unterzug {id} prüfen: Er trägt die Balken nicht ausreichend."),
            ),
            Note::ShortGirderBearing(id) => Message::new(
                format!("Part of girder {id} was left out: no joist rests on it for 40 mm."),
                format!("Ein Stück von Unterzug {id} entfällt: Kein Balken liegt dort 40 mm auf."),
            ),
            Note::LongGirder(girder) => {
                let (longest, longest_de) = whole(self.rules.longest);
                Message::new(
                    format!(
                        "Girder {girder} is longer than {longest} mm: there is no post to join it on."
                    ),
                    format!(
                        "Unterzug {girder} ist länger als {longest_de} mm: Für einen Stoß fehlt dort eine Stütze."
                    ),
                )
            }
            Note::Rows { .. }
            | Note::TooLarge { .. }
            | Note::TooManyJoints
            | Note::NoRoom { .. } => return None,
        };
        Some(said)
    }

    fn too_long(&self, count: usize) -> Message {
        let longest = |language| number(self.rules.longest, 0, language);
        Message::new(
            format!(
                "{count} {} longer than {} mm: there is no wall to join {} on.",
                plural(count, "joist is", "joists are"),
                longest(Language::English),
                plural(count, "it", "them"),
            ),
            format!(
                "{count} Balken {} länger als {} mm: Für einen Stoß fehlt dort eine Wand.",
                plural(count, "ist", "sind"),
                longest(Language::German),
            ),
        )
    }

    /// What lies around an opening goes together, and so does a girder with its posts.
    fn subgroup(&self, key: &str, role: Role) -> String {
        let step = key.split('/').next();
        match (role, numbered(step, 'o'), numbered(step, 'g')) {
            (Role::Trimmer | Role::Header, Some(id), _) => {
                format!("{} {id}", t("Opening", "Öffnung").get(self.language))
            }
            (Role::Girder | Role::Post, _, Some(id)) => {
                format!("{} {id}", t("Girder", "Unterzug").get(self.language))
            }
            _ => t("Joists", "Balkenlage").get(self.language).to_owned(),
        }
    }

    /// Whether a part of a layer, such as `f1/a0/r1c2` or `f1/u1/m2/batten3`, lies below the joists; none
    /// for a key of anything else.
    pub fn layer_side(&self, key: &str) -> Option<bool> {
        let step = key.split('/').nth(1)?;
        [('a', false), ('u', true)]
            .into_iter()
            .find(|(letter, _)| {
                let rest = step.strip_prefix(*letter);
                rest.is_some_and(|rest| rest.parse::<usize>().is_ok())
            })
            .map(|(_, is_below)| is_below)
    }

    /// True if a key such as `f1/joist4`, `f1/s2/joist` or `f1/a0/j1/r1c1` is one of this floor and of a side, an
    /// opening, a girder, a wall or a joint that it has. One that is taken out and a new one have nothing in
    /// common.
    pub fn owns(&self, key: &str) -> bool {
        let mut steps = key.split('/');
        let is_own = numbered(steps.next(), 'f') == Some(self.number);
        let step = steps.next();
        let is_there = if let Some(side) = numbered(step, 's') {
            self.sides.contains(&side)
        } else if let Some(id) = numbered(step, 'o') {
            self.openings.iter().any(|opening| opening.id == id)
        } else if let Some(id) = numbered(step, 'g') {
            self.girders.iter().any(|girder| girder.beam.id == id)
        } else if let Some(id) = numbered(step, 'w') {
            self.walls.iter().any(|wall| wall.id == id)
        } else {
            step.is_some()
        };
        let joints = &self.division.joints;
        let mut of_joints = key.split('/').skip(1).filter_map(joint_in);
        is_own && is_there && of_joints.all(|id| joints.iter().any(|joint| joint.id == id))
    }

    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let number = numbers.get(&("floor", self.number)).copied();
        let lifts = self.lifts.iter().filter_map(|lift| {
            Some(HandLift {
                element: Self::renamed(&lift.element, numbers)?,
                ..lift.clone()
            })
        });
        // The keys already refer to the copied walls. A marked floor also keeps
        // their bearings instead of looking them up afresh at the destination.
        let mut walls = self.walls.clone();
        for wall in &mut walls {
            wall.id = numbers.get(&("wall", wall.id)).copied().unwrap_or(wall.id);
        }
        Self {
            number: number.unwrap_or(self.number),
            walls,
            lifts: lifts.collect(),
            ..self.clone()
        }
    }

    /// The key of a part or joint of the floor with other numbers, those of walls that were copied with
    /// it too.
    pub fn renamed(key: &str, numbers: &Numbers) -> Option<String> {
        let (floor, rest) = key.split_once('/')?;
        let mut name = renumber(floor, "f", "floor", numbers)?;
        for step in rest.split('/') {
            // On a wall, and beside a joist that is.
            let on_wall = ["w", "block-w"]
                .into_iter()
                .find_map(|prefix| renumber(step, prefix, "wall", numbers));
            name.push('/');
            name.push_str(on_wall.as_deref().unwrap_or(step));
        }
        Some(name)
    }

    pub fn moved(&self, motion: &Motion) -> Option<Self> {
        let mut next = self.clone();
        let origin = motion.in_plan(DVec2::ZERO)?;
        for corner in &mut next.corners {
            *corner = motion.in_plan(*corner)?;
        }
        next.along = motion.in_plan(self.along)? - origin;
        if let Some(s) = &mut next.slope {
            s.at = motion.in_plan(s.at)?;
            let x = motion.in_plan(DVec2::X * 1000.0)? - origin;
            let y = motion.in_plan(DVec2::Y * 1000.0)? - origin;
            s.by = x.normalize_or_zero() * s.by.x + y.normalize_or_zero() * s.by.y;
        }
        for opening in &mut next.openings {
            opening.middle = motion.in_plan(opening.middle)?;
            opening.along = motion.in_plan(opening.along)? - origin;
        }
        for joint in &mut next.division.joints {
            joint.at = motion.in_plan(joint.at)?;
        }
        for point in next.lifts.iter_mut().flat_map(|lift| &mut lift.points) {
            *point = motion.in_plan(*point)?;
        }
        for wall in &mut next.walls {
            (wall.from, wall.to) = (motion.in_plan(wall.from)?, motion.in_plan(wall.to)?);
        }
        for beam in next.girders.iter_mut().map(|girder| &mut girder.beam) {
            (beam.from, beam.to) = (motion.in_plan(beam.from)?, motion.in_plan(beam.to)?);
        }
        if let Spacing::Grid { from, .. } = &mut next.rules.spacing
            && let GridStart::Line(point) = from
        {
            *point = motion.in_plan(*point)?;
        }
        let up = motion.up();
        next.level = self.level.raised(up);
        next.foot += up;
        let girders = next.girders.iter_mut();
        let posts = girders.filter_map(|girder| girder.beam.posts.as_mut());
        for foot in posts.filter_map(|posts| posts.foot.as_mut()) {
            *foot += up;
        }
        Some(next)
    }

    /// Gives the floor another outline. A side that lies where an old one did, or nearest to it in the
    /// same direction, keeps its number; the others are new. Girders go along with the edge that they end at.
    pub fn set_outline(&mut self, mut corners: Vec<DVec2>) {
        anticlockwise::<()>(&mut corners, &mut []);
        for girder in &mut self.girders {
            let (from, to) = with_the_edge(girder, &self.walls, &self.corners, &corners);
            (girder.beam.from, girder.beam.to) = (from, to);
        }
        let mut sides = Vec::with_capacity(corners.len());
        for old in same_sides(&corners, &self.corners) {
            sides.push(match old.and_then(|old| self.sides.get(old)) {
                Some(id) => *id,
                None => {
                    let id = self.next_side;
                    self.next_side = id.saturating_add(1);
                    id
                }
            });
        }
        let numbered = sides.iter().enumerate();
        let first = numbered.min_by_key(|(_, id)| **id);
        let first = first.map_or(0, |(at, _)| at);
        sides.rotate_left(first);
        corners.rotate_left(first);
        (self.corners, self.sides) = (corners, sides);
    }

    /// Puts the corners somewhere else; every side keeps its number. Girders go along with the edge or with the wall
    /// that they end at; `is` are the walls of the floor now.
    pub fn move_corners(&mut self, corners: Vec<DVec2>, is: &[Support]) {
        for girder in &mut self.girders {
            let walls = (self.walls.as_slice(), is);
            let (from, to) = with_edge_and_wall(girder, walls, &self.corners, &corners);
            (girder.beam.from, girder.beam.to) = (from, to);
        }
        self.corners = corners;
    }

    /// Lets the joists run in another direction. The openings stay what they are.
    pub fn set_along(&mut self, along: DVec2) {
        self.along = counted_from_the_left(along);
        for opening in &mut self.openings {
            // Its length is measured along the joists.
            if opening.along.dot(self.along).abs() < 1e-6 {
                std::mem::swap(&mut opening.length, &mut opening.width);
                opening.along = self.along;
            }
        }
    }

    /// What the next trade wants to know: square metres, heights, how far the joists span and how many
    /// hangers to buy.
    pub fn measures(&self) -> Result<Map<String, Value>, Message> {
        let output = self.worked_out()?;
        let mut out = Map::new();
        out.insert("area_m2".into(), json!(output.area / 1.0e6));
        if let Some(sizes) = rectangle::sizes(&self.corners, self.lengthways()) {
            out.insert("rectangle".into(), sizes);
        }
        out.insert("bottom".into(), json!(self.lowest(Surface::Bottom)));
        out.insert("top".into(), json!(self.lowest(Surface::Top)));
        if self.slope.is_some() {
            out.insert("bottom_range".into(), json!(self.heights(Surface::Bottom)));
            out.insert("top_range".into(), json!(self.heights(Surface::Top)));
            out.insert(
                "ceiling_range".into(),
                json!(self.heights(Surface::Ceiling)),
            );
            out.insert("slope".into(), json!(self.rise().length() * 100.0));
        }
        if let Some(span) = output.span {
            out.insert("span".into(), json!((span * 10.0).round() / 10.0));
        }
        let held = self.held(&output);
        let made = held.iter().filter(|held| matches!(held, Held::By(_)));
        let count = made.count();
        if count > 0 {
            out.insert("hangers".into(), json!(count));
        }
        Ok(out)
    }

    /// The values as they are stored, with the measures and the elements.
    pub fn view(
        &self,
        parts: &BTreeMap<String, ElementId>,
        apart: &[BuiltElement],
        numbers: &ElementNumbers,
    ) -> Value {
        let mut view = json!(self);
        let Some(object) = view.as_object_mut() else {
            return view;
        };
        object.insert("name".into(), json!(self.title(self.language)));
        let language = t("en", "de").get(self.language);
        object.insert("language".into(), json!(language));
        for (name, layers) in [
            ("layers_above", &self.above),
            ("layers_between", &self.between),
            ("layers_below", &self.below),
        ] {
            let layers = wall_layers::write(layers, self.language);
            object.insert(name.into(), json!(layers));
        }
        let whole = apart.iter().find(|element| element.is_whole);
        if let Some(number) = whole.and_then(|own| numbers.get(&own.key)) {
            object.insert("element_number".into(), json!(number));
        }
        let mut apart = apart.iter().filter(|element| !element.is_whole).peekable();
        if apart.peek().is_some() {
            let apart: Vec<Value> = apart.map(|element| element.view(parts, numbers)).collect();
            object.insert("apart".into(), json!(apart));
        }
        // A floor of the drawing was worked out before.
        object.extend(self.measures().unwrap_or_default());
        view
    }
}
