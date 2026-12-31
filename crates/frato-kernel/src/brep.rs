//! Solids and display meshes from a boundary as other programs store it.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use std::sync::Arc;

use cad_values::brep as record;
use frato_geom::brep::{Curve, EdgeUse, Face, Loop, Surface};
use frato_geom::{Brep, DVec3, Frame, Mesh};
use solidcore_ops::eval_curve::ExactCurve;
use solidcore_ops::eval_surface::ExactSurface;
use solidcore_ops::pcurve::{TrimFace, Trims};
use solidcore_ops::{Body, CheckLevel};
use solidcore_step::assembly::{Assembly, Bound, Kind, SweptSurface, spline_curve, spline_surface};
use solidcore_step::topology::{DEFAULT_TOLERANCE, MAX_FIT_TOLERANCE, MIN_TOLERANCE};

use crate::error::failed;
use crate::shape::LARGEST;
use crate::{KernelError, MeshQuality, Result, Solid, mesh, worker};

/// A body of more faces than this is taken as it is or not at all: to repair one of 4000 takes minutes, and a call of the
/// kernel cannot be broken off.
pub const MOST_REPAIRED: usize = 2_000;

/// What can be shown of a boundary, see [`mesh_brep`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Skin {
    /// Triangles are numbered by the faces of the boundary.
    pub mesh: Mesh,
    /// Faces that cannot be shown, and why.
    pub missing: Vec<(u32, KernelError)>,
}

impl Solid {
    /// The solid inside a closed boundary, checked as with [`Solid::check`]. An open boundary is an
    /// error, as is one that does not fit together; [`mesh_brep`] can still show it.
    pub fn from_brep(brep: &Brep) -> Result<Self> {
        let brep = brep.clone();
        worker::run(move || {
            let body = body(&brep)?;
            Ok(Self {
                body: Arc::new(body),
            })
        })
    }
}

/// Triangles and lines for a boundary that is no solid: a surface, lines only, or a solid with
/// damage. Every face is meshed alone, and a face that cannot be is left out.
pub fn mesh_brep(brep: &Brep, quality: MeshQuality) -> Result<Skin> {
    let brep = brep.clone();
    worker::run(move || skin(&brep, quality))
}

pub(crate) fn body(brep: &Brep) -> Result<Body> {
    if !brep.is_closed() {
        return Err(KernelError::Invalid(
            "its faces do not close all round, so it is a surface".into(),
        ));
    }
    let kind = match brep.pieces.as_slice() {
        [piece] if piece.shells.len() == 1 => Kind::Solid,
        [_] => Kind::Voids,
        pieces if pieces.iter().all(|piece| piece.shells.len() == 1) => Kind::Model,
        _ => return Err(refused("several separate parts with hollows inside".into())),
    };
    let shells = brep.pieces.iter().flat_map(|piece| &piece.shells);
    let aligned = rims_in_line(brep);
    let mut builder = Builder::new(&aligned);
    let shells = shells
        .map(|shell| shell.iter().map(|face| builder.face(*face)).collect())
        .collect::<Result<Vec<_>>>()?;
    let record = builder.finish(shells, kind)?;
    // SolidCore's repair helps where points lie some thousandths of a millimetre beside their
    // curves. For some small turned bodies it takes seconds, so it only runs where it is needed.
    checked(&record, true).or_else(|error| match brep.faces.len() {
        0..=MOST_REPAIRED => checked(&record, false),
        _ => Err(error),
    })
}

