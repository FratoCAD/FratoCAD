use std::fmt;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cad_values::brep as record;
use frato_geom::{Aabb, Brep, Cut, DVec3, Frame, Mesh, Plane, Shape};
use solidcore_ops::boolean::BooleanOp;
use solidcore_ops::{Body, CheckLevel, Order};

use crate::error::failed;
use crate::step_shapes::boundary;
use crate::{KernelError, MeshQuality, Result, cut, mesh, shape, worker};

/// Relative accuracy of volumes and areas; the kernel offers nothing finer.
const ACCURACY: f64 = 1e-8;

/// An exact solid. It never changes: a cut or a move gives a new one. Clones share their data.
#[derive(Clone)]
pub struct Solid {
    pub(crate) body: Arc<Body>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    /// The number that [`Mesh::triangle_faces`] uses for this face.
    pub index: u32,
    pub area: f64,
    /// Through the middle of a flat face, its normal pointing out of the material. `None` for a
    /// curved face.
    pub plane: Option<Plane>,
}

/// What two solids share: the volume, how deep they stand in each other and the box around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Common {
    pub volume: f64,
    /// The least extent of the shared body across one of its flat faces or along an axis, in
    /// millimetres. Of a body that is more than [`THIN`] thick on average it is only known that it
    /// is at least so deep.
    pub depth: f64,
    pub bounds: Aabb,
}

/// Bodies thicker than this on average are not measured any closer, in millimetres.
const THIN: f64 = 1.0;

/// Boxes that share less than this along some axis do not meet, in millimetres.
const LEAST_SHARED: f64 = 1e-4;

/// A corner of what two bodies share lies no further outside the box of either, in millimetres.
const OUTSIDE: f64 = 1e-3;

/// What two bodies share, with `around` as the box that is common to their own. With faces that are 1e-5 mm out of
/// line the kernel now and then refuses its answer, or takes one of the bodies for it. The other way round, or with
/// both made anew, it mostly succeeds.
fn common_body(first: &Body, second: &Body, around: &Aabb) -> Result<Option<Body>> {
    let doing = "finding the common part";
    let find = |first: &Body, second: &Body| {
        let both = shape::combined(first, second, BooleanOp::Intersect, doing)?;
        if let Some(both) = &both {
            let (record, _) = both.to_record().map_err(failed(doing))?;
            let mut corners = record.vertices.iter().map(|own| DVec3::from(own.point));
            let is_outside =
                |at: DVec3| (around.min - at).max(at - around.max).max_element() > OUTSIDE;
            if corners.any(is_outside) {
                return Err(KernelError::Failed {
                    operation: doing,
                    reason: "the answer reaches out of both bodies".to_owned(),
                });
            }
        }
        Ok(both)
    };
    find(first, second).or_else(|error| {
        let turned = find(second, first).or_else(|_| {
            let again = shape::remade(first, doing)?;
            find(&again, &shape::remade(second, doing)?)
        });
        turned.map_err(|_| error)
    })
}

/// See [`Common::depth`]. A body between two planes with the distance d has no more volume than d
/// times half its surface. So one that is thick on average is thick across every direction, and the
/// others are measured across their faces: a sheet has two that are parallel to it.
/// A face that cannot be measured is left out: the body then counts as deeper than it is, never as
/// a thinner one.
fn depth(body: &Body, volume: f64, around: &Aabb) -> f64 {
    let least = around.size().min_element();
    let Ok(area) = body.area(ACCURACY) else {
        return least;
    };
    let average = 2.0 * volume / area;
    if average > THIN {
        return average;
    }
    let Ok((record, order)) = body.to_record() else {
        return least;
    };
    let across = |face: usize| {
        let normal = flat_normal(body, &record, &order, face).ok()??;
        let frame = Frame::new(DVec3::ZERO, normal, normal.any_orthogonal_vector()).ok()?;
        let turned = body.copy().ok()?;
        shape::place(&turned, &frame.relative(&Frame::WORLD).ok()?).ok()?;
        Some(shape::bounds(&turned).ok()?.size().x)
    };
    (0..order.faces.len())
        .filter_map(across)
        .fold(least, f64::min)
}

/// The normal of a flat face out of the material, or `None` for a curved face.
///
/// The kernel reads it at the middle of an edge. The patch of a face can end there, and then the last digit decides
/// whether that place still counts as one of the patch. If it does not, the plane of the face says the same.
fn flat_normal(
    body: &Body,
    record: &record::Brep,
    order: &Order,
    face: usize,
) -> std::result::Result<Option<DVec3>, solidcore_ops::Error> {
    body.face_plane_normal(order, face)
        .map(|found| found.map(|normal| normal.value.into()))
        .or_else(|error| drawn_normal(record, face).map(Some).ok_or(error))
}

