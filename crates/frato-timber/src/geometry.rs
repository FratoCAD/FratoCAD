//! Geometry in an element's local frame. Nothing here knows about joints.

use frato_geom::{Cut, DVec2, DVec3, Frame, Plane, Region, Shape};

use crate::body::Body;
use crate::element::{Element, Kind, Section};
use crate::joint::{End, Face};
use crate::part::IssueKind;

/// How far a tool reaches beyond a face that is open, in millimetres.
pub const OVERSHOOT: f64 = 10.0;
/// Two lines that miss each other by less than this meet.
pub(crate) const MEET_TOLERANCE: f64 = 1.0;
/// A blank is never grown or shortened by more than this to reach a cut plane.
pub(crate) const MAX_END_GAP: f64 = 1000.0;
/// A cut plane must be at least this far from parallel to the beam axis (cosine of the angle).
pub(crate) const MIN_COS: f64 = 0.1;
/// Unit vectors with at least this cosine between them run the same way (1.4 mm in a metre).
pub(crate) const ALIGNED: f64 = 1.0 - 1e-6;

pub(crate) type Solve<T> = std::result::Result<T, IssueKind>;

/// A beam seen from its own frame, or the timber that a body from another program is cut from.
#[derive(Clone, Copy)]
pub(crate) struct Beam<'a> {
    pub frame: &'a Frame,
    pub section: Section,
    pub length: f64,
}

impl<'a> Beam<'a> {
    pub fn of(element: &'a Element) -> Option<Self> {
        match &element.kind {
            Kind::Beam { section, length }
            | Kind::Body(Body {
                section, length, ..
            }) => Some(Self {
                frame: &element.frame,
                section: *section,
                length: *length,
            }),
            Kind::Panel { .. } => None,
        }
    }

    pub fn width(&self) -> f64 {
        self.section.width()
    }

    pub fn height(&self) -> f64 {
        self.section.height()
    }

    /// The box of the beam as modelled, from its local origin.
    pub fn size(&self) -> DVec3 {
        DVec3::new(self.length, self.width(), self.height())
    }

    /// The extent of the section along `direction` and the one square to it. The direction, a local
    /// unit vector, must run along the width or the height.
    pub fn section_along(&self, direction: DVec3) -> Solve<(f64, f64)> {
        if direction.y.abs() > ALIGNED {
            Ok((self.width(), self.height()))
        } else if direction.z.abs() > ALIGNED {
            Ok((self.height(), self.width()))
        } else {
            Err(IssueKind::Askew)
        }
    }

    pub fn centre(&self, x: f64) -> DVec3 {
        DVec3::new(x, self.width() / 2.0, self.height() / 2.0)
    }

    pub fn end_x(&self, end: End) -> f64 {
        match end {
            End::Start => 0.0,
            End::End => self.length,
        }
    }

    /// The local direction pointing out of the end.
    pub fn outward(end: End) -> DVec3 {
        match end {
            End::Start => DVec3::NEG_X,
            End::End => DVec3::X,
        }
    }

    /// The smallest `n . p` over the section placed at `x`.
    pub fn support_min(&self, x: f64, n: DVec3) -> f64 {
        match self.section {
            Section::Rect { width, height } => rect_corners(width, height)
                .iter()
                .map(|c| n.dot(DVec3::new(x, c.x, c.y)))
                .fold(f64::MAX, f64::min),
            Section::Round { diameter } => {
                n.dot(self.centre(x)) - diameter / 2.0 * DVec2::new(n.y, n.z).length()
            }
        }
    }

    pub fn support_max(&self, x: f64, n: DVec3) -> f64 {
        -self.support_min(x, -n)
    }

    /// The corners of the box around the blank, which spans `range` along X.
    pub fn corners(&self, range: (f64, f64)) -> Vec<DVec3> {
        box_corners(range, self.width(), self.height())
    }

    /// The distance from `point` to the farthest corner of the blank, which spans `range`.
    pub fn farthest(&self, point: DVec3, range: (f64, f64)) -> f64 {
        self.corners(range)
            .iter()
            .map(|c| c.distance(point))
            .fold(0.0, f64::max)
    }

