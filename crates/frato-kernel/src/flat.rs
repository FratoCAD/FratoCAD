//! Round bores as prisms, for files that hold flat faces only. Cut as prisms, each bore costs the kernel a boolean
//! operation with dozens of faces, and the time grows with every one. But a whole bore is a round face between two flat
//! ones: there the sides can take its place in the boundary of the solid that is already there.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f64::consts::{PI, TAU};

use frato_geom::brep::{Curve, Edge, EdgeUse, Face, Loop, Surface};
use frato_geom::{Brep, DVec3, Frame, Mesh, Shape};

use crate::error::failed;
use crate::step_shapes::boundary;
use crate::{KernelError, MeshQuality, Result, Solid, mesh_brep};

/// So near, in mm, axis and radius of a face and of its bore have to be.
const NEAR: f64 = 1e-4;
/// The same for directions, and for corners as a share of a side.
const ASKEW: f64 = 1e-6;
/// Flatter than this a bore does not meet a face that it ends at (the sine of the angle).
const LEAST_SLOPE: f64 = 1e-3;
/// By so much of itself the volume may differ from what is worked out: so far the kernel measures.
const VOLUME: f64 = 1e-8;

impl Solid {
    /// The mesh and the volume of this solid, whose volume is `volume`, with so many flat sides for each of these
    /// cylinders that were cut from it. The corners lie on the circle, the first on the X axis of the cylinder's frame.
    /// `whole` is the volume before any of them was cut. An error if one of them is not to be seen or is more than a hole
    /// between two flat faces, if their flat sides could take other wood than the round ones, or if something else is
    /// round.
    pub fn with_flat_bores(
        &self,
        bores: &[(Shape, usize)],
        volume: f64,
        whole: f64,
    ) -> Result<(Mesh, f64)> {
        const DOING: &str = "giving the bores flat sides";
        let refused = |reason: &str| KernelError::Failed {
            operation: DOING,
            reason: reason.into(),
        };
        let own = self.with_body(|body| {
            let (record, _) = body.to_record().map_err(failed("reading the solid"))?;
            boundary(&record).map_err(|reason| KernelError::Failed {
                operation: DOING,
                reason,
            })
        })?;
        let (flat, holes, more) =
            flattened(&own, bores).ok_or_else(|| refused("a bore is no whole hole"))?;
        // What all bores together took has to be in the holes that were found.
        if (whole - volume - holes).abs() > VOLUME * whole.abs() {
            return Err(refused("the bores took something else than the holes"));
        }
        // Exact, and only there if everything is flat, closed and looks the right way.
        let (now, _) = (flat.flat_solid()).ok_or_else(|| refused("the sides do not close"))?;
        if (now - volume - more).abs() > VOLUME * volume.abs() {
            return Err(refused("the volume does not fit"));
        }
        let skin = mesh_brep(&flat, MeshQuality::Display)?;
        match skin.missing.into_iter().next() {
            Some((_, error)) => Err(error),
            // One bore nearly as wide as another that it goes on from: its corners reach through the sides of that.
            None if !is_closed(&skin.mesh) => Err(refused("the sides of two bores cross")),
            None => Ok((skin.mesh, now)),
        }
    }
}

/// Whether each side of a triangle has its neighbour. Two outlines of one face that cross leave some without.
fn is_closed(mesh: &Mesh) -> bool {
    let at = |index: u32| {
        let point = mesh.positions.get(usize::try_from(index).ok()?)?;
        Some((*point * 1e6).round().to_array().map(|value| value as i64))
    };
    let mut turns = HashMap::<_, i32>::new();
    for [a, b, c] in &mesh.triangles {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let (Some(from), Some(to)) = (at(*from), at(*to)) else {
                return false;
            };
            let (ends, turn) = if from < to {
                ([from, to], 1)
            } else {
                ([to, from], -1)
            };
            *turns.entry(ends).or_default() += turn;
        }
    }
    turns.values().all(|turns| *turns == 0)
}

/// A hole as the faces of the solid show it.
struct Hole<'a> {
    axis: &'a Frame,
    radius: f64,
    sides: usize,
    faces: Vec<u32>,
    /// The flat faces it ends at, with the place of the outline there.
    rings: Vec<(u32, usize)>,
}

