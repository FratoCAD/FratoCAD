//! Solids as a file puts them together: shapes, what is taken from them and what is joined. Only a
//! geometry kernel can work out the result, so the caller lends one as [`Carve`].

use std::f64::consts::TAU;
use std::sync::Arc;

use frato_geom::brep::Loop;
use frato_geom::{
    Aabb, Brep, Cut, DVec2, DVec3, Frame, GeomError, Mesh, Plane, Region, Shape, SharedBrep,
};

use crate::shape::{Faces, enclosed, surface};

/// A face of a tool this close to the end of the material (mm) is meant to lie in it.
const FLUSH: f64 = 0.01;
/// So far beyond the material a tool reaches where its face would lie in a face of the material (mm).
const OVERSHOOT: f64 = 10.0;
/// Room around solids whose union is what is missing in a block (mm).
const MARGIN: f64 = 100.0;
/// A round shape gets this many flat strips before it is cut: the outcome is made of flat faces only.
const STRIPS: u32 = 72;
/// The flat faces enclose the volume that the kernel measured, to this part of it.
const ALIKE: f64 = 1e-5;
/// The kernel measures to this part of a volume.
const MEASURED: f64 = 1e-7;
/// So many cuts of one part may fail before it is left uncut.
const MOST_FAILURES: usize = 8;
/// So many cuts go to the kernel in one call, with so many faces altogether.
const CUTS_AT_ONCE: usize = 100;
const FACES_AT_ONCE: usize = 2_000;
/// From a body of more faces than this nothing is cut: a call of the kernel could take minutes, and it
/// cannot be broken off.
const MOST_FACES: usize = 2_000;

/// What cuts leave of a shape.
#[derive(Debug, Clone)]
pub struct Carved {
    /// Its flat faces are exact, and it closes all round.
    pub mesh: Arc<Mesh>,
    /// The exact volume in mm3.
    pub volume: f64,
}

