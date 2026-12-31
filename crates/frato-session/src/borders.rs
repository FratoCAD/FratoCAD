//! What lies on both sides of the walls, floors, roofs and typed bodies of a house: a heated room, one that is not, the
//! ground, a neighbour or the open air. [`borders`] divides every part where that changes. Specification:
//! `docs/specs/building-envelope.md`, sections 1 and 2.

use std::collections::{BTreeSet, HashMap};

use frato_geom::{Areas, DVec2, DVec3};
use frato_io_ifc::flat_faces;
use frato_roof::OpeningKind;
use frato_timber::{Element, ElementId, Kind};
use frato_wall::{Neighbour, Wall, footprint};

use crate::attics::{Attic, inner_covers};
use crate::doc::Doc;
use crate::floor_openings::corners_of;
use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::floors::floors_of;
use crate::ground_plan::AT_FLOOR;
use crate::recipe::{Plans, Recipe};
use crate::roof_plan::RoofPlan;
use crate::roofs::roofs_of;
use crate::rooms::{
    AREA_EPSILON, Cover, Measured, OVERHEAD, Room, Rooms, WallKey, all_covers, all_of, area_of,
    area_tolerance, floor_in_room,
};
use crate::timberwall_plan::TimberwallPlan;
use crate::u_value::DormerPart;
use crate::wall_plan::{direction, inward};
use crate::walls::plans_of;

/// So far beside a face it is looked at what lies there, in mm.
const BESIDE: f64 = 5.0;
/// So far over the foot of a wall or over a floor, or at half of what is there if that is less.
const OVER: f64 = 150.0;
/// A floor with nothing below it lies on the ground up to this height over the lowest foot of the walls.
const ON_GROUND: f64 = 500.0;
/// What is narrower on the average is no space of its own but the edge of one.
const STRIP: f64 = 300.0;
/// Walls whose directions have a greater product run side by side.
const PARALLEL: f64 = 0.9;
/// Places nearer to each other than this are the same, in mm.
const SAME: f64 = 0.01;
/// The outer face of a wall goes on at a corner for so many times the thickness of the thicker wall at the most.
const FURTHEST: f64 = 3.0;
/// So far beside a typed body it is looked, for the floor of a room may lie on it with its layers.
const BESIDE_BODY: f64 = 50.0;
/// Another wall that ends so close to the foot or the top of a wall ends with it, in mm.
const LEVEL: f64 = 10.0;
/// Through so many walls that stand against each other it is looked for what lies behind them.
const MOST_BEHIND: usize = 4;
/// A smaller part of a wall that no heated room borders on is not worth a word, in mm².
const UNSAID: f64 = 0.1e6;

/// What is on the other side of a part, seen from a heated room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Border {
    /// A heated building next door, or a heated room behind another wall.
    Neighbour,
    Ground,
    Heated,
    Unheated,
    Outside,
}

/// Where the unheated side lies relative to the heated rooms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColdSide {
    Other,
    Loft,
    Cellar,
}

/// Which part it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Wall(u32),
    /// A door or window in a wall.
    Opening(u32),
    Floor(u32),
    /// A roof and the number of one of its sides.
    Roof(u32, u32),
    Ceiling(u32),
    /// A window in a roof: the number of the roof and its own.
    RoofWindow(u32, u32),
    /// A roof, one of its dormers and a part of that.
    Dormer(u32, u32, DormerPart),
    DormerWindow(u32, u32),
    Body(ElementId),
}

/// A part as far as the same lies on its other side.
#[derive(Debug, Clone)]
pub(crate) struct Piece {
    pub part: Part,
    pub border: Border,
    pub cold_side: ColdSide,
    /// A heated room at it, by its place in the list.
    pub room: usize,
    /// In mm², with its openings and without them.
    pub gross: f64,
    pub net: f64,
    /// Out of the heated room; none between two of them.
    pub normal: Option<DVec3>,
    /// The heated room lies on the side of the outer layers.
    pub is_from_behind: bool,
}

/// All parts that a heated room borders on.
#[derive(Debug, Default)]
pub(crate) struct Borders {
    pub pieces: Vec<Piece>,
    /// Frames have no thermal row, but can still bound a heated space.
    pub cold_frames: BTreeSet<u32>,
    pub uncovered: Vec<Uncovered>,
    /// Numbers of rooms lying just under a roof with a storey below them.
    pub lofts: BTreeSet<usize>,
    /// Walls, floors and roofs, and typed bodies, that none borders on.
    pub left_out: Vec<Part>,
    /// Walls that are among the pieces with a part of theirs only, and how much of them no heated room borders on, in mm².
    pub partly: Vec<(u32, f64)>,
}

/// A gap in a room boundary or an explicit opening towards the cold.
#[derive(Debug)]
pub(crate) struct Uncovered {
    pub room: usize,
    pub above: bool,
    pub area: Areas,
    pub opening: bool,
    /// Number of the overlapping deck and how much of the lap lies off the walls (mm²).
    pub overlap: Option<(u32, f64)>,
}

/// What lies at a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Space {
    Room(usize),
    /// Under a roof or closed in otherwise, and no room.
    Hollow,
    Outside,
    Ground,
}

/// What a face of a wall touches on a part of its length.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    from: f64,
    to: f64,
    /// None where another wall stands against it.
    space: Option<Space>,
    /// The space behind the adjoining wall and that wall's index in the plan.
    behind: Option<(Space, usize)>,
}

#[derive(Clone, Copy)]
struct Through {
    away: f64,
    adjoining: usize,
}

/// The runs, cut where what lies behind other walls begins and ends.
fn with_behind(runs: Vec<Run>, behind: &[Run]) -> Vec<Run> {
    let mut out = Vec::with_capacity(runs.len());
    for run in runs {
        let mut from = run.from;
        for own in behind {
            let (start, end) = (own.from.max(from), own.to.min(run.to));
            if end - start < SAME {
                continue;
            }
            if start > from {
                out.push(Run {
                    from,
                    to: start,
                    ..run
                });
            }
            out.push(Run {
                from: start,
                to: end,
                behind: own.behind,
                ..run
            });
            from = end;
        }
        if run.to > from {
            out.push(Run { from, ..run });
        }
    }
    out
}

struct Print<'a> {
    wall: &'a Wall,
    layers: Vec<[DVec2; 4]>,
    area: Areas,
    rings: Vec<Vec<DVec2>>,
    face: Option<Face>,
}

impl Print<'_> {
    fn top(&self) -> f64 {
        // A rising edge can end higher at the outer corner than at the baseline.
        let highest = self.wall.highest();
        self.wall.base
            + self
                .face
                .as_ref()
                .map_or(highest, |face| highest.max(face.elevation.top))
    }

    fn covers(&self, at: DVec2, height: f64) -> bool {
        (self.wall.base..self.top()).contains(&height) && self.area.contains(at)
    }

    /// Along the same axis as the projected elevation, including the returns.
    fn reaches(&self, start: DVec2, along: DVec2, middle: f64) -> bool {
        let Some(face) = &self.face else { return false };
        let origin = along.dot(self.wall.start - start);
        let scale = along.dot(direction(self.wall));
        let [a, b] = [face.most.0, face.most.1].map(|u| origin + u * scale);
        (a.min(b) - SAME..=a.max(b) + SAME).contains(&middle)
    }
}

struct House<'a> {
    rooms: &'a Rooms,
    is_heated: &'a [bool],
    prints: Vec<Print<'a>>,
    frames: Vec<(crate::rooms::Footprint, Areas)>,
    floors: Vec<(&'a FloorPlan, Areas)>,
    attics: Vec<Attic>,
    /// The undersides of floors and roofs.
    covers: Vec<Cover>,
    cold_lofts: BTreeSet<usize>,
    /// The lowest foot of a wall.
    lowest: f64,
}

/// Divides walls, floors, roofs and typed bodies by what lies on both sides of them. `is_heated` says it for each room.
pub(crate) fn borders(
    doc: &Doc,
    plans: &Plans,
    rooms: &Rooms,
    is_heated: &[bool],
    measured: &[Measured],
) -> Borders {
    let house = House::of(doc, plans, rooms, is_heated);
    let mut found = Borders::default();
    let mut partly = Vec::new();
    let mut add = |part: Part, pieces: Vec<Piece>| {
        if pieces.is_empty() {
            found.left_out.push(part);
        }
        for piece in pieces {
            let is_same = |own: &Piece| {
                (own.part, own.border, own.is_from_behind)
                    == (piece.part, piece.border, piece.is_from_behind)
                    && own.cold_side == piece.cold_side
                    && is_one_way(own.normal, piece.normal)
            };
            match found.pieces.iter_mut().find(|own| is_same(own)) {
                Some(own) => {
                    if piece.gross > own.gross {
                        own.room = piece.room;
                    }
                    own.gross += piece.gross;
                    own.net += piece.net;
                }
                None => found.pieces.push(piece),
            }
        }
    };
    let mut walls: Vec<&Print<'_>> = house.prints.iter().collect();
    walls.sort_by_key(|own| own.wall.id);
    let mut openings: HashMap<u32, Vec<&frato_wall::Opening>> = HashMap::new();
    for own in plans_of(plans).flat_map(|(_, plan)| &plan.set.openings) {
        openings.entry(own.wall.0).or_default().push(own);
    }
    for print in walls {
        let id = print.wall.id.0;
        let own = openings.get(&id).map_or(&[][..], Vec::as_slice);
        let (pieces, unheated) = house.wall(print, own);
        if unheated > UNSAID && !pieces.is_empty() {
            partly.push((id, unheated));
        }
        add(Part::Wall(id), pieces);
    }
    let mut floors: Vec<&(&FloorPlan, Areas)> = house.floors.iter().collect();
    floors.sort_by_key(|(floor, _)| floor.number);
    let mut coverage = HashMap::new();
    for (floor, area) in floors {
        add(
            Part::Floor(floor.number),
            house.deck(floor, area, measured, &mut coverage, &mut found.uncovered),
        );
    }
    let mut roofs: Vec<(&RoofPlan, &Attic)> = roofs_of(plans).zip(&house.attics).collect();
    roofs.sort_by_key(|(roof, _)| roof.number);
    for (roof, attic) in roofs {
        add(Part::Roof(roof.number, 0), house.roof(roof, attic));
    }
    for (id, element) in doc.model.elements() {
        if element.u_value.or(element.mass).is_some() {
            let piece = house.body(id, element);
            add(Part::Body(id), piece.into_iter().collect());
        }
    }
    for (at, (room, own)) in rooms.rooms.iter().zip(measured).enumerate() {
        if house.heated(Space::Room(at)).is_some() {
            house.uncovered(at, room, own, measured, &mut found.uncovered);
        }
    }
    found.partly = partly;
    for own in doc.constructions.iter() {
        if let Recipe::Timberwall(frame) = &own.recipe
            && house.loses_through(frame)
        {
            found.cold_frames.insert(frame.number);
        }
    }
    // The warnings about heating the attic concern heated rooms, not
    // the cold side of a wall. Keep their existing recognition separate.
    found.lofts = lofts_in(rooms, &house.covers, &house.attics);
    found
}

