//! A timber while it is being worked out: a section along a line, and the planes that cut it.

use frato_geom::{DVec2, DVec3, Frame, Plane};

use crate::framing::{CutReason, End, Face, Key, Role};
use crate::rules::Section;

/// Overlaps smaller than this in plan are contact, in square millimetres.
const CONTACT: f64 = 1.0;

/// What a cut follows, so that the joint can be linked to the other timber.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Link {
    None,
    /// The side of another timber.
    Side {
        host: usize,
        face: Face,
    },
    /// The opposite rafter at the ridge.
    Pair {
        other: usize,
    },
}

/// A plane cut; the normal points to the side that goes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StickCut {
    pub plane: Plane,
    pub end: End,
    pub link: Link,
    pub reason: CutReason,
}

#[derive(Debug, Clone)]
pub(crate) struct Stick {
    pub key: Key,
    pub role: Role,
    pub section: Section,
    pub surfaces: (usize, Option<usize>),
    /// The reference corner at any place along the timber; X along it, Y across, Z up.
    pub frame: Frame,
    pub cuts: Vec<StickCut>,
}

/// A convex polygon in plan.
pub(crate) type Outline = Vec<DVec2>;

/// An outline with its bounds, to pass over quickly what lies apart.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub outline: Outline,
    low: DVec2,
    high: DVec2,
}

impl Plan {
    pub fn new(outline: Outline) -> Self {
        let bounds = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
        let (low, high) = outline
            .iter()
            .fold(bounds, |(low, high), p| (low.min(*p), high.max(*p)));
        Self { outline, low, high }
    }

    /// True if they surely have nothing in common; an empty outline lies apart from everything.
    pub fn apart(&self, other: &Self) -> bool {
        self.low.cmpgt(other.high).any() || other.low.cmpgt(self.high).any()
    }

    /// The part two outlines share, if it is more than contact.
    pub fn shared(&self, other: &Self) -> Option<Outline> {
        self.clipped(other)
            .filter(|out| polygon_area(out) > CONTACT)
    }

    /// A tip smaller than a square millimetre can still run through the whole depth of a rafter.
    /// Test for a triangle off the line of contact, in the same units as the corner test in clip.
    pub fn intersection(&self, other: &Self) -> Option<Outline> {
        let out = self.clipped(other)?;
        let origin = *out.first()?;
        let inside = out.iter().zip(out.iter().skip(1)).any(|(a, b)| {
            let (u, v) = (*a - origin, *b - origin);
            u.perp_dot(v) > 1e-6 * u.length().max(v.length())
        });
        inside.then_some(out)
    }

    fn clipped(&self, other: &Self) -> Option<Outline> {
        if self.apart(other) {
            return None;
        }
        let b = &other.outline;
        let nexts = b.iter().cycle().skip(1);
        // `b` runs anticlockwise, so its outside lies on the right.
        let out = b
            .iter()
            .zip(nexts)
            .fold(self.outline.clone(), |out, (from, to)| {
                clip(&out, *from, -(*to - *from).perp())
            });
        Some(out)
    }
}

impl Stick {
    /// The planes that bound the timber in its own frame, as normal and value: inside is
    /// `normal . p <= value`. The four sides come first.
    fn bounds(&self) -> Vec<(DVec3, f64)> {
        let mut out = vec![
            (DVec3::NEG_Y, 0.0),
            (DVec3::Y, self.section.width),
            (DVec3::NEG_Z, 0.0),
            (DVec3::Z, self.section.height),
        ];
        out.extend(self.cuts.iter().map(|cut| self.local(&cut.plane)));
        out
    }

    pub fn local(&self, plane: &Plane) -> (DVec3, f64) {
        let normal = self.frame.vector_to_local(plane.normal());
        (
            normal,
            normal.dot(self.frame.point_to_local(plane.origin())),
        )
    }

