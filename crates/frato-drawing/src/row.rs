use frato_geom::brep::Surface;
use frato_geom::{Aabb, Cut, DVec2, DVec3, Frame, Mesh, Plane, Region, Shape};

use crate::error::{DrawingError, Result};
use crate::fingerprint::{Fnv, rounded};
use crate::old::OldParts;

/// No size or coordinate of a part may exceed this, in millimetres.
pub const MAX_SIZE: f64 = 1.0e7;
/// Most features of one part.
pub const MAX_FEATURES: usize = 50_000;
/// Most triangles, and most edge points, of one mesh.
pub const MAX_MESH: usize = 1_000_000;

/// Two places closer than this are the same place on a part, in millimetres.
pub(crate) const SAME: f64 = 0.02;
/// A plane whose normal has at least this share along the length forms an end of a beam.
const END_SHARE: f64 = 0.1;

/// The uncut part in its local frame: X along the length, Y across the width, Z up the height.
#[derive(Debug, Clone, PartialEq)]
pub enum Blank {
    /// From the origin to (`length`, `width`, `height`).
    Rect {
        length: f64,
        width: f64,
        height: f64,
    },
    /// The bounding square of the circle has its corner at the origin.
    Round { length: f64, diameter: f64 },
    /// The outline lies in XY exactly where it is; the thickness grows along Z from 0.
    Panel { outline: Region, thickness: f64 },
}

/// One exact fact about the part, in the local frame. Every number on a sheet comes from the blank
/// and from these, never from the mesh.
#[derive(Debug, Clone, PartialEq)]
pub enum Feature {
    /// The plane that forms an end of a beam; its normal points to the side that is gone.
    EndCut(Plane),
    /// A round hole. `point` is where the axis enters the blank, `direction` points into the wood
    /// and `depth` runs along the axis. Without a depth the hole goes through.
    Bore {
        point: DVec3,
        direction: DVec3,
        diameter: f64,
        depth: Option<f64>,
    },
    /// A round hole in a body that does not fill its blank: its axis goes into the wood at `from`, and ends or
    /// leaves the wood at `to`.
    Hole {
        from: DVec3,
        to: DVec3,
        diameter: f64,
        is_through: bool,
    },
    /// Any other plane the part is cut along, such as a bevel over the full length.
    Trim(Plane),
    /// A body that was taken away: a mortise, a notch, the wood beside a tenon. It may reach beyond
    /// the blank.
    Removed(Shape),
    /// A place to mark on the wood.
    Point { label: String, point: DVec3 },
}

/// Everything a sheet shows about one part.
#[derive(Debug, Clone, PartialEq)]
pub struct PartRow {
    pub name: String,
    pub part_number: String,
    /// How many equal parts are to be made. None only if some of them are old.
    pub count: u32,
    /// Those that are there already.
    pub old: OldParts,
    pub material: String,
    pub group: String,
    pub comment: String,
    /// What is wrong with its joints, in English and in German. It stands behind the comment.
    pub problems: Vec<[String; 2]>,
    /// The exact volume of one part after all cuts, in mm3.
    pub net_volume: f64,
    /// The weight of one part in kilograms.
    pub weight: Option<f64>,
    pub blank: Blank,
    /// The cut part in the local frame. It decides what is seen and what is hidden, no number.
    pub mesh: Mesh,
    pub features: Vec<Feature>,
    /// For each of the features what makes it, as far as the caller knows it. The things on the
    /// sheet are named by it. It is not part of the [`fingerprint`](Self::fingerprint).
    pub made_by: Vec<Option<MadeBy>>,
    /// For each edge of the outline of a panel, and then of its holes, where it comes from. Those that are missing count as
    /// drawn, by their place in the list. It is not part of the fingerprint.
    pub edges: Vec<OutlineEdge>,
    /// Where the part begins on the axis of the timber it is made from: its X = 0 lies there. The breaks of a
    /// [`PartArrangement`](crate::PartArrangement) and the origins of the views are measured on that axis, so that they stay over the
    /// same wood when a joint makes the part longer at its start. It is not part of the fingerprint either.
    pub begins: f64,
}

/// What makes a feature: a joint, and which of its cuts on this part it is. That must not follow from how many cuts there
/// are, or a change by hand would go to another one when the first is gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MadeBy {
    pub joint: u64,
    /// The part that the cut is made for, if the joint makes the same for each of several.
    pub partner: Option<u64>,
    /// The same cut has the same number, whatever else the joint makes. It is no count: a second bolt has 4, for example.
    pub role: u32,
}

