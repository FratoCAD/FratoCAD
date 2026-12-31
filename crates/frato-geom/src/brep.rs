//! A body given by its boundary: points, edges on curves and faces on surfaces, as CAD files hold it.
//!
//! This is plain data from a file. Nothing here says that it fits together; the kernel adapter finds
//! out when it builds a solid from it. [`Brep::check`] refuses what cannot even be looked at.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::DVec3;
use serde::{Deserialize, Serialize};

use crate::{Aabb, Frame, GeomError, Plane, Result, finite, positive};

/// Most points a curve is drawn with.
const MOST_POINTS: usize = 2000;
/// The highest spline degree that is evaluated.
const MOST_DEGREE: usize = 25;
/// Most points, edges, faces, places in outlines or spline points of one body.
const MOST_ITEMS: usize = 1_000_000;

/// The boundary of a body. All numbers in it that name an edge, a face or a vertex are places in
/// these lists.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Brep {
    /// Points closer than this are meant to be the same, in millimetres.
    pub tolerance: f64,
    pub vertices: Vec<DVec3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    /// The connected parts of the body.
    pub pieces: Vec<Piece>,
    /// Edges without a face, such as an axis.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wires: Vec<u32>,
}

/// One connected part of a body.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    /// Sets of faces that hang together: the outside first, then the hollows inside.
    pub shells: Vec<Vec<u32>>,
}

/// A stretch of a curve between two points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub curve: Curve,
    /// Where the edge starts and ends on its curve, the smaller number first.
    pub range: [f64; 2],
    /// The points at the two ends of `range`; the same one twice for a closed edge.
    pub vertices: [u32; 2],
}

/// A piece of a surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub surface: Surface,
    /// Whether the face looks the way of its surface's own normal. In a solid a face looks out of
    /// the material.
    pub forward: bool,
    /// Outlines and holes. Seen against the way the face looks, the face lies to the left of them.
    pub loops: Vec<Loop>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Loop {
    Edges(Vec<EdgeUse>),
    /// A single point, such as the tip of a cone.
    Vertex(u32),
}

/// An edge as one loop runs along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "(u32, bool)", into = "(u32, bool)")]
pub struct EdgeUse {
    pub edge: u32,
    /// From the start of the edge to its end.
    pub forward: bool,
}

impl From<(u32, bool)> for EdgeUse {
    fn from((edge, forward): (u32, bool)) -> Self {
        Self { edge, forward }
    }
}

impl From<EdgeUse> for (u32, bool) {
    fn from(used: EdgeUse) -> Self {
        (used.edge, used.forward)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    /// `origin + t * direction`, with a direction of any length but zero.
    Line {
        origin: DVec3,
        direction: DVec3,
    },
    /// Around the Z axis of `frame`; the angle in radians starts at X.
    Circle {
        frame: Frame,
        radius: f64,
    },
    /// `origin + radii[0] * cos(t) * X + radii[1] * sin(t) * Y`.
    Ellipse {
        frame: Frame,
        radii: [f64; 2],
    },
    Spline(SplineCurve),
}

/// A B-spline with `points + degree + 1` knots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplineCurve {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub points: Vec<DVec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weights: Option<Vec<f64>>,
}

/// The surface's own normal is Z for a plane and points away from the axis or centre for the round
/// ones. For a spline it is the direction along U crossed with the one along V.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Plane(Frame),
    /// Around the Z axis of `frame`.
    Cylinder {
        frame: Frame,
        radius: f64,
    },
    /// Around the Z axis of `frame`, with `radius` at its origin. The radius grows along Z for a
    /// positive half angle and shrinks for a negative one.
    Cone {
        frame: Frame,
        radius: f64,
        half_angle: f64,
    },
    Sphere {
        frame: Frame,
        radius: f64,
    },
    /// Around the Z axis of `frame`: `major` to the middle of the tube, `minor` the tube's radius.
    Torus {
        frame: Frame,
        major: f64,
        minor: f64,
    },
    Spline(SplineSurface),
}

