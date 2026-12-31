//! The timber beside the bottom plate that holds a wall on its floor: where it lies, what ends it and how its pieces are
//! named. Specification: `docs/specs/element-screws.md`, section 11.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, number, plural};
use frato_floor::Opening;
use frato_geom::{Convex, DVec2, DVec3, Frame};
use frato_materials::{Filling, Materials};
use frato_timber::{Element, ElementId, ModelError, Section};
use frato_wall::{
    FootBatten, JunctionKind, LayerRole, Member, MemberRole, Situation, Stand, StandPart, Wall,
    WallId, WallOutput, WallSet, footprint,
};

use crate::boards::short;
use crate::carved::seen_between;
use crate::checks::{Finding, Severity};
use crate::constructions::Constructions;
use crate::detail_groups::situation_key;
use crate::doc::Doc;
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::recipe::{BuiltPart, Numbers, Plans, Recipe, renumber};
use crate::screw_remarks::{at_least, at_most};
use crate::screw_wants::Want;
use crate::specs::t;
use crate::stacking::crossings;
use crate::stair_plan::StairPlan;
use crate::stairs::stairs_of;
use crate::storey_lap::on_walls;
use crate::wall_outline::inside;
use crate::wall_plan::{WallPlan, direction, inward};
use crate::walls::{plans_of, walls_mut, walls_of};

/// The second step of the keys of these timbers.
const WORD: &str = "foot-batten";
/// What only touches is in nobody's way.
const TOUCH: f64 = 0.5;
/// Pieces of a plate and edges of gaps that are no further apart than this meet.
const MEETS: f64 = 1.0;
/// A floor further than this above or below the foot of a wall is none that it stands on.
const MOST_APART: f64 = 105.0;
/// How far a plate may go on beyond the ends of the base line of its wall, at a corner that sticks out into the room.
const BEYOND: f64 = 1000.0;
/// Foil and felt are no thicker. What is thicker and makes no parts is insulation or air.
const FOIL: f64 = 5.0;
/// On so short a stretch the edge of a floor crosses the side of the timber and does not run along it.
const SKEW: f64 = 5.0;
/// Next to the side of the timber, but not on it.
const EXACT: f64 = 1e-3;
/// More places along a wall than this are nobody's work.
const MOST_PLACES: usize = 1000;
/// Most walls that a remark names.
const MOST_NAMED: usize = 5;

type Range = (f64, f64);

// ---- what lies between the timber and the framing ----

/// How deep in the wall its framing lies with the first sheet on each side, counted from the base line. A sheet that begins
/// above `top` is not beside the timber. Without a framing there is nothing to be beside.
fn body(wall: &Wall, top: f64) -> Option<Range> {
    let layers = &wall.layers;
    let framing = layers
        .iter()
        .position(|own| own.role == LayerRole::Framing)?;
    let near: f64 = layers.iter().take(framing).map(|own| own.thickness).sum();
    let far = near + layers.get(framing)?.thickness;
    let sheet = |places: &mut dyn Iterator<Item = usize>| -> f64 {
        let mut behind = 0.0;
        for place in places {
            let Some(layer) = layers.get(place) else {
                break;
            };
            match layer.role {
                LayerRole::Membrane => behind += layer.thickness,
                LayerRole::Panel | LayerRole::Boards if wall.offsets(place).0 < top => {
                    return behind + layer.thickness;
                }
                _ => break,
            }
        }
        0.0
    };
    Some((
        near - sheet(&mut (0..framing).rev()),
        far + sheet(&mut (framing + 1..layers.len())),
    ))
}

/// The strip of floor beside a wall in which the timber lies.
#[derive(Debug, Clone, Copy)]
struct Strip {
    start: DVec2,
    along: DVec2,
    /// Away from the wall, into the room.
    room: DVec2,
    /// From the base line to the side that lies against the wall, towards the room.
    face: f64,
    width: f64,
}

impl Strip {
    fn of(wall: &Wall, rule: &FootBatten, top: f64) -> Option<Self> {
        Some(Self {
            start: wall.start,
            along: direction(wall),
            room: -inward(wall),
            face: -body(wall, top)?.0,
            width: rule.width,
        })
    }

    fn point(&self, along: f64, away: f64) -> DVec2 {
        self.start + self.along * along + self.room * (self.face + away)
    }

    fn ring(&self, (from, to): Range) -> [DVec2; 4] {
        let width = self.width;
        [(from, 0.0), (to, 0.0), (to, width), (from, width)].map(|(x, y)| self.point(x, y))
    }

    /// How far along the wall a point is, and how far away from the side at the wall.
    fn local(&self, point: DVec2) -> DVec2 {
        let own = point - self.start;
        DVec2::new(own.dot(self.along), own.dot(self.room) - self.face)
    }

    /// From where to where along the wall a convex outline is in the way.
    fn blocked(&self, ring: &[DVec2]) -> Option<Range> {
        let ring: Vec<DVec2> = ring.iter().map(|point| self.local(*point)).collect();
        let within = |slack: f64| -> Option<Range> {
            let ring = above(&ring, |point| point.y - slack);
            let ring = above(&ring, |point| self.width - slack - point.y);
            let from = ring.iter().map(|point| point.x).reduce(f64::min)?;
            let to = ring.iter().map(|point| point.x).reduce(f64::max)?;
            Some((from, to))
        };
        // What only touches does not count. What does is in the way as far as it goes: at a slant that is more.
        let (from, to) = within(TOUCH)?;
        (to - from > TOUCH).then(|| within(0.0)).flatten()
    }
}

/// What of a convex outline lies where the measure is not negative.
fn above(ring: &[DVec2], measure: impl Fn(DVec2) -> f64) -> Vec<DVec2> {
    let nexts = ring.iter().cycle().skip(1);
    let mut out = Vec::with_capacity(ring.len() + 1);
    for (one, next) in ring.iter().zip(nexts) {
        let (a, b) = (measure(*one), measure(*next));
        if a >= 0.0 {
            out.push(*one);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            out.push(*one + (*next - *one) * (a / (a - b)));
        }
    }
    out
}

// ---- what is around the walls ----

/// The height of the raw floor: the last of the sheets and boards that lie on the joists and on each other, or the joists.
/// A foil between them is no gap; insulation, screed, dry screed and covering end it.
fn raw_top(floor: &FloorPlan, at: DVec2) -> f64 {
    let joists = floor.height_at(Surface::Joists, at);
    let table = Materials::default();
    let (mut behind, mut raw) = (0.0, 0.0);
    for layer in &floor.above {
        behind += layer.thickness;
        let filling = table.look(&layer.material).filling;
        let carries = match filling {
            Filling::Timber | Filling::Glued | Filling::Sheet | Filling::Other => true,
            Filling::Insulation => false,
            // Whatever is the first on the joists is what one walks on.
            _ => raw == 0.0,
        };
        match layer.role {
            LayerRole::Membrane if layer.thickness <= FOIL => {}
            LayerRole::Panel | LayerRole::Boards if carries => raw = behind,
            _ => break,
        }
    }
    joists + raw * floor.factor()
}

/// Whether a floor of timber lies directly below this place.
pub(crate) fn has_floor(constructions: &Constructions, place: DVec3) -> bool {
    let mut floors = constructions.iter().filter_map(|own| match &own.recipe {
        Recipe::Floor(floor) => Some(floor),
        _ => None,
    });
    floors.any(|floor| {
        (raw_top(floor, place.truncate()) - place.z).abs() < MEETS
            && inside(&floor.corners, place.truncate())
    })
}

