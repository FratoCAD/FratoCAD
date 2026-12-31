//! Warn about wall plates in cladding without changing a roof's approved cuts.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{Language, Message, ObjectRef, Outcome, number};
use frato_geom::{Aabb, Cut, DVec3, Frame, Plane};
use frato_timber::{ElementId, JointId, Model, Part, PartCut};
use frato_wall::{LayerRole, Wall};

use crate::carved::plate_contact;
use crate::checks::{REPORT_DEPTH, guarded};
use crate::commands::record_changes;
use crate::doc::Doc;
use crate::engine::{Engine, Plan, ROUNDING};
use crate::geometry::{Geometry, Solid};
use crate::recipe::Recipe;
use crate::roof_joins::trial_join;
use crate::roof_plan::RoofPlan;

/// A broad phase only; the solids decide whether the inclusive workshop limit is met.
fn may_touch(a: Aabb, b: Aabb) -> bool {
    (a.max.min(b.max) - a.min.max(b.min)).min_element() >= REPORT_DEPTH
}

#[derive(Default)]
struct Parts {
    parts: Vec<(ElementId, Aabb)>,
    bounds: Option<Aabb>,
    changed: bool,
}

impl Parts {
    fn add(&mut self, model: &Model, changed: &BTreeSet<ElementId>, id: ElementId) {
        if let Some(bounds) = model.element(id).and_then(|own| own.bounds()) {
            self.bounds = Some(self.bounds.map_or(bounds, |old| old.union(&bounds)));
            self.parts.push((id, bounds));
            self.changed |= changed.contains(&id);
        }
    }

    fn candidates<'a>(
        &'a self,
        wall: &'a Self,
    ) -> impl Iterator<Item = (ElementId, ElementId)> + 'a {
        let close = self
            .bounds
            .zip(wall.bounds)
            .is_some_and(|(a, b)| may_touch(a, b));
        self.parts
            .iter()
            .filter(move |_| close)
            .flat_map(move |&(plate, bounds)| {
                wall.parts.iter().filter_map(move |&(layer, own)| {
                    may_touch(bounds, own).then_some((plate, layer))
                })
            })
    }
}

#[derive(Default)]
struct Scene<'a> {
    walls: BTreeMap<u32, (&'a Wall, Parts)>,
    roofs: BTreeMap<u32, (&'a RoofPlan, Parts)>,
}

impl<'a> Scene<'a> {
    /// Do not even measure boxes for edits of loose parts or other constructions.
    fn affects_contact(doc: &Doc, changed: &BTreeSet<ElementId>) -> bool {
        doc.constructions.iter().any(|home| match &home.recipe {
            Recipe::Walls(plan) => home.part_keys().any(|(key, id)| {
                changed.contains(&id)
                    && plan
                        .layer_of(key)
                        .is_some_and(|(wall, layer)| exterior(wall, layer))
            }),
            Recipe::Roof(_) => home
                .part_keys()
                .any(|(key, id)| changed.contains(&id) && is_plate(key)),
            _ => false,
        })
    }

    fn of(doc: &'a Doc, changed: &BTreeSet<ElementId>) -> Self {
        let mut scene = Self::default();
        for home in doc.constructions.iter() {
            match &home.recipe {
                Recipe::Walls(plan) => {
                    for (key, id) in home.part_keys() {
                        let Some((wall, layer)) = plan.layer_of(key) else {
                            continue;
                        };
                        if exterior(wall, layer) {
                            let (_, parts) = scene
                                .walls
                                .entry(wall.id.0)
                                .or_insert((wall, Parts::default()));
                            parts.add(&doc.model, changed, id);
                        }
                    }
                }
                Recipe::Roof(plan) => {
                    let mut parts = Parts::default();
                    for (_, id) in home.part_keys().filter(|(key, _)| is_plate(key)) {
                        parts.add(&doc.model, changed, id);
                    }
                    scene.roofs.insert(plan.number, (plan, parts));
                }
                _ => {}
            }
        }
        scene
    }
}

fn exterior(wall: &Wall, layer: usize) -> bool {
    wall.layers
        .iter()
        .position(|l| l.role == LayerRole::Framing)
        .is_some_and(|framing| layer > framing)
}

fn is_plate(key: &str) -> bool {
    // Roof member keys are `rN/sM/plate`, with `+N` for another piece of that member.
    let mut steps = key.split('/');
    steps.next();
    if !steps.next().is_some_and(|side| side.starts_with('s')) {
        return false;
    }
    steps
        .next()
        .is_some_and(|part| part == "plate" || part.starts_with("plate+"))
        && steps.next().is_none()
}

struct Solids<'a> {
    model: &'a Model,
    geometry: &'a dyn Geometry,
    parts: BTreeMap<ElementId, Arc<Part>>,
    done: BTreeMap<ElementId, Option<Solid>>,
}

