//! Constructions that come, go or are doubled together with their parts.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{CommandError, Message};
use frato_geom::DVec2;
use frato_timber::{Binding, Copies, EdgeStop, ElementId, JointId, Model};

use super::MAX_UNITS;
use super::kept::{Construction, Made};
use super::rework::{Change, named, rework, too_many};
use crate::along::{self, Alone, Taken};
use crate::commands::geometry_error;
use crate::doc::Doc;
use crate::element_screws::ElementScrews;
use crate::lifting::left_standing;
use crate::railing_edge;
use crate::recipe::{Built, Motion, Numbers, Planned, Plans, Recipe};
use crate::stair_room;
use crate::storey_names::stays_in;

/// Lets walls and roofs follow after elements were moved, turned or mirrored. If all parts of a wall
/// went, the wall itself is there now; if only some did, those were changed by hand. `motion` is none
/// for what no recipe can follow. If `take` says so, what lies on walls that went aside goes along.
pub(crate) fn follow(
    doc: &mut Doc,
    elements: &[ElementId],
    motion: Option<Motion>,
    take: bool,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    if doc.constructions.is_empty() {
        return Ok(());
    }
    let elements: BTreeSet<ElementId> = elements.iter().copied().collect();
    let mut change = Change::to(doc.constructions.plans());
    let mut moved: BTreeMap<u64, BTreeSet<u32>> = BTreeMap::new();
    for construction in doc.constructions.iter() {
        let whole = construction.whole_units(|id| elements.contains(&id));
        if whole.is_empty() {
            continue;
        }
        let recipe = &construction.recipe;
        if let Some(next) = motion.and_then(|motion| recipe.moved(&whole, &motion)) {
            if let Some(plan) = change.plans.get_mut(&construction.id) {
                plan.recipe = next;
                if matches!(recipe, Recipe::Timberwall(_)) {
                    doc.drawings.frame_moved(construction.id);
                }
            }
            moved.insert(construction.id, whole);
            continue;
        }
        if let Some(reason) = crate::floor_limits::unplaced(recipe) {
            return Err(CommandError::Refused(reason));
        }
        leave_out(&mut change.plans, construction, &whole);
        for unit in &whole {
            let name = recipe.unit_name(*unit);
            notes.push(Message::new(
                format!("The parts of {} are plain parts now.", name.en),
                format!("Die Teile von {} sind jetzt einfache Hölzer.", name.de),
            ));
        }
        let parts = construction.parts();
        let freed = parts.filter(|(unit, _)| whole.contains(unit));
        change.freed.extend(freed.map(|(_, element)| element));
    }
    if moved.is_empty() && change.freed.is_empty() {
        return Ok(());
    }
    if let Some(Motion::Move(by)) = motion
        && by.z != 0.0
    {
        notes.extend(left_standing(doc, &elements, &change.plans));
    }
    let before = doc.constructions.plans();
    change.quiet.extend(moved.keys());
    change.moved = motion.map(|motion| (moved, motion));
    let alone = Alone::of(take, doc, || change.clone());
    let taken = if take {
        match along::take(&before, &mut change.plans, &doc.strays) {
            Ok(taken) => taken,
            Err(why) => return Err(alone.refuse(why)),
        }
    } else {
        Taken::default()
    };
    notes.extend(stair_room::remarks(&before, &change.plans));
    notes.extend(railing_edge::remarks(&before, &change.plans));
    change.quiet.extend(taken.quiet(&change.plans));
    change.along.extend(taken.notes.iter().cloned());
    change.takes = take;
    let done = rework(doc, change, notes);
    done.map_err(|error| alone.refuse(error))
}

/// Takes units out of the plan of their construction; the construction goes if nothing is left.
fn leave_out(plans: &mut Plans, construction: &Construction, units: &BTreeSet<u32>) {
    match construction.recipe.without(units) {
        Some(rest) => {
            if let Some(plan) = plans.get_mut(&construction.id) {
                plan.recipe = rest;
            }
        }
        None => {
            plans.remove(&construction.id);
        }
    }
}

