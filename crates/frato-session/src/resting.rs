//! Floors above walls that do not reach up to them. Nothing moves then, so it is told, at the change and by `model.check`.
//! For roofs `aloft.rs` and `bearing.rs` do that. Specification: `docs/specs/floor.md`, section 7.

use std::collections::BTreeSet;

use frato_command::{Language, Message};
use frato_floor::{End, FloorOutput, Role};
use frato_geom::{Aabb, DVec2, DVec3, Frame, Shape};
use frato_timber::ElementId;
use frato_wall::Wall;

use crate::boards::short;
use crate::checks::{Finding, Info, Severity, boxes_meet, guarded};
use crate::constructions::{Change, rework};
use crate::doc::Doc;
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floor_walls::{supports, wall_top};
use crate::floors::{EVEN, floors_of};
use crate::gables::{height_at, link_of, listed};
use crate::geometry::Geometry;
use crate::lifting::{Unit, raise, unit_name};
use crate::onward::Line;
use crate::recipe::{Plans, Recipe};
use crate::specs::t;
use crate::stacking::LEVEL;
use crate::wall_outline::{inside, studs};
use crate::wall_plan::{direction, inward};
use crate::walls::{end_level, plans_mut, walls_of};

/// What ends this close below the joists still carries them, in mm.
const NEAR: f64 = 3.0;
/// A wall that ends further below is one of half height and meant so, in mm.
const FAR: f64 = 300.0;
/// A wall that joists only pass on over may end so far below them: it is to carry nothing, in mm.
const PASSED: f64 = 20.0;
/// Lines whose directions have a greater product than this run along each other.
const ALONG: f64 = 0.7;
/// Timbers that meet a wall at less than this (sine of the angle) lie along it.
const FLAT: f64 = 0.2;
/// So far beside the edge of a floor it is asked whether a wall goes on under it, in mm.
const BESIDE: f64 = 1.0;

/// The air between a wall and the floor over it.
#[derive(Debug, Clone, Copy)]
struct Air {
    wall: u32,
    least: f64,
    most: f64,
    /// The top of the wall where there is most.
    place: DVec3,
    /// With this height the wall reaches the floor all along.
    height: f64,
    is_level: bool,
}

impl Air {
    /// None if the wall is not under the floor, or goes up beside it.
    fn over(wall: &Wall, floor: &FloorPlan) -> Option<Self> {
        let highest = if floor.slope.is_some() {
            let [_, high] = floor.heights(crate::floor_plan::Surface::Bottom);
            high
        } else {
            floor.lowest(Surface::Bottom)
        };
        if wall_top(wall) > highest + EVEN {
            return None;
        }
        let along = direction(wall);
        let left = along.perp();
        let ([right_face, left_face], top_if_level) = studs(wall, left);
        let across = left * f64::midpoint(right_face, left_face);
        let start = wall.start + across;
        let rise = wall
            .cross
            .top
            .map_or(0.0, |by| by * across.dot(inward(wall)));
        let corners = &floor.corners;
        let edges = corners.iter().zip(corners.iter().cycle().skip(1));
        let crossed = edges.filter_map(|(from, to)| {
            let turn = along.perp_dot(*to - *from);
            (turn != 0.0).then(|| (*from - start).perp_dot(*to - *from) / turn)
        });
        let crossed = crossed.flat_map(|u| [u - BESIDE, u + BESIDE]);
        let breaks = wall.line.iter().map(|point| point.x);
        let ends = [0.0, wall.length() / 2.0, wall.length()];
        let places = crossed.chain(breaks).chain(ends);
        let under = places
            .filter(|u| (0.0..=wall.length()).contains(u) && inside(corners, start + along * *u));
        let airs = under.map(|u| {
            let top = if wall.line.is_empty() {
                wall_top(wall)
            } else {
                height_at(wall, u) + rise
            };
            let at: DVec2 = start + along * u;
            let bottom = floor.height_at(crate::floor_plan::Surface::Bottom, at);
            Self {
                wall: wall.id.0,
                least: bottom - top,
                most: bottom - top,
                place: at.extend(top),
                height: wall.height + bottom - top_if_level,
                is_level: wall.line.is_empty(),
            }
        });
        airs.reduce(|all, own| Self {
            least: all.least.min(own.least),
            ..if own.most > all.most { own } else { all }
        })
    }
}

