//! The scene the viewport draws: shared meshes with a frame, a colour and display state, and what
//! stands beside them: small parts, aids, notes and the section.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use frato_geom::{Aabb, DVec2, DVec3, Frame, Mesh};
use frato_materials::{Filling, Pattern};

use crate::aids::{Aid, AidId, AidPieces};
use crate::camera::{Camera, Projection, Ray, corners};
use crate::notes::{Caption, Dimension, Marker};
use crate::parts::{Part, PartId, PlacedPart};
use crate::section::Section;
use crate::shared::{FlatFace, Pair, flat_faces, pairs, ranks};

/// Identifies an item. The caller chooses it (for example a timber element id).
pub type ItemId = u64;

/// A second set that stands out besides the selection. The theme gives the colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Highlight {
    /// Something is wrong here, for example what a check has found.
    Finding,
    /// Belongs to what is selected, for example the other element of a joint.
    Partner,
    /// The result of a selection draft, before it is applied.
    Preview,
}

/// What an item is made of. It decides the pattern on its faces, not the colour. The grain runs along the X axis of
/// the item's frame, and sheets are thin along its Z axis.
pub type Material = Pattern;

/// One drawable thing. The mesh positions are local to `frame`.
#[derive(Debug, Clone)]
pub struct SceneItem {
    pub id: ItemId,
    pub mesh: Arc<Mesh>,
    pub frame: Frame,
    /// Linear-looking display colour, red, green, blue in 0..1 (sRGB encoded as written).
    pub color: [f32; 3],
    /// The colour it has been given, where colours are shown and not materials: in the wireframes and as
    /// [`DisplayMode::Colour`](crate::DisplayMode::Colour). Without one it is `color`.
    pub paint: Option<[f32; 3]>,
    pub material: Material,
    /// What the section shows where it cuts the item. Wood is cut across or along the X axis of the frame; all
    /// others are layers, thin along the shortest side.
    pub filling: Filling,
    pub visible: bool,
    pub selected: bool,
    /// Drawn transparent. A ghost hides nothing and is not picked, caught or snapped to.
    pub ghost: bool,
    /// Shown without its cuts until they are worked out. It can be chosen, but no point of it counts: the finished
    /// one may have none there.
    pub unfinished: bool,
    pub highlight: Option<Highlight>,
}

impl SceneItem {
    pub fn new(id: ItemId, mesh: Arc<Mesh>, frame: Frame, color: [f32; 3]) -> Self {
        Self {
            id,
            mesh,
            frame,
            color,
            paint: None,
            material: Material::default(),
            filling: Filling::default(),
            visible: true,
            selected: false,
            ghost: false,
            unfinished: false,
            highlight: None,
        }
    }

    /// The colour of the item where colours are shown.
    pub(crate) fn shown_color(&self) -> [f32; 3] {
        self.paint.unwrap_or(self.color)
    }

    /// Whether the pointer can meet it.
    pub(crate) fn solid(&self) -> bool {
        self.visible && !self.ghost
    }
}

/// The boxes around a mesh: in its own frame and in the world.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bounds {
    pub local: Option<Aabb>,
    pub world: Option<Aabb>,
}

impl Bounds {
    pub fn of(mesh: &Mesh, frame: &Frame) -> Self {
        let local = mesh.bounds();
        let world = local.and_then(|b| Aabb::around(world_corners(&b, frame)));
        Self { local, world }
    }
}

/// A scene item with the bounds the viewport caches for it.
#[derive(Debug, Clone)]
pub struct Entry {
    pub item: SceneItem,
    pub(crate) bounds: Bounds,
    /// In the item's own frame.
    pub(crate) faces: Arc<[FlatFace]>,
}

impl Entry {
    /// `before` is what it replaces, often with the same mesh.
    fn new(item: SceneItem, before: Option<&Self>) -> Self {
        let bounds = Bounds::of(&item.mesh, &item.frame);
        let faces = match before.filter(|old| Arc::ptr_eq(&old.item.mesh, &item.mesh)) {
            Some(old) => Arc::clone(&old.faces),
            None => flat_faces(&item.mesh).into(),
        };
        Self {
            item,
            bounds,
            faces,
        }
    }

