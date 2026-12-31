//! Bodies with round faces as they are meant: profiles with arcs that are drawn along a line or turned
//! round an axis, and pipes. The rest of the reader works with flat strips; these bodies take their
//! place at the end, if the kernel can make a solid of them.

use std::f64::consts::{PI, TAU};

use frato_geom::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece as Part, Surface};
use frato_geom::{Brep, DVec2, DVec3, Frame};

use crate::curve::Piece;
use crate::shape::GAP;

/// Directions that differ by less than this, as the sine of the angle, are the same.
const SAME_WAY: f64 = 1e-6;
/// A pipe that turns more sharply than this at a corner, as the cosine of half the angle, has none.
const SHARPEST: f64 = 0.2;

/// One stretch of an outline in its plane.
#[derive(Debug, Clone, PartialEq)]
struct Stretch {
    from: DVec2,
    to: DVec2,
    arc: Option<Arc>,
}

#[derive(Debug, Clone, PartialEq)]
struct Arc {
    centre: DVec2,
    /// Where its angle starts, of length 1, and whether the angle grows against the clock.
    start: DVec2,
    rises: bool,
    radius: f64,
    range: [f64; 2],
    /// Whether the outline runs through it from the smaller number to the greater one.
    forward: bool,
}

impl Arc {
    /// Where its angle is a quarter turn.
    fn up(&self) -> DVec2 {
        self.start.perp() * if self.rises { 1.0 } else { -1.0 }
    }

    /// Whether the outline runs through it against the clock: then it bulges out of the material.
    fn bulges(&self) -> bool {
        self.rises == self.forward
    }

    fn is_full(&self) -> bool {
        let [low, high] = self.range;
        high - low > TAU - 1e-9
    }
}

impl Stretch {
    fn turned(&self) -> Self {
        let arc = self.arc.clone().map(|arc| Arc {
            forward: !arc.forward,
            ..arc
        });
        Self {
            from: self.to,
            to: self.from,
            arc,
        }
    }

    /// A full circle as two halves that meet to the left and to the right of its centre: the kernel
    /// needs an edge in every face. Anything else as it is.
    fn halved(self) -> Vec<Self> {
        let Some(arc) = self.arc.clone().filter(Arc::is_full) else {
            return vec![self];
        };
        let first = arc.up().x.atan2(arc.start.x);
        let right = arc.centre + DVec2::X * arc.radius;
        let left = arc.centre - DVec2::X * arc.radius;
        let half = |low: f64, from: DVec2, to: DVec2| {
            let (from, to) = if arc.forward { (from, to) } else { (to, from) };
            let range = [low, low + PI];
            let arc = Some(Arc {
                range,
                ..arc.clone()
            });
            Self { from, to, arc }
        };
        let mut halves = vec![half(first, right, left), half(first + PI, left, right)];
        if !arc.forward {
            halves.reverse();
        }
        halves
    }

    /// Twice the area between it and the origin.
    fn swept(&self) -> f64 {
        let straight = self.from.perp_dot(self.to);
        let Some(arc) = &self.arc else {
            return straight;
        };
        // The slice of the disk between the arc and its chord.
        let angle = arc.range[1] - arc.range[0];
        let slice = arc.radius * arc.radius * (angle - angle.sin());
        if arc.bulges() {
            straight + slice
        } else {
            straight - slice
        }
    }
}

type Ring = Vec<Stretch>;