/// Where an edge of a panel comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutlineEdge {
    /// The drawn edge with this number, from 0 on. When a joint divides it, both pieces have its number.
    Drawn(u32),
    /// A joint has put it there.
    Made(MadeBy),
}

/// The key of one of several things by its lasting number, from 0 on. The first one has none.
pub(crate) fn numbered(key: String, number: u32) -> String {
    match number {
        0 => key,
        _ => format!("{key}.{}", u64::from(number) + 1),
    }
}

impl MadeBy {
    /// The piece of a key that names the cut.
    pub(crate) fn key(self) -> String {
        let mut key = format!("j{}", self.joint);
        if let Some(partner) = self.partner {
            key.push_str(&format!("-e{partner}"));
        }
        if self.role > 0 {
            key.push_str(&format!("c{}", u64::from(self.role) + 1));
        }
        key
    }

    /// The same for a hole on a plan. It follows from nothing but the hole itself: not from how many the joint makes there.
    pub(crate) fn hole_key(self) -> String {
        numbered(Self { role: 0, ..self }.key(), self.role)
    }
}

pub(crate) fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0 && value <= MAX_SIZE
}

pub(crate) fn sane(point: DVec3) -> bool {
    point.is_finite() && point.abs().max_element() <= 2.0 * MAX_SIZE
}

/// The shapes of `frato-geom` can be put together by hand, so their numbers are checked too.
fn sane_shape(shape: &Shape) -> bool {
    let size = match shape {
        Shape::Block { size, .. } => *size,
        Shape::Prism { region, height, .. } => {
            let corners = region.outer().iter().chain(region.holes().iter().flatten());
            corners.fold(DVec3::splat(*height), |size, corner| {
                size.max(corner.abs().extend(0.0))
            })
        }
        Shape::Cylinder { radius, height, .. } => DVec3::new(*radius, *radius, *height),
        Shape::Body { brep, .. } => match brep.bounds() {
            Some(bounds) => bounds.min.abs().max(bounds.max.abs()),
            None => return false,
        },
    };
    sane(shape.frame().origin()) && sane(size) && size.min_element() > 0.0
}

impl Blank {
    /// A prism can connect both faces even when a wider recess removes its exit corners.
    pub(crate) fn prism_runs_through(&self, shape: &Shape, toward: DVec3, thickness: f64) -> bool {
        let Shape::Prism {
            frame,
            region,
            height,
        } = shape
        else {
            return false;
        };
        if !is_inside(region, DVec2::ZERO) {
            return false;
        }
        let axis = frame.z();
        self.span(frame.origin(), axis).is_some_and(|(from, to)| {
            from >= -SAME
                && to <= *height + SAME
                && (to - from) * axis.dot(toward).abs() >= thickness - SAME
        })
    }

