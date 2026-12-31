//! What a roof is made from: the outline and the profile of every side.

use std::f64::consts::{FRAC_PI_2, PI};

use frato_geom::{DVec2, GeomError, Region};
use serde::{Deserialize, Serialize};

use crate::error::{Result, RoofError};
use crate::front::{Band, Track};

/// Outline and courtyards together may have this many sides.
pub const MAX_SIDES: usize = 200;
/// The shortest side, in millimetres.
pub const MIN_SIDE: f64 = 1.0;
/// The flattest and the steepest pitch, in radians.
pub const MIN_PITCH: f64 = PI / 180.0;
pub const MAX_PITCH: f64 = 85.0 * PI / 180.0;
/// Two sides may not meet at a sharper corner than this, in radians.
pub const MIN_CORNER: f64 = 5.0 * PI / 180.0;

const MAX_BREAKS: usize = 4;
const MAX_OVERHANG: f64 = 5_000.0;
/// Larger houses than this, or heights beyond it, are a mistake in the unit.
const MAX_EXTENT: f64 = 1.0e6;
const MAX_COORDINATE: f64 = 1.0e9;
/// Two sides turned by less than this against each other lie in one line (sine of the angle).
pub(crate) const PARALLEL: f64 = 1.0e-6;

/// The outline of a building with the values of every side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoofPlan {
    pub outline: Loop,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub courtyards: Vec<Loop>,
}

/// A closed line of walls, clockwise or anticlockwise; the last corner is not repeated. Side `k` runs
/// from corner `k` to the next one and has the values `sides[k]`. The sides are counted through:
/// first those of the outline, then those of every courtyard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Loop {
    pub corners: Vec<DVec2>,
    pub sides: Vec<Side>,
}

/// What happens to the roof at one side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// A roof surface rises from here.
    Eaves(Eaves),
    /// A plumb end; the surfaces beside it reach out over the wall by `overhang`.
    Gable { overhang: f64 },
}

/// The profile of a side with a roof surface. A half hip is an ordinary side whose `height` lies
/// above that of its neighbours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Eaves {
    /// The height of the roof surface, which is the upper edge of the rafters, in the plumb plane
    /// through the side (the outer face of the wall plate). See [`eaves_height`].
    pub height: f64,
    /// Radians above the level.
    pub pitch: f64,
    /// How far the roof reaches out over the wall, measured level and square to the side.
    #[serde(default)]
    pub overhang: f64,
    /// Where the pitch changes further up: a mansard roof becomes flatter, a sprocket steeper.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<Break>,
}

/// From `height` upwards the surface has the pitch `pitch`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Break {
    pub height: f64,
    pub pitch: f64,
}

/// The eaves height that belongs to a wall plate: `above_plate` ("Obholz") is the depth of the rafter
/// that stays above the birdsmouth, measured square to the rafter at the outer edge of the plate.
pub fn eaves_height(plate_top: f64, above_plate: f64, pitch: f64) -> f64 {
    plate_top + above_plate / pitch.cos()
}

impl RoofPlan {
    /// The same values on every side.
    pub fn uniform(corners: Vec<DVec2>, side: Side) -> Self {
        let sides = vec![side; corners.len()];
        Self {
            outline: Loop { corners, sides },
            courtyards: Vec::new(),
        }
    }
}

/// A side of the outline as the solver uses it, the building on its left.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Wall {
    pub side: usize,
    pub from: DVec2,
    pub dir: DVec2,
    pub length: f64,
    /// Points into the building.
    pub normal: DVec2,
    pub spec: Side,
}

impl Wall {
    fn overhang(&self) -> f64 {
        match &self.spec {
            Side::Eaves(eaves) => eaves.overhang,
            Side::Gable { overhang } => *overhang,
        }
    }
}

/// The outline as the solver uses it. Everything is given relative to `origin`.
pub(crate) struct Prepared {
    pub origin: DVec2,
    /// By number of side.
    pub walls: Vec<Wall>,
    pub tracks: Vec<Track>,
    /// The edges of the roof in plan: the outline with its overhangs, as (corner, track of the edge
    /// that starts there). The outer line runs anticlockwise, courtyards clockwise.
    pub loops: Vec<Vec<(DVec2, usize)>>,
    /// Inside the edges of the roof.
    pub area: f64,
}