/// A closed line as stretches from corner to corner; from the end of a piece it goes straight to the
/// next one. `None` if there is something else in it than lines and arcs.
fn ring_of(pieces: &[Piece], flat: &dyn Fn(DVec3) -> DVec2) -> Option<Ring> {
    let mut ring: Ring = Vec::new();
    let mut at: Option<DVec2> = None;
    let mut first = None;
    let line = |ring: &mut Ring, from: Option<DVec2>, to: DVec2| {
        if let Some(from) = from.filter(|from| from.distance(to) > GAP) {
            let arc = None;
            ring.push(Stretch { from, to, arc });
        }
    };
    for piece in pieces {
        match piece {
            Piece::Straight(points) => {
                for point in points {
                    let point = flat(*point);
                    line(&mut ring, at, point);
                    first.get_or_insert(point);
                    at = Some(point);
                }
            }
            Piece::Round {
                curve: Curve::Circle { frame, radius },
                range: [low, high],
                forward,
            } => {
                let centre = flat(frame.origin());
                let start = flat(frame.origin() + frame.x()) - centre;
                let up = flat(frame.origin() + frame.y()) - centre;
                let rises = start.perp_dot(up) > 0.0;
                let point = |angle: f64| {
                    let (sin, cos) = angle.sin_cos();
                    centre + (start * cos + up * sin) * *radius
                };
                let (from, to) = (point(*low), point(*high));
                let (from, to) = if *forward { (from, to) } else { (to, from) };
                line(&mut ring, at, from);
                first.get_or_insert(from);
                at = Some(to);
                let arc = Some(Arc {
                    centre,
                    start,
                    rises,
                    radius: *radius,
                    range: [*low, *high],
                    forward: *forward,
                });
                ring.push(Stretch { from, to, arc });
            }
            Piece::Round { .. } => return None,
        }
    }
    line(&mut ring, at, first?);
    // A line that goes on straight is one line.
    let mut whole: Ring = Vec::new();
    for next in ring {
        if let Some(last) = whole.last_mut()
            && goes_on(last, &next)
        {
            last.to = next.to;
        } else {
            whole.push(next);
        }
    }
    if whole.len() > 2
        && let (Some(last), Some(first)) = (whole.last().cloned(), whole.first_mut())
        && goes_on(&last, first)
    {
        first.from = last.from;
        whole.pop();
    }
    // The corners: an arc knows its ends, a line goes where they are.
    let count = whole.len();
    let ends: Vec<(DVec2, bool)> = whole.iter().map(|s| (s.to, s.arc.is_some())).collect();
    for (place, (end, is_arc)) in ends.into_iter().enumerate() {
        let next = whole.get_mut((place + 1) % count)?;
        if end.distance(next.from) > GAP {
            return None;
        }
        let corner = if is_arc || next.arc.is_none() {
            end
        } else {
            next.from
        };
        next.from = corner;
        whole.get_mut(place)?.to = corner;
    }
    let full = matches!(whole.as_slice(), [only] if only.arc.as_ref().is_some_and(Arc::is_full));
    (full || count > 1).then_some(whole)
}

fn goes_on(last: &Stretch, next: &Stretch) -> bool {
    let (a, b) = (last.to - last.from, next.to - next.from);
    last.arc.is_none()
        && next.arc.is_none()
        && a.dot(b) > 0.0
        && a.normalize().perp_dot(b.normalize()).abs() < SAME_WAY
        && last.to.distance(next.from) <= GAP
}

/// Outline and holes, the outline against the clock and the holes with it: the material lies to the
/// left of all.
fn rings_of(pieces: &[Vec<Piece>], flat: &dyn Fn(DVec3) -> DVec2) -> Option<Vec<Ring>> {
    let rings = pieces.iter().enumerate().map(|(place, pieces)| {
        let ring = ring_of(pieces, flat)?;
        let is_left = ring.iter().map(Stretch::swept).sum::<f64>() > 0.0;
        Some(if is_left == (place == 0) {
            ring
        } else {
            ring.iter().rev().map(Stretch::turned).collect()
        })
    });
    rings.collect()
}

/// Puts a body together.
struct Maker {
    brep: Brep,
}

impl Maker {
    fn new() -> Self {
        let brep = Brep {
            tolerance: 2.0 * GAP,
            ..Brep::default()
        };
        Self { brep }
    }

    fn vertex(&mut self, at: DVec3) -> u32 {
        self.brep.vertices.push(at);
        self.brep.vertices.len() as u32 - 1
    }

    fn edge(&mut self, curve: Curve, range: [f64; 2], vertices: [u32; 2]) -> u32 {
        self.brep.edges.push(Edge {
            curve,
            range,
            vertices,
        });
        self.brep.edges.len() as u32 - 1
    }

    fn line(&mut self, [a, b]: [u32; 2]) -> Option<u32> {
        let at = |vertex: u32| {
            let place = usize::try_from(vertex).ok()?;
            self.brep.vertices.get(place).copied()
        };
        let (from, to) = (at(a)?, at(b)?);
        let line = Curve::Line {
            origin: from,
            direction: (to - from).try_normalize()?,
        };
        Some(self.edge(line, [0.0, from.distance(to)], [a, b]))
    }