impl<'a> Solids<'a> {
    fn new(
        model: &'a Model,
        geometry: &'a dyn Geometry,
        mut ids: BTreeSet<ElementId>,
        cached: Option<&Plan>,
    ) -> Self {
        let mut parts = BTreeMap::new();
        if let Some(plan) = cached {
            ids.retain(|id| {
                if let Some(planned) = plan.part(*id) {
                    parts.insert(*id, Arc::clone(&planned.part));
                    false
                } else {
                    true
                }
            });
        }
        parts.extend(
            model
                .parts_for(&ids)
                .into_iter()
                .filter_map(|(id, part)| Some((id, Arc::new(part.ok()?)))),
        );
        Self {
            model,
            geometry,
            parts,
            done: BTreeMap::new(),
        }
    }

    fn contacts(&mut self, wall: &Parts, roof: &Parts) -> BTreeMap<ElementId, Contact> {
        let mut contacts = BTreeMap::<_, Contact>::new();
        for (plate, layer) in roof.candidates(wall) {
            let Some((height, volume)) = self.contact(plate, layer) else {
                continue;
            };
            if volume == 0.0 {
                continue;
            }
            let own = contacts.entry(plate).or_default();
            own.height = own.height.max(height);
            own.volume += volume;
        }
        contacts
    }

    fn contact(&mut self, plate: ElementId, layer: ElementId) -> Option<(f64, f64)> {
        let (a, b) = self.model.element(plate).zip(self.model.element(layer))?;
        let relative = a.frame.relative(&b.frame).ok()?;
        let first = self.parts.get(&plate)?;
        let second = self.parts.get(&layer)?;
        if let Some((height, volume)) = plate_contact(first, second, &relative, REPORT_DEPTH) {
            return Some((height, volume));
        }
        for (id, part) in [(plate, first), (layer, second)] {
            self.done.entry(id).or_insert_with(|| {
                let cuts: Vec<_> = part.cuts.iter().map(|own| own.cut.clone()).collect();
                let blank = std::slice::from_ref(&part.blank);
                // This asks only for the cut solid, not for its display mesh.
                guarded(|| self.geometry.joined(blank, &cuts))
                    .ok()
                    .or_else(|| {
                        guarded(|| self.geometry.evaluate(part))
                            .ok()
                            .map(|own| own.solid)
                    })
            });
        }
        let first = self.done.get(&plate)?.as_ref()?;
        let second = self.done.get(&layer)?.as_ref()?;
        let shared = guarded(|| self.geometry.common(first, second, &relative)).ok()?;
        Some(
            shared
                .filter(|own| own.depth >= REPORT_DEPTH)
                .map_or((0.0, 0.0), |own| (own.bounds.size().z, own.volume)),
        )
    }
}

#[derive(Default)]
struct Contact {
    height: f64,
    volume: f64,
}

fn changed_parts(before: &Doc, after: &Doc, outcome: &Outcome) -> BTreeSet<ElementId> {
    let mut changed: BTreeSet<_> = outcome
        .created
        .iter()
        .chain(&outcome.changed)
        .filter_map(|own| {
            let ObjectRef::Element(id) = *own else {
                return None;
            };
            let id = ElementId(id);
            let new = after.model.element(id)?;
            before
                .model
                .element(id)
                .is_none_or(|old| old.frame != new.frame || old.kind != new.kind)
                .then_some(id)
        })
        .collect();
    // A changed cut can expose material even when the blank did not move.
    let joints = outcome
        .created
        .iter()
        .chain(&outcome.changed)
        .chain(&outcome.removed);
    for own in joints {
        if let ObjectRef::Joint(id) = *own {
            let id = JointId(id);
            for joint in before
                .model
                .joint(id)
                .into_iter()
                .chain(after.model.joint(id))
            {
                changed.extend(joint.elements());
            }
        }
    }
    changed
}

fn candidate_ids<'a>(pairs: impl Iterator<Item = (&'a Parts, &'a Parts)>) -> BTreeSet<ElementId> {
    pairs
        .flat_map(|(wall, roof)| roof.candidates(wall))
        .flat_map(|(a, b)| [a, b])
        .collect()
}

