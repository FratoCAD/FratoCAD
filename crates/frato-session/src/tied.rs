//! Places that hang on parts, so that a dimension measures them where they are now. `aid.dimension` and what is put on
//! a plan by hand share them, and so does the file.

use std::collections::{BTreeSet, HashMap};

use frato_geom::{Aabb, Cut, DVec3, Shape, nearest_on};
use frato_timber::{Element, ElementId, Kind, MAX_COORDINATE, Model, Part, Section, fastener};
use serde::{Deserialize, Serialize};

use crate::wall_outline::inside;

/// Most points of a chain.
pub(crate) const MAX_POINTS: usize = 100;
/// Points closer than this along the direction are in the same place.
pub(crate) const SAME_PLACE: f64 = 0.1;
/// A point this close to the box of a part belongs to it.
pub(crate) const ON_PART: f64 = 1.0;

/// A point on a part: how far it is, in the frame of the part, from its lower end or its upper one, whichever is
/// nearer, in each of the three directions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Tie {
    element: u64,
    from_top: [bool; 3],
}

/// A measured point: in the world, or from the ends of a part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Place {
    at: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part: Option<Tie>,
}

/// Where a corner of the box lies that a point is measured from.
fn corner(own: &Aabb, from_top: [bool; 3]) -> DVec3 {
    let [x, y, z] = from_top;
    DVec3::new(
        if x { own.max.x } else { own.min.x },
        if y { own.max.y } else { own.min.y },
        if z { own.max.z } else { own.min.z },
    )
}

/// The end of a box that is nearest to a place, and how far that is from there.
fn from_end(own: &Aabb, place: DVec3) -> ([bool; 3], DVec3) {
    let middle = (own.min + own.max) * 0.5;
    let from_top = place.cmpgt(middle).into();
    (from_top, place - corner(own, from_top))
}

/// Whether a point of a file lies where something can be.
pub(crate) fn is_near(point: &[f64; 3]) -> bool {
    let mut numbers = point.iter();
    numbers.all(|c| c.is_finite() && c.abs() <= 4.0 * MAX_COORDINATE)
}

/// Parts that were turned into their own mirror images, where they are.
pub(crate) struct Mirrored<'a> {
    pub ids: BTreeSet<ElementId>,
    pub before: &'a Model,
    pub after: &'a Model,
    /// A point of the plane and the way square to it.
    pub point: DVec3,
    pub normal: DVec3,
}

impl Mirrored<'_> {
    /// A part before and after, if it is one of these.
    pub fn part(&self, id: ElementId) -> Option<[&Element; 2]> {
        let is_one = self.ids.contains(&id);
        is_one.then_some([self.before.element(id)?, self.after.element(id)?])
    }

    pub fn way(&self, way: DVec3) -> DVec3 {
        way - way.project_onto(self.normal) * 2.0
    }
}

impl Place {
    /// A point of the world that hangs on nothing.
    pub fn free(point: DVec3) -> Self {
        Self {
            at: point.to_array(),
            part: None,
        }
    }

    /// A point on a part, given in the frame of that. None if there is no such part.
    pub fn on(id: ElementId, place: DVec3, model: &Model) -> Option<Self> {
        let own = model.element(id)?.own_bounds()?;
        let (from_top, off) = from_end(&own, place);
        Some(Self {
            at: off.to_array(),
            part: Some(Tie {
                element: id.0,
                from_top,
            }),
        })
    }

    /// In the world. None if its part is gone.
    pub fn now(&self, model: &Model) -> Option<DVec3> {
        let at = DVec3::from(self.at);
        let Some(tie) = &self.part else {
            return Some(at);
        };
        let element = model.element(ElementId(tie.element))?;
        let own = element.own_bounds()?;
        let place = corner(&own, tie.from_top) + at;
        Some(element.frame.point_to_world(place))
    }

    /// Keeps the place on the same corner of a part that is a mirror image now. Its frame has another hand then, so the
    /// near side of it in there is the far one.
    pub fn mirror(&mut self, by: &Mirrored<'_>) {
        let Some(tie) = &mut self.part else {
            return;
        };
        let Some([old, new]) = by.part(ElementId(tie.element)) else {
            return;
        };
        let (Some(was), Some(is)) = (old.own_bounds(), new.own_bounds()) else {
            return;
        };
        let image = |place: DVec3| {
            let way = by.way(old.frame.point_to_world(place) - by.point);
            new.frame.point_to_local(by.point + way)
        };
        let foot = corner(&was, tie.from_top);
        let (from_top, _) = from_end(&is, image(foot));
        self.at = (image(foot + DVec3::from(self.at)) - corner(&is, from_top)).to_array();
        tie.from_top = from_top;
    }

