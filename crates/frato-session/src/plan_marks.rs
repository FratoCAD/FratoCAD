//! The places a house is dimensioned at on its plan: the outer edges of the walls and the openings
//! below each side view, the rafters above it, the heights that matter on its left. Nothing from the
//! inside of the framing.

use std::collections::BTreeMap;

use frato_drawing::{Blank, Direction, InnerChain, Marks, PlanPart};
use frato_geom::{DVec2, DVec3};

use crate::plan_sheets::{FEWEST, THICKEST};
use crate::wall_lines::{From, Run, Slab, across_rooms, is_open_to};

/// A purlin this close to the edge of a wall stands on it.
const NEAR_EDGE: f64 = 150.0;

/// Walls whose feet differ by less than this stand in one storey, in mm.
const ONE_STOREY: f64 = 1000.0;

/// What the dimensions know of a part apart from its body.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Own {
    pub kind: Kind,
    /// The number of its wall.
    pub wall: Option<u32>,
    /// How much of its length at both ends is a tenon or something else that lies in other timbers.
    pub hidden: (f64, f64),
    /// It belongs to no wall, floor, roof or the like.
    pub is_loose: bool,
    /// Which of the layers of boards laid one by one it is in.
    pub layer: Option<usize>,
}

impl Own {
    pub fn of(key: Option<&str>, part: &PlanPart) -> Self {
        let kind = kind_of(key);
        let first = key.and_then(|key| key.split('/').next());
        let wall = first.and_then(|step| step.strip_prefix('w')?.parse().ok());
        Self {
            kind,
            wall,
            hidden: beyond_shoulders(part),
            is_loose: key.is_none(),
            layer: None,
        }
    }
}

/// How far a timber reaches beyond its shoulders at both ends, from its finished solid: the outside of the timber as it
/// was sawn ends at the shoulder, and a tenon lies within it.
fn beyond_shoulders(part: &PlanPart) -> (f64, f64) {
    /// So near to a face a point lies on it.
    const ON_FACE: f64 = 0.1;
    let bounds = part.blank.bounds();
    let middle = bounds.centre();
    // On how many of the faces along the timber a point lies. The outside of a round one counts as two.
    let faces = |at: &DVec3| match part.blank {
        Blank::Round { diameter, .. } => {
            let out = (at.y - middle.y).hypot(at.z - middle.z);
            2 * u8::from(out >= diameter / 2.0 - ON_FACE)
        }
        Blank::Rect { .. } => {
            let on = |at: f64, low: f64, high: f64| {
                u8::from((at - low).abs() <= ON_FACE || (at - high).abs() <= ON_FACE)
            };
            on(at.y, bounds.min.y, bounds.max.y) + on(at.z, bounds.min.z, bounds.max.z)
        }
        Blank::Panel { .. } => 0,
    };
    let lines = part.mesh.edges.iter();
    let ends = lines.flat_map(|line| [line.first(), line.last()]).flatten();
    let mut found: Option<(u8, f64, f64)> = None;
    for at in ends {
        let on = faces(at);
        found = match found {
            _ if on == 0 => found,
            // Where all four edges are planed off the faces tell.
            Some((most, ..)) if on < most => found,
            Some((most, low, high)) if on == most => Some((most, low.min(at.x), high.max(at.x))),
            _ => Some((on, at.x, at.x)),
        };
    }
    found.map_or((0.0, 0.0), |(_, low, high)| {
        (low - bounds.min.x, bounds.max.x - high)
    })
}

/// What a part is for the dimensions of the whole house.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    BottomPlate,
    TopPlate,
    /// A jamb; both jambs of one opening have the same group.
    Jamb(String),
    Lintel,
    Sill,
    Rafter,
    /// The purlin at the eaves.
    EavePurlin,
    RidgePurlin,
    MiddlePurlin,
    FloorMember,
    FloorSheet,
    Other,
}

