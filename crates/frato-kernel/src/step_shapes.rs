//! STEP files of other programs as boundaries, which a drawing can keep.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

use cad_values::brep as record;
use frato_geom::brep::{
    Curve, Edge, EdgeUse, Face, Loop, Piece, SplineCurve, SplineSurface, Surface,
};
use frato_geom::{Brep, DVec3, Frame};
use solidcore_ops::eval_curve::ExactCurve;
use solidcore_ops::eval_surface::ExactSurface;
use solidcore_step::topology::{MIN_TOLERANCE, read_solids_with};

use crate::brep::Projected;
use crate::step::{Matrix, read_exchange, uses};
use crate::{Result, worker};

/// How far the axes of a place may be off from being square and of length one.
const ASKEW: f64 = 1e-6;
/// Into how many stretches an arc is divided to follow its angle.
const STRETCHES: u32 = 8;

/// One body of a STEP file, a solid or an open surface.
#[derive(Debug, Clone, PartialEq)]
pub struct StepShape {
    pub name: Option<String>,
    pub brep: Brep,
    /// Everywhere the file puts it.
    pub places: Vec<Frame>,
}

/// What a STEP file holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StepShapes {
    pub shapes: Vec<StepShape>,
    /// Why some bodies or places of bodies are missing, one text for each.
    pub missing: Vec<String>,
}

/// Every body of a STEP file as its boundary, once however often it is used. In contrast to [`crate::from_step`] no
/// solid is made of it, and what cannot be read is left out and named.
pub fn step_shapes(text: &str) -> Result<StepShapes> {
    let text = text.to_owned();
    worker::run(move || {
        let file = read_exchange(&text)?;
        let read = read_solids_with(&file, &Projected);
        let known: BTreeSet<u64> = read.solids.iter().map(|solid| solid.item).collect();
        let mut places = BTreeMap::<u64, Vec<Matrix>>::new();
        for (id, matrix) in uses(&file, &known)? {
            places.entry(id).or_default().push(matrix);
        }
        let mut found = StepShapes::default();
        for failure in read.failures {
            let why = format!("#{}: {}", failure.item, failure.message);
            found.missing.push(why);
        }
        for solid in read.solids {
            let brep = match boundary(&solid.brep) {
                Ok(brep) => brep,
                Err(why) => {
                    found.missing.push(format!("#{}: {why}", solid.item));
                    continue;
                }
            };
            let matrices = places.remove(&solid.item).unwrap_or_default();
            let mut frames = Vec::with_capacity(matrices.len());
            for matrix in &matrices {
                match place(matrix) {
                    Some(frame) => frames.push(frame),
                    None => found.missing.push(format!(
                        "#{}: it is placed as a mirror image or with another size",
                        solid.item
                    )),
                }
            }
            if !frames.is_empty() {
                found.shapes.push(StepShape {
                    name: Some(solid.name).filter(|name| !name.trim().is_empty()),
                    brep,
                    places: frames,
                });
            }
        }
        Ok(found)
    })
}

/// A place that neither mirrors nor changes the size.
fn place(matrix: &Matrix) -> Option<Frame> {
    let [x, y, z, origin] = matrix.map(|[x, y, z, _]| DVec3::new(x, y, z));
    let frame = Frame::new(origin, x, y).ok()?;
    let near = |a: DVec3, b: DVec3| (a - b).length() < ASKEW;
    (near(frame.x(), x) && near(frame.y(), y) && near(frame.z(), z)).then_some(frame)
}

pub(crate) type Told<T> = std::result::Result<T, String>;