    fn face(&mut self, surface: Surface, forward: bool, loops: Vec<Vec<EdgeUse>>) {
        self.brep.faces.push(Face {
            surface,
            forward,
            loops: loops.into_iter().map(Loop::Edges).collect(),
        });
    }

    /// The body with all faces in one shell.
    fn done(mut self) -> Brep {
        let faces = (0..self.brep.faces.len() as u32).collect();
        self.brep.pieces.push(Part {
            shells: vec![faces],
        });
        self.brep
    }
}

fn along(edge: u32) -> EdgeUse {
    let forward = true;
    EdgeUse { edge, forward }
}

fn back(edge: u32) -> EdgeUse {
    let forward = false;
    EdgeUse { edge, forward }
}

fn reversed(ring: &[EdgeUse]) -> Vec<EdgeUse> {
    let ring = ring.iter().rev();
    ring.map(|used| {
        if used.forward {
            back(used.edge)
        } else {
            along(used.edge)
        }
    })
    .collect()
}

/// The outlines of a profile at one place of its way: the edges of each ring and its corners.
struct Section {
    rings: Vec<(Vec<EdgeUse>, Vec<u32>)>,
}

impl Section {
    /// Draws the rings where `place` puts the plane of the profile.
    fn new(maker: &mut Maker, rings: &[Ring], place: &Frame) -> Option<Self> {
        let point = |p: DVec2| place.point_to_world(p.extend(0.0));
        let vector = |v: DVec2| place.vector_to_world(v.extend(0.0));
        let mut all = Vec::with_capacity(rings.len());
        for ring in rings {
            let corners: Vec<u32> = ring.iter().map(|s| maker.vertex(point(s.from))).collect();
            let after = corners.iter().cycle().skip(1);
            let mut uses = Vec::with_capacity(ring.len());
            for ((stretch, a), b) in ring.iter().zip(&corners).zip(after) {
                let used = match &stretch.arc {
                    None => along(maker.line([*a, *b])?),
                    Some(arc) => {
                        let (x, y) = (vector(arc.start), vector(arc.up()));
                        let frame = Frame::new(point(arc.centre), x, y);
                        let circle = Curve::Circle {
                            frame: frame.ok()?,
                            radius: arc.radius,
                        };
                        let ends = if arc.forward { [*a, *b] } else { [*b, *a] };
                        let edge = maker.edge(circle, arc.range, ends);
                        EdgeUse {
                            edge,
                            forward: arc.forward,
                        }
                    }
                };
                uses.push(used);
            }
            all.push((uses, corners));
        }
        Some(Self { rings: all })
    }

    fn loops(&self) -> Vec<Vec<EdgeUse>> {
        self.rings.iter().map(|(uses, _)| uses.clone()).collect()
    }

    fn loops_back(&self) -> Vec<Vec<EdgeUse>> {
        self.rings.iter().map(|(uses, _)| reversed(uses)).collect()
    }
}

/// A profile that is drawn along the Z axis of `frame`, in whose plane it lies.
pub(crate) fn drawn(pieces: &[Vec<Piece>], frame: &Frame, height: f64) -> Option<Brep> {
    let rings = rings_of(pieces, &|p| p.truncate())?;
    let mut maker = Maker::new();
    let top = frame.moved(frame.z() * height).ok()?;
    let low = Section::new(&mut maker, &rings, frame)?;
    let high = Section::new(&mut maker, &rings, &top)?;
    for (ring, ((below, corners), (above, ends))) in
        rings.iter().zip(low.rings.iter().zip(&high.rings))
    {
        if let ([only], [below], [above]) = (ring.as_slice(), below.as_slice(), above.as_slice()) {
            let (surface, forward) = wall(only, frame)?;
            maker.face(
                surface,
                forward,
                vec![vec![*below], reversed(std::slice::from_ref(above))],
            );
            continue;
        }
        let sides = corners.iter().zip(ends).map(|(a, b)| maker.line([*a, *b]));
        let sides: Vec<u32> = sides.collect::<Option<_>>()?;
        let after = sides.iter().cycle().skip(1);
        let edges = below.iter().zip(above).zip(sides.iter().zip(after));
        for (stretch, ((below, above), (side, next))) in ring.iter().zip(edges) {
            let (surface, forward) = wall(stretch, frame)?;
            let mut outline = vec![*below, along(*next)];
            outline.extend(reversed(&[*above]));
            outline.push(back(*side));
            maker.face(surface, forward, vec![outline]);
        }
    }
    let under = Frame::new(frame.origin(), frame.y(), frame.x()).ok()?;
    maker.face(Surface::Plane(under), true, low.loops_back());
    maker.face(Surface::Plane(top), true, high.loops());
    Some(maker.done())
}