fn hole(opening: &Opening) -> [DVec2; 4] {
    let along = opening.along.normalize_or(DVec2::X);
    let x = along * (opening.length / 2.0 + opening.clear);
    let y = along.perp() * (opening.width / 2.0 + opening.clear);
    let middle = opening.middle;
    [
        middle - x - y,
        middle + x - y,
        middle + x + y,
        middle - x + y,
    ]
}

/// The parts of the stairs that may lie in the room of such a timber, with their heights in the world.
struct Steps {
    stair: u32,
    parts: Vec<(Convex, Frame, Range)>,
}

impl Steps {
    /// One that cannot be built says so itself. Its posts and railing go on above the upper floor.
    fn of(stair: &StairPlan) -> Self {
        let parts = stair.build().map(|built| built.parts).unwrap_or_default();
        let parts = parts.iter().filter_map(|part| {
            let own = part.element.own_bounds()?;
            let body = Convex::block(own.min, own.max)?;
            let frame = part.element.frame;
            let heights = body
                .corners()
                .iter()
                .map(|own| frame.point_to_world(*own).z);
            let heights = heights.fold((f64::MAX, f64::MIN), |all, z| (all.0.min(z), all.1.max(z)));
            Some((body, frame, heights))
        });
        Self {
            stair: stair.number,
            parts: parts.collect(),
        }
    }

    /// Their outlines between two heights.
    fn rings(&self, (low, high): Range) -> impl Iterator<Item = Vec<DVec2>> {
        let parts = self.parts.iter();
        let parts = parts.filter(move |(_, _, own)| own.0 < high && own.1 > low);
        let rings = parts.map(move |(body, frame, _)| seen_between(body, frame, [low, high]));
        rings.filter(|ring| ring.len() > 2)
    }
}

/// The floors along the strip beside a wall: from where to where one height carries the whole width of the timber. By a
/// rule for any place that is also where there is none, at the foot of the wall.
fn floor_parts(floors: &[&FloorPlan], wall: &Wall, rule: &FootBatten) -> Option<Vec<StandPart>> {
    let strip = Strip::of(wall, rule, rule.height)?;
    let raw: Vec<(f64, &FloorPlan)> = floors
        .iter()
        .map(|floor| (raw_top(floor, wall.start) - wall.base, *floor))
        .collect();
    let (from, to) = (-BEYOND, wall.length() + BEYOND);
    let depths = [EXACT, TOUCH, rule.width - TOUCH, rule.width - EXACT];
    let mut places = vec![from, to];
    for (_, floor) in &raw {
        let lines = depths.map(|depth| (strip.point(from, depth), strip.point(to, depth)));
        let crossings = lines
            .iter()
            .flat_map(|(a, b)| crossings(&floor.corners, *a, *b));
        places.extend(crossings.map(|share| from + (to - from) * share));
        let corners = floor.corners.iter().map(|own| strip.local(*own));
        let corners = corners.filter(|own| own.y > 0.0 && own.y < rule.width);
        places.extend(corners.map(|own| own.x));
    }
    places.retain(|own| (from..=to).contains(own));
    places.sort_by(f64::total_cmp);
    let mut out: Vec<StandPart> = Vec::new();
    // The floor of the last part, if one carries it.
    let mut last: Option<u32> = None;
    for (from, to) in places.iter().copied().zip(places.iter().copied().skip(1)) {
        if to - from < 1e-3 {
            continue;
        }
        // A floor that ends crooked along one side of the timber still carries it. One that crosses it ends it at the side.
        let edge = if to - from < SKEW { EXACT } else { TOUCH };
        let points = [edge, rule.width / 2.0, rule.width - edge]
            .map(|depth| strip.point(f64::midpoint(from, to), depth));
        let highest = |point: DVec2| {
            let own = raw.iter().filter(|(height, _)| height.abs() <= MOST_APART);
            let own = own.filter(|(_, floor)| inside(&floor.corners, point));
            own.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.number.cmp(&a.1.number)))
        };
        let found = points.map(highest);
        let [_, middle, _] = found;
        let carried = match middle {
            // Below all of the width, and all of it at one height.
            Some((height, _)) => found
                .iter()
                .all(|own| own.is_some_and(|own| (own.0 - height).abs() < MEETS)),
            None => !rule.only_on_floor && found.iter().all(Option::is_none),
        };
        let height = middle.map_or(0.0, |own| own.0);
        // One too far up to stand on may still lie where the timber would be.
        let (low, high) = (height + TOUCH, height + rule.height - TOUCH);
        let is_full = raw.iter().any(|(top, floor)| {
            *top > MOST_APART
                && *top > low
                && floor.height_at(Surface::Bottom, wall.start) - wall.base < high
                && points.iter().any(|point| inside(&floor.corners, *point))
        });
        if !carried || is_full {
            continue;
        }
        let floor = middle.map(|own| own.1.number);
        match out.last_mut() {
            Some(before)
                if from - before.to < MEETS
                    && (before.height - height).abs() < MEETS
                    && last.is_some() == floor.is_some() =>
            {
                before.to = to;
            }
            before => {
                let edge = last.or(floor).filter(|_| before.is_some());
                let name = edge.map_or_else(|| "start".to_owned(), |own| format!("e{own}"));
                out.push(StandPart {
                    from,
                    to,
                    height,
                    name,
                });
            }
        }
        last = floor;
    }
    (!out.is_empty()).then_some(out)
}

fn stand(plans: &Plans, stairs: &[Steps], wall: &Wall, rule: &FootBatten) -> Option<Stand> {
    let floors: Vec<&FloorPlan> = floors_of(plans).collect();
    let parts = floor_parts(&floors, wall, rule)?;
    let mut gaps = Vec::new();
    for part in &parts {
        let top = part.height + rule.height;
        let strip = Strip::of(wall, rule, top)?;
        let mut add = |ring: &[DVec2], name: String| {
            let span = strip.blocked(ring);
            let span = span.map(|(from, to)| (from.max(part.from), to.min(part.to)));
            gaps.extend(
                span.filter(|(from, to)| from < to)
                    .map(|(from, to)| (from, to, name)),
            );
        };
        // Two floors side by side carry it together.
        let level = floors
            .iter()
            .filter(|own| (raw_top(own, wall.start) - wall.base - part.height).abs() < MEETS);
        for floor in level {
            for opening in &floor.openings {
                add(&hole(opening), format!("f{}", floor.number));
            }
        }
        for steps in stairs {
            for ring in steps.rings((wall.base + part.height, wall.base + top)) {
                add(&ring, format!("s{}", steps.stair));
            }
        }
    }
    let mut stand = Stand { parts, gaps };
    in_order(&mut stand.gaps);
    Some(stand)
}

fn in_order(gaps: &mut [(f64, f64, String)]) {
    gaps.sort_by(|a, b| {
        let by_place = a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1));
        by_place.then_with(|| a.2.cmp(&b.2))
    });
}

/// What each wall covers of the ground, layer by layer.
type Rings = BTreeMap<WallId, Vec<[DVec2; 4]>>;

fn rings(set: &WallSet) -> Rings {
    // Walls that cannot be built say so themselves.
    footprint(set).unwrap_or_default().into_iter().collect()
}

