//! Cuts. Shapes are united and removed together, because the kernel's work grows with the square of
//! their number when they are removed one after the other. See [`rounds`] for those that must not be.

use std::slice;
use std::sync::Arc;

use frato_geom::{Aabb, Cut, DVec2, DVec3, Frame, Plane, Shape};
use solidcore_ops::Body;
use solidcore_ops::body::Contract;
use solidcore_ops::boolean::{BooleanOp, union_all_with};

use crate::error::failed;
use crate::shape::{self, bounds, place};
use crate::{KernelError, Result};

/// A cut less deep than this misses, in millimetres. The kernel loses or refuses grooves of up to
/// 2e-5 mm.
const LEAST_DEPTH: f64 = 1e-4;
/// How far the block that stands for one side of a plane reaches past the body, in millimetres.
const OVERSHOOT: f64 = 10.0;
/// Shapes whose boxes are further apart than this count as lying apart, in millimetres.
const APART: f64 = 1e-3;
/// SolidCore moves two bodies whose common box has its middle further than 1000 mm from the origin there and back.
/// A box that is out of the middle by no more than this is left alone, in millimetres.
const OFF_MIDDLE: f64 = 900.0;
/// Prefer at most this many fast rounds, unless more are needed to keep every cut.
const MOST_GROUPS: usize = 6;

/// Where the bodies of a cut are while SolidCore works.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
    /// Wherever SolidCore moves them.
    Moved,
    /// Where they are drawn. See [`counterweight`].
    InPlace,
}

/// SolidCore moves the bodies of a cut to the origin if the middle of the box around them is more than 1000 mm away,
/// and back afterwards. The mouth of a hole that is not quite square to its face, or slants, is then an ellipse that
/// is rounded as if it lay metres away. Near the origin SolidCore allows less when the body is read, and refuses it
/// (docs/dependencies.md). Such a body is cut once more where it stands. One that is read stays as it is, and one that
/// `is_flat`, with every face plane, is not asked if all shapes cut from it are so too: it has no such edge.
pub(crate) fn apply(body: Arc<Body>, is_flat: bool, cuts: &[Cut]) -> Result<Arc<Body>> {
    let rest = cut_with(Arc::clone(&body), cuts, Work::Moved)?;
    let is_flat = is_flat && cuts.iter().all(cuts_flat);
    if is_flat || Arc::ptr_eq(&rest, &body) || is_read(&rest) {
        return Ok(rest);
    }
    match cut_with(body, cuts, Work::InPlace) {
        Ok(again) if is_read(&again) => Ok(again),
        _ => Ok(rest),
    }
}

/// Whether every face of the shape is plane. A body of another program may have any faces.
pub(crate) fn is_flat(shape: &Shape) -> bool {
    matches!(shape, Shape::Block { .. } | Shape::Prism { .. })
}

fn cuts_flat(cut: &Cut) -> bool {
    match cut {
        Cut::Remove(shape) => is_flat(shape),
        Cut::Trim(_) => true,
    }
}

/// Asked of a copy, because reading a body can add to it.
fn is_read(body: &Body) -> bool {
    body.copy().and_then(|copy| copy.to_record()).is_ok()
}

fn cut_with(body: Arc<Body>, cuts: &[Cut], work: Work) -> Result<Arc<Body>> {
    if let Some(rest) = quickly(&body, cuts, work) {
        return Ok(rest);
    }
    if cuts.len() > 1
        && let Ok(Some(rest)) = at_once(&body, cuts, Contract::Proved, work)
    {
        return Ok(rest);
    }
    // One by one, to name the cut that fails or leaves nothing.
    cuts.iter()
        .enumerate()
        .try_fold(body, |body, (index, cut)| {
            at_once(&body, slice::from_ref(cut), Contract::Proved, work)
                .map_err(|cause| KernelError::Cut {
                    index,
                    cause: Box::new(cause),
                })?
                .ok_or(KernelError::NothingLeft { index })
        })
}

/// Most of the kernel's time goes into proving that a body is sound, and it proves every step. Here only
/// what is left in the end is proved. `None` if that fails or nothing is left: then every step counts.
fn quickly(body: &Arc<Body>, cuts: &[Cut], work: Work) -> Option<Arc<Body>> {
    let rest = at_once(body, cuts, Contract::Closed, work).ok()??;
    if Arc::ptr_eq(&rest, body) || rest.check_solid().is_ok() {
        return Some(rest);
    }
    // Often it is only refused where pockets touch along an edge, and is sound when it is made anew.
    let again = shape::remade(&rest, "removing material").ok()?;
    again.check_solid().is_ok().then(|| Arc::new(again))
}