/// The face that a stretch of an outline leaves behind when it is drawn along Z.
fn wall(stretch: &Stretch, frame: &Frame) -> Option<(Surface, bool)> {
    let point = |p: DVec2| frame.point_to_world(p.extend(0.0));
    Some(match &stretch.arc {
        None => {
            let way = frame.vector_to_world((stretch.to - stretch.from).extend(0.0));
            let plane = Frame::new(point(stretch.from), way, frame.z()).ok()?;
            (Surface::Plane(plane), true)
        }
        Some(arc) => {
            let frame = Frame::new(point(arc.centre), frame.x(), frame.y()).ok()?;
            let radius = arc.radius;
            (Surface::Cylinder { frame, radius }, arc.bulges())
        }
    })
}

/// A profile that is turned round the Z axis of `axis` by an angle up to a full turn. It must lie in a
/// plane with the axis, on one side of it.
pub(crate) fn turned(pieces: &[Vec<Piece>], at: &Frame, axis: &Frame, angle: f64) -> Option<Brep> {
    // Seen with the axis upwards and the profile on the right.
    let seen = |p: DVec3| axis.point_to_local(at.point_to_world(p));
    let mut ends = pieces.iter().flatten().filter_map(Piece::ends);
    let farthest = |a: DVec3, b: DVec3| {
        if b.truncate().length() > a.truncate().length() {
            b
        } else {
            a
        }
    };
    let (from, to) = ends.next()?;
    let first = ends.fold(farthest(seen(from), seen(to)), |far, (from, to)| {
        farthest(farthest(far, seen(from)), seen(to))
    });
    let out = first.truncate().try_normalize()?.extend(0.0);
    let axis = {
        let x = axis.vector_to_world(out);
        Frame::new(axis.origin(), x, axis.z().cross(x)).ok()?
    };
    let flat = |p: DVec3| {
        let p = axis.point_to_local(at.point_to_world(p));
        DVec2::new(p.x, p.z)
    };
    let level = |p: DVec3| axis.point_to_local(at.point_to_world(p)).y.abs() <= GAP;
    let is_level = pieces.iter().flatten().all(|piece| match piece {
        Piece::Straight(points) => points.iter().all(|p| level(*p)),
        Piece::Round { curve, .. } => match curve {
            Curve::Circle { frame, .. } => {
                let o = frame.origin();
                level(o) && level(o + frame.x()) && level(o + frame.y())
            }
            _ => false,
        },
    });
    let rings = rings_of(pieces, &flat).filter(|_| is_level)?;
    let is_beside = |stretch: &Stretch| {
        let arc = stretch.arc.as_ref();
        stretch.from.x > GAP && arc.is_none_or(|arc| arc.centre.x > arc.radius + GAP)
    };
    if !rings.iter().flatten().all(is_beside) {
        return None;
    }
    let closes = angle > TAU - 1e-9;
    let rings: Vec<Ring> = if closes {
        let halved = |ring: Ring| ring.into_iter().flat_map(Stretch::halved).collect();
        rings.into_iter().map(halved).collect()
    } else {
        rings
    };
    let mut maker = Maker::new();
    let place = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        Frame::new(axis.origin(), axis.x() * cos + axis.y() * sin, axis.z()).ok()
    };
    let start = Section::new(&mut maker, &rings, &place(0.0)?)?;
    let (first, last) = (place(0.0)?, place(angle)?);
    let end = if closes {
        None
    } else {
        Some(Section::new(&mut maker, &rings, &last)?)
    };
    for (place, (ring, (edges, corners))) in rings.iter().zip(&start.rings).enumerate() {
        let there = end.as_ref().and_then(|end| end.rings.get(place));
        // The way of every corner round the axis.
        let mut ways = Vec::with_capacity(ring.len());
        for (at, (stretch, corner)) in ring.iter().zip(corners).enumerate() {
            let to = there.map_or(Some(*corner), |(_, ends)| ends.get(at).copied())?;
            let centre = axis.point_to_world(DVec3::Z * stretch.from.y);
            let circle = Curve::Circle {
                frame: Frame::new(centre, axis.x(), axis.y()).ok()?,
                radius: stretch.from.x,
            };
            ways.push(maker.edge(circle, [0.0, angle], [*corner, to]));
        }
        let after = ways.iter().cycle().skip(1);
        for (at, ((stretch, way), next)) in ring.iter().zip(&ways).zip(after).enumerate() {
            let (surface, forward) = shell(stretch, &axis)?;
            let loops = if let Some((ends, _)) = there {
                let (here, there) = (*edges.get(at)?, *ends.get(at)?);
                if stretch.arc.as_ref().is_some_and(Arc::is_full) {
                    vec![reversed(&[here]), vec![there]]
                } else {
                    let mut outline = reversed(&[here]);
                    outline.extend([along(*way), there, back(*next)]);
                    vec![outline]
                }
            } else {
                vec![vec![along(*way)], vec![back(*next)]]
            };
            maker.face(surface, forward, loops);
        }
    }
    if let Some(end) = end {
        maker.face(Surface::Plane(first), true, start.loops());
        let back = Frame::new(last.origin(), last.y(), last.x()).ok()?;
        maker.face(Surface::Plane(back), true, end.loops_back());
    } else {
        // Of a full turn only the ways round the axis are edges.
        maker.brep = without_loose_edges(maker.brep);
    }
    Some(maker.done())
}

