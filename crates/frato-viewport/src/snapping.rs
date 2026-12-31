//! Snap points near the cursor, in a fixed order of priority.
//!
//! Order, highest first ([`SnapKind::PRIORITY`]). A candidate must lie within the search radius of
//! the cursor, measured in pixels on the screen. Of all candidates the one with the highest kind
//! wins; between candidates of one kind the one nearer to the cursor wins, and of those at the same
//! place in the picture the one nearer to the eye. Candidates hidden by another element are dropped
//! (unless occlusion is switched off, as in wireframe).
//!
//! 1. [`SnapKind::Intersection`]: where two edges meet or cross in space, not at a shared end.
//! 2. [`SnapKind::EdgeEnd`]: the first or last point of an edge.
//! 3. [`SnapKind::CutCorner`]: a corner of a cut face, where the section cuts through an edge.
//! 4. [`SnapKind::SectionCorner`]: a corner of the element's bounding section in its own frame.
//!    It differs from an edge end where an end is cut at an angle and has lost its corner.
//! 5. [`SnapKind::Origin`]: the point 0;0;0. A corner at the same place goes before it.
//! 6. [`SnapKind::EdgeMidpoint`]: the middle of an edge, measured along its length.
//! 7. [`SnapKind::FaceCentre`]: the centre of the area of the flat face under the cursor. Faces that are
//!    bent, or made by the section, have none.
//! 8. [`SnapKind::Perpendicular`]: the foot of the perpendicular from the reference point on an aid.
//! 9. [`SnapKind::OnEdge`]: the point of an edge nearest to the cursor.
//! 10. [`SnapKind::AxisLine`]: the nearest point of the world X, Y and Z axes through the origin and,
//!     when a reference point is given, of the three parallels through it. Hidden only
//!     without [`SnapQuery::aids_behind`].
//! 11. [`SnapKind::Face`]: the point of the face under the cursor.
//!
//! [`SnapQuery::kinds`] says which of them are offered at all.
//!
//! Aids count as edges: their ends and corners, middles, crossings with each other and with edges
//! of elements, and the points on them. What the section takes away gives no points; ghosts neither.

use frato_geom::{Aabb, DVec2, DVec3};

use crate::aids::{AidId, Near, clipped, near_cursor};
use crate::camera::{Camera, corners};
use crate::geometry::{
    closest_between_segments, closest_on_line_to_ray, closest_on_segment_to_ray, project_on_line,
};
use crate::picking::before;
use crate::scene::{ItemId, Scene, SceneItem};
use crate::workplane::FlatFace;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SnapKind {
    Intersection,
    EdgeEnd,
    CutCorner,
    SectionCorner,
    Origin,
    EdgeMidpoint,
    FaceCentre,
    Perpendicular,
    OnEdge,
    AxisLine,
    Face,
}

impl SnapKind {
    /// From the highest to the lowest priority.
    pub const PRIORITY: [SnapKind; 11] = [
        Self::Intersection,
        Self::EdgeEnd,
        Self::CutCorner,
        Self::SectionCorner,
        Self::Origin,
        Self::EdgeMidpoint,
        Self::FaceCentre,
        Self::Perpendicular,
        Self::OnEdge,
        Self::AxisLine,
        Self::Face,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Intersection => "intersection",
            Self::EdgeEnd => "edge end",
            Self::CutCorner => "corner of the cut",
            Self::SectionCorner => "section corner",
            Self::Origin => "origin",
            Self::EdgeMidpoint => "edge midpoint",
            Self::FaceCentre => "face centre",
            Self::Perpendicular => "perpendicular",
            Self::OnEdge => "on edge",
            Self::AxisLine => "axis line",
            Self::Face => "face",
        }
    }

    /// Whether it is one certain point, and not the place nearest to the cursor on a line or a face.
    pub fn is_point(self) -> bool {
        !matches!(self, Self::OnEdge | Self::AxisLine | Self::Face)
    }

    fn rank(self) -> usize {
        Self::PRIORITY
            .iter()
            .position(|k| *k == self)
            .unwrap_or(usize::MAX)
    }
}

