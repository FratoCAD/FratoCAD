//! What becomes of a body of the file: a timber with its cuts and round holes, a sheet, or a shape
//! of its own.

use std::f64::consts::PI;
use std::sync::Arc;

use frato_geom::{
    Aabb, Brep, Convex, DVec2, DVec3, Frame, GeomError, Plane, Region, Shape, SharedBrep,
};

use crate::geometry::COARSE;
use crate::geometry::{R, Skip};
use crate::holes::Round;
use crate::model::{Drill, Section};
use crate::recognise::{
    Blank, Found, Lean, MOST_CUTS, MOST_DRILLS, body, from_blank, recognise, trimmed,
};
use crate::shape::{Faces, GAP, enclosed, surface};
use crate::solid::{Carve, Flaws, Solid, Taken, corners, plane_seen_from, span, whole};

/// Bodies whose corners have numbers greater than this (mm) are worked on near the origin.
const FAR: f64 = 1e6;
/// A tool that takes away less than this (mm) misses.
const LEAST_DEPTH: f64 = 1e-4;
/// The start of a hole this close to the wood's face (mm) lies in it.
const FLUSH: f64 = 0.01;

/// The blank that FratoCAD stored with a part, and the program that made its shape if it was
/// another one.
pub(crate) struct Stored<'a> {
    pub blank: Blank,
    pub source: &'a str,
    /// Which of its holes are round.
    pub bores: Round<'a>,
}

/// An element whose body is read, before the kernel does its share.
pub(crate) struct Work {
    /// Where the coordinates of everything here lie in the world.
    at: Frame,
    lean: Lean,
    /// The body before anything is taken from it, if that needs no kernel.
    uncut: Option<Found>,
    /// Its blank is the one that FratoCAD stored.
    stored: bool,
    /// Straight cuts and round holes. They are joints later on.
    cuts: Vec<Plane>,
    drills: Vec<Drill>,
    /// What only the kernel can work out.
    rest: Option<Solid>,
    /// How the material lies.
    axes: Option<Frame>,
    lacking: bool,
    /// The body before anything is taken from it, with its round faces.
    exact: Option<Arc<Brep>>,
    /// Whether the kernel has yet to say that `uncut` is a solid and how large it is.
    is_new: bool,
    /// How large it is before anything is taken from it, in mm3.
    volume: Option<f64>,
    /// Something round of it was read as flat strips.
    pub strips: bool,
}

/// The shape of an element as it goes to the caller; cuts, holes and shape are given in its frame.
pub(crate) struct Shaped {
    pub blank: Blank,
    pub shape: Option<Brep>,
    pub cuts: Vec<Plane>,
    pub drills: Vec<Drill>,
    pub notches: Vec<Vec<Plane>>,
    /// In mm3, if it can be told without the kernel.
    pub volume: Option<f64>,
    pub lacking: bool,
    pub strips: bool,
}

/// The box around the material before it is cut.
struct Material {
    frame: Frame,
    low: DVec3,
    high: DVec3,
}

impl Material {
    fn of(solid: &Solid) -> Self {
        let frame = match solid {
            Solid::Shape(shape) | Solid::Round { flat: shape, .. } => *shape.frame(),
            _ => Frame::WORLD,
        };
        let (low, high) = Self::reach(&frame, &solid.corners());
        Self { frame, low, high }
    }

    fn reach(frame: &Frame, corners: &[DVec3]) -> (DVec3, DVec3) {
        let seen: Vec<DVec3> = corners.iter().map(|c| frame.point_to_local(*c)).collect();
        let along = |axis: DVec3| span(seen.iter().map(|corner| corner.dot(axis)));
        let ((a, x), (b, y), (c, z)) = (along(DVec3::X), along(DVec3::Y), along(DVec3::Z));
        (DVec3::new(a, b, c), DVec3::new(x, y, z))
    }

