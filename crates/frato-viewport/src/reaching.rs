//! The straight edge under the pointer, for everything that is done with an edge: measuring between two of them, or
//! turning a timber about one. [`edge_under`] finds it, [`light_edge`] draws it.
//!
//! Only what is seen counts: an edge behind another part is not found where that part hides it, and of a part that the
//! section cuts only what is left. The ends are those of the picture. For exact lengths and angles ask the solid model
//! at [`EdgeUnder::point`] (`CONTRIBUTING.md`, rules for the code).

use frato_geom::{DVec2, DVec3};

use crate::aids::{AidId, clipped, near_cursor};
use crate::camera::Camera;
use crate::geometry::closest_on_segment_to_ray;
use crate::picking::Hit;
use crate::scene::{Entry, ItemId, Scene};
use crate::section::Section;
use crate::snapping::SnapQuery;

/// A straight edge of an element, or a line of an aid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeUnder {
    /// The element with the edge; none for a line of an aid.
    pub item: Option<ItemId>,
    pub aid: Option<AidId>,
    /// What the section leaves of it.
    pub ends: [DVec3; 2],
    /// The place on it nearest to the pointer.
    pub point: DVec3,
}

/// Edges that are seen from their end are shorter than this in the picture, in pixels. Nobody can point at them.
const POINT: f64 = 2.0;
/// Edges as near to the pointer as this lie at the same place in the picture; there the nearer one is seen.
const SAME: f64 = 0.5;
/// The edges at both sides of a face take at most this share of its width in the picture each, so that a slim face can be
/// pointed at as well.
const SHARE: f64 = 0.25;
/// From outside of the face an edge is reached as far as ever; on the face this far at least, in pixels.
const LEAST: f64 = 1.0;

/// How far the pointer reaches for an edge: the radius of the query, and less on a face that is slim there.
fn reach(scene: &Scene, camera: &Camera, query: &SnapQuery) -> f64 {
    let hit = face_under(scene, camera, query).filter(|_| query.respect_occlusion);
    let Some(hit) = hit else {
        return query.radius_px;
    };
    let outline = face_outline(scene, &hit).into_iter();
    let outline = outline.filter_map(|[a, b]| {
        let [a, b] = camera.before_the_eye(a, b)?;
        let [a, b] = [a, b].map(|end| camera.project(end, query.size));
        Some([a?.0 - query.cursor, b?.0 - query.cursor])
    });
    let outline: Vec<[DVec2; 2]> = outline.collect();
    // From rim to rim through the pointer, in each of these directions.
    let across = (0..12).filter_map(|step| {
        let way = DVec2::from_angle(f64::from(step) * std::f64::consts::PI / 12.0);
        let (mut ahead, mut behind) = (f64::INFINITY, f64::INFINITY);
        for [a, b] in &outline {
            let (from, to) = (way.perp_dot(*a), way.perp_dot(*b));
            if (from > 0.0) != (to > 0.0) {
                let at = a.lerp(*b, from / (from - to)).dot(way);
                if at < 0.0 {
                    behind = behind.min(-at);
                } else {
                    ahead = ahead.min(at);
                }
            }
        }
        let width = ahead + behind;
        width.is_finite().then_some(width)
    });
    let width = across.fold(f64::INFINITY, f64::min);
    (width * SHARE).max(LEAST).min(query.radius_px)
}

/// The straight edge under the pointer, the nearest one within the radius of the query, or within less on a slim face. Bent
/// edges of elements are none.
pub fn edge_under(scene: &Scene, camera: &Camera, query: &SnapQuery) -> Option<EdgeUnder> {
    let radius_px = reach(scene, camera, query);
    edge_within(
        scene,
        camera,
        &SnapQuery {
            radius_px,
            ..*query
        },
    )
}