/// The boundary that a record of SolidCore describes.
pub(crate) fn boundary(from: &record::Brep) -> Told<Brep> {
    let edges = from.edges.iter().map(edge).collect::<Told<_>>()?;
    // Every bounded region that is no hollow is a piece of the body. What bounds no region is a surface.
    let mut pieces = Vec::new();
    let mut closed = BTreeSet::<u32>::new();
    for region in from.regions.iter().skip(1) {
        closed.extend(&region.shells);
        if !region.void {
            pieces.push(region.shells.clone());
        }
    }
    let open = (0u32..).take(from.shells.len());
    pieces.extend(
        open.filter(|shell| !closed.contains(shell))
            .map(|s| vec![s]),
    );

    let mut faces: Vec<Option<Face>> = from.faces.iter().map(|_| None).collect();
    let mut kept = Vec::new();
    for shells in pieces {
        let mut piece = Piece::default();
        for shell in shells {
            let record::Shell::Faces { faces: sides, .. } = item(&from.shells, shell)? else {
                continue;
            };
            for side in sides {
                let place = usize::try_from(side.face).map_err(|_| LACKS)?;
                let made = face(item(&from.faces, side.face)?, side.forward)?;
                if faces.get_mut(place).ok_or(LACKS)?.replace(made).is_some() {
                    return Err("two of its parts share a face".into());
                }
            }
            piece
                .shells
                .push(sides.iter().map(|side| side.face).collect());
        }
        if !piece.shells.is_empty() {
            kept.push(piece);
        }
    }
    let faces: Option<Vec<Face>> = faces.into_iter().collect();
    let brep = Brep {
        tolerance: from.tolerance.clamp(MIN_TOLERANCE, 1.0),
        vertices: from.vertices.iter().map(|v| point(v.point)).collect(),
        edges,
        faces: faces.ok_or("one of its faces belongs to nothing")?,
        pieces: kept,
        wires: Vec::new(),
    };
    if brep.faces.is_empty() {
        return Err("it has no faces".into());
    }
    brep.check().map_err(|error| error.to_string())?;
    Ok(brep)
}

const LACKS: &str = "it names something that is not there";

fn item<T>(items: &[T], index: u32) -> Told<&T> {
    let place = usize::try_from(index).map_err(|_| LACKS)?;
    Ok(items.get(place).ok_or(LACKS)?)
}

fn point(at: [f64; 3]) -> DVec3 {
    DVec3::from_array(at)
}

fn frame(from: &record::Frame) -> Told<Frame> {
    axes(from.origin, point(from.x_axis), point(from.y_axis))
}

fn axes(origin: [f64; 3], x: DVec3, y: DVec3) -> Told<Frame> {
    Frame::new(point(origin), x, y).map_err(|error| error.to_string())
}

/// An edge. SolidCore may keep an arc as a spline and only say which circle it is; then the angles are found from
/// points of the spline, and the circle is turned over where the spline runs against it.
fn edge(from: &record::Edge) -> Told<Edge> {
    let as_is = |curve: Curve| Edge {
        curve,
        range: from.interval,
        vertices: from.vertices,
    };
    let Some(spline) = &from.nurbs else {
        return Ok(as_is(curve(&from.curve)?));
    };
    let (round, radii) = match &from.curve {
        record::Curve::Circle { frame: at, radius } => (frame(at)?, [*radius; 2]),
        record::Curve::Ellipse { frame: at, radii } => (frame(at)?, *radii),
        _ => return Ok(as_is(curve(spline)?)),
    };
    let exact = ExactCurve::new(spline).map_err(|error| error.to_string())?;
    let [from_t, to_t] = from.interval;
    let angle = |step: u32| {
        let t = from_t + (to_t - from_t) * f64::from(step) / f64::from(STRETCHES);
        let at = exact.point(t).ok_or("one of its edges has no points")?;
        let local = round.point_to_local(DVec3::new(at.x, at.y, at.z));
        Ok::<_, String>((local.y / radii[1]).atan2(local.x / radii[0]))
    };
    let start = angle(0)?;
    let (mut last, mut turned) = (start, 0.0);
    for step in 1..=STRETCHES {
        let next = angle(step)?;
        turned += (next - last + PI).rem_euclid(TAU) - PI;
        last = next;
    }
    let (round, start) = if turned < 0.0 {
        (
            axes(round.origin().to_array(), round.x(), -round.y())?,
            -start,
        )
    } else {
        (round, start)
    };
    let curve = match &from.curve {
        record::Curve::Circle { radius, .. } => Curve::Circle {
            frame: round,
            radius: *radius,
        },
        _ => Curve::Ellipse {
            frame: round,
            radii,
        },
    };
    Ok(Edge {
        curve,
        range: [start, start + turned.abs()],
        vertices: from.vertices,
    })
}