    /// Whether a tool with these corners takes nothing away.
    fn is_missed_by(&self, corners: &[DVec3]) -> bool {
        let (low, high) = Self::reach(&self.frame, corners);
        let shared = self.high.min(high) - self.low.max(low);
        shared.min_element() <= LEAST_DEPTH
    }

    fn is_beyond(&self, plane: &Plane) -> bool {
        let corners = crate::solid::box_corners(&self.frame, self.low, self.high);
        let mut ahead = corners.iter().map(|c| plane.signed_distance(*c));
        ahead.all(|ahead| ahead <= LEAST_DEPTH)
    }

    /// The outward sides, each with its place along that direction.
    fn sides(&self) -> [(DVec3, f64); 6] {
        [
            (DVec3::NEG_X, -self.low.x),
            (DVec3::X, self.high.x),
            (DVec3::NEG_Y, -self.low.y),
            (DVec3::Y, self.high.y),
            (DVec3::NEG_Z, -self.low.z),
            (DVec3::Z, self.high.z),
        ]
    }

    /// A round tool as a drilling. A drilling starts at a face, so one end of the tool must lie
    /// outside the material with its whole width; and its middle must run through the material.
    fn drill(&self, frame: &Frame, radius: f64, height: f64) -> Option<Drill> {
        let start = self.frame.point_to_local(frame.origin());
        let along = self.frame.vector_to_local(frame.z());
        let end = start + along * height;
        let is_outside = |centre: DVec3, way: DVec3| {
            self.sides().iter().any(|(out, at)| {
                let turn = way.dot(*out);
                let width = radius * (1.0 - turn * turn).max(0.0).sqrt();
                turn > 0.0 && centre.dot(*out) - at >= width - FLUSH
            })
        };
        if stretch_inside(start, along, height, &self.sides()) <= LEAST_DEPTH {
            return None;
        }
        let (origin, direction, depth) = match (is_outside(start, -along), is_outside(end, along)) {
            (true, true) => (start, along, None),
            (true, false) => (start, along, Some(height)),
            (false, true) => (end, -along, Some(height)),
            (false, false) => return None,
        };
        Some(Drill {
            origin: self.frame.point_to_world(origin),
            direction: self.frame.vector_to_world(direction),
            diameter: 2.0 * radius,
            depth,
        })
    }
}

/// How much of a line lies inside of all these sides, each given by the way it looks and its place along
/// that direction. The line starts at a point and is so long.
fn stretch_inside(start: DVec3, along: DVec3, length: f64, sides: &[(DVec3, f64)]) -> f64 {
    let (mut from, mut to) = (0.0_f64, length);
    for (out, at) in sides {
        let (ahead, turn) = (start.dot(*out) - at, along.dot(*out));
        if turn.abs() < 1e-12 {
            if ahead > 0.0 {
                return 0.0;
            }
        } else if turn > 0.0 {
            to = to.min(-ahead / turn);
        } else {
            from = from.max(-ahead / turn);
        }
    }
    (to - from).max(0.0)
}

/// What a shape encloses, if it does.
fn volume_of(shape: &Shape) -> Option<f64> {
    match shape {
        Shape::Body { brep, .. } => brep.is_closed().then(|| enclosed(brep)),
        other => Some(other.volume()),
    }
}

/// What lies behind all planes, in mm3. `None` if that cannot be worked out.
fn behind_all(mut body: Convex, planes: &[Plane]) -> Option<f64> {
    for plane in planes {
        let mut heights = body.corners().iter().map(|c| plane.signed_distance(*c));
        if heights.all(|height| height >= -LEAST_DEPTH) {
            return Some(0.0);
        }
        body = body.behind(plane)?;
    }
    Some(body.volume())
}

