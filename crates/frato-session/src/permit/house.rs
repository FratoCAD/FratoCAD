//! The house as the plans of a permit see it: slopes, ridges, heights and what hides what.

use std::collections::{BTreeSet, HashMap};

use frato_command::{Language, Message};
use frato_drawing::{Figures, HeightMark, Note, Pitch, WallFace};
use frato_geom::{Aabb, Areas, DVec2, DVec3};
use frato_roof::{LineKind, Roof};
use frato_wall::{Opening, Wall};

use super::timbers::Loose;
use super::{BESIDE, CUT, FLAT, SAME, degrees, height_text, same};
use crate::closed::{block, middle_of, stretches};
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::ground_plan::{AT_FLOOR, Lie};
use crate::one_level::{PLAN, is_in_storey};
use crate::plan_sheets::Scope;
use crate::roof_plan::RoofPlan;
use crate::storey_names::is_same;
use crate::wall_lines::{hull, key_of};
use crate::wall_plan::{direction, inward};

/// The most faces of walls that a view gets.
const MOST_FACES: usize = 400;

/// An area for the word on a slope that is smaller than this is none, in mm².
const LEAST_SLOPE: f64 = 1.0e6;
/// Of the edge of a slope that is partly hidden so many pieces are looked at.
const PIECES: u32 = 40;
/// The answer names another storey whose floor is no farther from ±0.00 than this, in mm.
pub(super) const ONE_GROUND: f64 = 1500.0;
/// Tops of floors nearer to each other than this are one, in mm.
const LEVEL: f64 = 1.0;
/// What the ground storey is called, in large or small letters.
const GROUND_STOREY: [&str; 4] = ["EG", "Erdgeschoss", "ground floor", "GF"];
/// What is seen of the edge of a slope must be longer than this to carry its pitch, in mm.
const LEAST_EDGE: f64 = 2000.0;

/// A plane part of a roof or a dormer, with its covering.
pub(super) struct Slope {
    /// Which roof it is of, by its place in [`House::roofs`], and which dormer of it.
    pub(super) of: (usize, Option<usize>),
    /// The roof by its number and its side by the number that this keeps. Several sides in one line can share a slope.
    pub(super) keys: Vec<String>,
    pub(super) polygon: Vec<DVec3>,
    pub(super) uphill: DVec2,
    pub(super) pitch: f64,
}

impl Slope {
    /// Those of a roof, which is at this place in [`House::roofs`].
    pub(super) fn all_of(at: usize, own: &Covered<'_>) -> Vec<Self> {
        let number = own.plan.number;
        let surfaces = own.roof.surfaces.iter().filter_map(|surface| {
            let part = match surface.band {
                0 => String::new(),
                band => format!("-part-{band}"),
            };
            let sides = surface.sides.iter().map(|side| own.plan.side_id(*side));
            let keys = sides.map(|side| format!("pitch-{number}-side-{side}{part}"));
            Some(Self {
                keys: keys.collect(),
                ..Self::of((at, None), surface.polygon.clone())?
            })
        });
        let mut all: Vec<Self> = surfaces.collect();
        // Dormers stand on the whole roof, also where a side roof hides some of it.
        let whole = own.plan.whole().ok();
        let dormers = whole.iter().flat_map(|whole| own.plan.placed(whole));
        for (which, dormer) in dormers.enumerate() {
            let slopes = dormer.outlines().into_iter();
            all.extend(slopes.filter_map(|ring| {
                let slope = Self::of((at, Some(which)), ring)?;
                // As one sees it who stands before it.
                let shape = &dormer.shape;
                let (right, back) = (
                    slope.uphill.dot(shape.right),
                    slope.uphill.dot(shape.uphill),
                );
                let side = match (right.abs() > back.abs(), right > 0.0, back > 0.0) {
                    (true, true, _) => "left",
                    (true, false, _) => "right",
                    (false, _, true) => "front",
                    (false, _, false) => "back",
                };
                let key = format!("pitch-{number}-dormer-{}-{side}", dormer.plan.id);
                Some(Self {
                    keys: vec![key],
                    ..slope
                })
            }));
        }
        all
    }

    fn of(of: (usize, Option<usize>), polygon: Vec<DVec3>) -> Option<Self> {
        let first = *polygon.first()?;
        let nexts = polygon.iter().cycle().skip(1);
        let sides = polygon.iter().zip(nexts);
        let normal: DVec3 = sides.map(|(a, b)| (*a - first).cross(*b - first)).sum();
        let normal = normal.try_normalize()?;
        let normal = if normal.z < 0.0 { -normal } else { normal };
        let across = normal.truncate();
        (normal.z > 1e-3).then(|| Self {
            of,
            keys: Vec::new(),
            polygon,
            uphill: -across.normalize_or_zero(),
            pitch: across.length().atan2(normal.z),
        })
    }

    /// Whether another one is a piece of the same plane of the same roof or dormer.
    fn is_one_with(&self, other: &Self) -> bool {
        let normal = self.normal();
        let places = self.polygon.first().zip(other.polygon.first());
        self.of == other.of
            && normal.distance(other.normal()) < 1e-3
            && places.is_some_and(|(a, b)| (*a - *b).dot(normal).abs() < BESIDE)
    }

    pub(super) fn normal(&self) -> DVec3 {
        let level = -self.uphill * self.pitch.sin();
        level.extend(self.pitch.cos())
    }

    fn middle(&self) -> DVec3 {
        self.polygon.iter().sum::<DVec3>() / self.polygon.len().max(1) as f64
    }

    /// Whether it lies over a place of the plan.
    pub(super) fn is_under(&self, at: DVec2) -> bool {
        let ring: Vec<DVec2> = self.polygon.iter().map(|at| at.truncate()).collect();
        Areas::of([ring.as_slice()]).contains(at)
    }

    /// Whether somebody who looks along `toward` sees it as a line.
    pub(super) fn is_from_its_edge(&self, toward: DVec2) -> bool {
        self.pitch > FLAT && self.uphill.dot(toward).abs() < 0.02
    }