/// The kind of a part from the key it has in its construction.
fn kind_of(key: Option<&str>) -> Kind {
    let Some(key) = key else {
        return Kind::Other;
    };
    let steps: Vec<&str> = key.split('/').collect();
    let numbered = |step: Option<&&str>, letter: char| {
        step.and_then(|step| step.strip_prefix(letter))
            .is_some_and(|rest| rest.parse::<u32>().is_ok())
    };
    let last = steps.last().copied().unwrap_or_default();
    if numbered(steps.first(), 'w') && numbered(steps.get(1), 'l') {
        let opening = steps.iter().find(|step| numbered(Some(*step), 'o'));
        return match (last, opening) {
            (last, _) if last.starts_with("bottom-plate") => Kind::BottomPlate,
            (last, _) if last.starts_with("top-plate") => Kind::TopPlate,
            (last, Some(opening)) if last.starts_with("jack-") => Kind::Jamb(format!(
                "{}/{opening}",
                steps.first().copied().unwrap_or_default()
            )),
            (last, _) if last.starts_with("lintel") => Kind::Lintel,
            ("sill", _) => Kind::Sill,
            _ => Kind::Other,
        };
    }
    if numbered(steps.first(), 'f') {
        return if numbered(steps.get(1), 'a') {
            Kind::FloorSheet
        } else {
            Kind::FloorMember
        };
    }
    if numbered(steps.first(), 'r') {
        let has = |word: &str| steps.contains(&word);
        return if has("rafter") {
            Kind::Rafter
        } else if has("plate") {
            Kind::EavePurlin
        } else if has("ridge") {
            Kind::RidgePurlin
        } else if has("purlin") {
            Kind::MiddlePurlin
        } else {
            Kind::Other
        };
    }
    Kind::Other
}

/// Where one looks from, and what lies right and up.
struct Look {
    right: DVec3,
    up: DVec3,
    toward: DVec3,
}

fn look_of(direction: Direction) -> Option<Look> {
    let (right, up) = match direction {
        Direction::Front => (DVec3::X, DVec3::Z),
        Direction::Back => (DVec3::NEG_X, DVec3::Z),
        Direction::Left => (DVec3::NEG_Y, DVec3::Z),
        Direction::Right => (DVec3::Y, DVec3::Z),
        Direction::Top => (DVec3::X, DVec3::Y),
        _ => return None,
    };
    Some(Look {
        right,
        up,
        toward: right.cross(up),
    })
}

/// The corners of a part in the world, without so much at both ends.
fn corners(part: &PlanPart, hidden: (f64, f64)) -> impl Iterator<Item = DVec3> + '_ {
    let bounds = part.blank.bounds();
    let (min, max) = (
        bounds.min + DVec3::X * hidden.0,
        bounds.max - DVec3::X * hidden.1,
    );
    (0..8_u8).map(move |i| {
        let pick = |bit: u8, low: f64, high: f64| if i & bit == 0 { low } else { high };
        let local = DVec3::new(
            pick(1, min.x, max.x),
            pick(2, min.y, max.y),
            pick(4, min.z, max.z),
        );
        part.frame.point_to_world(local)
    })
}

fn span(part: &PlanPart, axis: DVec3) -> (f64, f64) {
    shown_span(part, (0.0, 0.0), axis)
}

fn shown_span(part: &PlanPart, hidden: (f64, f64), axis: DVec3) -> (f64, f64) {
    corners(part, hidden).fold((f64::MAX, f64::MIN), |(low, high), corner| {
        let at = corner.dot(axis);
        (low.min(at), high.max(at))
    })
}

/// The walls of a storey in a plan whose right and up are given, by their lower plates.
fn slabs(parts: &[PlanPart], owns: &[Own], (right, up): (DVec3, DVec3), foot: f64) -> Vec<Slab> {
    let mut found: Vec<(u32, Run, Vec<DVec2>)> = Vec::new();
    for (part, own) in parts.iter().zip(owns) {
        let (Kind::BottomPlate, Some(wall)) = (&own.kind, own.wall) else {
            continue;
        };
        if (span(part, DVec3::Z).0 - foot).abs() >= ONE_STOREY {
            continue;
        }
        let run = match [right, up].map(|axis| part.frame.x().dot(axis).abs() > 1.0 - 1e-6) {
            [true, _] => Run::Level,
            [_, true] => Run::Upright,
            _ => Run::Askew,
        };
        let points = corners(part, (0.0, 0.0));
        let points = points.map(|at| DVec2::new(at.dot(right), at.dot(up)));
        match found.iter_mut().find(|(known, ..)| *known == wall) {
            Some((.., all)) => all.extend(points),
            None => found.push((wall, run, points.collect())),
        }
    }
    let found = found.into_iter();
    found
        .filter_map(|(wall, run, points)| Slab::around(wall, run, points))
        .collect()
}