/// The face that a stretch of an outline leaves behind when it is turned round Z. Here X is the
/// distance from the axis and Y the height.
fn shell(stretch: &Stretch, axis: &Frame) -> Option<(Surface, bool)> {
    let at = |height: f64| {
        let origin = axis.point_to_world(DVec3::Z * height);
        Frame::new(origin, axis.x(), axis.y()).ok()
    };
    if let Some(arc) = &stretch.arc {
        let torus = Surface::Torus {
            frame: at(arc.centre.y)?,
            major: arc.centre.x,
            minor: arc.radius,
        };
        return Some((torus, arc.bulges()));
    }
    let way = (stretch.to - stretch.from).try_normalize()?;
    let (from, radius) = (at(stretch.from.y)?, stretch.from.x);
    Some(if way.x.abs() < SAME_WAY {
        let frame = from;
        (Surface::Cylinder { frame, radius }, way.y > 0.0)
    } else if way.y.abs() < SAME_WAY {
        // The material lies to the left: running outwards that is above.
        let plane = if way.x > 0.0 {
            Frame::new(from.origin(), from.y(), from.x()).ok()?
        } else {
            from
        };
        (Surface::Plane(plane), true)
    } else {
        let cone = Surface::Cone {
            frame: from,
            radius,
            half_angle: (way.x / way.y).atan(),
        };
        (cone, way.y > 0.0)
    })
}

/// The body without the edges that no face has.
fn without_loose_edges(mut brep: Brep) -> Brep {
    let all: Vec<u32> = (0..brep.faces.len() as u32).collect();
    let used = brep.uses(&all);
    let numbers: std::collections::BTreeMap<u32, u32> = used.keys().copied().zip(0u32..).collect();
    let mut place = 0u32;
    brep.edges.retain(|_| {
        place += 1;
        used.contains_key(&(place - 1))
    });
    for face in &mut brep.faces {
        for ring in &mut face.loops {
            if let Loop::Edges(uses) = ring {
                for used in uses {
                    used.edge = numbers.get(&used.edge).copied().unwrap_or(u32::MAX);
                }
            }
        }
    }
    brep
}

/// One straight or bent stretch of a pipe.
enum Run {
    Straight {
        way: DVec3,
        to: DVec3,
    },
    Bend {
        axis: Frame,
        radius: f64,
        angle: f64,
    },
}

impl Run {
    /// The direction at its start and at its end.
    fn ways(&self, from: DVec3) -> (DVec3, DVec3) {
        match self {
            Self::Straight { way, .. } => (*way, *way),
            Self::Bend { axis, angle, .. } => {
                let way = axis.z().cross(from - axis.origin()).normalize_or_zero();
                (way, about(axis, *angle, way))
            }
        }
    }
}

