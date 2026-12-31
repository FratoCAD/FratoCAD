//! Ground plans: `sheet.ground_plan` cuts every storey open a metre over its floor and draws it to scale, with the
//! openings, the swing of the doors, the stairs, the timbers of the floor above and the dimensions that a site needs.
//! What is drawn is in `docs/specs/ground-plan.md`. The parts are cut and hatched by `frato-drawing`; here is
//! decided what goes in, and the signs and dimensions come from the recipes.

mod input;
mod measures;
mod signs;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec,
};
use frato_drawing::{Direction, Figures, PlanPart};
use frato_geom::{Areas, DVec2, DVec3};
use frato_wall::Wall;
use serde::{Deserialize, Serialize};

use crate::commands::refused;
use crate::modules::Module;
use crate::one_level::{PLAN, storey_height};
use crate::params::{Args, need};
use crate::plan_sheets::Request;
use crate::room_names::say_astray;
use crate::rooms::{Footprint, storeys_of};
use crate::session::Session;
use crate::sheets::{Format, LANGUAGES, ORIENTATION, PAPERS, Print};
use crate::specs::{choice, p, spec, t};
use crate::storey_names::{IN_STOREY, is_same, storeys};
use crate::wall_lines::{Run, Slab};
use crate::wall_plan::{direction, inward};

pub(crate) use input::FILLED;
pub(crate) use signs::{language_of, length, treads};

pub(crate) fn askew_note(askew: &[u32]) -> Message {
    let names = |word: &str| {
        let names = askew.iter().map(|id| format!("{word} {id}"));
        names.collect::<Vec<_>>().join(", ")
    };
    Message::new(
        format!(
            "Drawn without automatic dimension lines, because askew to the others: {}. On the kept ground plan, type `measureview` to dimension along these walls.",
            names("wall")
        ),
        format!(
            "Ohne automatische Maßketten gezeichnet, weil schräg zu den anderen: {}. Tippe im geöffneten Grundriss „ansichtbemaßen“ für Maßketten entlang dieser Wände.",
            names("Wand")
        ),
    )
}

/// A ground plan is drawn at this scale if there is a paper for it.
pub(crate) const USEFUL_GROUND: f64 = 50.0;
/// A stair that begins or ends so close to the foot of a storey belongs to its plan, in mm.
pub(crate) const AT_FLOOR: f64 = 500.0;

/// How far beside its walls a window in the roof may lie, in mm: that in a dormer on the front stands over the wall.
const AT_WALL: f64 = 500.0;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "sheet.ground_plan" => session.sheet_ground_plan(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static SPECS: &[CommandSpec] = &[spec(
    "sheet.ground_plan",
    t("groundplan", "grundriss"),
    t("Ground plan", "Grundriss"),
    t(
        "Draws a ground plan of each storey to scale: walls cut open with their layers, openings with their sizes, doors, stairs, the rooms with name and area, the timbers of the floor above, and dimensions outside and inside. As PDF, SVG or DXF.",
        "Zeichnet einen Grundriss je Geschoss im Maßstab: Wände im Schnitt mit ihren Schichten, Öffnungen mit ihren Maßen, Türen, Treppen, die Räume mit Name und Fläche, die Balken der Decke darüber und Maße außen und innen. Als PDF, SVG oder DXF.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "path",
            "File (.pdf, .svg or .dxf)",
            "Datei (.pdf, .svg oder .dxf)",
            ParamKind::Path,
            Fallback::Required,
        ),
        IN_STOREY,
        CUT,
        BEAMS,
        p(
            "paper",
            "Paper",
            "Papier",
            ParamKind::Choice(&PAPERS),
            Fallback::Optional,
        ),
        ORIENTATION,
        UNITS,
        p(
            "language",
            "Language of the sheets",
            "Sprache der Blätter",
            ParamKind::Choice(&LANGUAGES),
            Fallback::Optional,
        ),
        crate::building::STAGE,
    ],
)];

