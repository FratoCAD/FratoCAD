//! Rooms that end at a roof. Under a roof that comes down to the floor no wall stands along the eaves: there the room
//! goes to where the underside of the roof meets the floor, or to the wall plate that lies on it. Specification:
//! `docs/specs/rooms.md`, section 1.

use frato_geom::{Areas, DVec2};
use frato_roof::{Abutment, Roof};

use crate::floor_plan::{FloorPlan, Surface};
use crate::floors::EVEN;
use crate::ground_plan::AT_FLOOR;
use crate::recipe::Plans;
use crate::roof_plan::RoofPlan;
use crate::roofs::roofs_of;
use crate::rooms::{
    Cover, Footprint, NO_PASSAGE, OVERHEAD, SMALLEST, THREAD, all_of, area_of, is_room,
};

/// How far beside the outline the edge of a roof without a wall plate goes on, so that it closes something, in mm.
const EDGE: f64 = 100.0;
/// The plates of a side roof go on so far to the walls or the plate of the main roof, over the cladding, in mm.
const TO_MAIN: f64 = 500.0;
/// So far they go into the outline of the main roof, in mm.
const INTO: f64 = 0.5;
/// A wall of which less lies within the outline of a roof only touches it, in mm.
const UNDER: f64 = 500.0;
/// So far beside a wall it is looked at what lies there, in mm.
const BESIDE: f64 = 10.0;
/// What is no wider than a wall on the average is no part of an attic of its own, with or without a floor, in mm.
const STRIP: f64 = 500.0;
/// Two walls whose directions towards what lies between them have a smaller product than this face each other.
const FACING: f64 = -0.9;

/// How a wall stands under a roof.
enum Under {
    Not,
    Own,
    /// It belongs to the house next door; this is the direction from there to under the roof.
    NextDoor(DVec2),
}

/// What closes in a house under a roof.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Between {
    Nothing,
    /// At least one wall of its own.
    OwnWalls,
    /// Two walls of the houses next door that face each other. The flag says that they reach down to its floor.
    Neighbours(bool),
}

/// A roof from below.
#[derive(Default)]
pub(crate) struct Attic {
    /// The storey that somebody gave the roof.
    storey: String,
    /// Its surfaces with those of its dormers.
    pub covers: Vec<Cover>,
    /// Top of the insulation, for the gable bands and the thermal envelope.
    pub ceiling_top: Option<f64>,
    /// The front and the cheeks of its dormers, under the surface they stand in: where that is under the floor, they
    /// go down to it.
    pub dormers: Vec<Cover>,
    /// What closes it along the eaves, with the height up to which it is open.
    edges: Vec<(Areas, f64)>,
    /// Within its outline, and not in that of a main roof it ends at.
    pub house: Areas,
}

/// What closes the attic of a storey besides its walls.
pub(crate) struct Closing<'a> {
    /// Where the roofs lie under the floor, their plates on it, and what goes on from the ends of walls to there.
    pub edge: Areas,
    covers: Vec<&'a Cover>,
    /// The floors on this height; none if none is drawn there.
    floors: Option<Areas>,
    /// Within the outlines of those roofs under which walls of the storey stand, or that cover a house of its own between
    /// those of the neighbours.
    walled: Areas,
    foot: f64,
}

/// Every corner of an outline with the next one, and the ones before and after both.
fn sides(corners: &[DVec2]) -> impl Iterator<Item = [DVec2; 4]> + '_ {
    let count = corners.len();
    let at = move |index: usize| {
        corners
            .get(index % count.max(1))
            .copied()
            .unwrap_or_default()
    };
    (0..count).map(move |index| [count - 1, 0, 1, 2].map(|step| at(index + step)))
}

/// An outline that runs anticlockwise, with every side so much further in.
fn shrunk(corners: &[DVec2], by: f64) -> Vec<DVec2> {
    let moved = sides(corners).map(|[before, at, next, _]| {
        let [a, b] = [at - before, next - at].map(|way| way.normalize_or_zero().perp());
        at + (a + b) * (by / (1.0 + a.dot(b)).max(0.1))
    });
    moved.collect()
}