/// Takes walls and roofs away of which all parts were deleted just now. Neighbours of a wall close the
/// gap.
pub(crate) fn drop_deleted(doc: &mut Doc, notes: &mut Vec<Message>) -> Result<(), CommandError> {
    let mut plans = doc.constructions.plans();
    let mut any = false;
    for construction in doc.constructions.iter() {
        let gone = construction.whole_units(|id| doc.model.element(id).is_none());
        if gone.is_empty() {
            continue;
        }
        any = true;
        leave_out(&mut plans, construction, &gone);
        for unit in gone {
            let name = construction.recipe.unit_name(unit);
            notes.push(Message::new(
                format!("With all its parts, {} is gone too.", name.en),
                format!("Mit allen Teilen ist auch {} gelöscht.", name.de),
            ));
        }
    }
    if !any {
        return Ok(());
    }
    doc.constructions.prune(&mut doc.model);
    rework(doc, Change::to(plans), notes)
}

/// Of a wall or roof that was copied with all its parts there is another one now, with its openings and
/// with what was changed by hand. There is one motion for each copy, from the original. What does not stand upright
/// any more is no wall.
pub(crate) fn copy_along(
    doc: &mut Doc,
    copies: &Copies,
    motions: &[Motion],
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    if doc.constructions.is_empty() {
        return Ok(());
    }
    let sources: BTreeSet<ElementId> = copies.elements.iter().map(|(source, _)| *source).collect();
    let mut change = Change::to(doc.constructions.plans());
    let whole: Vec<(&Construction, BTreeSet<u32>)> = doc
        .constructions
        .iter()
        .map(|c| (c, c.whole_units(|id| sources.contains(&id))))
        .filter(|(_, units)| !units.is_empty())
        .collect();
    if whole.is_empty() {
        return Ok(());
    }
    let stands = |motion: &Motion| motion.in_plan(DVec2::ZERO).is_some();
    if !motions.iter().all(stands) {
        if let Some(reason) = whole
            .iter()
            .find_map(|(own, _)| crate::floor_limits::unplaced(&own.recipe))
        {
            return Err(CommandError::Refused(reason));
        }
        let sources: Vec<ElementId> = sources.iter().copied().collect();
        note_copies(doc, &sources, false, notes);
        if !motions.iter().any(stands) {
            return Ok(());
        }
    }
    let count = motions.len();
    let units: usize = whole.iter().map(|(_, units)| units.len()).sum();
    if units.saturating_mul(count) > MAX_UNITS {
        return Err(too_many());
    }
    let mut fresh = Fresh::after(&change.plans);
    let mut sets: Vec<(&Construction, Recipe, Built)> = Vec::with_capacity(whole.len());
    for (construction, units) in whole {
        let recipe = &construction.recipe;
        if let Some(copied) = recipe.without(&(&recipe.units() - &units)) {
            let built = construction.built()?;
            sets.push((construction, copied, built));
        }
    }
    let copied: BTreeSet<_> = sets
        .iter()
        .flat_map(|(_, recipe, _)| recipe.numbers())
        .collect();
    sets.retain(|(_, recipe, _)| {
        if let Recipe::Window(w) = recipe
            && let Some(n) = w.opening
            && doc.building.mark("opening", n).is_some()
            && !copied.contains(&("opening", n))
        {
            notes.push(Message::new(
                format!("Opening {n} was not copied. Its window or door keeps its mark as plain parts."),
                format!("Öffnung {n} wurde nicht kopiert. Fenster oder Tür behalten die Kennzeichnung als einfache Teile."),
            ));
            return false;
        }
        true
    });
    for (step, motion) in motions.iter().enumerate() {
        if !stands(motion) {
            continue;
        }
        let elements = copies.elements.iter().skip(step * sources.len());
        let elements = elements.take(sources.len()).copied().collect();
        let size = copies.joints.len() / count.max(1);
        let joints = copies.joints.iter().skip(step * size);
        let joints = joints.take(size).copied().collect();
        let new = New {
            elements,
            joints,
            motions: vec![*motion],
        };
        let numbers = add_copies(&mut change, &mut fresh, (&sets, &doc.element_screws), &new)?;
        translate(&mut doc.model, &change, &new, &numbers);
        doc.building.extend(doc.building.copied(&numbers));
    }
    rework(doc, change, notes)
}