/// From where to where along the strip another wall is in the way: all of it from the first to the last of its framing, sheets
/// and battens that lie in the room of the timber, which goes from one height to the other.
fn wall_in(strip: &Strip, (low, high): Range, other: &Wall, rings: &Rings) -> Option<Range> {
    let feet = other.foot.iter().flat_map(|(a, b)| [a.y, b.y]);
    let (foot, top) = (feet.fold(0.0, f64::min), other.highest());
    let layers = other.layers.iter().enumerate().zip(rings.get(&other.id)?);
    let spans = layers.filter_map(|((index, layer), ring)| {
        let is_solid = layer.role != LayerRole::Membrane;
        let (below, above) = other.offsets(index);
        let is_there =
            other.base + foot + below < high - TOUCH && other.base + top - above > low + TOUCH;
        (is_solid && is_there)
            .then(|| strip.blocked(ring))
            .flatten()
    });
    spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Where a wall with its timber may be, seen from above, and between which heights.
fn reach(wall: &Wall) -> [DVec3; 2] {
    let rule = wall.details.foot_batten.as_ref();
    let heights = wall.stand.iter().flat_map(|own| &own.parts);
    let (low, high) = heights.fold((0.0, wall.highest()), |all: Range, own| {
        let top = own.height + rule.map_or(0.0, |rule| rule.height);
        (all.0.min(own.height), all.1.max(top))
    });
    let foot = wall.foot.iter().flat_map(|(a, b)| [a.y, b.y]);
    let low = foot.fold(low, f64::min);
    let around = DVec2::splat(wall.thickness() + rule.map_or(0.0, |rule| rule.width));
    [
        (wall.start.min(wall.end) - around).extend(wall.base + low),
        (wall.start.max(wall.end) + around).extend(wall.base + high),
    ]
}

/// What the walls of other sets and their timbers leave no room for, by wall. What a set does among its own walls it finds
/// out when it is built.
fn beside(plans: &Plans) -> BTreeMap<WallId, Vec<(f64, f64, String)>> {
    let sets: Vec<&WallSet> = plans_of(plans).map(|(_, plan)| &plan.set).collect();
    let numbered = sets.iter().enumerate();
    let all: Vec<(usize, &Wall, [DVec3; 2])> = numbered
        .flat_map(|(index, set)| set.walls.iter().map(move |wall| (index, wall, reach(wall))))
        .collect();
    let meets = |a: &[DVec3; 2], b: &[DVec3; 2]| a[0].cmplt(b[1]).all() && b[0].cmplt(a[1]).all();
    let mut near: Vec<(&Wall, usize, &Wall)> = Vec::new();
    let mut involved: BTreeSet<usize> = BTreeSet::new();
    for (set, wall, room) in all.iter().filter(|own| own.1.stand.is_some()) {
        let others = all.iter().filter(|own| own.0 != *set);
        for (other_set, other, _) in others.filter(|own| meets(room, &own.2)) {
            near.push((wall, *other_set, other));
            involved.extend([*set, *other_set]);
        }
    }
    let rings: BTreeMap<usize, Rings> = involved
        .iter()
        .filter_map(|index| Some((*index, rings(sets.get(*index)?))))
        .collect();
    let mut out: BTreeMap<WallId, Vec<(f64, f64, String)>> = BTreeMap::new();
    let mut laid: Vec<Laid<'_>> = Vec::new();
    for (index, set) in sets.iter().enumerate() {
        let Some(own) = rings.get(&index) else {
            continue;
        };
        for wall in &set.walls {
            let is_near = near
                .iter()
                .any(|(a, _, b)| a.id == wall.id || b.id == wall.id);
            if is_near {
                laid.extend(Laid::of(set, own, wall, &plate_of(wall, own)));
            }
        }
    }
    let mut add = |laid: &mut Laid<'_>, gap: Gap| {
        let gaps = out.entry(laid.wall.id).or_default();
        gaps.push((gap.span.0, gap.span.1, gap.name.clone()));
        laid.gaps.push(gap);
    };
    for own in &mut laid {
        let others = near.iter().filter(|(wall, ..)| wall.id == own.wall.id);
        let spans = others.filter_map(|(_, set, other)| {
            let span = wall_in(&own.strip, own.heights(), other, rings.get(set)?)?;
            Some((own.clipped(span)?, other.id))
        });
        for (span, other) in spans.collect::<Vec<_>>() {
            add(own, Gap::of_wall(span, other));
        }
    }
    let is_pair =
        |a: WallId, b: WallId| near.iter().any(|(one, _, two)| one.id == a && two.id == b);
    for (index, gap) in crossed(&laid, |a, b| is_pair(a, b) && b < a) {
        if let Some(own) = laid.get_mut(index) {
            add(own, gap);
        }
    }
    out
}

/// The framing of a wall from end to end, as long as nobody has built its plates.
fn plate_of(wall: &Wall, rings: &Rings) -> Vec<Range> {
    let ring = framing_of(wall).and_then(|index| rings.get(&wall.id)?.get(index));
    let places = ring.into_iter().flatten();
    let places = places.map(|point| (*point - wall.start).dot(direction(wall)));
    let span = places.fold(None, |all: Option<Range>, x| {
        Some(all.map_or((x, x), |all| (all.0.min(x), all.1.max(x))))
    });
    span.into_iter().collect()
}

/// Finds out for each wall with such a timber what it lies on and what is in its way.
pub(crate) fn settle(plans: &mut Plans) {
    let has_rule = walls_of(plans).any(|wall| wall.details.foot_batten.is_some());
    if !has_rule && !walls_of(plans).any(|wall| wall.stand.is_some()) {
        return;
    }
    let on_walls = on_walls(plans);
    let stairs: Vec<Steps> = stairs_of(plans)
        .filter(|_| has_rule)
        .map(Steps::of)
        .collect();
    let stands = walls_of(plans).filter_map(|wall| {
        let rule = wall.details.foot_batten.as_ref()?;
        let is_meant = wall.foot.is_none() && !on_walls.contains(&wall.id);
        let own = is_meant.then(|| stand(plans, &stairs, wall, rule));
        Some((wall.id, own.flatten()?))
    });
    let mut stands: BTreeMap<WallId, Stand> = stands.collect();
    for wall in walls_mut(plans) {
        wall.stand = stands.remove(&wall.id);
    }
    let mut beside = beside(plans);
    for wall in walls_mut(plans) {
        let more = beside.remove(&wall.id).unwrap_or_default();
        if let Some(stand) = wall.stand.as_mut().filter(|_| !more.is_empty()) {
            stand.gaps.extend(more);
            in_order(&mut stand.gaps);
        }
    }
}

// ---- the pieces ----

/// Something along the wall where the timber cannot be, and the name of what comes behind it.
#[derive(Debug, Clone)]
struct Gap {
    span: Range,
    /// Doors go before walls, and these before the rest, where one name has to do for several.
    rank: u8,
    name: String,
}

impl Gap {
    fn new(span: Range, rank: u8, name: String) -> Self {
        Self { span, rank, name }
    }

    fn of_wall(span: Range, wall: WallId) -> Self {
        Self::new(span, 1, format!("w{}", wall.0))
    }
}

/// The timber of one wall on one floor, before it is parted by the timbers of others.
struct Laid<'a> {
    wall: &'a Wall,
    rule: &'a FootBatten,
    strip: Strip,
    /// The underside, above the foot of the wall.
    height: f64,
    /// Where there is a plate beside it.
    plate: Vec<Range>,
    /// The name of its first piece.
    first: &'a str,
    gaps: Vec<Gap>,
}