/// Use the actual meeting lines of the inner planes at unequal hips.
pub(crate) fn inner_covers(
    roof: &Roof,
    depth: f64,
    mitre: bool,
) -> impl Iterator<Item = (&frato_roof::Surface, Cover)> {
    let rings = if mitre && depth > 0.0 {
        roof.room_outlines(depth).ok()
    } else {
        None
    };
    roof.surfaces
        .iter()
        .enumerate()
        .filter_map(move |(i, surface)| {
            let mut cover = Cover::under(&surface.polygon, depth)?;
            if let Some(ring) = rings.as_ref().and_then(|rings| rings.get(i)) {
                cover.area = area_of(ring);
            }
            Some((surface, cover))
        })
}

impl Attic {
    pub fn all(plans: &Plans) -> Vec<Self> {
        roofs_of(plans).map(|plan| Self::of(plan, plans)).collect()
    }

    /// Nothing of a roof that cannot be worked out.
    pub fn of(plan: &RoofPlan, plans: &Plans) -> Self {
        let Some(roof) = plan.over_rooms() else {
            return Self::default();
        };
        let before = plan.over_side_houses();
        let below: f64 = plan.layers.below.iter().map(|layer| layer.thickness).sum();
        let between: f64 = plan
            .layers
            .between
            .iter()
            .map(|layer| layer.thickness)
            .sum();
        let deep = |rafter: f64| {
            if plan.timbers {
                rafter + below
            } else if plan.layers.ceiling.is_some() {
                between + below
            } else {
                below
            }
        };
        let deep_here = deep(plan.rules.rafter.height);
        let surfaces = inner_covers(&roof, deep_here, plan.layers.ceiling.is_some());
        let mut covers: Vec<Cover> = surfaces
            .map(|(surface, mut cover)| {
                let gone = before
                    .iter()
                    .filter(|(side, _)| surface.band == 0 && surface.sides.contains(side));
                for (_, house) in gone {
                    cover.area = cover.area.without(house);
                }
                cover
            })
            .collect();
        let mut dormers = Vec::new();
        for dormer in plan.placed(&roof) {
            let shape = &dormer.shape;
            let place = dormer.plan.place;
            let within = |half: f64, front: f64| {
                let (half, back) = (shape.right * half, shape.uphill * shape.opening);
                let front = shape.uphill * front;
                area_of(&[
                    place + front - half,
                    place + front + half,
                    place + half + back,
                    place - half + back,
                ])
            };
            let half = dormer.plan.width / 2.0;
            let hole = within(half, 0.0);
            let values = dormer.plan.in_roof(&plan.layers);
            let thick = values.studs + values.lining;
            let walls = hole.without(&within((half - thick).max(0.0), thick));
            let deep = deep(shape.rafter.height);
            let mut over = Areas::default();
            let mut raised = Vec::new();
            for corners in dormer.outlines() {
                let Some(cover) = Cover::under(&corners, deep) else {
                    continue;
                };
                let area = cover.area.within(&hole);
                over = over.with(&area);
                raised.push(Cover { area, ..cover });
            }
            for cover in &mut covers {
                let area = cover.area.within(&walls);
                if !area.is_empty() {
                    dormers.push(Cover {
                        area,
                        ..cover.clone()
                    });
                }
                cover.area = cover.area.without(&over);
            }
            covers.extend(raised);
        }
        let main = roofs_of(plans).filter(|other| {
            let mut joins = plan.joins.iter();
            joins.any(|join| join.end.is_some() && join.roof == other.number)
        });
        let main: Vec<&[DVec2]> = main.map(|roof| roof.corners.as_slice()).collect();
        let houses = Areas::of(main.iter().copied());
        let ceiling_top = plan.ceiling_z().map(|z| {
            // Replace the part above the bend only after dormer substitution.
            for pieces in [&mut covers, &mut dormers] {
                let mut level = Areas::default();
                for piece in pieces.iter_mut() {
                    let slope = piece.lower_than(z);
                    level = level.with(&piece.area.without(&slope));
                    piece.area = slope;
                }
                pieces.retain(|piece| !piece.area.is_empty());
                // The wing runs up to the valley, but its level lining
                // stops at the main house, which has its own ceiling.
                let level = level.without(&houses);
                if !level.is_empty() {
                    pieces.push(Cover {
                        area: level,
                        at: DVec2::ZERO.extend(z),
                        slope: DVec2::ZERO,
                    });
                }
            }
            z + below + between
        });
        // Its plates go a little into the outline of the main roof: ending right at it they would leave a slit before the plate
        // there, through which the room is open.
        let within = main.iter().map(|corners| shrunk(corners, INTO));
        let within: Vec<Vec<DVec2>> = within.collect();
        let within = Areas::of(within.iter().map(Vec::as_slice));
        let edges = plan.edges(deep_here).into_iter();
        let edges = edges.map(|(area, height)| (area.without(&within), height));
        Self {
            storey: plan.storey.clone(),
            covers,
            ceiling_top,
            dormers,
            edges: edges.collect(),
            house: area_of(&plan.corners).without(&houses),
        }
    }