pub(crate) fn prepare(plan: &RoofPlan) -> Result<Prepared> {
    let given: Vec<&Loop> = std::iter::once(&plan.outline)
        .chain(&plan.courtyards)
        .collect();
    let count = given.iter().map(|g| g.corners.len()).sum();
    if count > MAX_SIDES {
        return Err(RoofError::TooManySides(count));
    }
    let origin = plan
        .outline
        .corners
        .first()
        .copied()
        .ok_or(RoofError::TooFewCorners)?;
    let mut rings: Vec<Vec<Wall>> = Vec::new();
    let mut number = 0;
    for (index, ring) in given.iter().enumerate() {
        rings.push(walls(ring, origin, number, index == 0)?);
        number += ring.corners.len();
    }
    let corners = |ring: &Vec<Wall>| ring.iter().map(|wall| wall.from).collect::<Vec<_>>();
    let mut plain = rings.iter().map(corners);
    Region::new(plain.next().unwrap_or_default(), plain.collect()).map_err(|error| {
        if error == GeomError::MisplacedHole {
            RoofError::MisplacedCourtyard
        } else {
            RoofError::Crossing
        }
    })?;

    let mut walls: Vec<Wall> = rings.iter().flatten().cloned().collect();
    walls.sort_by_key(|wall| wall.side);
    let mut tracks = walls.iter().map(track).collect::<Result<Vec<_>>>()?;
    if tracks.iter().all(|track| track.bands.is_empty()) {
        return Err(RoofError::OnlyGables);
    }
    let loops = rings
        .iter()
        .map(|ring| roof_edge(ring, &mut tracks))
        .collect::<Result<Vec<_>>>()?;
    let mut edges = loops
        .iter()
        .map(|edge| edge.iter().map(|(corner, _)| *corner).collect::<Vec<_>>());
    let area = Region::new(edges.next().unwrap_or_default(), edges.collect())
        .map_err(|_| RoofError::OverhangsCross)?
        .area();
    Ok(Prepared {
        origin,
        walls,
        tracks,
        loops,
        area,
    })
}

/// Each item of a closed line with the one before it.
pub(crate) fn with_previous<T>(ring: &[T]) -> impl Iterator<Item = (&T, &T)> {
    ring.iter().cycle().skip(ring.len().max(1) - 1).zip(ring)
}

fn area(corners: &[DVec2]) -> f64 {
    with_previous(corners)
        .map(|(a, b)| a.perp_dot(*b))
        .sum::<f64>()
        / 2.0
}

/// Checks one closed line and turns it so that the building lies on the left of every wall.
fn walls(ring: &Loop, origin: DVec2, first: usize, outer: bool) -> Result<Vec<Wall>> {
    let count = ring.corners.len();
    if count < 3 {
        return Err(RoofError::TooFewCorners);
    }
    if ring.sides.len() != count {
        return Err(RoofError::SideCount {
            corners: count,
            sides: ring.sides.len(),
        });
    }
    if ring.corners.iter().any(|corner| !corner.is_finite()) {
        return Err(RoofError::NotFinite);
    }
    let corners: Vec<DVec2> = ring.corners.iter().map(|c| *c - origin).collect();
    let beyond = |v: DVec2, limit: f64| v.abs().max_element() > limit;
    if beyond(origin, MAX_COORDINATE) || corners.iter().any(|c| beyond(*c, MAX_EXTENT)) {
        return Err(RoofError::TooLarge);
    }
    let mut out = Vec::with_capacity(count);
    let nexts = corners.iter().cycle().skip(1);
    for (index, ((from, to), spec)) in corners.iter().zip(nexts).zip(&ring.sides).enumerate() {
        let side = first + index;
        let length = from.distance(*to);
        if length < MIN_SIDE {
            return Err(RoofError::ShortSide { side, length });
        }
        check(side, spec)?;
        out.push((side, *from, *to, length, spec));
    }
    let reversed = (area(&corners) > 0.0) != outer;
    if reversed {
        out.reverse();
    }
    let out: Vec<Wall> = out
        .into_iter()
        .map(|(side, from, to, length, spec)| {
            let (from, to) = if reversed { (to, from) } else { (from, to) };
            let dir = (to - from) / length;
            Wall {
                side,
                from,
                dir,
                length,
                normal: dir.perp(),
                spec: spec.clone(),
            }
        })
        .collect();
    for (before, after) in with_previous(&out) {
        if before.dir.angle_to(after.dir).abs() > PI - MIN_CORNER {
            return Err(RoofError::SharpCorner {
                before: before.side.min(after.side),
                after: before.side.max(after.side),
            });
        }
    }
    Ok(out)
}

