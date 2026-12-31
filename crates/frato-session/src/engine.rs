//! Background evaluation: planning the parts of a document and building their solids on worker
//! threads, with a cache keyed by the content of each part in its local frame.
//!
//! The session thread never waits for geometry unless a caller asks it to (`wait_idle`, lists,
//! STEP). `Engine::request` hands a snapshot of the document to a planner thread, which turns the
//! model into parts and cache keys. `Engine::poll` collects what arrived, queues solids that are
//! not in the cache yet, and reports whether anything visible changed.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash, Hasher};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use frato_command::Message;
use frato_geom::{Aabb, Brep, DVec3, Frame, Mesh};
use frato_lists::written;
use frato_timber::{ElementId, IssueKind, JointId, Kind, Part};

use crate::carved::Carved;
use crate::checks::{guarded, parallel};
use crate::doc::Doc;
use crate::geometry::{Evaluated, Geometry, GeometryError};
use crate::hardware::{FastenerItem, Hole, Meshes, blank_mesh, holes};
use crate::insulation::around;

/// The content of a part in its local frame: blank and cuts, with no ids. The text is long and looked up all the
/// time, so its hash is made once.
#[derive(Debug, Clone)]
pub(crate) struct Key {
    hash: u64,
    text: Arc<str>,
}

impl Key {
    fn new(text: String) -> Self {
        Self {
            hash: BuildHasherDefault::<DefaultHasher>::default().hash_one(&text),
            text: Arc::from(text),
        }
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        let is_equal = || self.hash == other.hash && self.text == other.text;
        Arc::ptr_eq(&self.text, &other.text) || is_equal()
    }
}

impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// How long a blocking wait lets a silent worker go before it gives up.
const PATIENCE: Duration = Duration::from_secs(600);

/// Lengths of the kernel that differ from drawn ones by less are the same, in mm.
pub(crate) const ROUNDING: f64 = 1e-3;

pub(crate) struct PlannedPart {
    pub id: ElementId,
    /// The box around its blank in the world; none for a body from another program.
    pub around: Option<Aabb>,
    pub part: Arc<Part>,
    pub key: Key,
}

/// The parts of one document state, in element id order.
pub(crate) struct Plan {
    pub generation: u64,
    pub parts: Vec<PlannedPart>,
    pub index: HashMap<ElementId, usize>,
    /// What each joint reports, from the model's own evaluation.
    pub issues: BTreeMap<JointId, Vec<IssueKind>>,
    pub fasteners: Vec<FastenerItem>,
    /// The holes of joints in which nothing sits.
    pub holes: Vec<Hole>,
    pub empty_pegs: Vec<Message>,
}

impl Plan {
    pub fn part(&self, id: ElementId) -> Option<&PlannedPart> {
        self.index.get(&id).and_then(|i| self.parts.get(*i))
    }

    fn compute(generation: u64, doc: &Doc, meshes: &mut Meshes) -> Self {
        let mut parts = Vec::new();
        let mut index = HashMap::new();
        let mut issues: BTreeMap<JointId, Vec<IssueKind>> = BTreeMap::new();
        let (all, fasteners) = doc.model.parts_and_fasteners();
        for (id, part) in all {
            let Ok(part) = part else { continue };
            for issue in &part.issues {
                let list = issues.entry(issue.joint).or_default();
                if !list.contains(&issue.kind) {
                    list.push(issue.kind.clone());
                }
            }
            index.insert(id, parts.len());
            let element = doc.model.element(id);
            parts.push(PlannedPart {
                id,
                around: element.and_then(|own| around(&part.blank, &own.frame)),
                key: key_of(&part),
                part: Arc::new(part),
            });
        }
        Self {
            generation,
            parts,
            index,
            issues,
            fasteners: meshes.items(&fasteners),
            holes: holes(&fasteners),
            empty_pegs: crate::pegs::missing(&doc.model, &fasteners),
        }
    }
}

/// `Debug` writes every float so that it reads back exactly, which makes it a safe key.
pub(crate) fn key_of(part: &Part) -> Key {
    let cuts: Vec<_> = part.cuts.iter().map(|c| &c.cut).collect();
    Key::new(format!("{:?}|{:?}", part.blank, cuts))
}