/// What planes leave of a sheet that is drawn along X. Its outline is made of the triangles between one
/// corner and each edge; those that run the other way round lie outside of it and are taken off.
fn left_of_sheet(region: &Region, length: f64, cuts: &[Plane]) -> Option<f64> {
    /// So many triangles times cuts are worked out, a hundredth of a second or so.
    const MOST: usize = 2_000;
    let rings = || std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice));
    if rings().map(<[DVec2]>::len).sum::<usize>() * cuts.len() > MOST {
        return None;
    }
    let tip = *region.outer().first()?;
    let mut volume = 0.0;
    for ring in rings() {
        for (from, to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let twice = (*from - tip).perp_dot(*to - tip);
            let (a, b) = if twice > 0.0 {
                (*from, *to)
            } else {
                (*to, *from)
            };
            let (low, high) = (tip.min(a).min(b), tip.max(a).max(b));
            let point = |x: f64, p: DVec2| DVec3::new(x, p.x, p.y);
            // A triangle without an area has nothing to give.
            let Some(block) = Convex::block(point(0.0, low), point(length, high)) else {
                continue;
            };
            if twice.abs() < LEAST_DEPTH * (high - low).max_element() {
                continue;
            }
            let side = |(p, q): (DVec2, DVec2)| {
                let along = q - p;
                Plane::new(point(0.0, p), point(0.0, DVec2::new(along.y, -along.x))).ok()
            };
            let sides = [(tip, a), (a, b), (b, tip)].into_iter().map(side);
            let mut planes = sides.collect::<Option<Vec<_>>>()?;
            planes.extend(cuts);
            volume += behind_all(block, &planes)? * twice.signum();
        }
    }
    Some(volume)
}

/// What straight cuts and round holes leave of a blank of this volume. The holes are measured along
/// their middle. `None` where cuts go through a round timber or a sheet with very many corners.
fn left_of(blank: &Blank, whole: f64, cuts: &[Plane], drills: &[Drill]) -> Option<f64> {
    let (low, high) = blank.extent();
    let material = Material {
        frame: blank.frame,
        low,
        high,
    };
    let (mut sides, mut volume) = (material.sides().to_vec(), whole);
    if !cuts.is_empty() {
        let cuts = cuts.iter().map(|cut| plane_seen_from(cut, &blank.frame));
        let cuts: Vec<Plane> = cuts.collect::<Result<_, _>>().ok()?;
        sides.extend(
            cuts.iter()
                .map(|c| (c.normal(), c.normal().dot(c.origin()))),
        );
        volume = match &blank.section {
            Section::Rect { .. } => behind_all(Convex::block(low, high)?, &cuts)?,
            Section::Outline(region) => left_of_sheet(region, blank.length, &cuts)?,
            Section::Round { .. } => return None,
        };
    }
    for drill in drills {
        let start = blank.frame.point_to_local(drill.origin);
        let along = blank.frame.vector_to_local(drill.direction);
        let length = drill.depth.unwrap_or(f64::MAX);
        let area = PI / 4.0 * drill.diameter * drill.diameter;
        volume -= area * stretch_inside(start, along, length, &sides);
    }
    Some(volume)
}

/// The blank of an extruded rectangle or circle has X along the extrusion, Y along the X axis of the
/// profile and Z along its Y axis.
fn axes_of(shape: &Shape) -> Option<Frame> {
    match shape {
        Shape::Body { .. } => None,
        other => {
            let frame = other.frame();
            Frame::new(frame.origin(), frame.z(), frame.x()).ok()
        }
    }
}