    /// How a wall stands under it, which it does if the middle of its thickness lies within the outline. One of the house
    /// next door has a room of `rooms` on its other side that is not under this roof.
    fn over(&self, print: &Footprint, rooms: &Areas) -> Under {
        let thick = print.thickness;
        let strip = |away: f64| {
            let [near, far] = [-THREAD, THREAD].map(|by| print.inward * (away + by));
            area_of(&[
                print.start + near,
                print.end + near,
                print.end + far,
                print.start + far,
            ])
        };
        let under = strip(thick / 2.0).within(&self.house);
        if under.area() < UNDER * 2.0 * THREAD {
            return Under::Not;
        }
        let mut sides = [(-BESIDE, 1.0), (thick + BESIDE, -1.0)].into_iter();
        let next_door = sides.find(|(away, _)| {
            let strip = strip(*away);
            let beyond = strip.within(rooms).without(&self.house);
            beyond.area() > strip.area() / 2.0
        });
        next_door.map_or(Under::Own, |(_, back)| Under::NextDoor(print.inward * back))
    }

    /// What closes in the house under it over a floor on `foot`.
    fn between(&self, prints: &[&Footprint], rooms: &Areas, foot: f64) -> Between {
        let mut next_door: Vec<(DVec2, bool)> = Vec::new();
        for print in prints {
            match self.over(print, rooms) {
                Under::Own => return Between::OwnWalls,
                Under::NextDoor(toward) => {
                    next_door.push((toward, print.base <= foot + AT_FLOOR));
                }
                Under::Not => {}
            }
        }
        let is_between = |walls: &[(DVec2, bool)]| {
            let mut all = walls.iter();
            all.any(|(a, _)| walls.iter().any(|(b, _)| a.dot(*b) < FACING))
        };
        if !is_between(&next_door) {
            return Between::Nothing;
        }
        next_door.retain(|(_, is_down)| *is_down);
        Between::Neighbours(is_between(&next_door))
    }

    /// Where it closes the space over a floor, if it is higher over that than `least` somewhere.
    fn edge(&self, floor: f64, least: f64) -> Areas {
        let is_attic = self.covers.iter().any(|cover| {
            let highest = cover.highest_over(&self.house);
            highest > floor + least
        });
        if !is_attic {
            return Areas::default();
        }
        let surfaces = self.covers.iter().chain(&self.dormers);
        let under = surfaces.map(|cover| cover.lower_than(floor).within(&self.house));
        let near = self.edges.iter();
        let near = near.filter(|(_, height)| *height <= floor + OVERHEAD);
        let near = near.map(|(area, _)| area.clone());
        under
            .chain(near)
            .fold(Areas::default(), |all, area| all.with(&area))
    }
}

impl RoofPlan {
    /// The surfaces that are over rooms. Under a side roof the main roof goes on; a side roof itself ends where it meets
    /// the main one. Before the wall of the main roof there is none to end at: there it covers its own house.
    pub(crate) fn over_rooms(&self) -> Option<Roof> {
        let whole = self.whole().ok()?;
        let ends = self.abutments().into_iter().map(|end| Abutment {
            overhang: 0.0,
            ..end
        });
        whole.ending_at(&ends.collect::<Vec<_>>()).ok()
    }

    /// The houses of side roofs that stand before its walls, each with the side of this roof. Its rafters end there at the outer
    /// face of the wall line, so its overhang is not over them.
    fn over_side_houses(&self) -> Vec<(usize, Areas)> {
        let covered = self.covered.iter();
        let houses = covered.filter_map(|covered| {
            let side = covered.cover.side;
            let [a, b] = covered.cover.house?;
            let [_, from, to, _] = sides(&self.corners).nth(side)?;
            let far = self.sides.get(side)?.overhang.max(0.0) + EDGE;
            let out = (from - to).normalize_or_zero().perp() * far;
            Some((side, area_of(&[a, b, b + out, a + out])))
        });
        houses.collect()
    }