fn is_one_way(a: Option<DVec3>, b: Option<DVec3>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.distance(b) < 1e-6,
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// Discard narrow edges only outside the heated room on the other face.
/// Even a whole deck may be narrower than a wall.
fn without_edges(area: &Areas, opposite: &Areas) -> Areas {
    area.pieces().fold(Areas::default(), |all, own| {
        if 2.0 * own.area() > STRIP * own.girth() {
            all.with(&own)
        } else {
            all.with(&own.within(opposite))
        }
    })
}

/// Where the lines around areas cross a line, as distances along it.
fn crossings<'a>(
    rings: impl IntoIterator<Item = &'a Vec<DVec2>>,
    from: DVec2,
    along: DVec2,
) -> Vec<f64> {
    let mut places = Vec::new();
    for ring in rings {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (a, b) = (*a - from, *b - from);
            let (high, low) = (along.perp_dot(a), along.perp_dot(b));
            if (high > 0.0) != (low > 0.0) {
                let at = a.lerp(b, high / (high - low));
                places.push(along.dot(at));
            }
        }
    }
    places
}

/// Puts what stands against a wall to the spaces beside it, for the wall goes on behind it.
fn closed(mut runs: Vec<Run>) -> Vec<Run> {
    let known = |own: Option<&Run>| own.and_then(|own| own.space);
    let mut out: Vec<Run> = Vec::with_capacity(runs.len() + 1);
    runs.dedup_by(|next, own| {
        let is_same = next.space == own.space;
        if is_same {
            own.to = next.to;
        }
        is_same
    });
    for (at, run) in runs.iter().enumerate() {
        if run.space.is_some() {
            out.push(*run);
            continue;
        }
        let before = at.checked_sub(1).and_then(|at| known(runs.get(at)));
        let after = known(runs.get(at + 1));
        let mut put = |from: f64, to: f64, space: Space| {
            out.push(Run {
                from,
                to,
                space: Some(space),
                behind: None,
            });
        };
        match (before, after) {
            (Some(a), Some(b)) if a != b && a != Space::Outside && b != Space::Outside => {
                let middle = f64::midpoint(run.from, run.to);
                put(run.from, middle, a);
                put(middle, run.to, b);
            }
            (Some(Space::Outside), Some(own)) | (Some(own), _) | (None, Some(own)) => {
                put(run.from, run.to, own);
            }
            // Two walls against each other. What lies behind the other one is looked at apart.
            (None, None) => put(run.from, run.to, Space::Outside),
        }
    }
    out
}

/// A wall as one sees it from the side: along it and up from its foot.
struct Elevation {
    near: Areas,
    far: Option<Areas>,
    foot: f64,
    top: f64,
}

impl Elevation {
    /// Beyond its ends its edges go on as they come there, up to the outer face of the wall at the corner.
    fn of(wall: &Wall, (from, to): (f64, f64)) -> Option<Self> {
        let line = |points: &[DVec2]| {
            let (first, last) = (points.first()?, points.last()?);
            let slope = |a: Option<&DVec2>, b: Option<&DVec2>, end: f64, place: f64| {
                let (Some(a), Some(b)) = (a, b) else {
                    return 0.0;
                };
                // What ends before the wall does goes on level.
                if (place - end).abs() > 1.0 || b.x - a.x < SAME {
                    return 0.0;
                }
                (b.y - a.y) / (b.x - a.x)
            };
            let at_start = slope(points.first(), points.get(1), 0.0, first.x);
            let before = points.len().checked_sub(2).and_then(|at| points.get(at));
            let at_end = slope(before, points.last(), wall.length(), last.x);
            let mut out = Vec::with_capacity(points.len() + 2);
            if from < first.x {
                out.push(DVec2::new(from, first.y + at_start * (from - first.x)));
            }
            out.extend(points.iter().copied());
            if to > last.x {
                out.push(DVec2::new(to, last.y + at_end * (to - last.x)));
            }
            Some(out)
        };
        let level = |height: f64| vec![DVec2::new(from, height), DVec2::new(to, height)];
        let top = line(&wall.line).unwrap_or_else(|| level(wall.height));
        let foot = wall.foot.and_then(|(a, b)| line(&[a, b]));
        let foot = foot.unwrap_or_else(|| level(0.0));
        let highest = top.iter().map(|own| own.y).reduce(f64::max)?;
        let lowest = foot.iter().map(|own| own.y).reduce(f64::min)?;
        // The baseline can face the room or the outside. Keep both
        // elevations until the room side is known for this stretch.
        let bottom = wall.cross.foot.unwrap_or_default() * wall.thickness();
        let head = wall.cross.top.unwrap_or_default() * wall.thickness();
        let count = foot.len();
        let mut ring = foot;
        ring.extend(top.into_iter().rev());
        let near = area_of(&ring).within(&rectangle((from, to), (lowest, highest)));
        let far = (bottom != 0.0 || head != 0.0).then(|| {
            for (index, point) in ring.iter_mut().enumerate() {
                point.y += if index < count { bottom } else { head };
            }
            area_of(&ring).within(&rectangle((from, to), (lowest + bottom, highest + head)))
        });
        Some(Self {
            near,
            far,
            foot: lowest + bottom.min(0.0),
            top: highest + head.max(0.0),
        })
    }

    fn outside(&self, room_on_far_side: bool) -> &Areas {
        if room_on_far_side {
            &self.near
        } else {
            self.far.as_ref().unwrap_or(&self.near)
        }
    }

    /// Put this filled outline in the other wall's coordinates. The two
    /// walls usually run opposite ways and may start at different levels.
    fn projected(&self, wall: &Wall, onto: &Wall) -> Areas {
        let along = direction(onto);
        let start = (wall.start - onto.start).dot(along);
        let scale = direction(wall).dot(along);
        let near = (onto.start - wall.start).dot(inward(wall)) < wall.thickness() / 2.0;
        let mut rings = self.outside(near).rings();
        for point in rings.iter_mut().flatten() {
            point.x = start + point.x * scale;
            point.y += wall.base - onto.base;
        }
        Areas::of(rings.iter().map(Vec::as_slice))
    }
}

fn rectangle((from, to): (f64, f64), (low, high): (f64, f64)) -> Areas {
    area_of(&[
        DVec2::new(from, low),
        DVec2::new(to, low),
        DVec2::new(to, high),
        DVec2::new(from, high),
    ])
}

/// Both houses must use the same ends and elevation for this wall.
struct Face {
    near_whole: (f64, f64),
    far_whole: (f64, f64),
    start_corner: Option<f64>,
    end_corner: Option<f64>,
    shared: (f64, f64),
    most: (f64, f64),
    elevation: Elevation,
}

impl<'a> House<'a> {
    fn of(doc: &Doc, plans: &'a Plans, rooms: &'a Rooms, is_heated: &'a [bool]) -> Self {
        let frames = doc
            .constructions
            .iter()
            .filter_map(|own| match &own.recipe {
                Recipe::Timberwall(wall) => Some(wall.as_ref()),
                _ => None,
            })
            .flat_map(crate::rooms::Footprint::timberwall)
            .map(|print| {
                let area = all_of(&print.layers);
                (print, area)
            })
            .collect();
        let mut prints = Vec::new();
        for (_, plan) in plans_of(plans) {
            let layers = footprint(&plan.set).unwrap_or_default();
            let layers: HashMap<u32, Vec<[DVec2; 4]>> =
                layers.into_iter().map(|(id, own)| (id.0, own)).collect();
            for wall in &plan.set.walls {
                let Some(layers) = layers.get(&wall.id.0).cloned() else {
                    continue;
                };
                let area = all_of(&layers);
                prints.push(Print {
                    wall,
                    rings: area.rings(),
                    area,
                    layers,
                    face: None,
                });
            }
        }
        let floors = floors_of(plans).map(|floor| (floor, area_of(&floor.corners)));
        let lowest = prints.iter().map(|own| own.wall.base);
        let attics = Attic::all(plans);
        let covers = all_covers(plans);
        let mut house = Self {
            rooms,
            is_heated,
            lowest: lowest.fold(f64::MAX, f64::min),
            frames,
            prints,
            floors: floors.collect(),
            attics,
            covers,
            cold_lofts: BTreeSet::new(),
        };
        // Find all corners in plan before using any extended elevations.
        let faces: Vec<_> = house.prints.iter().map(|own| house.face(own)).collect();
        for (print, face) in house.prints.iter_mut().zip(faces) {
            print.face = face;
        }
        house.cold_lofts = rooms
            .rooms
            .iter()
            .zip(is_heated)
            .filter(|(room, heated)| !**heated && house.is_cold_loft(room))
            .map(|(room, _)| room.number)
            .collect();
        house
    }