/// A vector turned round Z of a frame.
fn about(axis: &Frame, angle: f64, vector: DVec3) -> DVec3 {
    let (sin, cos) = angle.sin_cos();
    let up = axis.z() * vector.dot(axis.z());
    let off = vector - up;
    up + off * cos + axis.z().cross(off) * sin
}

/// The runs of a middle line and the points where they begin, and its end.
fn runs_of(line: &[Piece], base: &Frame) -> Option<Vec<(DVec3, Run)>> {
    let mut runs: Vec<(DVec3, Run)> = Vec::new();
    for piece in line {
        match piece {
            Piece::Straight(points) => {
                for (from, to) in points.iter().zip(points.iter().skip(1)) {
                    let (from, to) = (base.point_to_world(*from), base.point_to_world(*to));
                    if from.distance(to) <= GAP {
                        continue;
                    }
                    let way = (to - from).try_normalize()?;
                    if let Some((
                        _,
                        Run::Straight {
                            way: before,
                            to: end,
                        },
                    )) = runs.last_mut()
                        && before.cross(way).length() < SAME_WAY
                        && before.dot(way) > 0.0
                    {
                        *end = to;
                    } else {
                        runs.push((from, Run::Straight { way, to }));
                    }
                }
            }
            Piece::Round {
                curve: Curve::Circle { frame, radius },
                range: [low, high],
                forward,
            } => {
                let start = if *forward { *low } else { *high };
                let from = base.point_to_world(
                    frame.point_to_world(DVec3::new(start.cos(), start.sin(), 0.0) * *radius),
                );
                let (x, z) = (
                    base.vector_to_world(frame.x()),
                    base.vector_to_world(frame.z()),
                );
                let z = if *forward { z } else { -z };
                let centre = base.point_to_world(frame.origin());
                let axis = Frame::new(centre, x, z.cross(x)).ok()?;
                // One that goes nearly all round comes in two.
                let parts = if high - low > 1.5 * PI { 2 } else { 1 };
                let angle = (high - low) / f64::from(parts);
                for part in 0..parts {
                    let from = centre + about(&axis, angle * f64::from(part), from - centre);
                    let radius = *radius;
                    let run = Run::Bend {
                        axis,
                        radius,
                        angle,
                    };
                    runs.push((from, run));
                }
            }
            Piece::Round { .. } => return None,
        }
    }
    Some(runs)
}

/// The rims of a pipe at one place: outside, then inside.
struct Rims {
    /// From the middle line to the point at which each rim starts, for a radius of 1.
    start: DVec3,
    edges: Vec<u32>,
}

/// The rims around `at` in the plane with this normal, for a pipe that comes along `way`. The one before
/// started at `start`.
fn rims(
    maker: &mut Maker,
    at: DVec3,
    way: DVec3,
    normal: DVec3,
    start: DVec3,
    radii: &[f64],
) -> Option<Rims> {
    let lean = way.dot(normal);
    if lean < SHARPEST {
        return None;
    }
    // Pushed along the pipe into the plane.
    let start = start - way * (start.dot(normal) / lean);
    let mut edges = Vec::with_capacity(radii.len());
    for radius in radii {
        let vertex = maker.vertex(at + start * *radius);
        let (curve, from) = if lean > 1.0 - 1e-12 {
            let frame = Frame::new(at, start, normal.cross(start)).ok()?;
            let radius = *radius;
            (Curve::Circle { frame, radius }, 0.0)
        } else {
            // A slanted section is as wide as the pipe and longer where it leans.
            let long = (way - normal * lean).try_normalize()?;
            let frame = Frame::new(at, long, normal.cross(long)).ok()?;
            let local = frame.vector_to_local(start);
            let radii = [radius / lean, *radius];
            (
                Curve::Ellipse { frame, radii },
                local.y.atan2(local.x * lean),
            )
        };
        edges.push(maker.edge(curve, [from, from + TAU], [vertex, vertex]));
    }
    Some(Rims { start, edges })
}