enum Slot {
    Pending,
    Ready(Arc<Evaluated>),
    Failed(GeometryError),
}

struct Entry {
    slot: Slot,
    /// The plan number at which the entry was last wanted.
    used: u64,
    /// The middle of the material, once somebody asked for it.
    middle: Option<DVec3>,
    /// The corners of the solid, once somebody asked for them.
    corners: Option<Arc<[DVec3]>>,
    /// Its edges and faces, once somebody asked for them.
    boundary: Option<Arc<Brep>>,
    /// The area of all its faces, once somebody asked for it.
    area: Option<f64>,
    /// From where to where the solid goes along its X axis.
    span: Option<(f64, f64)>,
    /// Once somebody asked for it, and none if it is no such timber.
    carved: Option<Option<Arc<Carved>>>,
    /// What is drawn until the solid is there, once somebody asked for it.
    blank: Option<Arc<Mesh>>,
}

enum Event {
    Planned(Plan),
    /// With where the solid begins and ends along its X axis.
    Done(Key, Result<Evaluated, GeometryError>, Option<(f64, f64)>),
}

/// A stack of jobs for threads that wait on it: the newest job goes first, because it is the one
/// the user is looking at.
struct Queue<T> {
    state: Mutex<(Vec<T>, bool)>,
    wake: Condvar,
}

impl<T> Queue<T> {
    fn new() -> Self {
        Self {
            state: Mutex::new((Vec::new(), false)),
            wake: Condvar::new(),
        }
    }

    fn push(&self, item: T) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.0.push(item);
        self.wake.notify_one();
    }

    fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.1 = true;
        state.0.clear();
        self.wake.notify_all();
    }

    /// Workers pop from the end. Preserve the order within each group and never drop a job.
    fn prefer(&self, wanted: impl Fn(&T) -> bool) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.0.sort_by_key(wanted);
    }

    /// The newest item; `None` once the queue is closed. With `drain`, older items are dropped.
    fn pop(&self, drain: bool) -> Option<T> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if state.1 {
                return None;
            }
            if let Some(item) = state.0.pop() {
                if drain {
                    state.0.clear();
                }
                return Some(item);
            }
            state = self
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

pub(crate) struct Engine {
    geometry: Arc<dyn Geometry>,
    plans: Arc<Queue<(u64, Arc<Doc>)>>,
    jobs: Arc<Queue<(Key, Arc<Part>)>>,
    events: Receiver<Event>,
    entries: HashMap<Key, Entry>,
    plan: Option<Arc<Plan>>,
    /// The generation of the newest document state that was asked for.
    wanted: u64,
    pending: usize,
    tick: u64,
    last_good: HashMap<ElementId, Arc<Evaluated>>,
    /// Something was taken in that `poll` has not told anybody yet.
    news: bool,
}

impl Engine {
    pub fn new(geometry: Arc<dyn Geometry>, workers: usize) -> Self {
        let (sender, events) = channel();
        let plans = Arc::new(Queue::new());
        let jobs = Arc::new(Queue::new());
        spawn_planner(&plans, &sender);
        for index in 0..workers.max(1) {
            spawn_worker(index, &jobs, &geometry, &sender);
        }
        Self {
            geometry,
            plans,
            jobs,
            events,
            entries: HashMap::new(),
            plan: None,
            wanted: 0,
            pending: 0,
            tick: 0,
            last_good: HashMap::new(),
            news: false,
        }
    }

    pub fn geometry(&self) -> &Arc<dyn Geometry> {
        &self.geometry
    }

    pub fn plan(&self) -> Option<&Arc<Plan>> {
        self.plan.as_ref()
    }