/// The element that a shape is before anything is taken from it, and whether its blank is the
/// stored one. `axes` tell how it lies, if that is known.
fn uncut(
    shape: &Shape,
    lean: Lean,
    stored: Option<&Stored<'_>>,
    axes: Option<Frame>,
) -> Option<(Found, bool)> {
    if let Some(stored) = stored {
        let blank = &stored.blank;
        let whole = |shape: Option<Brep>| Found {
            blank: blank.clone(),
            cuts: Vec::new(),
            notches: Vec::new(),
            drills: Vec::new(),
            shape,
        };
        match shape {
            Shape::Body { brep, .. } if !stored.source.is_empty() => {
                return Some((whole(Some(brep.seen_from(&blank.frame).ok()?)), true));
            }
            Shape::Body { brep, .. } if !brep.is_closed() => return Some((whole(None), true)),
            Shape::Body { brep, .. } => {
                if let Some(found) = from_blank(brep, blank, &stored.bores) {
                    return Some((found, true));
                }
            }
            other => {
                // Another program may have changed the body and kept the properties.
                let (low, high) = Material::reach(&blank.frame, &corners(other));
                let (from, to) = blank.extent();
                let off = (low - from).abs().max((high - to).abs());
                if off.max_element() <= FLUSH {
                    return Some((whole(None), true));
                }
            }
        }
    }
    let blank = |frame: Frame, section: Section, length: f64| Found {
        blank: Blank {
            frame,
            section,
            length,
        },
        cuts: Vec::new(),
        notches: Vec::new(),
        drills: Vec::new(),
        shape: None,
    };
    let drawn = |frame: &Frame, region: &Region, height: f64| {
        let brep = Faces::prism(frame, region, frame.z() * height).brep()?;
        recognise(&brep, lean, axes.as_ref())
    };
    let found = match shape {
        // The longest side of a sheet comes first, whichever way it was drawn.
        Shape::Block { size, frame } if lean == Lean::Flat => {
            drawn(frame, &Region::rectangle(size.x, size.y).ok()?, size.z)?
        }
        Shape::Block { size, .. } => {
            let (width, height) = (size.x, size.y);
            blank(axes?, Section::Rect { width, height }, size.z)
        }
        Shape::Cylinder { radius, height, .. } => {
            let axes = axes?;
            let corner = axes.moved(-(axes.y() + axes.z()) * *radius).ok()?;
            let diameter = 2.0 * radius;
            blank(corner, Section::Round { diameter }, *height)
        }
        Shape::Prism {
            frame,
            region,
            height,
        } => drawn(frame, region, *height)?,
        Shape::Body { brep, .. } => recognise(brep, lean, axes.as_ref())?,
    };
    Some((found, false))
}

/// The box around the body, the body with its round faces and its volume, if the kernel makes a solid of
/// it that is as large as the one with flat strips, but for the strips.
fn with_round_faces(
    exact: &Brep,
    blank: &Blank,
    flat: &Brep,
    check: &Carve<'_>,
) -> Option<(Blank, Brep, f64)> {
    let seen = exact.seen_from(&blank.frame).ok()?;
    let around = seen.bounds()?;
    let (low, high) = blank.extent();
    let (low, high) = (low.min(around.min), high.max(around.max));
    let frame = blank.frame.moved(blank.frame.vector_to_world(low)).ok()?;
    let seen = exact.seen_from(&frame).ok()?;
    let brep = SharedBrep::new(seen.clone()).ok()?;
    let frame_here = Frame::WORLD;
    let solid = check(
        &Shape::Body {
            frame: frame_here,
            brep,
        },
        &[],
    )
    .ok()?;
    let slack = 2.0 * COARSE * surface(flat);
    ((solid.volume - enclosed(flat)).abs() <= slack)
        .then(|| (Blank::block(frame, high - low), seen, solid.volume))
}