/// What the cuts leave, or `None` if that is nothing.
fn at_once(
    body: &Arc<Body>,
    cuts: &[Cut],
    contract: Contract,
    work: Work,
) -> Result<Option<Arc<Body>>> {
    let mut rest = Arc::clone(body);
    let mut tools = Vec::new();
    for cut in cuts {
        match cut {
            Cut::Remove(shape) => tools.push((shape::body(shape)?, shape)),
            Cut::Trim(plane) => match trim(rest, plane, contract, work)? {
                Some(kept) => rest = kept,
                None => return Ok(None),
            },
        }
    }
    let around = bounds(&rest)?;
    let mut meeting = Vec::new();
    for (tool, shape) in tools {
        let own = bounds(&tool)?;
        if overlap(&around, &own) {
            meeting.push(Tool {
                body: tool,
                around: own,
                boxed: Boxed::of(shape, &own),
            });
        }
    }
    for round in rounds(meeting, contract) {
        let tool =
            union_all_with(round, contract).map_err(failed("uniting the shapes to remove"))?;
        match subtract(&rest, tool, contract, work)? {
            Some(left) => rest = left,
            None => return Ok(None),
        }
    }
    Ok(Some(rest))
}

/// A shape to remove, with the box around it along the axes and one along its own.
struct Tool {
    body: Body,
    around: Aabb,
    boxed: Boxed,
}

/// With one proof at the end, prefer rounds of shapes with room between them: uniting shapes that meet is dearer
/// than removing them one after the other. With a proof at every step, prefer as few steps as possible.
///
/// Of shapes whose boxes are apart SolidCore puts one beside the other. All others go through its union, and that
/// loses bores of a row that are apart, without an error, if their axes lie 1e-11 to 1e-8 mm beside one plane. So far
/// off are the bores of a timber some hundred metres from the origin, by rounding (docs/dependencies.md).
fn rounds(tools: Vec<Tool>, contract: Contract) -> Vec<Vec<Body>> {
    let mut rounds: Vec<Vec<Tool>> = Vec::new();
    for tool in tools {
        let is_lost = |other: &Tool| {
            overlap(&other.around, &tool.around) && other.boxed.is_apart(&tool.boxed)
        };
        let apart = |other: &Tool| lie_apart(&other.around, &tool.around);
        let safe = |round: &Vec<Tool>| !round.iter().any(is_lost);
        let at = match contract {
            Contract::Proved => rounds.iter().position(safe),
            Contract::Closed => rounds
                .iter()
                .position(|round| round.iter().all(apart))
                .or_else(|| {
                    if rounds.len() < MOST_GROUPS {
                        None
                    } else {
                        rounds.iter().rposition(safe)
                    }
                }),
        };
        match at.and_then(|at| rounds.get_mut(at)) {
            Some(round) => round.push(tool),
            None => rounds.push(vec![tool]),
        }
    }
    let bodies = |round: Vec<Tool>| round.into_iter().map(|tool| tool.body).collect();
    rounds.into_iter().map(bodies).collect()
}

/// A box that may be turned: its middle, and its axes as long as from there to its sides.
struct Boxed {
    centre: DVec3,
    halves: [DVec3; 3],
}

impl Boxed {
    /// Around a shape, along the axes of its frame. What was made by another program has the box around its body.
    fn of(shape: &Shape, around: &Aabb) -> Self {
        let (frame, low, high) = match shape {
            Shape::Block { frame, size } => (frame, DVec3::ZERO, *size),
            Shape::Cylinder {
                frame,
                radius,
                height,
            } => {
                let round = DVec3::new(*radius, *radius, 0.0);
                (frame, -round, round.with_z(*height))
            }
            Shape::Prism {
                frame,
                region,
                height,
            } => {
                let corners = region.outer().iter();
                let (low, high) = corners.fold(
                    (DVec2::INFINITY, DVec2::NEG_INFINITY),
                    |(low, high), corner| (low.min(*corner), high.max(*corner)),
                );
                (frame, low.extend(0.0), high.extend(*height))
            }
            Shape::Body { .. } => (&Frame::WORLD, around.min, around.max),
        };
        let half = (high - low) / 2.0;
        Self {
            centre: frame.point_to_world((low + high) / 2.0),
            halves: [frame.x() * half.x, frame.y() * half.y, frame.z() * half.z],
        }
    }

