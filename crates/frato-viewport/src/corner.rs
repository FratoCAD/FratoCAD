//! The corner of an element that a click means.

use frato_geom::{Aabb, DVec2, DVec3};

use crate::camera::{Camera, Ray};
use crate::geometry::closest_on_segment_to_ray;
use crate::scene::{Entry, ItemId, Scene};

/// Corners this near to each other on the screen are one place, in pixels: the one before the others counts.
const SAME_PLACE: f64 = 0.5;
/// A corner of the face that was clicked is meant before one that is nearer by no more than this, in pixels.
const ON_FACE: f64 = 12.0;
/// So much of the width and height of a round timber the edge of its end takes in, and that of a bore never does.
const WHOLE: f64 = 0.9;

/// The corner of the finished body of an element that is nearest to the cursor on the screen, or the
/// nearest point of the ends of a round one: a middle, or a place on the edge. How far away it is does not matter.
/// Of corners that are nearly as near, one of the face under the cursor is meant.
/// `sees_through` also takes corners that the element itself hides.
pub(crate) fn nearest_corner(
    scene: &Scene,
    camera: &Camera,
    (cursor, size): (DVec2, DVec2),
    item: ItemId,
    sees_through: bool,
) -> Option<DVec3> {
    let entry = scene.entry(item)?;
    let on_screen = |point: DVec3| {
        let (px, depth) = camera.project(point, size)?;
        let distance = px.distance(cursor);
        (distance.is_finite() && scene.keeps(point)).then_some((distance, depth, px, point))
    };
    let ray = scene.ray(camera, cursor, size);
    let mut corners: Vec<_> = places(entry, &ray, camera, cursor, size)
        .into_iter()
        .filter_map(on_screen)
        .collect();
    corners.sort_by(|a, b| a.0.total_cmp(&b.0));
    let is_seen = |(_, _, px, point): &(f64, f64, DVec2, DVec3)| {
        !entry.hides(scene, camera, size, *px, *point)
    };
    let first = corners
        .iter()
        .position(|corner| sees_through || is_seen(corner))
        .unwrap_or(0);
    let nearest = corners.get(first)?;
    let hit = scene.pick_in(&ray, camera.projection);
    let on_face = hit.filter(|hit| hit.item == item).and_then(|hit| {
        let near = corners.iter().skip(first);
        let mut near = near.take_while(|corner| corner.0 <= nearest.0 + ON_FACE);
        near.find(|corner| {
            let tolerance = 1e-6 * (1.0 + hit.point.length());
            (corner.3 - hit.point).dot(hit.normal).abs() < tolerance
                && (sees_through || is_seen(corner))
        })
    });
    if let Some(corner) = on_face {
        return Some(corner.3);
    }
    corners
        .iter()
        .skip(first)
        .take_while(|corner| corner.0 <= nearest.0 + SAME_PLACE)
        .filter(|corner| corner.2.distance(nearest.2) <= SAME_PLACE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|corner| corner.3)
}

/// Where the edges end, and of the ends of a round timber the middle and the place next to the cursor.
fn places(entry: &Entry, ray: &Ray, camera: &Camera, cursor: DVec2, size: DVec2) -> Vec<DVec3> {
    let frame = &entry.item.frame;
    let mut places = Vec::new();
    for line in &entry.item.mesh.edges {
        let (Some(first), Some(last)) = (line.first(), line.last()) else {
            continue;
        };
        if first.distance(*last) > 1e-6 * (1.0 + first.length()) {
            places.extend([frame.point_to_world(*first), frame.point_to_world(*last)]);
            continue;
        }
        let Some(around) = Aabb::around(line.iter().copied()) else {
            continue;
        };
        let is_end = entry.local_bounds().is_some_and(|whole| {
            let (whole, end) = (whole.size(), around.size());
            end.y >= WHOLE * whole.y && end.z >= WHOLE * whole.z
        });
        if !is_end {
            continue;
        }
        let middle = frame.point_to_world(around.centre());
        places.push(middle);
        let world: Vec<DVec3> = line.iter().map(|p| frame.point_to_world(*p)).collect();
        let nearest = world.windows(2).filter_map(|pair| {
            let (a, b) = (*pair.first()?, *pair.get(1)?);
            let (on_line, _) = closest_on_segment_to_ray(ray, a, b);
            let (px, _) = camera.project(on_line, size)?;
            // The edge is drawn with straight pieces; the timber is round between them, too.
            let share = a.distance(on_line) / a.distance(b).max(1e-9);
            let (from, to) = (a.distance(middle), b.distance(middle));
            let out = (on_line - middle).normalize_or_zero() * (from + (to - from) * share);
            Some((px.distance(cursor), middle + out))
        });
        places.extend(
            nearest
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, place)| place),
        );
    }
    places
}