/// What is left of the plate between the gaps, each with the name of what is before it, the first one with that given.
fn free(plate: &[Range], gaps: &[Gap], first: &str) -> Vec<(Range, String)> {
    let Some(start) = plate.first().map(|own| own.0) else {
        return Vec::new();
    };
    let end = plate.last().map_or(start, |own| own.1);
    let mut all = gaps.to_vec();
    let nexts = plate.iter().skip(1);
    all.extend(
        plate
            .iter()
            .zip(nexts)
            .map(|(one, next)| Gap::new((one.1, next.0), u8::MAX, "start".to_owned())),
    );
    all.sort_by(|a, b| a.span.0.total_cmp(&b.span.0));
    let mut merged: Vec<Gap> = Vec::new();
    for gap in all {
        match merged.last_mut() {
            Some(last) if gap.span.0 <= last.span.1 + MEETS => {
                last.span.1 = last.span.1.max(gap.span.1);
                if (gap.rank, &gap.name) < (last.rank, &last.name) {
                    (last.rank, last.name) = (gap.rank, gap.name);
                }
            }
            _ => merged.push(gap),
        }
    }
    let (mut from, mut name) = (start, first.to_owned());
    let mut out = Vec::new();
    for gap in merged {
        if gap.span.0 - from > MEETS {
            out.push(((from, gap.span.0.min(end)), name.clone()));
        }
        if gap.span.1 > from {
            // What is in the way at the very start of the wall changes with its corner.
            if gap.span.0 > start + MEETS {
                name = gap.name;
            }
            from = gap.span.1;
        }
    }
    if end - from > MEETS {
        out.push(((from, end), name));
    }
    out.retain(|((from, to), _)| to - from > MEETS);
    out
}

/// Whether what the wall was given can be the work of [`settle`]. A file may hold anything.
fn is_sound(stand: &Stand) -> bool {
    let is_name = |own: &str| is_name(&[own]);
    let parts = stand.parts.iter().all(|own| {
        own.height.abs() <= MOST_APART
            && own.from.is_finite()
            && own.to.is_finite()
            && is_name(&own.name)
    });
    let mut gaps = stand.gaps.iter();
    parts
        && stand.parts.len().max(stand.gaps.len()) <= MOST_PLACES
        && gaps.all(|(from, to, name)| from.is_finite() && to.is_finite() && is_name(name))
}

impl<'a> Laid<'a> {
    /// One for each floor below it.
    fn of(set: &WallSet, rings: &Rings, wall: &'a Wall, plate: &[Range]) -> Vec<Self> {
        let own = wall.details.foot_batten.as_ref().zip(wall.stand.as_ref());
        let Some((rule, stand)) = own.filter(|(_, stand)| is_sound(stand)) else {
            return Vec::new();
        };
        let parts = stand.parts.iter();
        let laid =
            parts.filter_map(|part| Self::on(part, (set, rings), (wall, rule, stand), plate));
        laid.collect()
    }