fn drawn_normal(record: &record::Brep, face: usize) -> Option<DVec3> {
    let uses = record.shells.iter().filter_map(|shell| match shell {
        record::Shell::Faces { faces, .. } => Some(faces),
        _ => None,
    });
    let used = uses
        .flatten()
        .find(|used| usize::try_from(used.face) == Ok(face))?;
    let record::Surface::Plane { u_axis, v_axis, .. } = &record.faces.get(face)?.surface else {
        return None;
    };
    let normal = DVec3::from(*u_axis)
        .cross(DVec3::from(*v_axis))
        .try_normalize()?;
    Some(if used.forward { normal } else { -normal })
}

impl Solid {
    pub fn from_shape(shape: &Shape) -> Result<Self> {
        Self::build(shape, &[])
    }

    /// The blank with every cut taken away. Much faster than one [`Solid::cut`] after the other.
    pub fn build(blank: &Shape, cuts: &[Cut]) -> Result<Self> {
        let (blank, cuts) = (blank.clone(), cuts.to_vec());
        worker::run(move || {
            let body = Arc::new(shape::body(&blank)?);
            Ok(Self {
                body: cut::apply(body, cut::is_flat(&blank), &cuts)?,
            })
        })
    }

    /// A cut that misses the solid changes nothing. A cut that leaves nothing is an error.
    pub fn cut(&self, cuts: &[Cut]) -> Result<Self> {
        let (body, cuts) = (Arc::clone(&self.body), cuts.to_vec());
        worker::run(move || {
            Ok(Self {
                body: cut::apply(body, false, &cuts)?,
            })
        })
    }

    /// Both in one, without the faces along which they touch.
    pub fn joined(&self, other: &Self) -> Result<Self> {
        let (first, second) = (Arc::clone(&self.body), Arc::clone(&other.body));
        worker::run(move || {
            let doing = "joining two solids";
            let both = shape::combined(&first, &second, BooleanOp::Union, doing)?;
            let both = both.ok_or_else(|| KernelError::Failed {
                operation: doing,
                reason: "nothing is left".into(),
            })?;
            Ok(Self {
                body: Arc::new(both),
            })
        })
    }

    /// The solid, seen as given in `frame`, moved into the world.
    pub fn placed(&self, frame: &Frame) -> Result<Self> {
        let frame = *frame;
        self.with_body(move |body| {
            let body = body.copy().map_err(failed("copying the solid"))?;
            shape::place(&body, &frame)?;
            Ok(Self {
                body: Arc::new(body),
            })
        })
    }

    pub fn volume(&self) -> Result<f64> {
        self.with_body(|body| {
            body.volume(ACCURACY)
                .map_err(failed("measuring the volume"))
        })
    }

    pub fn area(&self) -> Result<f64> {
        self.with_body(|body| body.area(ACCURACY).map_err(failed("measuring the area")))
    }

    /// The middle of its material: where it hangs in balance if it is the same all through.
    pub fn centroid(&self) -> Result<DVec3> {
        self.with_body(|body| {
            let doing = "finding the middle of the material";
            let measured = body.mass_properties(ACCURACY).map_err(failed(doing))?;
            Ok(measured.centroid.into())
        })
    }

    /// The exact extent along the world axes.
    pub fn bounds(&self) -> Result<Aabb> {
        self.with_body(shape::bounds)
    }

    /// The material both solids fill. `other` is moved by `frame`, which gives it in the frame of
    /// `self`; the bounds of the answer are in that frame too. `None` if the solids are apart or
    /// only touch along faces, edges or points.
    pub fn common(&self, other: &Self, frame: &Frame) -> Result<Option<Common>> {
        self.common_until(other, frame, &AtomicBool::new(false))
    }

    /// The same for as long as somebody wants to know: soon after `stop` is set it ends with an error.
    pub fn common_until(
        &self,
        other: &Self,
        frame: &Frame,
        stop: &AtomicBool,
    ) -> Result<Option<Common>> {
        let moved = other.placed(frame)?;
        let (first, second) = (Arc::clone(&self.body), Arc::clone(&moved.body));
        let work = move || {
            let (a, b) = (shape::bounds(&first)?, shape::bounds(&second)?);
            let shared = a.max.min(b.max) - a.min.max(b.min);
            if shared.min_element() <= LEAST_SHARED {
                return Ok(None);
            }
            let around = Aabb {
                min: a.min.max(b.min),
                max: a.max.min(b.max),
            };
            let Some(both) = common_body(&first, &second, &around)? else {
                return Ok(None);
            };
            let volume = both
                .volume(ACCURACY)
                .map_err(failed("measuring the volume"))?;
            let bounds = shape::bounds(&both)?;
            Ok(Some(Common {
                volume,
                depth: depth(&both, volume, &bounds),
                bounds,
            }))
        };
        worker::run_until(work, stop)
    }

