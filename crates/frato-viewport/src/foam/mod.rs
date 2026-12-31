//! Building foam: comes out of a tube at the place the pointer means, goes on growing, fills what is open and
//! becomes hard. It belongs to the view alone. The scene does not know it, so nothing that asks the scene does.

mod matter;
mod surface;
mod walls;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

use frato_geom::{Aabb, DVec2, DVec3};

use crate::camera::{Camera, Projection};
use crate::scene::Scene;
use matter::{Lump, STEP, chance};
pub(crate) use surface::{FoamVertex, Key, Patch};
use surface::{Surface, felt};
use walls::Walls;

/// Steps of time that one picture makes up for. After a longer pause the foam goes on where it was.
const MOST_STEPS: u32 = 6;
/// Lumps a second where the tube stands still.
const RATE: f64 = 60.0;
/// Width of a fresh bead, in points and in millimetres.
const BEAD: f64 = 15.0;
const LEAST_BEAD: f64 = 8.0;
const MOST_BEAD: f64 = 400.0;
/// From lump to lump along a bead, in fresh radii.
const SPACING: f64 = 1.05;
/// Most lumps that one step of time lays along the way of the pointer.
const MOST_AT_ONCE: usize = 14;
/// Most searches through the model for one picture. Every step of it needs one; lumps between two of them are laid
/// from one place to the other.
const MOST_SEARCHES: usize = 14;
/// What a can holds, and how much of the surface is kept.
const MOST_LUMPS: usize = 4000;
const MOST_BLOCKS: usize = 1500;

/// The tube: where it points to in the view.
#[derive(Debug, Clone, Copy)]
pub struct Nozzle<'a> {
    pub camera: &'a Camera,
    /// Of the view, and the place in it, in points.
    pub size: DVec2,
    pub at: DVec2,
}

/// What came out of a can.
pub struct Foam {
    /// No two have the same.
    serial: u64,
    lumps: Vec<Lump>,
    /// How each lump was when the worker heard of it last.
    shown: Vec<Shown>,
    walls: Walls,
    /// Where the tube pointed to at the end of the last step, and what it met there.
    aim: Option<(DVec2, Option<Aim>)>,
    /// Parts of a lump that are still in the tube, and of a step that are not over.
    due: f64,
    left: f64,
    /// Where the places of the surface count from.
    origin: Option<DVec3>,
    patches: HashMap<Key, Patch>,
    /// Those that are new since somebody asked.
    news: HashSet<Key>,
    revision: u64,
    worker: Option<Worker>,
    is_working: bool,
    is_empty: bool,
}

/// How a lump looks.
struct Shown {
    at: DVec3,
    radius: f64,
    hardness: f64,
}

/// Lumps that look different now, by their numbers, and the origin of the foam.
struct Change {
    origin: DVec3,
    lumps: Vec<(usize, Lump)>,
}

/// Works out the surface beside the window.
struct Worker {
    changes: Sender<Change>,
    done: Receiver<Vec<(Key, Patch)>>,
}

impl Worker {
    /// Ends as soon as nobody has work for it any more.
    fn start() -> Option<Self> {
        let (changes, todo) = channel::<Change>();
        let (made, done) = channel();
        let work = move || {
            let mut surface = Surface::default();
            while let Ok(Change { origin, lumps }) = todo.recv() {
                if made.send(surface.follow(lumps, origin)).is_err() {
                    break;
                }
            }
        };
        let thread = std::thread::Builder::new().name("frato-foam".into());
        thread.spawn(work).ok()?;
        Some(Self { changes, done })
    }
}

impl Default for Foam {
    fn default() -> Self {
        Self::new()
    }
}

impl Foam {
    pub fn new() -> Self {
        static SERIALS: AtomicU64 = AtomicU64::new(1);
        Self {
            serial: SERIALS.fetch_add(1, Ordering::Relaxed),
            lumps: Vec::new(),
            shown: Vec::new(),
            walls: Walls::default(),
            aim: None,
            due: 1.0,
            left: 0.0,
            origin: None,
            patches: HashMap::new(),
            news: HashSet::new(),
            revision: 1,
            worker: None,
            is_working: false,
            is_empty: false,
        }
    }