    /// Bounds in the item's own frame.
    pub fn local_bounds(&self) -> Option<&Aabb> {
        self.bounds.local.as_ref()
    }

    /// Axis-aligned bounds in world space.
    pub fn world_bounds(&self) -> Option<&Aabb> {
        self.bounds.world.as_ref()
    }
}

pub(crate) fn world_corners(bounds: &Aabb, frame: &Frame) -> [DVec3; 8] {
    corners(bounds).map(|corner| frame.point_to_world(corner))
}

pub(crate) trait HasId {
    fn id(&self) -> u64;
}

impl HasId for Aid {
    fn id(&self) -> u64 {
        self.id
    }
}

impl HasId for PlacedPart {
    fn id(&self) -> u64 {
        self.part.id
    }
}

/// A list with fast lookup by id. Taking something out may change the order.
#[derive(Debug, Clone)]
pub(crate) struct Keyed<T> {
    list: Vec<T>,
    index: HashMap<u64, usize>,
}

impl<T> Default for Keyed<T> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<T: HasId> Keyed<T> {
    pub fn insert(&mut self, new: T) {
        let id = new.id();
        match self.index.get(&id).and_then(|&i| self.list.get_mut(i)) {
            Some(slot) => *slot = new,
            None => {
                self.index.insert(id, self.list.len());
                self.list.push(new);
            }
        }
    }

    pub fn remove(&mut self, id: u64) -> Option<T> {
        let at = self.index.remove(&id)?;
        if at >= self.list.len() {
            return None;
        }
        let removed = self.list.swap_remove(at);
        if let Some(moved) = self.list.get(at) {
            self.index.insert(moved.id(), at);
        }
        Some(removed)
    }

    pub fn clear(&mut self) {
        self.list.clear();
        self.index.clear();
    }

    pub fn get(&self, id: u64) -> Option<&T> {
        self.index.get(&id).and_then(|&at| self.list.get(at))
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut T> {
        self.index.get(&id).and_then(|&at| self.list.get_mut(at))
    }

    pub fn at(&self, position: u32) -> Option<&T> {
        self.list.get(usize::try_from(position).ok()?)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.list.iter()
    }
}

/// Counts changes over all scenes, so that a number stands for one state of one scene.
fn next_revision() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// The items with fast lookup by id, and everything that is shown beside them.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    entries: Vec<Entry>,
    index: HashMap<ItemId, usize>,
    parts: Keyed<PlacedPart>,
    parts_hidden: bool,
    aids: Keyed<Aid>,
    aid_pieces: OnceLock<Arc<AidPieces>>,
    markers: Vec<Marker>,
    dimensions: Vec<Dimension>,
    captions: Vec<Caption>,
    section: Option<Section>,
    revision: u64,
    /// Another number after everything that can change the picture, see [`Scene::looks`].
    looks: u64,
    /// Which items share faces, and what follows from it. Made when asked for.
    pairs: OnceLock<Arc<[Pair]>>,
    ranks: OnceLock<Arc<[u8]>>,
    extent: OnceLock<Option<Aabb>>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an item, or replaces the item with the same id.
    pub fn insert(&mut self, item: SceneItem) {
        self.items_changed();
        let id = item.id;
        match self.index.get(&id).and_then(|&i| self.entries.get_mut(i)) {
            Some(slot) => *slot = Entry::new(item, Some(slot)),
            None => {
                self.index.insert(id, self.entries.len());
                self.entries.push(Entry::new(item, None));
            }
        }
    }

    pub fn remove(&mut self, id: ItemId) -> Option<SceneItem> {
        let position = self.index.remove(&id)?;
        self.items_changed();
        let removed = self.entries.remove(position);
        for (i, entry) in self.entries.iter().enumerate().skip(position) {
            self.index.insert(entry.item.id, i);
        }
        Some(removed.item)
    }

