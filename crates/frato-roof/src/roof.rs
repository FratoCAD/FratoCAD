//! The worked-out roof: surfaces, the lines between them, and how both come from the moving line.

use std::collections::BTreeMap;

use frato_geom::{DVec2, DVec3};

use crate::error::{Note, Result, RoofError};
use crate::front::{FaceKey, MERGE, Segment, Sweep, Trace, opening, sweep};
use crate::plan::{RoofPlan, Side, Wall, prepare, with_previous};

/// A level line rises by less than this, in millimetres.
const LEVEL: f64 = 0.02;
/// Two surfaces that fall away from each other within this much of exactly opposite directions meet
/// in a ridge even if it slopes; otherwise the line is a hip. This is the cosine of 135.5 degrees: sides at 45 degrees are
/// common and meet in a hip, also where their corners are rounded as they are typed or read from a plan.
const OPPOSITE: f64 = -0.713_250_449_154_181_5;

/// The surfaces and lines of a roof. Heights and positions are those of the upper edge of the rafters.
#[derive(Debug, Clone, PartialEq)]
pub struct Roof {
    /// Sorted by side and, on one side, from the eaves upwards.
    pub surfaces: Vec<Surface>,
    pub lines: Vec<Line>,
    pub notes: Vec<Note>,
    /// The edges of the roof in plan, overhangs included. The outer one runs anticlockwise.
    pub edges: Vec<Vec<DVec2>>,
    pub(crate) walls: Vec<Wall>,
}

/// A plane part of the roof.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    /// The side it rises from. More than one if sides in one line with the same values share it.
    pub sides: Vec<usize>,
    /// 0 for the part from the eaves upwards, 1 for the part above the first break, and so on.
    pub band: usize,
    /// Radians above the level.
    pub pitch: f64,
    /// The corners, anticlockwise seen from above.
    pub polygon: Vec<DVec3>,
    /// The level direction straight up the slope.
    pub uphill: DVec2,
}

/// What a line of the roof is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineKind {
    /// The lower edge of a surface.
    Eaves,
    /// The edge of a surface at a gable or beside a higher part of the house.
    Verge,
    /// Level, or slightly sloping where two opposite sides are not parallel.
    Ridge,
    /// The level upper edge of a surface that has none on the other side.
    TopEdge,
    Hip,
    /// A hip that climbs from the end of a lower ridge to a higher one.
    RidgeHip,
    Valley,
    /// Where the pitch of one side changes.
    Break,
    /// Where a surface runs against a wall that goes on upwards.
    Wall,
}

impl LineKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Eaves => "eaves",
            Self::Verge => "verge",
            Self::Ridge => "ridge",
            Self::TopEdge => "top edge",
            Self::Hip => "hip",
            Self::RidgeHip => "hip between ridges",
            Self::Valley => "valley",
            Self::Break => "break",
            Self::Wall => "wall abutment",
        }
    }

    pub fn german(self) -> &'static str {
        match self {
            Self::Eaves => "Traufe",
            Self::Verge => "Ortgang",
            Self::Ridge => "First",
            Self::TopEdge => "Pultfirst",
            Self::Hip => "Grat",
            Self::RidgeHip => "Verfallgrat",
            Self::Valley => "Kehle",
            Self::Break => "Knick",
            Self::Wall => "Wandanschluss",
        }
    }
}

/// A straight line of the roof.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub kind: LineKind,
    /// The lower end.
    pub start: DVec3,
    pub end: DVec3,
    /// The surface beside it, by index.
    pub surface: usize,
    /// The surface on its other side, if there is one.
    pub other: Option<usize>,
    /// The side whose plumb plane the line lies in, for verges, walls and top edges. None for a
    /// plumb step between two sides in one line.
    pub plumb_side: Option<usize>,
}

impl Surface {
    /// The true area, in square millimetres.
    pub fn area(&self) -> f64 {
        self.plan_area() / self.pitch.cos()
    }

    /// The area seen from above.
    pub fn plan_area(&self) -> f64 {
        plan_area(&self.polygon)
    }

    /// The height of the surface's plane above a point of the plan.
    pub fn height_at(&self, point: DVec2) -> f64 {
        self.polygon.first().map_or(0.0, |corner| {
            corner.z + (point - corner.truncate()).dot(self.uphill) * self.pitch.tan()
        })
    }