    /// The first and last place along X where wood is left: the ends of the shortest square-ended
    /// blank. None if the cuts leave nothing or do not bound both ends.
    pub fn range(&self) -> Option<(f64, f64)> {
        let bounds = self.bounds();
        let mut range: Option<(f64, f64)> = None;
        for (i, a) in bounds.iter().enumerate() {
            for (j, b) in bounds.iter().enumerate().skip(i + 1) {
                for c in bounds.iter().skip(j + 1) {
                    let det = a.0.dot(b.0.cross(c.0));
                    if det.abs() < 1e-9 {
                        continue;
                    }
                    let corner =
                        (b.0.cross(c.0) * a.1 + c.0.cross(a.0) * b.1 + a.0.cross(b.0) * c.1) / det;
                    if bounds
                        .iter()
                        .all(|(n, value)| n.dot(corner) <= value + 1e-6)
                    {
                        let (low, high) = range.unwrap_or((corner.x, corner.x));
                        range = Some((low.min(corner.x), high.max(corner.x)));
                    }
                }
            }
        }
        let bounded = |sign: f64| {
            self.cuts
                .iter()
                .any(|cut| self.local(&cut.plane).0.x * sign > 1e-9)
        };
        range.filter(|(low, high)| high - low > 1e-3 && bounded(1.0) && bounded(-1.0))
    }