pub(crate) const CUT: ParamSpec = p(
    "cut",
    "Height of the cut over the floor",
    "Höhe des Schnitts über dem Fußboden",
    ParamKind::Length,
    Fallback::Number(1000.0),
);

pub(crate) const BEAMS: ParamSpec = p(
    "beams",
    "Draw the timbers of the floor above dashed",
    "Balken der Decke darüber gestrichelt zeichnen",
    ParamKind::Flag,
    Fallback::Flag(true),
);

/// What was asked for, kept with the printed plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct GroundAsk {
    #[serde(default, skip_serializing_if = "crate::building::Stage::is_change")]
    pub stage: crate::building::Stage,
    /// Over the foot of each wall.
    pub cut: f64,
    pub beams: bool,
    /// The walls are drawn as one body with all their layers, and nothing of the roof but its outline.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// Lengths are written in metres and centimetres.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub metres: bool,
}

/// How lengths are written on the plans of a building.
pub(crate) const UNITS: ParamSpec = p(
    "units",
    "How lengths are written",
    "Wie Längen geschrieben sind",
    ParamKind::Choice(&IN_UNITS),
    Fallback::Text("mm"),
);

static IN_UNITS: [Choice; 2] = [
    choice("mm", "Millimetres: 2135, 885", "Millimeter: 2135, 885"),
    Choice {
        also: &["cm", "meter"],
        ..choice(
            "m",
            "Metres, below 1 m centimetres: 2.13⁵, 88⁵",
            "Meter, unter 1 m Zentimeter: 2,13⁵, 88⁵",
        )
    },
];

/// That for a flag kept with a plan.
pub(crate) fn figures(metres: bool) -> Figures {
    if metres {
        Figures::Metres
    } else {
        Figures::Millimetres
    }
}

/// Says under a plan how its lengths are to be read, if they are not in millimetres.
pub(crate) fn say_units(metres: bool, german: bool) -> Option<String> {
    let text = if german {
        "Maße ab 1 m in m, darunter in cm, Millimeter hochgestellt."
    } else {
        "Dimensions from 1 m up in m, below in cm, millimetres raised."
    };
    metres.then(|| text.to_owned())
}

/// A roof from above.
struct RoofAbove {
    area: Areas,
    /// The convex outline around it.
    hull: Vec<DVec2>,
    /// Whether it lies on the walls of the plan.
    is_here: bool,
}

/// The outline of the roofs that lie on the walls of a plan. Where a smaller roof runs into a larger one, it has taken its
/// place there, but on the plan the larger one goes through.
fn outline_of(mut roofs: Vec<RoofAbove>) -> Areas {
    roofs.sort_by(|a, b| b.area.area().total_cmp(&a.area.area()));
    let (mut taken, mut found) = (Areas::default(), Areas::default());
    for (index, roof) in roofs.iter().enumerate() {
        let around = Areas::of([roof.hull.as_slice()]);
        let later = roofs.iter().skip(index + 1);
        let own = later.fold(roof.area.clone(), |own, other| {
            own.with(&other.area.within(&around))
        });
        let own = own.without(&taken);
        if roof.is_here {
            found = found.with(&own);
        }
        taken = taken.with(&own);
    }
    found
}

/// Two sides of a ring that run back over each other nearer than this enclose nothing, in mm.
const SPIKE: f64 = 1.0;

/// A ring without the places where it runs out and back along the same line, as between two roofs that meet in a valley.
/// None if nothing else is left of it.
fn without_spikes(mut ring: Vec<DVec2>) -> Option<Vec<DVec2>> {
    let mut at = 0;
    while at < ring.len() && ring.len() > 2 {
        let count = ring.len();
        let corner = |step: usize| ring.get((at + step) % count).copied();
        let (before, tip, after) = (corner(count - 1)?, corner(0)?, corner(1)?);
        let (back, on) = (before - tip, after - tip);
        let apart = back.perp_dot(on).abs() / back.length().max(on.length()).max(f64::MIN_POSITIVE);
        if back.dot(on) >= 0.0 && apart < SPIKE {
            ring.remove(at);
            at = at.saturating_sub(1);
        } else {
            at += 1;
        }
    }
    (ring.len() > 2).then_some(ring)
}