    /// The heated room that a space is.
    fn heated(&self, space: Space) -> Option<usize> {
        let Space::Room(at) = space else { return None };
        self.is_heated
            .get(at)
            .copied()
            .unwrap_or(false)
            .then_some(at)
    }

    /// What lies on the other side of a heated room, and which room that is; none if none of both is heated. The flag says that
    /// it is the second one.
    fn between(&self, one: Space, other: Space) -> Option<(usize, Border, bool)> {
        let (room, beyond, is_second) = match (self.heated(one), self.heated(other)) {
            (Some(room), Some(_)) => return Some((room, Border::Heated, false)),
            (Some(room), None) => (room, other, false),
            (None, Some(room)) => (room, one, true),
            (None, None) => return None,
        };
        let border = match beyond {
            Space::Room(_) | Space::Hollow => Border::Unheated,
            Space::Outside => Border::Outside,
            Space::Ground => Border::Ground,
        };
        Some((room, border, is_second))
    }

    fn cold_side(&self, heated: usize, cold: Space) -> ColdSide {
        match cold {
            Space::Hollow => ColdSide::Loft,
            Space::Room(index) => match (self.rooms.rooms.get(heated), self.rooms.rooms.get(index))
            {
                (Some(heated), Some(cold)) if cold.foot < heated.foot - AT_FLOOR => {
                    ColdSide::Cellar
                }
                (_, Some(cold)) if self.cold_lofts.contains(&cold.number) => ColdSide::Loft,
                _ => ColdSide::Other,
            },
            _ => ColdSide::Other,
        }
    }

    /// What lies at a place that no wall takes.
    fn space_at(&self, at: DVec2, height: f64) -> Space {
        let rooms = self.rooms.rooms.iter().enumerate();
        let rooms = rooms.filter(|(_, room)| room.foot <= height + AT_FLOOR && room.contains(at));
        let room = rooms.max_by(|a, b| a.1.foot.total_cmp(&b.1.foot));
        if let Some((index, room)) = room {
            let lid = Cover::over(&self.covers, at, room.foot);
            if lid.is_none_or(|lid| height < lid) {
                return Space::Room(index);
            }
        }
        let lowest = |covers: &mut dyn Iterator<Item = &Cover>| {
            let here = covers.filter(|own| own.area.contains(at));
            let heights = here.map(|own| own.height(at)).filter(|own| *own > height);
            heights.reduce(f64::min)
        };
        let under = self.attics.iter().filter(|own| own.house.contains(at));
        let roof = lowest(&mut under.flat_map(|own| &own.covers));
        let is_under_roof = roof.is_some_and(|roof| {
            lowest(&mut self.covers.iter()).is_none_or(|own| own >= roof - SAME)
        });
        let mut floors = self.floors.iter();
        let is_on_floor = floors.any(|(floor, area)| {
            floor.height_at(Surface::Top, at) <= height + AT_FLOOR && area.contains(at)
        });
        if is_under_roof && is_on_floor {
            Space::Hollow
        } else {
            Space::Outside
        }
    }

    /// Compare the two faces over each stretch, not just at the middle:
    /// a single frame can enclose several rooms or turn a corner.
    fn loses_through(&self, frame: &TimberwallPlan) -> bool {
        frame.sides().unwrap_or_default().into_iter().any(|side| {
            let key = WallKey::Timberwall(frame.number, side.number);
            let mut rooms = self.rooms.rooms.iter().zip(self.is_heated);
            rooms.any(|(room, heated)| {
                let base = room.foot.max(frame.base);
                let top = frame.base + frame.height;
                if !heated || !room.walls.contains(&key) || base >= top {
                    return false;
                }
                let height = base + OVER.min((top - base) / 2.);
                let face = |away: f64| {
                    let start = side.origin + side.along.perp() * away;
                    closed(self.runs(None, side.along, start, (0., side.run), height))
                };
                let inside = face(frame.rules.thickness + BESIDE);
                let outside = face(-BESIDE);
                inside.iter().any(|a| {
                    outside.iter().any(|b| {
                        a.to.min(b.to) - a.from.max(b.from) > SAME
                            && self
                                .across(a, b)
                                .is_some_and(|(_, border, _, _)| border != Border::Heated)
                    })
                })
            })
        })
    }

    /// What a line beside a wall passes at a height.
    fn runs(
        &self,
        own: Option<&Wall>,
        along: DVec2,
        start: DVec2,
        (from, to): (f64, f64),
        height: f64,
    ) -> Vec<Run> {
        let mut places = vec![from, to];
        let mut pass = |rings: &[Vec<DVec2>]| places.extend(crossings(rings, start, along));
        for print in &self.prints {
            pass(&print.rings);
        }
        for (_, area) in &self.frames {
            pass(&area.rings());
        }
        for room in &self.rooms.rooms {
            pass(&room.outline.rings());
        }
        for (_, area) in &self.floors {
            pass(&area.rings());
        }
        for attic in &self.attics {
            pass(&attic.house.rings());
        }
        for cover in &self.covers {
            pass(&cover.area.rings());
        }
        // Where the wall passes under a slope at this height.
        places.extend(self.covers.iter().filter_map(|cover| {
            let rise = cover.slope.dot(along);
            (rise.abs() > 1e-9).then(|| (height - cover.height(start)) / rise)
        }));
        places.retain(|place| (from..=to).contains(place));
        places.sort_by(f64::total_cmp);
        places.dedup_by(|next, own| *next - *own < SAME);
        let ends = places.iter().zip(places.iter().skip(1));
        let runs = ends.map(|(from, to)| {
            let at = start + along * f64::midpoint(*from, *to);
            let mut others = self.prints.iter();
            let is_covered = others.any(|print| {
                own.is_none_or(|wall| print.wall.id != wall.id) && print.covers(at, height)
            }) || self.frames.iter().any(|(print, area)| {
                (print.base..print.base + print.height).contains(&height) && area.contains(at)
            });
            Run {
                from: *from,
                to: *to,
                space: (!is_covered).then(|| self.space_at(at, height)),
                behind: None,
            }
        });
        runs.collect()
    }

    /// How far it is through the walls that stand against a face of a wall at a place, as long as they run along it.
    fn through(&self, own: &Print<'_>, at: DVec2, out: DVec2, height: f64) -> Option<Through> {
        let along = direction(own.wall);
        let mut away = 0.0;
        let mut adjoining = None;
        for _ in 0..MOST_BEHIND {
            let place = at + out * away;
            let mut others = self.prints.iter().enumerate();
            let other = others.find(|(_, print)| {
                print.wall.id != own.wall.id
                    && direction(print.wall).dot(along).abs() >= PARALLEL
                    && print.covers(place, height)
            });
            let Some((index, other)) = other else { break };
            adjoining.get_or_insert(index);
            let ends = crossings(&other.rings, place, out).into_iter();
            away += ends.filter(|own| *own > 0.0).reduce(f64::min)? + BESIDE;
        }
        Some(Through {
            away,
            adjoining: adjoining?,
        })
    }

    /// The rooms and lofts behind the walls that stand against a face, where they do. `start` lies beside that face.
    fn behind(
        &self,
        own: &Print<'_>,
        runs: &[Run],
        (start, out): (DVec2, DVec2),
        most: (f64, f64),
        height: f64,
    ) -> Vec<Run> {
        let along = direction(own.wall);
        let inside = |run: &Run, Through { away, adjoining }: Through| -> Vec<Run> {
            let beyond = closed(self.runs(Some(own.wall), along, start + out * away, most, height));
            let rooms = beyond.into_iter().filter_map(|own| {
                let (from, to) = (own.from.max(run.from), own.to.min(run.to));
                let space = own.space?;
                let is_inside = matches!(space, Space::Room(_) | Space::Hollow);
                (is_inside && to - from >= SAME).then_some(Run {
                    from,
                    to,
                    space: None,
                    behind: Some((space, adjoining)),
                })
            });
            rooms.collect()
        };
        let covered = runs.iter().filter(|run| run.space.is_none());
        let mut covered: Vec<_> = covered
            .map(|run| {
                let at = start + along * f64::midpoint(run.from, run.to);
                let away = self.through(own, at, out, height);
                let found = away.map_or_else(Vec::new, |path| inside(run, path));
                (*run, away, found)
            })
            .collect();
        // Continue through the returns at a corner, but only to that
        // house's outer end. The next return belongs to the next house;
        // the reverse pass brings its own depth and profile across it.
        for _ in 0..2 {
            let mut last: Option<(Run, Through)> = None;
            for (run, away, found) in &mut covered {
                let reaches = |(other, path): &(Run, Through)| {
                    let next =
                        (other.to - run.from).abs() < SAME || (other.from - run.to).abs() < SAME;
                    next && self.prints.get(path.adjoining).is_some_and(|print| {
                        print.reaches(start, along, f64::midpoint(run.from, run.to))
                    })
                };
                if found.is_empty()
                    && let Some((_, deep)) = last.filter(reaches)
                {
                    *away = Some(deep);
                    *found = inside(run, deep);
                }
                last = away.filter(|_| !found.is_empty()).map(|path| (*run, path));
            }
            covered.reverse();
        }
        covered.into_iter().flat_map(|own| own.2).collect()
    }