    fn on(
        part: &'a StandPart,
        (set, rings): (&WallSet, &Rings),
        (wall, rule, stand): (&'a Wall, &'a FootBatten, &'a Stand),
        plate: &[Range],
    ) -> Option<Self> {
        let top = part.height + rule.height;
        let plate = plate.iter();
        let plate = plate.map(|(from, to)| (from.max(part.from), to.min(part.to)));
        let plate: Vec<Range> = plate.filter(|(from, to)| to - from > MEETS).collect();
        if plate.is_empty() {
            return None;
        }
        let mut laid = Self {
            wall,
            rule,
            strip: Strip::of(wall, rule, top)?,
            height: part.height,
            plate,
            first: &part.name,
            gaps: Vec::new(),
        };
        let doors = set.openings.iter();
        let doors = doors.filter(|own| own.wall == wall.id && own.sill < top - TOUCH);
        let doors = doors.map(|own| {
            let span = (own.position, own.position + own.width);
            Gap::new(span, 0, format!("o{}", own.id.0))
        });
        let walls = set.walls.iter().filter(|other| other.id != wall.id);
        let walls = walls.filter_map(|other| {
            let span = wall_in(&laid.strip, laid.heights(), other, rings)?;
            Some(Gap::of_wall(span, other.id))
        });
        let others = stand.gaps.iter().map(|(from, to, name)| {
            let rank = if name.starts_with('w') { 1 } else { 2 };
            Gap::new((*from, *to), rank, name.clone())
        });
        let others = others.filter(|gap| gap.span.1 > part.from && gap.span.0 < part.to);
        laid.gaps = doors.chain(walls).chain(others).collect();
        Some(laid)
    }

    /// From its underside to its top in the world.
    fn heights(&self) -> Range {
        let low = self.wall.base + self.height;
        (low, low + self.rule.height)
    }

    /// The share of a stretch that is beside it.
    fn clipped(&self, (from, to): Range) -> Option<Range> {
        let (start, end) = (self.plate.first()?.0, self.plate.last()?.1);
        (from < end && to > start).then_some((from, to))
    }

    /// The stretches of timber as long as no other timber is in the way.
    fn pieces(&self) -> Vec<(Range, String)> {
        free(&self.plate, &self.gaps, self.first)
    }

    fn is_long_enough(&self, (from, to): Range) -> bool {
        to - from >= self.rule.shortest() - 1e-6
    }
}

/// Where timbers would lie in each other, what the one that gives way loses, by its place among them. `gives_way` says
/// whether that of the first wall does so to that of the second.
fn crossed(laid: &[Laid<'_>], gives_way: impl Fn(WallId, WallId) -> bool) -> Vec<(usize, Gap)> {
    let rings = |own: &Laid<'_>| -> Vec<[DVec2; 4]> {
        let pieces = own.pieces().into_iter();
        let pieces = pieces.filter(|(span, _)| own.is_long_enough(*span));
        pieces.map(|(span, _)| own.strip.ring(span)).collect()
    };
    let all: Vec<_> = laid.iter().map(|own| (own, rings(own))).collect();
    let mut out = Vec::new();
    for (index, own) in laid.iter().enumerate() {
        let (low, high) = own.heights();
        for (other, rings) in &all {
            let (id, theirs) = (other.wall.id, other.heights());
            let is_level = theirs.0 < high - TOUCH && theirs.1 > low + TOUCH;
            if id == own.wall.id || !is_level {
                continue;
            }
            let mut spans = rings
                .iter()
                .filter_map(|ring| own.strip.blocked(ring))
                .peekable();
            if spans.peek().is_some() && gives_way(own.wall.id, id) {
                out.extend(spans.map(|span| (index, Gap::of_wall(span, id))));
            }
        }
    }
    out
}

fn framing_of(wall: &Wall) -> Option<usize> {
    let mut layers = wall.layers.iter();
    layers.position(|own| own.role == LayerRole::Framing)
}

/// The bottom plates of a wall as they were built: where there is one, what they are made of and their keys.
struct Plates {
    spans: Vec<Range>,
    material: String,
    keys: Vec<String>,
}

impl Plates {
    fn of(output: &WallOutput, wall: &Wall) -> Option<Self> {
        let framing = framing_of(wall)?;
        let plates = output.members_of(wall.id).filter(|own| {
            own.role == MemberRole::BottomPlate && !own.in_gable && own.layer == framing
        });
        let mut plates: Vec<_> = plates.collect();
        plates.sort_by(|a, b| a.wall_min.x.total_cmp(&b.wall_min.x));
        let material = plates.first()?.material.clone();
        let keys = plates.iter().map(|own| own.key.clone()).collect();
        let mut spans: Vec<Range> = Vec::new();
        for own in plates {
            match spans.last_mut() {
                Some(last) if own.wall_min.x <= last.1 + MEETS => {
                    last.1 = last.1.max(own.wall_max.x);
                }
                _ => spans.push((own.wall_min.x, own.wall_max.x)),
            }
        }
        Some(Self {
            spans,
            material,
            keys,
        })
    }
}

/// The plates of all walls that such a timber may lie beside.
fn plates_of_set(set: &WallSet, output: &WallOutput) -> BTreeMap<WallId, Plates> {
    let walls = set.walls.iter().filter(|wall| wall.stand.is_some());
    walls
        .filter_map(|wall| Some((wall.id, Plates::of(output, wall)?)))
        .collect()
}

/// Which of two walls has the timber that goes through where both would lie at one place.
fn goes_through(output: &WallOutput, a: WallId, b: WallId) -> WallId {
    let mut junctions = output.junctions.iter();
    let own = junctions.find(|own| {
        let is_open = own.kind == JunctionKind::Tee || !own.is_halved;
        is_open && [(a, b), (b, a)].contains(&(own.runs_through, own.butts))
    });
    own.map_or(a.min(b), |own| own.runs_through)
}

/// What there is beside the walls of a set.
#[derive(Default)]
pub(crate) struct Battens {
    pub parts: Vec<BuiltPart>,
    pub screws: Vec<Want>,
    pub notes: Vec<Message>,
    /// Where they lie in their walls.
    pub taken: Vec<Taken>,
}

/// The place of such a timber as its wall counts: from where to where along it, into it and up.
pub(crate) struct Taken {
    wall: WallId,
    along: Range,
    deep: Range,
    up: Range,
}

/// The timbers of all walls of a set, the rows of screws that hold them, and what is to be said about them.
pub(crate) fn parts(
    set: &WallSet,
    output: &WallOutput,
    language: Language,
    anchor: impl Fn(WallId) -> Option<Frame>,
    name: impl Fn(WallId, Language) -> String,
) -> Result<Battens, Message> {
    let has_any = set.walls.iter().any(|wall| wall.stand.is_some());
    let rings = if has_any { rings(set) } else { Rings::new() };
    let plates = plates_of_set(set, output);
    let mut laid: Vec<Laid<'_>> = Vec::new();
    for wall in &set.walls {
        if let Some(own) = plates.get(&wall.id) {
            laid.extend(Laid::of(set, &rings, wall, &own.spans));
        }
    }
    let none = say_none(set, &laid, &name);
    for (index, gap) in crossed(&laid, |a, b| goes_through(output, a, b) == b) {
        if let Some(own) = laid.get_mut(index) {
            own.gaps.push(gap);
        }
    }
    let word = t("Fixing batten", "Anschlagholz").get(language);
    let mut out = Battens::default();
    let mut short: Vec<(WallId, f64)> = Vec::new();
    let mut names: BTreeSet<(WallId, String)> = BTreeSet::new();
    for own in &laid {
        let id = own.wall.id;
        let Some((anchor, plates)) = anchor(id).zip(plates.get(&id)) else {
            continue;
        };
        for (span, before) in own.pieces() {
            let length = span.1 - span.0;
            if !own.is_long_enough(span) {
                short.push((id, length));
                continue;
            }
            let more = (2..).map(|count: u32| format!("{before}-{count}"));
            let mut free = std::iter::once(before.clone()).chain(more);
            let Some(before) = free.find(|name| !names.contains(&(id, name.clone()))) else {
                continue;
            };
            let count = (length / own.rule.longest - 1e-6).ceil().max(1.0);
            let each = length / count;
            for index in 0..count as u32 {
                let from = span.0 + each * f64::from(index);
                let again = match index {
                    0 => String::new(),
                    index => format!("/{}", index + 1),
                };
                let mut element = own.timber(from, each)?;
                let attributes = &mut element.attributes;
                word.clone_into(&mut attributes.name);
                word.clone_into(&mut attributes.subgroup);
                attributes.group = name(id, language);
                attributes.material.clone_from(&plates.material);
                let name = format!("{before}{again}");
                out.screws
                    .extend(own.screws(&name, (from, from + each), &plates.keys));
                out.parts.push(BuiltPart {
                    key: part_key(id.0, &name),
                    element,
                    anchor,
                    hold: DVec2::ZERO,
                    run: None,
                });
            }
            out.taken.push(own.taken(span));
            names.insert((id, before));
        }
    }
    let short = say_short(&laid, &short, &name);
    let off = say_off(&off(set, &rings, &plates), &name);
    let raised = say_raised(&laid, &name);
    let notes = none.into_iter().chain(off).chain(short).chain(raised);
    out.notes.extend(notes);
    out.notes.extend(say_tight(&laid, &out.taken, &name));
    Ok(out)
}

// ---- layers further inside ----

/// Battens of a layer on the room side end where the timbers lie: upright ones on top of them, level ones beside them.
/// Section 11.5 of the specification.
pub(crate) fn make_room(
    set: &WallSet,
    taken: &[Taken],
    output: &mut WallOutput,
) -> Result<(), Message> {
    if taken.is_empty() {
        return Ok(());
    }
    let mut members = Vec::with_capacity(output.members.len());
    for member in output.members.drain(..) {
        let is_batten = matches!(
            member.role,
            MemberRole::BattenVertical | MemberRole::BattenHorizontal
        );
        let wall = set.walls.iter().find(|wall| wall.id == member.wall);
        let Some(wall) = wall.filter(|_| is_batten && !member.in_gable) else {
            members.push(member);
            continue;
        };
        let meets = |one: Range, low: f64, high: f64| one.1.min(high) - one.0.max(low) > TOUCH;
        let (low, high) = (member.wall_min, member.wall_max);
        let mut in_the_way: Vec<&Taken> = taken
            .iter()
            .filter(|own| {
                own.wall == member.wall
                    && meets(own.along, low.x, high.x)
                    && meets(own.deep, low.y, high.y)
                    && meets(own.up, low.z, high.z)
            })
            .collect();
        in_the_way.sort_by(|a, b| a.along.0.total_cmp(&b.along.0));
        let least = wall.battens.smallest_piece;
        if member.role == MemberRole::BattenVertical {
            let tops = in_the_way.iter().map(|own| own.up.1);
            let from = tops.fold(low.z, f64::max);
            if from - low.z < TOUCH || high.z - from >= least {
                members.push(shortened(member, DVec3::Z, (from, high.z))?);
            }
            continue;
        }
        if in_the_way.is_empty() {
            members.push(member);
            continue;
        }
        let mut free = Vec::new();
        let mut from = low.x;
        for own in in_the_way {
            free.push((from, own.along.0));
            from = from.max(own.along.1);
        }
        free.push((from, high.x));
        let along = direction(wall).extend(0.0);
        let free = free.into_iter().filter(|(from, to)| to - from >= least);
        for (index, span) in free.enumerate() {
            let mut piece = shortened(member.clone(), along, span)?;
            if index > 0 {
                piece.key = format!("{}+{index}", member.key);
            }
            members.push(piece);
        }
    }
    output.members = members;
    Ok(())
}

/// What is left of a member between two places along its wall, or up from its foot.
fn shortened(mut member: Member, way: DVec3, (from, to): Range) -> Result<Member, Message> {
    let is_up = way.z > 0.5;
    let (low, high) = match is_up {
        true => (member.wall_min.z, member.wall_max.z),
        false => (member.wall_min.x, member.wall_max.x),
    };
    let (below, beyond) = ((from - low).max(0.0), (high - to).max(0.0));
    if below + beyond < 1e-9 {
        return Ok(member);
    }
    let x = member.frame.x();
    let first = if x.dot(way) > 0.0 { below } else { beyond };
    let frame = member.frame.moved(x * first);
    member.frame = frame.map_err(|error| Message::from(&ModelError::Geometry(error)))?;
    member.length -= below + beyond;
    for corner in &mut member.shape {
        let place = if is_up { &mut corner.y } else { &mut corner.x };
        *place = place.max(from).min(to);
    }
    if is_up {
        (member.wall_min.z, member.wall_max.z) = (low + below, high - beyond);
    } else {
        (member.wall_min.x, member.wall_max.x) = (low + below, high - beyond);
        // An end that is another one now has no slant.
        let is_left = |at_start: bool| if at_start { below } else { beyond } < 1e-9;
        member.bevels.retain(|bevel| is_left(bevel.at_start));
    }
    Ok(member)
}

/// The key of a timber by its wall and what comes after.
fn part_key(wall: u32, name: &str) -> String {
    format!("w{wall}/{WORD}/{name}")
}

/// Whether a part of a wall with this key is such a timber.
pub(crate) fn is_key(key: &str) -> bool {
    key.split('/').nth(1) == Some(WORD)
}

/// Whether these are the last steps of the key of such a timber: what is before it, and which piece of a long one it is.
pub(crate) fn is_name(steps: &[&str]) -> bool {
    let is_count = |text: &str| {
        text.len() <= 9
            && !text.starts_with('0')
            && text.bytes().all(|own| own.is_ascii_digit())
            && !text.is_empty()
    };
    let is_before = |step: &str| {
        let (what, again) = step.split_once('-').unwrap_or((step, "2"));
        let number = what.strip_prefix(['o', 'w', 'f', 's', 'e']);
        is_count(again) && (what == "start" || number.is_some_and(is_count))
    };
    match *steps {
        [before] => is_before(before),
        [before, piece] => is_before(before) && is_count(piece),
        _ => false,
    }
}

/// The key of a row of screws in such a timber once walls, openings, floors and stairs have other numbers.
pub(crate) fn renamed_row(key: &str, numbers: &Numbers) -> Option<String> {
    let mut steps = key.splitn(3, '/');
    let (word, wall, name) = (steps.next()?, steps.next()?, steps.next()?);
    let part = WallPlan::renamed(&format!("{wall}/{WORD}/{name}"), numbers)?;
    let (wall, name) = part.split_once('/')?;
    let name = name.strip_prefix(WORD)?;
    Some(format!("{word}/{wall}{name}"))
}

impl Laid<'_> {
    /// The rows that hold a piece of it: down to the floor, and level to the plate. Section 11.4 of the specification.
    fn screws(&self, name: &str, span: Range, plates: &[String]) -> [Want; 2] {
        let (id, strip) = (self.wall.id.0, &self.strip);
        let want = |situation: Situation, direction: DVec3| Want {
            key: format!("{}/w{id}/{name}", situation_key(situation)),
            situation,
            rule: self.rule.screw,
            by: id,
            walls: (id, None),
            first: vec![part_key(id, name)],
            second: Vec::new(),
            through: Vec::new(),
            direction,
            along: strip.along.extend(0.0),
            between: 0.0,
            without: Vec::new(),
            place: None,
            span: Some(span),
        };
        let layers = self.wall.layers.iter();
        let framing = layers.take_while(|own| own.role != LayerRole::Framing);
        let framing: f64 = framing.map(|own| own.thickness).sum();
        [
            want(Situation::BattenFloor, DVec3::NEG_Z),
            Want {
                second: plates.to_vec(),
                between: framing + strip.face,
                ..want(Situation::BattenPlate, (-strip.room).extend(0.0))
            },
        ]
    }