/// What a geometry kernel does for the reader: it takes cuts from a shape, all in one frame. If that
/// fails, the place of the cut that is to blame comes back, as far as it is known. It is called from
/// several threads.
pub type Carve<'a> = dyn Fn(&Shape, &[Cut]) -> Result<Carved, Option<usize>> + Sync + 'a;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Solid {
    Shape(Shape),
    /// A body with round faces, and what stands for it as long as it is worked on: the same with flat
    /// strips.
    Round {
        flat: Shape,
        exact: Arc<Brep>,
        /// The way it lies: X along it.
        axes: Frame,
    },
    /// A body with round faces of any kind. Only the kernel can make flat strips of it.
    Exact(Arc<Brep>),
    /// What the cuts leave of it.
    Less(Box<Solid>, Vec<Taken>),
    Union(Vec<Solid>),
    /// What it has in common with all the others.
    Common(Box<Solid>, Vec<Solid>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Taken {
    /// Everything on the side that the normal points to.
    Beyond(Plane),
    Solid(Solid),
}

/// Takes a body to another place where X, Y and Z are these vectors. They are square to each other,
/// but may have any length and be left-handed.
pub(crate) struct Change<'a> {
    pub x: DVec3,
    pub y: DVec3,
    pub z: DVec3,
    pub origin: DVec3,
    /// Whether another outline with so many corners may be checked.
    pub may_compare: &'a dyn Fn(usize) -> bool,
}

impl Change<'_> {
    fn vector(&self, v: DVec3) -> DVec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    fn point(&self, p: DVec3) -> DVec3 {
        self.origin + self.vector(p)
    }

    fn plane(&self, plane: &Plane) -> Option<Plane> {
        let n = plane.normal();
        let [x, y, z] = [self.x, self.y, self.z].map(|axis| axis / axis.length_squared());
        Plane::new(self.point(plane.origin()), x * n.x + y * n.y + z * n.z).ok()
    }

    /// Whether no length changes.
    fn is_even(&self) -> bool {
        let lengths = [self.x, self.y, self.z].map(DVec3::length);
        lengths.iter().all(|length| (length - 1.0).abs() < 1e-9)
    }

    /// A body with round faces. Stretched, a circle is none any more.
    fn brep(&self, brep: &Brep) -> Option<Brep> {
        let frame = Frame::new(self.origin, self.x, self.y).ok()?;
        let back = frame.relative(&Frame::WORLD).ok()?;
        if !self.is_even() {
            return None;
        }
        if self.x.cross(self.y).dot(self.z) > 0.0 {
            return brep.seen_from(&back).ok();
        }
        let ground = Plane::new(DVec3::ZERO, DVec3::Z).ok()?;
        brep.mirrored(&ground).ok()?.seen_from(&back).ok()
    }

    fn shape(&self, shape: &Shape, flaws: &mut Flaws) -> Option<Shape> {
        let is_even = self.is_even();
        // A mirrored shape is one with X and Y the other way round.
        let turns = self.x.cross(self.y).dot(self.z) < 0.0;
        let place = |frame: &Frame| {
            let (x, y) = (self.vector(frame.x()), self.vector(frame.y()));
            let (x, y) = if turns { (y, x) } else { (x, y) };
            Frame::new(self.point(frame.origin()), x, y).ok()
        };
        let flip = |p: &DVec2| if turns { DVec2::new(p.y, p.x) } else { *p };
        match shape {
            Shape::Block { frame, size } if is_even => Some(Shape::Block {
                frame: place(frame)?,
                size: flip(&size.truncate()).extend(size.z),
            }),
            Shape::Cylinder {
                frame,
                radius,
                height,
            } if is_even => Some(Shape::Cylinder {
                frame: place(frame)?,
                radius: *radius,
                height: *height,
            }),
            Shape::Prism {
                frame,
                region,
                height,
            } if is_even => {
                let ring = |ring: &[DVec2]| ring.iter().map(flip).collect::<Vec<_>>();
                let holes = region.holes().iter();
                let count = region.outer().len() + holes.clone().map(Vec::len).sum::<usize>();
                if !(self.may_compare)(count) {
                    return None;
                }
                let holes = holes.map(|hole| ring(hole));
                Some(Shape::Prism {
                    frame: place(frame)?,
                    region: Region::new(ring(region.outer()), holes.collect()).ok()?,
                    height: *height,
                })
            }
            other => {
                let flat = flat(other.clone(), flaws);
                let mut faces = Faces::of(&brep_of(&flat)?)?;
                for point in &mut faces.points {
                    *point = self.point(*point);
                }
                let brep = SharedBrep::new(faces.brep()?).ok()?;
                let frame = Frame::WORLD;
                Some(Shape::Body { frame, brep })
            }
        }
    }
}

/// What is not as the file has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Flaws {
    /// Round faces became flat strips.
    pub strips: bool,
    /// Something could not be cut off or joined.
    pub lacking: bool,
}

/// The corners of a box in the axes of a frame, given in the coordinates of the frame's parent.
pub(crate) fn box_corners(frame: &Frame, low: DVec3, high: DVec3) -> Vec<DVec3> {
    let pick = |bit: u32, low: f64, high: f64, number: u32| {
        if number & bit == 0 { low } else { high }
    };
    (0..8u32)
        .map(|n| {
            let corner = DVec3::new(
                pick(1, low.x, high.x, n),
                pick(2, low.y, high.y, n),
                pick(4, low.z, high.z, n),
            );
            frame.point_to_world(corner)
        })
        .collect()
}

/// Points around which the shape fits: its corners, or those of a box around it.
pub(crate) fn corners(shape: &Shape) -> Vec<DVec3> {
    match shape {
        Shape::Block { frame, size } => box_corners(frame, DVec3::ZERO, *size),
        Shape::Cylinder {
            frame,
            radius,
            height,
        } => box_corners(
            frame,
            DVec3::new(-radius, -radius, 0.0),
            DVec3::new(*radius, *radius, *height),
        ),
        Shape::Prism {
            frame,
            region,
            height,
        } => {
            let ends = |corner: &DVec2| [corner.extend(0.0), corner.extend(*height)];
            let all = region.outer().iter().flat_map(ends);
            all.map(|corner| frame.point_to_world(corner)).collect()
        }
        Shape::Body { frame, brep } => brep
            .bounds()
            .map(|around| box_corners(frame, around.min, around.max))
            .unwrap_or_default(),
    }
}