// Only wall openings are renumbered. Floor and roof features are local to the copy.
fn translate(model: &mut Model, change: &Change, new: &New, numbers: &Numbers) {
    let parts = change.copies.iter().flat_map(|(_, m)| &m.parts);
    let walls: BTreeSet<_> = parts
        .filter_map(|(k, id)| k.starts_with('w').then_some(*id))
        .collect();
    for &id in new.joints.values() {
        let j = model
            .joint(id)
            .filter(|j| j.elements().iter().any(|e| walls.contains(e)));
        let Some(mut bound) = j.and_then(|j| j.bound.clone()) else {
            continue;
        };
        let stops = match &mut bound {
            Binding::Edge { to, far } => [Some(to), Some(far)],
            Binding::Single { to } => [Some(to), None],
            Binding::Roof(_) => continue,
        };
        for stop in stops.into_iter().flatten() {
            if let EdgeStop::Opening { number, .. } = stop
                && let Some(n) = numbers
                    .get(&("opening", number.get()))
                    .and_then(|n| std::num::NonZeroU32::new(*n))
            {
                *number = n;
            }
        }
        model.set_bound(id, Some(bound));
    }
}

/// Work on a line that holds one timber again, for example after its pieces were joined, gets a stop as if it were new.
/// What lost its timbers to a split has none by then, see `Joint::tidied`.
pub(crate) fn settle_edges(before: &Doc, doc: &mut Doc) {
    let several =
        |j: &&frato_timber::Joint| before.model.joint(j.id).is_some_and(|was| !was.on_line());
    let back = doc
        .model
        .joints()
        .filter(|j| j.on_line() && j.bound.is_none());
    let back: Vec<_> = back.filter(several).map(|j| j.id).collect();
    if !back.is_empty() {
        super::tie(doc, back.into_iter(), None);
    }
    release_edges(doc);
}

pub(crate) fn release_edges(doc: &mut Doc) {
    let mut tied = doc.model.joints().filter(|j| j.tied()).peekable();
    if tied.peek().is_none() {
        return;
    }
    let parts = doc.constructions.iter().flat_map(Construction::parts);
    let parts: BTreeSet<_> = parts.map(|(_, id)| id).collect();
    let gone: Vec<_> = tied
        .filter(|j| !j.elements().iter().any(|id| parts.contains(id)))
        .map(|j| j.id)
        .collect();
    for id in gone {
        doc.model.set_bound(id, None);
    }
}

/// The numbers that are free for new constructions and what they consist of.
struct Fresh {
    last: Numbers,
    next: u64,
}