/// Which kinds of points are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapKinds(u16);

impl SnapKinds {
    pub const ALL: Self = Self((1 << SnapKind::PRIORITY.len()) - 1);

    pub fn has(self, kind: SnapKind) -> bool {
        self.0 & Self::bit(kind) != 0
    }

    #[must_use]
    pub fn without(self, kind: SnapKind) -> Self {
        Self(self.0 & !Self::bit(kind))
    }

    fn bit(kind: SnapKind) -> u16 {
        1 << kind as u16
    }
}

impl Default for SnapKinds {
    fn default() -> Self {
        Self::ALL
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    pub kind: SnapKind,
    /// The element the point belongs to; none for the origin, axis lines and aids.
    pub item: Option<ItemId>,
    /// The aid the point belongs to.
    pub aid: Option<AidId>,
    pub point: DVec3,
}

/// Parameters of a snap search.
#[derive(Debug, Clone, Copy)]
pub struct SnapQuery {
    pub cursor: DVec2,
    pub size: DVec2,
    /// Search radius in pixels.
    pub radius_px: f64,
    /// Ignore points that another item hides. Switch off in wireframe.
    pub respect_occlusion: bool,
    /// Offer points of this item only.
    pub only_item: Option<ItemId>,
    /// A point whose axis-parallel lines are offered as [`SnapKind::AxisLine`] too.
    pub reference: Option<DVec3>,
    /// The kinds of points that are offered.
    pub kinds: SnapKinds,
    /// Offer aids, the origin and the axis lines also where they lie behind the element under the cursor, as
    /// drawing needs it. Without it the element goes before them, and before an axis line in the air above it too.
    pub aids_behind: bool,
}

impl SnapQuery {
    pub fn new(cursor: DVec2, size: DVec2, radius_px: f64) -> Self {
        Self {
            cursor,
            size,
            radius_px,
            respect_occlusion: true,
            only_item: None,
            reference: None,
            kinds: SnapKinds::ALL,
            aids_behind: true,
        }
    }
}

/// Points as near to each other as this lie at the same place in the picture, in pixels.
const SAME: f64 = 0.5;
/// Points of several elements at one place differ by less than this in depth, in millimetres.
const SAME_DEPTH: f64 = 1e-3;
/// So many candidates of elements, and as many of aids, are checked for being hidden.
const OCCLUSION_CHECKS: usize = 12;
/// Segments within this many radii of the cursor take part in the intersection search.
const INTERSECTION_REACH: f64 = 2.0;
/// Of the edges of elements, and as many of the aids.
const MAX_INTERSECTION_SEGMENTS: usize = 48;

/// The element and the aid a point belongs to.
type Owner = (Option<ItemId>, Option<AidId>);

struct Candidate {
    snap: Snap,
    px: DVec2,
    distance: f64,
    /// From the eye.
    depth: f64,
}

struct Segment {
    owner: Owner,
    a: DVec3,
    b: DVec3,
}

fn polyline_midpoint(line: &[DVec3]) -> Option<DVec3> {
    let total: f64 = line
        .windows(2)
        .filter_map(|w| Some(w.first()?.distance(*w.get(1)?)))
        .sum();
    let mut left = total * 0.5;
    for pair in line.windows(2) {
        let (a, b) = (pair.first()?, pair.get(1)?);
        let length = a.distance(*b);
        if left <= length {
            return Some(if length > 0.0 {
                a.lerp(*b, left / length)
            } else {
                *a
            });
        }
        left -= length;
    }
    line.first().copied()
}

/// Finds the best snap point near the cursor; see the module documentation for the order.
pub fn snap(scene: &Scene, camera: &Camera, query: &SnapQuery) -> Option<Snap> {
    let ray = scene.ray(camera, query.cursor, query.size);
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut segments: Vec<Segment> = Vec::new();
    let mut push = |kind: SnapKind, (item, aid): Owner, point: DVec3| {
        if query.kinds.has(kind)
            && let Some((px, depth)) = camera.project(point, query.size)
        {
            let distance = px.distance(query.cursor);
            if distance <= query.radius_px {
                candidates.push(Candidate {
                    snap: Snap {
                        kind,
                        item,
                        aid,
                        point,
                    },
                    px,
                    distance,
                    depth,
                });
            }
        }
    };
    let near = |bounds: &Aabb, reach: f64| {
        near_cursor(
            bounds,
            camera,
            query.cursor,
            query.size,
            query.radius_px * reach,
        )
    };
    let section = scene.section();
    let offers = |item: &SceneItem| {
        item.solid() && !item.unfinished && query.only_item.is_none_or(|id| id == item.id)
    };
    for entry in scene.entries().iter().filter(|e| offers(&e.item)) {
        let owner = (Some(entry.item.id), None);
        let frame = &entry.item.frame;
        let Some(bounds) = entry.world_bounds() else {
            continue;
        };
        if !near(bounds, INTERSECTION_REACH) {
            continue;
        }
        let close = near(bounds, 1.0);
        let mut ends: Vec<DVec3> = Vec::new();
        for line in &entry.item.mesh.edges {
            let world: Vec<DVec3> = line.iter().map(|p| frame.point_to_world(*p)).collect();
            for pair in world.windows(2) {
                let (Some(from), Some(to)) = (pair.first(), pair.get(1)) else {
                    continue;
                };
                let Some((a, b)) = clipped(section, *from, *to) else {
                    continue;
                };
                // Segments near the cursor only; the test is on the nearest point.
                let (p, _) = closest_on_segment_to_ray(&ray, a, b);
                if let Some((px, _)) = camera.project(p, query.size)
                    && px.distance(query.cursor) <= query.radius_px * INTERSECTION_REACH
                    && segments.len() < MAX_INTERSECTION_SEGMENTS
                {
                    segments.push(Segment { owner, a, b });
                }
                if close {
                    push(SnapKind::OnEdge, owner, p);
                    for (end, cut) in [(from, a), (to, b)] {
                        if *end != cut {
                            push(SnapKind::CutCorner, owner, cut);
                        }
                    }
                }
            }
            if close {
                for end in [world.first(), world.last()].into_iter().flatten() {
                    if scene.keeps(*end) {
                        push(SnapKind::EdgeEnd, owner, *end);
                        ends.push(*end);
                    }
                }
                if let Some(mid) = polyline_midpoint(&world).filter(|mid| scene.keeps(*mid)) {
                    push(SnapKind::EdgeMidpoint, owner, mid);
                }
            }
        }
        if close && let Some(bounds) = entry.local_bounds() {
            for corner in corners(bounds) {
                let world = frame.point_to_world(corner);
                let tolerance = 1e-6 * (1.0 + world.length());
                if scene.keeps(world) && !ends.iter().any(|e| e.distance(world) < tolerance) {
                    push(SnapKind::SectionCorner, owner, world);
                }
            }
        }
    }
    if query.only_item.is_none() {
        let reach = query.radius_px * INTERSECTION_REACH;
        let aids = scene.aids_near(camera, query.cursor, query.size, reach);
        for near in &aids {
            for (kind, point) in points_of(near, query.reference) {
                push(kind, (None, Some(near.aid)), point);
            }
        }
        let lines = aids.iter().filter(|near| near.a != near.b);
        segments.extend(lines.take(MAX_INTERSECTION_SEGMENTS).map(|near| Segment {
            owner: (None, Some(near.aid)),
            a: near.a,
            b: near.b,
        }));
    }
    // Intersections of the edge pieces near the cursor.
    for (i, first) in segments.iter().enumerate() {
        for second in segments.iter().skip(i + 1) {
            if let Some(point) = intersection(first, second) {
                push(SnapKind::Intersection, first.owner, point);
            }
        }
    }
    let hit = scene
        .pick_in(&ray, camera.projection)
        .filter(|hit| scene.entry(hit.item).is_some_and(|e| offers(&e.item)));
    if let Some(hit) = hit.filter(|_| query.kinds.has(SnapKind::FaceCentre)) {
        let face = scene
            .entry(hit.item)
            .and_then(|entry| FlatFace::of(&entry.item.mesh, &entry.item.frame, hit.face));
        if let Some(face) = face.filter(|face| scene.keeps(face.centre)) {
            push(SnapKind::FaceCentre, (Some(hit.item), None), face.centre);
        }
    }
    // The origin and the axis lines.
    if query.only_item.is_none() {
        push(SnapKind::Origin, (None, None), DVec3::ZERO);
        let mut origins = vec![DVec3::ZERO];
        origins.extend(query.reference);
        for origin in origins {
            for dir in [DVec3::X, DVec3::Y, DVec3::Z] {
                if let Some(p) = closest_on_line_to_ray(&ray, origin, dir) {
                    push(SnapKind::AxisLine, (None, None), p);
                }
            }
        }
    }
    candidates.sort_by(|a, b| {
        let [near_a, near_b] = [a, b].map(|own| (own.distance / SAME).round());
        let [deep_a, deep_b] = [a, b].map(|own| (own.depth / SAME_DEPTH).round());
        let by_kind = a.snap.kind.rank().cmp(&b.snap.kind.rank());
        by_kind
            .then(near_a.total_cmp(&near_b))
            .then(deep_a.total_cmp(&deep_b))
            .then(a.distance.total_cmp(&b.distance))
    });
    let solid = hit.filter(|_| query.respect_occlusion && !query.aids_behind);
    let is_behind = |own: &Candidate| {
        let is_axis = own.snap.kind == SnapKind::AxisLine;
        own.snap.item.is_none()
            && solid.is_some_and(|hit| {
                let is_above =
                    (own.snap.point - ray.origin).dot(ray.dir) < before(camera, &ray, hit.point);
                hit.distance < before(camera, &ray, own.snap.point) || is_axis && is_above
            })
    };
    let (mut of_items, mut of_aids) = (0, 0);
    for c in candidates {
        if is_behind(&c) {
            continue;
        }
        let checked = match c.snap.aid {
            Some(_) => &mut of_aids,
            None => &mut of_items,
        };
        *checked += 1;
        if *checked > OCCLUSION_CHECKS {
            continue;
        }
        let never_hidden = c.snap.kind == SnapKind::AxisLine && query.aids_behind;
        if never_hidden
            || !query.respect_occlusion
            || !scene.hides(camera, query.size, c.px, c.snap.point)
        {
            return Some(c.snap);
        }
    }
    let hit = hit.filter(|_| query.kinds.has(SnapKind::Face))?;
    Some(Snap {
        kind: SnapKind::Face,
        item: Some(hit.item),
        aid: None,
        point: hit.point,
    })
}

/// The points that a piece of an aid offers.
fn points_of(near: &Near, reference: Option<DVec3>) -> Vec<(SnapKind, DVec3)> {
    let mut points = Vec::new();
    points.extend(near.a_is_end.then_some((SnapKind::EdgeEnd, near.a)));
    points.extend(near.b_is_end.then_some((SnapKind::EdgeEnd, near.b)));
    points.extend(near.middle.map(|middle| (SnapKind::EdgeMidpoint, middle)));
    if let Some(direction) = near.direction {
        points.push((SnapKind::OnEdge, near.nearest));
        points.extend(reference.and_then(|reference| {
            let foot = project_on_line(reference, near.a, direction);
            let along = (foot - near.a).dot(direction);
            let on_piece = along >= 0.0 && along <= near.a.distance(near.b);
            let apart = foot.distance(reference) > 1e-6 * (1.0 + reference.length());
            (on_piece && apart).then_some((SnapKind::Perpendicular, foot))
        }));
    }
    points
}

/// Where two segments meet, unless they only share an end point of both.
fn intersection(first: &Segment, second: &Segment) -> Option<DVec3> {
    let (c1, c2) = closest_between_segments(first.a, first.b, second.a, second.b);
    let tolerance = 1e-6 * (1.0 + c1.length());
    if c1.distance(c2) > tolerance {
        return None;
    }
    let at_end = |s: &Segment| s.a.distance(c1) < tolerance || s.b.distance(c1) < tolerance;
    (!(at_end(first) && at_end(second))).then_some(c1)
}