    /// A point on the side face of the section that looks most towards `up` (a world vector), at
    /// the end, in world coordinates.
    pub fn upper_point(&self, end: End, up: DVec3) -> DVec3 {
        let centre = self.centre(self.end_x(end));
        let up = self.frame.vector_to_local(up);
        let local = match self.section {
            Section::Rect { width, height } => {
                let faces = [
                    (DVec3::Y, width / 2.0),
                    (DVec3::NEG_Y, width / 2.0),
                    (DVec3::Z, height / 2.0),
                    (DVec3::NEG_Z, height / 2.0),
                ];
                let (normal, half) = faces.iter().fold((DVec3::Y, width / 2.0), |best, face| {
                    if face.0.dot(up) > best.0.dot(up) + 1e-12 {
                        *face
                    } else {
                        best
                    }
                });
                centre + normal * half
            }
            Section::Round { diameter } => {
                let across = DVec3::new(0.0, up.y, up.z);
                if across.length() > 1e-9 {
                    centre + across.normalize() * diameter / 2.0
                } else {
                    centre
                }
            }
        };
        self.frame.point_to_world(local)
    }
}

pub(crate) fn rect_corners(width: f64, height: f64) -> [DVec2; 4] {
    [
        DVec2::new(0.0, 0.0),
        DVec2::new(width, 0.0),
        DVec2::new(width, height),
        DVec2::new(0.0, height),
    ]
}

fn box_corners(range: (f64, f64), width: f64, height: f64) -> Vec<DVec3> {
    [range.0, range.1]
        .iter()
        .flat_map(|x| rect_corners(width, height).map(|c| DVec3::new(*x, c.x, c.y)))
        .collect()
}

/// The corners of the box around an element's blank, in its local frame.
pub(crate) fn blank_corners(element: &Element, range: (f64, f64)) -> Vec<DVec3> {
    match &element.kind {
        Kind::Beam { section, .. } => box_corners(range, section.width(), section.height()),
        // It can stand out of the timber it is listed as, and then a cut has to reach it.
        Kind::Body(body) => {
            let size = body.size();
            let bounds = body.brep.bounds();
            let (low, high) = bounds.map_or((DVec3::ZERO, size), |bounds| (bounds.min, bounds.max));
            box_corners((low.x, high.x), high.y - low.y, high.z - low.z)
                .into_iter()
                .map(|corner| corner + DVec3::new(0.0, low.y, low.z))
                .collect()
        }
        Kind::Panel { outline, thickness } => {
            let (low, high) = outline.outer().iter().fold(
                (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)),
                |(l, h), p| (l.min(*p), h.max(*p)),
            );
            [0.0, *thickness]
                .iter()
                .flat_map(|z| {
                    [
                        DVec3::new(low.x, low.y, *z),
                        DVec3::new(high.x, low.y, *z),
                        DVec3::new(high.x, high.y, *z),
                        DVec3::new(low.x, high.y, *z),
                    ]
                })
                .collect()
        }
    }
}

/// A plane given in the world, as a plane in `frame`.
pub(crate) fn plane_local(frame: &Frame, origin: DVec3, normal: DVec3) -> Solve<Plane> {
    Ok(Plane::new(
        frame.point_to_local(origin),
        frame.vector_to_local(normal),
    )?)
}

/// A point on the face's plane and the outward normal, both in the host's local frame.
pub(crate) fn face_plane(host: &Beam, face: Face) -> (DVec3, DVec3) {
    let (x, w, h) = (host.length / 2.0, host.width(), host.height());
    match face {
        Face::XMin => (DVec3::new(0.0, w / 2.0, h / 2.0), DVec3::NEG_X),
        Face::XMax => (DVec3::new(host.length, w / 2.0, h / 2.0), DVec3::X),
        Face::YMin => (DVec3::new(x, 0.0, h / 2.0), DVec3::NEG_Y),
        Face::YMax => (DVec3::new(x, w, h / 2.0), DVec3::Y),
        Face::ZMin => (DVec3::new(x, w / 2.0, 0.0), DVec3::NEG_Z),
        Face::ZMax => (DVec3::new(x, w / 2.0, h), DVec3::Z),
    }
}

/// The plane of a host face, as `target` sees it, with its normal pointing into the host (the
/// side that is removed).
pub(crate) fn host_plane(target: &Frame, host: &Beam, face: Face) -> Solve<Plane> {
    let (point, outward) = face_plane(host, face);
    plane_local(
        target,
        host.frame.point_to_world(point),
        -host.frame.vector_to_world(outward),
    )
}

/// Parameters `(t, s)` of the closest points of two lines with unit directions.
pub(crate) fn line_closest(p1: DVec3, d1: DVec3, p2: DVec3, d2: DVec3) -> Option<(f64, f64)> {
    let c = d1.dot(d2);
    let denominator = 1.0 - c * c;
    if denominator < 1e-12 {
        return None;
    }
    let w = p1 - p2;
    let (d, e) = (d1.dot(w), d2.dot(w));
    Some(((c * e - d) / denominator, (e - c * d) / denominator))
}