/// The least and the greatest of these numbers.
pub(crate) fn span(numbers: impl Iterator<Item = f64>) -> (f64, f64) {
    numbers.fold((f64::MAX, f64::MIN), |(low, high), n| {
        (low.min(n), high.max(n))
    })
}

fn framed(shape: Shape, frame: Frame) -> Shape {
    match shape {
        Shape::Block { size, .. } => Shape::Block { frame, size },
        Shape::Prism { region, height, .. } => Shape::Prism {
            frame,
            region,
            height,
        },
        Shape::Cylinder { radius, height, .. } => Shape::Cylinder {
            frame,
            radius,
            height,
        },
        Shape::Body { brep, .. } => Shape::Body { frame, brep },
    }
}

/// The outline moved outwards along every edge that lies at the end of the material.
fn widened(region: &Region, material: &[DVec2]) -> Region {
    let outer = region.outer();
    let edges = outer.iter().zip(outer.iter().cycle().skip(1));
    // For every edge a point on its new line and its direction.
    let lines: Vec<(DVec2, DVec2)> = edges
        .map(|(a, b)| {
            let along = (*b - *a).normalize_or_zero();
            let out = DVec2::new(along.y, -along.x);
            let (_, reach) = span(material.iter().map(|point| (*point - *a).dot(out)));
            let push = if reach.abs() <= FLUSH { OVERSHOOT } else { 0.0 };
            (*a + out * push, along)
        })
        .collect();
    let before = lines.iter().cycle().skip(lines.len().saturating_sub(1));
    let moved = before.zip(&lines).map(|((p, d), (q, e))| {
        let turn = d.perp_dot(*e);
        if turn.abs() < 1e-9 {
            *q
        } else {
            *p + *d * ((*q - *p).perp_dot(*e) / turn)
        }
    });
    Region::new(moved.collect(), region.holes().to_vec()).unwrap_or_else(|_| region.clone())
}

/// The tool with every face that lies at the end of the material moved off it. Files are rounded, and
/// two faces that miss each other by a hair would leave a skin of wood.
pub(crate) fn overshooting(tool: Shape, material: &[DVec3]) -> Shape {
    let frame = *tool.frame();
    let (region, height) = match &tool {
        Shape::Block { size, .. } => match Region::rectangle(size.x, size.y) {
            Ok(region) => (Some(region), size.z),
            Err(_) => return tool,
        },
        Shape::Prism { region, height, .. } => (Some(region.clone()), *height),
        Shape::Cylinder { height, .. } => (None, *height),
        Shape::Body { .. } => return tool,
    };
    let seen: Vec<DVec3> = material.iter().map(|p| frame.point_to_local(*p)).collect();
    let (low, high) = span(seen.iter().map(|point| point.z));
    let start = if low.abs() <= FLUSH { -OVERSHOOT } else { 0.0 };
    let over = if (high - height).abs() <= FLUSH {
        OVERSHOOT
    } else {
        0.0
    };
    let Ok(frame) = frame.moved(frame.z() * start) else {
        return tool;
    };
    let height = height - start + over;
    match (region, tool) {
        (Some(region), _) => {
            let flat: Vec<DVec2> = seen.iter().map(|point| point.truncate()).collect();
            Shape::Prism {
                frame,
                region: widened(&region, &flat),
                height,
            }
        }
        (None, Shape::Cylinder { radius, .. }) => Shape::Cylinder {
            frame,
            radius,
            height,
        },
        (None, tool) => tool,
    }
}

/// A circle around the origin with as many corners as it has strips.
pub(crate) fn polygon(radius: f64) -> Result<Region, GeomError> {
    let corner = |step: u32| DVec2::from_angle(TAU * f64::from(step) / f64::from(STRIPS)) * radius;
    Region::new((0..STRIPS).map(corner).collect(), Vec::new())
}