    /// True if the finished timbers share more than contact.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.overlaps_inside(other, 0.5)
    }

    pub fn overlaps_inside(&self, other: &Self, inset: f64) -> bool {
        let mut common = self.clone();
        let faces = other.bounds();
        common
            .cuts
            .extend(faces.into_iter().filter_map(|(normal, value)| {
                let origin = other.frame.point_to_world(normal * (value - inset));
                Some(StickCut {
                    plane: Plane::new(origin, other.frame.vector_to_world(normal)).ok()?,
                    end: End::Start,
                    link: Link::None,
                    reason: CutReason::Junction,
                })
            }));
        common.range().is_some()
    }

    /// The eight corners of the blank in the world.
    pub fn box_corners(&self, range: (f64, f64)) -> Vec<DVec3> {
        let Section { width, height } = self.section;
        let mut out = Vec::with_capacity(8);
        for x in [range.0, range.1] {
            for (y, z) in [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)] {
                out.push(self.frame.point_to_world(DVec3::new(x, y, z)));
            }
        }
        out
    }

    /// The level direction along the timber.
    pub fn along(&self) -> DVec2 {
        self.frame.x().truncate().normalize_or_zero()
    }

    /// Both upright sides and all plumb cuts, as (point, normal away from the wood, face). In plan
    /// they bound the timber.
    fn upright(&self) -> Vec<(DVec2, DVec2, Option<Face>)> {
        let across = self.frame.y().truncate();
        let corner = self.frame.origin().truncate();
        let mut out = vec![
            (corner, -across, Some(Face::YMin)),
            (
                corner + across * self.section.width,
                across,
                Some(Face::YMax),
            ),
        ];
        out.extend(
            self.cuts
                .iter()
                .filter(|cut| cut.plane.normal().z.abs() < 1e-9)
                .map(|cut| {
                    let normal = cut.plane.normal().truncate();
                    (cut.plane.origin().truncate(), normal, None)
                }),
        );
        out
    }

    /// What the timber covers in plan.
    pub fn plan(&self) -> Plan {
        Plan::new(self.footprint())
    }

    fn footprint(&self) -> Outline {
        let Some(range) = self.range() else {
            return Vec::new();
        };
        let (along, across) = (self.along(), self.frame.y().truncate());
        let spans = self.box_corners(range);
        let spans = spans.iter().map(|corner| along.dot(corner.truncate()));
        let (low, high) = spans.fold((f64::MAX, f64::MIN), |(l, h), s| (l.min(s), h.max(s)));
        let base = self.frame.origin().truncate();
        let base = base - along * along.dot(base);
        let side = across * self.section.width;
        let mut outline = vec![
            base + along * low,
            base + along * high,
            base + along * high + side,
            base + along * low + side,
        ];
        if polygon_area(&outline) < 0.0 {
            outline.reverse();
        }
        for (point, normal, face) in self.upright() {
            if face.is_none() {
                outline = clip(&outline, point, normal);
            }
        }
        outline
    }

    /// How long the timber is on its middle line, between its plumb cuts: what is left of a wedge
    /// beside a hip counts for nothing.
    pub fn middle_length(&self) -> f64 {
        let middle = self.frame.origin() + self.frame.y() * (self.section.width / 2.0);
        let (from, along) = (middle.truncate(), self.along());
        let outline = self.footprint();
        let nexts = outline.iter().cycle().skip(1);
        let sides = outline.iter().zip(nexts);
        let places: Vec<f64> = sides
            .filter_map(|(a, b)| {
                let (left, right) = (along.perp_dot(*a - from), along.perp_dot(*b - from));
                let share = left / (left - right);
                ((left > 0.0) != (right > 0.0)).then(|| along.dot(*a + (*b - *a) * share - from))
            })
            .collect();
        match places.as_slice() {
            [first, second] => (first - second).abs() / self.frame.x().truncate().length(),
            _ => 0.0,
        }
    }

    /// At a sloping ridge the unpaired rafter can meet the hip end to end.
    /// Continue the hip's mitre across the rafter only if all it takes is in the hip.
    pub fn against_mitre(&self, hip: &Self, plan: &Plan) -> Option<Plane> {
        let ridge = self.cuts.iter().find(|cut| {
            cut.reason == CutReason::Ridge && cut.end == End::End && cut.link == Link::None
        })?;
        if ridge.plane.normal().dot(self.frame.y()).abs() < 1e-9 {
            return None;
        }
        let bounds = hip.upright();
        let mitre = hip.cuts.iter().find(|cut| {
            let normal = cut.plane.normal();
            if cut.reason != CutReason::Junction
                || cut.end != End::End
                || cut.link != Link::None
                || normal.z.abs() >= 1e-9
                || normal.dot(self.frame.x()) >= 0.0
            {
                return false;
            }
            let tip = clip(
                &plan.outline,
                cut.plane.origin().truncate(),
                normal.truncate(),
            );
            !tip.is_empty()
                && tip
                    .iter()
                    .all(|p| bounds.iter().all(|(q, n, _)| (*p - *q).dot(*n) <= 1e-6))
        })?;
        Some(mitre.plane)
    }

    /// The cut that keeps this timber clear of `host`: along one of the upright planes of the host,
    /// the one that leaves most of this timber. With it how much of its length goes.
    pub fn clear_of(
        &self,
        host: &Self,
        index: usize,
        reason: CutReason,
    ) -> Option<(StickCut, f64)> {
        self.clear_along(host.upright(), index, reason)
    }

    /// The same, but only along one of the two sides of the host.
    pub fn clear_beside(
        &self,
        host: &Self,
        index: usize,
        reason: CutReason,
    ) -> Option<(StickCut, f64)> {
        let mut planes = host.upright();
        planes.retain(|(_, _, face)| face.is_some());
        self.clear_along(planes, index, reason)
    }

    fn clear_along(
        &self,
        planes: Vec<(DVec2, DVec2, Option<Face>)>,
        index: usize,
        reason: CutReason,
    ) -> Option<(StickCut, f64)> {
        let own = self.footprint();
        let (area, point, outward, face) = planes
            .into_iter()
            .map(|(point, outward, face)| {
                (
                    polygon_area(&clip(&own, point, -outward)),
                    point,
                    outward,
                    face,
                )
            })
            .reduce(|best, next| if next.0 > best.0 + 1e-6 { next } else { best })?;
        if area < CONTACT {
            return None;
        }
        // The point of the plane beside this timber, at its height.
        let middle = own.iter().fold(DVec2::ZERO, |sum, p| sum + *p) / own.len() as f64;
        let place = middle - outward * outward.dot(middle - point);
        let removed = -outward;
        let end = if removed.dot(self.along()) > 0.0 {
            End::End
        } else {
            End::Start
        };
        let cut = StickCut {
            plane: Plane::new(place.extend(self.frame.origin().z), removed.extend(0.0)).ok()?,
            end,
            link: face.map_or(Link::None, |face| Link::Side { host: index, face }),
            reason,
        };
        Some((cut, (polygon_area(&own) - area) / self.section.width))
    }
}