fn centroid(part: &PlanPart) -> DVec3 {
    let (sum, count) = corners(part, (0.0, 0.0))
        .fold((DVec3::ZERO, 0.0), |(sum, count), p| (sum + p, count + 1.0));
    sum / f64::max(count, 1.0)
}

/// The lowest and the highest of the spans of the parts along an axis.
fn hull<'a>(parts: impl Iterator<Item = &'a PlanPart>, axis: DVec3) -> Option<(f64, f64)> {
    parts
        .map(|part| span(part, axis))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

fn of_kind<'a>(
    parts: &'a [PlanPart],
    owns: &'a [Own],
    kind: &'a Kind,
) -> impl Iterator<Item = &'a PlanPart> {
    parts
        .iter()
        .zip(owns)
        .filter(move |(_, own)| own.kind == *kind)
        .map(|(part, _)| part)
}

fn matching<'a>(
    parts: &'a [PlanPart],
    owns: &'a [Own],
    wanted: fn(&Kind) -> bool,
) -> impl Iterator<Item = &'a PlanPart> {
    parts
        .iter()
        .zip(owns)
        .filter(move |(_, own)| wanted(&own.kind))
        .map(|(part, _)| part)
}

/// The marks of one view of a house, if it has walls or posts to measure.
pub(crate) fn marks_for(direction: Direction, parts: &[PlanPart], owns: &[Own]) -> Option<Marks> {
    let look = look_of(direction)?;
    if !owns.iter().any(|own| own.kind == Kind::BottomPlate) {
        return frame_marks(&look, direction, parts, owns);
    }
    let mut marks = wall_marks(&look, direction, parts, owns)?;
    add_loose(&mut marks, &look, direction, parts, owns);
    Some(marks)
}