/// A round shape as a prism of flat strips; the others as they are.
fn flat(shape: Shape, flaws: &mut Flaws) -> Shape {
    let Shape::Cylinder {
        frame,
        radius,
        height,
    } = shape
    else {
        return shape;
    };
    match polygon(radius) {
        Ok(region) => {
            flaws.strips = true;
            Shape::Prism {
                frame,
                region,
                height,
            }
        }
        Err(_) => shape,
    }
}

/// The faces of a shape, seen from the parent of its frame.
fn brep_of(shape: &Shape) -> Option<Brep> {
    let (frame, region, height) = match flat(shape.clone(), &mut Flaws::default()) {
        Shape::Block { frame, size } => (frame, Region::rectangle(size.x, size.y).ok()?, size.z),
        Shape::Prism {
            frame,
            region,
            height,
        } => (frame, region, height),
        Shape::Body { frame, brep } => {
            let parent = frame.relative(&Frame::WORLD).ok()?;
            return brep.seen_from(&parent).ok();
        }
        Shape::Cylinder { .. } => return None,
    };
    Faces::prism(&frame, &region, frame.z() * height).brep()
}

/// A body of flat faces from what the kernel left, if it encloses as much as the kernel says. For a
/// union that is what is missing in a block of the volume `whole`: the faces for which `keep` is
/// false stay out, and the rest is turned the right way round.
fn body(done: &Carved, whole: Option<f64>, keep: impl Fn(&[DVec3; 3]) -> bool) -> Option<Shape> {
    let volume = whole.map_or(done.volume, |whole| whole - done.volume);
    let slack = ALIKE * volume + MEASURED * whole.unwrap_or(0.0);
    closed(faces_of_mesh(&done.mesh, keep)?, volume, slack)
}

/// A body with round faces as one of flat strips. The kernel's strips lie off the round face by up to a
/// thousandth of the size of the body.
fn in_strips(brep: &Brep, carve: &Carve<'_>) -> Option<Shape> {
    const OFF: f64 = 1e-3;
    let done = carve(&whole(brep)?, &[]).ok()?;
    let size = brep.bounds()?.size().length();
    let flat = faces_of_mesh(&done.mesh, |_| true)?;
    let slack = OFF * size * surface(&flat);
    closed(flat, done.volume, slack)
}

/// A body as a shape in the frame that it is given in.
pub(crate) fn whole(brep: &Brep) -> Option<Shape> {
    let brep = SharedBrep::new(brep.clone()).ok()?;
    let frame = Frame::WORLD;
    Some(Shape::Body { frame, brep })
}

/// The body, if it closes and is as large as this but for the slack.
fn closed(brep: Brep, volume: f64, slack: f64) -> Option<Shape> {
    let sound = brep.is_closed() && (enclosed(&brep) - volume).abs() <= slack;
    whole(&brep).filter(|_| sound)
}

/// The triangles for which `keep` is true, put together to flat faces.
fn faces_of_mesh(mesh: &Mesh, keep: impl Fn(&[DVec3; 3]) -> bool) -> Option<Brep> {
    let at = |corner: &u32| {
        let place = usize::try_from(*corner).ok()?;
        mesh.positions.get(place).copied()
    };
    let mut faces = Faces {
        points: mesh.positions.clone(),
        rings: Vec::with_capacity(mesh.triangles.len()),
    };
    for [a, b, c] in &mesh.triangles {
        if keep(&[at(a)?, at(b)?, at(c)?]) {
            faces.rings.push(vec![vec![*a, *b, *c]]);
        }
    }
    faces.brep()
}

/// A block with room around the shapes, and the place of its lowest corner and its highest one.
fn around(shapes: &[Shape]) -> Option<(Shape, Aabb)> {
    let inner = Aabb::around(shapes.iter().flat_map(corners))?;
    let outer = Aabb {
        min: inner.min - MARGIN,
        max: inner.max + MARGIN,
    };
    let frame = Frame::WORLD.moved(outer.min).ok()?;
    Some((Shape::block(frame, outer.size()).ok()?, outer))
}