/// How the plan lies on the sheet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lie {
    pub right: DVec2,
    pub up: DVec2,
}

impl Lie {
    /// Along the walls: the way most of their length runs in, a quarter turn being the same.
    pub fn along(walls: &[&Wall]) -> Self {
        Self::along_all(walls, &[])
    }

    pub fn along_all(walls: &[&Wall], timber: &[Footprint]) -> Self {
        let ordinary = walls.iter().map(|wall| (direction(wall), wall.length()));
        Self::by(ordinary.chain(timber.iter().map(Footprint::way)))
    }

    /// The same for anything that runs so far in a level direction.
    pub fn by(all: impl Iterator<Item = (DVec2, f64)>) -> Self {
        let mut ways: BTreeMap<i64, (f64, DVec2)> = BTreeMap::new();
        for (way, length) in all {
            let turned = [way, way.perp(), -way, -way.perp()];
            let near = turned
                .into_iter()
                .max_by(|a, b| a.x.total_cmp(&b.x))
                .unwrap_or(way);
            let key = (near.to_angle().to_degrees() * 100.0).round() as i64;
            let entry = ways.entry(key).or_insert((0.0, near));
            entry.0 += length;
        }
        let most = ways.into_values().max_by(|a, b| a.0.total_cmp(&b.0));
        Self::to(most.map_or(DVec2::X, |(_, way)| way))
    }

    pub fn to(right: DVec2) -> Self {
        Self {
            right,
            up: right.perp(),
        }
    }

    pub fn flat(self, at: DVec2) -> DVec2 {
        DVec2::new(at.dot(self.right), at.dot(self.up))
    }

    pub fn world(self, at: DVec2) -> DVec2 {
        self.right * at.x + self.up * at.y
    }

    /// The automatic chains and those along the wall must never disagree about which owns it.
    pub(crate) fn run(self, wall: &Wall) -> Run {
        let way = self.flat(direction(wall)).abs();
        if way.max_element() < 1.0 - 1e-9 {
            Run::Askew
        } else {
            Run::along(way.y > way.x)
        }
    }

    pub fn direction(self) -> Direction {
        if self.right.x > 1.0 - 1e-12 {
            Direction::Top
        } else {
            Direction::Free {
                toward: DVec3::Z,
                up: self.up.extend(0.0),
            }
        }
    }
}

/// Walls that stand at one height, and where they are on the sheet.
pub(crate) struct Level {
    pub foot: f64,
    /// Of all its walls together.
    length: f64,
    /// Over its highest wall.
    top: f64,
    low: DVec2,
    high: DVec2,
    /// The middles of its walls, in the world.
    middles: Vec<DVec2>,
}

impl Level {
    /// The levels of these walls, the one with the most length of wall first.
    pub fn of(walls: &[&Wall], lie: Lie) -> Vec<Self> {
        Self::of_all(walls, &[], lie)
    }

    pub fn of_all(walls: &[&Wall], timber: &[Footprint], lie: Lie) -> Vec<Self> {
        let mut all: Vec<Self> = Vec::new();
        let ordinary = walls
            .iter()
            .map(|wall| ([wall.start, wall.end], storey_height(wall), wall.highest()));
        let timber = timber
            .iter()
            .map(|wall| (wall.ends(), wall.base, wall.height));
        for ([start, end], foot, height) in ordinary.chain(timber) {
            let [a, b] = [start, end].map(|at| lie.flat(at));
            let (low, high) = (a.min(b), a.max(b));
            let (length, top) = (start.distance(end), foot + height);
            let same = |level: &&mut Self| (foot - level.foot).abs() <= PLAN;
            let middle = start.midpoint(end);
            match all.iter_mut().find(same) {
                Some(level) => {
                    level.middles.push(middle);
                    level.length += length;
                    level.top = level.top.max(top);
                    (level.low, level.high) = (level.low.min(low), level.high.max(high));
                }
                None => all.push(Self {
                    foot,
                    length,
                    top,
                    low,
                    high,
                    middles: vec![middle],
                }),
            }
        }
        all.sort_by(|a, b| {
            let most = b.length.total_cmp(&a.length);
            most.then(a.foot.total_cmp(&b.foot))
        });
        all
    }