    /// Lets time go by, in seconds, with the tube open at a place or closed.
    pub fn advance(&mut self, scene: &Scene, seconds: f64, nozzle: Option<&Nozzle<'_>>) {
        let seconds = if seconds.is_finite() { seconds } else { 0.0 };
        self.left += seconds.clamp(0.0, STEP * f64::from(MOST_STEPS));
        let steps = ((self.left / STEP + 1e-6).floor() as u32).min(MOST_STEPS);
        self.left = (self.left - f64::from(steps) * STEP).clamp(0.0, STEP);
        if nozzle.is_none() {
            self.aim = None;
            self.due = 1.0;
        }
        let from = self.aim.map(|(from, _)| from);
        let mut searches = MOST_SEARCHES;
        for step in 1..=steps {
            if let Some(nozzle) = nozzle {
                let from = from.unwrap_or(nozzle.at);
                let share = f64::from(step) / f64::from(steps);
                let at = from + (nozzle.at - from) * share;
                let most = searches.div_ceil((steps - step + 1) as usize);
                let done = self.spray(scene, &Nozzle { at, ..*nozzle }, most);
                searches = searches.saturating_sub(done);
            }
            if self.lumps.iter().any(|lump| !lump.is_hard) {
                self.teach(scene);
                matter::step(&mut self.lumps);
            }
        }
        self.renew();
    }

    /// Whether nothing moves any more and the surface shows it all.
    pub fn is_at_rest(&self) -> bool {
        !self.is_working && self.lumps.iter().all(|lump| lump.is_hard) && self.is_shown()
    }

    /// Whether the can has nothing left.
    pub fn is_empty(&self) -> bool {
        self.is_empty
    }

    /// The volume inside the surface, in cubic millimetres.
    pub fn volume(&self) -> f64 {
        self.patches.values().map(|patch| patch.volume).sum()
    }

    /// All corners of the surface, in the world.
    pub fn corners(&self) -> impl Iterator<Item = DVec3> {
        let origin = self.origin.unwrap_or_default();
        let vertices = self.patches.values().flat_map(|patch| &patch.vertices);
        vertices.map(move |vertex| origin + DVec3::from(vertex.pos.map(f64::from)))
    }

    /// Waits until the surface shows the lumps as they are now.
    pub fn finish(&mut self) {
        // What is being made now, and what has changed since then.
        for _ in 0..2 {
            if self.is_working {
                let made = self.worker.as_ref().and_then(|own| own.done.recv().ok());
                self.take(made);
            }
            self.renew();
        }
    }