    /// True if the installed plan belongs to the newest document state.
    pub fn plan_is_current(&self) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|p| p.generation == self.wanted)
    }

    /// Asks for the parts of a new document state. Does not wait.
    pub fn request(&mut self, generation: u64, doc: Arc<Doc>) {
        self.wanted = generation;
        self.plans.push((generation, doc));
    }

    pub fn is_idle(&self) -> bool {
        self.plan_is_current() && self.pending == 0
    }

    /// Takes in what the threads have finished. True if something the scene shows may differ since
    /// the last `poll`, also if a wait has taken it in meanwhile.
    pub fn poll(&mut self) -> bool {
        while let Ok(event) = self.events.try_recv() {
            self.take(event);
        }
        self.refresh();
        std::mem::take(&mut self.news)
    }

    /// Takes in what is ready, without waiting, and tells whether that is all. `poll` still tells of it.
    pub fn is_worked_out(&mut self) -> bool {
        while let Ok(event) = self.events.try_recv() {
            self.take(event);
        }
        self.parts_ready()
    }

    /// True if a wait has taken in something that `poll` has yet to tell.
    pub fn has_news(&self) -> bool {
        self.news
    }

    fn take(&mut self, event: Event) {
        self.news |= self.handle(event);
    }

    /// Blocks until the newest plan is in and every solid is built (or has failed).
    pub fn wait_idle(&mut self) {
        self.wait_until(|engine| engine.is_idle());
    }

    /// Blocks until the plan of the newest document state is in.
    pub fn wait_for_plan(&mut self) {
        self.wait_until(|engine| engine.plan_is_current());
    }

    /// Blocks until the newest plan is in and the solids of its parts are built.
    pub fn wait_for_parts(&mut self) {
        self.wait_until(|engine| engine.parts_ready());
    }

    /// Wait only for this input. A failed solid is settled; a missing answer is not.
    pub(crate) fn wait_for_input<'a>(
        &mut self,
        plan: &Plan,
        keys: impl Iterator<Item = &'a Key>,
    ) -> bool {
        let current = |engine: &Self| {
            engine.plan_is_current()
                && engine
                    .plan()
                    .is_some_and(|own| std::ptr::eq(own.as_ref(), plan))
        };
        if !current(self) {
            return false;
        }
        let pending: HashSet<_> = keys.filter(|key| !self.settled(key)).collect();
        if pending.is_empty() {
            return true;
        }
        self.jobs.prefer(|(key, _)| pending.contains(key));
        let settled = self.wait_within(Duration::MAX, |engine| {
            !current(engine) || pending.iter().all(|key| engine.settled(key))
        });
        settled && current(self)
    }

    /// The same, but no longer than `most`. Whether they are built.
    pub fn wait_for_parts_within(&mut self, most: Duration) -> bool {
        self.wait_within(most, |engine| engine.parts_ready())
    }

    fn settled(&self, key: &Key) -> bool {
        matches!(self.slot(key), Some(Slot::Ready(_) | Slot::Failed(_)))
    }

    /// True if the newest plan is in and the solids of its parts are built (or have failed),
    /// as of the last `poll`.
    pub fn parts_ready(&self) -> bool {
        self.plan_is_current()
            && self
                .plan
                .as_ref()
                .is_none_or(|plan| plan.parts.iter().all(|p| self.settled(&p.key)))
    }

    /// The parts of the newest plan whose solids are not built yet. None if that plan is not in.
    pub fn unfinished(&self) -> Option<Vec<ElementId>> {
        let plan = self.plan.as_ref().filter(|_| self.plan_is_current())?;
        let parts = plan.parts.iter();
        let open = parts.filter(|p| !self.settled(&p.key));
        Some(open.map(|p| p.id).collect())
    }

    fn wait_until(&mut self, done: impl Fn(&Self) -> bool) {
        self.wait_within(Duration::MAX, done);
    }

    fn wait_within(&mut self, most: Duration, done: impl Fn(&Self) -> bool) -> bool {
        let start = Instant::now();
        let is_done = loop {
            while let Ok(event) = self.events.try_recv() {
                self.take(event);
            }
            if done(self) {
                break true;
            }
            let left = most.saturating_sub(start.elapsed()).min(PATIENCE);
            match self.events.recv_timeout(left) {
                Ok(event) => self.take(event),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break false,
            }
        };
        self.refresh();
        is_done
    }

    fn slot(&self, key: &Key) -> Option<&Slot> {
        self.entries.get(key).map(|e| &e.slot)
    }

    /// The finished solid of a part, if there is one.
    pub fn evaluated(&self, key: &Key) -> Option<&Arc<Evaluated>> {
        match self.slot(key) {
            Some(Slot::Ready(done)) => Some(done),
            _ => None,
        }
    }

    /// The middle of the material of a finished solid, in its own frame. It is worked out once.
    pub fn middle(&mut self, key: &Key) -> Option<Result<DVec3, Message>> {
        let entry = self.entries.get_mut(key)?;
        let Slot::Ready(done) = &entry.slot else {
            return None;
        };
        if let Some(middle) = entry.middle {
            return Some(Ok(middle));
        }
        let found = guarded(|| self.geometry.centroid(&done.solid));
        entry.middle = found.as_ref().ok().copied();
        Some(found)
    }

    /// The corners of a finished solid, in its own frame. They are worked out once.
    pub fn corners(&mut self, key: &Key) -> Option<Result<Arc<[DVec3]>, Message>> {
        let entry = self.entries.get_mut(key)?;
        let Slot::Ready(done) = &entry.slot else {
            return None;
        };
        if let Some(corners) = &entry.corners {
            return Some(Ok(Arc::clone(corners)));
        }
        let found = guarded(|| self.geometry.corners(&done.solid)).map(Arc::from);
        entry.corners = found.as_ref().ok().cloned();
        Some(found)
    }

    /// The edges and faces of a finished solid, in its own frame. They are read once.
    pub fn boundary(&mut self, key: &Key) -> Option<Result<Arc<Brep>, Message>> {
        let entry = self.entries.get_mut(key)?;
        let Slot::Ready(done) = &entry.slot else {
            return None;
        };
        if let Some(boundary) = &entry.boundary {
            return Some(Ok(Arc::clone(boundary)));
        }
        let found = guarded(|| self.geometry.boundary(&done.solid)).map(Arc::new);
        entry.boundary = found.as_ref().ok().cloned();
        Some(found)
    }

    /// Works out the middles and corners of several finished solids that nobody has asked for yet, some of them at a time.
    /// They are only kept: whoever wants one asks for it by itself, and hears there why it failed.
    pub fn measure_ahead<'a>(
        &mut self,
        middles: impl Iterator<Item = &'a Key>,
        corners: impl Iterator<Item = &'a Key>,
    ) {
        enum Found {
            Middle(DVec3),
            Corners(Arc<[DVec3]>),
        }
        let wanted = middles.map(|key| (key, false));
        let wanted: HashSet<(&Key, bool)> = wanted.chain(corners.map(|key| (key, true))).collect();
        let open = wanted.into_iter().filter_map(|(key, is_corners)| {
            let entry = self.entries.get(key)?;
            let Slot::Ready(done) = &entry.slot else {
                return None;
            };
            let is_known = if is_corners {
                entry.corners.is_some()
            } else {
                entry.middle.is_some()
            };
            (done.is_solid() && !is_known).then(|| (key, is_corners, Arc::clone(done)))
        });
        let open: Vec<_> = open.collect();
        let geometry = &self.geometry;
        let found = parallel(open.len(), |at| {
            let (_, is_corners, done) = open.get(at)?;
            let found = guarded(|| {
                if *is_corners {
                    let corners = geometry.corners(&done.solid)?;
                    return Ok(Found::Corners(Arc::from(corners)));
                }
                geometry.centroid(&done.solid).map(Found::Middle)
            });
            found.ok()
        });
        for ((key, ..), found) in open.iter().zip(found) {
            let Some(entry) = self.entries.get_mut(*key) else {
                continue;
            };
            match found {
                Some(Found::Middle(middle)) => entry.middle = Some(middle),
                Some(Found::Corners(corners)) => entry.corners = Some(corners),
                None => {}
            }
        }
    }

    /// A finished timber that can be measured without the kernel; none for all others. It is made once.
    pub fn carved(&mut self, planned: &PlannedPart) -> Option<Arc<Carved>> {
        let entry = self.entries.get_mut(&planned.key)?;
        let Slot::Ready(done) = &entry.slot else {
            return None;
        };
        if !done.is_solid() {
            return None;
        }
        let made = || Carved::of(&planned.part, done.volume).map(Arc::new);
        entry.carved.get_or_insert_with(made).clone()
    }

    /// The area of all faces of a finished solid. It is worked out once.
    pub fn area(&mut self, key: &Key) -> Option<f64> {
        let entry = self.entries.get_mut(key)?;
        let Slot::Ready(done) = &entry.slot else {
            return None;
        };
        if entry.area.is_none() && done.is_solid() {
            entry.area = self.geometry.area(&done.solid).ok();
        }
        entry.area
    }

    /// From where to where the finished timber goes along its axis, from the first to the last point of its
    /// solid, in the frame of the element. None for a panel, which has no axis, and for what has no solid.
    pub fn span(&self, planned: &PlannedPart) -> Option<(f64, f64)> {
        let part = &planned.part;
        if matches!(part.kind, Kind::Panel { .. }) {
            return None;
        }
        let (from, to) = self.entries.get(&planned.key)?.span?;
        // An end that no cut touches is where it was drawn, without the rounding of the kernel.
        let start = -part.extension.0;
        let drawn = (start, start + part.gross_length());
        let settled = |found: f64, drawn: f64| {
            if (found - drawn).abs() < ROUNDING {
                drawn
            } else {
                found
            }
        };
        Some((settled(from, drawn.0), settled(to, drawn.1)))
    }

    /// How long the finished timber is, tenons included.
    pub fn finished_length(&self, planned: &PlannedPart) -> Option<f64> {
        let (from, to) = self.span(planned)?;
        let gross = planned.part.gross_length();
        let length = to - from;
        Some(if (length - gross).abs() < ROUNDING {
            gross
        } else {
            length
        })
    }

    /// The same for everything once it is worked out, as lists write it: a panel, and what has no solid, is as long
    /// as drawn.
    pub fn length_to_saw(&self, planned: &PlannedPart) -> Option<f64> {
        match self.slot(&planned.key)? {
            Slot::Pending => None,
            _ => {
                let finished = self.finished_length(planned);
                let length = finished.unwrap_or_else(|| planned.part.gross_length());
                Some(written(length, 1.0, 1))
            }
        }
    }

    pub fn failure(&self, key: &Key) -> Option<&GeometryError> {
        match self.slot(key) {
            Some(Slot::Failed(error)) => Some(error),
            _ => None,
        }
    }

    /// The newest good mesh of every element, also while its geometry is being rebuilt.
    pub fn last_good(&self, id: ElementId) -> Option<&Arc<Evaluated>> {
        self.last_good.get(&id)
    }

    /// The element without its cuts, as long as its solid is being built for the first time.
    pub fn blank(&mut self, id: ElementId) -> Option<Arc<Mesh>> {
        let part = self.plan.as_ref()?.part(id)?;
        let entry = self.entries.get_mut(&part.key)?;
        if !matches!(entry.slot, Slot::Pending) {
            return None;
        }
        let make = || Arc::new(blank_mesh(&part.part.blank));
        Some(Arc::clone(entry.blank.get_or_insert_with(make)))
    }

    /// Of how many parts the solids are finished, and how many parts there are, while some are open.
    pub fn progress(&self) -> Option<(usize, usize)> {
        if self.pending == 0 {
            return None;
        }
        let open = self.unfinished()?.len();
        let all = self.plan.as_ref()?.parts.len();
        (open > 0).then(|| (all.saturating_sub(open), all))
    }

    /// Solids built so far that are no longer needed are dropped, but those of recent states stay,
    /// so that undo finds them again.
    fn evict(&mut self) {
        let live = self.plan.as_ref().map_or(0, |p| p.parts.len());
        if self.entries.len() > 4 * live + 1024 {
            let oldest = self.tick.saturating_sub(64);
            self.entries
                .retain(|_, e| matches!(e.slot, Slot::Pending) || e.used >= oldest);
        }
    }

    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Planned(mut plan) => {
                if plan.generation != self.wanted {
                    return false;
                }
                self.tick += 1;
                for part in &mut plan.parts {
                    // One text for all that are equal: it is held once, and found without comparing it.
                    if let Some((known, _)) = self.entries.get_key_value(&part.key) {
                        part.key = known.clone();
                    }
                    match self.entries.get_mut(&part.key) {
                        Some(entry) => entry.used = self.tick,
                        None => {
                            self.entries.insert(
                                part.key.clone(),
                                Entry {
                                    slot: Slot::Pending,
                                    used: self.tick,
                                    middle: None,
                                    corners: None,
                                    boundary: None,
                                    area: None,
                                    span: None,
                                    carved: None,
                                    blank: None,
                                },
                            );
                            self.pending += 1;
                            self.jobs.push((part.key.clone(), Arc::clone(&part.part)));
                        }
                    }
                }
                self.plan = Some(Arc::new(plan));
                self.evict();
                true
            }
            Event::Done(key, result, span) => {
                let slot = match result {
                    Ok(done) => Slot::Ready(Arc::new(done)),
                    Err(error) => Slot::Failed(error),
                };
                let tick = self.tick;
                let was_pending = self
                    .entries
                    .insert(
                        key,
                        Entry {
                            slot,
                            used: tick,
                            middle: None,
                            corners: None,
                            boundary: None,
                            area: None,
                            span,
                            carved: None,
                            blank: None,
                        },
                    )
                    .is_some_and(|old| matches!(old.slot, Slot::Pending));
                if was_pending {
                    self.pending = self.pending.saturating_sub(1);
                }
                true
            }
        }
    }

    /// Remembers the good mesh of every element of the plan whose part is finished.
    fn refresh(&mut self) {
        if !self.news {
            return;
        }
        let Some(plan) = self.plan.clone() else {
            return;
        };
        for part in &plan.parts {
            if let Some(Slot::Ready(done)) = self.entries.get(&part.key).map(|e| &e.slot) {
                self.last_good.insert(part.id, Arc::clone(done));
            }
        }
        self.last_good.retain(|id, _| plan.index.contains_key(id));
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.plans.close();
        self.jobs.close();
    }
}