    /// At a corner the end of one outermost layer (both for a mitre)
    /// lies on both far faces. Read that point from the ground plan, not from
    /// a parallel section a few millimetres inside or outside the wall.
    fn outer_corner(&self, own: &Print<'_>, start: bool, reach: f64) -> Option<f64> {
        let wall = own.wall;
        let (point, away) = if start {
            (wall.start, direction(wall))
        } else {
            (wall.end, -direction(wall))
        };
        let tip = |print: &Print<'_>, start: bool| {
            let [_, _, end, begin] = *print.layers.last()?;
            Some(if start { begin } else { end })
        };
        let here = tip(own, start)?;
        let on_face = |wall: &Wall, at: DVec2| {
            (inward(wall).dot(at - wall.start) - wall.thickness()).abs() < SAME
        };
        let mut corners = self.prints.iter().filter_map(|print| {
            let other = print.wall;
            if other.id == wall.id
                || other.base >= wall.base + wall.highest()
                || wall.base >= other.base + other.highest()
            {
                return None;
            }
            let at_start = point.distance(other.start) < SAME;
            if !at_start && point.distance(other.end) >= SAME {
                return None;
            }
            let across = if at_start {
                direction(other)
            } else {
                -direction(other)
            };
            // Both bodies must face into the turn, or both away from it.
            if inward(wall).dot(across) * inward(other).dot(away) <= 1e-9 {
                return None;
            }
            let there = tip(print, at_start)?;
            let corner = if on_face(other, here) {
                here
            } else if on_face(wall, there) {
                there
            } else {
                return None;
            };
            Some(direction(wall).dot(corner - wall.start))
        });
        // Overlapping storeys can give the same corner more than once.
        // Only distinct points are ambiguous. Keep the existing length
        // when it is right, but clip the probe even then.
        let first = corners.next()?;
        let (low, high) = corners.fold((first, first), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        (high - low <= SAME).then_some(if (low - reach).abs() > SAME {
            low
        } else {
            reach
        })
    }

    /// How far a face of a wall reaches along its line: as it is built, and with the ends of the walls it meets at a corner.
    fn reach(&self, own: &Print<'_>, is_far: bool) -> Option<[(f64, f64); 2]> {
        let wall = own.wall;
        let along = direction(wall);
        let layer = if is_far {
            own.layers.last()
        } else {
            own.layers.first()
        };
        let [a, b, c, d] = *layer?;
        let (from, to) = if is_far { (d, c) } else { (a, b) };
        let built = (along.dot(from - wall.start), along.dot(to - wall.start));
        let out = if is_far { inward(wall) } else { -inward(wall) };
        let face = wall.start + inward(wall) * if is_far { wall.thickness() } else { 0.0 };
        let more = |end: f64, way: f64| {
            let inside = face - out + along * (end + way);
            let near = self.prints.iter().filter(|print| {
                let other = print.wall;
                other.id != wall.id
                    && direction(other).dot(along).abs() < PARALLEL
                    && other.base < wall.base + wall.highest()
                    && wall.base < other.base + other.highest()
                    && print.area.contains(inside)
            });
            let ends = near.filter_map(|print| {
                let places = crossings(&print.rings, inside, along * way);
                let end = places.into_iter().filter(|own| *own > 0.0);
                let end = end.reduce(f64::min)? + 1.0;
                let most = FURTHEST * wall.thickness().max(print.wall.thickness());
                (end <= most).then_some(end)
            });
            let by = ends.reduce(f64::max).unwrap_or(0.0);
            // Where a wall goes on outside, this face ends, unless it is the side of a house that stands against it.
            let beside = |place: f64| face + out * BESIDE + along * place;
            let height = wall.base + OVER.min(wall.highest() / 2.0);
            let is_covered = |place: f64, is_along: bool| {
                self.prints.iter().any(|own| {
                    let turn = direction(own.wall).dot(along).abs();
                    own.wall.id != wall.id
                        && (!is_along || turn >= PARALLEL)
                        && own.covers(beside(place), height)
                })
            };
            let ends_here =
                is_covered(end + way * by / 2.0, false) && !is_covered(end - way * LEVEL, true);
            if ends_here { 0.0 } else { by }
        };
        let whole = (built.0 - more(built.0, -1.0), built.1 + more(built.1, 1.0));
        Some([built, whole])
    }

    /// The heights over its foot at which a storey begins beside a wall, from its foot to its top.
    fn bands(&self, own: &Print<'_>, elevation: &Elevation) -> Vec<(f64, f64)> {
        let wall = own.wall;
        let (along, across) = (direction(wall), inward(wall));
        let (near, far) = (-BESIDE * 2.0, wall.thickness() + BESIDE * 2.0);
        let strip = area_of(&[
            wall.start + across * near,
            wall.start + along * wall.length() + across * near,
            wall.start + along * wall.length() + across * far,
            wall.start + across * far,
        ]);
        let touches = |area: &Areas| area.within(&strip).area() > 100.0 * BESIDE;
        let floors = self.floors.iter().filter(|(_, area)| touches(area));
        let rooms = self.rooms.rooms.iter();
        let rooms = rooms.filter(|room| touches(&room.outline));
        let heights = floors.map(|(floor, _)| floor.lowest(Surface::Top));
        let heights = heights.chain(rooms.map(|room| room.foot));
        let tops = self
            .attics
            .iter()
            .filter(|a| touches(&a.house))
            .filter_map(|a| a.ceiling_top);
        let heights = heights.chain(tops);
        // Another wall that stands against this one ends where it ends.
        let beside = self.prints.iter().filter(|print| {
            print.wall.id != wall.id
                && direction(print.wall).dot(along).abs() >= PARALLEL
                && touches(&print.area)
        });
        let beside = beside.flat_map(|own| [own.wall.base, own.top()]);
        let sorted = |mut heights: Vec<f64>, least: f64| {
            heights.retain(|own| *own > elevation.foot + least && *own < elevation.top - least);
            heights.sort_by(f64::total_cmp);
            heights.dedup_by(|next, own| *next - *own < least);
            heights
        };
        let mut heights = sorted(heights.map(|own| own - wall.base).collect(), AT_FLOOR);
        heights.extend(beside.map(|own| own - wall.base));
        let mut heights = sorted(heights, LEVEL);
        heights.insert(0, elevation.foot);
        heights.push(elevation.top);
        let ends = heights.iter().copied().zip(heights.iter().copied().skip(1));
        ends.collect()
    }

    /// What of the room on one side of a wall and what lies on the other side, see [`Self::between`]. A room behind another wall
    /// counts for the room at this one only: for its own the other wall is in the list.
    fn across(&self, a: &Run, b: &Run) -> Option<(usize, Border, bool, Space)> {
        let (one, other) = (a.space?, b.space?);
        let through = |own: Space, at: &Run, beyond: Option<(Space, usize)>, is_second: bool| {
            let room = self.heated(own).filter(|_| at.behind.is_none())?;
            let (beyond, _) = beyond?;
            let border = if self.heated(beyond).is_some() {
                Border::Neighbour
            } else {
                Border::Unheated
            };
            Some((room, border, is_second, beyond))
        };
        through(one, a, b.behind, false)
            .or_else(|| through(other, b, a.behind, true))
            .or_else(|| {
                let (room, border, is_second) = self.between(one, other)?;
                Some((room, border, is_second, if is_second { one } else { other }))
            })
    }

    fn face(&self, own: &Print<'_>) -> Option<Face> {
        let wall = own.wall;
        let [near, mut near_whole] = self.reach(own, false)?;
        let [_, mut far_whole] = self.reach(own, true)?;
        let start_corner = self.outer_corner(own, true, far_whole.0);
        let end_corner = self.outer_corner(own, false, far_whole.1);
        if let Some(start) = start_corner {
            near_whole.0 = 0.0;
            far_whole.0 = start;
        }
        if let Some(end) = end_corner {
            near_whole.1 = wall.length();
            far_whole.1 = end;
        }
        // A room against the outside changes the border, not the ends of the
        // face. At a proven corner even the shared stretch reaches the outer
        // intersection. A partition at a T still ends at its built face.
        let shared = (start_corner.unwrap_or(near.0), end_corner.unwrap_or(near.1));
        let most = (near_whole.0.min(far_whole.0), near_whole.1.max(far_whole.1));
        Some(Face {
            near_whole,
            far_whole,
            start_corner,
            end_corner,
            shared,
            most,
            elevation: Elevation::of(wall, most)?,
        })
    }

    /// A step in a second leaf inside the same house does not open the
    /// partition to the air. At both ends a continuous return must enclose
    /// both rooms up to the top of this band.
    fn inside_both(&self, wall: &Wall, room: usize, beyond: Space, top: f64) -> bool {
        let Space::Room(other) = beyond else {
            return false;
        };
        let rooms = &self.rooms.rooms;
        let (Some(a), Some(b)) = (rooms.get(room), rooms.get(other)) else {
            return false;
        };
        if a.walls.is_disjoint(&b.walls) {
            return false;
        }
        let by = direction(wall) * BESIDE;
        [wall.start - by, wall.end + by].into_iter().all(|end| {
            self.prints.iter().any(|print| {
                let key = WallKey::Wall(print.wall.id.0);
                a.walls.contains(&key) && b.walls.contains(&key) && print.covers(end, top - SAME)
            })
        })
    }

