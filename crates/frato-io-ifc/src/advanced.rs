//! Bodies with faces on surfaces of all kinds and edges on any curve (`IfcAdvancedBrep`), as CAD programs
//! write them that know no strips.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4};
use std::sync::Arc;

use frato_geom::brep::{
    Curve, Edge, EdgeUse, Face, Loop, Piece as Part, SplineCurve, SplineSurface, Surface,
};
use frato_geom::{Brep, DVec3, Frame, Shape};

use crate::curve::{JOIN, Piece};
use crate::geometry::{Ctx, R, Skip, enum_is, items, made_of, num, positive};
use crate::p21::{Entity, Value};
use crate::plain::{Run, plain};
use crate::shape::GAP;
use crate::solid::{Solid, Taken, box_corners, span};

/// Directions that differ by less than this, as the sine of the angle, are the same.
const SAME_WAY: f64 = 1e-6;

/// So many round faces and points of splines a body may have. For more the kernel would need minutes, and
/// each time that the drawing is opened again.
const MOST_ROUND: usize = 5_000;

/// A body while its faces are read, in the coordinates of its item.
struct Reader<'a, 'p> {
    ctx: &'a Ctx<'p>,
    brep: Brep,
    /// By their numbers in the file.
    vertices: BTreeMap<u64, u32>,
    edges: BTreeMap<u64, Vec<EdgeUse>>,
    corners: usize,
}