/// The boundary with the full circles round one axis all starting in the same direction. A circle may
/// start anywhere. SolidCore draws the seam of a round face from start to start, and where these lie
/// at different angles, it cuts one circle in two. If that circle sits a hair beside the axis, the
/// seam comes out askew by as much, and SolidCore's own check refuses the body.
fn rims_in_line(brep: &Brep) -> Cow<'_, Brep> {
    let mut ends = BTreeMap::<u32, usize>::new();
    let loops = brep.faces.iter().flat_map(|face| &face.loops);
    let points = loops.filter_map(|ring| match ring {
        Loop::Vertex(vertex) => Some(*vertex),
        Loop::Edges(_) => None,
    });
    let corners = brep.edges.iter().flat_map(|edge| edge.vertices);
    for vertex in corners.chain(points) {
        *ends.entry(vertex).or_default() += 1;
    }
    // A full circle whose start is no corner of anything else.
    let rim = |ring: &Loop| {
        let Loop::Edges(uses) = ring else { return None };
        let [EdgeUse { edge: index, .. }] = uses.as_slice() else {
            return None;
        };
        let edge = item(&brep.edges, *index, "edge").ok()?;
        let Curve::Circle { frame, .. } = &edge.curve else {
            return None;
        };
        let ([start, end], [from, to]) = (edge.vertices, edge.range);
        let full = start == end && (to - from - TAU).abs() < 1e-9;
        (full && ends.get(&start) == Some(&2)).then_some((*index, *frame))
    };
    // For each round face the rims about its own axis, and for each rim the faces it belongs to.
    let mut faces: Vec<Vec<(u32, Frame)>> = Vec::new();
    let mut at_rim = BTreeMap::<u32, Vec<usize>>::new();
    let reach = brep.tolerance.max(MIN_TOLERANCE);
    for face in &brep.faces {
        let (Surface::Cylinder { frame: axis, .. }
        | Surface::Cone { frame: axis, .. }
        | Surface::Sphere { frame: axis, .. }
        | Surface::Torus { frame: axis, .. }) = &face.surface
        else {
            continue;
        };
        let mut rims: Vec<_> = face.loops.iter().filter_map(rim).collect();
        rims.retain(|(_, circle)| {
            let tilt = circle.z().cross(axis.z()).length();
            beside(axis, circle.origin()).length() <= reach && tilt < 1e-6
        });
        for (edge, _) in &rims {
            at_rim.entry(*edge).or_default().push(faces.len());
        }
        faces.push(rims);
    }
    let mut turned = Cow::Borrowed(brep);
    for first in 0..faces.len() {
        // All rims that hang together by such faces.
        let (mut rims, mut next) = (BTreeMap::new(), vec![first]);
        while let Some(face) = next.pop() {
            for (edge, circle) in faces.get_mut(face).map(std::mem::take).unwrap_or_default() {
                if rims.insert(edge, circle).is_none() {
                    next.extend(at_rim.get(&edge).into_iter().flatten());
                }
            }
        }
        if rims.len() > 1 {
            start_together(turned.to_mut(), &rims);
        }
    }
    turned
}

/// Lets all these circles start in the direction in which the first one starts.
fn start_together(brep: &mut Brep, rims: &BTreeMap<u32, Frame>) -> Option<()> {
    let (first, axis) = rims.first_key_value()?;
    let first = item(&brep.edges, *first, "edge").ok()?;
    let direction = beside(axis, first.curve.point(first.range[0])?);
    for (index, circle) in rims {
        let edge = brep.edges.get_mut(usize::try_from(*index).ok()?)?;
        let vertex = usize::try_from(edge.vertices[0]).ok()?;
        if let Curve::Circle { frame, .. } = &mut edge.curve {
            let across = circle.z().cross(direction);
            *frame = Frame::new(circle.origin(), direction, across).ok()?;
        }
        edge.range = [0.0, TAU];
        *brep.vertices.get_mut(vertex)? = edge.curve.point(0.0)?;
    }
    Some(())
}

/// From the axis of a frame to a point, square to the axis.
fn beside(axis: &Frame, point: DVec3) -> DVec3 {
    let off = point - axis.origin();
    off - axis.z() * off.dot(axis.z())
}

/// The body of a record if it passes every test, repaired first unless it is `trusted`.
pub(crate) fn checked(record: &record::Brep, trusted: bool) -> Result<Body> {
    const CHECKING: &str = "checking the imported solid";
    let (body, _) = Body::from_record(record, trusted).map_err(failed(IMPORTING))?;
    let report = body.check(CheckLevel::All).map_err(failed(CHECKING))?;
    if !report.is_valid() {
        return Err(KernelError::Invalid(report.text));
    }
    body.check_solid().map_err(failed(CHECKING))?;
    Ok(body)
}

fn skin(brep: &Brep, quality: MeshQuality) -> Result<Skin> {
    let mut skin = Skin::default();
    let size = brep.bounds().map_or(0.0, |bounds| bounds.size().length());
    let all: Vec<u32> = (0u32..).take(brep.faces.len()).collect();
    for index in all.iter().copied() {
        match face_mesh(brep, index, quality) {
            Ok(face) => append(&mut skin.mesh, face, index)?,
            Err(error) => skin.missing.push((index, error)),
        }
    }
    let seams: BTreeSet<u32> = brep
        .uses(&all)
        .into_iter()
        .filter(|(_, faces)| matches!(faces.as_slice(), [a, b] if a == b))
        .map(|(edge, _)| edge)
        .collect();
    let deviation = match quality {
        MeshQuality::Display => size / 1000.0,
        MeshQuality::Export => size / 5000.0,
    };
    let edges = (0u32..).zip(&brep.edges);
    skin.mesh.edges = edges
        .filter(|(index, _)| !seams.contains(index))
        .map(|(_, edge)| edge.polyline(deviation))
        .filter(|line| !line.is_empty())
        .collect();
    Ok(skin)
}

