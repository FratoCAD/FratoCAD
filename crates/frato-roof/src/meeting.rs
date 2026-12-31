//! Two roofs that meet: a side roof runs on until its surfaces reach a surface of the main roof, whose
//! rafters run through under it. Specification: `docs/specs/roof.md`, section 7.

use std::collections::HashMap;

use frato_geom::{DVec2, DVec3, Plane};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{IntOverlayOptions, Overlay};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::IntShape;
use serde::{Deserialize, Serialize};

use crate::error::{Measure, Result, RoofError};
use crate::front::MERGE;
use crate::openings::Hole;
use crate::plan::{RoofPlan, Side};
use crate::roof::{Line, LineKind, Roof, Surface, inside, solve};
use crate::spread::SAME;
use crate::stick::{Outline, clip, polygon_area};

/// A side roof may end at this many others.
pub const MAX_ABUTMENTS: usize = 8;
/// The thickest valley board, and the widest.
const MAX_BOARD: (f64, f64) = (300.0, 2_000.0);
/// Two roofs meet only if the one runs towards the other, at most this far from straight up its slope
/// (cosine of 70 degrees).
const TOWARDS: f64 = 0.34;
/// Both sides of a wing run the same way if they are not further apart than this (sine).
const STRAIGHT: f64 = 1.0e-3;
/// A side roof may stand over the end of the wall it meets by its cladding.
pub(crate) const CLADDING: f64 = 100.0;
/// If the eaves of a side roof lie this far above those of the main roof, that runs on under them.
const AIR: f64 = 300.0;
/// A side roof drawn too far into the main roof ends further back; this much of its sides has to be left.
const LEAST_LENGTH: f64 = 500.0;
/// Smaller pieces of a surface are dust, in square millimetres, and shorter lines, in millimetres.
const DUST: f64 = 100.0;
const SHORT: f64 = 1.0;
/// Steps per millimetre while outlines are cut, and how far they may reach.
const STEPS: f64 = 1.0e6;
const REACH: f64 = 1.0e7;
/// More corners than this no surface has.
const MAX_CORNERS: usize = 1_000;

/// Boards flat on the rafters of the main roof, along the valleys: the jack rafters of the side roof stand
/// on them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ValleyBoard {
    /// 0 for none: the jack rafters stand on the rafters themselves.
    pub thickness: f64,
    /// Without it as wide as the cuts that stand on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
}

impl Default for ValleyBoard {
    fn default() -> Self {
        Self {
            thickness: 40.0,
            width: None,
        }
    }
}

/// How a side roof ends at a surface of the main roof.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Abutment {
    /// The side of the side roof that is open towards the main roof.
    pub side: usize,
    /// How far the side roof runs on beyond that side, along the sides next to it.
    pub reach: f64,
    /// A point of the main surface over the outer face of its wall. The main surface is that of the upper
    /// edge of its rafters.
    pub foot: DVec3,
    /// The level direction straight up the main surface.
    pub uphill: DVec2,
    pub pitch: f64,
    /// Of the main surface over its wall.
    pub overhang: f64,
    /// The main surface seen from above.
    pub outline: Vec<DVec2>,
    pub board: ValleyBoard,
    /// There is no wall below: the side roof is that of a dormer, and `foot` lies over the header behind its
    /// opening.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_opening: bool,
    /// What lies on the outer face of the wall below, if that goes up past the plates of the side roof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cladding: Option<Cladding>,
}

/// The layers before the framing of a wall that a side roof ends at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Cladding {
    pub thickness: f64,
    /// The height up to which they reach.
    pub top: f64,
}

/// A plane that is not upright, such as that of a surface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Slant {
    /// A point of it.
    pub at: DVec3,
    /// The level direction straight up it.
    pub uphill: DVec2,
    pub pitch: f64,
}

/// A surface over another roof.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Over {
    pub surface: Slant,
    /// Where it lies above that roof, seen from above.
    pub outline: Vec<Vec<DVec2>>,
}

/// What a side roof takes from the main roof.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cover {
    /// The side of the main roof whose surface it is.
    pub side: usize,
    /// Between these points of the wall the side roof has its house in front of it: the rafters of the
    /// main roof end there at the wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub house: Option<[DVec2; 2]>,
    /// What lies under the side roof, seen from above.
    pub region: Vec<Vec<DVec2>>,
    /// The surfaces of the side roof over it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub over: Vec<Over>,
    /// The house of the side roof with what is on its walls, seen from above: no layer of the main roof
    /// comes there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<Vec<DVec2>>,
    /// How high the rafters of the side roof are: under its eaves the layers of the main roof end where they
    /// would reach those.
    #[serde(default)]
    pub rafters: f64,
}