impl Ctx<'_> {
    /// Whether the faces of a shell lie on surfaces that they name.
    pub fn is_advanced(&self, shell: &Value) -> bool {
        let first = self.ent(shell).ok().and_then(|shell| {
            let face = items(shell.arg(0)).first()?;
            self.ent(face).ok()
        });
        matches!(
            first.map(|face| face.name.as_str()),
            Some("IFCADVANCEDFACE")
        )
    }

    /// The body in these shells, the outside first and then the hollows.
    pub fn advanced(&self, shells: &[&Value], base: &Frame) -> R<Solid> {
        let bad = |_| Skip::BadValue;
        let brep = Brep {
            tolerance: 2.0 * GAP,
            ..Brep::default()
        };
        let mut reader = Reader {
            ctx: self,
            brep,
            vertices: BTreeMap::new(),
            edges: BTreeMap::new(),
            corners: 0,
        };
        // How far a surface has to reach is known when all edges are there.
        let mut surfaces = Vec::new();
        let mut part = Part::default();
        for shell in shells {
            let shell = self.ent(shell)?;
            let is_shell = matches!(
                shell.name.as_str(),
                "IFCCLOSEDSHELL" | "IFCOPENSHELL" | "IFCCONNECTEDFACESET"
            );
            if !is_shell {
                return Err(Skip::BadValue);
            }
            let faces = items(shell.arg(0));
            self.count_faces(faces.len().max(1))?;
            let mut numbers = Vec::with_capacity(faces.len());
            for face in faces {
                let face = self.ent(face)?;
                let loops = items(face.arg(0)).iter().map(|bound| reader.bound(bound));
                let loops = loops.collect::<R<Vec<_>>>()?;
                numbers.push(u32::try_from(surfaces.len()).map_err(|_| Skip::TooMuch)?);
                surfaces.push((self.ent(face.arg(1))?, !enum_is(face.arg(2), "F"), loops));
            }
            part.shells.push(numbers);
        }
        let Reader { mut brep, .. } = reader;
        let around = brep.bounds().ok_or(Skip::NoBody)?;
        let around = box_corners(&Frame::WORLD, around.min, around.max);
        for (surface, same, loops) in surfaces {
            let (surface, agrees) = self.surface(surface, &around)?;
            brep.faces.push(Face {
                surface,
                forward: same == agrees,
                loops,
            });
        }
        brep.pieces.push(part);
        brep.check().map_err(bad)?;
        let world = base.relative(&Frame::WORLD).map_err(bad)?;
        let brep = brep.seen_from(&world).map_err(bad)?;
        if let Some(solid) = self.worked(&brep)? {
            return Ok(solid);
        }
        let round = brep.faces.iter().map(|face| match &face.surface {
            Surface::Plane(_) => 0,
            Surface::Spline(spline) => spline.points.iter().map(Vec::len).sum(),
            _ => 1,
        });
        if round.sum::<usize>() > MOST_ROUND {
            return Err(Skip::TooMuch);
        }
        Ok(Solid::Exact(Arc::new(brep)))
    }

    /// The body as one of flat faces with round holes, or as a rod or a tube, if it is no more than that.
    /// Then the holes can become drillings.
    fn worked(&self, brep: &Brep) -> R<Option<Solid>> {
        let Some((faces, runs)) = plain(brep) else {
            return Ok(None);
        };
        let (pegs, holes): (Vec<Run>, Vec<Run>) = runs.into_iter().partition(|run| run.is_peg);
        let rod = |run: &Run| {
            let along = run.to - run.from;
            let x = along.any_orthogonal_vector();
            let frame = Frame::new(run.from, x, along.cross(x)).map_err(|_| Skip::BadValue)?;
            let rod = Shape::cylinder(frame, run.radius, along.length());
            Ok(Solid::Shape(rod.map_err(|_| Skip::BadValue)?))
        };
        let blank = match pegs.as_slice() {
            [] if !faces.rings.is_empty() => Solid::Shape(made_of(&faces)?),
            [peg] if faces.rings.is_empty() => rod(peg)?,
            _ => return Ok(None),
        };
        if holes.is_empty() {
            return Ok(Some(blank));
        }
        self.count_solids(holes.len())?;
        let holes = holes.iter().map(|hole| Ok(Taken::Solid(rod(hole)?)));
        let holes = holes.collect::<R<Vec<_>>>()?;
        Ok(Some(Solid::Less(Box::new(blank), holes)))
    }

    /// The surface and whether its own normal looks the way the one in the file does. `around` are
    /// points around everything that lies on it.
    fn surface(&self, e: &Entity, around: &[DVec3]) -> R<(Surface, bool)> {
        let radius = |at: usize| positive(self.len(e.arg(at))?);
        Ok(match e.name.as_str() {
            "IFCPLANE" => (Surface::Plane(self.axis3(e.arg(0))?), true),
            "IFCCYLINDRICALSURFACE" => {
                let (frame, radius) = (self.axis3(e.arg(0))?, radius(1)?);
                (Surface::Cylinder { frame, radius }, true)
            }
            "IFCSPHERICALSURFACE" => {
                let (frame, radius) = (self.axis3(e.arg(0))?, radius(1)?);
                (Surface::Sphere { frame, radius }, true)
            }
            "IFCTOROIDALSURFACE" => {
                let torus = Surface::Torus {
                    frame: self.axis3(e.arg(0))?,
                    major: radius(1)?,
                    minor: radius(2)?,
                };
                (torus, true)
            }
            "IFCSURFACEOFLINEAREXTRUSION" => {
                let at = self.axis3_or_none(e.arg(1))?;
                let along = self.direction(e.arg(2))?.and_then(DVec3::try_normalize);
                let along = at.vector_to_world(along.ok_or(Skip::BadValue)?);
                let made = drawn(&self.swept(e.arg(0), &at)?, along, around);
                self.counted(made.ok_or(Skip::OtherBody)?)?
            }
            "IFCSURFACEOFREVOLUTION" => {
                let at = self.axis3_or_none(e.arg(1))?;
                let axis = self.ent_named(e.arg(2), "IFCAXIS1PLACEMENT")?;
                let centre = at.point_to_world(self.point(axis.arg(0))?);
                let way = self.direction(axis.arg(1))?.unwrap_or(DVec3::Z);
                let way = at.vector_to_world(way.try_normalize().ok_or(Skip::BadValue)?);
                let x = way.any_orthonormal_vector();
                let axis = Frame::new(centre, x, way.cross(x)).map_err(|_| Skip::BadValue)?;
                let made = turned(&self.swept(e.arg(0), &at)?, &axis);
                self.counted(made.ok_or(Skip::OtherBody)?)?
            }
            "IFCBSPLINESURFACEWITHKNOTS" | "IFCRATIONALBSPLINESURFACEWITHKNOTS" => {
                (Surface::Spline(self.spline_surface(e)?), true)
            }
            _ => return Err(Skip::OtherBody),
        })
    }

    /// Every face gets a surface of its own. One that is made from a curve counts all its points, as one
    /// that the file gives by them.
    fn counted(&self, made: (Surface, bool)) -> R<(Surface, bool)> {
        if let Surface::Spline(spline) = &made.0 {
            self.count_faces(spline.points.iter().map(Vec::len).sum())?;
        }
        Ok(made)
    }

    fn axis3_or_none(&self, v: &Value) -> R<Frame> {
        match v {
            Value::Null => Ok(Frame::WORLD),
            place => self.axis3(place),
        }
    }

    /// The one curve that leaves a surface behind, from its profile.
    fn swept(&self, profile: &Value, at: &Frame) -> R<Piece> {
        let profile = self.ent(profile)?;
        let is_drawn = matches!(
            profile.name.as_str(),
            "IFCARBITRARYOPENPROFILEDEF" | "IFCARBITRARYCLOSEDPROFILEDEF"
        );
        if !is_drawn {
            return Err(Skip::OtherBody);
        }
        let mut left = self.limits.max_points;
        let mut pieces = self.curve(profile.arg(2), &mut left, 0)?.into_iter();
        let (Some(piece), None) = (pieces.next(), pieces.next()) else {
            return Err(Skip::OtherBody);
        };
        piece.seen_through(at.x(), at.y(), at.origin())
    }

    fn spline_surface(&self, e: &Entity) -> R<SplineSurface> {
        let rows = items(e.arg(2));
        self.count_faces(rows.iter().map(|row| items(row).len()).sum())?;
        let points = rows.iter().map(|row| {
            let row = items(row).iter().map(|p| self.point(p));
            row.collect::<R<Vec<_>>>()
        });
        let points = points.collect::<R<Vec<_>>>()?;
        let columns = points.first().map_or(0, Vec::len);
        let (u, v) = (self.degree(e.arg(0))?, self.degree(e.arg(1))?);
        let knots = [
            self.knots(e.arg(7), e.arg(9), points.len() + u + 1)?,
            self.knots(e.arg(8), e.arg(10), columns + v + 1)?,
        ];
        let weights = items(e.arg(12)).iter().map(|row| {
            let row = items(row).iter().map(|w| positive(num(w)?));
            row.collect::<R<Vec<_>>>()
        });
        let weights = weights.collect::<R<Vec<_>>>()?;
        Ok(SplineSurface {
            degrees: [u, v],
            knots,
            points,
            weights: (!weights.is_empty()).then_some(weights),
        })
    }

    /// The stretch of a curve from one point to another, as the edge of a face names it.
    fn stretch(&self, v: &Value, from: DVec3, to: DVec3, forward: bool) -> R<Vec<Piece>> {
        let (mut v, mut e) = (v, self.ent(v)?);
        if matches!(
            e.name.as_str(),
            "IFCSURFACECURVE" | "IFCSEAMCURVE" | "IFCINTERSECTIONCURVE"
        ) {
            v = e.arg(0);
            e = self.ent(v)?;
        }
        if e.name == "IFCLINE" {
            return Ok(vec![Piece::Straight(vec![from, to])]);
        }
        let mut left = self.limits.max_points;
        let mut pieces = self.curve(v, &mut left, 0)?;
        // Only these are given as a whole.
        let is_whole = matches!(
            e.name.as_str(),
            "IFCCIRCLE"
                | "IFCELLIPSE"
                | "IFCBSPLINECURVEWITHKNOTS"
                | "IFCRATIONALBSPLINECURVEWITHKNOTS"
        );
        if is_whole && let Some(Piece::Round { curve, range, .. }) = pieces.pop() {
            let piece = if let Curve::Spline(spline) = &curve {
                let range = self.places_on(spline, range, [from, to], forward)?;
                Piece::Round {
                    curve,
                    range,
                    forward,
                }
            } else {
                Piece::between(curve, from, to, forward).ok_or(Skip::BadValue)?
            };
            return Ok(vec![piece]);
        }
        if !forward {
            pieces = pieces.into_iter().rev().map(Piece::turned).collect();
        }
        Ok(pieces)
    }

    /// Where these two points lie on a spline, the smaller number first.
    fn places_on(
        &self,
        spline: &SplineCurve,
        [low, high]: [f64; 2],
        [from, to]: [DVec3; 2],
        forward: bool,
    ) -> R<[f64; 2]> {
        /// So many points are looked at for each point that the spline has.
        const LOOKS: usize = 4;
        let curve = Curve::Spline(spline.clone());
        let off = |t: f64, point: DVec3| curve.point(t).map_or(f64::MAX, |p| p.distance(point));
        let steps = spline.points.len().saturating_mul(LOOKS);
        let near = |point: DVec3| -> R<f64> {
            // As much work as comparing this many points.
            self.count_pairs(steps, spline.degree * spline.degree)?;
            let step = (high - low) / steps as f64;
            let all = (0..=steps).map(|place| low + step * place as f64);
            let best = all.min_by(|a, b| off(*a, point).total_cmp(&off(*b, point)));
            let best = best.unwrap_or(low);
            let (mut a, mut b) = (best - step, best + step);
            for _ in 0..60 {
                let third = (b - a) / 3.0;
                if off(a + third, point) < off(b - third, point) {
                    b -= third;
                } else {
                    a += third;
                }
            }
            Ok(((a + b) / 2.0).clamp(low, high))
        };
        let (first, last) = if forward { (from, to) } else { (to, from) };
        let first = if off(low, first) <= JOIN {
            low
        } else {
            near(first)?
        };
        let last = if off(high, last) <= JOIN {
            high
        } else {
            near(last)?
        };
        // No program writes an edge that runs over the place where a closed spline begins.
        if first < last {
            Ok([first, last])
        } else {
            Err(Skip::OtherBody)
        }
    }
}

