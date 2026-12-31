//! What an angle lies between: straight edges, axes and flat faces, and how two of them stand to each other. All of it
//! is taken from exact boundaries. Specification: `docs/specs/viewport.md`, "What the view says about itself".

use std::f64::consts::PI;

use frato_geom::brep::{Curve, Face, Loop, Surface};
use frato_geom::{Brep, DVec2, DVec3, Frame};

/// A place counts for an edge or a face that is no farther away, in millimetres.
const REACH: f64 = 50.0;
/// On an edge both of its faces are as near as the edge. So much nearer the face has to be.
const ON_EDGE: f64 = 0.1;
/// The sine of an angle that is none, 0.00006 degrees.
const VANISHES: f64 = 1e-6;
/// Up to this sine two sides count as parallel: half a millimetre over five metres. Timber that was measured on site,
/// imported or turned by hand is off by such a hair.
const PARALLEL: f64 = 1e-4;
/// Nearer to the corner than this, in millimetres, a place does not say to which side it lies.
const AT_CORNER: f64 = 1e-3;
/// How far a polygon may be off from the round rim of a face.
const DEVIATION: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Edge,
    /// The middle line of something round.
    Axis,
    /// A construction aid, an edge of a roof or a line of a plan.
    Line,
}

/// One side of an angle, in the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Side {
    Line {
        kind: Kind,
        ends: [DVec3; 2],
        /// The place that was meant.
        near: DVec3,
    },
    Face {
        /// Of length one, out of the material.
        normal: DVec3,
        near: DVec3,
        middle: DVec3,
    },
}

/// How two sides stand to each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Between {
    Angle {
        angle: f64,
        /// Where they meet, on the first one.
        at: DVec3,
        /// From there along both of them, of length one.
        legs: [DVec3; 2],
    },
    /// At most a hair away from it.
    Parallel {
        /// From the place on the first one square across to the second.
        gap: [DVec3; 2],
    },
}

/// This side of the two is square to the plane: no line is left of it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Vanishes(pub usize);

/// The angle between two directions, also exact where they are almost in one line.
pub(crate) fn angle(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}

/// Against level, 0 to a right angle.
pub(crate) fn slope(way: DVec3) -> f64 {
    way.z.abs().atan2(way.truncate().length())
}

fn without(way: DVec3, normal: DVec3) -> DVec3 {
    way - normal * way.dot(normal)
}

/// The place of a segment that is nearest to a point.
fn on_segment(point: DVec3, [a, b]: [DVec3; 2]) -> DVec3 {
    let way = b - a;
    let share = (point - a).dot(way) / way.length_squared();
    let share = if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        0.0
    };
    a + way * share
}

fn to_segment(point: DVec3, ends: [DVec3; 2]) -> f64 {
    point.distance(on_segment(point, ends))
}

/// Whether a place in the plane of a face lies on it, and the middle of its outline.
fn on_flat(brep: &Brep, face: &Face, plane: &Frame, near: DVec3) -> Option<(bool, DVec3)> {
    let flat = |point: DVec3| plane.point_to_local(point).truncate();
    let at = flat(near);
    let (mut crossings, mut is_on_rim) = (0_usize, false);
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    for ring in &face.loops {
        let Loop::Edges(ring) = ring else { continue };
        for used in ring {
            let edge = brep.edges.get(usize::try_from(used.edge).ok()?)?;
            let line = edge.polyline(DEVIATION);
            for pair in line.windows(2) {
                let [a, b] = pair else { continue };
                is_on_rim |= to_segment(near, [*a, *b]) < DEVIATION;
                let (a, b) = (flat(*a), flat(*b));
                (low, high) = (low.min(a).min(b), high.max(a).max(b));
                if (a.y > at.y) != (b.y > at.y) {
                    let x = a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x);
                    crossings += usize::from(x > at.x);
                }
            }
        }
    }
    let middle = (low + high) / 2.0;
    let middle = plane.point_to_world(middle.extend(0.0));
    let is_in = is_on_rim || !crossings.is_multiple_of(2);
    middle.is_finite().then_some((is_in, middle))
}

/// The middle line of a round face, as long as the face is.
fn axis_of(brep: &Brep, face: &Face, frame: &Frame) -> Option<[DVec3; 2]> {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for ring in &face.loops {
        let Loop::Edges(ring) = ring else { continue };
        for used in ring {
            let edge = brep.edges.get(usize::try_from(used.edge).ok()?)?;
            for point in edge.polyline(DEVIATION) {
                let along = frame.point_to_local(point).z;
                (low, high) = (low.min(along), high.max(along));
            }
        }
    }
    let at = |along: f64| frame.origin() + frame.z() * along;
    (high - low > AT_CORNER).then(|| [at(low), at(high)])
}