/// The boundary with flat sides, the volume of the round holes, and how much more is left with flat ones.
fn flattened(brep: &Brep, bores: &[(Shape, usize)]) -> Option<(Brep, f64, f64)> {
    let all: Vec<u32> = (0u32..).take(brep.faces.len()).collect();
    let uses = brep.uses(&all);
    if uses.values().any(|faces| faces.len() != 2) {
        return None;
    }
    let mut made = brep.clone();
    let mut sides = BTreeMap::<u32, Vec<u32>>::new();
    let mut gone = BTreeSet::<u32>::new();
    let (mut round, mut more) = (0.0, 0.0);
    let holes = holes(brep, &uses, bores)?;
    if !are_accounted(brep, &holes, bores)? {
        return None;
    }
    for hole in holes {
        let [low, high] = ends(brep, &hole)?;
        round += PI * hole.radius * hole.radius * (high.middle - low.middle);
        let first = *hole.faces.first()?;
        let (faces, left) = replace(&mut made, &hole)?;
        sides.insert(first, faces);
        gone.extend(hole.faces);
        more += left;
    }
    compact(&made, &sides, &gone).map(|made| (made, round, more))
}

/// Where a hole meets a flat face, along its axis.
struct End {
    least: f64,
    middle: f64,
    most: f64,
}

/// The lower and the upper end of a hole.
fn ends(brep: &Brep, hole: &Hole<'_>) -> Option<[End; 2]> {
    let [one, other] = hole.rings.as_slice() else {
        return None;
    };
    let end = |(face, _): &(u32, usize)| {
        let Surface::Plane(flat) = &brep.faces.get(usize::try_from(*face).ok()?)?.surface else {
            return None;
        };
        let slope = hole.axis.z().dot(flat.z());
        let middle = (flat.origin() - hole.axis.origin()).dot(flat.z()) / slope;
        let askew = hole.radius * (hole.axis.z().cross(flat.z()).length() / slope).abs();
        (slope.abs() > LEAST_SLOPE).then_some(End {
            least: middle - askew,
            middle,
            most: middle + askew,
        })
    };
    let (one, other) = (end(one)?, end(other)?);
    Some(if one.middle < other.middle {
        [one, other]
    } else {
        [other, one]
    })
}

/// Whether every bore has a hole of its own, and none reaches into the hole of another with its flat sides where it did not
/// with the round one. A bore that lies wholly within a wider one has no face, but its corners can stand out between
/// two corners of the wider one.
fn are_accounted(brep: &Brep, holes: &[Hole<'_>], bores: &[(Shape, usize)]) -> Option<bool> {
    let extents: Vec<_> = (holes.iter().map(|hole| ends(brep, hole))).collect::<Option<_>>()?;
    for (shape, sides) in bores {
        let Shape::Cylinder {
            frame,
            radius,
            height,
        } = shape
        else {
            return None;
        };
        // How far from the axis the flat sides surely still are.
        let inner = |radius: f64, sides: usize| radius * (PI / sides as f64).cos();
        let mut has_own = false;
        for (hole, [low, high]) in holes.iter().zip(&extents) {
            let on_axis = |along: f64| hole.axis.origin() + hole.axis.z() * along;
            let [start, end] = [low.least, high.most].map(on_axis);
            let seen = [start, end].map(|point| frame.point_to_local(point));
            let [from, to] = seen.map(|point| point.z);
            let is_clear = from.min(to) > height + NEAR || from.max(to) < -NEAR;
            let is_along = frame.z().cross(hole.axis.z()).length() < ASKEW;
            let off = seen.map(|point| point.truncate().length());
            let off = off[0].max(off[1]);
            if is_along && off < NEAR && (radius - hole.radius).abs() < NEAR && !is_clear {
                has_own = true;
                continue;
            }
            let is_within = off + radius + NEAR < inner(hole.radius, hole.sides)
                || off + hole.radius + NEAR < inner(*radius, *sides);
            let apart = || {
                let tool = [frame.origin(), frame.origin() + frame.z() * *height];
                distance(tool, [start, end]) > radius + hole.radius + NEAR
            };
            if !(is_along && (is_clear || is_within) || apart()) {
                return Some(false);
            }
        }
        if !has_own {
            return Some(false);
        }
    }
    Some(true)
}

/// The distance of two stretches of straight lines.
fn distance(one: [DVec3; 2], other: [DVec3; 2]) -> f64 {
    let to_line = |point: DVec3, [from, to]: [DVec3; 2]| {
        let way = to - from;
        let along = (point - from).dot(way) / way.length_squared();
        (from + way * along.clamp(0.0, 1.0) - point).length()
    };
    let ends = one.map(|point| to_line(point, other));
    let others = other.map(|point| to_line(point, one));
    let least = ends.into_iter().chain(others).fold(f64::MAX, f64::min);
    // Otherwise they are nearest in between: there the lines pass each other.
    let (a, b, off) = (one[1] - one[0], other[1] - other[0], other[0] - one[0]);
    let across = a.cross(b);
    let square = across.length_squared();
    if square <= ASKEW * ASKEW * a.length_squared() * b.length_squared() {
        return least;
    }
    let [s, t] = [off.cross(b), off.cross(a)].map(|v| v.dot(across) / square);
    let is_between = (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t);
    if is_between {
        least.min((off.dot(across) / square.sqrt()).abs())
    } else {
        least
    }
}

/// Finds the hole of every round face. `None` if one is no bore or not whole.
fn holes<'a>(
    brep: &Brep,
    uses: &BTreeMap<u32, Vec<u32>>,
    bores: &'a [(Shape, usize)],
) -> Option<Vec<Hole<'a>>> {
    let face = |index: u32| brep.faces.get(usize::try_from(index).ok()?);
    let is_round = |index: u32| {
        face(index).is_some_and(|face| matches!(face.surface, Surface::Cylinder { .. }))
    };
    let mut seen = BTreeSet::<u32>::new();
    let mut holes = Vec::new();
    for start in (0u32..).take(brep.faces.len()) {
        if !is_round(start) || !seen.insert(start) {
            continue;
        }
        let (axis, radius, sides) = bore_of(&face(start)?.surface, bores)?;
        // The faces around the hole, and the edges where it ends.
        let (mut faces, mut next, mut rims) = (Vec::new(), vec![start], BTreeSet::new());
        while let Some(at) = next.pop() {
            faces.push(at);
            for ring in &face(at)?.loops {
                let Loop::Edges(ring) = ring else { return None };
                for used in ring {
                    let other = uses.get(&used.edge)?.iter().find(|other| **other != at);
                    let Some(other) = other.copied() else {
                        continue;
                    };
                    if !is_round(other) {
                        rims.insert(used.edge);
                    } else if seen.insert(other) {
                        let (own, _, _) = bore_of(&face(other)?.surface, bores)?;
                        if !std::ptr::eq(own, axis) {
                            return None;
                        }
                        next.push(other);
                    } else if !faces.contains(&other) && !next.contains(&other) {
                        return None;
                    }
                }
            }
        }
        let mut rings = Vec::new();
        for (index, face) in (0u32..).zip(&brep.faces) {
            for (place, ring) in face.loops.iter().enumerate() {
                let Loop::Edges(ring) = ring else { continue };
                let at_rim = ring.iter().filter(|used| rims.contains(&used.edge)).count();
                if at_rim == 0 || is_round(index) {
                    continue;
                }
                if at_rim < ring.len() {
                    return None;
                }
                rings.push((index, place));
            }
        }
        holes.push(Hole {
            axis,
            radius,
            sides,
            faces,
            rings,
        });
    }
    Some(holes)
}