impl Reader<'_, '_> {
    fn new_vertex(&mut self, at: DVec3) -> u32 {
        self.brep.vertices.push(at);
        self.brep.vertices.len() as u32 - 1
    }

    fn vertex(&mut self, v: &Value) -> R<u32> {
        let Value::Ref(id) = v else {
            return Err(Skip::BadValue);
        };
        if let Some(known) = self.vertices.get(id) {
            return Ok(*known);
        }
        let point = self.ctx.ent_named(v, "IFCVERTEXPOINT")?;
        let vertex = self.new_vertex(self.ctx.point(point.arg(0))?);
        self.vertices.insert(*id, vertex);
        Ok(vertex)
    }

    fn at(&self, vertex: u32) -> R<DVec3> {
        let place = usize::try_from(vertex).map_err(|_| Skip::BadValue)?;
        let point = self.brep.vertices.get(place);
        point.copied().ok_or(Skip::BadValue)
    }

    /// One outline of a face, with the face on its left.
    fn bound(&mut self, v: &Value) -> R<Loop> {
        let bound = self.ctx.ent(v)?;
        let ring = self.ctx.ent(bound.arg(0))?;
        if ring.name == "IFCVERTEXLOOP" {
            return Ok(Loop::Vertex(self.vertex(ring.arg(0))?));
        }
        if ring.name != "IFCEDGELOOP" {
            return Err(Skip::OtherBody);
        }
        let mut uses = Vec::new();
        for used in items(ring.arg(0)) {
            let used = self.ctx.ent_named(used, "IFCORIENTEDEDGE")?;
            let edges = self.edge(used.arg(2))?;
            self.ctx.count_corners(&mut self.corners, edges.len())?;
            if enum_is(used.arg(3), "F") {
                uses.extend(back(&edges));
            } else {
                uses.extend(edges);
            }
        }
        Ok(Loop::Edges(if enum_is(bound.arg(1), "F") {
            back(&uses).collect()
        } else {
            uses
        }))
    }