    /// Its parts at heated rooms, and how much of it borders on none, in mm².
    fn wall(&self, own: &Print<'_>, openings: &[&frato_wall::Opening]) -> (Vec<Piece>, f64) {
        let wall = own.wall;
        let Some(Face {
            near_whole,
            far_whole,
            start_corner,
            end_corner,
            shared,
            most,
            ref elevation,
        }) = own.face
        else {
            return (Vec::new(), 0.0);
        };
        let out = inward(wall);
        let mut fields = Vec::new();
        let mut profiles = HashMap::new();
        let mut unheated = 0.0;
        for (low, high) in self.bands(own, elevation) {
            let height = wall.base + low + OVER.min((high - low) / 2.0);
            let line = |away: f64, face: (f64, f64)| {
                let start = wall.start + out * away;
                // Beyond the shorter face a probe can emerge into open air
                // or hit the joint between two layers at a square corner.
                let from = start_corner.map_or(most.0, |_| face.0);
                let to = end_corner.map_or(most.1, |_| face.1);
                let mut runs = self.runs(Some(wall), direction(wall), start, (from, to), height);
                let way = out * away.signum();
                let behind = self.behind(own, &runs, (start, way), most, height);
                let is_behind = |own: &Run| {
                    behind
                        .iter()
                        .any(|other| other.from < own.to && own.from < other.to)
                };
                // Where a wall across stands against the end of an outer face, that face has ended.
                let is_free = |own: &&Run| own.space.is_some() || is_behind(own);
                let free = runs
                    .iter()
                    .find(is_free)
                    .zip(runs.iter().rev().find(is_free));
                let mut free = free.map_or(most, |(first, last)| (first.from, last.to));
                // The return wall fills that stretch. Let closed assign it
                // to the adjacent space, keeping the usual split at a corner.
                let covered = |from, to| Run {
                    from,
                    to,
                    space: None,
                    behind: None,
                };
                if start_corner.is_some() {
                    if from > most.0 {
                        runs.insert(0, covered(most.0, from));
                    }
                    free.0 = most.0;
                }
                if end_corner.is_some() {
                    if to < most.1 {
                        runs.push(covered(to, most.1));
                    }
                    free.1 = most.1;
                }
                (with_behind(closed(runs), &behind), free)
            };
            let (inner, inner_free) = line(-BESIDE, near_whole);
            let (outer, outer_free) = line(wall.thickness() + BESIDE, far_whole);
            for a in &inner {
                for b in &outer {
                    let Some((room, border, is_from_behind, beyond)) = self.across(a, b) else {
                        // As long as it would be in the list.
                        let is_out = |own: &Run| own.space == Some(Space::Outside);
                        let [whole, free] = match (is_out(a), is_out(b)) {
                            (_, true) => [far_whole, outer_free],
                            (true, false) => [near_whole, inner_free],
                            _ => [shared, shared],
                        };
                        let from = a.from.max(b.from).max(whole.0).max(free.0);
                        let to = a.to.min(b.to).min(whole.1).min(free.1);
                        if to > from {
                            unheated += elevation
                                .outside(is_out(a) && !is_out(b))
                                .within(&rectangle((from, to), (low, high)))
                                .area();
                        }
                        continue;
                    };
                    let is_open = border == Border::Outside;
                    // It has its whole outer face where another wall stands against that.
                    let against = if is_from_behind { a } else { b }.behind;
                    let [whole, free] = match (is_open || against.is_some(), is_from_behind) {
                        (true, false) => [far_whole, outer_free],
                        (true, true) => [near_whole, inner_free],
                        (false, _) => [shared, shared],
                    };
                    let from = a.from.max(b.from).max(whole.0).max(free.0);
                    let to = a.to.min(b.to).min(whole.1).min(free.1);
                    if to - from < SAME {
                        continue;
                    }
                    let field = elevation
                        .outside(is_from_behind)
                        .within(&rectangle((from, to), (low, high)));
                    let normal = if is_from_behind { -out } else { out };
                    let mut put = |area: Areas, border: Border| {
                        let gross = area.area();
                        if gross < 1.0 {
                            return;
                        }
                        let border = match (border, wall.neighbour) {
                            (Border::Outside, Some(Neighbour::Heated)) => Border::Neighbour,
                            (Border::Outside, Some(Neighbour::Ground)) => Border::Ground,
                            _ => border,
                        };
                        let piece = Piece {
                            part: Part::Wall(wall.id.0),
                            border,
                            cold_side: if border == Border::Unheated {
                                self.cold_side(room, beyond)
                            } else {
                                ColdSide::Other
                            },
                            room,
                            gross,
                            net: gross,
                            normal: (border != Border::Heated).then(|| normal.extend(0.0)),
                            is_from_behind,
                        };
                        fields.push((area, piece));
                    };
                    // The band finds the room, not how much wall stands in front
                    // of it. Keep the two outlines for the openings as well.
                    if let Some((_, index)) = against
                        && let Some(other) = self.prints.get(index)
                        && let Some(face) = &other.face
                        && (!other.wall.line.is_empty() || other.wall.foot.is_some())
                        && !self.inside_both(wall, room, beyond, wall.base + high)
                    {
                        let profile = profiles
                            .entry(index)
                            .or_insert_with(|| face.elevation.projected(other.wall, wall));
                        put(field.within(profile), border);
                        put(field.without(profile), Border::Outside);
                    } else {
                        put(field, border);
                    }
                }
            }
        }
        // An opening is divided like the wall in which it lies. Where that is not in the list it is not either.
        let mut holes = Vec::new();
        for opening in openings {
            let hole = rectangle(
                (opening.position, opening.position + opening.width),
                (opening.sill, opening.sill + opening.height),
            );
            for (field, piece) in &mut fields {
                let area = field.within(&hole).area();
                if area < 1.0 {
                    continue;
                }
                piece.net = (piece.net - area).max(0.0);
                holes.push(Piece {
                    part: Part::Opening(opening.id.0),
                    gross: area,
                    net: area,
                    ..piece.clone()
                });
            }
        }
        let fields = fields.into_iter().map(|(_, piece)| piece);
        (fields.chain(holes).collect(), unheated)
    }

    /// The walls that stand at a height, or begin or end less than a floor away from it.
    fn walls_at(&self, height: f64) -> Areas {
        let walls = self.prints.iter().filter(|own| {
            let base = own.wall.base;
            base - AT_FLOOR < height && height < base + own.wall.highest() + AT_FLOOR
        });
        let walls = walls.fold(Areas::default(), |all, own| all.with(&own.area));
        // A partition has a room on either face. A gap at its end can
        // leave the same room on both sides. Outer frames stay unmeasured.
        let inside = self.frames.iter().filter(|(print, _)| {
            let middle = print.start.midpoint(print.end);
            let mut rooms = self
                .rooms
                .rooms
                .iter()
                .filter(|r| r.walls.contains(&print.key));
            print.base - AT_FLOOR < height
                && height < print.base + print.height + AT_FLOOR
                && rooms.next().is_some_and(|room| {
                    rooms.next().is_some()
                        || [-BESIDE, print.thickness + BESIDE]
                            .into_iter()
                            .all(|d| room.outline.contains(middle + print.inward * d))
                })
        });
        inside.fold(walls, |all, (_, area)| all.with(area))
    }

    /// What lies over a floor. A room on the next deck only reaches this one
    /// through a shallow void, and only over a heated room below.
    fn over(
        &self,
        floor: &FloorPlan,
        area: &Areas,
        warm_below: &Areas,
        seated: &[bool],
    ) -> Vec<(Space, Areas)> {
        let top = floor.lowest(Surface::Top);
        let mut out = Vec::new();
        let mut rest = area.without(&self.walls_at(top));
        for (at, (room, &direct)) in self.rooms.rooms.iter().zip(seated).enumerate() {
            if !direct && room.foot <= top {
                continue;
            }
            let mut here = room.outline.within(area);
            if here.is_empty() {
                continue;
            }
            if room.foot > top + SAME {
                let higher = self.floors.iter().filter(|(other, _)| {
                    other.lowest(Surface::Ceiling) >= top - SAME
                        && other.lowest(Surface::Ceiling) <= top + OVERHEAD
                        && other.lowest(Surface::Top) <= room.foot + SAME
                        && floor_in_room(
                            other.lowest(Surface::Ceiling),
                            other.lowest(Surface::Top),
                            room.foot,
                        )
                });
                let next = higher.fold(Areas::default(), |all, (_, part)| all.with(part));
                if !direct {
                    here = here.within(&next);
                }
                here = here.without(&next.without(warm_below));
            }
            if !here.is_empty() {
                rest = rest.without(&here);
                out.push((Space::Room(at), here));
            }
        }
        // Under a roof, if no other floor lies between.
        let roofs = self.attics.iter().fold(Areas::default(), |all, own| {
            let over = own.covers.iter().filter(|own| own.highest_over(area) > top);
            over.fold(all, |all, own_cover| {
                all.with(&own_cover.area.within(&own.house))
            })
        });
        let floors = self.floors.iter();
        let floors = floors.filter(|(own, _)| own.lowest(Surface::Bottom) > top + OVERHEAD);
        let roofs = floors.fold(roofs, |all, (_, own)| all.without(own));
        out.push((
            Space::Hollow,
            without_edges(&rest.within(&roofs), warm_below),
        ));
        out.push((
            Space::Outside,
            without_edges(&rest.without(&roofs), warm_below),
        ));
        out
    }