fn curve(from: &record::Curve) -> Told<Curve> {
    let spline = |knots: &[f64], points: Vec<DVec3>, weights| {
        Ok(Curve::Spline(SplineCurve {
            degree: degree(knots, points.len())?,
            knots: knots.to_vec(),
            points,
            weights,
        }))
    };
    match from {
        record::Curve::Line { start, end } => Ok(Curve::Line {
            origin: point(*start),
            direction: point(*end) - point(*start),
        }),
        record::Curve::Circle { frame: at, radius } => Ok(Curve::Circle {
            frame: frame(at)?,
            radius: *radius,
        }),
        record::Curve::Ellipse { frame: at, radii } => Ok(Curve::Ellipse {
            frame: frame(at)?,
            radii: *radii,
        }),
        record::Curve::Polyline { points } => {
            // From corner to corner in steps of one, the first and the last twice.
            let last = points.len().saturating_sub(1);
            let inner = (0u32..).take(points.len()).map(f64::from);
            let end = f64::from(u32::try_from(last).map_err(|_| "it is too large")?);
            let knots: Vec<f64> = std::iter::once(0.0).chain(inner).chain([end]).collect();
            spline(&knots, points.iter().copied().map(point).collect(), None)
        }
        record::Curve::Spline { knots, points } => {
            spline(knots, points.iter().copied().map(point).collect(), None)
        }
        record::Curve::RationalSpline { knots, homogeneous } => {
            let (points, weights) = weighted(homogeneous);
            spline(knots, points, Some(weights))
        }
        record::Curve::SurfaceIntersection { .. } => {
            Err("one of its edges is only given by the surfaces that meet there".into())
        }
    }
}

fn degree(knots: &[f64], points: usize) -> Told<usize> {
    let degree = knots.len().checked_sub(points + 1);
    Ok(degree.ok_or("a curve has too few knots")?)
}

fn weighted(homogeneous: &[[f64; 4]]) -> (Vec<DVec3>, Vec<f64>) {
    let points = homogeneous.iter();
    points
        .map(|[x, y, z, w]| (DVec3::new(*x, *y, *z) / *w, *w))
        .unzip()
}

/// A face as it looks out of the material. The record gives side and outlines by the normal of the form that it
/// measures the face on, which need not be the normal of the surface that this form stands for.
fn face(from: &record::Face, forward: bool) -> Told<Face> {
    let (surface, opposite) = surface(from)?;
    let loops = from.loops.iter().map(|ring| match ring {
        record::Loop::Vertex { vertex } => Loop::Vertex(*vertex),
        record::Loop::Edges { edges } => {
            let uses = edges.iter().map(|used| EdgeUse {
                edge: used.edge,
                forward: used.forward == forward,
            });
            Loop::Edges(if forward {
                uses.collect()
            } else {
                uses.rev().collect()
            })
        }
    });
    Ok(Face {
        surface,
        forward: forward != opposite,
        loops: loops.collect(),
    })
}