/// A B-spline surface; `points[i][j]` with `i` along U and `j` along V.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplineSurface {
    pub degrees: [usize; 2],
    pub knots: [Vec<f64>; 2],
    pub points: Vec<Vec<DVec3>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weights: Option<Vec<Vec<f64>>>,
}

impl Brep {
    /// Whether every shell closes all round, so that there is an inside: at each of its edges its
    /// faces come in pairs. Without that it is an open surface.
    pub fn is_closed(&self) -> bool {
        let mut shells = self
            .pieces
            .iter()
            .flat_map(|piece| &piece.shells)
            .peekable();
        shells.peek().is_some()
            && shells.all(|shell| {
                let uses = self.uses(shell);
                !shell.is_empty() && uses.values().all(|faces| faces.len().is_multiple_of(2))
            })
    }

    /// What a closed boundary of flat faces with straight edges encloses, in mm3, and the middle of it: exact, whether
    /// or not a kernel can make a solid of it. It may be inside out, as long as all its faces are. `None` if it is
    /// open, if something of it is round, if some faces look in and others out, or if it encloses nothing.
    pub fn flat_solid(&self) -> Option<(f64, DVec3)> {
        // Near the body, so that no digits are lost.
        let near = *self.vertices.first()?;
        let point = |vertex: u32| Some(*self.vertices.get(usize::try_from(vertex).ok()?)? - near);
        let (mut volume, mut middle) = (0.0, DVec3::ZERO);
        if !self.is_closed() {
            return None;
        }
        for piece in &self.pieces {
            let (mut own, mut moment) = (0.0, DVec3::ZERO);
            // How often each edge is run along forward, less how often backward.
            let mut turns = BTreeMap::<u32, i32>::new();
            for face in piece.shells.iter().flatten() {
                let face = self.faces.get(usize::try_from(*face).ok()?)?;
                if !matches!(face.surface, Surface::Plane(_)) {
                    return None;
                }
                for ring in &face.loops {
                    let Loop::Edges(ring) = ring else { continue };
                    let mut first = None;
                    for used in ring {
                        let edge = self.edges.get(usize::try_from(used.edge).ok()?)?;
                        if !matches!(edge.curve, Curve::Line { .. }) {
                            return None;
                        }
                        *turns.entry(used.edge).or_default() += if used.forward { 1 } else { -1 };
                        let [a, b] = edge.vertices;
                        let (a, b) = if used.forward { (a, b) } else { (b, a) };
                        let (a, b) = (point(a)?, point(b)?);
                        // A tetrahedron from the first corner of the outline.
                        let first = *first.get_or_insert(a);
                        let part = first.dot(a.cross(b)) / 6.0;
                        own += part;
                        moment += (first + a + b) * (part / 4.0);
                    }
                }
            }
            if turns.values().any(|turns| *turns != 0) {
                return None;
            }
            let sign = if own < 0.0 { -1.0 } else { 1.0 };
            volume += own * sign;
            middle += moment * sign;
        }
        let is_something = volume.is_finite() && volume > 0.0 && middle.is_finite();
        is_something.then(|| (volume, near + middle / volume))
    }