    /// The lowest and the highest corner.
    pub fn bounds(&self) -> Aabb {
        let (min, max) = match self {
            Self::Rect {
                length,
                width,
                height,
            } => (DVec3::ZERO, DVec3::new(*length, *width, *height)),
            Self::Round { length, diameter } => {
                (DVec3::ZERO, DVec3::new(*length, *diameter, *diameter))
            }
            Self::Panel { outline, thickness } => {
                let (low, high) = outline.outer().iter().fold(
                    (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
                    |(low, high), corner| (low.min(*corner), high.max(*corner)),
                );
                (low.extend(0.0), high.extend(*thickness))
            }
        };
        Aabb { min, max }
    }

    /// How far a place of the mesh may lie from the exact one: a mesh follows a curve only roughly.
    pub(crate) fn slack(&self) -> f64 {
        match self {
            Self::Round { diameter, .. } => SAME + 0.02 * diameter,
            _ => SAME,
        }
    }

    fn is_valid(&self) -> bool {
        match self {
            Self::Rect {
                length,
                width,
                height,
            } => positive(*length) && positive(*width) && positive(*height),
            Self::Round { length, diameter } => positive(*length) && positive(*diameter),
            Self::Panel { outline, thickness } => {
                positive(*thickness)
                    && outline
                        .outer()
                        .iter()
                        .chain(outline.holes().iter().flatten())
                        .all(|corner| sane(corner.extend(0.0)))
            }
        }
    }

    /// Places in the list of [`faces`](Self::faces) of a beam. Those of a panel are its reverse, its face and the sides of
    /// its outline.
    pub(crate) const START: usize = 0;
    pub(crate) const END: usize = 1;
    pub(crate) const FRONT: usize = 2;
    pub(crate) const BACK: usize = 3;
    pub(crate) const UNDER: usize = 4;
    pub(crate) const TOP: usize = 5;

    /// The flat faces, for finding exact corners.
    pub(crate) fn faces(&self) -> Vec<Plane> {
        let bounds = self.bounds();
        let mut faces: Vec<Plane> = Vec::new();
        let mut add = |origin: DVec3, normal: DVec3| faces.extend(Plane::new(origin, normal));
        if !matches!(self, Self::Panel { .. }) {
            add(bounds.min, DVec3::NEG_X);
            add(bounds.max, DVec3::X);
        }
        if matches!(self, Self::Rect { .. }) {
            add(bounds.min, DVec3::NEG_Y);
            add(bounds.max, DVec3::Y);
        }
        if !matches!(self, Self::Round { .. }) {
            add(bounds.min, DVec3::NEG_Z);
            add(bounds.max, DVec3::Z);
        }
        if let Self::Panel { outline, .. } = self {
            for (a, b) in sides(outline) {
                let along = b - a;
                add(a.extend(0.0), DVec3::new(along.y, -along.x, 0.0));
            }
        }
        faces
    }

    /// Where a straight line enters and leaves the blank, as distances from `point`. Holes of a
    /// panel's outline do not count.
    pub(crate) fn span(&self, point: DVec3, direction: DVec3) -> Option<(f64, f64)> {
        let bounds = self.bounds();
        let slab = |position: f64, step: f64, low: f64, high: f64| -> Option<(f64, f64)> {
            if step.abs() < 1e-12 {
                return (position >= low - SAME && position <= high + SAME)
                    .then_some((f64::MIN, f64::MAX));
            }
            let (a, b) = ((low - position) / step, (high - position) / step);
            Some((a.min(b), a.max(b)))
        };
        let (min, max) = (bounds.min, bounds.max);
        let x = slab(point.x, direction.x, min.x, max.x)?;
        let y = slab(point.y, direction.y, min.y, max.y)?;
        let z = slab(point.z, direction.z, min.z, max.z)?;
        let across = match self {
            Self::Rect { .. } => (f64::MIN, f64::MAX),
            Self::Round { diameter, .. } => {
                let radius = diameter / 2.0;
                let offset = DVec2::new(point.y - radius, point.z - radius);
                let step = DVec2::new(direction.y, direction.z);
                let (a, b) = (step.length_squared(), offset.dot(step));
                let c = offset.length_squared() - radius * radius;
                if a < 1e-12 {
                    (c <= 0.0).then_some((f64::MIN, f64::MAX))?
                } else {
                    let square = b * b - a * c;
                    let root = (square >= 0.0).then(|| square.sqrt())?;
                    ((-b - root) / a, (-b + root) / a)
                }
            }
            Self::Panel { outline, .. } => panel_span(outline, point, direction)?,
        };
        let from = x.0.max(y.0).max(z.0).max(across.0);
        let to = x.1.min(y.1).min(z.1).min(across.1);
        (to - from > SAME).then_some((from, to))
    }
}

/// The sides of all loops of an outline.
fn sides(outline: &Region) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    std::iter::once(outline.outer())
        .chain(outline.holes().iter().map(Vec::as_slice))
        .flat_map(ring)
}

fn ring(corners: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    corners
        .iter()
        .copied()
        .zip(corners.iter().copied().cycle().skip(1))
}

/// Where the line crosses the outer outline first and last, seen from above. A line square to the
/// panel stays inside or outside.
fn panel_span(outline: &Region, point: DVec3, direction: DVec3) -> Option<(f64, f64)> {
    let (start, step) = (point.truncate(), direction.truncate());
    if step.length() < 1e-9 {
        return is_inside(outline, start).then_some((f64::MIN, f64::MAX));
    }
    let hits = ring(outline.outer()).filter_map(|(a, b)| {
        let side = b - a;
        let cross = step.perp_dot(side);
        if cross.abs() < 1e-12 {
            return None;
        }
        let along = (a - start).perp_dot(step) / cross;
        (-1e-9..=1.0 + 1e-9)
            .contains(&along)
            .then(|| (a - start).perp_dot(side) / cross)
    });
    let (low, high) = hits.fold((f64::MAX, f64::MIN), |(low, high), hit| {
        (low.min(hit), high.max(hit))
    });
    (high > low).then_some((low, high))
}

