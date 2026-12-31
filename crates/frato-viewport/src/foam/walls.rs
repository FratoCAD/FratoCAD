//! The faces that hold the foam, those near a lump alone. A scene has no search structure for triangles, so the ones
//! around a place are gathered once and kept.

use std::collections::HashMap;

use frato_geom::{Aabb, DVec3, Frame};

use crate::scene::Scene;
use crate::{Camera, Hit, Projection, Ray};

/// Most faces that one lump minds, the nearest ones.
const MOST_OF_LUMP: usize = 24;
/// Most faces of one region. No timber has that many in a place as small; it keeps a strange file from holding up.
const MOST_OF_REGION: usize = 1500;
/// More regions than this are gathered anew.
const MOST_REGIONS: usize = 600;

/// A triangle in the world.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wall {
    pub corners: [DVec3; 3],
    /// Of length 1.
    pub normal: DVec3,
}

impl Wall {
    fn new(corners: [DVec3; 3]) -> Option<Self> {
        let [a, b, c] = corners;
        let normal = (b - a).cross(c - a).try_normalize()?;
        corners
            .iter()
            .all(|p| p.is_finite())
            .then_some(Self { corners, normal })
    }

    /// The ground under a place: larger than anything that a lump there could reach.
    pub fn ground(under: DVec3, reach: f64) -> Self {
        let far = 100.0 * reach.max(1.0);
        let at = |x: f64, y: f64| DVec3::new(under.x + x * far, under.y + y * far, 0.0);
        Self {
            corners: [at(-1.0, -1.0), at(3.0, -1.0), at(-1.0, 3.0)],
            normal: DVec3::Z,
        }
    }

    /// How far a place lies before the face, negative behind it.
    pub fn height(&self, at: DVec3) -> f64 {
        let [a, ..] = self.corners;
        (at - a).dot(self.normal)
    }

    /// Whether the way from one place to another goes through it.
    pub fn parts(&self, from: DVec3, to: DVec3) -> bool {
        let (one, other) = (self.height(from), self.height(to));
        if (one > 0.0) == (other > 0.0) {
            return false;
        }
        let meets = from + (to - from) * (one / (one - other));
        let [a, b, c] = self.corners;
        let is_left = |a: DVec3, b: DVec3| (b - a).cross(meets - a).dot(self.normal) >= -1e-9;
        is_left(a, b) && is_left(b, c) && is_left(c, a)
    }

    /// The place on it that is nearest to another one.
    pub fn nearest(&self, to: DVec3) -> DVec3 {
        let [a, b, c] = self.corners;
        let flat = to - self.normal * self.height(to);
        let mut best = (f64::INFINITY, flat);
        let mut is_inside = true;
        for (a, b) in [(a, b), (b, c), (c, a)] {
            let side = b - a;
            if side.cross(flat - a).dot(self.normal) >= 0.0 {
                continue;
            }
            is_inside = false;
            let share = ((flat - a).dot(side) / side.length_squared()).clamp(0.0, 1.0);
            let on = a + side * share;
            let far = on.distance_squared(flat);
            if far < best.0 {
                best = (far, on);
            }
        }
        if is_inside { flat } else { best.1 }
    }

    fn bounds(&self) -> Aabb {
        let [a, b, c] = self.corners;
        Aabb {
            min: a.min(b).min(c),
            max: a.max(b).max(c),
        }
    }
}

fn overlap(a: &Aabb, b: &Aabb) -> bool {
    a.min.cmple(b.max).all() && b.min.cmple(a.max).all()
}

type Region = (u64, [i64; 3]);

/// What was gathered so far.
#[derive(Default)]
pub(super) struct Walls {
    regions: HashMap<Region, Vec<Wall>>,
    /// Of the scene they are from.
    revision: u64,
}