/// The walls that carry a floor. Those between which it hangs are among them; there is no [`Air`] over them.
fn carriers(plans: &Plans, floor: &FloorPlan) -> BTreeSet<u32> {
    let walls = supports(plans, floor).into_iter();
    walls.filter(|own| !own.on_top).map(|own| own.id).collect()
}

/// The air over the walls under a floor that are meant. A wall that ends at the rafters follows its roof and carries no floor.
fn airs(plans: &Plans, floor: &FloorPlan, is_meant: impl Fn(u32) -> bool) -> Vec<Air> {
    let own = walls_of(plans).filter(|wall| is_meant(wall.id.0));
    let own = own.filter(|wall| link_of(plans, wall.id.0).is_none_or(|link| link.level));
    own.filter_map(|wall| Air::over(wall, floor)).collect()
}

/// A box in a frame of its own.
type Placed = (Frame, Aabb);

/// The box over the studs of a wall, or over all of its layers, between two heights.
fn over_wall(wall: &Wall, is_whole: bool, low: f64, high: f64) -> Option<Placed> {
    let along = direction(wall);
    let left = along.perp();
    let into = inward(wall).dot(left) * wall.thickness();
    let [from, to] = if is_whole {
        [into.min(0.0), into.max(0.0)]
    } else {
        studs(wall, left).0
    };
    let frame = Frame::new(wall.start.extend(0.0), along.extend(0.0), left.extend(0.0));
    let around = Aabb {
        min: DVec3::new(0.0, from, low),
        max: DVec3::new(wall.length(), to, high),
    };
    frame.ok().map(|frame| (frame, around))
}

fn meet(a: &Placed, b: &Placed) -> bool {
    boxes_meet((&a.0, &a.1), (&b.0, &b.1))
}

type CutPart<'a> = (&'a Info, &'a dyn Geometry);

struct Support<'a> {
    blank: Placed,
    cut: Option<CutPart<'a>>,
}

/// The ends of the finished stock over the studs. When the whole part is above
/// the studs its exact heights already answer this, even with many notches.
fn over_studs((frame, around): &Placed, (info, geometry): CutPart<'_>) -> Option<(f64, f64)> {
    let done = info.done.as_ref().filter(|done| done.is_solid())?;
    let at = frame.relative(&info.frame).ok()?;
    let bounds = guarded(|| geometry.bounds(&done.solid, &at)).ok()?;
    if !boxes_meet((&Frame::WORLD, around), (&Frame::WORLD, &bounds)) {
        return None;
    }
    let (low, high) = (bounds.min.z, bounds.max.z);
    let inside = (bounds.min - around.min)
        .min(around.max - bounds.max)
        .truncate();
    if inside.min_element() >= -1e-6 {
        return Some((low, high));
    }
    // On a projecting part the full height may be left only beyond the wall.
    let origin = around.min.with_z(low - NEAR);
    let size = around.size().with_z(high - low + 2.0 * NEAR);
    let column = Shape::block(Frame::WORLD.moved(origin).ok()?, size).ok()?;
    let solid = guarded(|| geometry.joined(&[column], &[])).ok()?;
    let shared = guarded(|| geometry.common(&solid, &done.solid, &at)).ok()??;
    Some((shared.bounds.min.z, shared.bounds.max.z))
}

/// Its girders and their posts.
fn girders<'a>(built: &FloorOutput) -> impl Iterator<Item = Support<'a>> + '_ {
    let own = built.members.iter();
    let own = own.filter(|own| matches!(own.role, Role::Girder | Role::Post));
    own.map(|own| {
        let max = DVec3::new(own.length, own.section.width, own.section.height);
        let min = DVec3::ZERO;
        Support {
            blank: (own.frame, Aabb { min, max }),
            cut: None,
        }
    })
}