pub(crate) fn say(before: &Doc, after: &Doc, engine: &Engine, outcome: &mut Outcome) {
    let changed = changed_parts(before, after, outcome);
    if changed.is_empty() || !Scene::affects_contact(after, &changed) {
        return;
    }
    let scene = Scene::of(after, &changed);
    let walls = scene.walls.values();
    let roofs = scene.roofs.values();
    let changed_walls = walls.clone().filter(|(_, parts)| parts.changed);
    let changed_roofs = roofs.clone().filter(|(_, parts)| parts.changed);
    let fixed_walls = walls.filter(|(_, parts)| !parts.changed);
    let pairs: Vec<_> = changed_walls
        .flat_map(|wall| roofs.clone().map(move |roof| (wall, roof)))
        .chain(changed_roofs.flat_map(|roof| fixed_walls.clone().map(move |wall| (wall, roof))))
        .collect();
    let ids = candidate_ids(
        pairs
            .iter()
            .map(|((_, layers), (_, plates))| (layers, plates)),
    );
    if ids.is_empty() {
        return;
    }
    let geometry = engine.geometry().as_ref();
    let mut now = Solids::new(&after.model, geometry, ids, None);
    let contacts: Vec<_> = pairs
        .into_iter()
        .filter_map(|((wall, layers), (roof, plates))| {
            let overlap = now.contacts(layers, plates);
            (!overlap.is_empty()).then_some((*wall, *roof, plates, overlap))
        })
        .collect();
    if contacts.is_empty() {
        return;
    }
    let old = Scene::of(before, &BTreeSet::new());
    let previous_pair = |wall: &Wall, roof: &RoofPlan| {
        let ((_, layers), (_, plates)) =
            old.walls.get(&wall.id.0).zip(old.roofs.get(&roof.number))?;
        Some((layers, plates))
    };
    let ids = candidate_ids(
        contacts
            .iter()
            .filter_map(|(wall, roof, _, _)| previous_pair(wall, roof)),
    );
    let cached = engine
        .plan()
        .filter(|_| engine.plan_is_current())
        .map(Arc::as_ref);
    let mut was = Solids::new(&before.model, geometry, ids, cached);
    for (wall, roof, plates, overlap) in contacts {
        let previous = previous_pair(wall, roof)
            .map(|(layers, plates)| was.contacts(layers, plates))
            .unwrap_or_default();
        let height = overlap
            .into_iter()
            .filter(|(id, own)| {
                previous.get(id).is_none_or(|old| {
                    own.height > old.height + ROUNDING
                        || own.volume > old.volume + ROUNDING.max(old.volume * 1e-8)
                })
            })
            .map(|(_, own)| own.height)
            .reduce(f64::max);
        if let Some(height) = height {
            outcome
                .notes
                .push(note(after, geometry, wall, roof, plates, height));
        }
    }
}

fn note(
    doc: &Doc,
    geometry: &dyn Geometry,
    wall: &Wall,
    roof: &RoofPlan,
    plates: &Parts,
    height: f64,
) -> Message {
    let wall_name = |label| {
        if wall.name.is_empty() {
            format!("{label} {}", wall.id.0)
        } else {
            wall.name.clone()
        }
    };
    let (en_wall, de_wall) = (wall_name("Wall"), wall_name("Wand"));
    let en_roof = roof.title(Language::English);
    let de_roof = roof.title(Language::German);
    let en_height = number(height, 1, Language::English);
    let de_height = number(height, 1, Language::German);
    let mut en = format!(
        "The wall plates of {en_roof} overlap the outer layers of {en_wall} by up to {en_height} mm in height."
    );
    let mut de = format!(
        "Die Fußpfetten von {de_roof} ragen bis zu {de_height} mm hoch in die äußeren Schichten von {de_wall}."
    );
    let mut why = None;
    for main in roof
        .joins
        .iter()
        .filter(|join| join.end.is_some())
        .map(|join| join.roof)
    {
        if let Err(reason) = safe_rejoin(doc, geometry, wall.id.0, roof.number, main, plates) {
            why = Some(reason);
            continue;
        }
        let wing = roof.number;
        let en_line = format!("joinroofs roof={wing} main={main}");
        let de_line = format!("dachverschneiden nebendach={wing} hauptdach={main}");
        en.push_str(&format!(
            " Join the roofs again with `{en_line}`. This shortens the wall plates."
        ));
        de.push_str(&format!(
            " Verschneide die Dächer neu mit „{de_line}“. Dabei werden die Fußpfetten kürzer."
        ));
        return Message::new(en, de).warning().with_line(en_line, de_line);
    }
    if let Some([english, german]) = why {
        en.push_str(english);
        de.push_str(german);
    }
    Message::new(en, de).warning()
}