    fn taken(&self, along: Range) -> Taken {
        let (face, base) = (-self.strip.face, self.height);
        Taken {
            wall: self.wall.id,
            along,
            deep: (face - self.rule.width, face),
            up: (base, base + self.rule.height),
        }
    }

    /// From the timber's side at the wall to the next sheet on the room side, if that is nearer than the timber is wide.
    fn room(&self) -> Option<f64> {
        let (face, top) = (-self.strip.face, self.height + self.rule.height);
        let mut deep = 0.0;
        let mut nearest = None;
        for (index, layer) in self.wall.layers.iter().enumerate() {
            deep += layer.thickness;
            if layer.role == LayerRole::Framing || deep > face + TOUCH {
                break;
            }
            let is_sheet = matches!(layer.role, LayerRole::Panel | LayerRole::Boards);
            // That beside the framing is the one it lies against.
            let is_beyond = deep - layer.thickness < face - TOUCH;
            if is_sheet && is_beyond && self.wall.offsets(index).0 < top - TOUCH {
                nearest = Some(face - deep);
            }
        }
        nearest.filter(|room| *room < self.rule.width - TOUCH)
    }

    /// A piece of it. Its section grows to the left of the way of the wall, on whichever side the room is.
    fn timber(&self, from: f64, length: f64) -> Result<Element, Message> {
        let strip = &self.strip;
        let left = strip.along.perp();
        let away = if left.dot(strip.room) > 0.0 {
            0.0
        } else {
            strip.width
        };
        let origin = strip.point(from, away);
        let origin: DVec3 = origin.extend(self.wall.base + self.height);
        let section = Section::Rect {
            width: self.rule.width,
            height: self.rule.height,
        };
        let frame = Frame::new(origin, strip.along.extend(0.0), left.extend(0.0));
        let beam = frame
            .map_err(ModelError::from)
            .and_then(|frame| Element::beam(frame, section, length));
        beam.map_err(|error| Message::from(&error))
    }
}

// ---- words ----

/// The first few of some walls, and how many more there are.
fn listed(names: &[String], language: Language) -> String {
    let mut out: Vec<String> = names.iter().take(MOST_NAMED).cloned().collect();
    let more = names.len().saturating_sub(MOST_NAMED);
    if more > 0 {
        let word = t("more", "weitere").get(language);
        out.push(format!("{more} {word}"));
    }
    out.join(", ")
}

/// Each wall once, with the lengths of its places.
fn with_lengths(
    places: &[(WallId, f64)],
    name: &impl Fn(WallId, Language) -> String,
    language: Language,
) -> String {
    let mut walls: BTreeMap<WallId, Vec<String>> = BTreeMap::new();
    for (wall, length) in places {
        let own = walls.entry(*wall).or_default();
        own.push(number(at_most(*length), 0, language));
    }
    let walls = walls.iter();
    let walls =
        walls.map(|(wall, own)| format!("{} ({})", name(*wall, language), listed(own, language)));
    listed(&walls.collect::<Vec<_>>(), language)
}