/// One face as a surface of its own.
fn face_mesh(brep: &Brep, index: u32, quality: MeshQuality) -> Result<Mesh> {
    let mut builder = Builder::new(brep);
    let face = builder.face(index)?;
    let record = builder.finish(vec![vec![face]], Kind::Model)?;
    let (body, _) = Body::from_record(&record, true).map_err(failed(IMPORTING))?;
    mesh::of(&body, quality)
}

fn append(whole: &mut Mesh, part: Mesh, face: u32) -> Result<()> {
    let first = u32::try_from(whole.positions.len())
        .map_err(|_| KernelError::Mesh("it has too many corners".into()))?;
    let count = part.triangles.len();
    whole.positions.extend(part.positions);
    whole.normals.extend(part.normals);
    let moved = part.triangles.into_iter();
    whole
        .triangles
        .extend(moved.map(|corners| corners.map(|corner| corner.saturating_add(first))));
    whole
        .triangle_faces
        .extend(std::iter::repeat_n(face, count));
    Ok(())
}

const IMPORTING: &str = "building the imported solid";

fn refused(reason: String) -> KernelError {
    KernelError::Failed {
        operation: IMPORTING,
        reason,
    }
}

fn item<'a, T>(items: &'a [T], index: u32, what: &str) -> Result<&'a T> {
    usize::try_from(index)
        .ok()
        .and_then(|place| items.get(place))
        .ok_or_else(|| refused(format!("there is no {what} {index}")))
}

/// Hands a boundary to SolidCore's import stage, which finds the trims, puts seams into round faces
/// and turns the faces to the outside.
struct Builder<'a> {
    brep: &'a Brep,
    assembly: Assembly<'static>,
    /// For each vertex and edge of the boundary its number in the assembly, once it is there.
    vertices: BTreeMap<u32, u32>,
    edges: BTreeMap<u32, u32>,
}

impl<'a> Builder<'a> {
    fn new(brep: &'a Brep) -> Self {
        let tolerance = if brep.tolerance.is_nan() {
            DEFAULT_TOLERANCE
        } else {
            brep.tolerance.clamp(MIN_TOLERANCE, MAX_FIT_TOLERANCE)
        };
        Self {
            brep,
            assembly: Assembly::new(tolerance, Some(&Projected)).anchoring_lines(),
            vertices: BTreeMap::new(),
            edges: BTreeMap::new(),
        }
    }

    /// These shells in the form that SolidCore makes a body from.
    fn finish(self, shells: Vec<Vec<(u32, bool)>>, kind: Kind) -> Result<record::Brep> {
        let made = self.assembly.finish(0, String::new(), shells, kind);
        Ok(made.map_err(refused)?.brep)
    }

    fn vertex(&mut self, index: u32) -> Result<u32> {
        if let Some(vertex) = self.vertices.get(&index) {
            return Ok(*vertex);
        }
        let point = item(&self.brep.vertices, index, "vertex")?;
        // Also refuses what is not a number.
        if !point.to_array().iter().all(|value| value.abs() <= LARGEST) {
            return Err(KernelError::OutOfRange("distance from the origin"));
        }
        let added = self.assembly.add_vertex(point.to_array());
        let vertex = added.map_err(refused)?;
        self.vertices.insert(index, vertex);
        Ok(vertex)
    }

    fn edge(&mut self, index: u32) -> Result<u32> {
        if let Some(known) = self.edges.get(&index) {
            return Ok(*known);
        }
        let edge = item(&self.brep.edges, index, "edge")?;
        let ends = [
            self.vertex(edge.vertices[0])?,
            self.vertex(edge.vertices[1])?,
        ];
        // The second value says whether the two points are the wrong way round. The curve decides.
        let (made, _) = self
            .assembly
            .add_edge(u64::from(index), curve(&edge.curve)?, edge.range, ends)
            .map_err(refused)?;
        self.edges.insert(index, made);
        Ok(made)
    }