    /// The edges that an edge of the file becomes, from its start to its end.
    fn edge(&mut self, v: &Value) -> R<Vec<EdgeUse>> {
        let Value::Ref(id) = v else {
            return Err(Skip::BadValue);
        };
        if let Some(known) = self.edges.get(id) {
            return Ok(known.clone());
        }
        let e = self.ctx.ent(v)?;
        let (start, end) = (self.vertex(e.arg(0))?, self.vertex(e.arg(1))?);
        let (from, to) = (self.at(start)?, self.at(end)?);
        let pieces = match e.name.as_str() {
            "IFCEDGE" => vec![Piece::Straight(vec![from, to])],
            "IFCEDGECURVE" => {
                let forward = !enum_is(e.arg(3), "F");
                let pieces = self.ctx.stretch(e.arg(2), from, to, forward)?;
                // Each edge gets a copy of its spline.
                for piece in &pieces {
                    if let Piece::Round {
                        curve: Curve::Spline(spline),
                        ..
                    } = piece
                    {
                        let points = spline.points.len();
                        self.ctx.count_corners(&mut self.corners, points)?;
                    }
                }
                pieces
            }
            _ => return Err(Skip::OtherBody),
        };
        let (mut uses, mut here) = (Vec::new(), start);
        let mut pieces = pieces.into_iter().peekable();
        while let Some(piece) = pieces.next() {
            // The last piece ends in the corner that the file names.
            let is_last = pieces.peek().is_none();
            match piece {
                Piece::Straight(points) => {
                    let mut points = points.into_iter().skip(1).peekable();
                    while let Some(point) = points.next() {
                        let next = if is_last && points.peek().is_none() {
                            end
                        } else {
                            self.new_vertex(point)
                        };
                        let (origin, to) = (self.at(here)?, self.at(next)?);
                        if let Some(direction) = (to - origin).try_normalize() {
                            let line = Curve::Line { origin, direction };
                            let range = [0.0, origin.distance(to)];
                            uses.push(self.add(line, range, [here, next], true)?);
                        }
                        here = next;
                    }
                }
                Piece::Round {
                    curve,
                    range,
                    forward,
                } => {
                    let [low, high] = range;
                    let next = if is_last {
                        end
                    } else {
                        let last = curve.point(if forward { high } else { low });
                        self.new_vertex(last.ok_or(Skip::BadValue)?)
                    };
                    let vertices = if forward { [here, next] } else { [next, here] };
                    uses.push(self.add(curve, range, vertices, forward)?);
                    here = next;
                }
            }
        }
        self.edges.insert(*id, uses.clone());
        Ok(uses)
    }