    /// Which of these faces lie at each edge, one entry for every time a loop runs along it.
    pub fn uses<'a>(&self, faces: impl IntoIterator<Item = &'a u32>) -> BTreeMap<u32, Vec<u32>> {
        let mut uses = BTreeMap::<u32, Vec<u32>>::new();
        for index in faces {
            let face = usize::try_from(*index).ok();
            let Some(face) = face.and_then(|index| self.faces.get(index)) else {
                continue;
            };
            for ring in &face.loops {
                let Loop::Edges(edges) = ring else { continue };
                for used in edges {
                    uses.entry(used.edge).or_default().push(*index);
                }
            }
        }
        uses
    }

    /// The box around all points and edges, exact for all but splines. A face can only bulge out of
    /// it if it is part of a sphere, a torus or a spline surface.
    pub fn bounds(&self) -> Option<Aabb> {
        let edges = self.edges.iter().flat_map(Edge::extremes);
        // A whole ball or ring has no edge.
        let whole = self.faces.iter().filter(|face| face.loops.is_empty());
        let round = whole.filter_map(|face| match &face.surface {
            Surface::Sphere { frame, radius } => Some((frame.origin(), *radius)),
            Surface::Torus {
                frame,
                major,
                minor,
            } => Some((frame.origin(), major + minor)),
            _ => None,
        });
        let round = round.flat_map(|(centre, reach)| [centre - reach, centre + reach]);
        Aabb::around(self.vertices.iter().copied().chain(edges).chain(round))
    }

    /// Refuses what is too large, not a number or names something that is not there. Whether the
    /// faces fit together is not looked at.
    pub fn check(&self) -> Result<()> {
        let few = |count: usize| {
            if count <= MOST_ITEMS {
                Ok(())
            } else {
                Err(GeomError::BadBody("it has too many faces, edges or points"))
            }
        };
        let within = |index: &u32, count: usize| {
            if usize::try_from(*index).is_ok_and(|index| index < count) {
                Ok(())
            } else {
                Err(GeomError::BadBody("it names something that is not there"))
            }
        };
        let (vertices, edges, faces) = (self.vertices.len(), self.edges.len(), self.faces.len());
        for count in [vertices, edges, faces, self.pieces.len(), self.wires.len()] {
            few(count)?;
        }
        few(self.edges.iter().map(|edge| edge.curve.size()).sum())?;
        few(self.faces.iter().map(|face| face.surface.size()).sum())?;
        if positive(self.tolerance, "tolerance")? > 1.0 {
            return Err(GeomError::BadBody("its tolerance is too large"));
        }
        if !self.vertices.iter().all(|vertex| vertex.is_finite()) {
            return Err(GeomError::NotFinite("corner"));
        }
        for edge in &self.edges {
            let [start, end] = edge.range;
            if finite(start, "edge")? > finite(end, "edge")? {
                return Err(GeomError::BadBody("an edge ends before it starts"));
            }
            for vertex in &edge.vertices {
                within(vertex, vertices)?;
            }
            edge.curve.check()?;
        }
        let mut uses = 0;
        for face in &self.faces {
            face.surface.check()?;
            uses += face.loops.len();
            for ring in &face.loops {
                match ring {
                    Loop::Vertex(vertex) => within(vertex, vertices)?,
                    Loop::Edges(ring) => {
                        uses += ring.len();
                        for used in ring {
                            within(&used.edge, edges)?;
                        }
                    }
                }
            }
            few(uses)?;
        }
        let mut seen = vec![false; faces];
        for index in self.pieces.iter().flat_map(|p| p.shells.iter().flatten()) {
            within(index, faces)?;
            let place = usize::try_from(*index).ok();
            if let Some(seen) = place.and_then(|place| seen.get_mut(place))
                && std::mem::replace(seen, true)
            {
                return Err(GeomError::BadBody("a face belongs to it twice"));
            }
        }
        for edge in &self.wires {
            within(edge, edges)?;
        }
        Ok(())
    }

    /// The same body with everything given in `frame`, which itself is given like the body is now.
    pub fn seen_from(&self, frame: &Frame) -> Result<Self> {
        self.moved(&Motion {
            point: &|point| frame.point_to_local(point),
            vector: &|vector| frame.vector_to_local(vector),
            mirrors: false,
        })
    }

    /// The mirror image in `plane`.
    pub fn mirrored(&self, plane: &Plane) -> Result<Self> {
        let normal = plane.normal();
        self.moved(&Motion {
            point: &|point| point - normal * (2.0 * plane.signed_distance(point)),
            vector: &|vector| vector - normal * (2.0 * normal.dot(vector)),
            mirrors: true,
        })
    }

    fn moved(&self, motion: &Motion<'_>) -> Result<Self> {
        let edges = self.edges.iter().map(|edge| {
            Ok(Edge {
                curve: motion.curve(&edge.curve)?,
                ..edge.clone()
            })
        });
        let faces = self.faces.iter().map(|face| motion.face(face));
        Ok(Self {
            tolerance: self.tolerance,
            vertices: motion.points(&self.vertices),
            edges: edges.collect::<Result<_>>()?,
            faces: faces.collect::<Result<_>>()?,
            pieces: self.pieces.clone(),
            wires: self.wires.clone(),
        })
    }

    /// Whether the other one has the same faces and edges in the same order, with no number more
    /// than `gap` away. Copies of one body are alike; two ways to describe one shape are not.
    pub fn is_like(&self, other: &Self, gap: f64) -> bool {
        let (mine, theirs) = (Content::of(self), Content::of(other));
        let mut numbers = mine.numbers.iter().zip(&theirs.numbers);
        mine.links == theirs.links
            && mine.numbers.len() == theirs.numbers.len()
            && numbers.all(|(a, b)| (a - b).abs() <= gap)
    }
}