    /// The pieces it consists of, each a solid: itself if it holds together. Pieces that only touch
    /// along an edge or at a point are two.
    pub fn pieces(&self) -> Result<Vec<Self>> {
        let whole = self.clone();
        self.with_body(move |body| {
            let doing = "taking the solid apart";
            let (record, _) = body.to_record().map_err(failed("reading the solid"))?;
            let regions = record.material_regions();
            if regions.len() < 2 {
                return Ok(vec![whole]);
            }
            let piece = |region: usize| {
                let part = record.part(&[region]);
                let part = part.map_err(|error| KernelError::Failed {
                    operation: doing,
                    reason: error.to_string(),
                })?;
                let (body, _) = Body::from_record(&part.brep, true).map_err(failed(doing))?;
                Ok(Self {
                    body: Arc::new(body),
                })
            };
            regions.into_iter().map(piece).collect()
        })
    }

    /// Where its edges end.
    pub fn corners(&self) -> Result<Vec<DVec3>> {
        self.with_body(|body| {
            let (record, _) = body.to_record().map_err(failed("reading the corners"))?;
            Ok(record.vertices.iter().map(|own| own.point.into()).collect())
        })
    }

    /// Its boundary: every edge and every face with the curve and the surface it lies on.
    pub fn boundary(&self) -> Result<Brep> {
        self.with_body(|body| {
            let (record, _) = body.to_record().map_err(failed("reading the boundary"))?;
            boundary(&record).map_err(|reason| KernelError::Failed {
                operation: "reading the boundary",
                reason,
            })
        })
    }

    pub fn counts(&self) -> Result<Counts> {
        self.with_body(|body| {
            let [faces, edges, vertices] = body.counts().map_err(failed("counting the faces"))?;
            Ok(Counts {
                faces,
                edges,
                vertices,
            })
        })
    }

    pub fn faces(&self) -> Result<Vec<Face>> {
        self.with_body(|body| {
            let reading = failed("reading the faces");
            let (record, order) = body.to_record().map_err(&reading)?;
            (0u32..)
                .zip(0..order.faces.len())
                .map(|(index, face)| {
                    let measured = body
                        .face_centroid(&order, face, ACCURACY)
                        .map_err(&reading)?;
                    let normal = flat_normal(body, &record, &order, face).map_err(&reading)?;
                    let plane = normal
                        .map(|normal| Plane::new(measured.centroid.into(), normal))
                        .transpose()?;
                    Ok(Face {
                        index,
                        area: measured.area,
                        plane,
                    })
                })
                .collect()
        })
    }

    /// Whether `other`, moved by `frame`, which gives it in the frame of `self`, is this solid: every face has one of
    /// its area and with its middle at the same place, and both hold the same volume.
    pub fn is_same(&self, other: &Self, frame: &Frame) -> Result<bool> {
        /// So far apart in mm are places that are the same, and by so much of itself differs a size.
        const NEAR: f64 = 1e-5;
        const ALIKE: f64 = 1e-7;
        if Arc::ptr_eq(&self.body, &other.body) && *frame == Frame::WORLD {
            return Ok(true);
        }
        let alike = |a: f64, b: f64| (a - b).abs() <= ALIKE * a.abs().max(b.abs());
        if self.counts()?.faces != other.counts()?.faces || !alike(self.volume()?, other.volume()?)
        {
            return Ok(false);
        }
        let moved = other.placed(frame)?;
        let mut left = moved.middles()?;
        Ok(self.middles()?.into_iter().all(|(middle, area)| {
            let found = left
                .iter()
                .position(|(m, a)| m.distance(middle) <= NEAR && alike(*a, area));
            found.map(|at| left.swap_remove(at)).is_some()
        }))
    }

    /// The middle and the area of every face.
    fn middles(&self) -> Result<Vec<(DVec3, f64)>> {
        self.with_body(|body| {
            let reading = failed("reading the faces");
            let (_, order) = body.to_record().map_err(&reading)?;
            let faces = (0..order.faces.len()).map(|face| {
                let measured = body
                    .face_centroid(&order, face, ACCURACY)
                    .map_err(&reading)?;
                Ok((measured.centroid.into(), measured.area))
            });
            faces.collect()
        })
    }

    /// Triangles and edge lines for display or export.
    pub fn mesh(&self, quality: MeshQuality) -> Result<Mesh> {
        self.with_body(move |body| mesh::of(body, quality))
    }

    /// Runs every validity test of the kernel, the slow ones too. A solid that touches itself along
    /// an edge or at a point fails, although its volume and its mesh are right.
    pub fn check(&self) -> Result<()> {
        self.with_body(|body| {
            let report = body
                .check(CheckLevel::All)
                .map_err(failed("checking the solid"))?;
            if !report.is_valid() {
                return Err(KernelError::Invalid(report.text));
            }
            body.check_solid()
                .map_err(|error| KernelError::Invalid(error.to_string()))
        })
    }

    pub(crate) fn with_body<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Body) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let body = Arc::clone(&self.body);
        worker::run(move || job(&body))
    }
}

impl fmt::Debug for Solid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Solid").finish_non_exhaustive()
    }
}