/// Where two roofs meet: for the side roof and for the main roof.
#[derive(Debug, Clone, PartialEq)]
pub struct Meeting {
    pub abutment: Abutment,
    pub cover: Cover,
}

/// How much one plane lies above another, by the place.
#[derive(Clone, Copy)]
struct Above {
    grows: DVec2,
    from: DVec2,
    /// At `from`.
    base: f64,
}

impl Above {
    fn of(upper: &Slant, lower: &Slant) -> Self {
        let from = lower.at.truncate();
        Self {
            grows: upper.uphill * upper.pitch.tan() - lower.uphill * lower.pitch.tan(),
            from,
            base: upper.height_at(from) - lower.at.z,
        }
    }

    fn at(&self, place: DVec2) -> f64 {
        self.base + self.grows.dot(place - self.from)
    }

    /// The line on which both are level with each other: a point of it, and its direction.
    fn line(&self) -> Option<(DVec2, DVec2)> {
        let steep = self.grows.length_squared();
        (steep > 1e-12).then(|| {
            let point = self.from - self.grows * (self.base / steep);
            (point, self.grows.perp() / steep.sqrt())
        })
    }
}

impl Slant {
    pub(crate) fn of(surface: &Surface) -> Self {
        Self {
            at: surface.polygon.first().copied().unwrap_or_default(),
            uphill: surface.uphill,
            pitch: surface.pitch,
        }
    }

    pub(crate) fn height_at(&self, place: DVec2) -> f64 {
        self.at.z + (place - self.at.truncate()).dot(self.uphill) * self.pitch.tan()
    }

    /// Points upwards, square to it.
    pub(crate) fn normal(&self) -> DVec3 {
        (self.uphill * -self.pitch.sin()).extend(self.pitch.cos())
    }

    /// The values may come from a file.
    fn check(&self) -> Result<()> {
        let is_fine = self.at.is_finite()
            && (self.uphill.length() - 1.0).abs() < 1e-6
            && self.pitch > 0.0
            && self.pitch < std::f64::consts::FRAC_PI_2;
        is_fine.then_some(()).ok_or(RoofError::Unsolved)
    }
}

pub(crate) fn flat(polygon: &[DVec3]) -> Outline {
    polygon.iter().map(|corner| corner.truncate()).collect()
}