    /// Points out of the roof, square to the surface.
    pub fn normal(&self) -> DVec3 {
        (self.uphill * -self.pitch.sin()).extend(self.pitch.cos())
    }

    /// Whether the middle of a part of a layer is on this surface. Layers end plumb at hips and verges, but square
    /// to the slope at the eaves, where the first course can lie outside in plan.
    pub(crate) fn carries(&self, middle: DVec3) -> bool {
        let above = (middle.z - self.height_at(middle.truncate())) * self.pitch.cos();
        let foot = middle - self.normal() * above;
        inside(&self.polygon, middle.truncate()) || inside(&self.polygon, foot.truncate())
    }
}

impl Line {
    /// The true length.
    pub fn length(&self) -> f64 {
        self.start.distance(self.end)
    }

    /// The angle above the level, in radians.
    pub fn slope(&self) -> f64 {
        let along = self.end - self.start;
        along.z.atan2(along.truncate().length())
    }
}

impl Roof {
    /// The height of the roof above a point of the plan, if there is a surface.
    pub fn height_at(&self, point: DVec2) -> Option<f64> {
        self.surfaces
            .iter()
            .filter(|surface| inside(&surface.polygon, point))
            .map(|surface| surface.height_at(point))
            .reduce(f64::max)
    }

    /// Whether the middle of a part of a layer is on one of the surfaces, seen from above or square to the slope.
    pub fn carries(&self, middle: DVec3) -> bool {
        self.surfaces.iter().any(|s| s.carries(middle))
    }

    /// The same roof at another place.
    pub(crate) fn moved(&self, by: DVec3) -> Self {
        let mut next = self.clone();
        for corner in next.surfaces.iter_mut().flat_map(|s| &mut s.polygon) {
            *corner += by;
        }
        for line in &mut next.lines {
            line.start += by;
            line.end += by;
        }
        for corner in next.edges.iter_mut().flatten() {
            *corner += by.truncate();
        }
        for wall in &mut next.walls {
            wall.from += by.truncate();
        }
        next
    }

    /// The true length of all lines of one kind together.
    pub fn total_length(&self, kind: LineKind) -> f64 {
        let lines = self.lines.iter().filter(|line| line.kind == kind);
        lines.map(Line::length).sum()
    }
}

/// Works out the surfaces of a roof over an outline.
pub fn solve(plan: &RoofPlan) -> Result<Roof> {
    let prepared = prepare(plan)?;
    let sweep = sweep(prepared.tracks, &prepared.loops)?;
    let origin = prepared.origin;
    let (surfaces, lines) = assemble(&sweep, &prepared.loops, prepared.area)?;
    let notes = prepared
        .walls
        .iter()
        .filter(|wall| matches!(wall.spec, Side::Eaves(_)))
        .filter(|wall| !surfaces.iter().any(|s| s.sides.contains(&wall.side)))
        .map(|wall| Note::SideWithoutSurface { side: wall.side })
        .collect();
    let back = |point: DVec3| point + origin.extend(0.0);
    Ok(Roof {
        surfaces: surfaces
            .into_iter()
            .map(|surface| Surface {
                polygon: surface.polygon.into_iter().map(back).collect(),
                ..surface
            })
            .collect(),
        lines: lines
            .into_iter()
            .map(|line| Line {
                start: back(line.start),
                end: back(line.end),
                ..line
            })
            .collect(),
        notes,
        edges: prepared
            .loops
            .iter()
            .map(|edge| edge.iter().map(|(corner, _)| *corner + origin).collect())
            .collect(),
        walls: prepared
            .walls
            .into_iter()
            .map(|wall| Wall {
                from: wall.from + origin,
                ..wall
            })
            .collect(),
    })
}

fn plan_area(polygon: &[DVec3]) -> f64 {
    let Some(base) = polygon.first() else {
        return 0.0;
    };
    let flat = |point: &DVec3| (*point - *base).truncate();
    polygon
        .iter()
        .zip(polygon.iter().skip(1))
        .map(|(a, b)| flat(a).perp_dot(flat(b)))
        .sum::<f64>()
        / 2.0
}