impl Feature {
    /// The features of a part made from a blank and cuts, as the timber model describes them.
    ///
    /// The blank begins `start` before the origin of the frame the cuts are in, because joints can
    /// make a beam longer at its start (`Part::extension.0`); the cuts are moved by that much.
    ///
    /// A plane becomes an end cut or, if it runs along the part, a trim. A cylinder becomes a bore
    /// that starts where its axis enters the blank. Everything else stays the body it is.
    pub fn from_cuts<'a>(
        blank: &Blank,
        start: f64,
        cuts: impl IntoIterator<Item = &'a Cut>,
    ) -> frato_geom::Result<Vec<Self>> {
        let by = DVec3::X * start;
        let feature = |cut: &Cut| -> frato_geom::Result<Self> {
            let mut shape = match cut {
                Cut::Trim(plane) => {
                    let moved = Plane::new(plane.origin() + by, plane.normal())?;
                    let is_end = moved.normal().x.abs() >= END_SHARE;
                    return Ok(if is_end {
                        Self::EndCut(moved)
                    } else {
                        Self::Trim(moved)
                    });
                }
                Cut::Remove(shape) => shape.clone(),
            };
            match &mut shape {
                Shape::Block { frame, .. }
                | Shape::Prism { frame, .. }
                | Shape::Cylinder { frame, .. }
                | Shape::Body { frame, .. } => *frame = frame.moved(by)?,
            }
            Ok(bore(blank, &shape).unwrap_or(Self::Removed(shape)))
        };
        cuts.into_iter().map(feature).collect()
    }
}

/// A flat face of a removed body.
pub(crate) struct ShapeFace {
    /// Out of the body.
    pub(crate) plane: Plane,
    /// Its corners. None if it is no polygon.
    pub(crate) outline: Vec<DVec3>,
    /// The ends of the side of the outline that it stands on, if the body is drawn up from one.
    pub(crate) side: Vec<DVec3>,
}

/// The flat faces of a removed body.
pub(crate) fn shape_faces(shape: &Shape) -> Vec<Plane> {
    faces_of(shape).into_iter().map(|face| face.plane).collect()
}

/// The same with what is known of each.
pub(crate) fn faces_of(shape: &Shape) -> Vec<ShapeFace> {
    let frame = shape.frame();
    let mut faces = Vec::new();
    let mut add = |origin: DVec3, normal: DVec3, outline: Vec<DVec3>, side: Vec<DVec3>| {
        let plane = Plane::new(origin, normal);
        faces.extend(plane.map(|plane| ShapeFace {
            plane,
            outline,
            side,
        }));
    };
    match shape {
        Shape::Block { size, .. } => {
            let far = frame.point_to_world(*size);
            let [x, y, z] = [frame.x() * size.x, frame.y() * size.y, frame.z() * size.z];
            for (axis, a, b) in [(frame.x(), y, z), (frame.y(), z, x), (frame.z(), x, y)] {
                let from = |at: DVec3, way: f64| {
                    let (a, b) = (a * way, b * way);
                    vec![at, at + a, at + a + b, at + b]
                };
                add(frame.origin(), -axis, from(frame.origin(), 1.0), Vec::new());
                add(far, axis, from(far, -1.0), Vec::new());
            }
        }
        Shape::Prism { region, height, .. } => {
            let up = frame.z() * *height;
            let base = region.outer().iter();
            let base = base.map(|at| frame.point_to_world(at.extend(0.0)));
            let base: Vec<DVec3> = base.collect();
            let top = base.iter().map(|at| *at + up).collect();
            add(frame.origin(), -frame.z(), base, Vec::new());
            add(frame.origin() + up, frame.z(), top, Vec::new());
            for (a, b) in sides(region) {
                let along = b - a;
                let [a, b] = [a, b].map(|at| frame.point_to_world(at.extend(0.0)));
                add(
                    a,
                    frame.vector_to_world(DVec3::new(along.y, -along.x, 0.0)),
                    vec![a, b, b + up, a + up],
                    vec![a, b],
                );
            }
        }
        Shape::Cylinder { height, .. } => {
            let up = frame.z() * *height;
            add(frame.origin(), -frame.z(), Vec::new(), Vec::new());
            add(frame.origin() + up, frame.z(), Vec::new(), Vec::new());
        }
        Shape::Body { brep, .. } => {
            for face in &brep.faces {
                if let Surface::Plane(on) = &face.surface {
                    let normal = if face.forward { on.z() } else { -on.z() };
                    add(
                        frame.point_to_world(on.origin()),
                        frame.vector_to_world(normal),
                        Vec::new(),
                        Vec::new(),
                    );
                }
            }
        }
    }
    faces
}