pub(crate) fn edges_of(outline: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> {
    let nexts = outline.iter().copied().cycle().skip(1);
    outline.iter().copied().zip(nexts)
}

/// The parts of a line inside an outline, as places along `dir`.
fn stretches(outline: &[DVec2], point: DVec2, dir: DVec2) -> Vec<(f64, f64)> {
    let mut places: Vec<f64> = edges_of(outline)
        .filter_map(|(a, b)| {
            let (left, right) = (dir.perp_dot(a - point), dir.perp_dot(b - point));
            let share = left / (left - right);
            ((left > 0.0) != (right > 0.0)).then(|| dir.dot(a + (b - a) * share - point))
        })
        .collect();
    places.sort_by(f64::total_cmp);
    let pair = |pair: &[f64]| match pair {
        [from, to] => Some((*from, *to)),
        _ => None,
    };
    places.chunks(2).filter_map(pair).collect()
}

/// The part of a stretch in which `at + t * grows` is not negative.
fn where_positive(range: (f64, f64), at: f64, grows: f64) -> Option<(f64, f64)> {
    let (from, to) = if grows.abs() < 1e-12 {
        if at < 0.0 {
            return None;
        }
        range
    } else if grows > 0.0 {
        (range.0.max(-at / grows), range.1)
    } else {
        (range.0, range.1.min(-at / grows))
    };
    (to > from).then_some((from, to))
}

/// A square around an outline, without what lies beyond some lines: each by a point and the direction in
/// which all goes.
fn square_around(outline: &[DVec2], beyond: &[(DVec2, DVec2)]) -> Outline {
    let bounds = (DVec2::MAX, DVec2::MIN);
    let (low, high) = outline
        .iter()
        .fold(bounds, |(low, high), p| (low.min(*p), high.max(*p)));
    let (low, high) = (low - DVec2::splat(1.0e3), high + DVec2::splat(1.0e3));
    let square = vec![
        low,
        DVec2::new(high.x, low.y),
        high,
        DVec2::new(low.x, high.y),
    ];
    let cut = |outline: Outline, (point, normal): &(DVec2, DVec2)| clip(&outline, *point, *normal);
    beyond.iter().fold(square, cut)
}

/// Cuts outlines with others, the largest piece first.
fn combine(first: &[Outline], second: &[Outline], rule: OverlayRule) -> Vec<Outline> {
    let Some(origin) = first.iter().flatten().next().copied() else {
        return Vec::new();
    };
    let limit = DVec2::splat(REACH);
    let point = |p: &DVec2| {
        let steps = ((*p - origin).clamp(-limit, limit) * STEPS).round();
        IntPoint::new(steps.x as i64, steps.y as i64)
    };
    // Two that run in opposite ways would undo each other where they overlap.
    let ring = |outline: &Outline| {
        if polygon_area(outline) < 0.0 {
            outline.iter().rev().map(point).collect()
        } else {
            outline.iter().map(point).collect()
        }
    };
    let shapes = |outlines: &[Outline]| -> Vec<IntShape<i64>> {
        let outlines = outlines.iter().filter(|outline| outline.len() > 2);
        outlines.map(|outline| vec![ring(outline)]).collect()
    };
    let mut overlay = Overlay::from_subj_and_clip_custom(
        &shapes(first),
        &shapes(second),
        IntOverlayOptions::ogc(),
        Default::default(),
    );
    let pieces = overlay.overlay(rule, FillRule::NonZero).into_iter();
    let mut out: Vec<Outline> = pieces
        .filter_map(|shape| {
            let ring = shape.into_iter().next()?.into_iter();
            let mut ring: Outline = ring
                .map(|p| origin + DVec2::new(p.x as f64, p.y as f64) / STEPS)
                .collect();
            if polygon_area(&ring) < 0.0 {
                ring.reverse();
            }
            (polygon_area(&ring) > DUST).then_some(ring)
        })
        .collect();
    out.sort_by(|a, b| polygon_area(b).total_cmp(&polygon_area(a)));
    out
}

/// What two sets of outlines have in common.
pub(crate) fn common(first: &[Outline], second: &[Outline]) -> Vec<Outline> {
    combine(first, second, OverlayRule::Intersect)
}

/// Whether two stretches cross, and do not just touch.
fn cross(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> bool {
    let parted = |(from, to): (DVec2, DVec2), (c, d): (DVec2, DVec2)| {
        let along = to - from;
        along.perp_dot(c - from) * along.perp_dot(d - from) < 0.0
    };
    parted(a, b) && parted(b, a)
}

/// Whether a surface reaches a place, or comes within a millimetre of it.
fn reaches(surface: &Surface, place: DVec2) -> bool {
    let near = |(a, b): (DVec2, DVec2)| {
        let along = b - a;
        let share = (place - a).dot(along) / along.length_squared().max(1e-9);
        place.distance(a + along * share.clamp(0.0, 1.0)) < 1.0
    };
    inside(&surface.polygon, place) || edges_of(&flat(&surface.polygon)).any(near)
}

impl RoofPlan {
    /// The roof with a plumb end without an overhang at this side.
    fn open_at(&self, side: usize) -> Result<Self> {
        let mut next = self.clone();
        let spec = next.outline.sides.get_mut(side);
        *spec.ok_or(RoofError::NoStraightEnd { side })? = Side::Gable { overhang: 0.0 };
        Ok(next)
    }

    /// Both corners of a side, and the direction in which the roof runs on beyond it.
    fn end_at(&self, side: usize) -> Result<([DVec2; 2], DVec2)> {
        let corners = &self.outline.corners;
        let count = corners.len();
        let at = |ahead: usize| corners.iter().cycle().nth(side + ahead).copied();
        let refused = RoofError::NoStraightEnd { side };
        if side >= count {
            return Err(refused);
        }
        let ends = (at(count - 1), at(0), at(1), at(2));
        let (Some(before), Some(from), Some(to), Some(after)) = ends else {
            return Err(refused);
        };
        let [left, right] = [from - before, to - after].map(DVec2::normalize_or_zero);
        let along = (left + right).normalize_or_zero();
        let across = (to - from).normalize_or_zero();
        if left.distance(right) > STRAIGHT || along.perp_dot(across).abs() < TOWARDS {
            return Err(refused);
        }
        Ok(([from, to], along))
    }

    /// The lengths of the sides next to one.
    fn end_sides(&self, side: usize) -> [f64; 2] {
        let count = corners_of(self);
        let at = |ahead: usize| self.outline.corners.get((side + ahead) % count);
        let length = |a: usize, b: usize| match (at(a), at(b)) {
            (Some(a), Some(b)) => a.distance(*b),
            _ => 0.0,
        };
        [length(count - 1, 0), length(1, 2)]
    }

    /// The side roof with its ends run on under the main roofs. Its timbers are laid for this one and end
    /// where those roofs are.
    pub fn running_on(&self, abutments: &[Abutment]) -> Result<Self> {
        let mut next = self.clone();
        for abutment in abutments {
            next = next.open_at(abutment.side)?;
            let (_, along) = self.end_at(abutment.side)?;
            let count = next.outline.corners.len().max(1);
            for index in [abutment.side, (abutment.side + 1) % count] {
                if let Some(corner) = next.outline.corners.get_mut(index) {
                    *corner += along * abutment.reach;
                }
            }
        }
        Ok(next)
    }
}

/// Works out where a side roof meets the main roof. `side` is the one of the side roof that runs on until it
/// reaches a surface of the main roof, whatever it is without that.
pub fn meet(main: &Roof, plan: &RoofPlan, side: usize, board: ValleyBoard) -> Result<Meeting> {
    board.check()?;
    let (corners, along) = plan.end_at(side)?;
    let open = solve(&plan.open_at(side)?)?;
    let [from, to] = corners;
    let across = (to - from).normalize_or_zero();
    let at_end = |corner: &&DVec3| across.perp_dot(corner.truncate() - from).abs() < SAME;
    let mut profile: Vec<DVec3> = Vec::new();
    for surface in &open.surfaces {
        let ends: Vec<DVec3> = surface.polygon.iter().filter(at_end).copied().collect();
        if ends.len() > 1 {
            if surface.uphill.dot(along).abs() > STRAIGHT {
                return Err(RoofError::NoStraightEnd { side });
            }
            profile.extend(ends);
        }
    }
    let top = profile.iter().fold(f64::MIN, |top, c| top.max(c.z));
    let highest = main.surfaces.iter().flat_map(|surface| &surface.polygon);
    let highest = highest.fold(f64::MIN, |top, c| top.max(c.z));
    if top > highest + 1.0 {
        let by = top - highest;
        return Err(RoofError::SideRoofHigher { by });
    }

    // It may also end further back than it is drawn, but something of it has to be left.
    let sides = plan.end_sides(side);
    let least = LEAST_LENGTH - sides[0].min(sides[1]);
    let mut found = None;
    for surface in &main.surfaces {
        let slope = along.dot(surface.uphill) * surface.pitch.tan();
        if along.dot(surface.uphill) < TOWARDS {
            continue;
        }
        // How far each corner of the end has to go until it reaches the main surface.
        let ways = profile.iter().map(|corner| {
            let way = (corner.z - surface.height_at(corner.truncate())) / slope;
            (way, corner.truncate() + along * way)
        });
        let furthest = ways.reduce(|a, b| if b.0 > a.0 { b } else { a });
        if let Some((reach, tip)) = furthest
            && reach > least
            && reaches(surface, tip)
        {
            found = Some((surface, reach));
            break;
        }
    }
    let (surface, reach) = found.ok_or(RoofError::RoofsApart)?;
    let walls = main.walls.iter();
    let walls = walls.filter(|wall| surface.sides.contains(&wall.side));
    let walls: Vec<_> = walls
        .filter_map(|wall| match &wall.spec {
            Side::Eaves(eaves) => Some((wall, eaves)),
            Side::Gable { .. } => None,
        })
        .collect();
    let (wall, eaves) = walls.first().ok_or(RoofError::RoofsApart)?;
    let abutment = Abutment {
        side,
        reach,
        foot: wall.from.extend(eaves.height),
        uphill: surface.uphill,
        pitch: surface.pitch,
        overhang: eaves.overhang,
        outline: flat(&surface.polygon),
        board,
        at_opening: false,
        cladding: None,
    };

    // Where the house under the side roof meets the wall under the main surface.
    let climb = along.dot(surface.uphill);
    let at_wall = corners.map(|corner| corner - along * (abutment.behind(corner) / climb));
    let place = |point: DVec2| wall.dir.dot(point - wall.from);
    let ends = walls.iter().map(|(other, _)| {
        let from = place(other.from);
        (from, from + other.length)
    });
    let ends = ends.fold((f64::MAX, f64::MIN), |(l, h), (a, b)| (l.min(a), h.max(b)));
    let inner = ends.0 - CLADDING..=ends.1 + CLADDING;
    if !at_wall.iter().all(|point| inner.contains(&place(*point))) {
        return Err(RoofError::SideRoofBeside);
    }

    let edge = abutment.foot.z - abutment.overhang * abutment.pitch.tan();
    let count = corners_of(plan);
    let mut over_air = Vec::new();
    for (next, corner, other) in [
        ((side + count - 1) % count, at_wall[0], at_wall[1]),
        ((side + 1) % count, at_wall[1], at_wall[0]),
    ] {
        let Some(Side::Eaves(own)) = plan.outline.sides.get(next) else {
            continue;
        };
        if own.height < edge {
            let by = edge - own.height;
            return Err(RoofError::SideRoofLower { by });
        }
        // Its eaves lie clear above the main roof: that runs on under them to the wall.
        if own.height - own.overhang * own.pitch.tan() > edge + AIR {
            let outward = corner - other;
            over_air.push((next, corner, outward - along * outward.dot(along)));
        }
    }

    let whole = solve(&plan.running_on(std::slice::from_ref(&abutment))?)?;
    let own_lines = main.lines.iter().filter(|line| {
        let beside = [Some(line.surface), line.other];
        let mut beside = beside
            .iter()
            .filter_map(|index| main.surfaces.get((*index)?));
        beside.any(|other| std::ptr::eq(other, surface))
            && !matches!(line.kind, LineKind::Eaves | LineKind::Verge)
    });
    let own_lines: Vec<&Line> = own_lines.collect();
    let (mut region, mut over, mut held) = (Vec::new(), Vec::new(), Vec::new());
    for own in &whole.surfaces {
        for (low, high) in abutment.along_valleys(own) {
            // The tip may lie on the ridge.
            let high = high - (high - low).normalize_or_zero();
            let over = own_lines.iter().find(|line| {
                let ends = (line.start.truncate(), line.end.truncate());
                cross((low, high), ends)
            });
            if let Some(line) = over {
                let kind = line.kind;
                return Err(RoofError::ValleyOver { kind });
            }
        }
        // A little further, so that the edge of the main roof lies within.
        let before = abutment.uphill * (abutment.overhang + 1.0);
        let mut beyond = vec![(abutment.foot.truncate() - before, -abutment.uphill)];
        let air = over_air
            .iter()
            .filter(|(side, ..)| own.sides.contains(side));
        let clad = |(_, corner, outward): &(usize, DVec2, DVec2)| {
            (*corner + outward.normalize_or_zero() * CLADDING, *outward)
        };
        let clad: Vec<(DVec2, DVec2)> = air.clone().map(clad).collect();
        beyond.extend(air.map(|(_, corner, outward)| (*corner, *outward)));
        let outline = flat(&own.polygon);
        let limits = square_around(&outline, &beyond);
        let clad = square_around(&outline, &clad);
        let gone = abutment.beneath(own);
        let left = combine(&[outline], &[gone], OverlayRule::Difference);
        region.extend(combine(&left, &[limits], OverlayRule::Intersect));
        held.extend(combine(&left, &[clad], OverlayRule::Intersect));
        over.push(Over {
            surface: Slant::of(own),
            outline: left,
        });
    }
    let mut fronts = plan.outline.corners.iter();
    let house = fronts.any(|corner| abutment.behind(*corner) < 1.0);
    if house {
        // Nothing goes on before it.
        let out = abutment.uphill * -(abutment.overhang + 1_000.0);
        let [a, b] = at_wall;
        held.push(vec![a, a + out, b + out, b]);
    }
    let cover = Cover {
        side: wall.side,
        house: house.then_some(at_wall),
        region,
        over,
        held,
        rafters: 0.0,
    };
    Ok(Meeting { abutment, cover })
}

fn corners_of(plan: &RoofPlan) -> usize {
    plan.outline.corners.len().max(1)
}

impl ValleyBoard {
    fn check(&self) -> Result<()> {
        let width = self.width.unwrap_or(MAX_BOARD.1);
        let is_fine =
            (0.0..=MAX_BOARD.0).contains(&self.thickness) && width > 0.0 && width <= MAX_BOARD.1;
        let refused = RoofError::Measure(Measure::ValleyBoard);
        is_fine.then_some(()).ok_or(refused)
    }
}

impl Abutment {
    /// How far a place lies behind the outer face of the wall under the main surface, level.
    pub(crate) fn behind(&self, place: DVec2) -> f64 {
        (place - self.foot.truncate()).dot(self.uphill)
    }

    fn height_at(&self, place: DVec2) -> f64 {
        self.foot.z + self.behind(place) * self.pitch.tan()
    }

    /// The main surface.
    pub(crate) fn surface(&self) -> Slant {
        Slant {
            at: self.foot,
            uphill: self.uphill,
            pitch: self.pitch,
        }
    }

    /// Points out of the main roof, square to its surface.
    pub(crate) fn normal(&self) -> DVec3 {
        self.surface().normal()
    }

    pub(crate) fn moved(&self, by: DVec3) -> Self {
        let mut next = self.clone();
        next.foot += by;
        if let Some(cladding) = &mut next.cladding {
            cladding.top += by.z;
        }
        for corner in &mut next.outline {
            *corner += by.truncate();
        }
        next
    }

    /// The values may come from a file.
    pub(crate) fn check(&self) -> Result<()> {
        let is_fine = self.outline.len() <= MAX_CORNERS;
        is_fine.then_some(()).ok_or(RoofError::Unsolved)?;
        self.surface().check()?;
        let depth = self.cladding.map_or(0.0, |cladding| cladding.thickness);
        (0.0..=MAX_BOARD.1)
            .contains(&depth)
            .then_some(())
            .ok_or(RoofError::Unsolved)?;
        self.board.check()
    }

    /// Where the layers inside the side roof end, wherever its own end was drawn: at the wall under the main
    /// surface if something of its house stands before that, or else on the main roof, whose rafters run through
    /// there. Behind the opening of a dormer there is a gable over the header. What the normal points to goes.
    pub(crate) fn end_inside(&self, corners: &[DVec2]) -> Result<Plane> {
        let is_before = corners.iter().any(|corner| self.behind(*corner) < -SAME);
        let normal = if is_before || self.at_opening {
            self.uphill.extend(0.0)
        } else {
            -self.normal()
        };
        Ok(Plane::new(self.foot, normal)?)
    }

    fn above(&self, surface: &Surface) -> Above {
        Above::of(&Slant::of(surface), &self.surface())
    }

    /// Where a surface of the side roof lies below the main surface, from the edge of that on.
    fn beneath(&self, surface: &Surface) -> Outline {
        let above = self.above(surface);
        let edge = self.foot.truncate() - self.uphill * self.overhang;
        let edge = (edge, -self.uphill);
        let outline = flat(&surface.polygon);
        match above.line() {
            Some((point, _)) => square_around(&outline, &[edge, (point, above.grows)]),
            None if above.base < 0.0 => square_around(&outline, &[edge]),
            None => Vec::new(),
        }
    }

    /// The lines along which a surface of the side roof meets the plane of the main surface, from the edge
    /// of that on, each from its lower end.
    fn along_valleys(&self, surface: &Surface) -> Vec<(DVec2, DVec2)> {
        let Some((point, dir)) = self.above(surface).line() else {
            return Vec::new();
        };
        let up = if dir.dot(self.uphill) < 0.0 {
            -dir
        } else {
            dir
        };
        let past = self.behind(point) + self.overhang;
        let own = stretches(&flat(&surface.polygon), point, up).into_iter();
        let own = own.filter_map(|range| where_positive(range, past, up.dot(self.uphill)));
        own.filter(|(from, to)| to - from > SHORT)
            .map(|(from, to)| (point + up * from, point + up * to))
            .collect()
    }

    /// The valleys along a surface of the side roof, from the lower end to the upper one, as far as they
    /// lie on the main surface and at least `behind` its wall.
    pub(crate) fn valleys(&self, surface: &Surface, behind: f64) -> Vec<[DVec3; 2]> {
        let mut out = Vec::new();
        for (low, high) in self.along_valleys(surface) {
            let (length, up) = (low.distance(high), (high - low).normalize_or_zero());
            for (from, to) in stretches(&self.outline, low, up) {
                let both = (from.max(0.0), to.min(length));
                let past = self.behind(low) - behind;
                let both = where_positive(both, past, up.dot(self.uphill));
                if let Some((from, to)) = both.filter(|(from, to)| to - from > SHORT) {
                    let ends = [low + up * from, low + up * to];
                    out.push(ends.map(|place| place.extend(self.height_at(place))));
                }
            }
        }
        out
    }

    /// Where a surface of the side roof ends under the edge of the main roof.
    fn under_edge(&self, surface: &Surface) -> Option<[DVec3; 2]> {
        let above = self.above(surface);
        let point = self.foot.truncate() - self.uphill * self.overhang;
        let along = self.uphill.perp();
        let own = stretches(&flat(&surface.polygon), point, along).into_iter();
        let low = own
            .filter_map(|range| where_positive(range, -above.at(point), -above.grows.dot(along)));
        let (from, to) = low.max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))?;
        let place = |t: f64| {
            let place = point + along * t;
            place.extend(surface.height_at(place))
        };
        (to - from > 10.0).then(|| [place(from), place(to)])
    }

    /// What is left of a line of the side roof.
    fn rest_of(&self, line: &Line) -> Vec<Line> {
        let past = [line.start, line.end].map(|end| self.behind(end.truncate()) + self.overhang);
        let below = [line.start, line.end].map(|end| self.height_at(end.truncate()) - end.z);
        let grows = below[1] - below[0];
        // Behind the edge of the main surface and below it. One that lies in it stays.
        let gone = where_positive((0.0, 1.0), past[0], past[1] - past[0])
            .and_then(|range| where_positive(range, below[0], grows))
            .filter(|(from, to)| below[0] + grows * (from + to) / 2.0 > 1e-3);
        gone.map_or_else(
            || vec![line.clone()],
            |(from, to)| line.without(&[(from, to)]),
        )
    }

    /// The side roof without what lies below the main surface.
    fn trim(&self, roof: &Roof) -> Result<Roof> {
        self.check()?;
        let mut next = roof.clone();
        next.lines = roof
            .lines
            .iter()
            .flat_map(|line| self.rest_of(line))
            .collect();
        let mut more = Vec::new();
        for (index, surface) in next.surfaces.iter_mut().enumerate() {
            let new = |kind: LineKind, [start, end]: [DVec3; 2]| Line {
                kind,
                start,
                end,
                surface: index,
                other: None,
                plumb_side: None,
            };
            let valleys = self.valleys(surface, -self.overhang).into_iter();
            let valleys = valleys.map(|ends| new(LineKind::Valley, ends));
            next.lines.extend(valleys);
            let below = self.under_edge(surface);
            next.lines
                .extend(below.map(|ends| new(LineKind::Wall, ends)));
            let gone = [self.beneath(surface)];
            more.extend(surface.without(&gone)?);
        }
        next.surfaces.extend(more);
        Ok(next)
    }
}