    /// Changes with everything that can be seen of it.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    pub(crate) fn origin(&self) -> DVec3 {
        self.origin.unwrap_or_default()
    }

    pub(crate) fn patches(&self) -> &HashMap<Key, Patch> {
        &self.patches
    }

    /// The blocks that changed since the last call.
    pub(crate) fn news(&mut self) -> HashSet<Key> {
        std::mem::take(&mut self.news)
    }

    /// A box around all of it.
    pub(crate) fn bounds(&self) -> Option<Aabb> {
        let boxes = self.lumps.iter().map(|lump| {
            let far = DVec3::splat(felt(lump.radius));
            Aabb {
                min: lump.at - far,
                max: lump.at + far,
            }
        });
        boxes.reduce(|all, one| all.union(&one))
    }

    /// One step of time with the tube open. Gives back how often it searched the model, `most` times or less.
    fn spray(&mut self, scene: &Scene, nozzle: &Nozzle<'_>, most: usize) -> usize {
        if !nozzle.at.is_finite() {
            self.aim = None;
            return 0;
        }
        self.due += RATE * STEP;
        let aim = self.meet(scene, nozzle);
        let last = self.aim.replace((nozzle.at, aim));
        let (from, mut before) = last.unwrap_or((nozzle.at, None));
        let Some(aim) = aim else {
            self.due = 1.0;
            return 1;
        };
        // Moved fast, the tube leaves lumps along its way, thinner ones the faster it goes.
        let spacing = SPACING * aim.radius / aim.scale;
        let way = from.distance(nozzle.at) / spacing;
        self.due = self.due.max(self.due.fract() + way);
        let thin = (RATE * STEP / way.max(1e-9)).sqrt().clamp(0.72, 1.0);
        let count = (self.due.floor() as usize).min(MOST_AT_ONCE);
        self.due -= self.due.floor();
        let searches = count.min(most).max(1);
        let far = from.distance(nozzle.at) / searches as f64;
        let mut laid = 0;
        for search in 1..=searches {
            let at = from + (nozzle.at - from) * (search as f64 / searches as f64);
            let place = if search == searches {
                Some(aim)
            } else {
                self.meet(scene, &Nozzle { at, ..*nozzle })
            };
            let due = count * search / searches - laid;
            for number in 1..=due {
                let place = if number == due {
                    place
                } else {
                    let share = number as f64 / due as f64;
                    let ends = before.as_ref().zip(place.as_ref());
                    ends.and_then(|(from, to)| from.on_the_way(to, share, far))
                };
                if let Some(place) = place {
                    self.drop(scene, &place, thin);
                }
            }
            laid += due;
            before = place;
        }
        searches
    }

    /// The place that the tube points to: on the foam, on the model or on the ground.
    fn meet(&self, scene: &Scene, nozzle: &Nozzle<'_>) -> Option<Aim> {
        let camera = nozzle.camera;
        let bounds = (camera.projection == Projection::Parallel)
            .then(|| {
                scene
                    .extent()
                    .into_iter()
                    .chain(self.bounds())
                    .reduce(|a, b| a.union(&b))
            })
            .flatten();
        let ray = camera.ray_in(nozzle.at, nozzle.size, bounds.as_ref());
        let across = (camera.projection == Projection::Parallel)
            .then(|| camera.point_on_target_plane(nozzle.at, nozzle.size));
        let model = walls::meet(scene, camera, &ray);
        let reach = model.map_or(f64::INFINITY, |(at, ..)| (at - ray.origin).dot(ray.dir));
        let foam = self.lumps.iter().filter_map(|lump| {
            let to = lump.at - ray.origin;
            let along = to.dot(ray.dir);
            let beside = across.map_or_else(
                || to.length_squared() - along * along,
                |at| (lump.at - at).cross(ray.dir).length_squared(),
            );
            let radius = 1.05 * lump.radius;
            let deep = (radius * radius - beside).max(0.0).sqrt();
            let is_met = beside < radius * radius && along > deep && along - deep < reach;
            let is_seen = is_met && scene.keeps(lump.at);
            is_seen.then_some((along - deep, lump))
        });
        let foam = foam.min_by(|a, b| a.0.total_cmp(&b.0));
        let at = match (&foam, model) {
            (Some((far, _)), _) => ray.origin + ray.dir * *far,
            (None, Some((at, ..))) => at,
            (None, None) => return None,
        };
        let depth = nozzle.camera.depth_of(at);
        let scale = nozzle.camera.pixel_size_at_depth(depth, nozzle.size.y);
        let bead = (BEAD * scale).clamp(LEAST_BEAD, MOST_BEAD);
        if !(bead.is_finite() && at.is_finite() && scale > 0.0) {
            return None;
        }
        let radius = bead * 0.5;
        Some(match (foam, model) {
            // New foam comes into the old one and drives it apart, as long as that is soft.
            (Some((_, lump)), _) => Aim {
                at: if lump.is_hard { at } else { lump.at },
                normal: if lump.is_hard { -ray.dir } else { DVec3::ZERO },
                on_ground: lump.on_ground,
                radius,
                scale,
            },
            (None, model) => Aim {
                at,
                normal: model.map_or(DVec3::Z, |(_, normal, _)| normal),
                on_ground: model.is_some_and(|(.., is_ground)| is_ground),
                radius,
                scale,
            },
        })
    }

    fn drop(&mut self, scene: &Scene, aim: &Aim, thin: f64) {
        if self.is_empty || self.lumps.len() >= MOST_LUMPS || self.patches.len() >= MOST_BLOCKS {
            self.is_empty = true;
            return;
        }
        let number = self.lumps.len() as u64;
        let radius = aim.radius * thin;
        let aside = |which| (chance(number, which) - 0.5) * 0.5 * radius;
        let aside = DVec3::new(aside(6), aside(7), aside(8));
        let start = aim.at + aim.normal * radius * 0.05;
        let mut lump = Lump::new(number, start, radius, aim.on_ground);
        lump.learn(self.walls.around(scene, start, lump.reach()));
        // Off the board as far as there is room.
        for by in [aim.normal * radius * 0.5, aside] {
            if !lump.is_parted(lump.at + by) {
                lump.at += by;
            }
        }
        self.origin.get_or_insert_with(|| aim.at.round());
        self.lumps.push(lump);
    }

    /// Tells the soft lumps which boards are near them now.
    fn teach(&mut self, scene: &Scene) {
        for lump in self.lumps.iter_mut().filter(|lump| !lump.is_hard) {
            if lump.is_lost() {
                lump.learn(self.walls.around(scene, lump.at, lump.reach()));
            }
        }
    }

    /// Whether every lump is shown as it is.
    fn is_shown(&self) -> bool {
        self.lumps.len() == self.shown.len()
            && self
                .lumps
                .iter()
                .zip(&self.shown)
                .all(|(lump, shown)| !shown.is_old(lump))
    }

    /// The surface follows the lumps beside the window, one piece of work after the other.
    fn renew(&mut self) {
        if self.is_working {
            let made = match self.worker.as_ref().map(|worker| worker.done.try_recv()) {
                Some(Err(TryRecvError::Empty)) => return,
                Some(Ok(made)) => Some(made),
                _ => None,
            };
            self.take(made);
        }
        let Some(origin) = self.origin else {
            return;
        };
        let mut lumps = Vec::new();
        for (number, lump) in self.lumps.iter().enumerate() {
            match self.shown.get_mut(number) {
                Some(shown) if !shown.is_old(lump) => continue,
                Some(shown) => *shown = Shown::of(lump),
                None => self.shown.push(Shown::of(lump)),
            }
            lumps.push((number, lump.clone()));
        }
        if lumps.is_empty() {
            return;
        }
        if self.worker.is_none() {
            self.worker = Worker::start();
        }
        let change = Change { origin, lumps };
        let worker = self.worker.as_ref();
        if worker.is_some_and(|worker| worker.changes.send(change).is_ok()) {
            self.is_working = true;
        } else {
            self.give_up();
        }
    }

    /// Without a thread for its surface or a way to draw it there is no foam.
    pub(crate) fn give_up(&mut self) {
        self.is_working = false;
        self.worker = None;
        self.is_empty = true;
        self.lumps.clear();
        self.shown.clear();
        self.accept(Vec::new());
        self.news.extend(self.patches.drain().map(|(key, _)| key));
    }

    /// Whether there is none and will be none.
    pub(crate) fn is_given_up(&self) -> bool {
        self.is_empty && self.lumps.is_empty()
    }

    fn take(&mut self, made: Option<Vec<(Key, Patch)>>) {
        self.is_working = false;
        match made {
            Some(made) => self.accept(made),
            None => self.give_up(),
        }
    }

    fn accept(&mut self, made: Vec<(Key, Patch)>) {
        self.revision += 1;
        for (key, patch) in made {
            self.news.insert(key);
            if patch.indices.is_empty() {
                self.patches.remove(&key);
            } else {
                self.patches.insert(key, patch);
            }
        }
    }
}