    /// The same place on a part that is equal to its own.
    pub fn hand_over(&mut self, from: u64, to: u64) {
        if let Some(tie) = self.part.as_mut().filter(|tie| tie.element == from) {
            tie.element = to;
        }
    }

    pub fn part(&self) -> Option<ElementId> {
        self.part.as_ref().map(|tie| ElementId(tie.element))
    }

    /// The part, which of its corners the place is measured from, and how far it is from there. None if it is free.
    pub fn off_corner(&self) -> Option<(ElementId, [bool; 3], DVec3)> {
        let tie = self.part.as_ref()?;
        Some((ElementId(tie.element), tie.from_top, self.at.into()))
    }

    pub fn is_gone(&self, model: &Model) -> bool {
        self.part().is_some_and(|id| model.element(id).is_none())
    }

    pub fn is_sound(&self) -> bool {
        is_near(&self.at)
    }

    /// Whether it lies no farther than this from what it is measured from.
    pub fn is_within(&self, most: f64) -> bool {
        self.at.iter().all(|own| own.abs() <= most)
    }
}

/// So far a joint may have made a beam longer than it is modelled.
pub(crate) fn beyond_ends(element: &Element) -> Option<f64> {
    let section = element.section()?;
    Some(2.0 * section.width().max(section.height()))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Hold {
    Corner,
    End,
    SheetCorner,
    Material,
}

/// The parts solved for one command, only as a point comes near them.
pub(crate) struct Measured<'a> {
    model: &'a Model,
    parts: HashMap<ElementId, Option<Part>>,
}