    /// The strips under its eaves that its wall plates lie on, with the height of their undersides. Without plates it is
    /// the edge of the outline, with that of the underside of the roof `deep` below its surface.
    fn edges(&self, deep: f64) -> Vec<(Areas, f64)> {
        let plate = self.rules.plate.filter(|_| self.timbers);
        let is_joined = |index: usize| {
            let side = self.sides.get(index % self.sides.len().max(1));
            side.is_some_and(|side| {
                let mut joins = self.joins.iter();
                joins.any(|join| join.end.is_some() && join.side == side.id)
            })
        };
        let count = self.sides.len();
        let mut edges = Vec::new();
        for ((index, side), [before, a, b, after]) in
            self.sides.iter().enumerate().zip(sides(&self.corners))
        {
            if side.gable || is_joined(index) {
                continue;
            }
            let along = (b - a).normalize_or_zero();
            let (near, far, height) = match plate {
                Some(plate) => (0.0, plate.width, self.plate_top(side) - plate.height),
                None => (-EDGE, 0.0, self.rafter_top(side) - deep / side.pitch.cos()),
            };
            // At an inner corner the plates lap over each other.
            let further = |neighbour: usize, turn: f64| {
                if is_joined(neighbour) {
                    TO_MAIN
                } else if turn < 0.0 {
                    far - near
                } else {
                    0.0
                }
            };
            let from = a - along * further(index + count - 1, (a - before).perp_dot(b - a));
            let to = b + along * further(index + 1, (b - a).perp_dot(after - b));
            let (near, far) = (along.perp() * near, along.perp() * far);
            let strip = area_of(&[from + near, to + near, to + far, from + far]);
            edges.push((strip, height));
        }
        edges
    }
}

/// What the roofs close over the floor of a storey, which lies on `foot`; nothing if none of them comes down to it.
/// `rooms` is what its walls close in without them. `below` are the rooms and floors of the storey directly below, none if this
/// is the lowest one. Between two houses with nothing below there is open air under a roof, and no attic. Roofs that are nowhere
/// higher than `least` over the floor close nothing.
pub(crate) fn under_roofs<'a>(
    attics: &'a [Attic],
    floors: &[&FloorPlan],
    prints: &[&Footprint],
    rooms: &Areas,
    foot: f64,
    below: impl Fn() -> Option<Areas>,
    least: f64,
) -> Option<Closing<'a>> {
    let mut edge = Areas::default();
    for attic in attics {
        edge = edge.with(&attic.edge(foot, least));
    }
    if edge.is_empty() {
        return None;
    }
    // A wall that ends shortly before the eaves was meant to go there: nobody passes under the rafters.
    let mut threads = Vec::new();
    for [a, b, c, d] in prints.iter().flat_map(|print| &print.layers) {
        for (from, to, beside) in [(a, b, c), (d, c, b), (b, a, d), (c, d, a)] {
            let on = (*to - *from).normalize_or_zero();
            let aside = (*beside - *to).normalize_or_zero() * THREAD;
            let (start, end) = (*to - on * THREAD, *to + on * NO_PASSAGE);
            let thread = [start, end, end + aside, start + aside];
            if !edge.contains(*to) && !area_of(&thread).within(&edge).is_empty() {
                threads.push(thread);
            }
        }
    }
    let level = floors
        .iter()
        .filter(|floor| (floor.lowest(Surface::Top) - foot).abs() < AT_FLOOR);
    let level: Vec<&[DVec2]> = level.map(|floor| floor.corners.as_slice()).collect();
    let mut walled = Areas::default();
    let mut under: Option<Option<Areas>> = None;
    for attic in attics.iter().filter(|_| level.is_empty()) {
        let own = match attic.between(prints, rooms, foot) {
            Between::Nothing => continue,
            Between::OwnWalls => attic.house.clone(),
            Between::Neighbours(is_down) => match under.get_or_insert_with(&below) {
                Some(below) => attic.house.within(below),
                None if is_down => attic.house.clone(),
                None => continue,
            },
        };
        walled = walled.with(&own);
    }
    Some(Closing {
        edge: edge.with(&all_of(&threads)),
        covers: attics.iter().flat_map(|attic| &attic.covers).collect(),
        walled,
        floors: (!level.is_empty()).then(|| Areas::of(level)),
        foot,
    })
}