impl Line {
    /// What is left without some stretches, which are shares of its length.
    fn without(&self, gone: &[(f64, f64)]) -> Vec<Self> {
        let mut left = vec![(0.0_f64, 1.0_f64)];
        for (from, to) in gone {
            let parts = left
                .iter()
                .flat_map(|(low, high)| [(*low, high.min(*from)), (low.max(*to), *high)]);
            left = parts.filter(|(low, high)| high > low).collect();
        }
        let way = self.end - self.start;
        let parts = left.into_iter().map(|(from, to)| Self {
            start: self.start + way * from,
            end: self.start + way * to,
            ..self.clone()
        });
        parts.filter(|part| part.length() > SHORT).collect()
    }
}

impl Surface {
    /// Takes outlines out of a surface. What is parted from its largest piece comes back.
    fn without(&mut self, gone: &[Outline]) -> Result<Vec<Self>> {
        if gone.iter().all(|outline| outline.len() < 3) {
            return Ok(Vec::new());
        }
        let pieces = combine(&[flat(&self.polygon)], gone, OverlayRule::Difference);
        let pieces = pieces.into_iter().map(|outline| {
            let corners = outline.into_iter().map(|p| p.extend(self.height_at(p)));
            Self {
                polygon: corners.collect(),
                ..self.clone()
            }
        });
        let mut pieces: Vec<Self> = pieces.collect();
        if pieces.is_empty() {
            return Err(RoofError::RoofsApart);
        }
        *self = pieces.remove(0);
        Ok(pieces)
    }
}