/// Stretches of plate below which there is no floor, where a timber would only lie on one, as far as doors and other walls
/// leave room for it. Without any floor the wall waits for one, and there is nothing to say.
fn off(set: &WallSet, rings: &Rings, plates: &BTreeMap<WallId, Plates>) -> Vec<(WallId, f64)> {
    let mut off: Vec<(WallId, f64)> = Vec::new();
    for wall in &set.walls {
        let rule = wall.details.foot_batten.as_ref();
        let rule = rule.filter(|rule| rule.only_on_floor);
        let own = rule.zip(wall.stand.as_ref()).zip(plates.get(&wall.id));
        let Some(((rule, stand), plates)) = own.filter(|((_, stand), _)| is_sound(stand)) else {
            continue;
        };
        let ends = plates.spans.first().zip(plates.spans.last());
        let Some((start, end)) = ends.map(|(first, last)| (first.0, last.1)) else {
            continue;
        };
        let before = std::iter::once(None).chain(stand.parts.iter().map(Some));
        let behind = stand.parts.iter().map(Some).chain([None]);
        for (before, behind) in before.zip(behind) {
            // Where two floors of different heights meet at a slant neither carries all of its width, and yet there is one.
            let is_step = before
                .zip(behind)
                .is_some_and(|(a, b)| (a.height - b.height).abs() >= MEETS);
            // What is no longer than the timber is wide is the edge of the floor.
            let least = if is_step {
                rule.shortest()
            } else {
                rule.width + MEETS
            };
            let part = StandPart {
                from: before.map_or(start, |own| own.to),
                to: behind.map_or(end, |own| own.from),
                height: 0.0,
                name: "start".to_owned(),
            };
            let laid = Laid::on(&part, (set, rings), (wall, rule, stand), &plates.spans);
            let pieces = laid.iter().flat_map(Laid::pieces);
            let lengths = pieces.map(|((from, to), _)| to - from);
            off.extend(
                lengths
                    .filter(|own| *own >= least)
                    .map(|own| (wall.id, own)),
            );
        }
    }
    off
}

fn say_off(off: &[(WallId, f64)], name: &impl Fn(WallId, Language) -> String) -> Option<Message> {
    let count = off.len();
    let sum: f64 = off.iter().map(|own| own.1).sum();
    let all = |language| match count {
        1 => String::new(),
        _ => {
            let sum = number(at_most(sum), 0, language);
            match language {
                Language::English => format!(", {sum} in all,"),
                Language::German => format!(", zusammen {sum},"),
            }
        }
    };
    (count > 0).then(|| {
        Message::new(
            format!(
                "At {count} {}{} there is no floor below the wall and so no fixing batten either: {}.",
                plural(count, "place", "places"),
                all(Language::English),
                with_lengths(off, name, Language::English)
            ),
            format!(
                "An {count} {}{} liegt unter der Wand keine Decke und darum auch kein Anschlagholz: {}.",
                plural(count, "Stelle", "Stellen"),
                all(Language::German),
                with_lengths(off, name, Language::German)
            ),
        )
    })
}

/// One finding of `model.check` for all walls that go on beyond the floor on which their timber lies.
pub(crate) fn check(doc: &Doc, is_in_scope: impl Fn(u64) -> bool) -> Option<Finding> {
    let mut all: Vec<(WallId, f64)> = Vec::new();
    let mut names: BTreeMap<WallId, &WallPlan> = BTreeMap::new();
    let mut elements: Vec<ElementId> = Vec::new();
    for construction in doc.constructions.iter() {
        let Recipe::Walls(plan) = &construction.recipe else {
            continue;
        };
        // Most walls stand on their floor from end to end.
        let mut walls = plan.set.walls.iter();
        let is_open = walls.any(|wall| {
            let is_meant = wall
                .details
                .foot_batten
                .is_some_and(|own| own.only_on_floor);
            let is_whole = |stand: &Stand| {
                let ends = stand.parts.first().zip(stand.parts.last());
                let nexts = stand.parts.iter().zip(stand.parts.iter().skip(1));
                ends.is_some_and(|(first, last)| {
                    first.from <= MEETS - BEYOND && last.to >= wall.length() + BEYOND - MEETS
                }) && nexts.into_iter().all(|(a, b)| b.from - a.to < MEETS)
            };
            is_meant && wall.stand.as_ref().is_some_and(|own| !is_whole(own))
        });
        let Some(output) = is_open.then(|| plan.worked_out().ok()).flatten() else {
            continue;
        };
        let plates = plates_of_set(&plan.set, &output);
        for (wall, length) in off(&plan.set, &rings(&plan.set), &plates) {
            let keys = plates.get(&wall).into_iter().flat_map(|own| &own.keys);
            let ids: Vec<ElementId> = keys.filter_map(|key| construction.part(key)).collect();
            if ids.iter().any(|id| is_in_scope(id.0)) {
                all.push((wall, length));
                names.insert(wall, plan);
                elements.extend(ids);
            }
        }
    }
    let name = |wall: WallId, language| {
        let plan = names.get(&wall);
        plan.map_or_else(String::new, |plan| plan.wall_name(wall.0, language))
    };
    let mut finding = Finding::new("element_screws", Severity::Hint, say_off(&all, &name)?);
    let mut seen = BTreeSet::new();
    elements.retain(|id| seen.insert(*id));
    let place = elements.first().and_then(|id| doc.model.element(*id));
    finding.place = place.and_then(|own| Some(own.bounds()?.centre()));
    finding.elements = elements.into_iter().map(|id| id.0).collect();
    Some(finding)
}