/// The surface, and whether the form that the record measures the face on has the opposite normal.
fn surface(from: &record::Face) -> Told<(Surface, bool)> {
    let round = match &from.surface {
        record::Surface::Cylinder { frame: at, radius } => Surface::Cylinder {
            frame: frame(at)?,
            radius: *radius,
        },
        record::Surface::Cone {
            frame: at,
            radius_at_origin,
            half_angle,
        } => Surface::Cone {
            frame: frame(at)?,
            radius: *radius_at_origin,
            half_angle: *half_angle,
        },
        record::Surface::Sphere { frame: at, radius } => Surface::Sphere {
            frame: frame(at)?,
            radius: *radius,
        },
        record::Surface::BallPatch { center, radius } => Surface::Sphere {
            frame: axes(*center, DVec3::X, DVec3::Y)?,
            radius: *radius,
        },
        record::Surface::Torus {
            frame: at,
            major_radius,
            minor_radius,
            ..
        } => Surface::Torus {
            frame: frame(at)?,
            major: *major_radius,
            minor: *minor_radius,
        },
        other => return Ok((free(from.nurbs.as_ref().unwrap_or(other))?, false)),
    };
    let Some(form) = &from.nurbs else {
        return Ok((round, false));
    };
    let form = ExactSurface::new(form).map_err(|error| error.to_string())?;
    let [across, up] = from.domain.map(|[low, high]| f64::midpoint(low, high));
    let (at, along_u, along_v) = form
        .derivs(across, up)
        .ok_or("one of its faces has no middle")?;
    let vector = |v: solidcore_record::Vec3| DVec3::new(v.x, v.y, v.z);
    let normal = vector(along_u).cross(vector(along_v));
    let opposite = outward(&round, vector(at)).dot(normal) < 0.0;
    Ok((round, opposite))
}

/// Away from the axis or the centre of a round surface, at a point of it.
fn outward(round: &Surface, at: DVec3) -> DVec3 {
    let beside = |frame: &Frame| {
        let off = at - frame.origin();
        off - frame.z() * off.dot(frame.z())
    };
    match round {
        Surface::Plane(frame) => frame.z(),
        Surface::Cylinder { frame, .. } => beside(frame),
        Surface::Cone {
            frame, half_angle, ..
        } => beside(frame).normalize_or_zero() - frame.z() * half_angle.tan(),
        Surface::Sphere { frame, .. } => at - frame.origin(),
        Surface::Torus { frame, major, .. } => {
            at - (frame.origin() + beside(frame).normalize_or_zero() * *major)
        }
        Surface::Spline(_) => DVec3::ZERO,
    }
}

/// A plane or a spline.
fn free(from: &record::Surface) -> Told<Surface> {
    let spline = |knots: [&Vec<f64>; 2], points: Vec<Vec<DVec3>>, weights| {
        let columns = points.first().map_or(0, Vec::len);
        let [u, v] = knots;
        Ok(Surface::Spline(SplineSurface {
            degrees: [degree(u, points.len())?, degree(v, columns)?],
            knots: [u.clone(), v.clone()],
            points,
            weights,
        }))
    };
    match from {
        record::Surface::Plane {
            origin,
            u_axis,
            v_axis,
        } => Ok(Surface::Plane(axes(
            *origin,
            point(*u_axis),
            point(*v_axis),
        )?)),
        record::Surface::PlaneThrough {
            origin,
            u_point,
            v_point,
        } => {
            let from = point(*origin);
            let (u, v) = (point(*u_point) - from, point(*v_point) - from);
            Ok(Surface::Plane(axes(*origin, u, v)?))
        }
        record::Surface::Spline {
            u_knots,
            v_knots,
            points,
        } => {
            let rows = points.iter();
            let rows = rows.map(|row| row.iter().copied().map(point).collect());
            spline([u_knots, v_knots], rows.collect(), None)
        }
        record::Surface::RationalSpline {
            u_knots,
            v_knots,
            homogeneous,
        } => {
            let (points, weights) = homogeneous.iter().map(|row| weighted(row)).unzip();
            spline([u_knots, v_knots], points, Some(weights))
        }
        _ => Err(
            "one of its faces lies on a surface that is only described by how it was made".into(),
        ),
    }
}