    /// The face in the assembly and its side. SolidCore wants loops as seen against the surface's
    /// own normal, we have them as seen against the way the face looks.
    fn face(&mut self, index: u32) -> Result<(u32, bool)> {
        let face = item(&self.brep.faces, index, "face")?;
        let mut bounds = face
            .loops
            .iter()
            .map(|ring| self.bound(ring))
            .collect::<Result<Vec<_>>>()?;
        let (surface, opposite) = self.surface(face, &bounds)?;
        let forward = face.forward != opposite;
        if !forward {
            for bound in &mut bounds {
                if let Bound::Edges(uses) = bound {
                    uses.reverse();
                    for (_, along) in uses {
                        *along = !*along;
                    }
                }
            }
        }
        let made = self
            .assembly
            .add_face(u64::from(index), surface, bounds, None, forward)
            .map_err(refused)?;
        Ok((made, forward))
    }

    fn bound(&mut self, ring: &Loop) -> Result<Bound> {
        Ok(match ring {
            Loop::Vertex(vertex) => Bound::Vertex(self.vertex(*vertex)?),
            Loop::Edges(uses) => {
                let uses = uses
                    .iter()
                    .map(|EdgeUse { edge, forward }| Ok((self.edge(*edge)?, *forward)));
                Bound::Edges(uses.collect::<Result<_>>()?)
            }
        })
    }

    /// The surface and whether its normal is the opposite of ours.
    fn surface(&self, face: &Face, bounds: &[Bound]) -> Result<(record::Surface, bool)> {
        let surface = match &face.surface {
            Surface::Plane(frame) => record::Surface::Plane {
                origin: frame.origin().to_array(),
                u_axis: frame.x().to_array(),
                v_axis: frame.y().to_array(),
            },
            Surface::Cylinder { frame, radius } => record::Surface::Cylinder {
                frame: axes(frame),
                radius: *radius,
            },
            Surface::Cone {
                frame,
                radius,
                half_angle,
            } => {
                let cone = SweptSurface::Cone {
                    frame: axes(frame),
                    radius: *radius,
                    half_angle: *half_angle,
                };
                return self.assembly.swept_surface(&cone, bounds).map_err(refused);
            }
            Surface::Sphere { frame, radius } => record::Surface::Sphere {
                frame: axes(frame),
                radius: *radius,
            },
            Surface::Torus {
                frame,
                major,
                minor,
            } => record::Surface::Torus {
                frame: axes(frame),
                major_radius: *major,
                minor_radius: *minor,
                tube_start: 0.0,
            },
            Surface::Spline(spline) => {
                let rows = spline.points.iter();
                let points: Vec<_> = rows.map(|row| arrays(row)).collect();
                let weights = spline.weights.as_deref();
                spline_surface(spline.degrees, spline.knots.clone(), &points, weights)
                    .map_err(refused)?
            }
        };
        Ok((surface, false))
    }
}

fn curve(curve: &Curve) -> Result<record::Curve> {
    Ok(match curve {
        Curve::Line { origin, direction } => record::Curve::Line {
            start: origin.to_array(),
            end: (*origin + *direction).to_array(),
        },
        Curve::Circle { frame, radius } => record::Curve::Circle {
            frame: axes(frame),
            radius: *radius,
        },
        Curve::Ellipse { frame, radii } => record::Curve::Ellipse {
            frame: axes(frame),
            radii: *radii,
        },
        Curve::Spline(spline) => {
            let weights = spline.weights.as_deref();
            let points = arrays(&spline.points);
            spline_curve(spline.degree, spline.knots.clone(), &points, weights).map_err(refused)?
        }
    })
}

fn axes(frame: &Frame) -> record::Frame {
    record::Frame {
        origin: frame.origin().to_array(),
        x_axis: frame.x().to_array(),
        y_axis: frame.y().to_array(),
    }
}

fn arrays(points: &[DVec3]) -> Vec<[f64; 3]> {
    points.iter().map(DVec3::to_array).collect()
}

/// Makes the outline of a face in the coordinates of its surface where there is no formula for it,
/// as for a slanted cut through a round post: points of the edge are projected onto the surface and
/// joined by a smooth cubic. SolidCore measures the result and refuses the face if it is off.
pub(crate) struct Projected;