    /// What lies under a plane, from the highest space down. A floor with no room on it
    /// stops the search too, but only within its outline (as for room volumes).
    fn under(
        &self,
        plane: &Cover,
        is_roof: bool,
        warm_above: &Areas,
        seated: &[bool],
    ) -> Vec<(Space, Areas)> {
        let mut spaces: Vec<_> = self
            .rooms
            .rooms
            .iter()
            .enumerate()
            .filter(|(at, _)| seated.get(*at) != Some(&true))
            .map(|(at, room)| (room.foot, room.foot, Some(at), &room.outline))
            .collect();
        let floors = self
            .floors
            .iter()
            .filter(|(floor, _)| is_roof || floor.lowest(Surface::Top) <= plane.at.z + SAME);
        // A platform whose underside is at most OVERHEAD above the room foot
        // is not a lid. At equality the room comes first (stable sort).
        spaces.extend(floors.map(|(floor, area)| {
            (
                floor.lowest(Surface::Ceiling) - OVERHEAD,
                floor.lowest(Surface::Top),
                None,
                area,
            )
        }));
        spaces.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out = Vec::new();
        let mut rest = plane.area.clone();
        for (_, foot, room, outline) in spaces {
            let mut own = rest.within(outline);
            // Where a heated room sits on the upper deck, look through a
            // shallow void to what lies below the lower deck.
            if room.is_none() && plane.at.z - foot <= OVERHEAD {
                own = own.without(warm_above);
            }
            if own.is_empty()
                || ((is_roof || room.is_some()) && plane.highest_over(&own) < foot + OVERHEAD / 2.0)
            {
                continue;
            }
            rest = rest.without(&own);
            match room {
                Some(at) => out.push((Space::Room(at), own)),
                None => {
                    let free = own.without(&self.walls_at(foot));
                    // A narrow intervening floor still takes its share of the deck above.
                    out.push((
                        Space::Hollow,
                        if is_roof {
                            without_edges(&free, warm_above)
                        } else {
                            free
                        },
                    ));
                }
            }
        }
        let height = plane.at.z;
        if is_roof {
            let walls = self.prints.iter();
            let walls = walls.fold(Areas::default(), |all, own| all.with(&own.area));
            rest = rest.without(&walls);
        } else {
            rest = rest.without(&self.walls_at(height));
        }
        let is_on_ground = !is_roof && height <= self.lowest + ON_GROUND;
        let below = if is_on_ground {
            Space::Ground
        } else {
            Space::Outside
        };
        out.push((below, without_edges(&rest, warm_above)));
        out
    }

    /// A ceiling fitted inside a room stops at the clear faces. Its margin
    /// is still part of the continuous deck above. Split that deck at the
    /// partition axes only if the wall lines give a complete subdivision.
    fn stepped_ceiling(
        &self,
        floor: &FloorPlan,
        area: &Areas,
        cells: &[(Space, Space, Areas)],
    ) -> Option<Vec<(Space, Space, Areas)>> {
        let above = cells
            .iter()
            .find(|(_, below, _)| *below == Space::Hollow)?
            .0;
        if self.heated(above).is_some() || cells.iter().any(|(top, _, _)| *top != above) {
            return None;
        }
        let rooms = &self.rooms.rooms;
        let (low, panel) = self.floors.iter().find(|(other, panel)| {
            (other.lowest(Surface::Top) - floor.lowest(Surface::Ceiling)).abs() < SAME
                && panel.without(area).area() <= AREA_EPSILON
        })?;
        // Survey corners may be given to the nearest millimetre.
        let fits = |a: &Areas, b: &Areas| a.without(b).area() + b.without(a).area() <= a.girth();
        let (lower, room) = rooms.iter().enumerate().find(|(_, room)| {
            low.lowest(Surface::Ceiling) > room.foot + OVERHEAD && fits(&room.outline, panel)
        })?;
        let screened = cells
            .iter()
            .filter(|(_, bottom, _)| *bottom == Space::Hollow)
            .fold(Areas::default(), |all, (_, _, part)| all.with(part));
        if !fits(panel, &screened) {
            return None;
        }
        let level: Vec<_> = rooms
            .iter()
            .enumerate()
            .filter(|(_, own)| {
                own.storey == room.storey
                    && (own.foot - room.foot).abs() < SAME
                    && !own.is_under_roof_alone
            })
            .map(|(at, own)| (at, own, own.middle()))
            .collect();
        let mut out = vec![(above, Space::Hollow, panel.clone())];
        let mut rest = area.clone();
        for &(at, own, middle) in &level {
            if at != lower
                && !cells
                    .iter()
                    .any(|(_, bottom, _)| *bottom == Space::Room(at))
            {
                return None;
            }
            let mut section = area.clone();
            for print in &self.prints {
                let wall = print.wall;
                let key = WallKey::Wall(wall.id.0);
                if !own.walls.contains(&key) {
                    continue;
                }
                let normal = inward(wall);
                let half = wall.thickness() / 2.;
                let axis = wall.start + normal * half;
                let outwards = normal * (axis - middle).dot(normal).signum();
                let shared = level.iter().any(|(_, other, centre)| {
                    other.walls.contains(&key) && (*centre - axis).dot(outwards) > 0.
                });
                let edge = if shared { axis } else { axis + outwards * half };
                section = crate::rooms::below(&section, |p| (p - edge).dot(outwards), outwards);
            }
            // Concave rooms or wall runs with several roles need not have
            // a single intersection of half planes. Keep the usual shares then.
            if own.outline.without(&section).area() > AREA_EPSILON
                || section.without(&rest).area() > section.girth() * SAME
            {
                return None;
            }
            rest = rest.without(&section);
            out.push((above, Space::Room(at), section.without(panel)));
        }
        (rest.area() <= area.girth() * SAME).then_some(out)
    }