fn faces_of(shape: &Shape) -> usize {
    match shape {
        Shape::Block { .. } => 6,
        Shape::Cylinder { .. } => 3,
        Shape::Prism { region, .. } => {
            let holes = region.holes().iter().map(Vec::len).sum::<usize>();
            region.outer().len() + holes + 2
        }
        Shape::Body { brep, .. } => brep.faces.len(),
    }
}

/// How many of these the kernel gets in one call. Its time grows faster than their number, and a call
/// that has begun cannot be broken off.
fn portion<'a>(shapes: impl Iterator<Item = Option<&'a Shape>>) -> usize {
    let mut faces = 0_usize;
    let few = shapes.take(CUTS_AT_ONCE).take_while(|shape| {
        faces = faces.saturating_add(shape.map_or(1, faces_of));
        faces <= FACES_AT_ONCE
    });
    few.count().max(1)
}

/// What the cuts leave of a shape. With `drop`, a cut that fails is left out.
fn carved(
    blank: Shape,
    mut cuts: Vec<Cut>,
    drop: bool,
    carve: &Carve<'_>,
    flaws: &mut Flaws,
) -> Option<Shape> {
    if cuts.is_empty() {
        return Some(blank);
    }
    let mut blank = flat(blank, flaws);
    let mut is_cut = false;
    while !cuts.is_empty() {
        if faces_of(&blank) > MOST_FACES {
            if !drop {
                return None;
            }
            flaws.lacking = true;
            break;
        }
        let later = cuts.split_off(portion(cuts.iter().map(|cut| match cut {
            Cut::Remove(shape) => Some(shape),
            _ => None,
        })));
        match carved_at_once(&blank, cuts, drop, carve, flaws) {
            Some(shape) => (blank, is_cut) = (shape, true),
            None if drop => flaws.lacking = true,
            None => return None,
        }
        cuts = later;
    }
    is_cut.then_some(blank)
}

fn carved_at_once(
    blank: &Shape,
    mut cuts: Vec<Cut>,
    drop: bool,
    carve: &Carve<'_>,
    flaws: &mut Flaws,
) -> Option<Shape> {
    for _ in 0..MOST_FAILURES {
        match carve(blank, &cuts) {
            Ok(done) => return body(&done, None, |_| true),
            Err(Some(index)) if drop && index < cuts.len() => {
                cuts.remove(index);
                flaws.lacking = true;
            }
            Err(_) => return None,
        }
        if cuts.is_empty() {
            return None;
        }
    }
    None
}

/// One body of shapes that touch or overlap. The kernel only takes away: what is missing in a block
/// after that is the union.
fn joined(shapes: Vec<Shape>, carve: &Carve<'_>, flaws: &mut Flaws) -> Option<Shape> {
    let (block, outer) = around(&shapes)?;
    let whole = block.volume();
    let shapes = shapes.into_iter().map(|shape| flat(shape, flaws));
    let tools: Vec<Cut> = shapes.map(Cut::Remove).collect();
    let done = carve(&block, &tools).ok()?;
    let on_the_block = |corners: &[DVec3; 3]| {
        let at = |side: DVec3| {
            let off = corners.map(|corner| (corner - side).abs());
            let [a, b, c] = off;
            a.max(b).max(c).min_element() < 1e-6
        };
        at(outer.min) || at(outer.max)
    };
    body(&done, Some(whole), |face| !on_the_block(face))
}

impl Solid {
    pub fn union(mut parts: Vec<Self>) -> Self {
        if parts.len() == 1 {
            parts.remove(0)
        } else {
            Self::Union(parts)
        }
    }

    pub fn corners(&self) -> Vec<DVec3> {
        match self {
            Self::Shape(shape) | Self::Round { flat: shape, .. } => corners(shape),
            Self::Exact(brep) => match brep.bounds() {
                Some(around) => box_corners(&Frame::WORLD, around.min, around.max),
                None => Vec::new(),
            },
            Self::Less(of, _) | Self::Common(of, _) => of.corners(),
            Self::Union(parts) => parts.iter().flat_map(Self::corners).collect(),
        }
    }