impl Trims for Projected {
    fn trims(&self, face: &TrimFace<'_>) -> std::result::Result<Vec<Vec<record::Curve2>>, String> {
        let surface = ExactSurface::new(face.nurbs.unwrap_or(face.surface))
            .map_err(|error| error.to_string())?;
        let one = |used: &solidcore_ops::pcurve::TrimUse| {
            if let Some(known) = &used.pcurve {
                return Ok(known.clone());
            }
            let edge = usize::try_from(used.edge)
                .ok()
                .and_then(|index| face.edges.get(index))
                .ok_or("an edge is missing")?;
            let curve = ExactCurve::new(edge.nurbs.unwrap_or(edge.curve))
                .map_err(|error| error.to_string())?;
            let goal = face.tolerance.max(edge.tolerance) / 10.0;
            projected(&surface, &curve, edge.interval, goal)
                .ok_or_else(|| "an edge does not lie on its surface".to_owned())
        };
        face.loops
            .iter()
            .map(|uses| uses.iter().map(one).collect())
            .collect()
    }
}

fn projected(
    surface: &ExactSurface,
    curve: &ExactCurve,
    [start, end]: [f64; 2],
    goal: f64,
) -> Option<record::Curve2> {
    const FEWEST: usize = 16;
    const MOST: usize = 1024;
    let mut steps = FEWEST;
    loop {
        let at = |step: usize| start + (end - start) * step as f64 / steps as f64;
        let place = |step: usize, near: Option<[f64; 2]>| {
            surface.project(curve.point(at(step))?, near, MAX_FIT_TOLERANCE)
        };
        // From the middle to both ends: at an end the edge may touch the seam of a round surface,
        // where one point has two places.
        let middle = steps / 2;
        let mut near = place(middle, None)?;
        let centre = near;
        let mut places = vec![centre];
        for step in (0..middle).rev() {
            near = place(step, Some(near))?;
            places.push(near);
        }
        places.reverse();
        near = centre;
        for step in middle + 1..=steps {
            near = place(step, Some(near))?;
            places.push(near);
        }
        let line = through(&places, start, end)?;
        let off = |place: [f64; 2], t: f64| {
            let (on, wanted) = (surface.point(place)?, curve.point(t)?);
            Some(DVec3::new(on.x - wanted.x, on.y - wanted.y, on.z - wanted.z).length())
        };
        // The edge itself can lie beside the surface. More steps do not help against that.
        let own = (0..).zip(&places).try_fold(0.0f64, |most, (step, place)| {
            Some(most.max(off(*place, at(step))?))
        })?;
        let gap = (0..steps).try_fold(0.0f64, |most, step| {
            let t = (at(step) + at(step + 1)) / 2.0;
            Some(most.max(off(solidcore_ops::pcurve::eval(&line, t)?, t)?))
        })?;
        if gap <= own + goal || steps >= MOST {
            return Some(line);
        }
        steps *= 2;
    }
}

/// A cubic spline through evenly spaced places, smooth at each of them.
fn through(places: &[[f64; 2]], start: f64, end: f64) -> Option<record::Curve2> {
    let steps = places.len().checked_sub(1)?;
    let at = |step: usize| start + (end - start) * step as f64 / steps as f64;
    // The slope for one step: from neighbour to neighbour, at the ends by a parabola.
    let slope = |step: usize| -> Option<[f64; 2]> {
        let part = |axis: usize| -> Option<f64> {
            let value = |index: usize| places.get(index)?.get(axis).copied();
            Some(if step == 0 {
                (4.0 * value(1)? - 3.0 * value(0)? - value(2)?) / 2.0
            } else if step == steps {
                (3.0 * value(step)? - 4.0 * value(step - 1)? + value(step - 2)?) / 2.0
            } else {
                (value(step + 1)? - value(step - 1)?) / 2.0
            })
        };
        Some([part(0)?, part(1)?])
    };
    let mut points = vec![*places.first()?];
    let mut knots = vec![start; 4];
    for step in 0..steps {
        let (from, to) = (*places.get(step)?, *places.get(step + 1)?);
        let (leaving, arriving) = (slope(step)?, slope(step + 1)?);
        points.push([from[0] + leaving[0] / 3.0, from[1] + leaving[1] / 3.0]);
        points.push([to[0] - arriving[0] / 3.0, to[1] - arriving[1] / 3.0]);
        points.push(to);
        let (knot, times) = if step + 1 == steps {
            (end, 4)
        } else {
            (at(step + 1), 3)
        };
        knots.extend(std::iter::repeat_n(knot, times));
    }
    Some(record::Curve2::Spline { knots, points })
}