pub(crate) fn inside(polygon: &[DVec3], point: DVec2) -> bool {
    let nexts = polygon.iter().cycle().skip(1);
    polygon.iter().zip(nexts).fold(false, |inside, (a, b)| {
        let spans = (a.y > point.y) != (b.y > point.y);
        inside != (spans && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x)
    })
}

/// The name of the surface a key belongs to after sides in one line were put together.
fn root(names: &BTreeMap<FaceKey, FaceKey>, mut key: FaceKey) -> FaceKey {
    while let Some(next) = names.get(&key).filter(|next| **next != key) {
        key = *next;
    }
    key
}

fn assemble(
    sweep: &Sweep,
    edges: &[Vec<(DVec2, usize)>],
    area: f64,
) -> Result<(Vec<Surface>, Vec<Line>)> {
    let mut names: BTreeMap<FaceKey, FaceKey> = BTreeMap::new();
    for (a, b) in &sweep.same {
        let (a, b) = (root(&names, *a), root(&names, *b));
        names.insert(a.max(b), a.min(b));
        names.entry(a.min(b)).or_insert(a.min(b));
    }

    // Events a hair apart in height leave nodes that are one point.
    let mut place: Vec<usize> = Vec::with_capacity(sweep.nodes.len());
    for node in &sweep.nodes {
        let known = sweep
            .nodes
            .iter()
            .take(place.len())
            .position(|other| other.distance(*node) < 2.0 * MERGE);
        place.push(known.unwrap_or(place.len()));
    }
    let at = |node: usize| sweep.nodes.get(node).copied().ok_or(RoofError::Unsolved);
    let mut segments = Vec::with_capacity(sweep.segments.len());
    for segment in &sweep.segments {
        let node = |index: usize| place.get(index).copied().ok_or(RoofError::Unsolved);
        let next = Segment {
            a: node(segment.a)?,
            b: node(segment.b)?,
            left: segment.left.map(|key| root(&names, key)),
            right: segment.right.map(|key| root(&names, key)),
            ..*segment
        };
        if next.a != next.b && next.left != next.right {
            segments.push(turned(next));
        }
    }

    let mut keys: Vec<FaceKey> = segments
        .iter()
        .flat_map(|segment| [segment.left, segment.right])
        .flatten()
        .collect();
    keys.sort_unstable();
    keys.dedup();
    let mut surfaces = Vec::new();
    // Which surface has a node as a corner, because one key may stand for several surfaces.
    let mut corners: Vec<(FaceKey, Vec<usize>)> = Vec::new();
    for key in keys {
        let track = sweep.tracks.get(key.0).ok_or(RoofError::Unsolved)?;
        let band = track.bands.get(key.1).ok_or(RoofError::Unsolved)?;
        let mut sides: Vec<usize> = names
            .keys()
            .filter(|other| root(&names, **other) == key)
            .chain([&key])
            .filter_map(|other| sweep.tracks.get(other.0)?.side)
            .collect();
        sides.sort_unstable();
        sides.dedup();
        for ring in outlines(&segments, key, &at)? {
            let polygon = ring
                .iter()
                .map(|node| at(*node))
                .collect::<Result<Vec<_>>>()?;
            let level = track.normal.dot(track.point) + band.offset;
            let slope = 1.0 / band.cot;
            let on_plane = polygon.iter().all(|corner| {
                let along = track.normal.dot(corner.truncate()) - level;
                // Measured square to the surface.
                let off = (corner.z - band.from - along * slope) * band.pitch.cos();
                off.abs() < 5.0 * MERGE
            });
            if !on_plane || plan_area(&polygon) <= 0.0 {
                return Err(RoofError::Unsolved);
            }
            surfaces.push(Surface {
                sides: sides.clone(),
                band: key.1,
                pitch: band.pitch,
                polygon: without_flat_corners(polygon),
                uphill: track.normal,
            });
            corners.push((key, ring));
        }
    }
    let covered: f64 = surfaces.iter().map(Surface::plan_area).sum();
    let drawn: f64 = segments
        .iter()
        .map(|segment| Ok(at(segment.a)?.distance(at(segment.b)?)))
        .sum::<Result<f64>>()?;
    if (covered - area).abs() > drawn * MERGE {
        return Err(RoofError::Unsolved);
    }

    let surface_of = |key: FaceKey, segment: &Segment| {
        corners.iter().position(|(other, ring)| {
            *other == key && ring.contains(&segment.a) && ring.contains(&segment.b)
        })
    };
    let mut lines = Vec::new();
    for segment in joined(segments, &at)? {
        let index = |key: Option<FaceKey>| match key {
            Some(key) => surface_of(key, &segment)
                .map(Some)
                .ok_or(RoofError::Unsolved),
            None => Ok(None),
        };
        let (left, right) = (index(segment.left)?, index(segment.right)?);
        let (surface, other) = match (left, right) {
            (Some(left), right) => (left, right),
            (None, Some(right)) => (right, None),
            (None, None) => return Err(RoofError::Unsolved),
        };
        let (mut start, mut end, mut low) = (at(segment.a)?, at(segment.b)?, segment.a);
        if start.z > end.z {
            (start, end, low) = (end, start, segment.b);
        }
        let plumb = segment.plumb.and_then(|track| sweep.tracks.get(track));
        lines.push(Raw {
            segment,
            low,
            line: Line {
                kind: LineKind::Eaves,
                start,
                end,
                surface,
                other,
                plumb_side: plumb.and_then(|track| track.side),
            },
        });
    }
    let mut lines = name_lines(lines, &surfaces, edges);
    lines.sort_by_key(|line| (line.kind, line.surface, line.other));
    order(surfaces, lines)
}