/// Whether something lies on a wall that ends level and reaches up to the floor, such as a girder or a loose wall plate.
fn is_packed(wall: &Wall, floor: &FloorPlan, things: &[Support<'_>]) -> bool {
    if !wall.line.is_empty() {
        return false;
    }
    let heights = |(frame, around): &Placed| {
        let corners = (0..8u8).map(|n| {
            let pick = |bit: u8, low: f64, high: f64| if n & bit == 0 { low } else { high };
            let (min, max) = (around.min, around.max);
            let (x, y) = (pick(1, min.x, max.x), pick(2, min.y, max.y));
            let corner = DVec3::new(x, y, pick(4, min.z, max.z));
            frame.point_to_world(corner).z
        });
        corners.fold((f64::MAX, f64::MIN), |(low, high), z| {
            (low.min(z), high.max(z))
        })
    };
    let mut top = wall_top(wall);
    while top < floor.height_at(Surface::Bottom, wall.start) - NEAR {
        let place = over_wall(wall, false, top - NEAR, top + 2.0 * NEAR);
        let on = things.iter().filter_map(|thing| {
            let place = place.as_ref()?;
            let (low, high) = heights(&thing.blank);
            if low > top + NEAR || high <= top + NEAR || !meet(place, &thing.blank) {
                return None;
            }
            let (low, high) = match thing.cut {
                Some(cut) => over_studs(place, cut)?,
                None => (low, high),
            };
            ((low - top).abs() <= NEAR && high > top + NEAR).then_some(high)
        });
        match on.reduce(f64::max) {
            Some(high) => top = high,
            None => return false,
        }
    }
    true
}

/// Whether the edge of a floor lies along over a wall, or joists end over it that hang in nothing there. Over other walls they
/// only pass on.
fn is_for_ends(wall: &Wall, floor: &FloorPlan, built: Option<&FloorOutput>) -> bool {
    let (_, seen, half) = across_wall(wall);
    let nexts = floor.corners.iter().cycle().skip(1);
    let mut edges = floor.corners.iter().zip(nexts);
    let is_edge_over = edges.any(|(from, to)| {
        let (from, to) = (seen(*from), seen(*to));
        let way = to - from;
        if way.normalize_or_zero().x.abs() <= ALONG {
            return false;
        }
        // Where along the edge it comes between two lines.
        let between = |at: f64, by: f64, low: f64, high: f64| -> [f64; 2] {
            if by == 0.0 {
                let is_in = (low..=high).contains(&at);
                return if is_in { [0.0, 1.0] } else { [1.0, 0.0] };
            }
            let (a, b) = ((low - at) / by, (high - at) / by);
            [a.min(b), a.max(b)]
        };
        let [a, b] = between(from.x, way.x, 0.0, wall.length());
        let [c, d] = between(from.y, way.y, -half, half);
        (b.min(d).min(1.0) - a.max(c).max(0.0)) * way.length() > BESIDE
    });
    let Some(built) = built.filter(|_| !is_edge_over) else {
        return is_edge_over;
    };
    ending_at(wall, floor, built).next().is_some()
}

fn across_wall(wall: &Wall) -> (DVec2, impl Fn(DVec2) -> DVec2 + '_, f64) {
    let along = direction(wall);
    let left = along.perp();
    let into = inward(wall).dot(left) * wall.thickness();
    // From its start: how far along it, and how far beside its middle.
    let seen = move |at: DVec2| {
        let away = at - wall.start;
        DVec2::new(away.dot(along), away.dot(left) - into / 2.0)
    };
    let half = into.abs() / 2.0 + BESIDE;
    (left, seen, half)
}

pub(crate) fn ending_at<'a>(
    wall: &'a Wall,
    floor: &FloorPlan,
    built: &'a FloorOutput,
) -> impl Iterator<Item = &'a frato_floor::Member> {
    let (left, seen, half) = across_wall(wall);
    // Pieces side by side run past each other.
    let past = if floor.rules.split {
        floor.rules.overlap / 2.0
    } else {
        0.0
    };
    let members = built.members.iter().enumerate();
    let joists = members.filter(move |(_, own)| {
        matches!(
            own.role,
            Role::Joist | Role::Edge | Role::Trimmer | Role::Tail | Role::OnWall | Role::BesideWall
        ) && own.frame.x().truncate().dot(left).abs() > FLAT
    });
    joists.filter_map(move |(at, own)| {
        let mut ends = [(End::Start, 0.0), (End::End, own.length)].into_iter();
        ends.any(|(end, x)| {
            let place = DVec3::new(x, own.section.width / 2.0, 0.0);
            let place = seen(own.frame.point_to_world(place).truncate());
            let mut held = built.connections.iter();
            (0.0..=wall.length()).contains(&place.x)
                && place.y.abs() <= half + past
                && !held.any(|own| own.guest == at && own.guest_end == end)
        })
        .then_some(own)
    })
}