/// Whether a point lies in a body or on its surface.
pub(crate) fn shape_holds(shape: &Shape, point: DVec3) -> bool {
    let at = shape.frame().point_to_local(point);
    let up_to = |value: f64, end: f64| value >= -SAME && value <= end + SAME;
    match shape {
        Shape::Block { size, .. } => {
            up_to(at.x, size.x) && up_to(at.y, size.y) && up_to(at.z, size.z)
        }
        Shape::Cylinder { radius, height, .. } => {
            at.truncate().length() <= radius + SAME && up_to(at.z, *height)
        }
        Shape::Prism { region, height, .. } => {
            let flat = at.truncate();
            up_to(at.z, *height)
                && (is_inside(region, flat)
                    || sides(region).any(|(a, b)| distance(flat, a, b) <= SAME))
        }
        // The box around it: nothing inside a body made elsewhere is dimensioned.
        Shape::Body { brep, .. } => brep.bounds().is_some_and(|bounds| {
            up_to(at.x - bounds.min.x, bounds.size().x)
                && up_to(at.y - bounds.min.y, bounds.size().y)
                && up_to(at.z - bounds.min.z, bounds.size().z)
        }),
    }
}

/// Where the edges of a removed body begin and end within the blank, whatever else is cut there. None for one that was
/// made elsewhere or is round.
pub(crate) fn ends_in(shape: &Shape, blank: &Blank) -> Option<Vec<DVec3>> {
    let (loops, height) = match shape {
        Shape::Block { size, .. } => {
            let corners = [(0.0, 0.0), (size.x, 0.0), (size.x, size.y), (0.0, size.y)];
            (vec![corners.map(DVec2::from).to_vec()], size.z)
        }
        Shape::Prism { region, height, .. } => {
            let holes = region.holes().iter().cloned();
            let loops = std::iter::once(region.outer().to_vec()).chain(holes);
            (loops.collect(), *height)
        }
        Shape::Cylinder { .. } | Shape::Body { .. } => return None,
    };
    let sides = loops.iter().flat_map(|corners| ring(corners));
    let edges = sides.flat_map(|(a, b)| {
        let (low, high) = (a.extend(0.0), a.extend(height));
        [(low, high), (low, b.extend(0.0)), (high, b.extend(height))]
    });
    let ends = edges.filter_map(|(a, b)| {
        let [a, b] = [a, b].map(|at| shape.frame().point_to_world(at));
        let way = (b - a).try_normalize()?;
        let (from, to) = blank.span(a, way)?;
        let (from, to) = (from.max(0.0), to.min(a.distance(b)));
        (from <= to).then(|| [a + way * from, a + way * to])
    });
    Some(ends.flatten().collect())
}

/// Whether a point lies in an outline and in none of its holes.
fn is_inside(outline: &Region, at: DVec2) -> bool {
    sides(outline).fold(false, |inside, (a, b)| {
        let crosses =
            (a.y > at.y) != (b.y > at.y) && at.x < (b.x - a.x) * (at.y - a.y) / (b.y - a.y) + a.x;
        inside != crosses
    })
}

/// The most that an outline turns from one stroke of a curve to the next: a quarter of a circle has three at least.
const MOST_TURN: f64 = 0.55;

/// The most that a corner within a curve stands out from the line between its neighbours. Strokes miss their curve by 0.1 at
/// most, and over two of them that is four times as much.
const MOST_RISE: f64 = 0.5;

/// The places of a removed body where one stroke of a curve goes over into the next, as at the round ends of a slotted hole.
/// Nobody measures those.
pub(crate) struct OnCurve<'a> {
    frame: &'a Frame,
    places: Vec<DVec2>,
}