    /// The same solid given in `frame`.
    pub fn seen_from(&self, frame: &Frame) -> Result<Self, GeomError> {
        Ok(match self {
            Self::Shape(shape) => {
                Self::Shape(framed(shape.clone(), frame.relative(shape.frame())?))
            }
            Self::Round { flat, exact, axes } => Self::Round {
                flat: framed(flat.clone(), frame.relative(flat.frame())?),
                exact: Arc::new(exact.seen_from(frame)?),
                axes: frame.relative(axes)?,
            },
            Self::Exact(brep) => Self::Exact(Arc::new(brep.seen_from(frame)?)),
            Self::Less(of, cuts) => {
                let cuts = cuts.iter().map(|cut| cut.seen_from(frame));
                Self::Less(
                    Box::new(of.seen_from(frame)?),
                    cuts.collect::<Result<_, _>>()?,
                )
            }
            Self::Union(parts) => {
                let parts = parts.iter().map(|part| part.seen_from(frame));
                Self::Union(parts.collect::<Result<_, _>>()?)
            }
            Self::Common(of, parts) => {
                let parts = parts.iter().map(|part| part.seen_from(frame));
                Self::Common(
                    Box::new(of.seen_from(frame)?),
                    parts.collect::<Result<_, _>>()?,
                )
            }
        })
    }

    /// The same solid after a change of its axes.
    pub fn changed(&self, change: &Change<'_>, flaws: &mut Flaws) -> Option<Self> {
        let mut all = |parts: &[Self]| {
            let parts = parts.iter().map(|part| part.changed(change, flaws));
            parts.collect::<Option<Vec<_>>>()
        };
        Some(match self {
            Self::Shape(shape) => Self::Shape(change.shape(shape, flaws)?),
            Self::Round { flat, exact, axes } => {
                let flat = change.shape(flat, flaws)?;
                let (x, y) = (change.vector(axes.x()), change.vector(axes.y()));
                let axes = Frame::new(change.point(axes.origin()), x, y);
                if let (Some(exact), Ok(axes)) = (change.brep(exact), axes) {
                    let exact = Arc::new(exact);
                    Self::Round { flat, exact, axes }
                } else {
                    flaws.strips = true;
                    Self::Shape(flat)
                }
            }
            Self::Exact(brep) => Self::Exact(Arc::new(change.brep(brep)?)),
            Self::Union(parts) => Self::Union(all(parts)?),
            Self::Common(of, parts) => {
                let parts = all(parts)?;
                Self::Common(Box::new(of.changed(change, flaws)?), parts)
            }
            Self::Less(of, cuts) => {
                let cuts = cuts.iter().map(|cut| {
                    Some(match cut {
                        Taken::Beyond(plane) => Taken::Beyond(change.plane(plane)?),
                        Taken::Solid(solid) => Taken::Solid(solid.changed(change, flaws)?),
                    })
                });
                let cuts = cuts.collect::<Option<_>>()?;
                Self::Less(Box::new(of.changed(change, flaws)?), cuts)
            }
        })
    }

    /// The solids that this one is joined from, side by side and before anything is taken from them:
    /// what there is to see if the kernel cannot join them.
    pub fn side_by_side(&self) -> Option<Brep> {
        let mut pieces = Vec::new();
        self.pieces(&mut pieces);
        let mut all = Brep::default();
        for piece in pieces {
            let next = |count: usize| u32::try_from(count).ok();
            let (vertices, edges) = (next(all.vertices.len())?, next(all.edges.len())?);
            let faces = next(all.faces.len())?;
            all.tolerance = all.tolerance.max(piece.tolerance);
            all.vertices.extend(piece.vertices);
            all.edges.extend(piece.edges.into_iter().map(|mut edge| {
                edge.vertices = edge.vertices.map(|vertex| vertex.saturating_add(vertices));
                edge
            }));
            all.faces.extend(piece.faces.into_iter().map(|mut face| {
                for ring in &mut face.loops {
                    match ring {
                        Loop::Edges(uses) => {
                            for used in uses {
                                used.edge = used.edge.saturating_add(edges);
                            }
                        }
                        Loop::Vertex(vertex) => *vertex = vertex.saturating_add(vertices),
                    }
                }
                face
            }));
            all.pieces.extend(piece.pieces.into_iter().map(|mut piece| {
                for face in piece.shells.iter_mut().flatten() {
                    *face = face.saturating_add(faces);
                }
                piece
            }));
        }
        all.check().ok()?;
        (!all.faces.is_empty()).then_some(all)
    }