/// The places that the walls, floors and roofs give.
fn wall_marks(
    look: &Look,
    direction: Direction,
    parts: &[PlanPart],
    owns: &[Own],
) -> Option<Marks> {
    let of = |kind: &'static Kind| of_kind(parts, owns, kind);
    let all = |wanted: fn(&Kind) -> bool| matching(parts, owns, wanted);
    let plates: Vec<&PlanPart> = of(&Kind::BottomPlate).collect();
    let foot = |part: &PlanPart| span(part, DVec3::Z).0;
    let walls_right = hull(plates.iter().copied(), look.right)?;
    // Rafters that stand square to the view have one place along it.
    let rafters: Vec<f64> = of(&Kind::Rafter)
        .filter(|part| part.frame.x().dot(look.right).abs() < 0.3)
        .map(|part| centroid(part).dot(look.right))
        .collect();
    if direction == Direction::Top {
        let purlins = all(|kind| {
            matches!(
                kind,
                Kind::EavePurlin | Kind::RidgePurlin | Kind::MiddlePurlin
            )
        })
        .map(|part| centroid(part).dot(look.up));
        let walls_up = hull(plates.iter().copied(), look.up)?;
        // The edge of the wall is left out where a purlin lies on it: 60 mm are no dimension.
        let purlins: Vec<f64> = purlins.collect();
        let free = |edge: f64| purlins.iter().all(|at| (at - edge).abs() > NEAR_EDGE);
        let mut beside: Vec<f64> = [walls_up.0, walls_up.1]
            .into_iter()
            .filter(|edge| free(*edge))
            .collect();
        beside.extend(purlins.iter().copied());
        return Some(Marks {
            below: vec![walls_right.0, walls_right.1],
            above: rafters,
            beside,
            inside: rooms(look, parts, owns),
            below_edges: true,
            above_edges: true,
            beside_edges: true,
            ..Marks::default()
        });
    }
    // Openings of the walls that somebody sees from there: from jamb to jamb. An inner wall behind the front
    // has its places in the ground plan.
    let feet = |wall: u32| {
        let own = parts.iter().zip(owns);
        let own = own.filter(|(_, own)| own.kind == Kind::BottomPlate && own.wall == Some(wall));
        own.map(|(part, _)| foot(part)).reduce(f64::min)
    };
    let mut storeys: Vec<(u32, Vec<Slab>)> = Vec::new();
    for wall in owns.iter().filter_map(|own| own.wall) {
        if let (false, Some(foot)) = (storeys.iter().any(|(id, _)| *id == wall), feet(wall)) {
            storeys.push((wall, slabs(parts, owns, (look.right, -look.toward), foot)));
        }
    }
    let is_seen = |wall: Option<u32>, at: f64| {
        let own = storeys.iter().find(|(id, _)| Some(*id) == wall);
        own.is_some_and(|(wall, slabs)| is_open_to(From::Below, slabs, *wall, at))
    };
    let mut below = vec![walls_right.0, walls_right.1];
    let mut groups: Vec<(&str, Option<u32>, Vec<&PlanPart>)> = Vec::new();
    for (part, own) in parts.iter().zip(owns) {
        let Kind::Jamb(group) = &own.kind else {
            continue;
        };
        match groups.iter_mut().find(|(known, ..)| known == group) {
            Some((.., members)) => members.push(part),
            None => groups.push((group, own.wall, vec![part])),
        }
    }
    for (_, wall, members) in &groups {
        let [first, second] = members.as_slice() else {
            continue;
        };
        let apart = centroid(second) - centroid(first);
        let middle = (centroid(first) + centroid(second)) / 2.0;
        if apart.dot(look.toward).abs() > 0.2 * apart.length()
            || !is_seen(*wall, middle.dot(look.right))
        {
            continue;
        }
        let (left, right) = if apart.dot(look.right) > 0.0 {
            (first, second)
        } else {
            (second, first)
        };
        below.push(span(left, look.right).1);
        below.push(span(right, look.right).0);
    }
    // Heights: the sills and lintels of the near walls, the top of the wall plates, a floor, the
    // eaves and the ridge.
    let facing = |kind: &'static Kind| {
        let own = parts
            .iter()
            .zip(owns)
            .filter(move |(_, own)| own.kind == *kind);
        own.filter(|(part, own)| {
            part.frame.x().dot(look.toward).abs() < 0.3
                && is_seen(own.wall, centroid(part).dot(look.right))
        })
        .map(|(part, _)| part)
    };
    let mut heights: Vec<f64> = Vec::new();
    heights.extend(facing(&Kind::Sill).map(|part| span(part, look.up).1));
    heights.extend(facing(&Kind::Lintel).map(|part| span(part, look.up).0));
    heights.extend(
        of(&Kind::TopPlate)
            .map(|part| span(part, look.up).1)
            .reduce(f64::max),
    );
    heights.extend(hull(of(&Kind::FloorMember), look.up).map(|(low, _)| low));
    heights.extend(
        hull(
            all(|kind| matches!(kind, Kind::FloorMember | Kind::FloorSheet)),
            look.up,
        )
        .map(|(_, high)| high),
    );
    heights.extend(
        of(&Kind::EavePurlin)
            .map(|part| span(part, look.up).1)
            .reduce(f64::max),
    );
    heights.extend(
        of(&Kind::RidgePurlin)
            .map(|part| span(part, look.up).1)
            .reduce(f64::max),
    );
    Some(Marks {
        below,
        above: rafters,
        beside: heights,
        above_edges: true,
        beside_running: true,
        ..Marks::default()
    })
}

/// The dimension lines inside a house seen from above, if its walls are open to the viewer.
fn rooms(look: &Look, parts: &[PlanPart], owns: &[Own]) -> Vec<InnerChain> {
    let covers = |own: &Own| {
        matches!(
            own.kind,
            Kind::FloorMember
                | Kind::FloorSheet
                | Kind::Rafter
                | Kind::EavePurlin
                | Kind::RidgePurlin
                | Kind::MiddlePurlin
        )
    };
    let feet = of_kind(parts, owns, &Kind::BottomPlate).map(|part| span(part, look.toward).0);
    let (low, high) = feet.fold((f64::MAX, f64::MIN), |(low, high), foot| {
        (low.min(foot), high.max(foot))
    });
    if owns.iter().any(covers) || high - low >= ONE_STOREY {
        return Vec::new();
    }
    across_rooms(&slabs(parts, owns, (look.right, look.up), low), &[])
}