pub(crate) fn polygon_area(polygon: &[DVec2]) -> f64 {
    let nexts = polygon.iter().cycle().skip(1);
    polygon
        .iter()
        .zip(nexts)
        .map(|(a, b)| a.perp_dot(*b))
        .sum::<f64>()
        / 2.0
}

/// Takes away what lies beyond the line through `point` on the side of `normal`. Corners that fall
/// together become one: a side of no length has no direction and would mislead the next cut.
pub(crate) fn clip(polygon: &[DVec2], point: DVec2, normal: DVec2) -> Outline {
    let off = |p: &DVec2| normal.dot(*p - point);
    let mut out = Vec::with_capacity(polygon.len() + 1);
    let nexts = polygon.iter().cycle().skip(1);
    for (a, b) in polygon.iter().zip(nexts) {
        let (fa, fb) = (off(a), off(b));
        if fa <= 0.0 {
            out.push(*a);
        }
        if (fa <= 0.0) != (fb <= 0.0) {
            out.push(*a + (*b - *a) * (fa / (fa - fb)));
        }
    }
    let same = |a: DVec2, b: DVec2| a.distance(b) < 1e-6;
    out.dedup_by(|a, b| same(*a, *b));
    while let [first, .., last] = out.as_slice()
        && same(*first, *last)
    {
        out.pop();
    }
    out
}

/// The outline with every side moved inwards.
pub(crate) fn shrunk(polygon: &[DVec2], by: f64) -> Outline {
    let nexts = polygon.iter().cycle().skip(1);
    polygon
        .iter()
        .zip(nexts)
        .fold(polygon.to_vec(), |out, (a, b)| {
            let outward = -(*b - *a).perp().normalize_or_zero();
            clip(&out, *a - outward * by, outward)
        })
}

/// True if the line from `from` to `to` runs through a convex outline for more than a millimetre.
pub(crate) fn passes(outline: &[DVec2], from: DVec2, to: DVec2) -> bool {
    let along = to - from;
    let nexts = outline.iter().cycle().skip(1);
    let (low, high) = outline
        .iter()
        .zip(nexts)
        .fold((0.0_f64, 1.0_f64), |(low, high), (a, b)| {
            // Inside is on the left of every edge.
            let inward = (*b - *a).perp();
            let (start, change) = (inward.dot(from - *a), inward.dot(along));
            if change.abs() < 1e-12 {
                if start < 0.0 { (1.0, 0.0) } else { (low, high) }
            } else if change > 0.0 {
                (low.max(-start / change), high)
            } else {
                (low, high.min(-start / change))
            }
        });
    (high - low) * along.length() > 1.0
}

/// True if two boxes, given by a frame, their size and their first place along X, share more than a
/// millimetre in every direction.
pub(crate) fn boxes_meet(a: (&Stick, (f64, f64)), b: (&Stick, (f64, f64))) -> bool {
    boxes_overlap(a, b, 1.0)
}

pub(crate) fn boxes_overlap(a: (&Stick, (f64, f64)), b: (&Stick, (f64, f64)), inset: f64) -> bool {
    let (corners_a, corners_b) = (a.0.box_corners(a.1), b.0.box_corners(b.1));
    let axes = |stick: &Stick| [stick.frame.x(), stick.frame.y(), stick.frame.z()];
    let (axes_a, axes_b) = (axes(a.0), axes(b.0));
    let crossed = axes_a
        .iter()
        .flat_map(|a| axes_b.iter().map(|b| a.cross(*b)));
    let all = axes_a.iter().chain(&axes_b).copied().chain(crossed);
    let span = |corners: &[DVec3], axis: DVec3| {
        corners.iter().fold((f64::MAX, f64::MIN), |(l, h), c| {
            (l.min(axis.dot(*c)), h.max(axis.dot(*c)))
        })
    };
    all.filter(|axis| axis.length() > 1e-6).all(|axis| {
        let axis = axis.normalize();
        let ((low_a, high_a), (low_b, high_b)) = (span(&corners_a, axis), span(&corners_b, axis));
        high_a.min(high_b) - low_a.max(low_b) > inset
    })
}