fn titles(floor: &FloorPlan) -> [String; 2] {
    [Language::English, Language::German].map(|language| floor.title(language))
}

/// The height with which a wall reaches the floor again, as it is typed, and whether what lies above it stays.
fn way_up(plans: &Plans, floor: &FloorPlan, air: &Air) -> (f64, bool) {
    let height = (air.height * 10.0).round() / 10.0;
    // One that ends so little below the floor still counts as carrying it, and would lift it by as much as it goes up.
    let stays = air.least > LEVEL && carriers(plans, floor).contains(&air.wall);
    (height, stays)
}

/// The command that brings a wall up to the floor again.
fn line_up(plans: &Plans, floor: &FloorPlan, air: &Air) -> Line {
    let line = Line::new(
        "wall.edit",
        t("Up to the floor again", "Wieder bis unter die Decke"),
    );
    let mut line = line.called("wall", t("wall", "wand"), air.wall);
    if !air.is_level {
        line = line.with("top", "level");
    }
    let (height, stays) = way_up(plans, floor, air);
    let line = line.called("height", t("height", "höhe"), height);
    if stays {
        line.with("lift_above", false)
    } else {
        line
    }
}

/// Whether that command does it: tried on a copy, the wall gets there and runs into nothing. `things` are the parts that
/// belong to no wall and no floor, with the girders of all floors.
fn is_way_free(doc: &Doc, floor: &FloorPlan, air: &Air, things: &[Support<'_>]) -> bool {
    let before = doc.constructions.plans();
    let (height, stays) = way_up(&before, floor, air);
    let Some(wall) = walls_of(&before).find(|wall| wall.id.0 == air.wall) else {
        return false;
    };
    let room = over_wall(
        wall,
        true,
        floor.height_at(Surface::Bottom, air.place.truncate()) - air.most,
        floor.height_at(Surface::Bottom, air.place.truncate()),
    );
    if room.is_none_or(|room| things.iter().any(|thing| meet(&room, &thing.blank))) {
        return false;
    }
    let mut after = before.clone();
    for wall in plans_mut(&mut after).flat_map(|plan| &mut plan.set.walls) {
        if wall.id.0 == air.wall {
            wall.height = height;
        }
    }
    if !air.is_level && end_level(&mut after, air.wall).is_err() {
        return false;
    }
    if !stays {
        raise(&before, &mut after);
    }
    rework(&mut doc.clone(), Change::to(after), &mut Vec::new()).is_ok()
}

fn say(plans: &Plans, floor: &FloorPlan, air: &Air, line: Option<Line>) -> Message {
    let [en, de] = titles(floor);
    let [by, um] = [Language::English, Language::German].map(|own| short(air.most, own));
    let [mut over, ueber] = [Language::English, Language::German]
        .map(|language| unit_name(plans, Unit::Wall(air.wall), language));
    if over == format!("Wall {}", air.wall) {
        over.make_ascii_lowercase();
    }
    let mut text = Message::new(
        format!("{en} lies up to {by} above {over}: its joists have no bearing there."),
        format!("{de} liegt bis zu {um} über {ueber}: Dort haben die Balken kein Auflager."),
    );
    let Some(line) = line else {
        return text;
    };
    let (up, hoch) = line.quoted();
    text.en += &format!(" {up} brings the wall up to it again.");
    text.de += &format!(" {hoch} bringt die Wand wieder darunter.");
    text.going_on(line)
}

/// Of a wall under which joists only pass on: nothing is wrong if it is a partition.
fn say_passed(plans: &Plans, floor: &FloorPlan, air: &Air, line: Option<Line>) -> Message {
    let [mut en, de] = titles(floor);
    if en == format!("Floor {}", floor.number) {
        en.make_ascii_lowercase();
    }
    let [wall, wand] = [Language::English, Language::German]
        .map(|language| unit_name(plans, Unit::Wall(air.wall), language));
    let [by, um] = [Language::English, Language::German].map(|own| short(air.most, own));
    let (up_to, bis_zu) = if air.is_level {
        ("", "")
    } else {
        ("up to ", "bis zu ")
    };
    let mut text = Message::new(
        format!(
            "{wall} ends {up_to}{by} below {en} and carries nothing of it. Right for a partition"
        ),
        format!(
            "{wand} endet {bis_zu}{um} unter {de} und trägt sie nicht. Bei einer Trennwand ist das richtig"
        ),
    );
    let Some(line) = line else {
        text.en += ".";
        text.de += ".";
        return text;
    };
    let (up, hoch) = line.quoted();
    text.en += &format!("; if it is to carry: {up}.");
    text.de += &format!("; soll sie tragen: {hoch}.");
    text.going_on(line)
}

/// The walls that carry a floor by something that lies on them. Those of the storey above do not.
fn packed(plans: &Plans, floor: &FloorPlan, things: &[Support<'_>]) -> BTreeSet<u32> {
    let walls = walls_of(plans)
        .filter(|wall| wall_top(wall) < floor.height_at(Surface::Bottom, wall.start) - NEAR);
    let walls = walls.filter(|wall| is_packed(wall, floor, things));
    walls.map(|wall| wall.id.0).collect()
}

/// The floors with the walls that carried them before a change and end further below them after it.
fn loosened<'a>(before: &Plans, after: &'a Plans) -> Vec<(&'a FloorPlan, Air)> {
    let mut found = Vec::new();
    for floor in floors_of(after) {
        let Some(old) = floors_of(before).find(|old| old.number == floor.number) else {
            continue;
        };
        let walls = carriers(before, old);
        let known = airs(before, old, |wall| walls.contains(&wall));
        let is_new = |air: &Air| {
            let was = known.iter().find(|was| was.wall == air.wall);
            air.most > NEAR && was.is_none_or(|was| air.most > was.most + LEVEL)
        };
        let now = airs(after, floor, |wall| walls.contains(&wall));
        let mut now: Vec<Air> = now.into_iter().filter(is_new).collect();
        if !now.is_empty() && !floor.girders.is_empty() {
            let built = floor.worked_out().ok();
            let girders: Vec<_> = built.iter().flat_map(girders).collect();
            let packed = packed(after, floor, &girders);
            now.retain(|air| !packed.contains(&air.wall));
        }
        found.extend(now.into_iter().map(|air| (floor, air)));
    }
    found
}

/// The walls that [`remarks`] names.
pub(crate) fn told_walls(before: &Plans, after: &Plans) -> BTreeSet<u32> {
    let found = loosened(before, after).into_iter();
    found.map(|(_, air)| air.wall).collect()
}

/// What to say of walls that no longer reach a floor after a change. A gap that was there before is not told again.
pub(crate) fn remarks(before: &Plans, after: &Plans) -> Vec<Message> {
    let found = loosened(before, after).into_iter();
    let found = found.map(|(floor, air)| {
        let line = line_up(after, floor, &air);
        say(after, floor, &air, Some(line))
    });
    found.collect()
}

/// The boxes of the parts that belong to no wall and no floor.
fn other_parts<'a>(doc: &Doc, cut: impl Fn(ElementId) -> Option<CutPart<'a>>) -> Vec<Support<'a>> {
    let owners = doc.constructions.owners();
    let own = doc.constructions.iter();
    let own = own.filter(|own| matches!(own.recipe, Recipe::Walls(_) | Recipe::Floor(_)));
    let own: BTreeSet<u64> = own.map(|own| own.id).collect();
    let all = doc.model.elements();
    let others = all.filter(|(id, _)| owners.get(id).is_none_or(|(home, _)| !own.contains(home)));
    others
        .filter_map(|(id, part)| {
            Some(Support {
                blank: (part.frame, part.own_bounds()?),
                cut: cut(id),
            })
        })
        .collect()
}