impl<'a> OnCurve<'a> {
    pub(crate) fn of(shape: &'a Shape) -> Option<Self> {
        let Shape::Prism { frame, region, .. } = shape else {
            return None;
        };
        let outlines =
            std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice));
        let places: Vec<DVec2> = outlines.flat_map(between_strokes).collect();
        (!places.is_empty()).then_some(Self { frame, places })
    }

    pub(crate) fn has(&self, point: DVec3) -> bool {
        let at = self.frame.point_to_local(point).truncate();
        self.places.iter().any(|place| place.distance(at) < SAME)
    }
}

/// The corners of an outline within its curves: between equal or fine strokes that go on turning the same way. Where a curve begins and
/// ends, and where it goes furthest to a side, is a place like any other and not among them.
fn between_strokes(outline: &[DVec2]) -> Vec<DVec2> {
    let sides: Vec<(DVec2, DVec2)> = ring(outline).collect();
    let after = sides.iter().cycle().skip(1);
    // Each corner with the angle by which the outline turns there, if it is between two strokes. They are about as long as each
    // other, also on an ellipse; the straight line before a curve is longer.
    let corners = sides.iter().zip(after).map(|((from, at), (_, to))| {
        let (a, b) = (*at - *from, *to - *at);
        let turn = a.angle_to(b);
        let (short, long) = (a.length().min(b.length()), a.length().max(b.length()));
        let is_even = long - short < 1e-3 * long;
        let is_fine = long < 3.0 * short && distance(*at, *from, *to) < MOST_RISE;
        let is_furthest = a.x * b.x < 1e-9 || a.y * b.y < 1e-9;
        let turn =
            ((is_even || is_fine) && (1e-3..MOST_TURN).contains(&turn.abs())).then_some(turn);
        (*at, turn, is_furthest)
    });
    let corners: Vec<(DVec2, Option<f64>, bool)> = corners.collect();
    let goes_on =
        |a: Option<f64>, b: Option<f64>| matches!((a, b), (Some(a), Some(b)) if a * b > 0.0);
    let next = corners.iter().cycle().skip(1);
    let before = corners.iter().cycle().skip(corners.len().saturating_sub(1));
    let around = corners.iter().zip(before.zip(next));
    around
        .filter(|((_, turn, is_furthest), ((_, before, _), (_, next, _)))| {
            !is_furthest && (goes_on(*turn, *before) || goes_on(*turn, *next))
        })
        .map(|((at, _, _), _)| *at)
        .collect()
}