impl Roof {
    /// What one sees of a side roof that runs on: without what lies below the main roofs. The surfaces keep
    /// their places; pieces of them come behind.
    pub fn ending_at(&self, abutments: &[Abutment]) -> Result<Self> {
        if abutments.len() > MAX_ABUTMENTS {
            return Err(RoofError::Unsolved);
        }
        let mut abutments = abutments.iter();
        abutments.try_fold(self.clone(), |roof, abutment| abutment.trim(&roof))
    }

    /// What one sees of a main roof: without what lies under its side roofs.
    pub fn below(&self, covers: &[Cover]) -> Result<Self> {
        let mut next = self.clone();
        for cover in covers {
            cover.check()?;
            let is_meant = |index: usize| {
                let surface = next.surfaces.get(index);
                surface.is_some_and(|surface| cover.lies_on(surface))
            };
            let mut lines = Vec::new();
            for line in &next.lines {
                if is_meant(line.surface) || line.other.is_some_and(is_meant) {
                    lines.extend(cover.rest_of(line));
                } else {
                    lines.push(line.clone());
                }
            }
            next.lines = lines;
            let mut more = Vec::new();
            for surface in &mut next.surfaces {
                if cover.lies_on(surface) {
                    more.extend(surface.without(&cover.region)?);
                }
            }
            next.surfaces.extend(more);
        }
        Ok(next)
    }
}