    /// Whether one of its walls stands under an area.
    fn stands_under(&self, area: &Areas) -> bool {
        self.middles.iter().any(|at| area.contains(*at))
    }

    /// Whether a place in the world lies in its walls or at most so far beside them.
    fn holds(&self, lie: Lie, at: DVec2, beside: f64) -> bool {
        let at = lie.flat(at);
        at.cmpge(self.low - beside).all() && at.cmple(self.high + beside).all()
    }
}

/// The height of the cut in the world, over the level that most of the walls stand on.
pub(crate) fn height_of_cut(ask: &GroundAsk, walls: &[&Wall]) -> Option<f64> {
    let levels = Level::of(walls, Lie::along(walls));
    levels.first().map(|main| main.foot + ask.cut)
}

/// Whether all of a wall lies under the cut over its foot.
fn is_low(wall: &Wall, cut: f64) -> bool {
    wall.highest() <= cut
}

/// The points of a part as it is drawn, on the sheet. Beside round holes the mesh strays from the solid, but the
/// solid never leaves its blank.
fn drawn_points(part: &PlanPart, lie: Lie) -> impl Iterator<Item = DVec2> + '_ {
    let bounds = part.blank.bounds();
    let lines = part.mesh.edges.iter();
    let ends = lines.flat_map(|line| [line.first(), line.last()]).flatten();
    ends.map(move |at| {
        let at = at.clamp(bounds.min, bounds.max);
        lie.flat(part.frame.point_to_world(at).truncate())
    })
}

/// The walls with their outlines as drawn, from the points of their parts. One without parts lies along its base line.
fn slabs(walls: &[&Wall], lie: Lie, points: &mut HashMap<u32, Vec<DVec2>>) -> Vec<Slab> {
    let slab = |wall: &&Wall| {
        let run = lie.run(wall);
        let own = points.remove(&wall.id.0).unwrap_or_else(|| {
            let out = inward(wall) * wall.thickness();
            let corners = [wall.start, wall.end, wall.end + out, wall.start + out];
            corners.map(|at| lie.flat(at)).to_vec()
        });
        Slab::around(wall.id.0, run, own)
    };
    walls.iter().filter_map(slab).collect()
}

pub(crate) fn no_walls() -> CommandError {
    refused(
        "There are no walls, and a ground plan shows where walls stand.",
        "Es gibt keine Wände, und ein Grundriss zeigt, wo Wände stehen.",
    )
}

/// Says how many parts a plan lacks because they could not be built, if there are any.
pub(crate) fn say_unbuilt(unbuilt: usize) -> Option<Message> {
    (unbuilt > 0).then(|| {
        Message::new(
            format!("Parts that could not be built and are missing: {unbuilt}."),
            format!("Teile, die sich nicht herstellen ließen und fehlen: {unbuilt}."),
        )
    })
}

impl Session {
    fn sheet_ground_plan(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let (language, german) = self.plan_language(args);
        let requests = self.ground_plans(args, None)?;
        let said = self.said_on_no_ground_plan(args);
        // A fresh set supersedes old prints whose storey could not be established.
        let mut gone = BTreeSet::new();
        if args
            .text("storey")
            .is_none_or(|name| name.trim().is_empty())
        {
            let old = self.history.state().printed_plans.iter();
            gone.extend(
                old.filter(|(_, print)| print.superseded_by_set(german))
                    .map(|(key, _)| key.clone()),
            );
        }
        let mut outcome =
            self.print_and_forget(requests, &path, format, Print::of(args, language), gone)?;
        outcome.notes.extend(said);
        outcome.notes.extend(say_astray(&self.rooms()));
        Ok(outcome)
    }

