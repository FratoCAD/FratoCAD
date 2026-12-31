//! Where a straight line goes through the faces of a body from another program.

use std::f64::consts::{PI, TAU};

use frato_geom::brep::{Face, Loop, Surface};
use frato_geom::{Aabb, Brep, DVec3, Frame};

use crate::solve::segment_meets_box;

/// Directions with a smaller share than this along each other are square.
const SQUARE: f64 = 1e-12;
/// Round edges are followed with lines that stay this close, in millimetres.
const DEVIATION: f64 = 0.01;

/// The place where the line goes through a face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hit {
    /// In lengths of the line's unit direction from its origin.
    pub at: f64,
    /// Into the wood, not out of it.
    pub enters: bool,
    /// The cosine of the angle between the line and the normal of the face, 0 to 1.
    pub cos: f64,
    /// The radius if the face is round, else 0.
    pub round: f64,
}

/// All hits in order along the line `origin + t * direction`, both given in the frame of the body.
/// `None` if the line comes near a face for which there is no formula.
pub(crate) fn hits(brep: &Brep, origin: DVec3, direction: DVec3) -> Option<Vec<Hit>> {
    let mut found = Vec::new();
    for index in brep.pieces.iter().flat_map(|p| p.shells.iter().flatten()) {
        let face = usize::try_from(*index).ok();
        let face = face.and_then(|index| brep.faces.get(index))?;
        let sight = Sight {
            brep,
            face,
            origin,
            direction,
        };
        sight.look(&mut found)?;
    }
    found.sort_by(|a, b| a.at.total_cmp(&b.at));
    Some(found)
}

/// One face, looked at along the line.
struct Sight<'a> {
    brep: &'a Brep,
    face: &'a Face,
    origin: DVec3,
    direction: DVec3,
}