    fn add(
        &mut self,
        curve: Curve,
        range: [f64; 2],
        vertices: [u32; 2],
        forward: bool,
    ) -> R<EdgeUse> {
        let edge = u32::try_from(self.brep.edges.len()).map_err(|_| Skip::TooMuch)?;
        self.brep.edges.push(Edge {
            curve,
            range,
            vertices,
        });
        Ok(EdgeUse { edge, forward })
    }
}

fn back(uses: &[EdgeUse]) -> impl Iterator<Item = EdgeUse> + '_ {
    uses.iter().rev().map(|used| EdgeUse {
        forward: !used.forward,
        ..*used
    })
}

/// The face that a curve leaves behind when it is drawn along a direction, and whether its normal is the
/// curve's direction crossed with that.
fn drawn(piece: &Piece, along: DVec3, around: &[DVec3]) -> Option<(Surface, bool)> {
    let (curve, range, forward) = match piece {
        Piece::Straight(points) => {
            let [from, to] = points.as_slice() else {
                return None;
            };
            let way = *to - *from;
            let plane = Frame::new(*from, way, way.cross(along).cross(way)).ok()?;
            return Some((Surface::Plane(plane), true));
        }
        Piece::Round {
            curve,
            range,
            forward,
        } => (curve, *range, *forward),
    };
    if let Curve::Circle { frame, radius } = curve
        && frame.z().cross(along).length() < SAME_WAY
    {
        let (frame, radius) = (*frame, *radius);
        let agrees = (frame.z().dot(along) > 0.0) == forward;
        return Some((Surface::Cylinder { frame, radius }, agrees));
    }
    let spline = as_spline(curve, range)?;
    // The surface has to reach from the first point on it to the last one.
    let (low, high) = span(around.iter().map(|p| p.dot(along)));
    let (first, last) = span(spline.points.iter().map(|p| p.dot(along)));
    let ends = [low - last, high - first].map(|by| along * by);
    let points = spline.points.iter();
    let points = points.map(|p| ends.map(|end| *p + end).to_vec());
    let weights = spline.weights.as_ref();
    let surface = SplineSurface {
        degrees: [spline.degree, 1],
        points: points.collect(),
        weights: weights.map(|all| all.iter().map(|w| vec![*w, *w]).collect()),
        knots: [spline.knots, vec![0.0, 0.0, 1.0, 1.0]],
    };
    Some((Surface::Spline(surface), forward))
}