/// Windows are counted with the openings in walls, see `opening_numbers.rs`.
fn counted_as(kind: &'static str) -> &'static str {
    if kind == "window" { "opening" } else { kind }
}

impl Fresh {
    fn after(plans: &Plans) -> Self {
        let mut last = Numbers::new();
        let present = plans.values().flat_map(|plan| plan.recipe.numbers());
        for (kind, number) in present.chain(plans.named.numbers()) {
            let last = last.entry((counted_as(kind), 0)).or_default();
            *last = number.max(*last);
        }
        let next = plans.next_id();
        Self { last, next }
    }
}

/// Elements and joints that are there already, by what they were copied from, and how they came to their places.
struct New {
    elements: HashMap<ElementId, ElementId>,
    joints: HashMap<JointId, JointId>,
    motions: Vec<Motion>,
}

/// Lets a change make other constructions out of these: each with what it is copied from, the recipe of what was
/// copied, and what its parts were.
fn add_copies(
    change: &mut Change,
    fresh: &mut Fresh,
    (sets, rows): (&[(&Construction, Recipe, Built)], &ElementScrews),
    new: &New,
) -> Result<Numbers, CommandError> {
    // The numbers of all that is copied, so that a copied wall ends at the copy of its roof and
    // a joist on a wall lies on the copy of the wall.
    let present = sets.iter().flat_map(|(_, recipe, _)| recipe.numbers());
    let (windows, others): (Vec<_>, Vec<_>) = present.partition(|(kind, _)| *kind == "window");
    let homes = sets.iter().flat_map(|(_, recipe, _)| recipe.leans_on());
    let homes: BTreeMap<(&str, u32), (&str, u32)> =
        homes.filter(|(own, _)| own.0 == "window").collect();
    let mut numbers = Numbers::new();
    let mut used = BTreeSet::new();
    for own in others.into_iter().chain(windows) {
        // A copied window has the number of its copied opening, unless another one in there has it.
        let home = homes.get(&own).and_then(|home| numbers.get(home)).copied();
        let number = home.filter(|home| used.insert(*home)).unwrap_or_else(|| {
            let last = fresh.last.entry((counted_as(own.0), 0)).or_default();
            *last = last.saturating_add(1);
            *last
        });
        numbers.insert(own, number);
    }
    let up: f64 = new.motions.iter().map(Motion::up).sum();
    for (construction, copied, built) in sets {
        let source = &construction.made;
        let units = copied.units();
        let mut moves = new.motions.iter();
        let copied = moves.try_fold(copied.clone(), |own, motion| own.moved(&units, motion));
        let Some(copied) = copied else {
            continue;
        };
        let mut recipe = copied.renumbered(&numbers);
        if !stays_in(up) {
            recipe.set_storey(&recipe.units(), "");
        }
        let (elements, joints) = (&new.elements, &new.joints);
        let renamed = |key: &String| recipe.renamed(key, &numbers);
        change
            .copied_new
            .extend(construction.former.missing.iter().filter_map(renamed));
        let made = Made {
            parts: source
                .parts
                .iter()
                .filter_map(|(key, id)| Some((renamed(key)?, *elements.get(id)?)))
                .collect(),
            deleted: source.deleted.iter().filter_map(renamed).collect(),
            joints: source
                .joints
                .iter()
                .filter_map(|(key, id)| Some((renamed(key)?, *joints.get(id)?)))
                .collect(),
            deleted_joints: source.deleted_joints.iter().filter_map(renamed).collect(),
            freed_joints: source
                .freed_joints
                .iter()
                .filter_map(|(key, id)| Some((renamed(key)?, *joints.get(id)?)))
                .collect(),
        };
        let mut built = built.clone();
        for motion in &new.motions {
            built.shift(|_| true, motion).map_err(geometry_error)?;
        }
        // What was not copied is only there to say what stood beside the copy.
        let next = fresh.next;
        let parts = built.parts.iter_mut().map(|part| &mut part.key);
        let joints = built.joints.iter_mut().map(|joint| &mut joint.key);
        let elements = built.elements.iter_mut();
        let elements = elements.flat_map(|own| own.parts.iter_mut().chain([&mut own.key]));
        for key in parts.chain(joints).chain(elements) {
            *key = renamed(key).unwrap_or_else(|| format!("beside {next}/{key}"));
        }
        change.copies.push((built, made));
        let name = recipe.title();
        change.plans.insert(next, Planned { name, recipe });
        fresh.next = next.saturating_add(1);
    }
    let rows = ElementScrews::copied(rows, &numbers, &new.joints);
    change.rows.append(rows);
    Ok(numbers)
}

/// Takes in all constructions of another drawing. Its elements and joints are in the model already, under the
/// numbers of `copies` and moved by the `motions`, one after the other.
pub(crate) fn take_in(
    doc: &mut Doc,
    from: &Doc,
    copies: &Copies,
    motions: Vec<Motion>,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let other = &from.constructions;
    if other.is_empty() {
        return Ok(());
    }
    let mut change = Change::to(doc.constructions.plans());
    let mut fresh = Fresh::after(&change.plans);
    let sets = other.iter().map(|own| {
        let built = own.built()?;
        Ok((own, own.recipe.clone(), built))
    });
    let sets: Vec<(&Construction, Recipe, Built)> = sets.collect::<Result<_, CommandError>>()?;
    let new = New {
        elements: copies.elements.iter().copied().collect(),
        joints: copies.joints.iter().copied().collect(),
        motions,
    };
    let numbers = add_copies(&mut change, &mut fresh, (&sets, &from.element_screws), &new)?;
    translate(&mut doc.model, &change, &new, &numbers);
    doc.building.extend(from.building.copied(&numbers));
    rework(doc, change, notes)
}

/// Leaves the constructions of which all parts are among these elements, and turns the parts of others into plain
/// ones. The model still has all elements; afterwards it has these.
pub(crate) fn leave_only(
    doc: &mut Doc,
    elements: &BTreeSet<ElementId>,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let present = doc.constructions.clone();
    let mut change = Change::to(present.plans());
    let mut whole: BTreeSet<(&'static str, u32)> = BTreeSet::new();
    let mut plain = Vec::new();
    for own in present.iter() {
        let recipe = &own.recipe;
        let units = own.whole_units(|id| elements.contains(&id));
        let left = &recipe.units() - &units;
        let kept = recipe.without(&left).map(|kept| kept.numbers());
        whole.extend(kept.into_iter().flatten().filter(|_| !units.is_empty()));
        leave_out(&mut change.plans, own, &left);
        let parts = own
            .parts()
            .filter(|(unit, id)| left.contains(unit) && elements.contains(id));
        let parts: Vec<(u32, ElementId)> = parts.collect();
        let torn: BTreeSet<u32> = parts.iter().map(|(unit, _)| *unit).collect();
        plain.extend(torn.into_iter().map(|unit| recipe.unit_name(unit)));
        change.freed.extend(parts.into_iter().map(|(_, id)| id));
    }
    // Without its window nobody else knows that a pane comes from the joiner.
    let bought = doc.bought().into_iter();
    doc.mark_bought(bought.filter(|id| change.freed.contains(id)))?;
    if !plain.is_empty() {
        let (en, de) = named(plain.into_iter().map(|name| (name.en, name.de)));
        notes.push(Message::new(
            format!("Not all parts were chosen, so what goes along are plain parts: {en}"),
            format!(
                "Nicht alle Teile waren gewählt, darum kommen sie als einfache Hölzer mit: {de}"
            ),
        ));
    }
    let alone: Vec<(String, String)> = present
        .iter()
        .flat_map(|own| own.recipe.leans_on())
        .filter(|(unit, other)| whole.contains(unit) && !whole.contains(other))
        .filter_map(|(unit, other)| {
            let name = |own: (&'static str, u32)| {
                if own.0 == "opening" {
                    return Some(Message::new("its opening", "seine Öffnung"));
                }
                let mut all = present.iter();
                let home = all.find(|c| c.recipe.numbers().contains(&own))?;
                Some(home.recipe.unit_name(own.1))
            };
            let (is, without) = (name(unit)?, name(other)?);
            Some((
                format!("{} without {}", is.en, without.en),
                format!("{} ohne {}", is.de, without.de),
            ))
        })
        .collect();
    if !alone.is_empty() {
        let (en, de) = named(alone.into_iter());
        notes.push(Message::new(
            format!("What was not chosen stays behind, and the rest is built without it: {en}"),
            format!("Was nicht gewählt war, bleibt zurück, und der Rest wird ohne es gebaut: {de}"),
        ));
    }
    doc.model = doc.model.only(elements);
    doc.constructions.prune(&mut doc.model);
    // One that has gone with its last part is in no plan either.
    let there: BTreeSet<u64> = doc.constructions.iter().map(|own| own.id).collect();
    change.plans.retain(|id, _| there.contains(id));
    // What there is to say was said above, in the words of somebody who chose and did not delete.
    rework(doc, change, &mut Vec::new())?;
    release_edges(doc);
    Ok(())
}

/// Says that copies of a whole wall or roof are parts and no wall, because they are mirrored or do not stand
/// upright.
pub(crate) fn note_copies(
    doc: &Doc,
    elements: &[ElementId],
    is_mirrored: bool,
    notes: &mut Vec<Message>,
) {
    if doc.constructions.is_empty() {
        return;
    }
    let elements: BTreeSet<ElementId> = elements.iter().copied().collect();
    let all = doc.constructions.iter();
    if all
        .map(|c| c.whole_units(|id| elements.contains(&id)))
        .any(|units| !units.is_empty())
    {
        let (en, de) = if is_mirrored {
            ("mirrored", "gespiegelte")
        } else {
            ("tilted", "gekippte")
        };
        notes.push(Message::new(
            format!("The {en} copy of a wall, roof or floor consists of plain parts and does not follow its values."),
            format!("Die {de} Kopie einer Wand, eines Daches oder einer Decke besteht aus einfachen Hölzern und folgt deren Werten nicht."),
        ));
    }
}