/// Takes points and directions somewhere else without changing lengths and angles.
struct Motion<'a> {
    point: &'a dyn Fn(DVec3) -> DVec3,
    vector: &'a dyn Fn(DVec3) -> DVec3,
    /// Left becomes right.
    mirrors: bool,
}

impl Motion<'_> {
    fn points(&self, points: &[DVec3]) -> Vec<DVec3> {
        points.iter().map(|point| (self.point)(*point)).collect()
    }

    /// After a mirror the Z axis points the other way than the image of the old one, because every
    /// frame is right-handed. X and Y are the images.
    fn frame(&self, frame: &Frame) -> Result<Frame> {
        let (x, y) = ((self.vector)(frame.x()), (self.vector)(frame.y()));
        Frame::new((self.point)(frame.origin()), x, y)
    }

    fn curve(&self, curve: &Curve) -> Result<Curve> {
        Ok(match curve {
            Curve::Line { origin, direction } => Curve::Line {
                origin: (self.point)(*origin),
                direction: (self.vector)(*direction),
            },
            Curve::Circle { frame, radius } => Curve::Circle {
                frame: self.frame(frame)?,
                radius: *radius,
            },
            Curve::Ellipse { frame, radii } => Curve::Ellipse {
                frame: self.frame(frame)?,
                radii: *radii,
            },
            Curve::Spline(spline) => Curve::Spline(SplineCurve {
                points: self.points(&spline.points),
                ..spline.clone()
            }),
        })
    }

    fn face(&self, face: &Face) -> Result<Face> {
        // Whether the surface's own normal turns round against the image of the old one.
        let mut turns = false;
        let surface = match &face.surface {
            Surface::Plane(frame) => {
                turns = self.mirrors;
                Surface::Plane(self.frame(frame)?)
            }
            Surface::Cylinder { frame, radius } => Surface::Cylinder {
                frame: self.frame(frame)?,
                radius: *radius,
            },
            Surface::Cone {
                frame,
                radius,
                half_angle,
            } => Surface::Cone {
                frame: self.frame(frame)?,
                radius: *radius,
                half_angle: if self.mirrors {
                    -half_angle
                } else {
                    *half_angle
                },
            },
            Surface::Sphere { frame, radius } => Surface::Sphere {
                frame: self.frame(frame)?,
                radius: *radius,
            },
            Surface::Torus {
                frame,
                major,
                minor,
            } => Surface::Torus {
                frame: self.frame(frame)?,
                major: *major,
                minor: *minor,
            },
            Surface::Spline(spline) => {
                turns = self.mirrors;
                let rows = spline.points.iter().map(|row| self.points(row));
                Surface::Spline(SplineSurface {
                    points: rows.collect(),
                    ..spline.clone()
                })
            }
        };
        let mut loops = face.loops.clone();
        if self.mirrors {
            for ring in &mut loops {
                if let Loop::Edges(uses) = ring {
                    uses.reverse();
                    for used in uses {
                        used.forward = !used.forward;
                    }
                }
            }
        }
        Ok(Face {
            surface,
            forward: face.forward != turns,
            loops,
        })
    }
}

/// Everything in a boundary in one fixed order.
#[derive(Default)]
pub(crate) struct Content {
    /// How many there are of what, and what belongs to what.
    pub links: Vec<u64>,
    pub numbers: Vec<f64>,
}