/// The straight edge or the flat face of a body at this place; of a round face its axis. Everything is given and
/// answered in the frame of the body.
pub(crate) fn side_at(brep: &Brep, near: DVec3) -> Option<Side> {
    let mut best_edge: Option<(f64, [DVec3; 2])> = None;
    for edge in &brep.edges {
        if !matches!(edge.curve, Curve::Line { .. }) {
            continue;
        }
        let line = edge.polyline(DEVIATION);
        let [a, b] = line.as_slice() else { continue };
        let distance = to_segment(near, [*a, *b]);
        if a.distance(*b) > AT_CORNER && best_edge.is_none_or(|(best, _)| distance < best) {
            best_edge = Some((distance, [*a, *b]));
        }
    }
    let mut best_face: Option<(f64, Side)> = None;
    for face in &brep.faces {
        let found = match &face.surface {
            Surface::Plane(plane) => {
                let distance = plane.point_to_local(near).z.abs();
                let own = on_flat(brep, face, plane, near).filter(|(is_in, _)| *is_in);
                own.map(|(_, middle)| {
                    let normal = if face.forward { plane.z() } else { -plane.z() };
                    let side = Side::Face {
                        normal,
                        near: near - normal * (near - plane.origin()).dot(normal),
                        middle,
                    };
                    (distance, side)
                })
            }
            Surface::Cylinder { frame, radius } => {
                let local = frame.point_to_local(near);
                axis_of(brep, face, frame).and_then(|ends| {
                    let distance = (local.truncate().length() - radius).abs();
                    let foot = frame.origin() + frame.z() * local.z;
                    let side = Side::Line {
                        kind: Kind::Axis,
                        ends,
                        near: foot,
                    };
                    (to_segment(foot, ends) < REACH).then_some((distance, side))
                })
            }
            _ => None,
        };
        if let Some((distance, side)) = found
            && best_face.is_none_or(|(best, _)| distance < best)
        {
            best_face = Some((distance, side));
        }
    }
    let edge = best_edge.filter(|(distance, _)| *distance <= REACH);
    let face = best_face.filter(|(distance, _)| *distance <= REACH);
    let of_edge = |ends| Side::Line {
        kind: Kind::Edge,
        ends,
        near: on_segment(near, ends),
    };
    match (edge, face) {
        (Some((to_edge, ends)), Some((to_face, _))) if to_edge <= to_face + ON_EDGE => {
            Some(of_edge(ends))
        }
        (_, Some((_, side))) => Some(side),
        (Some((_, ends)), None) => Some(of_edge(ends)),
        (None, None) => None,
    }
}

/// Of lines in space the nearest one at this place.
pub(crate) fn line_at(
    lines: impl Iterator<Item = ([DVec3; 2], bool)>,
    near: DVec3,
) -> Option<Side> {
    let far = lines.filter_map(|(ends, is_endless)| {
        let way = (ends[1] - ends[0]).try_normalize()?;
        let on_it = if is_endless {
            ends[0] + way * (near - ends[0]).dot(way)
        } else {
            on_segment(near, ends)
        };
        Some((near.distance(on_it), ends, on_it))
    });
    let nearest = far.min_by(|a, b| a.0.total_cmp(&b.0));
    let (_, ends, near) = nearest.filter(|(distance, ..)| *distance <= ON_EDGE)?;
    Some(Side::Line {
        kind: Kind::Line,
        ends,
        near,
    })
}

impl Side {
    /// The same, with everything given in `frame` before.
    pub fn placed(self, frame: &Frame) -> Self {
        match self {
            Self::Line { kind, ends, near } => Self::Line {
                kind,
                ends: ends.map(|end| frame.point_to_world(end)),
                near: frame.point_to_world(near),
            },
            Self::Face {
                normal,
                near,
                middle,
            } => Self::Face {
                normal: frame.vector_to_world(normal),
                near: frame.point_to_world(near),
                middle: frame.point_to_world(middle),
            },
        }
    }

    pub fn near(&self) -> DVec3 {
        let (Self::Line { near, .. } | Self::Face { near, .. }) = self;
        *near
    }

    /// Against level.
    pub fn slope(&self) -> f64 {
        match self {
            Self::Line { ends: [a, b], .. } => slope(*b - *a),
            // As steep as the line of fall in it.
            Self::Face { normal, .. } => normal.truncate().length().atan2(normal.z.abs()),
        }
    }