const OTHER_PARTS: [&str; 2] = [
    " Joining again would also change other parts.",
    " Beim Neuverschneiden ändern sich auch andere Teile.",
];
const REMOVES_PARTS: [&str; 2] = [
    " Joining again would also remove parts.",
    " Beim Neuverschneiden fallen auch Teile weg.",
];
const NOT_CLEAR: [&str; 2] = [
    " Joining again has not been shown to clear this overlap.",
    " Beim Neuverschneiden wird diese Überschneidung nicht sicher beseitigt.",
];

fn safe_rejoin(
    doc: &Doc,
    geometry: &dyn Geometry,
    wall: u32,
    wing: u32,
    main: u32,
    plates: &Parts,
) -> Result<(), [&'static str; 2]> {
    let trial = trial_join(doc, wing, main).map_err(|_| NOT_CLEAR)?;
    let mut changes = Outcome::default();
    record_changes(doc, &trial, &mut changes);
    let is_element = |own: &ObjectRef| matches!(own, ObjectRef::Element(_));
    if changes.removed.iter().any(is_element) {
        return Err(REMOVES_PARTS);
    }
    if changes.created.iter().any(is_element) {
        return Err(OTHER_PARTS);
    }

    let changed = changed_parts(doc, &trial, &changes);
    let old: BTreeMap<_, _> = doc.model.parts_for(&changed).into_iter().collect();
    let new: BTreeMap<_, _> = trial.model.parts_for(&changed).into_iter().collect();
    let mut shortened = false;
    for id in changed {
        let (a, b) = doc
            .model
            .element(id)
            .zip(trial.model.element(id))
            .ok_or(OTHER_PARTS)?;
        let (first, second) = old
            .get(&id)
            .and_then(|own| own.as_ref().ok())
            .zip(new.get(&id).and_then(|own| own.as_ref().ok()))
            .ok_or(NOT_CLEAR)?;
        if a.frame == b.frame
            && first.blank == second.blank
            && first
                .cuts
                .iter()
                .map(|own| &own.cut)
                .eq(second.cuts.iter().map(|own| &own.cut))
        {
            continue;
        }
        if !plates.parts.iter().any(|(plate, _)| *plate == id) {
            return Err(OTHER_PARTS);
        }
        let relative = a.frame.relative(&b.frame).map_err(|_| NOT_CLEAR)?;
        if !only_shorter(geometry, first, second, &relative).unwrap_or(false) {
            return Err(OTHER_PARTS);
        }
        shortened = true;
    }

    let scene = Scene::of(&trial, &BTreeSet::new());
    let ((_, layers), (_, plates)) = scene
        .walls
        .get(&wall)
        .zip(scene.roofs.get(&wing))
        .ok_or(NOT_CLEAR)?;
    let ids = candidate_ids(std::iter::once((layers, plates)));
    let mut solids = Solids::new(&trial.model, geometry, ids, None);
    let clear = plates.candidates(layers).all(|(plate, layer)| {
        solids
            .contact(plate, layer)
            .is_some_and(|(_, volume)| volume == 0.0)
    });
    if shortened && clear {
        Ok(())
    } else {
        Err(NOT_CLEAR)
    }
}

/// A plate may lose wood only at its ends. The new solid must be exactly the old one clipped to the new length.
fn only_shorter(geometry: &dyn Geometry, old: &Part, new: &Part, relative: &Frame) -> Option<bool> {
    let original = guarded(|| geometry.evaluate(old)).ok()?;
    let actual = guarded(|| geometry.evaluate(new)).ok()?;
    let before = guarded(|| geometry.bounds(&original.solid, &Frame::WORLD)).ok()?;
    let after = guarded(|| geometry.bounds(&actual.solid, relative)).ok()?;
    if before.size().x - after.size().x <= ROUNDING {
        return Some(false);
    }
    let mut clipped = old.clone();
    for (station, normal) in [(after.min.x, DVec3::NEG_X), (after.max.x, DVec3::X)] {
        let plane = Plane::new(station * DVec3::X, normal).ok()?;
        clipped
            .cuts
            .push(PartCut::new(JointId(0), Cut::Trim(plane)));
    }
    let wanted = guarded(|| geometry.evaluate(&clipped)).ok()?;
    let shared = guarded(|| geometry.common(&wanted.solid, &actual.solid, relative)).ok()??;
    let close = |volume: f64| (volume - shared.volume).abs() <= 0.01_f64.max(volume * 1e-8);
    Some(close(wanted.volume) && close(actual.volume))
}