    /// Removes all items. Parts, aids, notes and the section stay.
    pub fn clear(&mut self) {
        self.items_changed();
        self.entries.clear();
        self.index.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn get(&self, id: ItemId) -> Option<&SceneItem> {
        self.entry(id).map(|e| &e.item)
    }

    pub(crate) fn is_unfinished(&self, id: ItemId) -> bool {
        self.entry(id).is_some_and(|entry| entry.item.unfinished)
    }

    pub fn entry(&self, id: ItemId) -> Option<&Entry> {
        self.index.get(&id).and_then(|&i| self.entries.get(i))
    }

    /// Changes an item and refreshes its cached bounds. Returns false for an unknown id.
    pub fn update(&mut self, id: ItemId, change: impl FnOnce(&mut SceneItem)) -> bool {
        let Some(slot) = self.index.get(&id).and_then(|&i| self.entries.get_mut(i)) else {
            return false;
        };
        let mut item = slot.item.clone();
        change(&mut item);
        item.id = id;
        *slot = Entry::new(item, Some(slot));
        self.items_changed();
        true
    }

    pub fn set_selected(&mut self, id: ItemId, selected: bool) {
        if let Some(slot) = self.index.get(&id).and_then(|&i| self.entries.get_mut(i))
            && slot.item.selected != selected
        {
            slot.item.selected = selected;
            self.ranks.take();
            self.look_changed();
        }
    }

    pub fn set_visible(&mut self, id: ItemId, visible: bool) {
        if let Some(slot) = self.index.get(&id).and_then(|&i| self.entries.get_mut(i)) {
            slot.item.visible = visible;
            self.solids_changed();
            self.ranks.take();
        }
    }

    pub fn set_ghost(&mut self, id: ItemId, ghost: bool) {
        if let Some(slot) = self.index.get(&id).and_then(|&i| self.entries.get_mut(i))
            && slot.item.ghost != ghost
        {
            slot.item.ghost = ghost;
            self.solids_changed();
        }
    }

    pub fn set_highlight(&mut self, id: ItemId, highlight: Option<Highlight>) {
        if let Some(slot) = self.index.get(&id).and_then(|&i| self.entries.get_mut(i)) {
            slot.item.highlight = highlight;
            self.look_changed();
        }
    }

    /// Takes the highlight off all items and parts.
    pub fn clear_highlights(&mut self) {
        self.look_changed();
        for entry in &mut self.entries {
            entry.item.highlight = None;
        }
        for placed in &mut self.parts.list {
            placed.part.highlight = None;
        }
    }

    pub fn clear_selection(&mut self) {
        self.look_changed();
        for entry in self.entries.iter_mut().filter(|e| e.item.selected) {
            entry.item.selected = false;
            self.ranks.take();
        }
    }

    /// Bounds of all visible items.
    pub fn bounds(&self) -> Option<Aabb> {
        union_all(
            self.entries
                .iter()
                .filter(|e| e.item.visible)
                .filter_map(Entry::world_bounds),
        )
    }

    /// The same without the ghosts.
    fn solid_bounds(&self) -> Option<Aabb> {
        let solid = self.entries.iter();
        let solid = solid.filter(|e| e.item.visible && !e.item.ghost);
        union_all(solid.filter_map(Entry::world_bounds))
    }

    /// The corners of the boxes around all visible items but the ghosts, each box in the frame of its item.
    /// They follow the model closer than [`Scene::bounds`] and frame it better in a picture.
    pub fn corners(&self) -> Vec<DVec3> {
        self.corners_of(|item| !item.ghost)
    }

    /// The same corners of the visible selected items alone.
    pub fn selection_corners(&self) -> Vec<DVec3> {
        self.corners_of(|item| item.selected)
    }

    /// The corners of everything that a view of the whole should show: items, small parts, aids and dimensions.
    /// Lines without ends and ghosts do not count: a preview comes and goes. Of plans count only what lies around the model, as far as the
    /// model is long; so a plan, however large or far away, never makes the model a dot.
    pub fn all_corners(&self) -> Vec<DVec3> {
        let mut all = self.corners();
        let pieces = self.aid_pieces();
        let parts = self.shown_parts().filter_map(|placed| placed.bounds.world);
        let parts: Vec<Aabb> = parts.collect();
        let model = self.solid_bounds();
        let model = union_all(model.iter().chain(&parts));
        let plans = pieces.plans.and_then(|plans| match model {
            Some(model) => {
                let reach = DVec3::splat(model.size().max_element());
                let seen = Aabb {
                    min: plans.min.max(model.min - reach),
                    max: plans.max.min(model.max + reach),
                };
                seen.min.cmple(seen.max).all().then_some(seen)
            }
            None => Some(plans),
        });
        let boxes = parts.into_iter().chain(pieces.others).chain(plans);
        all.extend(boxes.flat_map(|b| corners(&b)));
        // Those that have their place in the world, not the ones that keep off by so much on the screen.
        let lines = self.dimensions.iter().filter_map(|own| own.line);
        all.extend(lines.flatten());
        all
    }

    /// The box around everything that is drawn and has an extent.
    pub(crate) fn extent(&self) -> Option<Aabb> {
        *self.extent.get_or_init(|| {
            self.solid_extent()
                .into_iter()
                .chain(self.bounds())
                .reduce(|all, one| all.union(&one))
        })
    }

    /// Ray through the given pixel. In a parallel view it starts in front of the visible scene.
    pub fn ray(&self, camera: &Camera, cursor: DVec2, size: DVec2) -> Ray {
        let bounds = (camera.projection == Projection::Parallel)
            .then(|| self.extent())
            .flatten();
        camera.ray_in(cursor, size, bounds.as_ref())
    }

    /// The same without the ghosts.
    pub(crate) fn solid_extent(&self) -> Option<Aabb> {
        let parts = self.shown_parts().filter_map(|placed| placed.bounds.world);
        let beside = parts.chain(self.aid_pieces().bounds);
        beside
            .chain(self.solid_bounds())
            .reduce(|all, one| all.union(&one))
    }

    /// The section; `None` shows the whole model.
    pub fn section(&self) -> Option<&Section> {
        self.section.as_ref()
    }

    pub fn set_section(&mut self, section: Option<Section>) {
        if self.section != section {
            self.section = section;
            self.solids_changed();
            self.ranks.take();
        }
    }

    /// Whether the section leaves a point.
    pub(crate) fn keeps(&self, point: DVec3) -> bool {
        self.section.is_none_or(|section| section.keeps(point))
    }

    /// Adds a small part, or replaces the part with the same id.
    pub fn insert_part(&mut self, part: Part) {
        self.parts.insert(PlacedPart::new(part));
        self.solids_changed();
    }

    pub fn remove_part(&mut self, id: PartId) -> Option<Part> {
        self.solids_changed();
        self.parts.remove(id).map(|placed| placed.part)
    }

    pub fn clear_parts(&mut self) {
        self.parts.clear();
        self.solids_changed();
    }

    pub fn part(&self, id: PartId) -> Option<&Part> {
        self.parts.get(id).map(|placed| &placed.part)
    }

    pub fn parts(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().map(|placed| &placed.part)
    }

    /// Changes a part. Returns false for an unknown id.
    pub fn update_part(&mut self, id: PartId, change: impl FnOnce(&mut Part)) -> bool {
        let Some(slot) = self.parts.get_mut(id) else {
            return false;
        };
        let mut part = slot.part.clone();
        change(&mut part);
        part.id = id;
        *slot = PlacedPart::new(part);
        self.solids_changed();
        true
    }

    /// Switches all small parts on or off; they are on at first.
    pub fn show_parts(&mut self, shown: bool) {
        self.parts_hidden = !shown;
        self.solids_changed();
    }

    pub fn parts_shown(&self) -> bool {
        !self.parts_hidden
    }

    pub(crate) fn shown_parts(&self) -> impl Iterator<Item = &PlacedPart> {
        self.parts
            .iter()
            .filter(|placed| !self.parts_hidden && placed.part.visible)
    }

    /// Adds an aid, or replaces the aid with the same id.
    pub fn insert_aid(&mut self, aid: Aid) {
        self.aids.insert(aid);
        self.aids_changed();
    }

    pub fn remove_aid(&mut self, id: AidId) -> Option<Aid> {
        self.aids_changed();
        self.aids.remove(id)
    }

    /// Removes all aids in one go.
    pub fn clear_aids(&mut self) {
        self.aids.clear();
        self.aids_changed();
    }

    pub fn aid(&self, id: AidId) -> Option<&Aid> {
        self.aids.get(id)
    }

    pub fn aids(&self) -> impl Iterator<Item = &Aid> {
        self.aids.iter()
    }

    /// Changes an aid. Returns false for an unknown id.
    pub fn update_aid(&mut self, id: AidId, change: impl FnOnce(&mut Aid)) -> bool {
        let Some(aid) = self.aids.get_mut(id) else {
            return false;
        };
        change(aid);
        aid.id = id;
        self.aids_changed();
        true
    }

    /// Selects exactly these aids. Quicker than [`Scene::update_aid`] in a large plan.
    pub fn select_aids(&mut self, ids: &[AidId]) {
        self.look_changed();
        for aid in &mut self.aids.list {
            aid.selected = false;
        }
        for id in ids {
            if let Some(aid) = self.aids.get_mut(*id) {
                aid.selected = true;
            }
        }
    }

    pub(crate) fn aids_list(&self) -> &Keyed<Aid> {
        &self.aids
    }

    pub(crate) fn aid_pieces(&self) -> &Arc<AidPieces> {
        self.aid_pieces
            .get_or_init(|| Arc::new(AidPieces::new(&self.aids)))
    }

    pub fn markers(&self) -> &[Marker] {
        &self.markers
    }

    pub fn set_markers(&mut self, markers: Vec<Marker>) {
        self.markers = markers;
        self.look_changed();
    }

    pub fn captions(&self) -> &[Caption] {
        &self.captions
    }

    pub fn set_captions(&mut self, captions: Vec<Caption>) {
        self.captions = captions;
        self.look_changed();
    }

    pub fn dimensions(&self) -> &[Dimension] {
        &self.dimensions
    }

    pub fn set_dimensions(&mut self, dimensions: Vec<Dimension>) {
        self.dimensions = dimensions;
        self.look_changed();
    }

    /// To be called by everything that changes something that is drawn.
    fn look_changed(&mut self) {
        self.looks = next_revision();
    }

    fn solids_changed(&mut self) {
        self.extent.take();
        self.look_changed();
        self.revision = self.looks;
    }

    fn aids_changed(&mut self) {
        self.aid_pieces.take();
        self.extent.take();
        self.look_changed();
    }

    fn items_changed(&mut self) {
        self.solids_changed();
        self.pairs.take();
        self.ranks.take();
    }

    /// How many steps each item stands before others that share a face with it, in the order of
    /// [`Scene::entries`].
    pub(crate) fn ranks(&self) -> &[u8] {
        self.ranks.get_or_init(|| {
            let pairs = self.pairs.get_or_init(|| pairs(&self.entries).into());
            ranks(&self.entries, pairs, self.section()).into()
        })
    }

    /// Changes with every change to the place, form or visibility of a solid or to the section, also when
    /// one becomes a ghost.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Changes with everything that is drawn: besides [`Scene::revision`] also choice, highlights, aids, markers and
    /// dimensions. As long as it stays, the same view gives the same picture.
    pub(crate) fn looks(&self) -> u64 {
        self.looks
    }

    fn corners_of(&self, wanted: impl Fn(&SceneItem) -> bool) -> Vec<DVec3> {
        self.entries
            .iter()
            .filter(|e| e.item.visible && wanted(&e.item))
            .filter_map(|e| Some(world_corners(e.local_bounds()?, &e.item.frame)))
            .flatten()
            .collect()
    }
}

fn union_all<'a>(boxes: impl Iterator<Item = &'a Aabb>) -> Option<Aabb> {
    boxes.fold(None, |acc: Option<Aabb>, b| {
        Some(acc.map_or(*b, |a| a.union(b)))
    })
}