    /// Rising edges, nearest first. Joining the extremes can cross the whole face on a skew gable.
    fn edges(&self, toward: DVec2) -> Vec<[DVec3; 2]> {
        let next = self.polygon.iter().cycle().skip(1);
        let mut edges = Vec::new();
        for (&a, &b) in self.polygon.iter().zip(next) {
            let delta = b - a;
            let run = delta.truncate().dot(toward.perp());
            if delta.z.abs() > SAME && run.hypot(delta.z) > LEAST_EDGE {
                edges.push(if a.z < b.z { [a, b] } else { [b, a] });
            }
        }
        let near = |[a, b]: &[DVec3; 2]| (*a + *b).truncate().dot(toward);
        edges.sort_by(|a, b| near(b).total_cmp(&near(a)));
        edges
    }

    /// Whether a level line from this place towards the viewer runs through it.
    fn hides(&self, at: DVec3, toward: DVec2, within: f64) -> bool {
        let normal = self.normal();
        let turn = normal.dot(toward.extend(0.0));
        let Some(first) = self.polygon.first().filter(|_| turn.abs() > 1e-6) else {
            return false;
        };
        let far = normal.dot(*first - at) / turn;
        let ring: Vec<DVec2> = self.polygon.iter().map(|at| at.truncate()).collect();
        far > BESIDE
            && far < within
            && Areas::of([ring.as_slice()]).contains(at.truncate() + toward * far)
    }

    /// The stretches of the surface in a section, also when the plane goes
    /// through a corner or the polygon leaves the cut and enters it again.
    pub(super) fn traces(&self, at: DVec2, toward: DVec2) -> Vec<[DVec3; 2]> {
        let away = |point: &DVec3| (point.truncate() - at).dot(toward);
        let nexts = self.polygon.iter().cycle().skip(1);
        let mut met: Vec<_> = self
            .polygon
            .iter()
            .zip(nexts)
            .filter_map(|(a, b)| {
                let (from, to) = (away(a), away(b));
                ((from < 0.0) != (to < 0.0)).then(|| a.lerp(*b, from / (from - to)))
            })
            .collect();
        let along = |p: &DVec3| p.truncate().dot(toward.perp());
        met.sort_by(|a, b| along(a).total_cmp(&along(b)));
        let (pairs, _) = met.as_chunks::<2>();
        pairs
            .iter()
            .filter(|[from, to]| from.distance(*to) >= 1.0)
            .copied()
            .collect()
    }

    /// The line in which a plumb plane cuts it, from its lower to its upper end.
    pub(super) fn cut(&self, at: DVec2, toward: DVec2) -> Option<[DVec3; 2]> {
        let away = |point: &DVec3| (point.truncate() - at).dot(toward);
        let nexts = self.polygon.iter().cycle().skip(1);
        let met = self.polygon.iter().zip(nexts).filter_map(|(a, b)| {
            let (from, to) = (away(a), away(b));
            (from * to < 0.0).then(|| a.lerp(*b, from / (from - to)))
        });
        let met: Vec<DVec3> = met.collect();
        let low = met.iter().min_by(|a, b| a.z.total_cmp(&b.z))?;
        let high = met.iter().max_by(|a, b| a.z.total_cmp(&b.z))?;
        (low.distance(*high) > BESIDE).then_some([*low, *high])
    }
}

/// A roof with what one sees of it.
pub(super) struct Covered<'a> {
    pub(super) plan: &'a RoofPlan,
    pub(super) roof: Roof,
    /// Of its surfaces, in mm².
    pub(super) area: f64,
    /// Square to the surface: the layers on the rafters.
    pub(super) covering: f64,
}

pub(super) struct Storey {
    pub(super) name: Message,
    pub(super) scope: Scope,
    /// What keys call it by: the numbers of the walls that stand in it.
    pub(super) key: String,
    pub(super) foot: f64,
    /// The finished floor.
    pub(super) floor: f64,
    pub(super) floors: OwnFloors,
    /// Where its lowest wall ends.
    pub(super) head: f64,
    /// Its rooms or, if its walls enclose none, what lies between them.
    pub(super) inside: Areas,
    /// Of that, in mm².
    pub(super) area: f64,
    /// Whether its walls enclose a room.
    pub(super) has_rooms: bool,
}

impl Storey {
    /// Whether its name says that it is the ground storey.
    fn is_called_ground(&self) -> bool {
        let names = [&self.name.de, &self.name.en];
        let is_one = |name: &&String| GROUND_STOREY.iter().any(|own| is_same(name, own));
        names.iter().any(is_one)
    }

    /// Whether it stands on another one and at least half of that lies under it.
    fn is_over(&self, under: &Self) -> bool {
        let both = || self.inside.within(&under.inside).area();
        self.foot >= under.head - SAME && both() >= under.area / 2.0
    }

    fn part_at(&self, at: DVec2) -> Option<&Part> {
        self.floors.parts.iter().find(|own| own.within.contains(at))
    }

    /// The foot of the walls around a place.
    pub(super) fn foot_at(&self, at: DVec2) -> f64 {
        self.part_at(at).map_or(self.foot, |own| own.foot)
    }

    /// The top of the floor that lies at a place.
    pub(super) fn top_at(&self, at: DVec2) -> Option<f64> {
        let there = self.part_at(at);
        let parts = self.floors.parts.iter();
        // An attic under a roof alone is in none of them.
        let mut parts = parts.filter(|own| there.is_none_or(|there| std::ptr::eq(*own, there)));
        parts.find_map(|own| {
            let mut floors = own.floors.iter();
            let (top, (_, slope)) = floors.find(|(_, (area, _))| area.contains(at))?;
            Some(*top + slope.map_or(0.0, |s| (at - s.at).dot(s.by)))
        })
    }

    /// The height one stands on at a place: the floor that lies there, else the foot of the walls.
    pub(super) fn floor_at(&self, at: DVec2) -> f64 {
        self.top_at(at).unwrap_or_else(|| self.foot_at(at))
    }
}