/// A disk, or a ring if there is a second radius, that runs along a line of straight pieces and arcs.
pub(crate) fn pipe(line: &[Piece], base: &Frame, radii: &[f64]) -> Option<Brep> {
    let runs = runs_of(line, base)?;
    let (first, run) = runs.first()?;
    let ends: Vec<DVec3> = runs
        .iter()
        .map(|(from, run)| match run {
            Run::Straight { to, .. } => *to,
            Run::Bend { axis, angle, .. } => {
                axis.origin() + about(axis, *angle, *from - axis.origin())
            }
        })
        .collect();
    let closes = runs.len() > 1 && ends.last()?.distance(*first) <= GAP;
    let mut joints = ends.iter().zip(runs.iter().skip(1));
    if joints.any(|(end, (from, _))| end.distance(*from) > GAP) {
        return None;
    }
    let widest = radii.iter().copied().fold(0.0, f64::max);
    let mut maker = Maker::new();
    let (begins, _) = run.ways(*first);
    // Where two runs meet, the section lies in the plane between them.
    let plane = |before: DVec3, after: DVec3, both_straight: bool| {
        if before.cross(after).length() < SAME_WAY && before.dot(after) > 0.0 {
            Some(before)
        } else {
            (before + after).try_normalize().filter(|_| both_straight)
        }
    };
    let is_straight = |run: &Run| matches!(run, Run::Straight { .. });
    let (last_from, last) = runs.last()?;
    let normal = if closes {
        plane(
            last.ways(*last_from).1,
            begins,
            is_straight(last) && is_straight(run),
        )?
    } else {
        begins
    };
    let across = begins.any_orthonormal_vector();
    let start = rims(&mut maker, *first, begins, normal, across, radii)?;
    let mut here = Rims {
        start: start.start,
        edges: start.edges.clone(),
    };
    for (place, ((from, run), end)) in runs.iter().zip(&ends).enumerate() {
        let (_, way) = run.ways(*from);
        let next = runs.get(place + 1);
        let normal = match next {
            Some((from, next)) => {
                let (after, _) = next.ways(*from);
                plane(way, after, is_straight(run) && is_straight(next))?
            }
            None if closes => normal,
            None => way,
        };
        let carried = match run {
            Run::Straight { .. } => here.start,
            Run::Bend { axis, angle, .. } => about(axis, *angle, here.start),
        };
        let there = if next.is_none() && closes {
            // It must come back to where it began.
            let pushed = carried - way * (carried.dot(normal) / way.dot(normal));
            if pushed.distance(start.start) * widest > GAP {
                return None;
            }
            Rims {
                start: start.start,
                edges: start.edges.clone(),
            }
        } else {
            rims(&mut maker, *end, way, normal, carried, radii)?
        };
        for (at, radius) in radii.iter().enumerate() {
            let (a, b) = (*here.edges.get(at)?, *there.edges.get(at)?);
            let is_outside = at == 0;
            let surface = match run {
                Run::Straight { way, .. } => {
                    let x = way.any_orthonormal_vector();
                    let frame = Frame::new(*from, x, way.cross(x)).ok()?;
                    let radius = *radius;
                    Surface::Cylinder { frame, radius }
                }
                Run::Bend {
                    axis,
                    radius: major,
                    ..
                } => {
                    if *major <= widest + GAP {
                        return None;
                    }
                    Surface::Torus {
                        frame: *axis,
                        major: *major,
                        minor: *radius,
                    }
                }
            };
            let loops = if is_outside {
                vec![vec![along(a)], vec![back(b)]]
            } else {
                vec![vec![back(a)], vec![along(b)]]
            };
            maker.face(surface, is_outside, loops);
        }
        here = there;
    }
    if !closes {
        let end = *ends.last()?;
        let (_, way) = last.ways(*last_from);
        for (at, normal, edges, turn) in [
            (*first, -begins, &start.edges, true),
            (end, way, &here.edges, false),
        ] {
            let x = normal.any_orthonormal_vector();
            let plane = Frame::new(at, x, normal.cross(x)).ok()?;
            let loops = edges.iter().enumerate().map(|(place, edge)| {
                // The outer rim runs round the pipe's own direction, the inner one against it.
                let forward = (place == 0) != turn;
                let edge = *edge;
                vec![EdgeUse { edge, forward }]
            });
            maker.face(Surface::Plane(plane), true, loops.collect());
        }
    }
    let mut brep = maker.done();
    if closes && radii.len() > 1 {
        // The inside of a closed pipe is a hollow of its own.
        let count = brep.faces.len() as u32;
        brep.pieces = vec![Part {
            shells: vec![
                (0..count).step_by(2).collect(),
                (1..count).step_by(2).collect(),
            ],
        }];
    }
    Some(brep)
}