/// Walls that end a little below a floor which others carry, and floors that no wall carries any more. `walls` are the parts of walls
/// with the number of their wall, and `plates` those among them that lie at the top; `is_meant` says which parts the user asked about.
pub(crate) fn findings<'a>(
    doc: &Doc,
    plans: &Plans,
    walls: &[(u32, ElementId)],
    plates: &BTreeSet<ElementId>,
    cut: impl Fn(ElementId) -> Option<CutPart<'a>>,
    is_meant: impl Fn(ElementId) -> bool,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut things: Option<Vec<Support<'_>>> = None;
    for floor in floors_of(plans) {
        // A wall that carries a floor below this one ends where it should.
        let lower = floors_of(plans)
            .filter(|other| other.lowest(Surface::Top) < floor.lowest(Surface::Bottom));
        let lower: BTreeSet<u32> = lower.flat_map(|other| carriers(plans, other)).collect();
        let all = airs(plans, floor, |wall| !lower.contains(&wall));
        if all.iter().all(|air| air.most <= NEAR) {
            continue;
        }
        let things = things.get_or_insert_with(|| {
            let built = floors_of(plans).filter_map(|floor| floor.worked_out().ok());
            let girders = built.flat_map(|built| girders(&built).collect::<Vec<_>>());
            girders.chain(other_parts(doc, &cut)).collect()
        });
        let packed = packed(plans, floor, things);
        let carriers = carriers(plans, floor);
        let is_carried = carriers.iter().any(|wall| {
            let air = all.iter().find(|air| air.wall == *wall);
            air.is_none_or(|air| air.least <= NEAR)
        }) || !packed.is_empty();
        let mut low = all;
        low.retain(|air| air.most > NEAR && air.most <= FAR && !packed.contains(&air.wall));
        let mut tell = |airs: &[Air], severity: Severity, text: &dyn Fn() -> Message| {
            let own = walls.iter();
            let own = own.filter(|(wall, _)| airs.iter().any(|air| air.wall == *wall));
            let own: Vec<ElementId> = own.map(|(_, part)| *part).collect();
            if own.iter().any(|part| is_meant(*part)) {
                let mut finding = Finding::new("above", severity, text());
                // A wall of masonry has no plates.
                let upper = own.iter().filter(|part| plates.contains(part));
                let upper: Vec<u64> = upper.map(|part| part.0).collect();
                finding.elements = if upper.is_empty() {
                    own.iter().map(|part| part.0).collect()
                } else {
                    upper
                };
                let widest = airs.iter().max_by(|a, b| a.most.total_cmp(&b.most));
                finding.place = widest.map(|air| air.place);
                findings.push(finding);
            }
        };
        if is_carried {
            let built = floor.worked_out().ok().filter(|_| !low.is_empty());
            for air in &low {
                let mut own = walls_of(plans).filter(|wall| wall.id.0 == air.wall);
                let is_bare = own.any(|wall| is_for_ends(wall, floor, built.as_ref()));
                if !is_bare && air.most <= PASSED {
                    continue;
                }
                let severity = if is_bare {
                    Severity::Warning
                } else {
                    Severity::Hint
                };
                tell(std::slice::from_ref(air), severity, &|| {
                    let is_free = is_way_free(doc, floor, air, things);
                    let line = is_free.then(|| line_up(plans, floor, air));
                    if is_bare {
                        say(plans, floor, air, line)
                    } else {
                        say_passed(plans, floor, air, line)
                    }
                });
            }
            continue;
        }
        // Girders on posts or a timber-framed wall may hold it, and then it is not sure that these walls were to do so.
        let is_held = !floor.girders.is_empty()
            || (plans.values()).any(|plan| matches!(plan.recipe, Recipe::Timberwall(_)));
        // It keeps the walls that it lay on when it lies on none any more.
        let known = floor.walls.iter().filter(|wall| !wall.on_top);
        let known: BTreeSet<u32> = known.map(|wall| wall.id).collect();
        // If the last one was deleted it does not lie on any that is left, but the drawing knows that it belongs on these.
        let is_aloft = doc.aloft.iter().any(|own| own.floor == floor.number);
        low.retain(|air| is_aloft || known.contains(&air.wall));
        if is_held || low.is_empty() {
            continue;
        }
        let most = low.iter().map(|air| air.most).fold(0.0, f64::max);
        let [by, um] = [Language::English, Language::German].map(|own| short(most, own));
        let [en, de] = titles(floor);
        let walls: Vec<u32> = low.iter().map(|air| air.wall).collect();
        let (over, ueber) = listed(&walls);
        let text = Message::new(
            format!(
                "{en} lies on no wall any more, up to {by} above {over}: its joists have no bearing."
            ),
            format!(
                "{de} liegt auf keiner Wand mehr, bis zu {um} über {ueber}: Ihre Balken haben kein Auflager."
            ),
        );
        tell(&low, Severity::Warning, &|| text.clone());
    }
    findings
}