impl Walls {
    /// The faces that are nearer than `reach` to a place.
    pub fn around(&mut self, scene: &Scene, at: DVec3, reach: f64) -> Vec<Wall> {
        if self.revision != scene.revision() || self.regions.len() > MOST_REGIONS {
            self.regions.clear();
            self.revision = scene.revision();
        }
        // Regions in steps of two, so that lumps of a kind share theirs.
        let side = (4.0 * reach.max(1.0)).log2().ceil().exp2();
        let place = (at / side).floor();
        let key = (side.to_bits(), place.to_array().map(|c| c as i64));
        let region = self.regions.entry(key).or_insert_with(|| {
            let least = place * side - DVec3::splat(side * 0.25);
            gather(
                scene,
                &Aabb {
                    min: least,
                    max: least + DVec3::splat(side * 1.5),
                },
            )
        });
        let mut near: Vec<(f64, Wall)> = region
            .iter()
            .filter(|wall| wall.height(at).abs() < reach)
            .map(|wall| (wall.nearest(at).distance_squared(at), *wall))
            .filter(|(far, _)| *far < reach * reach)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(MOST_OF_LUMP);
        near.into_iter().map(|(_, wall)| wall).collect()
    }
}

/// A box in the space of an element around a box of the world.
fn own_box(frame: &Frame, room: &Aabb) -> Aabb {
    let middle = frame.point_to_local(room.centre());
    let half = (room.max - room.min) * 0.5;
    let far = DVec3::splat(half.length());
    Aabb {
        min: middle - far,
        max: middle + far,
    }
}

/// All faces that reach into a box, of what is seen and solid.
fn gather(scene: &Scene, room: &Aabb) -> Vec<Wall> {
    let mut found = Vec::new();
    let solid = scene.entries().iter().filter(|entry| entry.item.solid());
    for entry in solid {
        if !entry.world_bounds().is_some_and(|own| overlap(own, room)) {
            continue;
        }
        let (mesh, frame) = (&entry.item.mesh, &entry.item.frame);
        // Most faces of a large mesh are far away, and in its own space that is found out quickly.
        let near = own_box(frame, room);
        let corner = |index: u32| mesh.positions.get(usize::try_from(index).ok()?).copied();
        for triangle in &mesh.triangles {
            if let [Some(a), Some(b), Some(c)] = triangle.map(corner)
                && a.min(b).min(c).cmple(near.max).all()
                && a.max(b).max(c).cmpge(near.min).all()
                && let Some(wall) = Wall::new([a, b, c].map(|at| frame.point_to_world(at)))
                && overlap(&wall.bounds(), room)
            {
                found.push(wall);
            }
        }
    }
    if found.len() > MOST_OF_REGION {
        let area = |wall: &Wall| {
            let [a, b, c] = wall.corners;
            (b - a).cross(c - a).length_squared()
        };
        found.sort_by(|a, b| area(b).total_cmp(&area(a)));
        found.truncate(MOST_OF_REGION);
    }
    found
}

/// Where the tube points to on the model or on the ground, with the normal towards the eye. The last one says whether
/// it is the ground. Nothing in the sky.
pub(super) fn meet(scene: &Scene, camera: &Camera, ray: &Ray) -> Option<(DVec3, DVec3, bool)> {
    /// Whatever is farther away than this is sky, in millimetres.
    const SKY: f64 = 3e6;
    if !(ray.origin.is_finite() && ray.dir.is_finite()) {
        return None;
    }
    let ground = (ray.origin.z > 0.0 && ray.dir.z < -1e-6)
        .then(|| (-ray.origin.z / ray.dir.z, DVec3::Z, true));
    let model = scene.pick_in(ray, camera.projection).map(|hit: Hit| {
        let against = hit.normal.dot(ray.dir) > 0.0;
        let normal = if against { -hit.normal } else { hit.normal };
        (hit.distance, normal, false)
    });
    let near = |a: &(f64, DVec3, bool), b: &(f64, DVec3, bool)| a.0.total_cmp(&b.0);
    let (far, normal, is_ground) = model.into_iter().chain(ground).min_by(near)?;
    let at = ray.origin + ray.dir * far;
    let depth = match camera.projection {
        Projection::Perspective => far,
        Projection::Parallel => camera.depth_of(at),
    };
    let is_near = depth < SKY || !is_ground;
    (is_near && at.is_finite()).then_some((at, normal, is_ground))
}