/// The same within the whole radius on every face, for a question where the face itself is no answer.
pub fn edge_within(scene: &Scene, camera: &Camera, query: &SnapQuery) -> Option<EdgeUnder> {
    let ray = scene.ray(camera, query.cursor, query.size);
    let mut found: Vec<(f64, f64, DVec2, EdgeUnder)> = Vec::new();
    let mut look = |edge: EdgeUnder| {
        let [a, b] = edge.ends;
        let seen = camera.before_the_eye(a, b).and_then(|ends| {
            let [a, b] = ends.map(|end| camera.project(end, query.size));
            Some(a?.0.distance(b?.0))
        });
        let Some((px, depth)) = camera.project(edge.point, query.size) else {
            return;
        };
        let distance = px.distance(query.cursor);
        if distance <= query.radius_px && seen.is_some_and(|length| length >= POINT) {
            found.push(((distance / SAME).round(), depth, px, edge));
        }
    };
    let entries = scene.entries().iter();
    let entries = entries.filter(|entry| {
        entry.item.solid()
            && !entry.item.unfinished
            && query.only_item.is_none_or(|id| id == entry.item.id)
    });
    for entry in entries {
        let (cursor, size, reach) = (query.cursor, query.size, query.radius_px);
        let is_near = |bounds| near_cursor(bounds, camera, cursor, size, reach);
        if !entry.world_bounds().is_some_and(is_near) {
            continue;
        }
        for line in &entry.item.mesh.edges {
            let [from, to] = line.as_slice() else {
                continue;
            };
            let [from, to] = [from, to].map(|end| entry.item.frame.point_to_world(*end));
            if let Some((a, b)) = clipped(scene.section(), from, to) {
                look(EdgeUnder {
                    item: Some(entry.item.id),
                    aid: None,
                    ends: [a, b],
                    point: closest_on_segment_to_ray(&ray, a, b).0,
                });
            }
        }
    }
    if query.only_item.is_none() {
        for near in scene.aids_near(camera, query.cursor, query.size, query.radius_px) {
            look(EdgeUnder {
                item: None,
                aid: Some(near.aid),
                ends: [near.a, near.b],
                point: near.nearest,
            });
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // At the outline of a part it is chance whether the line of sight still meets the part itself, so a pixel beside
    // the edge counts as well.
    // What hides one edge hides most of the others, and to ask one part costs little. So all of them can be looked at.
    let mut hiders: Vec<ItemId> = Vec::new();
    let mut hides = |px: DVec2, point: DVec3| {
        let size = query.size;
        let known = hiders.iter().filter_map(|id| scene.entry(*id));
        let is_known = |entry: &Entry| entry.hides(scene, camera, size, px, point);
        if known.into_iter().any(is_known) {
            return true;
        }
        let new = scene.hider(camera, size, px, point);
        hiders.extend(new);
        new.is_some()
    };
    let mut is_seen = |px: DVec2, edge: &EdgeUnder| {
        let [a, b] = edge.ends.map(|end| camera.project(end, query.size));
        let way = a.zip(b).map(|((a, _), (b, _))| (b - a).normalize_or_zero());
        let beside = way.unwrap_or_default().perp();
        let mut places = [px, px + beside, px - beside].into_iter();
        !query.respect_occlusion || places.any(|px| !hides(px, edge.point))
    };
    let mut found = found.into_iter();
    found
        .find(|(_, _, px, edge)| is_seen(*px, edge))
        .map(|(_, _, _, edge)| edge)
}

/// The face of an element under the pointer. Where the section cuts through an element there is none.
pub fn face_under(scene: &Scene, camera: &Camera, query: &SnapQuery) -> Option<Hit> {
    let hit = scene.pick_in(
        &scene.ray(camera, query.cursor, query.size),
        camera.projection,
    )?;
    let is_cut = |section: &Section| section.cut_plane(hit.face).is_some();
    let is_asked = query.only_item.is_none_or(|id| id == hit.item);
    (is_asked && !scene.section().is_some_and(is_cut)).then_some(hit)
}

/// Lights up an edge over the picture of the view that fills `rect`.
pub fn light_edge(
    painter: &egui::Painter,
    rect: egui::Rect,
    camera: &Camera,
    [a, b]: [DVec3; 2],
    stroke: egui::Stroke,
) {
    let size = DVec2::new(f64::from(rect.width()), f64::from(rect.height()));
    let Some(ends) = camera.before_the_eye(a, b) else {
        return;
    };
    let [a, b] = ends.map(|end| camera.project(end, size));
    if let (Some((a, _)), Some((b, _))) = (a, b) {
        let place = |at: DVec2| rect.min + egui::vec2(at.x as f32, at.y as f32);
        painter.line_segment([place(a), place(b)], stroke);
    }
}

/// The straight edges around the flat face that was met, as the section leaves them.
pub fn face_outline(scene: &Scene, hit: &Hit) -> Vec<[DVec3; 2]> {
    let Some(entry) = scene.entry(hit.item) else {
        return Vec::new();
    };
    let is_on = |point: DVec3| {
        let tolerance = 1e-6 * (1.0 + hit.point.length());
        (point - hit.point).dot(hit.normal).abs() < tolerance
    };
    let mut around = Vec::new();
    for line in &entry.item.mesh.edges {
        for pair in line.windows(2) {
            let [a, b] = pair else { continue };
            let [a, b] = [a, b].map(|end| entry.item.frame.point_to_world(*end));
            if is_on(a) && is_on(b) {
                let left = clipped(scene.section(), a, b);
                around.extend(left.map(|(a, b)| [a, b]));
            }
        }
    }
    around
}