impl Content {
    pub fn of(brep: &Brep) -> Self {
        let mut content = Self::default();
        content.numbers.push(brep.tolerance);
        content.points(&brep.vertices);
        content.count(brep.edges.len());
        for edge in &brep.edges {
            content.links.extend(edge.vertices.map(u64::from));
            content.numbers.extend(edge.range);
            content.curve(&edge.curve);
        }
        content.count(brep.faces.len());
        for face in &brep.faces {
            content.links.push(u64::from(face.forward));
            content.surface(&face.surface);
            content.count(face.loops.len());
            for ring in &face.loops {
                match ring {
                    Loop::Vertex(vertex) => content.links.extend([0, u64::from(*vertex)]),
                    Loop::Edges(uses) => {
                        content.links.push(1);
                        content.count(uses.len());
                        let uses = uses.iter();
                        let uses = uses.map(|u| 2 * u64::from(u.edge) + u64::from(u.forward));
                        content.links.extend(uses);
                    }
                }
            }
        }
        content.count(brep.pieces.len());
        for piece in &brep.pieces {
            content.count(piece.shells.len());
            for shell in &piece.shells {
                content.count(shell.len());
                content.links.extend(shell.iter().copied().map(u64::from));
            }
        }
        let wires = brep.wires.iter().copied().map(u64::from);
        content.links.extend(wires);
        content
    }

    fn count(&mut self, count: usize) {
        self.links.push(count as u64);
    }

    fn point(&mut self, point: &DVec3) {
        self.numbers.extend(point.to_array());
    }

    fn points(&mut self, points: &[DVec3]) {
        self.count(points.len());
        points.iter().for_each(|point| self.point(point));
    }

    fn frame(&mut self, frame: &Frame) {
        for part in [frame.origin(), frame.x(), frame.y()] {
            self.point(&part);
        }
    }

    fn list(&mut self, numbers: &[f64]) {
        self.count(numbers.len());
        self.numbers.extend(numbers);
    }

    fn curve(&mut self, curve: &Curve) {
        match curve {
            Curve::Line { origin, direction } => {
                self.links.push(0);
                self.point(origin);
                self.point(direction);
            }
            Curve::Circle { frame, radius } => {
                self.links.push(1);
                self.frame(frame);
                self.numbers.push(*radius);
            }
            Curve::Ellipse { frame, radii } => {
                self.links.push(2);
                self.frame(frame);
                self.numbers.extend(radii);
            }
            Curve::Spline(spline) => {
                self.links.push(3);
                self.count(spline.degree);
                self.list(&spline.knots);
                self.points(&spline.points);
                self.list(spline.weights.as_deref().unwrap_or_default());
            }
        }
    }

    fn surface(&mut self, surface: &Surface) {
        match surface {
            Surface::Plane(frame) => {
                self.links.push(0);
                self.frame(frame);
            }
            Surface::Cylinder { frame, radius } => {
                self.links.push(1);
                self.frame(frame);
                self.numbers.push(*radius);
            }
            Surface::Cone {
                frame,
                radius,
                half_angle,
            } => {
                self.links.push(2);
                self.frame(frame);
                self.numbers.extend([radius, half_angle]);
            }
            Surface::Sphere { frame, radius } => {
                self.links.push(3);
                self.frame(frame);
                self.numbers.push(*radius);
            }
            Surface::Torus {
                frame,
                major,
                minor,
            } => {
                self.links.push(4);
                self.frame(frame);
                self.numbers.extend([major, minor]);
            }
            Surface::Spline(spline) => {
                self.links.push(5);
                for (degree, knots) in spline.degrees.iter().zip(&spline.knots) {
                    self.count(*degree);
                    self.list(knots);
                }
                self.count(spline.points.len());
                for row in &spline.points {
                    self.points(row);
                }
                let weights = spline.weights.as_deref().unwrap_or_default();
                self.count(weights.len());
                for row in weights {
                    self.list(row);
                }
            }
        }
    }
}