impl<'a> Measured<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self {
            model,
            parts: HashMap::new(),
        }
    }

    pub fn part(&mut self, id: ElementId) -> Option<&Part> {
        // A single call scans the joints. For many different timbers share
        // their index and the solved joint bodies in the bulk pass instead.
        if self.parts.len() == 16 && !self.parts.contains_key(&id) {
            self.parts = self
                .model
                .parts()
                .into_iter()
                .map(|(id, p)| (id, p.ok()))
                .collect();
        }
        self.parts
            .entry(id)
            .or_insert_with(|| self.model.part(id).ok())
            .as_ref()
    }

    pub fn ends(&mut self, id: ElementId, at: DVec3) -> Option<(f64, f64)> {
        let model = self.model;
        ends(model, self.part(id)?, at)
    }

    /// First and last material along each transverse line through this station.
    /// A cut can leave a narrower cheek than the blank or take it away entirely.
    pub fn sides(&mut self, id: ElementId, at: DVec3) -> Option<Aabb> {
        let model = self.model;
        let element = model.element(id)?;
        let mut sides = element.own_bounds()?;
        let part = self.part(id)?;
        if part.cuts.is_empty() && matches!(part.blank, Shape::Block { .. }) {
            return Some(sides);
        }
        let mut probe = probe_on(element, sides, at);
        if element.profile().is_none() {
            probe.x =
                at.x.clamp(-part.extension.0, element.length() + part.extension.1);
        }
        let line = |axis: DVec3| {
            let point = |end: DVec3, extra: f64| {
                element
                    .frame
                    .point_to_world(probe + axis * ((end - probe).dot(axis) + extra))
            };
            (point(sides.min, -2.), point(sides.max, 2.))
        };
        let spans = fastener::crossings(model, &[line(DVec3::Y), line(DVec3::Z)], &[id]);
        let [Some(width), Some(height)] = spans.as_slice() else {
            return None;
        };
        let (width, height) = (width.first()?, height.first()?);
        let start = sides.min - DVec3::splat(2.);
        sides.min.y = start.y + width.from;
        sides.max.y = start.y + width.to;
        sides.min.z = start.z + height.from;
        sides.max.z = start.z + height.to;
        Some(sides)
    }

    /// Timber and steel ends and corners outrank the grid. A sheet corner follows its
    /// sheet too, unless the point was on the grid. Never move a point to make it fit.
    pub fn pick(
        &mut self,
        point: DVec3,
        grid: bool,
        hidden: impl Fn(ElementId) -> bool,
    ) -> (Place, bool) {
        let model = self.model;
        let near = model.elements().filter_map(|(id, element)| {
            if hidden(id) {
                return None;
            }
            let own = element.own_bounds()?;
            let at = element.frame.point_to_local(point);
            // Joints can extend a beam along X, never across its section.
            let outside = (at - at.clamp(own.min, own.max)).abs();
            if outside.y.max(outside.z) > ON_PART
                || outside.x > ON_PART && !matches!(element.kind, Kind::Beam { .. })
            {
                return None;
            }
            let (hold, distance) = self.contact(id, at)?;
            Some((hold, distance, id, at))
        });
        // Ends and corners of timbers and steel share first place. Among
        // them use the nearest actual feature, not the corner of the blank.
        let priority = |hold: Hold| hold.max(Hold::End);
        let best = near.min_by(|a, b| {
            priority(a.0)
                .cmp(&priority(b.0))
                .then(a.1.total_cmp(&b.1))
                .then(a.0.cmp(&b.0))
                .then(a.2.cmp(&b.2))
        });
        let tied = best.and_then(|(hold, _, id, at)| {
            if grid && hold > Hold::End {
                return None;
            }
            Place::on(id, at, model)
        });
        (
            tied.unwrap_or_else(|| Place::free(point)),
            grid && best.is_some(),
        )
    }

    /// A corner has three independent faces. Test the blank with its actual extensions
    /// and all its cuts, including the holes which a fastener looking for wood ignores.
    pub fn hold(&mut self, id: ElementId, at: DVec3) -> Option<Hold> {
        self.contact(id, at).map(|(hold, _)| hold)
    }

    fn contact(&mut self, id: ElementId, at: DVec3) -> Option<(Hold, f64)> {
        let faces = self.faces(id, at)?;
        let model = self.model;
        let part = self.part(id)?;
        let sheet = matches!(part.kind, Kind::Panel { .. });
        if let Some(distance) = faces.corner {
            return Some((
                if sheet {
                    Hold::SheetCorner
                } else {
                    Hold::Corner
                },
                distance,
            ));
        }
        if !sheet && let Some((low, high)) = ends(model, part, at) {
            let distance = (at.x - low).abs().min((at.x - high).abs());
            if distance <= ON_PART {
                return Some((Hold::End, distance));
            }
        }
        let own = model.element(id)?.own_bounds()?;
        Some((Hold::Material, from_end(&own, at).1.length()))
    }

    /// The faces a plan point rests on. A shift in the depth of the view does not
    /// take away an outline. Count a front face alone as a surface, not an outline.
    pub(crate) fn surfaces(&mut self, place: &Place, toward: Option<DVec3>) -> Option<usize> {
        let id = place.part()?;
        let frame = self.model.element(id)?.frame;
        let at = frame.point_to_local(place.now(self.model)?);
        let faces = self.faces(id, at)?;
        if faces.corner.is_some() && faces.planes.is_empty() {
            return Some(1);
        }
        let outlines = faces.planes.iter().filter(|(normal, _)| {
            toward.is_none_or(|way| frame.vector_to_world(*normal).cross(way).length() > 1e-6)
        });
        Some(if faces.planes.is_empty() {
            0
        } else {
            1 + outlines.count()
        })
    }

    fn faces(&mut self, id: ElementId, at: DVec3) -> Option<Faces> {
        let model = self.model;
        let part = self.part(id)?;
        let mut faces = Faces::default();
        if let Shape::Body { brep, .. } = &part.blank {
            faces.corner = brep
                .vertices
                .iter()
                .map(|v| v.distance(at))
                .filter(|d| *d <= ON_PART)
                .min_by(f64::total_cmp);
            if faces.corner.is_none() {
                let (low, high) = ends(model, part, at)?;
                if at.x < low - ON_PART || at.x > high + ON_PART {
                    return None;
                }
            }
        } else if faces.test(&part.blank, at)? > ON_PART {
            return None;
        }
        for cut in &part.cuts {
            match &cut.cut {
                Cut::Trim(plane) => {
                    let d = plane.signed_distance(at);
                    if d > ON_PART {
                        return None;
                    }
                    if d.abs() <= ON_PART {
                        faces.add(plane.normal(), d);
                    }
                }
                Cut::Remove(tool) => {
                    let mut sides = Faces::default();
                    let d = sides.test(tool, at)?;
                    if d < -ON_PART {
                        return None;
                    }
                    if d <= ON_PART {
                        for (normal, d) in sides.planes {
                            faces.add(normal, d);
                        }
                    }
                }
            }
        }
        Some(faces)
    }
}