impl Cover {
    pub(crate) fn moved(&self, by: DVec3) -> Self {
        let mut next = self.clone();
        let house = next.house.iter_mut().flatten();
        let over = next.over.iter_mut().flat_map(|over| {
            over.surface.at += by;
            over.outline.iter_mut().flatten()
        });
        let own = next.region.iter_mut().chain(&mut next.held).flatten();
        for corner in own.chain(house).chain(over) {
            *corner += by.truncate();
        }
        next
    }

    /// The values may come from a file.
    pub(crate) fn check(&self) -> Result<()> {
        let over = self.over.iter().map(|over| &over.outline);
        let mut all = [&self.region, &self.held].into_iter().chain(over);
        let is_small = |pieces: &Vec<Outline>| {
            pieces.len() <= MAX_CORNERS && pieces.iter().all(|piece| piece.len() <= MAX_CORNERS)
        };
        let is_fine = self.over.len() <= MAX_CORNERS
            && all.all(is_small)
            && (0.0..=2_000.0).contains(&self.rafters);
        is_fine.then_some(()).ok_or(RoofError::Unsolved)?;
        self.over.iter().try_for_each(|over| over.surface.check())
    }

    pub(crate) fn lies_on(&self, surface: &Surface) -> bool {
        surface.band == 0 && surface.sides.contains(&self.side)
    }