fn check(side: usize, spec: &Side) -> Result<()> {
    let (numbers, overhang) = match spec {
        Side::Gable { overhang } => (vec![*overhang], *overhang),
        Side::Eaves(eaves) => {
            let mut numbers = vec![eaves.height, eaves.pitch, eaves.overhang];
            numbers.extend(eaves.breaks.iter().flat_map(|b| [b.height, b.pitch]));
            (numbers, eaves.overhang)
        }
    };
    if numbers.iter().any(|number| !number.is_finite()) {
        return Err(RoofError::NotFinite);
    }
    if !(0.0..=MAX_OVERHANG).contains(&overhang) {
        return Err(RoofError::Overhang { side });
    }
    let Side::Eaves(eaves) = spec else {
        return Ok(());
    };
    let pitches = std::iter::once(eaves.pitch).chain(eaves.breaks.iter().map(|b| b.pitch));
    if pitches
        .into_iter()
        .any(|pitch| !(MIN_PITCH - 1e-9..=MAX_PITCH + 1e-9).contains(&pitch))
    {
        return Err(RoofError::Pitch { side });
    }
    if numbers.iter().any(|number| number.abs() > MAX_EXTENT) {
        return Err(RoofError::TooLarge);
    }
    let heights = std::iter::once(eaves.height).chain(eaves.breaks.iter().map(|b| b.height));
    let rising = heights
        .clone()
        .zip(heights.skip(1))
        .all(|(low, high)| high - low >= MIN_SIDE);
    if !rising || eaves.breaks.len() > MAX_BREAKS {
        return Err(RoofError::Breaks { side });
    }
    Ok(())
}

/// The moving line of a side; it starts at the edge of the roof.
fn track(wall: &Wall) -> Result<Track> {
    let mut bands = Vec::new();
    if let Side::Eaves(eaves) = &wall.spec {
        let slope = eaves.pitch.tan();
        let mut band = Band {
            from: eaves.height - eaves.overhang * slope,
            offset: 0.0,
            cot: 1.0 / slope,
            pitch: eaves.pitch,
        };
        if !(band.cot.is_finite() && eaves.pitch < FRAC_PI_2) {
            return Err(RoofError::Pitch { side: wall.side });
        }
        for next in &eaves.breaks {
            bands.push(band);
            band = Band {
                from: next.height,
                offset: band.offset + (next.height - band.from) * band.cot,
                cot: 1.0 / next.pitch.tan(),
                pitch: next.pitch,
            };
        }
        bands.push(band);
    }
    Ok(Track {
        side: Some(wall.side),
        point: wall.from - wall.normal * wall.overhang(),
        dir: wall.dir,
        normal: wall.normal,
        bands,
    })
}

/// The edge of the roof around one closed line of walls. Where two walls in one line have different
/// overhangs, a cheek joins the two edges.
fn roof_edge(ring: &[Wall], tracks: &mut Vec<Track>) -> Result<Vec<(DVec2, usize)>> {
    let mut edge = Vec::with_capacity(ring.len());
    for (before, after) in with_previous(ring) {
        let (out_before, out_after) = (before.overhang(), after.overhang());
        let along = after.from - after.normal * out_after;
        let cross = before.dir.perp_dot(after.dir);
        if cross.abs() > PARALLEL {
            // Where both shifted lines meet: from the corner back along the wall before.
            let shift = (out_after - out_before * before.normal.dot(after.normal)) / cross;
            let corner = after.from - before.normal * out_before + before.dir * shift;
            edge.push((corner, after.side));
        } else if (out_before - out_after).abs() < 1e-9 {
            edge.push((along, after.side));
        } else {
            let start = after.from - before.normal * out_before;
            edge.push((start, tracks.len()));
            edge.push((along, after.side));
            let ahead = out_before < out_after;
            tracks.push(Track::cheek(start, after.dir, ahead));
        }
    }
    for ((from, track), (to, _)) in edge.iter().zip(edge.iter().cycle().skip(1)) {
        let Some(track) = tracks.get(*track) else {
            return Err(RoofError::Unsolved);
        };
        if let Some(side) = track.side
            && track.dir.dot(*to - *from) < MIN_SIDE
        {
            return Err(RoofError::OverhangSwallowsSide { side });
        }
    }
    Ok(edge)
}