impl Work {
    /// `openings` are taken from the solid as well; both are given in the coordinates of `at`.
    pub fn new(
        at: Frame,
        solid: Solid,
        openings: Vec<Taken>,
        lean: Lean,
        stored: Option<&Stored<'_>>,
    ) -> R<Self> {
        let bad = |_: GeomError| Skip::BadValue;
        let (mut base, mut tools, mut at) = (solid, openings, at);
        let first = base.corners().first().copied().unwrap_or(DVec3::ZERO);
        if first.abs().max_element() > FAR && stored.is_none() {
            let near = Frame::WORLD.moved(first).map_err(bad)?;
            base = base.seen_from(&near).map_err(bad)?;
            let seen = tools.iter().map(|tool| tool.seen_from(&near));
            tools = seen.collect::<std::result::Result<_, _>>().map_err(bad)?;
            at = at.compose(&near).map_err(bad)?;
        }
        while let Solid::Less(of, cuts) = base {
            tools.extend(cuts);
            base = *of;
        }
        let mut work = Self {
            at,
            lean,
            uncut: None,
            stored: false,
            cuts: Vec::new(),
            drills: Vec::new(),
            rest: None,
            axes: None,
            lacking: false,
            exact: None,
            is_new: false,
            volume: None,
            strips: false,
        };
        let material = Material::of(&base);
        if let Solid::Shape(shape) | Solid::Round { flat: shape, .. } = &base {
            let lies = match &base {
                Solid::Round { axes, .. } => Some(*axes),
                _ => None,
            };
            work.axes = axes_of(shape).or(lies);
            work.volume = volume_of(shape);
            let (found, is_stored) =
                uncut(shape, lean, stored, work.axes).ok_or(Skip::OtherBody)?;
            if let Solid::Round { exact, .. } = &base {
                // An outline of a sheet has straight lines only.
                let is_body = found.shape.is_some() && !is_stored;
                work.exact = is_body.then(|| Arc::clone(exact));
                work.strips = !is_body;
            }
            (work.uncut, work.stored) = (Some(found), is_stored);
            // The stored blank stands for an open mesh, and from a surface nothing can be cut.
            if let Shape::Body { brep, .. } = shape
                && !brep.is_closed()
            {
                let stands_in = work.uncut.as_ref().is_some_and(|f| f.shape.is_none());
                work.lacking = !tools.is_empty() || stands_in;
                return Ok(work);
            }
        }
        if let Solid::Exact(brep) = &base {
            work.uncut = Some(body(brep, None).ok_or(Skip::OtherBody)?);
            work.is_new = brep.is_closed();
            if !work.is_new {
                work.lacking = !tools.is_empty();
                return Ok(work);
            }
        }
        let mut rest = Vec::new();
        for tool in tools {
            match tool {
                Taken::Beyond(plane) if material.is_beyond(&plane) => {}
                Taken::Beyond(plane) => work.cuts.push(plane),
                Taken::Solid(solid) if material.is_missed_by(&solid.corners()) => {}
                Taken::Solid(Solid::Shape(Shape::Cylinder {
                    frame,
                    radius,
                    height,
                })) if work.drills.len() < MOST_DRILLS
                    && let Some(drill) = material.drill(&frame, radius, height) =>
                {
                    work.drills.push(drill);
                }
                Taken::Solid(solid) => rest.push(Taken::Solid(solid)),
            }
        }
        if work.cuts.len() > MOST_CUTS {
            rest.extend(work.cuts.drain(..).map(Taken::Beyond));
        }
        if !rest.is_empty() {
            work.rest = Some(Solid::Less(Box::new(base), rest));
        } else if work.uncut.is_none() {
            work.rest = Some(base);
        }
        Ok(work)
    }

    /// Whether it lacks something unless the kernel does its share.
    pub fn needs_kernel(&self) -> bool {
        self.rest.is_some() || self.is_new
    }