/// The bore that a round face is part of. Of several around one axis the first, if their corners fall together.
fn bore_of<'a>(surface: &Surface, bores: &'a [(Shape, usize)]) -> Option<(&'a Frame, f64, usize)> {
    let Surface::Cylinder { frame, radius } = surface else {
        return None;
    };
    let mut found: Option<(&Frame, f64, usize)> = None;
    for (shape, sides) in bores {
        let Shape::Cylinder {
            frame: axis,
            radius: own,
            ..
        } = shape
        else {
            continue;
        };
        let off = axis.point_to_local(frame.origin());
        let is_here = (own - radius).abs() < NEAR
            && axis.z().cross(frame.z()).length() < ASKEW
            && off.truncate().length() < NEAR;
        if !is_here {
            continue;
        }
        let Some((first, _, count)) = found else {
            found = Some((axis, *own, *sides));
            continue;
        };
        let turn = first.vector_to_local(axis.x());
        let steps = turn.y.atan2(turn.x) / TAU * count as f64;
        if count != *sides || (steps - steps.round()).abs() > ASKEW {
            return None;
        }
    }
    found
}

/// Puts the sides of a hole into the boundary. Gives the new faces, and what they leave standing of the round hole.
fn replace(brep: &mut Brep, hole: &Hole<'_>) -> Option<(Vec<u32>, f64)> {
    let [one, other] = hole.rings.as_slice() else {
        return None;
    };
    let (axis, count) = (hole.axis, hole.sides);
    if count < 3 {
        return None;
    }
    let across = |k: usize| {
        let angle = TAU * (k % count) as f64 / count as f64;
        (axis.x() * angle.cos() + axis.y() * angle.sin()) * hole.radius
    };
    // How far along the axis each line of the prism meets the face, and the same in the middle.
    let ends = |face: u32| {
        let face = brep.faces.get(usize::try_from(face).ok()?)?;
        let Surface::Plane(flat) = &face.surface else {
            return None;
        };
        let slope = axis.z().dot(flat.z());
        let height = |off: DVec3| (flat.origin() - axis.origin() - off).dot(flat.z()) / slope;
        let heights: Vec<f64> = (0..count).map(|k| height(across(k))).collect();
        (slope.abs() > LEAST_SLOPE).then(|| (heights, height(DVec3::ZERO)))
    };
    let ((low, from), (high, to)) = (ends(one.0)?, ends(other.0)?);
    let (low, high, one, other) = if from < to {
        (low, high, one, other)
    } else {
        (high, low, other, one)
    };
    if !low.iter().zip(&high).all(|(low, high)| high - low > NEAR) {
        return None;
    }
    let first_vertex = u32::try_from(brep.vertices.len()).ok()?;
    let first_edge = u32::try_from(brep.edges.len()).ok()?;
    let first_face = u32::try_from(brep.faces.len()).ok()?;
    let many = u32::try_from(count).ok()?;
    let corner = |k: usize, height: f64| axis.origin() + across(k) + axis.z() * height;
    for heights in [&low, &high] {
        let corners = heights.iter().enumerate();
        brep.vertices
            .extend(corners.map(|(k, height)| corner(k, *height)));
    }
    // First the edges round the lower end, then those round the upper one, then the upright ones.
    let after = |k: u32| (k + 1) % many;
    let ends = (0..many).map(|k| [k, after(k)]);
    let ends = ends.chain((0..many).map(|k| [many + k, many + after(k)]));
    for [a, b] in ends.chain((0..many).map(|k| [k, many + k])) {
        let vertices = [first_vertex + a, first_vertex + b];
        let point = |vertex: u32| brep.vertices.get(usize::try_from(vertex).ok()?).copied();
        let (start, end) = (point(vertices[0])?, point(vertices[1])?);
        brep.edges.push(Edge {
            curve: Curve::Line {
                origin: start,
                direction: end - start,
            },
            range: [0.0, 1.0],
            vertices,
        });
    }
    let used = |edge: u32, forward: bool| EdgeUse {
        edge: first_edge + edge,
        forward,
    };
    // Each side looks at the axis.
    for (k, place) in (0..many).zip(0..count) {
        let along = across(place) - across(place + 1);
        let frame = Frame::new(axis.origin() + across(place), along, axis.z()).ok()?;
        brep.faces.push(Face {
            surface: Surface::Plane(frame),
            forward: true,
            loops: vec![Loop::Edges(vec![
                used(k, false),
                used(2 * many + k, true),
                used(many + k, true),
                used(2 * many + after(k), false),
            ])],
        });
    }
    let mut outline = |(face, place): &(u32, usize), ring: Vec<EdgeUse>| {
        let face = brep.faces.get_mut(usize::try_from(*face).ok()?)?;
        *face.loops.get_mut(*place)? = Loop::Edges(ring);
        Some(())
    };
    outline(one, (0..many).map(|k| used(k, true)).collect())?;
    outline(
        other,
        (0..many).rev().map(|k| used(many + k, false)).collect(),
    )?;
    let round = PI * hole.radius * hole.radius;
    let flat = count as f64 / 2.0 * hole.radius * hole.radius * (TAU / count as f64).sin();
    let left = (round - flat) * (from - to).abs();
    Some(((first_face..first_face + many).collect(), left))
}