/// Walls that stand higher than the raw floor on which the timber lies, on the screed for example.
fn say_raised(laid: &[Laid<'_>], name: &impl Fn(WallId, Language) -> String) -> Option<Message> {
    let mut groups: BTreeMap<(i64, i64), Vec<WallId>> = BTreeMap::new();
    for own in laid.iter().filter(|own| own.height < -TOUCH) {
        let tenths = |value: f64| (value * 10.0).round() as i64;
        let heights = (tenths(own.heights().0), tenths(own.wall.base));
        let walls = groups.entry(heights).or_default();
        if !walls.contains(&own.wall.id) {
            walls.push(own.wall.id);
        }
    }
    let places = |language| {
        let (raw, foot) = (
            t("raw floor", "Rohdecke").get(language),
            t("wall", "Wand").get(language),
        );
        let groups = groups.iter().map(|((low, base), walls)| {
            let names = walls.iter().map(|wall| name(*wall, language));
            let names = listed(&names.collect::<Vec<_>>(), language);
            let short = |value: i64| short(value as f64 / 10.0, language);
            format!("{names} ({raw} {}, {foot} {})", short(*low), short(*base))
        });
        listed(&groups.collect::<Vec<_>>(), language)
    };
    (!groups.is_empty()).then(|| {
        Message::new(
            format!(
                "The fixing batten lies on the raw floor, and the wall stands higher: {}.",
                places(Language::English)
            ),
            format!(
                "Das Anschlagholz liegt auf der Rohdecke, die Wand steht höher: {}.",
                places(Language::German)
            ),
        )
    })
}

/// Walls that somebody wanted to have one and that get none at all.
fn say_none(
    set: &WallSet,
    laid: &[Laid<'_>],
    name: &impl Fn(WallId, Language) -> String,
) -> Option<Message> {
    let walls = set.walls.iter().filter(|wall| {
        let rule = wall.details.foot_batten.as_ref();
        // By preset it is only where there is a floor.
        rule.is_some_and(|rule| !rule.only_on_floor)
            && !laid.iter().any(|own| own.wall.id == wall.id)
    });
    let walls: Vec<WallId> = walls.map(|wall| wall.id).collect();
    let names = |language| {
        let names = walls.iter().map(|wall| name(*wall, language));
        listed(&names.collect::<Vec<_>>(), language)
    };
    let count = walls.len();
    (count > 0).then(|| {
        Message::new(
            format!(
                "{} beside the bottom plate: {}. That is so on another wall, with a foot that is not level and without a bottom plate.",
                plural(count, "One wall gets no fixing batten", "Some walls get no fixing batten"),
                names(Language::English)
            ),
            format!(
                "{} neben der Schwelle: {}. Das ist so auf einer anderen Wand, bei schrägem Fuß und ohne Schwelle.",
                plural(count, "Eine Wand bekommt kein Anschlagholz", "Einige Wände bekommen kein Anschlagholz"),
                names(Language::German)
            ),
        )
    })
}

/// Walls whose next sheet on the room side leaves less room than the timber takes.
fn say_tight(
    laid: &[Laid<'_>],
    taken: &[Taken],
    name: &impl Fn(WallId, Language) -> String,
) -> Vec<Message> {
    let mut groups: BTreeMap<(i64, i64), Vec<WallId>> = BTreeMap::new();
    for own in laid {
        let is_there = taken.iter().any(|taken| taken.wall == own.wall.id);
        if let Some(room) = own.room().filter(|_| is_there) {
            let tenths = |value: f64| (value * 10.0).round() as i64;
            let key = (tenths(own.rule.width), tenths(room));
            let walls = groups.entry(key).or_default();
            if !walls.contains(&own.wall.id) {
                walls.push(own.wall.id);
            }
        }
    }
    let groups = groups.into_iter().map(|((width, room), walls)| {
        let names = |language| {
            let names = walls.iter().map(|wall| name(*wall, language));
            listed(&names.collect::<Vec<_>>(), language)
        };
        let short = |value: i64, language| short(value as f64 / 10.0, language);
        Message::new(
            format!(
                "The fixing batten is {} mm wide, but the next sheet on the room side is only {} mm away: {}. They run into each other there.",
                short(width, Language::English),
                short(room, Language::English),
                names(Language::English)
            ),
            format!(
                "Das Anschlagholz ist {} mm breit, die nächste Platte auf der Raumseite aber nur {} mm entfernt: {}. Dort stecken beide ineinander.",
                short(width, Language::German),
                short(room, Language::German),
                names(Language::German)
            ),
        )
    });
    groups.collect()
}

/// Pieces of plate beside which there is no room for a timber with two screws.
fn say_short(
    laid: &[Laid<'_>],
    short: &[(WallId, f64)],
    name: &impl Fn(WallId, Language) -> String,
) -> Option<Message> {
    let needed = laid.iter().filter(|own| {
        let mut short = short.iter();
        short.any(|(wall, _)| *wall == own.wall.id)
    });
    let needed = needed.map(|own| own.rule.shortest()).fold(0.0, f64::max);
    let places = |language| with_lengths(short, name, language);
    let count = short.len();
    (count > 0).then(|| {
        Message::new(
            format!(
                "At {count} {} beside the bottom plate there is no room for a fixing batten with two screws, so there is none: {}. It needs {} mm.",
                plural(count, "place", "places"),
                places(Language::English),
                number(at_least(needed), 0, Language::English)
            ),
            format!(
                "An {count} {} neben der Schwelle ist kein Platz für ein Anschlagholz mit zwei Schrauben, dort liegt also keines: {}. Nötig sind {} mm.",
                plural(count, "Stelle", "Stellen"),
                places(Language::German),
                number(at_least(needed), 0, Language::German)
            ),
        )
    })
}

/// The last steps of a key of such a timber at walls, floors and stairs with other numbers. What has no new number has
/// nothing to do with the copy, and the name stays free.
pub(crate) fn renamed(steps: &mut [String], numbers: &Numbers) {
    let [_, word, before, ..] = steps else { return };
    if word != WORD {
        return;
    }
    let kinds = [
        ("w", "wall"),
        ("f", "floor"),
        ("e", "floor"),
        ("s", "stair"),
    ];
    let mut new = kinds
        .into_iter()
        .filter_map(|(prefix, kind)| renumber(before, prefix, kind, numbers));
    if let Some(new) = new.next() {
        *before = new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate from 0 to 6000 with a joint of elements at 4000 that nobody sees, and what is in the way. Each gap is named
    /// by what makes it, however many others come before it.
    #[test]
    fn pieces_are_named_by_what_is_before_them() {
        let gap = |from: f64, to: f64, name: &str| {
            let rank = u8::from(!name.starts_with('o'));
            Gap::new((from, to), rank, name.to_owned())
        };
        let door = gap(2000.0, 3010.0, "o3");
        for (gaps, pieces) in [
            (vec![], vec![(0.0, 6000.0, "start")]),
            (
                vec![door.clone()],
                vec![(0.0, 2000.0, "start"), (3010.0, 6000.0, "o3")],
            ),
            // A door before it takes nothing from the piece behind the other one.
            (
                vec![door.clone(), gap(500.0, 1500.0, "o7")],
                vec![
                    (0.0, 500.0, "start"),
                    (1500.0, 2000.0, "o7"),
                    (3010.0, 6000.0, "o3"),
                ],
            ),
            // The other wall of the corner and its timber, and a wall right beside the door.
            (
                vec![
                    gap(-160.0, 0.0, "w4"),
                    gap(0.0, 60.0, "w4"),
                    gap(3010.0, 3110.0, "w5"),
                    door,
                ],
                vec![(60.0, 2000.0, "start"), (3110.0, 6000.0, "o3")],
            ),
        ] {
            let found = free(&[(0.0, 6000.0)], &gaps, "start");
            let found: Vec<(f64, f64, &str)> = found
                .iter()
                .map(|((from, to), name)| (*from, *to, name.as_str()))
                .collect();
            assert_eq!(found, pieces, "{gaps:?}");
        }
    }

    /// What stands in a file is no reason for endless work, and the names of a copy keep what counts them.
    #[test]
    fn what_a_file_says_is_looked_at_and_names_follow_a_copy() {
        let stand = |height: f64, to: f64, name: &str, count: usize| Stand {
            parts: vec![StandPart {
                from: 0.0,
                to,
                height,
                name: "start".to_owned(),
            }],
            gaps: vec![(1.0, 2.0, name.to_owned()); count],
        };
        for (own, sound) in [
            (stand(-90.0, 6000.0, "e2", 3), true),
            (stand(-90.0, 6000.0, "e2", MOST_PLACES + 1), false),
            (stand(-1e9, 6000.0, "e2", 1), false),
            (stand(f64::NAN, 6000.0, "e2", 1), false),
            (stand(0.0, f64::INFINITY, "e2", 1), false),
            (stand(0.0, 6000.0, "w1/foot-batten", 1), false),
        ] {
            assert_eq!(is_sound(&own), sound, "{:?} {}", own.parts, own.gaps.len());
        }
        let numbers = Numbers::from([(("wall", 5), 12), (("floor", 2), 7), (("stair", 2), 9)]);
        for (old, new) in [
            ("w5-2", "w12-2"),
            ("e2", "e7"),
            ("f2-3", "f7-3"),
            ("s2", "s9"),
            ("start-2", "start-2"),
        ] {
            let mut steps = ["w1", WORD, old, "3"].map(str::to_owned);
            renamed(&mut steps, &numbers);
            assert_eq!(steps, ["w1", WORD, new, "3"]);
        }
    }
}