impl Sight<'_> {
    fn look(&self, found: &mut Vec<Hit>) -> Option<()> {
        match &self.face.surface {
            Surface::Plane(frame) => {
                let normal = frame.z();
                let along = normal.dot(self.direction);
                if along.abs() >= SQUARE {
                    let at = normal.dot(frame.origin() - self.origin) / along;
                    let place = frame.point_to_local(self.point(at));
                    let seen = |point: DVec3| {
                        let from = frame.point_to_local(point) - place;
                        (from.x, from.y)
                    };
                    self.keep(found, at, normal, 0.0, seen);
                }
            }
            Surface::Cylinder { frame, radius } => self.round(found, frame, *radius, 0.0),
            Surface::Cone {
                frame,
                radius,
                half_angle,
            } => self.round(found, frame, *radius, *half_angle),
            Surface::Sphere { frame, radius } if self.face.loops.is_empty() => {
                let from = self.origin - frame.origin();
                let half = from.dot(self.direction);
                let square = half * half - from.length_squared() + radius * radius;
                if square > 0.0 {
                    for at in [-half - square.sqrt(), -half + square.sqrt()] {
                        let normal = (self.point(at) - frame.origin()) / *radius;
                        found.push(self.hit(at, normal, *radius));
                    }
                }
            }
            surface => return self.is_far(surface).then_some(()),
        }
        Some(())
    }

    fn point(&self, at: f64) -> DVec3 {
        self.origin + self.direction * at
    }

    fn hit(&self, at: f64, normal: DVec3, round: f64) -> Hit {
        let along = normal.dot(self.direction);
        Hit {
            at,
            enters: (along < 0.0) == self.face.forward,
            cos: along.abs().min(1.0),
            round,
        }
    }

    /// A cylinder, or a cone if there is an angle.
    fn round(&self, found: &mut Vec<Hit>, frame: &Frame, radius: f64, half_angle: f64) {
        let slope = half_angle.tan();
        let o = frame.point_to_local(self.origin);
        let d = frame.vector_to_local(self.direction);
        let wide = radius + slope * o.z;
        // x^2 + y^2 = (radius + slope * z)^2 along the line, as a * t^2 + 2 * b * t + c = 0.
        let a = d.x * d.x + d.y * d.y - slope * slope * d.z * d.z;
        let b = o.x * d.x + o.y * d.y - slope * wide * d.z;
        let c = o.x * o.x + o.y * o.y - wide * wide;
        let places = if a.abs() >= SQUARE {
            let square = b * b - a * c;
            if square <= 0.0 {
                return;
            }
            [(-b - square.sqrt()) / a, (-b + square.sqrt()) / a].to_vec()
        } else if b.abs() >= SQUARE {
            vec![-c / (2.0 * b)]
        } else {
            return;
        };
        for at in places {
            let place = o + d * at;
            let reach = radius + slope * place.z;
            if reach <= 0.0 {
                continue;
            }
            let outwards = DVec3::new(place.x / reach, place.y / reach, 0.0) * half_angle.cos();
            let normal = frame.vector_to_world(outwards - DVec3::Z * half_angle.sin());
            let angle = place.y.atan2(place.x);
            // Towards the wide end of a cone the way never comes to its tip.
            let up = if slope < 0.0 { -1.0 } else { 1.0 };
            let seen = |point: DVec3| {
                let point = frame.point_to_local(point);
                let turn = point.y.atan2(point.x) - angle;
                let turn = (turn + PI).rem_euclid(TAU) - PI;
                (turn, (point.z - place.z) * up)
            };
            self.keep(found, at, normal, reach, seen);
        }
    }

    /// Adds the hit if the place lies inside the outlines of the face. `seen` gives a point of an
    /// outline as (sideways, upwards) from there. Going straight up from inside the face, one
    /// crosses its outlines an odd number of times.
    fn keep(
        &self,
        found: &mut Vec<Hit>,
        at: f64,
        normal: DVec3,
        round: f64,
        seen: impl Fn(DVec3) -> (f64, f64),
    ) {
        let mut inside = false;
        for ring in &self.face.loops {
            let Loop::Edges(uses) = ring else { continue };
            for used in uses {
                let line: Vec<(f64, f64)> =
                    self.outline(used.edge).into_iter().map(&seen).collect();
                for (a, b) in line.iter().zip(line.iter().skip(1)) {
                    // On a round face a step of more than half a turn is one across the back.
                    let crosses = (a.0 >= 0.0) != (b.0 >= 0.0);
                    if crosses && (round == 0.0 || (a.0 - b.0).abs() < PI) {
                        let height = a.1 + (b.1 - a.1) * (a.0 / (a.0 - b.0));
                        inside ^= height > 0.0;
                    }
                }
            }
        }
        if inside {
            found.push(self.hit(at, normal, round));
        }
    }

    /// An edge as a line from one of its corners to the other. Edges that meet end in the very same
    /// point, so nothing slips through between them.
    fn outline(&self, edge: u32) -> Vec<DVec3> {
        let edge = usize::try_from(edge).ok();
        let Some(edge) = edge.and_then(|index| self.brep.edges.get(index)) else {
            return Vec::new();
        };
        let mut line = edge.polyline(DEVIATION);
        let corner = |index: u32| {
            let index = usize::try_from(index).ok()?;
            self.brep.vertices.get(index).copied()
        };
        let [start, end] = edge.vertices.map(corner);
        if let (Some(first), Some(start)) = (line.first_mut(), start) {
            *first = start;
        }
        if let (Some(last), Some(end)) = (line.last_mut(), end) {
            *last = end;
        }
        line
    }

    /// Whether the line surely misses a face without a formula.
    fn is_far(&self, surface: &Surface) -> bool {
        let around = match surface {
            Surface::Sphere { frame, radius } => {
                let centre = frame.origin();
                Aabb::around([centre - *radius, centre + *radius])
            }
            Surface::Torus {
                frame,
                major,
                minor,
            } => {
                let (centre, reach) = (frame.origin(), major.abs() + minor);
                Aabb::around([centre - reach, centre + reach])
            }
            Surface::Spline(spline) => Aabb::around(spline.points.iter().flatten().copied()),
            _ => None,
        };
        let all = (f64::MIN, f64::MAX);
        around.is_none_or(|b| !segment_meets_box(self.origin, self.direction, all, b.min, b.max))
    }
}