/// A rafter is longer than this.
const RAFTER: f64 = 2000.0;
/// A post stands upright and is longer than this.
const POST: f64 = 1000.0;
/// What rises by less than this over its length lies level, in a row of rafters: one in a hundred.
const RISES: f64 = 0.01;
/// So many timbers side by side are a row of rafters, whatever their length.
const ROW: usize = 3;
/// Two places nearer than this are one, in mm.
const ONE_PLACE: f64 = 0.5;
/// What lies this near to a line is in it, in mm.
const IN_LINE: f64 = 5.0;
/// Of more equal boards than this only the lowest and the highest edge count.
const MOST_IN_LINE: usize = 200;
/// A horizontal direction with more than this of both axes is askew to the views of a house.
const ASKEW: f64 = 0.01;

type Timber<'a> = (&'a PlanPart, &'a Own);

/// How steep a timber is: 0 for a level one, 1 for an upright one.
fn slope(part: &PlanPart) -> f64 {
    part.frame.x().dot(DVec3::Z).abs()
}

fn is_level(part: &PlanPart) -> bool {
    slope(part) < 0.1
}

fn is_post(part: &PlanPart) -> bool {
    let (foot, top) = span(part, DVec3::Z);
    slope(part) > 0.95 && top - foot > POST
}

/// The places of timbers that stand by themselves.
struct Standing {
    /// The axes of the posts, to the right and up the view.
    axes: [Vec<f64>; 2],
    rafters: Vec<f64>,
    heights: Vec<f64>,
}

/// The posts by their axes, the rafters in a chain of their own, the heights of the posts and of what lies level.
/// Timbers are told apart by how they stand.
fn standing(look: &Look, timbers: &[Timber<'_>]) -> Standing {
    let posts = timbers.iter().filter(|(part, _)| is_post(part));
    let posts: Vec<Timber<'_>> = posts.copied().collect();
    // Braces slant too, but are short.
    let long = |part: &PlanPart| {
        let size = part.blank.bounds().max - part.blank.bounds().min;
        size.x > RAFTER
    };
    let slanting = |part: &PlanPart| (0.2..0.95).contains(&slope(part)) && long(part);
    let axes = [look.right, look.up].map(|axis| -> Vec<f64> {
        let axes = posts.iter().map(|(part, _)| centroid(part).dot(axis));
        axes.collect()
    });
    let mut rafters: Vec<f64> = timbers
        .iter()
        .map(|(part, _)| *part)
        .filter(|part| slanting(part))
        .filter(|part| part.frame.x().dot(look.right).abs() < 0.3)
        .map(|part| centroid(part).dot(look.right))
        .collect();
    for at in rows_of_rafters(look, timbers, &axes[0]) {
        if !is_among(&rafters, at) {
            rafters.push(at);
        }
    }
    // A post ends at its shoulder, not with the tip of its tenon.
    let shown = |(part, own): &Timber<'_>| shown_span(part, own.hidden, look.up).1;
    let mut heights: Vec<f64> = posts.iter().map(shown).collect();
    let level = timbers.iter().map(|(part, _)| *part);
    heights.extend(level_heights(look, level.filter(|part| is_level(part))));
    Standing {
        axes,
        rafters,
        heights,
    }
}

fn is_among(places: &[f64], at: f64) -> bool {
    places.iter().any(|known| (known - at).abs() < ONE_PLACE)
}

/// The upper edges of timbers that lie level. Boards and battens of one kind in a row, whatever their distance, have
/// only their lowest and their highest edge, as a layer has.
fn level_heights<'a>(look: &Look, timbers: impl Iterator<Item = &'a PlanPart>) -> Vec<f64> {
    /// Its place across its length, and its edges.
    type Laid = (DVec2, (f64, f64));
    let mut heights = Vec::new();
    let mut kinds: Vec<([f64; 2], DVec3, Vec<Laid>)> = Vec::new();
    for part in timbers {
        let bounds = part.blank.bounds();
        let size = bounds.max - bounds.min;
        let size = [size.y.min(size.z), size.y.max(size.z)];
        let edges = span(part, look.up);
        if size[0] > THICKEST || !matches!(part.blank, Blank::Rect { .. }) {
            heights.push(edges.1);
            continue;
        }
        let along = part.frame.x();
        let is_like = |own: &([f64; 2], DVec3, Vec<Laid>)| {
            let is_same = own.0.iter().zip(size).all(|(a, b)| (a - b).abs() < 0.1);
            is_same && own.1.dot(along).abs() > 1.0 - 1e-6
        };
        let index = kinds.iter().position(is_like).unwrap_or_else(|| {
            kinds.push((size, along, Vec::new()));
            kinds.len() - 1
        });
        if let Some((_, along, row)) = kinds.get_mut(index) {
            let middle = centroid(part);
            let at = DVec2::new(middle.dot(along.cross(DVec3::Z)), middle.dot(DVec3::Z));
            // Those that go on behind each other are one.
            if row.len() > MOST_IN_LINE || !row.iter().any(|own| own.0.distance(at) < ONE_PLACE) {
                row.push((at, edges));
            }
        }
    }
    let ends = |row: &mut dyn Iterator<Item = &Laid>| {
        row.fold((f64::MAX, f64::MIN), |all, (_, own)| {
            (all.0.min(own.0), all.1.max(own.1))
        })
    };
    for (_, _, mut row) in kinds {
        if row.len() > MOST_IN_LINE {
            heights.extend(<[f64; 2]>::from(ends(&mut row.iter())));
            continue;
        }
        while let Some(first) = row.pop() {
            let is_in = |way: DVec2, own: &Laid| way.perp_dot(own.0 - first.0).abs() < IN_LINE;
            let ways = row
                .iter()
                .filter_map(|own| (own.0 - first.0).try_normalize());
            let ways = ways.map(|way| (row.iter().filter(|own| is_in(way, own)).count(), way));
            match ways.max_by_key(|(count, _)| *count) {
                Some((count, way)) if count + 1 >= FEWEST => {
                    let line = row.iter().filter(|own| is_in(way, own));
                    let own = ends(&mut line.chain([&first]));
                    heights.extend(<[f64; 2]>::from(own));
                    row.retain(|own| !is_in(way, own));
                }
                _ => heights.push(first.1.1),
            }
        }
    }
    heights
}

