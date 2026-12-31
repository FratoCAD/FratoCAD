//! CPU picking. The ray is tested against each item's bounding box first.
//!
//! With a section, a ray counts from where it enters what is left. If the first face it then meets
//! is seen from inside, the ray came in through the body, and the cut face itself is the hit.

use frato_geom::{Aabb, DVec2, DVec3, Frame, Mesh};

use crate::aids::AidId;
use crate::camera::{Camera, Projection, Ray, corners};
use crate::notes::NoteId;
use crate::parts::PartId;
use crate::scene::{Bounds, Entry, ItemId, Scene};
use crate::section::Span;
use crate::shared::SAME;

/// What a ray hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub item: ItemId,
    /// The solid's face index (`Mesh::triangle_faces`), or [`FRONT_CUT`](crate::section::FRONT_CUT)
    /// or [`BACK_CUT`](crate::section::BACK_CUT) for a face made by the section.
    pub face: u32,
    pub point: DVec3,
    /// Unit normal of the triangle that was hit, in world space.
    pub normal: DVec3,
    /// Distance from the ray origin.
    pub distance: f64,
}

/// Ray against an axis-aligned box. Returns the entry distance (0 if the origin is inside).
pub fn ray_aabb(ray: &Ray, bounds: &Aabb) -> Option<f64> {
    let mut t_min = 0.0f64;
    let mut t_max = f64::INFINITY;
    for (o, d, lo, hi) in [
        (ray.origin.x, ray.dir.x, bounds.min.x, bounds.max.x),
        (ray.origin.y, ray.dir.y, bounds.min.y, bounds.max.y),
        (ray.origin.z, ray.dir.z, bounds.min.z, bounds.max.z),
    ] {
        if d.abs() < 1e-15 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let (a, b) = ((lo - o) / d, (hi - o) / d);
            t_min = t_min.max(a.min(b));
            t_max = t_max.min(a.max(b));
            if t_min > t_max {
                return None;
            }
        }
    }
    Some(t_min)
}

/// Möller-Trumbore, both sides. Returns the distance along the ray.
pub fn ray_triangle(ray: &Ray, a: DVec3, b: DVec3, c: DVec3) -> Option<f64> {
    let e1 = b - a;
    let e2 = c - a;
    let p = ray.dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-18 {
        return None;
    }
    let inv = 1.0 / det;
    let s = ray.origin - a;
    let u = s.dot(p) * inv;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = ray.dir.dot(q) * inv;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t >= 0.0).then_some(t)
}

fn vertex(mesh: &Mesh, index: u32) -> Option<DVec3> {
    mesh.positions.get(usize::try_from(index).ok()?).copied()
}

/// Where a ray meets a body.
struct Meeting {
    distance: f64,
    face: u32,
    normal: DVec3,
}

/// The nearest meeting of the ray with a body that is not farther than `limit`.
fn meet(
    (mesh, frame, bounds): (&Mesh, &Frame, &Bounds),
    ray: &Ray,
    span: &Span,
    scene: &Scene,
    limit: f64,
    projection: Projection,
) -> Option<Meeting> {
    let world_bounds = bounds.world.as_ref()?;
    if ray_aabb(ray, world_bounds)? > limit {
        return None;
    }
    let local = Ray {
        origin: frame.point_to_local(ray.origin),
        dir: frame.vector_to_local(ray.dir),
    };
    let local_bounds = bounds.local.as_ref()?;
    let first = ray_aabb(&local, local_bounds)?;
    if first > limit {
        return None;
    }
    if let Some(section) = scene.section()
        && section.hides(&corners(local_bounds).map(|corner| frame.point_to_world(corner)))
    {
        return None;
    }
    // Faces flush with the cutting plane count when they are seen from outside.
    // Measure into the item, not from the near plane of the whole view.
    let depth = match projection {
        Projection::Perspective => span.from.abs(),
        Projection::Parallel => (span.from - first).max(0.0),
    };
    let flush = 1e-6 * (1.0 + depth);
    let mut best: Option<(f64, usize, DVec3)> = None;
    for (index, [a, b, c]) in mesh.triangles.iter().enumerate() {
        let (Some(a), Some(b), Some(c)) = (vertex(mesh, *a), vertex(mesh, *b), vertex(mesh, *c))
        else {
            continue;
        };
        if let Some(t) = ray_triangle(&local, a, b, c)
            && best.is_none_or(|(bt, ..)| t < bt)
        {
            let normal = (b - a).cross(c - a);
            let from_inside = span.entered.is_some() && normal.dot(local.dir) > 0.0;
            let start = span.from + if from_inside { flush } else { -flush };
            if t >= start {
                best = Some((t, index, normal));
            }
        }
    }
    let (distance, index, normal) = best?;
    if let Some(face) = span.entered
        && normal.dot(local.dir) > 0.0
    {
        let normal = scene.section()?.cut_plane(face)?.normal;
        return (span.from <= limit).then_some(Meeting {
            distance: span.from,
            face,
            normal,
        });
    }
    let face = mesh
        .triangle_faces
        .get(index)
        .copied()
        .or_else(|| u32::try_from(index).ok())
        .unwrap_or(0);
    (distance <= limit && distance <= span.to).then(|| Meeting {
        distance,
        face,
        normal: frame.vector_to_world(normal).normalize_or_zero(),
    })
}