/// The storey whose finished floor is ±0.00: the only one that is called the ground storey, else the one with its floor
/// nearest to the height zero of the project. One that encloses rooms goes before a carport or a garden wall, but not
/// before one that stands over it, or a cellar would be the ground storey.
pub(super) fn ground_storey(storeys: &[Storey]) -> Option<&Storey> {
    if let Some(own) = only_called_ground(storeys) {
        return Some(own);
    }
    let closed: Vec<&Storey> = storeys.iter().filter(|own| own.has_rooms).collect();
    let counts = |own: &&Storey| {
        own.has_rooms || closed.is_empty() || closed.iter().any(|under| own.is_over(under))
    };
    let all: Vec<&Storey> = storeys.iter().filter(counts).collect();
    let away = |own: &Storey| own.floor.abs();
    let least = all.iter().map(|own| away(own)).fold(f64::MAX, f64::min);
    let nearest = all.into_iter().filter(|own| away(own) <= least + LEVEL);
    nearest.min_by(|a, b| {
        let closed = b.has_rooms.cmp(&a.has_rooms);
        closed.then(b.area.total_cmp(&a.area))
    })
}

/// The storey that is called the ground storey, if there is exactly one.
pub(super) fn only_called_ground(storeys: &[Storey]) -> Option<&Storey> {
    let mut called = storeys.iter().filter(|own| own.is_called_ground());
    called.next().filter(|_| called.next().is_none())
}

/// Heights that one stands on, each with where it lies or how much that is in mm².
type Tops<T> = Vec<(f64, T)>;

/// The rooms of a storey whose walls stand at one height, and the floors in them.
struct Part {
    foot: f64,
    within: Areas,
    /// The top and the area of each, the highest one first.
    floors: Tops<Patch>,
}

/// The floors of the program that lie in a storey, not beside it or only with a strip of them.
pub(super) struct OwnFloors {
    parts: Vec<Part>,
    /// The heights one sees from above, each with how much of the storey it is, in mm².
    tops: Tops<f64>,
}

impl OwnFloors {
    /// Those near the foot of the walls, for the parts of a storey that have one foot each.
    pub(super) fn of(floors: &[&FloorPlan], parts: Vec<(f64, Areas)>) -> Self {
        let mut tops: Tops<f64> = Vec::new();
        let parts = parts.into_iter().map(|(foot, within)| {
            let (floors, mut seen) = floors_in(floors, foot, &within);
            if floors.is_empty() {
                seen.push((foot, within.area()));
            }
            for (top, share) in seen {
                match tops.iter_mut().find(|(own, _)| (own - top).abs() < LEVEL) {
                    Some((_, all)) => *all += share,
                    None => tops.push((top, share)),
                }
            }
            Part {
                foot,
                within,
                floors,
            }
        });
        let parts = parts.collect();
        Self { parts, tops }
    }

    /// The other heights that are more than a tenth of the storey, each with its area.
    pub(super) fn beside(&self, storey: &Storey) -> impl Iterator<Item = (f64, f64)> {
        let (floor, least) = (storey.floor, storey.area / 10.0);
        let tops = self.tops.iter().copied();
        tops.filter(move |(top, share)| (top - floor).abs() >= SAME && *share > least)
    }
}

type Patch = (Areas, Option<crate::floor_plan::Slope>);

/// The floors near a height that lie within an area, each with its top and without its openings, the highest one first;
/// and the tops one sees from above, each with how much of the area it is, in mm².
fn floors_in(floors: &[&FloorPlan], foot: f64, within: &Areas) -> (Tops<Patch>, Tops<f64>) {
    let whole = within.area();
    let near = floors
        .iter()
        .filter(|own| (own.lowest(Surface::Top) - foot).abs() < AT_FLOOR);
    let own = near.filter_map(|own| {
        let area = Areas::of([own.corners.as_slice()]).without(&House::openings(&[*own]));
        let share = area.within(within).area();
        let is_in = share > 0.0 && share >= area.area().min(whole) / 2.0;
        is_in.then(|| {
            (
                own.lowest(Surface::Top),
                (
                    area,
                    own.slope.map(|s| crate::floor_plan::Slope {
                        at: own.low_corner(),
                        ..s
                    }),
                ),
            )
        })
    });
    let mut all: Tops<Patch> = own.collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut open = within.clone();
    let mut tops: Tops<f64> = Vec::new();
    for (top, (area, _)) in &all {
        let left = open.without(area);
        let seen = open.area() - left.area();
        open = left;
        match tops.last_mut().filter(|(own, _)| own - top < LEVEL) {
            Some((_, share)) => *share += seen,
            None => tops.push((*top, seen)),
        }
    }
    (all, tops)
}

/// The finished floor of a storey with this foot: the top of the largest part, if that is at least half of the storey.
pub(super) fn finished(floors: &[&FloorPlan], foot: f64, inside: &Areas) -> Option<f64> {
    let half = inside.area() / 2.0;
    let (_, tops) = floors_in(floors, foot, inside);
    let tops = tops.into_iter().filter(|(_, share)| *share >= half);
    let most = tops.max_by(|a, b| a.1.total_cmp(&b.1));
    most.map(|(top, _)| top)
}

/// What the plans have to know of the whole house.
pub(super) struct House<'a> {
    pub(super) doc: &'a crate::doc::Doc,
    pub(super) lie: Lie,
    pub(super) walls: Vec<&'a Wall>,
    /// The openings in them.
    pub(super) windows: Vec<&'a Opening>,
    /// The largest one first.
    pub(super) roofs: Vec<Covered<'a>>,
    pub(super) slopes: Vec<Slope>,
    pub(super) floors: Vec<&'a FloorPlan>,
    pub(super) buildings: Vec<Areas>,
    pub(super) storeys: Vec<Storey>,
    /// The middle of the longest flight of the first stair.
    pub(super) flight: Option<DVec2>,
    /// The height that counts as zero.
    pub(super) zero: f64,
    /// The lower edge of the building.
    pub(super) lowest: f64,
    /// Around it on the plan, in the directions of `lie`.
    pub(super) bounds: (DVec2, DVec2),
    /// A building of single timbers and panels, without any walls or roofs of the program.
    pub(super) loose: Option<Loose>,
}