    /// Whether it lies over a place seen from above.
    pub(crate) fn is_over(&self, place: DVec2) -> bool {
        let mut pieces = self.region.iter();
        pieces.any(|piece| {
            let corners: Vec<DVec3> = piece.iter().map(|corner| corner.extend(0.0)).collect();
            inside(&corners, place)
        })
    }

    /// Whether two side roofs lie over the same place of the main roof.
    pub fn meets(&self, other: &Self) -> bool {
        self.side == other.side
            && !combine(&self.region, &other.region, OverlayRule::Intersect).is_empty()
    }

    /// What is left of a line of the main roof beside the side roof.
    fn rest_of(&self, line: &Line) -> Vec<Line> {
        let (start, way) = (line.start.truncate(), (line.end - line.start).truncate());
        let length = way.length().max(1e-9);
        let gone = self.region.iter();
        let gone = gone.flat_map(|piece| stretches(piece, start, way / length));
        let gone: Vec<(f64, f64)> = gone.map(|(a, b)| (a / length, b / length)).collect();
        line.without(&gone)
    }
}

/// Each slope of a wing was clipped on a grid of its own. Give both copies of a ridge end the same
/// point before the union, or a hairline gap gets offset like a real edge of every layer.
fn share_corners(outlines: &mut [Outline]) {
    let mut cells: HashMap<(i64, i64), Vec<DVec2>> = HashMap::new();
    let cell = |v: f64| (v / MERGE).floor() as i64;
    for point in outlines.iter_mut().flatten() {
        if !point.is_finite() || point.abs().max_element() > REACH {
            continue;
        }
        let (x, y) = (cell(point.x), cell(point.y));
        // The grid only limits the search. Keep an original point, never a chain of near misses.
        let nearby = (x - 1..=x + 1).flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j)));
        let mut corners = nearby.filter_map(|key| cells.get(&key)).flatten();
        if let Some(&same) = corners.find(|corner| corner.distance(*point) < MERGE) {
            *point = same;
        } else {
            cells.entry((x, y)).or_default().push(*point);
        }
    }
}