/// What the pointer can mean, each kind with ids of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Item(ItemId),
    Part(PartId),
    Aid(AidId),
    Marker(NoteId),
    Dimension(NoteId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TargetHit {
    pub target: Target,
    /// The place in the world that was met.
    pub point: DVec3,
}

/// How to look for a [`Target`].
#[derive(Debug, Clone, Copy)]
pub struct TargetQuery {
    pub cursor: DVec2,
    pub size: DVec2,
    /// How near the cursor must come to a line or point, in pixels.
    pub radius_px: f64,
    /// Lines behind solids do not count. Switch off where solids are see-through.
    pub respect_occlusion: bool,
}

/// How far along the ray something has to be to stand before this point.
pub(crate) fn before(camera: &Camera, ray: &Ray, point: DVec3) -> f64 {
    let along = (point - ray.origin).dot(ray.dir);
    // Moving the start of a parallel ray must not enlarge the occlusion tolerance.
    let depth = match camera.projection {
        Projection::Perspective => along,
        Projection::Parallel => camera.depth_of(point),
    };
    along - (2e-4 * depth.abs() + 1e-3)
}

impl Entry {
    /// Whether the item itself stands before a point that is seen at `px`.
    pub(crate) fn hides(
        &self,
        scene: &Scene,
        camera: &Camera,
        size: DVec2,
        px: DVec2,
        point: DVec3,
    ) -> bool {
        let ray = scene.ray(camera, px, size);
        let body = (&*self.item.mesh, &self.item.frame, &self.bounds);
        scene
            .span(&ray)
            .and_then(|span| {
                meet(
                    body,
                    &ray,
                    &span,
                    scene,
                    before(camera, &ray, point),
                    camera.projection,
                )
            })
            .is_some()
    }
}

impl Scene {
    /// The nearest visible hit along the ray. Ghosts and what the section takes away do not count.
    pub fn pick(&self, ray: &Ray) -> Option<Hit> {
        self.pick_in(ray, Projection::Perspective)
    }

    pub(crate) fn pick_in(&self, ray: &Ray, projection: Projection) -> Option<Hit> {
        let span = self.span(ray)?;
        let mut best: Option<(Hit, u8)> = None;
        for (entry, rank) in self.entries().iter().zip(self.ranks()) {
            if !entry.item.solid() {
                continue;
            }
            // Faces in the same plane are met at the same place, but for rounding. There the one
            // that is seen counts.
            let shared = |hit: &Hit| SAME / hit.normal.dot(ray.dir).abs().max(0.01);
            let limit = best.map_or(f64::INFINITY, |(hit, _)| hit.distance + shared(&hit));
            let body = (&*entry.item.mesh, &entry.item.frame, &entry.bounds);
            let Some(met) = meet(body, ray, &span, self, limit, projection) else {
                continue;
            };
            let hit = Hit {
                item: entry.item.id,
                face: met.face,
                point: ray.at(met.distance),
                normal: met.normal,
                distance: met.distance,
            };
            let better = best.is_none_or(|(before, before_rank)| {
                if (hit.distance - before.distance).abs() <= shared(&before) && *rank != before_rank
                {
                    *rank > before_rank
                } else {
                    hit.distance < before.distance
                }
            });
            if better {
                best = Some((hit, *rank));
            }
        }
        best.map(|(hit, _)| hit)
    }

    /// The nearest small part along the ray and its distance.
    pub fn pick_part(&self, ray: &Ray) -> Option<(PartId, f64)> {
        self.pick_part_in(ray, Projection::Perspective)
    }

    fn pick_part_in(&self, ray: &Ray, projection: Projection) -> Option<(PartId, f64)> {
        let span = self.span(ray)?;
        let mut best: Option<(PartId, f64)> = None;
        for placed in self.shown_parts() {
            let limit = best.map_or(f64::INFINITY, |(_, distance)| distance);
            let body = (&*placed.part.mesh, &placed.part.frame, &placed.bounds);
            if let Some(met) = meet(body, ray, &span, self, limit, projection)
                && met.distance < limit
            {
                best = Some((placed.part.id, met.distance));
            }
        }
        best
    }

    fn span(&self, ray: &Ray) -> Option<Span> {
        match self.section() {
            Some(section) => section.clip_ray(ray),
            None => Some(Span::WHOLE),
        }
    }

    /// The distances along a pick ray that remain after the active section.
    pub fn pick_span(&self, ray: &Ray) -> Option<[f64; 2]> {
        self.span(ray).map(|span| [span.from, span.to])
    }

    /// Whether an item stands before a point that is seen at `px`.
    pub(crate) fn hides(&self, camera: &Camera, size: DVec2, px: DVec2, point: DVec3) -> bool {
        self.hider(camera, size, px, point).is_some()
    }

    /// The item that stands before a point that is seen at `px`.
    pub(crate) fn hider(
        &self,
        camera: &Camera,
        size: DVec2,
        px: DVec2,
        point: DVec3,
    ) -> Option<ItemId> {
        let ray = self.ray(camera, px, size);
        let hit = self.pick_in(&ray, camera.projection)?;
        (hit.distance < before(camera, &ray, point)).then_some(hit.item)
    }

    /// What the pointer means: a note, then an aid that is not hidden, then the nearest solid. A
    /// small part wins against the element whose surface it shares.
    pub fn target(&self, camera: &Camera, query: &TargetQuery) -> Option<TargetHit> {
        let TargetQuery {
            cursor,
            size,
            radius_px,
            respect_occlusion,
        } = *query;
        if let Some(note) = crate::labels::note_at(self, camera, cursor, size, radius_px) {
            return Some(note);
        }
        let aids = self.aids_near(camera, cursor, size, radius_px);
        let aid = aids.iter().filter(|near| !near.locked).find(|near| {
            let px = camera.project(near.nearest, size).map(|(px, _)| px);
            !respect_occlusion || px.is_some_and(|px| !self.hides(camera, size, px, near.nearest))
        });
        if let Some(near) = aid {
            return Some(TargetHit {
                target: Target::Aid(near.aid),
                point: near.nearest,
            });
        }
        let ray = self.ray(camera, cursor, size);
        let item = self.pick_in(&ray, camera.projection);
        let reach = item.map_or(f64::INFINITY, |hit| match camera.projection {
            Projection::Perspective => hit.distance * (1.0 + 1e-6) + 1e-3,
            Projection::Parallel => hit.distance + 1e-6 * camera.depth_of(hit.point).abs() + 1e-3,
        });
        if let Some((part, distance)) = self
            .pick_part_in(&ray, camera.projection)
            .filter(|(_, d)| *d <= reach)
        {
            return Some(TargetHit {
                target: Target::Part(part),
                point: ray.at(distance),
            });
        }
        item.map(|hit| TargetHit {
            target: Target::Item(hit.item),
            point: hit.point,
        })
    }
}