/// The boundary without the faces that are `gone` and without their edges. `sides` take the place of some of them.
fn compact(brep: &Brep, sides: &BTreeMap<u32, Vec<u32>>, gone: &BTreeSet<u32>) -> Option<Brep> {
    let mut made = Brep {
        faces: Vec::new(),
        edges: Vec::new(),
        ..brep.clone()
    };
    let mut edges = BTreeMap::<u32, u32>::new();
    for piece in &mut made.pieces {
        for shell in &mut piece.shells {
            let mut own = Vec::with_capacity(shell.len());
            for index in shell.iter() {
                let instead = sides.get(index).map(Vec::as_slice).unwrap_or_default();
                let kept = (!gone.contains(index)).then_some(index);
                for index in kept.into_iter().chain(instead) {
                    let mut face = brep.faces.get(usize::try_from(*index).ok()?)?.clone();
                    for ring in &mut face.loops {
                        let Loop::Edges(ring) = ring else { continue };
                        for used in ring {
                            let next = u32::try_from(made.edges.len()).ok()?;
                            let edge = brep.edges.get(usize::try_from(used.edge).ok()?)?;
                            used.edge = *edges.entry(used.edge).or_insert_with(|| {
                                made.edges.push(edge.clone());
                                next
                            });
                        }
                    }
                    own.push(u32::try_from(made.faces.len()).ok()?);
                    made.faces.push(face);
                }
            }
            *shell = own;
        }
    }
    Some(made)
}