    fn deck(
        &self,
        floor: &FloorPlan,
        area: &Areas,
        measured: &[Measured],
        coverage: &mut HashMap<(usize, bool), Areas>,
        gaps: &mut Vec<Uncovered>,
    ) -> Vec<Piece> {
        let start = gaps.len();
        let pieces = self.floor(floor, area, measured, gaps);
        let Some(first) = pieces.first() else {
            return pieces;
        };
        let Some(room) = self.rooms.rooms.get(first.room) else {
            return pieces;
        };
        // The entire outline is a reference only if it bounds the same
        // heated level on the same side. Do not charge a gallery twice.
        let above = !first.is_from_behind;
        if pieces.iter().any(|piece| {
            piece.border == Border::Heated
                || piece.is_from_behind == above
                || self.rooms.rooms.get(piece.room).map(|r| r.storey) != Some(room.storey)
        }) {
            return pieces;
        }
        let gross: f64 = pieces.iter().map(|piece| piece.gross).sum();
        let tolerance = area_tolerance(area.area());
        if (gross - area.area()).abs() > tolerance {
            return pieces;
        }
        let counted = coverage.entry((room.storey, above)).or_default();
        let overlap = area.within(counted);
        *counted = counted.with(area);
        if overlap.area() <= tolerance {
            return pieces;
        }
        // A bearing on a wall also counts once, but only the free lap
        // leaves the construction of the heated boundary in doubt.
        let free = overlap.without(&self.walls_at(floor.lowest(Surface::Ceiling)));
        let room = pieces
            .iter()
            .filter_map(|piece| {
                let room = self.rooms.rooms.get(piece.room)?;
                Some((piece.room, room.outline.within(&free).area()))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(first.room, |(at, _)| at);
        // Re-cut the remaining face so its openings and its shares under
        // walls are taken only where this deck still counts.
        gaps.truncate(start);
        let rest = area.without(&overlap);
        gaps.push(Uncovered {
            room,
            above,
            area: overlap,
            opening: false,
            overlap: Some((floor.number, free.area())),
        });
        self.floor(floor, &rest, measured, gaps)
    }

    fn floor(
        &self,
        floor: &FloorPlan,
        area: &Areas,
        measured: &[Measured],
        uncovered: &mut Vec<Uncovered>,
    ) -> Vec<Piece> {
        // A room lies above its own floor, even over a step.
        let seated: Vec<bool> = self
            .rooms
            .rooms
            .iter()
            .map(|room| {
                floor_in_room(
                    floor.lowest(Surface::Ceiling),
                    floor.lowest(Surface::Top),
                    room.foot,
                )
            })
            .collect();
        let on_top = self
            .rooms
            .rooms
            .iter()
            .zip(self.is_heated)
            .zip(&seated)
            .filter(|((_, heated), direct)| **heated && **direct)
            .fold(Areas::default(), |all, ((room, _), _)| {
                all.with(&room.outline)
            });
        let mut plane = Cover {
            area: area.clone(),
            at: floor.low_corner().extend(floor.lowest(Surface::Ceiling)),
            slope: floor.rise(),
        };
        // A partial platform does not set the room bottom. Where a floor
        // already closes the room, the same room lies under the platform.
        let mut under = Vec::new();
        let rooms = self.rooms.rooms.iter().zip(measured).zip(&seated);
        for (at, ((room, own), direct)) in rooms.enumerate() {
            if !direct || !own.has_platform {
                continue;
            }
            let below = self.floors.iter().filter(|(other, _)| {
                other.lowest(Surface::Top) <= floor.lowest(Surface::Ceiling) + SAME
                    && floor_in_room(
                        other.lowest(Surface::Ceiling),
                        other.lowest(Surface::Top),
                        room.foot,
                    )
            });
            let base = below.fold(Areas::default(), |all, (_, deck)| all.with(deck));
            let step = base.within(&room.outline).within(&plane.area);
            if !step.is_empty() {
                plane.area = plane.area.without(&step);
                under.push((Space::Room(at), step));
            }
        }
        under.extend(self.under(&plane, false, &on_top, &seated));
        if floor.neighbour == Some(Neighbour::Ground) {
            for (space, _) in &mut under {
                if *space == Space::Outside {
                    *space = Space::Ground;
                }
            }
        }
        let warm_below = under
            .iter()
            .filter(|(space, _)| self.heated(*space).is_some())
            .fold(Areas::default(), |all, (_, part)| all.with(part));
        let over = self.over(floor, area, &warm_below, &seated);
        let mut cells: Vec<(Space, Space, Areas)> = Vec::new();
        for (above, one) in &over {
            for (below, other) in &under {
                let both = one.within(other);
                if both.area() > 1.0 {
                    cells.push((*above, *below, both));
                }
            }
        }
        if let Some(split) = self.stepped_ceiling(floor, area, &cells) {
            cells = split;
        }
        // Strips under walls belong to what lies beside them, by the size of that.
        // Without any such cell the deck would close the room volume but
        // contribute nothing to heat loss. Report the unassigned face.
        for (above, spaces) in [(true, &under), (false, &over)] {
            for (space, area) in spaces {
                if let Some(room) = self.heated(*space)
                    && !cells
                        .iter()
                        .any(|(top, bottom, _)| (if above { bottom } else { top }) == space)
                {
                    // A separate strip may lie wholly against the wall on
                    // the far face. Only its free part could be unassigned.
                    let height = if above {
                        floor.lowest(Surface::Top)
                    } else {
                        floor.lowest(Surface::Ceiling)
                    };
                    let free = area.without(&self.walls_at(height));
                    if free.area() <= AREA_EPSILON {
                        continue;
                    }
                    uncovered.push(Uncovered {
                        room,
                        above,
                        area: free,
                        opening: false,
                        overlap: None,
                    });
                }
            }
        }
        let known: f64 = cells.iter().map(|(_, _, own)| own.area()).sum();
        let whole = area.area();
        // A raised room bottom screens the lower deck, but only where
        // drawn. A slab may still extend under the surrounding walls.
        // Share that remaining margin in the same proportions as before.
        let margin = || {
            cells
                .iter()
                .fold(area.clone(), |left, (_, _, cell)| left.without(cell))
        };
        let holes: Vec<Areas> = floor
            .openings
            .iter()
            .map(|own| all_of(&[corners_of(own)]))
            .collect();
        let up = (-floor.rise()).extend(1.0).normalize();
        let pieces = cells.iter().filter_map(|(above, below, own)| {
            let (room, border, is_over) = self.between(*below, *above)?;
            let mut gross = own.area() / known * whole;
            let visible;
            let mut own = own;
            if is_over
                && seated.get(room) == Some(&true)
                && let Some(level) = measured.get(room)
                && !level.has_platform
                && level.bottom > floor.lowest(Surface::Top) + SAME
            {
                let raised = self.floors.iter().filter(|(other, _)| {
                    other.lowest(Surface::Ceiling) >= floor.lowest(Surface::Top) - SAME
                        && (other.lowest(Surface::Top) - level.bottom).abs() <= crate::floors::EVEN
                });
                let screen = raised.fold(Areas::default(), |all, (_, deck)| all.with(deck));
                if !screen.is_empty() {
                    visible = own.without(&screen);
                    gross = visible.area() + own.area() / known * margin().without(&screen).area();
                    if gross <= AREA_EPSILON {
                        return None;
                    }
                    own = &visible;
                }
            }
            let mut open = 0.0;
            for (cut, hole) in floor.openings.iter().zip(&holes) {
                let area = hole.within(own);
                open += area.area();
                if border != Border::Heated
                    && cut.kind != frato_floor::OpeningKind::Chimney
                    && !area.is_empty()
                {
                    uncovered.push(Uncovered {
                        room,
                        above: !is_over,
                        area,
                        opening: true,
                        overlap: None,
                    });
                }
            }
            Some(Piece {
                part: Part::Floor(floor.number),
                border,
                cold_side: match (border, is_over) {
                    (Border::Unheated, true) => ColdSide::Cellar,
                    (Border::Unheated, false) => ColdSide::Loft,
                    _ => ColdSide::Other,
                },
                room,
                gross,
                net: (gross - open).max(0.0),
                normal: (border != Border::Heated).then_some(if is_over { -up } else { up }),
                is_from_behind: is_over,
            })
        });
        pieces.collect()
    }

    fn roof(&self, plan: &RoofPlan, attic: &Attic) -> Vec<Piece> {
        let (Some(over), Ok(roof)) = (plan.over_rooms(), plan.roof()) else {
            return Vec::new();
        };
        let dormers: Vec<_> = plan.placed(&roof).collect();
        let mut out = Vec::new();
        let mut level = Areas::default();
        let wool: f64 = plan.layers.between.iter().map(|l| l.thickness).sum();
        let depth = |rafter: f64| {
            if attic.ceiling_top.is_some() && plan.timbers {
                (rafter - wool).max(0.0)
            } else {
                0.0
            }
        };
        // Find the direction on the uncut roof. A shaft stays plumb; a
        // window follows the normal down to the outside of the insulation.
        let mut shafts = Areas::default();
        let mut lights = Vec::new();
        for opening in &plan.openings {
            let Some(surface) = crate::roof_openings::surface_at(&over, opening.middle) else {
                continue;
            };
            let up = surface.uphill;
            let (middle, length) = match opening.kind {
                OpeningKind::Chimney => (opening.middle, opening.length),
                OpeningKind::Window => (
                    opening.middle + up * (depth(plan.rules.rafter.height) * surface.pitch.sin()),
                    opening.length * surface.pitch.cos(),
                ),
            };
            let along = up * (length / 2.0);
            let across = up.perp() * (opening.width / 2.0);
            let hole = area_of(&[
                middle - along - across,
                middle + along - across,
                middle + along + across,
                middle - along + across,
            ]);
            if opening.kind == OpeningKind::Chimney {
                shafts = shafts.with(&hole);
            } else {
                lights.push((surface, opening.id, hole));
            }
        }
        let surfaces = inner_covers(
            &over,
            depth(plan.rules.rafter.height),
            attic.ceiling_top.is_some(),
        );
        for (surface, mut plane) in surfaces {
            plane.area = plane.area.within(&attic.house);
            let original = plane.area.clone();
            if let Some(top) = attic.ceiling_top {
                let slope = plane.lower_than(top);
                level = level.with(&plane.area.without(&slope));
                plane.area = slope;
            }
            let steep = 1.0 / surface.pitch.cos();
            let whole = plane.area.area() * steep;
            let spaces = self.under(&plane, true, &Areas::default(), &[]);
            let known: f64 = spaces.iter().map(|(_, own)| own.area()).sum();
            if known < 1.0 && attic.ceiling_top.is_none() {
                continue;
            }
            let side = surface.sides.first().and_then(|side| plan.sides.get(*side));
            let part = Part::Roof(plan.number, side.map_or(0, |side| side.id));
            let normal = |level: DVec2, pitch: f64| {
                Some(
                    (-level * pitch.sin())
                        .extend(pitch.cos())
                        .normalize_or_zero(),
                )
            };
            // What lies at a place, or what most of the surface is over if a wall is there.
            let space_at = |at: DVec2| {
                let here = spaces.iter().find(|(_, own)| own.contains(at));
                let most = || {
                    let all = spaces.iter();
                    all.max_by(|a, b| a.1.area().total_cmp(&b.1.area()))
                };
                here.or_else(most).map(|(space, _)| *space)
            };
            let mut displaced = Vec::new();
            let mut standing = Vec::new();
            for dormer in &dormers {
                let shape = &dormer.shape;
                if !original.contains(dormer.plan.place + shape.uphill) {
                    continue;
                }
                let Some(space) = space_at(dormer.plan.place + shape.uphill * shape.opening / 2.0)
                else {
                    continue;
                };
                let areas = dormer.areas();
                if attic.ceiling_top.is_none() {
                    displaced.push((space, areas.taken));
                }
                let Some((room, border, _)) = self.between(space, Space::Outside) else {
                    continue;
                };
                let mut add = |part: Part, gross: f64, net: f64, normal: Option<DVec3>| {
                    standing.push(Piece {
                        part,
                        border,
                        cold_side: ColdSide::Other,
                        room,
                        gross,
                        net,
                        normal,
                        is_from_behind: false,
                    });
                };
                let (number, id) = (plan.number, dormer.plan.id);
                let side = |part| Part::Dormer(number, id, part);
                let horizontal = |way: DVec2| Some(way.extend(0.0));
                let mut window = dormer.window().map_or(0.0, |[w, h]| w * h);
                let (mut gross, mut half) = (areas.front + window, areas.cheeks / 2.0);
                if let Some(top) = attic.ceiling_top {
                    let heated = (top - shape.foot.z).max(0.0);
                    let height = dormer.plan.height;
                    let width = dormer.plan.width;
                    let tip = shape.slope.tan() * shape.depth;
                    // Below the front edge each cheek is a triangle against
                    // the main roof. Above it subtract the similar cold tip.
                    if heated <= height {
                        half = heated * heated / (2.0 * shape.slope.tan());
                        gross = width * heated;
                    } else if heated < tip {
                        half -= (tip - heated).powi(2) * shape.depth * height
                            / (2.0 * tip * (tip - height));
                    }
                    if heated > height && dormer.plan.kind == frato_roof::DormerKind::Gable {
                        let rise = width / 2.0 * dormer.plan.pitch.tan();
                        let cold = (height + rise - heated).max(0.0);
                        gross -= width * cold.powi(2) / (2.0 * rise);
                    }
                    window = dormer
                        .window_place()
                        .map_or(0.0, |([sill, ..], [w, h])| w * (top - sill.z).clamp(0.0, h));
                }
                let front = horizontal(-shape.uphill);
                if gross > 0.0 {
                    add(side(DormerPart::Front), gross, gross - window, front);
                    for way in [-shape.right, shape.right] {
                        add(side(DormerPart::Cheeks), half, half, horizontal(way));
                    }
                }
                let aside = shape.right * dormer.plan.width / 2.0;
                let place = dormer.plan.place;
                let back = shape.uphill * shape.top.max(shape.depth);
                let within = area_of(&[
                    place - aside,
                    place + aside,
                    place + aside + back,
                    place - aside + back,
                ]);
                for corners in dormer.outlines() {
                    let Some(own) = Cover::under(&corners, depth(shape.rafter.height)) else {
                        continue;
                    };
                    let rise = own.slope.length();
                    let mut patch = own.area.within(&within);
                    if let Some(top) = attic.ceiling_top {
                        displaced.push((space, patch.within(&plane.area).area() * steep));
                        let slope = patch.within(&own.lower_than(top));
                        level = level.without(&patch).with(&patch.without(&slope));
                        patch = slope;
                    }
                    let area = patch.area() * rise.hypot(1.0);
                    if area < 1.0 {
                        continue;
                    }
                    let uphill = own.slope.normalize_or_zero();
                    add(
                        side(DormerPart::Roof),
                        area,
                        area,
                        normal(uphill, rise.atan()),
                    );
                }
                if window > 0.0 {
                    add(Part::DormerWindow(number, id), window, window, front);
                }
            }
            let mut windows = Vec::new();
            for (space, area) in &spaces {
                let Some((room, border, _)) = self.between(*space, Space::Outside) else {
                    continue;
                };
                if known < 1.0 {
                    continue;
                }
                let dormers: f64 = displaced
                    .iter()
                    .filter(|(own, _)| own == space)
                    .map(|(_, a)| a)
                    .sum();
                let gross = (area.area() / known * whole - dormers).max(0.0);
                if gross < 1.0 {
                    continue;
                }
                // Only gross area includes a share of the walls. Each hole
                // belongs to the space directly beneath its clipped footprint.
                let mut holes = area.within(&shafts).area() * steep;
                for (owner, id, hole) in &lights {
                    if !std::ptr::eq(*owner, surface) {
                        continue;
                    }
                    let cut = area.within(hole).area() * steep;
                    if cut < 1.0 {
                        continue;
                    }
                    holes += cut;
                    windows.push(Piece {
                        part: Part::RoofWindow(plan.number, *id),
                        border,
                        cold_side: ColdSide::Other,
                        room,
                        gross: cut,
                        net: cut,
                        normal: normal(surface.uphill, surface.pitch),
                        is_from_behind: false,
                    });
                }
                out.push(Piece {
                    part,
                    border,
                    cold_side: ColdSide::Other,
                    room,
                    gross,
                    net: (gross - holes).max(0.0),
                    normal: normal(surface.uphill, surface.pitch),
                    is_from_behind: false,
                });
            }
            out.extend(windows);
            out.extend(standing);
        }
        if let Some(top) = attic.ceiling_top {
            let plane = Cover {
                area: level,
                at: DVec3::Z * top,
                slope: DVec2::ZERO,
            };
            let spaces = self.under(&plane, true, &Areas::default(), &[]);
            let known: f64 = spaces.iter().map(|(_, own)| own.area()).sum();
            if known >= 1.0 {
                for (space, area) in spaces {
                    let Some((room, border, _)) = self.between(space, Space::Hollow) else {
                        continue;
                    };
                    let gross = plane.area.area() * area.area() / known;
                    out.push(Piece {
                        part: Part::Ceiling(plan.number),
                        border,
                        cold_side: ColdSide::Loft,
                        room,
                        gross,
                        net: (gross - area.within(&shafts).area()).max(0.0),
                        normal: Some(DVec3::Z),
                        is_from_behind: false,
                    });
                }
            }
        }
        out
    }

    /// A body with typed values, by its largest flat face.
    fn body(&self, id: ElementId, element: &Element) -> Option<Piece> {
        let Kind::Body(body) = &element.kind else {
            return None;
        };
        let (normal, area) = flat_faces(&body.brep).into_iter().next()?;
        let normal = element.frame.vector_to_world(normal).normalize_or_zero();
        let corners = body.brep.vertices.iter();
        let corners: Vec<DVec3> = corners
            .map(|corner| element.frame.point_to_world(*corner))
            .collect();
        let middle = corners.iter().sum::<DVec3>() / corners.len().max(1) as f64;
        let along = corners.iter().map(|corner| (*corner - middle).dot(normal));
        let (low, high) = along.fold((0.0_f64, 0.0_f64), |(low, high), own| {
            (low.min(own), high.max(own))
        });
        let place = |away: f64| {
            let at = middle + normal * away;
            let space = self.space_at(at.truncate(), at.z);
            let is_below = (normal * away).z < -away.abs() / 2.0;
            let is_on_ground = is_below && at.z <= self.lowest + ON_GROUND;
            if is_on_ground && space == Space::Outside {
                Space::Ground
            } else {
                space
            }
        };
        let one = place(low - BESIDE_BODY);
        let other = place(high + BESIDE_BODY);
        let (room, border, is_from_behind) = self.between(one, other)?;
        let normal = if is_from_behind { -normal } else { normal };
        Some(Piece {
            part: Part::Body(id),
            border,
            cold_side: if border == Border::Unheated {
                self.cold_side(room, if is_from_behind { one } else { other })
            } else {
                ColdSide::Other
            },
            room,
            gross: area,
            net: area,
            normal: (border != Border::Heated).then_some(normal),
            is_from_behind,
        })
    }
}

impl House<'_> {
    /// Check only the interface to cold space. An open gallery shares the
    /// heated air below; the head of a wall is not a gap between the decks.
    fn uncovered(
        &self,
        at: usize,
        room: &Room,
        own: &Measured,
        measured: &[Measured],
        out: &mut Vec<Uncovered>,
    ) {
        let decks = self.floors.iter().filter(|(floor, _)| {
            floor_in_room(
                floor.lowest(Surface::Ceiling),
                floor.lowest(Surface::Top),
                room.foot,
            )
        });
        let mut below = decks.fold(own.floor.clone(), |left, (_, area)| left.without(area));
        let mut above = own.volume.uncovered.clone();
        let mut others: Vec<_> = self
            .rooms
            .rooms
            .iter()
            .zip(measured)
            .zip(self.is_heated)
            .filter(|((other, _), _)| (other.foot - room.foot).abs() > OVERHEAD)
            .collect();
        // Only the nearest room on each side decides, also where an upper
        // lid covers both rooms and the volume alone would look complete.
        others.sort_by(|((a, _), _), ((b, _), _)| {
            (a.foot - room.foot)
                .abs()
                .total_cmp(&(b.foot - room.foot).abs())
        });
        if !below.is_empty() {
            below = below.without(&self.walls_at(room.foot));
        }
        let mut down = below.clone();
        let mut up = room.outline.clone();
        for ((other, opposite), heated) in others {
            if other.foot < room.foot {
                if down.is_empty() {
                    continue;
                }
                if *heated {
                    below = below.without(&down.within(&opposite.volume.air_above(own.bottom)));
                }
                down = down.without(&other.outline);
            } else {
                let shared = up.within(&other.outline);
                if *heated {
                    above = above.without(&shared);
                } else if !shared.is_empty() {
                    above = above.with(&shared.within(&own.volume.air_above(opposite.bottom)));
                }
                up = up.without(&other.outline);
            }
        }
        for (above, area) in [(false, below), (true, above)] {
            if !area.is_empty() {
                out.push(Uncovered {
                    room: at,
                    above,
                    area,
                    opening: false,
                    overlap: None,
                });
            }
        }
    }
}

impl House<'_> {
    /// A cellar under the house says nothing about a garage beside it. Look down
    /// from the cold room's own floor, through its deck but not the next storey.
    fn is_cold_loft(&self, room: &Room) -> bool {
        if self.attics.is_empty() {
            return false;
        }
        let plane = Cover {
            at: DVec2::ZERO.extend(room.foot),
            slope: DVec2::ZERO,
            area: room.outline.clone(),
        };
        let mut warm = 0.0;
        for (space, mut area) in self.under(&plane, false, &room.outline, &[]) {
            let Some(below) = self.heated(space).and_then(|at| self.rooms.rooms.get(at)) else {
                continue;
            };
            // A lower roof can close the room below before it reaches this deck.
            for roof in self.attics.iter().flat_map(|attic| &attic.covers) {
                let between = roof
                    .lower_than(room.foot - SAME)
                    .without(&roof.lower_than(below.foot + OVERHEAD));
                area = area.without(&between);
            }
            warm += area.area();
        }
        // Keep a tie a tie after rounding the rotated plan to the area grid.
        let total = room.outline.area();
        let majority = total / 2.0 + AREA_EPSILON;
        if warm <= majority {
            return false;
        }
        let mut left = room.outline.clone();
        for attic in &self.attics {
            for roof in &attic.covers {
                let mut part = left
                    .within(&attic.house)
                    .within(&roof.area)
                    .without(&roof.lower_than(room.foot));
                if part.is_empty() {
                    continue;
                }
                // A higher room screens the roof even if its floor is missing.
                let decks = self
                    .floors
                    .iter()
                    .map(|(floor, area)| (floor.lowest(Surface::Ceiling), area));
                let upper = self
                    .rooms
                    .rooms
                    .iter()
                    .map(|other| (other.foot, &other.outline));
                for (height, outline) in decks.chain(upper) {
                    if height > room.foot + OVERHEAD {
                        part = part.without(&outline.without(&roof.lower_than(height + SAME)));
                    }
                }
                left = left.without(&part);
            }
        }
        // What is left is the part without a roof directly above.
        total - left.area() > majority
    }
}

fn lofts_in(rooms: &Rooms, covers: &[Cover], attics: &[Attic]) -> BTreeSet<usize> {
    let is_attic = |own: &&Room| {
        let middle = own.middle();
        let lid = Cover::over(covers, middle, own.foot);
        let roofs = attics.iter().filter(|own| own.house.contains(middle));
        let mut roofs = roofs.filter_map(|roof| Cover::over(&roof.covers, middle, own.foot));
        own.storey > 0 && lid.is_some_and(|lid| roofs.any(|roof| roof < lid + SAME))
    };
    let own = rooms.rooms.iter().filter(is_attic);
    own.map(|room| room.number).collect()
}