/// A place for new foam.
#[derive(Clone, Copy)]
struct Aim {
    at: DVec3,
    normal: DVec3,
    on_ground: bool,
    /// Of a fresh lump.
    radius: f64,
    /// Millimetres for a point there.
    scale: f64,
}

impl Aim {
    /// A place between two that are so many points apart in the view, if the same face goes on from one to the other.
    fn on_the_way(&self, to: &Self, share: f64, points: f64) -> Option<Self> {
        /// A face that is seen as slanting as this is still taken for one.
        const SLANT: f64 = 4.0;
        // Soft foam has no such direction.
        let is_soft = [self.normal, to.normal].contains(&DVec3::ZERO);
        let turns = !is_soft && self.normal.dot(to.normal) < 0.9;
        let is_far = self.at.distance(to.at) > SLANT * points * to.scale;
        (!turns && !is_far).then_some(Self {
            at: self.at.lerp(to.at, share),
            ..*to
        })
    }
}

impl Shown {
    fn of(lump: &Lump) -> Self {
        Self {
            at: lump.at,
            radius: lump.radius,
            hardness: lump.hardness(),
        }
    }

    /// Whether the lump has changed by something that can be seen.
    fn is_old(&self, lump: &Lump) -> bool {
        let little = 0.004 * lump.radius;
        (lump.radius - self.radius).abs() > little
            || lump.at.distance_squared(self.at) > little * little
            || (lump.hardness() - self.hardness).abs() > 0.01
    }
}