/// Sorts the surfaces by side and band and lets the lines follow.
fn order(surfaces: Vec<Surface>, lines: Vec<Line>) -> Result<(Vec<Surface>, Vec<Line>)> {
    let mut order: Vec<(usize, Surface)> = surfaces.into_iter().enumerate().collect();
    order.sort_by_key(|(_, surface)| (surface.sides.first().copied(), surface.band));
    let to = |index: usize| order.iter().position(|(old, _)| *old == index);
    let lines = lines
        .into_iter()
        .map(|line| {
            Some(Line {
                surface: to(line.surface)?,
                other: match line.other {
                    Some(other) => Some(to(other)?),
                    None => None,
                },
                ..line
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(RoofError::Unsolved)?;
    Ok((
        order.into_iter().map(|(_, surface)| surface).collect(),
        lines,
    ))
}

/// The same segment with the surface of the lower key on its left.
fn turned(segment: Segment) -> Segment {
    let swap = match (segment.left, segment.right) {
        (None, _) => true,
        (Some(left), Some(right)) => left > right,
        (Some(_), None) => false,
    };
    if swap {
        Segment {
            a: segment.b,
            b: segment.a,
            left: segment.right,
            right: segment.left,
            ..segment
        }
    } else {
        segment
    }
}

/// The closed outlines of a surface, as nodes, with the surface on the left.
fn outlines(
    segments: &[Segment],
    key: FaceKey,
    at: &dyn Fn(usize) -> Result<DVec3>,
) -> Result<Vec<Vec<usize>>> {
    let mut open: Vec<(usize, usize)> = segments
        .iter()
        .filter_map(|segment| {
            if segment.left == Some(key) {
                Some((segment.a, segment.b))
            } else if segment.right == Some(key) {
                Some((segment.b, segment.a))
            } else {
                None
            }
        })
        .collect();
    let mut rings = Vec::new();
    while let Some((start, mut to)) = open.pop() {
        let mut ring = vec![start];
        let mut from = start;
        while to != start {
            ring.push(to);
            let back = (at(from)? - at(to)?).truncate();
            let mut best: Option<(f64, usize)> = None;
            for (index, (a, b)) in open.iter().enumerate() {
                if *a == to {
                    let angle = opening((at(*b)? - at(*a)?).truncate(), back);
                    if best.is_none_or(|(least, _)| angle < least) {
                        best = Some((angle, index));
                    }
                }
            }
            let (_, index) = best.ok_or(RoofError::Unsolved)?;
            (from, to) = open.swap_remove(index);
        }
        rings.push(ring);
    }
    Ok(rings)
}

/// Three points in one line, within the size of a node.
fn in_line(a: DVec3, b: DVec3, c: DVec3) -> bool {
    let along = c - a;
    let off = (b - a).cross(along).length() / along.length().max(MERGE);
    off < 2.0 * MERGE && (b - a).dot(c - b) > 0.0
}

fn without_flat_corners(polygon: Vec<DVec3>) -> Vec<DVec3> {
    let mut out = polygon;
    let mut index = 0;
    while index < out.len() && out.len() > 3 {
        let count = out.len();
        let get = |i: usize| out.get(i % count).copied();
        let flat = get(index + count - 1)
            .zip(get(index))
            .zip(get(index + 1))
            .is_some_and(|((a, b), c)| in_line(a, b, c));
        if flat {
            out.remove(index);
        } else {
            index += 1;
        }
    }
    out
}

/// Puts pieces of one line between the same two surfaces together.
fn joined(segments: Vec<Segment>, at: &dyn Fn(usize) -> Result<DVec3>) -> Result<Vec<Segment>> {
    let mut out: Vec<Segment> = Vec::with_capacity(segments.len());
    for mut segment in segments {
        loop {
            let mut found = None;
            for (index, other) in out.iter().enumerate() {
                let alike = (other.left, other.right, other.trace, other.plumb)
                    == (segment.left, segment.right, segment.trace, segment.plumb);
                if alike
                    && ((other.b == segment.a
                        && in_line(at(other.a)?, at(other.b)?, at(segment.b)?))
                        || (segment.b == other.a
                            && in_line(at(segment.a)?, at(segment.b)?, at(other.b)?)))
                {
                    found = Some(index);
                    break;
                }
            }
            let Some(index) = found else {
                break;
            };
            let other = out.swap_remove(index);
            segment = if other.b == segment.a {
                Segment {
                    a: other.a,
                    ..segment
                }
            } else {
                Segment {
                    b: other.b,
                    ..segment
                }
            };
        }
        out.push(segment);
    }
    Ok(out)
}

/// A line with its segment and the node of its lower end.
struct Raw {
    segment: Segment,
    low: usize,
    line: Line,
}

/// Decides what every line is. `edges` are the edges of the roof in plan, as tracks in their order.
fn name_lines(raw: Vec<Raw>, surfaces: &[Surface], edges: &[Vec<(DVec2, usize)>]) -> Vec<Line> {
    let neighbours = |a: &Surface, b: &Surface| {
        edges.iter().any(|edge| {
            with_previous(edge).any(|((_, before), (_, after))| {
                (a.sides.contains(before) && b.sides.contains(after))
                    || (b.sides.contains(before) && a.sides.contains(after))
            })
        })
    };
    // Sides that face each other close on a ridge; where they are not parallel it slopes.
    let is_ridge = |raw: &Raw| match (raw.segment.trace, raw.line.other) {
        (Trace::Closed, Some(_)) => true,
        (Trace::Outer, Some(other)) => {
            let sloping = surfaces
                .get(raw.line.surface)
                .zip(surfaces.get(other))
                .is_some_and(|(a, b)| a.uphill.dot(b.uphill) < OPPOSITE && !neighbours(a, b));
            sloping || raw.line.end.z - raw.line.start.z < LEVEL
        }
        _ => false,
    };
    let ridge_ends: Vec<usize> = raw
        .iter()
        .filter(|raw| is_ridge(raw))
        .flat_map(|raw| [raw.segment.a, raw.segment.b])
        .collect();
    let kind = |raw: &Raw| match (raw.segment.trace, raw.line.other) {
        _ if is_ridge(raw) => LineKind::Ridge,
        (Trace::Start, None) => LineKind::Eaves,
        (Trace::Start, Some(_)) => LineKind::Break,
        (Trace::Closed, _) => LineKind::TopEdge,
        (Trace::Outer, None) => LineKind::Verge,
        (Trace::Inner, None) => LineKind::Wall,
        (Trace::Inner, Some(_)) => LineKind::Valley,
        (Trace::Outer, Some(_)) if ridge_ends.contains(&raw.low) => LineKind::RidgeHip,
        (Trace::Outer, Some(_)) => LineKind::Hip,
    };
    raw.iter()
        .map(|raw| Line {
            kind: kind(raw),
            ..raw.line.clone()
        })
        .collect()
}