impl Edge {
    /// Points along the edge from its start to its end, joined by lines that stay within
    /// `deviation` of a circle and close to a spline. Empty if the curve makes no sense.
    pub fn polyline(&self, deviation: f64) -> Vec<DVec3> {
        let [start, end] = self.range;
        let steps = match &self.curve {
            Curve::Line { .. } => 1,
            Curve::Circle { radius, .. } => arc_steps(*radius, end - start, deviation),
            Curve::Ellipse { radii, .. } => {
                arc_steps(radii[0].max(radii[1]), end - start, deviation)
            }
            Curve::Spline(spline) => return spline.polyline(start, end),
        };
        let at = |step: usize| start + (end - start) * step as f64 / steps as f64;
        (0..=steps)
            .map(|step| self.curve.point(at(step)))
            .collect::<Option<_>>()
            .unwrap_or_default()
    }

    /// Points whose box is the box of the edge. Of a spline it is close to that.
    fn extremes(&self) -> Vec<DVec3> {
        let [start, end] = self.range;
        let (frame, radii) = match &self.curve {
            Curve::Line { .. } => return self.polyline(1.0),
            Curve::Spline(spline) => return spline.polyline(start, end),
            Curve::Circle { frame, radius } => (frame, [*radius; 2]),
            Curve::Ellipse { frame, radii } => (frame, *radii),
        };
        // Along an axis the curve goes as far as it can at one angle, and back at the opposite one.
        let across = (frame.x() * radii[0]).to_array();
        let up = (frame.y() * radii[1]).to_array();
        let turns = across.iter().zip(up).flat_map(|(across, up)| {
            let first = up.atan2(*across);
            [first, first + PI]
        });
        let inside = turns
            .map(|angle| start + (angle - start).rem_euclid(TAU))
            .filter(|angle| *angle < end);
        let angles = [start, end].into_iter().chain(inside);
        angles.filter_map(|t| self.curve.point(t)).collect()
    }
}

/// Whether numbers and points of a spline make one, in one direction.
fn check_spline(degree: usize, knots: &[f64], points: usize) -> Result<()> {
    let fits = (1..=MOST_DEGREE).contains(&degree) && points > degree;
    if !fits || knots.len() != points + degree + 1 {
        return Err(GeomError::BadBody("a spline has the wrong number of knots"));
    }
    if !knots.iter().all(|knot| knot.is_finite()) || !knots.is_sorted() {
        return Err(GeomError::BadBody("the knots of a spline are out of order"));
    }
    Ok(())
}

/// Whether there is a weight for every point, if there are any.
fn check_weights(points: &[DVec3], weights: Option<&Vec<f64>>) -> Result<()> {
    if !points.iter().all(|point| point.is_finite()) {
        return Err(GeomError::NotFinite("point of a spline"));
    }
    let Some(weights) = weights else {
        return Ok(());
    };
    if weights.len() != points.len() {
        return Err(GeomError::BadBody(
            "a spline has the wrong number of weights",
        ));
    }
    for weight in weights {
        positive(*weight, "weight")?;
    }
    Ok(())
}

impl Curve {
    fn size(&self) -> usize {
        match self {
            Self::Spline(spline) => spline.points.len() + spline.knots.len(),
            _ => 0,
        }
    }

    fn check(&self) -> Result<()> {
        match self {
            Self::Line { origin, direction } => {
                finite(origin.length(), "edge")?;
                positive(direction.length(), "edge")?;
            }
            Self::Circle { radius, .. } => {
                positive(*radius, "radius")?;
            }
            Self::Ellipse { radii, .. } => {
                positive(radii[0], "radius")?;
                positive(radii[1], "radius")?;
            }
            Self::Spline(spline) => {
                check_spline(spline.degree, &spline.knots, spline.points.len())?;
                check_weights(&spline.points, spline.weights.as_ref())?;
            }
        }
        Ok(())
    }
}

impl Surface {
    fn size(&self) -> usize {
        match self {
            Self::Spline(spline) => {
                let points: usize = spline.points.iter().map(Vec::len).sum();
                points + spline.knots.iter().map(Vec::len).sum::<usize>()
            }
            _ => 0,
        }
    }