/// A ray in the plane of a steel face can miss the whole flange or tube.
/// Probe just inside the profile, without moving the measured point.
fn probe_on(element: &Element, bounds: Aabb, at: DVec3) -> DVec3 {
    if element.profile().is_some() {
        // The circular outline on an end face is tested with chords up
        // to 0.01 mm inside the rim. Stay beyond them, even between axes.
        if let Some(Section::Round { diameter }) = element.section() {
            let radius = diameter / 2.;
            let centre = DVec3::new(at.x, radius, radius);
            let radial = at - centre;
            if (radial.length() - radius).abs() <= 0.02 {
                return centre + radial.normalize_or_zero() * (radius - 0.02);
            }
        }
        let inset = ((bounds.max - bounds.min) * 0.25).min(DVec3::splat(0.001));
        at.clamp(bounds.min + inset, bounds.max - inset)
    } else {
        at.clamp(bounds.min, bounds.max)
    }
}

/// First and last wood at this width and height, including sloping cuts and joints.
fn ends(model: &Model, part: &Part, at: DVec3) -> Option<(f64, f64)> {
    let id = part.element;
    let element = model.element(id)?;
    if part.cuts.is_empty() && matches!(part.kind, Kind::Beam { .. }) {
        return Some((-part.extension.0, element.length() + part.extension.1));
    }
    // A rounded corner can be just outside the section. Probe on the edge,
    // but measure from the given point, never from the probe.
    let own = element.own_bounds()?;
    let probe = probe_on(element, own, at);
    let world = |x| {
        element
            .frame
            .point_to_world(DVec3::new(x, probe.y, probe.z))
    };
    let from = at.x.min(0.0) - 2.0;
    let line = (world(from), world(at.x.max(element.length()) + 2.0));
    let spans = fastener::crossings(model, &[line], &[id]);
    let span = spans.first()?.as_ref()?.first()?;
    Some((from + span.from, from + span.to))
}

#[derive(Default)]
struct Faces {
    planes: Vec<(DVec3, f64)>,
    corner: Option<f64>,
}

impl Faces {
    // Solve the three plane equations relative to the given point. A near miss
    // on each face separately can still be more than a millimetre from their corner.
    fn add(&mut self, n: DVec3, d: f64) {
        const PARALLEL: f64 = 1e-5;
        match self.planes.as_slice() {
            [] => self.planes.push((n, d)),
            [(a, _)] if a.cross(n).length() > PARALLEL => self.planes.push((n, d)),
            [(a, u), (b, v)] => {
                let cross = a.cross(*b);
                let det = cross.dot(n);
                if det.abs() > PARALLEL {
                    let distance =
                        (b.cross(n) * *u + n.cross(*a) * *v + cross * d).length() / det.abs();
                    if distance <= ON_PART {
                        self.corner = Some(distance);
                        self.planes.push((n, d));
                    }
                }
            }
            _ => {}
        }
    }

    /// Negative inside, positive outside. Keep the faces that meet at the point.
    fn test(&mut self, shape: &Shape, at: DVec3) -> Option<f64> {
        let frame = shape.frame();
        let p = frame.point_to_local(at);
        let mut side = |d: f64, normal| {
            if d.abs() <= ON_PART {
                self.add(frame.vector_to_world(normal), d);
            }
            d
        };
        let (height, across) = match shape {
            Shape::Block { size, .. } => {
                side(
                    p.x - if p.x > size.x * 0.5 { size.x } else { 0.0 },
                    DVec3::X,
                );
                side(
                    p.y - if p.y > size.y * 0.5 { size.y } else { 0.0 },
                    DVec3::Y,
                );
                (size.z, (-p.x).max(p.x - size.x).max(-p.y).max(p.y - size.y))
            }
            Shape::Cylinder { radius, height, .. } => {
                let r = p.truncate();
                (
                    *height,
                    side(r.length() - radius, r.normalize_or_zero().extend(0.0)),
                )
            }
            Shape::Prism { region, height, .. } => {
                let point = p.truncate();
                let mut distance = f64::INFINITY;
                for ring in
                    std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice))
                {
                    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        let d = point.distance(nearest_on(*a, *b, point));
                        distance = distance.min(d);
                        if d <= ON_PART {
                            let normal = (*b - *a).perp().normalize_or_zero();
                            side((point - *a).dot(normal), normal.extend(0.0));
                        }
                    }
                }
                let within = inside(region.outer(), point)
                    && !region.holes().iter().any(|hole| inside(hole, point));
                (*height, if within { -distance } else { distance })
            }
            Shape::Body { .. } => return None,
        };
        side(
            p.z - if p.z > height * 0.5 { height } else { 0.0 },
            DVec3::Z,
        );
        Some(across.max(-p.z).max(p.z - height))
    }
}