    /// What is on none of the ground plans of all storeys. Who asks for one storey knows that the others are not there.
    pub(crate) fn said_on_no_ground_plan(&self, args: &Args) -> Option<Message> {
        let is_whole = args
            .text("storey")
            .is_none_or(|name| name.trim().is_empty());
        let has_storeys = !storeys(self.history.state()).is_empty();
        (is_whole && has_storeys)
            .then(|| self.said_without_storey(false))
            .flatten()
    }

    /// The ground plans that are asked for, each with the key of its print: that of the storey with this name, else those
    /// of the storeys in which one of the picked parts is, else all.
    pub(crate) fn ground_plans(
        &self,
        args: &Args,
        picked: Option<&[frato_timber::ElementId]>,
    ) -> Result<Vec<(String, Request)>, CommandError> {
        let (_, german) = self.plan_language(args);
        let cut = need(args.number("cut"), "cut")?;
        if !(200.0..=3000.0).contains(&cut) {
            return Err(crate::params::bad(
                "cut",
                "lies between 200 and 3000 over the floor",
                "Der Schnitt liegt zwischen 200 und 3000 über dem Fußboden",
            ));
        }
        let ask = GroundAsk {
            stage: crate::building::Stage::of(args),
            cut,
            beams: args.flag("beams") != Some(false),
            closed: false,
            metres: args.choice("units") == Some("m"),
        };
        self.in_storey(args)?;
        let only = args.text("storey").map(str::trim).filter(|n| !n.is_empty());
        let visible = self.history.state().shown_at(ask.stage);
        let all = storeys_of(&visible).into_iter();
        let all = all.map(|(name, scope)| (if german { name.de } else { name.en }, scope));
        let word = if german { "Grundriss" } else { "Ground plan" };
        let all = all
            .filter(|(name, _)| only.is_none_or(|only| is_same(name, only)))
            .filter(|(_, scope)| self.has_plan_walls(&visible, scope));
        let mut all = all.zip(1..).peekable();
        let has_walls = all.peek().is_some();
        let picked = picked.filter(|_| only.is_none());
        let requests: Vec<(String, Request)> = all
            .filter(|((_, scope), _)| {
                picked.is_none_or(|picked| {
                    let own = self.plan_scope(scope);
                    picked.iter().any(|id| own.contains(id))
                })
            })
            .map(|((name, scope), number): (_, u32)| {
                let title = format!("{word} {name}");
                let request = Request::ground(title, number.to_string(), scope, german, ask);
                (format!("ground {name}"), request)
            })
            .collect();
        if requests.is_empty() && has_walls {
            return Err(refused(
                "None of the chosen parts is in a storey with walls. With nothing chosen every storey gets its ground plan.",
                "Keins der gewählten Teile liegt in einem Geschoss mit Wänden. Ohne Auswahl bekommt jedes Geschoss seinen Grundriss.",
            ));
        }
        if requests.is_empty() {
            return Err(no_walls());
        }
        Ok(requests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_does_not_run_along_a_valley_and_back() {
        let ring = |all: &[(f64, f64)]| all.iter().map(|at| DVec2::from(*at)).collect::<Vec<_>>();
        // A wing that is 3 mm wider than the house: up its edge, 2 m along the valley at 45° into the roof, back and on
        // along the edge of the house.
        let start = [(0.0, 0.0), (10_003.0, 0.0), (10_003.0, 5000.0)];
        let end = [(10_000.0, 5003.0), (10_000.0, 12_000.0), (0.0, 12_000.0)];
        let whole = ring(&[&start[..], &[(8003.0, 7000.0)], &end].concat());
        let wanted = ring(&[start, end].concat());
        assert_eq!(without_spikes(whole), Some(wanted));
        // Nothing but such a way there and back.
        let gap = ring(&[(0.0, 0.0), (3000.0, 3000.0), (1000.0, 1000.2)]);
        assert_eq!(without_spikes(gap), None);
    }
}