    fn check(&self) -> Result<()> {
        match self {
            Self::Plane(_) => {}
            Self::Cylinder { radius, .. } | Self::Sphere { radius, .. } => {
                positive(*radius, "radius")?;
            }
            Self::Cone {
                radius, half_angle, ..
            } => {
                let slope = finite(*half_angle, "angle")?.abs();
                if finite(*radius, "radius")? < 0.0 || slope >= FRAC_PI_2 {
                    return Err(GeomError::BadBody("a cone has an impossible size"));
                }
            }
            Self::Torus { major, minor, .. } => {
                finite(*major, "radius")?;
                positive(*minor, "radius")?;
            }
            Self::Spline(spline) => {
                let columns = spline.points.first().map_or(0, Vec::len);
                let rows = spline.points.len();
                if !spline.points.iter().all(|row| row.len() == columns)
                    || spline.weights.as_ref().is_some_and(|w| w.len() != rows)
                {
                    return Err(GeomError::BadBody("the rows of a spline differ in length"));
                }
                let [along, across] = &spline.knots;
                check_spline(spline.degrees[0], along, rows)?;
                check_spline(spline.degrees[1], across, columns)?;
                for (index, row) in spline.points.iter().enumerate() {
                    let weights = spline.weights.as_ref();
                    check_weights(row, weights.and_then(|weights| weights.get(index)))?;
                }
            }
        }
        Ok(())
    }
}

fn arc_steps(radius: f64, angle: f64, deviation: f64) -> usize {
    let step = 2.0 * (1.0 - (deviation / radius).clamp(1e-6, 0.3)).acos();
    // A cast from a number that is out of range or not a number gives the nearest end or zero.
    ((angle / step).ceil() as usize).clamp(2, MOST_POINTS)
}

impl Curve {
    /// `None` where the curve has no point, which only happens with senseless numbers.
    pub fn point(&self, t: f64) -> Option<DVec3> {
        let round = |frame: &Frame, x: f64, y: f64| {
            frame.origin() + frame.x() * (x * t.cos()) + frame.y() * (y * t.sin())
        };
        Some(match self {
            Self::Line { origin, direction } => *origin + *direction * t,
            Self::Circle { frame, radius } => round(frame, *radius, *radius),
            Self::Ellipse { frame, radii } => round(frame, radii[0], radii[1]),
            Self::Spline(spline) => spline.point(t)?,
        })
        .filter(|point| point.is_finite())
    }
}

impl SplineCurve {
    /// De Boor's algorithm; before the first and after the last knot it stays at the end.
    fn point(&self, t: f64) -> Option<DVec3> {
        let (degree, last) = (self.degree, self.points.len().checked_sub(1)?);
        if degree > MOST_DEGREE || degree > last || self.knots.len() != last + degree + 2 {
            return None;
        }
        let inner = self.knots.get(degree..=last + 1)?;
        let t = t.max(*inner.first()?).min(*inner.last()?);
        // The last span that starts at or before `t` and is not empty at the end of the curve.
        let after = inner.partition_point(|knot| *knot <= t);
        let mut span = degree + after.saturating_sub(1);
        while span > degree && (span > last || self.knots.get(span) == self.knots.get(span + 1)) {
            span -= 1;
        }
        let knot = |index: usize| self.knots.get(index).copied();
        let mut points = (span - degree..=span)
            .map(|index| {
                let weight = match &self.weights {
                    Some(weights) => *weights.get(index)?,
                    None => 1.0,
                };
                Some((self.points.get(index)?.extend(1.0)) * weight)
            })
            .collect::<Option<Vec<_>>>()?;
        for round in 1..=degree {
            for index in (round..=degree).rev() {
                let low = knot(span + index - degree)?;
                let high = knot(span + index + 1 - round)?;
                let share = if high > low {
                    (t - low) / (high - low)
                } else {
                    0.0
                };
                let before = *points.get(index - 1)?;
                let point = points.get_mut(index)?;
                *point = before.lerp(*point, share);
            }
        }
        let point = points.last()?;
        Some(point.truncate() / point.w)
    }