impl Closing<'_> {
    /// How high the space over an area is at the most; none if it does not lie under roofs all over.
    pub fn height_over(&self, area: &Areas) -> Option<f64> {
        let covers = || self.covers.iter();
        let open = covers().fold(area.clone(), |open, cover| open.without(&cover.area));
        let highest = covers().map(|cover| cover.highest_over(area));
        let highest = highest.fold(f64::MIN, f64::max);
        (open.area() < SMALLEST && highest > f64::MIN).then_some(highest - self.foot)
    }

    /// Whether an area belongs to the storey: at least half of it lies on a floor or, if none is drawn on this height,
    /// under roofs that have walls of the storey under them or cover a house between two others.
    pub fn is_of_storey(&self, area: &Areas) -> bool {
        let own = self.floors.as_ref().unwrap_or(&self.walled);
        area.within(own).area() >= area.area() / 2.0
    }

    /// What of an area has a floor, piece by piece: where no wall stands an attic ends with its floor. Strips without one stay in
    /// it, as over a wall between two floors. All of it if none is drawn on this height.
    pub fn on_floor(&self, area: Areas) -> Vec<Areas> {
        let is_wide = |piece: &Areas| 2.0 * piece.area() > STRIP * piece.girth();
        let bare = self.floors.as_ref().map(|floors| area.without(floors));
        let bare = bare.map(|bare| bare.pieces().filter(is_wide).collect::<Vec<_>>());
        let bare = bare.unwrap_or_default();
        if bare.is_empty() {
            return vec![area];
        }
        let floor = bare.iter().fold(area, |left, piece| left.without(piece));
        let pieces = floor.pieces();
        pieces.filter(|own| is_room(own) && is_wide(own)).collect()
    }

    pub fn has_floors(&self) -> bool {
        self.floors.is_some()
    }
}

/// A space over a floor that a roof alone closes in: no wall of a storey is needed under a hipped roof.
pub(crate) struct Hollow {
    pub outline: Areas,
    /// The height of the floor.
    pub foot: f64,
    /// How high it is at the most.
    pub height: f64,
    /// The storey of the roof over it; empty if nobody gave it one.
    pub storey: String,
}

/// What roofs close in over each floor without any wall, if it is higher than `least` somewhere. `standing` are all walls: where one goes up
/// through the floor or stands on it, it takes its place.
pub(crate) fn hollows(
    attics: &[Attic],
    floors: &[&FloorPlan],
    standing: &[&Footprint],
    least: f64,
) -> Vec<Hollow> {
    let mut feet: Vec<f64> = floors
        .iter()
        .map(|floor| floor.lowest(Surface::Top))
        .collect();
    feet.sort_by(f64::total_cmp);
    feet.dedup_by(|next, foot| *next - *foot <= EVEN);
    let mut found = Vec::new();
    for foot in feet {
        let none = Areas::default();
        let Some(closing) = under_roofs(attics, floors, &[], &none, foot, || None, least) else {
            continue;
        };
        let here = standing.iter().filter(|print| {
            let (base, high) = (print.base, print.height);
            base < foot + AT_FLOOR && base + high > foot + EVEN
        });
        let corners: Vec<[DVec2; 4]> = here.flat_map(|print| print.layers.clone()).collect();
        let inside = closing.edge.closed_in().without(&all_of(&corners));
        let outlines = inside.pieces().filter(is_room);
        for outline in outlines.flat_map(|outline| closing.on_floor(outline)) {
            let height = closing.height_over(&outline).filter(|own| *own > least);
            if let Some(height) = height.filter(|_| closing.is_of_storey(&outline)) {
                let mut over = attics.iter();
                let over = over.find(|attic| {
                    let mut covers = attic.covers.iter();
                    covers.any(|cover| cover.highest_over(&outline) > foot + least)
                });
                found.push(Hollow {
                    outline,
                    foot,
                    height,
                    storey: over.map_or(String::new(), |attic| attic.storey.clone()),
                });
            }
        }
    }
    found
}
