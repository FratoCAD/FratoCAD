//! What a pick reports: the element, the face, the nearest edge and the snap point nearest to the
//! cursor. The window uses the snap point as the active point (`from` of move, copy, cut).

use frato_geom::{DVec2, DVec3};

use crate::camera::Camera;
use crate::geometry::closest_on_segment_to_ray;
use crate::scene::{ItemId, Scene};
use crate::section::NO_FACE;
use crate::snapping::{Snap, SnapKinds, SnapQuery, snap};

/// One straight piece of an element's edge, in world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeRef {
    pub item: ItemId,
    /// Index into `Mesh::edges` and into that polyline's segments.
    pub line: usize,
    pub segment: usize,
    pub a: DVec3,
    pub b: DVec3,
    /// The point of the edge nearest to the cursor.
    pub nearest: DVec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickReport {
    pub item: ItemId,
    pub face: u32,
    /// Where the cursor ray met the element, or the point of it that was caught from beside it.
    pub point: DVec3,
    pub edge: Option<EdgeRef>,
    /// The snap point of this element nearest to the cursor, or the hit point as a face snap.
    pub snap: Option<Snap>,
    /// The corner of this element nearest to the cursor on the screen, where the click means one: when it
    /// chooses the element, and does not name a place on it by a double click.
    pub corner: Option<DVec3>,
    /// No point of the element counts yet: see [`SceneItem::unfinished`](crate::SceneItem).
    pub unfinished: bool,
}

impl PickReport {
    /// The point to use as reference: the corner, else the snap point, else the hit point.
    pub fn active_point(&self) -> DVec3 {
        let snapped = self.snap.map(|snap| snap.point);
        self.corner.or(snapped).unwrap_or(self.point)
    }
}

/// The item under the cursor with its nearest edge and nearest snap point of these kinds.
pub fn pick_report(
    scene: &Scene,
    camera: &Camera,
    cursor: DVec2,
    size: DVec2,
    radius_px: f64,
    kinds: SnapKinds,
) -> Option<PickReport> {
    let ray = scene.ray(camera, cursor, size);
    let hit = scene.pick_in(&ray, camera.projection)?;
    let entry = scene.entry(hit.item)?;
    let frame = &entry.item.frame;
    // Prefer the edges that lie in the plane of the hit triangle; curved faces have none.
    let on_face = |a: DVec3, b: DVec3| {
        let tolerance = 1e-6 * (1.0 + hit.point.length());
        (a - hit.point).dot(hit.normal).abs() < tolerance
            && (b - hit.point).dot(hit.normal).abs() < tolerance
    };
    let mut best: Option<(f64, EdgeRef)> = None;
    let mut best_on_face = false;
    for (line_index, line) in entry.item.mesh.edges.iter().enumerate() {
        for (segment, pair) in line.windows(2).enumerate() {
            let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let (a, b) = (frame.point_to_world(*a), frame.point_to_world(*b));
            let (nearest, _) = closest_on_segment_to_ray(&ray, a, b);
            let Some((px, _)) = camera.project(nearest, size) else {
                continue;
            };
            let d = px.distance(cursor);
            let flat = on_face(a, b);
            let better = match (flat, best_on_face) {
                (true, false) => true,
                (false, true) => false,
                _ => best.is_none_or(|(bd, _)| d < bd),
            };
            if better {
                best_on_face = flat;
                best = Some((
                    d,
                    EdgeRef {
                        item: hit.item,
                        line: line_index,
                        segment,
                        a,
                        b,
                        nearest,
                    },
                ));
            }
        }
    }
    let mut query = SnapQuery::new(cursor, size, radius_px);
    query.only_item = Some(hit.item);
    query.kinds = kinds;
    Some(PickReport {
        item: hit.item,
        face: hit.face,
        point: hit.point,
        edge: best.map(|(_, e)| e).filter(|_| !entry.item.unfinished),
        snap: snap(scene, camera, &query),
        corner: None,
        unfinished: entry.item.unfinished,
    })
}

/// The same for a cursor that is beside the item and has caught a point of it. The face is the one next
/// to that point, if there is one to be seen.
pub(crate) fn caught_report(
    camera: &Camera,
    scene: &Scene,
    cursor: DVec2,
    size: DVec2,
    caught: Snap,
) -> Option<PickReport> {
    let item = caught.item?;
    let (at, _) = camera.project(caught.point, size)?;
    let inwards = (at - cursor).normalize_or_zero();
    let mut hits = (1..=4).filter_map(|step| {
        let ray = scene.ray(camera, at + inwards * (0.5 * f64::from(step)), size);
        scene
            .pick_in(&ray, camera.projection)
            .filter(|hit| hit.item == item)
    });
    Some(PickReport {
        item,
        face: hits.next().map_or(NO_FACE, |hit| hit.face),
        point: caught.point,
        edge: None,
        snap: Some(caught),
        corner: None,
        unfinished: false,
    })
}