fn distance(at: DVec2, a: DVec2, b: DVec2) -> f64 {
    let along = b - a;
    let share = ((at - a).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    at.distance(a + along * share)
}

/// The hole a cylinder leaves in the blank, or nothing if its axis passes the blank or stays inside.
fn bore(blank: &Blank, shape: &Shape) -> Option<Feature> {
    let Shape::Cylinder {
        frame,
        radius,
        height,
    } = shape
    else {
        return None;
    };
    let (start, axis) = (frame.origin(), frame.z());
    let (enters, leaves) = blank.span(start, axis)?;
    if enters.max(0.0) >= leaves.min(*height) {
        return None;
    }
    let (open_start, open_end) = (enters >= -SAME, leaves <= height + SAME);
    let forwards = (start + axis * enters, axis);
    let backwards = (start + axis * leaves, -axis);
    let ((point, direction), depth) = match (open_start, open_end) {
        (true, true) if side_rank(axis) <= side_rank(-axis) => (forwards, None),
        (true, true) => (backwards, None),
        (true, false) => (forwards, Some(height - enters)),
        (false, true) => (backwards, Some(leaves)),
        (false, false) => return None,
    };
    Some(Feature::Bore {
        point,
        direction,
        diameter: 2.0 * radius,
        depth,
    })
}

/// The place of the side a hole in this direction starts from in the order of the sheet: front, top,
/// back, bottom, then the ends.
fn side_rank(direction: DVec3) -> usize {
    [
        DVec3::Y,
        DVec3::NEG_Z,
        DVec3::NEG_Y,
        DVec3::Z,
        DVec3::X,
        DVec3::NEG_X,
    ]
    .iter()
    .position(|into| direction.dot(*into) > 0.7)
    .unwrap_or(usize::MAX)
}

/// Checks what a part sheet and a plan both take from outside about a part.
pub(crate) fn check_solid(
    name: &str,
    blank: &Blank,
    features: &[Feature],
    mesh: &Mesh,
) -> Result<()> {
    let bad = |what| {
        Err(DrawingError::BadValue {
            part: name.chars().take(80).collect(),
            what,
        })
    };
    if !blank.is_valid() {
        return bad("blank");
    }
    if features.len() > MAX_FEATURES {
        return Err(DrawingError::Limit("features"));
    }
    let features_ok = features.iter().all(|feature| match feature {
        Feature::EndCut(plane) | Feature::Trim(plane) => sane(plane.origin()),
        Feature::Removed(shape) => sane_shape(shape),
        Feature::Bore {
            point,
            direction,
            diameter,
            depth,
        } => {
            sane(*point)
                && direction.is_finite()
                && (direction.length() - 1.0).abs() < 1e-6
                && positive(*diameter)
                && depth.is_none_or(positive)
        }
        Feature::Hole {
            from, to, diameter, ..
        } => sane(*from) && sane(*to) && from.distance(*to) > 1e-6 && positive(*diameter),
        Feature::Point { point, .. } => sane(*point),
    });
    if !features_ok {
        return bad("feature");
    }
    let edge_points: usize = mesh.edges.iter().map(Vec::len).sum();
    let most = mesh.triangles.len().max(edge_points);
    if most > MAX_MESH || mesh.positions.len() > 3 * MAX_MESH {
        return Err(DrawingError::Limit("triangles"));
    }
    let count = mesh.positions.len();
    let indices_ok = mesh.triangle_faces.len() == mesh.triangles.len()
        && mesh
            .triangles
            .iter()
            .flatten()
            .all(|&index| usize::try_from(index).is_ok_and(|index| index < count));
    let points = || mesh.positions.iter().chain(mesh.edges.iter().flatten());
    let bounds = blank.bounds();
    let slack = DVec3::splat(0.5 + 1e-3 * bounds.size().max_element());
    let inside = points().all(|point| {
        point.is_finite()
            && point.cmpge(bounds.min - slack).all()
            && point.cmple(bounds.max + slack).all()
    });
    if mesh.triangles.is_empty() || mesh.edges.is_empty() || !indices_ok || !inside {
        return bad("mesh");
    }
    Ok(())
}

impl PartRow {
    /// Where an edge of the outline comes from, by its place in the list.
    pub(crate) fn edge(&self, at: usize) -> OutlineEdge {
        let own = self.edges.get(at).copied();
        own.unwrap_or_else(|| OutlineEdge::Drawn(u32::try_from(at).unwrap_or(u32::MAX)))
    }

    pub(crate) fn check(&self) -> Result<()> {
        let bad = |what| {
            Err(DrawingError::BadValue {
                part: self.name.chars().take(80).collect(),
                what,
            })
        };
        if self.count == 0 && self.old.is_empty() {
            return bad("count");
        }
        if !(self.net_volume.is_finite() && self.net_volume >= 0.0) {
            return bad("net volume");
        }
        if self.weight.is_some_and(|w| !(w.is_finite() && w >= 0.0)) {
            return bad("weight");
        }
        if !(self.begins.is_finite() && self.begins.abs() <= MAX_SIZE) {
            return bad("beginning");
        }
        check_solid(&self.name, &self.blank, &self.features, &self.mesh)
    }

    /// A short hash of everything the sheet shows about the part. A sheet whose
    /// [`fingerprint`](crate::Sheet::fingerprint) differs from that of the present row is out of
    /// date.
    ///
    /// The order of the features does not count, nor does the mesh, which another version of the
    /// kernel may divide in another way. Lengths count to a thousandth of a millimetre.
    pub fn fingerprint(&self) -> String {
        let mut hash = Fnv::default();
        for text in [
            &self.name,
            &self.part_number,
            &self.material,
            &self.group,
            &self.comment,
        ] {
            hash.text(text);
        }
        // The words of one language stand for both, so that the language of the print does not count.
        for [problem, _] in &self.problems {
            hash.text(problem);
        }
        hash.whole(i64::from(self.count));
        // A sheet without old parts keeps the mark it always had.
        if !self.old.is_empty() {
            hash.whole(i64::from(self.old.existing));
            hash.whole(i64::from(self.old.demolished));
            hash.whole(i64::from(self.old.bought));
        }
        hash.whole(rounded(self.net_volume, 1e5));
        hash.whole(self.weight.map_or(-1, |weight| rounded(weight, 0.1)));
        hash.blank(&self.blank);
        hash.features(&self.features);
        hash.finish()
    }
}