#[cfg(test)]
mod tests {
    use frato_geom::{Frame, Mesh};
    use std::sync::Arc;

    use super::*;
    use crate::primitives::box_mesh;
    use crate::{
        PointInput, SceneItem, Section, SnapKind, SnapKinds, StandardView, TargetQuery, WorkPlane,
        resolve_point,
    };

    enum Example {
        Section,
        Plane,
        Foam,
    }

    fn cube() -> Arc<Mesh> {
        Arc::new(box_mesh(DVec3::ZERO, DVec3::splat(100.0)))
    }

    fn frame(x: f64) -> Frame {
        Frame::new(DVec3::X * x, DVec3::X, DVec3::Y).unwrap()
    }

    #[test]
    fn distant_items_do_not_change_parallel_hits() {
        let size = DVec2::new(1000.0, 800.0);
        let cursor = size * 0.5;
        for (distance, remote, example, expected) in [
            (300.0, 1_000_000.0, Example::Section, 100.0),
            (1000.0, 10_000.0, Example::Plane, 5000.0),
            (300.0, 900_000_000.0, Example::Foam, 0.0),
        ] {
            let mut scene = Scene::new();
            let mut camera = Camera {
                distance,
                projection: Projection::Parallel,
                ..Camera::default()
            };
            camera.set_view(StandardView::Top);
            if matches!(example, Example::Section) {
                let mesh = Arc::new(box_mesh(
                    DVec3::new(-100.0, -100.0, 0.0),
                    DVec3::new(100.0, 100.0, 100.5),
                ));
                scene.insert(SceneItem::new(1, mesh, Frame::WORLD, [1.0; 3]));
                scene.set_section(Section::new(DVec3::Z * 100.0, DVec3::Z));
            }
            for distant in [false, true] {
                if distant {
                    scene.insert(SceneItem::new(2, cube(), frame(remote), [1.0; 3]));
                }
                let point = match example {
                    Example::Section => {
                        // The top face at 100.5 was removed, leaving the cut face at 100.
                        scene
                            .target(
                                &camera,
                                &TargetQuery {
                                    cursor,
                                    size,
                                    radius_px: 4.0,
                                    respect_occlusion: true,
                                },
                            )
                            .unwrap()
                            .point
                    }
                    Example::Plane => {
                        // The centre click has x = y = 0, so x + z = 5000 gives z = 5000.
                        let plane =
                            WorkPlane::new(DVec3::Z * 5000.0, DVec3::Y, DVec3::X + DVec3::Z);
                        let snap_kinds = SnapKind::PRIORITY
                            .into_iter()
                            .fold(SnapKinds::ALL, SnapKinds::without);
                        let input = PointInput {
                            plane,
                            snap_kinds,
                            ..PointInput::default()
                        };
                        resolve_point(&scene, &camera, size, cursor, &input).point
                    }
                    Example::Foam => {
                        // A bead of radius 4 at z=20, 6 mm off-axis, misses (36 > 4.2 squared).
                        // A missed bead leaves the ground under the nozzle as the hit.
                        let mut foam = Foam::new();
                        foam.lumps
                            .push(Lump::new(1, DVec3::new(6.0, 0.0, 20.0), 8.0, false));
                        foam.meet(
                            &scene,
                            &Nozzle {
                                camera: &camera,
                                size,
                                at: cursor,
                            },
                        )
                        .unwrap()
                        .at
                    }
                };
                assert!(
                    (point - DVec3::Z * expected).length() < 1e-8,
                    "{point:?} {distant}"
                );
            }
        }
    }
}