    fn polyline(&self, start: f64, end: f64) -> Vec<DVec3> {
        const PER_SPAN: usize = 8;
        let mut stops: Vec<f64> = self.knots.clone();
        stops.retain(|knot| *knot > start && *knot < end);
        stops.dedup();
        let steps = if self.degree <= 1 { 1 } else { PER_SPAN };
        // A curve with very many spans is drawn from span to span, or skipping some.
        let steps = if stops.len() * steps > MOST_POINTS {
            1
        } else {
            steps
        };
        let skip = stops.len() / MOST_POINTS + 1;
        let stops = stops.into_iter().step_by(skip).chain([end]);
        let mut from = start;
        let mut at = vec![start];
        for stop in stops {
            at.extend((1..=steps).map(|step| from + (stop - from) * step as f64 / steps as f64));
            from = stop;
        }
        at.into_iter()
            .map(|t| self.point(t))
            .collect::<Option<_>>()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_on_a_spline_and_its_polyline() {
        // A quarter circle of radius 2 as a rational spline, exact by construction, followed by a
        // straight piece from (0, 2) to (-4, 2) over the same knot length.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let spline = SplineCurve {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0],
            points: vec![
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(2.0, 2.0, 0.0),
                DVec3::new(0.0, 2.0, 0.0),
                DVec3::new(-2.0, 2.0, 0.0),
                DVec3::new(-4.0, 2.0, 0.0),
            ],
            weights: Some(vec![1.0, half, 1.0, 1.0, 1.0]),
        };
        let edge = Edge {
            curve: Curve::Spline(spline.clone()),
            range: [0.0, 2.0],
            vertices: [0, 1],
        };
        for (t, expected) in [
            (0.0, DVec3::new(2.0, 0.0, 0.0)),
            // The middle of the arc by symmetry.
            (0.5, DVec3::new(2.0 * half, 2.0 * half, 0.0)),
            (1.0, DVec3::new(0.0, 2.0, 0.0)),
            (1.25, DVec3::new(-1.0, 2.0, 0.0)),
            (2.0, DVec3::new(-4.0, 2.0, 0.0)),
            (9.0, DVec3::new(-4.0, 2.0, 0.0)),
        ] {
            let point = edge.curve.point(t).unwrap();
            assert!(point.distance(expected) < 1e-12, "{t}: {point}");
        }
        // Quarter circle 2 * pi / 2 = 3.1416 and the straight piece 4, chords a little shorter.
        let length: f64 = edge
            .polyline(0.1)
            .windows(2)
            .map(|pair| pair[0].distance(pair[1]))
            .sum();
        assert!((length - 7.1416).abs() < 0.01, "{length}");

        let broken = SplineCurve {
            knots: vec![0.0; 3],
            ..spline
        };
        assert_eq!(Curve::Spline(broken).point(0.5), None);
    }

    #[test]
    fn the_box_holds_round_edges_exactly() {
        let h = std::f64::consts::SQRT_2;
        // Arcs of a circle of radius 2 about the origin.
        let cases = [
            // The whole circle, known by one point.
            ([0.0, TAU], [-2.0, -2.0], [2.0, 2.0]),
            // From 45 over 90 to 135 degrees: up to the top, but not to the sides.
            ([PI / 4.0, 3.0 * PI / 4.0], [-h, h], [h, 2.0]),
            // From 315 over 360 to 405 degrees.
            ([7.0 * PI / 4.0, 9.0 * PI / 4.0], [h, -h], [2.0, h]),
        ];
        for (range, low, high) in cases {
            let curve = Curve::Circle {
                frame: Frame::WORLD,
                radius: 2.0,
            };
            let ends = range.map(|t| curve.point(t).unwrap());
            let brep = Brep {
                tolerance: 1e-3,
                vertices: ends.to_vec(),
                edges: vec![Edge {
                    curve,
                    range,
                    vertices: [0, 1],
                }],
                ..Brep::default()
            };
            let bounds = brep.bounds().unwrap();
            let expected = |[x, y]: [f64; 2]| DVec3::new(x, y, 0.0);
            assert!(bounds.min.distance(expected(low)) < 1e-9, "{range:?}");
            assert!(bounds.max.distance(expected(high)) < 1e-9, "{range:?}");
        }
    }
}