/// Where a surface gets no layers because of what stands on it, seen from above: what is `held`, and where
/// `over` lies closer above it than `rafters` and layers of the height `top` need.
pub(crate) fn taken(
    surface: &Surface,
    (over, held): (&[Over], &[Outline]),
    (rafters, top): (f64, f64),
) -> Vec<Outline> {
    let own = Slant::of(surface);
    let near = over.iter().flat_map(|over| {
        let needs = rafters / over.surface.pitch.cos() + top / own.pitch.cos();
        let above = Above::of(&over.surface, &own);
        let above = Above {
            base: above.base - needs,
            ..above
        };
        let around = over.outline.concat();
        let low = match above.line() {
            Some((point, _)) => square_around(&around, &[(point, above.grows)]),
            None if above.base < 0.0 => square_around(&around, &[]),
            None => Vec::new(),
        };
        combine(&over.outline, &[low], OverlayRule::Intersect)
    });
    let mut all: Vec<Outline> = held.iter().cloned().chain(near).collect();
    if all.len() > 1 {
        share_corners(&mut all);
    }
    combine(&all, &[flat(&surface.polygon)], OverlayRule::Intersect)
}

/// Refuses openings and dormers where two roofs meet.
pub(crate) fn check_holes(
    roof: &Roof,
    holes: &[Hole],
    abutments: &[Abutment],
    covers: &[Cover],
) -> Result<()> {
    for hole in holes {
        let Some(surface) = roof.surfaces.get(hole.surface) else {
            continue;
        };
        let (own, opening) = ([hole.place(roof)], hole.id);
        let shared = |other: &[Outline]| !combine(&own, other, OverlayRule::Intersect).is_empty();
        if abutments.iter().any(|a| shared(&[a.beneath(surface)])) {
            return Err(RoofError::OpeningAtValley { opening });
        }
        let mut covers = covers.iter().filter(|cover| cover.lies_on(surface));
        if covers.any(|cover| shared(&cover.region)) {
            return Err(RoofError::OpeningUnderRoof { opening });
        }
    }
    Ok(())
}