    /// Lets the kernel do its share. If it cannot, the element stays uncut, or its pieces stay as they
    /// are. `check` is the kernel for what can be done without. `None` if there is nothing to see of it.
    pub fn finish(self, carve: &Carve<'_>, check: &Carve<'_>) -> Option<Shaped> {
        let mut flaws = Flaws::default();
        let (mut found, mut stored) = (self.uncut, self.stored);
        let mut lacking = self.lacking;
        let mut exact = self.exact;
        let mut volume = self.volume;
        let mut is_new = self.is_new;
        if let Some(rest) = &self.rest {
            let built = rest.build(true, carve, &mut flaws);
            volume = built.as_ref().and_then(volume_of);
            let made = match built {
                Some(Shape::Body { brep, .. }) => recognise(&brep, self.lean, self.axes.as_ref()),
                // Only one of the pieces could be read.
                Some(piece) if found.is_none() => {
                    let axes = axes_of(&piece);
                    uncut(&piece, self.lean, None, axes).map(|(found, _)| found)
                }
                _ => None,
            };
            lacking |= flaws.lacking || made.is_none();
            if made.is_some() {
                (found, stored) = (made, false);
                (exact, is_new) = (None, false);
            } else if found.is_none() {
                let pieces = rest.side_by_side()?;
                found = recognise(&pieces, self.lean, self.axes.as_ref());
            }
        }
        let Found {
            mut blank,
            mut cuts,
            mut notches,
            mut drills,
            mut shape,
        } = found?;
        if let (Some(exact), Some(flat)) = (exact, &mut shape) {
            match with_round_faces(&exact, &blank, flat, check) {
                Some((around, round, exactly)) => {
                    (blank, *flat, volume) = (around, round, Some(exactly));
                }
                None => flaws.strips = true,
            }
        }
        if let Some(round) = shape.as_mut().filter(|_| is_new) {
            // If the kernel cannot make a solid of it, there still are its faces to see.
            match carve(&whole(round)?, &[]) {
                Ok(done) => {
                    volume = Some(done.volume);
                    // Between their edges round faces can reach farther.
                    let (low, high) = blank.extent();
                    let points = done.mesh.positions.iter().copied();
                    let around = Aabb::around(points.chain([low, high]))?;
                    if (low - around.min).max(around.max - high).max_element() > GAP {
                        let by = blank.frame.vector_to_world(around.min);
                        let frame = Frame::WORLD.moved(around.min).ok()?;
                        *round = round.seen_from(&frame).ok()?;
                        blank = Blank::block(blank.frame.moved(by).ok()?, around.size());
                    }
                }
                Err(_) => lacking = true,
            }
        }
        let is_plain =
            shape.is_none() && cuts.is_empty() && notches.is_empty() && drills.is_empty();
        if !self.cuts.is_empty() || !self.drills.is_empty() {
            let left = |volume| left_of(&blank, volume, &self.cuts, &self.drills);
            volume = volume.filter(|_| is_plain).and_then(left);
        }
        drills.extend(self.drills);
        cuts.extend(self.cuts);
        if shape.is_none() && !stored {
            match trimmed(blank.clone(), cuts, self.lean) {
                Some((shorter, left)) => (blank, cuts) = (shorter, left),
                // Nothing is left of it, which nobody draws on purpose.
                None => (cuts, lacking) = (Vec::new(), true),
            }
        }
        let seen = |planes: &[Plane]| -> Option<Vec<Plane>> {
            let planes = planes
                .iter()
                .map(|cut| plane_seen_from(cut, &blank.frame).ok());
            planes.collect()
        };
        let cuts = seen(&cuts)?;
        let notches = notches.drain(..).map(|planes| seen(&planes));
        let mut notches = notches.collect::<Option<Vec<_>>>()?;
        // What was cut off may have taken a notch with it.
        let (low, high) = blank.extent();
        notches.retain(|planes| {
            let mut planes = planes.iter();
            let block = Convex::block(low, high);
            block.is_some_and(|block| planes.try_fold(block, |b, p| b.in_front(p)).is_some())
        });
        let drills = drills.into_iter().map(|drill| Drill {
            origin: blank.frame.point_to_local(drill.origin),
            direction: blank.frame.vector_to_local(drill.direction),
            ..drill
        });
        let drills = drills.collect();
        blank.frame = self.at.compose(&blank.frame).ok()?;
        Some(Shaped {
            blank,
            shape,
            cuts,
            drills,
            notches,
            volume,
            lacking,
            strips: flaws.strips || self.strips,
        })
    }
}