    /// Along a line, or out of a face.
    fn way(&self) -> DVec3 {
        match self {
            Self::Line { ends: [a, b], .. } => (*b - *a).normalize_or_zero(),
            Self::Face { normal, .. } => *normal,
        }
    }

    /// The line that is seen of it, looking square to a plane: a line as it is projected, a face where the plane
    /// through `level` cuts it.
    fn trace(&self, plane: DVec3, level: DVec3) -> Option<Trace> {
        match self {
            Self::Line {
                ends: [a, b], near, ..
            } => {
                let way = without(self.way(), plane);
                let far = if near.distance(*a) > near.distance(*b) {
                    *a
                } else {
                    *b
                };
                (way.length() > VANISHES).then(|| Trace {
                    way: way.normalize(),
                    near: *near,
                    far,
                })
            }
            Self::Face {
                normal,
                near,
                middle,
            } => {
                let way = plane.cross(*normal);
                let up = without(plane, *normal);
                let shifted = |point: DVec3| {
                    let share = (level - point).dot(plane) / up.dot(plane);
                    point + up * share
                };
                (way.length() > VANISHES).then(|| Trace {
                    way: way.normalize(),
                    near: shifted(*near),
                    far: shifted(*middle),
                })
            }
        }
    }
}

/// A line in a plane.
struct Trace {
    /// Of length one.
    way: DVec3,
    /// The place on it that was meant.
    near: DVec3,
    /// Another one, for when that is the corner itself.
    far: DVec3,
}

impl Trace {
    /// From the corner to the side that was meant.
    fn leg(&self, corner: DVec3) -> DVec3 {
        let along = |point: DVec3| (point - corner).dot(self.way);
        let near = along(self.near);
        let to = if near.abs() < AT_CORNER {
            along(self.far)
        } else {
            near
        };
        if to < 0.0 { -self.way } else { self.way }
    }
}

/// The angle between two sides, from where they meet to the two places that were meant. Without a plane it is the true
/// one: between two lines in the plane both run along, between two faces square to the line in which they meet.
pub(crate) fn between(
    first: &Side,
    second: &Side,
    plane: Option<DVec3>,
) -> Result<Between, Vanishes> {
    let (a, b) = (first.way(), second.way());
    let is_same = matches!(first, Side::Face { .. }) == matches!(second, Side::Face { .. });
    let common = a.cross(b);
    let square = match plane {
        Some(plane) => plane.normalize_or_zero(),
        None if is_same && common.length() < PARALLEL => {
            let apart = second.near() - first.near();
            // Where the second one is met going square to the first.
            let across = match first {
                Side::Line { .. } => apart - b * (apart.dot(a) / b.dot(a)),
                Side::Face { .. } => a * (apart.dot(b) / a.dot(b)),
            };
            let gap = [first.near(), first.near() + across];
            return Ok(Between::Parallel { gap });
        }
        None if common.length() > VANISHES => common.normalize(),
        // A line square to a face: every plane along the line shows it.
        None => a.any_orthonormal_vector(),
    };
    let one = first.trace(square, first.near()).ok_or(Vanishes(0))?;
    let other = second.trace(square, one.near).ok_or(Vanishes(1))?;
    let apart = other.near - one.near;
    let sine = one.way.cross(other.way).dot(square);
    if sine.abs() < PARALLEL {
        let apart = without(apart, square);
        let across = apart - other.way * (apart.dot(one.way) / other.way.dot(one.way));
        let gap = [one.near, one.near + across];
        return Ok(Between::Parallel { gap });
    }
    let at = one.near + one.way * (apart.cross(other.way).dot(square) / sine);
    let on_other = other.near + other.way * (apart.cross(one.way).dot(square) / sine);
    let legs = [one.leg(at), other.leg(on_other)];
    Ok(Between::Angle {
        angle: angle(legs[0], legs[1]),
        at,
        legs,
    })
}

/// Of a direction in plan against X, 0 up to but not 180 degrees. None for what is plumb.
pub(crate) fn in_plan([a, b]: [DVec3; 2]) -> Option<f64> {
    let way = (b - a).normalize_or_zero();
    let flat = way.truncate();
    (flat.length() > VANISHES).then(|| {
        let turned = flat.y.atan2(flat.x);
        let turned = if turned < 0.0 { turned + PI } else { turned };
        // -0.0000001 and 179.9999999 are the X direction as well.
        if PI - turned < 1e-9 { 0.0 } else { turned }
    })
}