/// The same for a curve that is turned round Z of `axis`: there the normal is the way of the turn crossed
/// with the direction of the curve.
fn turned(piece: &Piece, axis: &Frame) -> Option<(Surface, bool)> {
    let up = |height: f64| axis.moved(axis.z() * height).ok();
    let (curve, range, forward) = match piece {
        Piece::Straight(points) => {
            let [from, to] = points.as_slice() else {
                return None;
            };
            let [a, b] = [from, to].map(|p| axis.point_to_local(*p));
            let (near, far) = (a.truncate(), b.truncate());
            // Both have to lie on one side of the axis in one plane with it.
            let reach = near.length().max(far.length());
            if near.perp_dot(far).abs() > GAP * reach || near.dot(far) < -GAP * GAP {
                return None;
            }
            let (near, far) = (near.length(), far.length());
            let (out, rise) = (far - near, b.z - a.z);
            let length = out.hypot(rise);
            return Some(if out.abs() <= SAME_WAY * length {
                let (frame, radius) = (*axis, near);
                (Surface::Cylinder { frame, radius }, rise > 0.0)
            } else if rise.abs() <= SAME_WAY * length {
                (Surface::Plane(up(a.z)?), out < 0.0)
            } else {
                let (radius, height) = if near > far { (near, a.z) } else { (far, b.z) };
                let cone = Surface::Cone {
                    frame: up(height)?,
                    radius,
                    half_angle: (out / rise).atan(),
                };
                (cone, rise > 0.0)
            });
        }
        Piece::Round {
            curve,
            range,
            forward,
        } => (curve, *range, *forward),
    };
    if let Curve::Circle { frame, radius } = curve {
        let (centre, side) = (axis.point_to_local(frame.origin()), frame.z());
        let is_beside = side.dot(axis.z()).abs() < SAME_WAY
            && side.dot(frame.origin() - axis.origin()).abs() <= GAP;
        let (major, minor) = (centre.truncate().length(), *radius);
        let surface = if !is_beside {
            None
        } else if major <= GAP {
            let (frame, radius) = (up(centre.z)?, minor);
            Some(Surface::Sphere { frame, radius })
        } else {
            let frame = up(centre.z)?;
            (major > minor).then_some(Surface::Torus {
                frame,
                major,
                minor,
            })
        };
        if let Some(surface) = surface {
            let [low, high] = range;
            let middle = curve.point((low + high) / 2.0)?;
            let off = middle - frame.origin();
            let way = side.cross(off) * if forward { 1.0 } else { -1.0 };
            let round = axis.z().cross(middle - axis.origin());
            return Some((surface, round.cross(way).dot(off) > 0.0));
        }
    }
    let spline = as_spline(curve, range)?;
    let weight = |place: usize| {
        let weight = spline.weights.as_ref().and_then(|all| all.get(place));
        weight.copied().unwrap_or(1.0)
    };
    // A circle as a spline: the corners of a square round it and the points between them.
    let row = |step: u32| {
        let less = if step.is_multiple_of(2) {
            1.0
        } else {
            FRAC_1_SQRT_2
        };
        let (sin, cos) = (f64::from(step) * FRAC_PI_4).sin_cos();
        let (sin, cos) = (sin / less, cos / less);
        let points = spline.points.iter().map(|p| {
            let p = axis.point_to_local(*p);
            let (x, y) = (p.x * cos - p.y * sin, p.x * sin + p.y * cos);
            axis.point_to_world(DVec3::new(x, y, p.z))
        });
        let weights = (0..spline.points.len()).map(|place| weight(place) * less);
        (points.collect::<Vec<_>>(), weights.collect::<Vec<_>>())
    };
    let (points, weights) = (0..=8).map(row).unzip();
    let turn = vec![0., 0., 0., 1., 1., 2., 2., 3., 3., 4., 4., 4.];
    let surface = SplineSurface {
        degrees: [2, spline.degree],
        points,
        weights: Some(weights),
        knots: [turn, spline.knots.clone()],
    };
    Some((Surface::Spline(surface), forward))
}

/// A stretch of a circle or an ellipse as a spline that is exactly the same; a spline as it is.
fn as_spline(curve: &Curve, [low, high]: [f64; 2]) -> Option<SplineCurve> {
    let (frame, [wide, tall]) = match curve {
        Curve::Spline(spline) => return Some(spline.clone()),
        Curve::Line { .. } => return None,
        Curve::Circle { frame, radius } => (frame, [*radius; 2]),
        Curve::Ellipse { frame, radii } => (frame, *radii),
    };
    // Up to a quarter turn between two points, with one more point where the tangents meet.
    let parts = ((high - low) / FRAC_PI_2 - 1e-9).ceil().clamp(1.0, 4.0) as u32;
    let half = (high - low) / f64::from(2 * parts);
    let (mut points, mut weights) = (Vec::new(), Vec::new());
    for step in 0..=2 * parts {
        let (sin, cos) = (low + half * f64::from(step)).sin_cos();
        let less = if step.is_multiple_of(2) {
            1.0
        } else {
            half.cos()
        };
        points.push(frame.point_to_world(DVec3::new(wide * cos, tall * sin, 0.0) / less));
        weights.push(less);
    }
    let inner = (1..parts).flat_map(|knot| [f64::from(knot); 2]);
    let knots = [0.0; 3].into_iter().chain(inner);
    Some(SplineCurve {
        degree: 2,
        knots: knots.chain([f64::from(parts); 3]).collect(),
        points,
        weights: Some(weights),
    })
}