/// Three or more loose timbers side by side, seen along them: the rafters of a roof drawn by hand, also of one with
/// little pitch or short ones, and joists that lie at one height. Short slanting ones at the posts are braces, and what
/// lies level over the posts has their places.
fn rows_of_rafters(look: &Look, timbers: &[Timber<'_>], posts: &[f64]) -> Vec<f64> {
    /// Its direction, the height of level ones, and where each is and how long.
    type Row = (DVec3, Option<f64>, Vec<(f64, f64)>);
    let mut rows: Vec<Row> = Vec::new();
    for (part, own) in timbers {
        let along = part.frame.x();
        let is_one = own.is_loose
            && !matches!(part.blank, Blank::Panel { .. })
            && slope(part) < 0.95
            && along.dot(look.right).abs() < 0.3;
        if !is_one {
            continue;
        }
        let height = (slope(part) < RISES).then(|| span(part, DVec3::Z).1);
        let up = if height.is_some() {
            along.x + along.y
        } else {
            along.z
        };
        let along = if up < 0.0 { -along } else { along };
        let at = centroid(part).dot(look.right);
        let bounds = part.blank.bounds();
        let length = bounds.max.x - bounds.min.x;
        let is_like = |row: &&mut Row| {
            let is_level = match (row.1, height) {
                (Some(a), Some(b)) => (a - b).abs() < ONE_PLACE,
                (a, b) => a.is_none() && b.is_none(),
            };
            is_level && row.0.dot(along) > 1.0 - 1e-6
        };
        match rows.iter_mut().find(is_like) {
            Some((.., row)) => row.push((at, length)),
            None => rows.push((along, height, vec![(at, length)])),
        }
    }
    let mut found: Vec<f64> = Vec::new();
    for (_, height, mut row) in rows {
        if height.is_some() {
            if row.iter().all(|(at, _)| is_among(posts, *at)) {
                continue;
            }
        } else {
            row.retain(|(at, length)| *length > RAFTER || !is_among(posts, *at));
        }
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        row.dedup_by(|a, b| (a.0 - b.0).abs() < ONE_PLACE);
        if row.len() >= ROW {
            found.extend(row.into_iter().map(|(at, _)| at));
        }
    }
    found
}

/// The lowest and the highest edge of every layer of boards.
fn layer_heights(look: &Look, parts: &[PlanPart], owns: &[Own]) -> Vec<f64> {
    let mut layers: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
    for (part, own) in parts.iter().zip(owns) {
        if let Some(layer) = own.layer {
            let (low, high) = span(part, look.up);
            let ends = layers.entry(layer).or_insert((low, high));
            *ends = (ends.0.min(low), ends.1.max(high));
        }
    }
    layers.into_values().flat_map(<[f64; 2]>::from).collect()
}

/// The marks of a frame without walls, such as a hall of posts, tie beams and rafters.
fn frame_marks(
    look: &Look,
    direction: Direction,
    parts: &[PlanPart],
    owns: &[Own],
) -> Option<Marks> {
    let timbers: Vec<Timber<'_>> = parts
        .iter()
        .zip(owns)
        .filter(|(_, own)| own.layer.is_none() && matches!(own.kind, Kind::Other | Kind::Rafter))
        .collect();
    let own = standing(look, &timbers);
    let [across, along] = own.axes;
    if across.is_empty() {
        return None;
    }
    // Beside walls the posts have the further lines, and so have the rafters that no roof made.
    let is_of_roof = timbers.iter().any(|(_, own)| own.kind == Kind::Rafter);
    let is_further = [true, !is_of_roof, true];
    if direction == Direction::Top {
        return Some(Marks {
            below: across,
            above: own.rafters,
            beside: along,
            below_edges: true,
            above_edges: true,
            beside_edges: true,
            is_further,
            ..Marks::default()
        });
    }
    let mut heights = own.heights;
    heights.extend(layer_heights(look, parts, owns));
    Some(Marks {
        below: across,
        above: own.rafters,
        beside: heights,
        above_edges: true,
        beside_running: true,
        is_further,
        ..Marks::default()
    })
}

fn loose<'a>(parts: &'a [PlanPart], owns: &'a [Own]) -> Vec<Timber<'a>> {
    let own = parts.iter().zip(owns);
    own.filter(|(_, own)| own.is_loose && own.layer.is_none())
        .collect()
}

/// Adds the places of the timbers that belong to no construction, as they stand on the plan of a frame without walls.
/// The walls keep their lines, and those of the loose timbers go behind them.
fn add_loose(
    marks: &mut Marks,
    look: &Look,
    direction: Direction,
    parts: &[PlanPart],
    owns: &[Own],
) {
    let own = standing(look, &loose(parts, owns));
    let whose = |test: &dyn Fn(&PlanPart) -> bool| -> Vec<usize> {
        let all = parts.iter().zip(owns).enumerate();
        let all = all.filter(|(_, (_, own))| own.is_loose && own.layer.is_none());
        all.filter(|(_, (part, _))| test(part))
            .map(|(index, _)| index)
            .collect()
    };
    let posts = whose(&is_post);
    let rafters = whose(&|part| gives_distance(look, part, &own.rafters));
    let [across, along] = own.axes;
    marks.further = [across, own.rafters, Vec::new()];
    marks.further_parts = [posts.clone(), rafters, Vec::new()];
    if direction == Direction::Top {
        marks.further[2] = along;
        marks.further_parts[2] = posts;
    } else {
        let heights = own.heights.into_iter();
        marks.further[2] = heights.chain(layer_heights(look, parts, owns)).collect();
        let level = parts.iter().zip(owns).enumerate();
        let level = level.filter(|(_, (part, own))| {
            own.layer.is_some() || own.is_loose && (is_post(part) || is_level(part))
        });
        marks.further_parts[2] = level.map(|(index, _)| index).collect();
    }
}

/// Whether a timber is one of those whose distances these are.
fn gives_distance(look: &Look, part: &PlanPart, rafters: &[f64]) -> bool {
    !is_post(part)
        && part.frame.x().dot(look.right).abs() < 0.3
        && is_among(rafters, centroid(part).dot(look.right))
}

/// The rafters drawn by hand in a building without posts and walls, which is dimensioned by all its parts.
pub(crate) fn rafters_by_hand(
    direction: Direction,
    parts: &[PlanPart],
    owns: &[Own],
) -> Option<Marks> {
    let above = rows_of_rafters(&look_of(direction)?, &loose(parts, owns), &[]);
    (!above.is_empty()).then(|| Marks {
        above,
        above_edges: true,
        is_further: [false, true, false],
        ..Marks::default()
    })
}

/// The loose timbers that get neither a place nor an angle in any of the views from the side in which [`marks_for`]
/// chooses the places, by their places among the parts.
pub(crate) fn without_place(parts: &[PlanPart], owns: &[Own]) -> Vec<usize> {
    let sides = [
        Direction::Front,
        Direction::Right,
        Direction::Back,
        Direction::Left,
    ];
    let looks: Vec<Look> = sides.into_iter().filter_map(look_of).collect();
    let all = loose(parts, owns);
    let rafters = looks
        .iter()
        .map(|look| (look, standing(look, &all).rafters));
    let rafters: Vec<(&Look, Vec<f64>)> = rafters.collect();
    let has_place = |part: &PlanPart| {
        let is_beam = !matches!(part.blank, Blank::Panel { .. });
        let bounds = part.blank.bounds();
        let length = bounds.max.x - bounds.min.x;
        is_post(part)
            || is_level(part)
            || rafters.iter().any(|(look, rafters)| {
                let has_angle =
                    is_beam && (part.frame.x().dot(look.toward) * length).abs() < ONE_PLACE;
                has_angle && slope(part) < 0.95 || gives_distance(look, part, rafters)
            })
    };
    let own = parts.iter().zip(owns).enumerate();
    let own = own.filter(|(_, (_, own))| own.is_loose && own.layer.is_none());
    own.filter(|(_, (part, _))| !has_place(part))
        .map(|(index, _)| index)
        .collect()
}

/// Whether loose timbers whose distances stand on the sheet are askew to all views from the side, which then show these
/// shortened: posts one behind the other in an askew frame, or rafters that run askew. What only has a height, such as a
/// dragon tie, shortens nothing.
pub(crate) fn stands_askew(parts: &[PlanPart], owns: &[Own]) -> bool {
    /// So far beside the middle of a timber or of a post the next post still belongs to it.
    const BESIDE: f64 = 50.0;
    let all = loose(parts, owns);
    let askew = |way: DVec3| {
        let flat = way.truncate().try_normalize()?;
        (flat.x.abs().min(flat.y.abs()) > ASKEW).then_some(flat)
    };
    let posts = all
        .iter()
        .map(|(part, _)| *part)
        .filter(|part| is_post(part));
    let posts: Vec<(&PlanPart, DVec2)> = posts
        .map(|part| (part, centroid(part).truncate()))
        .collect();
    let is_beside = |from: DVec2, way: DVec2, at: DVec2| way.perp_dot(at - from).abs() < BESIDE;
    let of_posts = posts.iter().any(|(part, from)| {
        let ways = [part.frame.y(), part.frame.z()];
        ways.into_iter().filter_map(askew).any(|way| {
            let mut others = posts.iter().filter(|(_, at)| at.distance(*from) > BESIDE);
            others.any(|(_, at)| is_beside(*from, way, *at))
        })
    });
    let of_beams = all.iter().any(|(part, _)| {
        let Some(way) = askew(part.frame.x()).filter(|_| is_level(part)) else {
            return false;
        };
        let bounds = part.blank.bounds();
        let half = (bounds.max.x - bounds.min.x) / 2.0 + BESIDE;
        let from = centroid(part).truncate();
        let on_it = posts.iter().map(|(_, at)| *at);
        let on_it = on_it.filter(|at| is_beside(from, way, *at) && at.distance(from) < half);
        on_it.take(2).count() == 2
    });
    let sides = [Direction::Front, Direction::Right];
    let mut looks = sides.into_iter().filter_map(look_of);
    of_posts
        || of_beams
        || looks.any(|look| {
            let rafters = standing(&look, &all).rafters;
            let mut own = all.iter().map(|(part, _)| *part);
            own.any(|part| askew(part.frame.x()).is_some() && gives_distance(&look, part, &rafters))
        })
}