    fn pieces(&self, found: &mut Vec<Brep>) {
        match self {
            Self::Shape(shape) | Self::Round { flat: shape, .. } => found.extend(brep_of(shape)),
            Self::Exact(brep) => found.push(brep.as_ref().clone()),
            Self::Less(of, _) | Self::Common(of, _) => of.pieces(found),
            Self::Union(parts) => {
                for part in parts {
                    part.pieces(found);
                }
            }
        }
    }

    /// Lets the kernel put the solid together. `None` if it cannot. At the top a cut that fails is
    /// left out; a tool that lacks a cut would take too much away, so it fails as a whole.
    pub fn build(&self, top: bool, carve: &Carve<'_>, flaws: &mut Flaws) -> Option<Shape> {
        match self {
            Self::Shape(shape) => Some(shape.clone()),
            Self::Round { flat, .. } => {
                flaws.strips = true;
                Some(flat.clone())
            }
            Self::Exact(brep) => {
                flaws.strips = true;
                in_strips(brep, carve)
            }
            Self::Less(of, cuts) => {
                let blank = of.build(top, carve, flaws)?;
                let material = corners(&blank);
                let mut tools = Vec::with_capacity(cuts.len());
                for cut in cuts {
                    match cut {
                        Taken::Beyond(plane) => tools.push(Cut::Trim(*plane)),
                        Taken::Solid(solid) => match solid.build(false, carve, flaws) {
                            Some(tool) => {
                                let tool = overshooting(tool, &material);
                                tools.push(Cut::Remove(flat(tool, flaws)));
                            }
                            None if top => flaws.lacking = true,
                            None => return None,
                        },
                    }
                }
                carved(blank, tools, top, carve, flaws)
            }
            Self::Union(parts) => {
                let mut shapes = Vec::with_capacity(parts.len());
                for part in parts {
                    match part.build(top, carve, flaws) {
                        Some(shape) => shapes.push(shape),
                        None if top => flaws.lacking = true,
                        None => return None,
                    }
                }
                let mut all = shapes.drain(..1).next()?;
                while !shapes.is_empty() {
                    let later = shapes.split_off(portion(shapes.iter().map(Some)));
                    shapes.push(all);
                    if shapes.iter().any(|shape| faces_of(shape) > MOST_FACES) {
                        return None;
                    }
                    all = joined(shapes, carve, flaws)?;
                    shapes = later;
                }
                Some(all)
            }
            Self::Common(first, parts) => {
                let first = first.build(top, carve, flaws)?;
                let mut tools = Vec::with_capacity(parts.len());
                for part in parts {
                    let part = flat(part.build(false, carve, flaws)?, flaws);
                    // What lies outside the part goes.
                    let (block, _) = around(&[first.clone(), part.clone()])?;
                    let done = carve(&block, &[Cut::Remove(part)]).ok()?;
                    tools.push(Cut::Remove(body(&done, None, |_| true)?));
                }
                carved(first, tools, false, carve, flaws)
            }
        }
    }
}

impl Taken {
    pub fn seen_from(&self, frame: &Frame) -> Result<Self, GeomError> {
        Ok(match self {
            Self::Beyond(plane) => Self::Beyond(plane_seen_from(plane, frame)?),
            Self::Solid(solid) => Self::Solid(solid.seen_from(frame)?),
        })
    }
}

pub(crate) fn plane_seen_from(plane: &Plane, frame: &Frame) -> Result<Plane, GeomError> {
    Plane::new(
        frame.point_to_local(plane.origin()),
        frame.vector_to_local(plane.normal()),
    )
}