/// The height of a wall so far along its base line.
fn height_at(wall: &Wall, along: f64) -> f64 {
    let pieces = wall.line.iter().zip(wall.line.iter().skip(1));
    let over = pieces.filter(|(from, to)| from.x <= along && along <= to.x);
    let heights = over.map(|(from, to)| {
        let share = (along - from.x) / (to.x - from.x).max(1e-9);
        from.lerp(*to, share.clamp(0.0, 1.0)).y
    });
    heights.reduce(f64::max).unwrap_or(wall.height)
}

impl House<'_> {
    /// What lies between walls that enclose no room: the outline around them.
    pub(super) fn around(walls: &[&Wall]) -> Areas {
        let corners = walls.iter().flat_map(|wall| {
            let out = inward(wall) * wall.thickness();
            [wall.start, wall.end, wall.start + out, wall.end + out]
        });
        Areas::of([hull(corners.collect()).as_slice()])
    }

    pub(super) fn longer_side(&self) -> DVec2 {
        let size = self.bounds.1 - self.bounds.0;
        if size.x >= size.y {
            self.lie.right
        } else {
            self.lie.up
        }
    }

    /// Along the largest roof's ridge, or the ridge indicated by single rafters.
    fn length_way(&self) -> DVec2 {
        let ridges = self
            .roofs
            .first()
            .into_iter()
            .flat_map(|own| &own.roof.lines);
        let ridges = ridges.filter(|line| matches!(line.kind, LineKind::Ridge | LineKind::TopEdge));
        let ways = ridges.map(|line| (line.end - line.start).truncate());
        let longest = ways.max_by(|a, b| a.length().total_cmp(&b.length()));
        let way = longest
            .and_then(|way| way.try_normalize())
            .or_else(|| {
                self.loose
                    .as_ref()?
                    .ridge(self.lie, self.bounds.1 - self.bounds.0)
            })
            .unwrap_or_else(|| self.longer_side());
        // As the house lies on the ground plan, if it is that but for the rounding.
        let own = [self.lie.right, self.lie.up].into_iter();
        let mut own = own.filter(|own| own.dot(way).abs() > 1.0 - 1e-6);
        own.next().unwrap_or(way)
    }

    /// The height of the level cut through a building of single timbers.
    pub(super) fn cut(&self) -> f64 {
        self.lowest + CUT
    }

    pub(super) fn section_toward(&self, way: DVec2, across: bool) -> DVec2 {
        let toward = if across { way } else { way.perp() };
        // As from the front or from the right.
        let is_there = toward.dot(self.lie.right - self.lie.up) > 0.0;
        if is_there { toward } else { -toward }
    }

    /// Where a section runs and from where one looks at it.
    pub(super) fn section(&self, across: bool) -> (DVec2, DVec2) {
        let toward = self.section_toward(self.length_way(), across);
        let world = |at: DVec2| self.lie.world(at);
        let middle = world(self.bounds.0.midpoint(self.bounds.1));
        if let Some(loose) = &self.loose {
            let place = loose.free(self.lie, toward, middle, self.bounds);
            return (middle + toward * (place - middle.dot(toward)), toward);
        }
        // Not in the ridge itself, where the rafters of both sides only touch.
        let aside = if across { 0.0 } else { BESIDE };
        // With several buildings the middle of all can lie between them: then through that with the largest roof, or
        // through the longest wall across.
        let of_roofs = self.roofs.iter().filter_map(|own| {
            let corners = own.roof.surfaces.iter().flat_map(|own| &own.polygon);
            let around = Aabb::around(corners.map(|at| self.lie.flat(at.truncate()).extend(0.0)))?;
            Some(world(around.centre().truncate()))
        });
        let mut walls = self.walls.clone();
        walls.sort_by(|a, b| b.length().total_cmp(&a.length()));
        let of_walls = walls.iter().map(|wall| wall.start.midpoint(wall.end));
        let others = [middle].into_iter().chain(of_roofs).chain(of_walls);
        let others = others.map(|at| at + toward * aside);
        let is_through = |at: &DVec2| {
            let away = |end: DVec2| (end - *at).dot(toward);
            let mut walls = self.walls.iter();
            walls.any(|wall| away(wall.start) * away(wall.end) < 0.0)
        };
        let mut places = self.flight.into_iter().chain(others);
        let first = self.flight.unwrap_or(middle + toward * aside);
        let at = places.find(is_through).unwrap_or(first);
        let mut place = at.dot(toward);
        for _ in 0..self.walls.len() {
            let faces = self.walls.iter().find_map(|wall| {
                let is_along = direction(wall).dot(toward).abs() < 0.02;
                let face = wall.start.dot(toward);
                let other = face + inward(wall).dot(toward) * wall.thickness();
                let (low, high) = (face.min(other), face.max(other));
                let is_near = low - BESIDE / 2.0 < place && place < high + BESIDE / 2.0;
                (is_along && is_near).then_some((low, high))
            });
            let Some((low, high)) = faces else { break };
            // To the side on which the middle of the house is.
            place = if middle.dot(toward) > f64::midpoint(low, high) {
                high + BESIDE
            } else {
                low - BESIDE
            };
        }
        (at + toward * (place - at.dot(toward)), toward)
    }

    /// The areas of the buildings from above: walls that touch and the floors on them, with all that they close in.
    pub(super) fn buildings_of(walls: &[&Wall], floors: &[&FloorPlan]) -> Vec<Areas> {
        let walls = walls.iter().map(|wall| {
            let (way, into) = (direction(wall), inward(wall));
            let along = (-BESIDE, wall.length() + BESIDE);
            let ring = block(along, (-BESIDE, wall.thickness() + BESIDE));
            ring.map(|at| wall.start + way * at.x + into * at.y)
                .to_vec()
        });
        let rings = walls.chain(floors.iter().map(|floor| floor.corners.clone()));
        let rings: Vec<Vec<DVec2>> = rings.collect();
        let all = Areas::of(rings.iter().map(Vec::as_slice));
        all.with(&all.closed_in()).pieces().collect()
    }

    /// The heights at which buildings end that have no roof of the program, or parts of them, such as a flat garage
    /// beside the house: of each the uppermost one, if it is over the ground and seen as in [`Self::is_seen`]. If nothing
    /// has a roof, the highest one always counts. With each stands what it is the top of, for its key.
    /// Those nearer to each other than `same` are one.
    fn tops(&self, ground: f64, way: (DVec2, Option<DVec2>), same: f64) -> Vec<(f64, Vec<String>)> {
        let slopes = self.slopes.iter();
        let roofed = slopes.map(|own| own.polygon.iter().map(|at| at.truncate()).collect());
        let roofed: Vec<Vec<DVec2>> = roofed.collect();
        let roofed = Areas::of(roofed.iter().map(Vec::as_slice));
        // Each with its place and with lines along it.
        let walls = self.walls.iter().map(|wall| {
            let line = (wall.start, wall.end);
            let of = (Some(wall.id.0), None);
            (middle_of(wall), wall.base + wall.highest(), vec![line], of)
        });
        let floors = self.floors.iter().filter_map(|floor| {
            let (middle, _) = Areas::of([floor.corners.as_slice()]).middle()?;
            let nexts = floor.corners.iter().cycle().skip(1);
            let sides = floor.corners.iter().copied().zip(nexts.copied());
            let of = (None, Some(floor.number));
            Some((
                middle,
                floor.height_at(Surface::Top, middle),
                sides.collect(),
                of,
            ))
        });
        let open = walls.chain(floors);
        let open: Vec<_> = open.filter(|(at, ..)| !roofed.contains(*at)).collect();
        let tops = self.buildings.iter().filter_map(|area| {
            let own = || open.iter().filter(|(at, ..)| area.contains(*at));
            let top = own().map(|(_, top, ..)| *top).reduce(f64::max)?;
            let uppermost = own().filter(|(_, height, ..)| top - height < SAME);
            let mut lines = uppermost.flat_map(|(_, _, lines, _)| lines);
            let is_seen = lines.any(|(from, to)| {
                let ends = [from, to].map(|at| at.extend(top + 1.0));
                self.is_seen(ends, way)
            });
            let walls: BTreeSet<u32> = own().filter_map(|(.., of)| of.0).collect();
            let floor = own().filter_map(|(.., of)| of.1).min();
            let key = match floor.filter(|_| walls.is_empty()) {
                Some(floor) => format!("floor-{floor}"),
                None => format!("building-{}", key_of(&walls)),
            };
            Some((top, top > ground + SAME && is_seen, vec![key]))
        });
        let mut tops: Vec<(f64, bool, Vec<String>)> = tops.collect();
        tops.sort_by(|a, b| b.0.total_cmp(&a.0));
        if let Some(highest) = tops.first_mut().filter(|_| self.roofs.is_empty()) {
            highest.1 = true;
        }
        tops.retain(|(_, counts, _)| *counts);
        tops.dedup_by(|a, b| {
            let is_same = (a.0 - b.0).abs() < same;
            if is_same {
                b.2.append(&mut a.2);
            }
            is_same
        });
        tops.into_iter().map(|(top, _, keys)| (top, keys)).collect()
    }

    /// Where a section goes through buildings that stand in the ground there: of each from the first to the last outer
    /// face of its walls. If only a floor lies at that height, such as the one over a cellar, the walls under it and on it
    /// count.
    pub(super) fn dug(&self, ground: f64, at: DVec2, toward: DVec2) -> Vec<[DVec3; 2]> {
        let right = toward.perp();
        let stretch = |building: &Areas| {
            let mut places: Vec<f64> = Vec::new();
            // From where to where what stands there reaches up.
            let mut reach = (ground, ground);
            for floor in &self.floors {
                let area = Areas::of([floor.corners.as_slice()]);
                let own = stretches(&area, at, right).into_iter();
                let own = own
                    .filter(|(from, to)| building.contains(at + right * f64::midpoint(*from, *to)));
                for (from, to) in own {
                    let ends = [from, to].map(|x| at + right * x);
                    let [a, b] = ends.map(|p| floor.height_at(Surface::Ceiling, p));
                    let [c, d] = ends.map(|p| floor.height_at(Surface::Top, p));
                    if ground >= a.min(b) + 1.0 && ground <= c.max(d) + 1.0 {
                        places.extend([from, to]);
                        reach = (reach.0.min(a.min(b)), reach.1.max(c.max(d)));
                    }
                }
            }
            let is_there = |wall: &&&Wall| {
                let (foot, top) = (wall.base, wall.base + wall.highest());
                let is_dug = foot + 1.0 < ground && ground < top;
                let is_beside = reach.0 < reach.1 && foot < reach.1 + 1.0 && reach.0 - 1.0 < top;
                (is_dug || is_beside) && building.contains(middle_of(wall))
            };
            for wall in self.walls.iter().filter(is_there) {
                places.extend([0.0, wall.thickness()].into_iter().filter_map(|deep| {
                    let ends = [wall.start, wall.end].map(|end| end + inward(wall) * deep - at);
                    let [from, to] = ends.map(|end| end.dot(toward));
                    let is_cut = from.min(to) <= 0.0 && from.max(to) >= 0.0 && from != to;
                    is_cut.then(|| ends[0].lerp(ends[1], from / (from - to)).dot(right))
                }));
            }
            let first = places.iter().copied().reduce(f64::min)?;
            let last = places.iter().copied().reduce(f64::max)?;
            (first < last).then(|| [first, last].map(|place| (at + right * place).extend(ground)))
        };
        self.buildings.iter().filter_map(stretch).collect()
    }

    /// The walls that somebody sees from their end who looks along `toward`, by both faces of each.
    pub(super) fn faces(&self, toward: DVec2) -> Vec<WallFace> {
        let along = self.walls.iter();
        let along = along.filter(|wall| direction(wall).dot(toward).abs() > 1.0 - 1e-6);
        let faces = along.flat_map(|wall| {
            let into = inward(wall);
            [(0.0, -into), (wall.thickness(), into)].map(|(deep, out)| {
                let foot = (wall.start + into * deep).extend(wall.base);
                WallFace {
                    foot,
                    top: foot + DVec3::Z * wall.highest(),
                    out: out.extend(0.0),
                }
            })
        });
        faces.take(MOST_FACES).collect()
    }

    /// Whether somebody who looks along `toward`, from outside or from a cut at `cut`, sees something of a line.
    fn is_seen(&self, [from, to]: [DVec3; 2], (toward, cut): (DVec2, Option<DVec2>)) -> bool {
        let behind = |at: DVec3| cut.map_or(f64::MAX, |cut| (cut - at.truncate()).dot(toward));
        let is_cut = (behind(from) > 0.0) != (behind(to) > 0.0);
        let mut shares = (0..PIECES).map(|step| (f64::from(step) + 0.5) / f64::from(PIECES));
        is_cut
            || shares.any(|share| {
                let at = from.lerp(to, share);
                behind(at) > 0.0 && !self.is_hidden(at, toward, behind(at))
            })
    }

    /// Whether nothing hides any of a line from the viewer outside; `toward` points to them.
    pub(super) fn is_all_seen(&self, [from, to]: [DVec3; 2], toward: DVec2) -> bool {
        let mut places = (0..=4).map(|step| from.lerp(to, f64::from(step) / 4.0));
        places.all(|at| !self.is_hidden(at, toward, f64::MAX))
    }

    /// The heights that stand beside an elevation or a section, for somebody who looks along `toward`: of the roofs only
    /// what is seen there, but always those of the highest one.
    pub(super) fn heights(
        &self,
        ground: f64,
        way: (DVec2, Option<DVec2>),
        figures: Figures,
        language: Language,
    ) -> Vec<HeightMark> {
        let german = language == Language::German;
        let same = same(figures);
        let mut all: Vec<(f64, String, Vec<String>)> = Vec::new();
        let mut add = |at: f64, what: String, keys: Vec<String>| {
            match all.iter_mut().find(|(own, ..)| (*own - at).abs() < same) {
                Some((_, text, all)) => {
                    text.push_str(", ");
                    text.push_str(&what);
                    all.extend(keys);
                }
                None => all.push((at, what, keys)),
            };
        };
        for storey in &self.storeys {
            let name = storey.name.get(language);
            let word = if german { "OKFF" } else { "FFL" };
            add(
                storey.floor,
                format!("{word} {name}"),
                vec![storey.key.clone()],
            );
        }
        for floor in self.floors.iter().filter(|f| f.slope.is_some()) {
            let [low, high] = floor.heights(Surface::Top);
            for z in [low, high] {
                let word = if german { "OKFF Decke" } else { "FFL floor" };
                add(
                    z,
                    format!("{word} {}", floor.number),
                    vec![format!("floor-{}", floor.number)],
                );
            }
        }
        let mut roofs: Vec<(bool, f64, String, Vec<String>)> = Vec::new();
        if let Some(loose) = &self.loose {
            let words = if german {
                ["Unterkante", "Oberkante"]
            } else {
                ["bottom", "top"]
            };
            add(loose.reach.0, words[0].to_owned(), vec!["bottom".into()]);
            add(loose.reach.1, words[1].to_owned(), vec!["top".into()]);
        }
        for (top, keys) in self.tops(ground, way, same) {
            let word = if german { "Oberkante" } else { "top" };
            add(top, word.to_owned(), keys);
        }
        let tops = self.roofs.iter().map(|own| {
            let corners = own.roof.surfaces.iter().flat_map(|own| &own.polygon);
            corners.map(|at| at.z).fold(f64::MIN, f64::max)
        });
        let highest = tops.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
        for (index, own) in self.roofs.iter().enumerate() {
            let is_highest = highest.is_some_and(|(highest, _)| highest == index);
            let title = own.plan.title(language);
            let mut eaves = Vec::new();
            let mut ridge: Option<f64> = None;
            let mut sees_ridge = is_highest;
            for line in &own.roof.lines {
                if !matches!(
                    line.kind,
                    LineKind::Eaves | LineKind::Ridge | LineKind::TopEdge
                ) {
                    continue;
                }
                let Some(surface) = own.roof.surfaces.get(line.surface) else {
                    continue;
                };
                let Some(at) = crate::roof_plan::line_height(&own.roof, line, own.covering) else {
                    continue;
                };
                let above = at - line.start.z.max(line.end.z);
                let raised = DVec3::Z * (above + 1.0);
                let seen = self.is_seen([line.start + raised, line.end + raised], way);
                if line.kind == LineKind::Eaves {
                    let Some(side) = surface.sides.first() else {
                        continue;
                    };
                    // Looking uphill from the edge towards the viewer means looking
                    // through this slope. The ray test alone ignores its first 100 mm.
                    // Keep the same end-on tolerance as for a pitch at the gable.
                    let seen = seen && (surface.pitch <= FLAT || surface.uphill.dot(way.0) < 0.02);
                    let [a, b] = [line.start, line.end].map(|p| p.truncate().dot(way.0.perp()));
                    let span =
                        (surface.uphill.dot(way.0).abs() < 0.02).then_some((a.min(b), a.max(b)));
                    eaves.push((at, span, own.plan.side_id(*side), seen));
                } else {
                    sees_ridge |= seen;
                    ridge = Some(ridge.map_or(at, |top| top.max(at)));
                }
            }
            eaves.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
            if is_highest && !eaves.iter().any(|own| own.3) {
                // In a cut beyond the whole roof keep its former reference height.
                eaves.truncate(1);
            } else {
                eaves.retain(|own| own.3);
            }
            // Keep the full projected extent of each printed level. A hip can have
            // eaves at both ends at one level and a third across the entire front.
            let printed = |at| height_text(at - self.zero, figures, language);
            eaves.dedup_by(|next, kept| {
                if next.0 - kept.0 >= same && printed(next.0) != printed(kept.0) {
                    return false;
                }
                kept.1 = kept
                    .1
                    .zip(next.1)
                    .map(|((a, b), (c, d))| (a.min(c), b.max(d)));
                true
            });
            let left = match eaves.as_slice() {
                [low, high] => low
                    .1
                    .zip(high.1)
                    .and_then(|((a, b), (c, d))| (b < c || d < a).then_some(b < c)),
                _ => None,
            };
            let number = own.plan.number;
            let marks = eaves.iter().enumerate().map(|(i, &(at, _, side, _))| {
                let key = if i == 0 {
                    format!("eaves-{number}")
                } else {
                    format!("eaves-{number}-side-{side}")
                };
                (false, at, key, left.map(|low_left| low_left == (i == 0)))
            });
            let top = ridge
                .filter(|_| sees_ridge)
                .map(|at| (true, at, format!("ridge-{number}"), None));
            for (is_ridge, at, key, left) in marks.chain(top) {
                let known = roofs
                    .iter_mut()
                    .find(|(kind, own, ..)| *kind == is_ridge && (*own - at).abs() < same);
                if let Some((.., keys)) = known {
                    keys.push(key);
                    continue;
                }
                let word = match (is_ridge, german, left) {
                    (false, true, Some(true)) => "Traufe links",
                    (false, true, Some(false)) => "Traufe rechts",
                    (false, false, Some(true)) => "eaves left",
                    (false, false, Some(false)) => "eaves right",
                    (true, true, _) => "First",
                    (true, false, _) => "ridge",
                    (false, true, _) => "Traufe",
                    (false, false, _) => "eaves",
                };
                let what = if index == 0 {
                    word.to_owned()
                } else {
                    format!("{word} {title}")
                };
                roofs.push((is_ridge, at, what, vec![key]));
            }
        }
        for (_, at, what, keys) in roofs {
            add(at, what, keys);
        }
        let word = if german { "Gelände" } else { "ground" };
        add(ground, word.to_owned(), vec!["ground".to_owned()]);
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let marks = all.into_iter().map(|(at, what, keys)| HeightMark {
            at,
            text: format!("{} {what}", height_text(at - self.zero, figures, language)),
            keys,
        });
        marks.collect()
    }

    /// The covering lies so much higher than the surface of the roof that a slope is given with.
    pub(super) fn raised(&self, slope: &Slope) -> f64 {
        let own = self.roofs.get(slope.of.0);
        own.map_or(0.0, |own| own.covering / slope.pitch.cos())
    }

    /// The slopes that are seen as a line from there, each with that line on its covering.
    pub(super) fn pitches(&self, toward: DVec2) -> Vec<Pitch> {
        let mut lines: Vec<(Pitch, &Slope)> = Vec::new();
        let slopes = self.slopes.iter();
        for slope in slopes.filter(|slope| slope.is_from_its_edge(toward)) {
            let visible = |line: [DVec3; 2]| {
                let line = line.map(|at| at + DVec3::Z * (self.raised(slope) + 1.0));
                // Only as far as it is seen.
                let shares = (0..=PIECES).map(|step| f64::from(step) / f64::from(PIECES));
                let points: Vec<DVec3> = shares.map(|share| line[0].lerp(line[1], share)).collect();
                let is_seen = |at: &DVec3| !self.is_hidden(*at, toward, f64::MAX);
                let runs = points.chunk_by(|a, b| is_seen(a) == is_seen(b));
                let runs = runs.filter(|run| run.first().is_some_and(is_seen));
                let runs = runs.filter_map(|run| Some([*run.first()?, *run.last()?]));
                let long = |run: &[DVec3; 2]| run[0].distance(run[1]);
                let run = runs.max_by(|a, b| long(a).total_cmp(&long(b)));
                run.filter(|run| long(run) > LEAST_EDGE)
            };
            let Some(line) = slope.edges(toward).into_iter().find_map(visible) else {
                continue;
            };
            // Of those that lie behind each other one is enough. It stands for its own slope only: if that goes, what
            // somebody changed at it is not for the one behind.
            let right = toward.perp();
            let is_same = |a: DVec3, b: DVec3| {
                (a - b).truncate().dot(right).abs() < BESIDE && (a.z - b.z).abs() < BESIDE
            };
            let mut others = lines.iter_mut();
            match others.find(|(own, _)| is_same(own.ends[0], line[0])) {
                Some((own, first)) if first.is_one_with(slope) => {
                    own.keys.extend(slope.keys.iter().cloned());
                }
                Some(_) => {}
                None => {
                    let keys = slope.keys.clone();
                    lines.push((
                        Pitch {
                            ends: line,
                            radians: slope.pitch,
                            keys,
                        },
                        slope,
                    ));
                }
            }
        }
        lines.into_iter().map(|(own, _)| own).collect()
    }

    /// The pitch of the timbers that rise like rafters, for somebody who looks along `toward` from outside or from a cut:
    /// each once, at the longest of them and there at the nearest.
    pub(super) fn rising(&self, (toward, cut): (DVec2, Option<DVec2>)) -> Vec<Pitch> {
        let mut found: Vec<Pitch> = Vec::new();
        let near = |line: &[DVec3; 2]| line[0].truncate().dot(toward);
        let long = |line: &[DVec3; 2]| line[0].distance(line[1]);
        // To the right, and up.
        let slope = |line: &[DVec3; 2]| {
            let way = line[1] - line[0];
            DVec2::new(way.truncate().dot(toward.perp()), way.z).normalize_or_zero()
        };
        // Only timbers in one plane share the words, not those of another roof that rises as much.
        let is_level_with = |one: &[DVec3; 2], other: &[DVec3; 2]| {
            let way = other[0] - one[0];
            let way = DVec2::new(way.truncate().dot(toward.perp()), way.z);
            way.perp_dot(slope(one)).abs() < BESIDE
        };
        let all = || self.loose.iter().flat_map(|own| &own.rising);
        for (id, line) in all() {
            let key = format!("timber-{}", id.0);
            let way = (line[1] - line[0]).truncate().normalize_or_zero();
            let is_behind = cut.is_none_or(|cut| near(line) < cut.dot(toward));
            if way.dot(toward).abs() > 0.02 || !is_behind || long(line) < LEAST_EDGE {
                continue;
            }
            let delta = line[1] - line[0];
            let radians = delta.z.abs().atan2(delta.truncate().length());
            match found
                .iter_mut()
                .find(|own| slope(&own.ends).distance(slope(line)) < 2e-3)
            {
                Some(own) => {
                    let more = long(line) - long(&own.ends);
                    let is_better = more > 1.0 || more > -1.0 && near(line) > near(&own.ends);
                    if !is_level_with(&own.ends, line) {
                        if is_better {
                            own.ends = *line;
                            own.radians = radians;
                            own.keys = vec![key];
                        }
                        continue;
                    }
                    if is_better {
                        own.ends = *line;
                        own.radians = radians;
                    }
                    let place = if is_better { 0 } else { own.keys.len() };
                    own.keys.insert(place, key);
                }
                None => found.push(Pitch {
                    ends: *line,
                    radians,
                    keys: vec![key],
                }),
            }
        }
        found
    }

    /// Whether a roof or a wall stands before a place, nearer to it than `within`.
    fn is_hidden(&self, at: DVec3, toward: DVec2, within: f64) -> bool {
        let mut slopes = self.slopes.iter();
        let mut walls = self.walls.iter();
        slopes.any(|slope| slope.hides(at, toward, within))
            || walls.any(|wall| {
                let way = wall.end - wall.start;
                let turn = way.perp_dot(toward);
                if turn.abs() < 1e-6 || at.z < wall.base {
                    return false;
                }
                let from = at.truncate() - wall.start;
                let (along, far) = (from.perp_dot(toward) / turn, from.perp_dot(way) / turn);
                (0.0..=1.0).contains(&along)
                    && far > BESIDE
                    && far < within
                    && at.z < wall.base + height_at(wall, along * way.length())
            })
    }

    /// The pitch in words on the slopes that face the viewer, once for each.
    pub(super) fn words_on_slopes(&self, toward: DVec2, german: bool) -> Vec<Note> {
        // The picture: to the right and up.
        let right = toward.perp();
        let flat = |at: DVec3| DVec2::new(at.truncate().dot(right), at.z);
        let near = |slope: &Slope| slope.middle().truncate().dot(toward);
        // A dormer stands before the slope that it is over, wherever the middles of both are.
        let is_before = |other: &Slope, own: &Slope| match (other.of.1, own.of.1) {
            _ if other.of.0 != own.of.0 => near(other) > near(own),
            (Some(_), None) => own.is_under(other.middle().truncate()),
            (None, _) => false,
            (Some(a), Some(b)) => a != b && near(other) > near(own),
        };
        let mut best: Vec<(String, Areas, &Slope)> = Vec::new();
        for slope in &self.slopes {
            if slope.pitch <= FLAT || slope.uphill.dot(toward) > -0.98 {
                continue;
            }
            let ring: Vec<DVec2> = slope.polygon.iter().map(|at| flat(*at)).collect();
            let mut area = Areas::of([ring.as_slice()]);
            // Another roof or dormer before it hides it down to the ground.
            let mut others: HashMap<(usize, Option<usize>), Vec<DVec2>> = HashMap::new();
            for other in &self.slopes {
                if is_before(other, slope) {
                    let points = other.polygon.iter().map(|at| flat(*at));
                    let points = points.flat_map(|at| [at, DVec2::new(at.x, self.lowest)]);
                    others.entry(other.of).or_default().extend(points);
                }
            }
            for points in others.into_values() {
                area = area.without(&Areas::of([hull(points).as_slice()]));
            }
            let text = degrees(slope.pitch, german);
            let text = if german {
                format!("DN {text}")
            } else {
                format!("pitch {text}")
            };
            if area.area() < LEAST_SLOPE {
                continue;
            }
            match best.iter_mut().find(|(own, ..)| *own == text) {
                Some(own) if own.1.area() < area.area() => *own = (text, area, slope),
                Some(_) => {}
                None => best.push((text, area, slope)),
            }
        }
        let notes = best.into_iter().filter_map(|(text, area, slope)| {
            let near = near(slope);
            let world = |at: DVec2| (right * at.x + toward * near).extend(at.y);
            let (middle, _) = area.middle()?;
            let rings = area.rings().into_iter();
            let rings = rings.map(|ring| ring.into_iter().map(world).collect());
            // The words belong to the slope that they stand on. Another one with the same pitch does not say so: when this
            // one goes, what somebody changed at them must not go on to that.
            let others = self.slopes.iter();
            let others = others.filter(|own| !std::ptr::eq(*own, slope) && own.is_one_with(slope));
            let all = std::iter::once(slope).chain(others);
            let mut keys = all.flat_map(|own| own.keys.iter().cloned());
            Some(Note {
                key: keys.next().unwrap_or_default(),
                also: keys.collect(),
                lines: vec![text],
                places: vec![(world(middle), DVec3::Z)],
                within: rings.collect(),
                well_off: true,
                ..Note::default()
            })
        });
        notes.collect()
    }

    /// Whether one who stands there and looks away from `toward` has a window or a door before the eyes, or
    /// less than `beside` from there.
    pub(super) fn has_opening_behind(
        &self,
        at: DVec2,
        toward: DVec2,
        foot: f64,
        beside: f64,
    ) -> bool {
        let walls = self.walls.iter();
        let mut walls = walls.filter(|wall| is_in_storey(wall, foot, PLAN));
        walls.any(|wall| {
            let way = wall.end - wall.start;
            let turn = way.perp_dot(toward);
            let from = at - wall.start;
            let (along, far) = (from.perp_dot(toward) / turn, from.perp_dot(way) / turn);
            let along = along * way.length();
            turn.abs() > 1e-6
                && far < 0.0
                && self.windows.iter().any(|own| {
                    let ends = (own.position - beside, own.position + own.width + beside);
                    own.wall == wall.id && ends.0 < along && along < ends.1
                })
        })
    }

    /// The openings of all floors, where nothing is over one's head.
    pub(super) fn openings(floors: &[&FloorPlan]) -> Areas {
        let all = floors.iter().flat_map(|floor| &floor.openings);
        let rings: Vec<[DVec2; 4]> = all
            .map(|own| {
                let along = own.along.normalize_or(DVec2::X);
                let (length, width) = (along * own.length / 2.0, along.perp() * own.width / 2.0);
                [
                    own.middle - length - width,
                    own.middle + length - width,
                    own.middle + length + width,
                    own.middle - length + width,
                ]
            })
            .collect();
        Areas::of(rings.iter().map(|ring| ring.as_slice()))
    }
}