    /// Whether a plane passes between the two. Boxes for which that is so lie wholly on either side of one that is
    /// square to an axis of one of them, or along an axis of each.
    fn is_apart(&self, other: &Self) -> bool {
        let across = self.halves.iter().flat_map(|own| {
            let others = other.halves.iter();
            others.map(|other| own.cross(*other))
        });
        let own = self.halves.iter().chain(&other.halves).copied();
        let mut normals = own.chain(across).filter_map(DVec3::try_normalize);
        normals.any(|normal| {
            let reach = |own: &Self| own.halves.iter().map(|h| h.dot(normal).abs()).sum::<f64>();
            let distance = (other.centre - self.centre).dot(normal).abs();
            distance > reach(self) + reach(other) + LEAST_DEPTH
        })
    }
}

fn lie_apart(a: &Aabb, b: &Aabb) -> bool {
    let shared = a.max.min(b.max) - a.min.max(b.min);
    shared.min_element() < -APART
}

fn overlap(a: &Aabb, b: &Aabb) -> bool {
    let shared = a.max.min(b.max) - a.min.max(b.min);
    shared.min_element() > LEAST_DEPTH
}

/// A block of 1 mm in the empty space opposite the bodies, seen from the origin: with it the box around all of them
/// has its middle there. `None` if it is near enough already. SolidCore goes by the loose box, so this does too.
fn counterweight(body: &Body, tool: &Body) -> Result<Option<Body>> {
    let loose = |body: &Body| body.loose_bounds().map_err(failed("measuring the extent"));
    let ((low, high), (tool_low, tool_high)) = (loose(body)?, loose(tool)?);
    let low = DVec3::from(low).min(tool_low.into());
    let high = DVec3::from(high).max(tool_high.into());
    let middle = (low + high) / 2.0;
    if middle.length() <= OFF_MIDDLE {
        return Ok(None);
    }
    // Along the axis on which the middle is furthest off, at least 500 mm, the block is by twice that past the bodies.
    let size = DVec3::ONE;
    let opposite = DVec3::select(middle.cmpge(DVec3::ZERO), -high, -low - size);
    let frame = Frame::new(opposite, DVec3::X, DVec3::Y)?;
    shape::body(&Shape::block(frame, size)?).map(Some)
}

fn subtract(
    body: &Body,
    mut tool: Body,
    contract: Contract,
    work: Work,
) -> Result<Option<Arc<Body>>> {
    let doing = "removing material";
    if work == Work::InPlace
        && let Some(weight) = counterweight(body, &tool)?
    {
        let both = vec![tool, weight];
        tool = union_all_with(both, contract).map_err(failed("uniting the shapes to remove"))?;
    }
    let rest = match contract {
        Contract::Closed => shape::closed(body, &tool, BooleanOp::Subtract, doing)?,
        Contract::Proved => shape::combined(body, &tool, BooleanOp::Subtract, doing)?,
    };
    Ok(rest.map(Arc::new))
}

/// Removes a block that covers the body on one side of the plane. SolidCore's own `split_body`
/// refuses a body that touches itself along an edge.
fn trim(
    body: Arc<Body>,
    plane: &Plane,
    contract: Contract,
    work: Work,
) -> Result<Option<Arc<Body>>> {
    let around = bounds(&body)?;
    let distance = plane.signed_distance(around.centre());
    let radius = around.size().length() / 2.0;
    if distance <= -radius {
        return Ok(Some(body));
    }
    if distance >= radius {
        return Ok(None);
    }
    // The box in the plane's own directions is exact, so its height above and below decides.
    let cutting = frame_on(plane, around.centre())?;
    let seen = body.copy().map_err(failed("copying the solid"))?;
    place(&seen, &cutting.relative(&Frame::WORLD)?)?;
    let extent = bounds(&seen)?;
    if extent.max.z <= LEAST_DEPTH {
        return Ok(Some(body));
    }
    if extent.min.z >= -LEAST_DEPTH {
        return Ok(None);
    }
    let corner = DVec3::new(extent.min.x - OVERSHOOT, extent.min.y - OVERSHOOT, 0.0);
    let frame = Frame::new(cutting.point_to_world(corner), cutting.x(), cutting.y())?;
    let side = Shape::block(frame, extent.max + OVERSHOOT - corner)?;
    subtract(&body, shape::body(&side)?, contract, work)
}

/// A frame whose Z axis is the plane's normal and whose origin is the plane's nearest point to
/// `near`, so that a plane given by a distant point loses no accuracy.
fn frame_on(plane: &Plane, near: DVec3) -> Result<Frame> {
    let normal = plane.normal();
    let origin = near - normal * plane.signed_distance(near);
    let across = normal.any_orthonormal_vector();
    Ok(Frame::new(origin, across, normal.cross(across))?)
}