/// The line where two planes meet: the point nearest `reference`, the unit direction, and the
/// squared sine of the angle between the planes.
pub(crate) fn plane_line(a: &Plane, b: &Plane, reference: DVec3) -> Solve<(DVec3, DVec3, f64)> {
    let (na, nb) = (a.normal(), b.normal());
    let g = na.dot(nb);
    let det = 1.0 - g * g;
    if det < 1e-6 {
        return Err(IssueKind::AngleTooSteep);
    }
    let ra = na.dot(a.origin()) - na.dot(reference);
    let rb = nb.dot(b.origin()) - nb.dot(reference);
    let point = reference + na * ((ra - g * rb) / det) + nb * ((rb - g * ra) / det);
    Ok((point, na.cross(nb).normalize(), det))
}

/// The region in front of both planes (the side their normals point to), clipped to a prism
/// that holds every point within `radius` of `reference`.
pub(crate) fn wedge(a: &Plane, b: &Plane, reference: DVec3, radius: f64) -> Solve<Shape> {
    let (apex, line, det) = plane_line(a, b, reference)?;
    let mut along_b = line.cross(b.normal());
    if along_b.dot(a.normal()) < 0.0 {
        along_b = -along_b;
    }
    let mut along_a = line.cross(a.normal());
    if along_a.dot(b.normal()) < 0.0 {
        along_a = -along_a;
    }
    let reach = apex.distance(reference) + radius;
    let size = reach / det.sqrt();
    let frame = Frame::new(apex, along_b, along_a)?;
    let to_frame = |v: DVec3| DVec2::new(v.dot(frame.x()), v.dot(frame.y())) * size;
    let (first, second) = (to_frame(along_b), to_frame(along_a));
    let region = Region::new(vec![DVec2::ZERO, first, first + second, second], Vec::new())?;
    let base = Frame::new(apex - frame.z() * reach, frame.x(), frame.y())?;
    Ok(Shape::prism(base, region, 2.0 * reach)?)
}

/// Keeps the part of a convex polygon where `keep` is not negative.
pub(crate) fn clip_polygon(polygon: &[DVec2], keep: impl Fn(DVec2) -> f64) -> Vec<DVec2> {
    let next = polygon.iter().copied().cycle().skip(1);
    let mut out: Vec<DVec2> = Vec::new();
    for (a, b) in polygon.iter().copied().zip(next) {
        let (fa, fb) = (keep(a), keep(b));
        if fa >= 0.0 {
            out.push(a);
        }
        if (fa >= 0.0) != (fb >= 0.0) {
            out.push(a + (b - a) * (fa / (fa - fb)));
        }
    }
    let mut clean: Vec<DVec2> = Vec::new();
    for point in out {
        if clean.last().is_none_or(|last| last.distance(point) > 1e-9) {
            clean.push(point);
        }
    }
    if clean.len() > 1
        && clean
            .first()
            .zip(clean.last())
            .is_some_and(|(f, l)| f.distance(*l) <= 1e-9)
    {
        clean.pop();
    }
    clean
}

/// The frame whose axes are the beam's Y and Z, extruding along its X from `x`.
pub(crate) fn section_frame(x: f64) -> Solve<Frame> {
    Ok(Frame::new(DVec3::new(x, 0.0, 0.0), DVec3::Y, DVec3::Z)?)
}

/// `inner`, given in `from`'s frame, as a frame in `into`'s frame.
pub(crate) fn reframe(from: &Frame, inner: &Frame, into: &Frame) -> Solve<Frame> {
    Ok(into.relative(&from.compose(inner)?)?)
}

/// `shape`, given in `from`'s frame, in `into`'s frame.
pub(crate) fn reshape(from: &Frame, mut shape: Shape, into: &Frame) -> Solve<Shape> {
    match &mut shape {
        Shape::Block { frame, .. }
        | Shape::Prism { frame, .. }
        | Shape::Cylinder { frame, .. }
        | Shape::Body { frame, .. } => *frame = reframe(from, frame, into)?,
    }
    Ok(shape)
}

/// `cut`, given in `from`'s frame, in `into`'s frame.
pub(crate) fn recut(from: &Frame, cut: Cut, into: &Frame) -> Solve<Cut> {
    Ok(match cut {
        Cut::Trim(plane) => Cut::Trim(plane_local(
            into,
            from.point_to_world(plane.origin()),
            from.vector_to_world(plane.normal()),
        )?),
        Cut::Remove(shape) => Cut::Remove(reshape(from, shape, into)?),
    })
}