fn spawn_planner(plans: &Arc<Queue<(u64, Arc<Doc>)>>, events: &Sender<Event>) {
    let plans = Arc::clone(plans);
    let events = events.clone();
    // If the thread cannot start, plans never arrive and the session stays empty rather than
    // crashing; waiting calls give up after their patience.
    let _ = thread::Builder::new()
        .name("frato-plan".into())
        .spawn(move || {
            let mut meshes = Meshes::default();
            while let Some((generation, doc)) = plans.pop(true) {
                let compute = || Plan::compute(generation, &doc, &mut meshes);
                let plan = catch_unwind(AssertUnwindSafe(compute)).unwrap_or_else(|_| Plan {
                    generation,
                    parts: Vec::new(),
                    index: HashMap::new(),
                    issues: BTreeMap::new(),
                    fasteners: Vec::new(),
                    holes: Vec::new(),
                    empty_pegs: Vec::new(),
                });
                if events.send(Event::Planned(plan)).is_err() {
                    break;
                }
            }
        });
}

fn spawn_worker(
    index: usize,
    jobs: &Arc<Queue<(Key, Arc<Part>)>>,
    geometry: &Arc<dyn Geometry>,
    events: &Sender<Event>,
) {
    let jobs = Arc::clone(jobs);
    let geometry = Arc::clone(geometry);
    let events = events.clone();
    let _ = thread::Builder::new()
        .name(format!("frato-geometry-{index}"))
        .spawn(move || {
            while let Some((key, part)) = jobs.pop(false) {
                let result = catch_unwind(AssertUnwindSafe(|| geometry.evaluate(&part)))
                    .unwrap_or_else(|_| {
                        Err(
                            GeometryError::new("the geometry kernel stopped unexpectedly")
                                .in_german("Der Geometriekern ist unerwartet stehen geblieben."),
                        )
                    })
                    .and_then(|done| {
                        if done.volume.is_finite() && done.volume >= 0.0 {
                            Ok(done)
                        } else {
                            Err(
                                GeometryError::new("the kernel returned an impossible volume")
                                    .in_german(
                                        "Der Geometriekern lieferte einen unmöglichen Rauminhalt.",
                                    ),
                            )
                        }
                    });
                let solid = result.as_ref().ok().filter(|done| done.is_solid());
                let span = solid.and_then(|done| {
                    let around = || geometry.bounds(&done.solid, &Frame::WORLD);
                    let around = catch_unwind(AssertUnwindSafe(around)).ok()?.ok()?;
                    let (from, to) = (around.min.x, around.max.x);
                    (from.is_finite() && to.is_finite() && from < to).then_some((from, to))
                });
                if events.send(Event::Done(key, result, span)).is_err() {
                    break;
                }
            }
        });
}
